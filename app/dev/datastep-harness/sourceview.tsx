// The Source view on one page: the three moments (a new place, after the fetch, the Dust Bowl folder) in both hosts.
// Build with `node dev/datastep-harness/build-sourceview.mjs <folder>`, serve the folder, open
//   ?moment=a|b|c  &host=picker|land  &mode=live|cut2|cut3|offline  &theme=light|dark|hc-light|hc-dark  &w=phone
//   &tick=glo30,chirps3 (start with these ticked)  &era=1950 (the era carried from the host)  &file=1 (a pending file of yours, picker)  &open=terms (open the terms sheet)  &features=noterms,nowindow
// With no moment the page shows all six side by side. Plain fixtures only (dev/app-harness/datastep-fixtures.ts).

import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "../../src/styles.css";
import "../../src/datastep/datastep.css";
import { render } from "preact";
import { useState } from "preact/hooks";
import { applyTheme, resolveTheme } from "../../src/themes";
import { defaultSelection, offersFor, toggleOffer, type DataHost, type DataSelection, type DownloadMode, type WorldInfoWide } from "../../src/datastep";
import { SourceView } from "../../src/datastep/SourceView";
import type { SourcePress } from "../../src/datastep/sourceviewlogic";
import { DUSTBOWL_WORLD, FETCHED_WORLD, PENAGUILA } from "../app-harness/datastep-fixtures";

const q = new URLSearchParams(location.search);
const TODAY = 2026;
applyTheme(resolveTheme(q.get("theme") ?? "light", []), 13, 13);
if (q.get("w") === "phone") { document.documentElement.style.maxWidth = "390px"; document.documentElement.style.margin = "0"; }
const MODE = (q.get("mode") ?? "live") as DownloadMode;
const features = { terms: !(q.get("features") ?? "").includes("noterms"), window: !(q.get("features") ?? "").includes("nowindow") };

interface Moment { id: string; label: string; state: WorldInfoWide | null; area: typeof PENAGUILA | null; subtitle: string }
const MOMENTS: Moment[] = [
  { id: "a", label: "(a) A new place, catalog rows only", state: null, area: PENAGUILA, subtitle: "Penàguila valley, Alicante, Spain · 36 × 27 km · 75 m patches · 480 × 360 = 172,800 patches" },
  { id: "b", label: "(b) After the fetch: elevation and rain are in the folder", state: FETCHED_WORLD, area: PENAGUILA, subtitle: "Penàguila valley · 75 m patches · 480 × 360" },
  { id: "c", label: "(c) The Dust Bowl folder, two era sets", state: DUSTBOWL_WORLD, area: null, subtitle: "Morton County, Kansas, in the 1930s · 48 × 48 patches · quarter-quarter sections, 402 m" },
];

// Stand-in for the ViewSwitch: the host mounts the real one here.
const SwitchStandIn = () => (
  <span class="ds-chip" style={{ cursor: "default" }} aria-label="Show: By era or By source (stand-in for the host's switch)">Show: By era · <b>By source</b></span>
);

function Card(p: { m: Moment; host: DataHost }) {
  const offers = offersFor(p.m.area, MODE);
  const [sel, setSel] = useState<DataSelection>(() => {
    let s = defaultSelection("sources", { state: p.m.state, offers, today: TODAY });
    for (const id of (q.get("tick") ?? "").split(",").filter(Boolean)) s = toggleOffer(s, id, offers, true);
    if (q.get("era")) s = { ...s, era: Number(q.get("era")) };
    if (q.get("file") && p.host === "picker") s = { ...s, added: [{ name: "gauge.csv", kind: "rain", variable: "rain-gauge", era: 1985, short: "gauge 1985", source: "Our school's rain gauge, 1985 to 2022", license: "Mine, share freely", attested: true }] };
    return s;
  });
  const [log, setLog] = useState<string>("");
  const onPress = (e: SourcePress) => setLog(`${e.kind}: ${e.request.fetch.map((f) => f.id).join(", ") || "nothing to get"}${e.plan ? ` · button "${e.plan.button}"` : ""} · ${e.authorizations.length} authorization(s)`);
  return (
    <div class={`frame ${p.host}`}>
      <div class="cap">{p.m.label} · {p.host === "picker" ? "New place page, step 3 Data" : "Landscape tab, Data panel"}{MODE !== "live" ? ` · ${MODE}` : ""}</div>
      <div class="card">
        {p.host === "picker" ? (
          <div class="hsteps" aria-hidden="true">Where ✓ · Detail ✓ · <b>3 Data</b> · 4 Build</div>
        ) : null}
        <SourceView
          host={p.host} worldInfo={p.m.state} area={p.m.area} mode={MODE} selection={sel} onSelectionChange={setSel} onPress={onPress}
          onAddMine={() => setLog("Add mine… (F10 builds the dialog)")} onBack={p.host === "picker" ? () => setLog("Back to step 2, Detail") : undefined}
          onClose={p.host === "land" ? () => setLog("Closed the panel") : undefined} onRetry={() => setLog("Try again")}
          switchSlot={<SwitchStandIn />} subtitle={p.m.subtitle} features={features} today={TODAY}
        />
        {log ? <div class="log" role="status">Host got: {log}</div> : null}
      </div>
    </div>
  );
}

function Page() {
  const moment = q.get("moment");
  const host = q.get("host") as DataHost | null;
  const ms = MOMENTS.filter((m) => !moment || m.id === moment);
  const hosts: DataHost[] = host ? [host] : ["picker", "land"];
  return (
    <div class="page">
      <style>{`
        .page { padding: 12px; background: var(--bg); color: var(--text); font-family: var(--font); font-size: 13px; }
        .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(560px, 1fr)); gap: 18px 14px; align-items: start; }
        .frame .cap { font-size: 12px; color: var(--text-muted); margin: 0 0 4px; }
        .frame .card { border: 1px solid var(--border); border-radius: 8px; background: var(--bg-panel); padding: 12px 14px; }
        .frame .hsteps { font-size: 12px; color: var(--text-muted); margin-bottom: 6px; }
        .frame .log { margin-top: 8px; padding: 6px 8px; border: 1px dashed var(--control-border); border-radius: 4px; font-size: 12px; color: var(--text-muted); }
        html[style*="max-width"] .grid { grid-template-columns: 1fr; }
        html[style*="max-width"] .page { padding: 6px; }
        html[style*="max-width"] .frame .card { padding: 8px 8px; }
      `}</style>
      <div class="grid">
        {ms.flatMap((m) => hosts.map((h) => <Card key={`${m.id}-${h}`} m={m} host={h} />))}
      </div>
    </div>
  );
}

render(<Page />, document.getElementById("app")!);
