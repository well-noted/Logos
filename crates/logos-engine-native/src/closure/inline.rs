//! Anonymous procedures written in place as the input `foreach`, `map`, `filter`, `reduce`,
//! `sort-by` and `n-values` call, in a procedure whose locals are in the machine's slots: they
//! run in those slots, with no anonymous procedure made and no frame for each call.
//!
//! **Which.** An anonymous procedure written as the input of one of those primitives (commands
//! for `foreach`, a reporter for the others), which the primitive calls for each item or pair
//! and drops when it ends; nothing else can reach it, so no value, list or message ever holds
//! it. When every anonymous procedure in a procedure is written in such a place (or is a `map`
//! reporter that reads only its own inputs, which runs in slots of its own already), the
//! procedure's body is compiled from a copy in which each such anonymous procedure's inputs
//! and locals are locals of the procedure: its frame's slots come first, then each anonymous
//! procedure's, nested ones after the one they are in, and ones side by side in the same
//! slots, as they never run at once. Any other anonymous procedure (one stored, passed,
//! reported or run later) leaves the procedure as it was, its locals in frames.
//!
//! **Why it is the same.** Making an anonymous procedure is an allocation with no draw, no
//! read of the world and no error, so leaving it out changes nothing the model sees. The
//! primitive works out its inputs in the same order and calls the code the same number of
//! times with the same items (`prims/control.rs`, `prims/lists.rs`, [`crate::eval::Callee`]);
//! too few inputs give the same error at the same call, and a reporter runs as code that
//! can't take turns, as an anonymous reporter does. A call of a procedure from the code gets
//! slots after all of these, so a recursive call leaves them as they were. Inputs are written
//! at each call; a `let` local of one call is never read by the next, as NetLogo reads no
//! local before its `let`. Parallel mode and the profiler run what they ran before: parallel
//! mode runs the tree and the frames, and slotted code runs only outside it.
//!
//! `LOGOS_INLINE_LAMBDAS=0` turns this off, for comparing the two ways.

use std::sync::{Arc, OnceLock};

use crate::code::{Block, Lambda, LambdaBody, Node, Pattern, Place, Slot, Stmt, StmtKind};
use crate::prims::Prim;

/// Whether anonymous procedures written in place run in their procedure's slots: unless
/// `LOGOS_INLINE_LAMBDAS` is `0`.
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LOGOS_INLINE_LAMBDAS").is_none_or(|v| v != "0"))
}

/// Where a primitive with `n` inputs takes the anonymous procedure it calls in place, and
/// whether it is commands.
pub(super) fn lambda_input(prim: Prim, n: usize) -> Option<(usize, bool)> {
    match prim {
        Prim::Foreach if n >= 2 => Some((n - 1, true)),
        Prim::Map if n >= 2 => Some((0, false)),
        Prim::Filter | Prim::Reduce | Prim::SortBy if n == 2 => Some((0, false)),
        Prim::NValues if n == 2 => Some((1, false)),
        _ => None,
    }
}

/// A procedure's body with each anonymous procedure written where it is called in place
/// rewritten to run in the procedure's slots, after its frame of `frame` slots; with the
/// number of slots a call takes. `None` when it has none, or one that isn't written in such
/// a place, or an `every` (which keeps its time by the place of its statement, which a copy
/// would change).
pub(crate) fn rewrite(block: &Block, frame: usize) -> Option<(Block, usize)> {
    if !enabled() {
        return None;
    }
    let mut rw = Rewrite {
        offsets: vec![0],
        top: frame,
        max: frame,
        made: false,
        ok: true,
    };
    let block = rw.block(block);
    (rw.made && rw.ok && rw.max <= usize::from(u16::MAX)).then_some((block, rw.max))
}

struct Rewrite {
    /// For each level of frames, the first of its slots: the procedure's (0), then each
    /// anonymous procedure's it is in.
    offsets: Vec<usize>,
    /// The first slot not taken by the levels in `offsets`.
    top: usize,
    /// The most slots taken.
    max: usize,
    /// Whether any anonymous procedure was rewritten.
    made: bool,
    /// False when the body can't run this way.
    ok: bool,
}

impl Rewrite {
    fn block(&mut self, block: &[Stmt]) -> Block {
        block.iter().map(|st| self.stmt(st)).collect()
    }

    fn slot(&mut self, slot: Slot) -> Slot {
        match self.offsets.get(usize::from(slot.level)) {
            Some(first) => match u16::try_from(first + usize::from(slot.index)) {
                Ok(index) => Slot { level: 0, index },
                Err(_) => {
                    self.ok = false;
                    slot
                }
            },
            None => {
                self.ok = false;
                slot
            }
        }
    }

    fn pattern(&mut self, p: &Pattern) -> Pattern {
        match p {
            Pattern::One(slot) => Pattern::One(self.slot(*slot)),
            Pattern::Many(inner) => Pattern::Many(inner.iter().map(|p| self.pattern(p)).collect()),
        }
    }

    fn place(&mut self, p: &Place) -> Place {
        match p {
            Place::Local(slot) => Place::Local(self.slot(*slot)),
            Place::Many(inner) => Place::Many(inner.iter().map(|p| self.place(p)).collect()),
            Place::Global(_) | Place::Var(_) => p.clone(),
        }
    }

    fn stmt(&mut self, st: &Stmt) -> Stmt {
        let kind = match &st.kind {
            StmtKind::Let(p, v) => StmtKind::Let(self.pattern(p), self.node(v)),
            StmtKind::Set(p, v) => StmtKind::Set(self.place(p), self.node(v)),
            StmtKind::Call(i, args) => StmtKind::Call(*i, self.nodes(args)),
            StmtKind::Prim(prim, args) => {
                if *prim == Prim::Every {
                    self.ok = false;
                }
                StmtKind::Prim(*prim, self.prim_args(*prim, args))
            }
            StmtKind::Unsupported(_) | StmtKind::Compiled(_) => st.kind.clone(),
        };
        Stmt {
            kind,
            span: st.span.clone(),
        }
    }

    fn nodes(&mut self, nodes: &[Node]) -> Box<[Node]> {
        nodes.iter().map(|n| self.node(n)).collect()
    }

    fn node(&mut self, n: &Node) -> Node {
        match n {
            Node::Local(slot) => Node::Local(self.slot(*slot)),
            Node::Call(i, args) => Node::Call(*i, self.nodes(args)),
            Node::Prim(prim, args) => Node::Prim(*prim, self.prim_args(*prim, args)),
            Node::Commands(b) => Node::Commands(self.block(b)),
            Node::Reporter(r) => Node::Reporter(Box::new(self.node(r))),
            // Not called in place: the procedure keeps its frames.
            Node::Lambda(_) | Node::Scope(_) => {
                self.ok = false;
                n.clone()
            }
            Node::Const(_)
            | Node::Global(_)
            | Node::Var(_)
            | Node::Unsupported(_)
            | Node::Compiled(_) => n.clone(),
        }
    }

    /// A primitive's inputs, its anonymous procedure called in place rewritten to run in the
    /// slots.
    fn prim_args(&mut self, prim: Prim, args: &[Node]) -> Box<[Node]> {
        // A `map` reporter that reads only its own inputs runs in slots of its own already
        // (`slotted_map`), whatever level it is at.
        if let (Prim::Map, [Node::Lambda(l), ..]) = (prim, args)
            && args.len() >= 2
            && matches!(l.slotted, Some(super::LambdaCode::Reporter(_)))
            && super::reads_only_own(l)
        {
            let mut made: Vec<Node> = vec![args[0].clone()];
            made.extend(args[1..].iter().map(|a| self.node(a)));
            return made.into();
        }
        let at = match lambda_input(prim, args.len()) {
            // `reduce sentence`'s own path (`sentence_of_inputs`) makes the anonymous
            // procedure, so that one keeps its frames.
            Some((at, commands)) => match &args[at] {
                Node::Lambda(l)
                    if l.is_reporter() != commands
                        && self.in_place(l)
                        && !(prim == Prim::Reduce && super::sentence_of_inputs(&args[at])) =>
                {
                    Some(at)
                }
                _ => None,
            },
            None => None,
        };
        args.iter()
            .enumerate()
            .map(|(i, a)| match (&args[i], at == Some(i)) {
                (Node::Lambda(l), true) => self.lambda(l),
                _ => self.node(a),
            })
            .collect()
    }

    /// Whether an anonymous procedure called in place can run in the slots: one whose own
    /// level is the next.
    fn in_place(&self, l: &Lambda) -> bool {
        l.inline.is_none() && !l.has_stop && usize::from(l.level) == self.offsets.len()
    }

    /// An anonymous procedure with its inputs and locals in the slots from `top` on.
    fn lambda(&mut self, l: &Lambda) -> Node {
        let first = self.top;
        self.offsets.push(first);
        self.top = first + l.frame_size;
        self.max = self.max.max(self.top);
        let body = match &l.body {
            LambdaBody::Commands(b) => LambdaBody::Commands(self.block(b)),
            LambdaBody::Reporter(n) => LambdaBody::Reporter(self.node(n)),
        };
        self.offsets.pop();
        self.top = first;
        self.made = true;
        // More than `u16::MAX` slots in all fails `rewrite`, so this is only a placeholder.
        let first = u16::try_from(first).unwrap_or(u16::MAX);
        Node::Lambda(Arc::new(Lambda::rewritten(l, body, first)))
    }
}

/// Whether a body has an anonymous procedure rewritten to run in its slots, which then need
/// to be there for any call of it.
#[cfg_attr(not(feature = "jit"), allow(dead_code))]
pub(crate) fn has_inline(block: &[Stmt]) -> bool {
    fn node(n: &Node) -> bool {
        match n {
            Node::Lambda(l) => l.inline.is_some(),
            Node::Call(_, args) | Node::Prim(_, args) => args.iter().any(node),
            Node::Commands(b) => has_inline(b),
            Node::Reporter(r) => node(r),
            _ => false,
        }
    }
    block.iter().any(|st| match &st.kind {
        StmtKind::Let(_, v) | StmtKind::Set(_, v) => node(v),
        StmtKind::Call(_, args) | StmtKind::Prim(_, args) => args.iter().any(node),
        StmtKind::Unsupported(_) | StmtKind::Compiled(_) => false,
    })
}
