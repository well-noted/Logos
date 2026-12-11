// The Era view in the three moments, both hosts, for looking at in a browser. Build with
// `node dev/eraview-harness/build.mjs <folder>`, serve the folder (or open its index.html), then use the links at the top or
// `?moment=a|b|c&host=picker|land&theme=light|dark|hc-light|hc-dark&w=phone&dl=live|cut2|cut3|offline&added=1`.
//   a: a new place with catalog rows only (picker, step 3). b: the same place after Build fetched elevation and rain.
//   c: the Dust Bowl folder with its two era sets (`set=land-1935-weather-2017` starts on the second).
//   `era=2000` starts the thumb there; `standin=wind:layer:wind@1935` starts with a stand-in choice.
// Plain fixtures only (dev/app-harness/datastep-fixtures.ts): never shown in the app. The map is a placeholder: the host draws it.

import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "../../src/styles.css";
import "./harness.css";
import { render } from "preact";
import { useState } from "preact/hooks";
import { applyTheme, resolveTheme } from "../../src/themes";
import { EraView, defaultSelection, offersFor, setStandIn, type DataHost, type DataSelection, type DownloadMode, type EraPressEvent, type WorldInfoWide } from "../../src/datastep";
import { DUSTBOWL_WORLD, FETCHED_WORLD, PENAGUILA } from "../app-harness/datastep-fixtures";

const q = new URLSearchParams(location.search);
const TODAY = 2026;
const theme = q.get("theme") ?? "light";
applyTheme(resolveTheme(theme, []), 13, 13);
const phone = q.get("w") === "phone";
const moment = (q.get("moment") ?? "a") as "a" | "b" | "c";
const host: DataHost = (q.get("host") as DataHost) ?? (moment === "a" ? "picker" : "land");
const mode = (q.get("dl") ?? "live") as DownloadMode;
const MORTON = { west: -102.05, south: 37.0, east: -101.55, north: 37.39 };
const area = moment === "c" ? MORTON : PENAGUILA;
const offers = offersFor(area, mode);
const startWorld: WorldInfoWide | null = moment === "c" ? { ...DUSTBOWL_WORLD, eraSet: q.get("set") ?? DUSTBOWL_WORLD.eraSet } : moment === "b" ? FETCHED_WORLD : null;
const PLACE = moment === "c"
  ? "Morton County, Kansas, in the 1930s · 22 layers · era set as the model runs it"
  : "Penàguila valley, Alicante, Spain · 36 × 27 km · 75 m patches · 480 × 360 = 172,800 patches";

function Links() {
  const link = (m: string, h: string, extra = "") => `?moment=${m}&host=${h}&theme=${theme}${phone ? "&w=phone" : ""}${mode !== "live" ? `&dl=${mode}` : ""}${extra}`;
  const keep = (k: string, v: string | null) => { const u = new URLSearchParams(location.search); if (v === null) u.delete(k); else u.set(k, v); return `?${u}`; };
  return (
    <nav class="hx-nav" aria-label="Harness pages">
      <b>Era view harness</b>
      <a href={link("a", "picker")}>a: new place (picker)</a>
      <a href={link("a", "land")}>a: new place (Landscape)</a>
      <a href={link("b", "land")}>b: after Build</a>
      <a href={link("c", "land")}>c: Dust Bowl</a>
      <a href={link("c", "land", "&set=land-1935-weather-2017")}>c: weather 2017 set</a>
      <a href={link("a", "picker", "&added=1")}>a + a file of yours</a>
      <a href={link("a", "picker", "&era=1950")}>a at 1950 (nearest)</a>
      <a href={link("c", "land", "&era=2000&standin=wind:layer:wind@1935")}>c: a stand-in chosen</a>
      <span class="sep" />
      {["light", "dark", "hc-light", "hc-dark"].map((t) => <a key={t} href={keep("theme", t)} aria-current={t === theme}>{t}</a>)}
      <a href={keep("w", phone ? null : "phone")}>{phone ? "desktop" : "phone"}</a>
      {["live", "cut2", "cut3", "offline"].map((d) => <a key={d} href={keep("dl", d === "live" ? null : d)} aria-current={d === mode}>{d}</a>)}
    </nav>
  );
}

function FakeSwitch() {
  return <span class="hx-switch" role="group" aria-label="Show the data"><span>Show:</span><a aria-current="true">By era</a><a>By source</a></span>;
}

function App() {
  const [world, setWorld] = useState<WorldInfoWide | null>(startWorld);
  const [sel, setSel] = useState<DataSelection>(() => {
    const s = defaultSelection("eras", { state: startWorld, offers, today: TODAY });
    if (q.get("added")) s.added = [{ name: "turney-canals-1929.asc", kind: "Canals, traced", variable: "canal", era: 1929, short: "1929 canals (yours)", source: "Traced from Turney (1929)", license: "Your own tracing", attested: true }];
    if (q.get("era")) s.era = Number(q.get("era"));
    // `standin=wind:layer:wind@1935`: a stand-in choice already made.
    const si = q.get("standin");
    if (si && si.includes(":")) return setStandIn(s, si.slice(0, si.indexOf(":")), si.slice(si.indexOf(":") + 1));
    return s;
  });
  const [log, setLog] = useState<string[]>([]);
  const note = (t: string) => setLog((l) => [t, ...l].slice(0, 4));
  const onPress = (e: EraPressEvent) => {
    if (e.host === "picker") note(`Next: Build → step 4 with: ${e.plan.button}. ${e.plan.line}`);
    else note(`Get pressed (would download now, one undoable change): ${e.press.label}`);
  };
  const onSetEraSet = async (name: string) => {
    await new Promise((r) => setTimeout(r, 150));
    setWorld((w) => (w ? { ...w, eraSet: name } : w));
  };
  return (
    <div class={`hx ${phone ? "phone" : ""}`}>
      <Links />
      {host === "picker" ? (
        <div class="hx-steps" aria-label="Step 3 of 4">
          <span class="done">✓ Where</span><span class="bar" /><span class="done">✓ Detail</span><span class="bar" /><span class="on">3 Data</span><span class="bar" /><span>4 Build</span>
        </div>
      ) : null}
      <div class={`hx-host ${host}`}>
        <div class="hx-map" aria-hidden="true">Map (the host draws it)<br /><span>previewing {sel.era >= TODAY ? "Today" : sel.era}</span></div>
        <div class="hx-card">
          <EraView
            host={host} worldInfo={world} offers={offers} mode={mode} area={area} selection={sel} onSelectionChange={setSel} onPress={onPress}
            onSetEraSet={world ? onSetEraSet : undefined}
            onAddMine={() => note("Add mine… (F10 builds the dialog)")}
            onRetry={() => note("Try again: still offline (harness)")}
            onBack={() => note("Back to step 2, Detail")}
            onClose={() => note("Close the data panel")}
            switchSlot={<FakeSwitch />} placeLine={PLACE} today={TODAY}
          />
          {log.length ? <div class="hx-log" aria-live="polite">{log.map((l, i) => <div key={i}>{l}</div>)}</div> : null}
        </div>
      </div>
    </div>
  );
}

render(<App />, document.getElementById("app")!);
