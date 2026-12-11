//! The rain reaches the model: after the series is written (`realrain`), this registers it as
//! the layer `rain` of the model's world (`logos.toml`) and writes the generated `rain.nls`
//! (`logos_capabilities::rainmodel`). Nothing is downloaded here. A second Get replaces the
//! layer, its group entry and its file entry; nothing is added twice.

use std::path::Path;

use logos_capabilities::rainmodel;
use logos_geo::place::chirps::{DICTIONARY_FILE, SERIES_DIR, SERIES_FILE};
use logos_geo::place::fetch::sha256_hex;
use logos_geo::place::open::{LayerInfo, layer_toml};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

/// The layer's group in `[landscape.groups]`.
pub const GROUP: &str = "climate";

/// Registers the written series as the layer `rain` and writes `rain.nls`. The source, credit and
/// license come from the series' own dictionary (`rain-monthly.dictionary.toml`), so any source
/// that writes `data/series/rain-monthly.csv` with its dictionary (CHIRPS, GPCC) is registered
/// the same way. The error is in the words the page shows; the series files stay where they are.
pub fn register(folder: &Path, retrieved: &str) -> Result<(), String> {
    let path = folder.join("logos.toml");
    let text = std::fs::read_to_string(&path).map_err(|_| {
        "The rain was saved, but this model has no logos.toml, so the model cannot read it yet."
            .to_string()
    })?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("logos.toml can't be read: {e}"))?;
    let rel = format!("{SERIES_DIR}/{SERIES_FILE}");
    let csv = std::fs::read(folder.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
    let dictionary: DocumentMut =
        std::fs::read_to_string(folder.join(SERIES_DIR).join(DICTIONARY_FILE))
            .map_err(|e| format!("{SERIES_DIR}/{DICTIONARY_FILE}: {e}"))?
            .parse()
            .map_err(|e| format!("{SERIES_DIR}/{DICTIONARY_FILE} can't be read: {e}"))?;
    let text_of = |key: &str| {
        dictionary
            .get(key)
            .and_then(Item::as_str)
            .map(str::to_string)
    };
    let credit = text_of("source").unwrap_or_else(|| "Rain series (source not recorded)".into());
    let info = LayerInfo {
        name: rainmodel::LAYER.into(),
        kind: Some("series".into()),
        group: Some(GROUP.into()),
        file: rel.clone(),
        basis: Some("observed".into()),
        sha256: Some(sha256_hex(&csv)),
        variable: Some(rainmodel::PATCH_VAR.into()),
        units: Some("mm per month".into()),
        source: Some(format!("{credit} (retrieved {retrieved})")),
        license: text_of("license"),
        dictionary: Some(format!("{SERIES_DIR}/{DICTIONARY_FILE}")),
        ..LayerInfo::default()
    };
    let fresh: DocumentMut = layer_toml(&info)
        .parse()
        .map_err(|e| format!("the rain layer's table did not parse: {e}"))?;
    let table = fresh["landscape"]["layers"][rainmodel::LAYER].clone();
    let landscape = doc
        .get_mut("landscape")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| {
            "The rain was saved, but logos.toml has no [landscape] world, so the model cannot read it yet."
                .to_string()
        })?;
    if landscape.get("layers").is_none() {
        let mut layers = Table::new();
        layers.set_implicit(true);
        landscape.insert("layers", Item::Table(layers));
    }
    landscape
        .get_mut("layers")
        .and_then(Item::as_table_like_mut)
        .ok_or("[landscape.layers] is not a table")?
        .insert(rainmodel::LAYER, table);
    if landscape.get("groups").is_none() {
        let mut groups = Table::new();
        groups.set_implicit(false);
        landscape.insert("groups", Item::Table(groups));
    }
    let groups = landscape
        .get_mut("groups")
        .and_then(Item::as_table_like_mut)
        .ok_or("[landscape.groups] is not a table")?;
    match groups.get_mut(GROUP).and_then(Item::as_array_mut) {
        Some(members) => {
            if !members.iter().any(|m| m.as_str() == Some(rainmodel::LAYER)) {
                members.push(rainmodel::LAYER);
            }
        }
        None => {
            let mut members = toml_edit::Array::new();
            members.push(rainmodel::LAYER);
            groups.insert(GROUP, Item::Value(Value::Array(members)));
        }
    }
    let mut entry = Table::new();
    entry.insert("path", Item::Value(Value::from(rel.as_str())));
    entry.insert("role", Item::Value(Value::from("input")));
    entry.insert(
        "dictionary",
        Item::Value(Value::from(format!("{SERIES_DIR}/{DICTIONARY_FILE}"))),
    );
    entry.insert(
        "description",
        Item::Value(Value::from(
            text_of("description").unwrap_or_else(|| "Rain by month for the area".into()),
        )),
    );
    match doc.get_mut("files").and_then(Item::as_array_of_tables_mut) {
        Some(files) => {
            files.retain(|t| t.get("path").and_then(Item::as_str) != Some(rel.as_str()));
            files.push(entry);
        }
        None => {
            let mut files = ArrayOfTables::new();
            files.push(entry);
            doc.insert("files", Item::ArrayOfTables(files));
        }
    }
    std::fs::write(&path, doc.to_string()).map_err(|e| format!("{}: {e}", path.display()))?;
    let nls = folder.join(rainmodel::NLS_FILE);
    std::fs::write(&nls, rainmodel::generate_nls()).map_err(|e| format!("{}: {e}", nls.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use logos_geo::Envelope;
    use logos_geo::place::chirps::{Counts, Month, RainSeries, Stats, Version, write_series};
    use logos_geo::place::open::{Descriptor, LayerData};

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("logos-rainlayer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/relief")).unwrap();
        std::fs::write(
            dir.join("data/relief/elevation.asc"),
            "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 90\nNODATA_value -9999\n1 2\n3 4\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("logos.toml"),
            r#"[landscape.place]
crs = "WGS 84 / UTM zone 12N"
zone = 12
south = false
patch_size_m = 90.0
width = 2
height = 2
min_pxcor = 0
min_pycor = 0
envelope = [0.0, 180.0, 0.0, 180.0]

[landscape.world]
name = "Test world"
era = 1935

[landscape.groups]
land = ["relief"]

[landscape.era_sets.as-it-was]
land = 1935

[landscape.layers.relief]
kind = "relief"
group = "land"
file = "data/relief/elevation.asc"
basis = "stand-in"
"#,
        )
        .unwrap();
        dir
    }

    fn series() -> RainSeries {
        let months = (1990..=1994)
            .flat_map(|year| {
                (1..=12).map(move |month| Month {
                    year,
                    month,
                    mean: Some(f64::from(month) + 0.5),
                    valid: 1,
                })
            })
            .collect();
        RainSeries {
            version: Version::V3,
            area: Envelope::new(-0.52, -0.20, 38.60, 38.85),
            years: (1990, 1994),
            cols: 1,
            rows: 1,
            cell_degrees: 0.05,
            months,
            stats: Stats {
                files: 60,
                counts: Counts::default(),
                missing_files: 0,
                resumed: 0,
            },
        }
    }

    #[test]
    fn the_rain_becomes_a_layer_the_world_reads_and_the_panel_shows() {
        let dir = folder("layer");
        write_series(&dir, &series(), "2026-11-24").unwrap();
        register(&dir, "2026-11-24").unwrap();
        // A second Get replaces the layer: nothing is listed twice.
        register(&dir, "2026-11-25").unwrap();
        let toml = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
        assert_eq!(toml.matches("[landscape.layers.rain]").count(), 1, "{toml}");
        assert_eq!(toml.matches("[[files]]").count(), 1, "{toml}");
        assert_eq!(toml.matches("climate = [\"rain\"]").count(), 1, "{toml}");
        let world = Descriptor::read(&dir).unwrap();
        let LayerData::Rows { rows, .. } = world.load("rain", None).unwrap().data else {
            panic!("the rain is a series")
        };
        assert_eq!(rows.len(), 60);
        assert!(dir.join("rain.nls").is_file());
        // The units the generated rain.nls names (mm per month in the file) are the dictionary's.
        let dictionary =
            std::fs::read_to_string(dir.join("data/series/rain-monthly.dictionary.toml")).unwrap();
        assert!(dictionary.contains("millimeters per month"), "{dictionary}");
        assert!(
            std::fs::read_to_string(dir.join("rain.nls"))
                .unwrap()
                .contains("millimeters per YEAR")
        );
        // The Data panel: source with its credit, the license and the years.
        let info = crate::view3d::gislayers::world_info(&dir).unwrap();
        let rain = info.layers.iter().find(|l| l.name == "rain").unwrap();
        assert_eq!(rain.kind, "series");
        assert_eq!(rain.span, Some([1990.0, 1994.0]));
        assert!(
            rain.source.as_deref().unwrap().contains("CHIRPS"),
            "{:?}",
            rain.source
        );
        assert!(
            rain.license
                .as_deref()
                .unwrap()
                .contains("Creative Commons"),
            "{:?}",
            rain.license
        );
    }

    #[test]
    fn a_model_without_a_world_keeps_the_files_and_says_it_cannot_read_them() {
        let dir = std::env::temp_dir().join(format!("logos-rainlayer-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_series(&dir, &series(), "2026-11-24").unwrap();
        let note = register(&dir, "2026-11-24").unwrap_err();
        assert!(note.contains("cannot read it yet"), "{note}");
    }
}
