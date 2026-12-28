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
///
/// `again` tells a link from an earlier one with the same ends and breed that died: code may
/// still hold the dead one, in a variable, a list or an agentset, and it stays dead when the
/// link is made again (NetLogo 7.0.4, measured: `tests/dead_members.rs`). At most one living
/// link has given ends and breed ([`crate::World::link_named`] finds it).
///
/// Its fields are in the order written, with no room between them, so machine code compares
/// two keys as two numbers.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct LinkKey {
    pub end1: Who,
    pub end2: Who,
    pub breed: BreedId,
    pub again: u16,
}

impl LinkKey {
    /// The key as two numbers, which compare as its fields do in the order written.
    #[inline(always)]
    fn numbers(self) -> (u64, u32) {
        (
            u64::from(self.end1.0) << 32 | u64::from(self.end2.0),
            u32::from(self.breed.0) << 16 | u32::from(self.again),
        )
    }
}

impl PartialEq for LinkKey {
    #[inline(always)]
    fn eq(&self, other: &LinkKey) -> bool {
        self.numbers() == other.numbers()
    }
}

impl Eq for LinkKey {}

impl PartialOrd for LinkKey {
    #[inline(always)]
    fn partial_cmp(&self, other: &LinkKey) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LinkKey {
    #[inline(always)]
    fn cmp(&self, other: &LinkKey) -> std::cmp::Ordering {
        self.numbers().cmp(&other.numbers())
    }
}

impl std::hash::Hash for LinkKey {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.numbers().hash(state);
    }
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
/// each change to a shared one copies. A longer part of an array (`but-first`, `but-last`,
/// `sublist`) shares the array's items instead of copying them, so taking it costs the same
/// whatever its length; it reads as an array does, and its first change makes a vector, as an
/// array's does. One pointer in every case, so a value stays small.
#[derive(Clone)]
pub struct List(Repr);

#[derive(Clone)]
enum Repr {
    Flat(Arc<Vec<Value>>),
    Tree(Arc<imbl::Vector<Value>>),
    Part(Arc<Part>),
}

/// The items of an array from `start` to before `end`, shared with every other list made from it.
struct Part {
    items: Arc<Vec<Value>>,
    start: usize,
    end: usize,
}

impl Part {
    fn items(&self) -> &[Value] {
        &self.items[self.start..self.end]
    }
}

impl Default for List {
    fn default() -> List {
        List(Repr::Flat(Arc::new(Vec::new())))
    }
}

/// The most items a changed list keeps as an array.
const SHORT: usize = 32;

/// The most items an array nothing else holds has when an item is put first or taken out in
/// place: up to here moving the items after it costs less than a vector's blocks do.
const MOVED: usize = 2048;

impl List {
    pub fn new() -> List {
        List::default()
    }

    #[inline]
    pub fn len(&self) -> usize {
        match &self.0 {
            Repr::Flat(v) => v.len(),
            Repr::Tree(t) => t.len(),
            Repr::Part(p) => p.end - p.start,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn get(&self, i: usize) -> Option<&Value> {
        match &self.0 {
            Repr::Flat(v) => v.get(i),
            Repr::Tree(t) => t.get(i),
            Repr::Part(p) => p.items().get(i),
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
            (Repr::Part(a), Repr::Part(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn last(&self) -> Option<&Value> {
        self.len().checked_sub(1).and_then(|i| self.get(i))
    }

    #[inline]
    pub fn iter(&self) -> ListIter<'_> {
        match &self.0 {
            Repr::Flat(v) => ListIter::Flat(v.iter()),
            Repr::Tree(t) => ListIter::Tree(t.iter()),
            Repr::Part(p) => ListIter::Flat(p.items().iter()),
        }
    }

    /// The items from `start` to before `end`, read in place: no new list, no copy of an
    /// item. `end` is at most the length and `start` at most `end`.
    pub fn range(&self, start: usize, end: usize) -> ListIter<'_> {
        match &self.0 {
            Repr::Flat(v) => ListIter::Flat(v[start..end].iter()),
            Repr::Tree(t) => ListIter::Tree(t.focus().narrow(start..end).into_iter()),
            Repr::Part(p) => ListIter::Flat(p.items()[start..end].iter()),
        }
    }

    /// Hands `f` the items in order, a run of neighbors in memory at a time.
    pub(crate) fn each_run(&self, mut f: impl FnMut(&[Value])) {
        match &self.0 {
            Repr::Flat(v) => f(v),
            Repr::Tree(t) => t.leaves().for_each(f),
            Repr::Part(p) => f(p.items()),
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
            Repr::Part(p) => p.items().iter().cloned().collect(),
        }
    }

    fn of_tree(t: imbl::Vector<Value>) -> List {
        List(Repr::Tree(Arc::new(t)))
    }

    /// `len` items, from `parts` in turn, as an array.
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

    /// [`List::with_last`], taking the list: a list nothing else holds gets the item in place (a
    /// short array, or a vector, which shares its blocks with no other list); a longer array held
    /// by nothing else moves its items into a vector, without copying them. A list something else
    /// holds is copied as `with_last` copies it, so nothing that still holds it sees the change.
    #[inline]
    pub fn push_last(mut self, value: Value) -> List {
        // The short array, the most common case, stays small enough to inline.
        if let Repr::Flat(v) = &mut self.0
            && v.len() < SHORT
            && let Some(items) = Arc::get_mut(v)
        {
            items.push(value);
            return self;
        }
        self.push_last_long(value)
    }

    /// [`List::push_last`] for every list but a short array nothing else holds.
    #[inline(never)]
    fn push_last_long(mut self, value: Value) -> List {
        match &mut self.0 {
            Repr::Flat(v) => {
                if v.len() >= SHORT
                    && let Some(items) = Arc::get_mut(v)
                {
                    let mut t: imbl::Vector<Value> = std::mem::take(items).into_iter().collect();
                    t.push_back(value);
                    return List::of_tree(t);
                }
            }
            Repr::Tree(t) => {
                if let Some(t) = Arc::get_mut(t) {
                    t.push_back(value);
                    return self;
                }
            }
            // A part shares its array: the first change copies it.
            Repr::Part(_) => {}
        }
        self.with_last(value)
    }

    /// [`List::then`], taking the list: a short array nothing else holds gets `other`'s items in
    /// place. An empty list gives `other` as it is, sharing its items.
    #[inline]
    pub fn append(mut self, other: &List) -> List {
        if let Repr::Flat(v) = &mut self.0
            && !v.is_empty()
            && let Repr::Flat(more) = &other.0
            && v.len() + more.len() <= SHORT
        {
            if let Some(items) = Arc::get_mut(v) {
                items.extend(copies(more));
                return self;
            }
            // Room for as many again: a list being put together is often added to next.
            let mut items = Vec::with_capacity((2 * (v.len() + more.len())).min(SHORT));
            items.extend(copies(v));
            items.extend(copies(more));
            return List(Repr::Flat(Arc::new(items)));
        }
        if self.is_empty() {
            return other.clone();
        }
        self.then(other)
    }

    /// [`List::with_first`], taking the list, as [`List::push_last`] does.
    #[inline]
    pub fn push_first(mut self, value: Value) -> List {
        if let Repr::Flat(v) = &mut self.0
            && v.len() < MOVED
            && let Some(items) = Arc::get_mut(v)
        {
            items.insert(0, value);
            return self;
        }
        self.push_first_long(value)
    }

    /// [`List::push_first`] for every list but a short array nothing else holds.
    #[inline(never)]
    fn push_first_long(mut self, value: Value) -> List {
        match &mut self.0 {
            Repr::Flat(v) => {
                if v.len() >= SHORT
                    && let Some(items) = Arc::get_mut(v)
                {
                    let mut t: imbl::Vector<Value> = std::mem::take(items).into_iter().collect();
                    t.push_front(value);
                    return List::of_tree(t);
                }
            }
            Repr::Tree(t) => {
                if let Some(t) = Arc::get_mut(t) {
                    t.push_front(value);
                    return self;
                }
            }
            Repr::Part(_) => {}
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

    /// The items from `start` to before `end` (`sublist`, `but-first`, `but-last`). A short part
    /// is copied into an array; a longer part of an array shares the array ([`List::part_of`]);
    /// a part of a vector is cut from a copy of it, which shares all but the blocks at its ends.
    pub fn part(&self, start: usize, end: usize) -> List {
        if end - start <= SHORT {
            return match &self.0 {
                Repr::Flat(v) => List::short(end - start, &v[start..end]),
                Repr::Part(p) => List::short(end - start, &p.items()[start..end]),
                Repr::Tree(t) => List::short(end - start, t.focus().narrow(start..end)),
            };
        }
        match &self.0 {
            Repr::Tree(t) => {
                let mut t = (**t).clone();
                t.truncate(end);
                if start > 0 {
                    t = t.split_off(start);
                }
                List::of_tree(t)
            }
            Repr::Flat(v) => List::part_of(v, start, end),
            Repr::Part(p) => List::part_of(&p.items, p.start + start, p.start + end),
        }
    }

    /// The items of array `items` from `start` to before `end`, more than [`SHORT`] of them. The
    /// array is shared unless the part is under a quarter of it: then the part is copied, so a
    /// short part doesn't keep a long array alive. Each copy is at most a quarter of the array
    /// it came from, so taking `but-first` again and again copies each item only a few times.
    fn part_of(items: &Arc<Vec<Value>>, start: usize, end: usize) -> List {
        if start == 0 && end == items.len() {
            return List(Repr::Flat(items.clone()));
        }
        if (end - start) * 4 < items.len() {
            return List(Repr::Flat(Arc::new(items[start..end].to_vec())));
        }
        List(Repr::Part(Arc::new(Part {
            items: items.clone(),
            start,
            end,
        })))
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
            Repr::Flat(_) | Repr::Part(_) => List::of_tree(self.tree().update(i, value)),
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

    /// [`List::without`] item `i`, taking the list: an array of up to [`MOVED`] items nothing
    /// else holds loses the item in place, and a vector nothing else holds becomes one. Any
    /// other array is copied without the item.
    pub(crate) fn take_out(mut self, i: usize) -> List {
        match &mut self.0 {
            Repr::Flat(v) => {
                if v.len() <= MOVED
                    && let Some(items) = Arc::get_mut(v)
                {
                    items.remove(i);
                    return self;
                }
                return List::short(v.len() - 1, v[..i].iter().chain(&v[i + 1..]));
            }
            Repr::Tree(t) if t.len() <= MOVED && t.len() > SHORT + 1 => {
                if Arc::get_mut(t).is_some() {
                    let mut items = Vec::with_capacity(t.len());
                    t.leaves().for_each(|run| items.extend_from_slice(run));
                    items.remove(i);
                    return List(Repr::Flat(Arc::new(items)));
                }
            }
            _ => {}
        }
        self.without(i)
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

/// Copies of the items, a number's made without a call.
fn copies(items: &[Value]) -> impl Iterator<Item = Value> {
    items.iter().map(|v| match v {
        Value::Number(x) => Value::Number(*x),
        v => v.clone(),
    })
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

    #[inline]
    fn index(&self, i: usize) -> &Value {
        match &self.0 {
            Repr::Flat(v) => &v[i],
            Repr::Tree(t) => &t[i],
            Repr::Part(p) => &p.items()[i],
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
    /// Puts a copy of the value in the place of another.
    #[inline(always)]
    pub(crate) fn copy_to(&self, to: &mut Value) {
        match (self, &mut *to) {
            (Value::Number(x), Value::Number(y)) => *y = *x,
            _ => *to = self.clone(),
        }
    }

    /// The value new agent and global variables start with.
    pub const ZERO: Value = Value::Number(0.0);

    /// Whether this is Java's null, which no NetLogo value is but which NetLogo's code can still
    /// hand around (`table:from-json`'s `null`; a `let` slot no `let` has filled).
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Ext(e) if matches!(**e, crate::prims::ExtValue::Null))
    }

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

    /// Taking an item out, or putting one first, gives the same list whether something else holds
    /// the list or not, and leaves what else holds it as it was.
    #[test]
    fn a_list_taken_changes_as_one_held_elsewhere() {
        for n in [1usize, 5, 32, 33, 34, 300, MOVED, MOVED + 1, 3000] {
            let items = numbers(&(0..n).map(|i| i as f64).collect::<Vec<_>>());
            let makes: [fn(&[Value]) -> List; 3] = [
                |items| List::from(items.to_vec()),
                |items| List::from(items.to_vec()).with_item(0, items[0].clone()),
                held_as_part,
            ];
            for make in makes {
                for i in [0, n / 2, n - 1] {
                    let mut want = items.clone();
                    want.remove(i);
                    let held = make(&items);
                    assert_eq!(make(&items).take_out(i).to_vec(), want);
                    assert_eq!(held.clone().take_out(i).to_vec(), want);
                    assert_eq!(held.to_vec(), items);
                    want.insert(0, Value::Nobody);
                    let put = |list: List| list.take_out(i).push_first(Value::Nobody);
                    assert_eq!(put(make(&items)).to_vec(), want);
                    assert_eq!(put(held.clone()).to_vec(), want);
                    assert_eq!(held.to_vec(), items);
                }
            }
        }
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
            let part = held_as_part(&items);
            for list in [&flat, &tree, &part] {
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
                        assert_eq!(
                            list.range(start, end).cloned().collect::<Vec<_>>(),
                            items[start..end].to_vec()
                        );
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

    /// `items` as a part of a longer array (when there are more than [`SHORT`] of them).
    fn held_as_part(items: &[Value]) -> List {
        let mut padded = vec![Value::string("before")];
        padded.extend_from_slice(items);
        padded.push(Value::string("after"));
        List::from(padded).part(1, items.len() + 1)
    }

    /// The same list held every way: as made whole, as a vector after a change, and as a part
    /// of a longer array.
    fn every_way(items: &[Value]) -> [List; 3] {
        let flat = List::from(items.to_vec());
        let tree = if items.is_empty() {
            List::new().with_last(Value::ZERO).part(0, 0)
        } else {
            flat.with_item(0, items[0].clone())
        };
        [flat, tree, held_as_part(items)]
    }

    /// A long part of an array is the array shared, not copied; a part of a part shares the
    /// same array; a short one, or one under a quarter of its array, is copied.
    #[test]
    fn parts_share_their_array() {
        let items = numbers(&(0..550).map(|i| i as f64).collect::<Vec<_>>());
        let whole = List::from(items.clone());
        let shares = |l: &List| {
            matches!(&l.0, Repr::Part(p) if Arc::ptr_eq(&p.items, match &whole.0 {
                Repr::Flat(v) => v,
                _ => unreachable!(),
            }))
        };
        assert!(shares(&whole.part(1, 550)));
        assert!(shares(&whole.part(0, 549)));
        assert!(shares(&whole.part(1, 550).part(1, 548)));
        assert!(!shares(&whole.part(0, 32)));
        assert!(!shares(&whole.part(100, 200)));
        assert!(matches!(&whole.part(0, 550).0, Repr::Flat(_)));
        assert!(whole.part(0, 550).ptr_eq(&whole));
        // `but-first` again and again, and `but-last`, read as the items would.
        let (mut a, mut b) = (whole.clone(), whole.clone());
        for k in 1..=550 {
            a = a.part(1, a.len());
            b = b.part(0, b.len() - 1);
            assert_eq!(a.to_vec(), items[k..].to_vec());
            assert_eq!(b.to_vec(), items[..550 - k].to_vec());
            assert_eq!(a.first(), items.get(k));
            assert_eq!(b.last(), (550 - k).checked_sub(1).map(|i| &items[i]));
        }
        assert_eq!(whole.to_vec(), items);
    }

    /// `append` gives the items of both lists however they are held, and changes neither a list
    /// something else holds nor the one it adds.
    #[test]
    fn appending_changes_only_a_list_nothing_else_holds() {
        for n in [0usize, 1, 3, 16, 31, 32, 33, 100] {
            for k in [0usize, 1, 4, 16, 32, 40] {
                let items: Vec<Value> = (0..n).map(|i| Value::Number(i as f64)).collect();
                let more: Vec<Value> = (0..k).map(|i| Value::string(&format!("s{i}"))).collect();
                let want: Vec<Value> = items.iter().chain(&more).cloned().collect();
                for list in every_way(&items) {
                    for other in every_way(&more) {
                        assert_eq!(list.clone().append(&other).to_vec(), want);
                        assert_eq!(List::from(items.clone()).append(&other).to_vec(), want);
                        let twice = List::from(items.clone()).append(&other).append(&other);
                        assert_eq!(twice.len(), n + 2 * k);
                        assert_eq!(list.to_vec(), items);
                        assert_eq!(other.to_vec(), more);
                    }
                }
            }
        }
    }

    /// `push_last` and `push_first` give what `with_last` and `with_first` give, held by nothing
    /// else or not, and a list something else holds is left as it was.
    #[test]
    fn pushing_changes_only_a_list_nothing_else_holds() {
        let mixed = |i: usize| match i % 5 {
            0 => Value::Number(i as f64),
            1 => Value::string(&format!("s{i}")),
            2 => Value::Boolean(i.is_multiple_of(2)),
            3 => Value::list(numbers(&[i as f64, -0.0])),
            _ => Value::Nobody,
        };
        for n in [0usize, 1, 31, 32, 33, 64, 65, 200] {
            let items: Vec<Value> = (0..n).map(mixed).collect();
            for list in every_way(&items) {
                let x = Value::list(vec![Value::string("x"), Value::ZERO]);
                let mut last = items.clone();
                last.push(x.clone());
                let mut first = items.clone();
                first.insert(0, x.clone());
                // Held by nothing else.
                assert_eq!(list.clone().push_last(x.clone()).to_vec(), last);
                assert_eq!(list.clone().push_first(x.clone()).to_vec(), first);
                // Held elsewhere: the other holder keeps its items.
                let kept = list.clone();
                let grown = kept.clone().push_last(x.clone());
                assert_eq!(grown.to_vec(), last);
                assert_eq!(kept.to_vec(), items);
                let grown = kept.clone().push_first(x.clone());
                assert_eq!(grown.to_vec(), first);
                assert_eq!(kept.to_vec(), items);
                // Many in turn, as `set L lput x L` in a loop, with a copy taken half way.
                let mut l = list.clone();
                let mut want = items.clone();
                let mut half = None;
                for k in 0..100 {
                    if k == 50 {
                        half = Some((l.clone(), want.clone()));
                    }
                    let v = mixed(k);
                    if k % 3 == 0 {
                        l = l.push_first(v.clone());
                        want.insert(0, v);
                    } else {
                        l = l.push_last(v.clone());
                        want.push(v);
                    }
                }
                assert_eq!(l.to_vec(), want);
                let (h, hw) = half.unwrap();
                assert_eq!(h.to_vec(), hw);
                assert_eq!(list.to_vec(), items);
            }
        }
    }
}
