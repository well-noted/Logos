// A model exported as a web page (File > Export > Web page in Logos): one model, or a series of
// them with a picker, each with the app's own Interface and Info tabs and its code to read. The
// page carries everything: the models' files, their Info pictures, the engine, a font for the
// view's labels. It runs offline, from a file, with nothing installed.
//
// What the page carries (crates/logos-export writes it):
//   #logos-page    JSON: { title, series, exported, generator, models: [PageModel] }; a model
//                  may carry its walkthrough (*.lgw), which the app's own player runs here
//                  (walkthrough.tsx)
//   #logos-wasm    the engine (crates/logos-web), gzip, base 64
//   #logos-font    the label font (TrueType), base 64
//   #logos-worker  the engine's worker (worker.ts), as JavaScript text

import "./shim";
import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "katex/dist/katex.min.css";
import "../info/katex";
import "../styles.css";
import "./page.css";
import { render } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { InterfaceTab } from "../interface/tab";
import { InfoTab } from "../info/tab";
import { model, modelTab, refreshTheme, running, stopModel, toast } from "../state";
import { activeTour } from "../walkthrough/engine";
import { addPrinted, embedded, onPrinted, open, printed, setMedia, start } from "./engine";
import { type PageWalkthrough, setUpWalkthroughs, startWalkthrough, walkthroughOf } from "./walkthrough";

/** One model in the page: its file as written (vendor-neutral: the .nlogox itself), the files
 * its code includes, and the media its Info names. */
export interface PageModel {
  name: string;
  title: string;
  text: string;
  includes: [string, string][];
  media: Record<string, { type: string; data: string }>;
  /** Its walkthrough, when the page was made with walkthroughs. */
  walkthrough?: PageWalkthrough | null;
  /** The model's data files by path from its folder, each gzip in base 64. */
  assets?: Record<string, string>;
  /** Notes on data under terms of its own (About box). */
  licenseNotes?: string[];
  /** Data the model has beside it that this page could not carry (said in a banner). */
  dataLeftOut?: string[];
}

interface PageData {
  title: string;
  series: boolean;
  exported: string;
  generator: string;
  models: PageModel[];
}

const data: PageData = JSON.parse(document.getElementById("logos-page")?.textContent ?? "{}");
const font = embedded("logos-font");
/** The page's tabs are the app's, so a walkthrough's `tab` checks and `tab.*` anchors hold. */
const tab = modelTab;
const current = signal(0);
const status = signal<"starting" | "ready" | "failed">("starting");
const failure = signal("");

/** What the model uses that a page doesn't have, and the primitives the engine lacks. */
function Notice() {
  const m = model.value as (typeof model.value & { notInPage?: string[]; hubnet?: boolean; unsupported?: string[] }) | null;
  if (!m) return null;
  const parts: string[] = [];
  if (m.notInPage?.length) parts.push(`the ${m.notInPage.join(", ")} extension${m.notInPage.length > 1 ? "s" : ""}`);
  if (m.hubnet) parts.push("HubNet");
  if (m.unsupported?.length) parts.push(`primitives Logos doesn't have yet (${m.unsupported.join(", ")})`);
  const errors = m.errors?.length ? m.errors.map((e) => e.message).join("; ") : "";
  const leftOut = data.models[current.value]?.dataLeftOut ?? [];
  if (!parts.length && !errors && !leftOut.length) return null;
  return (
    <div class="page-notice" role="note">
      {parts.length > 0 && <p>This model uses {parts.join(" and ")}, which a web page can't give it: those parts stop with a message. To use them, download the model and open it in Logos or NetLogo.</p>}
      {leftOut.length > 0 && <p>This page does not include the model's data files: {leftOut.join(", ")}. Parts of the model that read them will stop with a message, or show nothing. To run the model with its data, download it and open it in Logos or NetLogo, with its folder beside it.</p>}
      {errors && <p>The model's code doesn't compile here: {errors}</p>}
    </div>
  );
}

function Log() {
  const [, setN] = useState(0);
  useEffect(() => onPrinted(() => setN((n) => n + 1)), []);
  if (!printed.length) return null;
  return (
    <section class="page-log" aria-label="Printed by the model" role="log">
      <header><span>Printed by the model</span>
        <button class="btn small" onClick={() => { printed.length = 0; setN((n) => n + 1); }}>Clear</button></header>
      <pre>{printed.slice(-200).map((p) => <span class={p.kind === "error" ? "err" : undefined}>{p.text.endsWith("\n") ? p.text : p.text + "\n"}</span>)}</pre>
    </section>
  );
}

function download(m: PageModel) {
  const url = URL.createObjectURL(new Blob([m.text], { type: "application/xml" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = m.name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

async function choose(i: number) {
  const m = data.models[i];
  if (!m) return;
  current.value = i;
  setMedia(m.media);
  document.title = data.series ? `${m.title} - ${data.title}` : m.title;
  try {
    await open(m, font ? font.slice().buffer : null);
  } catch (e) {
    addPrinted(`The model can't be opened: ${(e as { message?: string })?.message ?? String(e)}`, "error");
  }
}

function About() {
  return (
    <details class="page-about">
      <summary>About this page</summary>
      <p>Exported on {data.exported} by {data.generator}. The model runs in this page, on your computer, with nothing installed and nothing sent anywhere. It gives the same numbers as the Logos desktop app for the same seed.</p>
      <p>A web page can't use files on your computer, the network, devices, sound, video, HubNet or BehaviorSpace experiments. The model's own data files (its data folder and the folders and files its code names) are in the page, and the model reads them there; what it writes to a file is not kept. For the rest, and to change the model, use <strong>Download model</strong> and open the file in Logos or NetLogo.</p>
      {(data.models[current.value]?.licenseNotes ?? []).map((n) => <p>{n}</p>)}
      <p>The page's engine and interface are Logos (MIT or Apache-2.0). It includes Preact and marked (MIT) and IBM Plex Sans (SIL Open Font License 1.1). Mathematical functions follow fdlibm: Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Developed at SunSoft, a Sun Microsystems, Inc. business. Permission to use, copy, modify, and distribute this software is freely granted, provided that this notice is preserved.</p>
    </details>
  );
}

function Page() {
  const m = data.models[current.value];
  const isRunning = !!running.value;
  return (
    <div class="logos-page">
      <header class="page-head">
        <h1>{data.series ? data.title : m?.title}</h1>
        {data.series && (
          <label class="page-pick">
            <span>Model</span>
            <select value={String(current.value)} disabled={isRunning}
              title={isRunning ? "Stop the model first" : "Choose a model of the series"}
              onChange={(e) => void choose(Number((e.target as HTMLSelectElement).value))}>
              {data.models.map((x, i) => <option value={String(i)}>{x.title}</option>)}
            </select>
          </label>
        )}
        <nav class="page-tabs" role="tablist" aria-label="Model">
          {(["interface", "info", "code"] as const).map((t) => (
            <button role="tab" aria-selected={tab.value === t} class={tab.value === t ? "on" : ""} data-tour={`tab.${t}`} onClick={() => { tab.value = t; }}>
              {t === "interface" ? "Interface" : t === "info" ? "Info" : "Code"}
            </button>
          ))}
        </nav>
        <span class="page-spacer" />
        {walkthroughOf(current.value) && !activeTour.value && (
          <button class="btn small primary" title="Start the model's walkthrough, step by step" onClick={() => startWalkthrough(current.value)}>Walkthrough</button>
        )}
        {m && <button class="btn small" title={`Save ${m.name}, to open in Logos or NetLogo`} onClick={() => download(m)}>Download model</button>}
      </header>
      {status.value === "failed" && <div class="page-notice" role="alert"><p>{failure.value}</p></div>}
      {status.value === "starting" && <div class="page-loading" role="status">Starting the model…</div>}
      <Notice />
      <main class="page-body">
        {model.value && tab.value === "interface" && <InterfaceTab />}
        {model.value && tab.value === "info" && <InfoTab />}
        {model.value && tab.value === "code" && <pre class="page-code" aria-label="The model's code">{model.value.code}</pre>}
      </main>
      <Log />
      <footer class="page-foot"><About /></footer>
      {toast.value && <div class="toast" role="alert">{toast.value}</div>}
    </div>
  );
}

refreshTheme();
window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener?.("change", refreshTheme);
render(<Page />, document.getElementById("app")!);

setUpWalkthroughs({
  titles: data.models.map((m) => m.title),
  walkthroughs: data.models.map((m) => m.walkthrough ?? null),
  current: () => current.value,
  open: async (i) => {
    if (running.value) await stopModel();
    tab.value = "interface";
    await choose(i);
  },
});

start()
  .then(() => choose(0))
  .then(() => {
    status.value = "ready";
    // A page with walkthroughs offers the first model's at once, from its goal card ("Not now"
    // leaves it, and the Walkthrough button starts it again).
    if (walkthroughOf(0)) startWalkthrough(0);
  })
  .catch((e: unknown) => {
    status.value = "failed";
    failure.value = `The model can't run in this browser: ${(e as { message?: string })?.message ?? String(e)}`;
  });
