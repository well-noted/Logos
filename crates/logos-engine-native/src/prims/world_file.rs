//! World files: `import-world` reads the comma-separated sections
//! `export-world` writes, and `export-world`, `export-plot`, `export-all-plots` and
//! `export-output` write them. What they do is NetLogo's dictionary (`import-world`,
//! `export-world`, the output section of the programming guide) and what NetLogo 7.0.4 writes
//! and reads in the files `tests/world_files.rs` in the native bridge records: its own exports,
//! a file in the form NetLogo 3.1 wrote (as Pac-Man's levels are), and its exports read back
//! and written again.
//!
//! `import-world` clears the world first, as `clear-all` clears it, so a global the file has no
//! value for is 0, and a tick counter it has no value for is not started. Then come the world's
//! size, the turtles with their who numbers and breeds, the links, the agents' variables, the
//! globals, the next who number (one past the highest when the file has none), the view's
//! perspective, the drawing, the output area, the plots and, last, the generator's state. A
//! turtle's shape the model does not have is "default"; a value NetLogo doesn't read back (an
//! anonymous procedure) leaves its variable as it was. The extensions' values are not read: a
//! table or other extension value in a variable stops the import with a message that says so.

use base64::Engine;

use super::agents::fixed_set;
use super::colors::approximate_rgb;
use super::data::ExtValue;
use super::files::Reader;
use super::lists::agent_value;
use crate::dump::{dump, java_double, java_lowercase, number};
use crate::eval::{Error, Machine, Perspective, Result};
use crate::plots::{PlotState, Point, argb};
use crate::rng::MersenneTwister;
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, PatchId, Value, Who};
use crate::world::{DrawEvent, LINK_BUILTINS, TURTLE_BUILTINS, TurtleVar, World};

/// The rows of a CSV file, each a list of fields: a field in double quotes may hold commas,
/// line breaks and doubled quotes.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                any = true;
            }
            ',' => {
                row.push(std::mem::take(&mut field));
                any = true;
            }
            '\r' => {}
            '\n' => {
                if any || !field.is_empty() {
                    row.push(std::mem::take(&mut field));
                }
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            c => {
                field.push(c);
                any = true;
            }
        }
    }
    if any || !field.is_empty() {
        row.push(field);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// A section of a world file: its first row (a table's column names) and the rows after it,
/// without the empty lines.
#[derive(Default)]
struct Section {
    names: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Section {
    /// A row's field in a column, unless it is empty.
    fn field<'r>(&self, row: &'r [String], name: &str) -> Option<&'r str> {
        let i = self
            .names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name))?;
        row.get(i).map(String::as_str).filter(|f| !f.is_empty())
    }

    /// A row's field in a column as a number.
    fn number(&self, row: &[String], name: &str) -> Option<f64> {
        self.field(row, name).and_then(|f| f.parse().ok())
    }
}

/// The sections of a world file, in the order NetLogo writes them.
const SECTIONS: &[&str] = &[
    "RANDOM STATE",
    "GLOBALS",
    "TURTLES",
    "PATCHES",
    "LINKS",
    "DRAWING",
    "OUTPUT",
    "PLOTS",
    "EXTENSIONS",
];

/// The sections of a world file, by name. A section starts at a row that is only its name;
/// the rows inside one that are a single field are a NetLogo string in quotes (a plot's or
/// pen's name, the output) or a number, but for the name of the current plot.
fn sections(text: &str) -> Vec<(String, Section)> {
    let mut out: Vec<(String, Section)> = Vec::new();
    for row in csv_rows(text) {
        if let [name] = row.as_slice()
            && SECTIONS.contains(&name.as_str())
        {
            out.push((name.clone(), Section::default()));
            continue;
        }
        let Some((_, section)) = out.last_mut() else {
            continue;
        };
        if row.is_empty() {
            continue;
        }
        if section.names.is_empty() {
            section.names = row;
        } else {
            section.rows.push(row);
        }
    }
    out
}

/// A field's value, read as `read-from-string` reads one, with agents and agentsets in
/// braces ([`braces`]). `None` for a value NetLogo doesn't read back either, such as an
/// anonymous procedure: NetLogo 7.0.4 leaves the variable as it is (0 after the clear), with
/// no error (`tests/world_files.rs` in the native bridge). A value only the native engine
/// can't read (an extension's) is an error.
fn read(world: &World, text: &str) -> Result<Option<Value>> {
    match read_all(world, text) {
        Ok(values) => Ok(values.into_iter().next()),
        Err(e)
            if e.to_string()
                .contains("is not supported by the native engine") =>
        {
            Err(e)
        }
        Err(_) => Ok(None),
    }
}

/// All the values in a text.
fn read_all(world: &World, text: &str) -> Result<Vec<Value>> {
    let mut reader = Reader { text, at: 0 };
    let mut values = Vec::new();
    while let Some(v) = reader.value_with(&|inner| braces(world, inner))? {
        values.push(v);
    }
    Ok(values)
}

/// What a world file writes in braces, as NetLogo 7.0.4 writes it: a turtle (`{dog 4}`), a
/// patch (`{patch 1 -2}`), a link (`{rope 1 4}`), a breed (`{breed cats}`), all the agents of
/// a kind (`{all-turtles}`, `{all-patches}`, `{all-links}`) or other agentsets (`{turtles 0 4
/// 5}`, `{patches [0 0] [1 -2]}`, `{links [0 3 {breed ropes}] [4 5 {breed arrows}]}`). An
/// agent the world doesn't have is `nobody`, as a dead turtle is written. `None` for text that
/// is none of these.
fn braces(world: &World, inner: &str) -> Result<Option<Value>> {
    let inner = inner.trim();
    if inner.starts_with('{') {
        return Err(Error::runtime(format!(
            "import-world: the extension value {{{inner}}} is not supported by the native engine \
             yet"
        )));
    }
    let (head, rest) = inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
    let layout = world.layout();
    let set = |s: AgentSet| Ok(Some(Value::AgentSet(s)));
    match head.to_ascii_lowercase().as_str() {
        "all-turtles" => return set(AgentSet::Turtles),
        "all-patches" => return set(AgentSet::Patches),
        "all-links" => return set(AgentSet::Links),
        "breed" => {
            let name = rest.trim();
            return match layout.breed_id(name) {
                Some(BreedId::TURTLES) => set(AgentSet::Turtles),
                Some(BreedId::LINKS) => set(AgentSet::Links),
                Some(b) if layout.breed(b).is_link => set(AgentSet::LinkBreed(b)),
                Some(b) => set(AgentSet::TurtleBreed(b)),
                None => Err(Error::runtime(format!(
                    "import-world: the model has no breed {name}"
                ))),
            };
        }
        _ => {}
    }
    let items = read_all(world, rest)?;
    let numbers: Vec<f64> = items
        .iter()
        .filter_map(|v| match v {
            Value::Number(n) => Some(*n),
            _ => None,
        })
        .collect();
    let value = match (head.to_ascii_lowercase().as_str(), numbers.as_slice()) {
        ("patch", [x, y]) => patch(world, *x, *y),
        ("turtles", _) => {
            let agents = numbers
                .iter()
                .filter_map(|n| agent(turtle(world, *n)))
                .collect();
            Value::AgentSet(fixed_set(AgentKind::Turtles, agents))
        }
        ("patches", _) => {
            let agents = items
                .iter()
                .filter_map(|p| match p {
                    Value::List(xy) => match xy.to_vec().as_slice() {
                        [Value::Number(x), Value::Number(y)] => agent(patch(world, *x, *y)),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            Value::AgentSet(fixed_set(AgentKind::Patches, agents))
        }
        ("links", _) => {
            let agents = items
                .iter()
                .filter_map(|l| match l {
                    Value::List(ends) => match ends.to_vec().as_slice() {
                        [Value::Number(a), Value::Number(b), Value::AgentSet(s)] => {
                            let breed = match s {
                                AgentSet::LinkBreed(b) => *b,
                                _ => BreedId::LINKS,
                            };
                            agent(link(world, *a, *b, breed))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            Value::AgentSet(fixed_set(AgentKind::Links, agents))
        }
        (word, numbers) => {
            let Some(b) = layout
                .breeds
                .iter()
                .position(|b| b.singular.eq_ignore_ascii_case(word))
            else {
                return Ok(None);
            };
            let breed = BreedId(b as u16);
            match (layout.breed(breed).is_link, numbers) {
                (false, [who]) => turtle(world, *who),
                (true, [a, b]) => link(world, *a, *b, breed),
                _ => return Ok(None),
            }
        }
    };
    Ok(Some(value))
}

/// A who number as a who number, if it is one.
fn who(n: f64) -> Option<Who> {
    (n >= 0.0 && n.fract() == 0.0).then_some(Who(n as u32))
}

fn turtle(world: &World, n: f64) -> Value {
    match who(n) {
        Some(w) if world.turtle_alive(w) => Value::Turtle(w),
        _ => Value::Nobody,
    }
}

fn patch(world: &World, x: f64, y: f64) -> Value {
    world
        .patch(x as i32, y as i32)
        .map_or(Value::Nobody, Value::Patch)
}

fn link(world: &World, a: f64, b: f64, breed: BreedId) -> Value {
    match (who(a), who(b)) {
        (Some(end1), Some(end2)) => {
            let key = LinkKey { end1, end2, breed };
            if world.link_alive(key) {
                Value::Link(key)
            } else {
                Value::Nobody
            }
        }
        _ => Value::Nobody,
    }
}

fn agent(value: Value) -> Option<Agent> {
    match value {
        Value::Turtle(w) => Some(Agent::Turtle(w)),
        Value::Patch(p) => Some(Agent::Patch(p)),
        Value::Link(k) => Some(Agent::Link(k)),
        _ => None,
    }
}

/// The globals a world file starts with, which are not the model's: the world's size, the
/// view's perspective, the next who number, whether `links` are directed, and the tick
/// counter.
const BUILT_IN: [&str; 9] = [
    "min-pxcor",
    "max-pxcor",
    "min-pycor",
    "max-pycor",
    "perspective",
    "subject",
    "nextIndex",
    "directed-links",
    "ticks",
];

/// An export that could not write its file, as NetLogo says it: the command, the path with the
/// system's separators, and the reason in brackets.
pub(super) fn export_error(prim: &str, path: &std::path::Path, e: &std::io::Error) -> Error {
    let shown = path
        .display()
        .to_string()
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    Error::runtime(format!("{prim}: {shown} ({})", reason(e)))
}

/// What the system says went wrong with a file, as Java says it: without Rust's
/// "(os error 2)" and the full stop at the end.
fn reason(e: &std::io::Error) -> String {
    let text = e.to_string();
    let text = text
        .rfind(" (os error")
        .map_or(text.as_str(), |i| &text[..i]);
    text.trim_end_matches('.').to_string()
}

impl Machine<'_> {
    /// `import-world`.
    pub(crate) fn import_world(&mut self, name: &str) -> Result<()> {
        let path = self.path(name);
        let bytes = logos_platform_fs::read(&path).map_err(|e| {
            // NetLogo names the file with the system's separators: "import-world:
            // C:\...\nothing-here.csv (The system cannot find the file specified)" (NetLogo
            // 7.0.4 on Windows).
            let shown = path
                .display()
                .to_string()
                .replace('/', std::path::MAIN_SEPARATOR_STR);
            Error::runtime(format!("import-world: {shown} ({})", reason(&e)))
        })?;
        self.import_world_text(&String::from_utf8_lossy(&bytes))
    }

    /// `import-world` from a world file's text (`import-a:world` gives it as text).
    pub(crate) fn import_world_text(&mut self, text: &str) -> Result<()> {
        let sections = sections(text);
        let empty = Section::default();
        let section = |name: &str| {
            sections
                .iter()
                .find(|(n, _)| n == name)
                .map_or(&empty, |(_, s)| s)
        };
        let globals = section("GLOBALS");
        let global_row: &[String] = globals.rows.first().map_or(&[], Vec::as_slice);

        // The world as `clear-all` leaves it, at the file's size.
        self.world.clear_all();
        self.io.schedule.clear();
        self.io.events.clear();
        self.io.perspective = Perspective::Observe;
        if let Some(area) = self.io.area.as_mut() {
            area.clear();
        }
        for p in &mut self.io.plots {
            p.clear();
        }
        let bounds = ["min-pxcor", "max-pxcor", "min-pycor", "max-pycor"]
            .map(|n| globals.number(global_row, n));
        if let [Some(x0), Some(x1), Some(y0), Some(y1)] = bounds
            && x0 <= 0.0
            && 0.0 <= x1
            && y0 <= 0.0
            && 0.0 <= y1
        {
            self.world
                .resize(x0 as i32, x1 as i32, y0 as i32, y1 as i32);
        }

        // The turtles, made in who order with their breeds where the file puts them.
        let turtles = section("TURTLES");
        let mut made: Vec<(Who, &[String])> = turtles
            .rows
            .iter()
            .filter_map(|row| Some((who(turtles.number(row, "who")?)?, row.as_slice())))
            .collect();
        made.sort_by_key(|(w, _)| *w);
        made.dedup_by_key(|(w, _)| *w);
        for (w, row) in &made {
            let breed = match turtles.field(row, "breed") {
                Some(f) => match read(self.world, f)? {
                    Some(Value::AgentSet(AgentSet::TurtleBreed(b))) => b,
                    _ => BreedId::TURTLES,
                },
                None => BreedId::TURTLES,
            };
            let t = self.world.topology();
            let x = t.wrap_x(turtles.number(row, "xcor").unwrap_or(0.0));
            let y = t.wrap_y(turtles.number(row, "ycor").unwrap_or(0.0));
            let (Some(x), Some(y)) = (x, y) else {
                return Err(Error::runtime(format!(
                    "import-world: turtle {} is outside the world",
                    w.0
                )));
            };
            self.world.set_next_who(u64::from(w.0));
            self.world.create_turtle(breed, Value::ZERO, 0.0, (x, y));
        }

        // The links between them. `links` are directed as the file says.
        let directed = match globals.field(global_row, "directed-links") {
            Some(f) => match read(self.world, f)? {
                Some(Value::String(s)) if &*s == "DIRECTED" => Some(true),
                Some(Value::String(s)) if &*s == "UNDIRECTED" => Some(false),
                _ => None,
            },
            None => None,
        };
        let links = section("LINKS");
        let mut keys = Vec::with_capacity(links.rows.len());
        for row in &links.rows {
            let mut ends = [None, None];
            for (end, name) in ends.iter_mut().zip(["end1", "end2"]) {
                if let Some(f) = links.field(row, name)
                    && let Some(Value::Turtle(w)) = read(self.world, f)?
                {
                    *end = Some(w);
                }
            }
            let breed = match links.field(row, "breed") {
                Some(f) => match read(self.world, f)? {
                    Some(Value::AgentSet(AgentSet::LinkBreed(b))) => b,
                    _ => BreedId::LINKS,
                },
                None => BreedId::LINKS,
            };
            let directed = if breed == BreedId::LINKS {
                directed.unwrap_or(false)
            } else {
                self.world.layout().breed(breed).directed
            };
            keys.push(match ends {
                [Some(a), Some(b)] => self.world.create_link_as_given(a, b, breed, directed)?,
                _ => None,
            });
        }
        if directed.is_some() {
            self.world.set_links_directed(directed);
        }

        // The agents' variables. A shape the model doesn't have is "default".
        for (w, row) in &made {
            let breed = self.world.turtle_breed(*w).unwrap_or(BreedId::TURTLES);
            for (name, f) in turtles.names.iter().zip(row.iter()) {
                if f.is_empty()
                    || ["who", "breed", "xcor", "ycor"]
                        .iter()
                        .any(|n| name.eq_ignore_ascii_case(n))
                {
                    continue;
                }
                let Some(var) = self.world.turtle_var(breed, name) else {
                    continue;
                };
                let Some(mut value) = read(self.world, f)? else {
                    continue;
                };
                if var == TurtleVar::Shape
                    && !matches!(&value, Value::String(s)
                        if self.io.shapes.iter().any(|n| n.eq_ignore_ascii_case(s)))
                {
                    value = Value::string("default");
                }
                self.world.set_turtle(*w, var, value)?;
            }
        }
        for (row, key) in links.rows.iter().zip(keys) {
            let Some(key) = key else {
                continue;
            };
            for (name, f) in links.names.iter().zip(row.iter()) {
                if f.is_empty()
                    || ["end1", "end2", "breed"]
                        .iter()
                        .any(|n| name.eq_ignore_ascii_case(n))
                {
                    continue;
                }
                let Some(var) = self.world.link_var(key.breed, name) else {
                    continue;
                };
                if let Some(value) = read(self.world, f)? {
                    self.world.set_link(key, var, value)?;
                }
            }
        }
        let patches = section("PATCHES");
        let vars: Vec<_> = patches
            .names
            .iter()
            .map(|n| {
                if n.eq_ignore_ascii_case("pxcor") || n.eq_ignore_ascii_case("pycor") {
                    None
                } else {
                    self.world.patch_var(n)
                }
            })
            .collect();
        for row in &patches.rows {
            let (Some(x), Some(y)) = (patches.number(row, "pxcor"), patches.number(row, "pycor"))
            else {
                continue;
            };
            let Some(id) = self.world.patch(x as i32, y as i32) else {
                continue;
            };
            for (var, f) in vars.iter().zip(row.iter()) {
                if let Some(var) = var
                    && !f.is_empty()
                    && let Some(value) = read(self.world, f)?
                {
                    self.world.set_patch(id, *var, value)?;
                }
            }
        }

        // The globals, the next who number, the tick counter and the perspective.
        for (name, f) in globals.names.iter().zip(global_row) {
            if f.is_empty() || BUILT_IN.iter().any(|n| name.eq_ignore_ascii_case(n)) {
                continue;
            }
            if let Some(i) = self.world.global_index(name)
                && let Some(value) = read(self.world, f)?
            {
                self.world.set_global(i, value);
            }
        }
        let past = made.last().map_or(0, |(w, _)| u64::from(w.0) + 1);
        let next = globals
            .number(global_row, "nextIndex")
            .map_or(past, |n| (n.max(0.0) as u64).max(past));
        self.world.set_next_who(next);
        if let Some(t) = globals.number(global_row, "ticks")
            && t >= 0.0
        {
            self.world.set_ticks(t);
        }
        let subject = match globals.field(global_row, "subject") {
            Some(f) => read(self.world, f)?.and_then(agent),
            None => None,
        };
        // NetLogo's numbers: 3 for `watch` (NetLogo 7.0.4, `tests/world_files.rs` in the
        // native bridge); 1 for `ride` and 2 for `follow`, which are not recorded.
        let perspective = globals.number(global_row, "perspective");
        self.io.perspective = match (perspective.map(|p| p as i64), subject) {
            (Some(1), Some(a)) => Perspective::Ride(a),
            (Some(2), Some(a)) => Perspective::Follow(a),
            (Some(3), Some(a)) => Perspective::Watch(a),
            _ => Perspective::Observe,
        };

        // The drawing, a picture over the whole world; the output area; the plots.
        if let Some(data) = section("DRAWING")
            .rows
            .first()
            .and_then(|r| r.first())
            .and_then(|d| d.strip_prefix("data:image/png;base64,"))
            && let Some((width, height, rgba)) = png_pixels(data)
        {
            let t = self.world.topology();
            let (min, max) = (
                (f64::from(t.min_pxcor) - 0.5, f64::from(t.min_pycor) - 0.5),
                (f64::from(t.max_pxcor) + 0.5, f64::from(t.max_pycor) + 0.5),
            );
            self.world.draw(DrawEvent::Image {
                min,
                max,
                width,
                height,
                rgba: rgba.into(),
            });
        }
        if let Some(text) = section("OUTPUT").names.first().and_then(|f| string(f))
            && let Some(area) = self.io.area.as_mut()
        {
            area.push_str(&text);
        }
        self.import_plots(section("PLOTS"));

        // Last, the generator, which nothing above draws from.
        if let Some(state) = section("RANDOM STATE").names.first() {
            let twister = MersenneTwister::from_saved(state).ok_or_else(|| {
                Error::runtime("import-world: the file's random state can't be read")
            })?;
            self.world.rng().set_twister(twister);
        }
        Ok(())
    }

    /// The PLOTS section of a world file: the current plot, then for each plot its ranges,
    /// whether it auto-plots, its legend, its pens' settings, its current pen and its points.
    /// As NetLogo 7.0.4 does, reading stops at a plot or pen the model doesn't have (a
    /// temporary pen): the plots after it keep what the clear left them (`tests/world_files.rs`
    /// in the native bridge).
    fn import_plots(&mut self, section: &Section) {
        let rows = &section.rows;
        let mut at = 0;
        let field = |row: &[String], i: usize| row.get(i).map_or("", String::as_str).to_owned();
        let num = |row: &[String], i: usize| row.get(i).and_then(|f| f.parse::<f64>().ok());
        let color = |n: f64| {
            let [r, g, b] = crate::color::rgb(n);
            argb([r, g, b, 255])
        };
        'plots: while let Some([name]) = rows.get(at).map(Vec::as_slice) {
            let Some(name) = string(name) else { break };
            let Some(plot) = self
                .io
                .plots
                .iter_mut()
                .find(|p| p.name.eq_ignore_ascii_case(&name))
            else {
                break;
            };
            let (Some(values), Some(_)) = (rows.get(at + 2), rows.get(at + 3)) else {
                break;
            };
            at += 4;
            if let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                num(values, 0),
                num(values, 1),
                num(values, 2),
                num(values, 3),
            ) {
                (plot.x_min, plot.x_max, plot.y_min, plot.y_max) = (x0, x1, y0, y1);
            }
            let auto = field(values, 4) == "true";
            (plot.auto_x, plot.auto_y) = (auto, auto);
            plot.legend = field(values, 6) == "true";
            let mut pens = Vec::new();
            for _ in 0..num(values, 7).unwrap_or(0.0) as usize {
                let Some(row) = rows.get(at) else {
                    break 'plots;
                };
                at += 1;
                let Some(i) = string(&field(row, 0)).and_then(|n| plot.pen_index(&n)) else {
                    break 'plots;
                };
                let pen = &mut plot.pens[i];
                pen.down = field(row, 1) == "true";
                pen.mode = num(row, 2).map_or(pen.mode, |m| m as i32);
                pen.interval = num(row, 3).unwrap_or(pen.interval);
                pen.color = num(row, 4).map_or(pen.color, color);
                pen.set_x(num(row, 5).unwrap_or(0.0));
                pen.points.clear();
                pens.push(i);
            }
            if let Some(i) = string(&field(values, 5)).and_then(|n| plot.pen_index(&n)) {
                plot.current_pen = Some(i);
            }
            // The pens' names and the columns' names, then the points, four columns a pen.
            at += 2;
            while let Some(row) = rows.get(at).filter(|r| r.len() > 1) {
                for (k, i) in pens.iter().enumerate() {
                    if let (Some(x), Some(y), Some(c)) =
                        (num(row, 4 * k), num(row, 4 * k + 1), num(row, 4 * k + 2))
                    {
                        plot.pens[*i].points.push(Point {
                            x,
                            y,
                            down: field(row, 4 * k + 3) == "true",
                            color: color(c),
                        });
                    }
                }
                at += 1;
            }
        }
        if let Some(current) = section.names.first() {
            self.io.current_plot = self
                .io
                .plots
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(current))
                .or(self.io.current_plot);
        }
    }
}

/// A NetLogo string in quotes, as a world file writes a plot's or pen's name and the output.
fn string(text: &str) -> Option<String> {
    let mut reader = Reader { text, at: 0 };
    match reader.value_with(&|_| Ok(None)) {
        Ok(Some(Value::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

// --- Writing ----------------------------------------------------------------------------

/// The line end NetLogo writes on this system (Java's line separator).
const NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// A CSV row as NetLogo writes one: each field in double quotes, with a quote inside doubled;
/// a field with no value (`None`) is left empty.
fn write_row(out: &mut String, fields: &[Option<String>]) {
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if let Some(f) = f {
            out.push('"');
            out.push_str(&f.replace('"', "\"\""));
            out.push('"');
        }
    }
    out.push_str(NEWLINE);
}

/// A row whose fields all have values.
fn write_fields<S: AsRef<str>>(out: &mut String, fields: &[S]) {
    let fields: Vec<Option<String>> = fields.iter().map(|f| Some(f.as_ref().to_owned())).collect();
    write_row(out, &fields);
}

/// The output area's text as NetLogo 7.0.4 writes it in `export-world` (measured as a black
/// box, `tests/world_file_output.rs`; Robby the Robot): in pieces of 10,000 characters (Java's,
/// UTF-16 units), two to a row with a comma between them, so a row holds 20,000 characters and
/// one comma that is not in the text. NetLogo can't import such a file itself.
fn output_rows(text: &str) -> Vec<String> {
    const PIECE: usize = 10_000;
    let mut pieces = vec![String::new()];
    let mut units = 0;
    for c in text.chars() {
        if units + c.len_utf16() > PIECE {
            pieces.push(String::new());
            units = 0;
        }
        units += c.len_utf16();
        pieces.last_mut().expect("a piece").push(c);
    }
    if text.is_empty() {
        return Vec::new();
    }
    pieces.chunks(2).map(|pair| pair.join(",")).collect()
}

/// Text as a NetLogo string, in quotes and with escapes.
fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A value as a world file writes it, which [`braces`] reads back: as `write` writes it, with
/// agents and agentsets in braces as NetLogo 7.0.4 writes them (`tests/world_files.rs` in the
/// native bridge). A fixed agentset lists its agents in its own order; a link's breed is
/// `{all-links}` for `links`.
fn exported(world: &World, v: &Value) -> String {
    let layout = world.layout();
    let singular = |b: BreedId| layout.breed(b).singular.to_lowercase();
    match v {
        Value::List(items) => {
            let inner: Vec<String> = items.iter().map(|i| exported(world, i)).collect();
            format!("[{}]", inner.join(" "))
        }
        Value::Turtle(w) => match world.turtle_breed(*w) {
            Some(b) => format!("{{{} {}}}", singular(b), w.0),
            None => "nobody".into(),
        },
        Value::Patch(p) => {
            let (x, y) = world.topology().patch_coords(*p);
            format!("{{patch {x} {y}}}")
        }
        Value::Link(k) if world.link_alive(*k) => {
            format!("{{{} {} {}}}", singular(k.breed), k.end1.0, k.end2.0)
        }
        Value::Link(_) => "nobody".into(),
        Value::AgentSet(set) => {
            let breed = |b: BreedId| match b {
                BreedId::LINKS => "{all-links}".to_owned(),
                b => format!("{{breed {}}}", java_lowercase(&layout.breed(b).name)),
            };
            match set {
                AgentSet::Turtles => "{all-turtles}".into(),
                AgentSet::Patches => "{all-patches}".into(),
                AgentSet::Links => "{all-links}".into(),
                AgentSet::TurtleBreed(b) | AgentSet::LinkBreed(b) => breed(*b),
                _ => {
                    let kind = match set.kind() {
                        AgentKind::Patches => "patches",
                        AgentKind::Links => "links",
                        _ => "turtles",
                    };
                    let mut text = format!("{{{kind}");
                    for a in world.members(set) {
                        text.push(' ');
                        text.push_str(&match a {
                            Agent::Turtle(w) => w.0.to_string(),
                            Agent::Patch(p) => {
                                let (x, y) = world.topology().patch_coords(p);
                                format!("[{x} {y}]")
                            }
                            Agent::Link(k) => {
                                format!("[{} {} {}]", k.end1.0, k.end2.0, breed(k.breed))
                            }
                            Agent::Observer => String::new(),
                        });
                    }
                    text.push('}');
                    text
                }
            }
        }
        // A table by its number; its contents go into the EXTENSIONS section.
        Value::Ext(e) if matches!(&**e, ExtValue::Table(_)) => {
            let ExtValue::Table(t) = &**e else {
                unreachable!()
            };
            format!("{{{{table: {}}}}}", super::data::lock(t).id())
        }
        // An array by its number; its contents go into the EXTENSIONS section.
        Value::Ext(e) if matches!(&**e, ExtValue::Array(_)) => match world.arrays.id_of(e) {
            Some(id) => format!("{{{{array: {id}}}}}"),
            None => dump(world, v, true),
        },
        other => dump(world, other, true),
    }
}

/// The EXTENSIONS section's table block, as NetLogo 7.0.4's table extension writes it: the
/// name, then each table as `{{table: N: [[key value] ...]}}` in [`crate::world::TableIds`]'s
/// order, then a blank row; nothing at all without a table.
fn write_tables(o: &mut String, world: &World) {
    let tables = world.tables.living();
    if tables.is_empty() {
        return;
    }
    write_fields(o, &["table"]);
    for t in tables {
        let ExtValue::Table(t) = &*t else { continue };
        // The entries are copied first: a table that holds itself must not wait for its own lock.
        let (id, entries) = {
            let t = super::data::lock(t);
            (t.id(), t.entries().to_vec())
        };
        let pairs: Vec<String> = entries
            .iter()
            .map(|(k, v)| format!("[{} {}]", exported(world, k), exported(world, v)))
            .collect();
        write_fields(o, &[format!("{{{{table: {id}: [{}]}}}}", pairs.join(" "))]);
    }
    o.push_str(NEWLINE);
}

/// The EXTENSIONS section's array block, as NetLogo 7.0.4's array extension writes it: the
/// name, then each array as `{{array: N: item item ...}}` (an empty one as `{{array: N: }}`),
/// then a blank row; nothing at all without an array. The order of the arrays is
/// [`crate::world::ArrayIds`]'s.
fn write_arrays(o: &mut String, world: &World) {
    let arrays = world.arrays.living();
    if arrays.is_empty() {
        return;
    }
    write_fields(o, &["array"]);
    for (id, a) in arrays {
        let ExtValue::Array(items) = &*a else {
            continue;
        };
        let items: Vec<String> = super::data::lock(items)
            .iter()
            .map(|v| exported(world, v))
            .collect();
        write_fields(o, &[format!("{{{{array: {id}: {}}}}}", items.join(" "))]);
    }
    o.push_str(NEWLINE);
}

/// The color number nearest to a plot color (ARGB), as NetLogo writes plot colors.
fn color_number(argb: u32) -> f64 {
    let [_, r, g, b] = argb.to_be_bytes();
    approximate_rgb([f64::from(r), f64::from(g), f64::from(b)])
}

/// A plot as `export-plot` writes it, and `export-all-plots` and `export-world` each plot
/// (NetLogo 7.0.4, `tests/world_files.rs` in the native bridge): its name; its ranges, whether
/// it auto-plots (only when it does along both axes), its current pen, its legend and its
/// number of pens; each pen's name, whether it is down, its mode, interval, color and the x of
/// its last point; then the points, side by side, four columns to a pen.
fn write_plot(out: &mut String, plot: &PlotState) {
    write_fields(out, &[quoted(&plot.name)]);
    write_fields(
        out,
        &[
            "x min",
            "x max",
            "y min",
            "y max",
            "autoplot?",
            "current pen",
            "legend open?",
            "number of pens",
        ],
    );
    let current = plot
        .current_pen
        .and_then(|i| plot.pens.get(i))
        .map_or("", |p| p.name.as_str());
    write_fields(
        out,
        &[
            number(plot.x_min),
            number(plot.x_max),
            number(plot.y_min),
            number(plot.y_max),
            (plot.auto_x && plot.auto_y).to_string(),
            quoted(current),
            plot.legend.to_string(),
            plot.pens.len().to_string(),
        ],
    );
    out.push_str(NEWLINE);
    write_fields(
        out,
        &["pen name", "pen down?", "mode", "interval", "color", "x"],
    );
    for pen in &plot.pens {
        write_fields(
            out,
            &[
                quoted(&pen.name),
                pen.down.to_string(),
                pen.mode.to_string(),
                number(pen.interval),
                number(color_number(pen.color)),
                number(pen.x()),
            ],
        );
    }
    out.push_str(NEWLINE);
    let mut names = Vec::new();
    for (i, pen) in plot.pens.iter().enumerate() {
        if i > 0 {
            names.extend([None, None, None]);
        }
        names.push(Some(quoted(&pen.name)));
    }
    write_row(out, &names);
    let columns: Vec<&str> = plot
        .pens
        .iter()
        .flat_map(|_| ["x", "y", "color", "pen down?"])
        .collect();
    write_fields(out, &columns);
    let rows = plot.pens.iter().map(|p| p.points.len()).max().unwrap_or(0);
    for r in 0..rows {
        let mut row = Vec::with_capacity(4 * plot.pens.len());
        for pen in &plot.pens {
            match pen.points.get(r) {
                Some(p) => row.extend([
                    Some(number(p.x)),
                    Some(number(p.y)),
                    Some(number(color_number(p.color))),
                    Some(p.down.to_string()),
                ]),
                None => row.extend([None, None, None, None]),
            }
        }
        write_row(out, &row);
    }
}

/// The columns of agents of a kind in a world file: the built-in variables, those every agent
/// of the kind owns, then each breed's own in the order the breeds are declared (a name two
/// breeds own is one column).
fn columns(world: &World, builtins: &[&str], own: &[String], links: bool) -> Vec<(String, String)> {
    // Each column's name as the file writes it, and as the world looks it up.
    let mut names: Vec<(String, String)> = builtins
        .iter()
        .map(|b| (java_lowercase(b), (*b).to_owned()))
        .chain(own.iter().map(|v| (java_lowercase(v), v.clone())))
        .collect();
    for b in world.layout().breeds.iter().filter(|b| b.is_link == links) {
        for v in &b.owns {
            let header = java_lowercase(v);
            if !names.iter().any(|(h, _)| *h == header) {
                names.push((header, v.clone()));
            }
        }
    }
    names
}

/// The date and time as NetLogo writes them in an exported file: "10/27/2026 05:22:35:203
/// -0700".
fn now() -> String {
    crate::platform::local_now()
        .format("%m/%d/%Y %H:%M:%S:%3f %z")
        .to_string()
}

impl Machine<'_> {
    /// The three lines an exported file starts with and the empty line after them: what it is,
    /// with NetLogo's version, the model's file name ("null" without one) and the date and
    /// time.
    fn export_header(&self, out: &mut String, what: &str) {
        write_fields(out, &[format!("{what} data (NetLogo 7.0.4)")]);
        write_fields(out, &[self.io.file_name.as_deref().unwrap_or("null")]);
        write_fields(out, &[now()]);
        out.push_str(NEWLINE);
    }

    /// Writes an exported file, with NetLogo's message when it can't: "export-world: C:\...
    /// (The system cannot find the path specified)".
    fn write_export(&self, prim: &str, name: &str, text: &str) -> Result<()> {
        // No name: `export-output` says so in words; the plot exports name themselves and stop
        // (NetLogo 7.0.4, recorded).
        if name.is_empty() {
            return Err(Error::runtime(match prim {
                "export-output" => "Can't export to empty pathname.".to_owned(),
                other => format!("{other}: "),
            }));
        }
        let path = self.path(name);
        // `export-output` of a file that can't be written is no error in NetLogo's run.
        if prim == "export-output" {
            let _ = std::fs::write(&path, text);
            return Ok(());
        }
        std::fs::write(&path, text).map_err(|e| export_error(prim, &path, &e))
    }

    /// The world as `export-world` writes it (NetLogo 7.0.4, `tests/world_files.rs` in the
    /// native bridge): the generator's state, the globals (the world's size, the view's
    /// perspective, the next who number, whether `links` are directed and the tick counter,
    /// -1 before `reset-ticks`, then the model's in alphabetical order), the turtles in who
    /// order, the patches, the links in order of their ends, the drawing when the host has one
    /// ([`crate::Model::set_drawing_exporter`]), the output area when the model has one, the
    /// plots and the extensions' section, empty.
    pub(crate) fn world_file(&mut self) -> String {
        let mut out = String::new();
        self.export_header(&mut out, "export-world");
        let world: &World = self.world;
        let o = &mut out;
        write_fields(o, &["RANDOM STATE"]);
        write_fields(o, &[world.saved_rng()]);
        o.push_str(NEWLINE);

        write_fields(o, &["GLOBALS"]);
        let t = world.topology();
        let (perspective, subject) = match self.io.perspective {
            Perspective::Observe => (0, None),
            Perspective::Ride(a) => (1, Some(a)),
            Perspective::Follow(a) => (2, Some(a)),
            Perspective::Watch(a) => (3, Some(a)),
        };
        let subject =
            subject.map_or_else(|| "nobody".to_owned(), |a| exported(world, &agent_value(a)));
        let directed = match world.links_directed() {
            None => "NEITHER",
            Some(true) => "DIRECTED",
            Some(false) => "UNDIRECTED",
        };
        let mut names: Vec<String> = BUILT_IN.iter().map(|n| (*n).to_owned()).collect();
        let mut values = vec![
            t.min_pxcor.to_string(),
            t.max_pxcor.to_string(),
            t.min_pycor.to_string(),
            t.max_pycor.to_string(),
            perspective.to_string(),
            subject,
            world.next_who().to_string(),
            quoted(directed),
            number(world.ticks().unwrap_or(-1.0)),
        ];
        let mut globals: Vec<(String, usize)> = world
            .layout()
            .globals
            .iter()
            .enumerate()
            .map(|(i, g)| (java_lowercase(g), i))
            .collect();
        globals.sort();
        for (name, i) in globals {
            names.push(name);
            values.push(exported(world, world.global(i)));
        }
        write_fields(o, &names);
        write_fields(o, &values);
        o.push_str(NEWLINE);

        write_fields(o, &["TURTLES"]);
        let layout = world.layout();
        let names = columns(world, &TURTLE_BUILTINS, &layout.turtles_own, false);
        write_fields(
            o,
            &names.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>(),
        );
        for a in world.members(&AgentSet::Turtles) {
            let Agent::Turtle(w) = a else { continue };
            let breed = world.turtle_breed(w).unwrap_or(BreedId::TURTLES);
            let row: Vec<Option<String>> = names
                .iter()
                .map(|(_, n)| {
                    let v = world.turtle_var(breed, n)?;
                    Some(exported(world, &world.get_turtle(w, v).ok()?))
                })
                .collect();
            write_row(o, &row);
        }
        o.push_str(NEWLINE);

        write_fields(o, &["PATCHES"]);
        let names: Vec<String> = world
            .patch_var_names()
            .iter()
            .map(|n| (*n).to_owned())
            .collect();
        write_fields(
            o,
            &names.iter().map(|n| java_lowercase(n)).collect::<Vec<_>>(),
        );
        let vars: Vec<_> = names.iter().filter_map(|n| world.patch_var(n)).collect();
        for i in 0..world.patch_count() {
            let id = PatchId(i as u32);
            let row: Vec<String> = vars
                .iter()
                .map(|v| exported(world, &world.get_patch(id, *v)))
                .collect();
            write_fields(o, &row);
        }
        o.push_str(NEWLINE);

        write_fields(o, &["LINKS"]);
        let names = columns(world, &LINK_BUILTINS, &layout.links_own, true);
        write_fields(
            o,
            &names.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>(),
        );
        for a in world.members(&AgentSet::Links) {
            let Agent::Link(k) = a else { continue };
            let row: Vec<Option<String>> = names
                .iter()
                .map(|(_, n)| {
                    let v = world.link_var(k.breed, n)?;
                    Some(exported(world, &world.get_link(k, v).ok()?))
                })
                .collect();
            write_row(o, &row);
        }
        o.push_str(NEWLINE);

        // The drawing: the view's patch size, then the picture as a PNG.
        if let Some(exporter) = self.io.drawing_exporter.as_mut()
            && let Some((width, height, rgba)) = (exporter.0)(world)
        {
            write_fields(o, &["DRAWING"]);
            write_fields(o, &[java_double(world.patch_size())]);
            write_fields(
                o,
                &[format!(
                    "data:image/png;base64,{}",
                    png_base64(width, height, &rgba)
                )],
            );
        }
        o.push_str(NEWLINE);

        // An empty area, never written to or cleared, is the heading alone (NetLogo 7.0.4,
        // measured: `tests/world_file_output.rs`).
        if let Some(area) = &self.io.area {
            write_fields(o, &["OUTPUT"]);
            for row in output_rows(area) {
                write_fields(o, &[quoted(&row)]);
            }
        }

        write_fields(o, &["PLOTS"]);
        let current = self
            .io
            .current_plot
            .and_then(|i| self.io.plots.get(i))
            .map_or("", |p| p.name.as_str());
        write_fields(o, &[current]);
        for plot in &self.io.plots {
            write_plot(o, plot);
            o.push_str(NEWLINE);
        }
        write_fields(o, &["EXTENSIONS"]);
        o.push_str(NEWLINE);
        // Each extension's block in the order the model's `extensions` names them (NetLogo
        // 7.0.4, measured: `tests/world_file_arrays.rs`).
        let place = |name: &str| {
            self.io
                .snippets
                .as_ref()
                .and_then(|s| s.extension_place(name))
        };
        if place("array") < place("table") {
            write_arrays(o, self.world);
            write_tables(o, self.world);
        } else {
            write_tables(o, self.world);
            write_arrays(o, self.world);
        }
        out
    }

    /// `export-world`.
    pub(crate) fn export_world(&mut self, name: &str) -> Result<()> {
        let text = self.world_file();
        if let Some(e) = super::data::stack_overflow() {
            return Err(e);
        }
        self.write_export("export-world", name, &text)
    }

    /// `export-plot` (one plot) and `export-all-plots` (`None`): the header, an empty "MODEL
    /// SETTINGS" section as NetLogo 7.0.4 writes it without its window, then the plots.
    pub(crate) fn export_plots(&mut self, plot: Option<&str>, name: &str) -> Result<()> {
        let (prim, what) = match plot {
            Some(_) => ("export-plot", "export-plot"),
            None => ("export-all-plots", "export-plots"),
        };
        let plots: Vec<&PlotState> = match plot {
            Some(p) => vec![
                self.io
                    .plots
                    .iter()
                    .find(|q| q.name.eq_ignore_ascii_case(p))
                    .ok_or_else(|| Error::runtime(format!("no such plot: \"{p}\"")))?,
            ],
            None => self.io.plots.iter().collect(),
        };
        let mut out = String::new();
        self.export_header(&mut out, what);
        write_fields(&mut out, &["MODEL SETTINGS"]);
        let settings: Vec<(String, String)> = self
            .io
            .model_settings
            .iter()
            .filter_map(|n| {
                let i = self.world.global_index(n)?;
                Some((n.clone(), dump(self.world, self.world.global(i), false)))
            })
            .collect();
        if settings.is_empty() {
            for _ in 0..3 {
                out.push_str(NEWLINE);
            }
        } else {
            write_fields(
                &mut out,
                &settings.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
            );
            write_fields(
                &mut out,
                &settings.iter().map(|s| s.1.as_str()).collect::<Vec<_>>(),
            );
            out.push_str(NEWLINE);
        }
        for p in plots {
            write_plot(&mut out, p);
        }
        self.write_export(prim, name, &out)
    }

    /// `export-output`: the output area's text, or without one, all the text printed since
    /// `clear-all`, with the system's line ends.
    pub(crate) fn export_output(&mut self, name: &str) -> Result<()> {
        let text = self.io.area.as_deref().unwrap_or(&self.io.output);
        let text = text.replace('\n', NEWLINE);
        self.write_export("export-output", name, &text)
    }
}

/// RGBA pixels as a PNG, in base 64.
fn png_base64(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if let Ok(mut writer) = encoder.write_header() {
            let _ = writer.write_image_data(rgba);
        }
    }
    base64::engine::general_purpose::STANDARD.encode(png)
}

/// A PNG in base 64 (a world file's drawing, after "data:image/png;base64,") as its width,
/// height and RGBA pixels.
fn png_pixels(data: &str) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let pixels = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|[v, a]| [*v, *v, *v, *a])
            .collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((info.width, info.height, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Draws;

    #[test]
    fn csv_fields_keep_commas_quotes_and_empty_fields() {
        let rows = csv_rows("\"a\",\"b,c\",\"\"\"d\"\"\"\r\n\"1\",,\n\n\"x\"");
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), "b,c".into(), "\"d\"".into()],
                vec!["1".into(), "".into(), "".into()],
                vec![],
                vec!["x".into()],
            ]
        );
    }

    #[test]
    fn sections_leave_out_empty_lines_but_not_empty_fields() {
        let text = "\"export-world data\"\n\n\"GLOBALS\"\n\"a\",\"b\"\n\"1\",\"2\"\n\n\
                    \"OUTPUT\"\n\"\"\"TURTLES\"\"\"\n\"PLOTS\"\n\"\"\n\"EXTENSIONS\"\n\n";
        let sections = sections(text);
        let names: Vec<&str> = sections.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["GLOBALS", "OUTPUT", "PLOTS", "EXTENSIONS"]);
        assert_eq!(sections[0].1.names, ["a", "b"]);
        assert_eq!(sections[0].1.rows, [["1", "2"]]);
        assert_eq!(sections[1].1.names, ["\"TURTLES\""]);
        assert_eq!(sections[2].1.names, [""]);
    }

    #[test]
    fn a_saved_generator_reads_back_the_same() {
        let mut twister = MersenneTwister::new(7);
        for _ in 0..1000 {
            twister.next_u32();
        }
        twister.next_gaussian();
        let saved = twister.saved();
        let mut back = MersenneTwister::from_saved(&saved).expect("its own state");
        assert_eq!(back.saved(), saved);
        assert_eq!(
            back.next_gaussian().to_bits(),
            twister.next_gaussian().to_bits()
        );
        assert_eq!(back.next_u32(), twister.next_u32());
    }
}
