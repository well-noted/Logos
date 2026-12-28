//! Downloading approved files to disk: streamed, resumable, cancellable inside a file, retried
//! with back-off, and held to a size cap. [`fetch_files`] is what [`crate::place::import::run`]
//! uses; [`crate::place::fetch::fetch`] (the whole file in memory, cancel only between files)
//! stays for the small wind and Overpass answers and for tests.
//!
//! The network is a [`FileTransport`]: a [`Transport`] that can also write one file to disk in
//! pieces. Its default does a plain `get` and writes the answer, so a fixture transport needs
//! nothing more than `impl FileTransport for Fixtures {}`; the app's real one streams.
//!
//! **What a cancel or a failure leaves.** A file in the cache is only ever whole (it is renamed
//! from `<name>.part` when its size is right). A cancel or a dropped connection keeps the
//! `.part` file, and the next fetch asks the server for the rest (`Range: bytes=N-`) when the
//! transport supports it, and starts over when it doesn't. A `.part` file longer than the
//! size the server gives is thrown away.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::place::fetch::{
    Approved, FetchError, Fetched, PlannedItem, Progress, Request, Size, Transport, human_bytes,
    modified_unix, now_unix, source_dir, write_whole,
};
use crate::place::sources;
use crate::{Error, Result};

/// Why one streamed download stopped.
#[derive(Debug)]
pub enum DownloadError {
    /// `cancel` was set; the bytes so far are in the `.part` file.
    Cancelled,
    Failed(FetchError),
}

/// A [`Transport`] that can write a file to disk as it arrives.
pub trait FileTransport: Transport {
    /// Downloads `url` into `part`. When `resume_from` is above zero, `part` already holds that
    /// many bytes of the file and the transport asks for the rest and appends it; a transport
    /// that cannot ask for a range may instead start over (it truncates `part` and the returned
    /// length says what the file now holds). `on_bytes` hears the file's length so far; the
    /// answer is the file's final length.
    ///
    /// The default fetches the whole file with [`Transport::get`] and writes it, which is what
    /// a test transport wants.
    fn get_to_file(
        &self,
        url: &str,
        part: &Path,
        resume_from: u64,
        cancel: &AtomicBool,
        on_bytes: &mut dyn FnMut(u64),
    ) -> std::result::Result<u64, DownloadError> {
        let _ = resume_from;
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let data = self.get(url).map_err(DownloadError::Failed)?;
        std::fs::write(part, &data).map_err(|e| {
            DownloadError::Failed(FetchError::Other(format!("{}: {e}", part.display())))
        })?;
        on_bytes(data.len() as u64);
        Ok(data.len() as u64)
    }
}

/// How hard to try, and how much to take.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Tries for one file (the first and the retries).
    pub attempts: u32,
    /// The wait before the first retry; each later one waits twice as long.
    pub first_wait: Duration,
    /// The most bytes one file may have, by the server's size.
    pub most_file_bytes: u64,
    /// The most bytes all the files together may have.
    pub most_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            attempts: 3,
            first_wait: Duration::from_secs(3),
            // A 1-degree Copernicus tile is 30 to 50 MB, a 3-degree WorldCover tile about 100 MB.
            most_file_bytes: 600_000_000,
            most_total_bytes: 1_000_000_000,
        }
    }
}

fn io_err(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.display().to_string(),
        source,
    }
}

/// Waits `wait`, in short slices so a cancel is heard. Returns false if cancelled.
fn pause(wait: Duration, cancel: &AtomicBool) -> bool {
    let step = Duration::from_millis(50);
    let mut left = wait;
    while !left.is_zero() {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let d = left.min(step);
        std::thread::sleep(d);
        left -= d;
    }
    !cancel.load(Ordering::Relaxed)
}

/// The SHA-256 and length of a file, read in pieces.
pub fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut f = std::fs::File::open(path).map_err(|e| io_err(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf).map_err(|e| io_err(path, e))?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((h.finalize().iter().map(|b| format!("{b:02x}")).collect(), n))
}

fn cancelled(done: usize, of: usize) -> Error {
    Error::Invalid(format!(
        "cancelled after {done} of {of} files; what was fetched is kept"
    ))
}

/// Downloads what the user approved into `cache`, as [`crate::place::fetch::fetch`] does, but
/// streamed to disk, cancellable inside a file, resumable, retried and capped by `limits`.
/// `progress` hears each file start, its bytes as they arrive, and its finish.
pub fn fetch_files(
    approved: &Approved,
    cache: &Path,
    transport: &dyn FileTransport,
    cancel: &AtomicBool,
    limits: &Limits,
    mut progress: impl FnMut(Progress<'_>),
) -> Result<Vec<Fetched>> {
    let items = approved.items();
    let of = items.len();
    let mut total = 0u64;
    for item in items {
        if let Size::Known(n) = item.size {
            if n > limits.most_file_bytes {
                return Err(Error::Invalid(format!(
                    "{} is {}, more than the {} Logos takes in one file",
                    item.file_name,
                    human_bytes(n),
                    human_bytes(limits.most_file_bytes)
                )));
            }
            total += n;
        }
    }
    if total > limits.most_total_bytes {
        return Err(Error::Invalid(format!(
            "this would download {}, more than the {} Logos takes at once; pick a smaller area",
            human_bytes(total),
            human_bytes(limits.most_total_bytes)
        )));
    }
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled(out.len(), of));
        }
        progress(Progress::Starting { index, of, item });
        let fetched = fetch_one(item, cache, transport, cancel, limits, |ev| match ev {
            Ev::Bytes(done, total) => progress(Progress::Bytes {
                index,
                of,
                item,
                done,
                total,
            }),
            Ev::Waiting {
                wait_s,
                try_n,
                reason,
            } => progress(Progress::Waiting {
                index,
                of,
                item,
                wait_s,
                try_n,
                reason,
            }),
        })
        .map_err(|e| match e {
            One::Cancelled => cancelled(out.len(), of),
            One::Failed(e) => e,
        })?;
        progress(Progress::Done {
            index,
            of,
            fetched: &fetched,
        });
        out.push(fetched);
    }
    Ok(out)
}

/// What a file's download reports while it runs.
enum Ev {
    Bytes(u64, Option<u64>),
    Waiting {
        wait_s: u32,
        try_n: u32,
        reason: String,
    },
}

enum One {
    Cancelled,
    Failed(Error),
}

impl From<Error> for One {
    fn from(e: Error) -> One {
        One::Failed(e)
    }
}

fn fetch_one(
    item: &PlannedItem,
    cache: &Path,
    transport: &dyn FileTransport,
    cancel: &AtomicBool,
    limits: &Limits,
    on_event: impl FnMut(Ev),
) -> std::result::Result<Fetched, One> {
    let on_event = std::cell::RefCell::new(on_event);
    let dir = cache.join(source_dir(item.source));
    let path = dir.join(&item.file_name);
    let expected = match item.size {
        Size::Known(n) => Some(n),
        Size::Unknown => None,
    };
    let make = |path: &Path, from_cache: bool| -> Result<Fetched> {
        let (sha256, bytes) = hash_file(path)?;
        Ok(Fetched {
            source: item.source,
            url: item.url.clone(),
            file_name: item.file_name.clone(),
            path: path.to_path_buf(),
            bytes,
            sha256,
            from_cache,
            // When it was downloaded, not now: a cached file is from an earlier run.
            fetched_unix: modified_unix(path).unwrap_or_else(now_unix),
        })
    };
    // A whole file already in the cache is used when its size is the one the server gave (a
    // query's answer, whose size is unknown, when it is not empty: its name holds the hash).
    if let Ok(meta) = std::fs::metadata(&path) {
        let keep = match expected {
            Some(n) => meta.len() == n,
            None => matches!(item.request, Request::Post { .. }) && meta.len() > 0,
        };
        if keep {
            return Ok(make(&path, true)?);
        }
    }
    std::fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;

    if let Request::Post { form } = &item.request {
        // A query answer is small and has no range: one request, held in memory.
        let data = retry(limits, cancel, &on_event, || {
            transport
                .post(&item.url, form, sources::USER_AGENT)
                .map_err(DownloadError::Failed)
        })?;
        write_whole(&dir, &path, &data)?;
        (on_event.borrow_mut())(Ev::Bytes(data.len() as u64, Some(data.len() as u64)));
        return Ok(make(&path, false)?);
    }

    let part = path.with_extension("part");
    retry(limits, cancel, &on_event, || {
        let have = std::fs::metadata(&part).map_or(0, |m| m.len());
        let have = match expected {
            // A part file that is too long, or already whole, is not a basis to resume from.
            Some(n) if have >= n => {
                let _ = std::fs::remove_file(&part);
                0
            }
            _ => have,
        };
        let len = transport.get_to_file(&item.url, &part, have, cancel, &mut |done| {
            (on_event.borrow_mut())(Ev::Bytes(done, expected));
        })?;
        if let Some(n) = expected
            && len != n
        {
            let _ = std::fs::remove_file(&part);
            return Err(DownloadError::Failed(FetchError::Other(format!(
                "expected {n} bytes, got {len}"
            ))));
        }
        let on_disk = std::fs::metadata(&part).map_or(0, |m| m.len());
        if on_disk != len {
            let _ = std::fs::remove_file(&part);
            return Err(DownloadError::Failed(FetchError::Other(format!(
                "the file on disk has {on_disk} bytes, the transfer said {len}"
            ))));
        }
        Ok(())
    })?;
    std::fs::rename(&part, &path).map_err(|e| io_err(&path, e))?;
    Ok(make(&path, false)?)
}

/// Runs `attempt` up to `limits.attempts` times, waiting longer between tries. A file the server
/// does not have is not retried.
fn retry<T>(
    limits: &Limits,
    cancel: &AtomicBool,
    on_event: &std::cell::RefCell<impl FnMut(Ev)>,
    mut attempt: impl FnMut() -> std::result::Result<T, DownloadError>,
) -> std::result::Result<T, One> {
    let mut wait = limits.first_wait;
    let mut tried = 0;
    loop {
        tried += 1;
        match attempt() {
            Ok(v) => return Ok(v),
            Err(DownloadError::Cancelled) => return Err(One::Cancelled),
            Err(DownloadError::Failed(FetchError::NotFound)) => {
                return Err(One::Failed(Error::Invalid(
                    "the server has no such file".into(),
                )));
            }
            // Any other failure (a dropped connection, a busy server) is tried again.
            Err(DownloadError::Failed(e)) => {
                let m = e.to_string();
                if tried >= limits.attempts.max(1) {
                    return Err(One::Failed(Error::Invalid(format!(
                        "{m} (tried {tried} time{})",
                        if tried == 1 { "" } else { "s" }
                    ))));
                }
                (on_event.borrow_mut())(Ev::Waiting {
                    wait_s: wait.as_secs() as u32,
                    try_n: tried + 1,
                    reason: m,
                });
                if !pause(wait, cancel) {
                    return Err(One::Cancelled);
                }
                wait *= 2;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use crate::place::fetch::fake::Fixtures;
    use std::cell::RefCell;
    use std::io::Write;

    impl FileTransport for Fixtures {}

    /// A streaming transport over in-memory files, with the failures a test needs: it can drop
    /// the connection after `drop_after` bytes the first `drops` times, honors a resume
    /// offset, delivers in `chunk` pieces, and can set the cancel flag after a number of chunks.
    pub struct Streaming {
        pub files: Fixtures,
        pub chunk: usize,
        pub drops: RefCell<u32>,
        pub drop_after: usize,
        /// Set `cancel` once this many chunks have been written (0: never).
        pub cancel_after_chunks: usize,
        pub resumes: RefCell<Vec<u64>>,
        pub supports_range: bool,
    }

    impl Streaming {
        pub fn new(files: Fixtures) -> Streaming {
            Streaming {
                files,
                chunk: 100,
                drops: RefCell::new(0),
                drop_after: usize::MAX,
                cancel_after_chunks: 0,
                resumes: RefCell::new(Vec::new()),
                supports_range: true,
            }
        }
    }

    impl Transport for Streaming {
        fn head(&self, url: &str) -> std::result::Result<Option<u64>, FetchError> {
            self.files.head(url)
        }
        fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
            self.files.get(url)
        }
        fn post(
            &self,
            url: &str,
            form: &str,
            ua: &str,
        ) -> std::result::Result<Vec<u8>, FetchError> {
            self.files.post(url, form, ua)
        }
    }

    impl FileTransport for Streaming {
        fn get_to_file(
            &self,
            url: &str,
            part: &Path,
            resume_from: u64,
            cancel: &AtomicBool,
            on_bytes: &mut dyn FnMut(u64),
        ) -> std::result::Result<u64, DownloadError> {
            let data = self
                .files
                .files
                .get(url)
                .ok_or(DownloadError::Failed(FetchError::NotFound))?;
            self.resumes.borrow_mut().push(resume_from);
            let start = if self.supports_range {
                resume_from as usize
            } else {
                0
            };
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(start == 0)
                .append(start > 0)
                .open(part)
                .map_err(|e| DownloadError::Failed(FetchError::Other(e.to_string())))?;
            let mut at = start;
            let mut chunks = 0;
            while at < data.len() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DownloadError::Cancelled);
                }
                let end = (at + self.chunk).min(data.len());
                f.write_all(&data[at..end]).unwrap();
                at = end;
                chunks += 1;
                on_bytes(at as u64);
                if self.cancel_after_chunks > 0 && chunks == self.cancel_after_chunks {
                    cancel.store(true, Ordering::Relaxed);
                }
                if at >= self.drop_after && *self.drops.borrow() > 0 {
                    *self.drops.borrow_mut() -= 1;
                    return Err(DownloadError::Failed(FetchError::Other(
                        "connection reset".into(),
                    )));
                }
            }
            Ok(at as u64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Streaming;
    use super::*;
    use crate::Envelope;
    use crate::place::fetch::{self, Want, fake::Fixtures};
    use crate::place::sources::SourceId;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("logos-geo-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn dem_only() -> Want {
        Want {
            elevation: true,
            land_cover: false,
            waterways: false,
            roads: false,
            lakes: false,
        }
    }

    /// Two tiles of known content.
    fn world() -> (Fixtures, Envelope, Vec<Vec<u8>>) {
        let bbox = Envelope::new(-0.45, 0.15, 38.6, 38.8);
        let mut f = Fixtures::default();
        let mut contents = Vec::new();
        for (i, t) in sources::dem_tiles_for(SourceId::CopernicusDemGlo30, bbox)
            .into_iter()
            .enumerate()
        {
            let bytes: Vec<u8> = (0..1000).map(|k| ((k * 7 + i * 31) % 251) as u8).collect();
            f.files.insert(t.url, bytes.clone());
            contents.push(bytes);
        }
        (f, bbox, contents)
    }

    fn lim() -> Limits {
        Limits {
            attempts: 3,
            first_wait: Duration::ZERO,
            ..Limits::default()
        }
    }

    #[test]
    fn files_stream_to_disk_with_their_hashes_and_byte_progress() {
        let (f, bbox, contents) = world();
        let s = Streaming::new(f);
        let plan = fetch::plan(bbox, dem_only(), &s).unwrap();
        let cache = temp("stream");
        let approved = plan.approve(&plan.sources());
        let mut last = Vec::new();
        let got = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |p| {
                if let Progress::Bytes { done, total, .. } = p {
                    last.push((done, total));
                }
            },
        )
        .unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].sha256, fetch::sha256_hex(&contents[0]));
        assert!(!got[0].from_cache && got[0].bytes == 1000);
        assert!(last.contains(&(1000, Some(1000))));
        assert!(last.iter().any(|&(d, _)| d == 100), "pieces are reported");
        assert!(!got[0].path.with_extension("part").exists());
        let again = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |_| {},
        )
        .unwrap();
        assert!(again.iter().all(|f| f.from_cache));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_cancel_inside_a_file_keeps_its_part_and_the_next_fetch_resumes_it() {
        let (f, bbox, contents) = world();
        let mut s = Streaming::new(f);
        s.cancel_after_chunks = 3;
        let plan = fetch::plan(bbox, dem_only(), &s).unwrap();
        let cache = temp("resume");
        let approved = plan.approve(&plan.sources());
        let cancel = AtomicBool::new(false);
        let err = fetch_files(&approved, &cache, &s, &cancel, &lim(), |_| {}).unwrap_err();
        assert!(err.to_string().contains("cancelled after 0 of 2"), "{err}");
        let part = cache
            .join("copernicus-dem-glo30")
            .join(&approved.items()[0].file_name)
            .with_extension("part");
        assert_eq!(std::fs::metadata(&part).unwrap().len(), 300);
        // Again, with no cancel: the transport is asked for the rest from byte 300.
        s.cancel_after_chunks = 0;
        let got = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |_| {},
        )
        .unwrap();
        assert_eq!(s.resumes.borrow().as_slice(), &[0, 300, 0]);
        assert_eq!(got[0].sha256, fetch::sha256_hex(&contents[0]));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_dropped_connection_is_retried_and_resumed_not_started_over() {
        let (f, bbox, contents) = world();
        let mut s = Streaming::new(f);
        s.drop_after = 400;
        *s.drops.borrow_mut() = 1;
        let plan = fetch::plan(bbox, dem_only(), &s).unwrap();
        let cache = temp("retry");
        let approved = plan.approve(&plan.sources());
        let mut waits = Vec::new();
        let got = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |p| {
                if let Progress::Waiting { try_n, reason, .. } = p {
                    waits.push((try_n, reason));
                }
            },
        )
        .unwrap();
        assert_eq!(waits, vec![(2, "connection reset".to_string())]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].sha256, fetch::sha256_hex(&contents[0]));
        assert_eq!(s.resumes.borrow()[..2], [0, 400]);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_transport_without_ranges_starts_over_and_still_gets_a_whole_file() {
        let (f, bbox, contents) = world();
        let mut s = Streaming::new(f);
        s.supports_range = false;
        s.drop_after = 400;
        *s.drops.borrow_mut() = 1;
        let plan = fetch::plan(bbox, dem_only(), &s).unwrap();
        let cache = temp("norange");
        let approved = plan.approve(&plan.sources());
        let got = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |_| {},
        )
        .unwrap();
        assert_eq!(got[0].sha256, fetch::sha256_hex(&contents[0]));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn giving_up_says_how_many_tries_and_leaves_no_whole_file() {
        let (f, bbox, _) = world();
        let mut s = Streaming::new(f);
        s.drop_after = 200;
        *s.drops.borrow_mut() = 99;
        let plan = fetch::plan(bbox, dem_only(), &s).unwrap();
        let cache = temp("giveup");
        let approved = plan.approve(&plan.sources());
        let err = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |_| {},
        )
        .unwrap_err();
        assert!(err.to_string().contains("tried 3 times"), "{err}");
        assert!(err.to_string().contains("connection reset"), "{err}");
        let done = std::fs::read_dir(cache.join("copernicus-dem-glo30"))
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "tif"))
            .count();
        assert_eq!(done, 0);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_wrong_size_is_refused_and_the_part_is_thrown_away() {
        let (mut f, bbox, _) = world();
        let plan = fetch::plan(bbox, dem_only(), &f).unwrap();
        let first = plan.items[0].url.clone();
        f.files.insert(first, vec![9; 999]);
        let s = Streaming::new(f);
        let cache = temp("size");
        let approved = plan.approve(&plan.sources());
        let err = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &lim(),
            |_| {},
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("expected 1000 bytes, got 999"),
            "{err}"
        );
        let parts = std::fs::read_dir(cache.join("copernicus-dem-glo30"))
            .unwrap()
            .flatten()
            .count();
        assert_eq!(parts, 0);
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn the_size_caps_refuse_before_anything_is_requested() {
        let (f, bbox, _) = world();
        let s = Streaming::new(f);
        let plan = fetch::plan(bbox, dem_only(), &s).unwrap();
        let approved = plan.approve(&plan.sources());
        let cache = temp("caps");
        let small = Limits {
            most_total_bytes: 1500,
            ..lim()
        };
        let err = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &small,
            |_| {},
        )
        .unwrap_err();
        assert!(err.to_string().contains("more than the"), "{err}");
        let tiny = Limits {
            most_file_bytes: 999,
            ..lim()
        };
        let err = fetch_files(
            &approved,
            &cache,
            &s,
            &AtomicBool::new(false),
            &tiny,
            |_| {},
        )
        .unwrap_err();
        assert!(err.to_string().contains("in one file"), "{err}");
        assert!(s.files.gets.borrow().is_empty() && s.resumes.borrow().is_empty());
        assert!(!cache.exists());
    }
}
