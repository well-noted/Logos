//! A model file as the native bridge reads it (`.nlogox`): the code and its include files, the
//! interface's values and plots, the view's world and settings, and the names of its shapes.

use std::path::{Path, PathBuf};

use logos_engine_native::{Interface, Topology};
use logos_nlogox::widgets::WidgetData;
use logos_nlogox::{Element, Nlogox, Node};

/// The view's settings that drawing needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewSettings {
    /// Pixels per patch.
    pub patch_size: f64,
    /// The size of labels' text, in points.
    pub font_size: f64,
    /// Frames a second at the middle of the speed slider.
    pub frame_rate: f64,
}

/// A plot as the interface defines it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotInfo {
    pub name: String,
    pub x_range: (f64, f64),
    pub y_range: (f64, f64),
    pub auto_plot_x: bool,
    pub auto_plot_y: bool,
    pub legend: bool,
    pub pens: Vec<PenInfo>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PenInfo {
    pub name: String,
    /// ARGB, as the file stores it.
    pub color: u32,
    /// 0 line, 1 bar, 2 point.
    pub mode: i32,
    pub interval: f64,
    pub in_legend: bool,
}

/// The name the System Dynamics Modeler's procedures go by among a model's include files.
pub const SYSTEM_DYNAMICS: &str = "System Dynamics";

/// Each `__includes` file `code` names, as the code names it, with its text read now from the
/// folder of the model at `path`, or why it couldn't be read. NetLogo reads them on every
/// compile, so a file written or changed since the model opened is the one compiled.
pub fn read_includes(path: Option<&Path>, code: &str) -> Vec<(String, Result<String, String>)> {
    let folder = path.and_then(Path::parent);
    logos_syntax::structure_of([code])
        .includes
        .into_iter()
        .map(|name| {
            let text = match folder {
                Some(folder) => std::fs::read_to_string(folder.join(&name))
                    .map_err(|e| format!("cannot read the included file {name}: {e}")),
                None => Err(format!(
                    "the included file {name} can't be found for a model given as text"
                )),
            };
            (name, text)
        })
        .collect()
}

/// What the bridge needs from a model file.
#[derive(Debug, Clone)]
pub struct ModelFile {
    /// The file, when the model was opened from one.
    pub path: Option<PathBuf>,
    /// The `version` attribute of the `<model>` element.
    pub version: Option<String>,
    pub code: String,
    /// Each `__includes` file as the code names it, with its text, or why it couldn't be read.
    pub includes: Vec<(String, Result<String, String>)>,
    pub interface: Interface,
    pub topology: Topology,
    pub view: ViewSettings,
    /// The names of the turtle shapes and link shapes, in the protocol's order: `default`
    /// first, then the others by name (PROTOCOL.md section 6.2).
    pub turtle_shapes: Vec<String>,
    pub link_shapes: Vec<String>,
    pub plots: Vec<PlotInfo>,
    /// Whether the interface has an output area.
    pub output_area: bool,
    /// The parsed file, for the shapes' drawing.
    pub nlogox: Nlogox,
}

impl ModelFile {
    /// Reads a model from its text; `path` is where it came from, for its include files.
    pub fn read(path: Option<&Path>, text: String) -> Result<ModelFile, String> {
        let nlogox = Nlogox::parse(text).map_err(|e| e.to_string())?;
        let code = nlogox.code().map_err(|e| e.to_string())?;
        let includes = read_includes(path, &code);
        ModelFile::with_includes(path, nlogox, code, includes)
    }

    /// Reads a model from its text with its include files given, each as its code names it
    /// with its text (a model in a web page carries them); one the code names that isn't given
    /// can't be read.
    pub fn read_given(text: String, given: &[(String, String)]) -> Result<ModelFile, String> {
        let nlogox = Nlogox::parse(text).map_err(|e| e.to_string())?;
        let code = nlogox.code().map_err(|e| e.to_string())?;
        let includes = logos_syntax::structure_of([code.as_str()])
            .includes
            .into_iter()
            .map(|name| {
                let text = given
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, t)| t.clone())
                    .ok_or_else(|| format!("the included file {name} is not in this page"));
                (name, text)
            })
            .collect();
        ModelFile::with_includes(None, nlogox, code, includes)
    }

    fn with_includes(
        path: Option<&Path>,
        nlogox: Nlogox,
        code: String,
        mut includes: Vec<(String, Result<String, String>)>,
    ) -> Result<ModelFile, String> {
        let version = nlogox.attribute_value(nlogox.root(), "version");
        // The System Dynamics Modeler's procedures, compiled with the code as in NetLogo.
        if let Some(sd) = logos_interface::sdm::source(&nlogox) {
            includes.push((SYSTEM_DYNAMICS.into(), Ok(sd)));
        }
        let interface = logos_interface::interface(&nlogox)?;
        let topology = logos_interface::topology(&nlogox)?;
        let mut view = ViewSettings {
            patch_size: 13.0,
            font_size: 10.0,
            frame_rate: 30.0,
        };
        let mut plots = Vec::new();
        let mut output_area = false;
        for w in nlogox.typed_widgets() {
            match &w.data {
                WidgetData::Output { .. } => output_area = true,
                WidgetData::View {
                    patch_size,
                    font_size,
                    frame_rate,
                    ..
                } => {
                    view = ViewSettings {
                        patch_size: *patch_size,
                        font_size: f64::from(*font_size),
                        frame_rate: *frame_rate,
                    };
                }
                WidgetData::Plot {
                    x_min,
                    x_max,
                    y_min,
                    y_max,
                    auto_plot_x,
                    auto_plot_y,
                    legend,
                    pens,
                    ..
                } => plots.push(PlotInfo {
                    name: w.display.clone().unwrap_or_default(),
                    x_range: (*x_min, *x_max),
                    y_range: (*y_min, *y_max),
                    auto_plot_x: *auto_plot_x,
                    auto_plot_y: *auto_plot_y,
                    legend: *legend,
                    pens: pens
                        .iter()
                        .map(|p| PenInfo {
                            name: p.display.clone(),
                            color: p.color as u32,
                            mode: p.mode,
                            interval: p.interval,
                            in_legend: p.legend,
                        })
                        .collect(),
                }),
                _ => {}
            }
        }
        let turtle_shapes = shape_names(&nlogox, "turtleShapes");
        let link_shapes = shape_names(&nlogox, "linkShapes");
        Ok(ModelFile {
            path: path.map(Path::to_path_buf),
            version,
            code,
            includes,
            interface,
            topology,
            view,
            turtle_shapes,
            link_shapes,
            plots,
            output_area,
            nlogox,
        })
    }

    /// The model's sources for the engine: the code, then each include file that could be
    /// read.
    pub fn sources(&self) -> Vec<&str> {
        std::iter::once(self.code.as_str())
            .chain(
                self.includes
                    .iter()
                    .filter_map(|(_, text)| text.as_deref().ok()),
            )
            .collect()
    }

    /// The globals the interface's widgets define, upper case.
    pub fn interface_globals(&self) -> Vec<String> {
        self.interface
            .globals
            .iter()
            .map(|(name, _)| name.to_ascii_uppercase())
            .collect()
    }
}

/// The `<shape>` elements of a section, as their names in the protocol's order.
fn shape_names(nlogox: &Nlogox, section: &str) -> Vec<String> {
    let mut names: Vec<String> = nlogox
        .section(section)
        .map(|s| {
            shapes(s)
                .filter_map(|e| nlogox.attribute_value(e, "name"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.dedup();
    if let Some(i) = names.iter().position(|n| n == "default") {
        let default = names.remove(i);
        names.insert(0, default);
    } else {
        names.insert(0, "default".into());
    }
    names
}

fn shapes(section: &Element) -> impl Iterator<Item = &Element> {
    section.children.iter().filter_map(|n| match n {
        Node::Element(e) if e.name == "shape" => Some(e),
        _ => None,
    })
}
