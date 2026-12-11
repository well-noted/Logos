// The whole Logos window on a fake Tauri host (fake-tauri.ts). Build with `node dev/app-harness/build.mjs
// <folder>`, serve with serve.mjs, open `?style=classic|modern&theme=light|dark`. `__harness.startTour`
// starts a built-in walkthrough: `__harness.startTour(__harness.tours[0])`.

import { MODEL_PATH } from "./fake-tauri";
import "../../src/wiring";
import "../../src/i18nwire";
import "./fake-placeview";
import "./fake-addhub";
import "./fake-library";
import "./fake-equation";
import "./fake-newplace";
import "./fake-landhost";
import "./fake-addfile";
import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-sans/latin-400-italic.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "../../src/styles.css";
import { render } from "preact";
import { App } from "../../src/app";
import { installShortcuts } from "../../src/commands";
import { interceptLinks } from "../../src/links";
import { init, openModel, refreshTheme, saveSettings, setInfo } from "../../src/state";
import { applyZoom, installPanelMemory } from "../../src/shell/view";
import { BUILT_IN_TOURS, startTour } from "../../src/walkthrough/engine";

import { setRoomInset } from "../../src/walkthrough/room";
(window as any).__harness = { startTour, tours: BUILT_IN_TOURS, setRoomInset, setInfo };
window.addEventListener("error", (e) => console.error(`uncaught: ${e.message} at ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => console.error("unhandled:", e.reason));

refreshTheme();
installShortcuts();
interceptLinks();
render(<App />, document.getElementById("app")!);
await init();
// `&lang=ar` shows the window in that language; `&wizard` opens the first-run walkthrough, `&settings=<page>` Settings.
{
  const p = new URLSearchParams(location.search);
  const lang = p.get("lang");
  if (lang) { const { setLanguageChoice } = await import("../../src/i18n"); await setLanguageChoice(lang); await saveSettings({ language: lang }); }
  if (p.has("wizard")) (await import("../../src/firstrun/setup")).walkthroughOpen.value = true;
  const st0 = await import("../../src/state");
  if (p.get("panel")) st0.activityView.value = p.get("panel") as never;
  if (p.get("tab")) st0.modelTab.value = p.get("tab") as never;
  if (p.get("bottom")) { st0.bottomOpen.value = true; st0.bottomTab.value = p.get("bottom") as never; }
  const sp = p.get("settings");
  if (sp) { const st = await import("../../src/state"); st.settingsOpen.value = sp as never; }
}
applyZoom();
installPanelMemory();
// `&welcome` shows the Welcome page (no model open); `&left=<id>:<step>` a walkthrough left part way.
const early = new URLSearchParams(location.search);
const left = early.get("left");
if (left) { const [id, n] = left.split(":"); await saveSettings({ walkthroughProgress: { [id]: { step: Number(n) - 1, at: Date.now() } } }); }
if (!early.has("welcome")) await openModel(MODEL_PATH);

// For still frames (headless Chrome): `&tour=<id>&step=<n>` starts that walkthrough at step n
// (1-based; 0 for its goal card, `finish` for its finish card).
const q = new URLSearchParams(location.search);
const tourId = q.get("tour");
if (tourId) {
  await new Promise((r) => setTimeout(r, 300));
  await prepare(q);
  const { activeTour, enter, finishSteps } = await import("../../src/walkthrough/engine");
  const entry = BUILT_IN_TOURS.find((t) => t.id === tourId);
  if (entry) {
    startTour(entry, { fresh: true });
    const step = q.get("step") ?? "0";
    if (step === "finish") finishSteps();
    else if (Number(step) > 0) { activeTour.value = { ...activeTour.value!, phase: "step" }; await enter(Number(step) - 1); }
  }
}

// `&click=<anchor>,<anchor>` presses those controls first (New sweep…, say), and
// `&set=<anchor>:<value>;<anchor>:<value>` fills fields as a user would, for frames of a step
// half done. Both run before the walkthrough starts.
export async function prepare(q: URLSearchParams) {
  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
  for (const a of (q.get("click") ?? "").split(",").filter(Boolean)) {
    document.querySelector<HTMLElement>(`[data-tour="${CSS.escape(a)}"]`)?.click();
    await wait(150);
  }
  for (const pair of (q.get("set") ?? "").split(";").filter(Boolean)) {
    const [a, v] = [pair.slice(0, pair.indexOf(":")), pair.slice(pair.indexOf(":") + 1)];
    const el = document.querySelector<HTMLElement>(`[data-tour="${CSS.escape(a)}"]`);
    const f = (el?.matches("input, select, textarea") ? el : el?.querySelector("input, select, textarea")) as HTMLInputElement | null;
    if (!f) continue;
    const proto = f instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(f, v);
    f.dispatchEvent(new Event("input", { bubbles: true }));
    f.dispatchEvent(new Event("change", { bubbles: true }));
    await wait(50);
  }
}
