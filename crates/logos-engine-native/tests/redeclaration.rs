//! A program with a second `globals` (or `turtles-own`, `patches-own`, `<breed>-own`, ...) does
//! not compile, with the message NetLogo 7.0.4 gives, and the blocks are not merged. Each included file is a source of its own: it can have a `globals` of its own.

mod common;

use common::language;
use logos_engine_native::{Interface, Model, Topology};

fn compile(sources: &[&str]) -> Result<(), String> {
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    Model::new(language(), sources, &interface, topology, 0)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn a_second_globals_block_is_refused() {
    let e = compile(&["globals [ a ]\nglobals [ b ]\nto setup clear-all end"]).unwrap_err();
    assert!(e.starts_with("Redeclaration of GLOBALS"), "{e}");
}

#[test]
fn a_second_block_of_each_other_kind_is_refused() {
    for (code, message) in [
        (
            "turtles-own [ a ]\nturtles-own [ b ]",
            "Redeclaration of TURTLES-OWN",
        ),
        (
            "patches-own [ a ]\npatches-own [ b ]",
            "Redeclaration of PATCHES-OWN",
        ),
        (
            "links-own [ a ]\nlinks-own [ b ]",
            "Redeclaration of LINKS-OWN",
        ),
        (
            "breed [ wolves wolf ]\nwolves-own [ a ]\nwolves-own [ b ]",
            "Redeclaration of WOLVES-OWN",
        ),
        (
            "breed [ wolves wolf ]\nbreed [ wolves wolf ]",
            "There is already a breed called WOLVES",
        ),
    ] {
        let e = compile(&[&format!("{code}\nto setup clear-all end")]).unwrap_err();
        assert!(e.starts_with(message), "{code}: {e}");
    }
}

#[test]
fn one_block_of_each_kind_and_a_block_in_an_included_file_are_fine() {
    compile(&["globals [ a ]\nto setup clear-all end"]).unwrap();
    compile(&[
        "globals [ a ]\nto setup clear-all end",
        "globals [ b ]\nto helper set b 1 end",
    ])
    .unwrap();
}
