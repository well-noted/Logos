# Models as web pages

Logos can save a model as **one HTML file** that runs it in a browser: offline, opened from a file, with nothing installed.

The page gives **the same numbers as the Logos app**, bit for bit, for the same seed.

It is meant for sharing a model with people who have neither Logos nor NetLogo: a class, a reviewer, a tester.

---

## Making a page

### In the app

- **File › Export as web page…** saves the open model, with its unsaved edits.

- **File › Export series as web page…** saves the open model and the other models you choose, as one page with a **Model** picker.
  - The open model comes first.
  - The page's file name is the series' title: `Distributed systems.html` shows *Distributed systems*.

- When a walkthrough (`*.lgw`) is beside a model, the export asks whether to put it in the page: **With walkthroughs** or **Without**.

### From the command line

```
logos export-page MODEL[=TITLE]... --out PAGE.html [--title TITLE] [--series]
```

Several models make a series. A model's title is its file name with spaces for dashes and underscores, unless `=TITLE` gives one.

- `--walkthroughs` gives each model the walkthrough beside it: the `.lgw` in its folder that names the model's file, or the only one there.
- `--walkthrough FILE.lgw` gives a walkthrough to the model whose file it names.

The command reads the page template from the `web` folder that comes with an installed Logos. In a build from source it is `app/dist/web`, which the front end's build makes once the web engine is built (`CONTRIBUTING.md`); `--template` or `LOGOS_WEB_TEMPLATE` names another.

---

## What a page holds

Each model goes in **as its file is written**, unchanged:

- the `.nlogox` itself;
- the files its code includes (`__includes`);
- the pictures and videos its Info text shows (`file:` paths beside the model, and resources bundled in it);
- its walkthrough, if the page was made with one, and the pictures its `image:` lines show;
- its data files: the `data` folder and the folders and files its code names, which the model reads in the page.

Nothing in a model is rewritten for the page, and no Logos-only format is added. The page's **Download model** button saves the `.nlogox`, which opens in Logos or NetLogo.

The page also carries:

- **the engine:** the native engine, built for WebAssembly (`crates/logos-web`), compressed;
- **the interface:** the app's own Interface and Info tabs (`app/src/web`);
- **a font for the view's labels:** IBM Plex Sans, which the app uses too.

### Size

| Page | Size |
|---|---|
| The engine and interface | about 3.3 MB |
| A model with a few pictures | 4 to 10 MB |
| The CAP, Paxos and Raft series | about 18 MB |

Most of a page's size is its models' Info pictures and GIFs.

---

## What runs in a page

- The view, with the turtles' and links' shapes, labels and the drawing layer.
- Buttons (once and forever), sliders, switches, choosers, input boxes, monitors.
- Plots, the output area, notes.
- The speed slider, view updates on ticks or every iteration (the app's "continuous" draws after each iteration in a page), the tick counter, Step.
- The Info tab, and the code to read (Code tab).

## Walkthroughs in a page

A page with walkthroughs runs them with **the app's own player**: the same goal card, steps, checks, order, pictures, questions, and finish card.

- **The first walkthrough offers itself** when the page opens. **Walkthrough**, in the page's bar, starts it again.
- **The checks read the page as they read the app:** widgets, ticks, the running model, the tab.
- **What only the app has is said on the card,** not rewritten in the walkthrough:
  - a step that has you open the model is done already, because the page is that model;
  - a step that opens a Models Library model, a panel or Settings says it can't, here;
  - a step that points at the app's menus says to read it and go on.
- **In a series**, the hand-off to the next part (the last step, which in the app opens the next model and its walkthrough) and the finish card offer **Go on here**, which opens the next model and starts its walkthrough.
- **Where you are** in a walkthrough is kept while the page is open, not after it closes.

## What doesn't, yet

A page can't reach the computer it runs on or the network. These stop with a message that names the primitive, and the page says so when the model opens:

- **The extensions that need the outside world:** gis, fetch, arduino, gogo, py, sr, vid, sound, llm, ls.
- **HubNet** and **BehaviorSpace** experiments.
- **Files outside the page:** the model reads the data files the page carries; what it writes to a file is not kept, and a file the page doesn't carry is reported as not included in the page.
- **Questions to the user:** `user-input`, `user-one-of` and `user-yes-or-no?` stop with a message, because a page has no dialog to ask in. `user-message` prints its text, as `print` does.
- **Very deep recursion:** a procedure that calls itself thousands of times over can outgrow a browser's call stack, which is much smaller than the app's. The page stops the model and says so.

The mouse primitives (`mouse-down?`, `mouse-inside?`, `mouse-xcor`, `mouse-ycor`) report false, false, 0, and 0 in a page, as in headless NetLogo: the page's view doesn't pass the mouse to the model yet. In the app it does, on the native engine (`docs/mouse-input.md`).

---

## Same numbers as the app

The page runs the engine the app runs (the closures; the app's machine code is checked against them on every push).

- **The arithmetic is identical:** WebAssembly's arithmetic is IEEE 754, as the processor's is.
- **Mathematical functions:** the primitives' sine, logarithm, power, and the rest come from the engine's own `StrictMath` (fdlibm), as NetLogo's do, never from the system's library. The places' geography uses it too.
- **One exception, shared with the desktop:** where NetLogo itself uses `java.lang.Math` rather than `StrictMath`, the engine uses the system's functions, which agree with Java's almost always (`tests/math_audit.rs`). These are the matrix extension's growth forecasts, the nw generator's distance weights, picture colors, and the plot's auto-scaling step.
  - Those can differ in their last bits between Windows, macOS, and Linux.
  - In a page they come from Rust's own library, so they can differ from the desktop's there too.
  - Any other model gives the desktop's numbers exactly.
- **The page drives the engine the same way:** it runs the same commands as the app's session, in the same order, with the shared code in `crates/logos-interface`. Monitors and plots read the world without drawing random numbers.

`tools/worlds/web.py` checks this on every push on a Linux machine, on a sample of the Models Library: each model's world after setup and after every go step, in the page's engine under Node, must have the same hashes as the native engine's (`docs/equality-sweep.md` hashes them the same way). Models a page can't run are listed, not compared.

---

## Opening a page

- Any recent browser: Safari 16.4, Chrome 80 or Firefox 113, or later.
- Double-click the file. Nothing is installed, and nothing is sent anywhere.
- A page can be mailed, put on a shared drive or a course site, or served by any web server.
