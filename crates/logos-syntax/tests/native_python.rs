//! `tools/native_blocks.py`, which the example builders use to write native blocks, writes the
//! blocks `src/native.rs` reads, and reads them as it does. Skipped when no Python is found.

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_syntax::native::{block, view};

fn tool() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/native_blocks.py")
}

fn python(args: &[&str]) -> Option<String> {
    for exe in ["python", "python3", "py"] {
        if let Ok(out) = Command::new(exe).arg(tool()).args(args).output() {
            if out.status.success() {
                return Some(String::from_utf8(out.stdout).unwrap());
            }
            panic!("{exe}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
    None
}

#[test]
fn python_writes_the_blocks_rust_writes_and_reads_the_files_it_makes() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let p = dir.path().join(name);
        std::fs::write(&p, text).unwrap();
        p.display().to_string()
    };
    let native = "landscape:wind-step (list 1 2)\n\nlet é landscape:last-wind";
    let plain = "; plain\nwind-erosion 1 2";
    let (n, p) = (write("n.txt", native), write("p.txt", plain));
    let Some(py) = python(&["block", "landscape", &n, &p]) else {
        eprintln!("no Python on this machine: skipped");
        return;
    };
    assert_eq!(py, block("landscape", native, plain));

    // A file made from two versions: Rust's view is the native version, Python's plain view is
    // the plain one.
    let plain_file = "extensions [ csv ]\nglobals [ a ]\n\nto go\n  step-plain\n  show a\nend\n";
    let native_file =
        "extensions [ csv landscape ]\nglobals [ a ]\n\nto go\n  landscape:step\n  show a\nend\n";
    let (pf, nf) = (
        write("plain.nls", plain_file),
        write("native.nls", native_file),
    );
    let dual = python(&["dual", "landscape", &pf, &nf]).unwrap();
    let df = write("dual.nls", &dual);
    let compiled = |text: &str| {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(view(&dual).blocks.iter().all(|b| b.native));
    assert_eq!(compiled(&view(&dual).code), compiled(native_file));
    assert_eq!(
        compiled(&python(&["native", &df]).unwrap()),
        compiled(native_file)
    );
    assert_eq!(
        compiled(&python(&["plain", &df]).unwrap()),
        compiled(plain_file)
    );
    // What NetLogo sees (comments dropped) is the plain file; the parser agrees it has no error.
    assert!(logos_syntax::parse(&dual).errors.is_empty());
}
