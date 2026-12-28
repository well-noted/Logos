//! `logos export-page`.

use std::path::PathBuf;

use logos_bridge_client::resource_dirs_near;
use logos_export::{Template, find_walkthrough, page, read_model, read_walkthrough};

pub const USAGE: &str = "\
  logos export-page MODEL[=TITLE]... --out PAGE.html [--title TITLE] [--series] [--template DIR]
                    [--walkthroughs] [--walkthrough FILE.lgw]...

  export-page    write the models as one web page that runs them in a browser, offline, with
                 nothing installed: the interface, the Info tab and the code, with the same
                 numbers as Logos for the same seed. Several models make a series, with a picker;
                 each model's file goes in as written, with its included files and Info pictures
    --out          the page to write
    --title        the series' title (a single model's is its own)
    --series       show the picker even for one model
    --walkthroughs   give each model the walkthrough beside it (the *.lgw in its folder that
                   names its file, or the only one there), which the page runs as Logos does
    --walkthrough  give a walkthrough to the model whose file it names (else the model in its
                   folder); may be given once for each model
    --template     the page template's folder (the app's dist/web); by default LOGOS_WEB_TEMPLATE,
                   then the installed program's `web` folder, then the source tree's app/dist/web
";

/// The page template: from the folder given, else where [`Template::installed`] looks.
fn template(given: Option<&str>) -> Result<Template, String> {
    match given {
        Some(dir) => Template::from_dir(dir.as_ref()).map_err(|e| format!("{e} (looked in {dir})")),
        None => {
            let exe = std::env::current_exe().unwrap_or_default();
            Template::installed(&resource_dirs_near(&exe))
        }
    }
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut models: Vec<(PathBuf, Option<String>)> = Vec::new();
    let (mut out, mut title, mut series, mut template_dir) = (None, None, false, None);
    let (mut beside, mut named) = (false, Vec::<PathBuf>::new());
    let mut i = 0;
    while i < args.len() {
        let value = |i: usize| {
            args.get(i + 1)
                .copied()
                .ok_or_else(|| format!("{} needs a value\n\n{USAGE}", args[i]))
        };
        match args[i] {
            "--out" => {
                out = Some(value(i)?);
                i += 1;
            }
            "--title" => {
                title = Some(value(i)?);
                i += 1;
            }
            "--template" => {
                template_dir = Some(value(i)?);
                i += 1;
            }
            "--series" => series = true,
            "--walkthroughs" => beside = true,
            "--walkthrough" => {
                named.push(PathBuf::from(value(i)?));
                i += 1;
            }
            a if a.starts_with("--") => return Err(format!("unknown option {a}\n\n{USAGE}")),
            a => {
                let (path, own) = match a.split_once('=') {
                    Some((p, t)) if !t.is_empty() => (p, Some(t.to_owned())),
                    _ => (a, None),
                };
                models.push((PathBuf::from(path), own));
            }
        }
        i += 1;
    }
    let out = out.ok_or_else(|| format!("--out is needed\n\n{USAGE}"))?;
    if models.is_empty() {
        return Err(format!("no model given\n\n{USAGE}"));
    }
    let template = template(template_dir)?;
    let mut read = Vec::new();
    for (path, own) in &models {
        let (m, missing) = read_model(path, own.as_deref())?;
        for what in missing {
            eprintln!("logos: warning: {}: left out {what}", path.display());
        }
        read.push(m);
    }
    // Walkthroughs: those named, each to the model whose file it names (else the one in its
    // folder), then, with --walkthroughs, the one beside each model that has none yet.
    let mut given: Vec<Option<PathBuf>> = vec![None; models.len()];
    for w in &named {
        let text = std::fs::read_to_string(w).map_err(|e| format!("{}: {e}", w.display()))?;
        let file_name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned());
        let at = models
            .iter()
            .position(|(p, _)| file_name(p).is_some_and(|n| text.contains(&n)))
            .or_else(|| models.iter().position(|(p, _)| p.parent() == w.parent()))
            .ok_or_else(|| format!("{} names none of the models", w.display()))?;
        given[at] = Some(w.clone());
    }
    if beside {
        for (i, (path, _)) in models.iter().enumerate() {
            if given[i].is_none() {
                given[i] = find_walkthrough(path);
            }
        }
    }
    for (m, w) in read.iter_mut().zip(&given) {
        let Some(w) = w else { continue };
        let (walk, missing) = read_walkthrough(w)?;
        for what in missing {
            eprintln!("logos: {}: left out {what}", w.display());
        }
        m.walkthrough = Some(walk);
    }
    let title = title.map_or_else(|| read[0].title.clone(), str::to_owned);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let html = page(&template, &read, &title, series, &today, "Logos")?;
    std::fs::write(out, &html).map_err(|e| format!("{out}: {e}"))?;
    let shown: Vec<String> = read
        .iter()
        .map(|m| match &m.walkthrough {
            Some(w) => format!("{} (walkthrough {})", m.title, w.name),
            None => m.title.clone(),
        })
        .collect();
    println!(
        "wrote {out} ({:.1} MB): {}",
        html.len() as f64 / 1e6,
        shown.join(", ")
    );
    Ok(())
}
