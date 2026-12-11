//! `logos export`.

use std::path::PathBuf;

use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};
use logos_capabilities::export::{
    Exported, compile_in_netlogo, export_nlogox, targets, write_export,
};

pub const USAGE: &str = "\
  logos export MODEL OUT.nlogox [--dry-run] [--force] [--no-compile]

  export         write MODEL as a .nlogox file for NetLogo, with the files it needs (such as
                 logos-time.nls) next to it and its Logos features in a block at the end of the
                 code, which `logos import` restores; the report of what was translated,
                 carried or disabled is shown first
    --dry-run      show the report and the files, and write nothing
    --force        replace files that already exist with other content
    --no-compile   don't compile the export in NetLogo 7.0.4 (it is compiled when NetLogo
                   and the bridge are found)
";

const NETLOGO_VERSION: &str = "7.0.4";

/// Compiles the export in NetLogo 7.0.4 through the bridge, when both are found.
fn compile(exported: &mut Exported) {
    let Some(home) = find_netlogo_home(NETLOGO_VERSION) else {
        exported.report.compile = "not compiled: NetLogo 7.0.4 was not found".into();
        return;
    };
    let Some(jar) = crate::check::bridge_jar() else {
        exported.report.compile = "not compiled: the bridge jar was not found".into();
        return;
    };
    let bridge = match Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)) {
        Ok(b) => b,
        Err(e) => {
            exported.report.compile = format!("not compiled: the bridge didn't start: {e}");
            return;
        }
    };
    compile_in_netlogo(exported, &format!("NetLogo {NETLOGO_VERSION}"), &|model| {
        let r = bridge.open(model).map_err(|e| e.to_string())?;
        let _ = bridge.dispose(r.workspace);
        Ok(r)
    });
    let _ = bridge.shutdown();
}

/// What the person is told before anything is written.
pub fn report(exported: &Exported) -> String {
    let mut out = format!("{}\n", exported.report.summary);
    for f in &exported.report.translated_features {
        out.push_str(&format!("  translated: {f}\n"));
    }
    for f in &exported.report.carried_features {
        out.push_str(&format!("  carried: {f}\n"));
    }
    for f in &exported.report.disabled_features {
        out.push_str(&format!("  disabled: {f}\n"));
    }
    out.push_str(&format!("  NetLogo: {}\n", exported.report.compile));
    for e in &exported.report.compile_errors {
        out.push_str(&format!("    {e}\n"));
    }
    out
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut dry_run = false;
    let mut force = false;
    let mut compile_too = true;
    let mut paths = Vec::new();
    for a in args {
        match *a {
            "--dry-run" => dry_run = true,
            "--force" => force = true,
            "--no-compile" => compile_too = false,
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n\n{USAGE}")),
            s => paths.push(PathBuf::from(s)),
        }
    }
    let [model, out] = paths.as_slice() else {
        return Err(format!("usage:\n{USAGE}"));
    };
    if !model.is_file() {
        return Err(format!("{} not found", model.display()));
    }
    let mut exported = export_nlogox(model, &|p| std::fs::read_to_string(p).ok())
        .map_err(|e| e.message.clone())?;
    if compile_too {
        compile(&mut exported);
    }
    print!("{}", report(&exported));
    let targets = targets(&exported, out)?;
    if dry_run {
        for t in &targets {
            println!(
                "would write {}{}",
                t.path.display(),
                if t.conflict {
                    " (replacing other content)"
                } else {
                    ""
                }
            );
        }
        return Ok(());
    }
    let written =
        write_export(&exported, out, force).map_err(|e| format!("{e}; use --force to replace"))?;
    for p in written {
        println!("wrote {}", p.display());
    }
    Ok(())
}
