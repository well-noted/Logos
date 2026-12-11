//! Writes the capability reference into `protocol/API.md` from the capability table.

use std::path::Path;

use logos_capabilities::{DiskHost, Layer, NoEnvironment, reference};

fn main() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/API.md");
    let layer = Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))));
    let document = std::fs::read_to_string(&path).unwrap_or_default();
    let updated = reference::splice(&document, &reference::markdown(&layer.table()));
    std::fs::write(&path, updated).expect("write protocol/API.md");
    println!("wrote {}", path.display());
}
