//! The run library's host side: keeping the run the user made (`landscape_keep_run`), listing a model's runs, reading one back for the
//! 3D tab's player, renaming, deleting, a picture, and making a run again for a changed model. The work is in
//! `logos_landscape_record::runs`; here are the checks that need the open model (saved, a known seed, ticks, not running) and the live
//! run's settings and grids.

use base64::Engine;
use logos_landscape_record::runs::{self, KeepRequest, Kept, RunData, RunEntry};

use crate::session::{AppError, AppResult, Sessions};

/// Keeps the live run of model `id` as `runs/<slug>/`, made again from the saved model with `seed` and the settings it has now.
pub fn keep_run(sessions: &Sessions, id: u64, name: &str, seed: Option<i64>) -> AppResult<Kept> {
    let s = sessions.get(id)?;
    // The run is made again from the saved file's code with the settings the run has now (each slider, switch, chooser and input box is
    // set again), so only a code change that is not saved stops it: moving a slider or flipping a switch marks the model unsaved, and
    // that must not keep a run from being kept.
    let saved_code = if s.path.is_file() {
        logos_landscape_record::code_of(&s.path).ok()
    } else {
        None
    };
    let same_code =
        saved_code.is_some_and(|c| c.replace("\r\n", "\n") == s.code().replace("\r\n", "\n"));
    if !same_code {
        return Err(AppError::new(
            "Save the model first. A kept run is made again from the saved file, and this model's code has changes that are not saved yet.",
        ));
    }
    let Some(seed) = seed else {
        return Err(AppError::new(
            "This run's seed is not known: press setup again, then run it.",
        ));
    };
    let (running, _, _) = sessions.run_state(id)?;
    if running {
        return Err(AppError::new("Pause the run first, then keep it."));
    }
    let (ticks, settings) = sessions.settings_now(id)?;
    let Some(ticks) = ticks else {
        return Err(AppError::new(
            "The run has not started: press setup, then run it.",
        ));
    };
    if !(ticks >= 0.0 && ticks.fract() == 0.0 && ticks <= f64::from(u32::MAX)) {
        return Err(AppError::new(format!(
            "The run is at tick {ticks}, which is not a whole number of steps, so it can't be made again step by step."
        )));
    }
    let grids = runs::kept_grids(&s.path).map_err(AppError::new)?;
    let live = sessions.patch_grid_f64(id, &grids)?;
    let request = KeepRequest {
        name: name.to_owned(),
        seed,
        steps: ticks as u32,
        settings,
        engine: match s.engine {
            logos_project::EngineKind::Native => "native",
            logos_project::EngineKind::NetLogo => "netlogo",
        }
        .to_owned(),
        logos_version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    runs::keep(&s.path, &request, &live).map_err(AppError::new)
}

fn model_of(sessions: &Sessions, id: u64) -> AppResult<std::path::PathBuf> {
    Ok(sessions.get(id)?.path.clone())
}

fn saved(sessions: &Sessions, id: u64) -> AppResult<std::path::PathBuf> {
    let s = sessions.get(id)?;
    if s.is_dirty() {
        return Err(AppError::new(
            "Save the model first. A run is made from the saved file, and this model has changes that are not saved yet.",
        ));
    }
    Ok(s.path.clone())
}

pub fn list(sessions: &Sessions, id: u64) -> AppResult<Vec<RunEntry>> {
    let model = model_of(sessions, id)?;
    if !model.is_file() {
        return Ok(Vec::new());
    }
    runs::list(&model).map_err(AppError::new)
}

pub fn read(sessions: &Sessions, id: u64, folder: &str) -> AppResult<RunData> {
    runs::read(&model_of(sessions, id)?, folder).map_err(AppError::new)
}

pub fn rename(sessions: &Sessions, id: u64, folder: &str, name: &str) -> AppResult<String> {
    runs::rename(&model_of(sessions, id)?, folder, name).map_err(AppError::new)
}

pub fn delete(sessions: &Sessions, id: u64, folder: &str) -> AppResult<()> {
    runs::delete(&model_of(sessions, id)?, folder).map_err(AppError::new)
}

pub fn set_picture(sessions: &Sessions, id: u64, folder: &str, png: &[u8]) -> AppResult<()> {
    runs::set_picture(&model_of(sessions, id)?, folder, png).map_err(AppError::new)
}

/// The run's picture as a `data:image/png;base64,...` URL, or none.
pub fn picture(sessions: &Sessions, id: u64, folder: &str) -> AppResult<Option<String>> {
    Ok(runs::picture(&model_of(sessions, id)?, folder)
        .map_err(AppError::new)?
        .map(|b| {
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(b)
            )
        }))
}

pub fn remake(sessions: &Sessions, id: u64, folder: &str) -> AppResult<String> {
    runs::remake(&saved(sessions, id)?, folder).map_err(AppError::new)
}

#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
