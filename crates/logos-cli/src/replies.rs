//! `logos replies`: a recorded experiment's language model replies as one file, and back
//! (the format is `docs/replies-format.md`).

use std::path::{Path, PathBuf};

use logos_experiment::replies;

pub const USAGE: &str =
    "  logos replies export RESULTS [--out FILE] [--folder] [--with-model] [--license ID|none]
            [--author \"NAME[, ORCID]\"]... [--save-authors]
  logos replies import FILE [FOLDER] [--out DIR] [--unpack] [--replay] [--workers N]
  logos replies show FILE

  replies export write the language model replies recorded in the results folder RESULTS
                 (made with logos run --record-llm) to one file, with what a replay needs:
                 the model's and input files' SHA-256, each run's seed, settings and
                 measurements, and every call, which holds no keys. The file is also an
                 RO-Crate (ro-crate-metadata.json), for Zenodo, journals and repositories
    --out FILE       the file (default: RESULTS.replies.zip next to the results folder)
    --folder         write the same files into a folder instead (default: RESULTS.replies),
                     for a package whose own RO-Crate describes them; import and show read
                     either
    --with-model     put the model and its input files in the file too, so it replays on
                     its own; their own license travels with them
    --license ID     the replies' license: an SPDX id (CC-BY-4.0 is suggested) or a URL;
                     none leaves them unlicensed, the default. Asked when run in a terminal
    --author A       an author, with an ORCID iD after a comma if there is one; repeat for
                     each. Without it, the project's [[authors]] in logos.toml, else asked
                     when run in a terminal
    --save-authors   also write the authors given into logos.toml
  replies import check that the model and input files in FOLDER (default: the current
                 folder) are the ones recorded, saying what differs if not, and write a
                 results folder there that logos run --replay runs, with no keys or network
    --out DIR        the results folder (default: FOLDER/results/EXPERIMENT-imported-DATE)
    --unpack         first write the model and input files the file holds into FOLDER,
                     which must not have them (for a file exported with --with-model)
    --replay         replay it at once (with --workers N)
  replies show   what a file (or folder) of replies holds";

pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        ["export", rest @ ..] => export(rest),
        ["import", rest @ ..] => import(rest),
        ["show", file] => show(Path::new(file)),
        _ => Err(format!("usage:\n{USAGE}")),
    }
}

/// `Name` or `Name, ORCID`.
fn author(text: &str) -> Result<replies::Person, String> {
    let (name, orcid) = match text.rsplit_once(',') {
        Some((n, o)) if logos_project::is_orcid(o.trim()) => (n, Some(o.trim().to_owned())),
        Some((_, o)) if o.trim().len() == 19 && o.trim().chars().nth(4) == Some('-') => {
            return Err(format!(
                "{} isn't an ORCID iD (its check digit is wrong)",
                o.trim()
            ));
        }
        _ => (text, None),
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("an author needs a name: {text:?}"));
    }
    Ok(replies::Person {
        name: name.to_owned(),
        orcid,
    })
}

fn ask(question: &str) -> String {
    use std::io::Write;
    print!("{question}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line.trim().to_owned()
}

fn export(args: &[&str]) -> Result<(), String> {
    use std::io::IsTerminal;
    let mut results = None;
    let mut out = None;
    let mut license: Option<Option<String>> = None;
    let mut authors = Vec::new();
    let mut save_authors = false;
    let mut options = replies::ExportOptions::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a file")?)),
            "--with-model" => options.with_model = true,
            "--folder" => options.folder = true,
            "--license" => {
                let l = it
                    .next()
                    .ok_or("--license needs an SPDX id, a URL or none")?;
                license = Some((!l.eq_ignore_ascii_case("none")).then(|| (*l).to_owned()));
            }
            "--author" => authors.push(author(it.next().ok_or("--author needs a name")?)?),
            "--save-authors" => save_authors = true,
            x if x.starts_with("--") => return Err(format!("unknown option {x}")),
            x if results.is_none() => results = Some(PathBuf::from(x)),
            x => return Err(format!("unexpected argument {x}")),
        }
    }
    let results = results.ok_or_else(|| format!("which results folder?\n{USAGE}"))?;
    let results = std::path::absolute(&results).map_err(|e| e.to_string())?;
    let out = out.unwrap_or_else(|| {
        let name = results
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "experiment".into());
        if options.folder {
            results.with_file_name(format!("{name}.replies"))
        } else {
            results.with_file_name(format!("{name}.{}", replies::EXTENSION))
        }
    });
    let interactive = std::io::stdin().is_terminal();
    let mut project = logos_experiment::results::ResultsDir::open(&results)
        .ok()
        .and_then(|r| logos_project::Project::open(&r.meta.project).ok());
    // The project's secrets are removed too, wherever they would appear.
    if let Some(p) = &project
        && let Ok(env) = crate::run::secret_env(p)
    {
        options.secrets = env.into_iter().map(|(k, v)| (k, v.0)).collect();
    }

    // The license: none unless one is chosen; CC-BY-4.0 is suggested.
    options.license = match license {
        Some(l) => l,
        None if interactive => {
            let l = ask(&format!(
                "License for the replies: {} is suggested; type it, another SPDX id or a URL, \
                 or press Enter to leave them unlicensed: ",
                replies::SUGGESTED_LICENSE
            ));
            (!l.is_empty() && !l.eq_ignore_ascii_case("none")).then_some(l)
        }
        None => None,
    };

    // The authors: given, else the project's, else asked.
    let from_project: Vec<replies::Person> = match &project {
        Some(p) => p
            .authors()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|a| replies::Person {
                name: a.name,
                orcid: a.orcid,
            })
            .collect(),
        None => Vec::new(),
    };
    let mut asked = false;
    if authors.is_empty() {
        authors = from_project;
    }
    if authors.is_empty() && interactive {
        println!(
            "The project names no authors ([[authors]] in logos.toml). Type one per line, with \
             an ORCID iD after a comma if there is one (Ada Lovelace, 0000-0002-1825-0097); an \
             empty line ends the list."
        );
        loop {
            let line = ask("Author: ");
            if line.is_empty() {
                break;
            }
            match author(&line) {
                Ok(a) => authors.push(a),
                Err(e) => println!("{e}"),
            }
        }
        asked = !authors.is_empty();
    }
    if asked {
        save_authors |= ask("Save these authors to logos.toml? [y/N] ").eq_ignore_ascii_case("y");
    }
    if save_authors && !authors.is_empty() {
        match &mut project {
            Some(p) => {
                let list: Vec<logos_project::Author> = authors
                    .iter()
                    .map(|a| logos_project::Author {
                        name: a.name.clone(),
                        orcid: a.orcid.clone(),
                    })
                    .collect();
                p.set_authors(&list).map_err(|e| e.to_string())?;
                p.save().map_err(|e| e.to_string())?;
                println!(
                    "Saved {} author(s) to {}.",
                    list.len(),
                    p.dir().join(logos_project::PROJECT_FILE).display()
                );
            }
            None => {
                println!("The results' folder has no logos.toml, so the authors weren't saved.")
            }
        }
    }
    options.authors = authors;

    let e = replies::export(&results, &out, &options)?;
    println!(
        "Exported the replies of {} run(s), {} call(s), to {} ({} bytes, SHA-256 {}).",
        e.runs,
        e.calls,
        e.file.display(),
        e.bytes,
        e.sha256
    );
    println!(
        "{}{}",
        match &options.license {
            Some(l) => format!("License: {l}. "),
            None => "No license: the replies are unlicensed. ".into(),
        },
        if options.authors.is_empty() {
            "No authors are named.".to_owned()
        } else {
            format!(
                "Authors: {}.",
                options
                    .authors
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        }
    );
    if options.with_model {
        println!(
            "The model and its files are in the file with their own license, which travels \
             with them: check that it lets you share them (the NetLogo Models Library's models \
             are CC BY-NC-SA)."
        );
    }
    Ok(())
}

fn import(args: &[&str]) -> Result<(), String> {
    let mut file = None;
    let mut folder = None;
    let mut out = None;
    let mut unpack = false;
    let mut replay = false;
    let mut workers = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a folder")?)),
            "--unpack" => unpack = true,
            "--replay" => replay = true,
            "--workers" => workers = Some(*it.next().ok_or("--workers needs a number")?),
            x if x.starts_with("--") => return Err(format!("unknown option {x}")),
            x if file.is_none() => file = Some(PathBuf::from(x)),
            x if folder.is_none() => folder = Some(PathBuf::from(x)),
            x => return Err(format!("unexpected argument {x}")),
        }
    }
    let file = file.ok_or_else(|| format!("which file?\n{USAGE}"))?;
    let folder = std::path::absolute(folder.unwrap_or_else(|| PathBuf::from(".")))
        .map_err(|e| e.to_string())?;
    let package = replies::open(&file)?;
    let m = &package.manifest;
    if unpack {
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let written = package.unpack_project(&folder)?;
        println!("Wrote {} file(s) into {}.", written.len(), folder.display());
    }
    let out = match out {
        Some(o) => std::path::absolute(o).map_err(|e| e.to_string())?,
        None => logos_experiment::results::unused_path(folder.join("results").join(format!(
            "{}-imported-{}",
            crate::run::folder_name(&m.experiment),
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        ))),
    };
    let dir = package.import(&folder, &out)?;
    println!(
        "The model and input files match the recording. Imported {} run(s) of {} recorded on {} {}'s {} engine into {}.",
        m.runs.len(),
        m.experiment,
        m.tool,
        m.tool_version,
        m.engine,
        dir.display()
    );
    if replay {
        let dir = dir.to_string_lossy().into_owned();
        let mut a = vec!["--replay", dir.as_str()];
        if let Some(w) = workers {
            a.extend(["--workers", w]);
        }
        return crate::run::run(&a);
    }
    println!("To replay: logos run --replay \"{}\"", dir.display());
    Ok(())
}

fn show(file: &Path) -> Result<(), String> {
    let p = replies::open(file)?;
    let m = &p.manifest;
    println!(
        "{}: the replies of experiment {} of {}, recorded on {} {}'s {} engine ({}, {}), format version {}.",
        file.display(),
        m.experiment,
        m.model,
        m.tool,
        m.tool_version,
        m.engine,
        m.engine_version,
        m.recorded,
        m.version
    );
    let calls: u64 = m.runs.iter().map(|r| r.calls).sum();
    let tokens: u64 = m
        .runs
        .iter()
        .map(|r| r.input_tokens + r.output_tokens)
        .sum();
    println!(
        "{} of {} run(s), {calls} call(s), {tokens} tokens{}.",
        m.runs.len(),
        m.run_count,
        if m.with_model {
            "; the model and input files are included"
        } else {
            ""
        }
    );
    let mut models: Vec<&str> = m
        .runs
        .iter()
        .flat_map(|r| r.models.iter().map(String::as_str))
        .collect();
    models.sort_unstable();
    models.dedup();
    println!("Models: {}", models.join(", "));
    println!(
        "License: {}. Authors: {}.",
        m.license.as_deref().unwrap_or("none (unlicensed)"),
        if m.authors.is_empty() {
            "none named".to_owned()
        } else {
            m.authors
                .iter()
                .map(|a| match &a.orcid {
                    Some(o) => format!("{} ({o})", a.name),
                    None => a.name.clone(),
                })
                .collect::<Vec<_>>()
                .join("; ")
        }
    );
    println!("Files the runs depended on:");
    for f in &m.files {
        println!(
            "  {} ({}) {}",
            f.path,
            f.role,
            f.sha256.as_deref().unwrap_or("missing")
        );
    }
    Ok(())
}
