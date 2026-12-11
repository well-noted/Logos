//! Export to NetLogo, restoring an exported model's Logos features, and Model > Add continuous
//! time.
//!
//! All work on the open model's text (unsaved edits included). The export shows its report
//! before anything is written; restoring and adding continuous time are each one edit of the
//! model's code, undone with the editor's Undo.

use std::path::{Path, PathBuf};

use logos_capabilities::export::{self as x, Target};
use logos_nlogox::Nlogox;
use logos_project::carry::{self, Restore};
use serde::Serialize;

use crate::session::{AppError, AppResult, Sessions};
use crate::state::{CoreState, blocking};

/// What the export would do, for the dialog shown before the file is chosen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub summary: String,
    pub translated: Vec<String>,
    pub carried: Vec<String>,
    pub disabled: Vec<String>,
    /// "not compiled", or what NetLogo said when it compiled the export.
    pub compile: String,
    pub compile_errors: Vec<String>,
    /// The files that go beside the `.nlogox`, by name.
    pub files: Vec<String>,
    /// Where the save dialog starts.
    pub suggested: PathBuf,
}

fn exported(sessions: &Sessions, id: u64) -> AppResult<(PathBuf, x::Exported)> {
    let path = sessions.get(id)?.path.clone();
    let e = x::export_nlogox(&path, &|p| {
        sessions
            .text_of(p)
            .or_else(|| std::fs::read_to_string(p).ok())
    })
    .map_err(|e| AppError::new(e.message))?;
    Ok((path, e))
}

pub fn preview(sessions: &Sessions, id: u64) -> AppResult<Preview> {
    let (path, mut e) = exported(sessions, id)?;
    // NetLogo compiles the export when it is installed; the report says "not compiled"
    // otherwise.
    if let Ok(bridge) = sessions.netlogo_bridge() {
        x::compile_in_netlogo(&mut e, "NetLogo", &|model| {
            let r = bridge.open(model).map_err(|e| e.to_string())?;
            let _ = bridge.dispose(r.workspace);
            Ok(r)
        });
    }
    let stem = path
        .file_stem()
        .map_or_else(|| "model".to_owned(), |s| s.to_string_lossy().into_owned());
    Ok(Preview {
        summary: e.report.summary,
        translated: e.report.translated_features,
        carried: e.report.carried_features,
        disabled: e.report.disabled_features,
        compile: e.report.compile,
        compile_errors: e.report.compile_errors,
        files: e.files.iter().map(|f| f.name.clone()).collect(),
        suggested: path.with_file_name(format!("{stem}-netlogo.nlogox")),
    })
}

/// Which files the export would write to `out` and whether any holds other content.
pub fn targets(sessions: &Sessions, id: u64, out: &Path) -> AppResult<Vec<Target>> {
    let (path, e) = exported(sessions, id)?;
    refuse_own_file(&path, out)?;
    x::targets(&e, out).map_err(AppError::new)
}

fn refuse_own_file(model: &Path, out: &Path) -> AppResult<()> {
    if logos_lsp::program::normalize(model) == logos_lsp::program::normalize(out) {
        return Err(AppError::new(
            "Choose another file: the export would replace the model itself.",
        ));
    }
    Ok(())
}

/// Writes the export; returns the files written, the `.nlogox` first.
pub fn write(sessions: &Sessions, id: u64, out: &Path, overwrite: bool) -> AppResult<Vec<PathBuf>> {
    let (path, e) = exported(sessions, id)?;
    refuse_own_file(&path, out)?;
    x::write_export(&e, out, overwrite).map_err(AppError::new)
}

/// What opening an exported model in Logos would restore, for the question asked after it opens.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    /// The Logos features the export's block lists.
    pub features: Vec<String>,
    /// One line per thing restored or left as it is.
    pub notes: Vec<String>,
    pub files: Vec<Restore>,
}

fn import_plan(sessions: &Sessions, id: u64) -> AppResult<(PathBuf, carry::ImportPlan)> {
    let path = sessions.get(id)?.path.clone();
    let text = sessions
        .text_of(&path)
        .ok_or_else(|| AppError::new("the model is not open"))?;
    let code = Nlogox::parse(text)
        .map_err(|e| AppError::new(e.to_string()))?
        .code()
        .map_err(|e| AppError::new(e.to_string()))?;
    let plan = carry::plan_import(&path, &code, &|p| {
        sessions
            .text_of(p)
            .or_else(|| std::fs::read_to_string(p).ok())
    });
    Ok((path, plan))
}

/// What restoring would do, or `None` when the model holds nothing an export put there.
pub fn restore_preview(sessions: &Sessions, id: u64) -> AppResult<Option<ImportPreview>> {
    let (_, plan) = import_plan(sessions, id)?;
    if plan.notes.is_empty() {
        return Ok(None);
    }
    Ok(Some(ImportPreview {
        features: plan.features,
        notes: plan.notes,
        files: plan.files,
    }))
}

/// Restores the Logos features: writes the carried files that aren't there and puts the code
/// back as one undo step (the files stay when it is undone). Returns the files written.
pub fn restore(sessions: &Sessions, id: u64) -> AppResult<Vec<PathBuf>> {
    let (path, plan) = import_plan(sessions, id)?;
    let written = carry::write_restored(&path, &plan).map_err(AppError::new)?;
    if plan.code_changed || !plan.widgets.is_empty() {
        sessions.edit_as(id, "user", &mut |m| {
            if plan.code_changed {
                m.set_code(&plan.code).map_err(|e| e.to_string())?;
            }
            // The interface and experiment fields the export replaced with stand-ins.
            carry::restore_widgets(m, &plan.widgets);
            Ok("Restored the Logos features of a model exported to NetLogo".to_owned())
        })?;
    }
    Ok(written)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeAdded {
    /// True if `logos-time.nls` was written to the model's folder (false: it was there).
    pub file_written: bool,
    /// True if `__includes` was changed (false: it named the file already).
    pub include_added: bool,
}

/// Adds `logos-time.nls` to the model's folder and to `__includes`, the include as one undo
/// step.
pub fn add_time(sessions: &Sessions, id: u64) -> AppResult<TimeAdded> {
    let path = sessions.get(id)?.path.clone();
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_written = x::write_time_file(dir).map_err(AppError::new)?;
    let mut include_added = false;
    sessions.edit_as(id, "user", &mut |m| {
        let code = m.code().map_err(|e| e.to_string())?;
        let new = x::with_continuous_time(&code);
        if new == code {
            return Ok("Continuous time was already included".to_owned());
        }
        m.set_code(&new).map_err(|e| e.to_string())?;
        include_added = true;
        Ok("Added continuous time (logos-time.nls)".to_owned())
    })?;
    Ok(TimeAdded {
        file_written,
        include_added,
    })
}

#[tauri::command]
pub async fn export_preview(core: CoreState<'_>, id: u64) -> AppResult<Preview> {
    let core = core.inner().clone();
    blocking(move || preview(&*core.sessions()?, id)).await
}

#[tauri::command]
pub async fn export_targets(core: CoreState<'_>, id: u64, out: PathBuf) -> AppResult<Vec<Target>> {
    let core = core.inner().clone();
    blocking(move || targets(&*core.sessions()?, id, &out)).await
}

#[tauri::command]
pub async fn export_write(
    core: CoreState<'_>,
    id: u64,
    out: PathBuf,
    overwrite: bool,
) -> AppResult<Vec<PathBuf>> {
    let core = core.inner().clone();
    blocking(move || write(&*core.sessions()?, id, &out, overwrite)).await
}

#[tauri::command]
pub async fn import_preview(core: CoreState<'_>, id: u64) -> AppResult<Option<ImportPreview>> {
    let core = core.inner().clone();
    blocking(move || restore_preview(&*core.sessions()?, id)).await
}

#[tauri::command]
pub async fn import_restore(core: CoreState<'_>, id: u64) -> AppResult<Vec<PathBuf>> {
    let core = core.inner().clone();
    blocking(move || restore(&*core.sessions()?, id)).await
}

#[tauri::command]
pub async fn model_add_time(core: CoreState<'_>, id: u64) -> AppResult<TimeAdded> {
    let core = core.inner().clone();
    blocking(move || add_time(&*core.sessions()?, id)).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use logos_lsp::program::{FileKey, Program, normalize};
    use logos_project::EngineKind;
    use serde_json::Value as Json;

    use super::*;
    use crate::session::{ChooseEngine, Emit, StartNetLogo};

    fn refused(model: &str, out: &str) -> bool {
        refuse_own_file(Path::new(model), Path::new(out)).is_err()
    }

    #[test]
    fn the_model_itself_is_not_a_target() {
        assert!(refused("a/m.nlogox", "a/./m.nlogox"));
        assert!(!refused("a/m.nlogox", "a/m-netlogo.nlogox"));
    }

    const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">
  <code><![CDATA[globals [ n ]
to setup
  clear-all
  reset-ticks
end
to go
  tick
end
]]></code>
  <widgets>
    <view x=\"0\" y=\"0\" width=\"100\" height=\"100\" patchSize=\"5.0\" minPxcor=\"-1\" maxPxcor=\"1\" minPycor=\"-1\" maxPycor=\"1\" wrappingAllowedX=\"true\" wrappingAllowedY=\"true\"></view>
  </widgets>
  <info></info>
</model>
";

    /// The app's sessions on the native engine, with no NetLogo (the mock engine of these tests).
    fn sessions() -> Arc<Sessions> {
        let native = Arc::new(logos_native_bridge::start().expect("the native bridge"));
        let emit: Emit = Arc::new(|_: &str, _: Json| {});
        let choose: ChooseEngine = Arc::new(|_: &Path| EngineKind::Native);
        let start_netlogo: StartNetLogo = Arc::new(|| Err("NetLogo isn't installed".into()));
        Sessions::new(native, None, choose, start_netlogo, emit)
    }

    #[test]
    fn export_shows_its_report_and_continuous_time_is_one_undoable_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, MODEL).unwrap();
        let sessions = sessions();
        let id = sessions.open(&path).unwrap().id;

        // A model with no native-only features: nothing to translate, no file beside it.
        let p = preview(&sessions, id).unwrap();
        assert!(p.summary.contains("no native-only"), "{}", p.summary);
        assert!(p.files.is_empty() && p.translated.is_empty());
        assert_eq!(p.suggested, dir.path().join("m-netlogo.nlogox"));

        let added = add_time(&sessions, id).unwrap();
        assert!(added.file_written && added.include_added);
        assert!(dir.path().join("logos-time.nls").is_file());
        let text = sessions.text_of(&path).unwrap();
        assert!(text.contains("__includes [ \"logos-time.nls\" ]"), "{text}");

        // The Code tab's completion lists the file's procedures.
        let read = |k: &FileKey| match k {
            FileKey::Path(p) => sessions
                .text_of(p)
                .or_else(|| std::fs::read_to_string(p).ok()),
            _ => None,
        };
        let program = Program::build(FileKey::Path(normalize(&path)), &read, &|e| {
            e.is_empty().then(logos_syntax::builtin::language)
        });
        assert_eq!(program.members.len(), 2);
        let code = &program.members[0].view.code;
        let at = code.find("to go").unwrap()
            + "to go
  "
            .len();
        let labels: Vec<String> = program
            .analysis
            .completions(0, at)
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert!(labels.iter().any(|l| l == "schedule-in"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "run-until"), "{labels:?}");

        // The export gives the file and says continuous time was translated.
        let p = preview(&sessions, id).unwrap();
        assert_eq!(p.files, ["logos-time.nls"]);
        assert_eq!(p.translated.len(), 1);
        let out = dir.path().join("out").join("m.nlogox");
        assert!(targets(&sessions, id, &path).is_err());
        let written = write(&sessions, id, &out, false).unwrap();
        assert_eq!(written.len(), 2);
        assert!(dir.path().join("out").join("logos-time.nls").is_file());

        // Adding it again changes nothing; one Undo takes the include out.
        let again = add_time(&sessions, id).unwrap();
        assert!(!again.file_written && !again.include_added);
        sessions.undo_redo(id, false).unwrap();
        let text = sessions.text_of(&path).unwrap();
        assert!(!text.contains("logos-time.nls"), "{text}");
        sessions.close(id).unwrap();
    }

    #[test]
    fn an_exported_model_offers_its_features_back_as_one_undoable_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, MODEL).unwrap();
        std::fs::write(
            dir.path().join("m.flow.json"),
            "{ \"format\": \"logos-flow\", \"version\": 1 }\n",
        )
        .unwrap();
        let sessions = sessions();
        let id = sessions.open(&path).unwrap().id;
        assert!(restore_preview(&sessions, id).unwrap().is_none());
        let p = preview(&sessions, id).unwrap();
        assert_eq!(p.compile, "not compiled");
        assert!(
            p.carried.iter().any(|c| c.contains("m.flow.json")),
            "{:?}",
            p.carried
        );
        let out = dir.path().join("out").join("n.nlogox");
        write(&sessions, id, &out, false).unwrap();
        sessions.close(id).unwrap();

        let id = sessions.open(&out).unwrap().id;
        let offer = restore_preview(&sessions, id).unwrap().expect("an offer");
        assert_eq!(offer.features, ["diagram"]);
        assert!(
            offer.notes.iter().any(|n| n == "n.flow.json: restored"),
            "{:?}",
            offer.notes
        );
        let written = restore(&sessions, id).unwrap();
        assert_eq!(written, [dir.path().join("out").join("n.flow.json")]);
        let text = sessions.text_of(&out).unwrap();
        assert!(!text.contains("@logos:block"), "{text}");
        assert!(restore_preview(&sessions, id).unwrap().is_none());
        // Undo puts the block back in the code; the restored file stays.
        sessions.undo_redo(id, false).unwrap();
        assert!(sessions.text_of(&out).unwrap().contains("@logos:block"));
        assert!(dir.path().join("out").join("n.flow.json").is_file());
        sessions.close(id).unwrap();
    }

    #[test]
    fn the_interface_background_is_one_undoable_edit_that_needs_no_apply() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, MODEL).unwrap();
        let sessions = sessions();
        let id = sessions.open(&path).unwrap().id;
        let code = |sessions: &Sessions| {
            Nlogox::parse(sessions.text_of(&path).unwrap())
                .unwrap()
                .code()
                .unwrap()
        };
        let before = code(&sessions);

        sessions.set_background(id, Some("#1A3A5A")).unwrap();
        let after = code(&sessions);
        assert_eq!(
            logos_project::background::parse(&after).as_deref(),
            Some("#1a3a5a")
        );
        assert!(after.starts_with(&before), "{after}");
        // A comment the compiler ignores: nothing to Apply.
        assert!(!sessions.get(id).unwrap().code_changed_since_apply());

        // Changing it keeps one line; clearing takes it off; each is a step Undo takes back.
        sessions.set_background(id, Some("#ffeedd")).unwrap();
        assert_eq!(code(&sessions).matches("@interface-background").count(), 1);
        sessions.set_background(id, None).unwrap();
        assert_eq!(logos_project::background::parse(&code(&sessions)), None);
        sessions.undo_redo(id, false).unwrap();
        assert_eq!(
            logos_project::background::parse(&code(&sessions)).as_deref(),
            Some("#ffeedd")
        );
        sessions.undo_redo(id, false).unwrap();
        assert_eq!(
            logos_project::background::parse(&code(&sessions)).as_deref(),
            Some("#1a3a5a")
        );
        sessions.undo_redo(id, false).unwrap();
        assert_eq!(code(&sessions), before);

        // Not a color: refused, the code untouched.
        assert!(sessions.set_background(id, Some("blue")).is_err());
        assert_eq!(code(&sessions), before);
        sessions.close(id).unwrap();
    }
}
