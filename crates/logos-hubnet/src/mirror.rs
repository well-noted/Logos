//! The view as HubNet's clients mirror it: the world data of a `ViewUpdate` message, and the
//! bytes of an `AgentPerspectiveMessage`. A client is first sent the whole world (its size and
//! wrapping, its font size, every patch, turtle and link), then what changed since: for each
//! agent the fields that changed, a turtle or link that died as its number alone.
//!
//! The format is that of Java's `DataOutputStream` (big-endian numbers, strings in modified
//! UTF-8 after a 16-bit length): a 16-bit set of flags for what follows, then the world's
//! fields, the server's perspective, the patches, the turtles, the links and the drawing (a
//! PNG), each present when its flag is set. An agent is its number, its own 16-bit flags and
//! the fields they name. The flags, the fields' order and when each part is sent are as
//! NetLogo 7.0.4's server writes them (recorded, `crates/logos-native-bridge/tests/hubnet.rs`)
//! and as NetLogo 7.0.4's mirroring behavior shows them (facts only, no code
//! taken): that a turtle's breed number is always written, that a link's direction is written
//! with its breed, that the server's perspective, once it has changed, comes with every
//! update, and that a world of a new size is sent whole again.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::java;

// What a view update holds.
const MIN_PXCOR: u16 = 0x0001;
const MIN_PYCOR: u16 = 0x0002;
const SHAPES: u16 = 0x0004;
const FONT_SIZE: u16 = 0x0008;
const MAX_PXCOR: u16 = 0x0010;
const MAX_PYCOR: u16 = 0x0020;
const TURTLES: u16 = 0x0040;
const PATCHES: u16 = 0x0080;
const LINKS: u16 = 0x0100;
const DRAWING: u16 = 0x0200;
const WRAP_X: u16 = 0x0400;
const WRAP_Y: u16 = 0x0800;
const PERSPECTIVE: u16 = 0x1000;

// A patch's fields.
const PCOLOR: u16 = 0x01;
const PLABEL: u16 = 0x02;
const PLABEL_COLOR: u16 = 0x04;
const PXCOR: u16 = 0x08;
const PYCOR: u16 = 0x10;
const PATCH_WHOLE: u16 = 0x1F;

// A turtle's fields; its breed's number is written whatever the flags say.
const XCOR: u16 = 0x001;
const YCOR: u16 = 0x002;
const SHAPE: u16 = 0x004;
const COLOR: u16 = 0x008;
const HEADING: u16 = 0x010;
const SIZE: u16 = 0x020;
const HIDDEN: u16 = 0x040;
const LABEL: u16 = 0x080;
const LABEL_COLOR: u16 = 0x100;
const LINE_THICKNESS: u16 = 0x400;
const TURTLE_WHOLE: u16 = 0x7FF;

// A link's fields.
const ENDS: u16 = 0x0001;
const X1: u16 = 0x0002;
const Y1: u16 = 0x0004;
const X2: u16 = 0x0008;
const Y2: u16 = 0x0010;
const LINK_SHAPE: u16 = 0x0020;
const LINK_COLOR: u16 = 0x0040;
const LINK_HIDDEN: u16 = 0x0080;
const LINK_LABEL: u16 = 0x0100;
const LINK_LABEL_COLOR: u16 = 0x0200;
const THICKNESS: u16 = 0x0400;
const DESTINATION_SIZE: u16 = 0x0800;
const LINK_HEADING: u16 = 0x1000;
const LINK_SIZE: u16 = 0x2000;
/// The breed's number, and with it whether the link is directed.
const BREED: u16 = 0x4000;
const LINK_WHOLE: u16 = 0x7FFF;

/// An agent as HubNet's messages name it: its kind and number (for a patch, its place in
/// NetLogo's order of patches; for a link, its own number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Observer,
    Turtle(i64),
    Patch(i64),
    Link(i64),
}

impl Subject {
    /// The kind's number in HubNet's messages.
    pub(crate) fn kind(self) -> i32 {
        match self {
            Subject::Turtle(_) => 0,
            Subject::Patch(_) => 1,
            Subject::Link(_) => 2,
            Subject::Observer => 3,
        }
    }

    fn number(self) -> i64 {
        match self {
            Subject::Observer => 0,
            Subject::Turtle(n) | Subject::Patch(n) | Subject::Link(n) => n,
        }
    }
}

/// How a view looks at the world: from above, or riding, following or watching an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looking {
    Observe,
    Ride,
    Follow,
    Watch,
}

impl Looking {
    fn number(self) -> i32 {
        match self {
            Looking::Observe => 0,
            Looking::Ride => 1,
            Looking::Follow => 2,
            Looking::Watch => 3,
        }
    }
}

/// A view's perspective as a message carries it: the agent, how the view looks at it, the
/// radius of the spotlight or of the area followed, and whether it is the server's own
/// perspective (which a client follows until told otherwise) rather than one for the client.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Perspective {
    pub subject: Subject,
    pub looking: Looking,
    pub radius: f64,
    pub servers: bool,
}

impl Perspective {
    fn write(&self, out: &mut Data) {
        out.i64(self.subject.number());
        out.i32(self.subject.kind());
        out.i32(self.looking.number());
        out.f64(self.radius);
        out.bool(self.servers);
    }

    /// The bytes of an `AgentPerspectiveMessage`.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Data::default();
        self.write(&mut out);
        out.0
    }
}

/// A patch as a client's view shows it. Colors are Java's ARGB.
#[derive(Debug, Clone, PartialEq)]
pub struct PatchView {
    pub id: i64,
    pub pxcor: i32,
    pub pycor: i32,
    pub color: i32,
    pub label: String,
    pub label_color: i32,
}

/// A turtle as a client's view shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TurtleView {
    pub who: i64,
    pub xcor: f64,
    pub ycor: f64,
    pub shape: String,
    pub color: i32,
    pub heading: f64,
    pub size: f64,
    pub hidden: bool,
    pub label: String,
    pub label_color: i32,
    pub breed: i32,
    pub line_thickness: f64,
}

/// A link as a client's view shows it: its ends' numbers and places (the second end's place
/// as seen from the first), how it looks, its heading and length, and its breed's number.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkView {
    pub id: i64,
    pub end1: i64,
    pub end2: i64,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub shape: String,
    pub color: i32,
    pub hidden: bool,
    pub label: String,
    pub label_color: i32,
    pub thickness: f64,
    /// The size of the second end, for a directed link's arrowhead; 1 for an undirected link.
    pub destination_size: f64,
    pub heading: f64,
    pub size: f64,
    pub breed: i32,
    pub directed: bool,
}

/// The world as the clients' views show it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldView {
    pub min_pxcor: i32,
    pub min_pycor: i32,
    pub max_pxcor: i32,
    pub max_pycor: i32,
    pub font_size: i32,
    pub wrap_x: bool,
    pub wrap_y: bool,
    /// The agent the server's view watches, follows or rides, and how.
    pub looking: (Subject, Looking),
    /// Every patch, in NetLogo's order.
    pub patches: Vec<PatchView>,
    /// Every turtle, in who order.
    pub turtles: Vec<TurtleView>,
    /// Every link, in NetLogo's order of links.
    pub links: Vec<LinkView>,
    /// The drawing as a PNG, when there is one; sent with the whole world.
    pub drawing: Option<Arc<[u8]>>,
}

impl WorldView {
    /// An empty world of NetLogo's default size.
    pub fn empty() -> WorldView {
        WorldView {
            min_pxcor: -16,
            min_pycor: -16,
            max_pxcor: 16,
            max_pycor: 16,
            font_size: 10,
            wrap_x: true,
            wrap_y: true,
            looking: (Subject::Observer, Looking::Observe),
            patches: Vec::new(),
            turtles: Vec::new(),
            links: Vec::new(),
            drawing: None,
        }
    }

    fn width(&self) -> i32 {
        self.max_pxcor - self.min_pxcor + 1
    }

    /// The radius a view's spotlight has: half the world's width, less half a patch, in whole
    /// patches.
    pub fn spotlight(&self) -> f64 {
        f64::from((self.width() - 1) / 2)
    }
}

/// Java's `DataOutputStream`'s writes.
#[derive(Default)]
struct Data(Vec<u8>);

impl Data {
    fn i16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }
    /// A string as `writeUTF` writes it; Java refuses one longer than 65535 bytes, which is
    /// cut here instead.
    fn utf(&mut self, s: &str) {
        let mut data = java::modified_utf8(s);
        data.truncate(0xFFFF);
        self.i16(data.len() as u16);
        self.0.extend_from_slice(&data);
    }
}

fn patch_record(out: &mut Data, p: &PatchView, fields: u16) {
    out.i64(p.id);
    out.i16(fields);
    if fields & PXCOR != 0 {
        out.i32(p.pxcor);
    }
    if fields & PYCOR != 0 {
        out.i32(p.pycor);
    }
    if fields & PCOLOR != 0 {
        out.i32(p.color);
    }
    if fields & PLABEL != 0 {
        out.utf(&p.label);
    }
    if fields & PLABEL_COLOR != 0 {
        out.i32(p.label_color);
    }
}

fn patch_changes(was: &PatchView, now: &PatchView) -> u16 {
    let mut fields = 0;
    if was.pxcor != now.pxcor {
        fields |= PXCOR;
    }
    if was.pycor != now.pycor {
        fields |= PYCOR;
    }
    if was.color != now.color {
        fields |= PCOLOR;
    }
    if was.label != now.label {
        fields |= PLABEL;
    }
    if was.label_color != now.label_color {
        fields |= PLABEL_COLOR;
    }
    fields
}

fn turtle_record(out: &mut Data, t: &TurtleView, fields: u16) {
    out.i64(t.who);
    out.i16(fields);
    if fields & XCOR != 0 {
        out.f64(t.xcor);
    }
    if fields & YCOR != 0 {
        out.f64(t.ycor);
    }
    if fields & SHAPE != 0 {
        out.utf(&t.shape);
    }
    if fields & COLOR != 0 {
        out.i32(t.color);
    }
    if fields & HEADING != 0 {
        out.f64(t.heading);
    }
    if fields & SIZE != 0 {
        out.f64(t.size);
    }
    if fields & HIDDEN != 0 {
        out.bool(t.hidden);
    }
    if fields & LABEL != 0 {
        out.utf(&t.label);
    }
    if fields & LABEL_COLOR != 0 {
        out.i32(t.label_color);
    }
    out.i32(t.breed);
    if fields & LINE_THICKNESS != 0 {
        out.f64(t.line_thickness);
    }
}

fn turtle_changes(was: &TurtleView, now: &TurtleView) -> u16 {
    let mut fields = 0;
    for (changed, field) in [
        (was.xcor != now.xcor, XCOR),
        (was.ycor != now.ycor, YCOR),
        (was.shape != now.shape, SHAPE),
        (was.color != now.color, COLOR),
        (was.heading != now.heading, HEADING),
        (was.size != now.size, SIZE),
        (was.hidden != now.hidden, HIDDEN),
        (was.label != now.label, LABEL),
        (was.label_color != now.label_color, LABEL_COLOR),
        (was.line_thickness != now.line_thickness, LINE_THICKNESS),
    ] {
        if changed {
            fields |= field;
        }
    }
    fields
}

fn link_record(out: &mut Data, l: &LinkView, fields: u16) {
    out.i64(l.id);
    out.i16(fields);
    if fields & ENDS != 0 {
        out.i64(l.end1);
        out.i64(l.end2);
    }
    for (field, v) in [(X1, l.x1), (Y1, l.y1), (X2, l.x2), (Y2, l.y2)] {
        if fields & field != 0 {
            out.f64(v);
        }
    }
    if fields & LINK_SHAPE != 0 {
        out.utf(&l.shape);
    }
    if fields & LINK_COLOR != 0 {
        out.i32(l.color);
    }
    if fields & LINK_HIDDEN != 0 {
        out.bool(l.hidden);
    }
    if fields & LINK_LABEL != 0 {
        out.utf(&l.label);
    }
    if fields & LINK_LABEL_COLOR != 0 {
        out.i32(l.label_color);
    }
    for (field, v) in [
        (THICKNESS, l.thickness),
        (DESTINATION_SIZE, l.destination_size),
        (LINK_HEADING, l.heading),
        (LINK_SIZE, l.size),
    ] {
        if fields & field != 0 {
            out.f64(v);
        }
    }
    if fields & BREED != 0 {
        out.i32(l.breed);
        out.bool(l.directed);
    }
}

fn link_changes(was: &LinkView, now: &LinkView) -> u16 {
    let mut fields = 0;
    for (changed, field) in [
        (was.end1 != now.end1 || was.end2 != now.end2, ENDS),
        (was.x1 != now.x1, X1),
        (was.y1 != now.y1, Y1),
        (was.x2 != now.x2, X2),
        (was.y2 != now.y2, Y2),
        (was.shape != now.shape, LINK_SHAPE),
        (was.color != now.color, LINK_COLOR),
        (was.hidden != now.hidden, LINK_HIDDEN),
        (was.label != now.label, LINK_LABEL),
        (was.label_color != now.label_color, LINK_LABEL_COLOR),
        (was.thickness != now.thickness, THICKNESS),
        (
            was.destination_size != now.destination_size,
            DESTINATION_SIZE,
        ),
        (was.heading != now.heading, LINK_HEADING),
        (was.size != now.size, LINK_SIZE),
        (
            was.breed != now.breed || was.directed != now.directed,
            BREED,
        ),
    ] {
        if changed {
            fields |= field;
        }
    }
    fields
}

/// What the clients were last sent of the world, from which an update is the difference.
#[derive(Debug, Default)]
pub(crate) struct Mirror {
    /// The world's size, wrapping and font size, once sent.
    general: Option<(i32, i32, i32, i32, i32, bool, bool)>,
    /// The perspective last sent; until one is, the clients take the server's as observing.
    perspective: Option<(Subject, Looking)>,
    patches: HashMap<i64, PatchView>,
    turtles: BTreeMap<i64, TurtleView>,
    /// By number, ends and breed, as a link is known.
    links: BTreeMap<(i64, i64, i64, i32), LinkView>,
}

impl Mirror {
    /// The world data of the update that brings clients that were sent this mirror's world to
    /// `now`, or `None` when nothing changed. A world whose size changed is sent whole, as
    /// to a client that logs in ([`Mirror::whole`]).
    pub fn update(&mut self, now: &WorldView) -> Option<Vec<u8>> {
        let dimensions = (now.min_pxcor, now.min_pycor, now.max_pxcor, now.max_pycor);
        if self
            .general
            .is_some_and(|(a, b, c, d, ..)| (a, b, c, d) != dimensions)
        {
            return Some(self.whole(now));
        }
        self.difference(now, false)
    }

    /// The world data that gives a client the whole world, with its drawing; this mirror
    /// starts again from it.
    pub fn whole(&mut self, now: &WorldView) -> Vec<u8> {
        *self = Mirror::default();
        self.difference(now, true).unwrap_or_else(|| {
            let mut out = Data::default();
            out.i16(0);
            out.0
        })
    }

    fn difference(&mut self, now: &WorldView, whole: bool) -> Option<Vec<u8>> {
        let mut flags = 0u16;
        let mut head = Data::default();
        let (min_x, min_y, max_x, max_y, font, wrap_x, wrap_y) =
            self.general.unwrap_or((0, 0, 0, 0, 0, false, false));
        for (changed, flag) in [
            (min_x != now.min_pxcor, MIN_PXCOR),
            (min_y != now.min_pycor, MIN_PYCOR),
            (max_x != now.max_pxcor, MAX_PXCOR),
            (max_y != now.max_pycor, MAX_PYCOR),
            (font != now.font_size, FONT_SIZE),
            (wrap_x != now.wrap_x, WRAP_X),
            (wrap_y != now.wrap_y, WRAP_Y),
        ] {
            if changed {
                flags |= flag;
            }
        }
        for (flag, v) in [
            (MIN_PXCOR, now.min_pxcor),
            (MIN_PYCOR, now.min_pycor),
            (MAX_PXCOR, now.max_pxcor),
            (MAX_PYCOR, now.max_pycor),
        ] {
            if flags & flag != 0 {
                head.i32(v);
            }
        }
        if flags & FONT_SIZE != 0 {
            head.i32(now.font_size);
        }
        if flags & WRAP_X != 0 {
            head.bool(now.wrap_x);
        }
        if flags & WRAP_Y != 0 {
            head.bool(now.wrap_y);
        }
        self.general = Some((
            now.min_pxcor,
            now.min_pycor,
            now.max_pxcor,
            now.max_pycor,
            now.font_size,
            now.wrap_x,
            now.wrap_y,
        ));
        // Until the server's perspective first changes, the clients take it as observing;
        // from then on every update carries it.
        if self.perspective.is_some() || now.looking != (Subject::Observer, Looking::Observe) {
            flags |= PERSPECTIVE;
            Perspective {
                subject: now.looking.0,
                looking: now.looking.1,
                radius: now.spotlight(),
                servers: true,
            }
            .write(&mut head);
            self.perspective = Some(now.looking);
        }

        let mut patches = Data::default();
        let mut patch_count = 0;
        for p in &now.patches {
            let fields = match self.patches.get(&p.id) {
                None => PATCH_WHOLE,
                Some(was) => patch_changes(was, p),
            };
            if fields != 0 {
                patch_record(&mut patches, p, fields);
                patch_count += 1;
                self.patches.insert(p.id, p.clone());
            }
        }
        if patch_count > 0 {
            flags |= PATCHES;
        }

        let mut turtles = Data::default();
        let mut turtle_count = 0;
        let mut alive = BTreeMap::new();
        for t in &now.turtles {
            let fields = match self.turtles.remove(&t.who) {
                None => TURTLE_WHOLE,
                Some(was) => turtle_changes(&was, t),
            };
            if fields != 0 {
                turtle_record(&mut turtles, t, fields);
                turtle_count += 1;
            }
            alive.insert(t.who, t.clone());
        }
        for &who in self.turtles.keys() {
            turtles.i64(who);
            turtles.i16(0);
            turtles.i32(0);
            turtle_count += 1;
        }
        self.turtles = alive;
        if turtle_count > 0 {
            flags |= TURTLES;
        }

        let mut links = Data::default();
        let mut link_count = 0;
        let mut kept = BTreeMap::new();
        for l in &now.links {
            let key = (l.id, l.end1, l.end2, l.breed);
            let fields = match self.links.remove(&key) {
                None => LINK_WHOLE,
                Some(was) => link_changes(&was, l),
            };
            if fields != 0 {
                link_record(&mut links, l, fields);
                link_count += 1;
            }
            kept.insert(key, l.clone());
        }
        for &(id, ..) in self.links.keys() {
            links.i64(id);
            links.i16(0);
            link_count += 1;
        }
        self.links = kept;
        if link_count > 0 {
            flags |= LINKS;
        }

        let drawing = now.drawing.as_ref().filter(|_| whole);
        if drawing.is_some() {
            flags |= DRAWING;
        }
        if flags == 0 {
            return None;
        }
        let mut out = Data::default();
        out.i16(flags);
        out.0.extend_from_slice(&head.0);
        if flags & PATCHES != 0 {
            out.i32(patch_count);
            out.0.extend_from_slice(&patches.0);
        }
        if flags & TURTLES != 0 {
            out.i32(turtle_count);
            out.0.extend_from_slice(&turtles.0);
        }
        if flags & LINKS != 0 {
            out.i32(link_count);
            out.0.extend_from_slice(&links.0);
        }
        if let Some(png) = drawing {
            out.0.extend_from_slice(png);
        }
        Some(out.0)
    }
}

/// The shapes flag, kept for the format's completeness; the server never sets it. It tells a
/// client that the model's shapes changed, which a running model's code can't do.
const _: u16 = SHAPES;

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(id: i64, pxcor: i32, pycor: i32) -> PatchView {
        PatchView {
            id,
            pxcor,
            pycor,
            color: -16777216,
            label: String::new(),
            label_color: -1,
        }
    }

    fn turtle(who: i64) -> TurtleView {
        TurtleView {
            who,
            xcor: 0.0,
            ycor: 0.0,
            shape: "default".into(),
            color: -2674135,
            heading: 29.0,
            size: 1.0,
            hidden: false,
            label: String::new(),
            label_color: -1,
            breed: 0,
            line_thickness: 0.0,
        }
    }

    fn world() -> WorldView {
        WorldView {
            min_pxcor: -1,
            min_pycor: 0,
            max_pxcor: 0,
            max_pycor: 0,
            patches: vec![patch(0, -1, 0), patch(1, 0, 0)],
            ..WorldView::empty()
        }
    }

    #[test]
    fn the_whole_world_then_what_changed() {
        let mut mirror = Mirror::default();
        let mut now = world();
        let first = mirror.whole(&now);
        // Min pxcor, but not the other corners, which are 0 as a fresh mirror's are; the font
        // size; the wrapping; the patches.
        assert_eq!(&first[..2], &[0x0C, 0x89]);
        assert_eq!(mirror.update(&now), None);
        now.turtles.push(turtle(0));
        now.patches[1].color = -1;
        let second = mirror.update(&now).unwrap();
        assert_eq!(&second[..2], &[0x00, 0xC0]);
        // One patch: its number, its color's flag and its color.
        assert_eq!(
            &second[2..20],
            &[
                0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF
            ]
        );
        now.turtles.clear();
        let third = mirror.update(&now).unwrap();
        // A turtle that died: its number, no fields, breed 0.
        assert_eq!(
            third,
            vec![
                0, 0x40, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn the_perspective_once_changed_comes_with_every_update() {
        let mut mirror = Mirror::default();
        let mut now = world();
        mirror.whole(&now);
        now.looking = (Subject::Turtle(0), Looking::Watch);
        let watching = mirror.update(&now).unwrap();
        assert_eq!(&watching[..2], &[0x10, 0x00]);
        now.looking = (Subject::Observer, Looking::Observe);
        assert!(mirror.update(&now).is_some());
        // And again, though nothing changed.
        assert!(mirror.update(&now).is_some());
    }

    #[test]
    fn a_world_of_another_size_is_sent_whole() {
        let mut mirror = Mirror::default();
        let mut now = world();
        mirror.whole(&now);
        now.max_pycor = 1;
        now.patches.push(patch(2, -1, 1));
        let update = mirror.update(&now).unwrap();
        assert_eq!(&update[..2], &[0x0C, 0xA9]);
    }
}
