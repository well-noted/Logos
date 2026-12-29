<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/logo/logos-lockup-descriptor-on-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/media/logo/logos-lockup-descriptor-on-light.svg">
    <img src="docs/media/logo/logos-lockup-descriptor-on-light.svg" height="72" alt="Logos for agent-based modeling">
  </picture>
</p>

<h1 align="center">Open your NetLogo models. Explore, record, teach, and share.</h1>

<p align="center">
  <b>Logos opens NetLogo 7.0.4 models and runs them on NetLogo itself or on its own Rust engine, under one rule: same seed, same numbers, bit for bit.</b>
</p>

<table align="center">
  <tr>
    <td align="center"><b>Windows</b></td>
    <td align="center"><b>NetLogo 7.0.4 compatible</b></td>
    <td align="center"><b>Preview v0.1.3</b></td>
    <td align="center"><a href="#equality-measured"><b>24 of 24 conformance models match</b></a></td>
  </tr>
</table>

<p align="center">
  <a href="#get-started-in-5-minutes"><b>Get started</b></a> &nbsp;·&nbsp;
  <a href="#equality-measured"><b>Equality</b></a> &nbsp;·&nbsp;
  <a href="#your-experiments-faster"><b>Speed</b></a> &nbsp;·&nbsp;
  <a href="#the-command-line"><b>Command line</b></a>
</p>

<p align="center">
  <img src="docs/media/main-window.png" alt="The Logos main window" width="900">
  <br>
  <sub>The Logos main window.</sub>
</p>

> [!IMPORTANT]
> **Logos is a preview: v0.1.3, released 2026-12-28.** Windows is supported. Linux has a prebuilt download for Ubuntu 26.04 and newer, checked by the same equality sweep. macOS has an experimental disk image. Expect bugs and changes between versions, and back up your models before you open them in Logos. What isn't done yet is listed under [Known limits](#known-limits).

<p align="center">
  <a href="https://github.com/well-noted/Logos/releases/download/v0.1.3/Logos_0.1.3_x64-setup.exe"><img src="docs/media/icons/windows.svg" alt="" width="20" height="20">&nbsp;<b>Windows</b></a>
  &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="https://github.com/well-noted/Logos/releases/download/v0.1.3/logos-0.1.3-linux-x86_64.tar.gz"><img src="docs/media/icons/linux.svg" alt="" width="20" height="20">&nbsp;<b>Linux</b></a>
  &nbsp;&nbsp;&nbsp;&nbsp;
  <a href="https://github.com/well-noted/Logos/releases/download/v0.1.0/Logos_0.1.0_aarch64.dmg"><img src="docs/media/icons/apple.svg" alt="" width="20" height="20">&nbsp;<b>macOS</b></a>
  <br>
  <sub>Windows installer <code>Logos_0.1.3_x64-setup.exe</code>, SHA-256 <code>00ece6d7fec60afd93cae3b247565c59af922ffa8239848db64bac99b8ba0258</code>. Linux: Ubuntu 26.04 and newer. macOS: Apple silicon, experimental. More under <a href="#platforms">Platforms</a>.</sub>
  <br>
  <sub>Platform icons: Apple and Linux from <a href="https://simpleicons.org">Simple Icons</a> (CC0 1.0); Windows from <a href="https://fontawesome.com">Font Awesome</a> Free 6.7.2 (<a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>).</sub>
</p>

---

## Contents

<table>
  <tr>
    <td valign="top" width="50%">
      <h4>Start here</h4>
      <ul>
        <li><a href="#why-logos">Why Logos</a></li>
        <li><a href="#get-started-in-5-minutes">Get started in 5 minutes</a></li>
        <li><a href="#netlogo-and-logos-side-by-side">NetLogo and Logos side by side</a></li>
      </ul>
    </td>
    <td valign="top" width="50%">
      <h4>Evidence</h4>
      <ul>
        <li><a href="#equality-measured">Equality, measured</a></li>
        <li><a href="#random-seeds">Random seeds</a></li>
        <li><a href="#test-equality-on-your-own-model">Test equality on your own model</a></li>
        <li><a href="#your-experiments-faster">Your Experiments, Faster</a></li>
        <li><a href="#native-engine-coverage-and-fallback">Native-engine coverage and fallback</a></li>
      </ul>
    </td>
  </tr>
  <tr>
    <td valign="top" width="50%">
      <h4>What makes Logos different</h4>
      <ul>
        <li><a href="#the-run-recorder">The run recorder</a></li>
        <li><a href="#machine-code-and-parallel-runs">Machine code and parallel runs</a></li>
        <li><a href="#the-3d-view-hover-cards-and-run-comparison">3D view, hover cards, and run comparison</a></li>
        <li><a href="#landscapes-networks-and-place-models">Landscapes, networks, and place models</a></li>
        <li><a href="#data-dictionaries-and-citations">Data dictionaries and citations</a></li>
        <li><a href="#export-to-netlogo-and-to-one-web-page">Export to NetLogo and to one web page</a></li>
        <li><a href="#notebooks-and-the-files-pane">Notebooks and the Files pane</a></li>
        <li><a href="#teaching-classroom-experiments-and-guided-tours">Teaching</a></li>
        <li><a href="#language-model-calls-recorded-and-replayed">Language-model calls</a></li>
        <li><a href="#looks-and-widget-colors">Looks and widget colors</a></li>
        <li><a href="#gpu-diffusion">GPU diffusion</a></li>
        <li><a href="#also-in-the-box">Also in the box</a></li>
      </ul>
    </td>
    <td valign="top" width="50%">
      <h4>Reference</h4>
      <ul>
        <li><a href="#the-command-line">The command line</a></li>
        <li><a href="#examples-and-tours">Examples and tours</a></li>
        <li><a href="#platforms">Platforms</a></li>
        <li><a href="#known-limits">Known limits</a></li>
        <li><a href="#build-from-source">Build from source</a></li>
        <li><a href="#documents">Documents</a></li>
        <li><a href="#faq">FAQ</a></li>
        <li><a href="#reporting-problems">Reporting problems</a></li>
        <li><a href="#license">License</a></li>
      </ul>
    </td>
  </tr>
</table>

---

## Why Logos

**Keep your NetLogo model. Add 3D views, recording, notebooks, teaching tools, and export around it.**

<img src="docs/media/run.gif" align="right" width="360" alt="Wolf Sheep Predation running in Logos">

Logos opens a NetLogo 7.0.4 model and runs it one of two ways: on NetLogo itself, through a bridge, or on Logos's own engine, an independent reimplementation of NetLogo 7.0.4 in Rust that needs neither NetLogo nor Java.

- **One rule for results.** Same seed, same numbers as NetLogo 7.0.4, bit for bit. The [checks](#equality-measured) are published, exceptions included.
- **Machine code and threads.** Procedures that run often compile to machine code; BehaviorSpace runs can spread across threads.
- **3D from a 2D model.** Network floors, conversation points, hover cards, and a player that keeps and compares runs.
- **Record and share.** A run to GIF or MP4, a model to one web page that runs offline, citations in and out.
- **Classroom tools.** Sweeps, instructor presets, assignment packages, and guided tours, inside the app.
- **Still a NetLogo model.** Logos hints are comment lines NetLogo 7.0.4 ignores, so the file still opens and runs in NetLogo. Notebooks are standard `.ipynb` files.

---

## Get started in 5 minutes

**Install, open, run, record.**

#### 1. Install

Run `Logos_0.1.3_x64-setup.exe` from the [releases page](https://github.com/well-noted/Logos/releases). The installer is not signed, so Windows SmartScreen warns the first time: choose **More info**, then **Run anyway**.

#### 2. Open a model

Start Logos and choose **Browse the Models Library…** on the Welcome page, or open your own `.nlogox` with **File › Open model…** (<kbd>Ctrl</kbd>+<kbd>O</kbd>). The status bar shows the model's engine label: **Verified**, **Supported** or **NetLogo only** ([what the labels mean](#native-engine-coverage-and-fallback)).

> [!TIP]
> No NetLogo? Models the native engine runs don't need it. To add NetLogo 7.0.4, the **Get NetLogo 7.0.4** button (shown only while NetLogo isn't found) downloads NetLogo's own installer over https after a click, checks its pinned length and SHA-256, and leaves running it to a second click. Nothing downloads at startup, and NetLogo is not bundled.

#### 3. Run it

Press `setup`, then `go`, as in NetLogo.

#### 4. Record it

```
logos record "Wolf Sheep Predation.nlogox" wolf-sheep.gif --steps 200 --seed 42 --every ticks=1
```

Then try one of the eight guided tours on the Welcome page.

<p align="center">
  <img src="docs/media/welcome-dark.png" alt="The Welcome page, dark" width="400">
  <img src="docs/media/welcome.png" alt="The Welcome page" width="400">
  <br>
  <sub>The Welcome page, dark and light.</sub>
</p>

<details>
<summary><b>First steps: from an example to a model of your own</b></summary>

<br>

1. **Open an example.** **File › Models Library…**, or **Browse the Models Library…** on the Welcome page.
2. **Run it.** Press `setup`, then `go`.
3. **Make your own copy.** **File › Save Model As…** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>) into a folder of yours. A model opened from NetLogo's own library stays where NetLogo installed it, and Logos says to save a copy before you edit.
4. **Save and reopen.** **File › Save** (<kbd>Ctrl</kbd>+<kbd>S</kbd>); next time, **File › Open Recent**.
5. **Keep going.** The guided tours on the Welcome page walk through the app on the real interface. Students get the [Learn ABM](docs/learn-abm.md) units (Student role: on the Welcome page, or **Help › Learn ABM**).

This README describes the tool. It does not teach modeling; the tours and Learn ABM do that.

</details>

<details>
<summary><b>The Models Library</b></summary>

<br>

**File › Models Library…**, or **Browse the Models Library…** on the Welcome page, opens a dialog with the library as a tree, a search box, and the chosen model's picture and description. It has two top folders.

#### Logos models

The models that come with Logos, always there. Opening one opens your own copy of its folder under Documents, so the shipped model stays as it is.

- 🟫 **Archaeology**
- 🟧 **Environment and climate**
- 🟦 **Socioecological systems**
- 🟪 **Computer science**
- 🟩 **Teaching**
- 🟨 **Memetics**
- ⬛ **Economics**
- ⬜ **Ecology**
- 🟥 **Networks**

| Model | What it is | Folder |
| :--- | :--- | :--- |
| 🟦 Alaska mixed economies | Three Alaska communities as households joined by layers of food and help, and what is lost when parts of them go (after Baggio et al. 2016) | [examples/alaska-mixed-economies](examples/alaska-mixed-economies/) |
| 🟫 Corded Ware households, graves, and patrilines | Three ways a patriline can narrow, run against the same grave record | [examples/corded-ware](examples/corded-ware/) |
| 🟧 Dust Bowl on a real place: Morton County, Kansas | Farm families, drought, and wind erosion on twelve miles of real Kansas land, with the county's soils, elevation, weather, and census | [examples/dustbowl-real-place](examples/dustbowl-real-place/) |
| 🟧 Heatwave fires, 1941 and 2021 | Fire spread on real ground under two summers' weather | [examples/heatwave-fires](examples/heatwave-fires/) |
| 🟦 Irrigation Game | A replication of Janssen and Baggio (2017) | [examples/irrigation-game](examples/irrigation-game/) |
| 🟪 The CAP theorem | What a network cut costs | [examples/cap-theorem](examples/cap-theorem/) |
| 🟪 Paxos | How a majority agrees | [examples/paxos](examples/paxos/) |
| 🟪 Raft | How a leader is elected | [examples/raft](examples/raft/) |
| 🟩 Learn ABM | A course's first unit | [examples/learn-abm](examples/learn-abm/) |
| 🟩 Wolf Sheep Predation (classroom) | A worked classroom assignment | [examples/classroom](examples/classroom/) |

Each model's folder has the model, a license, an Info tab with its sources, and, beside every data file, a dictionary that says where the file came from and under what terms. The **Logos models** folder is the one the table lists.

`corpus/` is not part of the library. It holds the test models Logos is checked against NetLogo 7.0.4 on: `corpus/own/aa4-combined` is a modified version of the NetLogo Models Library's Artificial Anasazi (CC BY-NC-SA 3.0), and the other folders hold NetLogo's own sample models, and models published with journal articles, unchanged, each under its own license.

Licenses differ by model, and each folder's `LICENSE.md` says which; [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) lists them. Some models use data about land and people. Their Info tabs say where the data came from and how to credit it, and each data file's dictionary records its source.

#### NetLogo Models Library

Read from your NetLogo 7.0.4 install, with nothing copied. Without NetLogo, a note in its place says how to install it or point Logos at an install.

</details>

---

## NetLogo and Logos side by side

**What NetLogo 7.0.4 does, and what Logos adds.**

In the table, "same" means Logos does what NetLogo does, and a dash means the row describes only Logos.

| What you do | In NetLogo 7.0.4 | In Logos |
| :--- | :--- | :--- |
| Open your `.nlogox` models | Native format | Opens them, with Interface, Info, and Code tabs |
| Same results at the same seed | The reference | The project's rule: bit for bit. Measured: 24 of 24 conformance models ([evidence](#equality-measured)) |
| Run without Java | — | Native engine in Rust |
| 3D view of a 2D model | — | Network floors, conversation points, player bar, compare two runs |
| Run recorder | — | The app's Record button, or `logos record`, to GIF or MP4 |
| Web page export | — | One offline HTML page for supported models |
| Notebooks beside the model | — | Jupyter notebooks (`.ipynb`) in a Notebooks tab, with math in Markdown cells |
| Open in NetLogo again | same | Hints are comment lines NetLogo ignores; `logos export` writes a `.nlogox` |

---

## Equality, measured

**Same seed, same numbers, and the same error messages as NetLogo 7.0.4, bit for bit. Pictures are compared pixel by pixel and match, apart from a known drawing quirk of only a few pixels in 15 models.**

Each check is all or nothing: a model counts as identical only when every compared value matches. The sweep compares the whole world (turtles, patches, links, globals, ticks, plots, output, drawing, and the random number generator's state) after setup and after every step.

<p align="center">
  <img src="docs/media/equality-same-seed.gif" alt="Side by side: the Fire model at seed 42 in NetLogo 7.0.4 and in Logos, with the same burned-tree pattern and 5,682 trees burned in both." width="900">
  <br>
  <sub>Fire from the NetLogo Models Library, seed 42: the same run in Logos and NetLogo 7.0.4 ends at tick 210 with the same 5,682 burned trees and identical patches. At tick 80 the views differ in 1,756 of 252,004 pixels (0.7%) -- Logos draws the embers at the burning front darker, the known drawing quirk.</sub>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/equality-575-models.gif">
    <source media="(prefers-color-scheme: light)" srcset="docs/media/equality-575-models-light.gif">
    <img src="docs/media/equality-575-models-light.gif" alt="Of the 575 NetLogo Models Library models, 514 gave the same numbers as NetLogo, 0 gave different ones, and 61 could not be compared." width="900">
  </picture>
  <br>
  <sub>The 514 are 499 identical models and 15 with the same numbers and a small drawing difference; the 61 are 58 not compared and 3 not repeatable on NetLogo itself.</sub>
</p>

| Check | Compared with | Models | Identical | Not repeatable | Different |
| :--- | :--- | ---: | ---: | ---: | ---: |
| Conformance suite | Recorded NetLogo 7.0.4 snapshots | 24 | **24** | — | **0** |
| Library: whole world and drawing, up to 100 steps | NetLogo 7.0.4 itself | 575 | **499** (514 with identical numbers; 15 with a known drawing quirk of only a few pixels) | 3 | **0**; 58 cannot be compared |
| Library: closures | Logos tree-walking engine | 575 | **573** | 2 | **0** |
| Library: machine code | Logos tree-walking engine | 575 | **573** | 2 | **0** |
| Library: machine code compiled at once | Logos tree-walking engine | 575 | **573** | 2 | **0** |
| Library: shipped configuration | Logos tree-walking engine | 575 | **573** | 2 | **0** |
| Library, recorder on (models that take a step) | Same run, recorder off | 522 | **522** | — | **0** |


<sub>Library rows measured 2026-12-27 on the 0.1.3 source (commit cc29e30d), on a research computing cluster running Linux, with NetLogo 7.0.4 jars identical to the build machine's. NetLogo row: setup and up to 100 steps at `random-seed 42` ([docs/equality-sweep.md](docs/equality-sweep.md)). Logos rows: `tools/worlds/compare.py --every 1 --steps 30`, the whole world after setup and after every step. The recorder row was measured on 2026-12-01: with the recorder on, 14,374 frames were captured across the 522 models. Conformance: [docs/conformance-report.md](docs/conformance-report.md), 2026-10-26.</sub>

<details>
<summary><b>Known exceptions</b></summary>

<br>

The conformance row compares the native engine with snapshots recorded from NetLogo 7.0.4 itself (24 models). The first library row runs NetLogo 7.0.4 and Logos side by side at the same seed, drawing compared pixel by pixel. The other library rows check that every fast path in Logos (closures, machine code, the shipped configuration, recording) gives exactly the world of Logos's own tree-walking engine.

- **Cannot be compared (58 models):** HubNet models that wait for clients (39), models that run on the clock (14), models NetLogo fails to run (4), and the Arduino example, which the native engine could not run. They count neither as identical nor as different.
- **Not repeatable (3 models):** Matrix Example and the `sr` extension's Spearman and Wilcoxon examples don't end the same way twice on NetLogo itself.
- **The drawing quirk (15 models):** identical numbers, drawings a few pixels apart. At most 0.56% of a drawing's pixels differ (Ticket Sales), and 0.1% or less in 12 of the 15. The other 499 compared models match every pixel at every step. Per model: [docs/equality-sweep.md](docs/equality-sweep.md).
- **Checked by the maintainer before each release:** `tools/worlds/compare.py` compares tree, closures, and machine code on every 10th library model, and the whole library is compared as well. These runs are not on public CI, so their logs are not public.
- **Web page engine:** the WebAssembly engine is checked for the same numbers on a sample, by the maintainer before each release.
- **Recording:** `compare.py --recorded` checks that recording changes no world.
- **Speed work:** eight bit-identity tests guard it. A test that lists any known difference from NetLogo runs on every test run.
- **Error texts and orders** match NetLogo for agents asked to run code that isn't theirs, `of` with the wrong agent kind, `die` run by a patch, and `in-radius` order on wrapping worlds.
- **Drawing:** pen lines, stamps, blends, `gis:draw`, and turtle-shape strokes are drawn as NetLogo 7.0.4 draws them with Java2D, tested against NetLogo-recorded data.

</details>

---

## Random seeds

**Each run can be replicated.**

<p align="center">
  <img src="docs/media/same-seed-same-run.gif" alt="Illustration: two runs with seed 42 end the same, and a run with seed 43 ends differently." width="900">
</p>

Logos sets a new seed each time a `setup` button is pressed, so any run can be replicated: the seed is shown on **Keep this run** and in the run library as the start number. To fix one yourself:

- put `random-seed 42` (any number) in `setup`; it runs after Logos's own seed, so it wins;
- or type a whole number from -2147483648 to 2147483647 in the **Seed** box on the run strip, before pressing `setup`. Logos then uses that seed instead of a new one, and the run is the one `random-seed 42 setup` gives. Leave the box empty for a new seed each time;
- or type `random-seed 42 setup` in the Command Center;
- or, on the command line, add `--seed 42`, as in `logos record MODEL OUT.gif --seed 42`.

Classroom sweeps already give each run its own seed (1, 2, 3, …), and experiment designs and calibrations have a **Random seed** field.

---

## Test equality on your own model

**Compare engines runs your model on both engines and tells you whether they agree.**

- It runs both engines at the same seeds: 5 by default in the app, 20 with `logos compare-engines`, and at least 5.
- It compares each reporter's distribution across the seeds with a two-sample [Kolmogorov-Smirnov test](https://en.wikipedia.org/wiki/Kolmogorov%E2%80%93Smirnov_test) at 1% significance.

<p align="center">
  <img src="docs/media/compare-engines.png" alt="The Compare engines screen on the Dust Bowl model: five seeds on each engine, the message that the engines agree, and a table with every reporter's result" width="900">
  <br>
  <sub>Compare engines on the Dust Bowl model, 5 seeds: every reporter had the same value in every run on both engines. When the runs are identical bit for bit, the Kolmogorov-Smirnov columns show a dash because no test was needed.</sub>
</p>

---

## Your Experiments, Faster

**458 library models timed on both engines: Logos finished sooner on 452 and within 5% of the time on the other 6.** Machine code was on for these runs ([machine code](#machine-code-and-parallel-runs)).

<p align="center">
  <img src="docs/media/speed-netlogo-vs-logos.gif" alt="Faster than NetLogo on 452 of 458 models: at the median, Logos takes about 36 percent of NetLogo 7.0.4's time, and the other 6 finished within 5 percent of it." width="900">
</p>

The ratio is Logos run time divided by NetLogo 7.0.4 run time, for the same steps of the same model on the same node. **Below 1.00 means Logos finished sooner.** The median ratio is 0.36.

The 20 are evenly spaced through the ranking by ratio, fastest and slowest included, among the 321 models whose numbers matched NetLogo's in the [equality sweep](#equality-measured), that ran at least 0.1 seconds on NetLogo, and whose two run times differ by at least 0.1 seconds. Models whose times differ by less are left out: a difference that small isn't something anyone would feel, so it doesn't say how fast Logos is. The two GoGo monitor models are also left out: they wait for a device that isn't there.

<details>
<summary><b>20 representative models, and how they were measured</b></summary>

<br>

**The target is a ratio of 1.25 or less for every model.** In this run all 458 were under it, and none took longer than on NetLogo. The six within 5% mostly wait, as their models ask them to, so both engines take the same time.


🟩 ratio 1.25 or less, our goal · 🟥 over 1.25

| Model | NetLogo (s) | Logos (s) | Ratio | Logos - NetLogo (s) | Run |
| :--- | ---: | ---: | ---: | ---: | :--- |
| Random Seed Example | 51.39 | 0.37 | 🟩 0.01 | -51.02 | long |
| Sandpile Simple | 0.13 | 0.01 | 🟩 0.10 | -0.11 | short |
| Voronoi - Emergent | 13.00 | 1.97 | 🟩 0.15 | -11.02 | long |
| Signaling Game | 0.30 | 0.07 | 🟩 0.22 | -0.23 | short |
| Simple Kinetics 2 | 1.28 | 0.34 | 🟩 0.26 | -0.94 | medium |
| Wolf Sheep Predation - Micro-Sims Cognitive Model | 1.30 | 0.37 | 🟩 0.29 | -0.92 | medium |
| Altruism | 6.45 | 1.98 | 🟩 0.31 | -4.47 | long |
| DLA | 0.65 | 0.21 | 🟩 0.33 | -0.44 | medium |
| Honeycomb | 2.06 | 0.72 | 🟩 0.35 | -1.34 | long |
| Ants Simple | 5.29 | 1.95 | 🟩 0.37 | -3.34 | long |
| Connected Chemistry 4 Number and Pressure | 0.74 | 0.28 | 🟩 0.38 | -0.46 | medium |
| 3D Solids | 3.96 | 1.58 | 🟩 0.40 | -2.39 | long |
| Sugarscape 3 Wealth Distribution | 4.88 | 2.01 | 🟩 0.41 | -2.87 | long |
| Minority Game | 4.71 | 2.02 | 🟩 0.43 | -2.68 | long |
| HSB and RGB Example | 1.06 | 0.47 | 🟩 0.45 | -0.59 | medium |
| Dislocation Motion and Deformation | 4.19 | 2.01 | 🟩 0.48 | -2.18 | long |
| Baldwin Effect | 3.90 | 2.00 | 🟩 0.51 | -1.90 | long |
| Flocking (Perspective Demo) | 3.66 | 2.00 | 🟩 0.55 | -1.66 | long |
| Ethnocentrism | 3.33 | 1.98 | 🟩 0.59 | -1.35 | long |
| Artificial Neural Net - Multilayer | 2.77 | 1.99 | 🟩 0.72 | -0.79 | long |

<sub>Measured 2026-12-27 on Linux, on exclusive research-cluster nodes (AMD EPYC 7713), one model at a time on each engine. Logos was a profile-guided (PGO) build of the 0.1.3 engine's speed benchmark at commit cc29e30d, with default engine settings: closures and machine code (JIT) on. Each model's go button was pressed as many times as Logos managed in 2 seconds (at most 10,000), the same number on both engines; each time is the median of 3 passes, each the median of 3 timed runs after an untimed one. Run length by NetLogo time: short under 0.5 s, medium under 2 s, long from 2 s; a ratio from a short run is less certain. A Logos time near 2 s means the run filled the time allowed. The library's other 117 models are not compared: 22 HubNet activities that wait for clients, 40 with no go button, 14 that stopped on an error, and 41 that NetLogo did not time.</sub>

</details>

---

## Native-engine coverage and fallback

**Logos labels each model by whether its native engine can run it. Anything that engine can't run falls back to NetLogo 7.0.4.**

- **Verified:** a conformance model, unchanged since its run was recorded from NetLogo 7.0.4.
- **Supported:** the native engine has every primitive and extension the model uses.
- **NetLogo only:** the model needs something the native engine lacks, so it runs on NetLogo 7.0.4.
- The label shows in the status bar, on the Project page, and from `logos check`.
- If a run reaches something the native engine lacks, Logos says so and offers to reopen the model on NetLogo 7.0.4.
- Test your own model with Compare engines in the app or `logos compare-engines` before you publish.

| Models Library, native engine | 2026-10-30 (PC) | 2026-12-01 (cluster) |
| :--- | ---: | ---: |
| Models in NetLogo 7.0.4's Models Library | 575 | 575 |
| Run | 515 | 516 |
| Run setup only (no go button) | 44 | 40 |
| Error | 10 | 14 (11 are the cluster's missing R and numpy) |
| Time limit | 5 | 5 |
| Unsupported | 1 | 0 |

<sub>Coverage means a model ran without an error within 60 seconds (setup plus up to 100 steps at seed 42). It does not say the numbers equal NetLogo's; [Equality](#equality-measured) covers that. Labels: Verified 23, Supported 552, NetLogo only 0. Per model: [docs/native-coverage.md](docs/native-coverage.md).</sub>

---

## The run recorder

**One command turns a run into a GIF or an MP4.**

<p align="center">
  <img src="docs/media/record-run.gif" alt="Recording Wolf Sheep Predation from the command line to a GIF. A name ending in .mp4 gives a video, the app has a Record button, and recording never changes the run." width="900">
</p>

- `logos record MODEL OUT.gif` writes a GIF; a path ending in `.mp4` writes an MP4 at 25 frames a second.
- It records on the native engine by default, or on NetLogo 7.0.4 with `--engine netlogo`.
- Stop after `--steps N` or `--until REPORTER`; fix `--seed S`; set sliders with `--set VAR=VALUE`.
- A frame is taken at every `display`; a model whose `go` calls none gets one at every tick. `--every display|ticks=N` chooses instead.
- Cap size with `--max-frames N` (600 by default) and `--max-bytes N` (64 MiB by default), for GIF and MP4.
- Measured on 2026-12-01: all 522 models that take a step kept identical worlds with the recorder on.

<details>
<summary><b>All <code>logos record</code> options</b></summary>

<br>

```
logos record MODEL OUT.gif|OUT.mp4 [--steps N] [--until REPORTER] [--seed S]
  [--set VAR=VALUE]... [--setup CMD] [--go CMD] [--every display|ticks=N]
  [--scale S] [--fps F] [--max-frames N] [--max-bytes N] [--report REPORTER]...
  [--engine native|netlogo]
```

- On Windows, MP4 is compressed by Windows' own H.264 encoder (Media Foundation). On Linux and macOS it is written uncompressed, so it is much larger and reaches the size limit sooner.
- Recording only reads the world: it draws no random number, so a run gives the same numbers with and without it.
- On NetLogo, each frame is NetLogo's own drawing, and view overlays are left out.
- Full guide: [docs/record-run.md](docs/record-run.md).

</details>

> [!NOTE]
> In the app, the run strip has a Record button and the Run menu has **Record the run…** (<kbd>F7</kbd>). Both record the open model's view with the same recorder, on either engine ([docs/record-run.md](docs/record-run.md)).

---

## Machine code and parallel runs

**Your NetLogo code, compiled to machine code while it runs.**

<p align="center">
  <img src="docs/media/machine-code.gif" alt="Illustration: a procedure that has run 32 times is compiled to machine code on a thread of its own while the model keeps running, with the same results." width="900">
</p>

- Procedures that run often are compiled to machine code on a thread of their own, once a body has run 32 times.
- Machine code changes speed, not results: with it on, 573 of 575 library models gave exactly the tree-walking engine's world, and the other 2 don't end the same way twice ([Equality](#equality-measured)).
- **Parallel runs:** native BehaviorSpace runs can spread across threads. In `exact` mode, all 24 conformance models gave the same world on 1 and on 8 threads; `fast` mode is checked by a statistical test against the recorded runs instead of bit for bit.

<p align="center">
  <img src="docs/media/parallel-runs.gif" alt="Illustration: more processor cores, more runs at once." width="900">
</p>

| Setting | Where | Values |
| :--- | :--- | :--- |
| Machine code | Settings &gt; Running models, or `[engine]` | `jit = false` to turn off |
| Machine code | Command line / environment | `--no-jit`, `LOGOS_JIT=0` |
| Parallel runs | Settings &gt; Running models, or `[engine]` | `parallel = off`, `exact`, `fast` |

Machine code is on by default on x86-64 Windows and Linux, and off everywhere else, macOS included ([why on macOS](#platforms)). Turning it off costs speed, not correctness: in the library sweep, every engine mode gave the same world.


---

## The 3D view, hover cards, and run comparison

<p align="center">
  <img src="docs/media/netlogo-file-3d.gif" alt="Illustration: one comment line in a NetLogo file. NetLogo skips it and runs the model; Logos runs the same model and adds the 3D view." width="900">
</p>

**Explore a 2D NetLogo model in 3D, configured by comment lines NetLogo ignores.**

| Hint line | What it gives you |
| :--- | :--- |
| `; @view3d-network`, `; @view3d-floor` | **Network floors:** one translucent floor per layer, nodes in the same place on each, links as arcs, up to 96 floors |
| `; @view3d-points`, `; @view3d-marker`, `; @view3d-measure` | **Meaning space:** a bubble for each turn, meaning over time, speaker colors |
| `; @view-hover` | **Hover and tap cards** on turtles and links in the 2D view and the Landscape tab; rows may not call the model's own procedures |
| `; @widget-wrap "<monitor name>"` | **Wrapping monitors** for long values |
| `; @view3d off` | No 3D for this model, with "Show the patches anyway" |

<table>
  <tr>
    <td width="33%"><img src="docs/media/dustbowl-3d.gif" alt="A landscape in 3D"></td>
    <td width="33%"><img src="docs/media/conversation-3d.gif" alt="Meaning space in 3D"></td>
    <td width="33%"><img src="docs/media/multiplex-3d.gif" alt="Network floors in 3D"></td>
  </tr>
  <tr>
    <td align="center"><sub>A landscape</sub></td>
    <td align="center"><sub>Meaning space</sub></td>
    <td align="center"><sub>Network floors</sub></td>
  </tr>
</table>

- **The player bar:** Compare two runs side by side, Keep this run, and Kept runs ([docs/3d-player.md](docs/3d-player.md)).
- **Info tab extras:** an image titled `video:<path>` plays a video, and a contents block becomes a margin table of contents.

<details>
<summary><b>View guides</b></summary>

<br>

- [Network floors](docs/view3d-network.md)
- [Meaning space](docs/view3d-points.md)
- [Hover cards](docs/view-hover.md)
- [Wrapping monitors](docs/widget-wrap.md)
- [The 3D player](docs/3d-player.md)
- [Names on the map](docs/feature-labels.md) and [view overlays](docs/view-overlays.md)
- [Mouse input, and replaying a run with its clicks](docs/mouse-input.md)

</details>

<details>
<summary><b>File formats</b></summary>

<br>

- [The .nlogox widgets](docs/nlogox-widgets.md): every widget element and attribute, with a worked example
- [The Flowchart file (.flow.json)](docs/flow-file.md): every field, with an example
- [Writing a flowchart as text](docs/flowchart-text.md): add many blocks and lines at once

</details>

---

## Landscapes, networks, and place models

**Shape terrain and water, work with multilayer networks, and build place models that also run in NetLogo 7.0.4.**

- **`landscape` primitives** on the native engine, specified as data in [landscape/primitives.toml](landscape/primitives.toml): 55 primitive tables, 29 of them Rust functions in the landscape crate and 26 the native engine's own code for the settings and the world a model's folder holds. A test fails if the file and the crate's table disagree.
- **`multiplex` primitives** on the native engine, specified in [multiplex/primitives.toml](multiplex/primitives.toml) (39 primitive tables). [Working with multilayer networks](docs/multilayer-networks.md) builds a small layered network, reads it, breaks it, and says where the extension stops.
- **`logos landscape export`** writes a landscape model's world as ASCII grids, GeoJSON (with `.prj`), and `world.json`, for QGIS and other tools.
- **Place models:** a new place model starts with a group of agents. A data page adds elevation and rain, with a rain monitor and plot; as the model runs, rain follows the series' years.
- **Plain NetLogo underneath:** place models read elevation and rain with plain NetLogo, so they run in NetLogo 7.0.4 and on the native engine.
- **Find places by name** from a bundled Natural Earth list that works offline, with city dots, names, and wheel zoom anchored under the pointer.

<p align="center">
  <img src="docs/media/find-place.gif" alt="Typing Lisbon into the place search; the map jumps from North America to Lisbon and draws a box around it, over a street map with the coast and the Tagus" width="480">
  <br>
  <sub>Finding a place by name. The place list is bundled with the app, so nothing typed leaves the computer; the street map behind it is the one the app installs on first use.</sub>
</p>

```
logos landscape export MODEL OUT_DIR --steps 100 --vars a,b,c --seed 42
```

---

## Data dictionaries and citations

**Document where your model's data came from, and make the model easy to cite.**

- Each data file a model ships has a `.dictionary.toml` beside it recording source, columns, units, and SHA-256.
- Naming and acknowledgement rules for models that use sensitive data are kept in the project's own records.
- Import references from BibTeX, RIS, and CSL-JSON into the Info tab's References block.
- Cite comments in the code become reference buttons, with warnings for missing and uncited keys.
- Export the model's own citation from the Info tab's "How to cite" line ([guide](docs/citations.md)).

| Format | Import | Export |
| :--- | :---: | :---: |
| BibTeX | yes | yes |
| RIS | yes | yes |
| CSL-JSON | yes | — |
| CITATION.cff | — | yes |

---

## Export to NetLogo and to one web page

**Hand someone a `.nlogox`, or a single HTML file that runs your model in their browser.**

<p align="center">
  <img src="docs/media/web-page-export.gif" alt="Wolf Sheep Predation running as one exported web page: it runs in a browser, works offline and needs nothing installed." width="900">
  <br>
  <sub>Wolf Sheep Predation from the NetLogo Models Library, exported as one web page.</sub>
</p>

- `logos export MODEL OUT.nlogox` writes a `.nlogox` for NetLogo 7.0.4.
- <kbd>File</kbd> &gt; <kbd>Export as web page…</kbd> writes one page that runs offline: interface, Info, code, plots, output, and walkthroughs.
- The page carries the model's data files.
- <kbd>File</kbd> &gt; <kbd>Export series as web page…</kbd> puts several models in one page.
- Runs in Safari 16.4, Chrome 80, Firefox 113 or later.

[Try an exported model in your browser](https://well-noted.github.io/Logos/preview/): Wolf Sheep Predation as one exported page, running live.

```
logos export-page "Wolf Sheep Predation.nlogox" --out wolf-sheep.html --title "Wolf Sheep Predation"
```

`logos export` reports what it translated, carried or disabled before it writes anything. Here is its output for the irrigation game, from `logos 0.1.0` with `--no-compile` (without that flag it also compiles the export in NetLogo 7.0.4 when NetLogo and the bridge are found):

```
logos export irrigation-game.nlogox out/irrigation-game.nlogox --no-compile
The model is exported with the files it needs next to it; NetLogo runs all of it, and its Logos features come back when it is opened in Logos.
  carried: Written beside the model, as NetLogo runs them: behavior.nls, logos-llm.nls, logos_llm.py, logos-llm.toml.
  carried: The model's data and notices (43 files, 0.1 MB: data/, ATTRIBUTION.md, PROVENANCE.md) are copied beside the export when it is saved to another folder.
  NetLogo: not compiled
wrote out/irrigation-game.nlogox
wrote out/behavior.nls
wrote out/logos-llm.nls
wrote out/logos_llm.py
wrote out/logos-llm.toml
```

Add `--dry-run` to see the report and write nothing. `logos import` restores the Logos features from an exported file.

<details>
<summary><b>Limitations</b></summary>

<br>

HubNet, BehaviorSpace, file primitives, `user-*` primitives, very deep recursion, and the extensions `gis`, `fetch`, `arduino`, `gogo`, `py`, `sr`, `vid`, `sound`, `llm`, and `ls`. When a model's data files are not carried, the export warns and the page shows a banner. Guide: [docs/web-page-export.md](docs/web-page-export.md).

</details>

---

## Notebooks and the Files pane

**Analysis next to the model, in the same window.**



- A model's notebooks are standard **Jupyter notebooks** (`.ipynb` files) kept with the model, so any Jupyter tool can open them too.
- A **Notebooks** tab sits beside Interface, Info, Code, Flowchart, and 3D whenever the model's folder (or a folder two levels down, `analysis/` being the usual place) holds at least one `.ipynb` file. It lists each notebook with its name, first line, folder, size, and last change.
- Open a notebook in its own tab to edit it and run it with a Python kernel. The kernel is the Python on your computer, with `jupyter_client` and `ipykernel` installed.
- <kbd>File</kbd> &gt; <kbd>New notebook</kbd> makes an empty Python notebook beside the open model, in `analysis/` when the model has that folder.
- Write inline and display math in Markdown cells; it is typeset as in the Info tab.
- The **Files** pane shows the model's folder as a read-only tree, with text, image, and video views, even for a folder that isn't a project.

<p align="center">
  <img src="docs/media/notebook.png" alt="A notebook in Logos, dark scheme: a first-level heading, two smaller ones, a code cell, a plot of 40 running means closing in on 42, and printed results" width="760">
  <br>
  <sub>A notebook in Logos, run in place. The data are made up (every number comes from a seeded random generator, and the notebook says so); the source is <a href="docs/media/sources/converging-on-42.ipynb">converging-on-42.ipynb</a>. Guide: <a href="docs/notebooks-tab.md">docs/notebooks-tab.md</a>.</sub>
</p>

---

## Teaching: classroom experiments and guided tours

![Experimental](https://img.shields.io/badge/status-experimental-orange)

**Students spend their time on the model, not on copying numbers.**

- **One-factor sweeps:** vary one slider with repetitions; get a summary table (mean, standard deviation, minimum, maximum) and a chart of each run with the mean.
- **Instructor presets:** mark the settings students shouldn't change. A student can unlock a setting after a warning, and the results say so at the top.
- **Assignment packages:** an instructor makes a `.lga`, a student returns a `.lgs`.
- **A worked example** on Wolf Sheep Predation is in [examples/classroom](examples/classroom/).
- **Guided tours** walk through the real app step by step ([full list](#examples-and-tours)).

<table>
  <tr>
    <td width="33%"><img src="docs/media/classroom-sweep.png" alt="A classroom sweep"></td>
    <td width="33%"><img src="docs/media/classroom-preset.png" alt="A classroom preset"></td>
    <td width="33%"><img src="docs/media/classroom-assignment.png" alt="A classroom assignment"></td>
  </tr>
  <tr>
    <td align="center"><sub>A one-factor sweep</sub></td>
    <td align="center"><sub>A preset</sub></td>
    <td align="center"><sub>An assignment</sub></td>
  </tr>
</table>

<details>
<summary><b>How locked settings work</b></summary>

<br>

In an experiment made from a preset, a locked setting is grayed out with the reason. Clicking it asks first ("Locked by the assignment"); **Enable anyway** unlocks it and records when. From then on, the report, a notebook exported from the results, and the results folder's `assignment.json` each list every unlocked setting and every value that differs from the assignment, beside the assignment's value. A setting changed outside the app without being unlocked stops **Run**, which names it, so a change can't go unrecorded. Locks that block outright are not available. Guide: [docs/classroom.md](docs/classroom.md).

</details>

---

## Language-model calls, recorded and replayed

**For generative agent-based modeling (GABM): record each language-model reply once, then replay the run with no network and no key.**

<p align="center">
  <img src="docs/media/llm-record-replay.gif" alt="Agents ask a language model, Logos records the replies, and the run is replayed with the same replies, no network, and no key." width="900">
</p>

In GABM, agents decide by asking a language model, so a run is slow, costs money, and won't repeat by itself. Logos records the calls, replays them, and packs them for sharing and reproducibility, so a study built on language-model agents can be checked and repeated by other researchers.

- `logos run EXPERIMENT --record-llm` records the calls an experiment makes.
- `--llm-cache` answers repeated requests; `--budget-tokens N` caps token use.
- `logos run --replay DIR` reruns from the recording.
- `logos replies export` and `logos replies import` move a study as one `logos-replies` file (a zip with a manifest, JSON lines and RO-Crate).
- Agents can ask for a reply or for embeddings (which texts are nearest in meaning), through NetLogo's `llm:` extension on the native engine or a Python bridge that also runs in NetLogo 7.0.4 ([embeddings](docs/llm-embeddings.md)).

| Step | Command |
| :--- | :--- |
| Record | `logos run EXPERIMENT --record-llm --budget-tokens N` |
| Replay | `logos run --replay DIR` |
| Share | `logos replies export` |
| Bring in | `logos replies import` |

> [!NOTE]
> Tested end to end against a real hosted provider: games recorded with `logos run --record-llm` and packed with `logos replies export` were replayed with `logos replies import --unpack --replay`, with the network pointed at a dead port and no key, and gave the recorded results. Format: [docs/replies-format.md](docs/replies-format.md).

<details>
<summary><b>Limitations</b></summary>

<br>

- **Native engine only.** NetLogo's own `llm:` extension was not part of the end-to-end test.
- **Repeatability:** if a later build changes the order in which agents are visited, the recording no longer matches. Replay then stops with an error ("Logos replay stopped: …") instead of giving inconsistent results.

</details>

---

## Looks and widget colors

**Classic or Modern, light or dark, or colors of your own.**

- **Two looks**, Classic and Modern, each with any theme.

<p align="center">
  <img src="docs/media/style-picker.png" alt="The style picker" width="560">
  <br>
  <sub>The style picker, in Settings &gt; Appearance.</sub>
</p>

- **Five built-in themes:** Light, Dark, Classic blue, High contrast light, and High contrast dark. Or follow Windows' light or dark mode.

<table>
  <tr>
    <td width="50%"><img src="docs/media/look-classic-dark.png" alt="Classic look, dark"></td>
    <td width="50%"><img src="docs/media/look-classic-light.png" alt="Classic look, light"></td>
  </tr>
  <tr>
    <td align="center"><sub>Classic, dark</sub></td>
    <td align="center"><sub>Classic, light</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/look-modern-dark.png" alt="Modern look, dark"></td>
    <td width="50%"><img src="docs/media/look-modern-light.png" alt="Modern look, light"></td>
  </tr>
  <tr>
    <td align="center"><sub>Modern, dark</sub></td>
    <td align="center"><sub>Modern, light</sub></td>
  </tr>
</table>

- **Your own themes:** start from a built-in theme and change any color. The editor says whether every text and control color meets the WCAG 2.2 AA contrast guideline; you can save either way. A theme exports as a file someone else can import.

- **Widget colors:** sliders, switches, choosers, and input boxes can each be given a color of their own, so every wolf setting can be violet and every sheep setting orange. Logos stores each color as a comment line that NetLogo ignores ([docs/widget-colors.md](docs/widget-colors.md)).

<p align="center">
  <img src="docs/media/widget-colors.png" alt="The Dust Bowl model's Interface in a dark scheme, with its sliders, switches, choosers, and input boxes in blue, brown, orange, teal, and lime groups" width="560">
  <br>
  <sub>Widget colors in the Dust Bowl model: each group of settings has its own color.</sub>
</p>

- **Interface background:** a model can keep its own background color, chosen on its Interface tab.

---

## GPU diffusion

![Experimental](https://img.shields.io/badge/status-experimental-orange)

**Off by default.**

- `diffuse` and `diffuse4` can run on your graphics card when the setting **Diffuse on the graphics card** is on.
- It is meant for worlds above about 10,000 patches. The Microsoft software renderer is refused.
- Checked against the CPU on 12 graphics cards: on every one, the graphics card gave the CPU's exact numbers.
- GPU speed has not been measured on this build.

<p align="center">
<img src="docs/media/gpu-diffusion.gif" width="800" alt="The processor spreads values one patch at a time, the graphics card every patch at once, and both reach the same result">
<br>
<sub>Illustration, not a speed test. It names the ten cluster cards; two more on a PC were also checked, 12 in all.</sub>
</p>

<details>
<summary><b>Tested</b></summary>

<br>

| Card | Where |
|---|---|
| A100-SXM4-80GB | Research cluster |
| A30 | Research cluster |
| H100 80GB | Research cluster |
| L40S | Research cluster |
| GTX 1080 Ti | Research cluster |
| RTX 2080 Ti | Research cluster |
| V100 16GB | Research cluster |
| A100-PCIE-40GB | Research cluster |
| A40 | Research cluster |
| RTX A6000 | Research cluster |
| Intel Iris Xe | PC |
| RTX 3050 Ti | PC |

The ten cluster cards are NVIDIA; the cluster cards were also checked on five models' conformance snapshots ([details](docs/gpu-diffusion.md)).

> [!NOTE]
> **OpenGL on Linux was not tested.** The OpenGL adapter could not be opened on the cluster nodes, so the Linux results are from Vulkan.

</details>

---

## Also in the box

**Run experiments, turn code into a flowchart and back, review assistant edits, drive Logos from your own scripts, or follow a run from your phone.**

- **Experiments:** BehaviorSpace experiments with their results.
- **Flowchart:** generate a flowchart from a model's code, or turn a flowchart into code with **Build code**: breeds, variables, procedures, decisions, `setup`, and `go`, with anything the chart doesn't say marked "TODO (fill in)". It is one edit, so Undo takes it back. The chart is redrawn from the code each time it opens, so the two stay tied.
- **Local API, Python client, and MCP server:** drive Logos from your own scripts, notebooks, and AI tools, through a local API, a Python client, and a Model Context Protocol (MCP) server.

<table>
  <tr>
    <td width="50%"><img src="docs/media/flowchart.gif" alt="The Flowchart"></td>
    <td width="50%"><img src="docs/media/experiment-results.png" alt="Experiment results"></td>
  </tr>
  <tr>
    <td align="center"><sub>The Flowchart</sub></td>
    <td align="center"><sub>Experiment results</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td width="25%" align="center"><img src="docs/media/assistant-edit.png" alt="An assistant edit" width="170"></td>
    <td valign="middle">
      <b>Assistant.</b> It proposes edits to the model, and you approve or reject each one.
      <br><br>
      <b>Mobile companion.</b> Follow a run from a phone.
    </td>
    <td width="25%" align="center"><img src="docs/media/companion.png" alt="The mobile companion" width="170"></td>
  </tr>
  <tr>
    <td align="center"><sub>An assistant edit</sub></td>
    <td></td>
    <td align="center"><sub>The mobile companion</sub></td>
  </tr>
</table>

<details>
<summary><b>Language models, publishing, and ODD</b></summary>

<br>

The Windows installer and a build from source have the same features; there is no checkbox for these. (The installer's components page offers only the `logos` command, ticked, and adding it to the `PATH`, unticked.) Nothing is sent to a language-model server until a model calls `llm:` and you approve that server.

- Publishing a model for CoMSES (`logos publish`), and pushing that package to a new private GitHub repository with your own `gh` login.
- NetLogo's `llm:` extension on the native engine; without it, such a model runs on NetLogo only.
- ODD (Overview, Design concepts, and Details) model documentation as structured data in the app.

Recording language-model calls from the native engine, and the call log in the app, are in every build. Map backgrounds are opt-in downloads, checked against fixed SHA-256 values.

<sub>Read more: `cargo build --no-default-features` leaves these out ([docs/installer.md](docs/installer.md)).</sub>

</details>

---

## The command line

**Run experiments, record runs, compare engines, and export models from the command line.**

| Command | What it does | Example |
| :--- | :--- | :--- |
| `logos run` | Runs an experiment | `logos run EXPERIMENT` |
| `logos record` | Records a run to GIF or MP4 | `logos record MODEL out.gif --steps 200 --every ticks=1` |
| `logos export-page` | Exports a model as one web page | `logos export-page MODEL --out page.html` |
| `logos compare-engines` | Compares the two engines | `logos compare-engines MODEL EXPERIMENT` |

<details>
<summary><b>Every <code>logos</code> subcommand</b></summary>

<br>

| Command | What it does | Example |
| :--- | :--- | :--- |
| `logos run` | Runs an experiment; records or replays language-model calls | `logos run EXPERIMENT --record-llm` |
| `logos check` | Checks a model; prints the engine label | `logos check MODEL` |
| `logos export` | Exports to a NetLogo `.nlogox` | `logos export MODEL OUT.nlogox` |
| `logos import` | Restores the Logos features of a model exported to NetLogo | `logos import MODEL.nlogox` |
| `logos compare-engines` | Same seeds on both engines, Kolmogorov-Smirnov test at 1% | `logos compare-engines MODEL EXPERIMENT` |
| `logos serve` | Serves the local API | `logos serve` |
| `logos mcp` | Runs the MCP server | `logos mcp` |
| `logos project init` | Proposes `logos.toml` for a model's folder and writes it after you confirm | `logos project init` |
| `logos convert` | Converts a NetLogo 6 `.nlogo` model to `.nlogox` | `logos convert FILE.nlogo` |
| `logos export-page` | One offline web page | `logos export-page MODEL --out PAGE.html --series` |
| `logos landscape` | Exports a landscape world | `logos landscape export MODEL OUT_DIR --steps 100` |
| `logos lsp` | Runs the language server for editors on standard input and output | `logos lsp` |
| `logos replies` | Exports or imports recorded replies | `logos replies export` |
| `logos record` | Records a run to GIF or MP4 | `logos record MODEL out.mp4 --seed 42` |
| `logos secrets` | Keeps API keys and other values outside project files, in the operating system's credential store | `logos secrets` |

</details>

---

## Examples and tours

![Experimental](https://img.shields.io/badge/status-experimental-orange)

**Example models and guided tours are built into the app.**

<p align="center">
  <img src="docs/media/bundled-examples.gif" alt="Four of the bundled models: Dust Bowl, Heatwave Fires, Corded Ware, and The CAP theorem." width="900">
</p>

Example models open from the Models Library's **Logos models** folder, as your own copy ([Get started](#get-started-in-5-minutes)). A tour opens the real tabs and panels, lights up the control each step is about, and lets you do the step for real; it works with AI off. Start one from the Welcome page or **Help › Walkthroughs**. A tour you leave waits where you left it, and the last card can save a completion record for an instructor.

<p align="center">
  <img src="docs/media/walkthrough-step.png" alt="A walkthrough step" width="640">
  <br>
  <sub>A walkthrough step. Guide: <a href="docs/walkthroughs.md">docs/walkthroughs.md</a>.</sub>
</p>

<details>
<summary><b>The eight built-in tours</b></summary>

<br>

| Tour file | Topic | What you do | Time |
| :--- | :--- | :--- | :--- |
| `first-model` | Run your first model | Open Wolf Sheep Predation from NetLogo's Models Library, set it up, run it, read a plot, adjust a slider, and locate the model's description and code. | 5 minutes |
| `first-sweep` | Your first sweep | Sweep a single slider across a range of values in Wolf Sheep Predation with multiple runs per value, then compare the mean outcome for each. | 10 minutes |
| `experiments-in-depth` | Experiments in depth | Progress from a single sweep to a full designed experiment: configure replicates and run records, run Morris screening, rank parameters in a notebook, calibrate, and verify results against NetLogo. | 40 minutes |
| `native-engine` | The native engine and NetLogo | Check which engine executes the active model, see when Logos falls back to NetLogo, and compare both engines side by side in an experiment. | 5 minutes |
| `teach-assignment` | Teach with an assignment | Turn a model into an assignment with parts, locked sliders, and questions; save the file students open and turn in; and locate where to review submissions. | 15 minutes |
| `ai-in-logos` | AI in Logos | Explore the built-in assistant, LLM-driven agent models, record and replay, and external AI apps over MCP -- plus what stays under your control. No account or API key required. | 20 to 30 minutes |
| `assignment-tolerances` | Building an assignment, with tolerances | Build an assignment part with tolerance-based answer keys, package and complete it as a student, and check the submission with out-of-tolerance answers flagged. | 40 to 50 minutes |
| `paradigms-tournament` | Decision rules and tournaments | Equip agents with a decision rule from the behavioral literature, swap in a competing rule, and run a head-to-head tournament from identical starting conditions. | 45 to 60 minutes |

<sub>Tours are `.lgw` files.</sub>

</details>

---

## Platforms

**Windows is supported. Linux has a prebuilt download for Ubuntu 26.04 and newer. macOS has an experimental, unsigned disk image.**

| Platform | Status | How to get it |
| :--- | :--- | :--- |
| Windows (x86-64) | **Supported** | The installer from the [releases page](https://github.com/well-noted/Logos/releases); built and tested by `ci.yml` on `windows-latest` on every push and pull request |
| Linux (x86-64) | Prebuilt download | `logos-0.1.3-linux-x86_64.tar.gz` from the [releases page](https://github.com/well-noted/Logos/releases), for **Ubuntu 26.04 and newer** (it is built against that system's C library). It needs `libwebkit2gtk-4.1-0` and `libgtk-3-0`. Unpack it and run `./install.sh` (no administrator rights; `./install.sh --uninstall` removes it). Checked on Ubuntu 26.04: install, the `logos` command, a model run, uninstall. The library equality sweep runs on Linux. **Other distributions: build from source** ([CONTRIBUTING.md](CONTRIBUTING.md)) |
| macOS (Apple silicon) | Experimental | `Logos_0.1.0_aarch64.dmg` from the [releases page](https://github.com/well-noted/Logos/releases). It is **unsigned and not notarized**, so macOS blocks it the first time: open System Settings, Privacy & Security, and click "Open Anyway" (or run `xattr -dr com.apple.quarantine /Applications/Logos.app`). Built and checked by an automated Apple-silicon runner only; nobody has tried it on a Mac yet. Intel Macs: [build it yourself](CONTRIBUTING.md#macos) |
| Browser | Exported web pages | Safari 16.4, Chrome 80, Firefox 113 or later |

<details>
<summary><b>What has and has not been checked on macOS</b></summary>

<br>

- **Checked (by a GitHub-hosted Apple-silicon runner):** the app and the `logos` command build; the disk image mounts and holds the bridge jar, the models, and the licenses; the ad-hoc signature verifies; the app's libraries are all system ones; `logos --version` runs from the image.
- **Not checked:** that a person has opened the app on a Mac, double-clicked a `.lga` file, or seen a model drawn.
- **Not checked:** no comparison with NetLogo has been run on a Mac.
- **Not checked:** machine code on Apple silicon. The code generator is in the source, and it is off by default on macOS until it has been checked on a Mac.
- **Not measured:** speed on a Mac.
- **Not built:** Intel Macs.

</details>

---

## Known limits

> [!IMPORTANT]
> This preview makes no stability promise: features, file formats, and protocols may change between versions.

<details open>
<summary><b>The full list of known limits</b></summary>

<br>

- **Platforms:** Windows is the supported release. Linux has a download for Ubuntu 26.04 and newer and otherwise builds from source; the Mac disk image is experimental and unsigned ([Platforms](#platforms)).
- **NetLogo 7.0.4** is needed for the NetLogo engine and for any model the native engine can't run. Logos finds it, or downloads its installer on a click.
- **The installers are not signed**, so SmartScreen warns on first run on Windows, and macOS blocks the disk image until you click "Open Anyway" ([Platforms](#platforms)).
- **Speed:** models that mostly wait take as long as on NetLogo; none of the 458 library models timed took longer ([speed](#your-experiments-faster)).
- **Library coverage:** 14 models error (11 of them only because the test cluster had no R or numpy), 5 hit the time limit, and none is unsupported on the native engine ([coverage](#native-engine-coverage-and-fallback)).
- **`py` and `sr` need Python 3.12 and R installed.** They run your own Python and R; Logos bundles neither. The notebook kernel also uses your Python and needs `jupyter_client` and `ipykernel` (without them a notebook still runs, in a simpler loop).
- **Equality:** in the library run, 499 of 575 models are identical in every number and every drawing pixel, 15 more have identical numbers and a known drawing quirk of only a few pixels, 58 cannot be compared, none differ, and 3 are not repeatable on NetLogo itself ([Equality](#equality-measured)).
- **GPU diffusion** is experimental and off by default; its speed is not measured, and OpenGL on Linux was not tested ([GPU diffusion](#gpu-diffusion)).
- **Recording to MP4** is compressed only on Windows; on Linux and macOS the file is uncompressed. Recordings made on NetLogo leave out view overlays.
- **Web pages** can't run HubNet, BehaviorSpace, file primitives, `user-*`, or several extensions ([the list](#export-to-netlogo-and-to-one-web-page)).
- **Language-model recordings** replay the recorded answers, on the native engine, on the build that made them ([details](#language-model-calls-recorded-and-replayed)).
- **Keyboard:** <kbd>Tab</kbd> walks every region in page order (menu bar, sidebar, tabs, toolbar, Interface widgets, bottom panel). There are no keys yet to jump from region to region.

</details>

---

## Build from source

<details>
<summary><b>Build Logos from source on Windows</b></summary>

<br>

Needs Rust (stable, 1.97 or later), Node.js 22 or later and, for the NetLogo engine, a JDK 17 or later. On Windows, Rust also needs Visual Studio Build Tools 2022 with the "Desktop development with C++" workload. To use NetLogo, build the bridge first (`cd bridge`, then `.\gradlew.bat jar`, with NetLogo 7.0.4 installed); the native engine alone does not need it.

Linux and macOS builds, tests, and how to contribute: [CONTRIBUTING.md](CONTRIBUTING.md). Where things are: [docs/repo-layout.md](docs/repo-layout.md).

```
git clone https://github.com/well-noted/Logos.git
cd Logos

cd app
npm ci
npm run build
cd ..

cargo run -p logos-app --release
cargo build -p logos-cli --release
```

</details>

---

## Documents

<details>
<summary><b>All documents</b></summary>

<br>

| Topic | Document |
| :--- | :--- |
| Every document, by topic | [docs/README.md](docs/README.md) |
| Getting started | [docs/getting-started.md](docs/getting-started.md) |
| Tours | [docs/walkthroughs.md](docs/walkthroughs.md) |
| Classroom | [docs/classroom.md](docs/classroom.md) |
| Recording a run | [docs/record-run.md](docs/record-run.md) |
| Web page export | [docs/web-page-export.md](docs/web-page-export.md) |
| Citations | [docs/citations.md](docs/citations.md) |
| Notebooks tab | [docs/notebooks-tab.md](docs/notebooks-tab.md) |
| Hover cards | [docs/view-hover.md](docs/view-hover.md) |
| Network floors | [docs/view3d-network.md](docs/view3d-network.md) |
| Meaning space | [docs/view3d-points.md](docs/view3d-points.md) |
| 3D player | [docs/3d-player.md](docs/3d-player.md) |
| Wrapping monitors | [docs/widget-wrap.md](docs/widget-wrap.md) |
| Equality sweep | [docs/equality-sweep.md](docs/equality-sweep.md) |
| Conformance | [docs/conformance-report.md](docs/conformance-report.md) |
| Native coverage | [docs/native-coverage.md](docs/native-coverage.md) |
| GPU diffusion | [docs/gpu-diffusion.md](docs/gpu-diffusion.md) |
| Reply file format | [docs/replies-format.md](docs/replies-format.md) |
| Learn ABM<sup> working previews; still in development</sup> | [docs/learn-abm.md](docs/learn-abm.md) |

</details>

---

## FAQ

<details>
<summary><b>Will my model still open in NetLogo?</b></summary>

<br>

Yes. Logos hints are comment lines NetLogo 7.0.4 ignores, and `logos export` writes a `.nlogox` for NetLogo.

</details>

<details>
<summary><b>Do I need NetLogo or Java?</b></summary>

<br>

Not for models the native engine runs. For the rest, Logos runs NetLogo 7.0.4 through its bridge, and the Get NetLogo 7.0.4 button fetches its installer on a click.

</details>

<details>
<summary><b>Does machine code or recording change my results?</b></summary>

<br>

No difference was found. In the 2026-12-27 run, 573 of 575 library models matched Logos's tree-walking engine in every tested mode (the other 2 don't end the same way twice). In the 2026-12-01 run, 522 of 522 models that take a step matched with recording on.

</details>

<details>
<summary><b>Is Logos faster than NetLogo?</b></summary>

<br>

Usually. In the 2026-12-27 run, Logos finished sooner on 452 of 458 library models and within 5% of the time on the other 6; the median ratio was 0.36. See the [speed section](#your-experiments-faster).

</details>

---

## Reporting problems

Bug reports are welcome on the repository's [issue tracker](https://github.com/well-noted/Logos/issues). Say what you did, what you expected and what happened, and attach the model if you can share it. Don't attach files that contain keys or other secrets.

<details>
<summary>Translations: native speakers wanted</summary>

The app's other languages (Spanish, Simplified Chinese, Arabic, Hindi, Brazilian Portuguese, Russian, German, Swahili, and Korean) and the Learn ABM units in them are machine drafts that no native speaker has reviewed yet. The language picker says so. If you read one of these languages, corrections are very welcome: open a [pull request](https://github.com/well-noted/Logos/pulls) with the fixed text (how the catalogs work is in [docs/i18n.md](docs/i18n.md) and [CONTRIBUTING.md](CONTRIBUTING.md)), or, if you would rather not edit files, list the wrong strings in an [issue](https://github.com/well-noted/Logos/issues).

</details>

---

## License

| Part | License |
| :--- | :--- |
| The Rust code (the native engine, the app, the CLI, and the other crates), the protocol, the Python client, and the documentation | MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE) |
| The JVM bridge in `bridge/`, which runs inside NetLogo's process | GPL-3.0-or-later ([bridge/LICENSE](bridge/LICENSE)) |
| The models in `corpus/` (Uri Wilensky's Models Library files and AA4-Combined) | CC BY-NC-SA 3.0, in each model's folder ([corpus/README.md](corpus/README.md)) |
| Dependencies | Their own licenses: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) |
| The platform icons in `docs/media/icons/` | Apple and Linux: Simple Icons, CC0 1.0. Windows: Font Awesome Free 6.7.2, CC BY 4.0 ([notice](THIRD-PARTY-NOTICES.md#platform-icons)) |

**If you use Logos commercially**, leave out the models in `corpus/`: their license forbids commercial use, and nothing in Logos's programs reads them (only the conformance tests do). If the GPL doesn't suit your use, also leave out `bridge/` and use the native engine, which doesn't need it. The native engine is an independent reimplementation written for behavioral parity with NetLogo 7.0.4; its rules follow NetLogo's documentation and the behavior NetLogo 7.0.4 shows.

NetLogo is copyright Uri Wilensky and is distributed under the GNU General Public License. Logos is not affiliated with the NetLogo project or Northwestern University.
