//! The `logos` command: BehaviorSpace runs, checks, exports, the language server, the local API and
//! the MCP server, from a terminal.
//!
//! This file reads the subcommand from the arguments and hands the rest to the module that
//! implements it. It holds the help text's assembly and nothing else: each subcommand's own text
//! is the `USAGE` constant in its module, and `usage()` stitches them together.
//!
//! The modules, one for each subcommand:
//!
//! - **Projects and checks.** `init` (`project init`), `check`, `data_check` and `data_protect`
//!   (`data check`, `data protect`), `secrets`.
//! - **Running.** `run` (BehaviorSpace experiments), `record` (a run as a GIF or MP4), `compare`
//!   (whether the native engine gives NetLogo's results), `analyze` (statistics on run outputs),
//!   `replies` (a recorded experiment's language model replies as one file).
//! - **Moving models.** `export` and `import` (to and from NetLogo), `export_page` (a model as a
//!   web page), `landscape` (a landscape model's grids as files for QGIS), `lsp` (the language
//!   server, and `convert` for `.nlogo` files), and `publish` (with the `llm-and-publishing` feature).
//! - **Serving.** `serve` (the local API without the app) and `mcp` (the Model Context Protocol).
//!
//! The one rule: a subcommand is a thin front end. What Logos can do to a project lives in
//! `logos-capabilities` and the library crates, so the app, the local API, the Python client and
//! this command all call the same code; a module here parses arguments, calls it, and prints.

mod analyze;
mod check;
mod compare;
mod data_check;
mod data_protect;
mod export;
mod export_page;
mod import;
mod init;
mod landscape;
mod lsp;
mod mcp;
#[cfg(feature = "llm-and-publishing")]
mod publish;
mod record;
mod replies;
mod run;
mod secrets;
mod serve;

use std::process::ExitCode;

/// mimalloc, for the native engine's many small, short-lived blocks (agentsets, lists), which
/// Windows' heap is slow to hand out and take back.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// `logos --version`: the program's version and the commit it was built from (`build.rs`).
fn version_line() -> String {
    format!(
        "logos {} ({})",
        env!("CARGO_PKG_VERSION"),
        env!("LOGOS_COMMIT")
    )
}

fn usage() -> String {
    let first = |u: &'static str| u.split("\n\n").next().unwrap_or("");
    let rest = |u: &'static str| u.split_once("\n\n").map(|(_, r)| r).unwrap_or("");
    USAGE
        .replace("{run_usage}", first(run::USAGE))
        .replace("{secrets_usage}", first(secrets::USAGE))
        .replace("{serve_usage}", first(serve::USAGE))
        .replace("{mcp_usage}", first(mcp::USAGE))
        .replace("{export_usage}", first(export::USAGE))
        .replace("{export_page_usage}", first(export_page::USAGE))
        .replace("{landscape_usage}", first(landscape::USAGE))
        .replace("{import_usage}", first(import::USAGE))
        .replace("{analyze_usage}", first(analyze::USAGE))
        .replace("{compare_usage}", first(compare::USAGE))
        .replace("{replies_usage}", first(replies::USAGE))
        .replace("{record_usage}", first(record::USAGE))
        + "\n"
        + rest(run::USAGE)
        + "\n\n"
        + rest(analyze::USAGE)
        + "\n\n"
        + rest(secrets::USAGE)
        + "\n\n"
        + rest(serve::USAGE)
        + "\n\n"
        + rest(mcp::USAGE)
        + "\n\n"
        + rest(export::USAGE)
        + "\n\n"
        + rest(export_page::USAGE)
        + "\n\n"
        + rest(landscape::USAGE)
        + "\n\n"
        + rest(import::USAGE)
        + "\n\n"
        + rest(compare::USAGE)
        + "\n\n"
        + rest(replies::USAGE)
        + "

" + rest(record::USAGE)
}

const USAGE: &str = "\
usage:
  logos --version
  logos project init [FOLDER] [--model FILE] [--dry-run] [--yes]
  logos check [FOLDER] [--compile] [--no-derive]
{analyze_usage}
{compare_usage}
  logos convert FILE.nlogo [OUTPUT.nlogox]
{export_usage}
{export_page_usage}
{landscape_usage}
{import_usage}
  logos lsp [--no-netlogo]
{replies_usage}
{record_usage}
{run_usage}
{secrets_usage}
{serve_usage}
{mcp_usage}

  project init   propose logos.toml for the model in FOLDER (default: the current folder),
                 ask about anything it can't decide, and write it after you confirm
    --model FILE   the .nlogox to use when the folder has more than one
    --dry-run      only show what was found; write nothing
    --yes          accept the files the model's code refers to without asking, and leave out
                   files that are only in the folder

  check          look for problems that would stop a run: the model, the engine, listed files,
                 data dictionaries, derived data, Python and its packages, required secrets;
                 derived data files that are out of date are made again first
    --compile      also open the model in NetLogo and report compile errors
    --no-derive    only report derived data files that are out of date

  convert        convert a NetLogo 6 model (.nlogo) to .nlogox the way NetLogo does; the
                 output defaults to the same name with .nlogox and is never replaced

  lsp            run the language server for editors (VS Code and others) on standard input
                 and output
    --no-netlogo   don't start NetLogo: no compile errors from NetLogo, and code is parsed
                   with Logos's own primitive table, so names in procedures aren't resolved
                   in code that uses extensions
";

fn main() -> ExitCode {
    // `logos serve` and `logos mcp` read files in a helper, this binary started again with
    // `--read-file`.
    logos_readers::helper::serve_if_asked();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        ["project", "init", rest @ ..] => init::run(rest),
        ["analyze", rest @ ..] => analyze::run(rest),
        ["check", rest @ ..] => check::run(rest),
        ["compare-engines", rest @ ..] => compare::run(rest),
        ["convert", rest @ ..] => lsp::convert(rest),
        ["data", "check", rest @ ..] => data_check::run(rest),
        ["data", "protect", rest @ ..] => data_protect::run(rest),
        ["export", rest @ ..] => export::run(rest),
        ["export-page", rest @ ..] => export_page::run(rest),
        ["import", rest @ ..] => import::run(rest),
        ["landscape", rest @ ..] => landscape::run(rest),
        ["lsp", rest @ ..] => lsp::lsp(rest),
        ["record", rest @ ..] => record::run(rest),
        ["replies", rest @ ..] => replies::run(rest),
        ["run", rest @ ..] => run::run(rest),
        ["secrets", rest @ ..] => secrets::run(rest),
        ["serve", rest @ ..] => serve::run(rest),
        ["mcp", rest @ ..] => mcp::run(rest),
        // a subcommand behind the feature is not in `usage()` or the match of
        // a default build, so a default build's `logos` doesn't know it.
        #[cfg(feature = "llm-and-publishing")]
        ["build-features"] => {
            println!(
                "{}",
                logos_capabilities::llm_and_publishing::build_features().join("\n")
            );
            Ok(())
        }
        #[cfg(feature = "llm-and-publishing")]
        ["publish", rest @ ..] => publish::run(rest),
        ["--version" | "-V" | "version"] => {
            println!("{}", version_line());
            Ok(())
        }
        ["help" | "--help" | "-h"] | [] => {
            print!("{}", usage());
            Ok(())
        }
        _ => Err(format!("unknown command\n\n{}", usage())),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("logos: {e}");
            ExitCode::FAILURE
        }
    }
}
