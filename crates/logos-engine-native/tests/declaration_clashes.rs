//! Declared names NetLogo 7.0.4 refuses: a global, an agent variable, a breed name or a
//! procedure named after a primitive, a constant, a keyword, a built-in variable or another
//! declared name. The native engine must refuse them too, as NetLogo does (`globals [ log ]` must not run;
//! NetLogo refuses the model). Each case is `<declarations>`, then `to setup end`, with what
//! NetLogo's compiler said about it over the bridge (`workspace.check`, 2026-11-16, black-box:
//! only its behavior was observed): its message and the span it gives, or that it compiles.
//! The checks are `logos_syntax::declaration_error`.
//!
//! Not covered, as the engine differs: `globals [ to ]` (NetLogo: "Keyword TO cannot be
//! used in this context."), `to pi` ("identifier expected") and `breed [ bugs pi ]` ("Breed
//! declarations must have plural and singular. BREED [BUGS] has only one name.").

mod common;

use common::language;
use logos_engine_native::{Interface, Model, Topology};

/// NetLogo's message and the span it gives.
type Refusal = (&'static str, usize, usize);

/// (declarations, NetLogo's refusal, or None where it compiles).
const CASES: &[(&str, Option<Refusal>)] = &[
    (
        "globals [ log ]",
        Some(("There is already a primitive reporter called LOG", 10, 13)),
    ),
    (
        "globals [ LOG ]",
        Some(("There is already a primitive reporter called LOG", 10, 13)),
    ),
    (
        "globals [ g log ]",
        Some(("There is already a primitive reporter called LOG", 12, 15)),
    ),
    (
        "turtles-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 14, 17)),
    ),
    (
        "patches-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 14, 17)),
    ),
    (
        "links-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 12, 15)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 30, 33)),
    ),
    (
        "undirected-link-breed [ roads road ]\nroads-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 49, 52)),
    ),
    (
        "globals [ fd ]",
        Some(("There is already a primitive command called FD", 10, 12)),
    ),
    (
        "globals [ pi ]",
        Some(("Variable name conflicts with a constant.", 10, 12)),
    ),
    (
        "globals [ true ]",
        Some(("Variable name conflicts with a constant.", 10, 14)),
    ),
    (
        "globals [ red ]",
        Some(("Variable name conflicts with a constant.", 10, 13)),
    ),
    (
        "globals [ ticks ]",
        Some(("There is already a primitive reporter called TICKS", 10, 15)),
    ),
    (
        "globals [ turtles ]",
        Some((
            "There is already a primitive reporter called TURTLES",
            10,
            17,
        )),
    ),
    (
        "globals [ myself ]",
        Some((
            "There is already a primitive reporter called MYSELF",
            10,
            16,
        )),
    ),
    (
        "globals [ end ]",
        Some(("Keyword END cannot be used in this context.", 10, 13)),
    ),
    (
        "globals [ globals ]",
        Some(("Keyword GLOBALS cannot be used in this context.", 10, 17)),
    ),
    (
        "globals [ xcor ]",
        Some(("There is already a turtle variable called XCOR", 10, 14)),
    ),
    (
        "globals [ pcolor ]",
        Some(("There is already a patch variable called PCOLOR", 10, 16)),
    ),
    (
        "turtles-own [ pcolor ]",
        Some(("There is already a patch variable called PCOLOR", 14, 20)),
    ),
    (
        "patches-own [ xcor ]",
        Some(("There is already a turtle variable called XCOR", 14, 18)),
    ),
    (
        "turtles-own [ fd ]",
        Some(("There is already a primitive command called FD", 14, 16)),
    ),
    (
        "breed [ logs log ]",
        Some(("There is already a primitive reporter called LOG", 13, 16)),
    ),
    (
        "breed [ bugs fd ]",
        Some(("There is already a primitive command called FD", 13, 15)),
    ),
    ("breed [ sqrts bug ]", None),
    (
        "globals [ setup ]",
        Some(("There is already a global variable called SETUP", 21, 26)),
    ),
    (
        "globals [ who ]",
        Some(("There is already a turtle variable called WHO", 10, 13)),
    ),
    (
        "turtles-own [ who ]",
        Some(("There is already a turtle variable called WHO", 14, 17)),
    ),
    (
        "globals [ e ]",
        Some(("Variable name conflicts with a constant.", 10, 11)),
    ),
    ("globals [ ? ]", None),
    ("globals [ task ]", None),
    (
        "globals [ histogram ]",
        Some((
            "There is already a primitive command called HISTOGRAM",
            10,
            19,
        )),
    ),
    (
        "globals [ random ]",
        Some((
            "There is already a primitive reporter called RANDOM",
            10,
            16,
        )),
    ),
    (
        "globals [ random-seed ]",
        Some((
            "There is already a primitive command called RANDOM-SEED",
            10,
            21,
        )),
    ),
    (
        "globals [ a ]\nturtles-own [ a ]",
        Some(("There is already a global variable called A", 28, 29)),
    ),
    (
        "turtles-own [ a ]\nglobals [ a ]",
        Some(("There is already a global variable called A", 14, 15)),
    ),
    (
        "globals [ a ]\nto a\nend",
        Some(("There is already a global variable called A", 17, 18)),
    ),
    (
        "to a\nend\nglobals [ a ]",
        Some(("Keyword GLOBALS cannot be used in this context.", 9, 16)),
    ),
    (
        "breed [ as a ]\nglobals [ a ]",
        Some(("There is already a singular breed name called A", 25, 26)),
    ),
    (
        "globals [ bugs ]\nbreed [ bugs bug ]",
        Some(("There is already a breed called BUGS", 10, 14)),
    ),
    (
        "breed [ bugs bug ]\nglobals [ bugs ]",
        Some(("There is already a breed called BUGS", 29, 33)),
    ),
    (
        "turtles-own [ a ]\npatches-own [ a ]",
        Some(("There is already a turtle variable called A", 32, 33)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ a ]\nturtles-own [ a ]",
        Some(("There is already a BUGS-OWN variable called A", 48, 49)),
    ),
    (
        "turtles-own [ a ]\nbreed [ bugs bug ]\nbugs-own [ a ]",
        Some(("There is already a turtle variable called A", 48, 49)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ xcor ]",
        Some(("There is already a turtle variable called XCOR", 30, 34)),
    ),
    (
        "breed [ bugs bug ]\nbreed [ ants ant ]\nbugs-own [ a ]\nants-own [ a ]",
        None,
    ),
    (
        "globals [ a a ]",
        Some(("There is already a global variable called A", 12, 13)),
    ),
    (
        "links-own [ a ]\nturtles-own [ a ]",
        Some(("There is already a link variable called A", 30, 31)),
    ),
    (
        "undirected-link-breed [ roads road ]\nroads-own [ a ]\nturtles-own [ a ]",
        Some(("There is already a turtle variable called A", 49, 50)),
    ),
    (
        "undirected-link-breed [ roads road ]\nroads-own [ xcor ]",
        Some(("There is already a turtle variable called XCOR", 49, 53)),
    ),
    (
        "undirected-link-breed [ roads road ]\nroads-own [ end1 ]",
        Some(("There is already a link variable called END1", 49, 53)),
    ),
    (
        "globals [ create-bugs ]\nbreed [ bugs bug ]",
        Some((
            "There is already a breed command called CREATE-BUGS",
            10,
            21,
        )),
    ),
    (
        "globals [ bugs-here ]\nbreed [ bugs bug ]",
        Some(("There is already a breed reporter called BUGS-HERE", 10, 19)),
    ),
    (
        "to-report log\nreport 1\nend",
        Some(("There is already a primitive reporter called LOG", 10, 13)),
    ),
    (
        "to fd\nend",
        Some(("There is already a primitive command called FD", 3, 5)),
    ),
    (
        "globals [ log fd ]",
        Some(("There is already a primitive reporter called LOG", 10, 13)),
    ),
    (
        "globals [ a ]\nturtles-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 28, 31)),
    ),
    (
        "turtles-own [ log ]\nglobals [ fd ]",
        Some(("There is already a primitive command called FD", 30, 32)),
    ),
    (
        "patches-own [ a ]\nturtles-own [ a ]",
        Some(("There is already a patch variable called A", 32, 33)),
    ),
    (
        "globals [ end1 ]",
        Some(("There is already a link variable called END1", 10, 14)),
    ),
    (
        "turtles-own [ end1 ]",
        Some(("There is already a link variable called END1", 14, 18)),
    ),
    (
        "globals [ label ]",
        Some(("There is already a turtle variable called LABEL", 10, 15)),
    ),
    (
        "patches-own [ plabel ]",
        Some(("There is already a patch variable called PLABEL", 14, 20)),
    ),
    (
        "globals [ ticks ]\nturtles-own [ log ]",
        Some(("There is already a primitive reporter called TICKS", 10, 15)),
    ),
    (
        "globals [ pi log ]",
        Some(("Variable name conflicts with a constant.", 10, 12)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ log ]\nglobals [ fd ]",
        Some(("There is already a primitive command called FD", 46, 48)),
    ),
    ("extensions [ csv ]\nglobals [ csv:from-row ]", None),
    (
        "globals [ g ]\nglobals [ log ]",
        Some(("Redeclaration of GLOBALS", 14, 21)),
    ),
    (
        "links-own [ color ]",
        Some(("There is already a turtle variable called COLOR", 12, 17)),
    ),
    (
        "links-own [ a ]\nbreed [ bugs bug ]\nbugs-own [ a ]",
        Some(("There is already a link variable called A", 46, 47)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ a ]\nlinks-own [ a ]",
        Some(("There is already a link variable called A", 30, 31)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ a ]\npatches-own [ a ]",
        Some(("There is already a patch variable called A", 30, 31)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ a a ]",
        Some(("There is already a turtle variable called A", 32, 33)),
    ),
    (
        "undirected-link-breed [ roads road ]\nundirected-link-breed [ rails rail ]\nroads-own [ a ]\nrails-own [ a ]",
        None,
    ),
    (
        "undirected-link-breed [ roads road ]\nbreed [ bugs bug ]\nroads-own [ a ]\nbugs-own [ a ]",
        Some(("There is already a ROADS-OWN variable called A", 83, 84)),
    ),
    (
        "undirected-link-breed [ roads road ]\nroads-own [ a ]\nlinks-own [ a ]",
        Some(("There is already a ROADS-OWN variable called A", 65, 66)),
    ),
    (
        "undirected-link-breed [ roads road ]\nroads-own [ a ]\nglobals [ a ]",
        Some(("There is already a global variable called A", 49, 50)),
    ),
    (
        "breed [ bugs bug ]\nbugs-own [ a ]\nto a\nend",
        Some(("There is already a BUGS-OWN variable called A", 37, 38)),
    ),
    (
        "breed [ bugs bug ]\nto create-bugs\nend",
        Some((
            "There is already a breed command called CREATE-BUGS",
            22,
            33,
        )),
    ),
    (
        "breed [ bugs bug ]\nto bugs\nend",
        Some(("There is already a breed called BUGS", 22, 26)),
    ),
    (
        "to xcor\nend",
        Some(("There is already a turtle variable called XCOR", 3, 7)),
    ),
    (
        "turtles-own [ a ]\nto a\nend",
        Some(("There is already a turtle variable called A", 21, 22)),
    ),
    (
        "breed [ bugs bug ]\nbreed [ ants bug ]",
        Some(("There is already a singular breed name called BUG", 32, 35)),
    ),
    (
        "breed [ turtles turtle ]",
        Some((
            "Defining a breed [TURTLES TURTLE] redefines CREATE-ORDERED-TURTLES, a primitive command",
            8,
            15,
        )),
    ),
    (
        "breed [ patches patch ]",
        Some((
            "Defining a breed [PATCHES PATCH] redefines IS-PATCH?, a primitive reporter",
            8,
            15,
        )),
    ),
    (
        "directed-link-breed [ streets street ]\nstreets-own [ log ]",
        Some(("There is already a primitive reporter called LOG", 53, 56)),
    ),
    (
        "globals [ create-turtles ]",
        Some((
            "There is already a primitive command called CREATE-TURTLES",
            10,
            24,
        )),
    ),
    ("globals [ e1 ]", None),
    (
        "globals [ nobody ]",
        Some(("Variable name conflicts with a constant.", 10, 16)),
    ),
    (
        "breed [ bugs bug ]\nglobals [ bug ]",
        Some(("There is already a singular breed name called BUG", 29, 32)),
    ),
    (
        "to setup\nend\nto a [ log ]\nend",
        Some(("There is already a primitive reporter called LOG", 20, 23)),
    ),
    (
        "patches-own [ end2 ]",
        Some(("There is already a link variable called END2", 14, 18)),
    ),
    (
        "globals [ shape ]",
        Some(("There is already a turtle variable called SHAPE", 10, 15)),
    ),
    (
        "globals [ hidden? ]",
        Some(("There is already a turtle variable called HIDDEN?", 10, 17)),
    ),
    (
        "breed [ bugs bug ]\nundirected-link-breed [ roads road ]\nroads-own [ size ]",
        Some(("There is already a turtle variable called SIZE", 68, 72)),
    ),
];

fn compile(source: &str) -> Result<(), String> {
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    Model::new(language(), &[source], &interface, topology, 0)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn declared_names_are_refused_as_netlogo_refuses_them() {
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|(declarations, netlogo)| {
            let source = format!(
                "{declarations}
to setup
end
"
            );
            let got = compile(&source).err();
            let want = netlogo.map(|(m, a, b)| format!("{m} (at {a}..{b})"));
            (got != want).then(|| format!("{declarations:?}: {got:?}, NetLogo {want:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.join(
            "
"
        )
    );
}
