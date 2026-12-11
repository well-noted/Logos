//! Without the `llm-and-publishing` feature the native engine doesn't know the
//! `llm` extension: a model that uses it compiles, as NetLogo's syntax is known, but its `llm:`
//! primitives are unsupported, so the model stays "NetLogo only".

#![cfg(not(feature = "llm-and-publishing"))]

mod common;

use std::sync::Arc;

use logos_engine_native::{Interface, Model, Topology};
use logos_syntax::Language;

#[test]
fn a_default_build_does_not_know_llm() {
    let language =
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let mut m = Model::new(
        Arc::new(language),
        &["extensions [ llm ]\nto go\n  llm:load-config \"config.txt\"\n  print llm:chat \"Hello\"\nend"],
        &interface,
        Topology::new((-5, 5), (-5, 5), true, true).unwrap(),
        0,
    )
    .unwrap();
    let mut unsupported: Vec<&str> = m.unsupported().iter().map(|u| u.name.as_str()).collect();
    unsupported.sort_unstable();
    assert_eq!(unsupported, ["llm:chat", "llm:load-config"]);
    assert!(m.run("go").is_err());
}
