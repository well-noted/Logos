//! Writes the Python client's typed methods (`python/src/logos_client/_capabilities.py`) from
//! the capability table.

use std::path::Path;

use logos_capabilities::{DiskHost, Layer, NoEnvironment, python};

fn main() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(python::PATH);
    let layer = Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))));
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
    std::fs::write(&path, python::module(&layer.table())).expect("write the module");
    println!("wrote {}", path.display());
}
