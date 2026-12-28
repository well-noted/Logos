# Documents

Every page in this folder, grouped by what you want to do. New here? Read
[getting-started.md](getting-started.md) to use Logos, or [architecture.md](architecture.md) and
[../CONTRIBUTING.md](../CONTRIBUTING.md) to work on it.

- [Use it](#use-it): guides for people running models
- [Build on it](#build-on-it): how it works, the formats and rules a change has to keep
- [Design notes](#design-notes): why something is the way it is
- [Reports](#reports): generated results and what has been checked

## Use it

### Start here

| Page | What it covers |
| :--- | :--- |
| [getting-started.md](getting-started.md) | Installing Logos, running an experiment, reading its results in a notebook, asking the assistant |
| [learn-abm.md](learn-abm.md) | The Learn ABM course: seven units, each a built-in walkthrough |
| [accessibility-cards.md](accessibility-cards.md) | How the Learn ABM cards are named for screen readers |
| [logos-extensions.md](logos-extensions.md) | The two kinds of extension under Tools > Extensions |
| [installer.md](installer.md) | The Windows installer: how it is built, tested, and released |

### Running models and sharing them

| Page | What it covers |
| :--- | :--- |
| [classroom.md](classroom.md) | One-factor sweeps in one step, with a report, for assignments |
| [notebooks-tab.md](notebooks-tab.md) | A model's Jupyter notebooks, beside the model |
| [record-run.md](record-run.md) | `logos record`: a run as a GIF or MP4 |
| [web-page-export.md](web-page-export.md) | A model saved as one HTML file that runs offline |
| [citations.md](citations.md) | Citing sources in a model's Info tab, with a reference list |
| [publish-github.md](publish-github.md) | Publishing a model's package to a GitHub repository |
| [language-models-publishing-and-odd.md](language-models-publishing-and-odd.md) | What the installer's build adds: language models, publishing, ODD |
| [llm-embeddings.md](llm-embeddings.md) | Embeddings in the language model bridge |
| [open-data.md](open-data.md) | Keeping your own keys for free data sources, to fetch elevation and rain |
| [derived-data.md](derived-data.md) | Sums of large data files made once, not on every run |

### Looking at a model

| Page | What it covers |
| :--- | :--- |
| [3d-player.md](3d-player.md) | The 3D tab's player bar, Compare, Keep this run, and Kept runs |
| [view-hover.md](view-hover.md) | Hover and tap cards on turtles and links |
| [view-overlays.md](view-overlays.md) | Layers drawn over the view from patch values |
| [view3d-network.md](view3d-network.md) | A network drawn as floors, one for each layer |
| [multilayer-networks.md](multilayer-networks.md) | Building, reading, and breaking a layered network with the `multiplex` extension |
| [view3d-points.md](view3d-points.md) | A conversation drawn as a bubble for each turn |
| [feature-labels.md](feature-labels.md) | Names on the map for canals, rivers, and places |
| [landscape-roads-and-lakes.md](landscape-roads-and-lakes.md) | Roads and lakes in a place model |
| [widget-wrap.md](widget-wrap.md) | Monitors that wrap onto several lines |
| [widget-colors.md](widget-colors.md) | Giving a model's widgets a color |
| [mobile-widget-colors.md](mobile-widget-colors.md) | The phone companion's slider colors |
| [info-html.md](info-html.md) | Which HTML shows in a model's Info tab |
| [walkthroughs.md](walkthroughs.md) | Writing a guided tour of Logos |
| [flowchart-text.md](flowchart-text.md) | Writing a flowchart as text |
| [gpu-diffusion.md](gpu-diffusion.md) | GPU diffusion: off by default, and what has been checked |

### Experiments, calibration and analysis

| Page | What it covers |
| :--- | :--- |
| [calibration.md](calibration.md) | The calibration methods |
| [simulated-annealing.md](simulated-annealing.md) | Seeded simulated annealing |
| [hybrid-evolutionary-calibration.md](hybrid-evolutionary-calibration.md) | The hybrid evolutionary method |
| [morris-to-fit.md](morris-to-fit.md) | Screening with Morris, then fitting |
| [morris-sensitivity.md](morris-sensitivity.md) | Analyzing a Morris design from the Python client |
| [sobol-indices.md](sobol-indices.md) | First-order and total-order Sobol indices |
| [latin-hypercube.md](latin-hypercube.md) | Seeded Latin hypercube designs |
| [adaptive-replication.md](adaptive-replication.md) | Running more seeds until a confidence interval is narrow enough |
| [replicates-needed.md](replicates-needed.md) | Choosing a replicate count from the coefficient of variation |
| [common-random-numbers.md](common-random-numbers.md) | Comparing two settings with common random numbers |
| [autocorrelation.md](autocorrelation.md) | Autocorrelation and partial autocorrelation |
| [power-spectrum.md](power-spectrum.md) | Power-spectrum slope |
| [noise-color.md](noise-color.md) | Noise color and detrended fluctuation analysis |
| [inequality-statistics.md](inequality-statistics.md) | Gini, Lorenz, and bootstrap intervals |
| [theil-index.md](theil-index.md) | Theil's T and its decomposition |
| [palma-top-shares.md](palma-top-shares.md) | The Palma ratio and top shares |
| [diversity-indices.md](diversity-indices.md) | How a node's links spread across layers |
| [network-measures.md](network-measures.md) | Measures on an edge list |
| [morans-i.md](morans-i.md) | Moran's I on patch grids |
| [ripley-k-l.md](ripley-k-l.md) | Ripley's K and L |
| [aoristic-analysis.md](aoristic-analysis.md) | Aoristic sums over date ranges |
| [archaeology-similarity.md](archaeology-similarity.md) | Brainerd-Robinson similarity of assemblages |
| [archaeology-sum-calibration.md](archaeology-sum-calibration.md) | Radiocarbon sum calibration |
| [frequency-seriation.md](frequency-seriation.md) | Frequency seriation |
| [robinson-seriation.md](robinson-seriation.md) | Robinson seriation |

### Model libraries

Each library writes NetLogo code into a model; the code is plain NetLogo, so the model still opens in NetLogo.

| Page | What it covers |
| :--- | :--- |
| [economics-library.md](economics-library.md) | Five groups of economics paradigms |
| [ecology-process-library.md](ecology-process-library.md) | Published ecological process models |
| [fire-spread-library.md](fire-spread-library.md) | Surface fire spread: rates and minimum travel time |
| [memetics-library.md](memetics-library.md) | Cultural-transmission rules |
| [noise-color-library.md](noise-color-library.md) | Detrended fluctuation analysis |
| [quantwealth-library.md](quantwealth-library.md) | A published wealth index, written into a model as plain NetLogo |
| [resilience-indicators-library.md](resilience-indicators-library.md) | Early-warning signals of tipping points |
| [equations-in-code.md](equations-in-code.md) | Putting a catalog equation into a model's code |

## Build on it

| Page | What it covers |
| :--- | :--- |
| [architecture.md](architecture.md) | How a model file becomes a running model, and how the parts fit together |
| [repo-layout.md](repo-layout.md) | What is in each folder of the repository |
| [engine-interface.md](engine-interface.md) | Everything Logos asks of a modeling engine, one row for each call |
| [nlogox-widgets.md](nlogox-widgets.md) | The widget XML in a `.nlogox` file, as Logos reads and writes it |
| [flow-file.md](flow-file.md) | The Flowchart's file, `<model>.flow.json` |
| [comment-pragmas.md](comment-pragmas.md) | Settings a model keeps in comment lines |
| [replies-format.md](replies-format.md) | The file of exported language model replies |
| [protected-data-spec.md](protected-data-spec.md) | The Protected Data Declaration for data dictionaries |
| [equality-sweep.md](equality-sweep.md) | How to run the check that worlds match NetLogo's |
| [native-math-against-netlogo.md](native-math-against-netlogo.md) | How the native engine's math is checked against NetLogo |
| [netlogo-open-check.md](netlogo-open-check.md) | The rule that every model Logos makes opens in NetLogo |
| [plot-editor-netlogo-check.md](plot-editor-netlogo-check.md) | Checking the plot editor's files in NetLogo |

The tours the app ships are written in [walkthroughs.md](walkthroughs.md); the longer ones are in
the [walkthroughs](walkthroughs/) folder.

## Design notes

| Page | What it covers |
| :--- | :--- |
| [i18n.md](i18n.md) | Translating the app: English as the source and the fallback |

## Reports

Generated by `cargo xtask`; do not edit them by hand.

| Page | What it covers |
| :--- | :--- |
| [conformance-report.md](conformance-report.md) | The native engine against NetLogo's recordings, model by model (`cargo xtask conformance report`) |
| [native-coverage.md](native-coverage.md) | Which Models Library models the native engine runs, and how fast (`cargo xtask native-coverage`) |
