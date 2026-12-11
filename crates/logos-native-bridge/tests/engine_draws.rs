//! A diagnostic for the random streams of NetLogo and the native engine: runs `random-seed
//! SEED <command>` on a model and prints a reporter's numbers, to set beside the same run in
//! NetLogo 7.0.4. Driven by environment variables:
//!
//! `DRAWS_MODEL` (path), `DRAWS_SEED`, `DRAWS_COMMAND`, `DRAWS_REPORTER` (a list of numbers) and,
//! when the model's interface globals need setting first, `DRAWS_PRELUDE` (commands to run before
//! the seed).

use std::time::Duration;

use logos_bridge_client::protocol::WorkspaceId;
use serde_json::{Value as Json, json};

fn flat(value: &Json) -> Vec<f64> {
    match value {
        Json::Number(n) => vec![n.as_f64().unwrap()],
        Json::Array(items) => items.iter().flat_map(flat).collect(),
        _ => vec![f64::NAN],
    }
}

#[test]
#[ignore = "a diagnostic: needs DRAWS_MODEL, DRAWS_SEED, DRAWS_COMMAND and DRAWS_REPORTER"]
fn the_engines_numbers_after_a_command() {
    let Ok(model) = std::env::var("DRAWS_MODEL") else {
        eprintln!("skipped: DRAWS_MODEL is not set");
        return;
    };
    let seed = std::env::var("DRAWS_SEED").unwrap_or_else(|_| "11".into());
    let command = std::env::var("DRAWS_COMMAND").unwrap_or_else(|_| "setup".into());
    let reporter = std::env::var("DRAWS_REPORTER").expect("DRAWS_REPORTER");
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let opened = bridge
        .open(std::path::Path::new(&model))
        .expect("the model opens");
    assert!(opened.compiled, "does not compile: {:?}", opened.errors);
    let workspace: WorkspaceId = opened.workspace;
    // Commands to run first, for a model with interface globals to set (`DRAWS_PRELUDE`).
    let mut sources: Vec<String> = std::env::var("DRAWS_PRELUDE").ok().into_iter().collect();
    sources.push(format!("random-seed {seed} {command}"));
    for source in sources {
        bridge
            .command_with_timeout(workspace, &source, Duration::from_secs(1800))
            .unwrap_or_else(|e| panic!("{source}: {e}"));
    }
    let observed = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": workspace, "reporters": [reporter] }),
            Duration::from_secs(600),
        )
        .expect("observe");
    let value = &observed["values"][0];
    match value.get("ok") {
        Some(v) => println!(
            "ENGINE {}",
            flat(v)
                .iter()
                .map(|x| format!("{x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        None => panic!("{reporter}: {}", value["error"]),
    }
}
