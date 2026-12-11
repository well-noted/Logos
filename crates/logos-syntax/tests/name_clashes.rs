//! Names a `let`, a procedure input or an anonymous procedure's argument can't take
//! (`cases/name_clashes.rs`): the full parse must report NetLogo 7.0.4's first error for each
//! case, and none for the legal look-alikes. The messages were recorded from NetLogo; the
//! ignored test compiles every case in NetLogo again, to show the table still says what it does:
//!
//! ```text
//! cargo test -p logos-syntax --test name_clashes -- --ignored --nocapture
//! ```

use std::path::PathBuf;

use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};
use logos_syntax::{Context, Language, builtin, parse_with};

#[path = "cases/name_clashes.rs"]
mod cases;

use cases::{CASES, Case, program};

fn language() -> Language {
    Language::from_table(&builtin::with_extensions(builtin::table())).unwrap()
}

/// The first error the full parse reports for a case, if any.
fn first_error(lang: &Language, c: &Case) -> Option<String> {
    let code = program(c);
    let structure = logos_syntax::structure_of([code.as_str()]);
    let widgets: Vec<String> = c.widgets.iter().map(|w| w.to_ascii_uppercase()).collect();
    let ctx = Context {
        language: lang,
        structure: &structure,
        interface_globals: &widgets,
    };
    let parse = parse_with(&code, &ctx);
    parse.parse.errors.first().map(|e| e.message.clone())
}

#[test]
fn each_name_clash_is_the_error_netlogo_gives() {
    let lang = language();
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|c| {
            let got = first_error(&lang, c);
            (got.as_deref() != c.message)
                .then(|| format!("{}: got {got:?}, NetLogo gives {:?}", c.label, c.message))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_error_is_at_the_name() {
    let lang = language();
    let code = "globals [ g ]\nto t\n  let g 1\nend\n";
    let structure = logos_syntax::structure_of([code]);
    let ctx = Context {
        language: &lang,
        structure: &structure,
        interface_globals: &[],
    };
    let parse = parse_with(code, &ctx);
    let e = &parse.parse.errors[0];
    assert_eq!(&code[e.span.clone()], "g");
    assert_eq!(e.span.start, code.find("let g").unwrap() + 4);
    // For two inputs of one name NetLogo marks the first.
    let code = "to t [a b a]\nend\n";
    let structure = logos_syntax::structure_of([code]);
    let ctx = Context {
        language: &lang,
        structure: &structure,
        interface_globals: &[],
    };
    let e = &parse_with(code, &ctx).parse.errors[0];
    assert_eq!(e.span, 6..7);
}

fn spawn() -> Bridge {
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("bridge/build/libs/logos-bridge-0.0.0.jar");
    Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("bridge")
}

const BLANK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code><![CDATA[]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-5" height="100" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_gives_the_messages_of_the_table() {
    let bridge = spawn();
    let ws = bridge.open_string(BLANK).unwrap().workspace;
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|c| {
            let widgets: Vec<String> = c.widgets.iter().map(|w| w.to_string()).collect();
            let r = bridge
                .check_with(ws, &program(c), Some(&widgets))
                .unwrap_or_else(|e| panic!("{}: {e}", c.label));
            let got = r.errors.first().map(|e| e.message.clone());
            (got.as_deref() != c.message).then(|| {
                format!(
                    "{}: NetLogo says {got:?}, the table {:?}",
                    c.label, c.message
                )
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
