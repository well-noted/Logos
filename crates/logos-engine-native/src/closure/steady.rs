//! Reporters that only read, and what they call kept until they end.
//!
//! A model often names a list it puts together, `to-report my-pattern`, and reads it in a loop:
//! `foreach range length my-pattern [ i -> if item i my-pattern = 1 [ ... ] ]`. The list is then
//! put together again for every item, though nothing in the loop changes what it is made of.
//!
//! **Which.** A reporter procedure is steady when all it does is define and set locals of its
//! own, choose with `if` and `ifelse`, go through lists with anonymous procedures written in
//! place, and report, and every primitive it uses is in [`steady_prim`]: they read the running
//! agent's variables, globals and their inputs, and nothing else. The procedures it calls must
//! be steady too, and it may not come to call itself. While one runs, no variable of an agent
//! and no global changes, nothing is drawn, no other agent runs code (there is no `of` or `with`
//! in it), and no turn passes in `ask-concurrent` (a reporter never gives up its turn). So a
//! steady procedure without inputs that it calls, on its own or through others, reports the same
//! value every time, and `Machine::call_steady` keeps the value of the first call until the
//! outermost steady reporter ends. Only those with a loop are kept ([`Steady::kept`]): the
//! others cost about as much to work out as to find.
//!
//! **Why it is the same.** The first call is made where it was made before, so an error comes at
//! the same moment; an error ends the outermost reporter, as nothing in steady code catches one.
//! The calls left out would have changed nothing. A list kept is held as a variable would hold
//! it, so whoever changes a copy of it in place finds that it isn't the only one.
//!
//! A model that uses the `profiler` extension, which counts calls, has no procedure marked.

use crate::code::{Block, LambdaBody, Node, Pattern, Place, Program, Stmt, StmtKind};
use crate::prims::Prim;

/// What a call of a procedure does about values kept while a steady reporter runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Steady {
    /// A steady reporter that calls one that is kept: values are kept while it runs.
    pub(crate) keeps: bool,
    /// A steady reporter without inputs, with a loop: its value is kept while one that keeps runs.
    pub(crate) kept: bool,
}

impl Steady {
    #[inline(always)]
    pub(crate) fn any(self) -> bool {
        self.keeps || self.kept
    }
}

/// The primitives of steady code: each gives the same for the same inputs while no agent and no
/// global changes, and changes nothing, not even the count of the mouse's reads.
fn steady_prim(p: Prim) -> bool {
    matches!(
        p,
        Prim::Plus
            | Prim::Minus
            | Prim::Times
            | Prim::Divide
            | Prim::Negate
            | Prim::Power
            | Prim::Abs
            | Prim::Floor
            | Prim::Ceiling
            | Prim::Round
            | Prim::Int
            | Prim::Precision
            | Prim::Mod
            | Prim::Remainder
            | Prim::Sqrt
            | Prim::Exp
            | Prim::Ln
            | Prim::Log
            | Prim::Sin
            | Prim::Cos
            | Prim::Tan
            | Prim::Asin
            | Prim::Acos
            | Prim::Atan
            | Prim::Max
            | Prim::Min
            | Prim::Mean
            | Prim::Median
            | Prim::Sum
            | Prim::Variance
            | Prim::StandardDeviation
            | Prim::Eq
            | Prim::Ne
            | Prim::Lt
            | Prim::Gt
            | Prim::Le
            | Prim::Ge
            | Prim::And
            | Prim::Or
            | Prim::Xor
            | Prim::Not
            | Prim::IfElseValue
            | Prim::SelfAgent
            | Prim::IsBreed(_)
            | Prim::Ticks
            | Prim::WorldWidth
            | Prim::WorldHeight
            | Prim::MinPxcor
            | Prim::MaxPxcor
            | Prim::MinPycor
            | Prim::MaxPycor
            | Prim::List
            | Prim::Sentence
            | Prim::Fput
            | Prim::Lput
            | Prim::First
            | Prim::Last
            | Prim::ButFirst
            | Prim::ButLast
            | Prim::Item
            | Prim::Sublist
            | Prim::Length
            | Prim::Empty
            | Prim::Member
            | Prim::Position
            | Prim::Remove
            | Prim::RemoveItem
            | Prim::RemoveDuplicates
            | Prim::ReplaceItem
            | Prim::InsertItem
            | Prim::Reverse
            | Prim::Range
    )
}

/// The parts of a body, looked through with what is known of the program's procedures so far.
struct Look<'a> {
    /// The procedures found to be steady.
    steady: &'a [bool],
    /// Whether a loop was met.
    loops: bool,
    /// The procedures called.
    calls: Vec<usize>,
}

impl Look<'_> {
    fn block(&mut self, block: &Block, reports: bool) -> bool {
        block.iter().all(|st| self.stmt(st, reports))
    }

    /// Whether a statement is steady; `reports` says whether `report` may be in it: it may not
    /// in an anonymous procedure.
    fn stmt(&mut self, st: &Stmt, reports: bool) -> bool {
        match &st.kind {
            StmtKind::Let(p, v) => local_pattern(p) && self.node(v),
            StmtKind::Set(p, v) => local_place(p) && self.node(v),
            StmtKind::Prim(Prim::Report, args) => reports && args.iter().all(|a| self.node(a)),
            StmtKind::Prim(Prim::If | Prim::IfElse, args) => args.iter().all(|a| match a {
                Node::Commands(b) => self.block(b, reports),
                a => self.node(a),
            }),
            StmtKind::Prim(Prim::Foreach, args) => self.in_place(Prim::Foreach, args),
            _ => false,
        }
    }

    fn node(&mut self, n: &Node) -> bool {
        match n {
            Node::Const(_) | Node::Local(_) | Node::Global(_) | Node::Var(_) => true,
            Node::Call(i, args) => {
                self.calls.push(*i);
                self.steady[*i] && args.iter().all(|a| self.node(a))
            }
            Node::Prim(Prim::IfElseValue, args) => args.iter().all(|a| match a {
                Node::Reporter(r) => self.node(r),
                a => self.node(a),
            }),
            Node::Prim(p @ (Prim::Map | Prim::Filter | Prim::Reduce | Prim::NValues), args) => {
                self.in_place(*p, args)
            }
            Node::Prim(p, args) => steady_prim(*p) && args.iter().all(|a| self.node(a)),
            _ => false,
        }
    }

    /// A primitive that calls an anonymous procedure written as its input.
    fn in_place(&mut self, prim: Prim, args: &[Node]) -> bool {
        self.loops = true;
        let Some((at, _)) = super::inline::lambda_input(prim, args.len()) else {
            return false;
        };
        args.iter().enumerate().all(|(i, a)| match a {
            Node::Lambda(l) if i == at && !l.has_stop => match &l.body {
                LambdaBody::Commands(b) => self.block(b, false),
                LambdaBody::Reporter(r) => self.node(r),
            },
            a => i != at && self.node(a),
        })
    }
}

fn local_pattern(p: &Pattern) -> bool {
    match p {
        Pattern::One(_) => true,
        Pattern::Many(inner) => inner.iter().all(local_pattern),
    }
}

fn local_place(p: &Place) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Many(inner) => inner.iter().all(local_place),
        Place::Global(_) | Place::Var(_) => false,
    }
}

/// Marks the program's steady reporters. For a program whose procedures are as they will run.
pub(crate) fn mark(program: &mut Program) {
    let procedures = &mut program.procedures;
    let n = procedures.len();
    // One that calls another is found once the other is; one that comes to call itself never is.
    // So the procedures it calls are all marked before it.
    let (mut steady, mut loops, mut keeps) = (vec![false; n], vec![false; n], vec![false; n]);
    loop {
        let mut found = false;
        for i in 0..n {
            if steady[i] || !procedures[i].reporter {
                continue;
            }
            let mut look = Look {
                steady: &steady,
                loops: false,
                calls: Vec::new(),
            };
            if !look.block(&procedures[i].body, true) {
                continue;
            }
            let Look {
                loops: own, calls, ..
            } = look;
            loops[i] = own || calls.iter().any(|&c| loops[c]);
            keeps[i] = calls
                .iter()
                .any(|&c| keeps[c] || (loops[c] && procedures[c].params == 0));
            steady[i] = true;
            found = true;
        }
        if !found {
            break;
        }
    }
    for (i, p) in procedures.iter_mut().enumerate() {
        p.steady = Steady {
            keeps: keeps[i],
            kept: loops[i] && p.params == 0,
        };
    }
}
