//! The generator: a body, a condition or a reporter as one Cranelift function, and the
//! small functions that lead into a procedure's ([`slot_entry`], [`direct_entry`]).
//!
//! [`native_stmt`] and [`native_cond`] say what compiles; [`Gen`] emits it. A number is worked
//! out in one of two ways ([`Mode`]). Inside a comparison whose sides have no effects, any
//! read that doesn't give a number goes to the comparison's closure, which works it out
//! again (`Bail`). Anywhere else each read that misses is made again by the engine's code for
//! that one read, and the errors of arithmetic come from the engine's functions (`Exact`),
//! so what ran before, effects included, is never run again.

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::types::{F64, I8, I16, I32, I64};
use cranelift_codegen::ir::{
    self, AbiParam, AliasRegion, AliasRegionData, Block as Label, BlockArg, InstBuilder,
    MemFlagsData, SigRef, Signature, StackSlot, StackSlotData, StackSlotKind, UserFuncName,
};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};

use super::super::*;
use super::helpers::{self, CallSite, Fault, Fell, KeptPart, Leaf, Target};
use super::layout::{self, Col, Lay};
use super::store::{Store, target};
use super::{Kind, Parts};
use crate::world::{LinkVar, PatchVar, TurtleVar};

/// A value in the function being made.
type V = ir::Value;

const VALUE: i64 = layout::VALUE as i64;

// --- What compiles --------------------------------------------------------------------------

/// Whether [`walk_constant`] would keep this part for the walk.
fn is_walk_constant(cx: &Ctx, node: &Node) -> bool {
    cx.walk.get()
        && !matches!(node, Node::Const(_) | Node::Global(_) | Node::Local(_))
        && same_for_every_member(node)
        && reads_of(node)
}

/// `[ v ] of myself`.
fn of_myself(node: &Node) -> Option<AgentVar> {
    match node {
        Node::Prim(Prim::Of, args) => match &args[..] {
            [Node::Reporter(r), Node::Prim(Prim::Myself, none)] if none.is_empty() => match **r {
                Node::Var(v) => Some(v),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// A number link code reads through the engine with no closure ([`helpers::h_link_read`]):
/// `[ v ] of end1`, `[ v ] of end2`, `link-heading` and `link-length`, run by a link.
fn link_read(kind: Kind, node: &Node) -> Option<helpers::LinkRead> {
    if kind != Kind::Link {
        return None;
    }
    match node {
        Node::Prim(Prim::LinkHeading, none) if none.is_empty() => Some(helpers::LinkRead::Heading),
        Node::Prim(Prim::LinkLength, none) if none.is_empty() => Some(helpers::LinkRead::Length),
        Node::Prim(Prim::Of, args) => match &args[..] {
            [
                Node::Reporter(r),
                Node::Var(AgentVar::Link(end @ (LinkVar::End1 | LinkVar::End2))),
            ] => match **r {
                Node::Var(var) => Some(helpers::LinkRead::End {
                    first: *end == LinkVar::End1,
                    var,
                }),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// `[ expr ] of t` with `t` a local in the slots, written as it is or inside the check that
/// refuses agents the reporter isn't for ([`Prim::ForAgents`]): the local's slot, `expr`, and
/// the kinds of agent the check lets through (all when there is none), as bits: turtles 4,
/// links 1.
fn of_local<'n>(cx: &Ctx, node: &'n Node) -> Option<(usize, &'n Node, u8)> {
    let Node::Prim(Prim::Of, args) = node else {
        return None;
    };
    let [Node::Reporter(expr), target] = &args[..] else {
        return None;
    };
    let (slot, class) = match target {
        Node::Local(slot) => (slot, u8::MAX),
        Node::Prim(Prim::ForAgents(class), inner) => match &inner[..] {
            [Node::Local(slot)] => (slot, *class),
            _ => return None,
        },
        _ => return None,
    };
    in_slots(cx, *slot).then_some((usize::from(slot.index), &**expr, class))
}

/// The kinds of agent, of turtles and links, `[ expr ] of t` ([`of_local`]) is worked out
/// in place for: [turtles, links]. In a comparison (`bail`) `expr` must be pure for the kind
/// ([`pure_num`]), as a miss anywhere goes to the comparison's closure. Anywhere else each
/// read in it that misses is made again by itself, so any number does; but for a value given
/// to `set`, `let`, `report` or a procedure (`value`), only one that is a number or an error,
/// never another value: arithmetic and a link's own reads.
fn of_kinds(cx: &Ctx, node: &Node, bail: bool, value: bool) -> [bool; 2] {
    let Some((_, expr, class)) = of_local(cx, node) else {
        return [false; 2];
    };
    [(Kind::Turtle, 4), (Kind::Link, 1)].map(|(kind, bit)| {
        class & bit != 0
            && if bail {
                pure_num(cx, kind, expr)
            } else {
                number_consumer(expr).is_some()
                    || link_read(kind, expr).is_some()
                    || (!value
                        && (matches!(
                            expr,
                            Node::Const(Value::Number(_)) | Node::Var(_) | Node::Call(..)
                        ) || of_myself(expr).is_some()
                            || of_local(cx, expr).is_some()))
            }
    })
}

/// What is asked of the agent in [`of_truth`]: a call of a reporter procedure with its inputs, or
/// a condition worked out in place.
#[derive(Clone, Copy)]
enum Asked<'n> {
    Call(usize, &'n [Node]),
    Cond(&'n Node),
}

/// `[ r inputs ] of t` ([`of_local`]) with `r` a reporter procedure, or `[ a < b ] of t`, as a
/// condition ([`Gen::of_agent_truth`]): the local's slot, what is asked, and the kinds of agent
/// as bits.
fn of_truth<'n>(cx: &Ctx, node: &'n Node) -> Option<(usize, Asked<'n>, u8)> {
    let (slot, asked, class) = of_local(cx, node)?;
    let (asked, class) = match asked {
        Node::Call(index, args) => (Asked::Call(*index, &args[..]), class),
        _ if truth(asked).is_some() => {
            let native = [(Kind::Turtle, 4), (Kind::Link, 1)]
                .into_iter()
                .filter(|(kind, _)| native_cond(cx, *kind, asked))
                .fold(0, |bits, (_, bit)| bits | bit);
            (Asked::Cond(asked), class & native)
        }
        _ => return None,
    };
    (class & 5 != 0).then_some((slot, asked, class))
}

/// Whether [`of_kinds`] works `[ expr ] of t` out in place for some kind of agent.
fn of_here(cx: &Ctx, node: &Node, bail: bool, value: bool) -> bool {
    of_kinds(cx, node, bail, value) != [false; 2]
}

/// The variable a name that turtles and links both have is for an agent of this kind.
fn theirs(kind: Kind, var: AgentVar) -> AgentVar {
    match (kind, var) {
        (Kind::Turtle, AgentVar::TurtleOrLink(v, _)) => AgentVar::Turtle(v),
        (Kind::Link, AgentVar::TurtleOrLink(_, v)) => AgentVar::Link(v),
        _ => var,
    }
}

/// Whether an agent of this kind reads the variable as a number where it is kept.
fn reads(kind: Kind, var: AgentVar) -> bool {
    match (kind, theirs(kind, var)) {
        (
            Kind::Patch | Kind::Turtle,
            AgentVar::Patch(
                PatchVar::Own(_) | PatchVar::Pcolor | PatchVar::Pxcor | PatchVar::Pycor,
            ),
        ) => true,
        (Kind::Turtle, AgentVar::Turtle(v)) => matches!(
            v,
            TurtleVar::Own(_)
                | TurtleVar::BreedOwn(_)
                | TurtleVar::Who
                | TurtleVar::Color
                | TurtleVar::Heading
                | TurtleVar::Xcor
                | TurtleVar::Ycor
                | TurtleVar::Size
                | TurtleVar::PenSize
        ),
        (Kind::Link, AgentVar::Link(LinkVar::Own(_) | LinkVar::BreedOwn(_))) => true,
        _ => false,
    }
}

/// Whether the variable is one of the agent's own or its breed's, kept in a column the code
/// reads and sets in place.
fn own(kind: Kind, var: AgentVar) -> bool {
    matches!(
        (kind, theirs(kind, var)),
        (
            Kind::Patch | Kind::Turtle,
            AgentVar::Patch(PatchVar::Own(_))
        ) | (
            Kind::Turtle,
            AgentVar::Turtle(TurtleVar::Own(_) | TurtleVar::BreedOwn(_))
        ) | (
            Kind::Link,
            AgentVar::Link(LinkVar::Own(_) | LinkVar::BreedOwn(_))
        )
    )
}

/// Whether the variable is a color kept in a column the code sets in place, once the number is
/// one of the colors ([`Gen::store_number`]).
fn a_color(kind: Kind, var: AgentVar) -> bool {
    matches!(
        (kind, theirs(kind, var)),
        (
            Kind::Patch | Kind::Turtle,
            AgentVar::Patch(PatchVar::Pcolor)
        ) | (Kind::Turtle, AgentVar::Turtle(TurtleVar::Color))
    )
}

/// The commands that move or turn the turtle running them by numbers: which, and the numbers.
fn step(kind: Kind, prim: Prim, args: &[Node]) -> Option<(usize, &[Node])> {
    use helpers::{Step, h_step};
    if kind != Kind::Turtle {
        return None;
    }
    let f = match (prim, args.len()) {
        (Prim::Forward, 1) => h_step::<{ Step::Forward as u8 }> as *const () as usize,
        (Prim::Back, 1) => h_step::<{ Step::Back as u8 }> as *const () as usize,
        (Prim::Right, 1) => h_step::<{ Step::Right as u8 }> as *const () as usize,
        (Prim::Left, 1) => h_step::<{ Step::Left as u8 }> as *const () as usize,
        (Prim::SetXY, 2) => h_step::<{ Step::SetXY as u8 }> as *const () as usize,
        _ => return None,
    };
    Some((f, args))
}

/// `[ v ] of` the patch at, ahead of, or to one side of the turtle or patch running the code,
/// with `v` a patch's variable read in place and the numbers that say where worked out in a
/// comparison ([`pure_num`]): the variable, the engine's function that finds the patch
/// ([`helpers::h_there`]) and those numbers. Reading it again changes nothing, so a miss goes
/// to the closure.
fn there<'n>(cx: &Ctx, kind: Kind, node: &'n Node) -> Option<(PatchVar, usize, &'n [Node])> {
    let Node::Prim(Prim::Of, args) = node else {
        return None;
    };
    let [Node::Reporter(what), patch] = &args[..] else {
        return None;
    };
    let Node::Var(var @ AgentVar::Patch(v)) = **what else {
        return None;
    };
    let (f, place) = patch_near(cx, kind, patch)?;
    reads(Kind::Patch, var).then_some((v, f, place))
}

/// `patch-at`, `patch-ahead`, `patch-right-and-ahead` or `patch-left-and-ahead` with numbers
/// worked out in a comparison: the engine's function that finds the patch, and those numbers.
fn patch_near<'n>(cx: &Ctx, kind: Kind, node: &'n Node) -> Option<(usize, &'n [Node])> {
    use helpers::{There, h_there};
    let Node::Prim(prim, place) = node else {
        return None;
    };
    let f = match (prim, place.len(), kind) {
        (Prim::PatchAt, 2, Kind::Patch | Kind::Turtle) => {
            h_there::<{ There::At as u8 }> as *const () as usize
        }
        (Prim::PatchAhead, 1, Kind::Turtle) => {
            h_there::<{ There::Ahead as u8 }> as *const () as usize
        }
        (Prim::PatchRightAndAhead, 2, Kind::Turtle) => {
            h_there::<{ There::RightAndAhead as u8 }> as *const () as usize
        }
        (Prim::PatchLeftAndAhead, 2, Kind::Turtle) => {
            h_there::<{ There::LeftAndAhead as u8 }> as *const () as usize
        }
        _ => return None,
    };
    place
        .iter()
        .all(|a| pure_num(cx, kind, a))
        .then_some((f, &place[..]))
}

/// `ask` of one patch near the agent, or the one it is on, whose block only sets the patch's own
/// variables to numbers, or to true or false, read where they are kept (constants, locals and
/// globals), or its color to a number. All are read before the first is set, and setting them
/// again changes nothing, so a miss anywhere goes to the statement's closure.
struct AskPatch<'n> {
    /// As [`patch_near`] gives it; `None` for `patch-here`.
    near: Option<(usize, &'n [Node])>,
    sets: Vec<(PatchVar, &'n Node)>,
}

fn ask_patch<'n>(cx: &Ctx, kind: Kind, prim: Prim, args: &'n [Node]) -> Option<AskPatch<'n>> {
    let (Prim::Ask, [target, Node::Commands(block)]) = (prim, args) else {
        return None;
    };
    let near = match target {
        Node::Prim(Prim::PatchHere, none) if none.is_empty() && kind == Kind::Turtle => None,
        _ => Some(patch_near(cx, kind, target)?),
    };
    let set = |st: &'n Stmt| match &st.kind {
        StmtKind::Set(Place::Var(AgentVar::Patch(var)), value) => {
            let kept = match value {
                Node::Const(Value::Number(_)) | Node::Global(_) => true,
                Node::Local(slot) => in_slots(cx, *slot),
                _ => false,
            };
            (matches!(var, PatchVar::Own(_) | PatchVar::Pcolor) && kept).then_some((*var, value))
        }
        _ => None,
    };
    let sets = block.iter().map(set).collect::<Option<Vec<_>>>()?;
    (!sets.is_empty()).then_some(AskPatch { near, sets })
}

/// Whether a local is in the slots the code reads in place.
fn in_slots(cx: &Ctx, slot: Slot) -> bool {
    cx.slots && slot.level == cx.own
}

/// The two coordinates that say where an agent is.
fn own_place(kind: Kind) -> Option<[AgentVar; 2]> {
    match kind {
        Kind::Turtle => Some([TurtleVar::Xcor, TurtleVar::Ycor].map(AgentVar::Turtle)),
        Kind::Patch => Some([PatchVar::Pxcor, PatchVar::Pycor].map(AgentVar::Patch)),
        _ => None,
    }
}

/// The number primitives machine code works out beyond arithmetic: rounding in place,
/// `mod` and `remainder` with their check for 0, and the rest through the closures' functions.
fn jit_number(p: Prim, inputs: usize) -> bool {
    matches!(
        (p, inputs),
        (
            Prim::Floor
                | Prim::Ceiling
                | Prim::Round
                | Prim::Int
                | Prim::Ln
                | Prim::Tan
                | Prim::Asin
                | Prim::Acos,
            1
        ) | (Prim::Mod | Prim::Remainder | Prim::Atan, 2)
    )
}

/// Whether a number is worked out in machine code with no effect and no error of its own,
/// so a comparison it is in can still be handed to its closure.
fn pure_num(cx: &Ctx, kind: Kind, node: &Node) -> bool {
    pure(cx, kind, node, false)
}

/// Whether both sides of a comparison are such numbers. There the mouse may be read too: reads
/// of it are counted, and the comparison takes back the counts of those it made when its closure
/// takes over ([`Gen::mouse_reads`]).
fn pure_sides(cx: &Ctx, kind: Kind, args: &[Node]) -> bool {
    args.len() == 2 && args.iter().all(|a| pure(cx, kind, a, true))
}

/// Whether a part of a comparison reads the mouse.
fn reads_mouse(node: &Node) -> bool {
    match node {
        Node::Prim(Prim::MouseXcor | Prim::MouseYcor, _) => true,
        Node::Prim(_, args) => args.iter().any(reads_mouse),
        _ => false,
    }
}

/// [`pure_num`], and with `mouse` the mouse's coordinates outside an `of`.
fn pure(cx: &Ctx, kind: Kind, node: &Node, mouse: bool) -> bool {
    if is_walk_constant(cx, node) {
        return true;
    }
    match node {
        Node::Const(Value::Number(_)) | Node::Local(_) | Node::Global(_) => true,
        Node::Var(var) => reads(kind, *var),
        Node::Prim(p, args) if args.is_empty() && is_bound(*p) => true,
        Node::Prim(Prim::Dx | Prim::Dy, none) if none.is_empty() => kind == Kind::Turtle,
        Node::Prim(Prim::MouseXcor | Prim::MouseYcor, none) if none.is_empty() => mouse,
        Node::Prim(Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide, args)
            if args.len() == 2 =>
        {
            pure(cx, kind, &args[0], mouse) && pure(cx, kind, &args[1], mouse)
        }
        Node::Prim(Prim::Negate | Prim::Abs | Prim::Sin | Prim::Cos | Prim::Sqrt, args)
            if args.len() == 1 =>
        {
            pure(cx, kind, &args[0], mouse)
        }
        Node::Prim(Prim::Power, args) if args.len() == 2 => {
            pure(cx, kind, &args[0], mouse) && pure(cx, kind, &args[1], mouse)
        }
        Node::Prim(Prim::Exp, args) if args.len() == 1 => pure(cx, kind, &args[0], mouse),
        Node::Prim(Prim::DistanceXY, args) if args.len() == 2 && own_place(kind).is_some() => {
            pure(cx, kind, &args[0], mouse) && pure(cx, kind, &args[1], mouse)
        }
        Node::Prim(Prim::ScaleColor, args) if args.len() == 4 => {
            args.iter().all(|a| pure(cx, kind, a, mouse))
        }
        Node::Prim(p, args) if jit_number(*p, args.len()) => {
            args.iter().all(|a| pure(cx, kind, a, mouse))
        }
        _ => {
            of_myself(node).is_some()
                || link_read(kind, node).is_some()
                || of_here(cx, node, true, false)
                || there(cx, kind, node).is_some()
                || here(kind, node, Prim::Count).is_some()
                || kept_in(cx, node)
                || distance_kept(cx, kind, node).is_some()
                || neighbor_sum(kind, node).is_some()
        }
    }
}

/// Whether the primitive is one of the world's bounds or its size.
fn is_bound(p: Prim) -> bool {
    matches!(
        p,
        Prim::MinPxcor
            | Prim::MaxPxcor
            | Prim::MinPycor
            | Prim::MaxPycor
            | Prim::WorldWidth
            | Prim::WorldHeight
    )
}

/// `[ v ] of a`, `item i a`, `first a` and `last a` with `a` and `i` constants, the agent's
/// variables, globals or locals in the slots, or `a` an item so read: what an [`Operand`] reads
/// where it is kept, with no call of a closure.
fn kept_in(cx: &Ctx, node: &Node) -> bool {
    let kept = |node: &Node| match node {
        Node::Const(_) | Node::Var(_) | Node::Global(_) => true,
        Node::Local(slot) => in_slots(cx, *slot),
        _ => false,
    };
    let list = |node: &Node| {
        kept(node)
            || matches!(node, Node::Prim(Prim::Item, args) if args.len() == 2) && kept_in(cx, node)
    };
    match node {
        Node::Prim(Prim::Item, args) if args.len() == 2 => kept(&args[0]) && list(&args[1]),
        Node::Prim(Prim::First | Prim::Last, args) if args.len() == 1 => list(&args[0]),
        _ => of_read_in_place(node).is_some_and(|(_, agent)| kept(agent)),
    }
}

/// `item n L` with `n` worked out in machine code and `L` a local in the slots or a global: the
/// index, and where the list is.
fn item_worked_out<'n>(cx: &Ctx, node: &'n Node) -> Option<(&'n Node, Leaf)> {
    let Node::Prim(Prim::Item, args) = node else {
        return None;
    };
    let [index, list] = &args[..] else {
        return None;
    };
    number_consumer(index)?;
    let list = match list {
        Node::Local(slot) if in_slots(cx, *slot) => Leaf::Slot(usize::from(slot.index)),
        Node::Global(i) => Leaf::Global(*i),
        _ => return None,
    };
    Some((index, list))
}

/// `distance a`, with `a` a variable of the agent's, a global, a local in the slots or `myself`:
/// where the other agent is named, `None` for `myself`.
fn distance_kept<'a>(cx: &Ctx, kind: Kind, node: &'a Node) -> Option<Option<&'a Node>> {
    let Node::Prim(Prim::Distance, args) = node else {
        return None;
    };
    let [to] = &args[..] else {
        return None;
    };
    own_place(kind)?;
    match to {
        Node::Prim(Prim::Myself, none) if none.is_empty() => Some(None),
        Node::Var(_) | Node::Global(_) => Some(Some(to)),
        Node::Local(slot) if in_slots(cx, *slot) => Some(Some(to)),
        _ => None,
    }
}

/// `sum [ v ] of neighbors` or `neighbors4`: whether of all eight, and the variable.
fn neighbor_sum(kind: Kind, node: &Node) -> Option<(bool, PatchVar)> {
    own_place(kind)?;
    match node {
        Node::Prim(Prim::NeighborSum(var), _) => Some((true, *var)),
        Node::Prim(Prim::NeighborSum4(var), _) => Some((false, *var)),
        _ => None,
    }
}

/// `count` or `any?` of the turtles on the patch a patch or turtle is on.
fn here(kind: Kind, node: &Node, asks: Prim) -> Option<near::Here> {
    match node {
        Node::Prim(prim, _) if *prim == asks && matches!(kind, Kind::Patch | Kind::Turtle) => {
            near::Here::of(node)
        }
        _ => None,
    }
}

/// An agent's own variable, a global or a local in the slots, against a string written in place,
/// in either order.
fn own_against_string(cx: &Ctx, kind: Kind, args: &[Node]) -> Option<(Leaf, std::sync::Arc<str>)> {
    let ([kept, Node::Const(Value::String(k))] | [Node::Const(Value::String(k)), kept]) = args
    else {
        return None;
    };
    match kept {
        Node::Var(var) if !own(kind, *var) => None,
        kept => Some((plain(cx, kind, kept)?, k.clone())),
    }
}

/// `heading < towardsxy x y` and its kin: the number compared and the point, all read in machine
/// code. Which side of the point the number is on is found without the point's heading wherever
/// that is certain ([`helpers::h_heading_side`]).
fn against_towards<'a>(
    cx: &Ctx,
    kind: Kind,
    prim: Prim,
    args: &'a [Node],
) -> Option<[&'a Node; 3]> {
    let [heading, Node::Prim(Prim::TowardsXY, point)] = args else {
        return None;
    };
    let [x, y] = &point[..] else {
        return None;
    };
    let found = [heading, x, y];
    (matches!(prim, Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge)
        && own_place(kind).is_some()
        && found.iter().all(|node| pure_num(cx, kind, node)))
    .then_some(found)
}

/// A value kept in place against `nobody`, in either order.
fn against_nobody(cx: &Ctx, kind: Kind, args: &[Node]) -> Option<Leaf> {
    let ([kept, Node::Const(Value::Nobody)] | [Node::Const(Value::Nobody), kept]) = args else {
        return None;
    };
    match kept {
        Node::Var(var) if !own(kind, *var) => None,
        kept => plain(cx, kind, kept),
    }
}

/// Whether both sides of `=` or `!=` are read where they are kept, or are constants, so they are
/// compared with no copy and no call of a closure ([`helpers::h_equal`]).
fn kept_sides(cx: &Ctx, kind: Kind, args: &[Node]) -> bool {
    let held = |var: AgentVar| {
        [Kind::Patch, Kind::Turtle, Kind::Link]
            .iter()
            .any(|kind| own(*kind, var))
    };
    let kept = |node: &Node| match node {
        Node::Const(_) => true,
        Node::Var(var) => own(kind, *var),
        node => match of_read_in_place(node) {
            Some((var, _)) => held(var) && kept_in(cx, node),
            None => plain(cx, kind, node).is_some() || kept_in(cx, node),
        },
    };
    args.len() == 2 && args.iter().all(kept)
}

/// Whether `=` or `!=` is worked out so from the start: its sides can't both be numbers.
fn kept_equality(cx: &Ctx, kind: Kind, prim: Prim, args: &[Node]) -> bool {
    matches!(prim, Prim::Eq | Prim::Ne) && !pure_sides(cx, kind, args) && kept_sides(cx, kind, args)
}

fn comparison(prim: Prim) -> bool {
    matches!(
        prim,
        Prim::Eq | Prim::Ne | Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge
    )
}

/// Whether any part of a condition is worked out in machine code.
pub(super) fn native_cond(cx: &Ctx, kind: Kind, node: &Node) -> bool {
    match node {
        Node::Prim(Prim::And | Prim::Or, args) if args.len() == 2 => {
            native_cond(cx, kind, &args[0]) || native_cond(cx, kind, &args[1])
        }
        Node::Prim(Prim::Not, args) if args.len() == 1 => native_cond(cx, kind, &args[0]),
        Node::Prim(Prim::Eq | Prim::Ne, args)
            if own_against_string(cx, kind, args).is_some()
                || against_nobody(cx, kind, args).is_some() =>
        {
            true
        }
        Node::Prim(prim, args) if comparison(*prim) && args.len() == 2 => {
            pure_sides(cx, kind, args)
                || kept_equality(cx, kind, *prim, args)
                || against_towards(cx, kind, *prim, args).is_some()
        }
        // True or false read where it is kept.
        Node::Var(var) => own(kind, *var),
        Node::Local(slot) => in_slots(cx, *slot),
        Node::Global(_) | Node::Call(..) => true,
        _ if of_truth(cx, node).is_some() => true,
        _ if here(kind, node, Prim::Any).is_some() => true,
        _ => Choice::of(node).is_some_and(|choice| {
            native_cond(cx, kind, choice.otherwise)
                || choice
                    .branches
                    .iter()
                    .any(|(c, value)| native_cond(cx, kind, c) || native_cond(cx, kind, value))
        }),
    }
}

/// How many arithmetic steps a number worked out in a comparison takes ([`pure_num`]), each
/// of which [`Gen::num`] counts as a part in machine code.
fn steps(cx: &Ctx, node: &Node) -> usize {
    if is_walk_constant(cx, node) {
        return 0;
    }
    if kept_in(cx, node)
        || matches!(
            node,
            Node::Prim(
                Prim::Distance | Prim::NeighborSum(_) | Prim::NeighborSum4(_),
                _
            )
        )
    {
        return 1;
    }
    match node {
        Node::Prim(Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide, args)
            if args.len() == 2 =>
        {
            1 + steps(cx, &args[0]) + steps(cx, &args[1])
        }
        Node::Prim(prim, args) if args.len() == 1 && unary_number(*prim) => 1 + steps(cx, &args[0]),
        Node::Prim(Prim::Power | Prim::DistanceXY, args) if args.len() == 2 => {
            1 + steps(cx, &args[0]) + steps(cx, &args[1])
        }
        Node::Prim(Prim::Exp, args) if args.len() == 1 => 1 + steps(cx, &args[0]),
        Node::Prim(Prim::ScaleColor, args) if args.len() == 4 => {
            1 + args.iter().map(|a| steps(cx, a)).sum::<usize>()
        }
        Node::Prim(p, args) if jit_number(*p, args.len()) => {
            1 + args.iter().map(|a| steps(cx, a)).sum::<usize>()
        }
        // [`there`], the only `of` with a primitive's numbers in a comparison.
        Node::Prim(Prim::Of, args) => match &args[..] {
            [Node::Reporter(_), Node::Prim(prim, place)] if *prim != Prim::Myself => {
                1 + place.iter().map(|a| steps(cx, a)).sum::<usize>()
            }
            _ => 0,
        },
        Node::Prim(Prim::Dx | Prim::Dy, _) => 1,
        _ if near::counted(node) => 1,
        _ => 0,
    }
}

/// How many parts of a condition are worked out in machine code, and how many are calls of
/// closures, as [`Gen::cond`] counts them when it emits the condition.
pub(super) fn cond_parts(cx: &Ctx, kind: Kind, node: &Node) -> (usize, usize) {
    match node {
        Node::Const(Value::Boolean(_)) => (0, 0),
        Node::Prim(Prim::And | Prim::Or, args) if args.len() == 2 => {
            let (a, b) = (
                cond_parts(cx, kind, &args[0]),
                cond_parts(cx, kind, &args[1]),
            );
            (a.0 + b.0, a.1 + b.1)
        }
        Node::Prim(Prim::Not, args) if args.len() == 1 => cond_parts(cx, kind, &args[0]),
        Node::Prim(Prim::Eq | Prim::Ne, args)
            if own_against_string(cx, kind, args).is_some()
                || against_nobody(cx, kind, args).is_some() =>
        {
            (1, 0)
        }
        Node::Prim(prim, args) if kept_equality(cx, kind, *prim, args) => (1, 0),
        Node::Prim(prim, args) if against_towards(cx, kind, *prim, args).is_some() => {
            let inputs = against_towards(cx, kind, *prim, args).expect("matched above");
            (2 + inputs.iter().map(|a| steps(cx, a)).sum::<usize>(), 0)
        }
        Node::Prim(prim, args) if comparison(*prim) && pure_sides(cx, kind, args) => {
            (1 + steps(cx, &args[0]) + steps(cx, &args[1]), 0)
        }
        Node::Var(var) if own(kind, *var) => (1, 0),
        Node::Local(slot) if in_slots(cx, *slot) => (1, 0),
        Node::Global(_) | Node::Call(..) => (1, 0),
        _ if of_truth(cx, node).is_some() => (1, 0),
        _ if here(kind, node, Prim::Any).is_some() => (1, 0),
        _ => match Choice::of(node) {
            Some(choice) => choice
                .branches
                .iter()
                .flat_map(|(c, value)| [*c, *value])
                .chain([choice.otherwise])
                .map(|part| cond_parts(cx, kind, part))
                .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1)),
            None => (0, 1),
        },
    }
}

/// A condition as `val` compiles one that is used as a value: the primitive its inputs are
/// checked for.
fn truth(node: &Node) -> Option<Prim> {
    match node {
        Node::Prim(
            Prim::Eq | Prim::Ne | Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge | Prim::And | Prim::Or,
            args,
        ) if args.len() == 2 => Some(Prim::Eq),
        Node::Prim(Prim::Not, args) if args.len() == 1 => Some(Prim::Not),
        _ => None,
    }
}

/// A value read where it is kept, as a number when it is one.
fn plain(cx: &Ctx, kind: Kind, node: &Node) -> Option<Leaf> {
    match node {
        Node::Var(var) if reads(kind, *var) => Some(Leaf::Var(*var)),
        Node::Local(slot) if in_slots(cx, *slot) => Some(Leaf::Slot(usize::from(slot.index))),
        Node::Global(i) => Some(Leaf::Global(*i)),
        _ => None,
    }
}

/// Whether some of a value given to `set`, `let`, `report` or a procedure, or reported by
/// the reporter of an `of`, is worked out in machine code.
pub(super) fn native_value(cx: &Ctx, kind: Kind, node: &Node) -> bool {
    number_consumer(node).is_some()
        || matches!(node, Node::Const(Value::Number(_)) | Node::Call(..))
        || (truth(node).is_some() && native_cond(cx, kind, node))
        || plain(cx, kind, node).is_some()
        || link_read(kind, node).is_some()
        || of_here(cx, node, false, true)
        || there(cx, kind, node).is_some()
        || kept_in(cx, node)
        || distance_kept(cx, kind, node).is_some()
        || Choice::of(node).is_some_and(|choice| {
            native_value(cx, kind, choice.otherwise)
                || choice
                    .branches
                    .iter()
                    .any(|(c, value)| native_cond(cx, kind, c) || native_value(cx, kind, value))
        })
}

/// `ifelse`'s conditions and blocks, when every block is one.
#[allow(clippy::type_complexity)]
fn branches(args: &[Node]) -> Option<(Vec<(&Node, &[Stmt])>, Option<&[Stmt]>)> {
    let mut found = Vec::new();
    let mut i = 0;
    while i + 1 < args.len() {
        let Node::Commands(b) = &args[i + 1] else {
            return None;
        };
        found.push((&args[i], &b[..]));
        i += 2;
    }
    let otherwise = match args.get(i) {
        Some(Node::Commands(b)) => Some(&b[..]),
        Some(_) => return None,
        None => None,
    };
    Some((found, otherwise))
}

/// Whether any part of a statement is worked out in machine code.
pub(super) fn native_stmt(cx: &Ctx, kind: Kind, st: &Stmt) -> bool {
    let any = |b: &[Stmt]| b.iter().any(|s| native_stmt(cx, kind, s));
    match &st.kind {
        StmtKind::Prim(Prim::If, args) => match &args[..] {
            [c, Node::Commands(b)] => native_cond(cx, kind, c) || any(b),
            _ => false,
        },
        StmtKind::Prim(Prim::IfElse, args) if !args.is_empty() => match branches(args) {
            Some((found, otherwise)) => {
                found
                    .iter()
                    .any(|(c, b)| native_cond(cx, kind, c) || any(b))
                    || otherwise.is_some_and(any)
            }
            None => false,
        },
        StmtKind::Prim(Prim::Repeat, args) => match &args[..] {
            [_, Node::Commands(b)] => any(b),
            _ => false,
        },
        StmtKind::Prim(Prim::While, args) => match &args[..] {
            [Node::Reporter(c), Node::Commands(b)] => native_cond(cx, kind, c) || any(b),
            _ => false,
        },
        StmtKind::Prim(Prim::Report, args) => match &args[..] {
            [v] => native_value(cx, kind, v),
            _ => false,
        },
        StmtKind::Prim(prim, args) => {
            step(kind, *prim, args).is_some() || ask_patch(cx, kind, *prim, args).is_some()
        }
        // `set G lput x G` and `set G fput x G` change the global's list in place in their
        // closure ([`cmd`]).
        StmtKind::Set(Place::Global(g), value)
            if crate::prims::lists::puts_on_global(*g, value) =>
        {
            false
        }
        StmtKind::Set(Place::Var(_) | Place::Global(_), value) => native_value(cx, kind, value),
        // `set L lput x L` and the like change the list in place in their closure ([`cmd`]).
        StmtKind::Set(Place::Local(slot), value) if in_place_list_set(slot, value) => false,
        StmtKind::Let(Pattern::One(slot), value) | StmtKind::Set(Place::Local(slot), value) => {
            in_slots(cx, *slot) && native_value(cx, kind, value)
        }
        StmtKind::Call(..) => true,
        _ => false,
    }
}

// --- Locals kept in registers ---------------------------------------------------------------

/// Calls `found` with each local of the level whose locals are in slots that code reads or
/// sets, blocks and anonymous procedures in it included.
fn locals_in(n: &Node, own: u16, found: &mut dyn FnMut(usize)) {
    match n {
        Node::Local(slot) => {
            if slot.level == own {
                found(usize::from(slot.index));
            }
        }
        Node::Call(_, args) | Node::Prim(_, args) => {
            args.iter().for_each(|a| locals_in(a, own, found));
        }
        Node::Commands(b) => b.iter().for_each(|st| locals_of(st, own, found)),
        Node::Reporter(r) => locals_in(r, own, found),
        Node::Lambda(lambda) => match &lambda.body {
            crate::code::LambdaBody::Reporter(n) => locals_in(n, own, found),
            crate::code::LambdaBody::Commands(b) => {
                b.iter().for_each(|st| locals_of(st, own, found));
            }
        },
        Node::Scope(names) => {
            for (_, slot) in names.iter() {
                if slot.level == own {
                    found(usize::from(slot.index));
                }
            }
        }
        Node::Compiled(c) => locals_in(&c.node, own, found),
        Node::Const(_) | Node::Global(_) | Node::Var(_) | Node::Unsupported(_) => {}
    }
}

fn locals_of(st: &Stmt, own: u16, found: &mut dyn FnMut(usize)) {
    fn pattern(p: &Pattern, own: u16, found: &mut dyn FnMut(usize)) {
        match p {
            Pattern::One(slot) => {
                if slot.level == own {
                    found(usize::from(slot.index));
                }
            }
            Pattern::Many(inner) => inner.iter().for_each(|p| pattern(p, own, found)),
        }
    }
    fn place(p: &Place, own: u16, found: &mut dyn FnMut(usize)) {
        match p {
            Place::Local(slot) => {
                if slot.level == own {
                    found(usize::from(slot.index));
                }
            }
            Place::Many(inner) => inner.iter().for_each(|p| place(p, own, found)),
            Place::Global(_) | Place::Var(_) => {}
        }
    }
    match &st.kind {
        StmtKind::Let(p, value) => {
            pattern(p, own, found);
            locals_in(value, own, found);
        }
        StmtKind::Set(p, value) => {
            place(p, own, found);
            locals_in(value, own, found);
        }
        StmtKind::Call(_, args) | StmtKind::Prim(_, args) => {
            args.iter().for_each(|a| locals_in(a, own, found));
        }
        StmtKind::Compiled(c) => locals_of(&c.stmt, own, found),
        StmtKind::Unsupported(_) => {}
    }
}

/// Finds the locals of a whole procedure that machine code keeps in registers: those that
/// only ever hold numbers, and that no closure reads or sets. It walks the body as [`Gen`]
/// emits it: where the generator would call a closure, every local in that code stays in
/// its slot; so does one set to a value that may not be a number, or read as true or false.
struct Scan<'c> {
    cx: &'c Ctx,
    kind: Kind,
    /// By slot: whether the local is still kept in a register.
    kept: Vec<bool>,
}

impl Scan<'_> {
    fn drop_local(&mut self, i: usize) {
        if let Some(kept) = self.kept.get_mut(i) {
            *kept = false;
        }
    }

    /// Code a closure runs: its locals are read and set in their slots.
    fn closure(&mut self, n: &Node) {
        let own = self.cx.own;
        let mut found = Vec::new();
        locals_in(n, own, &mut |i| found.push(i));
        found.into_iter().for_each(|i| self.drop_local(i));
    }

    /// The parts `[ expr ] of t` of a comparison worked out in place ([`of_local`]), and those
    /// read where they are kept ([`kept_in`]): the comparison's closure, or the operand, reads
    /// their locals, so they stay in the slots.
    fn of_locals(&mut self, n: &Node) {
        if of_local(self.cx, n).is_some()
            || kept_in(self.cx, n)
            || distance_kept(self.cx, self.kind, n).is_some()
        {
            self.closure(n);
        } else if let Node::Prim(_, args) = n {
            args.iter().for_each(|a| self.of_locals(a));
        }
    }

    fn closure_stmt(&mut self, st: &Stmt) {
        let own = self.cx.own;
        let mut found = Vec::new();
        locals_of(st, own, &mut |i| found.push(i));
        found.into_iter().for_each(|i| self.drop_local(i));
    }

    fn block(&mut self, block: &[Stmt]) {
        block.iter().for_each(|st| self.stmt(st));
    }

    /// As [`Gen::stmt`].
    fn stmt(&mut self, st: &Stmt) {
        if let StmtKind::Prim(Prim::Stop, none) = &st.kind
            && none.is_empty()
        {
            return;
        }
        if !native_stmt(self.cx, self.kind, st) {
            return self.closure_stmt(st);
        }
        match &st.kind {
            StmtKind::Prim(Prim::If, args) => {
                if let [c, Node::Commands(b)] = &args[..] {
                    self.cond(c);
                    self.block(b);
                }
            }
            StmtKind::Prim(Prim::IfElse, args) => {
                if let Some((found, otherwise)) = branches(args) {
                    for (c, b) in found {
                        self.cond(c);
                        self.block(b);
                    }
                    if let Some(b) = otherwise {
                        self.block(b);
                    }
                }
            }
            StmtKind::Prim(Prim::Repeat, args) => {
                if let [count, Node::Commands(b)] = &args[..] {
                    self.num(count);
                    self.block(b);
                }
            }
            StmtKind::Prim(Prim::While, args) => {
                if let [Node::Reporter(c), Node::Commands(b)] = &args[..] {
                    self.cond(c);
                    self.block(b);
                }
            }
            StmtKind::Prim(Prim::Report, args) => self.value(&args[0]),
            StmtKind::Prim(prim, args) => match step(self.kind, *prim, args) {
                Some((_, numbers)) => numbers.iter().for_each(|n| self.num(n)),
                None => self.closure_stmt(st),
            },
            StmtKind::Set(Place::Var(_) | Place::Global(_), value) => self.value(value),
            StmtKind::Let(Pattern::One(slot), value) | StmtKind::Set(Place::Local(slot), value) => {
                // Arithmetic gives a number or an error, and so does a distance; anything else
                // may give any value.
                let number = number_consumer(value).is_some()
                    || distance_kept(self.cx, self.kind, value).is_some()
                    || matches!(value, Node::Const(Value::Number(_)));
                if !number {
                    self.drop_local(usize::from(slot.index));
                }
                self.value(value);
            }
            StmtKind::Call(_, args) => args.iter().for_each(|a| self.input(a)),
            _ => self.closure_stmt(st),
        }
    }

    /// As [`Gen::assign`] and [`Gen::report`] work a value out.
    fn value(&mut self, value: &Node) {
        if number_consumer(value).is_some() {
            self.num(value);
        } else if matches!(value, Node::Const(Value::Number(_))) {
        } else if truth(value).is_some() {
            self.cond(value);
        } else if plain(self.cx, self.kind, value).is_some() {
        } else if let Node::Call(_, args) = value {
            args.iter().for_each(|a| self.input(a));
        } else if let Some(choice) = Choice::of(value) {
            self.choice(&choice, Scan::value);
        } else {
            self.closure(value);
        }
    }

    /// As [`Gen::value_into`] works out an input of a call.
    fn input(&mut self, value: &Node) {
        if number_consumer(value).is_some() {
            self.num(value);
        } else if matches!(value, Node::Const(Value::Number(_)))
            || plain(self.cx, self.kind, value).is_some()
        {
        } else if let Node::Call(_, args) = value {
            args.iter().for_each(|a| self.input(a));
        } else {
            self.closure(value);
        }
    }

    /// As [`Gen::num`] works a number out where it isn't in a comparison.
    fn num(&mut self, node: &Node) {
        match node {
            Node::Const(Value::Number(_)) | Node::Var(_) | Node::Local(_) | Node::Global(_) => {}
            Node::Prim(Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide, args)
                if args.len() == 2 =>
            {
                self.num(&args[0]);
                self.num(&args[1]);
            }
            Node::Prim(prim, args) if args.len() == 1 && unary_number(*prim) => {
                self.num(&args[0]);
            }
            Node::Prim(Prim::DistanceXY, args)
                if args.len() == 2 && own_place(self.kind).is_some() =>
            {
                self.num(&args[0]);
                self.num(&args[1]);
            }
            Node::Prim(Prim::Power, args) if args.len() == 2 => {
                self.num(&args[0]);
                self.num(&args[1]);
            }
            Node::Prim(Prim::Exp, args) if args.len() == 1 => {
                self.num(&args[0]);
            }
            Node::Prim(Prim::ScaleColor, args) if args.len() == 4 => {
                args.iter().for_each(|a| self.num(a));
            }
            Node::Prim(p, args) if jit_number(*p, args.len()) => {
                args.iter().for_each(|a| self.num(a));
            }
            Node::Prim(Prim::Random, args) if args.len() == 1 => self.num(&args[0]),
            Node::Prim(Prim::Item, args) if table_number(node) => self.num(&args[0]),
            Node::Prim(Prim::Item, args) if item_worked_out(self.cx, node).is_some() => {
                self.num(&args[0]);
                self.closure(&args[1]);
            }
            Node::Call(_, args) => args.iter().for_each(|a| self.input(a)),
            _ if of_myself(node).is_some() || link_read(self.kind, node).is_some() => {}
            _ => match Choice::of(node) {
                Some(choice) => self.choice(&choice, Scan::num),
                None => self.closure(node),
            },
        }
    }

    fn choice(&mut self, choice: &Choice<'_>, value: fn(&mut Self, &Node)) {
        for (c, case) in &choice.branches {
            self.cond(c);
            value(self, case);
        }
        value(self, choice.otherwise);
    }

    /// As [`Gen::cond`].
    fn cond(&mut self, node: &Node) {
        match node {
            Node::Const(Value::Boolean(_)) | Node::Global(_) => {}
            Node::Prim(Prim::And | Prim::Or, args) if args.len() == 2 => {
                self.cond(&args[0]);
                self.cond(&args[1]);
            }
            Node::Prim(Prim::Not, args) if args.len() == 1 => self.cond(&args[0]),
            Node::Prim(Prim::Eq | Prim::Ne, args)
                if own_against_string(self.cx, self.kind, args).is_some()
                    || against_nobody(self.cx, self.kind, args).is_some() =>
            {
                // Read as the value it is: not a number.
                args.iter().for_each(|a| self.closure(a));
            }
            Node::Prim(prim, args) if kept_equality(self.cx, self.kind, *prim, args) => {
                args.iter().for_each(|a| self.closure(a));
            }
            // Its locals are read in machine code, and written to their slots before its
            // closure takes over.
            Node::Prim(prim, args)
                if against_towards(self.cx, self.kind, *prim, args).is_some() =>
            {
                let inputs =
                    against_towards(self.cx, self.kind, *prim, args).expect("matched above");
                inputs.iter().for_each(|a| self.of_locals(a));
            }
            Node::Prim(prim, args) if comparison(*prim) && pure_sides(self.cx, self.kind, args) => {
                self.of_locals(&args[0]);
                self.of_locals(&args[1]);
            }
            Node::Var(var) if own(self.kind, *var) => {}
            // Read as true or false: not a number.
            Node::Local(slot) if in_slots(self.cx, *slot) => {
                self.drop_local(usize::from(slot.index));
            }
            Node::Call(_, args) => args.iter().for_each(|a| self.input(a)),
            _ => match Choice::of(node) {
                Some(choice) => self.choice(&choice, Scan::cond),
                None => self.closure(node),
            },
        }
    }
}

/// The locals of a whole procedure with `inputs` inputs that machine code keeps in
/// registers, by slot ([`Scan`]).
fn kept_in_registers(cx: &Ctx, kind: Kind, block: &[Stmt]) -> Vec<bool> {
    if !cx.slots || cx.own != 0 {
        return Vec::new();
    }
    let mut kept = Vec::new();
    for st in block {
        locals_of(st, cx.own, &mut |i| {
            if kept.len() <= i {
                kept.resize(i + 1, false);
            }
            kept[i] = true;
        });
    }
    let mut scan = Scan { cx, kind, kept };
    scan.block(block);
    scan.kept
}

/// For a whole procedure with `inputs` inputs whose locals are in slots, when its inputs can
/// be its function's own, numbers given after the four every function takes: for each input,
/// whether it is kept in a register (`false` for one the body never reads or sets). `None`
/// when an input isn't (a closure reads it, or it may hold something other than a number):
/// then the function reads its inputs from the slots.
fn inputs_in_registers(cx: &Ctx, kind: Kind, block: &[Stmt], inputs: usize) -> Option<Vec<bool>> {
    if !cx.slots || cx.own != 0 {
        return None;
    }
    let kept = kept_in_registers(cx, kind, block);
    (0..inputs)
        .map(|i| match kept.get(i) {
            Some(true) => Some(true),
            Some(false) => None,
            None => Some(false),
        })
        .collect()
}

// --- The generator --------------------------------------------------------------------------

/// How a number that can't be worked out in place is dealt with.
#[derive(Clone, Copy)]
enum Mode {
    /// Go there: the closure of the comparison the number is in takes over.
    Bail(Label),
    /// The engine's code reads it again, for the primitive it is an input of, and gives the
    /// number or ends the function with the error.
    Exact(Prim),
}

/// What a store sets.
#[derive(Clone, Copy)]
enum Dest {
    Var(AgentVar),
    Slot(usize),
    Global(usize),
}

/// A number, or true or false, in registers, as the parts a [`Value`] holds it in: nothing it
/// shares, so it is copied and written over with no more to do.
struct Plain {
    tag: V,
    /// True or false; 0 for a number.
    truth: V,
    /// The number's bits; 0 for true or false.
    bits: V,
}

impl Plain {
    fn as_args(&self) -> [BlockArg; 3] {
        [self.tag, self.truth, self.bits].map(BlockArg::Value)
    }
}

/// A function made from a body or a condition.
pub(super) struct Built {
    pub func: ir::Function,
    pub parts: Parts,
    /// How many parts are worked out in machine code, and how many are calls of closures.
    pub native: usize,
    pub calls: usize,
    /// For a procedure whose inputs are the function's own, numbers after the four every
    /// function takes: which of them it keeps in registers ([`inputs_in_registers`]).
    pub inputs: Option<Vec<bool>>,
    /// Whether such a procedure runs without a frame in the slots: every local it has is
    /// kept in a register ([`Gen::lazy_frame`]).
    pub frameless: bool,
}

struct Gen<'c, 'b> {
    cx: &'c Ctx,
    kind: Kind,
    /// The store the code is made for, which knows the program's procedures.
    store: &'c Store,
    /// The numbers the function is given after the four every function takes.
    given: Vec<V>,
    /// For a procedure all of whose locals are kept in registers, the size of its frame.
    /// Nothing reads its slots but the closure of a comparison that couldn't be worked out
    /// in place, so the procedure runs without a frame when machine code calls it, and one
    /// is made around that closure's call ([`Gen::cond_with_locals`]). `None` for any other
    /// code, whose frame the caller made.
    lazy_frame: Option<usize>,
    b: FunctionBuilder<'b>,
    lay: &'static Lay,
    conv: CallConv,
    parts: Parts,
    /// The function's inputs.
    m: V,
    env: V,
    agent: V,
    out: V,
    /// Where a call leaves a number.
    number: StackSlot,
    /// Leaves the function with what ended it in `out`.
    exit: Label,
    /// The engine's memory the code only reads, the columns of numbers it also sets, and
    /// the numbers of locals and globals it also sets.
    engine: AliasRegion,
    numbers: AliasRegion,
    values: AliasRegion,
    sigs: Vec<(Vec<ir::Type>, ir::Type, SigRef)>,
    /// Inputs worked out for calls not yet made: where they are and how many, innermost
    /// last. They are dropped when an error ends the function first.
    pending: Vec<(StackSlot, usize)>,
    /// The locals kept in registers, by slot ([`Scan`]).
    registers: Vec<Option<Variable>>,
    /// The turtle's slot once it has been checked, or -1 while it has not: checked again
    /// after anything is called, which may kill the turtle or pack the turtles' columns.
    checked: Variable,
    native: usize,
    calls: usize,
    /// Cold blocks that rename the error of a `set` or `let` on its way to `exit`, each with
    /// its statement ([`helpers::Named`]); emitted after the body, in `build`.
    renames: Vec<(Label, i64)>,
}

impl Gen<'_, '_> {
    fn read(&self) -> MemFlagsData {
        MemFlagsData::trusted().with_alias_region(Some(self.engine))
    }

    fn column(&self) -> MemFlagsData {
        MemFlagsData::trusted().with_alias_region(Some(self.numbers))
    }

    fn held(&self) -> MemFlagsData {
        MemFlagsData::trusted().with_alias_region(Some(self.values))
    }

    fn cold(&mut self) -> Label {
        let block = self.b.create_block();
        self.b.set_cold_block(block);
        block
    }

    fn brif(&mut self, c: V, t: Label, f: Label) {
        self.b.ins().brif(c, t, &[], f, &[]);
    }

    fn jump(&mut self, to: Label) {
        self.b.ins().jump(to, &[]);
    }

    fn at(&mut self, pointer: i64) -> V {
        self.b.ins().iconst(I64, pointer)
    }

    fn sig(&mut self, params: &[ir::Type], returns: ir::Type) -> SigRef {
        if let Some((_, _, sig)) = self
            .sigs
            .iter()
            .find(|(p, r, _)| p[..] == *params && *r == returns)
        {
            return *sig;
        }
        let mut sig = Signature::new(self.conv);
        sig.params.extend(params.iter().map(|t| AbiParam::new(*t)));
        sig.returns.push(AbiParam::new(returns));
        let sig = self.b.import_signature(sig);
        self.sigs.push((params.to_vec(), returns, sig));
        sig
    }

    /// A call of one of the engine's functions (`helpers`): its result.
    fn call(&mut self, f: usize, params: &[ir::Type], returns: ir::Type, args: &[V]) -> V {
        // What is called may kill the turtle or pack the turtles' columns (or the link, and
        // the links' columns).
        if matches!(self.kind, Kind::Turtle | Kind::Link) {
            let unknown = self.b.ins().iconst(I64, -1);
            self.b.def_var(self.checked, unknown);
        }
        let sig = self.sig(params, returns);
        let callee = self.at(f as i64);
        let call = self.b.ins().call_indirect(sig, callee, args);
        self.b.inst_results(call)[0]
    }

    /// A call that takes the machine, the environment, one of the code's parts, a place and
    /// the function's `out`: what it returns.
    fn call5(&mut self, f: usize, part: i64, place: V) -> V {
        let part = self.at(part);
        let args = [self.m, self.env, part, place, self.out];
        self.call(f, &[I64; 5], I32, &args)
    }

    /// Counts a step handed back to the engine ([`Fell`]); emitted where that happens,
    /// which is off the fast path.
    fn fell(&mut self, why: Fell) {
        let why = self.b.ins().iconst(I64, why as i64);
        self.call(helpers::h_fell as *const () as usize, &[I64], I32, &[why]);
    }

    /// Ends the function with what a call left in `out`, dropping first the inputs worked
    /// out for calls that will now not be made.
    fn leave(&mut self) {
        for (slot, n) in self.pending.clone() {
            if n > 0 {
                let values = self.b.ins().stack_addr(I64, slot, 0);
                let n = self.b.ins().iconst(I64, n as i64);
                let args = [values, n, self.out];
                self.call(helpers::h_drop as *const () as usize, &[I64; 3], I32, &args);
            }
        }
        self.jump(self.exit);
    }

    /// Goes on when `ok` isn't 0; otherwise ends the function ([`Gen::leave`]).
    fn check(&mut self, ok: V) {
        let on = self.b.create_block();
        if self.pending.iter().all(|(_, n)| *n == 0) {
            self.brif(ok, on, self.exit);
        } else {
            let off = self.cold();
            self.brif(ok, on, off);
            self.b.switch_to_block(off);
            self.leave();
        }
        self.b.switch_to_block(on);
    }

    /// Goes on when `ended` is 0; otherwise ends the function.
    fn check_not(&mut self, ended: V) {
        let ok = self.b.ins().icmp_imm_u(IntCC::Equal, ended, 0);
        self.check(ok);
    }

    /// Returns `status`; what follows is emitted into a block nothing reaches.
    fn finish(&mut self, status: u32) {
        let status = self.b.ins().iconst(I32, i64::from(status));
        self.b.ins().return_(&[status]);
        let after = self.b.create_block();
        self.b.switch_to_block(after);
    }

    /// Room for `n` values on the stack.
    fn room(&mut self, n: usize) -> StackSlot {
        self.b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            (n * layout::VALUE) as u32,
            3,
        ))
    }

    /// The number a call left in the slot for one.
    fn left(&mut self) -> V {
        let at = self.b.ins().stack_addr(I64, self.number, 0);
        self.b.ins().load(F64, MemFlagsData::trusted(), at, 0)
    }

    fn world(&mut self) -> V {
        let flags = self.read();
        self.b.ins().load(I64, flags, self.m, self.lay.m_world)
    }

    /// A column's items and how many there are.
    fn col(&mut self, col: Col) -> (V, V) {
        let world = self.world();
        let flags = self.read();
        let part = self.b.ins().load(I64, flags, world, col.part);
        (
            self.b.ins().load(I64, flags, part, col.data),
            self.b.ins().load(I64, flags, part, col.len),
        )
    }

    /// The turtle's slot, when it still holds the turtle, alive, as `Turtles::slot` checks;
    /// `miss` when it doesn't (its turtle died, or the columns were packed).
    fn turtle_slot(&mut self, miss: Label) -> V {
        // Checked already since the last call: nothing has run that could change it.
        let known = self.b.use_var(self.checked);
        let (check, checked) = (self.b.create_block(), self.b.create_block());
        let result = self.b.append_block_param(checked, I64);
        let is_known = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, known, 0);
        self.b
            .ins()
            .brif(is_known, checked, &[BlockArg::Value(known)], check, &[]);
        self.b.switch_to_block(check);
        let slot = self.b.ins().band_imm_u(self.agent, 0xffff_ffff);
        let who = self.b.ins().ushr_imm_u(self.agent, 32);
        let who = self.b.ins().ireduce(I32, who);
        let (whos, len) = self.col(self.lay.who);
        let inside = self.b.ins().icmp(IntCC::UnsignedLessThan, slot, len);
        let there = self.b.create_block();
        self.brif(inside, there, miss);
        self.b.switch_to_block(there);
        let flags = self.read();
        let at = self.b.ins().ishl_imm_u(slot, 2);
        let at = self.b.ins().iadd(whos, at);
        let found = self.b.ins().load(I32, flags, at, 0);
        let same = self.b.ins().icmp(IntCC::Equal, found, who);
        let (alive, _) = self.col(self.lay.alive);
        let at = self.b.ins().iadd(alive, slot);
        let alive = self.b.ins().load(I8, flags, at, 0);
        let ok = self.b.ins().band(same, alive);
        let on = self.b.create_block();
        self.brif(ok, on, miss);
        self.b.switch_to_block(on);
        self.b.ins().jump(checked, &[BlockArg::Value(slot)]);
        self.b.switch_to_block(checked);
        self.b.def_var(self.checked, result);
        result
    }

    /// The link's slot, from its input ([`helpers::LinkInput`]), when the slot still holds the
    /// link, alive and with the same key; `miss` when it doesn't (no input, it died, its breed
    /// changed, or the columns were packed), and the engine resolves the link again.
    fn link_slot(&mut self, miss: Label) -> V {
        let known = self.b.use_var(self.checked);
        let (check, checked) = (self.b.create_block(), self.b.create_block());
        let result = self.b.append_block_param(checked, I64);
        let is_known = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, known, 0);
        self.b
            .ins()
            .brif(is_known, checked, &[BlockArg::Value(known)], check, &[]);
        self.b.switch_to_block(check);
        let lay = self.lay;
        let given = self.b.ins().icmp_imm_u(IntCC::NotEqual, self.agent, 0);
        let input = self.b.create_block();
        self.brif(given, input, miss);
        self.b.switch_to_block(input);
        // The input is the caller's, on its stack, and never changes during the call.
        let plain = MemFlagsData::trusted();
        let slot = self.b.ins().load(I32, plain, self.agent, lay.input_slot);
        let slot = self.b.ins().uextend(I64, slot);
        let (keys, len) = self.col(lay.link_key);
        let inside = self.b.ins().icmp(IntCC::UnsignedLessThan, slot, len);
        let there = self.b.create_block();
        self.brif(inside, there, miss);
        self.b.switch_to_block(there);
        let flags = self.read();
        let (alive, _) = self.col(lay.link_alive);
        let at = self.b.ins().iadd(alive, slot);
        let alive = self.b.ins().load(I8, flags, at, 0);
        let offset = self.b.ins().imul_imm_s(slot, lay.key_size);
        let key = self.b.ins().iadd(keys, offset);
        let mut ok = self.b.ins().icmp_imm_u(IntCC::NotEqual, alive, 0);
        for (field, ty) in [
            // Both ends, then the breed and `again` (`LinkKey` is laid out so).
            (lay.key_end1, I64),
            (lay.key_breed, I32),
        ] {
            let found = self.b.ins().load(ty, flags, key, field);
            let want = self
                .b
                .ins()
                .load(ty, plain, self.agent, lay.input_key + field);
            let same = self.b.ins().icmp(IntCC::Equal, found, want);
            ok = self.b.ins().band(ok, same);
        }
        let on = self.b.create_block();
        self.brif(ok, on, miss);
        self.b.switch_to_block(on);
        self.b.ins().jump(checked, &[BlockArg::Value(slot)]);
        self.b.switch_to_block(checked);
        self.b.def_var(self.checked, result);
        result
    }

    /// The living turtle at the end of the link running, `first` (`end1`) or the other: its
    /// agent input (`who << 32 | slot`), when it is at the slot its who number names, as
    /// `Turtles::slot` finds it first; `miss` otherwise.
    fn link_end(&mut self, first: bool, miss: Label) -> V {
        let slot = self.link_slot(miss);
        let lay = self.lay;
        let (keys, _) = self.col(lay.link_key);
        let flags = self.read();
        let offset = self.b.ins().imul_imm_s(slot, lay.key_size);
        let key = self.b.ins().iadd(keys, offset);
        let field = if first { lay.key_end1 } else { lay.key_end2 };
        let who = self.b.ins().load(I32, flags, key, field);
        let at = self.b.ins().uextend(I64, who);
        let (whos, len) = self.col(lay.who);
        let inside = self.b.ins().icmp(IntCC::UnsignedLessThan, at, len);
        let there = self.b.create_block();
        self.brif(inside, there, miss);
        self.b.switch_to_block(there);
        let place = self.b.ins().ishl_imm_u(at, 2);
        let place = self.b.ins().iadd(whos, place);
        let found = self.b.ins().load(I32, flags, place, 0);
        let same = self.b.ins().icmp(IntCC::Equal, found, who);
        let (alive, _) = self.col(lay.alive);
        let place = self.b.ins().iadd(alive, at);
        let alive = self.b.ins().load(I8, flags, place, 0);
        let alive = self.b.ins().icmp_imm_u(IntCC::NotEqual, alive, 0);
        let ok = self.b.ins().band(same, alive);
        let on = self.b.create_block();
        self.brif(ok, on, miss);
        self.b.switch_to_block(on);
        let high = self.b.ins().ishl_imm_u(at, 32);
        self.b.ins().bor(high, at)
    }

    /// The number of the patch whose variables the agent reads: itself, or the patch a
    /// turtle is on.
    fn patch(&mut self, miss: Label) -> V {
        if self.kind == Kind::Patch {
            return self.agent;
        }
        let slot = self.turtle_slot(miss);
        let (patches, _) = self.col(self.lay.turtle_patch);
        let flags = self.read();
        let at = self.b.ins().ishl_imm_u(slot, 2);
        let at = self.b.ins().iadd(patches, at);
        let patch = self.b.ins().load(I32, flags, at, 0);
        self.b.ins().uextend(I64, patch)
    }

    /// Where the column of one of the agent's variables is described (a pointer and an offset
    /// from it) and the agent's place in the column; `None` for a variable not kept that way.
    fn vars(&mut self, var: AgentVar, miss: Label) -> Option<((V, i32), V)> {
        let lay = self.lay;
        let flags = self.read();
        Some(match (self.kind, theirs(self.kind, var)) {
            (
                Kind::Patch | Kind::Turtle,
                AgentVar::Patch(var @ (PatchVar::Own(_) | PatchVar::Pcolor)),
            ) => {
                let index = self.patch(miss);
                (self.patch_column(var)?, index)
            }
            (Kind::Turtle, AgentVar::Turtle(TurtleVar::Own(v))) => {
                let index = self.turtle_slot(miss);
                let world = self.world();
                let own = self.b.ins().load(I64, flags, world, lay.turtle_own);
                ((own, v as i32 * lay.vars_size), index)
            }
            (Kind::Turtle, AgentVar::Turtle(TurtleVar::BreedOwn(v))) => {
                let index = self.turtle_slot(miss);
                let (breeds, _) = self.col(lay.breed);
                let at = self.b.ins().ishl_imm_u(index, 1);
                let at = self.b.ins().iadd(breeds, at);
                let breed = self.b.ins().load(I16, flags, at, 0);
                let columns = (lay.turtle_columns, lay.turtle_breed_own);
                (self.breed_column(columns, breed, v, miss), index)
            }
            (Kind::Turtle, AgentVar::Turtle(TurtleVar::Color)) => {
                let index = self.turtle_slot(miss);
                ((self.world(), lay.turtle_color), index)
            }
            (Kind::Link, AgentVar::Link(LinkVar::Own(v))) => {
                let index = self.link_slot(miss);
                let world = self.world();
                let own = self.b.ins().load(I64, flags, world, lay.link_own);
                ((own, v as i32 * lay.vars_size), index)
            }
            (Kind::Link, AgentVar::Link(LinkVar::BreedOwn(v))) => {
                // The slot holds the link with the breed its input has.
                let index = self.link_slot(miss);
                let plain = MemFlagsData::trusted();
                let at = lay.input_key + lay.key_breed;
                let breed = self.b.ins().load(I16, plain, self.agent, at);
                let columns = (lay.link_columns, lay.link_breed_own);
                (self.breed_column(columns, breed, v, miss), index)
            }
            _ => return None,
        })
    }

    /// Where the column of a breed's own variable, named by column `v`, is described for an agent
    /// of `breed`, as `World::own_breed_column` finds it; `miss` for a breed that doesn't have the
    /// variable. `columns` is where the world keeps which column each breed has, and the columns.
    fn breed_column(&mut self, columns: (i32, i32), breed: V, v: usize, miss: Label) -> (V, i32) {
        let (lay, flags) = (self.lay, self.read());
        let world = self.world();
        let (table, own) = columns;
        let breed = self.b.ins().uextend(I64, breed);
        let width = self
            .b
            .ins()
            .load(I64, flags, world, table + lay.columns_width);
        let row = self.b.ins().imul(breed, width);
        let table = self.b.ins().load(I64, flags, world, table + lay.columns_at);
        let items = self.b.ins().load(I64, flags, table, lay.columns_items);
        let at = self.b.ins().ishl_imm_u(row, 2);
        let at = self.b.ins().iadd(items, at);
        let column = self.b.ins().load(I32, flags, at, v as i32 * 4);
        let has = self.b.ins().icmp_imm_u(
            IntCC::NotEqual,
            column,
            i64::from(crate::world::raw::NO_COLUMN),
        );
        let on = self.b.create_block();
        self.brif(has, on, miss);
        self.b.switch_to_block(on);
        let column = self.b.ins().uextend(I64, column);
        let own = self.b.ins().load(I64, flags, world, own);
        let offset = self.b.ins().imul_imm_s(column, i64::from(lay.vars_size));
        (self.b.ins().iadd(own, offset), 0)
    }

    /// Where the column of a patch's own variable, or of its color, is described.
    fn patch_column(&mut self, var: PatchVar) -> Option<(V, i32)> {
        let lay = self.lay;
        match var {
            PatchVar::Own(v) => {
                let (world, flags) = (self.world(), self.read());
                let own = self.b.ins().load(I64, flags, world, lay.patch_own);
                Some((own, v as i32 * lay.vars_size))
            }
            PatchVar::Pcolor => Some((self.world(), lay.pcolor)),
            _ => None,
        }
    }

    /// One of the world's bounds ([`is_bound`]), as `control::world_bound` finds it.
    fn bound(&mut self, prim: Prim) -> V {
        let (lay, world, flags) = (self.lay, self.world(), self.read());
        let mut edge = |at: i32| self.b.ins().load(I32, flags, world, at);
        let bound = match prim {
            Prim::MinPxcor => edge(lay.min_pxcor),
            Prim::MaxPxcor => edge(lay.max_pxcor),
            Prim::MinPycor => edge(lay.min_pycor),
            Prim::MaxPycor => edge(lay.max_pycor),
            _ => {
                let (min, max) = if prim == Prim::WorldWidth {
                    (edge(lay.min_pxcor), edge(lay.max_pxcor))
                } else {
                    (edge(lay.min_pycor), edge(lay.max_pycor))
                };
                let span = self.b.ins().isub(max, min);
                self.b.ins().iadd_imm_s(span, 1)
            }
        };
        self.b.ins().fcvt_from_sint(F64, bound)
    }

    /// The mouse feed, and the reads made of it so far.
    fn mouse(&mut self) -> (V, V) {
        let flags = self.read();
        let io = self.b.ins().load(I64, flags, self.m, self.lay.m_io);
        (io, self.b.ins().load(I64, flags, io, self.lay.mouse_reads))
    }

    /// The reads of the mouse made before a comparison that reads it.
    fn mouse_reads(&mut self, comparison: &Node) -> Option<V> {
        reads_mouse(comparison).then(|| self.mouse().1)
    }

    /// Takes the count of the reads a comparison made back, for its closure to make them.
    fn set_mouse_reads(&mut self, reads: Option<V>) {
        if let Some(reads) = reads {
            let (io, _) = self.mouse();
            let flags = self.read();
            self.b.ins().store(flags, reads, io, self.lay.mouse_reads);
        }
    }

    /// A read of a coordinate of the mouse in a model with no view, where it is 0
    /// (`MouseFeed::still`): counted; `miss` when there is a view or a journal is replayed.
    fn still_mouse(&mut self, miss: Label) -> V {
        let (io, reads) = self.mouse();
        let flags = self.read();
        let still = self.b.ins().load(I8, flags, io, self.lay.mouse_still);
        let ok = self.b.create_block();
        self.brif(still, ok, miss);
        self.b.switch_to_block(ok);
        let reads = self.b.ins().iadd_imm_s(reads, 1);
        self.b.ins().store(flags, reads, io, self.lay.mouse_reads);
        self.b.ins().f64const(0.0)
    }

    /// `pxcor` or `pycor` of the patch with this number, as `Topology::patch_coords`.
    fn coordinate(&mut self, var: PatchVar, patch: V) -> V {
        let world = self.world();
        let flags = self.read();
        let lay = self.lay;
        let min_x = self.b.ins().load(I32, flags, world, lay.min_pxcor);
        let max_x = self.b.ins().load(I32, flags, world, lay.max_pxcor);
        let span = self.b.ins().isub(max_x, min_x);
        let width = self.b.ins().iadd_imm_s(span, 1);
        let id = self.b.ins().ireduce(I32, patch);
        let coordinate = if var == PatchVar::Pxcor {
            let column = self.b.ins().urem(id, width);
            self.b.ins().iadd(min_x, column)
        } else {
            let max_y = self.b.ins().load(I32, flags, world, lay.max_pycor);
            let row = self.b.ins().udiv(id, width);
            self.b.ins().isub(max_y, row)
        };
        self.b.ins().fcvt_from_sint(F64, coordinate)
    }

    /// The number a column holds for the agent at `index`, or `miss` when it holds anything
    /// but numbers.
    fn column_number(&mut self, vars: (V, i32), index: V, miss: Label) -> V {
        let numbers = self.holds_numbers(vars);
        let ok = self.b.create_block();
        self.brif(numbers, ok, miss);
        self.b.switch_to_block(ok);
        let at = self.item(vars, index, self.lay.numbers, 8);
        let flags = self.column();
        self.b.ins().load(F64, flags, at, 0)
    }

    /// A number read from another patch ([`there`]); `miss` when there is no such patch, or
    /// it doesn't hold a number.
    fn there_number(&mut self, node: &Node, miss: Label) -> V {
        let (var, f, numbers) = there(self.cx, self.kind, node).expect("matched by the caller");
        let patch = self.near_patch(f, numbers, miss);
        match self.patch_column(var) {
            Some(vars) => self.column_number(vars, patch, miss),
            None => self.coordinate(var, patch),
        }
    }

    /// The number of a patch found by `f` ([`patch_near`]); `miss` when there is none.
    fn near_patch(&mut self, f: usize, numbers: &[Node], miss: Label) -> V {
        let x = self.num(&numbers[0], Mode::Bail(miss));
        let y = match numbers.get(1) {
            Some(n) => self.num(n, Mode::Bail(miss)),
            None => x,
        };
        let args = [self.m, self.env, x, y];
        let patch = self.call(f, &[I64, I64, F64, F64], I64, &args);
        let found = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, patch, 0);
        let on = self.b.create_block();
        self.brif(found, on, miss);
        self.b.switch_to_block(on);
        self.native += 1;
        patch
    }

    /// Goes to `miss` unless a number is one of the colors as it is; the engine brings another
    /// among them.
    fn check_color(&mut self, x: V, miss: Label) {
        let zero = self.b.ins().f64const(0.0);
        let most = self.b.ins().f64const(crate::world::COLORS);
        let above = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, x, zero);
        let below = self.b.ins().fcmp(FloatCC::LessThan, x, most);
        let inside = self.b.ins().band(above, below);
        let color = self.b.create_block();
        self.brif(inside, color, miss);
        self.b.switch_to_block(color);
    }

    /// Sets a number in a column of which this world is the only owner; `miss` for any other, and
    /// where the column holds a value that isn't a number, true or false.
    fn store_in_column(&mut self, vars: (V, i32), index: V, x: V, miss: Label) {
        let flags = self.read();
        let only = self
            .b
            .ins()
            .load(I8, flags, vars.0, vars.1 + self.lay.vars_only);
        let numbers = self.holds_numbers(vars);
        let owned = self.b.ins().icmp_imm_s(IntCC::NotEqual, only, 0);
        let fast = self.b.ins().band(numbers, owned);
        let (store, other, after) = (self.b.create_block(), self.cold(), self.b.create_block());
        self.brif(fast, store, other);
        self.b.switch_to_block(other);
        let x_plain = self.plain_number(x);
        self.plain_in_column(vars, index, &x_plain, miss);
        self.jump(after);
        self.b.switch_to_block(store);
        let at = self.item(vars, index, self.lay.numbers, 8);
        let flags = self.column();
        self.b.ins().store(flags, x, at, 0);
        self.jump(after);
        self.b.switch_to_block(after);
    }

    /// [`AskPatch`], with `closure` the whole statement's.
    fn ask_patch(&mut self, ask: &AskPatch<'_>, closure: *const Cmd) {
        let (slow, after) = (self.cold(), self.b.create_block());
        let patch = match ask.near {
            Some((f, numbers)) => self.near_patch(f, numbers, slow),
            None => self.patch(slow),
        };
        let mut stores = Vec::with_capacity(ask.sets.len());
        for (var, value) in &ask.sets {
            let x = match value {
                Node::Const(Value::Number(x)) => Ok(self.b.ins().f64const(*x)),
                value => {
                    let leaf = plain(self.cx, self.kind, value).expect("a local or a global");
                    if *var == PatchVar::Pcolor {
                        Ok(self.leaf(leaf, slow))
                    } else {
                        Err(self.leaf_plain(leaf, slow))
                    }
                }
            };
            if let (PatchVar::Pcolor, Ok(x)) = (*var, &x) {
                self.check_color(*x, slow);
            }
            stores.push((*var, x));
        }
        for (var, x) in stores {
            let vars = self.patch_column(var).expect("a variable in a column");
            match x {
                Ok(x) => self.store_in_column(vars, patch, x, slow),
                Err(x) => self.plain_in_column(vars, patch, &x, slow),
            }
        }
        self.jump(after);
        self.b.switch_to_block(slow);
        self.fell(Fell::Stored);
        self.call_cmd(closure);
        self.jump(after);
        self.b.switch_to_block(after);
    }

    /// The turtles on the patch the agent is on, counted by the engine.
    fn count_here(&mut self, here: near::Here, mode: Mode) -> V {
        let site = self.parts.keep(here);
        self.native += 1;
        self.called(helpers::h_count_here as *const () as usize, site, mode)
    }

    /// The address of a column's item, `size` bytes each.
    fn item(&mut self, vars: (V, i32), index: V, data: i32, size: i64) -> V {
        let flags = self.read();
        let (base, at) = vars;
        let part = self.b.ins().load(I64, flags, base, at + self.lay.vars_part);
        let items = self.b.ins().load(I64, flags, part, data);
        let offset = self.b.ins().imul_imm_s(index, size);
        self.b.ins().iadd(items, offset)
    }

    /// Whether a column holds only numbers.
    fn holds_numbers(&mut self, vars: (V, i32)) -> V {
        let flags = self.read();
        let tag = self
            .b
            .ins()
            .load(I8, flags, vars.0, vars.1 + self.lay.vars_tag);
        self.b
            .ins()
            .icmp_imm_u(IntCC::Equal, tag, i64::from(self.lay.vars_numbers))
    }

    /// Whether the value at an address has this tag.
    fn tagged(&mut self, value: V, tag: u16) -> V {
        let flags = self.held();
        let found = self.b.ins().load(I16, flags, value, layout::TAG as i32);
        self.b.ins().icmp_imm_u(IntCC::Equal, found, i64::from(tag))
    }

    /// The number, or true or false, at an address: `miss` for a value of another kind, which
    /// holds something shared or an agent.
    fn plain_at(&mut self, value: V, miss: Label) -> Plain {
        let flags = self.held();
        let tag = self.b.ins().load(I16, flags, value, layout::TAG as i32);
        self.check_plain(tag, miss);
        Plain {
            tag,
            truth: self.b.ins().load(I8, flags, value, layout::BOOL as i32),
            bits: self.b.ins().load(I64, flags, value, layout::NUM as i32),
        }
    }

    /// Goes to `miss` unless a tag is a number's or true or false's.
    fn check_plain(&mut self, tag: V, miss: Label) {
        const _: () = assert!(layout::BOOLEAN == layout::NUMBER + 1);
        let kind = self.b.ins().iadd_imm_s(tag, -i64::from(layout::NUMBER));
        let plain = self.b.ins().icmp_imm_u(IntCC::UnsignedLessThan, kind, 2);
        let ok = self.b.create_block();
        self.brif(plain, ok, miss);
        self.b.switch_to_block(ok);
    }

    /// Sets the value at an address, one that is a number, true or false, so that there is
    /// nothing to drop; `miss` when it is of another kind.
    fn store_over(&mut self, value: V, x: &Plain, miss: Label) {
        let flags = self.held();
        let tag = self.b.ins().load(I16, flags, value, layout::TAG as i32);
        self.check_plain(tag, miss);
        self.write_plain(flags, value, x);
    }

    fn write_plain(&mut self, flags: MemFlagsData, value: V, x: &Plain) {
        self.b.ins().store(flags, x.tag, value, layout::TAG as i32);
        self.b
            .ins()
            .store(flags, x.truth, value, layout::BOOL as i32);
        self.b.ins().store(flags, x.bits, value, layout::NUM as i32);
    }

    /// The number, or true or false, a column holds for the agent at `index`; `miss` for a value
    /// of another kind.
    fn column_plain(&mut self, vars: (V, i32), index: V, miss: Label) -> Plain {
        let numbers = self.holds_numbers(vars);
        let (number, value, join) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        let found = [I16, I8, I64].map(|ty| self.b.append_block_param(join, ty));
        self.brif(numbers, number, value);
        self.b.switch_to_block(number);
        let at = self.item(vars, index, self.lay.numbers, 8);
        let flags = self.column();
        let x = self.b.ins().load(F64, flags, at, 0);
        let x = self.plain_number(x);
        self.b.ins().jump(join, &x.as_args());
        self.b.switch_to_block(value);
        let at = self.item(vars, index, self.lay.values, VALUE);
        let x = self.plain_at(at, miss);
        self.b.ins().jump(join, &x.as_args());
        self.b.switch_to_block(join);
        let [tag, truth, bits] = found;
        Plain { tag, truth, bits }
    }

    fn plain_number(&mut self, x: V) -> Plain {
        Plain {
            tag: self.b.ins().iconst(I16, i64::from(layout::NUMBER)),
            truth: self.b.ins().iconst(I8, 0),
            bits: self.b.ins().bitcast(I64, MemFlagsData::new(), x),
        }
    }

    fn plain_truth(&mut self, truth: V) -> Plain {
        Plain {
            tag: self.b.ins().iconst(I16, i64::from(layout::BOOLEAN)),
            truth,
            bits: self.b.ins().iconst(I64, 0),
        }
    }

    /// Sets the agent's place in a column of which this world is the only owner; `miss` for any
    /// other, for true or false in a column of numbers, and where the column holds a value of
    /// another kind.
    fn plain_in_column(&mut self, vars: (V, i32), index: V, x: &Plain, miss: Label) {
        let flags = self.read();
        let only = self
            .b
            .ins()
            .load(I8, flags, vars.0, vars.1 + self.lay.vars_only);
        let (owned, number, store, value, after) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.brif(only, owned, miss);
        self.b.switch_to_block(owned);
        let numbers = self.holds_numbers(vars);
        self.brif(numbers, number, value);
        self.b.switch_to_block(number);
        let is_number = self
            .b
            .ins()
            .icmp_imm_u(IntCC::Equal, x.tag, i64::from(layout::NUMBER));
        self.brif(is_number, store, miss);
        self.b.switch_to_block(store);
        let at = self.item(vars, index, self.lay.numbers, 8);
        let bits = self.b.ins().bitcast(F64, MemFlagsData::new(), x.bits);
        let flags = self.column();
        self.b.ins().store(flags, bits, at, 0);
        self.jump(after);
        self.b.switch_to_block(value);
        let at = self.item(vars, index, self.lay.values, VALUE);
        self.store_over(at, x, miss);
        self.jump(after);
        self.b.switch_to_block(after);
    }

    /// A value's number, or `miss` when it isn't one.
    fn number_at(&mut self, value: V, miss: Label) -> V {
        let number = self.tagged(value, layout::NUMBER);
        let ok = self.b.create_block();
        self.brif(number, ok, miss);
        self.b.switch_to_block(ok);
        let flags = self.held();
        self.b.ins().load(F64, flags, value, layout::NUM as i32)
    }

    /// Where the local in slot `i` of the call running is.
    fn slot_at(&mut self, i: usize) -> V {
        let flags = self.read();
        let slots = self.b.ins().load(I64, flags, self.m, self.lay.m_slots);
        let base = self.b.ins().load(I64, flags, self.m, self.lay.m_base);
        let index = self.b.ins().iadd_imm_s(base, i as i64);
        let offset = self.b.ins().imul_imm_s(index, VALUE);
        self.b.ins().iadd(slots, offset)
    }

    /// Where global `i` is.
    fn global_at(&mut self, i: usize) -> V {
        let world = self.world();
        let flags = self.read();
        let globals = self.b.ins().load(I64, flags, world, self.lay.globals);
        self.b.ins().iadd_imm_s(globals, i as i64 * VALUE)
    }

    /// One of the agent's variables as a number ([`reads`]), as `Machine::number_var` reads
    /// it; `miss` when it doesn't hold one.
    fn var(&mut self, var: AgentVar, miss: Label) -> V {
        if let Some((vars, index)) = self.vars(var, miss) {
            return self.column_number(vars, index, miss);
        }
        match theirs(self.kind, var) {
            AgentVar::Patch(var) => {
                let patch = self.patch(miss);
                self.coordinate(var, patch)
            }
            AgentVar::Turtle(var) => {
                let slot = self.turtle_slot(miss);
                let lay = self.lay;
                let col = match var {
                    TurtleVar::Who => {
                        let who = self.b.ins().ushr_imm_u(self.agent, 32);
                        return self.b.ins().fcvt_from_uint(F64, who);
                    }
                    TurtleVar::Heading => lay.heading,
                    TurtleVar::Xcor => lay.xcor,
                    TurtleVar::Ycor => lay.ycor,
                    TurtleVar::Size => lay.size,
                    TurtleVar::PenSize => lay.pen_size,
                    _ => unreachable!("a variable `reads` takes"),
                };
                let (items, _) = self.col(col);
                let at = self.b.ins().ishl_imm_u(slot, 3);
                let at = self.b.ins().iadd(items, at);
                // These columns are set only by the engine's own code, behind a call.
                let flags = self.read();
                self.b.ins().load(F64, flags, at, 0)
            }
            AgentVar::Link(_) | AgentVar::TurtleOrLink(..) => {
                unreachable!("a variable read here")
            }
        }
    }

    /// The register a local is kept in, when it is.
    fn register(&self, i: usize) -> Option<Variable> {
        self.registers.get(i).copied().flatten()
    }

    /// Writes the locals kept in registers to their slots, for a closure that reads them.
    /// Each slot holds a number already (0 until now, or the input the function began with),
    /// so its number is all that changes.
    fn spill(&mut self) {
        for i in 0..self.registers.len() {
            if let Some(var) = self.register(i) {
                let x = self.b.use_var(var);
                let at = self.slot_at(i);
                let flags = self.held();
                self.b.ins().store(flags, x, at, layout::NUM as i32);
            }
        }
    }

    /// Stops the compile when code about to be handed to a closure reads or sets a local
    /// that is kept in a register: [`Scan`] and the generator must agree, and where they
    /// don't the body stays closures.
    fn check_closure(&self, n: &Node) {
        locals_in(n, self.cx.own, &mut |i| {
            assert!(
                self.register(i).is_none(),
                "a local kept in a register is read by a closure"
            );
        });
    }

    fn check_closure_stmt(&self, st: &Stmt) {
        locals_of(st, self.cx.own, &mut |i| {
            assert!(
                self.register(i).is_none(),
                "a local kept in a register is read by a closure"
            );
        });
    }

    /// A leaf's number where it is kept; `miss` when it doesn't hold one there.
    fn leaf(&mut self, leaf: Leaf, miss: Label) -> V {
        match leaf {
            Leaf::Var(var) => self.var(var, miss),
            Leaf::Slot(i) => match self.register(i) {
                Some(var) => self.b.use_var(var),
                None => {
                    let at = self.slot_at(i);
                    self.number_at(at, miss)
                }
            },
            Leaf::Global(i) => {
                let at = self.global_at(i);
                self.number_at(at, miss)
            }
            Leaf::Frame(_) => unreachable!("a local in a frame is read by a call"),
        }
    }

    /// A leaf's number, or true or false, where it is kept; `miss` for a value of another kind.
    fn leaf_plain(&mut self, leaf: Leaf, miss: Label) -> Plain {
        let at = match leaf {
            Leaf::Slot(i) if self.register(i).is_none() => self.slot_at(i),
            Leaf::Global(i) => self.global_at(i),
            Leaf::Var(var) if own(self.kind, var) => {
                let (vars, index) = self.vars(var, miss).expect("an own variable");
                return self.column_plain(vars, index, miss);
            }
            _ => {
                let x = self.leaf(leaf, miss);
                return self.plain_number(x);
            }
        };
        self.plain_at(at, miss)
    }

    /// [`Gen::there_number`], or true or false; `miss` for a value of another kind.
    fn there_plain(&mut self, node: &Node, miss: Label) -> Plain {
        let (var, f, numbers) = there(self.cx, self.kind, node).expect("matched by the caller");
        let patch = self.near_patch(f, numbers, miss);
        match self.patch_column(var) {
            Some(vars) => self.column_plain(vars, patch, miss),
            None => {
                let x = self.coordinate(var, patch);
                self.plain_number(x)
            }
        }
    }

    /// A number one of the engine's functions leaves in the slot for one when it returns
    /// other than 0; on 0, in a comparison its closure takes over, and anywhere else the
    /// function has left an error.
    fn called(&mut self, f: usize, part: i64, mode: Mode) -> V {
        let place = self.b.ins().stack_addr(I64, self.number, 0);
        let found = self.call5(f, part, place);
        match mode {
            Mode::Bail(bail) => {
                let ok = self.b.create_block();
                self.brif(found, ok, bail);
                self.b.switch_to_block(ok);
            }
            Mode::Exact(_) => self.check(found),
        }
        self.left()
    }

    /// A number read where it is kept by `fast`, which goes to the block it is given when
    /// there is none there: then the comparison's closure takes over, or `slow` reads it
    /// again as the engine does.
    fn read_or(
        &mut self,
        mode: Mode,
        fast: impl FnOnce(&mut Self, Label) -> V,
        slow: impl FnOnce(&mut Self, Prim) -> V,
    ) -> V {
        match mode {
            Mode::Bail(bail) => fast(self, bail),
            Mode::Exact(consumer) => {
                let miss = self.cold();
                let join = self.b.create_block();
                let result = self.b.append_block_param(join, F64);
                let x = fast(self, miss);
                self.b.ins().jump(join, &[BlockArg::Value(x)]);
                self.b.switch_to_block(miss);
                self.fell(Fell::Read);
                let y = slow(self, consumer);
                self.b.ins().jump(join, &[BlockArg::Value(y)]);
                self.b.switch_to_block(join);
                result
            }
        }
    }

    /// A leaf as a number.
    fn leaf_num(&mut self, leaf: Leaf, mode: Mode) -> V {
        self.read_or(
            mode,
            |g, miss| g.leaf(leaf, miss),
            |g, consumer| {
                let site = g.parts.keep((leaf, consumer));
                g.called(
                    helpers::h_leaf_num as *const () as usize,
                    site,
                    Mode::Exact(consumer),
                )
            },
        )
    }

    /// Deals with a result that isn't a finite number, as `checked` does.
    fn finite(&mut self, x: V, mode: Mode) {
        let size = self.b.ins().fabs(x);
        let most = self.b.ins().f64const(f64::INFINITY);
        let ok = self.b.ins().fcmp(FloatCC::LessThan, size, most);
        let on = self.b.create_block();
        match mode {
            Mode::Bail(bail) => self.brif(ok, on, bail),
            Mode::Exact(_) => {
                let off = self.cold();
                self.brif(ok, on, off);
                self.b.switch_to_block(off);
                let args = [x, self.out];
                self.call(
                    helpers::h_checked as *const () as usize,
                    &[F64, I64],
                    I32,
                    &args,
                );
                self.leave();
            }
        }
        self.b.switch_to_block(on);
    }

    /// Ends the function with a fault's error, or hands over to a comparison's closure.
    fn fault(&mut self, fault: Fault, mode: Mode) {
        match mode {
            Mode::Bail(bail) => self.jump(bail),
            Mode::Exact(_) => {
                let which = self.b.ins().iconst(I64, fault as i64);
                let args = [which, self.out];
                self.call(
                    helpers::h_fault as *const () as usize,
                    &[I64, I64],
                    I32,
                    &args,
                );
                self.leave();
            }
        }
    }

    /// A number worked out. In a comparison (`Bail`) every part of it is one of
    /// [`pure_num`]'s; anywhere else any value is taken, by its closure when nothing of it
    /// compiles, and one that isn't a number is its primitive's type error.
    fn num(&mut self, node: &Node, mode: Mode) -> V {
        if is_walk_constant(self.cx, node) {
            let (kept, inner) = walk_constant(self.cx, node).expect("checked just above");
            return self.kept(kept, inner, mode);
        }
        if let (Mode::Exact(_), Some(choice)) = (mode, Choice::of(node)) {
            let found = self.b.create_block();
            let number = self.b.append_block_param(found, F64);
            for (c, value) in &choice.branches {
                let (then, next) = (self.b.create_block(), self.b.create_block());
                self.cond(c, choice.prim, then, next);
                self.b.switch_to_block(then);
                let x = self.num(value, mode);
                self.b.ins().jump(found, &[BlockArg::Value(x)]);
                self.b.switch_to_block(next);
            }
            let x = self.num(choice.otherwise, mode);
            self.b.ins().jump(found, &[BlockArg::Value(x)]);
            self.b.switch_to_block(found);
            return number;
        }
        match node {
            Node::Const(Value::Number(x)) => self.b.ins().f64const(*x),
            Node::Prim(prim, args) if args.is_empty() && is_bound(*prim) => self.bound(*prim),
            Node::Prim(Prim::MouseXcor | Prim::MouseYcor, none) if none.is_empty() => self.read_or(
                mode,
                |g, miss| g.still_mouse(miss),
                |g, consumer| {
                    let closure = g.parts.keep(num(g.cx, node, consumer));
                    g.called(
                        helpers::h_num as *const () as usize,
                        closure,
                        Mode::Exact(consumer),
                    )
                },
            ),
            Node::Prim(prim @ (Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide), args)
                if args.len() == 2 =>
            {
                let inputs = match mode {
                    Mode::Bail(bail) => Mode::Bail(bail),
                    Mode::Exact(_) => Mode::Exact(*prim),
                };
                let x = self.num(&args[0], inputs);
                let y = self.num(&args[1], inputs);
                let result = match prim {
                    Prim::Plus => self.b.ins().fadd(x, y),
                    Prim::Minus => self.b.ins().fsub(x, y),
                    Prim::Times => self.b.ins().fmul(x, y),
                    _ => {
                        let zero = self.b.ins().f64const(0.0);
                        let by_zero = self.b.ins().fcmp(FloatCC::Equal, y, zero);
                        let on = self.b.create_block();
                        let off = self.cold();
                        self.brif(by_zero, off, on);
                        self.b.switch_to_block(off);
                        self.fault(Fault::DivisionByZero, mode);
                        self.b.switch_to_block(on);
                        self.b.ins().fdiv(x, y)
                    }
                };
                self.finite(result, mode);
                self.native += 1;
                result
            }
            // `scale-color`: the closures' function, called with the four numbers; the result is
            // not checked, as the tree's isn't.
            Node::Prim(Prim::ScaleColor, args) if args.len() == 4 => {
                let inputs = match mode {
                    Mode::Bail(bail) => Mode::Bail(bail),
                    Mode::Exact(_) => Mode::Exact(Prim::ScaleColor),
                };
                let xs: Vec<V> = args.iter().map(|a| self.num(a, inputs)).collect();
                self.native += 1;
                let f = helpers::h_scale_color as *const () as usize;
                self.call(f, &[F64, F64, F64, F64], F64, &xs)
            }
            // Rounding in place; `mod` and `remainder` with the check for 0; the others call the
            // closures' functions, which give NaN (no number does) with the error kept for
            // the code to end with.
            Node::Prim(prim, args) if jit_number(*prim, args.len()) => {
                let inputs = match mode {
                    Mode::Bail(bail) => Mode::Bail(bail),
                    Mode::Exact(_) => Mode::Exact(*prim),
                };
                let xs: Vec<V> = args.iter().map(|a| self.num(a, inputs)).collect();
                self.native += 1;
                let x = xs[0];
                match prim {
                    Prim::Floor => self.b.ins().floor(x),
                    Prim::Ceiling => self.b.ins().ceil(x),
                    Prim::Int => {
                        // Truncation in place, but a number past 2^53 is an error (NetLogo
                        // 7.0.4): the cold path asks `number_op1` for it.
                        let size = self.b.ins().fabs(x);
                        let most = self.b.ins().f64const(9_007_199_254_740_992.0);
                        let big = self.b.ins().fcmp(FloatCC::GreaterThan, size, most);
                        let on = self.b.create_block();
                        match mode {
                            Mode::Bail(bail) => self.brif(big, bail, on),
                            Mode::Exact(_) => {
                                let off = self.cold();
                                self.brif(big, off, on);
                                self.b.switch_to_block(off);
                                let f = helpers::h_int as *const () as usize;
                                self.call(f, &[F64, I64], F64, &[x, self.out]);
                                self.leave();
                            }
                        }
                        self.b.switch_to_block(on);
                        self.b.ins().trunc(x)
                    }
                    Prim::Round => {
                        let floor = self.b.ins().floor(x);
                        let past = self.b.ins().fsub(x, floor);
                        let half = self.b.ins().f64const(0.5);
                        let up = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, past, half);
                        let one = self.b.ins().f64const(1.0);
                        let next = self.b.ins().fadd(floor, one);
                        self.b.ins().select(up, next, floor)
                    }
                    Prim::Mod | Prim::Remainder => {
                        let y = xs[1];
                        let zero = self.b.ins().f64const(0.0);
                        let by_zero = self.b.ins().fcmp(FloatCC::Equal, y, zero);
                        let on = self.b.create_block();
                        let off = self.cold();
                        self.brif(by_zero, off, on);
                        self.b.switch_to_block(off);
                        self.fault(Fault::DivisionByZero, mode);
                        self.b.switch_to_block(on);
                        let result = if *prim == Prim::Mod {
                            let quotient = self.b.ins().fdiv(x, y);
                            let floor = self.b.ins().floor(quotient);
                            let times = self.b.ins().fmul(floor, y);
                            self.b.ins().fsub(x, times)
                        } else {
                            let f = helpers::h_remainder as *const () as usize;
                            self.call(f, &[F64, F64], F64, &[x, y])
                        };
                        self.finite(result, mode);
                        result
                    }
                    _ => {
                        // Where the error is kept: the function's `out`, or nowhere when a
                        // comparison's closure will make it again.
                        let out = match mode {
                            Mode::Bail(_) => self.b.ins().iconst(I64, 0),
                            Mode::Exact(_) => self.out,
                        };
                        let result = if *prim == Prim::Atan {
                            let f = helpers::h_atan as *const () as usize;
                            self.call(f, &[F64, F64, I64], F64, &[x, xs[1], out])
                        } else {
                            let f = match prim {
                                Prim::Ln => helpers::h_ln as *const () as usize,
                                Prim::Tan => helpers::h_tan as *const () as usize,
                                Prim::Asin => helpers::h_asin as *const () as usize,
                                _ => helpers::h_acos as *const () as usize,
                            };
                            self.call(f, &[F64, I64], F64, &[x, out])
                        };
                        let number = self.b.ins().fcmp(FloatCC::Equal, result, result);
                        let on = self.b.create_block();
                        let off = self.cold();
                        self.brif(number, on, off);
                        self.b.switch_to_block(off);
                        match mode {
                            Mode::Bail(bail) => self.jump(bail),
                            Mode::Exact(_) => self.leave(),
                        }
                        self.b.switch_to_block(on);
                        result
                    }
                }
            }
            // `random`: a draw, with its error (a bound too large) kept for the code to end with.
            Node::Prim(Prim::Random, args) if args.len() == 1 => {
                let Mode::Exact(_) = mode else {
                    unreachable!("`random` is not part of a comparison's machine code")
                };
                let n = self.num(&args[0], Mode::Exact(Prim::Random));
                self.native += 1;
                let f = helpers::h_random as *const () as usize;
                let result = self.call(f, &[I64, F64, I64], F64, &[self.m, n, self.out]);
                let number = self.b.ins().fcmp(FloatCC::Equal, result, result);
                let on = self.b.create_block();
                let off = self.cold();
                self.brif(number, on, off);
                self.b.switch_to_block(off);
                self.leave();
                self.b.switch_to_block(on);
                result
            }
            // `one-of` a constant list of numbers: a draw, which can't fail.
            Node::Prim(Prim::OneOf, args)
                if matches!(mode, Mode::Exact(_)) && table_number(node) =>
            {
                let table = constant_numbers(&args[0]).expect("checked just above");
                let table = self.parts.keep(table);
                let table = self.at(table);
                self.native += 1;
                let f = helpers::h_table_one_of as *const () as usize;
                self.call(f, &[I64, I64], F64, &[self.m, table])
            }
            // `item` of a constant list of numbers, read in place; an index outside the list
            // (NetLogo takes its integer part) goes to the engine for its error.
            Node::Prim(Prim::Item, args)
                if matches!(mode, Mode::Exact(_)) && table_number(node) =>
            {
                let Mode::Exact(consumer) = mode else {
                    unreachable!("checked just above")
                };
                let table = constant_numbers(&args[1]).expect("checked just above");
                let (items, len) = (table.as_ptr() as i64, table.len() as f64);
                self.parts.keep(table);
                let n = self.num(&args[0], Mode::Exact(Prim::Item));
                self.native += 1;
                let (low, high) = (self.b.ins().f64const(-1.0), self.b.ins().f64const(len));
                let above = self.b.ins().fcmp(FloatCC::GreaterThan, n, low);
                let below = self.b.ins().fcmp(FloatCC::LessThan, n, high);
                let inside = self.b.ins().band(above, below);
                let (there, off, join) =
                    (self.b.create_block(), self.cold(), self.b.create_block());
                let result = self.b.append_block_param(join, F64);
                self.brif(inside, there, off);
                self.b.switch_to_block(there);
                let index = self.b.ins().fcvt_to_sint_sat(I64, n);
                let offset = self.b.ins().ishl_imm_u(index, 3);
                let items = self.at(items);
                let at = self.b.ins().iadd(items, offset);
                let x = self.b.ins().load(F64, MemFlagsData::trusted(), at, 0);
                self.b.ins().jump(join, &[BlockArg::Value(x)]);
                self.b.switch_to_block(off);
                let place = self.b.ins().stack_addr(I64, self.number, 0);
                self.b.ins().store(MemFlagsData::trusted(), n, place, 0);
                let site = self.parts.keep((args[1].clone(), consumer));
                let y = self.called(helpers::h_table_item as *const () as usize, site, mode);
                self.b.ins().jump(join, &[BlockArg::Value(y)]);
                self.b.switch_to_block(join);
                result
            }
            // `item` of a list that is looked up by an index worked out in place.
            Node::Prim(Prim::Item, _)
                if matches!(mode, Mode::Exact(_)) && item_worked_out(self.cx, node).is_some() =>
            {
                let Mode::Exact(consumer) = mode else {
                    unreachable!("checked just above")
                };
                let (index, list) = item_worked_out(self.cx, node).expect("checked just above");
                let n = self.num(index, Mode::Exact(Prim::Item));
                self.native += 1;
                let place = self.b.ins().stack_addr(I64, self.number, 0);
                self.b.ins().store(MemFlagsData::trusted(), n, place, 0);
                let site = self.parts.keep(helpers::ListItem { list, consumer });
                self.called(helpers::h_list_item as *const () as usize, site, mode)
            }
            // `distancexy`: where the agent is read in place, and the distance by the topology's
            // own arithmetic.
            Node::Prim(Prim::DistanceXY, args)
                if args.len() == 2 && own_place(self.kind).is_some() =>
            {
                let inputs = match mode {
                    Mode::Bail(bail) => Mode::Bail(bail),
                    Mode::Exact(_) => Mode::Exact(Prim::DistanceXY),
                };
                let [across, up] = own_place(self.kind).expect("checked above").map(Node::Var);
                let from = [self.num(&across, inputs), self.num(&up, inputs)];
                let to = [self.num(&args[0], inputs), self.num(&args[1], inputs)];
                let f = helpers::h_distance as *const () as usize;
                let inputs = [self.m, from[0], from[1], to[0], to[1]];
                let result = self.call(f, &[I64, F64, F64, F64, F64], F64, &inputs);
                self.finite(result, mode);
                self.native += 1;
                result
            }
            // `^` and `exp`: the strict routines, called with the numbers, and the result
            // checked as every other number is.
            Node::Prim(prim @ (Prim::Power | Prim::Exp), args)
                if args.len() == if *prim == Prim::Power { 2 } else { 1 } =>
            {
                let inputs = match mode {
                    Mode::Bail(bail) => Mode::Bail(bail),
                    Mode::Exact(_) => Mode::Exact(*prim),
                };
                let x = self.num(&args[0], inputs);
                let result = if *prim == Prim::Power {
                    let y = self.num(&args[1], inputs);
                    let f = helpers::h_pow as *const () as usize;
                    self.call(f, &[F64, F64], F64, &[x, y])
                } else {
                    let f = helpers::h_exp as *const () as usize;
                    self.call(f, &[F64], F64, &[x])
                };
                self.finite(result, mode);
                self.native += 1;
                result
            }
            Node::Prim(prim, args) if args.len() == 1 && unary_number(*prim) => {
                let inputs = match mode {
                    Mode::Bail(bail) => Mode::Bail(bail),
                    Mode::Exact(_) => Mode::Exact(*prim),
                };
                let x = self.num(&args[0], inputs);
                self.native += 1;
                let result = match prim {
                    Prim::Negate => self.b.ins().fneg(x),
                    Prim::Abs => self.b.ins().fabs(x),
                    Prim::Sin | Prim::Cos => {
                        let f = if *prim == Prim::Sin {
                            helpers::h_sin as *const () as usize
                        } else {
                            helpers::h_cos as *const () as usize
                        };
                        self.call(f, &[F64], F64, &[x])
                    }
                    Prim::Sqrt => {
                        let zero = self.b.ins().f64const(0.0);
                        let negative = self.b.ins().fcmp(FloatCC::LessThan, x, zero);
                        let on = self.b.create_block();
                        let off = self.cold();
                        self.brif(negative, off, on);
                        self.b.switch_to_block(off);
                        match mode {
                            Mode::Bail(bail) => self.jump(bail),
                            Mode::Exact(_) => {
                                let args = [x, self.out];
                                let f = helpers::h_sqrt_negative as *const () as usize;
                                self.call(f, &[F64, I64], I32, &args);
                                self.leave();
                            }
                        }
                        self.b.switch_to_block(on);
                        self.b.ins().sqrt(x)
                    }
                    _ => {
                        // `random-float`: a draw, with no check of its result.
                        let f = helpers::h_random_float as *const () as usize;
                        let args = [self.m, x];
                        return self.call(f, &[I64, F64], F64, &args);
                    }
                };
                self.finite(result, mode);
                result
            }
            Node::Var(var) if reads(self.kind, *var) => self.leaf_num(Leaf::Var(*var), mode),
            Node::Local(slot) if in_slots(self.cx, *slot) => {
                self.leaf_num(Leaf::Slot(usize::from(slot.index)), mode)
            }
            Node::Global(i) => self.leaf_num(Leaf::Global(*i), mode),
            // A variable not read in place (a link's built-in ones), and a local in a frame:
            // read by the engine's code, with no closure.
            Node::Var(_) | Node::Local(_) => {
                let leaf = match node {
                    Node::Var(var) => Leaf::Var(*var),
                    Node::Local(slot) => Leaf::Frame(*slot),
                    _ => unreachable!("matched above"),
                };
                let (f, consumer) = match mode {
                    Mode::Bail(_) => (helpers::h_leaf_try as *const () as usize, Prim::With),
                    Mode::Exact(consumer) => (helpers::h_leaf_num as *const () as usize, consumer),
                };
                let site = self.parts.keep((leaf, consumer));
                self.called(f, site, mode)
            }
            Node::Call(index, args) => {
                let Mode::Exact(consumer) = mode else {
                    unreachable!("a call is not worked out in a comparison")
                };
                let held = self.call_of(*index, args, true);
                self.number_in(held, 0, consumer)
            }
            _ if kept_in(self.cx, node)
                || distance_kept(self.cx, self.kind, node).is_some()
                || neighbor_sum(self.kind, node).is_some() =>
            {
                self.read_or(
                    mode,
                    |g, miss| {
                        g.native += 1;
                        if let Some(sum) = neighbor_sum(g.kind, node) {
                            let sum = g.parts.keep(sum);
                            let f = helpers::h_neighbor_sum_try as *const () as usize;
                            return g.called(f, sum, Mode::Bail(miss));
                        }
                        let (f, read) = match distance_kept(g.cx, g.kind, node) {
                            Some(to) => {
                                let to: Option<Operand> = to.map(|to| operand(g.cx, to));
                                (
                                    helpers::h_distance_try as *const () as usize,
                                    g.parts.keep(to),
                                )
                            }
                            None => (
                                helpers::h_operand_try as *const () as usize,
                                g.parts.keep(operand(g.cx, node)),
                            ),
                        };
                        g.called(f, read, Mode::Bail(miss))
                    },
                    |g, consumer| {
                        g.check_closure(node);
                        let closure = g.parts.keep(num(g.cx, node, consumer));
                        g.called(
                            helpers::h_num as *const () as usize,
                            closure,
                            Mode::Exact(consumer),
                        )
                    },
                )
            }
            Node::Prim(prim @ (Prim::Dx | Prim::Dy), none)
                if none.is_empty() && self.kind == Kind::Turtle =>
            {
                self.native += 1;
                let f = match prim {
                    Prim::Dx => helpers::h_dx as *const () as usize,
                    _ => helpers::h_dy as *const () as usize,
                };
                self.read_or(
                    mode,
                    |g, miss| {
                        let heading = g.var(AgentVar::Turtle(TurtleVar::Heading), miss);
                        g.call(f, &[F64], F64, &[heading])
                    },
                    |g, consumer| {
                        let closure = g.parts.keep(num(g.cx, node, consumer));
                        g.called(
                            helpers::h_num as *const () as usize,
                            closure,
                            Mode::Exact(consumer),
                        )
                    },
                )
            }
            Node::Prim(Prim::Of, _)
                if of_here(self.cx, node, matches!(mode, Mode::Bail(_)), false) =>
            {
                self.native += 1;
                self.read_or(
                    mode,
                    |g, miss| {
                        let inner = match mode {
                            Mode::Bail(_) => Mode::Bail(miss),
                            exact => exact,
                        };
                        g.of_agent(node, inner, miss, false)
                    },
                    |g, consumer| {
                        g.check_closure(node);
                        let closure = g.parts.keep(num(g.cx, node, consumer));
                        g.called(
                            helpers::h_num as *const () as usize,
                            closure,
                            Mode::Exact(consumer),
                        )
                    },
                )
            }
            _ if here(self.kind, node, Prim::Count).is_some() => {
                let here = here(self.kind, node, Prim::Count).expect("matched above");
                self.count_here(here, mode)
            }
            _ if there(self.cx, self.kind, node).is_some() => self.read_or(
                mode,
                |g, miss| g.there_number(node, miss),
                |g, consumer| {
                    g.check_closure(node);
                    let closure = g.parts.keep(num(g.cx, node, consumer));
                    g.called(
                        helpers::h_num as *const () as usize,
                        closure,
                        Mode::Exact(consumer),
                    )
                },
            ),
            _ if link_read(self.kind, node).is_some() => {
                let read = link_read(self.kind, node).expect("checked just above");
                self.native += 1;
                self.read_or(
                    mode,
                    |g, miss| g.link_number(read, miss),
                    |g, consumer| {
                        let closure = g.parts.keep(num(g.cx, node, consumer));
                        g.called(
                            helpers::h_num as *const () as usize,
                            closure,
                            Mode::Exact(consumer),
                        )
                    },
                )
            }
            _ => match (of_myself(node), mode) {
                (Some(var), _) => self.read_or(
                    mode,
                    |g, miss| {
                        let var = g.parts.keep(var);
                        g.called(
                            helpers::h_myself as *const () as usize,
                            var,
                            Mode::Bail(miss),
                        )
                    },
                    |g, consumer| {
                        let closure = g.parts.keep(num(g.cx, node, consumer));
                        g.called(
                            helpers::h_num as *const () as usize,
                            closure,
                            Mode::Exact(consumer),
                        )
                    },
                ),
                (None, Mode::Exact(consumer)) => {
                    // Anything else: its closure, once, then its value as a number.
                    let held = self.room(1);
                    self.value_by_closure(node, held, 0);
                    self.number_in(held, 0, consumer)
                }
                (None, Mode::Bail(_)) => unreachable!("a number worked out in a comparison"),
            },
        }
    }

    /// A [`link_read`]: `[ v ] of end1` or `end2` of a variable a turtle reads in place, read
    /// there while the link and the turtle are at their slots; otherwise, and for the rest,
    /// by the engine's code ([`Gen::link_number_by_engine`]).
    fn link_number(&mut self, read: helpers::LinkRead, miss: Label) -> V {
        let helpers::LinkRead::End { first, var } = read else {
            return self.link_number_by_engine(read, miss);
        };
        if !reads(Kind::Turtle, var) {
            return self.link_number_by_engine(read, miss);
        }
        let engine = self.cold();
        let join = self.b.create_block();
        let result = self.b.append_block_param(join, F64);
        let agent = self.link_end(first, engine);
        // The turtle's variable, read as the turtle reads it, at the slot just checked.
        let checked = self.b.declare_var(I64);
        let slot = self.b.ins().band_imm_u(agent, 0xffff_ffff);
        self.b.def_var(checked, slot);
        let outer = (self.agent, self.kind, self.checked);
        (self.agent, self.kind, self.checked) = (agent, Kind::Turtle, checked);
        let x = self.var(var, engine);
        (self.agent, self.kind, self.checked) = outer;
        self.b.ins().jump(join, &[BlockArg::Value(x)]);
        self.b.switch_to_block(engine);
        let y = self.link_number_by_engine(read, miss);
        self.b.ins().jump(join, &[BlockArg::Value(y)]);
        self.b.switch_to_block(join);
        result
    }

    /// A [`link_read`] by the engine's code: its number, or `miss`.
    fn link_number_by_engine(&mut self, read: helpers::LinkRead, miss: Label) -> V {
        let read = self.parts.keep(read);
        self.called(
            helpers::h_link_read as *const () as usize,
            read,
            Mode::Bail(miss),
        )
    }

    /// `[ expr ] of t` in place ([`of_kinds`]): `expr` worked out in `mode` for the agent in
    /// the local, with that agent's input and the environment the closure of `of` gives the
    /// reporter (`Env::with_agent`), so every read, call and error in it is the agent's;
    /// `miss` when the local holds no living turtle or link, or one of a kind `expr` isn't
    /// worked out for here, before anything in `expr` has run.
    fn of_agent(&mut self, node: &Node, mode: Mode, miss: Label, value: bool) -> V {
        let (slot, expr, _) = of_local(self.cx, node).expect("an of of a local");
        let kinds = of_kinds(self.cx, node, matches!(mode, Mode::Bail(_)), value);
        if self.register(slot).is_some() {
            // A local kept in a register holds a number, which `of` refuses.
            self.jump(miss);
            let unreached = self.b.create_block();
            self.b.switch_to_block(unreached);
            return self.b.ins().f64const(0.0);
        }
        const _: () = assert!(std::mem::align_of::<Env<'static>>() <= 8);
        let room = self.b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            std::mem::size_of::<Env<'static>>() as u32,
            3,
        ));
        let inner = self.b.ins().stack_addr(I64, room, 0);
        let link_room = self.b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            std::mem::size_of::<helpers::LinkInput>() as u32,
            3,
        ));
        let link_input = self.b.ins().stack_addr(I64, link_room, 0);
        let place = self.slot_at(slot);
        let f = helpers::h_of_agent as *const () as usize;
        let args = [self.m, self.env, place, inner, link_input];
        let input = self.call(f, &[I64; 5], I64, &args);
        let (turtle, other, link) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        let join = self.b.create_block();
        let result = self.b.append_block_param(join, F64);
        let is_turtle = self
            .b
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, input, 0);
        self.brif(is_turtle, turtle, other);
        self.b.switch_to_block(other);
        let is_link = self
            .b
            .ins()
            .icmp_imm_s(IntCC::Equal, input, helpers::OF_LINK);
        self.brif(is_link, link, miss);
        let outer_kind = self.kind;
        for (block, kind, here) in [
            (turtle, Kind::Turtle, kinds[0]),
            (link, Kind::Link, kinds[1]),
        ] {
            self.b.switch_to_block(block);
            if !here {
                self.jump(miss);
                continue;
            }
            let agent = match kind {
                Kind::Turtle => input,
                _ => link_input,
            };
            let checked = self.b.declare_var(I64);
            let unknown = self.b.ins().iconst(I64, -1);
            self.b.def_var(checked, unknown);
            let outer = (self.agent, self.kind, self.env, self.checked);
            (self.agent, self.kind, self.env, self.checked) = (agent, kind, inner, checked);
            let x = self.num(expr, mode);
            (self.agent, self.kind, self.env, self.checked) = outer;
            self.b.ins().jump(join, &[BlockArg::Value(x)]);
        }
        self.b.switch_to_block(join);
        if matches!(outer_kind, Kind::Turtle | Kind::Link) {
            // What `expr` called may have killed the turtle running or packed the columns.
            let unknown = self.b.ins().iconst(I64, -1);
            self.b.def_var(self.checked, unknown);
        }
        result
    }

    /// `[ r inputs ] of t` as a condition ([`of_truth`]), to `t` or `f`: the call made for the
    /// turtle or link in the local as [`Gen::of_agent`] works a number out (the inputs and the
    /// call in the agent's environment, its errors the agent's), and its value read as true or
    /// false as the closures read a condition's value, with the closure's error for anything
    /// else. The condition's closure when the local holds no living turtle or link, or one of
    /// a kind the procedure isn't for, before anything has run.
    fn of_agent_truth(&mut self, node: &Node, consumer: Prim, t: Label, f: Label) {
        let (slot, asked, class) = of_truth(self.cx, node).expect("an of of a local");
        let general = cond(self.cx, node, consumer);
        let miss = self.cold();
        if self.register(slot).is_some() {
            // A local kept in a register holds a number, which `of` refuses.
            self.jump(miss);
        } else {
            let room = self.b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                std::mem::size_of::<Env<'static>>() as u32,
                3,
            ));
            let inner = self.b.ins().stack_addr(I64, room, 0);
            let link_room = self.b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                std::mem::size_of::<helpers::LinkInput>() as u32,
                3,
            ));
            let link_input = self.b.ins().stack_addr(I64, link_room, 0);
            let place = self.slot_at(slot);
            let h = helpers::h_of_agent as *const () as usize;
            let input = self.call(
                h,
                &[I64; 5],
                I64,
                &[self.m, self.env, place, inner, link_input],
            );
            let (turtle, other, link) = (
                self.b.create_block(),
                self.b.create_block(),
                self.b.create_block(),
            );
            let is_turtle = self
                .b
                .ins()
                .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, input, 0);
            self.brif(is_turtle, turtle, other);
            self.b.switch_to_block(other);
            let is_link = self
                .b
                .ins()
                .icmp_imm_s(IntCC::Equal, input, helpers::OF_LINK);
            self.brif(is_link, link, miss);
            for (block, kind, bit) in [(turtle, Kind::Turtle, 4), (link, Kind::Link, 1)] {
                self.b.switch_to_block(block);
                if class & bit == 0 {
                    self.jump(miss);
                    continue;
                }
                let agent = match kind {
                    Kind::Turtle => input,
                    _ => link_input,
                };
                let checked = self.b.declare_var(I64);
                let unknown = self.b.ins().iconst(I64, -1);
                self.b.def_var(checked, unknown);
                let outer = (self.agent, self.kind, self.env, self.checked);
                (self.agent, self.kind, self.env, self.checked) = (agent, kind, inner, checked);
                match asked {
                    Asked::Call(index, args) => {
                        let held = self.call_of(index, args, true);
                        (self.agent, self.kind, self.env, self.checked) = outer;
                        self.look_again();
                        self.truth_of(held, consumer, t, f);
                    }
                    Asked::Cond(of) => {
                        let ways = [t, f].map(|to| (self.b.create_block(), to));
                        self.cond(of, consumer, ways[0].0, ways[1].0);
                        (self.agent, self.kind, self.env, self.checked) = outer;
                        for (from, to) in ways {
                            self.b.switch_to_block(from);
                            self.look_again();
                            self.jump(to);
                        }
                    }
                }
            }
        }
        self.b.switch_to_block(miss);
        self.fell(Fell::Compared);
        self.call_cond(general, t, f);
    }

    /// After code another agent ran, which may have killed the agent running or packed the
    /// columns.
    fn look_again(&mut self) {
        if matches!(self.kind, Kind::Turtle | Kind::Link) {
            let unknown = self.b.ins().iconst(I64, -1);
            self.b.def_var(self.checked, unknown);
        }
    }

    /// The value a call left, which is taken, read as a condition's: to `t` or `f`, with the
    /// closures' error for one that is neither true nor false.
    fn truth_of(&mut self, held: StackSlot, consumer: Prim, t: Label, f: Label) {
        let value = self.b.ins().stack_addr(I64, held, 0);
        let neither = self.cold();
        self.truth_at(value, t, f, neither);
        self.b.switch_to_block(neither);
        let kept = self.parts.keep(consumer);
        let h = helpers::h_not_truth as *const () as usize;
        let found = self.call5(h, kept, value);
        let ok = self.b.ins().icmp_imm_u(IntCC::NotEqual, found, 0);
        self.check(ok);
        let truth = self.b.ins().icmp_imm_u(IntCC::Equal, found, 2);
        self.brif(truth, t, f);
    }

    /// Reads what [`kept_in`] says is kept elsewhere to a place on the stack: 1, or 0 with
    /// nothing written when it isn't there.
    fn read_kept(&mut self, node: &Node, held: StackSlot, at: i32) -> V {
        self.check_closure(node);
        self.native += 1;
        let read = self.parts.keep(operand(self.cx, node));
        let read = self.at(read);
        let place = self.b.ins().stack_addr(I64, held, at);
        let args = [self.m, self.env, read, place];
        let f = helpers::h_read_kept as *const () as usize;
        self.call(f, &[I64; 4], I32, &args)
    }

    /// A value worked out by its closure into room for one.
    fn value_by_closure(&mut self, node: &Node, held: StackSlot, at: i32) {
        self.check_closure(node);
        let closure = self.parts.keep(val(self.cx, node));
        let place = self.b.ins().stack_addr(I64, held, at);
        let made = self.call5(helpers::h_val as *const () as usize, closure, place);
        self.check(made);
        self.calls += 1;
    }

    /// The number of the value at a place on the stack, which is given up; a value that
    /// isn't a number ends the function with `consumer`'s type error.
    fn number_in(&mut self, held: StackSlot, at: i32, consumer: Prim) -> V {
        let place = self.b.ins().stack_addr(I64, held, at);
        let flags = MemFlagsData::trusted();
        let tag = self.b.ins().load(I16, flags, place, layout::TAG as i32);
        let number = self
            .b
            .ins()
            .icmp_imm_u(IntCC::Equal, tag, i64::from(layout::NUMBER));
        let ok = self.b.create_block();
        let off = self.cold();
        self.brif(number, ok, off);
        self.b.switch_to_block(off);
        let consumer = self.parts.keep(consumer);
        self.call5(helpers::h_not_number as *const () as usize, consumer, place);
        self.leave();
        self.b.switch_to_block(ok);
        self.b.ins().load(F64, flags, place, layout::NUM as i32)
    }

    /// A part kept for the walk: read where it is kept, as `Kept::read` reads it, or worked
    /// out and kept by the engine.
    fn kept(&mut self, kept: std::sync::Arc<Kept>, inner: Val, mode: Mode) -> V {
        let consumer = match mode {
            Mode::Bail(_) => Prim::With,
            Mode::Exact(consumer) => consumer,
        };
        let kept_at = std::sync::Arc::as_ptr(&kept) as i64;
        let part = self.parts.keep(KeptPart {
            kept,
            inner,
            consumer,
        });
        let (mine, unchanged, hit, join) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        let miss = self.cold();
        let result = self.b.append_block_param(join, F64);
        let flags = self.read();
        let walk = self.b.ins().load(I64, flags, self.m, self.lay.m_walk);
        self.brif(walk, mine, miss);

        self.b.switch_to_block(mine);
        let atomic = MemFlagsData::trusted();
        let walk_at = self.at(kept_at + self.lay.kept_walk);
        let before = self.b.ins().atomic_load(I64, atomic, walk_at);
        let same = self.b.ins().icmp(IntCC::Equal, before, walk);
        self.brif(same, unchanged, miss);

        self.b.switch_to_block(unchanged);
        let bits_at = self.at(kept_at + self.lay.kept_bits);
        let bits = self.b.ins().atomic_load(I64, atomic, bits_at);
        let after = self.b.ins().atomic_load(I64, atomic, walk_at);
        let same = self.b.ins().icmp(IntCC::Equal, after, walk);
        self.brif(same, hit, miss);

        self.b.switch_to_block(hit);
        let x = self.b.ins().bitcast(F64, MemFlagsData::new(), bits);
        self.b.ins().jump(join, &[BlockArg::Value(x)]);

        self.b.switch_to_block(miss);
        let f = match mode {
            Mode::Bail(_) => helpers::h_kept_try as *const () as usize,
            Mode::Exact(_) => helpers::h_kept_num as *const () as usize,
        };
        let x = self.called(f, part, mode);
        self.b.ins().jump(join, &[BlockArg::Value(x)]);

        self.b.switch_to_block(join);
        result
    }

    // --- Conditions -------------------------------------------------------------------------

    /// The closure of a comparison that reads locals, after those kept in registers are
    /// written to their slots for it: 0 for false, 1 for true, 2 with its error in `out`.
    /// In a procedure that runs without a frame ([`Gen::lazy_frame`]), one is made for the
    /// call and dropped after it, whatever the closure gave.
    fn cond_with_locals(&mut self, general: Cond) -> V {
        self.fell(Fell::Compared);
        let kept = self.registers.iter().any(Option::is_some);
        let outer = match self.lazy_frame {
            Some(size) if kept => {
                let size = self.b.ins().iconst(I64, size as i64);
                let f = helpers::h_frame as *const () as usize;
                Some(self.call(f, &[I64, I64], I64, &[self.m, size]))
            }
            _ => None,
        };
        self.spill();
        let closure = self.parts.keep(general);
        let closure = self.at(closure);
        let args = [self.m, self.env, closure, self.out];
        let found = self.call(helpers::h_cond as *const () as usize, &[I64; 4], I32, &args);
        if let Some(outer) = outer {
            let f = helpers::h_unframe as *const () as usize;
            self.call(f, &[I64, I64], I32, &[self.m, outer]);
        }
        found
    }

    /// A condition as its closure, going to `t` or `f`, or leaving with its error.
    fn call_cond(&mut self, c: Cond, t: Label, f: Label) {
        let closure = self.parts.keep(c);
        let closure = self.at(closure);
        let args = [self.m, self.env, closure, self.out];
        let result = self.call(helpers::h_cond as *const () as usize, &[I64; 4], I32, &args);
        let ok = self.b.ins().icmp_imm_u(IntCC::NotEqual, result, 2);
        self.check(ok);
        self.brif(result, t, f);
    }

    /// True or false read where it is kept, at an address: to `t` or `f`, or to `miss` when
    /// the value there is neither.
    fn truth_at(&mut self, value: V, t: Label, f: Label, miss: Label) {
        let boolean = self.tagged(value, layout::BOOLEAN);
        let ok = self.b.create_block();
        self.brif(boolean, ok, miss);
        self.b.switch_to_block(ok);
        let flags = self.held();
        let truth = self.b.ins().load(I8, flags, value, layout::BOOL as i32);
        self.brif(truth, t, f);
    }

    /// A comparison of two numbers worked out in place ([`pure_num`]) as a value, 1 or 0,
    /// with no branch on which: `None` for any other condition. Where the result is wanted
    /// as a value (`set`, `report`, the reporter of an `of`), a branch on it would be one
    /// the processor can't predict when the numbers vary from agent to agent, which costs
    /// more than the comparison (measured: `[ v > 4 ] of patches` ran a quarter slower as
    /// machine code that branched than as its closure, which doesn't).
    fn compared(&mut self, node: &Node, consumer: Prim) -> Option<V> {
        let Node::Prim(prim, args) = node else {
            return None;
        };
        if !comparison(*prim)
            || own_against_string(self.cx, self.kind, args).is_some()
            || !pure_sides(self.cx, self.kind, args)
        {
            return None;
        }
        let general = cond(self.cx, node, consumer);
        let reads = self.mouse_reads(node);
        let (bail, join) = (self.cold(), self.b.create_block());
        let result = self.b.append_block_param(join, I8);
        let x = self.num(&args[0], Mode::Bail(bail));
        let y = self.num(&args[1], Mode::Bail(bail));
        // As Java's doubles compare: with NaN only `!=` is true.
        let test = match prim {
            Prim::Eq => FloatCC::Equal,
            Prim::Ne => FloatCC::NotEqual,
            Prim::Lt => FloatCC::LessThan,
            Prim::Gt => FloatCC::GreaterThan,
            Prim::Le => FloatCC::LessThanOrEqual,
            _ => FloatCC::GreaterThanOrEqual,
        };
        let passed = self.b.ins().fcmp(test, x, y);
        self.b.ins().jump(join, &[BlockArg::Value(passed)]);
        self.b.switch_to_block(bail);
        self.set_mouse_reads(reads);
        // The closure reads the comparison's locals in their slots.
        let found = self.cond_with_locals(general);
        let ok = self.b.ins().icmp_imm_u(IntCC::NotEqual, found, 2);
        self.check(ok);
        let found = self.b.ins().ireduce(I8, found);
        self.b.ins().jump(join, &[BlockArg::Value(found)]);
        self.b.switch_to_block(join);
        self.native += 1;
        Some(result)
    }

    /// A condition, going to `t` when it is true and `f` when it is false.
    fn cond(&mut self, node: &Node, consumer: Prim, t: Label, f: Label) {
        match node {
            Node::Const(Value::Boolean(b)) => self.jump(if *b { t } else { f }),
            Node::Prim(Prim::And, args) if args.len() == 2 => {
                let second = self.b.create_block();
                self.cond(&args[0], Prim::And, second, f);
                self.b.switch_to_block(second);
                self.cond(&args[1], Prim::And, t, f);
            }
            Node::Prim(Prim::Or, args) if args.len() == 2 => {
                let second = self.b.create_block();
                self.cond(&args[0], Prim::Or, t, second);
                self.b.switch_to_block(second);
                self.cond(&args[1], Prim::Or, t, f);
            }
            Node::Prim(Prim::Not, args) if args.len() == 1 => {
                self.cond(&args[0], Prim::Not, f, t);
            }
            Node::Prim(prim @ (Prim::Eq | Prim::Ne), args)
                if own_against_string(self.cx, self.kind, args).is_some() =>
            {
                let (kept, k) =
                    own_against_string(self.cx, self.kind, args).expect("matched above");
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let (same, other) = if *prim == Prim::Ne { (f, t) } else { (t, f) };
                self.against_string(kept, &k, same, other, bail);
                self.b.switch_to_block(bail);
                self.fell(Fell::Compared);
                self.call_cond(general, t, f);
                self.native += 1;
            }
            Node::Prim(prim @ (Prim::Eq | Prim::Ne), args)
                if against_nobody(self.cx, self.kind, args).is_some() =>
            {
                let kept = against_nobody(self.cx, self.kind, args).expect("matched above");
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let (nobody, other) = if *prim == Prim::Ne { (f, t) } else { (t, f) };
                self.is_nobody(kept, nobody, other, bail);
                self.b.switch_to_block(bail);
                self.fell(Fell::Compared);
                self.call_cond(general, t, f);
                self.native += 1;
            }
            Node::Prim(prim, args) if kept_equality(self.cx, self.kind, *prim, args) => {
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let (same, other) = if *prim == Prim::Ne { (f, t) } else { (t, f) };
                self.equal_kept(args, same, other, bail);
                self.b.switch_to_block(bail);
                self.fell(Fell::Compared);
                self.call_cond(general, t, f);
                self.native += 1;
            }
            Node::Prim(prim, args)
                if against_towards(self.cx, self.kind, *prim, args).is_some() =>
            {
                let [heading, x, y] =
                    against_towards(self.cx, self.kind, *prim, args).expect("matched above");
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let [across, up] = own_place(self.kind).expect("checked above").map(Node::Var);
                let [heading, from_x, from_y, x, y] =
                    [heading, &across, &up, x, y].map(|n| self.num(n, Mode::Bail(bail)));
                let side_of = helpers::h_heading_side as *const () as usize;
                let side = self.call(
                    side_of,
                    &[I64, F64, F64, F64, F64, F64],
                    I32,
                    &[self.m, heading, from_x, from_y, x, y],
                );
                let certain = self.b.create_block();
                let unsure = self.b.ins().icmp_imm_u(IntCC::Equal, side, 2);
                self.brif(unsure, bail, certain);
                self.b.switch_to_block(certain);
                match prim {
                    Prim::Gt | Prim::Ge => self.brif(side, t, f),
                    _ => self.brif(side, f, t),
                }
                self.b.switch_to_block(bail);
                let found = self.cond_with_locals(general);
                let ok = self.b.ins().icmp_imm_u(IntCC::NotEqual, found, 2);
                self.check(ok);
                self.brif(found, t, f);
                self.native += 1;
            }
            Node::Prim(prim, args) if comparison(*prim) && pure_sides(self.cx, self.kind, args) => {
                let general = cond(self.cx, node, consumer);
                let reads = self.mouse_reads(node);
                let bail = self.cold();
                let x = self.num(&args[0], Mode::Bail(bail));
                let y = self.num(&args[1], Mode::Bail(bail));
                // As Java's doubles compare: with NaN only `!=` is true.
                let test = match prim {
                    Prim::Eq => FloatCC::Equal,
                    Prim::Ne => FloatCC::NotEqual,
                    Prim::Lt => FloatCC::LessThan,
                    Prim::Gt => FloatCC::GreaterThan,
                    Prim::Le => FloatCC::LessThanOrEqual,
                    _ => FloatCC::GreaterThanOrEqual,
                };
                let passed = self.b.ins().fcmp(test, x, y);
                self.brif(passed, t, f);
                self.b.switch_to_block(bail);
                self.set_mouse_reads(reads);
                // Values that aren't both numbers, compared where they are kept.
                let in_register = |a: &Node| matches!(a, Node::Local(slot) if self.register(usize::from(slot.index)).is_some());
                if matches!(prim, Prim::Eq | Prim::Ne)
                    && kept_sides(self.cx, self.kind, args)
                    && !args.iter().any(in_register)
                {
                    let miss = self.cold();
                    let (same, other) = if *prim == Prim::Ne { (f, t) } else { (t, f) };
                    self.equal_kept(args, same, other, miss);
                    self.b.switch_to_block(miss);
                }
                // The closure reads the comparison's locals in their slots.
                let found = self.cond_with_locals(general);
                let ok = self.b.ins().icmp_imm_u(IntCC::NotEqual, found, 2);
                self.check(ok);
                self.brif(found, t, f);
                self.native += 1;
            }
            _ if here(self.kind, node, Prim::Any).is_some() => {
                let here = here(self.kind, node, Prim::Any).expect("matched above");
                let any = self.count_here(here, Mode::Exact(consumer));
                let none = self.b.ins().f64const(0.0);
                let any = self.b.ins().fcmp(FloatCC::NotEqual, any, none);
                self.brif(any, t, f);
            }
            // True or false in one of the agent's own variables, a local or a global, read
            // where it is; anything else there goes to the closure, with its error.
            Node::Var(var) if own(self.kind, *var) => {
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let (vars, index) = self.vars(*var, bail).expect("an own variable");
                let numbers = self.holds_numbers(vars);
                let values = self.b.create_block();
                self.brif(numbers, bail, values);
                self.b.switch_to_block(values);
                let value = self.item(vars, index, self.lay.values, VALUE);
                self.truth_at(value, t, f, bail);
                self.b.switch_to_block(bail);
                self.fell(Fell::Compared);
                self.call_cond(general, t, f);
                self.native += 1;
            }
            Node::Local(slot) if in_slots(self.cx, *slot) => {
                self.check_closure(node);
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let value = self.slot_at(usize::from(slot.index));
                self.truth_at(value, t, f, bail);
                self.b.switch_to_block(bail);
                self.fell(Fell::Compared);
                self.call_cond(general, t, f);
                self.native += 1;
            }
            Node::Global(i) => {
                let general = cond(self.cx, node, consumer);
                let bail = self.cold();
                let value = self.global_at(*i);
                self.truth_at(value, t, f, bail);
                self.b.switch_to_block(bail);
                self.fell(Fell::Compared);
                self.call_cond(general, t, f);
                self.native += 1;
            }
            // A call, whose value is read as true or false.
            Node::Call(index, args) => {
                let held = self.call_of(*index, args, true);
                self.truth_of(held, consumer, t, f);
            }
            _ if Choice::of(node).is_some() => {
                let choice = Choice::of(node).expect("matched above");
                for (c, value) in &choice.branches {
                    let (then, next) = (self.b.create_block(), self.b.create_block());
                    self.cond(c, choice.prim, then, next);
                    self.b.switch_to_block(then);
                    self.cond(value, consumer, t, f);
                    self.b.switch_to_block(next);
                }
                self.cond(choice.otherwise, consumer, t, f);
            }
            _ if of_truth(self.cx, node).is_some() => {
                self.check_closure(node);
                self.of_agent_truth(node, consumer, t, f);
                self.native += 1;
            }
            _ => {
                self.check_closure(node);
                let general = cond(self.cx, node, consumer);
                self.call_cond(general, t, f);
                self.calls += 1;
            }
        }
    }

    /// A value kept in place against a string, as `against_string` compares them: to `same`
    /// when it is a string with the same text, to `other` when it is anything else, to `bail`
    /// when it is in a column of numbers or can't be read in place.
    fn against_string(&mut self, kept: Leaf, k: &str, same: Label, other: Label, bail: Label) {
        let value = match kept {
            Leaf::Var(var) => {
                let (vars, index) = self.vars(var, bail).expect("an own variable");
                let numbers = self.holds_numbers(vars);
                let values = self.b.create_block();
                self.brif(numbers, bail, values);
                self.b.switch_to_block(values);
                self.item(vars, index, self.lay.values, VALUE)
            }
            Leaf::Slot(i) => {
                assert!(
                    self.register(i).is_none(),
                    "a local kept in a register is compared with a string"
                );
                self.slot_at(i)
            }
            Leaf::Global(i) => self.global_at(i),
            Leaf::Frame(_) => unreachable!("a local read in place is in the slots"),
        };
        let flags = self.read();
        let string = self.tagged(value, layout::STRING);
        let text = self.b.create_block();
        self.brif(string, text, other);
        self.b.switch_to_block(text);
        let len = self.b.ins().load(I64, flags, value, self.lay.str_len);
        let same_len = self.b.ins().icmp_imm_s(IntCC::Equal, len, k.len() as i64);
        let mut next = self.b.create_block();
        self.brif(same_len, next, other);
        // The text eight bytes at a time; a string's memory ends on a multiple of eight, so
        // the last, shorter piece is read whole and its other bytes passed over.
        let bytes = k.as_bytes();
        for (i, piece) in bytes.chunks(8).enumerate() {
            self.b.switch_to_block(next);
            let mut word = [0u8; 8];
            word[..piece.len()].copy_from_slice(piece);
            let want = i64::from_le_bytes(word);
            let at = self.b.ins().load(I64, flags, value, self.lay.str_ptr);
            let mut got = self
                .b
                .ins()
                .load(I64, flags, at, self.lay.str_data + (i * 8) as i32);
            if piece.len() < 8 {
                let mask = (1i64 << (piece.len() * 8)) - 1;
                got = self.b.ins().band_imm_s(got, mask);
            }
            let want = self.b.ins().iconst(I64, want);
            let equal = self.b.ins().icmp(IntCC::Equal, got, want);
            next = self.b.create_block();
            self.brif(equal, next, other);
        }
        self.b.switch_to_block(next);
        self.jump(same);
    }

    /// Whether a value kept in place is `nobody`, or a turtle that has died: to `nobody` or
    /// `other`, or to `bail` when it can't be told here (a link, or what a column doesn't hold).
    fn is_nobody(&mut self, kept: Leaf, nobody: Label, other: Label, bail: Label) {
        let value = match kept {
            Leaf::Var(var) => {
                let (vars, index) = self.vars(var, bail).expect("an own variable");
                let numbers = self.holds_numbers(vars);
                let values = self.b.create_block();
                self.brif(numbers, other, values);
                self.b.switch_to_block(values);
                self.item(vars, index, self.lay.values, VALUE)
            }
            Leaf::Slot(i) => {
                assert!(
                    self.register(i).is_none(),
                    "a local kept in a register is compared with nobody"
                );
                self.slot_at(i)
            }
            Leaf::Global(i) => self.global_at(i),
            Leaf::Frame(_) => unreachable!("a local read in place is in the slots"),
        };
        let flags = self.held();
        let tag = self.b.ins().load(I16, flags, value, layout::TAG as i32);
        let is = |g: &mut Self, want: u16, then: Label| {
            let next = g.b.create_block();
            let same = g.b.ins().icmp_imm_u(IntCC::Equal, tag, i64::from(want));
            g.brif(same, then, next);
            g.b.switch_to_block(next);
        };
        let turtle = self.b.create_block();
        is(self, layout::NOBODY_TAG, nobody);
        is(self, layout::TURTLE_TAG, turtle);
        is(self, layout::NUMBER, other);
        is(self, layout::BOOLEAN, other);
        is(self, layout::PATCH_TAG, other);
        self.jump(bail);
        // A turtle at the place its who number names, as `Turtles::slot` looks there first.
        self.b.switch_to_block(turtle);
        let who = self.b.ins().load(I32, flags, value, layout::WHO as i32);
        let slot = self.b.ins().uextend(I64, who);
        let (whos, len) = self.col(self.lay.who);
        let inside = self.b.ins().icmp(IntCC::UnsignedLessThan, slot, len);
        let (there, own, moved) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.brif(inside, there, moved);
        self.b.switch_to_block(there);
        let flags = self.read();
        let at = self.b.ins().ishl_imm_u(slot, 2);
        let at = self.b.ins().iadd(whos, at);
        let found = self.b.ins().load(I32, flags, at, 0);
        let same = self.b.ins().icmp(IntCC::Equal, found, who);
        self.brif(same, own, moved);
        self.b.switch_to_block(own);
        let (alive, _) = self.col(self.lay.alive);
        let at = self.b.ins().iadd(alive, slot);
        let alive = self.b.ins().load(I8, flags, at, 0);
        self.brif(alive, other, nobody);
        self.b.switch_to_block(moved);
        let f = helpers::h_turtle_alive as *const () as usize;
        let alive = self.call(f, &[I64, I32], I32, &[self.m, who]);
        self.brif(alive, other, nobody);
    }

    /// Two values read where they are kept ([`kept_sides`]) compared as `=` compares them, to
    /// `same` or `other`, or to `miss` when one isn't there.
    fn equal_kept(&mut self, args: &[Node], same: Label, other: Label, miss: Label) {
        args.iter().for_each(|a| self.check_closure(a));
        let sides: [Operand; 2] = [operand(self.cx, &args[0]), operand(self.cx, &args[1])];
        let sides = self.parts.keep(sides);
        let sides = self.at(sides);
        let f = helpers::h_equal as *const () as usize;
        let found = self.call(f, &[I64; 3], I32, &[self.m, self.env, sides]);
        let known = self.b.create_block();
        let missed = self.b.ins().icmp_imm_u(IntCC::Equal, found, 2);
        self.brif(missed, miss, known);
        self.b.switch_to_block(known);
        self.brif(found, same, other);
    }

    // --- Stores and calls -------------------------------------------------------------------

    /// Writes a number as a value at a place on the stack.
    fn write_number(&mut self, held: StackSlot, at: i32, x: V) {
        let place = self.b.ins().stack_addr(I64, held, at);
        let flags = MemFlagsData::trusted();
        let tag = self.b.ins().iconst(I16, i64::from(layout::NUMBER));
        self.b.ins().store(flags, tag, place, layout::TAG as i32);
        self.b.ins().store(flags, x, place, layout::NUM as i32);
    }

    /// Sets a place to a number, or to true or false: where it is kept when that holds one of
    /// them too, otherwise as the closures set it.
    fn store_plain(&mut self, dest: Dest, x: &Plain) {
        let (slow, after) = (self.cold(), self.b.create_block());
        match dest {
            Dest::Var(var) if own(self.kind, var) => {
                let (vars, index) = self.vars(var, slow).expect("an own variable");
                self.plain_in_column(vars, index, x, slow);
            }
            Dest::Var(_) => self.jump(slow),
            Dest::Slot(i) => {
                let at = self.slot_at(i);
                self.store_over(at, x, slow);
            }
            Dest::Global(i) => {
                let at = self.global_at(i);
                self.store_over(at, x, slow);
            }
        }
        if !matches!(dest, Dest::Var(var) if !own(self.kind, var)) {
            self.jump(after);
        }
        self.b.switch_to_block(slow);
        let held = self.room(1);
        let place = self.b.ins().stack_addr(I64, held, 0);
        self.write_plain(MemFlagsData::trusted(), place, x);
        self.store_held(dest, held);
        self.jump(after);
        self.b.switch_to_block(after);
    }

    /// Sets a place to the value on the stack, which is taken, as the closures set it.
    fn store_held(&mut self, dest: Dest, held: StackSlot) {
        if let Dest::Slot(i) = dest {
            assert!(
                self.register(i).is_none(),
                "a local kept in a register is set to a value that may not be a number"
            );
        }
        let target = self.parts.keep(match dest {
            Dest::Var(var) => Target::Var(var),
            Dest::Slot(i) => Target::Slot(i),
            Dest::Global(i) => Target::Global(i),
        });
        let place = self.b.ins().stack_addr(I64, held, 0);
        let failed = self.call5(helpers::h_store as *const () as usize, target, place);
        self.check_not(failed);
    }

    /// Sets a place to a number: where it is kept when it holds numbers there, otherwise as
    /// the closures set it.
    fn store_number(&mut self, dest: Dest, x: V) {
        if let Dest::Var(var) = dest
            && !own(self.kind, var)
            && !a_color(self.kind, var)
        {
            // A built-in variable: the engine checks and sets it.
            let var = self.parts.keep(var);
            let var = self.at(var);
            let args = [self.m, self.env, var, x, self.out];
            let f = helpers::h_set_num as *const () as usize;
            let failed = self.call(f, &[I64, I64, I64, F64, I64], I32, &args);
            return self.check_not(failed);
        }
        if let Dest::Slot(i) = dest
            && let Some(var) = self.register(i)
        {
            return self.b.def_var(var, x);
        }
        let after = self.b.create_block();
        let slow = self.cold();
        match dest {
            Dest::Var(var) if own(self.kind, var) || a_color(self.kind, var) => {
                if a_color(self.kind, var) {
                    self.check_color(x, slow);
                }
                let (vars, index) = self.vars(var, slow).expect("an own variable");
                self.store_in_column(vars, index, x, slow);
                self.jump(after);
            }
            Dest::Var(_) => unreachable!("set by the engine, above"),
            Dest::Slot(_) | Dest::Global(_) => {
                // Over a number, which leaves nothing to drop.
                let at = match dest {
                    Dest::Slot(i) => self.slot_at(i),
                    Dest::Global(i) => self.global_at(i),
                    Dest::Var(_) => unreachable!("matched above"),
                };
                let number = self.tagged(at, layout::NUMBER);
                let store = self.b.create_block();
                self.brif(number, store, slow);
                self.b.switch_to_block(store);
                let flags = self.held();
                self.b.ins().store(flags, x, at, layout::NUM as i32);
                self.jump(after);
            }
        }
        self.b.switch_to_block(slow);
        self.fell(Fell::Stored);
        let held = self.room(1);
        self.write_number(held, 0, x);
        self.store_held(dest, held);
        self.jump(after);
        self.b.switch_to_block(after);
    }

    /// Works a value out into room for one on the stack: a number in machine code where it
    /// can be, anything else by the engine. It gives the number when the value can only be
    /// one.
    fn value_into(&mut self, node: &Node, held: StackSlot, at: i32) -> Option<V> {
        if let Some(consumer) = number_consumer(node) {
            let x = self.num(node, Mode::Exact(consumer));
            self.write_number(held, at, x);
            return Some(x);
        }
        if let Node::Const(Value::Number(x)) = node {
            let x = self.b.ins().f64const(*x);
            self.write_number(held, at, x);
            return Some(x);
        }
        if let Some(leaf) = plain(self.cx, self.kind, node) {
            // A number where it is kept; anything else there as the value it is.
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.leaf_plain(leaf, slow);
            let place = self.b.ins().stack_addr(I64, held, at);
            self.write_plain(MemFlagsData::trusted(), place, &x);
            self.jump(after);
            self.b.switch_to_block(slow);
            let site = self.parts.keep((leaf, Prim::With));
            let place = self.b.ins().stack_addr(I64, held, at);
            let made = self.call5(helpers::h_leaf_val as *const () as usize, site, place);
            self.check(made);
            self.jump(after);
            self.b.switch_to_block(after);
            self.native += 1;
            return None;
        }
        if of_here(self.cx, node, false, true) {
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.of_agent(node, Mode::Exact(Prim::Of), slow, true);
            self.write_number(held, at, x);
            self.jump(after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(node, held, at);
            self.jump(after);
            self.b.switch_to_block(after);
            self.native += 1;
            return None;
        }
        if there(self.cx, self.kind, node).is_some() {
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.there_plain(node, slow);
            let place = self.b.ins().stack_addr(I64, held, at);
            self.write_plain(MemFlagsData::trusted(), place, &x);
            self.jump(after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(node, held, at);
            self.jump(after);
            self.b.switch_to_block(after);
            return None;
        }
        if kept_in(self.cx, node) {
            let (slow, after) = (self.cold(), self.b.create_block());
            let read = self.read_kept(node, held, at);
            self.brif(read, after, slow);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(node, held, at);
            self.jump(after);
            self.b.switch_to_block(after);
            return None;
        }
        if let Some(read) = link_read(self.kind, node) {
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.link_number(read, slow);
            self.write_number(held, at, x);
            self.jump(after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(node, held, at);
            self.jump(after);
            self.b.switch_to_block(after);
            self.native += 1;
            return None;
        }
        if let Node::Call(index, args) = node {
            let result = self.call_of(*index, args, true);
            // The value moves from the call's room to its place.
            let flags = MemFlagsData::trusted();
            let from = self.b.ins().stack_addr(I64, result, 0);
            let to = self.b.ins().stack_addr(I64, held, at);
            for word in 0..layout::VALUE as i32 / 8 {
                let bits = self.b.ins().load(I64, flags, from, word * 8);
                self.b.ins().store(flags, bits, to, word * 8);
            }
            return None;
        }
        self.value_by_closure(node, held, at);
        None
    }

    /// A call of a procedure with its inputs worked out in place: the room its inputs were
    /// in, which holds a reporter's value afterwards.
    ///
    /// The procedure's machine code is called directly, with the inputs as numbers, when
    /// all of this holds as the call is made: the machine runs this store's program and its
    /// calls needn't go through the engine (`Machine::direct`); the procedure has a direct
    /// entry ([`super::Unit::direct_cell`]) and its code is made; and every input is a
    /// number. Otherwise the engine makes the call ([`helpers::h_call`]), which takes the
    /// inputs as the values they are.
    fn call_of(&mut self, index: usize, args: &[Node], reporter: bool) -> StackSlot {
        let held = self.room(args.len().max(1));
        self.pending.push((held, 0));
        let mut numbers = Vec::with_capacity(args.len());
        for (i, arg) in args.iter().enumerate() {
            numbers.push(self.value_into(arg, held, (i * layout::VALUE) as i32));
            self.pending.last_mut().expect("pushed above").1 = i + 1;
        }
        // The call takes its inputs, whatever becomes of it.
        self.pending.pop();
        let site = self.parts.keep(CallSite {
            index,
            inputs: args.len(),
            reporter,
        });
        let cell = self
            .store
            .procedure(index)
            .and_then(|unit| unit.direct_cell(self.kind, args.len()));
        let after = self.b.create_block();
        if let Some(cell) = cell {
            let slow = self.cold();
            self.call_direct(cell, site, held, &numbers, reporter, slow, after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Called);
        }
        let place = self.b.ins().stack_addr(I64, held, 0);
        let status = self.call5(helpers::h_call as *const () as usize, site, place);
        if reporter {
            self.check(status);
        } else {
            self.check_not(status);
        }
        self.jump(after);
        self.b.switch_to_block(after);
        self.native += 1;
        held
    }

    /// The direct way of [`Gen::call_of`]: goes to `slow`, with nothing run, when the call
    /// can't be made directly, and to `after` when it has been.
    #[allow(clippy::too_many_arguments)]
    fn call_direct(
        &mut self,
        cell: i64,
        site: i64,
        held: StackSlot,
        numbers: &[Option<V>],
        reporter: bool,
        slow: Label,
        after: Label,
    ) {
        // This machine runs the program the procedure belongs to, which keeps the
        // procedure's code alive, and makes its calls without the engine.
        let flags = self.read();
        let direct = self.b.ins().load(I64, flags, self.m, self.lay.m_direct);
        let mine = self.b.ins().iconst(I64, self.store.id() as i64);
        let mine = self.b.ins().icmp(IntCC::Equal, direct, mine);
        let bound = self.b.create_block();
        self.brif(mine, bound, slow);
        self.b.switch_to_block(bound);
        // Its code is made. Another thread makes it: read each time.
        let cell = self.at(cell);
        let code = self.b.ins().atomic_load(I64, MemFlagsData::trusted(), cell);
        let made = self.b.create_block();
        self.brif(code, made, slow);
        self.b.switch_to_block(made);
        // Every input is a number.
        let place = self.b.ins().stack_addr(I64, held, 0);
        let plain = MemFlagsData::trusted();
        let mut inputs = vec![self.m, self.env, self.agent, self.out];
        for (i, known) in numbers.iter().enumerate() {
            let at = (i * layout::VALUE) as i32;
            inputs.push(match known {
                Some(x) => *x,
                None => {
                    let tag = self
                        .b
                        .ins()
                        .load(I16, plain, place, at + layout::TAG as i32);
                    let number =
                        self.b
                            .ins()
                            .icmp_imm_u(IntCC::Equal, tag, i64::from(layout::NUMBER));
                    let ok = self.b.create_block();
                    self.brif(number, ok, slow);
                    self.b.switch_to_block(ok);
                    self.b
                        .ins()
                        .load(F64, plain, place, at + layout::NUM as i32)
                }
            });
        }
        // What is called may kill the turtle or pack the turtles' columns.
        if matches!(self.kind, Kind::Turtle | Kind::Link) {
            let unknown = self.b.ins().iconst(I64, -1);
            self.b.def_var(self.checked, unknown);
        }
        let mut params = vec![I64; 4];
        params.resize(4 + numbers.len(), F64);
        let sig = self.sig(&params, I32);
        let call = self.b.ins().call_indirect(sig, code, &inputs);
        let status = self.b.inst_results(call)[0];
        let ended = self.cold();
        if reporter {
            // A number, as most reporters report, is in `out`.
            let number =
                self.b
                    .ins()
                    .icmp_imm_u(IntCC::Equal, status, i64::from(helpers::REPORT_NUMBER));
            let (reported, other) = (self.b.create_block(), self.b.create_block());
            self.brif(number, reported, other);
            self.b.switch_to_block(reported);
            let x = self.b.ins().load(F64, plain, self.out, 0);
            self.write_number(held, 0, x);
            self.jump(after);
            // True or false, written with no branch on which.
            self.b.switch_to_block(other);
            let truth = self
                .b
                .ins()
                .iadd_imm_s(status, -i64::from(helpers::REPORT_FALSE));
            let is_truth = self
                .b
                .ins()
                .icmp_imm_u(IntCC::UnsignedLessThanOrEqual, truth, 1);
            let truthy = self.b.create_block();
            self.brif(is_truth, truthy, ended);
            self.b.switch_to_block(truthy);
            let tag = self.b.ins().iconst(I16, i64::from(layout::BOOLEAN));
            self.b.ins().store(plain, tag, place, layout::TAG as i32);
            let truth = self.b.ins().ireduce(I8, truth);
            self.b.ins().store(plain, truth, place, layout::BOOL as i32);
            self.jump(after);
            // Anything else it reported, or what ended it.
            self.b.switch_to_block(ended);
            let site = self.at(site);
            let args = [self.out, status, place, self.m, self.env, site];
            let f = helpers::h_reported as *const () as usize;
            let ok = self.call(f, &[I64, I32, I64, I64, I64, I64], I32, &args);
            self.check(ok);
        } else {
            // It ran to its end, or stopped.
            let next = self
                .b
                .ins()
                .icmp_imm_u(IntCC::Equal, status, i64::from(helpers::NEXT));
            let stop = self
                .b
                .ins()
                .icmp_imm_u(IntCC::Equal, status, i64::from(helpers::STOP));
            let over = self.b.ins().bor(next, stop);
            self.brif(over, after, ended);
            self.b.switch_to_block(ended);
            let args = [self.out, status];
            let f = helpers::h_called as *const () as usize;
            let failed = self.call(f, &[I64, I32], I32, &args);
            self.check_not(failed);
        }
        self.jump(after);
    }

    /// `set` or `let` of a place to a value some of which compiles ([`native_value`]).
    fn assign(&mut self, dest: Dest, value: &Node) {
        if let Some(consumer) = number_consumer(value) {
            let x = self.num(value, Mode::Exact(consumer));
            return self.store_number(dest, x);
        }
        if let Node::Const(Value::Number(x)) = value {
            let x = self.b.ins().f64const(*x);
            self.native += 1;
            return self.store_number(dest, x);
        }
        if distance_kept(self.cx, self.kind, value).is_some() {
            // Always a number, or an error.
            let x = self.num(value, Mode::Exact(Prim::Distance));
            return self.store_number(dest, x);
        }
        if let Some(consumer) = truth(value) {
            // True or false, as a value.
            let truth = match self.compared(value, consumer) {
                Some(truth) => truth,
                None => {
                    let (t, f, join) = (
                        self.b.create_block(),
                        self.b.create_block(),
                        self.b.create_block(),
                    );
                    let truth = self.b.append_block_param(join, I8);
                    self.cond(value, consumer, t, f);
                    for (block, is) in [(t, 1), (f, 0)] {
                        self.b.switch_to_block(block);
                        let is = self.b.ins().iconst(I8, is);
                        self.b.ins().jump(join, &[BlockArg::Value(is)]);
                    }
                    self.b.switch_to_block(join);
                    truth
                }
            };
            let truth = self.plain_truth(truth);
            return self.store_plain(dest, &truth);
        }
        if let Some(leaf) = plain(self.cx, self.kind, value) {
            // A number where it is kept; anything else there is copied as the value it is.
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.leaf(leaf, slow);
            self.store_number(dest, x);
            self.jump(after);
            self.b.switch_to_block(slow);
            let held = self.room(1);
            let site = self.parts.keep((leaf, Prim::With));
            let place = self.b.ins().stack_addr(I64, held, 0);
            let made = self.call5(helpers::h_leaf_val as *const () as usize, site, place);
            self.check(made);
            self.store_held(dest, held);
            self.jump(after);
            self.b.switch_to_block(after);
            self.native += 1;
            return;
        }
        if of_here(self.cx, value, false, true) {
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.of_agent(value, Mode::Exact(Prim::Of), slow, true);
            self.store_number(dest, x);
            self.jump(after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            let held = self.room(1);
            self.value_by_closure(value, held, 0);
            self.store_held(dest, held);
            self.jump(after);
            self.b.switch_to_block(after);
            self.native += 1;
            return;
        }
        if there(self.cx, self.kind, value).is_some() {
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.there_number(value, slow);
            self.store_number(dest, x);
            self.jump(after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            let held = self.room(1);
            self.value_by_closure(value, held, 0);
            self.store_held(dest, held);
            self.jump(after);
            self.b.switch_to_block(after);
            return;
        }
        if kept_in(self.cx, value) {
            let (slow, other, store, after) = (
                self.cold(),
                self.b.create_block(),
                self.b.create_block(),
                self.b.create_block(),
            );
            let held = self.room(1);
            let read = self.read_kept(value, held, 0);
            self.brif(read, other, slow);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(value, held, 0);
            self.jump(other);
            self.b.switch_to_block(other);
            let place = self.b.ins().stack_addr(I64, held, 0);
            let x = self.plain_at(place, store);
            self.store_plain(dest, &x);
            self.jump(after);
            self.b.switch_to_block(store);
            self.store_held(dest, held);
            self.jump(after);
            self.b.switch_to_block(after);
            return;
        }
        if let Some(read) = link_read(self.kind, value) {
            // The number in place; otherwise the closure, whatever value it gives.
            let (slow, after) = (self.cold(), self.b.create_block());
            let x = self.link_number(read, slow);
            self.store_number(dest, x);
            self.jump(after);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            let held = self.room(1);
            self.value_by_closure(value, held, 0);
            self.store_held(dest, held);
            self.jump(after);
            self.b.switch_to_block(after);
            self.native += 1;
            return;
        }
        if let Some(choice) = Choice::of(value) {
            return self.cases(&choice, |g, value| {
                if native_value(g.cx, g.kind, value) {
                    return g.assign(dest, value);
                }
                let held = g.room(1);
                g.value_by_closure(value, held, 0);
                g.store_held(dest, held);
            });
        }
        let Node::Call(index, args) = value else {
            unreachable!("a value some of which compiles")
        };
        let held = self.call_of(*index, args, true);
        self.store_held(dest, held);
    }

    /// The cases of `choice`, each worked out by `case` where its condition holds; the code goes
    /// on after them all.
    fn cases(&mut self, choice: &Choice<'_>, mut case: impl FnMut(&mut Self, &Node)) {
        let after = self.b.create_block();
        for (c, value) in &choice.branches {
            let (then, next) = (self.b.create_block(), self.b.create_block());
            self.cond(c, choice.prim, then, next);
            self.b.switch_to_block(then);
            case(self, value);
            self.jump(after);
            self.b.switch_to_block(next);
        }
        case(self, choice.otherwise);
        self.jump(after);
        self.b.switch_to_block(after);
    }

    /// `report` of a value some of which compiles.
    fn report(&mut self, value: &Node) {
        let number = |g: &mut Self, x: V| {
            g.b.ins().store(MemFlagsData::trusted(), x, g.out, 0);
            g.finish(helpers::REPORT_NUMBER);
        };
        if distance_kept(self.cx, self.kind, value).is_some() {
            // Always a number, or an error.
            let x = self.num(value, Mode::Exact(Prim::Distance));
            return number(self, x);
        }
        if let Some(consumer) = number_consumer(value) {
            let x = self.num(value, Mode::Exact(consumer));
            return number(self, x);
        }
        if let Node::Const(Value::Number(x)) = value {
            let x = self.b.ins().f64const(*x);
            self.native += 1;
            return number(self, x);
        }
        if let Some(consumer) = truth(value) {
            if let Some(passed) = self.compared(value, consumer) {
                // `REPORT_FALSE` or `REPORT_TRUE`, with no branch on which.
                const _: () = assert!(helpers::REPORT_TRUE == helpers::REPORT_FALSE + 1);
                let passed = self.b.ins().uextend(I32, passed);
                let status = self
                    .b
                    .ins()
                    .iadd_imm_s(passed, i64::from(helpers::REPORT_FALSE));
                self.b.ins().return_(&[status]);
                let after = self.b.create_block();
                self.b.switch_to_block(after);
                return;
            }
            let (t, f) = (self.b.create_block(), self.b.create_block());
            self.cond(value, consumer, t, f);
            self.b.switch_to_block(t);
            self.finish(helpers::REPORT_TRUE);
            self.b.switch_to_block(f);
            return self.finish(helpers::REPORT_FALSE);
        }
        if let Some(choice) = Choice::of(value) {
            return self.cases(&choice, Self::report);
        }
        if let Node::Const(Value::Boolean(b)) = value {
            return self.finish(if *b {
                helpers::REPORT_TRUE
            } else {
                helpers::REPORT_FALSE
            });
        }
        let held = self.room(1);
        if let Some(leaf) = plain(self.cx, self.kind, value) {
            let slow = self.cold();
            let x = self.leaf(leaf, slow);
            number(self, x);
            self.b.switch_to_block(slow);
            let site = self.parts.keep((leaf, Prim::With));
            let place = self.b.ins().stack_addr(I64, held, 0);
            let made = self.call5(helpers::h_leaf_val as *const () as usize, site, place);
            self.check(made);
            self.native += 1;
        } else if of_here(self.cx, value, false, true) {
            let slow = self.cold();
            let x = self.of_agent(value, Mode::Exact(Prim::Of), slow, true);
            number(self, x);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(value, held, 0);
            self.native += 1;
        } else if there(self.cx, self.kind, value).is_some() {
            let slow = self.cold();
            let x = self.there_number(value, slow);
            number(self, x);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(value, held, 0);
        } else if let Some(read) = link_read(self.kind, value) {
            let slow = self.cold();
            let x = self.link_number(read, slow);
            number(self, x);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(value, held, 0);
            self.native += 1;
        } else if kept_in(self.cx, value) {
            let (slow, after) = (self.cold(), self.b.create_block());
            let read = self.read_kept(value, held, 0);
            self.brif(read, after, slow);
            self.b.switch_to_block(slow);
            self.fell(Fell::Read);
            self.value_by_closure(value, held, 0);
            self.jump(after);
            self.b.switch_to_block(after);
        } else if !native_value(self.cx, self.kind, value) {
            // One case of a choice another case of which compiles.
            self.value_by_closure(value, held, 0);
        } else {
            let Node::Call(index, args) = value else {
                unreachable!("a value some of which compiles")
            };
            let result = self.call_of(*index, args, true);
            let flags = MemFlagsData::trusted();
            let from = self.b.ins().stack_addr(I64, result, 0);
            let to = self.b.ins().stack_addr(I64, held, 0);
            for word in 0..layout::VALUE as i32 / 8 {
                let bits = self.b.ins().load(I64, flags, from, word * 8);
                self.b.ins().store(flags, bits, to, word * 8);
            }
        }
        let place = self.b.ins().stack_addr(I64, held, 0);
        let args = [place, self.out];
        self.call(
            helpers::h_report as *const () as usize,
            &[I64, I64],
            I32,
            &args,
        );
        self.finish(helpers::ENDED);
    }

    // --- Statements -------------------------------------------------------------------------

    /// Ends the function when the host has asked the running code to halt.
    fn halt_check(&mut self) {
        let flags = self.read();
        let flag = self.b.ins().load(I64, flags, self.m, self.lay.m_halt);
        // Another thread sets it: read each time, never taken from an earlier read.
        let set = self.b.ins().atomic_load(I8, MemFlagsData::trusted(), flag);
        let on = self.b.create_block();
        let off = self.cold();
        self.brif(set, off, on);
        self.b.switch_to_block(off);
        self.fault(Fault::Halted, Mode::Exact(Prim::Stop));
        self.b.switch_to_block(on);
    }

    /// A statement as its closure, leaving the function when it doesn't go on.
    fn call_cmd(&mut self, at: *const Cmd) {
        let at = self.at(at as i64);
        let args = [self.m, self.env, at, self.out];
        let ended = self.call(helpers::h_cmd as *const () as usize, &[I64; 4], I32, &args);
        self.check_not(ended);
        self.calls += 1;
    }

    fn block(&mut self, block: &[Stmt]) {
        for st in block {
            self.stmt(st, None);
        }
    }

    /// A statement; `whole` is its closure when there is one already.
    fn stmt(&mut self, st: &Stmt, whole: Option<*const Cmd>) {
        if let StmtKind::Prim(Prim::Stop, none) = &st.kind
            && none.is_empty()
        {
            return self.finish(helpers::STOP);
        }
        if !native_stmt(self.cx, self.kind, st) {
            self.check_closure_stmt(st);
            let at = whole.unwrap_or_else(|| {
                let closure = self.parts.keep(cmd(self.cx, st));
                closure as usize as *const Cmd
            });
            return self.call_cmd(at);
        }
        if let StmtKind::Prim(prim, args) = &st.kind
            && let Some(ask) = ask_patch(self.cx, self.kind, *prim, args)
        {
            self.check_closure_stmt(st);
            let closure = self.parts.keep(cmd(self.cx, st));
            return self.ask_patch(&ask, closure as usize as *const Cmd);
        }
        // The error of an empty string names the statement, as the closure's does
        // (`eval::name_the_statement`): while the statement is emitted, its ways out go
        // through a cold block that renames what ended it, so the path that goes on is
        // the same code as without it.
        let named = match &st.kind {
            StmtKind::Let(_, value) => Some(("let", value)),
            StmtKind::Set(_, value) => Some(("set", value)),
            _ => None,
        }
        .filter(|(_, value)| crate::code::names_the_statement(value));
        let Some((name, value)) = named else {
            return self.stmt_in_place(st);
        };
        let rename = self.cold();
        let named = self.parts.keep(helpers::Named {
            name,
            value: value.clone(),
        });
        self.renames.push((rename, named));
        let exit = std::mem::replace(&mut self.exit, rename);
        self.stmt_in_place(st);
        self.exit = exit;
    }

    /// A statement [`Gen::stmt`] works out in machine code.
    fn stmt_in_place(&mut self, st: &Stmt) {
        match &st.kind {
            StmtKind::Prim(Prim::If, args) => {
                let [c, Node::Commands(b)] = &args[..] else {
                    unreachable!("a statement compiled here")
                };
                let (then, after) = (self.b.create_block(), self.b.create_block());
                self.cond(c, Prim::If, then, after);
                self.b.switch_to_block(then);
                self.block(b);
                self.jump(after);
                self.b.switch_to_block(after);
            }
            StmtKind::Prim(Prim::IfElse, args) => {
                let (found, otherwise) = branches(args).expect("a statement compiled here");
                let after = self.b.create_block();
                for (c, b) in found {
                    let (then, next) = (self.b.create_block(), self.b.create_block());
                    self.cond(c, Prim::IfElse, then, next);
                    self.b.switch_to_block(then);
                    self.block(b);
                    self.jump(after);
                    self.b.switch_to_block(next);
                }
                if let Some(b) = otherwise {
                    self.block(b);
                }
                self.jump(after);
                self.b.switch_to_block(after);
            }
            StmtKind::Prim(Prim::Repeat, args) => {
                let [count, Node::Commands(b)] = &args[..] else {
                    unreachable!("a statement compiled here")
                };
                // The count's integer part, as NetLogo takes it, counted down as the
                // closures count it.
                let count = self.num(count, Mode::Exact(Prim::Repeat));
                let count = self.b.ins().trunc(count);
                let (turn, body, after) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                let left = self.b.append_block_param(turn, F64);
                self.b.ins().jump(turn, &[BlockArg::Value(count)]);
                self.b.switch_to_block(turn);
                let zero = self.b.ins().f64const(0.0);
                let more = self.b.ins().fcmp(FloatCC::GreaterThan, left, zero);
                self.brif(more, body, after);
                self.b.switch_to_block(body);
                self.halt_check();
                self.block(b);
                let one = self.b.ins().f64const(1.0);
                let less = self.b.ins().fsub(left, one);
                self.b.ins().jump(turn, &[BlockArg::Value(less)]);
                self.b.switch_to_block(after);
            }
            StmtKind::Prim(Prim::While, args) => {
                let [Node::Reporter(c), Node::Commands(b)] = &args[..] else {
                    unreachable!("a statement compiled here")
                };
                let (turn, body, after) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                self.jump(turn);
                self.b.switch_to_block(turn);
                self.cond(c, Prim::While, body, after);
                self.b.switch_to_block(body);
                self.halt_check();
                self.block(b);
                self.jump(turn);
                self.b.switch_to_block(after);
            }
            StmtKind::Prim(Prim::Report, args) => self.report(&args[0]),
            StmtKind::Prim(prim, args) => {
                let (f, numbers) = step(self.kind, *prim, args).expect("a statement compiled here");
                let x = self.num(&numbers[0], Mode::Exact(*prim));
                let y = match numbers.get(1) {
                    Some(n) => self.num(n, Mode::Exact(*prim)),
                    None => x,
                };
                self.native += 1;
                let args = [self.m, self.env, x, y, self.out];
                let failed = self.call(f, &[I64, I64, F64, F64, I64], I32, &args);
                self.check_not(failed);
            }
            StmtKind::Set(Place::Var(var), value) => self.assign(Dest::Var(*var), value),
            StmtKind::Set(Place::Global(i), value) => self.assign(Dest::Global(*i), value),
            StmtKind::Let(Pattern::One(slot), value) | StmtKind::Set(Place::Local(slot), value) => {
                self.assign(Dest::Slot(usize::from(slot.index)), value);
            }
            StmtKind::Call(index, args) => {
                self.call_of(*index, args, false);
            }
            _ => unreachable!("a statement compiled here"),
        }
    }
}

/// The signature of a function that takes `numbers` numbers after the four every function
/// takes.
fn signature(conv: CallConv, numbers: usize) -> Signature {
    let mut sig = Signature::new(conv);
    sig.params.extend([AbiParam::new(I64); 4]);
    sig.params
        .extend(std::iter::repeat_n(AbiParam::new(F64), numbers));
    sig.returns.push(AbiParam::new(I32));
    sig
}

/// A function generated by `fill`, which leaves the result of running to the end. It takes
/// `numbers` numbers after the four every function takes ([`Gen::given`]).
fn build(
    cx: &Ctx,
    kind: Kind,
    store: &Store,
    failed: u32,
    numbers: usize,
    fill: impl FnOnce(&mut Gen<'_, '_>),
) -> Option<Built> {
    let (lay, target) = (layout::lay()?, target()?);
    let sig = signature(target.conv, numbers);
    let mut func = ir::Function::with_name_signature(UserFuncName::default(), sig);
    let mut builder = FunctionBuilderContext::new();
    let (parts, native, calls) = {
        let mut b = FunctionBuilder::new(&mut func, &mut builder);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let inputs = b.block_params(entry).to_vec();
        let mut region = |user_id, description: &'static str| {
            b.func.dfg.alias_regions.insert(AliasRegionData {
                user_id,
                description: description.into(),
            })
        };
        let (engine, numbers, values) = (
            region(0, "engine"),
            region(1, "numbers"),
            region(2, "values"),
        );
        let number =
            b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));
        let exit = b.create_block();
        b.set_cold_block(exit);
        let checked = b.declare_var(I64);
        let unknown = b.ins().iconst(I64, -1);
        b.def_var(checked, unknown);
        let mut g = Gen {
            cx,
            kind,
            store,
            given: inputs[4..].to_vec(),
            lazy_frame: None,
            b,
            lay,
            conv: target.conv,
            parts: Parts::default(),
            m: inputs[0],
            env: inputs[1],
            agent: inputs[2],
            out: inputs[3],
            number,
            exit,
            engine,
            numbers,
            values,
            sigs: Vec::new(),
            pending: Vec::new(),
            registers: Vec::new(),
            checked,
            native: 0,
            calls: 0,
            renames: Vec::new(),
        };
        fill(&mut g);
        for (block, named) in std::mem::take(&mut g.renames) {
            g.b.switch_to_block(block);
            let named = g.at(named);
            let args = [named, g.out];
            g.call(
                helpers::h_name_statement as *const () as usize,
                &[I64, I64],
                I32,
                &args,
            );
            g.jump(g.exit);
        }
        g.b.switch_to_block(g.exit);
        let code = g.b.ins().iconst(I32, i64::from(failed));
        g.b.ins().return_(&[code]);
        g.b.seal_all_blocks();
        g.b.finalize(target.config);
        (g.parts, g.native, g.calls)
    };
    Some(Built {
        func,
        parts,
        native,
        calls,
        inputs: None,
        frameless: false,
    })
}

/// A body: its statements in turn, each as machine code or as its closure. For a whole
/// procedure's (`whole`), the locals that only hold numbers are kept in registers.
///
/// Its inputs among them come one of two ways. When every input is kept in a register (or
/// never read), the inputs are the function's own, numbers after the four every function
/// takes ([`Built::inputs`]): machine code can then call the procedure directly, and Rust
/// calls it through [`slot_entry`]. Otherwise the function reads the inputs it keeps in
/// registers from the slots, and a call whose inputs among them aren't all numbers is
/// declined before anything runs, for the closures.
///
/// When, besides, every local the procedure has is kept in a register, nothing reads its
/// frame but a comparison's closure, and the function runs without one
/// ([`Built::frameless`], [`Gen::lazy_frame`]).
pub(super) fn body(
    cx: &Ctx,
    kind: Kind,
    store: &Store,
    block: &[Stmt],
    closures: &[Cmd],
    whole: Option<Whole>,
) -> Option<Built> {
    let given = whole.and_then(|whole| inputs_in_registers(cx, kind, block, whole.inputs));
    let numbers = given.as_ref().map_or(0, Vec::len);
    // Anonymous procedures that run in the procedure's slots need its frame there.
    let frameless = given.is_some()
        && kept_in_registers(cx, kind, block).iter().all(|kept| *kept)
        && !super::super::inline::has_inline(block);
    let mut built = build(cx, kind, store, helpers::ENDED, numbers, |g| {
        if let Some(whole) = whole {
            if frameless {
                g.lazy_frame = Some(whole.frame);
            }
            let kept = kept_in_registers(cx, kind, block);
            let decline = g.cold();
            for (i, kept) in kept.into_iter().enumerate() {
                if !kept {
                    g.registers.push(None);
                    continue;
                }
                let var = g.b.declare_var(F64);
                let x = if i >= whole.inputs {
                    g.b.ins().f64const(0.0)
                } else if given.is_some() {
                    g.given[i]
                } else {
                    let at = g.slot_at(i);
                    g.number_at(at, decline)
                };
                g.b.def_var(var, x);
                g.registers.push(Some(var));
            }
            let begin = g.b.create_block();
            g.jump(begin);
            g.b.switch_to_block(decline);
            g.finish(helpers::DECLINED);
            g.b.switch_to_block(begin);
        }
        // No halt check here: `ask`'s loop looks for a halt before each member's turn, the
        // closures before each statement, and a loop in this code at each of its turns.
        for (st, closure) in block.iter().zip(closures.iter()) {
            g.stmt(st, Some(std::ptr::from_ref(closure)));
        }
        g.finish(helpers::NEXT);
    })?;
    built.inputs = given;
    built.frameless = frameless;
    Some(built)
}

/// A `with` condition: 1 when it is true, 0 when it is false.
pub(super) fn condition(cx: &Ctx, kind: Kind, store: &Store, node: &Node) -> Option<Built> {
    build(cx, kind, store, 2, 0, |g| {
        let (t, f) = (g.b.create_block(), g.b.create_block());
        g.cond(node, Prim::With, t, f);
        g.b.switch_to_block(t);
        g.finish(1);
        g.b.switch_to_block(f);
        g.finish(0);
    })
}

/// The reporter of an `of`, as a body that is one `report` of it: it returns
/// `REPORT_NUMBER` with the number in `out`, `REPORT_TRUE` or `REPORT_FALSE`, or `ENDED`
/// with any other value, or its error, in `out`.
pub(super) fn reporter(cx: &Ctx, kind: Kind, store: &Store, node: &Node) -> Option<Built> {
    build(cx, kind, store, helpers::ENDED, 0, |g| g.report(node))
}

/// A small function around a procedure's own (`core`), made by `fill`, which is given the
/// builder, the function's inputs and the signature to call `core` with, and leaves the
/// function's result.
fn entry(
    numbers: usize,
    takes: usize,
    fill: impl FnOnce(&mut FunctionBuilder<'_>, &'static Lay, &[V], SigRef) -> V,
) -> Option<ir::Function> {
    let (lay, target) = (layout::lay()?, target()?);
    let sig = signature(target.conv, takes);
    let mut func = ir::Function::with_name_signature(UserFuncName::default(), sig);
    let mut builder = FunctionBuilderContext::new();
    {
        let mut b = FunctionBuilder::new(&mut func, &mut builder);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let inputs = b.block_params(entry).to_vec();
        let core = b.import_signature(signature(target.conv, numbers));
        let status = fill(&mut b, lay, &inputs, core);
        b.ins().return_(&[status]);
        b.seal_all_blocks();
        b.finalize(target.config);
    }
    Some(func)
}

/// The way into a procedure's function for Rust, which puts a call's inputs in the slots:
/// it reads the inputs the function keeps in registers (`inputs`) from there and gives them
/// to the function at `core`. A call whose inputs among them aren't all numbers is declined
/// before anything runs, for the closures.
pub(super) fn slot_entry(core: usize, inputs: &[bool]) -> Option<ir::Function> {
    entry(inputs.len(), 0, |b, lay, given, sig| {
        let flags = MemFlagsData::trusted();
        let decline = b.create_block();
        b.set_cold_block(decline);
        let slots = b.ins().load(I64, flags, given[0], lay.m_slots);
        let base = b.ins().load(I64, flags, given[0], lay.m_base);
        let offset = b.ins().imul_imm_s(base, VALUE);
        let frame = b.ins().iadd(slots, offset);
        let mut args = given.to_vec();
        for (i, kept) in inputs.iter().enumerate() {
            let at = (i * layout::VALUE) as i32;
            if !*kept {
                // Never read: any number will do.
                args.push(b.ins().f64const(0.0));
                continue;
            }
            let tag = b.ins().load(I16, flags, frame, at + layout::TAG as i32);
            let number = b
                .ins()
                .icmp_imm_u(IntCC::Equal, tag, i64::from(layout::NUMBER));
            let ok = b.create_block();
            b.ins().brif(number, ok, &[], decline, &[]);
            b.switch_to_block(ok);
            args.push(b.ins().load(F64, flags, frame, at + layout::NUM as i32));
        }
        let run = b.create_block();
        b.ins().jump(run, &[]);
        b.switch_to_block(decline);
        let declined = b.ins().iconst(I32, i64::from(helpers::DECLINED));
        b.ins().return_(&[declined]);
        b.switch_to_block(run);
        let core = b.ins().iconst(I64, core as i64);
        let call = b.ins().call_indirect(sig, core, &args);
        b.inst_results(call)[0]
    })
}

/// How a procedure's function gets its inputs and its frame when machine code calls the
/// procedure directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    /// The inputs are the function's own, and it runs without a frame.
    Frameless,
    /// The inputs are the function's own, and it has a frame.
    Framed,
    /// The function reads its inputs from its frame, where the entry writes them.
    InSlots,
}

/// The way into a procedure's function for machine code that calls it directly, with its
/// `inputs` inputs as numbers: what `Machine::call_in_slots` does around a call's body. It
/// makes the procedure's frame, all zeros, and drops it afterwards, unless the function
/// runs without one; it writes the inputs into the frame for a function that reads them
/// there (each over a zero, so only the number is written); and it counts a reporter as
/// code that can't take turns while it runs.
pub(super) fn direct_entry(
    core: usize,
    inputs: usize,
    whole: Whole,
    how: Entry,
) -> Option<ir::Function> {
    let numbers = if how == Entry::InSlots { 0 } else { inputs };
    entry(numbers, inputs, |b, lay, given, sig| {
        let m = given[0];
        let flags = MemFlagsData::trusted();
        let helper = |b: &mut FunctionBuilder<'_>, f: usize, returns: ir::Type, args: &[V]| {
            let mut sig = Signature::new(b.func.signature.call_conv);
            sig.params.extend([AbiParam::new(I64); 2]);
            sig.returns.push(AbiParam::new(returns));
            let sig = b.import_signature(sig);
            let f = b.ins().iconst(I64, f as i64);
            let call = b.ins().call_indirect(sig, f, args);
            b.inst_results(call)[0]
        };
        let outer = (how != Entry::Frameless && whole.frame > 0).then(|| {
            let size = b.ins().iconst(I64, whole.frame as i64);
            helper(b, helpers::h_frame as *const () as usize, I64, &[m, size])
        });
        if how == Entry::InSlots {
            // The frame is the innermost now: the inputs are its first slots.
            let slots = b.ins().load(I64, flags, m, lay.m_slots);
            let base = b.ins().load(I64, flags, m, lay.m_base);
            let offset = b.ins().imul_imm_s(base, VALUE);
            let frame = b.ins().iadd(slots, offset);
            for (i, x) in given[4..].iter().enumerate() {
                let at = (i * layout::VALUE + layout::NUM) as i32;
                b.ins().store(flags, *x, frame, at);
            }
        }
        let count = |b: &mut FunctionBuilder<'_>, by: i64| {
            if whole.reporter {
                let exclusive = b.ins().load(I32, flags, m, lay.m_exclusive);
                let exclusive = b.ins().iadd_imm_s(exclusive, by);
                b.ins().store(flags, exclusive, m, lay.m_exclusive);
            }
        };
        count(b, 1);
        let core = b.ins().iconst(I64, core as i64);
        let call = b.ins().call_indirect(sig, core, &given[..4 + numbers]);
        let status = b.inst_results(call)[0];
        count(b, -1);
        if let Some(outer) = outer {
            helper(
                b,
                helpers::h_unframe as *const () as usize,
                I32,
                &[m, outer],
            );
        }
        status
    })
}
