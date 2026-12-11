//! Writes the files of `corpus/multiplex/`: the seeded test network and the curves recorded on
//! it (`multiplex::corpus`).
//!
//! ```text
//! cargo run -p multiplex --example make_cases -- corpus/multiplex
//! ```

use std::path::PathBuf;

fn main() {
    let Some(folder) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: make_cases FOLDER");
        std::process::exit(2);
    };
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    for (name, text) in multiplex::corpus::files() {
        let path = folder.join(name);
        std::fs::write(&path, text).expect("the file can be written");
        println!("wrote {}", path.display());
    }
}
