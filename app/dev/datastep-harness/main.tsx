// The data panel's shared parts, every state on one page, for looking at in a browser. Build with
// `node dev/datastep-harness/build.mjs <folder>`, serve the folder, open `?theme=light|dark|hc-light|hc-dark` and `&w=phone`.
// Plain fixtures only (dev/app-harness/datastep-fixtures.ts): never shown in the app.

import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "../../src/styles.css";
import "../../src/datastep/datastep.css";
import { render } from "preact";
import { useState } from "preact/hooks";
import { applyTheme, resolveTheme } from "../../src/themes";
import {
  BandBar, BasisChip, Chip, ConfidenceRibbon, CoverageRibbon, Grayed, GrayedButton, LaterTag, LayerCardSheet, LicenseChip, PrecisionMeter, ProgressMeter,
  RibbonText, Tag, axisFor, barFor, eraChips, formatYear, layerCardForLayer, layerCardForOffer, offersFor, stopsFor, NOT_CHECKED,
  type LayerCardData,
} from "../../src/datastep";
import { BASIS } from "../../src/datastep/logic";
import type { BasisId } from "../../src/datastep/types";
import { RUNS_WELL_MAX, SLOW_MAX } from "../../src/newplace/placelogic";
import { DUSTBOWL_WORLD, PENAGUILA } from "../app-harness/datastep-fixtures";

const q = new URLSearchParams(location.search);
const TODAY = 2026;
applyTheme(resolveTheme(q.get("theme") ?? "light", []), 13, 13);
if (q.get("w") === "phone") { document.documentElement.style.maxWidth = "390px"; document.documentElement.style.margin = "0"; }

const offers = offersFor(PENAGUILA, "live");
const dustStops = stopsFor({ state: DUSTBOWL_WORLD, offers: [], today: TODAY });
const dustAxis = axisFor({ stops: dustStops, today: TODAY }).axis;
const newStops = stopsFor({ state: null, offers, today: TODAY });
const newAxis = axisFor({ stops: newStops, today: TODAY }).axis;
const fmt = (y: number) => formatYear(y, TODAY);
const glo = offers.find((o) => o.id === "glo30")!;
const wind = DUSTBOWL_WORLD.layers.find((l) => l.name === "wind")!;
const relief = DUSTBOWL_WORLD.layers.find((l) => l.name === "relief")!;
const census = DUSTBOWL_WORLD.layers.find((l) => l.name === "census")!;

const PATCH_BANDS = [
  { from: 1_000, to: RUNS_WELL_MAX, label: "Runs well in NetLogo", tone: "high" as const },
  { from: RUNS_WELL_MAX, to: SLOW_MAX, label: "Slow in NetLogo", tone: "mid" as const },
  { from: SLOW_MAX, to: 4_000_000, label: "Too many patches", tone: "low" as const },
];
const logScale = (v: number) => Math.log(v / 1_000) / Math.log(4_000);

const Cell = (p: { label: string; children: any }) => <div class="cell"><div class="lab">{p.label}</div><div>{p.children}</div></div>;

// `?card=wind` or `?card=v2` opens a layer card on load, for still frames.
const initialCard = (): LayerCardData | null => {
  const c = q.get("card");
  if (c === "wind") return layerCardForLayer(wind, { ...DUSTBOWL_WORLD, eraSet: "land-1935-weather-2017" }, 2017, TODAY);
  if (c === "v2") return layerCardForOffer(offers.find((o) => o.id === "chirps2")!, { era: TODAY, held: false, years: { from: 1981, to: 2024 }, today: TODAY });
  return null;
};

function Demo() {
  const [pressed, setPressed] = useState(false);
  const [menu, setMenu] = useState(false);
  const [card, setCard] = useState<LayerCardData | null>(initialCard());
  const chips = eraChips(newStops, null, TODAY);
  const dchips = eraChips(dustStops, DUSTBOWL_WORLD, TODAY);
  return (
    <div class="ds-demo">
      <h1>Data panel: shared parts</h1>
      <div class="muted">Theme: {q.get("theme") ?? "light"}. Parts only; the Era view and Source view are built from these.</div>

      <h2>BandBar: confidence (good end on the right), recorded scores only</h2>
      <Cell label="0.95 relief"><BandBar value={0.95} label="Relief confidence" labels caption={barFor(0.95, { recordedFor: 1935, today: TODAY }).caption} /></Cell>
      <Cell label="0.69 wind"><BandBar value={0.69} label="Wind confidence" labels caption={barFor(0.69, { recordedFor: 1935, today: TODAY }).caption} /></Cell>
      <Cell label="0.30 (below the low edge)"><BandBar value={0.3} label="Example confidence" labels caption="0.30 Mostly a stand-in" /></Cell>
      <Cell label="No score recorded (folder)"><BandBar value={null} label="Census confidence" caption={barFor(null).caption} /></Cell>
      <Cell label="No score yet (catalog)"><BandBar value={null} label="Confidence" caption={barFor(null, { missing: "catalog" }).caption} /></Cell>
      <Cell label="Scores for new data (fetched)"><BandBar value={null} label="Confidence" caption={barFor(null, { missing: "fetched" }).caption} /></Cell>

      <h2>BandBar: the picker's patch gauge (good end on the left, log scale)</h2>
      <Cell label="43,000 patches"><BandBar value={43_000} min={1_000} max={4_000_000} bands={PATCH_BANDS} scale={logScale} labels label="Patch count" format={(v) => `${v.toLocaleString("en-US")} patches`} /></Cell>
      <Cell label="480 x 360 = 172,800"><BandBar value={172_800} min={1_000} max={4_000_000} bands={PATCH_BANDS} scale={logScale} labels label="Patch count" format={(v) => `${v.toLocaleString("en-US")} patches`} /></Cell>
      <Cell label="2,000,000 (too many)"><BandBar value={2_000_000} min={1_000} max={4_000_000} bands={PATCH_BANDS} scale={logScale} labels label="Patch count" format={(v) => `${v.toLocaleString("en-US")} patches`} /></Cell>

      <h2>Chips</h2>
      <Cell label="Basis chips (words and a glyph)">
        <div class="wrap" style={{ gap: "14px" }}>{(Object.keys(BASIS) as BasisId[]).map((b) => <BasisChip key={b} basis={b} />)}</div>
      </Cell>
      <Cell label="With words after"><div class="wrap" style={{ gap: "14px" }}>
        <BasisChip basis="observed" extra="measured 2011–2015" />
        <BasisChip basis="standin" extra="today's data, shown as it is (measured 2011–2015)" />
        <BasisChip basis="none" extra="nothing for 1935" />
      </div></Cell>
      <Cell label="Era chips: new place"><div class="wrap">
        {chips.quick.map((c) => <Chip key={c.id} label={c.label} disabled={!c.enabled} reason={c.reason} />)}
        <Chip label="My eras ▾" menu expanded={menu} onClick={() => setMenu(!menu)} />
        {chips.grayed.map((g) => <Grayed key={g.id} inline what={g.what}><span class="ds-chip">{g.label}</span></Grayed>)}
      </div></Cell>
      <Cell label="Era chips: Dust Bowl (Earliest map live, a toggle)"><div class="wrap">
        {dchips.quick.map((c) => <Chip key={c.id} label={c.label} disabled={!c.enabled} reason={c.reason} pressed={c.id === "today" ? pressed : undefined} onClick={() => setPressed(!pressed)} />)}
        <Chip label="My eras ▾" menu />
      </div></Cell>
      <Cell label="License chip, tag"><div class="wrap"><LicenseChip text="Public domain and CC BY 4.0" /><LicenseChip text="Free, with credit" /><Tag>group: weather</Tag><Tag>not used by this model</Tag><Tag>in the folder</Tag></div></Cell>

      <h2>Ribbons</h2>
      <Cell label="Confidence ribbon, wind (two recorded variants: 1935, 2017)">
        <ConfidenceRibbon layer={wind} baseEra={1935} axis={dustAxis} now={1935} label="Wind" format={fmt} />
        <RibbonText left="held: 1935, 2017" right="steps between recorded variants" />
      </Cell>
      <Cell label="Confidence ribbon, relief (recorded once, 1935)">
        <ConfidenceRibbon layer={relief} baseEra={1935} axis={dustAxis} now={2017} label="Relief" format={fmt} />
        <RibbonText left="one recorded variant (1935)" />
      </Cell>
      <Cell label="No recorded score (census): no colored step, only the notch">
        <ConfidenceRibbon layer={census} baseEra={1935} axis={dustAxis} now={1935} label="Census" format={fmt} />
      </Cell>
      <Cell label="Coverage ribbon, elevation (observed from 2011; hatched before)">
        <CoverageRibbon axis={newAxis} segments={[[2011, TODAY]]} ticks={[2013]} now={TODAY} label="Elevation: observed from 2011, a stand-in before" />
        <RibbonText left="observed from 2011" right="hatched: a stand-in" />
      </Cell>
      <Cell label="Coverage ribbon, rain (its own years, not the slider)">
        <CoverageRibbon axis={newAxis} segments={[[1981, 2025]]} now={TODAY} label="Rain: 1981 to 2025" />
        <RibbonText left="1981–2025" right="its own years; not the slider" />
      </Cell>

      <h2>Grayed (B.8)</h2>
      <Cell label="Grayed button with the later label"><GrayedButton label="Get the whole slider" what="an era pack that keeps sliding live offline" /></Cell>
      <Cell label="Grayed row: not yet checked"><Grayed what="mean wind; its terms have not been read on its own site"><div>Global Wind Atlas 3 → <code>wind</code> · 250 m · terms not read <LaterTag words={NOT_CHECKED} /></div></Grayed></Cell>
      <Cell label="Grayed row: coming later"><Grayed what="land cover from the 2020 and 2021 editions" tag><div>ESA WorldCover → <code>land-cover</code> · 10 m · CC BY 4.0</div></Grayed></Cell>

      <h2>Meters</h2>
      <Cell label="Progress: 20.3 of 32.7 MB"><ProgressMeter label="Height of the land" value={20.3} max={32.7} text="20.3 of 32.7 MB" /></Cell>
      <Cell label="Progress: 12 of 45 years"><ProgressMeter label="Rain, year by year" value={12} max={45} text="12 of 45 years" /></Cell>
      <Cell label="Indeterminate (the server asked for a pause)"><ProgressMeter label="Rain, year by year" text="waiting for the server" /></Cell>
      <Cell label="Precision rows (not computed yet)"><PrecisionMeter label="Where" caption="precision against the patch size" /></Cell>

      <h2>Layer card sheet</h2>
      <div class="wrap">
        <button type="button" class="ds-btn" onClick={() => setCard(layerCardForLayer(wind, { ...DUSTBOWL_WORLD, eraSet: "land-1935-weather-2017" }, 2017, TODAY))}>Open: wind (folder, with variants)</button>
        <button type="button" class="ds-btn" onClick={() => setCard(layerCardForLayer(census, DUSTBOWL_WORLD, 1935, TODAY))}>Open: census (no score)</button>
        <button type="button" class="ds-btn" onClick={() => setCard(layerCardForOffer(offers.find((o) => o.id === "chirps2")!, { era: TODAY, held: false, years: { from: 1981, to: 2024 }, today: TODAY }))}>Open: CHIRPS v2 (catalog)</button>
        <button type="button" class="ds-btn" onClick={() => setCard(layerCardForOffer(glo, { era: 1935, held: false, today: TODAY }))}>Open: elevation at 1935 (stand-in)</button>
      </div>
      {card ? <LayerCardSheet card={card} onClose={() => setCard(null)} onAddMine={() => setCard(null)} /> : null}
    </div>
  );
}

render(<Demo />, document.getElementById("app")!);
