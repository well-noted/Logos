//! A model whose code holds native blocks (`logos_syntax::native`) runs the native half of each
//! intact block on the engine, the plain half of any other, and reports an error in a native
//! half at the position the file shows it.

mod common;

use common::{blank, language, with_big_stack};
use logos_engine_native::{Interface, Model, Topology, Value};
use logos_syntax::native::block;

fn code(native: &str, plain: &str) -> String {
    format!(
        "globals [ result ]\n\nto setup\n  clear-all\n{}  set result result + 100\nend\n",
        block("landscape", native, plain)
    )
}

fn run(code: &str) -> f64 {
    let mut m = blank(code);
    m.run("setup").unwrap();
    let Value::Number(n) = m.report("result").unwrap() else {
        panic!("result is not a number")
    };
    n
}

#[test]
fn the_engine_runs_the_native_half_of_an_intact_block() {
    with_big_stack(|| {
        let code = code("set result 1", "set result 2");
        assert_eq!(run(&code), 101.0);
        let m = blank(&code);
        let blocks = m.native_blocks();
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].block.native);
        assert_eq!(blocks[0].source, 0);
    });
}

#[test]
fn a_block_edited_since_it_was_written_runs_its_plain_half_and_says_why() {
    with_big_stack(|| {
        let edited = code("set result 1", "set result 2").replace("set result 2", "set result 3");
        assert_eq!(run(&edited), 103.0);
        let m = blank(&edited);
        assert!(!m.native_blocks()[0].block.native);
        assert!(
            m.native_blocks()[0]
                .block
                .why
                .as_deref()
                .unwrap()
                .contains("hash")
        );
    });
}

#[test]
fn the_plain_file_is_what_a_model_with_no_block_is() {
    with_big_stack(|| {
        let plain = "globals [ result ]\nto setup\n  clear-all\n  set result 2\nend\n";
        assert_eq!(run(plain), 2.0);
        assert!(blank(plain).native_blocks().is_empty());
    });
}

fn compile(sources: &[&str]) -> Result<Model, String> {
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    Model::new(language(), sources, &interface, topology, 0).map_err(|e| e.to_string())
}

#[test]
fn an_error_in_the_native_half_is_where_the_file_shows_it() {
    // `bogus` is the error; the engine's message names its offsets in the text it compiled,
    // which are the file's.
    let code = code("set result bogus-name", "set result 2");
    let at = code.find("bogus-name").unwrap();
    let e = compile(&[&code])
        .err()
        .expect("the native half doesn't compile");
    assert!(
        e.contains(&format!("(at {at}..{})", at + "bogus-name".len())),
        "{e} (the name is at {at})"
    );
    // Edited, the plain half runs and the model compiles.
    let edited = code.replace("set result 2", "set result 5");
    assert!(compile(&[&edited]).is_ok());
}

#[test]
fn a_block_in_an_included_file_is_found_in_its_own_source() {
    let main = "__includes [ \"x.nls\" ]\nglobals [ result ]\nto setup\n  clear-all\n  step\nend\n";
    let included = format!(
        "to step\n{}end\n",
        block("landscape", "set result 7", "set result 8")
    );
    let mut m = compile(&[main, &included]).unwrap();
    m.run("setup").unwrap();
    assert_eq!(m.report("result").unwrap(), Value::Number(7.0));
    let blocks = m.native_blocks();
    assert_eq!((blocks.len(), blocks[0].source), (1, 1));
}

#[test]
fn recompiling_edited_code_uses_the_native_half_too() {
    with_big_stack(|| {
        let mut m = blank(&code("set result 1", "set result 2"));
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let next = code("set result 10", "set result 20");
        assert!(m.replace_code(&[&next], &interface).unwrap());
        m.run("setup").unwrap();
        assert_eq!(m.report("result").unwrap(), Value::Number(110.0));
        assert!(m.native_blocks()[0].block.native);
    });
}
