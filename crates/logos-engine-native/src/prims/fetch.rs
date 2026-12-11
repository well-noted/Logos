//! The `fetch` extension's primitives: a file's, a web address's or a file the user picks's
//! contents as text, given back (`fetch:file`, `fetch:url`, `fetch:user-file`) or passed to an
//! anonymous command with one input (the `-async` forms, which run it at once here: Logos's
//! window waits for the primitive as it waits for `user-file`). Contents that are UTF-8 come as
//! text and any others as Base64; a cancelled file dialog gives false. What each primitive does
//! is the extension's documentation (its README; the extension is in the public domain), with
//! no code taken. NetLogo 7.0.4 doesn't ship it, so its messages are Logos's own, in the
//! form of NetLogo's file primitives'.

use base64::Engine as _;

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result, UserAnswer, UserRequest};
use crate::value::Value;

use super::Prim;

/// A `fetch:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchOp {
    File,
    FileAsync,
    Url,
    UrlAsync,
    UserFile,
    UserFileAsync,
}

const NAMES: &[(&str, FetchOp)] = &[
    ("fetch:file", FetchOp::File),
    ("fetch:file-async", FetchOp::FileAsync),
    ("fetch:url", FetchOp::Url),
    ("fetch:url-async", FetchOp::UrlAsync),
    ("fetch:user-file", FetchOp::UserFile),
    ("fetch:user-file-async", FetchOp::UserFileAsync),
];

impl FetchOp {
    /// The `fetch:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<FetchOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// Contents as the extension gives them: text when they are UTF-8, Base64 otherwise.
pub(crate) fn contents(bytes: Vec<u8>) -> Value {
    match String::from_utf8(bytes) {
        Ok(text) => Value::string(&text),
        Err(e) => Value::string(&base64::engine::general_purpose::STANDARD.encode(e.as_bytes())),
    }
}

/// What the system says went wrong with a file, without Rust's "(os error 2)".
fn reason(e: &std::io::Error) -> String {
    let text = e.to_string();
    let text = text
        .rfind(" (os error")
        .map_or(text.as_str(), |i| &text[..i]);
    text.trim_end_matches('.').to_string()
}

/// A web address's contents, or why not.
#[cfg(not(target_arch = "wasm32"))]
fn download(url: &str) -> std::result::Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_recv_body(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(256 << 20)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

/// A web page fetches nothing for the model (`crate::platform`).
#[cfg(target_arch = "wasm32")]
fn download(_url: &str) -> std::result::Result<Vec<u8>, String> {
    Err(crate::platform::not_in_a_web_page("fetch:url"))
}

impl Machine<'_> {
    /// A file's contents; `name` is found as the file primitives find it.
    fn fetch_file(&self, op: FetchOp, name: &str) -> Result<Value> {
        let path = self.path(name);
        let bytes = std::fs::read(&path).map_err(|e| {
            Error::runtime(format!(
                "{}: {} ({})",
                op.name().to_uppercase(),
                path.display(),
                reason(&e)
            ))
        })?;
        Ok(contents(bytes))
    }

    /// A web address's contents.
    fn fetch_url(&self, op: FetchOp, url: &str) -> Result<Value> {
        let failed =
            |why: String| Error::runtime(format!("{}: {url} ({why})", op.name().to_uppercase()));
        let bytes = download(url).map_err(failed)?;
        Ok(contents(bytes))
    }

    /// The contents of a file the user picks, or false when they cancel.
    fn fetch_user_file(&mut self, op: FetchOp) -> Result<Value> {
        match self.ask_user(Prim::Fetch(op), UserRequest::File)? {
            UserAnswer::Path(Some(p)) => self.fetch_file(op, &p),
            UserAnswer::Path(None) => Ok(Value::Boolean(false)),
            other => Err(Error::runtime(format!(
                "{} got an answer it can't use: {other:?}",
                op.name().to_uppercase()
            ))),
        }
    }

    pub(super) fn eval_fetch(&mut self, op: FetchOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Fetch(op);
        match op {
            FetchOp::File => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.fetch_file(op, &name)
            }
            FetchOp::Url => {
                let url = self.string_arg(prim, args, 0, env)?;
                self.fetch_url(op, &url)
            }
            FetchOp::UserFile => self.fetch_user_file(op),
            _ => Err(Error::runtime(format!(
                "{} is a command",
                op.name().to_uppercase()
            ))),
        }
    }

    pub(super) fn exec_fetch(&mut self, op: FetchOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Fetch(op);
        let (value, at) = match op {
            FetchOp::FileAsync => {
                let name = self.string_arg(prim, args, 0, env)?;
                (self.fetch_file(op, &name)?, 1)
            }
            FetchOp::UrlAsync => {
                let url = self.string_arg(prim, args, 0, env)?;
                (self.fetch_url(op, &url)?, 1)
            }
            FetchOp::UserFileAsync => (self.fetch_user_file(op)?, 0),
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter",
                    op.name().to_uppercase()
                )));
            }
        };
        let callback = self.closure_arg(prim, args, at, env)?;
        self.run_closure(&callback, &[value], env)?;
        Ok(Flow::Next)
    }
}
