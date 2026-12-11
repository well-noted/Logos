//! The world built from each conformance model (`corpus/conformance.toml`): its declarations
//! and its view give a layout and a world, with no name refused. When the model's recording
//! from NetLogo is kept, the world's variables are compared with
//! the recorded ones.

use std::path::{Path, PathBuf};

use logos_engine_native::{BreedId, Layout, Topology, World};
use logos_nlogox::Nlogox;
use logos_nlogox::widgets::WidgetData;
use serde_json::Value as Json;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

fn toml_file(path: &Path) -> toml::Table {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    text.parse()
        .unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

/// The conformance models' ids and where each file is, from the manifest.
fn conformance_models(netlogo_home: Option<&Path>) -> Vec<(String, Option<PathBuf>)> {
    let list = toml_file(&corpus().join("conformance.toml"));
    let manifest = toml_file(&corpus().join("manifest.toml"));
    let entries = manifest["model"].as_array().unwrap();
    list["model"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let id = m["id"].as_str().unwrap().to_owned();
            let entry = entries
                .iter()
                .find(|e| e["id"].as_str() == Some(&id))
                .unwrap_or_else(|| panic!("{id} is not in the manifest"));
            let path = entry["path"].as_str().unwrap();
            let file = match entry["source"].as_str().unwrap() {
                "repo" => Some(corpus().join(path)),
                "netlogo-install" => netlogo_home.map(|h| h.join(path)),
                other => panic!("{id}: unexpected source {other}"),
            };
            (id, file)
        })
        .collect()
}

/// The model's world: declarations from its code and included files, globals from its
/// interface, size and wrapping from its view.
fn world_of(file: &Path) -> World {
    let text = std::fs::read_to_string(file).unwrap();
    let model = Nlogox::parse(text).unwrap();
    let code = model.code().unwrap();
    let mut sources = vec![code.clone()];
    for include in logos_syntax::structure_of([code.as_str()]).includes {
        let path = file.parent().unwrap().join(include);
        sources.push(std::fs::read_to_string(&path).unwrap());
    }
    let structure = logos_syntax::structure_of(sources.iter().map(String::as_str));
    let widgets = model.typed_widgets();
    let interface: Vec<String> = widgets
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_owned))
        .collect();
    let topology = widgets
        .iter()
        .find_map(|w| match w.data {
            WidgetData::View {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
                wrap_x,
                wrap_y,
                ..
            } => Some(
                Topology::new(
                    (min_pxcor, max_pxcor),
                    (min_pycor, max_pycor),
                    wrap_x,
                    wrap_y,
                )
                .unwrap(),
            ),
            _ => None,
        })
        .expect("a view");
    let layout =
        Layout::new(&structure, &interface).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    World::new(topology, layout, 42)
}

fn lower(names: Vec<&str>) -> Vec<String> {
    names.into_iter().map(str::to_lowercase).collect()
}

/// The world's variables against a recording's `variables`: the same names for patches and
/// for every breed in the same order, and the same globals apart from the observer's
/// built-in ones the recording lists first.
fn check_against_recording(id: &str, world: &World, recording: &Json) {
    let vars = &recording["variables"];
    let names = |v: &Json| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(&vars["patches"]),
        lower(world.patch_var_names()),
        "{id}: patches"
    );
    let layout = world.layout();
    for (i, breed) in layout.breeds.iter().enumerate() {
        let breed_id = BreedId(i as u16);
        let (kind, ours) = if breed.is_link {
            ("links", lower(world.link_var_names(breed_id)))
        } else {
            ("turtles", lower(world.turtle_var_names(breed_id)))
        };
        let recorded = &vars[kind][breed.name.to_lowercase()];
        assert_eq!(names(recorded), ours, "{id}: {}", breed.name);
    }
    let mut recorded = names(&vars["globals"]);
    let mut ours: Vec<String> = layout.globals.iter().map(|g| g.to_lowercase()).collect();
    recorded.retain(|g| ours.contains(g));
    recorded.sort();
    ours.sort();
    assert_eq!(recorded, ours, "{id}: globals");
}

fn check(id: &str, file: &Path) {
    let world = world_of(file);
    let t = world.topology();
    assert_eq!(
        world.patch_count(),
        (t.width() * t.height()) as usize,
        "{id}"
    );
    let recording = corpus().join(format!("reference/conformance/{id}.json"));
    if let Ok(text) = std::fs::read_to_string(&recording) {
        let recording: Json = serde_json::from_str(&text).unwrap();
        if !recording["netlogo"]
            .as_str()
            .unwrap_or_default()
            .contains("mock")
        {
            check_against_recording(id, &world, &recording);
        }
    }
}

#[test]
fn the_repository_models_have_worlds() {
    let repo: Vec<(String, PathBuf)> = conformance_models(None)
        .into_iter()
        .filter_map(|(id, file)| file.map(|f| (id, f)))
        .collect();
    assert!(repo.iter().any(|(id, _)| id == "aa4-combined"), "{repo:?}");
    for (id, file) in repo {
        check(&id, &file);
    }
}

#[test]
#[ignore = "needs the NetLogo 7.0.4 Models Library; set LOGOS_NETLOGO_HOME"]
fn every_conformance_model_has_a_world() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4")
        .expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let models = conformance_models(Some(&home));
    assert!(models.len() >= 24, "{} models", models.len());
    for (id, file) in models {
        check(&id, &file.unwrap());
    }
}
