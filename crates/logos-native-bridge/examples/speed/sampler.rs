//! A sampling profiler for the speed tool's `--sample` (Windows only, development only): while
//! `logos_native_bridge::speed::SAMPLING` is set, another thread stops the model's thread about
//! once a millisecond, notes where it is, and lets it go on; afterwards the places are named
//! from the build's debug symbols through `dbghelp.dll`, which comes with Windows. The build
//! needs line tables (`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`) for names; without them
//! the places are named by module and offset. With `LOGOS_SAMPLE_LINES` set, the places are
//! named by source file and line instead of by function, to see where in a function the time
//! goes.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

type Handle = *mut c_void;

const THREAD_SUSPEND_RESUME: u32 = 0x0002;
const THREAD_GET_CONTEXT: u32 = 0x0008;
const THREAD_QUERY_INFORMATION: u32 = 0x0040;
/// `CONTEXT_CONTROL` for x64: the instruction and stack pointers.
const CONTEXT_CONTROL: u32 = 0x0010_0001;
const SYMOPT_UNDNAME: u32 = 0x0000_0002;
const SYMOPT_DEFERRED_LOADS: u32 = 0x0000_0004;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentProcess() -> Handle;
    fn OpenThread(access: u32, inherit: i32, id: u32) -> Handle;
    fn SuspendThread(thread: Handle) -> u32;
    fn ResumeThread(thread: Handle) -> u32;
    fn GetThreadContext(thread: Handle, context: *mut Context) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "dbghelp")]
unsafe extern "system" {
    fn SymSetOptions(options: u32) -> u32;
    fn SymInitialize(process: Handle, search: *const u8, invade: i32) -> i32;
    fn SymFromAddr(process: Handle, address: u64, displacement: *mut u64, symbol: *mut u8) -> i32;
    fn SymGetLineFromAddr64(
        process: Handle,
        address: u64,
        displacement: *mut u32,
        line: *mut Line64,
    ) -> i32;
}

/// x64's `IMAGEHLP_LINE64`: its size, a key, the line, the file's name and the address.
#[repr(C)]
struct Line64 {
    size: u32,
    key: *mut c_void,
    line: u32,
    file: *const u8,
    address: u64,
}

/// x64's `CONTEXT`: 1,232 bytes, 16-aligned; `ContextFlags` at 0x30, `Rip` at 0xF8.
#[repr(C, align(16))]
struct Context([u8; 1232]);

/// The model's thread, as the sampler opens it.
pub struct Target {
    id: u32,
}

impl Target {
    /// The thread this is called on.
    pub fn current() -> Target {
        Target {
            // SAFETY: no inputs; it reports the calling thread.
            id: unsafe { GetCurrentThreadId() },
        }
    }
}

/// Samples `target` while `on` holds, until `stop`; the instruction addresses and how often.
pub fn sample(target: &Target, on: &AtomicBool, stop: Arc<AtomicBool>) -> HashMap<u64, u32> {
    let mut counts = HashMap::new();
    // SAFETY: the handle is checked and closed; the thread is resumed after each look.
    unsafe {
        let thread = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
            0,
            target.id,
        );
        if thread.is_null() {
            return counts;
        }
        let mut context = Box::new(Context([0; 1232]));
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
            if !on.load(Ordering::Relaxed) {
                continue;
            }
            if SuspendThread(thread) == u32::MAX {
                break;
            }
            context.0[0x30..0x34].copy_from_slice(&CONTEXT_CONTROL.to_le_bytes());
            // Nothing that allocates while the thread is stopped: it may hold the heap's lock.
            let got = GetThreadContext(thread, &mut *context) != 0;
            ResumeThread(thread);
            if got {
                let rip = u64::from_le_bytes(context.0[0xF8..0x100].try_into().expect("8 bytes"));
                *counts.entry(rip).or_insert(0) += 1;
            }
        }
        CloseHandle(thread);
    }
    counts
}

/// The samples by function, most first: each function's name and its share of the samples.
pub fn by_function(counts: &HashMap<u64, u32>) -> Vec<(String, f64)> {
    let total: u32 = counts.values().sum();
    let mut named: HashMap<String, u32> = HashMap::new();
    // SAFETY: dbghelp is initialized once for this process before it is asked; the symbol
    // buffer has the room its header says.
    unsafe {
        let process = GetCurrentProcess();
        SymSetOptions(SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS);
        // Symbols are looked for beside the program, where cargo puts its `.pdb`.
        let folder = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let deps = format!("{folder};{folder}\\..\\deps\0");
        let ready = SymInitialize(process, deps.as_ptr(), 1) != 0;
        const NAME: usize = 1024;
        // SYMBOL_INFO: 88 bytes of header, then the name.
        let mut buffer = vec![0u8; 88 + NAME];
        let lines = std::env::var_os("LOGOS_SAMPLE_LINES").is_some();
        for (&rip, &n) in counts {
            if lines && ready {
                let mut place = Line64 {
                    size: std::mem::size_of::<Line64>() as u32,
                    key: std::ptr::null_mut(),
                    line: 0,
                    file: std::ptr::null(),
                    address: 0,
                };
                let mut displacement = 0u32;
                if SymGetLineFromAddr64(process, rip, &mut displacement, &mut place) != 0
                    && !place.file.is_null()
                {
                    let file = std::ffi::CStr::from_ptr(place.file.cast()).to_string_lossy();
                    let file = file
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap_or_default()
                        .to_owned();
                    *named.entry(format!("{file}:{}", place.line)).or_insert(0) += n;
                    continue;
                }
            }
            buffer.fill(0);
            buffer[0..4].copy_from_slice(&88u32.to_le_bytes());
            buffer[80..84].copy_from_slice(&(NAME as u32).to_le_bytes());
            let mut displacement = 0u64;
            let name = if ready
                && SymFromAddr(process, rip, &mut displacement, buffer.as_mut_ptr()) != 0
            {
                let len = u32::from_le_bytes(buffer[76..80].try_into().expect("4 bytes")) as usize;
                String::from_utf8_lossy(&buffer[84..84 + len.min(NAME)]).into_owned()
            } else {
                format!("{rip:#x}")
            };
            *named.entry(name).or_insert(0) += n;
        }
    }
    let mut out: Vec<(String, f64)> = named
        .into_iter()
        .map(|(name, n)| (name, f64::from(n) / f64::from(total.max(1))))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}
