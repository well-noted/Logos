//! `logos publish`: a model packaged with its evidence, in
//! CoMSES's layout, as an RO-Crate, or both, and the routes to CoMSES and Zenodo. Only in a
//! build with the `llm-and-publishing` feature.

use std::path::{Path, PathBuf};

use logos_project::Project;
use logos_publish::{Built, Form, Options, package, zenodo};

pub const USAGE: &str =
    "  logos publish [FOLDER] [--form a|b|both] [--results DIR]... [--experiment NAME]...
            [--out DIR] [--github DIR [--push OWNER/NAME [--release]]]
            [--date YYYY-MM-DD]
  logos publish describe [FOLDER]
  logos publish convert PACKAGE [--out DIR]
  logos publish zenodo PACKAGE [--sandbox]
  logos publish adopt FOLDER [KEY]...

  publish        package the model in FOLDER (default: the current folder) with its
                 evidence: the model and its files, its inputs, its ODD and Info tab, the
                 chosen results with their recorded replies, an RO-Crate of the runs and every
                 file's SHA-256, and codemeta.json, CITATION.cff, .zenodo.json and LICENSE,
                 all from [publication] and [[authors]] in logos.toml. Nothing is uploaded
    --form F         a: CoMSES's layout (the default), with a checklist for uploading it;
                     b: an RO-Crate; both: one package of each
    --results DIR    a results folder to include; repeat for each
    --experiment N   the newest results of experiment N; repeat for each
    --out DIR        where the packages go (default: FOLDER/publish)
    --github DIR     also make a git repository in DIR holding the package in CoMSES's
                     layout, committed and tagged vVERSION, for CoMSES's GitHub import; no
                     remote is added and nothing is pushed unless --push is given
    --push O/N       with --github: create the PRIVATE repository O/N on GitHub with your own
                     gh login (gh auth login; Logos never sees a token) and push the branch
                     and the tag to it. It is never made public from here: do that on GitHub
    --release        with --push: also make a GitHub release of the tag with the package zip
    --date D         the release date (default: today)
  publish describe   the description the metadata files are written from, and what is
                     still missing
  publish convert    turn a package in the RO-Crate form into CoMSES's layout, for uploading
  publish zenodo     make a draft on Zenodo holding the package and its description, with
                     the token stored as ZENODO_TOKEN (logos secrets set ZENODO_TOKEN --user);
                     with --sandbox, on sandbox.zenodo.org with ZENODO_SANDBOX_TOKEN. Logos
                     never publishes it: review and publish it on Zenodo yourself";

pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        ["describe", rest @ ..] => describe(rest),
        ["convert", rest @ ..] => convert(rest),
        ["zenodo", rest @ ..] => to_zenodo(rest),
        ["adopt", rest @ ..] => adopt(rest),
        _ => publish(args),
    }
}

fn folder(arg: Option<&&str>) -> Result<PathBuf, String> {
    std::path::absolute(arg.map_or(".", |a| *a)).map_err(|e| e.to_string())
}

/// `logos publish adopt FOLDER [KEY]...`: with no KEY, lists the packages in the model's output folders the ledger does not know;
/// with keys (`packages/m-1.0.0`), records exactly those as this model's own. Nothing is recorded that is not named.
fn adopt(args: &[&str]) -> Result<(), String> {
    let Some((first, keys)) = args.split_first() else {
        return Err("logos publish adopt FOLDER [KEY]...: name the model's folder".to_owned());
    };
    let dir = folder(Some(first))?;
    if keys.is_empty() {
        let found = logos_publish::protected::adoption_candidates(&dir);
        if found.is_empty() {
            println!("No package without a ledger line in {}", dir.display());
        }
        for (key, ok) in found {
            println!(
                "{key}: {}",
                if ok {
                    "its files match its manifest"
                } else {
                    "its files do NOT match its manifest (it cannot be adopted)"
                }
            );
        }
        println!(
            "To record the ones you made yourself: logos publish adopt FOLDER KEY...  (a package from another study that you name becomes this model's own)"
        );
        return Ok(());
    }
    let keys: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
    let mut failed = false;
    for (key, result) in logos_publish::protected::adopt_own_packages(&dir, &keys) {
        match result {
            Ok(()) => println!("Recorded {key}"),
            Err(why) => {
                failed = true;
                println!("Not recorded {key}: {why}");
            }
        }
    }
    if failed {
        Err("some packages were not recorded".to_owned())
    } else {
        Ok(())
    }
}

fn describe(args: &[&str]) -> Result<(), String> {
    let dir = folder(args.first())?;
    let project = Project::open_for_publishing(&dir).map_err(|e| e.to_string())?;
    let (d, missing) = logos_publish::Description::read(&project, None)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({"description": d, "missing": missing}))
            .expect("JSON serializes")
    );
    Ok(())
}

fn report(built: &Built) {
    for p in &built.packages {
        println!(
            "Wrote {} ({} files, {} bytes): {}",
            p.dir.display(),
            p.files.len(),
            p.bytes,
            match p.layout {
                package::Layout::Comses => "CoMSES's layout",
                package::Layout::RoCrate => "an RO-Crate",
            }
        );
    }
    if let Some(c) = &built.checklist {
        println!(
            "Checklist for uploading to CoMSES: {} (start at {})",
            c.display(),
            logos_publish::checklist::COMSES_ADD_URL
        );
    }
    println!("Licenses: {}", built.licenses.sentence);
    if !built.missing.required.is_empty() {
        println!(
            "Still to choose before publishing: {}",
            built.missing.required.join(", ")
        );
    }
    for d in &built.missing.defaulted {
        println!("Not given, so used: {d}");
    }
    for w in &built.warnings {
        println!("Note: {w}");
    }
}

fn publish(args: &[&str]) -> Result<(), String> {
    let mut dir = None;
    let mut options = Options::default();
    let mut experiments = Vec::new();
    let mut out = None;
    let mut github = None;
    let mut push = None;
    let mut release = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--form" => {
                let f = it.next().ok_or("--form needs a, b or both")?;
                options.form =
                    Form::parse(f).ok_or_else(|| format!("--form takes a, b or both, not {f}"))?;
            }
            "--results" => options.results.push(
                std::path::absolute(it.next().ok_or("--results needs a folder")?)
                    .map_err(|e| e.to_string())?,
            ),
            "--experiment" => {
                experiments.push((*it.next().ok_or("--experiment needs a name")?).to_owned())
            }
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a folder")?)),
            "--github" => github = Some(PathBuf::from(it.next().ok_or("--github needs a folder")?)),
            "--push" => push = Some(*it.next().ok_or("--push needs OWNER/NAME")?),
            "--release" => release = true,
            "--date" => options.date = Some((*it.next().ok_or("--date needs a date")?).to_owned()),
            x if x.starts_with("--") => return Err(format!("unknown option {x}")),
            x if dir.is_none() => dir = Some(x),
            x => return Err(format!("unexpected argument {x}")),
        }
    }
    let plan = match (push, github.is_some()) {
        (None, _) if release => return Err("--release needs --push OWNER/NAME".into()),
        (None, _) => None,
        (Some(_), false) => return Err("--push needs --github DIR (the repository to push)".into()),
        (Some(full), true) => Some(logos_publish::push::PushPlan::parse(full, release)?),
    };
    let dir = folder(dir.as_ref())?;
    let project = Project::open(&dir).map_err(|e| e.to_string())?;
    for e in &experiments {
        let r = logos_experiment::results::newest(&dir, e).ok_or_else(|| {
            format!(
                "experiment {e} has no results in {}",
                dir.join("results").display()
            )
        })?;
        options.results.push(r);
    }
    if github.is_some() && options.form == Form::RoCrate {
        return Err("--github holds the package in CoMSES's layout: use --form a or both".into());
    }
    options.out = std::path::absolute(out.unwrap_or_else(|| dir.join("publish")))
        .map_err(|e| e.to_string())?;
    // The project's secrets are removed from recorded replies wherever they would appear.
    if let Ok(env) = crate::run::secret_env(&project) {
        options.secrets = env.into_iter().map(|(k, v)| (k, v.0)).collect();
    }
    let built = logos_publish::build(&dir, &options)?;
    report(&built);
    if let Some(repo) = github {
        let comses = built
            .packages
            .iter()
            .find(|p| p.layout == package::Layout::Comses)
            .expect("form a or both writes CoMSES's layout");
        let repo = std::path::absolute(repo).map_err(|e| e.to_string())?;
        let r = logos_publish::github::prepare(comses, &built.description, &repo, None)?;
        println!(
            "Made a git repository in {} with the tag {} ({}).{}",
            r.dir.display(),
            r.tag,
            &r.commit[..r.commit.len().min(12)],
            if plan.is_some() { "" } else { " Next:" }
        );
        // With --push the steps below are done for you, so they are listed only without it.
        if plan.is_none() {
            for (i, step) in r.next.iter().enumerate() {
                println!("  {}. {step}", i + 1);
            }
        }
        if let Some(plan) = plan {
            // The typed --push is the confirmation; say what it does as it does it.
            println!("{}", plan.confirmation(&r.tag, &r.dir));
            let done = logos_publish::push::push(
                &logos_publish::push::System,
                &r,
                comses,
                &built.description,
                &plan,
            )?;
            println!("Pushed to {} (private).", done.url);
            if let Some(u) = done.release_url {
                println!("Release: {u}");
            }
        }
    }
    Ok(())
}

fn convert(args: &[&str]) -> Result<(), String> {
    let mut package = None;
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a folder")?)),
            x if x.starts_with("--") => return Err(format!("unknown option {x}")),
            x if package.is_none() => package = Some(x),
            x => return Err(format!("unexpected argument {x}")),
        }
    }
    let package = std::path::absolute(package.ok_or_else(|| format!("which package?\n{USAGE}"))?)
        .map_err(|e| e.to_string())?;
    let out = match out {
        Some(o) => std::path::absolute(o).map_err(|e| e.to_string())?,
        None => package
            .parent()
            .map(Path::to_owned)
            .unwrap_or_else(|| package.clone()),
    };
    let built = logos_publish::convert_to_comses(&package, &out)?;
    report(&built);
    Ok(())
}

fn to_zenodo(args: &[&str]) -> Result<(), String> {
    let mut package = None;
    let mut sandbox = false;
    for a in args {
        match *a {
            "--sandbox" => sandbox = true,
            x if x.starts_with("--") => return Err(format!("unknown option {x}")),
            x if package.is_none() => package = Some(x),
            x => return Err(format!("unexpected argument {x}")),
        }
    }
    let dir = std::path::absolute(package.ok_or_else(|| format!("which package?\n{USAGE}"))?)
        .map_err(|e| e.to_string())?;
    let p = package::open(&dir)?;
    let metadata: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(logos_publish::meta::ZENODO_FILE))
            .map_err(|e| format!("{}: {e}", logos_publish::meta::ZENODO_FILE))?,
    )
    .map_err(|e| format!("{}: {e}", logos_publish::meta::ZENODO_FILE))?;
    let (base, name) = if sandbox {
        (zenodo::SANDBOX, zenodo::SANDBOX_TOKEN_SECRET)
    } else {
        (zenodo::ZENODO, zenodo::TOKEN_SECRET)
    };
    let store = crate::secrets::store()?;
    let found = logos_secrets::resolve(store.as_ref(), None, &[name.to_owned()])
        .map_err(|e| e.to_string())?;
    let Some((token, _)) = found.get(name) else {
        return Err(format!(
            "no Zenodo token: make a personal token with the deposit:write scope on {base} \
             (Account, Applications), then store it with logos secrets set {name} --user"
        ));
    };
    let zip = zenodo::zip_path(&p);
    let draft = zenodo::draft(base, token.reveal(), &p, &metadata, &zip)?;
    println!(
        "Made draft {} on {base} with {}. It is not published: review it and publish it \
         yourself at {}",
        draft.id,
        draft.files.join(", "),
        draft.html
    );
    Ok(())
}
