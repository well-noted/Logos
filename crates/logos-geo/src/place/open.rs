//! Opening a real-place world from its folder: `logos.toml` and `data/`.
//!
//! Nothing here fetches. A world is what its folder holds: `[landscape.place]` (the patch
//! grid), `[landscape.world]` (its name, base era and current era set), `[landscape.groups]`,
//! `[landscape.era_sets.*]` and one `[landscape.layers.<name>]` table for each layer or series,
//! naming its file under the folder. [`Descriptor::read`] reads those tables;
//! [`Descriptor::load`] reads one layer's file for an era set and gives its values in patch
//! order (row by row from the top-left patch, as NetLogo numbers patches and as
//! `logos-landscape` takes grids).
//!
//! **A layer's file** decides how it is read:
//!
//! - `.asc`: an ESRI ASCII grid of the world's size, one value per patch;
//! - `.csv` with `column = "..."`: a patch table, one row per patch with `pxcor` and `pycor`
//!   columns, of which the layer is the named column (numbers, or text);
//! - `.csv` without `column`: a series or a table, read as rows;
//! - `.geojson` or `.json`: lines (`LineString` or `MultiLineString` features) in the grid's
//!   coordinates, each placed on the patches it crosses, in order along the line.
//!
//! **Eras.** A layer has its own era (`era`, else the world's base era). An era set names an
//! era for a group of layers or for one layer; `null` or no entry is the layer's own. Under a
//! set that gives a layer another era, the layer's file is its variant for that era: the one
//! `[landscape.layers.<name>.variants.<era>]` names, else the file of the same name in a folder
//! named for the era beside the layer's file (`data/series/1935/wind.csv`). A variant that is
//! not there is an error that names the file, never a silent substitute.
//!
//! **Hashes.** Where the TOML records a file's SHA-256, a file that differs is refused with
//! both hashes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, Value};

use crate::place::fetch::sha256_hex;
use crate::{Error, Result};

/// A value of a table or of a line's properties.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Number(f64),
    Text(String),
}

/// The patch grid of `[landscape.place]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub width: usize,
    pub height: usize,
    /// The side of a patch, meters.
    pub patch_size_m: f64,
    /// The world's least `pxcor` and `pycor` (0 unless the TOML says otherwise): a patch
    /// table's rows are placed by them.
    pub min_pxcor: i64,
    pub min_pycor: i64,
    /// The grid's rectangle in its coordinate system, as `[min_x, max_x, min_y, max_y]`:
    /// needed for layers of lines.
    pub envelope: Option<[f64; 4]>,
    /// The coordinate system in words.
    pub crs: Option<String>,
}

impl Place {
    pub fn patch_count(&self) -> usize {
        self.width * self.height
    }

    /// The place of the patch at (`pxcor`, `pycor`) in patch order.
    pub fn index(&self, pxcor: i64, pycor: i64) -> Option<usize> {
        let col = pxcor.checked_sub(self.min_pxcor)?;
        let row = self
            .min_pycor
            .checked_add(self.height as i64 - 1)?
            .checked_sub(pycor)?;
        ((0..self.width as i64).contains(&col) && (0..self.height as i64).contains(&row))
            .then(|| row as usize * self.width + col as usize)
    }

    /// The patch that holds the point (`x`, `y`) of the grid's coordinates.
    pub fn cell_at(&self, x: f64, y: f64) -> Option<usize> {
        let [min_x, _, _, max_y] = self.envelope?;
        let col = ((x - min_x) / self.patch_size_m).floor();
        let row = ((max_y - y) / self.patch_size_m).floor();
        (col >= 0.0 && row >= 0.0 && (col as usize) < self.width && (row as usize) < self.height)
            .then(|| row as usize * self.width + col as usize)
    }
}

/// A layer's file for another era.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variant {
    pub file: String,
    pub sha256: Option<String>,
    pub basis: Option<String>,
    pub confidence: Option<f64>,
}

/// One `[landscape.layers.<name>]` table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerInfo {
    pub name: String,
    /// What the layer is, for example `relief`, `soils`, `hydrology` or `series`.
    pub kind: Option<String>,
    pub group: Option<String>,
    /// The layer's own era, when it differs from the world's.
    pub era: Option<f64>,
    /// The layer's file, relative to the folder, with `/`.
    pub file: String,
    /// For a patch table: the column that is this layer.
    pub column: Option<String>,
    /// For lines: the property a patch on a line takes; without it, the line's number from 1.
    pub property: Option<String>,
    pub basis: Option<String>,
    pub confidence: Option<f64>,
    pub sha256: Option<String>,
    /// For a layer with a span of eras (a file added by the model's author): its last year.
    pub era_to: Option<f64>,
    /// The NetLogo variable the layer fills.
    pub variable: Option<String>,
    /// The layer's units, as the author said them.
    pub units: Option<String>,
    /// Where the layer came from: a citation, a web address, or the author's own field work.
    pub source: Option<String>,
    pub license: Option<String>,
    /// Whether the author said they have the right to use a file they added. A record, never a
    /// block.
    pub attested: Option<bool>,
    pub attested_on: Option<String>,
    /// `"user"` for a file the model's author added.
    pub added_by: Option<String>,
    /// The layer's dictionary file, relative to the folder.
    pub dictionary: Option<String>,
    /// The author's answer to "does this include sites, or data a community governs?": `yes`,
    /// `no` or `unsure`. A record, never a block.
    pub site_answer: Option<String>,
    /// The layer's files for other eras, by the era as the TOML's key writes it.
    pub variants: BTreeMap<String, Variant>,
}

/// What `logos.toml` says of a world.
#[derive(Clone, Debug, PartialEq)]
pub struct Descriptor {
    pub folder: PathBuf,
    pub name: Option<String>,
    /// The base era, an astronomical year (1 BC is 0).
    pub era: Option<f64>,
    pub era_label: Option<String>,
    /// The current era set.
    pub era_set: Option<String>,
    /// The layers the model's processes read; empty is all of them.
    pub uses: Vec<String>,
    pub place: Place,
    pub groups: BTreeMap<String, Vec<String>>,
    /// Each era set: an era for a group or a layer; `None` is the layer's own.
    pub era_sets: BTreeMap<String, BTreeMap<String, Option<f64>>>,
    pub layers: Vec<LayerInfo>,
}

/// A line of a layer of lines, placed on the grid.
#[derive(Clone, Debug, PartialEq)]
pub struct LineFeature {
    pub properties: Vec<(String, Cell)>,
    /// The line's points in the grid's coordinates; a multi-line's parts follow one another.
    pub points: Vec<(f64, f64)>,
    /// The patches the line crosses, in order along it; a patch appears once for each time the
    /// line enters it.
    pub cells: Vec<usize>,
}

/// A layer's values.
#[derive(Clone, Debug, PartialEq)]
pub enum LayerData {
    /// One number per patch, in patch order; a patch without data is NaN.
    Grid(Vec<f64>),
    /// One value per patch, in patch order, from a patch table's column.
    Column(Vec<Cell>),
    Lines(Vec<LineFeature>),
    /// A series or table: its column names, then its rows.
    Rows {
        header: Vec<String>,
        rows: Vec<Vec<Cell>>,
    },
}

/// A layer as loaded for an era set.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub data: LayerData,
    /// The file that was read, relative to the folder.
    pub file: String,
    pub era: Option<f64>,
    pub sha256: String,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

/// An era as a folder's or a key's name writes it: a whole year without a decimal point.
pub fn era_tag(era: f64) -> String {
    if era == era.trunc() && era.abs() < 1e15 {
        format!("{}", era as i64)
    } else {
        format!("{era}")
    }
}

/// A number at `key`, or none where the key is not there; anything else there is an error.
fn number(item: Option<&Item>, what: &str) -> Result<Option<f64>> {
    let Some(item) = item else {
        return Ok(None);
    };
    item.as_value()
        .and_then(|value| {
            value
                .as_float()
                .or_else(|| value.as_integer().map(|i| i as f64))
        })
        .filter(|n| n.is_finite())
        .map(Some)
        .ok_or_else(|| invalid(format!("{what} is a number")))
}

/// A string at `key`, or none where the key is not there; anything else there is an error.
fn text(item: Option<&Item>, what: &str) -> Result<Option<String>> {
    match item {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| invalid(format!("{what} is a string"))),
    }
}

/// A list of strings at `key`; empty where the key is not there.
fn names(item: Option<&Item>, what: &str) -> Result<Vec<String>> {
    let Some(item) = item else {
        return Ok(Vec::new());
    };
    item.as_array()
        .and_then(|a| {
            a.iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()
        })
        .ok_or_else(|| invalid(format!("{what} is a list of names")))
}

/// An era: a number, or `""` for none (TOML has no null).
fn era(item: Option<&Item>, what: &str) -> Result<Option<f64>> {
    match item {
        Some(item) if item.as_str() == Some("") => Ok(None),
        other => number(other, what),
    }
}

/// A boolean at `key`, or none where the key is not there.
fn flag(item: Option<&Item>, what: &str) -> Result<Option<bool>> {
    match item {
        None => Ok(None),
        Some(item) => item
            .as_bool()
            .map(Some)
            .ok_or_else(|| invalid(format!("{what} is true or false"))),
    }
}

/// A confidence: a number from 0 to 1.
fn confidence(item: Option<&Item>, what: &str) -> Result<Option<f64>> {
    match number(item, what)? {
        Some(c) if !(0.0..=1.0).contains(&c) => {
            Err(invalid(format!("{what} is a number from 0 to 1, not {c}")))
        }
        other => Ok(other),
    }
}

fn table<'a>(item: Option<&'a Item>, what: &str) -> Result<Option<&'a dyn toml_edit::TableLike>> {
    match item {
        None => Ok(None),
        Some(item) => item
            .as_table_like()
            .map(Some)
            .ok_or_else(|| invalid(format!("{what} is a table"))),
    }
}

/// A layer's file as the TOML may name it: inside the model's folder, with `/`.
fn file_name(name: String, what: &str) -> Result<String> {
    let inside = !name.is_empty()
        && !name.contains('\\')
        && !name.contains(':')
        && !name.starts_with('/')
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != ".." && part != ".");
    if inside {
        Ok(name)
    } else {
        Err(invalid(format!(
            "{what} names a file in the model's folder, with / between its parts, not \"{name}\""
        )))
    }
}

impl Descriptor {
    /// Reads `logos.toml` in `folder`.
    pub fn read(folder: &Path) -> Result<Descriptor> {
        Descriptor::read_optional(folder)?.ok_or_else(|| Error::Format {
            path: folder.join("logos.toml").display().to_string(),
            message: "it has no [landscape] tables: this folder holds no world".into(),
        })
    }

    /// Reads `logos.toml` in `folder`: none where the folder has no such file, or the file has
    /// no `[landscape]` tables.
    pub fn read_optional(folder: &Path) -> Result<Option<Descriptor>> {
        let path = folder.join("logos.toml");
        let source = match logos_platform_fs::read_to_string(&path) {
            Ok(source) => source,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(Error::Io {
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        let format = |message: String| Error::Format {
            path: path.display().to_string(),
            message,
        };
        let doc: DocumentMut = source.parse().map_err(|e| format(format!("{e}")))?;
        if doc.get("landscape").is_none() {
            return Ok(None);
        }
        Descriptor::from_document(folder, &doc)
            .map(Some)
            .map_err(|e| match e {
                Error::Invalid(message) => format(message),
                other => other,
            })
    }

    /// Reads the text of a `logos.toml` that is in `folder`.
    pub fn parse(folder: &Path, source: &str) -> Result<Descriptor> {
        let doc: DocumentMut = source.parse().map_err(|e| invalid(format!("{e}")))?;
        Descriptor::from_document(folder, &doc)
    }

    fn from_document(folder: &Path, doc: &DocumentMut) -> Result<Descriptor> {
        let landscape = table(doc.get("landscape"), "[landscape]")?
            .ok_or_else(|| invalid("it has no [landscape] tables: this folder holds no world"))?;
        let place = table(landscape.get("place"), "[landscape.place]")?.ok_or_else(|| {
            invalid("it has no [landscape.place] table, which gives the world's size")
        })?;
        let whole = |key: &str| -> Result<usize> {
            match number(place.get(key), &format!("[landscape.place] {key}"))? {
                Some(n) if n >= 1.0 && n == n.trunc() && n <= 1e7 => Ok(n as usize),
                _ => Err(invalid(format!(
                    "[landscape.place] needs {key}, a whole number of patches"
                ))),
            }
        };
        let corner = |key: &str| -> Result<i64> {
            match number(place.get(key), &format!("[landscape.place] {key}"))? {
                None => Ok(0),
                Some(n) if n == n.trunc() && n.abs() <= 1e9 => Ok(n as i64),
                Some(n) => Err(invalid(format!(
                    "[landscape.place] {key} is a whole patch coordinate, not {n}"
                ))),
            }
        };
        let (width, height) = (whole("width")?, whole("height")?);
        let patch_size_m =
            match number(place.get("patch_size_m"), "[landscape.place] patch_size_m")? {
                Some(size) if size > 0.0 => size,
                _ => {
                    return Err(invalid(
                        "[landscape.place] needs patch_size_m, the side of a patch in meters",
                    ));
                }
            };
        let envelope = match place.get("envelope") {
            None => None,
            Some(item) => {
                let numbers: Vec<f64> = item
                    .as_array()
                    .map(|array| {
                        array
                            .iter()
                            .filter_map(|v| {
                                v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
                            })
                            .filter(|n| n.is_finite())
                            .collect()
                    })
                    .unwrap_or_default();
                Some(<[f64; 4]>::try_from(numbers).map_err(|_| {
                    invalid("[landscape.place] envelope is [min_x, max_x, min_y, max_y]")
                })?)
            }
        };
        let place = Place {
            width,
            height,
            patch_size_m,
            min_pxcor: corner("min_pxcor")?,
            min_pycor: corner("min_pycor")?,
            envelope,
            crs: text(place.get("crs"), "[landscape.place] crs")?,
        };
        let world = table(landscape.get("world"), "[landscape.world]")?;
        let world_item = |key: &str| world.and_then(|w| w.get(key));
        let uses = names(world_item("uses"), "[landscape.world] uses")?;
        let mut groups = BTreeMap::new();
        if let Some(t) = table(landscape.get("groups"), "[landscape.groups]")? {
            for (group, members) in t.iter() {
                groups.insert(
                    group.to_string(),
                    names(Some(members), &format!("[landscape.groups] {group}"))?,
                );
            }
        }
        let mut era_sets = BTreeMap::new();
        if let Some(t) = table(landscape.get("era_sets"), "[landscape.era_sets]")? {
            for (set, eras) in t.iter() {
                let what = format!("[landscape.era_sets.{set}]");
                let mut by_group = BTreeMap::new();
                if let Some(eras) = table(Some(eras), &what)? {
                    for (group, item) in eras.iter() {
                        // A group left out, or given as "", keeps each layer's own era.
                        by_group.insert(
                            group.to_string(),
                            era(Some(item), &format!("{what} {group}"))?,
                        );
                    }
                }
                era_sets.insert(set.to_string(), by_group);
            }
        }
        let mut layers = Vec::new();
        for key in ["layers", "series"] {
            let Some(t) = table(landscape.get(key), &format!("[landscape.{key}]"))? else {
                continue;
            };
            for (name, item) in t.iter() {
                let what = format!("[landscape.{key}.{name}]");
                let layer = table(Some(item), &what)?.expect("an item that is there");
                let of = |field: &str| format!("{what} {field}");
                let file = text(layer.get("file"), &of("file"))?
                    .ok_or_else(|| invalid(format!("{what} needs file, the layer's file")))?;
                let mut variants = BTreeMap::new();
                if let Some(t) = table(layer.get("variants"), &of("variants"))? {
                    for (tag, v) in t.iter() {
                        let what = format!("[landscape.{key}.{name}.variants.{tag}]");
                        let of = |field: &str| format!("{what} {field}");
                        let variant = match v.as_table_like() {
                            Some(v) => Variant {
                                file: text(v.get("file"), &of("file"))?
                                    .ok_or_else(|| invalid(format!("{what} needs file")))?,
                                sha256: text(v.get("sha256"), &of("sha256"))?,
                                basis: text(v.get("basis"), &of("basis"))?,
                                confidence: confidence(v.get("confidence"), &of("confidence"))?,
                            },
                            None => Variant {
                                file: v.as_str().map(str::to_string).ok_or_else(|| {
                                    invalid(format!(
                                        "{what} is a file's name, or a table with file"
                                    ))
                                })?,
                                ..Variant::default()
                            },
                        };
                        variants.insert(
                            tag.to_string(),
                            Variant {
                                file: file_name(variant.file, &of("file"))?,
                                ..variant
                            },
                        );
                    }
                }
                layers.push(LayerInfo {
                    name: name.to_string(),
                    kind: text(layer.get("kind"), &of("kind"))?
                        .or_else(|| (key == "series").then(|| "series".to_string())),
                    group: text(layer.get("group"), &of("group"))?,
                    era: era(layer.get("era"), &of("era"))?,
                    file: file_name(file, &of("file"))?,
                    column: text(layer.get("column"), &of("column"))?,
                    property: text(layer.get("property"), &of("property"))?,
                    basis: text(layer.get("basis"), &of("basis"))?,
                    confidence: confidence(layer.get("confidence"), &of("confidence"))?,
                    sha256: text(layer.get("sha256"), &of("sha256"))?,
                    era_to: era(layer.get("era_to"), &of("era_to"))?,
                    variable: text(layer.get("variable"), &of("variable"))?,
                    units: text(layer.get("units"), &of("units"))?,
                    source: text(layer.get("source"), &of("source"))?,
                    license: text(layer.get("license"), &of("license"))?,
                    attested: flag(layer.get("attested"), &of("attested"))?,
                    attested_on: text(layer.get("attested_on"), &of("attested_on"))?,
                    added_by: text(layer.get("added_by"), &of("added_by"))?,
                    dictionary: text(layer.get("dictionary"), &of("dictionary"))?,
                    site_answer: text(layer.get("site_answer"), &of("site_answer"))?,
                    variants,
                });
            }
        }
        let descriptor = Descriptor {
            folder: folder.to_path_buf(),
            name: text(world_item("name"), "[landscape.world] name")?,
            era: era(world_item("era"), "[landscape.world] era")?,
            era_label: text(world_item("era_label"), "[landscape.world] era_label")?,
            era_set: text(world_item("era_set"), "[landscape.world] era_set")?,
            uses,
            place,
            groups,
            era_sets,
            layers,
        };
        if let Some(set) = &descriptor.era_set {
            descriptor.era_set_named(set)?;
        }
        for name in &descriptor.uses {
            descriptor.layer(name).map_err(|_| {
                invalid(format!(
                    "[landscape.world] uses names \"{name}\", which is not one of the world's \
                     layers"
                ))
            })?;
        }
        Ok(descriptor)
    }

    /// The layer or series called `name`.
    pub fn layer(&self, name: &str) -> Result<&LayerInfo> {
        self.layers.iter().find(|l| l.name == name).ok_or_else(|| {
            let names: Vec<&str> = self.layers.iter().map(|l| l.name.as_str()).collect();
            invalid(format!(
                "this world has no layer \"{name}\"; its layers are {}",
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            ))
        })
    }

    fn era_set_named(&self, set: &str) -> Result<&BTreeMap<String, Option<f64>>> {
        self.era_sets.get(set).ok_or_else(|| {
            let names: Vec<&str> = self.era_sets.keys().map(String::as_str).collect();
            invalid(format!(
                "this world has no era set \"{set}\"; its era sets are {}",
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            ))
        })
    }

    /// Whether `set` is one of the world's era sets.
    pub fn check_era_set(&self, set: &str) -> Result<()> {
        self.era_set_named(set).map(|_| ())
    }

    /// The group a layer belongs to: its own `group`, else the group of `[landscape.groups]`
    /// that lists it.
    pub fn group_of<'a>(&'a self, layer: &'a LayerInfo) -> Option<&'a str> {
        layer.group.as_deref().or_else(|| {
            self.groups
                .iter()
                .find(|(_, members)| members.contains(&layer.name))
                .map(|(group, _)| group.as_str())
        })
    }

    /// A layer's own era: its `era`, else the world's base era.
    pub fn own_era(&self, layer: &LayerInfo) -> Option<f64> {
        layer.era.or(self.era)
    }

    /// The era of a layer under an era set (`None` is the world's current set, or no set): the
    /// set's era for the layer by name, else for its group, else the layer's own.
    pub fn layer_era(&self, layer: &LayerInfo, set: Option<&str>) -> Result<Option<f64>> {
        let Some(set) = set.or(self.era_set.as_deref()) else {
            return Ok(self.own_era(layer));
        };
        let eras = self.era_set_named(set)?;
        let chosen = match eras.get(&layer.name) {
            Some(era) => *era,
            None => self
                .group_of(layer)
                .and_then(|g| eras.get(g).copied().flatten()),
        };
        Ok(chosen.or(self.own_era(layer)))
    }

    /// The era of a layer or of a group, by name, under an era set. A group's era is the set's
    /// for it, else the era its layers share (`None` when they differ or it has none).
    pub fn era_of(&self, name: &str, set: Option<&str>) -> Result<Option<f64>> {
        if let Some(layer) = self.layers.iter().find(|l| l.name == name) {
            return self.layer_era(layer, set);
        }
        let members: Vec<&LayerInfo> = self
            .layers
            .iter()
            .filter(|l| self.group_of(l) == Some(name))
            .collect();
        if members.is_empty() && !self.groups.contains_key(name) {
            return Err(invalid(format!(
                "this world has no layer or group \"{name}\""
            )));
        }
        let mut eras = Vec::new();
        for layer in members {
            eras.push(self.layer_era(layer, set)?);
        }
        Ok(match eras.split_first() {
            Some((first, rest)) if rest.iter().all(|e| e == first) => *first,
            Some(_) => None,
            None => match set.or(self.era_set.as_deref()) {
                Some(set) => self
                    .era_set_named(set)?
                    .get(name)
                    .copied()
                    .flatten()
                    .or(self.era),
                None => self.era,
            },
        })
    }

    /// Whether the layers the world uses are of more than one era under the set.
    pub fn eras_mixed(&self, set: Option<&str>) -> Result<bool> {
        let mut first: Option<Option<f64>> = None;
        for layer in &self.layers {
            if !self.uses.is_empty() && !self.uses.contains(&layer.name) {
                continue;
            }
            let era = self.layer_era(layer, set)?;
            match first {
                None => first = Some(era),
                Some(seen) if seen != era => return Ok(true),
                Some(_) => {}
            }
        }
        Ok(false)
    }

    /// The layer's file under an era set, with what the TOML records of it: the layer's own
    /// file where the set leaves the layer's era as it is, else its variant for the set's era.
    /// A variant has its own basis and confidence: where the TOML records none for it, it has
    /// none, since the layer's own are for another era's file.
    pub fn variant(&self, layer: &LayerInfo, set: Option<&str>) -> Result<Variant> {
        let era = self.layer_era(layer, set)?;
        if era == self.own_era(layer) {
            return Ok(Variant {
                file: layer.file.clone(),
                sha256: layer.sha256.clone(),
                basis: layer.basis.clone(),
                confidence: layer.confidence,
            });
        }
        // The set gives the layer an era that is not its own (a layer with no era of its own,
        // in a world with none, has no era a set's could be).
        let era = era.expect("an era that differs from none is one");
        let tag = era_tag(era);
        if let Some(variant) = layer.variants.get(&tag) {
            return Ok(variant.clone());
        }
        let (dir, name) = match layer.file.rsplit_once('/') {
            Some((dir, name)) => (format!("{dir}/"), name),
            None => (String::new(), layer.file.as_str()),
        };
        let file = format!("{dir}{tag}/{name}");
        if !logos_platform_fs::is_file(self.folder.join(&file)) {
            return Err(invalid(format!(
                "the layer \"{}\" has no file for the era {tag}: {file} is not in the model's \
                 folder, and [landscape.layers.{}.variants] names no other",
                layer.name, layer.name
            )));
        }
        Ok(Variant {
            file,
            ..Variant::default()
        })
    }

    /// Reads a layer's file for an era set and places its values on the patches.
    pub fn load(&self, name: &str, set: Option<&str>) -> Result<Loaded> {
        let layer = self.layer(name)?;
        let variant = self.variant(layer, set)?;
        let path = self.folder.join(&variant.file);
        let bytes = logos_platform_fs::read(&path).map_err(|source| match source.kind() {
            std::io::ErrorKind::NotFound => invalid(format!(
                "the layer \"{name}\"'s file {} is not in the model's folder",
                variant.file
            )),
            _ => Error::Io {
                path: path.display().to_string(),
                source,
            },
        })?;
        let sha256 = sha256_hex(&bytes);
        if let Some(recorded) = &variant.sha256
            && !recorded.eq_ignore_ascii_case(&sha256)
        {
            return Err(invalid(format!(
                "{} is not the file this world was made with: its SHA-256 is {sha256}, and \
                 logos.toml records {recorded}",
                variant.file
            )));
        }
        let content = String::from_utf8(bytes).map_err(|_| Error::Format {
            path: variant.file.clone(),
            message: "it is not text (UTF-8)".into(),
        })?;
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        let format = |message: String| Error::Format {
            path: variant.file.clone(),
            message,
        };
        let lower = variant.file.to_ascii_lowercase();
        let data = if lower.ends_with(".asc") {
            LayerData::Grid(self.grid(content).map_err(format)?)
        } else if lower.ends_with(".csv") {
            let (header, rows) = csv(content).map_err(format)?;
            match &layer.column {
                Some(column) => {
                    LayerData::Column(self.column(&header, &rows, column).map_err(format)?)
                }
                None => LayerData::Rows { header, rows },
            }
        } else if lower.ends_with(".geojson") || lower.ends_with(".json") {
            LayerData::Lines(self.lines(content).map_err(format)?)
        } else {
            return Err(format(
                "a layer's file is an .asc grid, a .csv table or series, or .geojson lines".into(),
            ));
        };
        Ok(Loaded {
            data,
            file: variant.file,
            era: self.layer_era(layer, set)?,
            sha256,
        })
    }

    fn grid(&self, content: &str) -> std::result::Result<Vec<f64>, String> {
        let grid = logos_landscape::ascii::read(content)?;
        if grid.cols != self.place.width || grid.rows != self.place.height {
            return Err(format!(
                "the grid is {} by {} cells and the world is {} by {} patches",
                grid.cols, grid.rows, self.place.width, self.place.height
            ));
        }
        Ok(grid
            .values
            .iter()
            .map(|&v| if Some(v) == grid.nodata { f64::NAN } else { v })
            .collect())
    }

    fn column(
        &self,
        header: &[String],
        rows: &[Vec<Cell>],
        column: &str,
    ) -> std::result::Result<Vec<Cell>, String> {
        let at = |name: &str| {
            header
                .iter()
                .position(|h| h == name)
                .ok_or_else(|| format!("it has no column \"{name}\""))
        };
        let (x, y, c) = (at("pxcor")?, at("pycor")?, at(column)?);
        let mut values: Vec<Option<Cell>> = vec![None; self.place.patch_count()];
        for (n, row) in rows.iter().enumerate() {
            let coordinate = |i: usize| match row.get(i) {
                Some(Cell::Number(v)) if *v == v.trunc() => Ok(*v as i64),
                _ => Err(format!("row {} has no whole pxcor and pycor", n + 2)),
            };
            let (px, py) = (coordinate(x)?, coordinate(y)?);
            let index = self.place.index(px, py).ok_or_else(|| {
                format!(
                    "row {} is for patch {px} {py}, which is not in the world",
                    n + 2
                )
            })?;
            if values[index].is_some() {
                return Err(format!("patch {px} {py} has two rows"));
            }
            values[index] = Some(row.get(c).cloned().unwrap_or(Cell::Text(String::new())));
        }
        let missing = values.iter().filter(|v| v.is_none()).count();
        if missing > 0 {
            return Err(format!(
                "it has {} rows and the world has {} patches: {missing} patches have no row",
                rows.len(),
                self.place.patch_count()
            ));
        }
        Ok(values.into_iter().flatten().collect())
    }

    fn lines(&self, content: &str) -> std::result::Result<Vec<LineFeature>, String> {
        if self.place.envelope.is_none() {
            return Err(
                "the world has no envelope in [landscape.place], so lines can't be placed on it"
                    .into(),
            );
        }
        let json: serde_json::Value =
            serde_json::from_str(content).map_err(|e| format!("it is not JSON: {e}"))?;
        let features = json
            .get("features")
            .and_then(|f| f.as_array())
            .ok_or("it is not a GeoJSON FeatureCollection")?;
        let mut out = Vec::new();
        for feature in features {
            let geometry = feature.get("geometry");
            let kind = geometry
                .and_then(|g| g.get("type"))
                .and_then(|t| t.as_str());
            let coordinates = geometry.and_then(|g| g.get("coordinates"));
            let parts: Vec<&serde_json::Value> = match (kind, coordinates) {
                (Some("LineString"), Some(c)) => vec![c],
                (Some("MultiLineString"), Some(c)) => {
                    c.as_array().map(|a| a.iter().collect()).unwrap_or_default()
                }
                // Points and polygons are not lines: left out.
                _ => continue,
            };
            let mut points = Vec::new();
            let mut cells: Vec<usize> = Vec::new();
            for part in parts {
                let line: Vec<(f64, f64)> = part
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))
                            .collect()
                    })
                    .unwrap_or_default();
                self.trace(&line, &mut cells)?;
                points.extend(line);
            }
            let properties = feature
                .get("properties")
                .and_then(|p| p.as_object())
                .map(|p| {
                    p.iter()
                        .map(|(k, v)| {
                            let cell = match v {
                                serde_json::Value::Number(n) => {
                                    Cell::Number(n.as_f64().unwrap_or(f64::NAN))
                                }
                                serde_json::Value::String(s) => Cell::Text(s.clone()),
                                other => Cell::Text(other.to_string()),
                            };
                            (k.clone(), cell)
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push(LineFeature {
                properties,
                points,
                cells,
            });
        }
        if !out.is_empty() && out.iter().all(|line| line.cells.is_empty()) {
            return Err(
                "none of its lines crosses the world: its coordinates must be the grid's own \
                 ([landscape.place] envelope), not longitude and latitude"
                    .into(),
            );
        }
        Ok(out)
    }

    /// Adds the patches a line crosses to `cells`, in order along it: the line is walked in
    /// steps of a quarter of a patch, and a patch is added when the walk enters it.
    fn trace(
        &self,
        line: &[(f64, f64)],
        cells: &mut Vec<usize>,
    ) -> std::result::Result<(), String> {
        /// The most steps a stretch of a line is walked in: a stretch longer than this is a
        /// mistake in the coordinates.
        const MOST_STEPS: f64 = 4_000_000.0;
        let step = self.place.patch_size_m / 4.0;
        let mut enter = |x: f64, y: f64| {
            if let Some(cell) = self.place.cell_at(x, y)
                && cells.last() != Some(&cell)
            {
                cells.push(cell);
            }
        };
        if let [(x, y)] = line {
            enter(*x, *y);
        }
        for segment in line.windows(2) {
            let ((x0, y0), (x1, y1)) = (segment[0], segment[1]);
            let steps = (crate::length(x1 - x0, y1 - y0) / step).ceil();
            if steps.is_nan() || steps > MOST_STEPS {
                return Err(format!(
                    "a line runs from {x0}, {y0} to {x1}, {y1}, which is too far for a line on \
                     this world"
                ));
            }
            let steps = (steps as usize).max(1);
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                enter(x0 + t * (x1 - x0), y0 + t * (y1 - y0));
            }
        }
        Ok(())
    }

    /// The `[landscape.*]` tables of `logos.toml` for this world, as text.
    pub fn to_toml(&self) -> String {
        self.to_toml_with(None)
    }

    /// [`Descriptor::to_toml`] with the `[landscape.place]` tables given: an import's record
    /// (`Provenance::to_toml`), which has the grid as this world has it and, besides, each
    /// source and each file fetched and written.
    pub fn to_toml_with(&self, place: Option<&str>) -> String {
        let q = |s: &str| Value::from(s).to_string();
        // A key: bare where TOML allows it, else quoted.
        let key = |s: &str| {
            let bare = !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if bare { s.to_string() } else { q(s) }
        };
        let f = |v: f64| {
            if v == v.trunc() && v.abs() < 1e15 {
                format!("{}", v as i64)
            } else {
                format!("{v}")
            }
        };
        let p = &self.place;
        let mut s = match place {
            Some(place) => format!("{}\n", place.trim_end()),
            None => {
                let mut s = String::from("[landscape.place]\n");
                if let Some(crs) = &p.crs {
                    s.push_str(&format!("crs = {}\n", q(crs)));
                }
                s.push_str(&format!(
                    "patch_size_m = {}\nwidth = {}\nheight = {}\nmin_pxcor = {}\nmin_pycor = {}\n",
                    p.patch_size_m, p.width, p.height, p.min_pxcor, p.min_pycor
                ));
                if let Some([min_x, max_x, min_y, max_y]) = p.envelope {
                    s.push_str(&format!(
                        "envelope = [{min_x:?}, {max_x:?}, {min_y:?}, {max_y:?}]\n"
                    ));
                }
                s
            }
        };
        s.push_str("\n[landscape.world]\n");
        if let Some(name) = &self.name {
            s.push_str(&format!("name = {}\n", q(name)));
        }
        if let Some(era) = self.era {
            s.push_str(&format!("era = {}\n", f(era)));
        }
        if let Some(label) = &self.era_label {
            s.push_str(&format!("era_label = {}\n", q(label)));
        }
        if let Some(set) = &self.era_set {
            s.push_str(&format!("era_set = {}\n", q(set)));
        }
        if let Ok(mixed) = self.eras_mixed(None) {
            s.push_str(&format!("mixed_eras = {mixed}\n"));
        }
        if !self.uses.is_empty() {
            let uses: Vec<String> = self.uses.iter().map(|u| q(u)).collect();
            s.push_str(&format!("uses = [{}]\n", uses.join(", ")));
        }
        if !self.groups.is_empty() {
            s.push_str("\n[landscape.groups]\n");
            for (group, members) in &self.groups {
                let members: Vec<String> = members.iter().map(|m| q(m)).collect();
                s.push_str(&format!("{} = [{}]\n", key(group), members.join(", ")));
            }
        }
        for (set, eras) in &self.era_sets {
            s.push_str(&format!("\n[landscape.era_sets.{}]\n", key(set)));
            for (group, era) in eras {
                match era {
                    Some(era) => s.push_str(&format!("{} = {}\n", key(group), f(*era))),
                    // No era: the layers' own, which also keeps a layer named here out of
                    // its group's.
                    None => s.push_str(&format!("{} = \"\"\n", key(group))),
                }
            }
        }
        for layer in &self.layers {
            s.push('\n');
            s.push_str(&layer_toml(layer));
        }
        s
    }

    /// Fills in the SHA-256 of every layer's file and variant that is in the folder, for
    /// writing the TOML of a world that was just made.
    pub fn hash_files(&mut self) -> Result<()> {
        let folder = self.folder.clone();
        let hash = |file: &str| -> Result<String> {
            let path = folder.join(file);
            std::fs::read(&path)
                .map(|bytes| sha256_hex(&bytes))
                .map_err(|source| Error::Io {
                    path: path.display().to_string(),
                    source,
                })
        };
        for layer in &mut self.layers {
            layer.sha256 = Some(hash(&layer.file)?);
            for variant in layer.variants.values_mut() {
                variant.sha256 = Some(hash(&variant.file)?);
            }
        }
        Ok(())
    }
}

/// A key: bare where TOML allows it, else quoted.
fn toml_key(s: &str) -> String {
    let bare = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if bare {
        s.to_string()
    } else {
        Value::from(s).to_string()
    }
}

fn toml_number(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// One layer's `[landscape.layers.<name>]` table, and its variants' tables, as text.
pub fn layer_toml(layer: &LayerInfo) -> String {
    let q = |s: &str| Value::from(s).to_string();
    let f = toml_number;
    let mut s = format!("[landscape.layers.{}]\n", toml_key(&layer.name));
    let mut line = |key: &str, value: Option<String>| {
        if let Some(value) = value {
            s.push_str(&format!("{key} = {value}\n"));
        }
    };
    line("kind", layer.kind.as_deref().map(q));
    line("group", layer.group.as_deref().map(q));
    line("era", layer.era.map(f));
    line("era_to", layer.era_to.map(f));
    line("file", Some(q(&layer.file)));
    line("column", layer.column.as_deref().map(q));
    line("property", layer.property.as_deref().map(q));
    line("basis", layer.basis.as_deref().map(q));
    line("confidence", layer.confidence.map(|c| format!("{c:?}")));
    line("sha256", layer.sha256.as_deref().map(q));
    line("variable", layer.variable.as_deref().map(q));
    line("units", layer.units.as_deref().map(q));
    line("source", layer.source.as_deref().map(q));
    line("license", layer.license.as_deref().map(q));
    line("attested", layer.attested.map(|a| a.to_string()));
    line("attested_on", layer.attested_on.as_deref().map(q));
    line("added_by", layer.added_by.as_deref().map(q));
    line("site_answer", layer.site_answer.as_deref().map(q));
    line("dictionary", layer.dictionary.as_deref().map(q));
    for (era, variant) in &layer.variants {
        s.push_str(&format!(
            "\n[landscape.layers.{}.variants.{}]\n",
            toml_key(&layer.name),
            toml_key(era)
        ));
        let mut line = |key: &str, value: Option<String>| {
            if let Some(value) = value {
                s.push_str(&format!("{key} = {value}\n"));
            }
        };
        line("file", Some(q(&variant.file)));
        line("basis", variant.basis.as_deref().map(q));
        line("confidence", variant.confidence.map(|c| format!("{c:?}")));
        line("sha256", variant.sha256.as_deref().map(q));
    }
    s
}

/// Sets `[landscape.world] era_set` in `logos.toml`, and `mixed_eras` to match where the file
/// records it, and touches nothing else in the file. (Rewriting the whole `[landscape]` table
/// would drop the import's record of its sources, which a [`Descriptor`] does not hold.) The set
/// must be one the file names. Returns the world as it now reads.
pub fn write_era_set(folder: &Path, set: &str) -> Result<Descriptor> {
    let path = folder.join("logos.toml");
    let descriptor = Descriptor::read(folder)?;
    descriptor.check_era_set(set)?;
    let mixed = descriptor.eras_mixed(Some(set))?;
    let io = |source| Error::Io {
        path: path.display().to_string(),
        source,
    };
    let text = std::fs::read_to_string(&path).map_err(io)?;
    let mut doc: DocumentMut = text.parse().map_err(|e| Error::Format {
        path: path.display().to_string(),
        message: format!("{e}"),
    })?;
    let landscape = doc
        .get_mut("landscape")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| invalid("it has no [landscape] tables"))?;
    if landscape.get("world").is_none() {
        landscape.insert("world", Item::Table(Table::new()));
    }
    let world = landscape
        .get_mut("world")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| invalid("[landscape.world] is a table"))?;
    world.insert("era_set", Item::Value(Value::from(set)));
    if world.get("mixed_eras").is_some() {
        world.insert("mixed_eras", Item::Value(Value::from(mixed)));
    }
    std::fs::write(&path, doc.to_string()).map_err(io)?;
    Descriptor::read(folder)
}

/// Writes a world's `[landscape.*]` tables into `logos.toml` in its folder, keeping every
/// other table the file has. `place` is an import's record of the grid and its sources, where
/// there is one ([`Descriptor::to_toml_with`]).
pub fn write_descriptor(descriptor: &Descriptor, place: Option<&str>) -> Result<()> {
    let path = descriptor.folder.join("logos.toml");
    let io = |source| Error::Io {
        path: path.display().to_string(),
        source,
    };
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io(e)),
    };
    let mut doc: DocumentMut = existing.parse().map_err(|e| Error::Format {
        path: path.display().to_string(),
        message: format!("{e}"),
    })?;
    let text = descriptor.to_toml_with(place);
    // What is written must read back as this world.
    let read_back = Descriptor::parse(&descriptor.folder, &text)?;
    if read_back.place.width != descriptor.place.width
        || read_back.place.height != descriptor.place.height
        || read_back.place.patch_size_m != descriptor.place.patch_size_m
    {
        return Err(invalid(
            "the import's record of the grid is not the world's own grid",
        ));
    }
    if existing.trim().is_empty() {
        return std::fs::write(&path, text).map_err(io);
    }
    let fresh: DocumentMut = text
        .parse()
        .map_err(|e| invalid(format!("the world's tables did not parse: {e}")))?;
    let mut landscape = Table::new();
    landscape.set_implicit(true);
    if let Some(table) = fresh.get("landscape").and_then(Item::as_table) {
        landscape = table.clone();
    }
    doc.insert("landscape", Item::Table(landscape));
    std::fs::write(&path, doc.to_string()).map_err(io)
}

/// A CSV text as its first row's names and the rows after it: fields separated by commas, a
/// field in double quotes may hold commas, line ends and doubled quotes. A field that reads as
/// a number is one; anything else is text.
pub fn csv(content: &str) -> std::result::Result<(Vec<String>, Vec<Vec<Cell>>), String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = content.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                other => field.push(other),
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            other => field.push(other),
        }
    }
    if quoted {
        return Err("a quoted field is not closed".into());
    }
    if any {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].is_empty()));
    let mut rows = rows.into_iter();
    let header = rows.next().ok_or("it is empty")?;
    let rows = rows
        .map(|row| {
            row.into_iter()
                .map(|field| match field.trim().parse::<f64>() {
                    Ok(n) if n.is_finite() && !field.trim().is_empty() => Cell::Number(n),
                    _ => Cell::Text(field),
                })
                .collect()
        })
        .collect();
    Ok((header, rows))
}
