# The README's pictures

The screenshots and loops in this folder are made by `make.mjs` from the current code, so they
can be made again whenever the app changes. `shots.json` lists them: for each picture, the
model it opens, the steps that bring the app to the moment shown, and what to save.

## Making them again

Build the app first (release), then run the script from the repository's root:

```
cd app
npm ci
npm run build
cd ..
cargo build -p logos-app --release
node docs/media/make.mjs                 # every picture
node docs/media/make.mjs flowchart       # only the shots named
```

Needs Node.js 22 or later and ffmpeg on the path. Every shot but one runs on the native engine;
the Flowchart's runs on NetLogo 7.0.4, so it needs NetLogo and the bridge jar (built in
`bridge/`, or named in `LOGOS_BRIDGE_JAR`). `--exe PATH` uses another build of the app;
`--work DIR` puts the work folders somewhere other than `C:\Users\Public\logos-media` (the app
shows a model's folder in places, and that one names no user; the script refuses a folder under
your home folder or with your user name in its path); `--keep` keeps each shot's work
folder (the model's copy, the frames, and the app's folders) for a look afterwards.

The pictures it makes, and the README section each belongs to:

| File | Shot | What it shows |
| :--- | :--- | :--- |
| `main-window.png` | `main-window` | AA4-Combined after about 200 years on the native engine |
| `run.gif` | `run` | Wolf Sheep Predation (sheep, wolves and grass) running |
| `experiment-results.png` | `experiment-results` | Small Worlds' experiment, finished, with its chart and table |
| `assistant-edit.png` | `assistant-edit` | the assistant's change card, from the stand-in |
| `flowchart.gif` | `flowchart` | Wolf Sheep Predation's Flowchart while Watch the flow runs it |
| `classroom-sweep.png` | `classroom-sweep` | a sweep of Fire's density with its summary by value |
| `classroom-preset.png` | `classroom-preset` | an experiment made from an instructor's preset, with a locked setting |
| `classroom-assignment.png` | `classroom-assignment` | the worked example's assignment (`examples/classroom`) after its first part's runs, with the Interface's locked settings |
| `welcome.png` | `welcome` | the Welcome page with the five built-in walkthroughs, Modern, light (harness) |
| `welcome-dark.png` | `welcome-dark` | the same page in Classic, dark (harness) |
| `walkthrough-step.png` | `walkthrough-step` | Your first sweep at step 3, with the card's checks half done (harness) |
| `style-picker.png` | `style-picker` | Settings > Appearance's Classic and Modern cards (harness) |
| `look-classic-light.png`, `look-classic-dark.png`, `look-modern-light.png`, `look-modern-dark.png` | `look-*` | Wolf Sheep Predation after a few seconds' run, in each layout and theme |
| `find-place.gif` | `find-place` | typing a city into the New place page's search; the map flies to it (needs `LOGOS_MEDIA_MAP_PACKS`, below) |
| `companion.png` | none | the mobile companion on a real phone |

`find-place` shows the map, which the app installs from the web on first use. The script takes copies of an
installation instead: set `LOGOS_MEDIA_MAP_PACKS` to an app data folder where the map is installed (it must hold
`landscape-maplibre` and `landscape-basemaps`). The shot picks the OpenStreetMap basemap (`pkg:osm`, zoom 0 to 6). At city zoom the app then shows its "No closer detail" note, which the shot hides with a style rule so the picture shows the map; the attribution stays. `notebook-42` runs `sources/converging-on-42.ipynb`, an illustrative notebook
whose numbers are generated, with Python's `numpy` and `matplotlib` installed.

`companion.png` isn't made by the script: it's a screenshot from an Android phone paired with
Logos, cropped to the app's own screen (the phone's status bar, the browser's tabs and address
bar, and the system's buttons cut off) and saved without the photo's metadata:
`ffmpeg -i shot.jpg -map_metadata -1 -vf "crop=818:1470:0:312,scale=409:-1" companion.png`.
Take a new one by hand when the phone app changes.

`logo/` holds the logo and its variants; the script doesn't make them either. The README's
header uses the descriptor lockups, on light and on dark, through GitHub's light and dark switch.

## Shots from the harness

A shot with `"harness": "?query"` in place of `model` needs no build of the app. The script builds
the browser harness (`app/dev/app-harness`: the whole window on a stand-in host that runs no
model, so nothing moves and the view stays empty), serves it on 127.0.0.1, and opens it in
headless Edge or Chrome (`--browser PATH` for another) at that query: `style=classic|modern`,
`theme=light|dark`, `welcome` for the Welcome page, `tour=<id>&step=<n>` for a walkthrough at a
step (see `app/dev/app-harness/main.tsx`). It needs `npm ci` in `app/` first. The harness's
captions in the README say that no model runs in them.

## What the script does

- Each shot starts its own copy of the app on a copy of its model, with its own WebView2 data
  folder, settings, configuration folder, and secrets file (`LOGOS_APP_DATA_DIR`,
  `LOGOS_CONFIG_DIR`, `LOGOS_SECRETS_FILE`), so it never reads or changes your own settings,
  recent files, chats, or keys. Provider keys in the environment are removed.
- It drives the window over the DevTools protocol (a port given to WebView2), at a fixed page
  size, and closes the window when the shot is done.
- Stills are `Page.captureScreenshot` pictures; loops are `Page.startScreencast` frames, each
  kept on screen until the next, which ffmpeg turns into a GIF. A loop with `"poll": true`
  takes screenshots at a steady rate instead: the screencast sends a frame only when the page
  repaints, and the Flowchart can go seconds without one.
- The assistant's replies come from a stand-in Ollama server on 127.0.0.1 that the script runs,
  with the replies written in `shots.json`. No provider is called.

## Steps in `shots.json`

| Step | What it does |
| :--- | :--- |
| `{"wait": ms}` | waits |
| `{"waitFor": sel, "text": re}` | waits until an element is there, and with `text` until its text matches |
| `{"click": sel}` | clicks an element (`"double": true` for a double click) |
| `{"press": sel}` | clicks an element from the page's script (for a click during a polled loop) |
| `{"set": sel, "value": v}` | sets an input's, slider's or list's value |
| `{"hover": sel}` | moves the mouse over an element |
| `{"drag": {"from": sel, "by": [dx, dy]}}` | drags an element |
| `{"key": "Control+S"}` | presses a key |
| `{"type": text}` | types text |
| `{"palette": title}` | runs a command from the command palette by its title |
| `{"eval": js}` | runs JavaScript in the page |
| `{"still": file, "crop": sel, "width": px}` | saves a PNG, cropped to one element or several, scaled to a width |
| `{"record": file, "seconds": s, "during": [steps], "crop": sel, "width": px, "fps": n}` | records a GIF while the steps run, or for the seconds given |

A selector is CSS; `css|text` for an element matching the CSS whose text is exactly that; or
`text=...` for the element showing that text. A step with `"optional": true` may find nothing
(a prompt that shows only sometimes). A shot's `settings` go into its settings file (the engine,
say), its `env` into the app's environment, and its `assistant` list is what the stand-in
replies, in turn.

## The models

The shots use models in this repository: AA4-Combined (`corpus/own/aa4-combined`) and models
from NetLogo's Models Library (`corpus/conformance-models`, and the assignment in
`examples/classroom`, which a shot opens from a copy so its unpacked folder stays out of the
repository), all under CC BY-NC-SA 3.0; the README's captions say so. The pictures show no paths outside the model's folder, no account
names and no keys: check each new picture before committing it.
