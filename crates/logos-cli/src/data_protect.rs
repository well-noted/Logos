//! `logos data protect`: a shareable derivative of a protected data file (`logos-protect`).

use std::path::{Path, PathBuf};

use logos_protect::constants::PSEUDONYM_KEY_PATH;

pub const USAGE: &str =
    "  logos data protect FILE --dictionary TOML [--out FOLDER] [--project FOLDER]

  data protect   make FILE's shareable derivative: the columns its dictionary marks with a
                 `transform` are dropped, coarsened to a grid, pseudonymized or aggregated,
                 and FILE.derived.csv with FILE.derived.dictionary.toml are written to FOLDER
                 (default: FILE's folder, or its parent when FILE is in data/private). FILE
                 is only read. Pseudonyms use the key in the project's data/private (made on
                 first use); the project is the nearest folder above FILE with a logos.toml,
                 or --project
";

/// The nearest folder at or above `start` with a project file.
fn find_project(start: &Path) -> Option<PathBuf> {
    let mut dir = start.canonicalize().ok()?;
    loop {
        if dir.join(logos_project::PROJECT_FILE).is_file() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn under_private(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n == "private")
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut file: Option<&str> = None;
    let mut dictionary: Option<&str> = None;
    let mut out: Option<&str> = None;
    let mut project: Option<&str> = None;
    let mut it = args.iter();
    while let Some(&a) = it.next() {
        let mut take = |name: &str| {
            it.next()
                .copied()
                .ok_or_else(|| format!("{name} needs a value\n\n{USAGE}"))
        };
        match a {
            "--dictionary" => dictionary = Some(take("--dictionary")?),
            "--out" => out = Some(take("--out")?),
            "--project" => project = Some(take("--project")?),
            "--help" | "-h" => {
                print!("{USAGE}");
                return Ok(());
            }
            s if s.starts_with('-') => return Err(format!("unknown option {s}\n\n{USAGE}")),
            s if file.is_none() => file = Some(s),
            _ => return Err(format!("one data file at a time\n\n{USAGE}")),
        }
    }
    let file = Path::new(file.ok_or_else(|| format!("which data file?\n\n{USAGE}"))?);
    let dictionary =
        Path::new(dictionary.ok_or_else(|| format!("--dictionary is required\n\n{USAGE}"))?);
    let source_dir = file
        .parent()
        .map(|p| {
            if p.as_os_str().is_empty() {
                Path::new(".")
            } else {
                p
            }
        })
        .unwrap_or(Path::new("."));
    // In full, so that a bare file name run from inside data/private is seen to be there.
    let full = std::path::absolute(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let out_dir = match out {
        Some(o) => PathBuf::from(o),
        None => match full.parent() {
            Some(dir) if under_private(&full) => dir.parent().unwrap_or(dir).to_path_buf(),
            _ => source_dir.to_path_buf(),
        },
    };
    let project_dir = match project {
        Some(p) => Some(PathBuf::from(p)),
        None => find_project(source_dir),
    };
    let key_path = project_dir.map(|p| p.join(PSEUDONYM_KEY_PATH));
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let written =
        logos_protect::protect_file(file, dictionary, &out_dir, key_path.as_deref(), &date)
            .map_err(|e| e.to_string())?;
    let d = &written.derived;
    println!("wrote {}", written.data.display());
    println!("wrote {}", written.dictionary.display());
    println!(
        "class {}, {} rows, {} transforms",
        d.class.as_str(),
        d.table.rows.len(),
        d.transforms.len()
    );
    if d.suppressed_cells > 0 {
        println!(
            "suppressed {} groups ({} rows) under min_cell",
            d.suppressed_cells, d.suppressed_rows
        );
    }
    if d.class != logos_protect::Class::Public {
        println!(
            "note: the derived file is still `{}`: a kept column has that class",
            d.class.as_str()
        );
    }
    if !under_private(file) {
        println!(
            "note: {} is not in a data/private folder; move it there so exports and packages \
             leave it out",
            file.display()
        );
    }
    Ok(())
}
