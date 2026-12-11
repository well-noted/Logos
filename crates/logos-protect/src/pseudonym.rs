//! `pseudonymize`: HMAC-SHA256 of the value under a secret key, the first 12 hex digits,
//! prefixed `p-`. The same key and value give the same pseudonym; another key gives others.
//!
//! The value is hashed exactly as it is in the cell (its UTF-8 bytes, no trimming or case
//! folding), so `"A12"` and `" A12"` get different pseudonyms. An empty cell stays empty.
//!
//! The key lives in `data/private/pseudonym.key` (32 bytes from the operating system's random
//! source, made on first use). It is never printed, logged or written anywhere else; its
//! `Debug` form shows nothing of it. Whoever holds the key can confirm a guessed value, so it
//! must stay with the data's authority; without it a pseudonym can't be reversed.

use std::io::{Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::constants::{PSEUDONYM_HEX_DIGITS, PSEUDONYM_KEY_BYTES, PSEUDONYM_PREFIX};
use crate::error::ProtectError;

/// HMAC-SHA256 (RFC 2104), over `sha2`: 64-byte blocks, keys longer than a block hashed
/// first.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let inner = Sha256::new()
        .chain_update(ipad)
        .chain_update(message)
        .finalize();
    let outer = Sha256::new()
        .chain_update(opad)
        .chain_update(inner)
        .finalize();
    wipe(&mut k);
    wipe(&mut ipad);
    wipe(&mut opad);
    outer.into()
}

fn wipe(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // Volatile so the compiler keeps the store though the buffer is dead afterwards.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
}

/// The secret pseudonym key. Its bytes never leave this type except into the HMAC.
pub struct PseudonymKey([u8; PSEUDONYM_KEY_BYTES]);

impl std::fmt::Debug for PseudonymKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PseudonymKey(hidden)")
    }
}

impl Drop for PseudonymKey {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

impl PseudonymKey {
    /// A key from bytes already in hand (tests and callers with their own store).
    pub fn from_bytes(bytes: [u8; PSEUDONYM_KEY_BYTES]) -> PseudonymKey {
        PseudonymKey(bytes)
    }

    /// Reads the key at `path`, or, when there is no file there, makes one.
    ///
    /// Making it: 32 bytes from the operating system's random source are written to a new
    /// temporary file in the same folder (`.<name>.<16 hex>.tmp`, `create_new`, mode 0600 on
    /// Unix; on Windows the file takes the folder's permissions), flushed to disk, and only
    /// then put at `path`:
    ///
    /// - by a hard link, which never replaces an existing file; or, where the file system
    ///   has no hard links (FAT, exFAT, some network shares),
    /// - by a rename, done only after checking that `path` doesn't exist, while holding an
    ///   operating-system lock on `.<name>.lock` (a file that is kept, never deleted), so
    ///   two Logos processes can't both check and rename. The system drops the lock when its
    ///   holder exits or crashes, so no lock is ever stale and none is ever taken over.
    ///
    /// So `path` only ever appears whole: a crash leaves at most a stray temporary file,
    /// never a short key, and a reader in another process sees either no key or the whole
    /// key. If two processes make a key at once, the first one in place wins and the other
    /// reads it. Stray temporary files older than [`STALE_AFTER`] are deleted on the next run
    /// (each holds a key that was never used).
    ///
    /// A key file of the wrong length (truncated, or written by something else) is an error,
    /// and the file is left as it is: it is never replaced, because a new key would silently
    /// change every pseudonym.
    pub fn load_or_create(path: &Path) -> Result<PseudonymKey, ProtectError> {
        let dir = match path.parent() {
            Some(d) if !d.as_os_str().is_empty() => d,
            _ => Path::new("."),
        };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("pseudonym.key")
            .to_string();
        if dir.is_dir() {
            remove_stale_leftovers(dir, &name);
        }
        match std::fs::File::open(path) {
            Ok(file) => return read_key(file, path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(ProtectError::Key(format!(
                    "can't read {}: {e}",
                    path.display()
                )));
            }
        }
        std::fs::create_dir_all(dir).map_err(|e| {
            ProtectError::Key(format!("can't make the folder {}: {e}", dir.display()))
        })?;
        let mut bytes = [0u8; PSEUDONYM_KEY_BYTES];
        getrandom::fill(&mut bytes)
            .map_err(|e| ProtectError::Key(format!("no random source: {e}")))?;
        let key = PseudonymKey(bytes);
        wipe(&mut bytes);

        let mut tag = [0u8; 8];
        getrandom::fill(&mut tag)
            .map_err(|e| ProtectError::Key(format!("no random source: {e}")))?;
        let tag: String = tag.iter().map(|b| format!("{b:02x}")).collect();
        let tmp = dir.join(format!(".{name}.{tag}.tmp"));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let written = options.open(&tmp).and_then(|mut file| {
            file.write_all(&key.0)?;
            file.sync_all()
        });
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(ProtectError::Key(format!(
                "can't write a new key in {}: {e}",
                dir.display()
            )));
        }
        let placed = place_without_clobbering(&tmp, path, dir, &name);
        let _ = std::fs::remove_file(&tmp);
        match placed {
            Ok(true) => {
                #[cfg(unix)]
                if let Ok(d) = std::fs::File::open(dir) {
                    let _ = d.sync_all();
                }
                Ok(key)
            }
            // Another process put its key there first: use that one.
            Ok(false) => {
                let file = std::fs::File::open(path).map_err(|e| {
                    ProtectError::Key(format!("can't read {}: {e}", path.display()))
                })?;
                read_key(file, path)
            }
            Err(e) => Err(ProtectError::Key(format!(
                "can't make {}: {e}",
                path.display()
            ))),
        }
    }

    /// `p-` and the first 12 hex digits of HMAC-SHA256(key, value); empty stays empty.
    pub fn pseudonym(&self, value: &str) -> String {
        if value.is_empty() {
            return String::new();
        }
        let mac = hmac_sha256(&self.0, value.as_bytes());
        let mut out = String::with_capacity(PSEUDONYM_PREFIX.len() + PSEUDONYM_HEX_DIGITS);
        out.push_str(PSEUDONYM_PREFIX);
        for b in &mac[..PSEUDONYM_HEX_DIGITS.div_ceil(2)] {
            out.push_str(&format!("{b:02x}"));
        }
        out.truncate(PSEUDONYM_PREFIX.len() + PSEUDONYM_HEX_DIGITS);
        out
    }
}

/// How old a stray temporary key file must be before a later run deletes it: far
/// longer than writing 32 bytes takes, so a maker still at work is never disturbed.
pub const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(60);

/// Whether `file_name` is one of the temporary key files `load_or_create` makes for `name`.
fn is_key_temp(file_name: &str, name: &str) -> bool {
    file_name
        .strip_prefix(&format!(".{name}."))
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .is_some_and(|tag| tag.len() == 16 && tag.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn is_stale(path: &Path) -> bool {
    match std::fs::metadata(path).and_then(|m| m.modified()) {
        Ok(t) => t.elapsed().map(|age| age >= STALE_AFTER).unwrap_or(false),
        // No modification time to judge by: treat it as left over.
        Err(_) => true,
    }
}

/// Deletes temporary key files that a crashed run left in `dir`. The lock file is never
/// deleted: on Unix, deleting a locked file lets the next maker lock a new one beside the
/// holder's.
fn remove_stale_leftovers(dir: &Path, name: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if is_key_temp(file_name, name) && is_stale(&entry.path()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Puts the finished `tmp` at `path` without ever replacing a file there. `Ok(true)`: ours
/// is in place; `Ok(false)`: another one was there first. A hard link where the file system
/// has them; else a rename after an existence check, under a lock file.
fn place_without_clobbering(
    tmp: &Path,
    path: &Path,
    dir: &Path,
    name: &str,
) -> std::io::Result<bool> {
    match std::fs::hard_link(tmp, path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) => place_by_rename(tmp, path, dir, name),
    }
}

/// How many times [`place_by_rename`] tries the lock, and how long it waits between
/// tries (10 seconds in all).
const LOCK_TRIES: u32 = if cfg!(test) { 40 } else { 200 };
const LOCK_RETRY: std::time::Duration = std::time::Duration::from_millis(50);

/// The fallback where there are no hard links: under the lock, rename only if nothing is at
/// `path`.
fn place_by_rename(tmp: &Path, path: &Path, dir: &Path, name: &str) -> std::io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    // An operating-system lock (`File::lock`: flock on Unix, LockFileEx on Windows) on a
    // lock file that is never deleted. The system releases it when its holder exits or
    // crashes, so there is no stale lock to judge or take over, and only one maker at a time
    // can check and rename. The wait is bounded (`try_lock`, a retry every 50 ms for 10 s), so a
    // holder that hangs does not hang this one: it is a named error. A file system that can't lock
    // (some network shares) is a named error too: no key is made.
    let lock_path = dir.join(format!(".{name}.lock"));
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)?;
    let mut waited = 0;
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) if waited < LOCK_TRIES => {
                waited += 1;
                std::thread::sleep(LOCK_RETRY);
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "another process holds the lock {} and did not let go in {} seconds; no key was made",
                        lock_path.display(),
                        (LOCK_TRIES as u64 * LOCK_RETRY.as_millis() as u64) / 1000
                    ),
                ));
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(std::io::Error::new(
                    e.kind(),
                    format!(
                        "this file system can't lock {} ({e}); no key was made",
                        lock_path.display()
                    ),
                ));
            }
        }
    }
    let result = if path.exists() {
        Ok(false)
    } else {
        std::fs::rename(tmp, path).map(|()| true)
    };
    let _ = lock.unlock();
    result
}

fn read_key(mut file: std::fs::File, path: &Path) -> Result<PseudonymKey, ProtectError> {
    let mut buf = Vec::with_capacity(PSEUDONYM_KEY_BYTES + 1);
    Read::by_ref(&mut file)
        .take(PSEUDONYM_KEY_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| ProtectError::Key(format!("can't read {}: {e}", path.display())))?;
    if buf.len() != PSEUDONYM_KEY_BYTES {
        let what = if buf.len() < PSEUDONYM_KEY_BYTES {
            "shorter than"
        } else {
            "longer than"
        };
        wipe(&mut buf);
        return Err(ProtectError::Key(format!(
            "{} is {what} {PSEUDONYM_KEY_BYTES} bytes: it is damaged or truncated. Nothing was \
             written and the file is left as it is. Restore it from a backup; deleting it would \
             make a new key and change every pseudonym made with the old one",
            path.display()
        )));
    }
    let mut bytes = [0u8; PSEUDONYM_KEY_BYTES];
    bytes.copy_from_slice(&buf);
    wipe(&mut buf);
    Ok(PseudonymKey(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn rfc4231_vectors() {
        assert_eq!(
            hex(&hmac_sha256(&[0x0b; 20], b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // A key longer than a block is hashed first.
        assert_eq!(
            hex(&hmac_sha256(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn stable_per_key_and_different_across_keys() {
        let a = PseudonymKey::from_bytes([1; 32]);
        let a2 = PseudonymKey::from_bytes([1; 32]);
        let b = PseudonymKey::from_bytes([2; 32]);
        let p = a.pseudonym("site-0042");
        assert_eq!(p.len(), 2 + 12);
        assert!(p.starts_with("p-"));
        assert!(
            p[2..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(p, a.pseudonym("site-0042"));
        assert_eq!(p, a2.pseudonym("site-0042"));
        assert_ne!(p, b.pseudonym("site-0042"));
        assert_ne!(p, a.pseudonym("site-0043"));
        assert_eq!(a.pseudonym(""), "");
        // The fixed value under a fixed key, so the format can't drift.
        let mac = hmac_sha256(&[1; 32], b"site-0042");
        assert_eq!(p, format!("p-{}", &hex(&mac)[..12]));
    }

    #[test]
    fn key_file_made_once_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data/private/pseudonym.key");
        let k1 = PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap().len(), 32);
        let k2 = PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(k1.pseudonym("x-value"), k2.pseudonym("x-value"));
        assert_eq!(format!("{k1:?}"), "PseudonymKey(hidden)");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
        // Another project's key gives other pseudonyms.
        let other = dir.path().join("other/data/private/pseudonym.key");
        let k3 = PseudonymKey::load_or_create(&other).unwrap();
        assert_ne!(k1.pseudonym("x-value"), k3.pseudonym("x-value"));
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// A truncated (or overlong, or empty) key file is refused loudly, with a
    /// message that says what happened and why it isn't replaced, and it is left as it is.
    #[test]
    fn truncated_key_file_is_refused_never_regenerated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pseudonym.key");
        let good = PseudonymKey::load_or_create(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let before = good.pseudonym("x-value");
        for damaged in [
            bytes[..31].to_vec(),
            bytes[..1].to_vec(),
            Vec::new(),
            [bytes.as_slice(), b"\n"].concat(),
        ] {
            std::fs::write(&path, &damaged).unwrap();
            for _ in 0..2 {
                let e = PseudonymKey::load_or_create(&path).unwrap_err();
                let msg = e.to_string();
                assert!(matches!(e, ProtectError::Key(_)));
                assert!(msg.contains("damaged or truncated"), "{msg}");
                assert!(msg.contains("change every pseudonym"), "{msg}");
                // Never the key's bytes, in any form.
                let hexed = hex(&bytes);
                assert!(!msg.contains(&hexed[..8]) && !format!("{e:?}").contains(&hexed[..8]));
                assert_eq!(std::fs::read(&path).unwrap(), damaged, "left as it is");
            }
            assert_eq!(files_in(dir.path()), ["pseudonym.key"]);
        }
        // Put back, the old pseudonyms come back.
        std::fs::write(&path, &bytes).unwrap();
        let again = PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(again.pseudonym("x-value"), before);
    }

    /// The key appears only whole: creation leaves no temporary file, and a temporary file
    /// left by a crash doesn't stop the next run.
    #[test]
    fn key_appears_whole_and_crash_leftovers_do_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let stray = dir.path().join(".pseudonym.key.0011223344556677.tmp");
        std::fs::write(&stray, b"half").unwrap();
        let path = dir.path().join("pseudonym.key");
        PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap().len(), 32);
        assert_eq!(
            files_in(dir.path()),
            [".pseudonym.key.0011223344556677.tmp", "pseudonym.key"]
        );
    }

    /// Many makers at once: one key wins, everyone reads that one, nobody sees a partial
    /// file.
    #[test]
    fn concurrent_makers_agree_on_one_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data/private/pseudonym.key");
        let results: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..16)
                .map(|_| {
                    let path = path.clone();
                    s.spawn(move || {
                        PseudonymKey::load_or_create(&path)
                            .unwrap()
                            .pseudonym("x-value")
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(results.iter().all(|p| *p == results[0]));
        assert_eq!(std::fs::read(&path).unwrap().len(), 32);
        assert_eq!(files_in(path.parent().unwrap()), ["pseudonym.key"]);
    }

    /// A lock held by another process does not block forever; the wait ends in a named error
    /// and no key is made.
    #[test]
    fn a_lock_that_stays_held_is_a_named_error_not_a_hang() {
        let dir = tempfile::tempdir().unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.path().join(".pseudonym.key.lock"))
            .unwrap();
        held.lock().unwrap();
        let tmp = dir.path().join("tmp");
        std::fs::write(&tmp, b"x").unwrap();
        let path = dir.path().join("pseudonym.key");
        let e = place_by_rename(&tmp, &path, dir.path(), "pseudonym.key").unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
        assert!(e.to_string().contains("pseudonym.key.lock"), "{e}");
        assert!(!path.exists());
        held.unlock().unwrap();
        assert!(place_by_rename(&tmp, &path, dir.path(), "pseudonym.key").unwrap());
    }

    fn age(path: &Path, secs: u64) {
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(secs))
            .unwrap();
    }

    /// Temporary key files a crash left behind are deleted on the next run (whether or not
    /// the key exists), once older than STALE_AFTER; nothing else is, and never the lock file.
    #[test]
    fn stale_leftovers_are_deleted_on_the_next_run() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pseudonym.key");
        for (name, old) in [
            (".pseudonym.key.0011223344556677.tmp", true),
            (".pseudonym.key.8899aabbccddeeff.tmp", false),
            (".pseudonym.key.lock", true),
            (".pseudonym.key.not-a-tag.tmp", true),
            ("notes.tmp", true),
        ] {
            std::fs::write(dir.path().join(name), b"leftover").unwrap();
            if old {
                age(&dir.path().join(name), 600);
            }
        }
        let key = PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(
            files_in(dir.path()),
            [
                ".pseudonym.key.8899aabbccddeeff.tmp",
                ".pseudonym.key.lock",
                ".pseudonym.key.not-a-tag.tmp",
                "notes.tmp",
                "pseudonym.key"
            ]
        );
        // With the key already there, a later run still tidies up.
        age(&dir.path().join(".pseudonym.key.8899aabbccddeeff.tmp"), 600);
        let again = PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(again.pseudonym("v-1"), key.pseudonym("v-1"));
        assert_eq!(
            files_in(dir.path()),
            [
                ".pseudonym.key.lock",
                ".pseudonym.key.not-a-tag.tmp",
                "notes.tmp",
                "pseudonym.key"
            ]
        );
    }

    /// Where hard links fail, the key is renamed into place only when nothing is
    /// there, under the lock, which is released afterwards; a lock file a crash left doesn't
    /// block (nothing holds it).
    #[test]
    fn rename_fallback_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pseudonym.key");
        let tmp = dir.path().join(".pseudonym.key.0011223344556677.tmp");
        std::fs::write(&tmp, [7u8; 32]).unwrap();
        // A stale lock from a crash.
        std::fs::write(dir.path().join(".pseudonym.key.lock"), b"").unwrap();
        age(&dir.path().join(".pseudonym.key.lock"), 600);
        assert!(place_by_rename(&tmp, &path, dir.path(), "pseudonym.key").unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), [7u8; 32]);
        assert_eq!(
            files_in(dir.path()),
            [".pseudonym.key.lock", "pseudonym.key"]
        );
        // A key already there is never replaced.
        std::fs::write(&tmp, [9u8; 32]).unwrap();
        assert!(!place_by_rename(&tmp, &path, dir.path(), "pseudonym.key").unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), [7u8; 32]);
        assert!(
            dir.path().join(".pseudonym.key.lock").exists(),
            "the lock file is kept"
        );
        // And the key it placed is the one read back.
        let k = PseudonymKey::load_or_create(&path).unwrap();
        assert_eq!(
            k.pseudonym("v-1"),
            PseudonymKey::from_bytes([7u8; 32]).pseudonym("v-1")
        );
    }

    #[test]
    fn temp_names_are_recognised_exactly() {
        assert!(is_key_temp(
            ".pseudonym.key.0011223344556677.tmp",
            "pseudonym.key"
        ));
        assert!(!is_key_temp(
            ".pseudonym.key.001122334455667.tmp",
            "pseudonym.key"
        ));
        assert!(!is_key_temp(
            ".pseudonym.key.001122334455667g.tmp",
            "pseudonym.key"
        ));
        assert!(!is_key_temp("pseudonym.key", "pseudonym.key"));
        assert!(!is_key_temp(
            ".other.key.0011223344556677.tmp",
            "pseudonym.key"
        ));
    }

    /// Many makers on a file system without hard links, starting from a
    /// lock a crash left behind. At most one may put its key in place, and the key in place
    /// must be the one that maker wrote: a key that is in use is never replaced.
    #[test]
    fn rename_fallback_makers_never_clobber_each_other() {
        for round in 0..60 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("pseudonym.key");
            let lock = dir.path().join(".pseudonym.key.lock");
            std::fs::write(&lock, b"").unwrap();
            age(&lock, 600);
            let barrier = std::sync::Barrier::new(12);
            let placed: Vec<(u8, bool)> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..12u8)
                    .map(|i| {
                        let (dir, path, barrier) = (dir.path(), &path, &barrier);
                        s.spawn(move || {
                            let tmp = dir.join(format!(".pseudonym.key.{i:016x}.tmp"));
                            std::fs::write(&tmp, [i + 1; 32]).unwrap();
                            barrier.wait();
                            let ok = place_by_rename(&tmp, path, dir, "pseudonym.key").unwrap();
                            let _ = std::fs::remove_file(&tmp);
                            (i, ok)
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let winners: Vec<u8> = placed.iter().filter(|p| p.1).map(|p| p.0).collect();
            assert_eq!(
                winners.len(),
                1,
                "round {round}: {winners:?} all placed a key"
            );
            assert_eq!(
                std::fs::read(&path).unwrap(),
                [winners[0] + 1; 32],
                "round {round}: the key in place is not the winner's"
            );
        }
    }

    /// A maker waits while another holds the lock, and when it gets the lock it
    /// sees the key the holder put in place and leaves it alone.
    #[test]
    fn rename_fallback_waits_for_the_holder_and_keeps_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pseudonym.key");
        let lock_path = dir.path().join(".pseudonym.key.lock");
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .unwrap();
        held.lock().unwrap();
        let tmp = dir.path().join(".pseudonym.key.0011223344556677.tmp");
        std::fs::write(&tmp, [5u8; 32]).unwrap();
        std::thread::scope(|s| {
            let waiter = s.spawn(|| place_by_rename(&tmp, &path, dir.path(), "pseudonym.key"));
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(
                !path.exists(),
                "the waiter must not place a key while the lock is held"
            );
            std::fs::write(&path, [6u8; 32]).unwrap();
            held.unlock().unwrap();
            assert!(!waiter.join().unwrap().unwrap());
        });
        assert_eq!(std::fs::read(&path).unwrap(), [6u8; 32]);
    }
}
