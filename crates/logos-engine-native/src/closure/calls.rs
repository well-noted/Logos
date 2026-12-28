//! Calls of one-line reporter procedures written out where they are called.
//!
//! Many models name a test or a formula: `to-report infected? report sickness > 0 end`, then
//! `count turtles with [ infected? ]`. Calling such a procedure for each agent costs several
//! times what its expression does, and hides the expression from the code that would read it
//! from a column or make machine code of it. So a procedure's body is compiled from a copy in
//! which each such call is the expression itself.
//!
//! **Which.** A reporter procedure whose whole body is `report` of an expression made only of
//! constants, globals, agent variables, its own inputs, reporter blocks and the primitives in
//! [`plain`], or of calls that can be written out themselves; or an `if` or `ifelse` between
//! such bodies that reports in every case, or that ends the procedure
//! ([`Prim::NothingReported`]). A call's inputs must be constants, globals or
//! locals: reading one again gives the same value, has no effect and can't fail. An agent
//! variable may be an input too when it is what the expression reads first, and reads once: it
//! is read, or refused, at the same moment.
//!
//! **Why it is the same.** The expression is evaluated once, where the call was, by the same
//! agent with the same `myself`; it draws the same random numbers in the same order. Nothing in
//! it can end a procedure, kill an agent, take a turn in `ask-concurrent`, make an anonymous
//! procedure or see which procedure it is in, which is all a call adds. Its errors are its
//! primitives' own, worded without the procedure's name. An expression that is one agent
//! variable alone stays a call: `of` words an error by whether its reporter is a variable
//! (`eval::of_expected`), and some primitives take a variable by name.
//!
//! **With steps.** A reporter that defines locals with `let` before it reports, or a call whose
//! inputs can't be put in place as above, is written out as statements: the inputs that need it
//! and the reporter's `let`s become `let`s of the caller, in slots after its own, right before
//! the statement with the call, and the call becomes the reported expression. Only the call a
//! statement works out before anything else is written this way, so everything happens in the
//! order it did. One that reports at more than one place, with `let`s between them, gives what it
//! reports to the place the caller sets, or to one more slot: `report x` becomes `set place x`,
//! and what follows an `if` that reports becomes its other case. The slots keep their values until the procedure ends, so a `let` that could
//! hold a list, which would then be copied when it changes, keeps the call.
//!
//! Only code whose locals are in the machine's slots is written this way, the anonymous procedures
//! that `foreach`, `map` and the like call in place among it: parallel mode and the
//! tree run the code as it was. A model that uses the `profiler` extension, which counts calls,
//! keeps them all.
//!
//! `LOGOS_INLINE_CALLS=0` turns this off, for comparing the two ways.

use std::sync::{Arc, OnceLock};

use super::inline;
use crate::code::{
    Block, Lambda, LambdaBody, Node, Pattern, Place, Procedure, Program, Slot, Stmt, StmtKind,
};
use crate::prims::Prim;

/// Whether calls of one-line reporters are written out: unless `LOGOS_INLINE_CALLS` is `0`.
fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LOGOS_INLINE_CALLS").is_none_or(|v| v != "0"))
}

/// The most parts an expression may have, with the calls in it written out: a longer one gains
/// little, and copies of copies could grow without end.
const LONGEST: usize = 40;

/// The primitives an expression written out may use: they read the world or work something out,
/// and word their errors the same wherever they are. `first` and its kin are not here, as
/// theirs depend on the statement they are in.
fn plain(p: Prim, inputs: usize) -> bool {
    super::pure_prim(p)
        || super::unary_number(p)
        || super::math_one(p)
        || super::math_two(p)
        || super::world_number(p, inputs)
        || super::light_number(p, inputs)
        || matches!(
            p,
            Prim::Ticks
                | Prim::NothingReported
                | Prim::Xor
                | Prim::ShadeOf
                | Prim::PatchHere
                | Prim::Neighbors
                | Prim::Neighbors4
                | Prim::Turtles
                | Prim::Patches
                | Prim::Links
                | Prim::BreedSet(_)
                | Prim::TurtlesHere(_)
                | Prim::TurtlesOn(_)
                | Prim::TurtlesOnEach(_)
                | Prim::TurtlesAt(_)
                | Prim::PatchAt
                | Prim::List
                | Prim::Item
                | Prim::Length
                | Prim::IfElseValue
                | Prim::IfElse
                | Prim::If
                | Prim::Other
                | Prim::With
                | Prim::OtherWith
                | Prim::AnyWith
                | Prim::AnyOtherWith
                | Prim::Any
                | Prim::Count
                | Prim::OneOf
                | Prim::MinOneOf
                | Prim::MaxOneOf
        )
}

/// The expression a procedure reports, when it is all the procedure does.
fn reported(p: &Procedure) -> Option<Node> {
    if p.reporter && !p.body.is_empty() {
        value_of(&p.body, true)
    } else {
        None
    }
}

/// What a block reports, when all it does is choose what to report. An `if` or `ifelse` becomes
/// an expression of the same primitive, whose name its conditions' errors give, with a reporter
/// block for each case and one for when no condition holds: what the statements after it report.
/// `last` says that the procedure ends where the block does; the code after any other block
/// would run once it ends.
fn value_of(block: &[Stmt], last: bool) -> Option<Node> {
    let Some((first, rest)) = block.split_first() else {
        return last.then(|| Node::Prim(Prim::NothingReported, Box::new([])));
    };
    let StmtKind::Prim(prim, args) = &first.kind else {
        return None;
    };
    match prim {
        Prim::Report => match &args[..] {
            [value] => Some(value.clone()),
            _ => None,
        },
        Prim::If | Prim::IfElse if !args.is_empty() => {
            let mut parts = Vec::with_capacity(args.len() + 1);
            for (i, arg) in args.iter().enumerate() {
                parts.push(match arg {
                    // Every second one, and the last of an odd number, is a block.
                    Node::Commands(b) if i % 2 == 1 || i + 1 == args.len() => {
                        Node::Reporter(Box::new(value_of(b, false)?))
                    }
                    c if i % 2 == 0 && i + 1 < args.len() => c.clone(),
                    _ => return None,
                });
            }
            if args.len() % 2 == 0 {
                parts.push(Node::Reporter(Box::new(value_of(rest, last)?)));
            }
            Some(Node::Prim(*prim, parts.into()))
        }
        _ => None,
    }
}

/// How many parts an expression has.
fn size(n: &Node) -> usize {
    1 + match n {
        Node::Prim(_, args) | Node::Call(_, args) => args.iter().map(size).sum(),
        Node::Reporter(r) => size(r),
        _ => 0,
    }
}

/// A reporter written out as statements, its slots numbered as in its own frame.
struct Steps {
    params: usize,
    /// How many slots its inputs and locals take.
    frame: usize,
    /// Its `let`s, or all it does when it reports at more than one place.
    body: Vec<Step>,
    /// What it reports after `body`; `None` when `body` reports.
    value: Option<Node>,
}

/// A statement of a reporter that is written out.
enum Step {
    /// `let` or `set` of a local of its own.
    Set(u16, Node),
    /// Each condition with the steps where it holds, and those where none does; the primitive's
    /// name is in the conditions' errors.
    Cases(Prim, Vec<(Node, Vec<Step>)>, Vec<Step>),
    Report(Node),
}

impl Step {
    /// The expressions of a step and of those in it.
    fn each(&self, f: &mut impl FnMut(&Node)) {
        match self {
            Step::Set(_, v) | Step::Report(v) => f(v),
            Step::Cases(_, cases, otherwise) => {
                for (c, steps) in cases {
                    f(c);
                    steps.iter().for_each(|s| s.each(f));
                }
                otherwise.iter().for_each(|s| s.each(f));
            }
        }
    }

    /// Whether a block of steps reports, or fails to, whatever its conditions give.
    fn ends(steps: &[Step]) -> bool {
        match steps.last() {
            Some(Step::Report(_)) => true,
            Some(Step::Cases(_, cases, otherwise)) => {
                Step::ends(otherwise) && cases.iter().all(|(_, steps)| Step::ends(steps))
            }
            _ => false,
        }
    }

    fn reports(&self) -> bool {
        match self {
            Step::Set(..) => false,
            Step::Report(_) => true,
            Step::Cases(_, cases, otherwise) => cases
                .iter()
                .map(|(_, steps)| steps)
                .chain([otherwise])
                .any(|steps| steps.iter().any(Step::reports)),
        }
    }
}

impl Steps {
    fn each(&self, f: &mut impl FnMut(&Node)) {
        self.body.iter().for_each(|s| s.each(f));
        self.value.iter().for_each(f);
    }

    fn size(&self) -> usize {
        let mut parts = 0;
        self.each(&mut |n| parts += size(n));
        parts
    }

    /// Whether the error of a condition that isn't true or false would name the primitive it
    /// names in the reporter: an `if` written as an `ifelse` must have one that always is.
    fn names_kept(&self) -> bool {
        fn kept(steps: &[Step], truth: &impl Fn(&Node) -> bool) -> bool {
            steps.iter().all(|step| match step {
                Step::Cases(prim, cases, otherwise) => {
                    let same = *prim == Prim::IfElse || otherwise.is_empty();
                    cases
                        .iter()
                        .all(|(c, steps)| (same || truth(c)) && kept(steps, truth))
                        && kept(otherwise, truth)
                }
                _ => true,
            })
        }
        /// Whether a slot is only ever set to true or false.
        fn set_to_truth(steps: &[Step], slot: u16) -> bool {
            steps.iter().all(|step| match step {
                Step::Set(s, v) => *s != slot || is_truth(v),
                Step::Report(_) => true,
                Step::Cases(_, cases, otherwise) => {
                    cases.iter().all(|(_, steps)| set_to_truth(steps, slot))
                        && set_to_truth(otherwise, slot)
                }
            })
        }
        kept(&self.body, &|c| match c {
            Node::Local(slot) => {
                usize::from(slot.index) >= self.params && set_to_truth(&self.body, slot.index)
            }
            c => is_truth(c),
        })
    }

    /// Whether input `i` is only ever used where it must be a number.
    fn wants_number(&self, i: usize) -> bool {
        let mut wanted = true;
        self.each(&mut |n| wanted &= number_wanted(n, i));
        wanted
    }
}

/// Writes the steps of a reporter into a caller: `inputs` are the nodes that stand for its
/// inputs and its locals, and what it reports is given to `to`.
struct Writer<'w> {
    inputs: &'w [Node],
    to: Option<&'w Place>,
    span: &'w std::ops::Range<usize>,
}

impl Writer<'_> {
    fn steps(&self, steps: &[Step]) -> Option<Vec<Stmt>> {
        let written = steps.iter().map(|step| {
            let kind = match step {
                Step::Set(slot, v) => {
                    let Node::Local(slot) = self.inputs[usize::from(*slot)] else {
                        return None;
                    };
                    StmtKind::Let(Pattern::One(slot), with_inputs(v, self.inputs))
                }
                Step::Report(v) => StmtKind::Set(self.to?.clone(), with_inputs(v, self.inputs)),
                Step::Cases(prim, cases, otherwise) => {
                    let mut args = Vec::with_capacity(2 * cases.len() + 1);
                    for (c, steps) in cases {
                        args.push(with_inputs(c, self.inputs));
                        args.push(Node::Commands(self.steps(steps)?.into_iter().collect()));
                    }
                    if otherwise.is_empty() {
                        StmtKind::Prim(*prim, args.into())
                    } else {
                        let steps = self.steps(otherwise)?;
                        args.push(Node::Commands(steps.into_iter().collect()));
                        StmtKind::Prim(Prim::IfElse, args.into())
                    }
                }
            };
            Some(Stmt {
                kind,
                span: self.span.clone(),
            })
        });
        written.collect()
    }
}

/// Whether a primitive takes numbers alone, and gives one.
fn arithmetic(p: Prim) -> bool {
    super::math_one(p)
        || super::math_two(p)
        || super::unary_number(p)
        || matches!(p, Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide)
}

/// Whether an expression names input `i` only as an input of arithmetic.
fn number_wanted(n: &Node, i: usize) -> bool {
    match n {
        Node::Local(slot) => usize::from(slot.index) != i,
        Node::Prim(p, args) => {
            let numbers = arithmetic(*p);
            args.iter()
                .all(|a| (numbers && matches!(a, Node::Local(_))) || number_wanted(a, i))
        }
        Node::Reporter(r) => number_wanted(r, i),
        Node::Call(_, args) => args.iter().all(|a| number_wanted(a, i)),
        _ => true,
    }
}

/// Whether an expression gives true or false, or an error.
pub(super) fn is_truth(n: &Node) -> bool {
    matches!(
        n,
        Node::Prim(
            Prim::And
                | Prim::Or
                | Prim::Not
                | Prim::Xor
                | Prim::Eq
                | Prim::Ne
                | Prim::Lt
                | Prim::Gt
                | Prim::Le
                | Prim::Ge
                | Prim::Any
                | Prim::AnyWith
                | Prim::AnyOtherWith,
            _
        )
    )
}

/// Whether what an expression gives is certainly not a list that a variable holds as well.
fn no_shared_list(n: &Node) -> bool {
    super::number_consumer(n).is_some()
        || is_truth(n)
        || matches!(
            n,
            Node::Prim(
                Prim::Distance | Prim::PatchHere | Prim::PatchAt | Prim::Myself | Prim::SelfAgent,
                _
            )
        )
        // A list made here and held nowhere else at least.
        || super::agents::of_computed(n)
}

/// What can be written out of a program's procedures, by the procedure's number.
struct Reporters {
    /// The expressions of those that are one expression.
    lines: Vec<Option<Node>>,
    /// Those that can be written out as statements.
    steps: Vec<Option<Steps>>,
}

/// The slots after a caller's own that the steps written into it use.
struct Extra {
    first: usize,
    used: usize,
}

impl Extra {
    /// A `let` in the extra slots.
    fn set(&self, slot: usize, value: Node, span: &std::ops::Range<usize>) -> Option<Stmt> {
        let slot = self.slot(slot)?;
        Some(Stmt {
            kind: StmtKind::Let(Pattern::One(slot), value),
            span: span.clone(),
        })
    }

    fn slot(&self, slot: usize) -> Option<Slot> {
        let index = u16::try_from(self.first + slot).ok()?;
        Some(Slot { level: 0, index })
    }
}

impl Reporters {
    fn of(procedures: &[Procedure]) -> Reporters {
        let mut found = Reporters {
            lines: vec![None; procedures.len()],
            steps: Vec::new(),
        };
        // One that calls another is written out once the other is; one that calls itself, on
        // its own or through others, never is.
        loop {
            let before = found.count();
            for (i, p) in procedures.iter().enumerate() {
                if found.lines[i].is_none()
                    && let Some(value) = reported(p)
                    && !matches!(value, Node::Var(_))
                    && let Some(written) = found.plain_copy(&value, p.params)
                    && size(&written) <= LONGEST
                {
                    found.lines[i] = Some(written);
                }
            }
            if found.count() == before {
                break;
            }
        }
        found.steps = procedures.iter().map(|p| found.steps_of(p)).collect();
        found
    }

    fn count(&self) -> usize {
        self.lines.iter().flatten().count()
    }

    fn none(&self) -> bool {
        self.count() == 0 && self.steps.iter().all(Option::is_none)
    }

    /// A reporter as statements.
    fn steps_of(&self, p: &Procedure) -> Option<Steps> {
        if !p.reporter {
            return None;
        }
        let mut body = Vec::new();
        let mut rest = &p.body[..];
        while let [first, after @ ..] = rest
            && let Some(step) = self.own_set(first, p)
        {
            body.push(step);
            rest = after;
        }
        if rest.is_empty() {
            return None;
        }
        let line = value_of(rest, true).and_then(|v| self.plain_copy(&v, p.frame_size));
        let value = match line {
            Some(Node::Var(_)) => return None,
            Some(value) => Some(value),
            None => {
                body.append(&mut self.block_steps(rest, p, true)?);
                None
            }
        };
        let steps = Steps {
            params: p.params,
            frame: p.frame_size,
            body,
            value,
        };
        let written = steps.size() <= 2 * LONGEST && steps.names_kept();
        written.then_some(steps)
    }

    /// `let` or `set` of a local of a reporter's own that isn't an input.
    fn own_set(&self, st: &Stmt, p: &Procedure) -> Option<Step> {
        let (StmtKind::Let(Pattern::One(slot), value) | StmtKind::Set(Place::Local(slot), value)) =
            &st.kind
        else {
            return None;
        };
        let value = self.steps_copy(value, p)?;
        (slot.level == 0 && usize::from(slot.index) >= p.params && no_shared_list(&value))
            .then_some(Step::Set(slot.index, value))
    }

    /// A copy of an expression of a reporter's: as [`Reporters::plain_copy`], but calls it can't
    /// write out stay calls.
    fn steps_copy(&self, n: &Node, p: &Procedure) -> Option<Node> {
        if let Node::Call(i, args) = n
            && self.lines[*i].is_none()
        {
            let args = args.iter().map(|a| self.plain_copy(a, p.frame_size));
            return Some(Node::Call(*i, args.collect::<Option<_>>()?));
        }
        self.plain_copy(n, p.frame_size)
    }

    /// The steps of a block of a reporter; with `last`, the reporter ends where the block does.
    /// `None` where the code after a condition would have to be written twice.
    fn block_steps(&self, block: &[Stmt], p: &Procedure, last: bool) -> Option<Vec<Step>> {
        let mut steps = Vec::new();
        for (at, st) in block.iter().enumerate() {
            let StmtKind::Prim(prim, args) = &st.kind else {
                steps.push(self.own_set(st, p)?);
                continue;
            };
            match (prim, &args[..]) {
                (Prim::Report, [value]) => {
                    steps.push(Step::Report(self.steps_copy(value, p)?));
                    return Some(steps);
                }
                (Prim::If | Prim::IfElse, [_, ..]) => {
                    let mut cases = Vec::new();
                    let mut otherwise = Vec::new();
                    let mut parts = args.iter();
                    while let Some(first) = parts.next() {
                        match (first, parts.next()) {
                            (Node::Commands(b), None) => {
                                otherwise = self.block_steps(b, p, false)?
                            }
                            (c, Some(Node::Commands(b))) => cases.push((
                                self.plain_copy(c, p.frame_size)?,
                                self.block_steps(b, p, false)?,
                            )),
                            _ => return None,
                        }
                    }
                    let blocks = || cases.iter().map(|(_, steps)| steps);
                    let reports = |steps: &Vec<Step>| steps.iter().any(Step::reports);
                    if !blocks().chain([&otherwise]).any(reports) {
                        steps.push(Step::Cases(*prim, cases, otherwise));
                        continue;
                    }
                    if !blocks().all(|steps| Step::ends(steps)) {
                        return None;
                    }
                    if args.len() % 2 == 1 && Step::ends(&otherwise) {
                        steps.push(Step::Cases(*prim, cases, otherwise));
                        return Some(steps);
                    }
                    // What comes after is done where no condition holds.
                    let after = &block[at + 1..];
                    if after.is_empty() && !last {
                        return None;
                    }
                    otherwise.append(&mut self.block_steps(after, p, last)?);
                    steps.push(Step::Cases(*prim, cases, otherwise));
                    return Some(steps);
                }
                _ => return None,
            }
        }
        if last {
            let nothing = Node::Prim(Prim::NothingReported, Box::new([]));
            steps.push(Step::Report(nothing));
        }
        Some(steps)
    }

    /// The call of procedure `i` with these inputs as statements, put in `before`, and what it
    /// reports, when it can be. A reporter that reports at more than one place gives what it
    /// reports to `to`, when there is one and `None` is what it reports, or to a slot.
    fn stepped(
        &self,
        i: usize,
        args: &[Node],
        to: Option<&Place>,
        extra: &mut Extra,
        span: &std::ops::Range<usize>,
        before: &mut Vec<Stmt>,
    ) -> Option<Option<Node>> {
        let steps = self.steps.get(i)?.as_ref()?;
        if args.len() != steps.params {
            return None;
        }
        let mut inputs = Vec::with_capacity(steps.frame);
        let mut made = Vec::new();
        for (k, a) in args.iter().enumerate() {
            inputs.push(match a {
                Node::Const(_) | Node::Global(_) | Node::Local(_) => a.clone(),
                _ if no_shared_list(a) || (matches!(a, Node::Var(_)) && steps.wants_number(k)) => {
                    made.push(extra.set(k, a.clone(), span)?);
                    Node::Local(extra.slot(k)?)
                }
                _ => return None,
            });
        }
        for k in steps.params..steps.frame {
            inputs.push(Node::Local(extra.slot(k)?));
        }
        let slot = extra.slot(steps.frame)?;
        let place = Place::Local(slot);
        let writer = Writer {
            inputs: &inputs,
            to: Some(to.unwrap_or(&place)),
            span,
        };
        made.append(&mut writer.steps(&steps.body)?);
        let reported = match (&steps.value, to) {
            (Some(value), _) => Some(with_inputs(value, &inputs)),
            (None, Some(_)) => None,
            (None, None) => Some(Node::Local(slot)),
        };
        extra.used = extra.used.max(steps.frame + 1);
        before.append(&mut made);
        Some(reported)
    }

    /// Writes out the call an expression works out before anything else, when there is one that
    /// can be.
    fn first_call(
        &self,
        n: &mut Node,
        extra: &mut Extra,
        span: &std::ops::Range<usize>,
        before: &mut Vec<Stmt>,
    ) -> bool {
        match n {
            Node::Call(i, args) => match self.stepped(*i, args, None, extra, span, before) {
                Some(Some(value)) => {
                    *n = value;
                    true
                }
                _ => false,
            },
            Node::Prim(p, args)
                if arithmetic(*p)
                    || matches!(
                        p,
                        Prim::And
                            | Prim::Or
                            | Prim::Not
                            | Prim::Eq
                            | Prim::Ne
                            | Prim::Lt
                            | Prim::Gt
                            | Prim::Le
                            | Prim::Ge
                    ) =>
            {
                match args.first_mut() {
                    Some(first) => self.first_call(first, extra, span, before),
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// Writes a statement, whose calls that are one expression are written out already, with the
    /// call it works out first written out as statements before it, when there is one that can be;
    /// whether there was.
    fn first_of(&self, mut st: Stmt, extra: &mut Extra, out: &mut Vec<Stmt>) -> bool {
        // The place the whole of a call's value goes to.
        let to = match &st.kind {
            StmtKind::Let(Pattern::One(slot), Node::Call(i, args)) => {
                Some((Place::Local(*slot), i, args))
            }
            StmtKind::Set(
                to @ (Place::Local(_) | Place::Global(_) | Place::Var(_)),
                Node::Call(i, args),
            ) => Some((to.clone(), i, args)),
            _ => None,
        };
        if let Some((to, i, args)) = to
            && self.steps[*i].as_ref().is_some_and(|s| s.value.is_none())
            && self
                .stepped(*i, args, Some(&to), extra, &st.span, out)
                .is_some()
        {
            return true;
        }
        let first = match &mut st.kind {
            StmtKind::Let(Pattern::One(_), v)
            | StmtKind::Set(Place::Local(_) | Place::Global(_) | Place::Var(_), v) => Some(v),
            StmtKind::Prim(Prim::If | Prim::IfElse | Prim::Report, args) => args.first_mut(),
            _ => None,
        };
        let made = first.is_some_and(|first| self.first_call(first, extra, &st.span, out));
        out.push(st);
        made
    }

    /// A copy of `n` with the calls in it written out, when all of it can be.
    fn plain_copy(&self, n: &Node, params: usize) -> Option<Node> {
        Some(match n {
            Node::Const(_) | Node::Global(_) | Node::Var(_) => n.clone(),
            Node::Local(slot) if slot.level == 0 && usize::from(slot.index) < params => n.clone(),
            Node::Reporter(r) => Node::Reporter(Box::new(self.plain_copy(r, params)?)),
            Node::Prim(p, args) if plain(*p, args.len()) => Node::Prim(
                *p,
                args.iter()
                    .map(|a| self.plain_copy(a, params))
                    .collect::<Option<_>>()?,
            ),
            Node::Call(i, args) => {
                let args: Vec<Node> = args
                    .iter()
                    .map(|a| self.plain_copy(a, params))
                    .collect::<Option<_>>()?;
                self.written(*i, &args)?
            }
            _ => return None,
        })
    }

    /// The call of procedure `i` with these inputs written out, when it can be.
    fn written(&self, i: usize, args: &[Node]) -> Option<Node> {
        let value = self.lines.get(i)?.as_ref()?;
        args.iter()
            .enumerate()
            .all(|(i, a)| match a {
                Node::Const(_) | Node::Global(_) | Node::Local(_) => true,
                Node::Var(_) => {
                    !matches!(value, Node::Local(_))
                        && reads_first(value) == Some(i)
                        && times_read(value, i) == 1
                }
                _ => false,
            })
            .then(|| with_inputs(value, args))
    }

    fn block(&self, block: &[Stmt], extra: &mut Extra, made: &mut bool) -> Option<Block> {
        let mut out = Vec::with_capacity(block.len());
        for st in block {
            let st = self.stmt(st, extra, made)?;
            *made |= self.first_of(st, extra, &mut out);
        }
        Some(out.into_iter().collect())
    }

    /// A copy of a statement with the calls in it written out; `None` for an `every`, which
    /// keeps its time by the place of its statement, so its procedure must stay as it is.
    fn stmt(&self, st: &Stmt, extra: &mut Extra, made: &mut bool) -> Option<Stmt> {
        let kind = match &st.kind {
            StmtKind::Let(p, v) => StmtKind::Let(p.clone(), self.node(v, extra, made)?),
            StmtKind::Set(p, v) => StmtKind::Set(p.clone(), self.node(v, extra, made)?),
            StmtKind::Call(i, args) => StmtKind::Call(*i, self.nodes(args, extra, made)?),
            StmtKind::Prim(Prim::Every, _) => return None,
            StmtKind::Prim(p, args) => StmtKind::Prim(*p, self.inputs(*p, args, extra, made)?),
            StmtKind::Unsupported(_) | StmtKind::Compiled(_) => st.kind.clone(),
        };
        Some(Stmt {
            kind,
            span: st.span.clone(),
        })
    }

    fn nodes(&self, nodes: &[Node], extra: &mut Extra, made: &mut bool) -> Option<Box<[Node]>> {
        nodes.iter().map(|n| self.node(n, extra, made)).collect()
    }

    /// A primitive's inputs with the calls in them written out, those in the anonymous procedure
    /// it calls in place too: that one is about to run in its procedure's slots
    /// (`closure/inline.rs`), where the slots of a call written as statements are.
    fn inputs(
        &self,
        prim: Prim,
        args: &[Node],
        extra: &mut Extra,
        made: &mut bool,
    ) -> Option<Box<[Node]>> {
        let at = inline::lambda_input(prim, args.len()).map(|(at, _)| at);
        args.iter()
            .enumerate()
            .map(|(i, a)| match a {
                Node::Lambda(l) if at == Some(i) && self.in_slots(prim, l) => {
                    let mut inside = false;
                    let body = match &l.body {
                        LambdaBody::Commands(b) => {
                            LambdaBody::Commands(self.block(b, extra, &mut inside)?)
                        }
                        LambdaBody::Reporter(n) => {
                            LambdaBody::Reporter(self.node(n, extra, &mut inside)?)
                        }
                    };
                    *made |= inside;
                    Some(if inside {
                        Node::Lambda(Arc::new(Lambda::with_body(l, body)))
                    } else {
                        a.clone()
                    })
                }
                _ => self.node(a, extra, made),
            })
            .collect()
    }

    /// Whether an anonymous procedure a primitive calls in place will run in its procedure's
    /// slots, and not in slots of its own (a `map` reporter that reads only its own inputs).
    fn in_slots(&self, prim: Prim, l: &Lambda) -> bool {
        inline::enabled()
            && !l.has_stop
            && !(prim == Prim::Map
                && matches!(l.slotted, Some(super::LambdaCode::Reporter(_)))
                && super::reads_only_own(l))
    }

    /// A copy of an expression with the calls in it written out. An anonymous procedure that
    /// isn't called in place stays as it is.
    fn node(&self, n: &Node, extra: &mut Extra, made: &mut bool) -> Option<Node> {
        Some(match n {
            Node::Call(i, args) => {
                let args = self.nodes(args, extra, made)?;
                match self.written(*i, &args) {
                    Some(value) => {
                        *made = true;
                        value
                    }
                    None => Node::Call(*i, args),
                }
            }
            Node::Prim(p, args) => Node::Prim(*p, self.inputs(*p, args, extra, made)?),
            Node::Commands(b) => Node::Commands(self.block(b, extra, made)?),
            Node::Reporter(r) => Node::Reporter(Box::new(self.node(r, extra, made)?)),
            _ => n.clone(),
        })
    }
}

/// The input an expression reads before it does anything else, when there is one.
fn reads_first(value: &Node) -> Option<usize> {
    match value {
        Node::Local(slot) => Some(usize::from(slot.index)),
        Node::Prim(_, args) => reads_first(args.first()?),
        _ => None,
    }
}

/// How many times an expression names input `i`.
fn times_read(value: &Node, i: usize) -> usize {
    match value {
        Node::Local(slot) => usize::from(usize::from(slot.index) == i),
        Node::Prim(_, args) => args.iter().map(|a| times_read(a, i)).sum(),
        Node::Reporter(r) => times_read(r, i),
        _ => 0,
    }
}

/// An expression with a call's inputs in place of the procedure's.
fn with_inputs(value: &Node, inputs: &[Node]) -> Node {
    match value {
        Node::Local(Slot { index, .. }) => inputs[usize::from(*index)].clone(),
        Node::Reporter(r) => Node::Reporter(Box::new(with_inputs(r, inputs))),
        Node::Prim(p, args) => {
            Node::Prim(*p, args.iter().map(|a| with_inputs(a, inputs)).collect())
        }
        // One that stays a call ([`Reporters::steps_copy`]).
        Node::Call(i, args) => {
            Node::Call(*i, args.iter().map(|a| with_inputs(a, inputs)).collect())
        }
        _ => value.clone(),
    }
}

/// Compiles the program's procedures and plot code that call one-line reporters again, in
/// slots, with those calls written out. For a program whose procedures are as they will run.
pub(crate) fn write_out(program: &mut Program) {
    if !enabled() {
        return;
    }
    let reporters = Reporters::of(&program.procedures);
    if reporters.none() {
        return;
    }
    let pieces = program
        .plots
        .iter_mut()
        .flat_map(|plot| plot.setup.iter_mut().chain(plot.update.iter_mut()))
        .map(|(_, piece)| piece);
    for p in program.procedures.iter_mut().chain(pieces) {
        // One that isn't in slots has a part left to the tree that needs its frame.
        if p.slotted.is_none() {
            continue;
        }
        let mut made = false;
        let mut extra = Extra {
            first: p.frame_size,
            used: 0,
        };
        let Some(block) = reporters.block(&p.body, &mut extra, &mut made) else {
            continue;
        };
        if !made {
            continue;
        }
        let whole = super::Whole {
            inputs: p.params,
            frame: p.frame_size + extra.used,
            reporter: p.reporter,
        };
        if let Some((body, size)) = super::compile_slotted(&block, whole) {
            p.slotted = Some(body);
            p.slotted_size = size;
        }
    }
}
