// The Flowchart tab on a fake host, for looking at its layout in a browser. Write a view with
// `cargo run -p logos-project --example flow_view -- <model.nlogox> > <folder>/<name>.json`,
// build with `node dev/flow-harness/build.mjs <folder>`, serve the folder at localhost and open
// `?view=<name>`.

import { host } from "./fake-tauri";
import "../../src/styles.css";
import { render } from "preact";
import { model, refreshTheme } from "../../src/state";
import { FlowchartTab } from "../../src/flow/tab";
import { diagramSvg } from "../../src/flow/export";

// For looking at what SVG and PNG export write: `diagramSvg` from the page's console.
(window as any).diagramSvg = diagramSvg;

const name = new URLSearchParams(location.search).get("view") ?? "view";
const view = await (await fetch(`${name}.json`)).json();
host.view = view;
// The edits Draft from the code makes, when the folder has them (`flow_view --draft-edits`).
host.draft = await fetch(`${name}-draft.json`).then((r) => (r.ok ? r.json() : []), () => []);
refreshTheme();
model.value = {
  id: 1, path: `C:/demo/${view.model.name}`, name: view.model.name, widgets: [], code: view.model.code, info: "",
  compiled: true, errors: [], dirty: false,
} as any;

render(
  <div style="display: flex; flex-direction: column; height: 100vh; background: var(--bg-panel); color: var(--text)">
    <FlowchartTab />
  </div>,
  document.getElementById("app")!,
);
