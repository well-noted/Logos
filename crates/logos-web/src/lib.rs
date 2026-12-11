//! A model exported as a web page: the native engine built for WebAssembly
//! (`wasm32-unknown-unknown`), and the calls the page makes to it.
//!
//! The page holds one model ([`page::Page`]) and talks to it through plain functions over the
//! module's memory, with no generated glue: the page writes a request's bytes into memory from
//! [`lw_alloc`], calls a function, and reads the answer from [`lw_out_ptr`] and [`lw_out_len`].
//! Requests and answers are JSON ([`lw_call`]), except the view's and the agents' frames,
//! which are the bridge protocol's binary frames, as the app's window gets them ([`lw_frame`]).
//! The engine asks the page for the clock and the date (`logos_engine_native::platform`).
//!
//! The calls (`op` in the request) are those of the app's window: `open`, `view`, `command`,
//! `press`, `set`, `start`, `step`, `iterate`, `stop`, `monitors`, `observe`, `plots`,
//! `plotChanges`, `output`, `pace`; and `worlds` and `hashes`, which the page's test uses to
//! check its worlds against the `worlds` tool's.

pub mod page;

use std::cell::RefCell;

use logos_native_bridge::text::Font;
use logos_nlogox::WidgetValue;
use serde_json::{Value as Json, json};

use crate::page::Page;

thread_local! {
    static PAGE: RefCell<Option<(Page, String)>> = const { RefCell::new(None) };
    static FONT: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The files the page carries for the model opened next ([`lw_asset`]).
    static ASSETS: RefCell<logos_platform_fs::table::Table> = RefCell::new(Default::default());
}

/// Room for `len` bytes, for the page to write a request into; it stays the page's to give
/// back with [`lw_free`].
#[unsafe(no_mangle)]
pub extern "C" fn lw_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Gives back room from [`lw_alloc`].
///
/// # Safety
/// `ptr` and `len` must be from one call of [`lw_alloc`], given back once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lw_free(ptr: *mut u8, len: usize) {
    // SAFETY: as the caller promises, `ptr` came from `lw_alloc(len)`.
    drop(unsafe { Vec::from_raw_parts(ptr, 0, len.max(1)) });
}

/// Where the last answer is.
#[unsafe(no_mangle)]
pub extern "C" fn lw_out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

/// How long the last answer is.
#[unsafe(no_mangle)]
pub extern "C" fn lw_out_len() -> usize {
    OUT.with(|o| o.borrow().len())
}

fn answer(bytes: Vec<u8>) {
    OUT.with(|o| *o.borrow_mut() = bytes);
}

/// # Safety
/// `ptr` must point at `len` bytes the page wrote.
unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: as the caller promises.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// The font the view's labels are drawn in (a TrueType or OpenType file's bytes), for the
/// models opened after it.
///
/// # Safety
/// `ptr` must point at `len` bytes the page wrote.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lw_font(ptr: *const u8, len: usize) {
    // SAFETY: as the caller promises.
    let b = unsafe { bytes(ptr, len) }.to_vec();
    FONT.with(|f| *f.borrow_mut() = Some(b));
}

/// Forgets the files given for the model opened next.
#[unsafe(no_mangle)]
pub extern "C" fn lw_assets_clear() {
    ASSETS.with(|a| *a.borrow_mut() = Default::default());
}

/// One of the files the model has beside it (`data/a.csv`: its path from the model's folder, in
/// UTF-8, then its bytes), for the model opened next: its file reads find it.
///
/// # Safety
/// `path` and `data` must point at `path_len` and `data_len` bytes the page wrote.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lw_asset(
    path: *const u8,
    path_len: usize,
    data: *const u8,
    data_len: usize,
) {
    // SAFETY: as the caller promises.
    let (path, data) = unsafe { (bytes(path, path_len), bytes(data, data_len)) };
    let path = String::from_utf8_lossy(path).into_owned();
    ASSETS.with(|a| a.borrow_mut().insert(&path, data.to_vec()));
}

/// A JSON request; the answer is JSON.
///
/// # Safety
/// `ptr` must point at `len` bytes the page wrote.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lw_call(ptr: *const u8, len: usize) {
    // SAFETY: as the caller promises.
    let request = unsafe { bytes(ptr, len) };
    let reply = match serde_json::from_slice::<Json>(request) {
        Ok(r) => call(&r),
        Err(e) => json!({ "ok": false, "error": format!("not a request: {e}") }),
    };
    answer(serde_json::to_vec(&reply).unwrap_or_default());
}

/// The view (`kind` 1) or the agents (`kind` 2) as a binary frame; nothing without a model.
#[unsafe(no_mangle)]
pub extern "C" fn lw_frame(kind: u32) {
    let frame = PAGE.with(|p| {
        p.borrow_mut().as_mut().map(|(page, _)| match kind {
            2 => page.agents_frame(),
            _ => page.view_frame(),
        })
    });
    answer(frame.unwrap_or_default());
}

/// Answers one request.
pub fn call(r: &Json) -> Json {
    let op = r["op"].as_str().unwrap_or("");
    if op == "open" {
        return open(r);
    }
    PAGE.with(|p| {
        let mut p = p.borrow_mut();
        let Some((page, name)) = p.as_mut() else {
            return json!({ "ok": false, "error": "no model is open" });
        };
        let index = r["index"].as_u64().unwrap_or(u64::MAX) as usize;
        match op {
            "view" => page.view_json(name),
            "command" => page.command(r["source"].as_str().unwrap_or("")),
            "press" => page.press(index),
            "set" => match serde_json::from_value::<WidgetValue>(r["value"].clone()) {
                Ok(v) => page.set(index, &v),
                Err(e) => json!({ "ok": false, "error": e.to_string() }),
            },
            "start" => page.start(r["source"].as_str().unwrap_or("").to_owned()),
            // The run strip's Step: one iteration of the first forever button.
            "step" => match page.step_source() {
                Some(source) if !page.running() => {
                    let started = page.start(source);
                    if started["ok"] != json!(true) {
                        return started;
                    }
                    let r = page.iterate();
                    page.stop();
                    r
                }
                Some(_) => json!({ "ok": false, "error": "The model is running; pause it first." }),
                None => json!({ "ok": false, "error": "The model has no forever button to step." }),
            },
            "iterate" => page.iterate(),
            "stop" => page.stop(),
            "running" => json!({ "running": page.running() }),
            "monitors" => page.monitors(),
            "observe" => {
                let reporters: Vec<String> = r["reporters"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                page.observe(&reporters)
            }
            "plots" => page.plots_full(),
            "plotChanges" => page.plot_changes(),
            "output" => page.output(),
            "ticks" => json!({ "ticks": page.ticks() }),
            "pace" => page.pace(r["speed"].as_f64()),
            "hashes" => json!({ "hashes": page.hashes() }),
            "worlds" => json!({
                "record": page.worlds(
                    r["setup"].as_str(),
                    r["untilStopped"].as_str(),
                    r["go"].as_str(),
                    r["steps"].as_u64().unwrap_or(100) as u32,
                ),
            }),
            other => json!({ "ok": false, "error": format!("no call {other}") }),
        }
    })
}

/// Opens a model: `{op: "open", model: TEXT, name, includes: [[NAME, TEXT]...], seed?}`. The
/// seed is the clock's, as the app's, unless the request gives one (the page's test does).
fn open(r: &Json) -> Json {
    let text = r["model"].as_str().unwrap_or("").to_owned();
    let name = r["name"].as_str().unwrap_or("model.nlogox").to_owned();
    let includes: Vec<(String, String)> = r["includes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pair| Some((pair[0].as_str()?.to_owned(), pair[1].as_str()?.to_owned())))
        .collect();
    let seed = r["seed"].as_u64().map_or_else(
        || logos_engine_native::platform::unix_nanos() as u32,
        |s| s as u32,
    );
    let font = FONT.with(|f| f.borrow().clone()).and_then(Font::from_bytes);
    let files = ASSETS.with(|a| std::mem::take(&mut *a.borrow_mut()));
    match Page::open(text, &includes, &name, font, seed, files) {
        Ok(page) => {
            let view = page.view_json(&name);
            PAGE.with(|p| *p.borrow_mut() = Some((page, name)));
            view
        }
        Err(e) => json!({ "ok": false, "error": format!("the model can't be opened: {e}") }),
    }
}
