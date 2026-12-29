//! Repository automation. Run with `cargo xtask <command>`.
//!
//! See docs/repo-layout.md for the full list of commands.

mod conformance;
mod corpus;
mod encoding;
mod engine_interface;
mod extra_commands;
mod license_texts;
mod licenses;
mod netlogo;
mod release_build;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};

use corpus::{Manifest, Roots, Source, Status};

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  corpus list               list corpus models and collections
  corpus verify [--all]     check every available corpus file against its hash
                            (--all: also fail when NetLogo or a download is missing)
  corpus fetch              download `url` models into corpus/.cache, then verify
  conformance record [--seeds-only] [--out DIR] [--only ID]...
                            open each model in corpus/conformance.toml in NetLogo through
                            the bridge and record its world, the random number sequences
                            and the primitive table (default DIR:
                            corpus/reference/conformance)
  conformance report [--out FILE]
                            run every conformance model on the native engine against its
                            recording (no NetLogo needed) and write the per-model report
                            (default FILE: docs/conformance-report.md)
  native-coverage [--out FILE] [--only TEXT]... [--timeout SECONDS] [--jobs N]
                            open every Models Library model on the native engine, run its
                            setup and up to 100 iterations of its go, and write the ranked
                            report (default FILE: docs/native-coverage.md; needs NetLogo
                            7.0.4 installed, and its bridge for the extensions' primitives)
  native-speed [--only TEXT]... [--budget SECONDS] [--json FILE] [--resume] [--before FILE]
               [--out FILE] [--native-only] [--profile]
                            time the native engine against NetLogo 7.0.4 model by model and
                            write the table into docs/native-coverage.md (its own section;
                            --out writes it alone); --profile builds the engine with its
                            profiler and writes where each model's time goes instead
  licenses [--check]        the dependency part of THIRD-PARTY-NOTICES.md and the license
                            bundle THIRD-PARTY-LICENSES.txt (every package's license text),
                            from cargo metadata and app/package-lock.json; --check fails on
                            a licence that is not allowed, a package with no text, or a file
                            out of date
  release-build [--] COMMAND...
                            run a release build command (cargo, tauri) with this computer's
                            folders rewritten, so the programs carry no path of it
  check-encoding            find text saved with the wrong encoding (UTF-8 read as
                            Windows-1252) and byte-order marks in tracked files
  check-engine-interface    fail, naming the method, when protocol/PROTOCOL.md, the Engine
                            trait or the bridge sources have a method that
                            docs/engine-interface.md has no row for
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Returns Ok(false) when the command ran but found problems.
fn run(args: &[String]) -> Result<bool> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Some(result) = extra_commands::run(&repo_root(), &args) {
        return result;
    }
    match args.as_slice() {
        ["corpus", "list"] => corpus_list(),
        ["corpus", "verify"] => corpus_verify(false),
        ["corpus", "verify", "--all"] => corpus_verify(true),
        ["corpus", "fetch"] => corpus_fetch(),
        ["conformance", "record", rest @ ..] => conformance_record(rest),
        ["conformance", "report", rest @ ..] => conformance_report(rest),
        ["native-coverage", rest @ ..] => native_coverage(rest),
        ["native-speed", rest @ ..] => native_speed(rest),
        ["licenses", rest @ ..] => licenses::run(rest),
        ["release-build", rest @ ..] => release_build::run(&repo_root(), rest),
        ["check-encoding"] => {
            let problems = encoding::check(&repo_root())?;
            for p in &problems {
                println!("{}:{}: {}", p.path.display(), p.line, p.what);
            }
            if problems.is_empty() {
                println!("No mis-encoded text.");
            }
            Ok(problems.is_empty())
        }
        ["check-engine-interface"] => {
            let problems = engine_interface::check(&repo_root())?;
            for p in &problems {
                println!("{p}");
            }
            if problems.is_empty() {
                println!("docs/engine-interface.md has a row for every method.");
            }
            Ok(problems.is_empty())
        }
        ["help"] | ["--help"] | ["-h"] | [] => {
            print!("{USAGE}{}", extra_commands::usage());
            Ok(true)
        }
        _ => bail!("unknown command `{}`\n\n{USAGE}", args.join(" ")),
    }
}

fn repo_root() -> PathBuf {
    // crates/xtask -> repository root
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask lives two levels below the repository root")
        .to_path_buf()
}

fn load() -> Result<(Manifest, Roots)> {
    let corpus_dir = repo_root().join("corpus");
    let manifest = Manifest::load(&corpus_dir.join("manifest.toml"))?;
    let roots = Roots {
        corpus_dir,
        netlogo_home: Box::new(netlogo::find_home),
    };
    Ok((manifest, roots))
}

fn source_name(s: Source) -> &'static str {
    match s {
        Source::Repo => "repo",
        Source::NetlogoInstall => "netlogo-install",
        Source::Url => "url",
    }
}

fn corpus_list() -> Result<bool> {
    let (manifest, roots) = load()?;
    println!("models:");
    for m in &manifest.models {
        let tags = if m.tags.is_empty() {
            String::new()
        } else {
            format!("  [{}]", m.tags.join(", "))
        };
        println!(
            "  {:<32} {:<3} {:<16} {}{}",
            m.id,
            m.set,
            source_name(m.source),
            m.path,
            tags
        );
        println!("  {:<32} license: {}", "", m.license);
        if let Some(notes) = &m.notes {
            println!("  {:<32} {notes}", "");
        }
    }
    println!("collections:");
    for c in &manifest.collections {
        let count = match roots.collection_files(c) {
            Ok(files) => format!("{} files", files.len()),
            Err(reason) => format!("unavailable: {reason}"),
        };
        println!(
            "  {:<32} {:<3} NetLogo {} {}/ *.{{{}}}  ({count})",
            c.id,
            c.set,
            c.netlogo,
            c.root,
            c.extensions.join(",")
        );
        println!("  {:<32} license: {}", "", c.license);
        if let Some(notes) = &c.notes {
            println!("  {:<32} {notes}", "");
        }
    }
    Ok(true)
}

/// Prints one line per model. Returns whether everything required passed.
fn report(manifest: &Manifest, roots: &Roots, require_all: bool, fetch: bool) -> Result<bool> {
    let mut ok = true;
    for m in &manifest.models {
        let status = if fetch {
            corpus::fetch_model(roots, m)?
        } else {
            corpus::check_model(roots, m)?
        };
        let line = match &status {
            Status::Ok => "ok".to_owned(),
            Status::Missing => {
                if m.source == Source::Url && !require_all {
                    "not downloaded (run `cargo xtask corpus fetch`)".to_owned()
                } else {
                    ok = false;
                    "MISSING".to_owned()
                }
            }
            Status::HashMismatch { actual } => {
                ok = false;
                format!("HASH MISMATCH (found {actual})")
            }
            Status::Unavailable(reason) => {
                if require_all {
                    ok = false;
                }
                format!("skipped: {reason}")
            }
        };
        println!("  {:<32} {line}", m.id);
    }
    Ok(ok)
}

fn corpus_verify(require_all: bool) -> Result<bool> {
    let (manifest, roots) = load()?;
    let ok = report(&manifest, &roots, require_all, false)?;
    println!(
        "{}",
        if ok {
            "corpus ok"
        } else {
            "corpus has problems"
        }
    );
    Ok(ok)
}

fn conformance_record(args: &[&str]) -> Result<bool> {
    let mut opts = conformance::Options {
        out_dir: repo_root().join("corpus/reference/conformance"),
        seeds_only: false,
        only: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        if arg == "--seeds-only" {
            opts.seeds_only = true;
            continue;
        }
        match (arg, args.next()) {
            ("--out", Some(&dir)) => opts.out_dir = PathBuf::from(dir),
            ("--only", Some(&id)) => opts.only.push(id.to_owned()),
            _ => bail!(
                "usage: cargo xtask conformance record [--seeds-only] [--out DIR] [--only ID]..."
            ),
        }
    }
    let (manifest, roots) = load()?;
    let config = conformance::Config::load(&repo_root().join("corpus/conformance.toml"))?;
    config.check_against(&manifest)?;
    let bridge_config = conformance::bridge_config(&repo_root(), &config.netlogo)?;
    let bridge = logos_bridge_client::Bridge::spawn(&bridge_config)?;
    let ok = conformance::record(&bridge, &config, &manifest, &roots, &opts);
    let _ = bridge.shutdown();
    let ok = ok?;
    println!("{}", if ok { "recorded" } else { "some models failed" });
    Ok(ok)
}

fn conformance_report(args: &[&str]) -> Result<bool> {
    let mut out = repo_root().join("docs/conformance-report.md");
    match args {
        [] => {}
        ["--out", file] => out = PathBuf::from(file),
        _ => bail!("usage: cargo xtask conformance report [--out FILE]"),
    }
    let out = std::path::absolute(out)?;
    let status = std::process::Command::new("cargo")
        .args([
            "test",
            "--release",
            "-p",
            "logos-engine-native",
            "--test",
            "conformance",
            "conformance_report",
            "--",
            "--ignored",
        ])
        .env("LOGOS_CONFORMANCE_REPORT", &out)
        .current_dir(repo_root())
        .status()?;
    if !status.success() {
        bail!("the conformance report could not be made");
    }
    let report = std::fs::read_to_string(&out)?;
    let ok = report.contains("**Exact gate: passed.**");
    println!("wrote {}", out.display());
    println!(
        "{}",
        if ok {
            "every model matches"
        } else {
            "some models differ"
        }
    );
    Ok(ok)
}

/// The Models Library sweep: the `coverage` example of `logos-native-bridge`,
/// built in release mode, since the engine is slow in a debug build.
fn native_coverage(args: &[&str]) -> Result<bool> {
    let root = repo_root();
    let mut args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    if !args.iter().any(|a| a == "--out") {
        args.push("--out".into());
        args.push(root.join("docs/native-coverage.md").display().to_string());
    }
    let status = std::process::Command::new("cargo")
        .args([
            "run",
            "--release",
            "--quiet",
            "-p",
            "logos-native-bridge",
            "--example",
            "coverage",
            "--",
        ])
        .args(&args)
        .current_dir(&root)
        .status()?;
    Ok(status.success())
}

/// The speed table: the `speed` example of `logos-native-bridge`, in release mode,
/// with the engine's profiler for `--profile`.
fn native_speed(args: &[&str]) -> Result<bool> {
    let root = repo_root();
    let mut args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let profile = args.iter().any(|a| a == "--profile");
    if !profile && !args.iter().any(|a| a == "--out" || a == "--into") {
        args.push("--into".into());
        args.push(root.join("docs/native-coverage.md").display().to_string());
    }
    if !args.iter().any(|a| a == "--commit") {
        let head = std::process::Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .current_dir(&root)
            .output()?;
        args.push("--commit".into());
        args.push(String::from_utf8_lossy(&head.stdout).trim().to_owned());
    }
    let mut cargo = std::process::Command::new("cargo");
    cargo.args([
        "run",
        "--release",
        "--quiet",
        "-p",
        "logos-native-bridge",
        "--example",
        "speed",
    ]);
    if profile {
        cargo.args(["--features", "profile"]);
    }
    let status = cargo.arg("--").args(&args).current_dir(&root).status()?;
    Ok(status.success())
}

fn corpus_fetch() -> Result<bool> {
    let (manifest, roots) = load()?;
    let ok = report(&manifest, &roots, false, true)?;
    println!(
        "{}",
        if ok {
            "corpus ok"
        } else {
            "corpus has problems"
        }
    );
    Ok(ok)
}
