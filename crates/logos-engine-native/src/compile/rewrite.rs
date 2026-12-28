//! The combinations of primitives NetLogo's compiler replaces with one primitive that does the
//! same work another way.

use super::*;

/// NetLogo's compiler replaces some combinations of primitives with one primitive that does the
/// same work another way, and some of those run a `with` condition for fewer agents, draw other
/// random numbers or build an agentset in another order. The engine makes the same replacements
/// so that it runs as NetLogo does (NetLogo 7.0.4's compiler makes them):
/// - `one-of (s with [p])`: the first agent of `s` in a shuffled order for which `p` holds,
///   rather than one draw among those for which it holds (Heatbugs' `one-of neighbors with
///   [not any? turtles-here]` matches its recording only this way);
/// - `any? (s with [p])`, and `count (s with [p])` compared with 0 by `!=`, `>` (the count on
///   the left), `<` (the count on the right) or `=` (then negated): `s` in order until `p`
///   holds;
/// - `other (s with [p])` and `(other s) with [p]`: `p` isn't run for the agent itself; `any?`
///   of that also stops at the first agent for which `p` holds;
/// - `patches with [pxcor = v]` or `[pycor = v]`, where `v` is a number, a global or an input
///   of the procedure: the column from bottom to top, or the row from left to right;
/// - `sum [v] of neighbors` or `neighbors4`, for a patch variable `v`: the neighbors' values
///   added in the neighbors' order, with no shuffle;
/// - `<breeds>-on s`, where `s` is written as one of the sets in [`visits_each`]: a patch where
///   several of the turtles of `s` are gives its turtles once for each of them.
///
/// Parts are lowered first, so the replacements apply from the inside out, as NetLogo's do.
/// NetLogo also drops the empty command block of `create-turtles` and the like, which the
/// engine does when it runs them (`prims/turtles.rs`).
pub(super) fn rewrite(node: Node, inputs: usize) -> Node {
    replacement(&node, inputs).unwrap_or(node)
}

pub(super) fn replacement(node: &Node, inputs: usize) -> Option<Node> {
    let Node::Prim(prim, args) = node else {
        return None;
    };
    if let Some(whole) = count_against_literal(*prim, args) {
        return Some(whole);
    }
    let any_with = |inner: &[Node]| Node::Prim(Prim::AnyWith, inner.into());
    match (*prim, &args[..]) {
        (Prim::TurtlesOn(breed), [set]) if breed != BreedId::TURTLES && visits_each(set) => {
            Some(Node::Prim(Prim::TurtlesOnEach(breed), args.clone()))
        }
        (Prim::OneOf, [Node::Prim(Prim::With, inner)]) => {
            Some(Node::Prim(Prim::OneOfWith, inner.clone()))
        }
        (Prim::Any, [Node::Prim(Prim::With, inner)]) => Some(any_with(inner)),
        (Prim::Any, [Node::Prim(Prim::OtherWith, inner)]) => {
            Some(Node::Prim(Prim::AnyOtherWith, inner.clone()))
        }
        (Prim::Other, [Node::Prim(Prim::With, inner)]) => {
            Some(Node::Prim(Prim::OtherWith, inner.clone()))
        }
        (Prim::With, [Node::Prim(Prim::Other, set), condition]) => {
            let mut inner = set.to_vec();
            inner.push(condition.clone());
            Some(Node::Prim(Prim::OtherWith, inner.into()))
        }
        (Prim::With, [Node::Prim(Prim::Patches, _), Node::Reporter(condition)]) => {
            let (line, value) = patch_line(condition, inputs)?;
            Some(Node::Prim(line, Box::new([value])))
        }
        (Prim::Ne | Prim::Eq, [a, b]) => {
            let inner = match (count_with(a), count_with(b)) {
                (Some(inner), _) if is_zero(b) => inner,
                (_, Some(inner)) if is_zero(a) => inner,
                _ => return None,
            };
            Some(if *prim == Prim::Ne {
                any_with(inner)
            } else {
                Node::Prim(Prim::Not, Box::new([any_with(inner)]))
            })
        }
        (Prim::Gt, [count, zero]) | (Prim::Lt, [zero, count]) if is_zero(zero) => {
            count_with(count).map(any_with)
        }
        (Prim::Sum, [Node::Prim(Prim::Of, of)]) => match &of[..] {
            [Node::Reporter(what), Node::Prim(around, none)] if none.is_empty() => {
                let Node::Var(AgentVar::Patch(var)) = **what else {
                    return None;
                };
                match around {
                    Prim::Neighbors => Some(Node::Prim(Prim::NeighborSum(var), Box::new([]))),
                    Prim::Neighbors4 => Some(Node::Prim(Prim::NeighborSum4(var), Box::new([]))),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// Whether `<breeds>-on` a set of turtles written this way has a patch's turtles once for each
/// of the set's turtles on it, rather than once.
///
/// Only the way the set is written decides, not its members or where the reporter is: the same
/// set from a variable, a procedure, a list, `turtle-set`, `n-of`, `with-max`, `at-points`,
/// `turtles-on` or any other reporter gives them once, and `turtles-on` always does (NetLogo
/// 7.0.4, measured as a black box, not from source). A set of patches has each patch once, so
/// it is the same either way.
fn visits_each(set: &Node) -> bool {
    match set {
        Node::Prim(Prim::TurtlesOn(breed), _) => *breed != BreedId::TURTLES,
        Node::Prim(
            Prim::Turtles
            | Prim::BreedSet(_)
            | Prim::With
            | Prim::Other
            | Prim::OtherWith
            | Prim::TurtlesHere(_)
            | Prim::TurtlesOnEach(_)
            | Prim::InRadius
            | Prim::InCone
            | Prim::WhoAreNot
            | Prim::LinkNeighbors(..)
            | Prim::BothEnds,
            _,
        ) => true,
        _ => false,
    }
}

/// `count s` compared by `=`, `!=`, `<` or `>` (either way round) with a number written in the
/// code that has a fractional part: NetLogo 7.0.4 compares the count with the number's whole
/// part, toward zero (`count turtles < 0.5` and `count turtles > -0.5` are false and
/// `count turtles = 0.5` is true with no turtles; `count turtles = 2.0000001` is true with two).
/// `<=` and `>=`, a number that is worked out (`0.5 + 0`, `(- 0.5)`, a variable), and
/// `count (s with [p])` or `count other s` compare the number as it is. Measured as a black box,
/// not from source.
pub(super) fn count_against_literal(prim: Prim, args: &[Node]) -> Option<Node> {
    if !matches!(prim, Prim::Eq | Prim::Ne | Prim::Lt | Prim::Gt) {
        return None;
    }
    let [a, b] = args else {
        return None;
    };
    let plain_count = |n: &Node| match n {
        Node::Prim(Prim::Count, inner) => !matches!(
            inner.first(),
            Some(Node::Prim(Prim::With | Prim::Other | Prim::OtherWith, _))
        ),
        _ => false,
    };
    let fraction = |n: &Node| match n {
        Node::Const(Value::Number(x)) if x.fract() != 0.0 => Some(x.trunc()),
        _ => None,
    };
    let whole = |x: f64| Node::Const(Value::Number(x));
    match (fraction(a), fraction(b)) {
        (None, Some(x)) if plain_count(a) => {
            Some(Node::Prim(prim, Box::new([a.clone(), whole(x)])))
        }
        (Some(x), None) if plain_count(b) => {
            Some(Node::Prim(prim, Box::new([whole(x), b.clone()])))
        }
        _ => None,
    }
}

/// The agentset and condition of `count (s with [p])`.
pub(super) fn count_with(node: &Node) -> Option<&[Node]> {
    match node {
        Node::Prim(Prim::Count, args) => match &args[..] {
            [Node::Prim(Prim::With, inner)] => Some(inner),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn is_zero(node: &Node) -> bool {
    matches!(node, Node::Const(Value::Number(n)) if *n == 0.0)
}

/// For a condition `pxcor = v` or `pycor = v` (either way round), the primitive that finds
/// that column or row, and `v`, when `v` is a number, a global or an input of the procedure.
/// When the first side is `pxcor` or `pycor`, the other side is the only one tried.
pub(super) fn patch_line(condition: &Node, inputs: usize) -> Option<(Prim, Node)> {
    let Node::Prim(Prim::Eq, args) = condition else {
        return None;
    };
    let [a, b] = &args[..] else {
        return None;
    };
    let line = |n: &Node| match n {
        Node::Var(AgentVar::Patch(PatchVar::Pxcor)) => Some(Prim::PatchColumn),
        Node::Var(AgentVar::Patch(PatchVar::Pycor)) => Some(Prim::PatchRow),
        _ => None,
    };
    let fixed = |n: &Node| match n {
        Node::Const(Value::Number(_)) | Node::Global(_) => true,
        Node::Local(slot) => slot.level == 0 && usize::from(slot.index) < inputs,
        _ => false,
    };
    match (line(a), line(b)) {
        (Some(p), _) => fixed(b).then(|| (p, b.clone())),
        (None, Some(p)) => fixed(a).then(|| (p, a.clone())),
        (None, None) => None,
    }
}
