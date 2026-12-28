//! What `logos.toml` keeps of a layer a model's author added, and what switching the era set
//! leaves alone (rewriting the whole `[landscape]` table would drop every key
//! `LayerInfo` does not hold).

use std::path::PathBuf;

use logos_geo::place::open::{Descriptor, LayerInfo, layer_toml, write_descriptor, write_era_set};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("logos-open-fields-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    dir
}

const TOML: &str = r#"[project]
model = "m.nlogox"

[landscape.place]
crs = "WGS 84 / UTM zone 12N"
zone = 12
south = false
patch_size_m = 90.0
width = 4
height = 3
envelope = [0.0, 360.0, 0.0, 270.0]

[[landscape.place.sources]]
name = "Copernicus DEM GLO-30"

[landscape.world]
name = "Test world"
era = 1935
era_set = "as-it-was"
mixed_eras = false

[landscape.groups]
land = ["relief"]
weather = ["wind"]

[landscape.era_sets.as-it-was]
weather = 1935

[landscape.era_sets.weather-2017]
weather = 2017

[landscape.layers.relief]
kind = "relief"
group = "land"
file = "data/relief.asc"
basis = "observed"

[landscape.layers.wind]
kind = "series"
group = "weather"
file = "data/wind.csv"
basis = "observed"

[landscape.layers.wind.variants.2017]
file = "data/wind-2017.csv"

[landscape.layers.terraces]
kind = "relief"
group = "land"
era = 1912
era_to = 1920
file = "data/terraces/terraces.asc"
basis = "observed"
variable = "elevation"
units = "m"
source = "Smith, J. (2019). Field survey."
license = "CC BY 4.0"
attested = true
attested_on = "2026-11-24"
added_by = "user"
site_answer = "no"
dictionary = "data/terraces/terraces.dictionary.toml"

[[files]]
path = "data/terraces/terraces.asc"
role = "input"
"#;

#[test]
fn a_layers_credit_and_flags_are_read() {
    let dir = folder("read");
    let d = Descriptor::parse(&dir, TOML).unwrap();
    let t = d.layer("terraces").unwrap();
    assert_eq!(t.source.as_deref(), Some("Smith, J. (2019). Field survey."));
    assert_eq!(t.license.as_deref(), Some("CC BY 4.0"));
    assert_eq!(t.attested, Some(true));
    assert_eq!(t.attested_on.as_deref(), Some("2026-11-24"));
    assert_eq!(t.added_by.as_deref(), Some("user"));
    assert_eq!(t.variable.as_deref(), Some("elevation"));
    assert_eq!(t.units.as_deref(), Some("m"));
    assert_eq!(t.era_to, Some(1920.0));
    assert_eq!(t.site_answer.as_deref(), Some("no"));
    assert_eq!(
        t.dictionary.as_deref(),
        Some("data/terraces/terraces.dictionary.toml")
    );
    assert_eq!(d.layer("relief").unwrap().source, None);
}

#[test]
fn write_descriptor_keeps_what_an_added_layer_recorded() {
    let dir = folder("rewrite");
    std::fs::write(dir.join("logos.toml"), TOML).unwrap();
    let d = Descriptor::read(&dir).unwrap();
    write_descriptor(&d, None).unwrap();
    let after = Descriptor::read(&dir).unwrap();
    assert_eq!(
        after.layers, d.layers,
        "every field of every layer survives"
    );
    let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    assert!(text.contains("[project]"), "other tables stay");
    assert!(text.contains("[[files]]"));
}

#[test]
fn layer_toml_reads_back_as_the_layer() {
    let dir = folder("layer");
    let d = Descriptor::parse(&dir, TOML).unwrap();
    let layer: &LayerInfo = d.layer("terraces").unwrap();
    let text = format!(
        "[landscape.place]\npatch_size_m = 90.0\nwidth = 4\nheight = 3\n\n{}",
        layer_toml(layer)
    );
    let back = Descriptor::parse(&dir, &text).unwrap();
    assert_eq!(back.layer("terraces").unwrap(), layer);
}

#[test]
fn switching_the_era_set_edits_two_keys_and_nothing_else() {
    let dir = folder("era-set");
    std::fs::write(dir.join("logos.toml"), TOML).unwrap();
    let d = write_era_set(&dir, "weather-2017").unwrap();
    assert_eq!(d.era_set.as_deref(), Some("weather-2017"));
    let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    // The import's record of its sources, the [project] table and the added layer's keys stay.
    assert!(text.contains("[[landscape.place.sources]]"));
    assert!(text.contains("zone = 12"));
    assert!(text.contains("[project]"));
    assert!(text.contains("attested = true"));
    assert!(text.contains("source = \"Smith, J. (2019). Field survey.\""));
    assert!(text.contains("era_set = \"weather-2017\""));
    assert!(text.contains("mixed_eras = true"), "{text}");
    let before: Vec<&str> = TOML.lines().collect();
    let after: Vec<&str> = text.lines().collect();
    assert_eq!(before.len(), after.len());
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!(changed, 2, "only era_set and mixed_eras changed");
    // A set the file does not name is refused and writes nothing.
    assert!(write_era_set(&dir, "nope").is_err());
    assert_eq!(
        std::fs::read_to_string(dir.join("logos.toml")).unwrap(),
        text
    );
}
