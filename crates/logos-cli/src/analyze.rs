//! `logos analyze`: the statistics on run outputs, from the command line. Each one is the
//! `analysis.*` capability of the same name, called on the same code the app, the assistant,
//! the local API and notebooks reach, so the numbers are the same everywhere.

use std::io::Read;

use logos_capabilities::{Actor, Channel, DiskHost, Layer, NoEnvironment};
use serde_json::Value;

pub const USAGE: &str = "\
  logos analyze --list
  logos analyze NAME [--json TEXT | --file FILE | -]

  analyze        compute a statistic of numbers you give as JSON and print the result as JSON:
                 morans_i, ripley, inequality, aoristic, power_spectrum, dfa, brainerd_robinson,
                 brainerd_robinson_network, sum_calibration, paired_comparison (`logos analyze
                 --list` says what each takes)
    --list         every analysis with its description and parameters
    --json TEXT    the parameters, as a JSON object
    --file FILE    the parameters, read from a JSON file (`-` for standard input)";

fn layer() -> Layer {
    Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment))))
}

/// `morans_i`, `morans-i` and `analysis.morans_i` all name the same capability.
pub fn capability_name(word: &str) -> String {
    let w = word.strip_prefix("analysis.").unwrap_or(word);
    format!("analysis.{}", w.replace('-', "_"))
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let layer = layer();
    match args {
        ["--list"] => {
            for c in layer.table() {
                if c.name
                    .strip_prefix("analysis.")
                    .is_some_and(|n| logos_capabilities::analysis::NAMES.contains(&n))
                {
                    println!(
                        "{}\n  {}",
                        c.name.trim_start_matches("analysis."),
                        c.description
                    );
                    if let Some(props) = c.params.get("properties").and_then(Value::as_object) {
                        let names: Vec<&str> = props.keys().map(String::as_str).collect();
                        println!("  takes: {}", names.join(", "));
                    }
                }
            }
            Ok(())
        }
        [] | ["-h" | "--help" | "help"] => {
            println!("{USAGE}");
            Ok(())
        }
        [name, rest @ ..] => {
            let text = match rest {
                ["--json", t] => (*t).to_owned(),
                ["--file", "-"] | ["-"] => {
                    let mut s = String::new();
                    std::io::stdin()
                        .read_to_string(&mut s)
                        .map_err(|e| e.to_string())?;
                    s
                }
                ["--file", f] => std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?,
                _ => {
                    return Err(format!(
                        "give the parameters with --json or --file\n\n{USAGE}"
                    ));
                }
            };
            let params: Value =
                serde_json::from_str(&text).map_err(|e| format!("the parameters: {e}"))?;
            let id = layer.open_session(Actor::User, Channel::App, None);
            let out = layer
                .call(id, &capability_name(name), params)
                .map_err(|e| e.message)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?
            );
            Ok(())
        }
    }
}
