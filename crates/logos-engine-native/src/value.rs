//! The values the engine works with. They differ from the protocol's `NlValue` in what an
//! agent or agentset holds: here a turtle is its who number and an agentset knows its members,
//! so the world answers questions about them. `World::to_protocol` gives the `NlValue`.

use std::fmt;
use std::sync::Arc;

pub use logos_protocol::value::AgentKind;

use crate::code::Lambda;
use crate::eval::Frame;

/// A turtle's who number. NetLogo gives each new turtle the next number and starts again from 0
/// only after `clear-turtles` or `clear-all`, so it names one turtle for the whole of its life.
/// Kept in 32 bits (over four billion turtles made between two clears), so that a link's key,
/// and with it an agent and the environment code runs in, stays small.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Who(pub u32);

/// A patch's place in NetLogo's order of patches: rows from the top (`max-pycor`) down, each
/// row from `min-pxcor` to the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PatchId(pub u32);

/// A breed, by its place in the world's list of breeds ([`crate::world::Layout::breeds`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BreedId(pub u16);

impl BreedId {
    /// The breed of turtles that have no other breed: `turtles`.
    pub const TURTLES: BreedId = BreedId(0);
    /// The breed of links that have no other breed: `links`.
    pub const LINKS: BreedId = BreedId(1);
}

/// A link, as NetLogo identifies it: its two ends and its breed. A directed link goes from
/// `end1` to `end2`; for an undirected link `end1` is the end with the lower who number.
/// Links are ordered by `end1`, then `end2`, then breed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinkKey {
    pub end1: Who,
    pub end2: Who,
    pub breed: BreedId,
}

/// One agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Agent {
    Observer,
    Turtle(Who),
    Patch(PatchId),
    Link(LinkKey),
}

/// An agentset. The first five are NetLogo's special agentsets, whose members are whatever
/// agents exist when the set is used; the others are fixed when they are made (by `with`,
/// `turtle-set`, `n-of` and so on), keep their members' order, and lose members that die.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentSet {
    Turtles,
    TurtleBreed(BreedId),
    Patches,
    Links,
    LinkBreed(BreedId),
    TurtleList(Arc<[Who]>),
    PatchList(Arc<[PatchId]>),
    LinkList(Arc<[LinkKey]>),
}

impl AgentSet {
    pub fn kind(&self) -> AgentKind {
        match self {
            AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_) => {
                AgentKind::Turtles
            }
            AgentSet::Patches | AgentSet::PatchList(_) => AgentKind::Patches,
            AgentSet::Links | AgentSet::LinkBreed(_) | AgentSet::LinkList(_) => AgentKind::Links,
        }
    }
}

/// A NetLogo value. Strings and lists are shared and never changed in place, as in NetLogo,
/// so copying a value is cheap.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Boolean(bool),
    String(Arc<str>),
    List(List),
    Nobody,
    Turtle(Who),
    Patch(PatchId),
    Link(LinkKey),
    AgentSet(AgentSet),
    /// An anonymous command or reporter.
    Anonymous(Arc<Closure>),
    /// A dataset, raster, feature or vertex of the `gis` extension.
    Gis(Arc<crate::prims::GisObject>),
    /// A table or an array of the `table` and `array` extensions, which change in place.
    Ext(Arc<crate::prims::ExtValue>),
}

/// A NetLogo list, never changed in place. A list made whole (by `list`, `of`, `map`, ...) is one
/// array, cheapest to make, read and drop; the first change made from one (`fput`, `lput`,
/// `but-first`, `replace-item`, `sentence`, ...) makes an RRB vector, from which each later
/// change shares all but what changed, so putting an item at either end, dropping one, replacing
/// one and taking a part take near-constant time, as NetLogo's own lists do, where an array is
/// copied whole each time. A change that leaves a short list ([`SHORT`] items or fewer) makes
/// an array again: copying a few items costs less than the vector's first block of 64, which
/// each change to a shared one copies. One pointer either way, so a value stays small.
#[derive(Clone)]
pub struct List(Repr);

#[derive(Clone)]
enum Repr {
    Flat(Arc<Vec<Value>>),
    Tree(Arc<imbl::Vector<Value>>),
}

impl Default for List {
    fn default() -> List {
        List(Repr::Flat(Arc::new(Vec::new())))
    }
}

/// The most items a changed list keeps as an array.
const SHORT: usize = 32;

impl List {
    pub fn new() -> List {
        List::default()
    }

    pub fn len(&self) -> usize {
        match &self.0 {
            Repr::Flat(v) => v.len(),
            Repr::Tree(t) => t.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, i: usize) -> Option<&Value> {
        match &self.0 {
            Repr::Flat(v) => v.get(i),
            Repr::Tree(t) => t.get(i),
        }
    }

    pub fn first(&self) -> Option<&Value> {
        self.get(0)
    }

    /// Whether both are the same list in memory (a clone of it), not merely equal.
    pub fn ptr_eq(&self, other: &List) -> bool {
        match (&self.0, &other.0) {
            (Repr::Flat(a), Repr::Flat(b)) => Arc::ptr_eq(a, b),
            (Repr::Tree(a), Repr::Tree(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn last(&self) -> Option<&Value> {
        self.len().checked_sub(1).and_then(|i| self.get(i))
    }

    pub fn iter(&self) -> ListIter<'_> {
        match &self.0 {
            Repr::Flat(v) => ListIter::Flat(v.iter()),
            Repr::Tree(t) => ListIter::Tree(t.iter()),
        }
    }

    /// The items from `start` to before `end`, read in place: no new list, no copy of an
    /// item. `end` is at most the length and `start` at most `end`.
    pub fn range(&self, start: usize, end: usize) -> ListIter<'_> {
        match &self.0 {
            Repr::Flat(v) => ListIter::Flat(v[start..end].iter()),
            Repr::Tree(t) => ListIter::Tree(t.focus().narrow(start..end).into_iter()),
        }
    }

    pub fn contains(&self, value: &Value) -> bool {
        self.iter().any(|v| v == value)
    }

    pub fn to_vec(&self) -> Vec<Value> {
        self.iter().cloned().collect()
    }

    /// The items as a vector to change.
    fn tree(&self) -> imbl::Vector<Value> {
        match &self.0 {
            Repr::Flat(v) => v.iter().cloned().collect(),
            Repr::Tree(t) => (**t).clone(),
        }
    }

    fn of_tree(t: imbl::Vector<Value>) -> List {
        List(Repr::Tree(Arc::new(t)))
    }

    /// A short list's items, from `parts` in turn, as an array.
    fn short<'a>(len: usize, parts: impl IntoIterator<Item = &'a Value>) -> List {
        let mut items = Vec::with_capacity(len);
        items.extend(parts.into_iter().cloned());
        List(Repr::Flat(Arc::new(items)))
    }

    /// The list with `value` put first (`fput`).
    pub fn with_first(&self, value: Value) -> List {
        if let Repr::Flat(v) = &self.0
            && v.len() < SHORT
        {
            let mut items = Vec::with_capacity(v.len() + 1);
            items.push(value);
            items.extend_from_slice(v);
            return List(Repr::Flat(Arc::new(items)));
        }
        if self.len() < SHORT {
            return List::short(self.len() + 1, std::iter::once(&value).chain(self.iter()));
        }
        let mut t = self.tree();
        t.push_front(value);
        List::of_tree(t)
    }

    /// The list with `value` put last (`lput`).
    pub fn with_last(&self, value: Value) -> List {
        if let Repr::Flat(v) = &self.0
            && v.len() < SHORT
        {
            let mut items = Vec::with_capacity(v.len() + 1);
            items.extend_from_slice(v);
            items.push(value);
            return List(Repr::Flat(Arc::new(items)));
        }
        if self.len() < SHORT {
            return List::short(self.len() + 1, self.iter().chain(std::iter::once(&value)));
        }
        let mut t = self.tree();
        t.push_back(value);
        List::of_tree(t)
    }

    /// [`List::with_last`], taking the list: a short array nothing else holds gets the item in
    /// place; any other list is copied as `with_last` copies it. Nothing that still holds the list
    /// can see the change, as only an array held by no one else is changed.
    pub fn push_last(mut self, value: Value) -> List {
        if let Repr::Flat(v) = &mut self.0
            && v.len() < SHORT
            && let Some(items) = Arc::get_mut(v)
        {
            items.push(value);
            return self;
        }
        self.with_last(value)
    }

    /// [`List::with_first`], taking the list, as [`List::push_last`] does.
    pub fn push_first(mut self, value: Value) -> List {
        if let Repr::Flat(v) = &mut self.0
            && v.len() < SHORT
            && let Some(items) = Arc::get_mut(v)
        {
            items.insert(0, value);
            return self;
        }
        self.with_first(value)
    }

    /// [`List::with_item`] for an `i` inside the list, taking the list, as [`List::push_last`]
    /// does: an array of up to [`SHORT`] items held by no one else has the item replaced in place.
    pub fn set_item(mut self, i: usize, value: Value) -> List {
        if let Repr::Flat(v) = &mut self.0
            && v.len() <= SHORT
            && i < v.len()
            && let Some(items) = Arc::get_mut(v)
        {
            items[i] = value;
            return self;
        }
        self.with_item(i, value)
    }

    /// The items from `start` to before `end` (`sublist`, `but-first`, `but-last`).
    pub fn part(&self, start: usize, end: usize) -> List {
        if end - start <= SHORT {
            return match &self.0 {
                Repr::Flat(v) => List::short(end - start, &v[start..end]),
                Repr::Tree(t) => List::short(end - start, t.focus().narrow(start..end)),
            };
        }
        match &self.0 {
            Repr::Tree(t) => List::of_tree(t.skip(start).take(end - start)),
            Repr::Flat(_) => List::of_tree(self.tree().skip(start).take(end - start)),
        }
    }

    /// The list with item `i` replaced (`replace-item`).
    pub fn with_item(&self, i: usize, value: Value) -> List {
        if let Repr::Flat(v) = &self.0
            && v.len() <= SHORT
            && i < v.len()
        {
            let mut items = Vec::with_capacity(v.len());
            items.extend_from_slice(&v[..i]);
            items.push(value);
            items.extend_from_slice(&v[i + 1..]);
            return List(Repr::Flat(Arc::new(items)));
        }
        if self.len() <= SHORT {
            let (len, before) = (self.len(), self.iter().take(i));
            return List::short(
                len,
                before
                    .chain(std::iter::once(&value))
                    .chain(self.iter().skip(i + 1)),
            );
        }
        match &self.0 {
            Repr::Tree(t) => List::of_tree(t.update(i, value)),
            Repr::Flat(_) => List::of_tree(self.tree().update(i, value)),
        }
    }

    /// The list with `value` put before item `i` (`insert-item`).
    pub fn with_inserted(&self, i: usize, value: Value) -> List {
        if self.len() < SHORT {
            let (len, before) = (self.len() + 1, self.iter().take(i));
            return List::short(
                len,
                before
                    .chain(std::iter::once(&value))
                    .chain(self.iter().skip(i)),
            );
        }
        let mut t = self.tree();
        t.insert(i, value);
        List::of_tree(t)
    }

    /// The list without item `i` (`remove-item`).
    pub fn without(&self, i: usize) -> List {
        if self.len() <= SHORT + 1 {
            let len = self.len() - 1;
            return List::short(len, self.iter().take(i).chain(self.iter().skip(i + 1)));
        }
        let mut t = self.tree();
        t.remove(i);
        List::of_tree(t)
    }

    /// This list's items, then `other`'s (`sentence`).
    pub fn then(&self, other: &List) -> List {
        let len = self.len() + other.len();
        if len <= SHORT {
            return List::short(len, self.iter().chain(other.iter()));
        }
        let mut t = self.tree();
        t.append(other.tree());
        List::of_tree(t)
    }
}

/// The items of a [`List`], in order.
pub enum ListIter<'a> {
    Flat(std::slice::Iter<'a, Value>),
    Tree(imbl::vector::Iter<'a, Value, imbl::shared_ptr::DefaultSharedPtr>),
}

impl<'a> Iterator for ListIter<'a> {
    type Item = &'a Value;

    #[inline]
    fn next(&mut self) -> Option<&'a Value> {
        match self {
            ListIter::Flat(i) => i.next(),
            ListIter::Tree(i) => i.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            ListIter::Flat(i) => i.size_hint(),
            ListIter::Tree(i) => i.size_hint(),
        }
    }
}

impl DoubleEndedIterator for ListIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match self {
            ListIter::Flat(i) => i.next_back(),
            ListIter::Tree(i) => i.next_back(),
        }
    }
}

impl ExactSizeIterator for ListIter<'_> {}

impl std::ops::Index<usize> for List {
    type Output = Value;

    fn index(&self, i: usize) -> &Value {
        match &self.0 {
            Repr::Flat(v) => &v[i],
            Repr::Tree(t) => &t[i],
        }
    }
}

impl PartialEq for List {
    fn eq(&self, other: &List) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl fmt::Debug for List {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl From<Vec<Value>> for List {
    fn from(items: Vec<Value>) -> List {
        List(Repr::Flat(Arc::new(items)))
    }
}

impl FromIterator<Value> for List {
    fn from_iter<I: IntoIterator<Item = Value>>(items: I) -> List {
        List::from(items.into_iter().collect::<Vec<Value>>())
    }
}

impl<'a> IntoIterator for &'a List {
    type Item = &'a Value;
    type IntoIter = ListIter<'a>;

    fn into_iter(self) -> ListIter<'a> {
        self.iter()
    }
}

/// An anonymous procedure as a value: its code, and the frames of the code it was made in,
/// whose local variables it can read and set.
pub struct Closure {
    pub lambda: Arc<Lambda>,
    pub frames: Vec<Frame>,
}

/// Two anonymous procedures are equal only if they are the same one.
impl PartialEq for Closure {
    fn eq(&self, other: &Closure) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Debug for Closure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Closure({})", self.lambda.text)
    }
}

impl Value {
    /// The value new agent and global variables start with.
    pub const ZERO: Value = Value::Number(0.0);

    pub fn string(s: &str) -> Value {
        Value::String(Arc::from(s))
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(List::from(items))
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn agent(&self) -> Option<Agent> {
        match self {
            Value::Turtle(w) => Some(Agent::Turtle(*w)),
            Value::Patch(p) => Some(Agent::Patch(*p)),
            Value::Link(l) => Some(Agent::Link(*l)),
            _ => None,
        }
    }

    /// The name of the value's type, for messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Number(_) => "number",
            Value::Boolean(_) => "true/false",
            Value::String(_) => "string",
            Value::List(_) => "list",
            Value::Nobody => "nobody",
            Value::Turtle(_) => "turtle",
            Value::Patch(_) => "patch",
            Value::Link(_) => "link",
            Value::AgentSet(_) => "agentset",
            Value::Anonymous(c) if c.lambda.is_reporter() => "anonymous reporter",
            Value::Anonymous(_) => "anonymous command",
            Value::Gis(_) => "gis value",
            Value::Ext(e) => e.kind(),
        }
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::Number(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Boolean(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(xs: &[f64]) -> Vec<Value> {
        xs.iter().map(|x| Value::Number(*x)).collect()
    }

    /// Each change of a list, made from one array and from one already changed, gives what the
    /// same change of a vector of its items gives.
    #[test]
    fn a_list_changes_as_its_items_would() {
        for n in [0usize, 1, 2, 7, 64, 65, 300] {
            let items = numbers(&(0..n).map(|i| i as f64).collect::<Vec<_>>());
            let flat = List::from(items.clone());
            // The same items as a vector, by a change that keeps them.
            let tree = if n == 0 {
                List::new().with_last(Value::ZERO).part(0, 0)
            } else {
                flat.with_item(0, items[0].clone())
            };
            for list in [&flat, &tree] {
                assert_eq!(list.to_vec(), items);
                assert_eq!(list, &flat);
                assert_eq!(list.len(), n);
                assert_eq!(list.first(), items.first());
                assert_eq!(list.last(), items.last());
                assert_eq!(list.iter().rev().cloned().collect::<Vec<_>>(), {
                    let mut r = items.clone();
                    r.reverse();
                    r
                });
                let x = Value::string("x");
                let mut want = items.clone();
                want.insert(0, x.clone());
                assert_eq!(list.with_first(x.clone()).to_vec(), want);
                let mut want = items.clone();
                want.push(x.clone());
                assert_eq!(list.with_last(x.clone()).to_vec(), want);
                assert_eq!(
                    list.then(&flat).to_vec(),
                    [items.clone(), items.clone()].concat()
                );
                assert_eq!(
                    list.then(&tree).to_vec(),
                    [items.clone(), items.clone()].concat()
                );
                for i in 0..n {
                    assert_eq!(list[i], items[i]);
                    assert_eq!(list.get(i), Some(&items[i]));
                    let mut want = items.clone();
                    want[i] = x.clone();
                    assert_eq!(list.with_item(i, x.clone()).to_vec(), want);
                    let mut want = items.clone();
                    want.remove(i);
                    assert_eq!(list.without(i).to_vec(), want);
                    let mut want = items.clone();
                    want.insert(i, x.clone());
                    assert_eq!(list.with_inserted(i, x.clone()).to_vec(), want);
                }
                for start in [0, n / 3, n / 2, n] {
                    for end in [start, (start + n) / 2, n] {
                        assert_eq!(list.part(start, end).to_vec(), items[start..end].to_vec());
                        assert_eq!(list.range(start, end).cloned().collect::<Vec<_>>(), items[start..end].to_vec());
                    }
                }
                assert_eq!(list.get(n), None);
            }
        }
        // Lists of different lengths or items differ, whichever way each is held.
        let a = List::from(numbers(&[1.0, 2.0]));
        assert_ne!(a, List::from(numbers(&[1.0])));
        assert_ne!(a.with_last(Value::ZERO), a);
        assert_eq!(a.with_last(Value::ZERO).part(0, 2), a);
    }
}
