//! `logos import`: restores the Logos features of a model exported to NetLogo.

use std::path::PathBuf;

use logos_nlogox::Nlogox;
use logos_project::carry::{plan_import, write_restored};

pub const USAGE: &str = "\
  logos import MODEL.nlogox [--dry-run]

  import         restore the Logos features of a model exported to NetLogo: the disabled code
                 comes back, the Logos block at the end of the code is taken out, and the files
                 it carries (the diagram, logos.toml, the libraries' settings) are written beside
                 the model; files already there with other content are kept
    --dry-run      show what would be restored, and write nothing
";

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut dry_run = false;
    let mut paths = Vec::new();
    for a in args {
        match *a {
            "--dry-run" => dry_run = true,
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n\n{USAGE}")),
            s => paths.push(PathBuf::from(s)),
        }
    }
    let [model] = paths.as_slice() else {
        return Err(format!("usage:\n{USAGE}"));
    };
    let text = std::fs::read_to_string(model).map_err(|e| format!("{}: {e}", model.display()))?;
    let mut nlogox = Nlogox::parse(text).map_err(|e| {
        format!(
            "{} is not a model file NetLogo 7 can read: {e}",
            model.display()
        )
    })?;
    let code = nlogox.code().map_err(|e| e.to_string())?;
    let plan = plan_import(model, &code, &|p| std::fs::read_to_string(p).ok());
    if plan.notes.is_empty() {
        println!("Nothing to restore: the model has no Logos block or disabled code.");
        return Ok(());
    }
    if !plan.features.is_empty() {
        println!("Logos features: {}", plan.features.join(", "));
    }
    for n in &plan.notes {
        println!("  {n}");
    }
    if dry_run {
        return Ok(());
    }
    for p in write_restored(model, &plan)? {
        println!("wrote {}", p.display());
    }
    if plan.code_changed || !plan.widgets.is_empty() {
        if plan.code_changed {
            nlogox.set_code(&plan.code).map_err(|e| e.to_string())?;
        }
        for note in logos_project::carry::restore_widgets(&mut nlogox, &plan.widgets) {
            println!("  {note}");
        }
        std::fs::write(model, nlogox.text()).map_err(|e| format!("{}: {e}", model.display()))?;
        println!("wrote {}", model.display());
    }
    Ok(())
}
