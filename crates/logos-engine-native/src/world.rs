//! The world as structure-of-arrays: for each kind of agent, one column per variable, so a
//! primitive that reads one variable of every patch reads one array.
//!
//! Turtles are kept in who order. A turtle that dies leaves a gap until the gaps outnumber the
//! living turtles, when the columns are packed again; code outside this module names a turtle by
//! its who number, never by its place in the columns. Links are kept in the order they were made,
//! with an index in NetLogo's order of links ([`LinkKey`]).
//!
//! The built-in variables and their order are those of NetLogo's dictionary and `export-world`.
//! A breed's own variables are columns of their own, so `wolves-own [energy]` and
//! `sheep-own [energy]` are two variables, as in NetLogo.

use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasherDefault;
use std::sync::{Arc, OnceLock};

use logos_protocol::NlValue;
use logos_syntax::ast::Structure;

use crate::code::AgentVar;
use crate::random::{self, ShuffledOrder};
use crate::rng::Generator;
use crate::topology::{NeighborTable, Topology};
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, PatchId, Value, Who};

/// Turtle variables every turtle has, in NetLogo's order.
pub const TURTLE_BUILTINS: [&str; 13] = [
    "WHO",
    "COLOR",
    "HEADING",
    "XCOR",
    "YCOR",
    "SHAPE",
    "LABEL",
    "LABEL-COLOR",
    "BREED",
    "HIDDEN?",
    "SIZE",
    "PEN-SIZE",
    "PEN-MODE",
];

/// Patch variables every patch has, in NetLogo's order.
pub const PATCH_BUILTINS: [&str; 5] = ["PXCOR", "PYCOR", "PCOLOR", "PLABEL", "PLABEL-COLOR"];

/// Link variables every link has, in NetLogo's order.
pub const LINK_BUILTINS: [&str; 10] = [
    "END1",
    "END2",
    "COLOR",
    "LABEL",
    "LABEL-COLOR",
    "HIDDEN?",
    "BREED",
    "THICKNESS",
    "SHAPE",
    "TIE-MODE",
];

const WHITE: f64 = 9.9;
const GRAY: f64 = 5.0;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WorldError {
    #[error("{0} is declared twice")]
    Duplicate(String),
    #[error("{variable} can't be set")]
    ReadOnly { variable: String },
    /// A built-in variable set to a value of the wrong type; `expected` is NetLogo's name of
    /// the type ("number", "string", "true/false"). Where an agent's variable is set, this
    /// becomes NetLogo's message, which names the agent's kind ([`World::set_turtle`]).
    #[error("can't set variable {variable} to non-{expected} {found:?}")]
    WrongType {
        variable: String,
        expected: &'static str,
        found: Value,
    },
    /// An error in NetLogo's own words.
    #[error("{0}")]
    Message(String),
    #[error("Cannot move turtle beyond the world's edge.")]
    BeyondEdge,
    #[error("{breed} breed does not own variable {variable}")]
    NotOwned { breed: String, variable: String },
    #[error("{0} is dead or doesn't exist")]
    NoSuchAgent(String),
    #[error("{0} is not a breed")]
    NotABreed(String),
    #[error("a turtle can't link to itself")]
    LinkToSelf,
    #[error("{breed} is a{} breed.", directedness(.directed))]
    Directedness { breed: String, directed: bool },
    #[error("the tick counter has not been started yet; use reset-ticks")]
    TicksNotStarted,
}

fn directedness(directed: &bool) -> &'static str {
    if *directed {
        " directed"
    } else {
        "n undirected"
    }
}

/// The names a model declares, in the order the world keeps their columns.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// The interface's globals (sliders, switches, choosers and input boxes) first, then the
    /// code's `globals`. Names are upper case, as NetLogo stores them.
    pub globals: Vec<String>,
    /// How many of `globals` come from the interface; `clear-globals` leaves those.
    pub interface_globals: usize,
    pub turtles_own: Vec<String>,
    pub patches_own: Vec<String>,
    pub links_own: Vec<String>,
    /// `turtles` and `links` (the ids [`BreedId::TURTLES`] and [`BreedId::LINKS`]), then the
    /// model's turtle breeds and link breeds in declaration order.
    pub breeds: Vec<Breed>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Breed {
    pub name: String,
    pub singular: String,
    pub is_link: bool,
    /// Whether a link breed's links are directed. For `links` this is decided by the first
    /// link made ([`World::create_link`]), so here it is false.
    pub directed: bool,
    pub owns: Vec<String>,
    /// Where the breed's own variables start among the breed variable columns of its kind.
    pub own_start: usize,
}

impl Layout {
    /// The layout of a model with these declarations and these interface globals.
    pub fn new(structure: &Structure, interface_globals: &[String]) -> Result<Layout, WorldError> {
        let upper = |names: &[String]| -> Vec<String> {
            names.iter().map(|n| n.to_ascii_uppercase()).collect()
        };
        let mut globals = upper(interface_globals);
        globals.extend(upper(&structure.globals));
        let mut breeds = vec![
            default_breed("TURTLES", "TURTLE", false),
            default_breed("LINKS", "LINK", true),
        ];
        let (mut turtle_columns, mut link_columns) = (0, 0);
        for b in &structure.breeds {
            let columns = if b.is_link {
                &mut link_columns
            } else {
                &mut turtle_columns
            };
            let owns = upper(&b.owns);
            breeds.push(Breed {
                name: b.name.to_ascii_uppercase(),
                singular: b
                    .singular
                    .as_deref()
                    .unwrap_or(if b.is_link { "LINK" } else { "TURTLE" })
                    .to_ascii_uppercase(),
                is_link: b.is_link,
                directed: b.directed,
                own_start: *columns,
                owns,
            });
            *columns += b.owns.len();
        }
        let layout = Layout {
            globals,
            interface_globals: interface_globals.len(),
            turtles_own: upper(&structure.turtles_own),
            patches_own: upper(&structure.patches_own),
            links_own: upper(&structure.links_own),
            breeds,
        };
        layout.check()?;
        Ok(layout)
    }

    /// No name declared twice for one kind of agent: the built-in variables, the kind's `-own`
    /// variables and each breed's own variables; turtles can use patch variables, so those
    /// can't repeat a turtle variable; and no breed or global repeated.
    fn check(&self) -> Result<(), WorldError> {
        unique(self.globals.iter().map(String::as_str))?;
        unique(self.breeds.iter().map(|b| b.name.as_str()))?;
        let patch: Vec<&str> = PATCH_BUILTINS
            .into_iter()
            .chain(self.patches_own.iter().map(String::as_str))
            .collect();
        unique(patch.iter().copied())?;
        for b in &self.breeds {
            let (builtins, own): (&[&str], _) = if b.is_link {
                (&LINK_BUILTINS, &self.links_own)
            } else {
                (&TURTLE_BUILTINS, &self.turtles_own)
            };
            let names = builtins
                .iter()
                .copied()
                .chain(own.iter().map(String::as_str))
                .chain(b.owns.iter().map(String::as_str));
            if b.is_link {
                unique(names)?;
            } else {
                unique(names.chain(patch.iter().copied()))?;
            }
        }
        Ok(())
    }

    pub fn breed(&self, id: BreedId) -> &Breed {
        &self.breeds[id.0 as usize]
    }

    pub fn breed_id(&self, name: &str) -> Option<BreedId> {
        self.breeds
            .iter()
            .position(|b| b.name.eq_ignore_ascii_case(name))
            .map(|i| BreedId(i as u16))
    }

    pub fn global_index(&self, name: &str) -> Option<usize> {
        self.globals
            .iter()
            .position(|g| g.eq_ignore_ascii_case(name))
    }

    /// A turtle variable by name, for a turtle of this breed: built-in, `turtles-own`, or the
    /// breed's own.
    pub fn turtle_var(&self, breed: BreedId, name: &str) -> Option<TurtleVar> {
        let name = name.to_ascii_uppercase();
        if let Some(i) = TURTLE_BUILTINS.iter().position(|b| *b == name) {
            return Some(TURTLE_VARS[i]);
        }
        if let Some(i) = self.turtles_own.iter().position(|v| *v == name) {
            return Some(TurtleVar::Own(i));
        }
        let b = self.breed(breed);
        b.owns
            .iter()
            .position(|v| *v == name)
            .map(|i| TurtleVar::BreedOwn(b.own_start + i))
    }

    pub fn patch_var(&self, name: &str) -> Option<PatchVar> {
        let name = name.to_ascii_uppercase();
        PATCH_BUILTINS
            .iter()
            .position(|b| *b == name)
            .map(|i| PATCH_VARS[i])
            .or_else(|| {
                self.patches_own
                    .iter()
                    .position(|v| *v == name)
                    .map(PatchVar::Own)
            })
    }

    pub fn link_var(&self, breed: BreedId, name: &str) -> Option<LinkVar> {
        let name = name.to_ascii_uppercase();
        if let Some(i) = LINK_BUILTINS.iter().position(|b| *b == name) {
            return Some(LINK_VARS[i]);
        }
        if let Some(i) = self.links_own.iter().position(|v| *v == name) {
            return Some(LinkVar::Own(i));
        }
        let b = self.breed(breed);
        b.owns
            .iter()
            .position(|v| *v == name)
            .map(|i| LinkVar::BreedOwn(b.own_start + i))
    }

    fn breed_columns(&self, is_link: bool) -> usize {
        self.breeds
            .iter()
            .filter(|b| b.is_link == is_link)
            .map(|b| b.owns.len())
            .sum()
    }
}

/// For each breed of one kind and each of that kind's breed variable columns, the column that
/// holds the variable for an agent of the breed. Code names a breed's variable by the column of
/// the first breed that declares it; breeds may declare the same name (AA4-Combined's settlements
/// and water points both own `sarg`), and an agent of another breed that declares it too uses its
/// own column.
#[derive(Debug, Clone)]
struct OwnColumns {
    /// By breed number, then by column: [`OwnColumns::NONE`] for a variable the breed doesn't have.
    at: Arc<Vec<u32>>,
    /// How many columns there are.
    width: usize,
}

impl OwnColumns {
    const NONE: u32 = u32::MAX;

    fn new(layout: &Layout, is_link: bool) -> OwnColumns {
        let of_kind = || layout.breeds.iter().filter(|b| b.is_link == is_link);
        let names: Vec<&String> = of_kind().flat_map(|b| &b.owns).collect();
        let mut at = Vec::with_capacity(names.len() * layout.breeds.len());
        for b in &layout.breeds {
            let column = |name: &String| match b.owns.iter().position(|own| own == name) {
                Some(i) if b.is_link == is_link => (b.own_start + i) as u32,
                _ => OwnColumns::NONE,
            };
            at.extend(names.iter().map(|name| column(name)));
        }
        OwnColumns {
            at: Arc::new(at),
            width: names.len(),
        }
    }

    #[inline(always)]
    fn of(&self, breed: BreedId, column: usize) -> Option<usize> {
        let found = self.at[usize::from(breed.0) * self.width + column];
        (found != OwnColumns::NONE).then_some(found as usize)
    }
}

fn default_breed(name: &str, singular: &str, is_link: bool) -> Breed {
    Breed {
        name: name.into(),
        singular: singular.into(),
        is_link,
        directed: false,
        owns: Vec::new(),
        own_start: 0,
    }
}

fn unique<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), WorldError> {
    let mut seen = std::collections::HashSet::new();
    for n in names {
        if !seen.insert(n) {
            return Err(WorldError::Duplicate(n.into()));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurtleVar {
    Who,
    Color,
    Heading,
    Xcor,
    Ycor,
    Shape,
    Label,
    LabelColor,
    Breed,
    Hidden,
    Size,
    PenSize,
    PenMode,
    /// A `turtles-own` variable, by its place in [`Layout::turtles_own`].
    Own(usize),
    /// A breed's own variable, by its column among all turtle breeds' variables.
    BreedOwn(usize),
}

const TURTLE_VARS: [TurtleVar; 13] = [
    TurtleVar::Who,
    TurtleVar::Color,
    TurtleVar::Heading,
    TurtleVar::Xcor,
    TurtleVar::Ycor,
    TurtleVar::Shape,
    TurtleVar::Label,
    TurtleVar::LabelColor,
    TurtleVar::Breed,
    TurtleVar::Hidden,
    TurtleVar::Size,
    TurtleVar::PenSize,
    TurtleVar::PenMode,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchVar {
    Pxcor,
    Pycor,
    Pcolor,
    Plabel,
    PlabelColor,
    Own(usize),
}

const PATCH_VARS: [PatchVar; 5] = [
    PatchVar::Pxcor,
    PatchVar::Pycor,
    PatchVar::Pcolor,
    PatchVar::Plabel,
    PatchVar::PlabelColor,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkVar {
    End1,
    End2,
    Color,
    Label,
    LabelColor,
    Hidden,
    Breed,
    Thickness,
    Shape,
    TieMode,
    Own(usize),
    BreedOwn(usize),
}

const LINK_VARS: [LinkVar; 10] = [
    LinkVar::End1,
    LinkVar::End2,
    LinkVar::Color,
    LinkVar::Label,
    LinkVar::LabelColor,
    LinkVar::Hidden,
    LinkVar::Breed,
    LinkVar::Thickness,
    LinkVar::Shape,
    LinkVar::TieMode,
];

/// A turtle's `pen-mode`: "up", "down", "erase", or any other text, which NetLogo 7.0.4 takes
/// too (`tests/primitives.rs` in the native bridge) and which draws as "down" does (research
/// into NetLogo 7.0.4's behavior: only "up" doesn't draw and only "erase" erases).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PenMode {
    Up,
    Down,
    Erase,
    Other(Arc<str>),
}

impl PenMode {
    pub fn as_str(&self) -> &str {
        match self {
            PenMode::Up => "up",
            PenMode::Down => "down",
            PenMode::Erase => "erase",
            PenMode::Other(text) => text,
        }
    }

    fn parse(text: &str) -> PenMode {
        match text {
            "up" => PenMode::Up,
            "down" => PenMode::Down,
            "erase" => PenMode::Erase,
            other => PenMode::Other(Arc::from(other)),
        }
    }
}

/// A link's `tie-mode`: "none", "fixed", or any other text, which ties the link's turtles
/// as "free" does (NetLogo 7.0.4 takes any text; only "none" unties and only "fixed" turns the
/// turtle that is swung around).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TieMode {
    None,
    Fixed,
    Free(Arc<str>),
}

impl TieMode {
    pub fn as_str(&self) -> &str {
        match self {
            TieMode::None => "none",
            TieMode::Fixed => "fixed",
            TieMode::Free(text) => text,
        }
    }

    fn parse(text: &str) -> TieMode {
        match text {
            "none" => TieMode::None,
            "fixed" => TieMode::Fixed,
            other => TieMode::Free(Arc::from(other)),
        }
    }
}

/// A part of the world that copies of the world share until one of them changes it: reading
/// goes straight to it, and the first change made through a copy that shares it copies it
/// first. The threads of a parallel ask each run on a copy of the world ([`crate::parallel`]),
/// so a copy costs a few counts, and a thread copies only the columns its agents set.
///
/// A copy that has changed its part since it was last copied from is that part's only owner,
/// and remembers it (`only`), so its next changes go straight to the part: finding out from
/// the `Arc` takes an atomic exchange each time, which an ask's changes paid once per agent.
///
/// With the `jit` feature its fields are in the order written, so machine code finds the part
/// and the flag at offsets the language fixes ([`raw`]).
#[derive(Debug, Default)]
#[cfg_attr(feature = "jit", repr(C))]
struct Shared<T> {
    part: Arc<T>,
    /// Set when this copy made itself the part's only owner; cleared when it is copied.
    only: std::sync::atomic::AtomicBool,
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Shared<T> {
        self.only.store(false, std::sync::atomic::Ordering::Relaxed);
        Shared {
            part: self.part.clone(),
            only: false.into(),
        }
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.part
    }
}

impl<T: Clone> Shared<T> {
    /// Makes this copy the part's only owner, copying the part if another owner has it.
    #[cold]
    #[inline(never)]
    fn take_part(&mut self) {
        Arc::make_mut(&mut self.part);
        *self.only.get_mut() = true;
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    // Inlined: a column's every change comes here, and its owner nearly always is this copy.
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        if !*self.only.get_mut() {
            self.take_part();
        }
        // SAFETY: `only` is set just after `make_mut` made this copy the part's only owner,
        // and is cleared whenever this copy is copied, which is the only way another owner of
        // the part can come about (no `Weak` is ever made). `&mut self` keeps it from being
        // copied while the reference lives. So no other reference to the part exists.
        unsafe { &mut *Arc::as_ptr(&self.part).cast_mut() }
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Shared<T> {
        Shared {
            part: Arc::new(value),
            only: false.into(),
        }
    }
}

/// The turtles on one patch. The first few are kept in place: most patches never hold more, and a
/// turtle that moves is then taken off one patch and put on another without memory of theirs
/// being looked up.
type Here = smallvec::SmallVec<[Who; 4]>;

/// One variable of every agent of a kind.
type Column<T> = Shared<Vec<T>>;

/// The slot a walk notes for a member of a set that was dead when the walk began.
const DEAD_SLOT: u32 = u32::MAX;

/// The distance `forward` and `back` leave unmoved: at most this, NetLogo 7.0.4 doesn't move
/// the turtle (measured as a black box: 3.2e-15 stays, 3.21e-15 moves, at any position).
pub(crate) const INFINITESIMAL: f64 = 3.2e-15;

/// The tables the `table` extension made since `clear-all`, each with its number, in the order
/// NetLogo 7.0.4 writes them into `export-world`'s EXTENSIONS section (measured as a black box,
/// `tests/world_file_tables.rs`): numbers count up from 0 at `clear-all`; a new table goes
/// first, and the whole list turns round each time it fills three quarters of a capacity that
/// starts at 16 and doubles, which `clear-all` keeps. NetLogo lists every table it hasn't yet
/// collected as garbage; this keeps the tables weakly and lists those still alive, so a table
/// nothing holds any more drops out here at once, where in NetLogo it stays until the garbage
/// collector runs.
#[derive(Debug, Default)]
pub(crate) struct TableIds(std::sync::Mutex<TableList>);

#[derive(Debug, Clone)]
struct TableList {
    next: u64,
    /// The tables, first written first.
    order: std::collections::VecDeque<(u64, std::sync::Weak<crate::prims::ExtValue>)>,
    /// How many were made since `clear-all`, which decides when the list turns round.
    made: usize,
    capacity: usize,
    /// The list's length at which dead entries are next looked for.
    sweep_at: usize,
}

impl Default for TableList {
    fn default() -> TableList {
        TableList {
            next: 0,
            order: std::collections::VecDeque::new(),
            made: 0,
            capacity: 16,
            sweep_at: 64,
        }
    }
}

impl Clone for TableIds {
    fn clone(&self) -> TableIds {
        TableIds(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl TableIds {
    fn lock(&self) -> std::sync::MutexGuard<'_, TableList> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new table, made by `make` from its number, noted.
    pub(crate) fn add(
        &self,
        make: impl FnOnce(u64) -> std::sync::Arc<crate::prims::ExtValue>,
    ) -> std::sync::Arc<crate::prims::ExtValue> {
        let mut l = self.lock();
        let id = l.next;
        l.next += 1;
        let table = make(id);
        l.order.push_front((id, std::sync::Arc::downgrade(&table)));
        l.made += 1;
        if l.made * 4 >= l.capacity * 3 {
            l.capacity *= 2;
            l.order.make_contiguous().reverse();
        }
        // Tables gone, when they outnumber the living, leave the list; the order of the rest
        // stays. The list is searched only when it has doubled since the last search, so that
        // making many tables that stay alive costs no more than a constant each.
        if l.order.len() >= l.sweep_at {
            let alive = l.order.iter().filter(|(_, t)| t.strong_count() > 0).count();
            if alive * 2 < l.order.len() {
                l.order.retain(|(_, t)| t.strong_count() > 0);
            }
            l.sweep_at = (l.order.len() * 2).max(64);
        }
        table
    }

    /// The living tables in the order `export-world` writes them.
    pub(crate) fn living(&self) -> Vec<std::sync::Arc<crate::prims::ExtValue>> {
        self.lock()
            .order
            .iter()
            .filter_map(|(_, t)| t.upgrade())
            .collect()
    }

    fn clear(&self) {
        let mut l = self.lock();
        let capacity = l.capacity;
        *l = TableList {
            capacity,
            ..TableList::default()
        };
    }
}

/// The arrays the `array` extension made since `clear-all`, each with its number: numbers
/// count up from 0 at `clear-all`, in the order the arrays are made, as NetLogo 7.0.4 numbers
/// them in `export-world` (measured headless as a black box, `tests/world_file_arrays.rs`).
/// NetLogo lists them in its EXTENSIONS section in an order that follows the JVM's identity
/// hashes (the same commands give different orders within one JVM), which nothing here can
/// follow: they are listed in the order they were made, and the equality comparison takes
/// that block's rows in any order. Like [`TableIds`], arrays are kept weakly and only the
/// living ones are listed.
#[derive(Debug, Default)]
pub(crate) struct ArrayIds(std::sync::Mutex<ArrayList>);

#[derive(Debug, Clone, Default)]
struct ArrayList {
    next: u64,
    /// The arrays, in the order they were made.
    made: Vec<(u64, std::sync::Weak<crate::prims::ExtValue>)>,
    /// The list's length at which dead entries are next looked for (64 when 0).
    sweep_at: usize,
}

impl Clone for ArrayIds {
    fn clone(&self) -> ArrayIds {
        ArrayIds(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl ArrayIds {
    fn lock(&self) -> std::sync::MutexGuard<'_, ArrayList> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Notes a new array, giving it the next number.
    pub(crate) fn add(&self, array: &std::sync::Arc<crate::prims::ExtValue>) {
        let mut l = self.lock();
        let id = l.next;
        l.next += 1;
        l.made.push((id, std::sync::Arc::downgrade(array)));
        // Arrays gone, when they outnumber the living, leave the list. The list is searched
        // only when it has doubled since the last search.
        if l.made.len() >= l.sweep_at.max(64) {
            let alive = l.made.iter().filter(|(_, a)| a.strong_count() > 0).count();
            if alive * 2 < l.made.len() {
                l.made.retain(|(_, a)| a.strong_count() > 0);
            }
            l.sweep_at = (l.made.len() * 2).max(64);
        }
    }

    /// The number of `array`, if it was made since `clear-all`.
    pub(crate) fn id_of(&self, array: &std::sync::Arc<crate::prims::ExtValue>) -> Option<u64> {
        let target = std::sync::Arc::as_ptr(array);
        self.lock()
            .made
            .iter()
            .find(|(_, a)| std::ptr::eq(a.as_ptr(), target))
            .map(|(id, _)| *id)
    }

    /// The living arrays with their numbers, in the order they were made.
    pub(crate) fn living(&self) -> Vec<(u64, std::sync::Arc<crate::prims::ExtValue>)> {
        self.lock()
            .made
            .iter()
            .filter_map(|(id, a)| a.upgrade().map(|a| (*id, a)))
            .collect()
    }

    fn clear(&self) {
        *self.lock() = ArrayList::default();
    }
}

/// One variable of every agent of a kind, kept as plain numbers while every value in it is a
/// number, as most variables only ever hold, and as values from the first that isn't: reading
/// a number then makes no value to copy, and setting one drops none.
///
/// With the `jit` feature its tag is a byte at its start, 0 for numbers and 1 for values, with
/// the column after it, as the language lays out an enum whose tag's type is named
/// ([`raw`]): machine code reads an agent's number from the column where it is.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "jit", repr(u8))]
enum Vars {
    Numbers(Column<f64>),
    Values(Column<Value>),
}

impl Default for Vars {
    fn default() -> Vars {
        Vars::Numbers(Vec::new().into())
    }
}

impl Vars {
    /// A column of `len` zeros.
    fn zeros(len: usize) -> Vars {
        Vars::Numbers(vec![0.0; len].into())
    }

    /// `count` columns of `len` zeros, none sharing another's.
    fn columns(count: usize, len: usize) -> Vec<Vars> {
        (0..count).map(|_| Vars::zeros(len)).collect()
    }

    /// Hands `each` the value at each place `next` gives: a number, or another value where it
    /// is kept.
    #[inline(always)]
    fn each(
        &self,
        mut next: impl FnMut() -> Option<usize>,
        mut each: impl FnMut(Result<f64, &Value>),
    ) {
        match self {
            Vars::Numbers(c) => {
                while let Some(i) = next() {
                    each(Ok(c[i]));
                }
            }
            Vars::Values(c) => {
                while let Some(i) = next() {
                    each(c[i].as_number().ok_or(&c[i]));
                }
            }
        }
    }

    /// The value when it is a number.
    #[inline(always)]
    fn number(&self, i: usize) -> Option<f64> {
        match self {
            Vars::Numbers(c) => Some(c[i]),
            Vars::Values(c) => c[i].as_number(),
        }
    }

    /// The value held at `i` when the column holds values, to read without copying it.
    #[inline(always)]
    fn value_ref(&self, i: usize) -> Option<&Value> {
        match self {
            Vars::Numbers(_) => None,
            Vars::Values(c) => Some(&c[i]),
        }
    }

    #[inline]
    fn get(&self, i: usize) -> Value {
        match self {
            Vars::Numbers(c) => Value::Number(c[i]),
            Vars::Values(c) => c[i].clone(),
        }
    }

    #[inline]
    fn set(&mut self, i: usize, value: Value) {
        match (&mut *self, value) {
            (Vars::Numbers(c), Value::Number(x)) => c[i] = x,
            (Vars::Values(c), v) => c[i] = v,
            (Vars::Numbers(_), v) => {
                self.make_values();
                self.set(i, v);
            }
        }
    }

    /// Sets a number, which keeps a column of numbers as it is.
    #[inline(always)]
    fn set_number(&mut self, i: usize, x: f64) {
        match self {
            Vars::Numbers(c) => c[i] = x,
            Vars::Values(c) => c[i] = Value::Number(x),
        }
    }

    fn push(&mut self, value: Value) {
        match (&mut *self, value) {
            (Vars::Numbers(c), Value::Number(x)) => c.push(x),
            (Vars::Values(c), v) => c.push(v),
            (Vars::Numbers(_), v) => {
                self.make_values();
                self.push(v);
            }
        }
    }

    fn retain(&mut self, keep: &[bool]) {
        match self {
            Vars::Numbers(c) => retain(c, keep),
            Vars::Values(c) => retain(c, keep),
        }
    }

    /// From numbers to values, for a value that isn't a number.
    fn make_values(&mut self) {
        if let Vars::Numbers(c) = self {
            let values: Vec<Value> = c.iter().map(|x| Value::Number(*x)).collect();
            *self = Vars::Values(values.into());
        }
    }
}

fn retain<T>(column: &mut Vec<T>, keep: &[bool]) {
    let mut i = 0;
    column.retain(|_| {
        let k = keep[i];
        i += 1;
        k
    });
}

/// A NetLogo world: the observer's globals and tick counter, the patches, turtles and links with
/// their variables, the breeds, and the random number generator the model's code uses.
#[derive(Debug, Clone)]
pub struct World {
    topology: Topology,
    layout: Arc<Layout>,
    turtle_columns: OwnColumns,
    link_columns: OwnColumns,
    rng: Generator,
    /// A second generator, for code whose draws must not change the model's own: plots run
    /// on it, as NetLogo's do (Ants' plot code shuffles patches with `of`, and Ants still
    /// matches its recording without that code drawing from the model's generator).
    aux_rng: Generator,
    globals: Vec<Value>,
    ticks: Option<f64>,
    /// Each breed's shape from `set-default-shape`, if one was set.
    default_shapes: Vec<Option<Arc<str>>>,
    /// Whether the links of no breed are directed, once the first one is made.
    links_directed: Option<bool>,
    next_who: u64,
    /// The breed of a dead turtle that had one (by who number), which "That bee is dead."
    /// names; a turtle of no breed isn't kept.
    dead_breed: Vec<BreedId>,
    /// The number the next link takes ([`World::link_id`]).
    next_link_id: u64,
    turtles: Turtles,
    patches: Patches,
    /// The turtles on each patch, in the order they arrived there, which is the order of
    /// `turtles-here` and `turtles-on` (as NetLogo 7.0.4 does). Traffic Basic, Virus
    /// and Wolf Sheep Predation match their recordings only in this order, not in who order.
    patch_turtles: Shared<Vec<Here>>,
    links: Links,
    empty: Arc<str>,
    default_shape: Arc<str>,
    /// What turtles have drawn since the host last took it, when the host asked for it
    /// ([`World::record_drawing`]).
    drawing: Option<Vec<DrawEvent>>,
    /// Changes (to a number no other world has had) each time the host takes the drawing or
    /// starts keeping it again ([`World::drawing_epoch`]).
    drawing_epoch: DrawingEpoch,
    /// How many times something was drawn while it was kept ([`World::drawing_changes`]).
    drawn: u64,
    /// Whether a link has been tied since the links were last cleared; until then a turtle
    /// that moves or turns doesn't look for turtles tied to it.
    tied: bool,
    /// The view's pixels per patch, which `patch-size` reports and `set-patch-size` sets.
    patch_size: f64,
    /// How many living links are of no breed (`links`): NetLogo refuses a world with links of
    /// no breed and links of a breed together.
    unbreeded_links: usize,
    /// Links whose breed `set breed` changed, from the key they had to the key they were
    /// given: code that still names one by its old key, such as the `ask` that changed it,
    /// reaches it ([`World::resolve_link`]).
    renamed_links: BTreeMap<LinkKey, LinkKey>,
    /// Which links were made again after they died ([`LinkKey::again`]).
    remade: Remade,
    /// The tables the `table` extension made since `clear-all`, for `export-world`
    /// ([`TableIds`]).
    pub(crate) tables: TableIds,
    pub(crate) arrays: ArrayIds,
    /// Where links were last found in the columns, to skip the search of the index.
    link_found: LinkFound,
    /// Each patch's neighbors, found the first time any are asked for; none for a very large
    /// world ([`NeighborTable::MOST`]).
    neighbor_table: OnceLock<Option<Arc<NeighborTable>>>,
}

/// A line or a polygon that `gis:draw` and `gis:fill` draw: its rings in world coordinates,
/// and whether they are closed (a polygon's are).
pub type GisPath = (Vec<Vec<(f64, f64)>>, bool);

/// Something drawn in the drawing layer, the picture under the turtles that their pens and
/// stamps draw into (the NetLogo Dictionary, `pen-down`, `stamp`, `clear-drawing`).
#[derive(Debug, Clone, PartialEq)]
pub enum DrawEvent {
    /// `clear-drawing`, or `clear-all`.
    Clear,
    /// A turtle's pen, down or erasing, as it moved from `from` toward `to` (`to` may be past
    /// an edge that wraps, where the turtle came back on the other side): `width` pixels wide.
    Line {
        from: (f64, f64),
        to: (f64, f64),
        color: Value,
        width: f64,
        erase: bool,
    },
    /// `stamp` or `stamp-erase` by a turtle: its shape as it is now.
    Stamp {
        at: (f64, f64),
        heading: f64,
        size: f64,
        shape: Arc<str>,
        color: Value,
        erase: bool,
    },
    /// `stamp` or `stamp-erase` by a link: a line between its ends as they are now.
    LinkStamp {
        from: (f64, f64),
        to: (f64, f64),
        color: Value,
        thickness: f64,
        erase: bool,
    },
    /// `gis:draw` and `gis:fill`: lines and polygons, each a list of rings in world
    /// coordinates (a polygon's are closed), outlined `width` pixels wide or filled, and
    /// points, as circles of radius `width` pixels.
    Shapes {
        paths: Vec<GisPath>,
        points: Vec<(f64, f64)>,
        color: Value,
        width: f64,
        fill: bool,
    },
    /// `gis:paint`: a picture over a rectangle of the world (its corners `min` and `max`),
    /// its pixels row by row from the top, red, green, blue and alpha.
    Image {
        min: (f64, f64),
        max: (f64, f64),
        width: u32,
        height: u32,
        rgba: Arc<[u8]>,
    },
}

/// Which agents are alive, for code that draws from the generator while it checks.
/// Runs `$body` with `$a` bound to each member of a [`Walk`] in turn: the walk's kind is
/// matched once, before the first member, where [`World::walk_next`] matches it for each, which
/// costs a shuffled walk more than half again as much.
macro_rules! walk_each {
    ($world:expr, $walk:expr, |$a:ident| $body:block) => {
        match $walk {
            $crate::world::Walk::Patches(mut order) => {
                while let Some(p) = $world.next_patch(&mut order) {
                    let $a = $crate::value::Agent::Patch(p);
                    $body
                }
            }
            $crate::world::Walk::Turtles(mut order, packs) => {
                while let Some(w) = $world.next_turtle(&mut order, packs) {
                    let $a = $crate::value::Agent::Turtle(w);
                    $body
                }
            }
            $crate::world::Walk::Links(mut order) => {
                while let Some(k) = $world.next_link(&mut order) {
                    let $a = $crate::value::Agent::Link(k);
                    $body
                }
            }
        }
    };
}
pub(crate) use walk_each;

/// A shuffled walk over an agentset's members ([`World::walk`]), kept as the set's own
/// numbers.
#[derive(Debug, Clone)]
pub enum Walk {
    Patches(ShuffledOrder<PatchId>),
    /// The turtles with the slot each was in, and how many times the columns had been packed.
    Turtles(ShuffledOrder<(Who, u32)>, u32),
    Links(ShuffledOrder<LinkKey>),
}

impl Walk {
    /// How many members the walk started with, the dead among them.
    pub fn len(&self) -> usize {
        match self {
            Walk::Patches(order) => order.len(),
            Walk::Turtles(order, _) => order.len(),
            Walk::Links(order) => order.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct Liveness<'w> {
    turtles: &'w Turtles,
    links: &'w Links,
    found: &'w LinkFound,
}

impl Liveness<'_> {
    fn alive(&self, agent: Agent) -> bool {
        match agent {
            Agent::Observer | Agent::Patch(_) => true,
            Agent::Turtle(w) => self.turtles.slot(w).is_some(),
            Agent::Link(k) => self.links.holds(self.found, k),
        }
    }
}

/// A number no other call has given: [`World::drawing_epoch`]'s. A copy of a world gets a
/// number of its own, as what its drawing keeps goes its own way.
#[derive(Debug)]
struct DrawingEpoch(u64);

impl DrawingEpoch {
    fn fresh() -> DrawingEpoch {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        DrawingEpoch(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl Clone for DrawingEpoch {
    fn clone(&self) -> DrawingEpoch {
        DrawingEpoch::fresh()
    }
}

impl World {
    /// A new world: every global and variable 0, patches black with no label, no turtles or
    /// links, ticks not started, and the generator seeded with `seed`.
    pub fn new(topology: Topology, layout: Layout, seed: u32) -> World {
        let empty: Arc<str> = Arc::from("");
        let turtle_columns = layout.breed_columns(false);
        let link_columns = layout.breed_columns(true);
        World {
            topology,
            rng: Generator::new(seed),
            aux_rng: Generator::new(seed),
            globals: vec![Value::ZERO; layout.globals.len()],
            ticks: None,
            default_shapes: vec![None; layout.breeds.len()],
            links_directed: None,
            next_who: 0,
            dead_breed: Vec::new(),
            next_link_id: 0,
            turtles: Turtles {
                own: Vars::columns(layout.turtles_own.len(), 0),
                breed_own: Vars::columns(turtle_columns, 0),
                ..Turtles::default()
            },
            patches: Patches::new(topology.patch_count(), layout.patches_own.len(), &empty),
            patch_turtles: vec![Here::new(); topology.patch_count()].into(),
            links: Links {
                own: Vars::columns(layout.links_own.len(), 0),
                breed_own: Vars::columns(link_columns, 0),
                ..Links::default()
            },
            turtle_columns: OwnColumns::new(&layout, false),
            link_columns: OwnColumns::new(&layout, true),
            layout: Arc::new(layout),
            empty,
            default_shape: Arc::from("default"),
            drawing: None,
            drawing_epoch: DrawingEpoch::fresh(),
            drawn: 0,
            tied: false,
            patch_size: 13.0,
            unbreeded_links: 0,
            renamed_links: BTreeMap::new(),
            remade: Remade::default(),
            tables: TableIds::default(),
            arrays: ArrayIds::default(),
            link_found: LinkFound::default(),
            neighbor_table: OnceLock::new(),
        }
    }

    /// Whether to keep what turtles draw for the host to take ([`World::take_drawing`]): only
    /// a host that draws the view needs it, and it grows with every move of a pen that is down.
    pub fn record_drawing(&mut self, on: bool) {
        self.drawing = on.then(Vec::new);
        self.drawing_epoch = DrawingEpoch::fresh();
    }

    /// A number that changes whenever [`World::take_drawing`] empties what is kept or
    /// [`World::record_drawing`] starts it again, and is not another world's: a host that
    /// reads [`World::pending_drawing`] without taking it knows by it that what it has folded
    /// into a picture is still the start of what is kept.
    pub fn drawing_epoch(&self) -> u64 {
        self.drawing_epoch.0
    }

    /// Whether the drawing is being kept ([`World::record_drawing`]).
    pub fn drawing_kept(&self) -> bool {
        self.drawing.is_some()
    }

    /// What was drawn since [`World::take_drawing`] was last called, still kept.
    pub fn pending_drawing(&self) -> &[DrawEvent] {
        self.drawing.as_deref().unwrap_or_default()
    }

    /// What was drawn since the last call.
    pub fn take_drawing(&mut self) -> Vec<DrawEvent> {
        self.drawing_epoch = DrawingEpoch::fresh();
        self.drawing
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    pub(crate) fn draw(&mut self, event: DrawEvent) {
        if let Some(d) = &mut self.drawing {
            d.push(event);
            self.drawn += 1;
        }
    }

    /// How many times something was drawn while the drawing was kept: it changes when the
    /// drawing does.
    pub fn drawing_changes(&self) -> u64 {
        self.drawn
    }

    /// The line a turtle's pen draws as it moves from its place to (`x`, `y`), before that
    /// point is wrapped into the world. Steps along the heading (`ahead`) and moves to a point
    /// inside the world draw straight to it. A move to a point past a wrapping edge draws a
    /// line as long as the way there, but toward where the turtle lands by the shorter way
    /// around, or toward 270 when that is where it is (NetLogo 7.0.4, measured:
    /// `tests/pen_across_edges.rs`).
    fn pen_line(&mut self, slot: usize, x: f64, y: f64, ahead: bool) {
        if self.drawing.is_none() {
            return;
        }
        let t = &self.turtles;
        let erase = match t.pen_mode[slot] {
            PenMode::Up => return,
            PenMode::Down | PenMode::Other(_) => false,
            PenMode::Erase => true,
        };
        // A move to where the turtle is draws nothing, whatever the pen's size (NetLogo 7.0.4:
        // Pendulum's bob set back to its place and Pursuit's followers set to their corners leave
        // its drawing empty).
        if (t.xcor[slot], t.ycor[slot]) == (x, y) {
            return;
        }
        let from = (t.xcor[slot], t.ycor[slot]);
        let inside = || self.topology.wrap_x(x) == Some(x) && self.topology.wrap_y(y) == Some(y);
        let to = if ahead || inside() {
            (x, y)
        } else {
            let (dx, dy) = self.topology.towards_offsets(from, (x, y));
            let heading = crate::prims::turtles::towards_heading(dx, dy).unwrap_or(270.0);
            let (sin, cos) = crate::prims::turtles::step(heading);
            let (dx, dy) = (x - from.0, y - from.1);
            let length = (dx * dx + dy * dy).sqrt();
            (from.0 + length * sin, from.1 + length * cos)
        };
        let event = DrawEvent::Line {
            from,
            to,
            color: t.color.get(slot),
            width: t.pen_size[slot],
            erase,
        };
        self.draw(event);
    }

    /// `stamp` or `stamp-erase`: the agent's picture into the drawing layer.
    pub fn stamp(&mut self, agent: Agent, erase: bool) -> Result<(), WorldError> {
        if self.drawing.is_none() {
            return Ok(());
        }
        let event = match agent {
            Agent::Turtle(who) => {
                let s = self.live_turtle(who)?;
                let t = &self.turtles;
                DrawEvent::Stamp {
                    at: (t.xcor[s], t.ycor[s]),
                    heading: t.heading[s],
                    size: t.size[s],
                    shape: t.shape[s].clone(),
                    color: t.color.get(s),
                    erase,
                }
            }
            Agent::Link(key) => {
                let (Some(from), Some(to)) = (self.turtle_xy(key.end1), self.turtle_xy(key.end2))
                else {
                    return Ok(());
                };
                DrawEvent::LinkStamp {
                    from,
                    to,
                    color: self.get_link(key, LinkVar::Color)?,
                    thickness: match self.get_link(key, LinkVar::Thickness)? {
                        Value::Number(n) => n,
                        _ => 0.0,
                    },
                    erase,
                }
            }
            Agent::Observer | Agent::Patch(_) => return Ok(()),
        };
        self.draw(event);
        Ok(())
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The generator the model's random primitives draw from.
    pub fn rng(&mut self) -> &mut Generator {
        &mut self.rng
    }

    /// `random-seed`: starts the model's generator and the plots' ([`World::swap_generators`])
    /// from the same seed (NetLogo 7.0.4, measured: after `random-seed 1`, the first number a
    /// plot's code draws is the first the model draws, `tests/measured.rs` in the native
    /// bridge).
    pub fn seed(&mut self, seed: u32) {
        self.rng.set_seed(seed);
        self.aux_rng.set_seed(seed);
    }

    /// The generator's state as a world file keeps it ([`Generator::saved`]).
    pub fn saved_rng(&self) -> String {
        self.rng.saved()
    }

    /// Swaps the model's generator with the second one, so code run between two calls draws
    /// from the second.
    pub fn swap_generators(&mut self) {
        std::mem::swap(&mut self.rng, &mut self.aux_rng);
    }

    /// Starts the order in which `ask` and `of` visit these members
    /// ([`random::ShuffledOrder`]), passing over members that have died by the time their
    /// turn is fetched.
    pub fn shuffle_start(&mut self, members: Vec<Agent>) -> ShuffledOrder<Agent> {
        let live = Liveness {
            turtles: &self.turtles,
            links: &self.links,
            found: &self.link_found,
        };
        ShuffledOrder::new(members, &mut self.rng, |a| live.alive(a))
    }

    /// The next member of a shuffled order, after which the one after it is fetched.
    pub fn shuffle_next(&mut self, order: &mut ShuffledOrder<Agent>) -> Option<Agent> {
        let live = Liveness {
            turtles: &self.turtles,
            links: &self.links,
            found: &self.link_found,
        };
        order.next(&mut self.rng, |a| live.alive(a))
    }

    // --- The observer -------------------------------------------------------------------

    pub fn global_index(&self, name: &str) -> Option<usize> {
        self.layout.global_index(name)
    }

    pub fn global(&self, index: usize) -> &Value {
        &self.globals[index]
    }

    pub fn set_global(&mut self, index: usize, value: Value) {
        self.globals[index] = value;
    }

    /// Global `index`'s value, leaving 0 in its place until [`World::set_global`] puts one back.
    pub(crate) fn take_global(&mut self, index: usize) -> Value {
        std::mem::replace(&mut self.globals[index], Value::ZERO)
    }

    /// The tick counter; `None` until `reset-ticks`.
    pub fn ticks(&self) -> Option<f64> {
        self.ticks
    }

    pub fn reset_ticks(&mut self) {
        self.ticks = Some(0.0);
    }

    pub fn clear_ticks(&mut self) {
        self.ticks = None;
    }

    /// Sets the tick counter, as the `time` extension's schedule moves it.
    pub fn set_ticks(&mut self, ticks: f64) {
        self.ticks = Some(ticks);
    }

    /// `tick-advance n` (and `tick`, with 1).
    pub fn tick_advance(&mut self, n: f64) -> Result<(), WorldError> {
        let t = self.ticks.as_mut().ok_or(WorldError::TicksNotStarted)?;
        *t += n;
        Ok(())
    }

    /// `clear-globals`: the code's globals go back to 0; the interface's keep their values.
    pub fn clear_globals(&mut self) {
        for g in &mut self.globals[self.layout.interface_globals..] {
            *g = Value::ZERO;
        }
    }

    /// `clear-all`: globals (not the interface's), ticks, turtles, links and patches.
    pub fn clear_all(&mut self) {
        self.tables.clear();
        self.arrays.clear();
        self.clear_globals();
        self.clear_ticks();
        self.clear_turtles();
        self.clear_patches();
        self.draw(DrawEvent::Clear);
    }

    // --- The protocol's values ----------------------------------------------------------

    /// The value as the bridge would send it (PROTOCOL.md section 7): a dead turtle or link is
    /// `nobody`, an agentset is its kind and count, a link's breed is its plural name in lower
    /// case.
    pub fn to_protocol(&self, value: &Value) -> NlValue {
        match value {
            Value::Number(n) => NlValue::Number(*n),
            Value::Boolean(b) => NlValue::Boolean(*b),
            Value::String(s) => NlValue::String(s.to_string()),
            Value::List(items) => {
                NlValue::List(items.iter().map(|v| self.to_protocol(v)).collect())
            }
            Value::Nobody => NlValue::Nobody,
            Value::Turtle(w) if self.turtle_alive(*w) => NlValue::Turtle(w.0 as i64),
            Value::Link(k) if self.link_alive(*k) => {
                let k = self.current_link(*k);
                NlValue::Link {
                    ends: (k.end1.0 as i64, k.end2.0 as i64),
                    breed: self.layout.breed(k.breed).name.to_lowercase(),
                }
            }
            Value::Turtle(_) | Value::Link(_) => NlValue::Nobody,
            Value::Patch(p) => {
                let (x, y) = self.topology.patch_coords(*p);
                NlValue::Patch(i64::from(x), i64::from(y))
            }
            Value::AgentSet(set) => NlValue::AgentSet {
                kind: set.kind(),
                count: self.count(set) as u64,
            },
            // As NetLogo's bridge sends it: `(anonymous reporter: [ x -> x ])`.
            Value::Anonymous(_) => NlValue::Procedure(crate::dump::dump(self, value, false)),
            Value::Gis(g) => NlValue::Extension {
                extension: "gis".into(),
                display: g.display(),
            },
            Value::Ext(e) => NlValue::Extension {
                extension: e.kind().into(),
                display: e.display(self.ticks().unwrap_or(-1.0), |item| {
                    crate::dump::dump(self, item, true)
                }),
            },
        }
    }
}

fn read_only<const N: usize>(names: [&str; N], i: usize) -> WorldError {
    WorldError::ReadOnly {
        variable: names[i].into(),
    }
}

/// A value of the wrong type for a variable; `expected` is NetLogo's name of the type.
fn wrong(variable: &str, expected: &'static str, found: &Value) -> WorldError {
    WorldError::WrongType {
        variable: variable.into(),
        expected,
        found: found.clone(),
    }
}

fn number(variable: &str, value: &Value) -> Result<f64, WorldError> {
    value
        .as_number()
        .ok_or_else(|| wrong(variable, "number", value))
}

fn boolean(variable: &str, value: &Value) -> Result<bool, WorldError> {
    match value {
        Value::Boolean(b) => Ok(*b),
        other => Err(wrong(variable, "true/false", other)),
    }
}

fn string<'v>(variable: &str, value: &'v Value) -> Result<&'v str, WorldError> {
    match value {
        Value::String(s) => Ok(s),
        other => Err(wrong(variable, "string", other)),
    }
}

/// A color: a number, brought into 0 up to 140 as NetLogo's colors repeat every 140, or a
/// list of three or four numbers from 0 to 255 (red, green, blue and an optional alpha). The
/// messages for a list are NetLogo 7.0.4's (`tests/primitives.rs` in the native bridge).
fn color(variable: &str, value: Value) -> Result<Value, WorldError> {
    match &value {
        Value::Number(c) => Ok(Value::Number(wrapped_color(*c))),
        Value::List(items) => {
            // No vector made: this runs for every `set color [r g b]`.
            let numbers = || items.iter().filter_map(Value::as_number);
            if numbers().count() != items.len() || !(3..=4).contains(&items.len()) {
                Err(WorldError::Message(
                    "An rgb list must contain 3 or 4 numbers 0-255".into(),
                ))
            } else if numbers().any(|n| !(0.0..=255.0).contains(&n)) {
                Err(WorldError::Message("RGB values must be 0-255".into()))
            } else {
                Ok(value)
            }
        }
        other => Err(wrong(variable, "number", other)),
    }
}

/// A color given as a number, brought into 0 up to [`COLORS`].
#[inline(always)]
fn wrapped_color(c: f64) -> f64 {
    modulo(c, COLORS)
}

/// Where the numbers for colors start again from 0.
pub(crate) const COLORS: f64 = 140.0;

/// A heading brought into 0 up to 360.
fn heading(h: f64) -> f64 {
    modulo(h, 360.0)
}

/// `x` brought into 0 up to `m`. Values already in range are unchanged; others are reduced
/// twice so a small negative value can't round up to `m` itself.
#[inline(always)]
fn modulo(x: f64, m: f64) -> f64 {
    if (0.0..m).contains(&x) {
        x
    } else if (m..2.0 * m).contains(&x) {
        // Within one `m` either side, as `rt` and `lt` mostly leave a heading, the same as
        // the general case without a division: from `m` up to `2m`, `x % m` is `x - m`,
        // which is exact; from `-m` up to 0 it is `x` itself, and `x + m` rounds to at
        // most `m`, which the second remainder makes 0.
        x - m
    } else if (-m..0.0).contains(&x) {
        let r = x + m;
        if r < m { r } else { 0.0 }
    } else {
        reduced(x, m)
    }
}

/// [`modulo`] of a number far from its range.
#[cold]
#[inline(never)]
fn reduced(x: f64, m: f64) -> f64 {
    ((x % m) + m) % m
}

/// Where machine code (`closure/jit.rs`) reads and sets agents' variables in place, in bytes.
/// Every offset here is fixed by the language: a field's place in this build
/// (`offset_of!`), or a layout this file asks for by name (`repr(C)` on [`Shared`],
/// `repr(u8)` on [`Vars`]). What the standard library keeps to itself (a vector's three
/// words, the pointer inside an `Arc`) is in `closure/jit/layout.rs`.
#[cfg(feature = "jit")]
pub(crate) mod raw {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    /// From a `World` to its topology, and to its globals, a `Vec<Value>`.
    pub(crate) const TOPOLOGY: usize = offset_of!(World, topology);
    pub(crate) const GLOBALS: usize = offset_of!(World, globals);
    /// From a `World` to its patches' `pcolor`, a [`Vars`], and to their own variables, a
    /// `Vec<Vars>`.
    pub(crate) const PCOLOR: usize = offset_of!(World, patches) + offset_of!(Patches, pcolor);
    pub(crate) const PATCH_OWN: usize = offset_of!(World, patches) + offset_of!(Patches, own);
    /// From a `World` to its turtles' `color`, a [`Vars`], and to their own variables, a
    /// `Vec<Vars>`.
    pub(crate) const TURTLE_COLOR: usize = offset_of!(World, turtles) + offset_of!(Turtles, color);
    pub(crate) const TURTLE_OWN: usize = offset_of!(World, turtles) + offset_of!(Turtles, own);
    /// From a `World` to its turtles' and links' breeds' own variables, each a `Vec<Vars>`, and to
    /// the [`OwnColumns`] that say which of them an agent of a breed has.
    pub(crate) const TURTLE_BREED_OWN: usize =
        offset_of!(World, turtles) + offset_of!(Turtles, breed_own);
    pub(crate) const LINK_BREED_OWN: usize =
        offset_of!(World, links) + offset_of!(Links, breed_own);
    pub(crate) const TURTLE_COLUMNS: usize = offset_of!(World, turtle_columns);
    pub(crate) const LINK_COLUMNS: usize = offset_of!(World, link_columns);
    pub(crate) const COLUMNS_AT: usize = offset_of!(OwnColumns, at);
    pub(crate) const COLUMNS_WIDTH: usize = offset_of!(OwnColumns, width);
    pub(crate) const NO_COLUMN: u32 = OwnColumns::NONE;
    /// From a `World` to the turtles' other columns, each a [`Shared`] vector: who numbers
    /// (`u32`), whether alive (a byte), the breed (`u16`), the patch each is on (`u32`), and
    /// numbers.
    pub(crate) const WHO: usize = offset_of!(World, turtles) + offset_of!(Turtles, who);
    pub(crate) const ALIVE: usize = offset_of!(World, turtles) + offset_of!(Turtles, alive);
    pub(crate) const BREED: usize = offset_of!(World, turtles) + offset_of!(Turtles, breed);
    pub(crate) const TURTLE_PATCH: usize = offset_of!(World, turtles) + offset_of!(Turtles, patch);
    pub(crate) const HEADING: usize = offset_of!(World, turtles) + offset_of!(Turtles, heading);
    pub(crate) const XCOR: usize = offset_of!(World, turtles) + offset_of!(Turtles, xcor);
    pub(crate) const YCOR: usize = offset_of!(World, turtles) + offset_of!(Turtles, ycor);
    pub(crate) const SIZE: usize = offset_of!(World, turtles) + offset_of!(Turtles, size);
    pub(crate) const PEN_SIZE: usize = offset_of!(World, turtles) + offset_of!(Turtles, pen_size);
    /// From a `World` to the links' keys and whether each is alive, each a [`Shared`] vector,
    /// and to their own variables, a `Vec<Vars>`; and a key's size and fields.
    pub(crate) const LINK_KEY: usize = offset_of!(World, links) + offset_of!(Links, key);
    pub(crate) const LINK_ALIVE: usize = offset_of!(World, links) + offset_of!(Links, alive);
    pub(crate) const LINK_OWN: usize = offset_of!(World, links) + offset_of!(Links, own);
    pub(crate) const KEY_SIZE: usize = size_of::<LinkKey>();
    pub(crate) const KEY_END1: usize = offset_of!(LinkKey, end1);
    pub(crate) const KEY_END2: usize = offset_of!(LinkKey, end2);
    pub(crate) const KEY_BREED: usize = offset_of!(LinkKey, breed);
    const _: () = assert!(
        KEY_SIZE == 12
            && KEY_END2 == KEY_END1 + 4
            && KEY_BREED == KEY_END1 + 8
            && offset_of!(LinkKey, again) == KEY_BREED + 2
    );

    /// A [`Vars`]: its size, its tag's place and values, and from its start to the `Arc` its
    /// column is behind and to the flag that says this copy is the column's only owner.
    pub(crate) const VARS_SIZE: usize = size_of::<Vars>();
    pub(crate) const VARS_TAG: usize = 0;
    pub(crate) const VARS_NUMBERS: u8 = 0;
    const VARS_COLUMN: usize = align_of::<Column<f64>>();
    pub(crate) const VARS_PART: usize = VARS_COLUMN + offset_of!(Column<f64>, part);
    pub(crate) const VARS_ONLY: usize = VARS_COLUMN + offset_of!(Column<f64>, only);
    /// From a [`Shared`] to the `Arc` its part is behind.
    pub(crate) const SHARED_PART: usize = offset_of!(Column<f64>, part);

    // What the offsets above take for granted, checked when the engine is compiled.
    const _: () = {
        // A `repr(u8)` enum is its tag, then each kind's fields as a `repr(C)` struct after it.
        assert!(size_of::<Vars>() == VARS_COLUMN + size_of::<Column<f64>>());
        assert!(size_of::<Column<f64>>() == size_of::<Column<Value>>());
        assert!(align_of::<Column<f64>>() == align_of::<Column<Value>>());
        assert!(offset_of!(Column<f64>, part) == offset_of!(Column<Value>, part));
        assert!(offset_of!(Column<f64>, only) == offset_of!(Column<Value>, only));
        assert!(offset_of!(Column<f64>, part) == offset_of!(Column<Who>, part));
        assert!(offset_of!(Column<f64>, part) == offset_of!(Column<bool>, part));
        assert!(offset_of!(Column<f64>, part) == offset_of!(Column<PatchId>, part));
        assert!(offset_of!(Column<f64>, part) == offset_of!(Column<LinkKey>, part));
        assert!(offset_of!(Column<f64>, part) == offset_of!(Column<BreedId>, part));
        assert!(size_of::<BreedId>() == 2);
        assert!(size_of::<std::sync::atomic::AtomicBool>() == 1);
        assert!(size_of::<Who>() == 4 && size_of::<PatchId>() == 4 && size_of::<bool>() == 1);
    };

    /// The tags the language gives [`Vars`]' two kinds, in the order they are written.
    pub(crate) fn vars_tags() -> (u8, u8) {
        let tag = |v: &Vars| {
            // SAFETY: a `repr(u8)` enum starts with its tag, a byte.
            unsafe { *std::ptr::from_ref(v).cast::<u8>() }
        };
        (
            tag(&Vars::zeros(1)),
            tag(&Vars::Values(vec![Value::ZERO].into())),
        )
    }

    /// Where a vector of [`Vars`] keeps its pointer and its length.
    pub(crate) fn vec_of_vars() -> Option<(i32, i32)> {
        crate::closure::vec_words::<Vars>()
    }

    /// The word `at` bytes from a pointer.
    ///
    /// # Safety
    /// A word of memory this process can read is there.
    unsafe fn word(from: usize, at: i32) -> usize {
        // SAFETY: as the caller says.
        unsafe { ((from as *const u8).offset(at as isize) as *const usize).read_unaligned() }
    }

    impl World {
        /// Whether this world's memory is where the generator's offsets say: each column's
        /// items and length, each variable's kind and column, the globals and the edges,
        /// read by offset and compared with what the engine's own code finds. Machine code
        /// runs only after this has held once (`closure/jit/layout.rs`).
        pub(crate) fn laid_out_as(&self, lay: &crate::closure::Lay) -> bool {
            let w = std::ptr::from_ref(self) as usize;
            // SAFETY: every read is inside this world, or inside a part of it that an
            // earlier read found where the engine's own code finds it; a read that doesn't
            // match ends the check before anything is read through it.
            unsafe {
                let col = |col: crate::closure::Col, items: usize, len: usize| {
                    let part = word(w, col.part);
                    word(part, col.data) == items && word(part, col.len) == len
                };
                let vars = |at: usize, vars: &Vars| {
                    let tag = *((at + lay.vars_tag as usize) as *const u8);
                    let part = word(at, lay.vars_part);
                    let only = *((at + lay.vars_only as usize) as *const u8) != 0;
                    match vars {
                        Vars::Numbers(c) => {
                            tag == lay.vars_numbers
                                && word(part, lay.numbers) == c.as_ptr() as usize
                                && only == c.only.load(std::sync::atomic::Ordering::Relaxed)
                        }
                        Vars::Values(c) => {
                            tag != lay.vars_numbers
                                && word(part, lay.values) == c.as_ptr() as usize
                                && only == c.only.load(std::sync::atomic::Ordering::Relaxed)
                        }
                    }
                };
                let own = |pointer: i32, own: &Vec<Vars>| {
                    let items = word(w, pointer);
                    items == own.as_ptr() as usize
                        && own
                            .iter()
                            .enumerate()
                            .all(|(i, v)| vars(items + i * lay.vars_size as usize, v))
                };
                let columns = |at: i32, columns: &OwnColumns| {
                    let from = w + at as usize;
                    let items = word(from, lay.columns_at);
                    word(items, lay.columns_items) == columns.at.as_ptr() as usize
                        && word(from, lay.columns_width) == columns.width
                };
                let edge = |at: i32| *((w + at as usize) as *const i32);
                let t = &self.turtles;
                col(lay.who, t.who.as_ptr() as usize, t.who.len())
                    && col(lay.alive, t.alive.as_ptr() as usize, t.alive.len())
                    && col(lay.turtle_patch, t.patch.as_ptr() as usize, t.patch.len())
                    && col(lay.heading, t.heading.as_ptr() as usize, t.heading.len())
                    && col(lay.xcor, t.xcor.as_ptr() as usize, t.xcor.len())
                    && col(lay.ycor, t.ycor.as_ptr() as usize, t.ycor.len())
                    && col(lay.size, t.size.as_ptr() as usize, t.size.len())
                    && col(lay.pen_size, t.pen_size.as_ptr() as usize, t.pen_size.len())
                    && word(w, lay.globals) == self.globals.as_ptr() as usize
                    && vars(w + lay.pcolor as usize, &self.patches.pcolor)
                    && vars(w + lay.turtle_color as usize, &t.color)
                    && own(lay.patch_own, &self.patches.own)
                    && own(lay.turtle_own, &t.own)
                    && col(lay.breed, t.breed.as_ptr() as usize, t.breed.len())
                    && own(lay.turtle_breed_own, &t.breed_own)
                    && own(lay.link_breed_own, &self.links.breed_own)
                    && columns(lay.turtle_columns, &self.turtle_columns)
                    && columns(lay.link_columns, &self.link_columns)
                    && edge(lay.min_pxcor) == self.topology.min_pxcor
                    && edge(lay.max_pxcor) == self.topology.max_pxcor
                    && edge(lay.min_pycor) == self.topology.min_pycor
                    && edge(lay.max_pycor) == self.topology.max_pycor
                    && self.links_laid_out_as(lay)
            }
        }

        /// [`World::laid_out_as`] for the links' columns.
        fn links_laid_out_as(&self, lay: &crate::closure::Lay) -> bool {
            let w = std::ptr::from_ref(self) as usize;
            let l = &self.links;
            // SAFETY: as in `laid_out_as`.
            unsafe {
                let col = |col: crate::closure::Col, items: usize, len: usize| {
                    let part = word(w, col.part);
                    word(part, col.data) == items && word(part, col.len) == len
                };
                col(lay.link_key, l.key.as_ptr() as usize, l.key.len())
                    && col(lay.link_alive, l.alive.as_ptr() as usize, l.alive.len())
                    && word(w, lay.link_own) == l.own.as_ptr() as usize
            }
        }

        /// The slot of a living link that still has this key (not one whose breed changed),
        /// for machine code to read its variables from.
        #[inline(always)]
        pub(crate) fn link_slot_of(&self, key: LinkKey) -> Option<usize> {
            match self.resolve_link(key) {
                Some((k, slot)) if k == key => Some(slot),
                _ => None,
            }
        }

        /// The slot of a living turtle, for machine code to read its variables from.
        #[inline(always)]
        pub(crate) fn slot_of(&self, who: Who) -> Option<usize> {
            self.turtle_slot(who)
        }
    }
}

mod agentsets;
mod links;
mod patches;
mod topology;
mod turtles;

use links::{LinkFound, Links, Remade};
use patches::Patches;
use turtles::Turtles;

#[cfg(test)]
mod tests;
