//! Cases for names that a `let`, a procedure input or an anonymous procedure's argument can't
//! take, and legal look-alikes. The messages and the rule are NetLogo 7.0.4's, recorded by
//! compiling each case with NetLogo itself (`workspace.check` over the bridge, 2026-11-10).
//! Used by `logos-syntax/tests/name_clashes.rs` (the parser, and NetLogo with `--ignored`) and
//! `logos-engine-native/tests/name_clashes.rs` (the native engine), so one table says what both
//! engines must do.
//!
//! Every case's code follows [`HEADER`]. `message` is NetLogo's first error, or None where
//! NetLogo accepts the code.

#![allow(dead_code)]

/// The declarations every case's code follows.
pub const HEADER: &str = "globals [ g ]
turtles-own [ tv ]
patches-own [ pv ]
links-own [ lv ]
breed [ cats cat ]
cats-own [ cv ]
undirected-link-breed [ ulinks ulink ]
ulinks-own [ uv ]
to other-proc
end
to-report other-rep
  report 1
end
";

pub struct Case {
    pub label: &'static str,
    /// An `extensions [ ... ]` line that comes first, or "".
    pub extensions: &'static str,
    /// Globals of interface widgets.
    pub widgets: &'static [&'static str],
    /// The code after [`HEADER`].
    pub code: &'static str,
    /// NetLogo's first error, or None where NetLogo compiles the code.
    pub message: Option<&'static str>,
}

const fn case(label: &'static str, code: &'static str, message: Option<&'static str>) -> Case {
    Case {
        label,
        extensions: "",
        widgets: &[],
        code,
        message,
    }
}

const fn with_extension(
    label: &'static str,
    extensions: &'static str,
    code: &'static str,
    message: Option<&'static str>,
) -> Case {
    Case {
        label,
        extensions,
        widgets: &[],
        code,
        message,
    }
}

/// The program of a case: the extensions line, [`HEADER`] and the code.
pub fn program(c: &Case) -> String {
    format!("{}\n{HEADER}{}", c.extensions, c.code)
}

const fn m(text: &'static str) -> Option<&'static str> {
    Some(text)
}

pub const CASES: &[Case] = &[
    // A `let` named like a variable of the program.
    case(
        "let a global",
        "to t\n  let g 1\nend\n",
        m("There is already a global variable called G"),
    ),
    case(
        "let a global, other case",
        "to t\n  let G 1\nend\n",
        m("There is already a global variable called G"),
    ),
    case(
        "let a turtle variable",
        "to t\n  let tv 1\nend\n",
        m("There is already a turtle variable called TV"),
    ),
    case(
        "let a patch variable",
        "to t\n  let pv 1\nend\n",
        m("There is already a patch variable called PV"),
    ),
    case(
        "let a link variable",
        "to t\n  let lv 1\nend\n",
        m("There is already a link variable called LV"),
    ),
    case(
        "let a breed's variable",
        "to t\n  let cv 1\nend\n",
        m("There is already a CATS-OWN variable called CV"),
    ),
    case(
        "let a built-in turtle variable",
        "to t\n  let xcor 1\nend\n",
        m("There is already a turtle variable called XCOR"),
    ),
    case(
        "let a built-in turtle and link variable",
        "to t\n  let color 1\nend\n",
        m("There is already a turtle variable called COLOR"),
    ),
    case(
        "let a built-in patch variable",
        "to t\n  let pxcor 1\nend\n",
        m("There is already a patch variable called PXCOR"),
    ),
    case(
        "let a built-in link variable",
        "to t\n  let end1 1\nend\n",
        m("There is already a link variable called END1"),
    ),
    case(
        "let a variable inside ask, of another kind of agent",
        "to t\n  ask patches [ let tv 2 ]\nend\n",
        m("There is already a turtle variable called TV"),
    ),
    case(
        "let a global inside an anonymous procedure",
        "to t\n  let f [ x -> let g 1 ]\nend\n",
        m("There is already a global variable called G"),
    ),
    Case {
        label: "let a widget's global",
        extensions: "",
        widgets: &["wid"],
        code: "to t\n  let wid 1\nend\n",
        message: m("There is already a global variable called WID"),
    },
    // Breeds, procedures, primitives, keywords.
    case(
        "let a breed",
        "to t\n  let cats 1\nend\n",
        m("There is already a breed called CATS"),
    ),
    case(
        "let a singular breed name",
        "to t\n  let cat 1\nend\n",
        m("There is already a singular breed name called CAT"),
    ),
    case(
        "let a link breed",
        "to t\n  let ulinks 1\nend\n",
        m("There is already a link breed called ULINKS"),
    ),
    case(
        "let a singular link breed name",
        "to t\n  let ulink 1\nend\n",
        m("There is already a singular link breed name called ULINK"),
    ),
    case(
        "let a command procedure",
        "to t\n  let other-proc 1\nend\n",
        m("There is already a procedure called OTHER-PROC"),
    ),
    case(
        "let a reporter procedure",
        "to t\n  let other-rep 1\nend\n",
        m("There is already a procedure called OTHER-REP"),
    ),
    case(
        "let a primitive command",
        "to t\n  let fd 1\nend\n",
        m("There is already a primitive command called FD"),
    ),
    case(
        "let a primitive command, upper case",
        "to t\n  let FD 1\nend\n",
        m("There is already a primitive command called FD"),
    ),
    case(
        "let a primitive reporter",
        "to t\n  let count 1\nend\n",
        m("There is already a primitive reporter called COUNT"),
    ),
    case(
        "let ticks",
        "to t\n  let ticks 1\nend\n",
        m("There is already a primitive reporter called TICKS"),
    ),
    case(
        "let globals",
        "to t\n  let globals 1\nend\n",
        m("Keyword GLOBALS cannot be used in this context."),
    ),
    case(
        "let a breed's own keyword",
        "to t\n  let cats-own 1\nend\n",
        m("Keyword CATS-OWN cannot be used in this context."),
    ),
    // Constants.
    case(
        "let e",
        "to t\n  let e 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let pi",
        "to t\n  let pi 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let black",
        "to t\n  let black 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let red",
        "to t\n  let red 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let sky",
        "to t\n  let sky 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let true",
        "to t\n  let true 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let nobody",
        "to t\n  let nobody 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let E, upper case",
        "to t\n  let E 1\nend\n",
        m("Expected variable name here"),
    ),
    case(
        "let e, then use it",
        "to t\n  let e 1\n  print e\nend\n",
        m("Expected variable name here"),
    ),
    // Locals.
    case(
        "let a local twice",
        "to t\n  let a 1\n  let a 2\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "let a local in a block",
        "to t\n  let a 1\n  if true [ let a 2 ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "let a local inside ask",
        "to t\n  let a 1\n  ask turtles [ let a 2 ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "let an input",
        "to t [a]\n  let a 1\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "let a name from a let with a list of names",
        "to t\n  let [a b] [1 2]\n  let b 3\nend\n",
        m("There is already a local variable here called B"),
    ),
    case(
        "let reads its own name",
        "to t\n  let a 1 + a\nend\n",
        m("Nothing named A has been defined."),
    ),
    // Procedure inputs.
    case(
        "input a global",
        "to t [g]\nend\n",
        m("There is already a global variable called G"),
    ),
    case(
        "input a turtle variable",
        "to t [tv]\nend\n",
        m("There is already a turtle variable called TV"),
    ),
    case(
        "input a patch variable",
        "to t [pv]\nend\n",
        m("There is already a patch variable called PV"),
    ),
    case(
        "input a breed's variable",
        "to t [cv]\nend\n",
        m("There is already a CATS-OWN variable called CV"),
    ),
    case(
        "input a built-in variable",
        "to t [xcor]\nend\n",
        m("There is already a turtle variable called XCOR"),
    ),
    case(
        "input a procedure",
        "to t [other-proc]\nend\n",
        m("There is already a procedure called OTHER-PROC"),
    ),
    case(
        "input a breed",
        "to t [cats]\nend\n",
        m("There is already a breed called CATS"),
    ),
    case(
        "input a primitive command",
        "to t [fd]\nend\n",
        m("There is already a primitive command called FD"),
    ),
    case(
        "input a primitive reporter",
        "to t [count]\nend\n",
        m("There is already a primitive reporter called COUNT"),
    ),
    case(
        "input e",
        "to t [e]\nend\n",
        m("Input name conflicts with a constant."),
    ),
    case(
        "input pi",
        "to t [pi]\nend\n",
        m("Input name conflicts with a constant."),
    ),
    case(
        "input red",
        "to t [red]\nend\n",
        m("Input name conflicts with a constant."),
    ),
    case(
        "reporter's input e",
        "to-report t [e]\n  report 1\nend\n",
        m("Input name conflicts with a constant."),
    ),
    case(
        "input twice",
        "to t [a a]\nend\n",
        m("There is already a local variable called A here"),
    ),
    Case {
        label: "input a widget's global",
        extensions: "",
        widgets: &["wid"],
        code: "to t [wid]\nend\n",
        message: m("There is already a global variable called WID"),
    },
    with_extension(
        "input an extension reporter",
        "extensions [ table ]",
        "to t [table:get]\nend\n",
        m("There is already an extension reporter called TABLE:GET"),
    ),
    with_extension(
        "input an extension command",
        "extensions [ py ]",
        "to t [py:run]\nend\n",
        m("There is already an extension command called PY:RUN"),
    ),
    // Anonymous procedures' arguments.
    case(
        "argument a global",
        "to t\n  foreach [1 2] [ g -> print g ]\nend\n",
        m("There is already a global variable called G"),
    ),
    case(
        "argument a turtle variable",
        "to t\n  foreach [1 2] [ tv -> print tv ]\nend\n",
        m("There is already a turtle variable called TV"),
    ),
    case(
        "argument a patch variable",
        "to t\n  foreach [1 2] [ pv -> print pv ]\nend\n",
        m("There is already a patch variable called PV"),
    ),
    case(
        "argument a breed's variable",
        "to t\n  foreach [1 2] [ cv -> print cv ]\nend\n",
        m("There is already a CATS-OWN variable called CV"),
    ),
    case(
        "argument a built-in variable",
        "to t\n  foreach [1 2] [ xcor -> print 1 ]\nend\n",
        m("There is already a turtle variable called XCOR"),
    ),
    case(
        "argument a procedure",
        "to t\n  foreach [1 2] [ other-proc -> print 1 ]\nend\n",
        m("There is already a procedure called OTHER-PROC"),
    ),
    case(
        "argument a breed",
        "to t\n  foreach [1 2] [ cats -> print 1 ]\nend\n",
        m("There is already a breed called CATS"),
    ),
    case(
        "argument a primitive command",
        "to t\n  foreach [1 2] [ fd -> print 1 ]\nend\n",
        m("There is already a primitive command called FD"),
    ),
    case(
        "argument a primitive reporter",
        "to t\n  foreach [1 2] [ count -> print 1 ]\nend\n",
        m("There is already a primitive reporter called COUNT"),
    ),
    case(
        "argument e",
        "to t\n  foreach [1 2] [ e -> print e ]\nend\n",
        m("Expected a variable name here"),
    ),
    case(
        "argument pi",
        "to t\n  foreach [1 2] [ pi -> print pi ]\nend\n",
        m("Expected a variable name here"),
    ),
    case(
        "argument red",
        "to t\n  foreach [1 2] [ red -> print red ]\nend\n",
        m("Expected a variable name here"),
    ),
    case(
        "reporter's argument e",
        "to t\n  let r map [ e -> e ] [1 2]\nend\n",
        m("Expected a variable name here"),
    ),
    case(
        "argument a local",
        "to t\n  let a 1\n  foreach [1 2] [ a -> print a ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "argument an input",
        "to t [a]\n  foreach [1 2] [ a -> print a ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "argument of a task inside a task",
        "to t\n  foreach [1 2] [ a -> foreach [1 2] [ a -> print a ] ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "a let in a task with the same name",
        "to t\n  foreach [1 2] [ a -> let a 3 ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    case(
        "two arguments the same",
        "to t\n  foreach [[1 2]] [ [a a] -> print a ]\nend\n",
        m("There is already a local variable here called A"),
    ),
    with_extension(
        "argument an extension reporter",
        "extensions [ table ]",
        "to t\n  foreach [1] [ table:get -> print 1 ]\nend\n",
        m("Expected a variable name here"),
    ),
    Case {
        label: "argument a widget's global",
        extensions: "",
        widgets: &["wid"],
        code: "to t\n  foreach [1] [ wid -> print wid ]\nend\n",
        message: m("There is already a global variable called WID"),
    },
    // Legal look-alikes: NetLogo compiles all of these.
    case(
        "lets of one name in two procedures",
        "to t\n  let a 1\nend\nto u\n  let a 1\nend\n",
        None,
    ),
    case(
        "lets of one name in sibling blocks",
        "to t\n  if true [ let a 1 ]\n  if true [ let a 2 ]\nend\n",
        None,
    ),
    case(
        "lets of one name in sibling asks",
        "to t\n  ask turtles [ let a 1 ]\n  ask turtles [ let a 1 ]\nend\n",
        None,
    ),
    case(
        "a let after a block with the same name",
        "to t\n  if true [ let a 1 ]\n  let a 2\nend\n",
        None,
    ),
    case(
        "a let in ask, then the same name outside",
        "to t\n  ask turtles [ let b 2 ]\n  let b 3\nend\n",
        None,
    ),
    case(
        "an argument, then a let of the same name",
        "to t\n  foreach [1] [ a -> print a ]\n  let a 2\nend\n",
        None,
    ),
    case(
        "a let, then an argument of another task with a free name",
        "to t\n  foreach [1] [ a -> print a ]\n  foreach [1] [ a -> print a ]\nend\n",
        None,
    ),
    case(
        "a let in a task, then the same name outside",
        "to t\n  let f [ x -> let q 1 print q ]\n  let q 2\nend\n",
        None,
    ),
    case(
        "a name with a hyphen and an underscore",
        "to t\n  let my-var 1\n  let _x 2\nend\n",
        None,
    ),
    case(
        "a name like a breed primitive",
        "to t\n  let create-cats 1\n  let cats-here 2\n  let is-cat? 3\nend\n",
        None,
    ),
    case(
        "a name like a link breed's variable",
        "to t\n  let uv 1\nend\n",
        None,
    ),
    case(
        "a name like infinity",
        "to t\n  let infinity 1\nend\n",
        None,
    ),
    case(
        "a list of names with a constant's",
        "to t\n  let [a e] [1 2]\nend\n",
        None,
    ),
    case(
        "a name made of a primitive's start",
        "to t\n  let forward-speed 1\n  let count2 2\nend\n",
        None,
    ),
    case(
        "an input of a free name",
        "to t [ok]\n  print ok\nend\n",
        None,
    ),
    case(
        "an input used as an argument's value",
        "to t [a]\n  foreach [1] [ b -> print a + b ]\nend\n",
        None,
    ),
    with_extension(
        "a let named like an extension reporter",
        "extensions [ table ]",
        "to t\n  let table:get 1\nend\n",
        None,
    ),
    with_extension(
        "a let named like an extension",
        "extensions [ table ]",
        "to t\n  let table 1\nend\n",
        None,
    ),
    with_extension(
        "an input named like an extension",
        "extensions [ table ]",
        "to t [table]\nend\n",
        None,
    ),
];
