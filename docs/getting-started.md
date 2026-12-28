# Getting started

From installing Logos to running an experiment, reading its results in a notebook, and asking
the assistant for a change. Each section takes a few minutes. The app's own guide (Help > User
guide) covers the window and the experiment steps in more detail.

## 1. Install and first launch

1. Install [NetLogo 7.0.4](https://ccl.northwestern.edu/netlogo/download.shtml) in its default
   folder, if you want the NetLogo engine. The native engine needs neither NetLogo nor Java.
2. Download `Logos_0.1.0_x64-setup.exe` from the
   [releases page](https://github.com/well-noted/Logos/releases) and run it. The installer isn't
   signed, so Windows SmartScreen says "Windows protected your PC": choose More info, then Run
   anyway. (Or build from source: [Repository layout and Windows build](repo-layout.md).)
3. Start Logos. The first-launch setup asks five things, each of which you can change later in
   Settings (Help > First-launch setup... opens it again):
   - **NetLogo.** Logos looks for NetLogo 7.0.4 and says which version it found. Choose the
     **engine**: NetLogo 7.0.4, where every model runs as it does in NetLogo, or the Logos native
     engine, which runs the models it can without NetLogo or Java and opens the others on NetLogo.
   - **Appearance.** A theme, the text size, and the Classic or Modern interface.
   - **AI features.** Two switches. **AI assistant and agent connections**, when off, hides the
     assistant and stops every call Logos itself makes to a language model provider.
     **GABM features** is a separate switch, for models whose agents ask a language model (the
     LLM bridge).
   - **About you.** Student, Instructor, or Researcher, as many as apply; you can skip it.
   - **Done.** Finish saves your choices.

## 2. Open and run a model

1. **File > Models Library...** opens one of NetLogo's own models, or **File >
   Open model...** (Ctrl+O) opens any `.nlogox`. A `.nlogo` from an older NetLogo is converted to a
   `.nlogox` copy; the original stays as it was. Work on a copy of a model you care about.
2. The **Interface** tab works as in NetLogo: set the sliders, press **setup**, then **go**. The
   **Speed** slider slows the run without changing its results. F10 steps one tick and F6
   pauses.
3. The status bar names the engine running the model and the model's label: **Verified**,
   **Supported**, or **NetLogo only** (the README explains them).
4. **File > Save** (Ctrl+S). A model you haven't changed is saved byte for byte as it was.

## 3. Change the model

1. On the **Code** tab, change a procedure. Problems show as you type, and in the Problems tab of
   the bottom panel.
2. **Model > Apply code changes** (Ctrl+Shift+Enter) gives the running model the new code. If
   applying would clear the world (a removed variable or breed), Logos says so first.
3. **Edit > Undo model change** (Ctrl+Z) takes it back. One undo history covers the code, Info,
   the Interface, and experiments.
4. **Edit > Edit the interface** lets you move, resize, add, and delete widgets and change their
   settings.
5. Save. The model still opens in NetLogo 7.0.4.

## 4. Run an experiment and read the results

1. Open the **Experiments** panel from the bar on the far left. It lists the model's
   BehaviorSpace experiments; click one to open it. (AA4-Combined, in the repository's
   `corpus/own/aa4-combined`, has eight.)
2. Check the variables, repetitions and metrics, set **Workers** to 4, and press **Run**. A run
   page shows the progress, one run per worker at a time.
3. When it's done, the run page's **Results** tab shows the table and a quick chart. The numbers
   are kept in a results folder next to the model, as NetLogo's table and as Parquet, with the
   model's hash, the seeds, the settings, and the engine that ran them.
4. **Open in new notebook** writes a Jupyter notebook whose cells read the results and draw
   the experiment's analyses. Press **Run all**; the first start of Python takes up to a minute.

## 5. Try the native engine

1. **View > Engine settings (NetLogo or native)...** and choose the native engine.
2. Open one of NetLogo's sample models, such as Fire or Wolf Sheep Predation. The status bar
   reads "Native engine · Verified". Run it and run one of its experiments: the results name the
   engine that ran them.
3. On a model the native engine can't run, the model opens on NetLogo and a note names what the
   native engine lacks. **Compare engines**, in an experiment's page, runs the experiment on both
   engines and says, metric by metric, whether they agree.

## 6. Ask the assistant for a change

1. **File > Settings...**, **Providers**: add a provider (Anthropic, OpenAI or a compatible
   endpoint, or Ollama on this computer) and its key. Keys are kept in Windows' credential
   store.
2. **View > Show or hide the assistant** opens the chat beside the model. Ask for a change
   ("add a slider for the initial number of sheep").
3. Each change it proposes is a card with a diff. Nothing changes until you press **Approve**;
   **Reject** drops it. Approved changes are in the undo history like your own.
4. The paperclip attaches files and images. The chat's **Data** control lets the assistant read
   the files of the project you choose; the turn's card says what it read.

## 7. Drive Logos from a script or a coding assistant

- **MCP.** Point an MCP client (a coding assistant) at `logos mcp --app`, run in the model's
  folder. The first time a client connects, Logos asks you to allow it for that project; every
  change it makes is approved in the app, as the assistant's are.
- **Python.** `pip install ./python` from the repository, then
  `logos_client.connect("C:/path/to/model-folder", client="my-script")`
  ([python/README.md](../python/README.md)).

## 8. The Flowchart

1. The **Flowchart** tab draws the model's `setup` and `go` from its code. Move blocks and add
   notes; the layout is kept beside the model, and the model file doesn't change.
2. From the Flowchart's menu, **Watch the flow** runs the model with each step lighting up as it
   runs and the blocks' values changing every tick. Below the speed slider's normal speed the
   model stops briefly at each step. **Stop watching the flow** returns to the model's own code.

## 9. Notebooks of a model

When a model's folder (or its `analysis/` folder) holds Jupyter notebooks, a **Notebooks** tab
appears beside Interface, Info, Code, Flowchart, and 3D view. See [Notebooks tab](notebooks-tab.md).
