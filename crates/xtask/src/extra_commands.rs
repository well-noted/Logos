//! Commands that a source checkout can add to `cargo xtask`. This copy has none.

use std::path::Path;

use anyhow::Result;

/// The usage text of the added commands.
pub fn usage() -> &'static str {
    ""
}

/// Runs the command when this module has it: `None` when it does not.
pub fn run(_root: &Path, _args: &[&str]) -> Option<Result<bool>> {
    None
}
