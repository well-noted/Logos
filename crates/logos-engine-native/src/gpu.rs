//! `diffuse` and `diffuse4` on a GPU, with the `gpu` feature.
//!
//! The shader (`diffuse.wgsl`) runs [`crate::diffusion`]'s arithmetic for every patch at once
//! and gives the same bits as the CPU: it holds each double as two 32-bit words and does the
//! additions and multiplications itself with integers, rounding as IEEE 754 does, so it
//! needs no 64-bit floats on the GPU and no compiler can change the rounding. Whatever the
//! GPU can't do falls back to the CPU, which gives the same results: worlds with fewer patches
//! than [`GpuOptions::min_patches`], values of 2^1020 or more in size (the shader leaves out
//! the overflow cases), buffers larger than the GPU allows, and any error the GPU reports.
//!
//! A [`Gpu`] holds a device, its pipeline and the buffers for the last world size, and can be
//! shared between models ([`crate::Model::set_gpu`]). Opening one checks the shader's results
//! against the CPU's and refuses a GPU that differs ([`GpuError::WrongResults`]).

use std::sync::{Arc, Mutex, mpsc};

use crate::diffusion;
use crate::topology::Topology;

/// The shader's workgroup size.
const WORKGROUP: u32 = 64;

/// Values of this exponent field (2^1020) or more go to the CPU; see `diffuse.wgsl`.
const LARGEST_EXPONENT: u64 = 1023 + 1020;

/// Whether renderers that run on the CPU are left alone. On Windows on ARM, Microsoft Basic
/// Render Driver, which stands in on a computer without a GPU of its own, stopped the whole
/// program with an access violation in some runs. Elsewhere [`Gpu::new`]'s check refuses it.
const NO_SOFTWARE: bool = cfg!(all(target_os = "windows", target_arch = "aarch64"));

/// A GPU wgpu can run compute shaders on, as [`Gpu::adapters`] lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// The place in [`Gpu::adapters`]'s list, for [`GpuOptions::adapter`].
    pub index: usize,
    pub name: String,
    /// The graphics interface: Vulkan, Dx12, Metal or Gl.
    pub backend: String,
    /// Integrated, discrete, virtual or a CPU that stands in for a GPU.
    pub kind: String,
    pub driver: String,
    /// A renderer that runs on the CPU (Microsoft Basic Render Driver, llvmpipe), much slower
    /// than the engine's own CPU path.
    pub software: bool,
}

/// Which GPU to use and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuOptions {
    /// A place in [`Gpu::adapters`]'s list; `None` lets wgpu choose, preferring a fast GPU.
    pub adapter: Option<usize>,
    /// Worlds with fewer patches diffuse on the CPU, where copying the values to the GPU and
    /// back costs more than the work.
    pub min_patches: usize,
}

impl Default for GpuOptions {
    fn default() -> GpuOptions {
        GpuOptions {
            adapter: None,
            min_patches: 10_000,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no GPU that wgpu can use was found")]
    NoAdapter,
    #[error("there is no GPU number {0}; wgpu found {1}")]
    NoSuchAdapter(usize, usize),
    /// [`NO_SOFTWARE`].
    #[error("{0} runs on the CPU, and is not used on Windows on ARM")]
    Software(String),
    #[error("the GPU could not be opened: {0}")]
    Device(String),
    /// [`Gpu::new`]'s check found a result that differs from the CPU's.
    #[error("the GPU's results differ from the CPU's: {0}")]
    WrongResults(String),
}

/// Why a diffusion ran on the CPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fallback {
    /// Fewer patches than [`GpuOptions::min_patches`].
    FewPatches,
    /// A value of 2^1020 or more in size, infinite or not a number.
    LargeValue,
    /// The world needs larger buffers than the GPU allows.
    LargeWorld,
    /// The GPU reported an error.
    Failed(String),
}

/// How many diffusions ran where, since the GPU was set ([`crate::Model::gpu_stats`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuStats {
    pub on_gpu: u64,
    pub few_patches: u64,
    pub large_values: u64,
    pub large_worlds: u64,
    pub failed: u64,
    /// The last error the GPU reported.
    pub last_error: Option<String>,
}

impl GpuStats {
    fn count(&mut self, fallback: Fallback) {
        match fallback {
            Fallback::FewPatches => self.few_patches += 1,
            Fallback::LargeValue => self.large_values += 1,
            Fallback::LargeWorld => self.large_worlds += 1,
            Fallback::Failed(e) => {
                self.failed += 1;
                self.last_error = Some(e);
            }
        }
    }
}

/// A GPU ready to diffuse.
pub struct Gpu {
    adapter: Adapter,
    options: GpuOptions,
    max_buffer: u64,
    max_groups: u32,
    /// The device and everything made on it, used by one thread at a time; `None` once the
    /// process began to end and [`close_at_exit`] destroyed the device. A closed GPU reports
    /// [`Fallback::Failed`], so the CPU, which gives the same bits, does the work.
    state: Mutex<Option<State>>,
}

/// The device and what was made on it. The fields drop in this order: the buffers and the
/// pipelines before the queue and the device.
struct State {
    /// The buffers for the last world size.
    buffers: Option<Buffers>,
    diffuse: wgpu::ComputePipeline,
    arithmetic: wgpu::ComputePipeline,
    queue: wgpu::Queue,
    device: wgpu::Device,
}

impl std::fmt::Debug for Gpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gpu")
            .field("adapter", &self.adapter)
            .field("options", &self.options)
            .finish()
    }
}

/// The buffers for one world: the neighbor table stays while the topology does.
struct Buffers {
    topology: Topology,
    params: wgpu::Buffer,
    old: wgpu::Buffer,
    new: wgpu::Buffer,
    readback: wgpu::Buffer,
    _neighbors: Option<wgpu::Buffer>,
    bind_group: wgpu::BindGroup,
}

/// The graphics interfaces wgpu may look at: `LOGOS_GPU_BACKENDS` (`all`, or a comma list such as
/// `vulkan,gl`) if set, else every interface except OpenGL on Linux and every interface elsewhere.
///
/// On Linux the OpenGL adapter (EGL) of a headless NVIDIA node never opened (its device was lost
/// as soon as it was used), yet looking at it loaded NVIDIA's EGL and OpenGL driver parts and
/// started their threads in every process. Vulkan is the interface there, so OpenGL is left out
/// unless asked. On its own this does not stop the exit crashes seen on headless Linux nodes, which
/// happened without the OpenGL adapter too; [`close_at_exit`] does.
fn backends() -> wgpu::Backends {
    match std::env::var("LOGOS_GPU_BACKENDS") {
        Ok(list) if list.trim().eq_ignore_ascii_case("all") => wgpu::Backends::all(),
        Ok(list) if !list.trim().is_empty() => wgpu::Backends::from_comma_list(&list),
        _ if cfg!(target_os = "linux") => wgpu::Backends::all() - wgpu::Backends::GL,
        _ => wgpu::Backends::all(),
    }
}

fn instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = backends();
    wgpu::Instance::new(descriptor)
}

fn all_adapters(instance: &wgpu::Instance) -> Vec<wgpu::Adapter> {
    pollster::block_on(instance.enumerate_adapters(backends()))
        .into_iter()
        .filter(|a| {
            a.get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
        })
        .collect()
}

fn describe(index: usize, adapter: &wgpu::Adapter) -> Adapter {
    let info = adapter.get_info();
    Adapter {
        index,
        name: info.name,
        backend: format!("{:?}", info.backend),
        kind: format!("{:?}", info.device_type),
        driver: [info.driver, info.driver_info]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        software: info.device_type == wgpu::DeviceType::Cpu,
    }
}

impl Gpu {
    /// The GPUs wgpu can run compute shaders on, each through every interface it offers.
    pub fn adapters() -> Vec<Adapter> {
        all_adapters(&instance())
            .iter()
            .enumerate()
            .map(|(i, a)| describe(i, a))
            .collect()
    }

    /// Opens a GPU and builds the shader.
    pub fn new(options: GpuOptions) -> Result<Arc<Gpu>, GpuError> {
        let instance = instance();
        let (adapter, description) = match options.adapter {
            Some(i) => {
                let mut all = all_adapters(&instance);
                let found = all.len();
                if i >= found {
                    return Err(GpuError::NoSuchAdapter(i, found));
                }
                let adapter = all.swap_remove(i);
                let description = describe(i, &adapter);
                (adapter, description)
            }
            None => {
                let adapter =
                    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: wgpu::PowerPreference::HighPerformance,
                        ..Default::default()
                    }))
                    .map_err(|_| GpuError::NoAdapter)?;
                let info = adapter.get_info();
                let index = all_adapters(&instance)
                    .iter()
                    .position(|a| a.get_info() == info)
                    .unwrap_or(0);
                let description = describe(index, &adapter);
                (adapter, description)
            }
        };
        if NO_SOFTWARE && description.software {
            return Err(GpuError::Software(description.name));
        }
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("logos diffuse"),
            required_limits: limits.clone(),
            ..Default::default()
        }))
        .map_err(|e| GpuError::Device(e.to_string()))?;
        let module = device.create_shader_module(wgpu::include_wgsl!("diffuse.wgsl"));
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let diffuse = pipeline("main");
        let arithmetic = pipeline("arithmetic");
        let gpu = Gpu {
            adapter: description,
            options,
            max_buffer: limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size),
            max_groups: limits.max_compute_workgroups_per_dimension,
            state: Mutex::new(Some(State {
                buffers: None,
                diffuse,
                arithmetic,
                queue,
                device,
            })),
        };
        gpu.check()?;
        let gpu = Arc::new(gpu);
        close_at_exit(&gpu);
        Ok(gpu)
    }

    /// Diffuses small worlds and does arithmetic on values of many kinds, and refuses the GPU
    /// if a result differs from the CPU's by a bit. Microsoft Basic Render Driver (a software
    /// renderer for DirectX 12) passed the arithmetic but gave every diffused patch a share
    /// of zero from its neighbors, for a reason not found; a driver that compiles the shader
    /// wrongly must not give results the CPU wouldn't. Besides ordinary values the cases have
    /// subnormal numbers and products that underflow, values next to 2^1020 (the
    /// largest the GPU takes), sums and differences that cancel, zeros of both signs, worlds
    /// that are not square and wrap, one patch wide, and worlds that take more than one row of
    /// the dispatch: the check cuts a row at [`CHECK_ROW_GROUPS`] workgroups so that a small
    /// world takes many rows, through the same code as a world larger than the GPU's own row.
    fn check(&self) -> Result<(), GpuError> {
        let values: Vec<f64> = (0..99u64)
            .map(|i| match i % 5 {
                0 => f64::from_bits(i * 0x0000_1234_5678_9ABC),
                1 => (i as f64 - 50.0) * 0.1,
                2 => ((i * 37 % 23) as f64 - 11.0) / 3.0 * 10f64.powi((i % 9) as i32 - 4),
                3 => -(i as f64) / 7.0,
                _ => 0.0,
            })
            .collect();
        let wrong = |what: &str, ours: &[f64], cpu: &[f64]| -> Result<(), GpuError> {
            match (0..cpu.len())
                .find(|&i| ours.get(i).map(|v| v.to_bits()) != Some(cpu[i].to_bits()))
            {
                Some(i) => Err(GpuError::WrongResults(format!(
                    "{what}, value {i}: CPU {:?}, GPU {:?}",
                    cpu[i],
                    ours.get(i)
                ))),
                None => Ok(()),
            }
        };
        let failed = |e: Fallback| GpuError::WrongResults(format!("{e:?}"));
        let mut pairs = values[..98].to_vec();
        pairs.extend(special_pairs());
        let ours = self.arithmetic(&pairs).map_err(failed)?;
        let cpu: Vec<f64> = pairs
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[a, b]| [a + b, a - b, a * b])
            .collect();
        wrong("arithmetic", &ours, &cpu)?;
        let special = special_values();
        let worlds = [
            ((-5, 5), (-4, 4), true, false),
            ((0, 10), (-8, 0), false, true),
            ((-7, 6), (-2, 2), true, true),
            ((0, 0), (-6, 6), true, true),
            ((-20, 19), (-12, 12), true, true),
        ];
        for (n, (xs, ys, wrap_x, wrap_y)) in worlds.into_iter().enumerate() {
            let t = Topology::new(xs, ys, wrap_x, wrap_y).expect("has patch 0 0");
            // Ordinary values in the first world, special ones after.
            let from = if n == 0 { &values } else { &special };
            let old: Vec<f64> = (0..t.patch_count())
                .map(|i| from[(i * 7 + n) % from.len()])
                .collect();
            for eight in [true, false] {
                let ours = self
                    .diffuse_rows(&old, &t, eight, 0.37, CHECK_ROW_GROUPS)
                    .map_err(failed)?;
                let cpu = diffusion::diffuse(&old, &t, eight, 0.37);
                let what = format!(
                    "{} in a {} by {} world",
                    if eight { "diffuse" } else { "diffuse4" },
                    xs.1 - xs.0 + 1,
                    ys.1 - ys.0 + 1
                );
                wrong(&what, &ours, &cpu)?;
            }
        }
        Ok(())
    }

    pub fn adapter(&self) -> &Adapter {
        &self.adapter
    }

    pub fn options(&self) -> GpuOptions {
        self.options
    }

    /// The new value of every patch, as [`diffusion::diffuse`] gives it, computed on the GPU;
    /// or why it should be computed on the CPU instead.
    pub fn diffuse(
        &self,
        old: &[f64],
        topology: &Topology,
        eight: bool,
        amount: f64,
    ) -> Result<Vec<f64>, Fallback> {
        if old.len() < self.options.min_patches {
            return Err(Fallback::FewPatches);
        }
        self.diffuse_now(old, topology, eight, amount)
    }

    /// [`Gpu::diffuse`] whatever the world's size.
    fn diffuse_now(
        &self,
        old: &[f64],
        topology: &Topology,
        eight: bool,
        amount: f64,
    ) -> Result<Vec<f64>, Fallback> {
        self.diffuse_rows(old, topology, eight, amount, self.max_groups)
    }

    /// [`Gpu::diffuse_now`] with rows of the dispatch of at most this many workgroups.
    fn diffuse_rows(
        &self,
        old: &[f64],
        topology: &Topology,
        eight: bool,
        amount: f64,
        row_groups: u32,
    ) -> Result<Vec<f64>, Fallback> {
        if old
            .iter()
            .any(|v| (v.to_bits() >> 52) & 0x7FF >= LARGEST_EXPONENT)
        {
            return Err(Fallback::LargeValue);
        }
        let count = old.len() as u64;
        if count * 32 > self.max_buffer {
            return Err(Fallback::LargeWorld);
        }
        let scale = if eight { 0.125f64 } else { 0.25 };
        let groups = dispatch(count, row_groups.min(self.max_groups));
        let params = params(old.len(), u32::from(eight), amount, scale, groups.2);
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.as_mut().ok_or_else(closed)?;
        if state
            .buffers
            .as_ref()
            .is_none_or(|b| b.topology != *topology)
        {
            state.buffers = None;
            let neighbors = diffusion::neighbor_table(topology);
            state.buffers = Some(state.buffers(
                &state.diffuse,
                *topology,
                count * 8,
                count * 8,
                Some(&neighbors),
            ));
        }
        let state: &State = state;
        let buffers = state.buffers.as_ref().expect("made above");
        state.run(&state.diffuse, buffers, &params, old, groups, old.len())
    }

    /// For the tests: the sum, difference and product of each pair of values, `[a, b, a, b,
    /// ...]` in and `[a + b, a - b, a * b, ...]` out, from the shader's arithmetic. The values
    /// must be finite and under 2^1020 in size.
    pub fn arithmetic(&self, pairs: &[f64]) -> Result<Vec<f64>, Fallback> {
        let count = (pairs.len() / 2) as u64;
        let groups = dispatch(count, self.max_groups);
        let params = params(count as usize, 0, 0.0, 0.0, groups.2);
        let one = Topology::new((0, 0), (0, 0), false, false).expect("has patch 0 0");
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.as_ref().ok_or_else(closed)?;
        let buffers = state.buffers(&state.arithmetic, one, count * 16, count * 24, None);
        state.run(
            &state.arithmetic,
            &buffers,
            &params,
            pairs,
            groups,
            count as usize * 3,
        )
    }

    /// Destroys the device (after the work it was given is done) unless another thread is
    /// using it for longer than a second.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn close(&self) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        let mut guard = loop {
            match self.state.try_lock() {
                Ok(guard) => break guard,
                Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if std::time::Instant::now() > deadline {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
        };
        if let Some(state) = guard.take() {
            let _ = state.device.poll(wgpu::PollType::wait_indefinitely());
            drop(state);
        }
    }
}

/// What a closed GPU reports.
fn closed() -> Fallback {
    Fallback::Failed("the GPU was closed because the process is ending".to_string())
}

/// Destroys the devices of every open [`Gpu`] when the process ends, on Linux, before the NVIDIA
/// driver's own exit handlers run.
///
/// On NVIDIA's Linux driver (615.71.09) a process that ended
/// with a Vulkan device still open crashed or hung in the driver's exit handlers (`libEGL_nvidia`,
/// `libnvidia-eglcore`): a heap corrupted in `libnvidia-gpucomp`, or one of the driver's shader
/// compiler threads still running while the handlers tore the driver down. It happened in every
/// process that had also tried the OpenGL adapter, and now and then without it; a process that
/// dropped its devices first never did. Logos keeps a GPU open until the process ends (the app's
/// shared GPU, the tests' GPUs), so a C `atexit` handler closes them. It is registered after each
/// GPU is opened, when the driver is loaded and its handlers registered, and handlers run in the
/// reverse order of registering, so it runs first. A GPU that another thread is still using a
/// second later is left open. `LOGOS_GPU_KEEP_AT_EXIT=1` leaves every GPU open (for diagnosis).
fn close_at_exit(gpu: &Arc<Gpu>) {
    #[cfg(target_os = "linux")]
    {
        use std::sync::Weak;
        static OPEN: Mutex<Vec<Weak<Gpu>>> = Mutex::new(Vec::new());

        extern "C" fn close_all() {
            // Nothing may unwind out of an exit handler.
            let _ = std::panic::catch_unwind(|| {
                let open = std::mem::take(&mut *OPEN.lock().unwrap_or_else(|e| e.into_inner()));
                for gpu in open.iter().filter_map(Weak::upgrade) {
                    gpu.close();
                }
            });
        }

        unsafe extern "C" {
            fn atexit(handler: extern "C" fn()) -> std::os::raw::c_int;
        }

        if std::env::var("LOGOS_GPU_KEEP_AT_EXIT").is_ok_and(|v| v == "1") {
            return;
        }
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        open.retain(|g| g.strong_count() > 0);
        open.push(Arc::downgrade(gpu));
        // SAFETY: `close_all` is an `extern "C"` function that does not unwind; registering it
        // again only makes it run again, which finds nothing left to close.
        unsafe {
            atexit(close_all);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = gpu;
}

impl State {
    fn buffers(
        &self,
        pipeline: &wgpu::ComputePipeline,
        topology: Topology,
        old_bytes: u64,
        new_bytes: u64,
        neighbors: Option<&[u32]>,
    ) -> Buffers {
        let storage = |label, size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let params = storage(
            "params",
            32,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let old = storage(
            "old",
            old_bytes.max(8),
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let new = storage(
            "new",
            new_bytes.max(8),
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let readback = storage(
            "readback",
            new_bytes.max(8),
            wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        );
        // The test entry point doesn't use the neighbors, so its layout has no binding 2.
        let table = neighbors.map(|table| {
            let buffer = storage(
                "neighbors",
                table.len() as u64 * 4,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            self.queue.write_buffer(&buffer, 0, &words(table));
            buffer
        });
        let mut entries = vec![(0, &params), (1, &old), (3, &new)];
        if let Some(table) = &table {
            entries.push((2, table));
        }
        let entries: Vec<_> = entries
            .into_iter()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        Buffers {
            topology,
            params,
            old,
            new,
            readback,
            _neighbors: table,
            bind_group,
        }
    }

    /// Copies the values in, runs the shader on these workgroups ([`dispatch`]) and copies the
    /// first `results` values out.
    fn run(
        &self,
        pipeline: &wgpu::ComputePipeline,
        buffers: &Buffers,
        params: &[u8],
        values: &[f64],
        (x, y, _): (u32, u32, u32),
        results: usize,
    ) -> Result<Vec<f64>, Fallback> {
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        self.queue.write_buffer(&buffers.params, 0, params);
        self.queue.write_buffer(&buffers.old, 0, &doubles(values));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &buffers.bind_group, &[]);
            pass.dispatch_workgroups(x, y, 1);
        }
        let size = buffers.new.size();
        encoder.copy_buffer_to_buffer(&buffers.new, 0, &buffers.readback, 0, size);
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        buffers
            .readback
            .map_async(wgpu::MapMode::Read, .., move |r| {
                let _ = sender.send(r);
            });
        let polled = self.device.poll(wgpu::PollType::wait_indefinitely());
        let errors = [
            pollster::block_on(memory.pop()),
            pollster::block_on(validation.pop()),
        ];
        if let Some(e) = errors.into_iter().flatten().next() {
            return Err(Fallback::Failed(e.to_string()));
        }
        polled.map_err(|e| Fallback::Failed(e.to_string()))?;
        match receiver.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(Fallback::Failed(e.to_string())),
            Err(e) => return Err(Fallback::Failed(e.to_string())),
        }
        let new = match buffers.readback.get_mapped_range(..) {
            Ok(view) => Ok(view
                .as_chunks::<8>()
                .0
                .iter()
                .take(results)
                .map(|&b| f64::from_le_bytes(b))
                .collect()),
            Err(e) => Err(Fallback::Failed(e.to_string())),
        };
        buffers.readback.unmap();
        new
    }
}

/// The workgroups in a row of the dispatch in [`Gpu::check`]'s diffusions.
const CHECK_ROW_GROUPS: u32 = 2;

/// Workgroups in x (at most `row_groups`) and y for `count` invocations, and invocations in a
/// row.
fn dispatch(count: u64, row_groups: u32) -> (u32, u32, u32) {
    let groups = count.div_ceil(u64::from(WORKGROUP)).max(1);
    let x = groups.min(u64::from(row_groups.max(1)));
    let y = groups.div_ceil(x);
    (x as u32, y as u32, x as u32 * WORKGROUP)
}

/// The largest double under 2^1020, the largest size the GPU takes.
fn below_limit() -> f64 {
    f64::from_bits(2f64.powi(1020).to_bits() - 1)
}

/// Values for [`Gpu::check`]'s diffusions besides ordinary ones: zeros of both signs,
/// subnormal numbers, the smallest normal ones, values next to 2^1020, and values next to
/// their own negations, so that neighbors' shares cancel.
fn special_values() -> Vec<f64> {
    let below = below_limit();
    vec![
        0.0,
        -0.0,
        5e-324,
        -5e-324,
        f64::MIN_POSITIVE / 2.0,
        f64::MIN_POSITIVE,
        -f64::MIN_POSITIVE,
        1.0,
        -1.0,
        1.0 / 3.0,
        -1.0 / 3.0,
        f64::from_bits((1.0f64 / 3.0).to_bits() + 1),
        2f64.powi(1019),
        -2f64.powi(1019),
        below,
        -below,
        f64::from_bits(below.to_bits() - 1),
        1e300,
        -1e300,
        0.1,
    ]
}

/// Pairs for [`Gpu::check`]'s arithmetic besides ordinary ones, none of whose sum, difference
/// or product reaches 2^1020 in size: subnormal numbers, with each other and with normal
/// ones; products that underflow to a subnormal number or to zero; values next to 2^1020 with
/// small ones; sums and differences that cancel; zeros of both signs; and exponents far apart.
fn special_pairs() -> Vec<f64> {
    let below = below_limit();
    let third = 1.0f64 / 3.0;
    let pairs: [(f64, f64); 18] = [
        (5e-324, 5e-324),
        (5e-324, -5e-324),
        (f64::MIN_POSITIVE / 2.0, f64::MIN_POSITIVE),
        (-f64::MIN_POSITIVE, f64::MIN_POSITIVE / 4.0),
        (5e-324, 1.5),
        (1e-160, 1e-160),
        (1e-200, -1e-200),
        (below, 0.5),
        (-below, 0.75),
        (2f64.powi(1019), -1.0),
        (2f64.powi(1019), 2f64.powi(-30)),
        (1.0, -(1.0 - 2f64.powi(-53))),
        (third, -f64::from_bits(third.to_bits() + 1)),
        (0.1 + 0.2, -0.3),
        (1e150, -1e150 * (1.0 + f64::EPSILON)),
        (0.0, -0.0),
        (-0.0, -0.0),
        (2f64.powi(900), 2f64.powi(-100)),
    ];
    pairs.into_iter().flat_map(|(a, b)| [a, b]).collect()
}

/// The shader's `Params`.
fn params(count: usize, eight: u32, amount: f64, scale: f64, row: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(32);
    for word in [count as u32, eight, row, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&amount.to_le_bytes());
    bytes.extend_from_slice(&scale.to_le_bytes());
    bytes
}

/// Doubles as the shader reads them: the low 32-bit word, then the high one.
fn doubles(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A model's GPU and what it has done ([`crate::eval::Io`]).
#[derive(Debug)]
pub(crate) struct GpuMode {
    pub(crate) gpu: Arc<Gpu>,
    pub(crate) stats: GpuStats,
}

impl GpuMode {
    /// On the GPU when it can, otherwise on the CPU; the same values either way.
    pub(crate) fn diffuse(
        &mut self,
        old: &[f64],
        topology: &Topology,
        eight: bool,
        amount: f64,
    ) -> Vec<f64> {
        match self.gpu.diffuse(old, topology, eight, amount) {
            Ok(new) => {
                self.stats.on_gpu += 1;
                new
            }
            Err(fallback) => {
                self.stats.count(fallback);
                diffusion::diffuse(old, topology, eight, amount)
            }
        }
    }
}
