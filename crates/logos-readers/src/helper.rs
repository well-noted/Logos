//! The reader helper: each read of an untrusted
//! file runs in a process of its own, so a parser that overflows its stack, fails to allocate,
//! hangs or writes without end ends only that process, and the caller gets a refusal.
//!
//! The helper is the calling program itself, started again with [`ARG`] as its first argument:
//! the Logos binaries call [`serve_if_asked`] first thing in `main`. Nothing extra is packaged,
//! and the helper is always the same version as its parent. Test binaries can't take that
//! argument (the test harness would refuse it), so they name one of their own tests instead
//! ([`Program::this_test`], [`serve_if_test_helper`]).
//!
//! The parent reads the file (through the data guard, or the path the user attached) and sends
//! the bytes, the name, the range and the limits on standard input; only a shapefile goes by
//! path, since it reads the files beside it. The helper runs the in-process readers and writes
//! the result behind a marker with a number only this read knows, so nothing a parser prints
//! is taken for it. The parent kills the helper when the time limit passes (and so any
//! Python it started), when its output passes [`output_cap`], or once the result is in.
//!
//! On Windows the helper runs in a Job Object: [`MEMORY_BYTES`] per process, killed with
//! everything it started when the job is closed, and no error dialog when it crashes. On Unix it
//! runs in its own process group, and the kill goes to the group.
//!
//! One process per read: starting one costs about the time a small read takes (measured), and a process that
//! read one untrusted file never reads another.

use std::ffi::OsString;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{RwLock, mpsc};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    Content, Env, ErrorKind, ImageData, Kind, Limits, PdfInfo, Range, ReadError, TableSummary,
};

/// The first argument that makes a Logos binary a reader helper.
pub const ARG: &str = "--read-file";

/// Set (to `serve`) in a test binary started as a helper by [`Program::this_test`].
pub const TEST_VAR: &str = "LOGOS_READER_HELPER";

/// What one helper process may commit, per process (Windows). The per-kind limits stay as
/// they are; this catches what they don't (a dense grid from a sparse sheet, a decompression
/// bomb in a format without a cap) before the computer starts swapping.
pub const MEMORY_BYTES: usize = 2 << 30;

/// Time for starting the helper and sending the bytes, on top of the read's own limit.
const START_TIME: Duration = Duration::from_secs(5);

/// The longest request line the helper accepts.
const MAX_REQUEST_LINE: usize = 1 << 20;

const MARK: &str = "logos-reader-result";

/// The program started as the helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub exe: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

impl Program {
    /// The running executable with [`ARG`]: what the Logos binaries use.
    pub fn this_executable() -> std::io::Result<Program> {
        Ok(Program {
            exe: std::env::current_exe()?,
            args: vec![ARG.into()],
            env: Vec::new(),
        })
    }

    /// The running test binary, running only `test` (its full path, `module::name`), which
    /// calls [`serve_if_test_helper`].
    pub fn this_test(test: &str) -> Program {
        Program {
            exe: std::env::current_exe().expect("the test binary's path"),
            args: [test, "--exact", "--nocapture", "--test-threads=1"]
                .into_iter()
                .map(OsString::from)
                .collect(),
            env: vec![(TEST_VAR.into(), "serve".into())],
        }
    }
}

static PROGRAM: RwLock<Option<Program>> = RwLock::new(None);

/// Uses `program` as the helper from now on, in this process. Without a call, the helper is
/// [`Program::this_executable`].
pub fn use_program(program: Program) {
    *PROGRAM.write().unwrap_or_else(|e| e.into_inner()) = Some(program);
}

fn program() -> std::io::Result<Program> {
    match &*PROGRAM.read().unwrap_or_else(|e| e.into_inner()) {
        Some(p) => Ok(p.clone()),
        None => Program::this_executable(),
    }
}

/// When this process was started as a reader helper (its first argument is [`ARG`]), serves
/// the one read and exits; otherwise returns at once. Call it first thing in `main`.
pub fn serve_if_asked() {
    if std::env::args_os().nth(1).is_some_and(|a| a == ARG) {
        std::process::exit(serve());
    }
}

/// [`serve_if_asked`] for a test binary: serves and exits when [`TEST_VAR`] is `serve`.
pub fn serve_if_test_helper() {
    if std::env::var_os(TEST_VAR).is_some_and(|v| v == "serve") {
        std::process::exit(serve());
    }
}

// ------------------------------------------------------------------------------- protocol

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Op {
    Read,
    Describe,
}

/// The line the parent sends before the file's bytes.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    op: Op,
    name: String,
    /// A shapefile's path, read by the helper; otherwise the bytes follow.
    path: Option<PathBuf>,
    range: Range,
    sheet: Option<String>,
    limits: Limits,
    python: Option<String>,
    /// Marks the result, so nothing a parser prints passes for it.
    nonce: String,
    /// How many bytes follow the line.
    bytes: u64,
    /// The files a dataset is read with (a shapefile's `.dbf` and `.prj`): each extension and
    /// how many of its bytes follow the file's.
    #[serde(default)]
    parts: Vec<(String, u64)>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Reply {
    Content(WireContent),
    Summary(TableSummary),
    Error(ReadError),
}

/// [`Content`] as JSON; an image's data follows the JSON.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireContent {
    kind: Kind,
    name: String,
    bytes: u64,
    detail: String,
    text: String,
    image: Option<WireImage>,
    pdf: Option<WirePdf>,
    notes: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireImage {
    mime: String,
    width: u32,
    height: u32,
    original_width: u32,
    original_height: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePdf {
    pages: u32,
    pages_without_text: Vec<u32>,
}

/// The most the parent reads from a helper for a read with these limits; more ends the helper.
pub fn output_cap(limits: &Limits) -> usize {
    // Text can grow six-fold as JSON (`\u0001`), and an image goes as it is.
    (4 << 20) + limits.text_bytes.saturating_mul(8) + limits.image_bytes.saturating_mul(2)
}

// ------------------------------------------------------------------------------- the helper

/// Serves one read on standard input and output; the process's exit code.
fn serve() -> i32 {
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    if (&mut input)
        .take(MAX_REQUEST_LINE as u64)
        .read_until(b'\n', &mut line)
        .is_err()
    {
        return 2;
    }
    let Ok(req) = serde_json::from_slice::<Request>(&line) else {
        return 2;
    };
    if req.bytes > req.limits.file_bytes {
        return 2;
    }
    let mut bytes = Vec::with_capacity(req.bytes as usize);
    if (&mut input)
        .take(req.bytes)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 != req.bytes
    {
        return 2;
    }
    let mut parts = Vec::new();
    for (ext, n) in &req.parts {
        let mut part = Vec::new();
        if *n > req.limits.file_bytes
            || (&mut input).take(*n).read_to_end(&mut part).is_err()
            || part.len() as u64 != *n
        {
            return 2;
        }
        parts.push((ext.clone(), part));
    }
    drop(input);
    let env = Env {
        python: req.python.clone(),
    };
    let (reply, data) = match req.op {
        Op::Read => {
            let r = match &req.path {
                Some(p) => crate::read_path(p, &req.range, &req.limits, &env),
                None if !req.parts.is_empty() => {
                    crate::read_dataset(&req.name, bytes, parts, &req.limits)
                }
                None => crate::read(&req.name, bytes, &req.range, &req.limits, &env),
            };
            match r {
                Ok(c) => wire(c),
                Err(e) => (Reply::Error(e), Vec::new()),
            }
        }
        Op::Describe => {
            match crate::describe(&req.name, bytes, req.sheet.as_deref(), &req.limits, &env) {
                Ok(s) => (Reply::Summary(s), Vec::new()),
                Err(e) => (Reply::Error(e), Vec::new()),
            }
        }
    };
    let Ok(json) = serde_json::to_vec(&reply) else {
        return 2;
    };
    let mut out = std::io::stdout().lock();
    let written = write!(
        out,
        "\n{MARK} {} {} {}\n",
        req.nonce,
        json.len(),
        data.len()
    )
    .and_then(|()| out.write_all(&json))
    .and_then(|()| out.write_all(&data))
    .and_then(|()| out.flush());
    // Exiting at once also ends a read the time limit gave up on.
    if written.is_ok() { 0 } else { 2 }
}

fn wire(c: Content) -> (Reply, Vec<u8>) {
    let (image, data) = match c.image {
        Some(i) => (
            Some(WireImage {
                mime: i.mime.into(),
                width: i.width,
                height: i.height,
                original_width: i.original_width,
                original_height: i.original_height,
            }),
            i.data,
        ),
        None => (None, Vec::new()),
    };
    let content = WireContent {
        kind: c.kind,
        name: c.name,
        bytes: c.bytes,
        detail: c.detail,
        text: c.text,
        image,
        pdf: c.pdf.map(|p| WirePdf {
            pages: p.pages,
            pages_without_text: p.pages_without_text,
        }),
        notes: c.notes,
    };
    (Reply::Content(content), data)
}

// ------------------------------------------------------------------------------- the parent

/// [`crate::read`] in a helper process.
pub fn read(
    name: &str,
    bytes: Vec<u8>,
    range: &Range,
    limits: &Limits,
    env: &Env,
) -> Result<Content, ReadError> {
    // Refusals that need no parser are made here, without starting a process.
    crate::kind_of(name)?;
    let size = bytes.len() as u64;
    if size > limits.file_bytes {
        return Err(crate::too_large(name, size, limits.file_bytes));
    }
    let req = request(Op::Read, name, None, range, None, limits, env, size);
    content(name, call(name, req, bytes, limits)?)
}

/// [`crate::read_dataset`] in a helper process: a dataset and the files it is read with, all
/// read by the caller.
pub fn read_dataset(
    name: &str,
    bytes: Vec<u8>,
    parts: Vec<(String, Vec<u8>)>,
    limits: &Limits,
) -> Result<Content, ReadError> {
    crate::kind_of(name)?;
    for (ext, b) in std::iter::once(("", &bytes)).chain(parts.iter().map(|(e, b)| (e.as_str(), b)))
    {
        let size = b.len() as u64;
        if size > limits.file_bytes {
            let n = if ext.is_empty() {
                name.to_owned()
            } else {
                Path::new(name)
                    .with_extension(ext)
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(crate::too_large(&n, size, limits.file_bytes));
        }
    }
    let mut req = request(
        Op::Read,
        name,
        None,
        &Range::default(),
        None,
        limits,
        &Env::default(),
        bytes.len() as u64,
    );
    req.parts = parts
        .iter()
        .map(|(e, b)| (e.clone(), b.len() as u64))
        .collect();
    let mut all = bytes;
    for (_, b) in parts {
        all.extend(b);
    }
    content(name, call(name, req, all, limits)?)
}

/// [`crate::read_path`] in a helper process: the file is read here and its bytes sent, except
/// a shapefile's, which the helper reads with the files beside it.
pub fn read_path(
    path: &Path,
    range: &Range,
    limits: &Limits,
    env: &Env,
) -> Result<Content, ReadError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let kind = crate::kind_of(&name)?;
    let meta = std::fs::metadata(path)
        .map_err(|e| ReadError::new(ErrorKind::Io, format!("{name} could not be opened: {e}")))?;
    if !meta.is_file() {
        return Err(ReadError::new(
            ErrorKind::Io,
            format!("{name} is not a file"),
        ));
    }
    if meta.len() > limits.file_bytes {
        return Err(crate::too_large(&name, meta.len(), limits.file_bytes));
    }
    if kind == Kind::Geo {
        let req = request(Op::Read, &name, Some(path), range, None, limits, env, 0);
        return content(&name, call(&name, req, Vec::new(), limits)?);
    }
    let bytes = std::fs::read(path)
        .map_err(|e| ReadError::new(ErrorKind::Io, format!("{name} could not be read: {e}")))?;
    read(&name, bytes, range, limits, env)
}

/// [`crate::describe`] in a helper process.
pub fn describe(
    name: &str,
    bytes: Vec<u8>,
    sheet: Option<&str>,
    limits: &Limits,
    env: &Env,
) -> Result<TableSummary, ReadError> {
    crate::describable(name)?;
    let size = bytes.len() as u64;
    if size > limits.file_bytes {
        return Err(crate::too_large(name, size, limits.file_bytes));
    }
    let req = request(
        Op::Describe,
        name,
        None,
        &Range::default(),
        sheet,
        limits,
        env,
        size,
    );
    match call(name, req, bytes, limits)? {
        (Reply::Summary(s), _) => Ok(s),
        (Reply::Error(e), _) => Err(e),
        (Reply::Content(_), _) => Err(stopped(name, Some("it gave the wrong kind of result"))),
    }
}

#[allow(clippy::too_many_arguments)]
fn request(
    op: Op,
    name: &str,
    path: Option<&Path>,
    range: &Range,
    sheet: Option<&str>,
    limits: &Limits,
    env: &Env,
    bytes: u64,
) -> Request {
    Request {
        op,
        name: name.to_owned(),
        path: path.map(Path::to_path_buf),
        range: range.clone(),
        sheet: sheet.map(str::to_owned),
        limits: limits.clone(),
        python: env.python.clone(),
        nonce: String::new(),
        bytes,
        parts: Vec::new(),
    }
}

fn content(name: &str, (reply, data): (Reply, Vec<u8>)) -> Result<Content, ReadError> {
    let c = match reply {
        Reply::Content(c) => c,
        Reply::Error(e) => return Err(e),
        Reply::Summary(_) => return Err(stopped(name, Some("it gave the wrong kind of result"))),
    };
    let image = match c.image {
        Some(i) => Some(ImageData {
            mime: match i.mime.as_str() {
                "image/png" => "image/png",
                "image/jpeg" => "image/jpeg",
                "image/gif" => "image/gif",
                "image/webp" => "image/webp",
                _ => return Err(stopped(name, Some("it gave an image of an unknown type"))),
            },
            data,
            width: i.width,
            height: i.height,
            original_width: i.original_width,
            original_height: i.original_height,
        }),
        None => None,
    };
    Ok(Content {
        kind: c.kind,
        name: c.name,
        bytes: c.bytes,
        detail: c.detail,
        text: c.text,
        image,
        pdf: c.pdf.map(|p| PdfInfo {
            pages: p.pages,
            pages_without_text: p.pages_without_text,
        }),
        notes: c.notes,
    })
}

/// The refusal for a helper that ended without a usable result.
fn stopped(name: &str, why: Option<&str>) -> ReadError {
    let why = why.map(|w| format!(": {w}")).unwrap_or_default();
    ReadError::new(
        ErrorKind::Stopped,
        format!("{name} could not be read safely (the reader stopped{why})"),
    )
}

/// A number for one read that a file can't guess.
fn nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let words: Vec<u64> = (0..2)
        .map(|_| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or_default(),
            );
            h.write_u32(std::process::id());
            h.finish()
        })
        .collect();
    format!("{:016x}{:016x}", words[0], words[1])
}

/// What the stdout reader saw.
enum Output {
    Ended(Vec<u8>),
    TooMuch,
}

/// Starts the helper, sends the request and the bytes, and waits for the result within the
/// time limit.
fn call(
    name: &str,
    mut req: Request,
    bytes: Vec<u8>,
    limits: &Limits,
) -> Result<(Reply, Vec<u8>), ReadError> {
    let nonce = nonce();
    req.nonce = nonce.clone();
    let uses_python = req.python.is_some();
    let program = program().map_err(|e| not_started(name, &e))?;
    let mut cmd = Command::new(&program.exe);
    cmd.args(&program.args)
        .envs(program.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // What a crashing parser prints there is not passed on.
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: `logos mcp` may have no console, and the helper would open one.
        cmd.creation_flags(0x0800_0000);
    }
    // Its own process group, so the kill below reaches what the helper started too.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| not_started(name, &e))?;
    let job = job::Job::of(&child);
    let pid = child.id();

    let mut line = serde_json::to_vec(&req).expect("a request is JSON");
    line.push(b'\n');
    let mut stdin = child.stdin.take().expect("piped");
    std::thread::spawn(move || {
        // A helper that ends early closes the pipe; that shows as a missing result.
        let _ = stdin
            .write_all(&line)
            .and_then(|()| stdin.write_all(&bytes));
    });
    let cap = output_cap(limits);
    let mut stdout = child.stdout.take().expect("piped");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let r = (&mut stdout).take(cap as u64 + 1).read_to_end(&mut out);
        let _ = tx.send(match r {
            Ok(_) if out.len() > cap => Output::TooMuch,
            _ => Output::Ended(out),
        });
    });
    let waited = rx.recv_timeout(limits.time + START_TIME);
    // The result is in, or won't come: the helper and anything it started end now.
    match &job {
        Some(j) => j.kill(),
        None => {
            let _ = child.kill();
        }
    }
    let _ = child.wait();
    // Outside Windows a job is a process group, so the drop does nothing there.
    #[cfg_attr(not(windows), allow(clippy::drop_non_drop))]
    drop(job);
    if uses_python {
        remove_scratch(pid);
    }
    let out = match waited {
        Ok(Output::Ended(out)) => out,
        Ok(Output::TooMuch) => {
            return Err(stopped(name, Some("its output was over the limit")));
        }
        Err(_) => {
            return Err(ReadError::new(
                ErrorKind::TimedOut,
                format!(
                    "{name} took longer than {} seconds to read and was left out",
                    limits.time.as_secs()
                ),
            ));
        }
    };
    // A crash, a failed allocation or a stack overflow: the helper ended without a result.
    parse(&out, &nonce).ok_or_else(|| stopped(name, None))
}

fn not_started(name: &str, e: &std::io::Error) -> ReadError {
    ReadError::new(
        ErrorKind::Stopped,
        format!("{name} could not be read: the file reader could not be started ({e})"),
    )
}

/// The reply behind the last marker with `nonce`, and the data after it.
fn parse(out: &[u8], nonce: &str) -> Option<(Reply, Vec<u8>)> {
    let mark = format!("\n{MARK} {nonce} ");
    let at = out
        .windows(mark.len())
        .rposition(|w| w == mark.as_bytes())?
        + mark.len();
    let rest = &out[at..];
    let end = rest.iter().position(|&b| b == b'\n')?;
    let head = std::str::from_utf8(&rest[..end]).ok()?;
    let mut sizes = head.split(' ').map(|s| s.parse::<usize>().ok());
    let (json, data) = (sizes.next()??, sizes.next()??);
    let body = &rest[end + 1..];
    if body.len() < json.checked_add(data)? {
        return None;
    }
    let reply = serde_json::from_slice(&body[..json]).ok()?;
    Some((reply, body[json..json + data].to_vec()))
}

/// Removes the folders a killed helper made for Python (`stats::Scratch`).
fn remove_scratch(pid: u32) {
    let prefix = crate::stats::scratch_prefix(pid);
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// A Job Object holding one helper and whatever it starts.
    pub(super) struct Job(HANDLE);

    // SAFETY: a job handle can be used and closed from any thread.
    unsafe impl Send for Job {}

    impl Job {
        /// Puts the helper in a new job with the memory limit, or `None` where that fails
        /// (then only the helper itself is killed). The helper reads nothing before the
        /// parent writes the request, which comes after this.
        pub(super) fn of(child: &std::process::Child) -> Option<Job> {
            // SAFETY: plain Win32 calls on a handle this function owns, and the child's
            // process handle, which lives as long as `child`.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return None;
                }
                let job = Job(h);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_PROCESS_MEMORY
                    | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
                info.ProcessMemoryLimit = super::MEMORY_BYTES;
                let set = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set == 0 || AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0
                {
                    return None;
                }
                Some(job)
            }
        }

        pub(super) fn kill(&self) {
            // SAFETY: the handle is open until `drop`.
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: closed once; with KILL_ON_JOB_CLOSE this also ends anything left.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(unix)]
mod job {
    /// The helper's process group: killing it ends the helper and what it started (a child
    /// that left the group, with `setsid`, is not reached).
    pub(super) struct Job(i32);

    impl Job {
        pub(super) fn of(child: &std::process::Child) -> Option<Job> {
            i32::try_from(child.id()).ok().map(Job)
        }

        pub(super) fn kill(&self) {
            // SAFETY: kill(2) with a negative pid signals a group; the helper is not yet
            // reaped, so its pid (the group's id) cannot belong to anything else.
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }
}

#[cfg(not(any(unix, windows)))]
mod job {
    /// No job here: the parent kills the helper itself.
    pub(super) struct Job;

    impl Job {
        pub(super) fn of(_: &std::process::Child) -> Option<Job> {
            None
        }

        pub(super) fn kill(&self) {}
    }
}

#[cfg(test)]
#[path = "helper_tests.rs"]
mod tests;
