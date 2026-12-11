//! What the evaluator's tests share: NetLogo's primitive table saved, so
//! no NetLogo is needed to compile code (Logos's own where it isn't saved), a blank model to run
//! it in, and the check that skips a test without the recordings.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use logos_engine_native::{Interface, Model, Topology, Value};
use logos_protocol::PrimitivesResult;
use logos_syntax::Language;

pub fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// The folder of the conformance recordings; `LOGOS_CONFORMANCE_DIR` points elsewhere.
pub fn recordings() -> PathBuf {
    std::env::var_os("LOGOS_CONFORMANCE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| corpus().join("reference/conformance"))
}

/// Whether a test that compares with the recordings has to skip: they aren't published with
/// the source (`corpus/reference/README.md`), so where they are missing the test says so and
/// does nothing.
pub fn without_recordings(test: &str) -> bool {
    let missing = !recordings().join("index.json").is_file();
    if missing {
        eprintln!(
            "skipped: {test}: NetLogo 7.0.4's recordings (corpus/reference/conformance) aren't \
             in this tree; they aren't published yet"
        );
    }
    missing
}

/// The primitive table recorded from NetLogo 7.0.4 (`primitives.json`). It is never
/// published, so where it is missing the tests compile with Logos's own table, as a
/// build without it does.
pub fn table() -> PrimitivesResult {
    let path = recordings().join("primitives.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        static NOTE: std::sync::Once = std::sync::Once::new();
        NOTE.call_once(|| {
            eprintln!(
                "note: no saved primitive table ({}, never published); compiling with \
                 Logos's own table",
                path.display()
            )
        });
        return logos_syntax::builtin::table();
    };
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    serde_json::from_value(file["primitives"].clone()).unwrap()
}

/// The language of [`table`].
pub fn language() -> Arc<Language> {
    static LANGUAGE: OnceLock<Arc<Language>> = OnceLock::new();
    LANGUAGE
        .get_or_init(|| Arc::new(Language::from_table(&table()).unwrap()))
        .clone()
}

/// A model with this code in a 33 by 33 world that wraps, like the blank model of the random
/// number recordings.
pub fn blank(code: &str) -> Model {
    blank_with(code, &[])
}

/// [`blank`] that says what the compiler said instead of panicking.
pub fn blank_result(code: &str) -> Result<Model, logos_engine_native::ModelError> {
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(language(), &[code], &interface, topology, 0)
}

pub fn blank_with(code: &str, globals: &[(&str, Value)]) -> Model {
    let interface = Interface {
        globals: globals
            .iter()
            .map(|(n, v)| (n.to_string(), v.clone()))
            .collect(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(language(), &[code], &interface, topology, 0)
        .unwrap_or_else(|e| panic!("the code doesn't compile: {e}\n{code}"))
}

/// Runs `f` on a thread with a large stack: models recurse (Termites' procedures call
/// themselves), and each NetLogo call takes several of the interpreter's.
pub fn with_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

pub mod ext_cases;

/// Every GPU but software renderers, opened to diffuse worlds of any size, for the GPU tests.
///
/// An adapter that cannot be opened (wgpu lists it, but the driver or the headless
/// environment will not give a device, as with the OpenGL adapter on a compute node) is
/// "not run": a line says so and the test goes on with the others. An adapter that opens and
/// gives other bits than the CPU's fails the test, as does any other error. If no adapter
/// opened at all the test fails too, unless `LOGOS_GPU_ALLOW_NONE=1` says a machine without a
/// GPU is fine: a pass with nothing compared is not a result.
///
/// The adapters are opened once per process, by one thread: tests that tried the OpenGL
/// adapter of an NVIDIA node from several threads at once crashed the process (SIGSEGV) while one thread at a time was fine.
#[cfg(feature = "gpu")]
pub fn open_gpus() -> Vec<Arc<logos_engine_native::gpu::Gpu>> {
    use logos_engine_native::gpu::{Gpu, GpuError, GpuOptions};

    static OPENED: OnceLock<Vec<Arc<Gpu>>> = OnceLock::new();
    let opened = OPENED.get_or_init(|| {
        let mut opened = Vec::new();
        for a in Gpu::adapters().into_iter().filter(|a| !a.software) {
            let label = format!("{} ({}, {}, {})", a.name, a.backend, a.kind, a.driver);
            let options = GpuOptions {
                adapter: Some(a.index),
                min_patches: 0,
            };
            match Gpu::new(options) {
                Ok(gpu) => {
                    println!("{label}");
                    opened.push(gpu);
                }
                // The GPU reported an error while it was being opened or checked; it did not
                // give other bits.
                Err(
                    e @ (GpuError::Device(_) | GpuError::NoAdapter | GpuError::NoSuchAdapter(..)),
                ) => {
                    println!("{label}: not run, {e}");
                }
                Err(GpuError::WrongResults(m)) if m.starts_with("Failed(") => {
                    println!("{label}: not run, the GPU could not be opened: {m}");
                }
                Err(e) => panic!("{label}: {e}"),
            }
        }
        opened
    });
    if opened.is_empty() {
        if std::env::var("LOGOS_GPU_ALLOW_NONE").is_ok_and(|v| v == "1") {
            println!("no GPU opened; nothing to compare (LOGOS_GPU_ALLOW_NONE=1)");
        } else {
            panic!(
                "no GPU could be opened, so nothing was compared; set LOGOS_GPU_ALLOW_NONE=1                  if a machine without a GPU is fine"
            );
        }
    }
    opened.clone()
}
