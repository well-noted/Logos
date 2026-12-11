//! Whether the native engine leaves exactly the world NetLogo 7.0.4 leaves, model by model:
//! the same model, seed and steps must give the same `export-world` file after setup and after
//! every go step, bit for bit (`docs/equality-sweep.md`, the `equality` example).
//!
//! Each side's world file is made comparable the same way ([`comparable`]) and hashed
//! ([`hash`]). What is changed is only what is not the world's state, each named in
//! [`NORMALIZATIONS`]; everything else, every number as it is written, is compared as it is.
//! Where two worlds differ, [`first_difference`] names the first section and line that does.
//!
//! NetLogo is driven only as a black box, through the bridge ([`netlogo_worlds`]): opened,
//! seeded and set up as the speed tool sets it up ([`crate::speed::time_netlogo`]), then its go
//! button pressed one step at a time, with `export-world` after setup and after each step.

use std::path::Path;
use std::time::{Duration, Instant};

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::WorkspaceId;
use serde::{Deserialize, Serialize};

use crate::coverage::{SEED, SETUP_PRESSES};

pub use crate::world_hash::{Hashes, NORMALIZATIONS, comparable, hash, without_date};
use crate::world_hash::{PNG, cells, drawing};

/// The sections of a world file, in the order NetLogo 7.0.4 writes them. Only these names
/// start a section: a plot or pen named in capitals inside `PLOTS`, or an extension's own
/// heading inside `EXTENSIONS`, stays in its section.
const SECTIONS: [&str; 9] = [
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

/// A comparable world split into its sections: each one's name, the number of its first line
/// (1 is the file's first) and its lines, its name's line first. The lines before the first
/// section are `HEADER`.
fn sections(text: &str) -> Vec<(String, usize, Vec<&str>)> {
    let mut out: Vec<(String, usize, Vec<&str>)> = vec![("HEADER".into(), 1, Vec::new())];
    for (i, line) in text.split('\n').enumerate() {
        let name = line.strip_prefix('"').and_then(|l| l.strip_suffix('"'));
        if let Some(name) = name
            && SECTIONS.contains(&name)
        {
            out.push((name.to_owned(), i + 1, Vec::new()));
        }
        if let Some(last) = out.last_mut() {
            last.2.push(line);
        }
    }
    out
}

/// Where two comparable worlds differ first, and up to three more sections that do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Difference {
    /// The first section that differs (`TURTLES`, `PLOTS`, ...).
    pub section: String,
    /// Its first differing line, counted in the comparable text (1 is the first line).
    pub line: usize,
    /// The first differing cell of each section that differs, NetLogo's value first.
    pub detail: String,
    /// Whether only the drawing differs; then the share of its pixels that do.
    pub drawing_only: Option<f64>,
}

/// The first difference between NetLogo's world file and the native engine's, both as written
/// ([`without_date`] or whole); `None` when their comparable forms are the same.
pub fn first_difference(netlogo: &str, native: &str) -> Option<Difference> {
    let (a, b) = (comparable(netlogo), comparable(native));
    if a == b {
        return None;
    }
    let (sa, sb) = (sections(&a), sections(&b));
    // Each difference: NetLogo's line number where it is (or where the section would be), the
    // section, and what it is.
    let mut found: Vec<(usize, String, String)> = Vec::new();
    for (name, at, lines) in &sa {
        let Some((_, at_b, other)) = sb.iter().find(|(n, ..)| n == name) else {
            found.push((
                *at,
                name.clone(),
                format!("{name}: NetLogo's file has this section, the native engine's has none"),
            ));
            continue;
        };
        if lines == other {
            continue;
        }
        if name == "RANDOM STATE" {
            // The state is on the line after the section's name.
            found.push((
                *at + 1,
                name.clone(),
                format!(
                    "RANDOM STATE, line {}: the generators' states differ",
                    at + 1
                ),
            ));
            continue;
        }
        let i = (0..lines.len().max(other.len()))
            .find(|&i| lines.get(i) != other.get(i))
            .unwrap_or(0);
        let line = at + i;
        let text = match (lines.get(i), other.get(i)) {
            (Some(x), Some(y)) => {
                let (cx, cy) = (cells(x), cells(y));
                if cx.len() != cy.len() {
                    format!(
                        "{name}, line {line}: a row of {} cells in NetLogo's file, of {} in the native engine's (its line {})",
                        cx.len(),
                        cy.len(),
                        at_b + i
                    )
                } else {
                    let j = (0..cx.len()).find(|&j| cx[j] != cy[j]).unwrap_or(0);
                    // The column's name: the row of names nearest above, in the section's
                    // tables (agents, globals, plot pens).
                    let header = (1..i).rev().map(|k| cells(lines[k])).find(|h| {
                        h.len() == cx.len()
                            && h.iter().all(|c| !c.is_empty() && c.parse::<f64>().is_err())
                    });
                    let column = match header {
                        Some(h) if h != cx => short(&h[j], 40),
                        _ => format!("column {}", j + 1),
                    };
                    let who: Vec<String> = cx.iter().take(3).map(|c| short(c, 20)).collect();
                    format!(
                        "{name}, line {line}, row [{}], {column}: NetLogo {:?}, native {:?}",
                        who.join(", "),
                        short(&cx[j], 80),
                        short(&cy[j], 80)
                    )
                }
            }
            (Some(_), None) => format!(
                "{name}: NetLogo's section has {} lines, the native engine's {} (NetLogo's line {line} on are missing)",
                lines.len(),
                other.len()
            ),
            (None, _) => format!(
                "{name}: NetLogo's section has {} lines, the native engine's {} (the native engine's line {} on are extra)",
                lines.len(),
                other.len(),
                at_b + i
            ),
        };
        found.push((line, name.clone(), text));
    }
    for (name, at, _) in &sb {
        if !sa.iter().any(|(n, ..)| n == name) {
            // Where NetLogo's file would have it: before the next section it does have.
            let next = SECTIONS
                .iter()
                .skip_while(|s| **s != name.as_str())
                .find_map(|s| sa.iter().find(|(n, ..)| n == s).map(|(_, l, _)| *l))
                .unwrap_or(a.split('\n').count());
            found.push((
                next,
                name.clone(),
                format!(
                    "{name}: the native engine's file has this section (its line {at}), NetLogo's has none"
                ),
            ));
        }
    }
    found.sort_by_key(|(line, ..)| *line);
    let (line, section) = found
        .first()
        .map(|(l, s, _)| (*l, s.clone()))
        .unwrap_or((0, "?".into()));
    let drawing_only = (found.len() == 1
        && section == "DRAWING"
        && sb.iter().any(|(n, ..)| n == "DRAWING")
        && sa.iter().any(|(n, ..)| n == "DRAWING"))
    .then(|| drawing_share(netlogo, native))
    .flatten();
    let detail: Vec<String> = found.into_iter().take(4).map(|(.., t)| t).collect();
    Some(Difference {
        section,
        line,
        detail: detail.join("; "),
        drawing_only,
    })
}

fn short(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(n).collect();
        s.push('…');
        s
    }
}

/// The share of the drawings' pixels that differ at all, when they are the same size.
fn drawing_share(a: &str, b: &str) -> Option<f64> {
    let find = |t: &str| t.lines().find(|l| l.starts_with(PNG)).and_then(drawing);
    let ((aw, ah, ap), (bw, bh, bp)) = (find(a)?, find(b)?);
    if (aw, ah) != (bw, bh) || aw * ah == 0 {
        return None;
    }
    let differ = ap
        .chunks(4)
        .zip(bp.chunks(4))
        .filter(|(x, y)| x != y)
        .count();
    Some(differ as f64 / f64::from(aw * ah))
}

/// What a model run with no window lacks beside the app, for its world file to be the app's
/// (`workspace.rs`): the output area the model's file has, which `export-world` writes as
/// `OUTPUT`, and the drawing, kept as the app keeps it: what turtles draw is recorded and
/// folded into a picture of its own, which `export-world` writes as `DRAWING`.
pub struct Drawing {
    renderer: std::sync::Arc<crate::render::Renderer>,
    layer: std::sync::Arc<std::sync::Mutex<Option<tiny_skia::Pixmap>>>,
}

impl Drawing {
    /// Gives `model` its output area and keeps its drawing, the model read from `file`.
    pub fn keep(model: &mut logos_engine_native::Model, file: &Path) -> Result<Drawing, String> {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        let model_file = crate::model_file::ModelFile::read(Some(file), text)?;
        model.set_output_area(model_file.output_area);
        let renderer = std::sync::Arc::new(crate::render::Renderer::new(&model_file));
        let layer: std::sync::Arc<std::sync::Mutex<Option<tiny_skia::Pixmap>>> =
            std::sync::Arc::default();
        model.world_mut().record_drawing(true);
        let (r, l) = (renderer.clone(), layer.clone());
        model.set_drawing_exporter(Some(Box::new(move |world| {
            // The same picture as the app's exporter.
            let mut layer = l.lock().unwrap().clone();
            r.draw_into(&mut layer, world, world.pending_drawing().to_vec());
            let layer = layer?;
            let rgba: Vec<u8> = layer
                .pixels()
                .iter()
                .flat_map(|&p| crate::render::demultiplied(p))
                .collect();
            rgba.chunks(4)
                .any(|p| p[3] != 0)
                .then(|| (layer.width(), layer.height(), rgba))
        })));
        Ok(Drawing { renderer, layer })
    }

    /// Folds what was drawn since the last fold into the picture, as the app does at each frame,
    /// so the drawing's events don't pile up.
    pub fn fold(&self, model: &mut logos_engine_native::Model) {
        let events = model.world_mut().take_drawing();
        let mut layer = self.layer.lock().unwrap();
        self.renderer.draw_into(&mut layer, model.world(), events);
    }
}

/// What is pressed on both engines: the native engine's choice of buttons
/// ([`crate::coverage::buttons`]), and whether `startup` is run first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pressed {
    pub startup: bool,
    pub setup: Option<String>,
    pub until_stopped: Option<String>,
    pub go: Option<String>,
    /// HubNet ([`crate::speed::uses_hubnet`]): go waits for clients.
    #[serde(default)]
    pub hubnet: bool,
    /// Go reaches the wall clock ([`crate::speed::clock_driven`]).
    #[serde(default)]
    pub clock_driven: bool,
}

/// How NetLogo's run of the steps ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NetLogoEnd {
    /// The steps asked for were made.
    Limit,
    /// Go stopped itself at this step.
    Stopped(u32),
    /// The time limit was reached after this many steps.
    Time(u32),
    /// The caller stopped it after this step (every way had differed).
    Enough(u32),
    /// A runtime error in this step.
    Error(u32, String),
}

/// What NetLogo did: the hash of its world after setup and after each step, how its run
/// ended, and its seconds in all (opening and exports included).
#[derive(Debug, Clone, PartialEq)]
pub struct NetLogoRun {
    pub hashes: Vec<Hashes>,
    pub end: NetLogoEnd,
    pub seconds: f64,
}

/// Opens `file` in NetLogo, sets it up as `pressed` says and presses go up to `steps` times,
/// one step at a time, for at most `limit` of steps; after setup and after each step
/// its world is exported to `scratch` and handed to `each` with its step and its [`Hashes`].
/// `each` says whether to go on. The workspace is disposed of.
///
/// The seed is set as the native engine sets it ([`crate::coverage::set_up`]): the native
/// model is made with the seed, so NetLogo gets `random-seed` before `startup` too.
pub fn netlogo_worlds(
    bridge: &Bridge,
    file: &Path,
    pressed: &Pressed,
    steps: u32,
    limit: Duration,
    scratch: &Path,
    each: &mut dyn FnMut(u32, Hashes, &str) -> bool,
) -> Result<NetLogoRun, String> {
    use crate::speed::{command, run};
    let start = Instant::now();
    let go = pressed.go.as_deref().ok_or("no go button")?;
    let opened = bridge.open(file).map_err(|e| format!("open: {e}"))?;
    let ws = opened.workspace;
    let result = (|| {
        if !opened.compiled {
            let first = opened.errors.first().map(|e| e.message.clone());
            return Err(format!(
                "NetLogo didn't compile it: {}",
                first.unwrap_or_default()
            ));
        }
        if pressed.startup {
            command(bridge, ws, &format!("random-seed {SEED}"))?;
            command(bridge, ws, "startup")?;
        }
        command(bridge, ws, &format!("random-seed {SEED}"))?;
        if let Some(setup) = &pressed.setup {
            command(bridge, ws, setup)?;
        }
        if let Some(more) = &pressed.until_stopped {
            run(bridge, ws, more, SETUP_PRESSES, Duration::from_secs(300))?;
        }
        let mut hashes = Vec::new();
        let mut world = |hashes: &mut Vec<Hashes>, step: u32| -> Result<bool, String> {
            let text = export(bridge, ws, scratch)?;
            let h = Hashes::of(&text);
            hashes.push(h);
            Ok(each(step, h, &text))
        };
        if !world(&mut hashes, 0)? {
            return Ok((hashes, NetLogoEnd::Enough(0)));
        }
        let begun = Instant::now();
        for step in 1..=steps {
            let left = limit.saturating_sub(begun.elapsed());
            let ran = run(bridge, ws, go, 1, left.max(Duration::from_secs(1)));
            let (n, stopped) = match ran {
                Ok((n, stopped, _)) => (n, stopped),
                Err(e) => return Ok((hashes, NetLogoEnd::Error(step, e))),
            };
            if n == 0 && !stopped {
                // Stopped by the time limit inside the step: its world is not a step's.
                return Ok((hashes, NetLogoEnd::Time(step - 1)));
            }
            let more = world(&mut hashes, step)?;
            if stopped {
                return Ok((hashes, NetLogoEnd::Stopped(step)));
            }
            if !more {
                return Ok((hashes, NetLogoEnd::Enough(step)));
            }
            if step < steps && begun.elapsed() >= limit {
                return Ok((hashes, NetLogoEnd::Time(step)));
            }
        }
        Ok((hashes, NetLogoEnd::Limit))
    })();
    let _ = bridge.dispose(ws);
    let (hashes, end) = result?;
    Ok(NetLogoRun {
        hashes,
        end,
        seconds: start.elapsed().as_secs_f64(),
    })
}

/// NetLogo's `export-world` of the workspace, read back.
fn export(bridge: &Bridge, ws: WorkspaceId, scratch: &Path) -> Result<String, String> {
    let path = scratch.join("netlogo-world.csv");
    let _ = std::fs::remove_file(&path);
    bridge
        .call(
            "workspace.exportWorld",
            serde_json::json!({ "workspace": ws, "path": path.to_string_lossy() }),
            Duration::from_secs(300),
        )
        .map_err(|e| format!("export-world: {e}"))?;
    std::fs::read_to_string(&path).map_err(|e| format!("export-world's file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: &str = "\"export-world data (NetLogo 7.0.4)\"\r\n\"/a/b/Model.nlogox\"\r\n\"10/27/2026 06:08:57:795 -0700\"\r\n\r\n\"GLOBALS\"\r\n\"ticks\",\"x\"\r\n\"3\",\"1.5\"\r\n";

    #[test]
    fn only_the_listed_things_are_changed() {
        let c = comparable(WORLD);
        assert_eq!(
            c,
            "\"export-world data (NetLogo 7.0.4)\"\n\"MODEL\"\n\n\"GLOBALS\"\n\"ticks\",\"x\"\n\"3\",\"1.5\"\n"
        );
        let other = WORLD
            .replace("/a/b/Model.nlogox", "Model.nlogox")
            .replace("06:08:57", "07:00:00")
            .replace("\r\n", "\n");
        assert_eq!(first_difference(WORLD, &other), None);
    }

    #[test]
    fn a_number_written_differently_has_the_same_values() {
        let other = WORLD.replace("\"1.5\"", "\"1.50\"");
        let (a, b) = (Hashes::of(WORLD), Hashes::of(&other));
        assert_ne!(a.state, b.state);
        assert_eq!(a.values, b.values);
        let third = WORLD.replace("\"1.5\"", "\"1.5000000000000002\"");
        assert_ne!(a.values, Hashes::of(&third).values);
        assert_eq!(Hashes::parse(&a.line()), Some(a));
    }

    #[test]
    fn a_file_already_without_its_date_compares_the_same() {
        assert_eq!(comparable(&without_date(WORLD)), comparable(WORLD));
    }

    #[test]
    fn a_number_written_differently_differs() {
        let other = WORLD.replace("\"1.5\"", "\"1.50\"");
        let d = first_difference(WORLD, &other).expect("differs");
        assert_eq!(d.section, "GLOBALS");
        assert_eq!(d.line, 6);
        assert!(
            d.detail.contains("x: NetLogo \"1.5\", native \"1.50\""),
            "{}",
            d.detail
        );
        assert_eq!(d.drawing_only, None);
    }

    #[test]
    fn a_missing_section_is_named() {
        let world = format!("{WORLD}\n\"DRAWING\"\n\"5.0\"\n\n\"PLOTS\"\n\"Empty\"\n");
        let other = format!("{WORLD}\n\"PLOTS\"\n\"Empty\"\n");
        let d = first_difference(&world, &other).expect("differs");
        assert_eq!(d.section, "DRAWING");
        assert_eq!(d.line, 8);
        assert!(
            d.detail
                .starts_with("DRAWING: NetLogo's file has this section"),
            "{}",
            d.detail
        );
        let d = first_difference(&other, &world).expect("differs");
        assert_eq!(d.section, "DRAWING");
        assert!(d.detail.contains("NetLogo's has none"), "{}", d.detail);
    }

    #[test]
    fn cells_unquote() {
        assert_eq!(
            cells("\"a\",\"\"\"q\"\"\",\"b,c\""),
            vec!["a".to_owned(), "\"q\"".into(), "b,c".into()]
        );
    }
}
