//! `cargo xtask conformance record`: reference recordings from NetLogo for the native engine's
//! conformance tests.
//!
//! The model list is `corpus/conformance.toml`. The output format is documented in
//! `corpus/reference/conformance/README.md`. Everything is read through the bridge's existing
//! protocol: the world through `workspace.observe`, `go` through `workspace.run` (so a `stop`
//! at the top level of `go` ends the recording as it ends a forever button), and the random
//! number sequences through `workspace.command` on the model's main generator.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use logos_bridge_client::protocol::{RunEnd, RunStreams, WorkspaceId};
use logos_bridge_client::{Bridge, BridgeConfig};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use crate::corpus::{self, Manifest, Roots, Status};

/// Version of the files this module writes. Raise it when their shape changes.
pub const FORMAT: u64 = 1;

/// How long one setup, one stretch of `go` iterations or one world dump may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(3600);

/// Names of the anonymous procedure arguments in the dump reporters. Unusual on purpose, so
/// they can't shadow a model's own names.
const AGENT_ARG: &str = "logos-rec-agent";
const VALUE_ARG: &str = "logos-rec-value";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    /// NetLogo version the recordings are made with.
    pub netlogo: String,
    /// Passed to `random-seed` before setup.
    pub seed: i64,
    /// Counts of `go` iterations after which the world is dumped; 0 is right after setup.
    pub snapshots: Vec<u64>,
    /// How many other seeds (1, 2, ... except `seed`) each model is also recorded at, for the
    /// statistical second gate. 0 records none.
    #[serde(default)]
    pub other_seeds: u32,
    /// The count of `go` iterations the other seeds run (fewer when `go` stops itself).
    #[serde(default = "default_seed_iterations")]
    pub seed_iterations: u64,
    #[serde(rename = "model", default)]
    pub models: Vec<ModelRun>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRun {
    /// A `manifest.toml` model id.
    pub id: String,
    /// SHA-256 of the model file the recordings were made from; the engine labels read
    /// it, and `check_against` requires it to be the manifest's.
    pub sha256: String,
    #[serde(default = "default_setup")]
    pub setup: String,
    #[serde(default = "default_go")]
    pub go: String,
    /// Replaces the file-wide `snapshots` for this model.
    pub snapshots: Option<Vec<u64>>,
    /// A global the model seeds itself from (AA4-Combined's `run-seed`): the other seeds set
    /// it before setup, as its slider would be set.
    pub seed_global: Option<String>,
}

fn default_seed_iterations() -> u64 {
    25
}

fn default_setup() -> String {
    "setup".into()
}

fn default_go() -> String {
    "go".into()
}

impl Config {
    pub fn load(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let config: Config =
            toml::from_str(&text).with_context(|| format!("cannot parse {}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if self.version != 1 {
            bail!("unsupported conformance config version {}", self.version);
        }
        check_snapshots("snapshots", &self.snapshots)?;
        let mut seen = std::collections::HashSet::new();
        for m in &self.models {
            if !seen.insert(&m.id) {
                bail!("model `{}` is listed twice", m.id);
            }
            if let Some(s) = &m.snapshots {
                check_snapshots(&format!("snapshots of `{}`", m.id), s)?;
            }
        }
        Ok(())
    }

    /// Checks that every model is in the manifest.
    pub fn check_against(&self, manifest: &Manifest) -> Result<()> {
        for m in &self.models {
            let Some(entry) = manifest.models.iter().find(|e| e.id == m.id) else {
                bail!("model `{}` is not in corpus/manifest.toml", m.id);
            };
            if entry.sha256 != m.sha256 {
                bail!(
                    "model `{}`: sha256 in corpus/conformance.toml is not the manifest's",
                    m.id
                );
            }
        }
        Ok(())
    }
}

fn check_snapshots(what: &str, s: &[u64]) -> Result<()> {
    if s.first() != Some(&0) {
        bail!("{what} must start with 0 (the state after setup)");
    }
    if s.windows(2).any(|w| w[0] >= w[1]) {
        bail!("{what} must be strictly increasing");
    }
    Ok(())
}

pub struct Options {
    pub out_dir: PathBuf,
    /// Record only the other seeds (`seeds.json`), leaving the rest as it is.
    pub seeds_only: bool,
    /// Record only these model ids. Empty means every model.
    pub only: Vec<String>,
}

/// Starts the bridge for `config.netlogo`: `LOGOS_NETLOGO_HOME` or the default install, and
/// `LOGOS_BRIDGE_JAR` or `bridge/build/libs` in this checkout.
pub fn bridge_config(repo_root: &Path, netlogo: &str) -> Result<BridgeConfig> {
    let Some(home) = crate::netlogo::find_home(netlogo) else {
        bail!("NetLogo {netlogo} not found; set LOGOS_NETLOGO_HOME");
    };
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root.join("bridge/build/libs/logos-bridge-0.0.0.jar"));
    let config = BridgeConfig::new(home, netlogo, jar);
    config.check().map_err(anyhow::Error::msg)?;
    Ok(config)
}

/// Records every selected model, the random number sequences and the primitive table into
/// `opts.out_dir`, then rewrites its `index.json`. Returns false when a model failed; the
/// others are still recorded.
pub fn record(
    bridge: &Bridge,
    config: &Config,
    manifest: &Manifest,
    roots: &Roots,
    opts: &Options,
) -> Result<bool> {
    let hello = bridge.hello();
    let netlogo = hello.netlogo_version.clone().unwrap_or_default();
    if !netlogo.contains(&config.netlogo) {
        bail!(
            "the bridge runs NetLogo `{netlogo}`, but the config asks for {}",
            config.netlogo
        );
    }
    for id in &opts.only {
        if !config.models.iter().any(|m| &m.id == id) {
            bail!("`{id}` is not in corpus/conformance.toml");
        }
    }
    std::fs::create_dir_all(&opts.out_dir)
        .with_context(|| format!("cannot create {}", opts.out_dir.display()))?;
    let header = json!({
        "format": FORMAT,
        "netlogo": netlogo,
        "bridge": hello.bridge_version,
        "java": format!("{} ({})", hello.java_version, hello.java_vendor),
    });

    if opts.seeds_only {
        let ok = record_all_seeds(bridge, config, manifest, roots, opts, &header)?;
        write_index(&opts.out_dir, &header)?;
        return Ok(ok);
    }

    println!("primitive table");
    let primitives = bridge
        .call(
            "engine.primitives",
            json!({ "extensions": [] }),
            STEP_TIMEOUT,
        )
        .context("engine.primitives failed")?;
    let mut file = header.clone();
    file["primitives"] = primitives.clone();
    write_json(&opts.out_dir.join("primitives.json"), &file)?;
    // With the gis extension's primitives as well, so the engine's tests can compile models
    // that use `gis:` without NetLogo (test data).
    let mut file = header.clone();
    file["primitives"] = bridge
        .call(
            "engine.primitives",
            json!({ "extensions": ["gis"] }),
            STEP_TIMEOUT,
        )
        .context("engine.primitives with the gis extension failed")?;
    write_json(&opts.out_dir.join("primitives-gis.json"), &file)?;

    let variables = &primitives["agentVariables"];
    let builtins = Builtins {
        observer: names(&variables["observer"]),
        turtle: names(&variables["turtle"]),
        patch: names(&variables["patch"]),
        link: names(&variables["link"]),
    };

    println!("random number sequences");
    let mut file = header.clone();
    file["sequences"] = random_sequences(bridge, config.seed)?;
    write_json(&opts.out_dir.join("random.json"), &file)?;

    let mut ok = true;
    for run in &config.models {
        if !opts.only.is_empty() && !opts.only.contains(&run.id) {
            continue;
        }
        print!("{} ... ", run.id);
        match record_model(bridge, config, run, manifest, roots, &builtins, &header) {
            Ok((file, summary)) => {
                write_json(&opts.out_dir.join(format!("{}.json", run.id)), &file)?;
                println!("{summary}");
            }
            Err(e) => {
                ok = false;
                println!("FAILED: {e:#}");
            }
        }
    }
    let seeds_ok = record_all_seeds(bridge, config, manifest, roots, opts, &header)?;
    write_index(&opts.out_dir, &header)?;
    Ok(ok && seeds_ok)
}

fn names(list: &Json) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["name"].as_str())
        .map(str::to_lowercase)
        .collect()
}

/// NetLogo's built-in variables for each kind of agent, in NetLogo's order.
struct Builtins {
    observer: Vec<String>,
    turtle: Vec<String>,
    patch: Vec<String>,
    link: Vec<String>,
}

/// The variables of every kind of agent in one model, and the reporters that dump them.
struct Layout {
    globals: Vec<String>,
    patches: Vec<String>,
    /// Breed name ("turtles" for turtles without a breed), its agentset and its variables.
    turtles: Vec<(String, String, Vec<String>)>,
    links: Vec<(String, String, Vec<String>)>,
}

impl Layout {
    fn new(program: &logos_bridge_client::protocol::ProgramResult, b: &Builtins) -> Layout {
        let lower = |v: &[String]| v.iter().map(|s| s.to_lowercase()).collect::<Vec<_>>();
        let mut globals = b.observer.clone();
        for g in lower(&program.globals)
            .into_iter()
            .chain(lower(&program.interface_globals))
        {
            if !globals.contains(&g) {
                globals.push(g);
            }
        }
        let with = |base: &[String], own: &[String], extra: &[String]| {
            let mut v = base.to_vec();
            v.extend(lower(own));
            v.extend(lower(extra));
            v
        };
        // Agents without a breed. NetLogo compares agentsets by their members, so
        // `breed = turtles` is also true for a breed that holds every turtle; the breed's
        // name tells them apart.
        let mut turtles = vec![(
            "turtles".to_owned(),
            "turtles with [(word breed) = \"turtles\"]".to_owned(),
            with(&b.turtle, &program.turtles_own, &[]),
        )];
        let mut links = vec![(
            "links".to_owned(),
            "links with [(word breed) = \"links\"]".to_owned(),
            with(&b.link, &program.links_own, &[]),
        )];
        for breed in &program.breeds {
            let name = breed.name.to_lowercase();
            if breed.is_link_breed {
                let vars = with(&b.link, &program.links_own, &breed.owns);
                links.push((name.clone(), name, vars));
            } else {
                let vars = with(&b.turtle, &program.turtles_own, &breed.owns);
                turtles.push((name.clone(), name, vars));
            }
        }
        Layout {
            globals,
            patches: with(&b.patch, &program.patches_own, &[]),
            turtles,
            links,
        }
    }

    fn variables(&self) -> Json {
        let breeds = |v: &[(String, String, Vec<String>)]| {
            v.iter()
                .map(|(name, _, vars)| (name.clone(), json!(vars)))
                .collect::<Map<_, _>>()
        };
        json!({
            "globals": self.globals,
            "turtles": breeds(&self.turtles),
            "patches": self.patches,
            "links": breeds(&self.links),
        })
    }

    /// Reporters in the order `dump` reads them: globals (left out when there are none),
    /// patches, each turtle breed, each link breed.
    fn reporters(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.globals.is_empty() {
            out.push(row(&self.globals));
        }
        out.push(rows("patches", &self.patches));
        for (_, set, vars) in self.turtles.iter().chain(&self.links) {
            out.push(rows(set, vars));
        }
        out
    }
}

/// The variables' values, each tagged so agentsets keep their members: `[0, value]` for any
/// value but an agentset, `[1, agentset, sorted members]` for an agentset. `breed` is written
/// as its name, since its members are the whole breed.
///
/// The values go through an anonymous reporter because NetLogo checks types when it
/// compiles: `sort pxcor` is rejected even where `is-agentset? pxcor` would be false, while
/// the argument of an anonymous reporter may hold any type.
fn row(vars: &[String]) -> String {
    let values: Vec<&str> = vars
        .iter()
        .map(|v| {
            if v == "breed" {
                "(word breed)"
            } else {
                v.as_str()
            }
        })
        .collect();
    let v = VALUE_ARG;
    format!(
        "map [{v} -> ifelse-value is-agentset? {v} [(list 1 {v} sort {v})] [(list 0 {v})]] (list {})",
        values.join(" ")
    )
}

/// Every agent of `set` in NetLogo's `sort` order (turtles by who, patches from the top left
/// row by row, links by their ends), one row of encoded variables each.
fn rows(set: &str, vars: &[String]) -> String {
    format!(
        "map [{AGENT_ARG} -> [{}] of {AGENT_ARG}] sort {set}",
        row(vars)
    )
}

/// Undoes `encode` for one cell. NetLogo numbers are doubles, so the tag arrives as `0.0`.
fn decode(cell: &Json) -> Result<Json> {
    match cell.as_array().map(Vec::as_slice) {
        Some([tag, value]) if tag.as_f64() == Some(0.0) => Ok(value.clone()),
        Some([tag, set, members]) if tag.as_f64() == Some(1.0) => {
            let mut set = set.clone();
            let Some(obj) = set.as_object_mut() else {
                bail!("expected an agentset, got {set}");
            };
            obj.insert("members".into(), members.clone());
            Ok(set)
        }
        _ => bail!("unexpected cell {cell}"),
    }
}

fn decode_row(row: &Json, width: usize) -> Result<Json> {
    let Some(cells) = row.as_array() else {
        bail!("expected a row, got {row}");
    };
    if cells.len() != width {
        bail!("expected {width} values in a row, got {}", cells.len());
    }
    Ok(Json::Array(
        cells.iter().map(decode).collect::<Result<Vec<_>>>()?,
    ))
}

fn decode_rows(rows: &Json, width: usize) -> Result<Json> {
    let Some(rows) = rows.as_array() else {
        bail!("expected a list of rows, got {rows}");
    };
    Ok(Json::Array(
        rows.iter()
            .map(|r| decode_row(r, width))
            .collect::<Result<Vec<_>>>()?,
    ))
}

fn observe(bridge: &Bridge, ws: WorkspaceId, reporters: &[String]) -> Result<(Json, Vec<Json>)> {
    let result = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": reporters }),
            STEP_TIMEOUT,
        )
        .context("workspace.observe failed")?;
    let mut values = Vec::new();
    for (i, v) in result["values"]
        .as_array()
        .context("workspace.observe gave no values")?
        .iter()
        .enumerate()
    {
        match v.get("ok") {
            Some(ok) => values.push(ok.clone()),
            None => bail!(
                "reporter {i} failed: {}\nreporter: {}",
                v.get("error").unwrap_or(v),
                reporters.get(i).map(String::as_str).unwrap_or("")
            ),
        }
    }
    if values.len() != reporters.len() {
        bail!("asked for {} values, got {}", reporters.len(), values.len());
    }
    Ok((result["ticks"].clone(), values))
}

fn dump(bridge: &Bridge, ws: WorkspaceId, layout: &Layout, iterations: u64) -> Result<Json> {
    let (ticks, values) = observe(bridge, ws, &layout.reporters())?;
    let mut values = values.iter();
    let mut next = || values.next().expect("one value per reporter");
    let globals = if layout.globals.is_empty() {
        json!([])
    } else {
        decode_row(next(), layout.globals.len()).context("globals")?
    };
    let patches = decode_rows(next(), layout.patches.len()).context("patches")?;
    let mut breeds = |list: &[(String, String, Vec<String>)]| -> Result<Map<String, Json>> {
        let mut out = Map::new();
        for (name, _, vars) in list {
            let rows = decode_rows(next(), vars.len()).with_context(|| name.clone())?;
            out.insert(name.clone(), rows);
        }
        Ok(out)
    };
    let turtles = breeds(&layout.turtles)?;
    let links = breeds(&layout.links)?;
    Ok(json!({
        "iterations": iterations,
        "ticks": ticks,
        "globals": globals,
        "turtles": turtles,
        "patches": patches,
        "links": links,
    }))
}

fn record_model(
    bridge: &Bridge,
    config: &Config,
    run: &ModelRun,
    manifest: &Manifest,
    roots: &Roots,
    builtins: &Builtins,
    header: &Json,
) -> Result<(Json, String)> {
    let entry = manifest
        .models
        .iter()
        .find(|e| e.id == run.id)
        .with_context(|| format!("`{}` is not in corpus/manifest.toml", run.id))?;
    match corpus::check_model(roots, entry)? {
        Status::Ok => {}
        Status::Missing => bail!(
            "not found at {}",
            roots
                .locate(entry)
                .map_or(entry.path.clone(), |p| p.display().to_string())
        ),
        Status::HashMismatch { actual } => {
            bail!("{} has hash {actual}, not the manifest's", entry.path)
        }
        Status::Unavailable(reason) => bail!("{reason}"),
    }
    let path = roots.locate(entry).map_err(anyhow::Error::msg)?;
    let opened = bridge.open(&path).context("workspace.open failed")?;
    let ws = opened.workspace;
    let result = (|| {
        if !opened.compiled {
            let errors: Vec<&str> = opened.errors.iter().map(|e| e.message.as_str()).collect();
            bail!("the model does not compile: {}", errors.join("; "));
        }
        let program = bridge.program(ws).context("workspace.program failed")?;
        let layout = Layout::new(&program, builtins);
        let snapshots = run.snapshots.as_deref().unwrap_or(&config.snapshots);

        bridge
            .command_with_timeout(ws, &format!("random-seed {}", config.seed), STEP_TIMEOUT)
            .context("random-seed failed")?;
        bridge
            .command_with_timeout(ws, &run.setup, STEP_TIMEOUT)
            .context("setup failed")?;
        let mut dumps = vec![dump(bridge, ws, &layout, 0).context("dump after setup")?];
        let mut done = 0;
        let mut end = "completed";
        for &target in &snapshots[1..] {
            let id = bridge
                .run(ws, &run.go, Some(target - done), &RunStreams::default())
                .context("workspace.run failed")?;
            let finished = bridge
                .wait_run_finished(ws, id, STEP_TIMEOUT)
                .context("waiting for the run")?;
            done += finished.iterations;
            match finished.reason {
                RunEnd::Completed => {
                    dumps.push(dump(bridge, ws, &layout, done)?);
                }
                RunEnd::Stopped => {
                    // The world after the iteration that stopped, as NetLogo leaves it.
                    dumps.push(dump(bridge, ws, &layout, done)?);
                    end = "stopped";
                    break;
                }
                other => bail!(
                    "the run ended ({other:?}) after {done} iterations: {}",
                    finished.error.unwrap_or(Json::Null)
                ),
            }
        }

        let mut file = header.clone();
        file["model"] = json!({
            "id": entry.id,
            "path": entry.path,
            "sha256": entry.sha256,
        });
        file["seed"] = json!(config.seed);
        file["setup"] = json!(run.setup);
        file["go"] = json!(run.go);
        file["end"] = json!({ "reason": end, "iterations": done });
        file["variables"] = layout.variables();
        file["snapshots"] = Json::Array(dumps);
        let summary = format!(
            "{} snapshots, {done} iterations, {end}",
            snapshots_len(&file)
        );
        Ok((file, summary))
    })();
    let disposed = bridge.dispose(ws);
    let out = result?;
    disposed.context("workspace.dispose failed")?;
    Ok(out)
}

/// Records `seeds.json`: for each selected model, the world at each of the other seeds, in the
/// summary form `summarize` gives. With `--only` the other models' entries are kept.
fn record_all_seeds(
    bridge: &Bridge,
    config: &Config,
    manifest: &Manifest,
    roots: &Roots,
    opts: &Options,
    header: &Json,
) -> Result<bool> {
    if config.other_seeds == 0 {
        return Ok(true);
    }
    let path = opts.out_dir.join("seeds.json");
    let mut file = header.clone();
    let mut models = Map::new();
    if let Ok(text) = std::fs::read_to_string(&path) {
        let old: Json = serde_json::from_str(&text)?;
        if let Some(m) = old["models"].as_object() {
            models = m.clone();
        }
    }
    let primitives = bridge
        .call(
            "engine.primitives",
            json!({ "extensions": [] }),
            STEP_TIMEOUT,
        )
        .context("engine.primitives failed")?;
    let variables = &primitives["agentVariables"];
    let builtins = Builtins {
        observer: names(&variables["observer"]),
        turtle: names(&variables["turtle"]),
        patch: names(&variables["patch"]),
        link: names(&variables["link"]),
    };
    let seeds: Vec<i64> = (1..)
        .filter(|s| *s != config.seed)
        .take(config.other_seeds as usize)
        .collect();
    let mut ok = true;
    for run in &config.models {
        if !opts.only.is_empty() && !opts.only.contains(&run.id) {
            continue;
        }
        print!("{} (other seeds) ... ", run.id);
        match record_model_seeds(bridge, config, run, &seeds, manifest, roots, &builtins) {
            Ok((entry, summary)) => {
                models.insert(run.id.clone(), entry);
                println!("{summary}");
            }
            Err(e) => {
                ok = false;
                println!("FAILED: {e:#}");
            }
        }
    }
    file["seeds"] = json!(seeds);
    file["iterations"] = json!(config.seed_iterations);
    file["models"] = Json::Object(models);
    write_json(&path, &file)?;
    Ok(ok)
}

/// One model at each of the seeds: a fresh workspace each time, as the main recording has.
fn record_model_seeds(
    bridge: &Bridge,
    config: &Config,
    run: &ModelRun,
    seeds: &[i64],
    manifest: &Manifest,
    roots: &Roots,
    builtins: &Builtins,
) -> Result<(Json, String)> {
    let entry = manifest
        .models
        .iter()
        .find(|e| e.id == run.id)
        .with_context(|| format!("`{}` is not in corpus/manifest.toml", run.id))?;
    match corpus::check_model(roots, entry)? {
        Status::Ok => {}
        other => bail!("{}: {other:?}", entry.path),
    }
    let path = roots.locate(entry).map_err(anyhow::Error::msg)?;
    let mut runs = Vec::new();
    let mut stopped = 0;
    for &seed in seeds {
        let opened = bridge.open(&path).context("workspace.open failed")?;
        let ws = opened.workspace;
        let result = (|| {
            if !opened.compiled {
                bail!("the model does not compile");
            }
            let program = bridge.program(ws).context("workspace.program failed")?;
            let layout = Layout::new(&program, builtins);
            if let Some(g) = &run.seed_global {
                bridge
                    .command_with_timeout(ws, &format!("set {g} {seed}"), STEP_TIMEOUT)
                    .context("setting the seed global failed")?;
            }
            bridge
                .command_with_timeout(ws, &format!("random-seed {seed}"), STEP_TIMEOUT)
                .context("random-seed failed")?;
            bridge
                .command_with_timeout(ws, &run.setup, STEP_TIMEOUT)
                .context("setup failed")?;
            let id = bridge
                .run(
                    ws,
                    &run.go,
                    Some(config.seed_iterations),
                    &RunStreams::default(),
                )
                .context("workspace.run failed")?;
            let finished = bridge
                .wait_run_finished(ws, id, STEP_TIMEOUT)
                .context("waiting for the run")?;
            let end = match finished.reason {
                RunEnd::Completed => "completed",
                RunEnd::Stopped => "stopped",
                other => bail!(
                    "seed {seed}: the run ended ({other:?}) after {} iterations: {}",
                    finished.iterations,
                    finished.error.unwrap_or(Json::Null)
                ),
            };
            let world = dump(bridge, ws, &layout, finished.iterations)?;
            Ok((summarize(&layout, &world), end, finished.iterations))
        })();
        let disposed = bridge.dispose(ws);
        let (mut summary, end, iterations) = result?;
        disposed.context("workspace.dispose failed")?;
        stopped += usize::from(end == "stopped");
        summary["seed"] = json!(seed);
        summary["end"] = json!({ "reason": end, "iterations": iterations });
        runs.push(summary);
    }
    let text = format!("{} seeds, {stopped} stopped on their own", runs.len());
    Ok((
        json!({
            "model": { "id": entry.id, "path": entry.path, "sha256": entry.sha256 },
            "setup": run.setup,
            "go": run.go,
            "seed_global": run.seed_global,
            "runs": runs,
        }),
        text,
    ))
}

/// What the other seeds keep of a world: the tick counter, the agent counts, the globals that
/// are numbers or true/false, and a digest of each part of the world (`digest`), which the
/// engine's world must reproduce exactly.
fn summarize(layout: &Layout, world: &Json) -> Json {
    let counts = |part: &Json| -> Map<String, Json> {
        part.as_object()
            .into_iter()
            .flatten()
            .map(|(k, rows)| (k.clone(), json!(rows.as_array().map_or(0, Vec::len))))
            .collect()
    };
    let mut numeric = Map::new();
    let mut digests = Map::new();
    let values = world["globals"].as_array().cloned().unwrap_or_default();
    for (name, v) in layout.globals.iter().zip(&values) {
        if v.is_number() || v.is_boolean() {
            numeric.insert(name.clone(), v.clone());
        }
    }
    digests.insert("globals".into(), json!(digest(&world["globals"])));
    digests.insert("patches".into(), json!(digest(&world["patches"])));
    for kind in ["turtles", "links"] {
        let by_breed: Map<String, Json> = world[kind]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, rows)| (k.clone(), json!(digest(rows))))
            .collect();
        digests.insert(kind.into(), Json::Object(by_breed));
    }
    json!({
        "ticks": world["ticks"],
        "turtles": counts(&world["turtles"]),
        "links": counts(&world["links"]),
        "patches": world["patches"].as_array().map_or(0, Vec::len),
        "globals": numeric,
        "digests": digests,
    })
}

/// A SHA-256 digest of a value as a conformance comparison reads it: numbers by their 64-bit
/// pattern, objects by sorted keys. `tests/conformance.rs` in the engine crate has the same
/// function; the two must agree.
pub fn digest(v: &Json) -> String {
    use sha2::{Digest, Sha256};
    fn feed(h: &mut Sha256, v: &Json) {
        match v {
            Json::Null => h.update(b"n"),
            Json::Bool(b) => h.update([b'b', u8::from(*b)]),
            Json::Number(n) => {
                h.update(b"d");
                h.update(n.as_f64().unwrap().to_bits().to_le_bytes());
            }
            Json::String(s) => {
                h.update(b"s");
                h.update((s.len() as u64).to_le_bytes());
                h.update(s.as_bytes());
            }
            Json::Array(a) => {
                h.update(b"[");
                h.update((a.len() as u64).to_le_bytes());
                for x in a {
                    feed(h, x);
                }
            }
            Json::Object(o) => {
                h.update(b"{");
                h.update((o.len() as u64).to_le_bytes());
                let mut keys: Vec<&String> = o.keys().collect();
                keys.sort();
                for k in keys {
                    h.update((k.len() as u64).to_le_bytes());
                    h.update(k.as_bytes());
                    feed(h, &o[k]);
                }
            }
        }
    }
    let mut h = Sha256::new();
    feed(&mut h, v);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn snapshots_len(file: &Json) -> usize {
    file["snapshots"].as_array().map_or(0, Vec::len)
}

/// The blank model the random number sequences run in.
const BLANK_MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code><![CDATA[globals [ result ]]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-16" height="400" showTickCounter="true" patchSize="12.0" fontSize="10" wrappingAllowedY="true" width="400" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#;

/// Name, extra seeds, and the commands that leave the sequence in the global `result`. Each
/// sequence runs in a cleared world after `random-seed <seed>` (the config's seed, then each
/// extra seed), on the main generator. The value is read afterwards, because observing runs
/// on a clone of the main generator and never advances it.
const SEQUENCES: &[(&str, &[i64], &str)] = &[
    (
        "random-100",
        &[0, 1, -1, 2147483647, -2147483648],
        "set result n-values 1000 [random 100]",
    ),
    ("random-7", &[], "set result n-values 1000 [random 7]"),
    (
        "random-2^31",
        &[],
        "set result n-values 1000 [random 2147483648]",
    ),
    ("random-1e12", &[], "set result n-values 1000 [random 1e12]"),
    (
        "random-negative",
        &[],
        "set result n-values 1000 [random -50]",
    ),
    (
        "random-float",
        &[0, 1, -1, 2147483647],
        "set result n-values 1000 [random-float 1]",
    ),
    (
        "random-normal",
        &[],
        "set result n-values 1000 [random-normal 0 1]",
    ),
    (
        "random-exponential",
        &[],
        "set result n-values 1000 [random-exponential 2]",
    ),
    (
        "random-poisson",
        &[],
        "set result n-values 1000 [random-poisson 3.5]",
    ),
    (
        "random-gamma",
        &[],
        "set result n-values 1000 [random-gamma 2 0.5]",
    ),
    // `random-gamma` below 1, at 1, and in each of the three ranges of alpha above 1 that
    // its algorithm treats apart; then mixed with `random-normal`, and its errors.
    (
        "random-gamma-0.05",
        &[0, -1],
        "set result n-values 1000 [random-gamma 0.05 2]",
    ),
    (
        "random-gamma-0.5",
        &[0, 1, -1, 2147483647],
        "set result n-values 1000 [random-gamma 0.5 1]",
    ),
    (
        "random-gamma-0.99",
        &[7],
        "set result n-values 1000 [random-gamma 0.99 3]",
    ),
    (
        "random-gamma-1",
        &[0, 1, -1, 2147483647],
        "set result n-values 1000 [random-gamma 1 1]",
    ),
    (
        "random-gamma-1.5",
        &[3],
        "set result n-values 1000 [random-gamma 1.5 0.2]",
    ),
    (
        "random-gamma-3.686",
        &[5],
        "set result n-values 1000 [random-gamma 3.686 1]",
    ),
    (
        "random-gamma-7",
        &[0, -2147483648],
        "set result n-values 1000 [random-gamma 7 4]",
    ),
    (
        "random-gamma-13.022",
        &[11],
        "set result n-values 1000 [random-gamma 13.022 1]",
    ),
    (
        "random-gamma-50",
        &[0, 9],
        "set result n-values 1000 [random-gamma 50 0.1]",
    ),
    (
        "random-gamma-1e6",
        &[],
        "set result n-values 1000 [random-gamma 1000000 1000]",
    ),
    (
        "random-gamma-mixed",
        &[1],
        "set result n-values 500 [(list random-gamma 0.7 1 random-normal 0 1 random-gamma 4 2 random-normal 0 1 random-float 1)]",
    ),
    (
        "random-gamma-errors",
        &[],
        "set result []\nforeach [[0 1] [1 0] [-1 1] [1 -0.5] [0 0] [1e-300 1] [1e-300 1e300]] [p ->\n  carefully [ set result lput random-gamma first p last p result ] [ set result lput error-message result ]\n]\nset result lput n-values 5 [random-float 1] result",
    ),
    ("random-xcor", &[], "set result n-values 1000 [random-xcor]"),
    (
        "random-pxcor",
        &[],
        "set result n-values 1000 [random-pxcor]",
    ),
    (
        "one-of-list",
        &[],
        "set result n-values 1000 [one-of range 10]",
    ),
    (
        "n-of-list",
        &[],
        "set result n-values 200 [n-of 3 range 10]",
    ),
    ("shuffle", &[], "set result n-values 200 [shuffle range 10]"),
    (
        "create-turtles",
        &[],
        "create-turtles 20\nset result map [t -> [(list who color heading xcor ycor)] of t] sort turtles",
    ),
    (
        "of-order",
        &[],
        "create-turtles 20\nset result n-values 20 [[who] of turtles]",
    ),
    (
        "ask-order",
        &[],
        "create-turtles 20\nset result []\nrepeat 20 [ let visited [] ask turtles [ set visited lput who visited ] set result lput visited result ]",
    ),
    (
        "one-of-turtles",
        &[],
        "create-turtles 20\nset result n-values 200 [[who] of one-of turtles]",
    ),
    (
        "n-of-turtles",
        &[],
        "create-turtles 20\nset result n-values 100 [[who] of n-of 5 turtles]",
    ),
    (
        "one-of-patches",
        &[],
        "set result n-values 200 [[(list pxcor pycor)] of one-of patches]",
    ),
    (
        "patches-of-order",
        &[],
        "set result n-values 3 [[(list pxcor pycor)] of patches]",
    ),
];

fn random_sequences(bridge: &Bridge, seed: i64) -> Result<Json> {
    let path =
        std::env::temp_dir().join(format!("logos-conformance-{}.nlogox", std::process::id()));
    std::fs::write(&path, BLANK_MODEL)
        .with_context(|| format!("cannot write {}", path.display()))?;
    let opened = bridge.open(&path);
    let _ = std::fs::remove_file(&path);
    let ws = opened.context("cannot open the blank model")?.workspace;
    let result = (|| {
        let mut out = Vec::new();
        for &(name, extra, commands) in SEQUENCES {
            for &s in std::iter::once(&seed).chain(extra) {
                let all = format!("clear-all\nrandom-seed {s}\n{commands}");
                bridge
                    .command_with_timeout(ws, &all, STEP_TIMEOUT)
                    .with_context(|| format!("sequence {name}, seed {s}"))?;
                let (_, values) = observe(bridge, ws, &["result".to_owned()])
                    .with_context(|| format!("sequence {name}, seed {s}"))?;
                out.push(json!({
                    "name": name,
                    "seed": s,
                    "commands": commands,
                    "value": values[0],
                }));
            }
        }
        Ok(Json::Array(out))
    })();
    let _ = bridge.dispose(ws);
    result
}

/// Rewrites `index.json`: every recording in `dir` with its hash, and the model it is of.
fn write_index(dir: &Path, header: &Json) -> Result<()> {
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot list {}", dir.display()))? {
        let path = entry?.path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !name.ends_with(".json") || name == "index.json" {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let value: Json = serde_json::from_str(&text)
            .with_context(|| format!("cannot parse {}", path.display()))?;
        files.insert(
            name,
            json!({
                "sha256": corpus::sha256_file(&path)?,
                "netlogo": value["netlogo"],
                "model": value["model"],
            }),
        );
    }
    let mut index = header.clone();
    index["files"] = json!(files);
    write_json(&dir.join("index.json"), &index)
}

/// Writes JSON with objects spread over lines and each row of values on one line, so a
/// recording is readable and its diffs are small. Ends with a newline.
pub fn write_json(path: &Path, value: &Json) -> Result<()> {
    let mut out = String::new();
    layout_json(value, 0, &mut out);
    out.push('\n');
    std::fs::write(path, out).with_context(|| format!("cannot write {}", path.display()))
}

/// Values whose one-line form is at most this long stay on one line.
const LINE: usize = 100;

fn layout_json(value: &Json, indent: usize, out: &mut String) {
    let compact = value.to_string();
    let pad = |n: usize| "  ".repeat(n);
    match value {
        Json::Object(map) if compact.len() > LINE && !map.is_empty() => {
            out.push_str("{\n");
            for (i, (k, v)) in map.iter().enumerate() {
                let _ = write!(out, "{}{}: ", pad(indent + 1), Json::from(k.as_str()));
                layout_json(v, indent + 1, out);
                out.push_str(if i + 1 < map.len() { ",\n" } else { "\n" });
            }
            let _ = write!(out, "{}}}", pad(indent));
        }
        // A list of lists or objects (rows, snapshots) gets one element per line; a list of
        // plain values is one row and stays on one line however long it is.
        Json::Array(items)
            if compact.len() > LINE
                && !items.is_empty()
                && items.iter().all(|v| v.is_array() || v.is_object()) =>
        {
            out.push_str("[\n");
            for (i, v) in items.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                layout_json(v, indent + 1, out);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            let _ = write!(out, "{}]", pad(indent));
        }
        _ => out.push_str(&compact),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> PathBuf {
        crate::repo_root()
    }

    #[test]
    fn the_model_list_parses_and_every_model_is_in_the_manifest() {
        let config = Config::load(&repo_root().join("corpus/conformance.toml")).unwrap();
        let manifest = Manifest::load(&repo_root().join("corpus/manifest.toml")).unwrap();
        config.check_against(&manifest).unwrap();
        assert!(config.models.len() >= 24, "{}", config.models.len());
    }

    #[test]
    fn snapshots_start_at_zero_and_increase() {
        assert!(check_snapshots("s", &[0, 1, 5]).is_ok());
        assert!(check_snapshots("s", &[1, 5]).is_err());
        assert!(check_snapshots("s", &[0, 5, 5]).is_err());
        assert!(check_snapshots("s", &[]).is_err());
    }

    #[test]
    fn cells_decode_to_values_and_agentsets_keep_their_members() {
        assert_eq!(decode(&json!([0, 1.5])).unwrap(), json!(1.5));
        assert_eq!(decode(&json!([0.0, "x"])).unwrap(), json!("x"));
        assert_eq!(decode(&json!([0, [1, 2]])).unwrap(), json!([1, 2]));
        assert_eq!(
            decode(
                &json!([1, {"agentset": "turtles", "count": 2}, [{"turtle": 0}, {"turtle": 3}]])
            )
            .unwrap(),
            json!({"agentset": "turtles", "count": 2, "members": [{"turtle": 0}, {"turtle": 3}]})
        );
        assert!(decode(&json!(1.5)).is_err());
        assert!(decode(&json!([2, 1.5])).is_err());
        assert!(decode_row(&json!([[0, 1], [0, 2]]), 3).is_err());
    }

    #[test]
    fn reporters_name_every_variable() {
        assert_eq!(
            row(&["energy".into(), "breed".into()]),
            "map [logos-rec-value -> ifelse-value is-agentset? logos-rec-value \
             [(list 1 logos-rec-value sort logos-rec-value)] [(list 0 logos-rec-value)]] \
             (list energy (word breed))"
        );
        let r = rows("patches", &["pxcor".into(), "pycor".into()]);
        assert!(r.starts_with("map [logos-rec-agent -> [map [logos-rec-value -> "));
        assert!(r.ends_with("(list pxcor pycor)] of logos-rec-agent] sort patches"));
    }

    #[test]
    fn json_layout_puts_one_row_on_each_line() {
        let rows: Vec<Json> = (0..30).map(|i| json!([i, i * 2, "x"])).collect();
        let v = json!({ "a": 1, "rows": rows });
        let mut out = String::new();
        layout_json(&v, 0, &mut out);
        assert!(out.starts_with("{\n  \"a\": 1,\n  \"rows\": [\n    [0,0,\"x\"],\n"));
        let parsed: Json = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed, v);
    }

    /// The whole recorder against `app/dev/mock-bridge.py`. The mock runs no NetLogo code, so
    /// this checks the files and the steps, not any value.
    #[test]
    #[ignore = "needs python; uses app/dev/mock-bridge.py"]
    fn records_from_the_mock_bridge() {
        let scratch = tempfile::tempdir().unwrap();
        let mock = repo_root().join("app/dev/mock-bridge.py");
        let java = if cfg!(windows) {
            let p = scratch.path().join("java.cmd");
            std::fs::write(&p, format!("@python \"{}\" %*\r\n", mock.display())).unwrap();
            p
        } else {
            let p = scratch.path().join("java");
            std::fs::write(
                &p,
                format!("#!/bin/sh\nexec python3 \"{}\" \"$@\"\n", mock.display()),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            p
        };
        let home = scratch.path().join("netlogo");
        std::fs::create_dir_all(home.join("app")).unwrap();
        std::fs::write(home.join("app/netlogo-7.0.4.jar"), "").unwrap();
        let jar = scratch.path().join("bridge.jar");
        std::fs::write(&jar, "").unwrap();
        let mut bridge_config = BridgeConfig::new(home, "7.0.4", jar);
        bridge_config.java = Some(java);
        let bridge = Bridge::spawn(&bridge_config).unwrap();

        let config: Config = toml::from_str(
            r#"
            version = 1
            netlogo = "7.0.4"
            seed = 42
            snapshots = [0, 1, 3]
            [[model]]
            id = "aa4-combined"
            "#,
        )
        .unwrap();
        config.validate().unwrap();
        let manifest = Manifest::load(&repo_root().join("corpus/manifest.toml")).unwrap();
        let roots = Roots {
            corpus_dir: repo_root().join("corpus"),
            netlogo_home: Box::new(crate::netlogo::find_home),
        };
        let out = scratch.path().join("out");
        let opts = Options {
            out_dir: out.clone(),
            seeds_only: false,
            only: Vec::new(),
        };
        assert!(record(&bridge, &config, &manifest, &roots, &opts).unwrap());

        let read = |name: &str| -> Json {
            serde_json::from_str(&std::fs::read_to_string(out.join(name)).unwrap()).unwrap()
        };
        let model = read("aa4-combined.json");
        assert_eq!(model["format"], json!(FORMAT));
        assert!(model["netlogo"].as_str().unwrap().contains("mock"));
        assert_eq!(model["model"]["id"], "aa4-combined");
        assert_eq!(model["seed"], json!(42));
        assert_eq!(
            model["end"],
            json!({"reason": "completed", "iterations": 3})
        );
        let snapshots = model["snapshots"].as_array().unwrap();
        let iterations: Vec<u64> = snapshots
            .iter()
            .map(|s| s["iterations"].as_u64().unwrap())
            .collect();
        assert_eq!(iterations, [0, 1, 3]);
        // The mock's setup starts ticks at 0 and each go adds one.
        assert_eq!(snapshots[2]["ticks"], json!(3.0));
        // The mock world has 60 turtles; every patch is one row with one value per variable.
        let turtles = snapshots[0]["turtles"]["turtles"].as_array().unwrap();
        assert_eq!(turtles.len(), 60);
        let patch_vars = model["variables"]["patches"].as_array().unwrap().len();
        let patches = snapshots[0]["patches"].as_array().unwrap();
        assert!(!patches.is_empty());
        assert!(
            patches
                .iter()
                .all(|p| p.as_array().unwrap().len() == patch_vars)
        );

        let random = read("random.json");
        let sequences = random["sequences"].as_array().unwrap();
        assert_eq!(
            sequences.len(),
            SEQUENCES.iter().map(|s| 1 + s.1.len()).sum::<usize>()
        );
        assert!(read("primitives.json")["primitives"]["primitives"].is_array());
        assert!(read("primitives-gis.json")["primitives"]["primitives"].is_array());

        let index = read("index.json");
        let files = index["files"].as_object().unwrap();
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            [
                "aa4-combined.json",
                "primitives-gis.json",
                "primitives.json",
                "random.json"
            ]
        );
        assert_eq!(
            files["aa4-combined.json"]["sha256"],
            json!(corpus::sha256_file(&out.join("aa4-combined.json")).unwrap())
        );
        bridge.shutdown().unwrap();
    }
}
