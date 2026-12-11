//! NetLogo's compiler folds constant expressions: a primitive that is `Pure` (no side effects,
//! no random numbers, no agent state) whose inputs are all constants is run while the code is
//! compiled, and its value replaces it (`org.nlogo.compile.ConstantFolder`, 7.0.4). If the
//! primitive fails, the code does not compile: the error is raised before anything runs, also
//! in code that would never run (the right side of `or`, the body of `map` over an empty list).
//! A failure that is a `LogoException` is worded `Runtime error: <message>` by NetLogo, any other
//! exception (Java's `ArithmeticException` from `precision`) goes out as it is.
//!
//! The engine keeps the tree as written and only runs the check: each primitive of NetLogo's
//! `Pure` set (104 classes; the ones that exist here are listed in [`PURE`]) whose inputs are all
//! constants is run once on a scratch world, and its error is the compile error. Values are
//! thrown away, so nothing that ran before runs differently.

use crate::code::{Node, Program};
use crate::eval::{Env, Io, Machine};
use crate::prims::{self, Prim};
use crate::topology::Topology;
use crate::value::Agent;
use crate::world::{Layout, World};

/// The names of NetLogo's `Pure` reporters that can fail (the type tests, which cannot, are left
/// out), found by asking the 7.0.4 jar which classes of `org.nlogo.prim` implement
/// `org.nlogo.core.Pure`.
const PURE: &[&str] = &[
    "abs",
    "acos",
    "and",
    "approximate-hsb",
    "approximate-rgb",
    "asin",
    "atan",
    "bf",
    "bl",
    "but-first",
    "but-last",
    "butfirst",
    "butlast",
    "ceiling",
    "cos",
    "/",
    "empty?",
    "=",
    "exp",
    "extract-hsb",
    "first",
    "floor",
    "fput",
    ">=",
    ">",
    "hsb",
    "insert-item",
    "int",
    "is-agent?",
    "is-agentset?",
    "is-anonymous-command?",
    "is-anonymous-reporter?",
    "is-boolean?",
    "is-directed-link?",
    "is-link-set?",
    "is-link?",
    "is-list?",
    "is-number?",
    "is-patch-set?",
    "is-patch?",
    "is-string?",
    "is-turtle-set?",
    "is-turtle?",
    "is-undirected-link?",
    "item",
    "last",
    "length",
    "<=",
    "<",
    "list",
    "ln",
    "log",
    "lput",
    "max",
    "mean",
    "median",
    "member?",
    "min",
    "-",
    "modes",
    "mod",
    "*",
    "not",
    "!=",
    "or",
    "+",
    "position",
    "^",
    "precision",
    "remainder",
    "remove",
    "remove-duplicates",
    "remove-item",
    "replace-item",
    "reverse",
    "round",
    "scale-color",
    "sentence",
    "shade-of?",
    "sin",
    "sort",
    "sqrt",
    "standard-deviation",
    "sublist",
    "substring",
    "subtract-headings",
    "sum",
    "tan",
    "variance",
    "word",
    "wrap-color",
    "xor",
];

/// Whether NetLogo has made this a constant while it compiled: a literal, or a pure primitive of
/// constants, which it has folded ([`Scratch::is_constant`], without a scratch world).
pub(crate) fn is_constant(node: &Node) -> bool {
    static PURE_PRIMS: std::sync::OnceLock<Vec<Prim>> = std::sync::OnceLock::new();
    match node {
        Node::Const(_) => true,
        Node::Prim(p, args) => {
            let pure = PURE_PRIMS
                .get_or_init(|| PURE.iter().filter_map(|n| prims::primitive(n)).collect());
            (*p == Prim::Negate || pure.contains(p)) && args.iter().all(is_constant)
        }
        _ => false,
    }
}

/// What the check runs the primitives on: a world of its own, made once per compilation.
pub(crate) struct Scratch {
    world: World,
    io: Io,
    program: Program,
    pure: Vec<Prim>,
}

impl Scratch {
    pub(crate) fn new(layout: &Layout) -> Scratch {
        let topology = Topology::new((-1, 1), (-1, 1), true, true).expect("a 3 by 3 world");
        Scratch {
            world: World::new(topology, layout.clone(), 0),
            io: Io::default(),
            program: Program::default(),
            pure: PURE.iter().filter_map(|n| prims::primitive(n)).collect(),
        }
    }

    fn is_pure(&self, p: Prim) -> bool {
        // `(- 1)` is NetLogo's pure subtraction `0 - 1`, here a primitive of its own: `asin ((- 1) * 2)`
        // fails when the code compiles (7.0.4, recorded).
        p == Prim::Negate || self.pure.contains(&p)
    }

    /// Whether NetLogo has made this a constant by the time its parent is looked at: a literal,
    /// a pure primitive with no inputs (`(list)`), or a pure primitive whose inputs are all
    /// constants, which it has folded.
    fn is_constant(&self, node: &Node) -> bool {
        match node {
            Node::Const(_) => true,
            Node::Prim(p, args) => self.is_pure(*p) && args.iter().all(|a| self.is_constant(a)),
            _ => false,
        }
    }

    /// Runs `node`, a reporter whose inputs have been checked already, if NetLogo would fold it.
    /// The error is the text of the compile error.
    pub(crate) fn check(&mut self, node: &Node) -> Result<(), String> {
        let Node::Prim(p, args) = node else {
            return Ok(());
        };
        if args.is_empty() || !self.is_pure(*p) || !args.iter().all(|a| self.is_constant(a)) {
            return Ok(());
        }
        let mut machine = Machine::new(&self.program, &mut self.world, &mut self.io);
        let env = Env {
            agent: Agent::Observer,
            myself: None,
            frames: &[],
        };
        match machine.eval(node, env) {
            Ok(_) => Ok(()),
            // NetLogo words this "Runtime error: <message>" (a compile error, code 1001); the
            // prefix is the bridge's wrapper, which the tests' comparisons trim, so it
            // is left off.
            Err(e) => Err(e.to_string()),
        }
    }
}
