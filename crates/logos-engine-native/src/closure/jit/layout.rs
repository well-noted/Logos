//! Where machine code finds what it reads in the engine's memory, in bytes.
//!
//! Three sources, none of them a guess:
//!
//! - **The language.** A field's place in this build (`offset_of!`), and layouts asked for by
//!   name: `repr(C)` on the world's shared columns and on [`Kept`], `repr(u8)` on a column's
//!   kind (`world::raw`).
//! - **Checked when the engine is compiled.** A [`Value`] keeps the layout the compiler gives
//!   it (naming one would make every value a word larger), so its tag and its number are
//!   written here as constants and read back from real values in constant expressions: a
//!   compiler that lays a value out differently fails the build.
//! - **Measured once, from live objects.** The standard library keeps to itself the order of
//!   a vector's three words, where an `Arc` points, and the two words of a shared string.
//!   Each is found from an object whose words are known, exactly ([`vec_words`],
//!   [`arc_data`], [`str_words`]).
//!
//! [`lay`] puts them together and checks what can't be checked at compile time (the tags of
//! values that are made on the heap). When anything is not as expected it gives `None`, and
//! nothing is compiled to machine code.

use std::mem::{ManuallyDrop, offset_of, size_of};
use std::sync::{Arc, OnceLock};

use super::super::Kept;
use super::HaltFlag;
use crate::eval::{Io, Machine};
use crate::mouse::MouseFeed;
use crate::topology::Topology;
use crate::value::{AgentSet, PatchId, Value, Who};
use crate::world::raw;

/// Whether this build's processor and system are ones the generator was written and
/// checked for: 64 bits, little-endian, and x86-64, or arm64 under macOS, Linux or Windows
/// (their calling conventions are the ones the helpers are called with). Anywhere else nothing
/// is compiled to machine code.
pub(super) const SUPPORTED: bool = cfg!(all(
    target_pointer_width = "64",
    target_endian = "little",
    any(
        target_arch = "x86_64",
        all(
            target_arch = "aarch64",
            any(target_os = "macos", target_os = "linux", target_os = "windows")
        )
    )
));

/// Whether machine code is on for a model whose host doesn't say and with `LOGOS_JIT` not
/// set: on x86-64 and arm64 under Windows and Linux, where the engine's suites, the jit tests
/// and the comparison of worlds across the models library pass. Off under macOS, where it has
/// not been checked, and everywhere else.
pub(super) const ON_BY_DEFAULT: bool = cfg!(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    any(target_os = "windows", target_os = "linux")
));

/// A value's size, where its tag is (two bytes: the compiler widens it to fill what would be
/// padding), and the tag of a number, of true or false and of a string; where a number, true
/// or false, and a string's two words are.
pub(super) const VALUE: usize = 24;
pub(super) const TAG: usize = 0;
pub(super) const NUMBER: u16 = 8;
pub(super) const BOOLEAN: u16 = 9;
pub(super) const STRING: u16 = 10;
/// The tags of `nobody`, of a turtle and of a patch, and where a turtle's who number is.
pub(super) const NOBODY_TAG: u16 = tag(&NOBODY);
pub(super) const TURTLE_TAG: u16 = tag(&TURTLE);
pub(super) const PATCH_TAG: u16 = tag(&PATCH);
pub(super) const WHO: usize = {
    let turtle = &TURTLE;
    match value(turtle) {
        Value::Turtle(who) => inside(turtle, who),
        _ => panic!(),
    }
};
pub(super) const NUM: usize = 8;
pub(super) const BOOL: usize = 2;
const STR: usize = 8;

const ONE: ManuallyDrop<Value> = ManuallyDrop::new(Value::Number(1.5));
const YES: ManuallyDrop<Value> = ManuallyDrop::new(Value::Boolean(true));
const NO: ManuallyDrop<Value> = ManuallyDrop::new(Value::Boolean(false));
const NOBODY: ManuallyDrop<Value> = ManuallyDrop::new(Value::Nobody);
const TURTLE: ManuallyDrop<Value> = ManuallyDrop::new(Value::Turtle(Who(7)));
const PATCH: ManuallyDrop<Value> = ManuallyDrop::new(Value::Patch(PatchId(7)));
const SETS: [ManuallyDrop<Value>; 3] = [
    ManuallyDrop::new(Value::AgentSet(AgentSet::Turtles)),
    ManuallyDrop::new(Value::AgentSet(AgentSet::Patches)),
    ManuallyDrop::new(Value::AgentSet(AgentSet::Links)),
];

/// The byte at `at` of a value.
const fn byte(v: &ManuallyDrop<Value>, at: usize) -> u8 {
    // SAFETY: inside the value; a byte the value doesn't use stops the build here.
    unsafe { *std::ptr::from_ref(v).cast::<u8>().add(at) }
}

/// A value's tag: its two bytes, the low one first. A tag of another width stops the build:
/// a narrower one leaves the second byte unused, and a wider one puts true or false
/// elsewhere.
const fn tag(v: &ManuallyDrop<Value>) -> u16 {
    u16::from_le_bytes([byte(v, TAG), byte(v, TAG + 1)])
}

/// How far into a value a part of it is.
const fn inside<T>(v: &ManuallyDrop<Value>, part: &T) -> usize {
    // SAFETY: `part` is inside `v`.
    unsafe {
        std::ptr::from_ref(part)
            .cast::<u8>()
            .offset_from(std::ptr::from_ref(v).cast::<u8>()) as usize
    }
}

const fn value(v: &ManuallyDrop<Value>) -> &Value {
    // SAFETY: `ManuallyDrop` is its value.
    unsafe { &*std::ptr::from_ref(v).cast::<Value>() }
}

// The constants above, read back from values the compiler made.
const _: () = {
    assert!(size_of::<Value>() == VALUE);
    assert!(tag(&ONE) == NUMBER);
    assert!(tag(&YES) == BOOLEAN && tag(&NO) == BOOLEAN);
    let (one, yes) = (&ONE, &YES);
    match value(one) {
        Value::Number(x) => assert!(inside(one, x) == NUM),
        _ => panic!(),
    }
    match value(yes) {
        Value::Boolean(b) => assert!(inside(yes, b) == BOOL),
        _ => panic!(),
    }
    assert!(byte(&YES, BOOL) == 1 && byte(&NO, BOOL) == 0);
    // No other kind of value made here has a number's tag, true or false's, or a string's.
    let others = [&NOBODY, &TURTLE, &PATCH, &SETS[0], &SETS[1], &SETS[2]];
    let mut i = 0;
    while i < others.len() {
        let tag = tag(others[i]);
        assert!(tag != NUMBER && tag != BOOLEAN && tag != STRING);
        i += 1;
    }
};

/// Where a vector of `T` keeps its pointer and its length, in bytes from its start. A vector
/// is a pointer, a capacity and a length in an order the library doesn't say: one made with
/// room for 7 and a length of 3 shows which word is which.
pub(crate) fn vec_words<T>() -> Option<(i32, i32)> {
    if size_of::<Vec<T>>() != 3 * size_of::<usize>() || size_of::<T>() == 0 {
        return None;
    }
    let mut v: Vec<T> = Vec::with_capacity(7);
    let (pointer, room) = (v.as_ptr() as usize, v.capacity());
    // SAFETY: three of the items it has room for are counted, never read, and given up before
    // the vector is dropped; a vector is three words, read as words.
    let words: [usize; 3] = unsafe {
        v.set_len(3);
        let words = std::mem::transmute_copy(&v);
        v.set_len(0);
        words
    };
    let at = |want: usize| {
        let found: Vec<usize> = (0..3).filter(|i| words[*i] == want).collect();
        match found[..] {
            [i] => Some((i * size_of::<usize>()) as i32),
            _ => None,
        }
    };
    if room == 3 || pointer == 3 || pointer == room {
        return None;
    }
    at(room)?;
    Some((at(pointer)?, at(3)?))
}

/// From what an `Arc<T>` holds (a pointer) to the `T`: found from one, and only taken when it
/// is the two counts the library puts before the `T`.
pub(crate) fn arc_data<T>(a: &Arc<T>) -> Option<i32> {
    if size_of::<Arc<T>>() != size_of::<usize>() {
        return None;
    }
    // SAFETY: an `Arc` of a sized type is one pointer, read as a word.
    let held: usize = unsafe { std::mem::transmute_copy(a) };
    let data = (Arc::as_ptr(a) as usize).checked_sub(held)?;
    (data == 2 * size_of::<usize>()).then_some(data as i32)
}

/// In an `Arc<str>`: where its pointer and its length are, and from the pointer to the text.
fn str_words() -> Option<(i32, i32, i32)> {
    let text: Arc<str> = Arc::from("probes");
    if size_of::<Arc<str>>() != 2 * size_of::<usize>() {
        return None;
    }
    // SAFETY: an `Arc<str>` is two words, read as words.
    let words: [usize; 2] = unsafe { std::mem::transmute_copy(&text) };
    let (pointer, len) = match words {
        [p, 6] if p != 6 => (0, 1),
        [6, p] if p != 6 => (1, 0),
        _ => return None,
    };
    let data = (Arc::as_ptr(&text).cast::<u8>() as usize).checked_sub(words[pointer])?;
    (data == 2 * size_of::<usize>()).then_some((
        (pointer * size_of::<usize>()) as i32,
        (len * size_of::<usize>()) as i32,
        data as i32,
    ))
}

/// A column the world shares between its copies: from the world to the `Arc` it is behind,
/// and from what the `Arc` holds to the pointer of the column's items and to how many there
/// are.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Col {
    pub part: i32,
    pub data: i32,
    pub len: i32,
}

fn col<T>(at: usize) -> Option<Col> {
    let probe: Arc<Vec<T>> = Arc::new(Vec::new());
    let (pointer, len) = vec_words::<T>()?;
    let data = arc_data(&probe)?;
    Some(Col {
        part: (at + raw::SHARED_PART) as i32,
        data: data + pointer,
        len: data + len,
    })
}

/// Every offset the generator uses.
#[derive(Debug)]
pub(crate) struct Lay {
    /// In a `Machine`: the world's pointer, the slots' pointer, where the innermost call's
    /// slots begin, the walk running, the pointer to the halt flag, how many pieces of code
    /// that can't take turns it is in, and the number of the store whose procedures machine
    /// code may call directly.
    pub m_world: i32,
    pub m_slots: i32,
    pub m_base: i32,
    pub m_walk: i32,
    pub m_halt: i32,
    pub m_exclusive: i32,
    pub m_direct: i32,
    /// In a `Machine`, the pointer to its `Io`, and there in the mouse's feed whether every read
    /// gives a model with no view's values, and the count of reads.
    pub m_io: i32,
    pub mouse_still: i32,
    pub mouse_reads: i32,
    /// From a `World`: its topology's edges, the pointer of its globals, its patches'
    /// `pcolor` and the pointer of their own variables, its turtles' `color` and the pointer
    /// of their own variables (each variable a `Vars`, `vars_size` bytes).
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
    pub globals: i32,
    pub pcolor: i32,
    pub patch_own: i32,
    pub turtle_color: i32,
    pub turtle_own: i32,
    /// From a `World`: the pointers of its turtles' and links' breeds' own variables, and which
    /// of them an agent of a breed has, by breed: where the `Arc` of that table is, from what it
    /// holds to the pointer of the table's items (`u32`), and how many a breed has.
    pub turtle_breed_own: i32,
    pub link_breed_own: i32,
    pub turtle_columns: i32,
    pub link_columns: i32,
    pub columns_at: i32,
    pub columns_items: i32,
    pub columns_width: i32,
    pub vars_size: i32,
    /// In a `Vars`: its tag, what the tag is for numbers, the `Arc` its column is behind,
    /// and the flag that says this copy of the world is the column's only owner.
    pub vars_tag: i32,
    pub vars_numbers: u8,
    pub vars_part: i32,
    pub vars_only: i32,
    /// From what a column's `Arc` holds to the pointer of its numbers, and of its values.
    pub numbers: i32,
    pub values: i32,
    /// The turtles' columns that are always of one type.
    pub who: Col,
    pub alive: Col,
    pub breed: Col,
    pub turtle_patch: Col,
    pub heading: Col,
    pub xcor: Col,
    pub ycor: Col,
    pub size: Col,
    pub pen_size: Col,
    /// The links' keys and whether each is alive, and from a `World` to the pointer of their
    /// own variables; a key's size and where its fields are in it; and in a link's
    /// input ([`helpers::LinkInput`]), where its key and its slot are.
    pub link_key: Col,
    pub link_alive: Col,
    pub link_own: i32,
    pub key_size: i64,
    pub key_end1: i32,
    pub key_end2: i32,
    pub key_breed: i32,
    pub input_key: i32,
    pub input_slot: i32,
    /// In a string value: its pointer and its length, and from the pointer to its text.
    pub str_ptr: i32,
    pub str_len: i32,
    pub str_data: i32,
    /// In a [`Kept`]: the walk it was kept in, and the number's bits.
    pub kept_walk: i64,
    pub kept_bits: i64,
}

/// The layouts, or `None` when one of them is not what the generator was written for.
pub(super) fn lay() -> Option<&'static Lay> {
    static LAY: OnceLock<Option<Lay>> = OnceLock::new();
    LAY.get_or_init(|| {
        let lay = measure();
        if lay.is_none() {
            eprintln!(
                "logos: machine code is off: this build lays out the engine's memory in a \
                 way the code generator was not written for"
            );
        }
        lay
    })
    .as_ref()
}

/// Whether a machine and its world are where the offsets say, read by offset and compared
/// with what Rust finds: checked the first time any code is about to be compiled, on the
/// machine about to run it. The process makes no machine code when it doesn't hold.
pub(super) fn holds(m: &Machine<'_>) -> bool {
    static HOLDS: OnceLock<bool> = OnceLock::new();
    *HOLDS.get_or_init(|| {
        let Some(lay) = lay() else {
            return false;
        };
        let at = std::ptr::from_ref(m) as usize;
        let word = |offset: i32| {
            // SAFETY: inside the machine.
            unsafe { ((at + offset as usize) as *const usize).read_unaligned() }
        };
        let half = |offset: i32| {
            // SAFETY: inside the machine.
            unsafe { ((at + offset as usize) as *const u32).read_unaligned() }
        };
        let holds = word(lay.m_world)
            == std::ptr::from_ref::<crate::world::World>(m.world) as usize
            && word(lay.m_slots) == m.slots.as_ptr() as usize
            && word(lay.m_base) == m.base
            && word(lay.m_walk) as u64 == m.walk
            && word(lay.m_halt) == m.halt.at() as usize
            && half(lay.m_exclusive) == m.exclusive
            && word(lay.m_direct) as u64 == m.direct
            && word(lay.m_io) == std::ptr::from_ref::<Io>(m.io) as usize
            && m.world.laid_out_as(lay);
        if !holds {
            eprintln!(
                "logos: machine code is off: the engine's memory is not where the code \
                 generator's offsets say"
            );
        }
        holds
    })
}

fn measure() -> Option<Lay> {
    if !SUPPORTED || size_of::<usize>() != 8 {
        return None;
    }
    // The tags the constant checks couldn't make: values on the heap.
    let tag = |v: &Value| {
        // SAFETY: a value's tag is its first two bytes, as the checks above found for the
        // values they could make.
        unsafe {
            std::ptr::from_ref(v)
                .cast::<u8>()
                .add(TAG)
                .cast::<u16>()
                .read_unaligned()
        }
    };
    let short = Value::string("probes");
    let long = Value::string(&"long".repeat(100));
    if tag(&short) != STRING || tag(&long) != STRING {
        return None;
    }
    let others = [
        Value::list(Vec::new()),
        Value::list(vec![Value::ZERO; 40]),
        Value::Link(crate::value::LinkKey {
            end1: Who(1),
            end2: Who(2),
            breed: crate::value::BreedId::LINKS,
            again: 0,
        }),
        Value::AgentSet(AgentSet::TurtleBreed(crate::value::BreedId(3))),
        Value::AgentSet(AgentSet::LinkBreed(crate::value::BreedId(3))),
        Value::AgentSet(AgentSet::TurtleList(Arc::from(Vec::new()))),
        Value::AgentSet(AgentSet::PatchList(Arc::from(Vec::new()))),
        Value::AgentSet(AgentSet::LinkList(Arc::from(Vec::new()))),
    ];
    if others
        .iter()
        .any(|v| [NUMBER, BOOLEAN, STRING].contains(&tag(v)))
    {
        return None;
    }
    // A string's two words are where the value keeps what it holds.
    let Value::String(text) = &short else {
        return None;
    };
    if std::ptr::from_ref(text) as usize - std::ptr::from_ref(&short) as usize != STR {
        return None;
    }
    let (str_ptr, str_len, str_data) = str_words()?;
    if raw::vars_tags() != (raw::VARS_NUMBERS, 1) {
        return None;
    }
    let numbers: Arc<Vec<f64>> = Arc::new(Vec::new());
    let values: Arc<Vec<Value>> = Arc::new(Vec::new());
    let columns: Arc<Vec<u32>> = Arc::new(Vec::new());
    let topology = |field: usize| (raw::TOPOLOGY + field) as i32;
    Some(Lay {
        m_world: offset_of!(Machine<'static>, world) as i32,
        m_slots: offset_of!(Machine<'static>, slots) as i32 + vec_words::<Value>()?.0,
        m_base: offset_of!(Machine<'static>, base) as i32,
        m_walk: offset_of!(Machine<'static>, walk) as i32,
        m_halt: (offset_of!(Machine<'static>, halt) + offset_of!(HaltFlag, at)) as i32,
        m_exclusive: offset_of!(Machine<'static>, exclusive) as i32,
        m_direct: offset_of!(Machine<'static>, direct) as i32,
        m_io: offset_of!(Machine<'static>, io) as i32,
        mouse_still: (offset_of!(Io, mouse) + offset_of!(MouseFeed, still)) as i32,
        mouse_reads: (offset_of!(Io, mouse) + offset_of!(MouseFeed, reads)) as i32,
        min_pxcor: topology(offset_of!(Topology, min_pxcor)),
        max_pxcor: topology(offset_of!(Topology, max_pxcor)),
        min_pycor: topology(offset_of!(Topology, min_pycor)),
        max_pycor: topology(offset_of!(Topology, max_pycor)),
        globals: raw::GLOBALS as i32 + vec_words::<Value>()?.0,
        pcolor: raw::PCOLOR as i32,
        patch_own: raw::PATCH_OWN as i32 + raw::vec_of_vars()?.0,
        turtle_color: raw::TURTLE_COLOR as i32,
        turtle_own: raw::TURTLE_OWN as i32 + raw::vec_of_vars()?.0,
        turtle_breed_own: raw::TURTLE_BREED_OWN as i32 + raw::vec_of_vars()?.0,
        link_breed_own: raw::LINK_BREED_OWN as i32 + raw::vec_of_vars()?.0,
        turtle_columns: raw::TURTLE_COLUMNS as i32,
        link_columns: raw::LINK_COLUMNS as i32,
        columns_at: raw::COLUMNS_AT as i32,
        columns_items: arc_data(&columns)? + vec_words::<u32>()?.0,
        columns_width: raw::COLUMNS_WIDTH as i32,
        vars_size: raw::VARS_SIZE as i32,
        vars_tag: raw::VARS_TAG as i32,
        vars_numbers: raw::VARS_NUMBERS,
        vars_part: raw::VARS_PART as i32,
        vars_only: raw::VARS_ONLY as i32,
        numbers: arc_data(&numbers)? + vec_words::<f64>()?.0,
        values: arc_data(&values)? + vec_words::<Value>()?.0,
        who: col::<Who>(raw::WHO)?,
        alive: col::<bool>(raw::ALIVE)?,
        breed: col::<crate::value::BreedId>(raw::BREED)?,
        turtle_patch: col::<PatchId>(raw::TURTLE_PATCH)?,
        heading: col::<f64>(raw::HEADING)?,
        xcor: col::<f64>(raw::XCOR)?,
        ycor: col::<f64>(raw::YCOR)?,
        size: col::<f64>(raw::SIZE)?,
        pen_size: col::<f64>(raw::PEN_SIZE)?,
        link_key: col::<crate::value::LinkKey>(raw::LINK_KEY)?,
        link_alive: col::<bool>(raw::LINK_ALIVE)?,
        link_own: raw::LINK_OWN as i32 + raw::vec_of_vars()?.0,
        key_size: raw::KEY_SIZE as i64,
        key_end1: raw::KEY_END1 as i32,
        key_end2: raw::KEY_END2 as i32,
        key_breed: raw::KEY_BREED as i32,
        input_key: offset_of!(super::helpers::LinkInput, key) as i32,
        input_slot: offset_of!(super::helpers::LinkInput, slot) as i32,
        str_ptr: STR as i32 + str_ptr,
        str_len: STR as i32 + str_len,
        str_data,
        kept_walk: offset_of!(Kept, walk) as i64,
        kept_bits: offset_of!(Kept, bits) as i64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layouts are the ones the generator was written for, on every machine the tests
    /// run on.
    #[test]
    fn the_layouts_are_as_the_generator_expects() {
        if SUPPORTED {
            let lay = lay().expect("the layouts");
            assert_eq!(lay.vars_tag, 0);
            assert_eq!(lay.str_data, 16);
        }
    }

    #[test]
    fn a_vector_and_an_arc_are_measured_exactly() {
        let (pointer, len) = vec_words::<f64>().unwrap();
        let v = vec![1.0, 2.0, 3.0, 4.0];
        // SAFETY: a vector is three words.
        let words: [usize; 3] = unsafe { std::mem::transmute_copy(&v) };
        assert_eq!(words[pointer as usize / 8], v.as_ptr() as usize);
        assert_eq!(words[len as usize / 8], 4);
        let a = Arc::new(7u64);
        assert_eq!(arc_data(&a), Some(16));
    }
}
