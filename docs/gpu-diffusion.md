# GPU diffusion: what has been checked

GPU diffusion is experimental and off by default (setting **Diffuse on the graphics card**). This
page says what has been tested and what has not. Its sources are test logs from two
research clusters (tests only) and an investigation of a crash at process exit (and its fix).

## Same numbers as the CPU

On every card below, the Vulkan adapter gave the CPU's bits in every test: `gpu` (1,080,000
arithmetic results, diffusion, a large world, the fallbacks), `gpu_edges` (96,800 diffusions with
special values), and the conformance runs (5 models, 8 snapshots, every diffusion on the GPU). No
difference was found.

| Where | Cards |
| :--- | :--- |
| Cluster A (4) | A100-SXM4-80GB, A30, H100 80GB, L40S |
| Cluster B (6) | GTX 1080 Ti, RTX 2080 Ti, V100 16GB, A100-PCIE-40GB, A40, RTX A6000 |
| A PC (2) | Intel Iris Xe and RTX 3050 Ti, on Vulkan and DX12 (the `gpu` and `gpu_edges` tests only, not the conformance runs) |

That is 12 cards in all: the ten cluster cards are NVIDIA, from the Pascal, Volta, Turing, Ampere,
Hopper and Ada generations. The OpenGL adapter could not be opened on any of the cluster nodes
(it is not run, with the reason printed), so OpenGL equality on Linux has not been tested.

## The crash or hang at exit, and the fix

On three of the ten cluster cards (the H100, the A100-PCIE-40GB, and the RTX 2080 Ti) the test
process crashed (SIGSEGV) or hung after every test had printed "ok". No result was wrong.

The cause: the process ended with a Vulkan device still open, and the
NVIDIA driver's own exit handlers then tore down state the device (or one of the driver's
shader-compiler threads) still used. The fix destroys every open device before those
handlers run, and on Linux no longer looks at OpenGL unless `LOGOS_GPU_BACKENDS` asks for it. It
changes no numbers. It was verified on those same three cards (0 crashes or hangs where the old code
failed in every OpenGL-tried run, 96 of 96, and in about 1 of 20 plain runs); the other cluster cards
did not fail before and were not rerun. Windows and macOS are not affected by the change.

## Speed: not measured

GPU speed has not been measured on the release build. Timing runs on exclusive nodes are still to do,
so no speed claim is made here or in the README. Earlier timings were taken on shared nodes,
varied by up to three times between runs at small sizes, and are not a basis for a claim.
