//! An assignment's handout written as a PDF by WebView2's own PrintToPdf, on Windows. The
//! page goes into a hidden window of its own, and that window prints it to the file. Elsewhere
//! the front end prints the page through the print dialog, where "Save as PDF" writes the file.

use std::path::Path;

use crate::session::{AppError, AppResult};

/// The handout's margins, as its `@page` rule has them (18 mm), in inches.
#[cfg(windows)]
const MARGIN_INCHES: f64 = 18.0 / 25.4;

/// The longest a handout may take to load and print.
#[cfg(windows)]
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Whether this platform writes the PDF itself, without the print dialog.
pub const DIRECT: bool = cfg!(windows);

/// Writes `html`, a whole page, to `output` as a PDF.
#[cfg(windows)]
pub fn write(app: &tauri::AppHandle, html: &str, output: &Path) -> AppResult<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, mpsc};

    use tauri::webview::PageLoadEvent;
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let page = std::env::temp_dir().join(format!("logos-handout-{}-{n}.html", std::process::id()));
    std::fs::write(&page, html).map_err(|e| AppError::new(format!("{}: {e}", page.display())))?;
    let url = url::Url::from_file_path(&page)
        .map_err(|_| AppError::new(format!("{} isn't a file address", page.display())))?;

    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let tx = Mutex::new(Some(tx));
    let out = output.to_string_lossy().into_owned();
    let window = WebviewWindowBuilder::new(app, format!("handout-{n}"), WebviewUrl::External(url))
        .title("Handout")
        .visible(false)
        .on_page_load(move |w, p| {
            if p.event() != PageLoadEvent::Finished {
                return;
            }
            let Some(tx) = tx.lock().unwrap().take() else {
                return;
            };
            let out = out.clone();
            let failed = tx.clone();
            let queued = w.with_webview(move |pw| {
                if let Err(e) = print(&pw, &out, tx) {
                    let _ = failed.send(Err(e.message()));
                }
            });
            if let Err(e) = queued {
                eprintln!("handout: {e}");
            }
        })
        .build()
        .map_err(|e| AppError::new(format!("The handout's window didn't open: {e}")))?;

    let result = rx.recv_timeout(WAIT);
    let _ = window.destroy();
    let _ = std::fs::remove_file(&page);
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(AppError::new(format!("The PDF wasn't written: {e}"))),
        Err(_) => Err(AppError::new(
            "The PDF wasn't written: the handout took too long to print.",
        )),
    }
}

/// Starts printing the loaded page to `out`; `done` hears when WebView2 has finished.
#[cfg(windows)]
fn print(
    pw: &tauri::webview::PlatformWebview,
    out: &str,
    done: std::sync::mpsc::Sender<Result<(), String>>,
) -> windows::core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_7, ICoreWebView2Environment6,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{HSTRING, Interface};

    // SAFETY: the calls are WebView2's COM methods on the webview's own controller and
    // environment, made on the thread that owns them (with_webview runs there).
    unsafe {
        let core: ICoreWebView2_7 = pw.controller().CoreWebView2()?.cast()?;
        let environment: ICoreWebView2Environment6 = pw.environment().cast()?;
        let settings = environment.CreatePrintSettings()?;
        settings.SetShouldPrintHeaderAndFooter(false)?;
        settings.SetShouldPrintBackgrounds(true)?;
        settings.SetMarginTop(MARGIN_INCHES)?;
        settings.SetMarginBottom(MARGIN_INCHES)?;
        settings.SetMarginLeft(MARGIN_INCHES)?;
        settings.SetMarginRight(MARGIN_INCHES)?;
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, written| {
            let _ = done.send(match result {
                Err(e) => Err(e.message()),
                Ok(()) if written => Ok(()),
                Ok(()) => Err("WebView2 couldn't print the page".into()),
            });
            Ok(())
        }));
        core.PrintToPdf(&HSTRING::from(out), &settings, &handler)
    }
}

/// Elsewhere the front end prints the page through the print dialog instead.
#[cfg(not(windows))]
pub fn write(_app: &tauri::AppHandle, _html: &str, _output: &Path) -> AppResult<()> {
    Err(AppError::new(
        "Writing the PDF directly needs WebView2 (Windows); print the handout and choose Save as PDF.",
    ))
}
