//! `cargo xtask release-build [--] COMMAND...`: runs a command that builds something to publish
//! (`cargo build`, `tauri build`) so that nothing it makes holds a path of the computer that
//! built it. Panic messages, debug information and C code's `__FILE__` would otherwise name the
//! user's home folder, where the source, cargo's downloaded packages and the toolchain live.
//!
//! The command gets:
//!
//! - rustc's `--remap-path-prefix` for each of those folders, added to any flags already in
//!   `CARGO_ENCODED_RUSTFLAGS` or `RUSTFLAGS`;
//! - the same for the C and C++ compilers (`-ffile-prefix-map`, or MSVC's `/d1trimfile`);
//! - `LOGOS_PACKAGED=1`, which leaves out of the programs the source folder they would otherwise
//!   keep to find files in a checkout (`env!` strings, which no remapping reaches).
//!
//! `cargo xtask check-package` fails on a package that still holds such a path.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

/// The folders of this computer and the name each gets in what is built.
struct Folders {
    home: PathBuf,
    cargo: PathBuf,
    rustup: PathBuf,
    source: PathBuf,
    target: PathBuf,
}

impl Folders {
    fn here(source: &Path) -> Result<Folders> {
        let home = std::env::home_dir().context("this user has no home folder")?;
        let cwd = std::env::current_dir()?;
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let folder = |name: &str, default: PathBuf| {
            var(name).map_or(default, |v| cwd.join(PathBuf::from(v)))
        };
        Ok(Folders {
            cargo: folder("CARGO_HOME", home.join(".cargo")),
            rustup: folder("RUSTUP_HOME", home.join(".rustup")),
            target: folder("CARGO_TARGET_DIR", source.join("target")),
            source: source.to_path_buf(),
            home,
        })
    }

    /// `(folder, its name in the build)`, shorter folders first: both compilers take the last
    /// mapping that fits, so a folder inside another gets its own name.
    fn maps(&self) -> Vec<(String, &'static str)> {
        let mut maps: Vec<(String, &'static str)> = [
            (&self.home, "/home"),
            (&self.cargo, "/cargo"),
            (&self.rustup, "/rustup"),
            (&self.source, "/logos"),
            (&self.target, "/target"),
        ]
        .into_iter()
        .map(|(from, to)| (from.to_string_lossy().into_owned(), to))
        .collect();
        maps.sort_by_key(|(from, _)| from.len());
        maps
    }
}

/// The value of `CARGO_ENCODED_RUSTFLAGS`: the flags there are, then one remapping per folder.
/// Cargo separates them by a unit separator, so a folder may have a space in its name.
fn rustflags(encoded: Option<&str>, plain: Option<&str>, maps: &[(String, &str)]) -> String {
    let mut flags: Vec<String> = match encoded {
        Some(e) => e.split('\x1f').map(str::to_owned).collect(),
        None => plain
            .unwrap_or("")
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
    };
    flags.retain(|f| !f.is_empty());
    flags.extend(
        maps.iter()
            .map(|(from, to)| format!("--remap-path-prefix={from}={to}")),
    );
    flags.join("\x1f")
}

/// The C compiler flags there are, then one remapping per folder; and whether they have to be
/// read as a shell would (`CC_SHELL_ESCAPED_FLAGS`) because a folder has a space in its name.
fn cflags(existing: Option<&str>, maps: &[(String, &str)], msvc: bool) -> (String, bool) {
    let spaced = maps.iter().any(|(from, _)| from.contains(' '));
    let mut flags: Vec<String> = existing.into_iter().map(str::to_owned).collect();
    for (from, to) in maps {
        let flag = if msvc {
            // MSVC only cuts a prefix off; it gives it no other name.
            format!("/d1trimfile:{from}\\")
        } else {
            format!("-ffile-prefix-map={from}={to}")
        };
        flags.push(if spaced { format!("'{flag}'") } else { flag });
    }
    (flags.join(" "), spaced)
}

/// Sets what keeps the paths out on `command`.
fn prepare(command: &mut Command, folders: &Folders) {
    let maps = folders.maps();
    let var = |name: &str| std::env::var(name).ok();
    command.env(
        "CARGO_ENCODED_RUSTFLAGS",
        rustflags(
            var("CARGO_ENCODED_RUSTFLAGS").as_deref(),
            var("RUSTFLAGS").as_deref(),
            &maps,
        ),
    );
    command.env("LOGOS_PACKAGED", "1");
    // On Windows the MSVC flags are set for the Windows target alone: the web engine's C code,
    // if any, is compiled by clang, which does not know them.
    let names: &[&str] = if cfg!(windows) {
        &[
            "CFLAGS_x86_64_pc_windows_msvc",
            "CXXFLAGS_x86_64_pc_windows_msvc",
        ]
    } else {
        &["CFLAGS", "CXXFLAGS"]
    };
    for name in names {
        let (flags, spaced) = cflags(var(name).as_deref(), &maps, cfg!(windows));
        command.env(name, flags);
        if spaced {
            command.env("CC_SHELL_ESCAPED_FLAGS", "1");
        }
    }
}

pub fn run(root: &Path, args: &[&str]) -> Result<bool> {
    let args = args.strip_prefix(&["--"]).unwrap_or(args);
    let (program, rest) = args
        .split_first()
        .context("usage: cargo xtask release-build [--] COMMAND...")?;
    let folders = Folders::here(root)?;
    let start = |program: &str| {
        let mut command = Command::new(program);
        command.args(rest);
        prepare(&mut command, &folders);
        command.status()
    };
    let status = match start(program) {
        // npm installs `tauri` on Windows as `tauri.cmd`, which is not found by its bare name.
        Err(e) if cfg!(windows) && e.kind() == ErrorKind::NotFound => {
            start(&format!("{program}.cmd"))
        }
        status => status,
    }
    .with_context(|| format!("starting {program}"))?;
    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(home: &str) -> Folders {
        Folders {
            home: home.into(),
            cargo: format!("{home}/.cargo").into(),
            rustup: format!("{home}/.rustup").into(),
            source: format!("{home}/work/src").into(),
            target: format!("{home}/work/src/target").into(),
        }
    }

    #[test]
    fn a_folder_inside_another_is_mapped_after_it() {
        let maps = folders("/srv/a").maps();
        let at = |to| maps.iter().position(|(_, t)| *t == to).unwrap();
        assert_eq!(at("/home"), 0);
        assert!(at("/logos") < at("/target"));
    }

    #[test]
    fn flags_keep_what_was_there() {
        let maps = folders("/srv/a").maps();
        let got = rustflags(None, Some("-Cdebuginfo=0  -Dwarnings"), &maps);
        let got: Vec<&str> = got.split('\x1f').collect();
        assert_eq!(got[..2], ["-Cdebuginfo=0", "-Dwarnings"]);
        assert_eq!(got[2], "--remap-path-prefix=/srv/a=/home");
        assert_eq!(got.len(), 7);
        // Flags already in cargo's own variable win over RUSTFLAGS, as in cargo.
        let got = rustflags(Some("--cfg\x1fx"), Some("-Dwarnings"), &[]);
        assert_eq!(got, "--cfg\x1fx");
    }

    #[test]
    fn c_flags_are_quoted_only_for_a_space() {
        let (flags, spaced) = cflags(Some("-O2"), &folders("/srv/a").maps(), false);
        assert!(flags.starts_with("-O2 -ffile-prefix-map=/srv/a=/home "));
        assert!(!spaced);
        let (flags, spaced) = cflags(None, &folders("/srv/a b").maps(), false);
        assert!(flags.starts_with("'-ffile-prefix-map=/srv/a b=/home' "));
        assert!(spaced);
        let (flags, _) = cflags(None, &[(r"D:\a".to_owned(), "/home")], true);
        assert_eq!(flags, r"/d1trimfile:D:\a\");
    }
}
