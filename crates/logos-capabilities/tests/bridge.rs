//! The Logos LLM bridge's capabilities on a copy of AA4: adding it, reading
//! its settings with the keys they need, and writing them.

use std::path::Path;

use logos_capabilities::{Actor, Channel, Layer, Mode, Permissions};
use logos_nlogox::Nlogox;
use serde_json::json;

mod common;
use common::*;

const MODEL: &str = "AA4-Combined.nlogox";

fn editing(dir: &Path) -> (Layer, u64) {
    let layer = Layer::new(Box::new(TestHost::new()));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeRunningOrSpending,
            ..Permissions::default()
        },
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    (layer, s)
}

#[test]
fn adds_the_bridge_and_edits_its_settings() {
    let dir = aa4();
    let (layer, s) = editing(dir.path());
    let before = call(&layer, s, "llm_bridge.settings", json!({}));
    assert_eq!(before["present"], false);
    assert_eq!(before["included"], false);

    let added = call(
        &layer,
        s,
        "llm_bridge.add",
        json!({ "provider": { "kind": "anthropic", "model": "claude-sonnet-4-6" }, "agent_type": "households" }),
    );
    for f in ["logos-llm.nls", "logos_llm.py", "logos-llm.toml"] {
        assert!(dir.path().join(f).is_file(), "{f}");
    }
    let code = Nlogox::parse(std::fs::read_to_string(dir.path().join(MODEL)).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert!(
        code.contains("\"logos-llm.nls\"") && code.contains(" py"),
        "{}",
        &code[..300]
    );
    assert_eq!(added["change"]["unchanged"], false);

    let state = call(&layer, s, "llm_bridge.settings", json!({}));
    assert_eq!(state["present"], true);
    assert_eq!(state["included"], true);
    assert_eq!(state["settings"]["provider"]["model"], "claude-sonnet-4-6");
    assert!(state["settings"]["agents"]["households"].is_object());
    // The key the settings need, and whether a run would get it; never its value.
    assert_eq!(state["keys"][0]["name"], "ANTHROPIC_API_KEY");

    let mut settings = state["settings"].clone();
    settings["agents"]["households"]["prompt"] = json!("You have [food-storage] food.");
    settings["agents"]["households"]["response"] = json!("choice");
    settings["agents"]["households"]["options"] = json!(["stay", "move"]);
    settings["decisions"]["migrate"] = json!({ "kind": "choice", "provider": "jev",
        "options": [{ "name": "stay" }, { "name": "move" }], "pick": "sample" });
    let change = call(
        &layer,
        s,
        "llm_bridge.set_settings",
        json!({ "settings": settings }),
    );
    assert_eq!(change["unchanged"], false);
    let text = std::fs::read_to_string(dir.path().join("logos-llm.toml")).unwrap();
    assert!(
        text.contains("prompt = \"You have [food-storage] food.\""),
        "{text}"
    );
    let back = call(&layer, s, "llm_bridge.settings", json!({}));
    assert_eq!(
        back["settings"]["agents"]["households"]["options"],
        json!(["stay", "move"])
    );
    let names: Vec<&str> = back["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["ANTHROPIC_API_KEY", "JEV_API_KEY"]);

    // Adding again changes nothing in the code and keeps the settings.
    let again = call(&layer, s, "llm_bridge.add", json!({}));
    assert_eq!(again["change"]["unchanged"], true);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("logos-llm.toml")).unwrap(),
        text
    );
}
