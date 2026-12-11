//! The protected-data gate for `llm:` calls.
//!
//! A language model call sends its prompt to a provider's server, so it is the same kind of
//! egress as a package, a web page or a reply package, which the protected-data gates
//! (`docs/protected-data-spec.md`) already keep raw values out of. This module applies the
//! same rules to a call about to go out, from the model's own folder:
//!
//! - a dataset no tool may ship (withdrawn, restricted, community-controlled without recorded
//!   permission, `unreviewed`, a dictionary that can't be read) refuses every call, whatever
//!   the prompt says, because a prompt can be built from anything the model read;
//! - otherwise every request's text is scanned for the raw values of the protected datasets
//!   the model's folder holds (the spec's fingerprints: nothing is ever shown), and a hit
//!   refuses that call.
//!
//! The folder is the one the host gave the model (`Model::set_directory`), remembered when it
//! was given, so a model can't move out of it with `set-current-directory`. The datasets are
//! read once, at the first call. A model with no folder has no datasets to check.
//! The rules and the scan are `logos-protected-data`'s, the one copy every crate that guards protected data uses.

use std::path::Path;

use serde_json::Value as J;

use logos_protected_data as protected;

/// The datasets of a model's folder, read for the gate.
#[derive(Debug)]
pub(crate) struct Egress {
    inputs: Box<protected::ProtectedInputs>,
}

impl Egress {
    /// Reads the datasets under `model_dir`.
    pub(crate) fn of(model_dir: &Path) -> Egress {
        Egress {
            inputs: Box::new(protected::ProtectedInputs::of_model_folder(model_dir)),
        }
    }

    /// Whether a call with this request body may go out: `Err` holds why not (no value is
    /// ever in it).
    pub(crate) fn check(&self, body: &J) -> Result<(), String> {
        if !self.inputs.refusals().is_empty() {
            return Err(protected::refusal_text(
                "The language model call",
                self.inputs.refusals(),
            ));
        }
        if !self.inputs.has_fingerprints() {
            return Ok(());
        }
        let mut text = String::new();
        strings(body, &mut text);
        // The body as sent too, in case a value is only visible with its escapes.
        text.push_str(&body.to_string());
        let hits = self.inputs.hits("language model request", &text);
        if hits.is_empty() {
            Ok(())
        } else {
            Err(protected::refusal_text("The language model call", &hits))
        }
    }
}

/// Every string in `v`, one to a line.
fn strings(v: &J, out: &mut String) {
    match v {
        J::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        J::Array(a) => a.iter().for_each(|x| strings(x, out)),
        J::Object(o) => o.values().for_each(|x| strings(x, out)),
        J::Number(n) => {
            out.push_str(&n.to_string());
            out.push('\n');
        }
        _ => {}
    }
}
