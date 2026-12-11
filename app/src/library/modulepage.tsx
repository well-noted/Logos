// A module's page in the Module Library: what it is for, how it works (with math and a small example),
// what it assumes, where it comes from, who uses it, and the way to add it to a model. Read-only: the
// panels (Agent behavior, Environmental modules) stay the place that configures and applies.

import { useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import type { Library, LibModule, Param } from "./data";
import { citeChips, equationInCode, JANSSEN_CASES, janssenSeries, texFor, toblerSeconds, toblerSpeed } from "./logic";
import { Formulas, Inline, Tex } from "./math";
import { ASSUME_TEX, DESC_TEX, HOLDS_TEX, INPUT_SYM, METHOD_TEX, OUT_TEX, PARAM_SRC_TEX, PARAM_SYM, PARAM_UNIT, TEX, FLUX_TEX, UNIT_TEX } from "./tex";
import { addToModel } from "./open";
import { addContinuousTime } from "../export/exportmodel";
import { openEquation } from "../equation/open";
import { openLandData } from "../datastep/landstate";
import { model, newModel, openModelDialog } from "../state";

/** What the page needs from the shell: links, and what the open model uses. */
export interface PageEnv {
  lib: Library;
  /** Module id -> the breed or process it is used for, in the open model. */
  inModel: ReadonlyMap<string, string>;
  go: (route: { v: "home" } | { v: "cat"; cat: LibModule["cat"] } | { v: "module"; id: string }) => void;
}

export const Link = ({ onGo, children, class: cls }: { onGo: () => void; children: ComponentChildren; class?: string }) => (
  <a href="#module-library" class={cls} onClick={(e) => { e.preventDefault(); onGo(); }}>{children}</a>
);

export function CiteChips({ m }: { m: LibModule }) {
  const c = citeChips(m);
  return <>{c.cite && <span class="ml-chip cite">{c.cite}</span>}{c.warn && <span class="ml-chip warn" title={c.title}>{c.warn}</span>}</>;
}

export function UseChips({ m, env }: { m: LibModule; env: PageEnv }) {
  const where = env.inModel.get(m.id);
  return (
    <>
      {where !== undefined && <span class="ml-chip inmodel">In this model{where ? `: ${where}` : ""}</span>}
      {m.usedBy.length > 0 && <span class="ml-chip">Used in {m.usedBy.length} showcase model{m.usedBy.length > 1 ? "s" : ""}</span>}
    </>
  );
}

/** A module card: the whole card opens the page. */
export function ModuleCard({ m, env }: { m: LibModule; env: PageEnv }) {
  return (
    <button class="ml-card" onClick={() => env.go({ v: "module", id: m.id })} data-module={m.id}>
      <b>{m.name}</b>
      <span>{m.purpose}</span>
      {m.useWhen && <span class="u"><em>Use this when</em> {m.useWhen}</span>}
      <span class="foot"><CiteChips m={m} /><UseChips m={m} env={env} /></span>
    </button>
  );
}

// ---- parts of a page ---------------------------------------------------------------------------

function Section({ id, title, children }: { id: string; title: string; children: ComponentChildren }) {
  return <><h2 id={`ml-${id}`}>{title}</h2>{children}</>;
}

const Catalog = ({ from, children }: { from: string; children: ComponentChildren }) => <div class="ml-catalog"><span class="from">{from}</span>{children}</div>;

function ParamTable({ lib, params, withSource }: { lib: Library; params: Param[] | undefined; withSource: boolean }) {
  if (!params?.length) return <p class="muted">No parameters of its own.</p>;
  return (
    <table class="ml-t">
      <thead><tr><th>Slider</th><th>Symbol</th><th>Range</th><th>Default</th><th>Unit</th><th>Where the default comes from</th></tr></thead>
      <tbody>{params.map((p) => (
        <tr>
          <td><code>{p[0]}</code></td>
          <td>{PARAM_SYM[p[0]] && <Tex src={PARAM_SYM[p[0]]} />}</td>
          <td class="num">{p[1]} to {p[2]}</td>
          <td class="num">{p[3]}</td>
          <td>{PARAM_UNIT[p[0]] && <Tex src={PARAM_UNIT[p[0]]} />}</td>
          <td>{withSource && p[5] ? <Inline tex={texFor(p[5], lib.paramSources[p[0]], PARAM_SRC_TEX[p[0]])} plain={p[5]} /> : <span class="ml-chip warn">Not recorded</span>}</td>
        </tr>
      ))}</tbody>
    </table>
  );
}

function RefBox({ m }: { m: LibModule }) {
  const status = m.refStatus === "full" ? <span class="ml-chip ok">Full citation</span> : m.refStatus === "partial" ? <span class="ml-chip warn">Incomplete</span> : <span class="ml-chip warn">No citation recorded</span>;
  return (
    <>
      <div class="ml-refbox">
        {m.ref ? <div>{m.ref}</div> : m.cite ? <div>{m.cite}</div> : <div class="muted">No citation recorded.</div>}
        <div class="status">{status} {m.refNote}</div>
      </div>
      <h3>Readings and links</h3>
      <p class="muted">No readings or links are recorded in the catalog for this module.</p>
    </>
  );
}

function UsedBlock({ m, lib }: { m: LibModule; lib: Library }) {
  if (!m.usedBy.length) {
    return (
      <>
        <p class="muted">No showcase model uses this module yet.</p>
        {m.cat === "environment" && <p class="small">Worked example in the library's notes: a copy of the Dust Bowl model, outside the repository (<code>docs/ecology-process-library.md</code>:199).</p>}
      </>
    );
  }
  return (
    <>
      <ul>{m.usedBy.map((s) => <li>{lib.showcases[s]?.title ?? s} <span class="muted small">({lib.showcases[s]?.folder})</span></li>)}</ul>
      {m.usedNote && <p class="small muted">{m.usedNote}</p>}
    </>
  );
}

function Holds({ m, lib }: { m: LibModule; lib: Library }) {
  const h = lib.holds[m.holds ?? ""];
  if (!h) return null;
  return (
    <Section id="holds" title="What always holds">
      <Catalog from="Stated in the project's list of verified equations, as worth proving; not yet machine-checked"><Inline tex={HOLDS_TEX[m.holds ?? ""]} plain={h} /></Catalog>
    </Section>
  );
}

// ---- the small examples ------------------------------------------------------------------------

function Range({ label, value, min, max, step, onInput, show }: { label: ComponentChildren; value: number; min: number; max: number; step: number; onInput: (v: number) => void; show: string }) {
  return (
    <label>{label} <input type="range" min={min} max={max} step={step} value={value} onInput={(e) => onInput(Number((e.target as HTMLInputElement).value))} /> <b>{show}</b></label>
  );
}

function LogitExample() {
  const [beta, setBeta] = useState(1);
  const e1 = Math.exp(beta * 1), e2 = Math.exp(beta * 0.5), p1 = e1 / (e1 + e2), p2 = 1 - p1;
  const pct = (p: number) => `${(p * 100).toFixed(1)}%`;
  return (
    <div class="ml-example" data-example="logit">
      <p class="small muted" style="margin-top:0">Two options with the utilities the catalog uses as its example (cooperate 1.0, defect 0.5). Move beta to see choices turn from chance to near certainty.</p>
      <div class="ctl"><Range label={<Tex src={String.raw`\beta`} />} value={beta} min={0} max={10} step={0.1} onInput={setBeta} show={beta.toFixed(1)} /><span class="small muted">default 1, range 0 to 10 (the catalog's slider)</span></div>
      <div class="ml-bar"><span>cooperate</span><div><div class="fill" style={{ width: pct(p1) }} /></div><b>{pct(p1)}</b></div>
      <div class="ml-bar"><span>defect</span><div><div class="fill b" style={{ width: pct(p2) }} /></div><b>{pct(p2)}</b></div>
      <p class="small">{beta === 0 ? "At beta 0 the utilities do not matter: each option is chosen half the time." : `At beta ${beta.toFixed(1)}, an agent picks cooperate ${pct(p1)} of the time, though cooperate pays only 0.5 more.`}</p>
    </div>
  );
}

function JanssenExample({ mine }: { mine: number }) {
  const [r0, setR0] = useState(20);
  const [use, setUse] = useState(0);
  const Y = 150, W = 640, H = 230, x0 = 40, y0 = 10, w = W - 60, h = H - 52;
  const X = (t: number) => x0 + (t / Y) * w, Yp = (r: number) => y0 + h - (r / 100) * h;
  const cols = ["var(--ml-s1)", "var(--ml-s2)", "var(--ml-s3)"];
  const series = JANSSEN_CASES.map(([g, gr]) => janssenSeries(r0, use, g, gr));
  const names = ["reversible", "hysteresis", "irreversible"];
  return (
    <>
      <p class="small muted">The formula above for each of the three cases (<Tex src={String.raw`\gamma`} /> and <Tex src={String.raw`g_r`} /> from <code>ecology.rs</code>:725-727), <Tex src={String.raw`\eta = 0.5`} /> a year per household (Table 2). Yearly steps, capacity <Tex src="C = 100" />.</p>
      <div class="ml-example" data-example="janssen">
        <div class="ctl">
          <Range label="Soil at the start" value={r0} min={1} max={100} step={1} onInput={setR0} show={`${r0} of 100`} />
          <Range label="Use (households)" value={use} min={0} max={4} step={0.25} onInput={setUse} show={String(use)} />
        </div>
        <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label="Soil level over 150 years for the three cases">
          {[0, 25, 50, 75, 100].map((v) => <><line x1={x0} x2={x0 + w} y1={Yp(v)} y2={Yp(v)} stroke="var(--border)" /><text x={x0 - 6} y={Yp(v) + 4} text-anchor="end">{v}</text></>)}
          {[0, 25, 50, 75, 100, 125, 150].map((t) => <text x={X(t)} y={y0 + h + 16} text-anchor="middle">{t}</text>)}
          <text x={x0 + w} y={y0 + h + 30} text-anchor="end">years</text>
          {series.map((s, i) => <polyline fill="none" stroke={cols[i]} stroke-width={JANSSEN_CASES[i][0] === mine ? 3.5 : 1.6} points={s.map((r, t) => `${X(t).toFixed(1)},${Yp(r).toFixed(1)}`).join(" ")} />)}
        </svg>
        <div class="ml-legend">
          <span><i style="background:var(--ml-s1)" />reversible (<Tex src={String.raw`\gamma = 0`} />)</span>
          <span><i style="background:var(--ml-s2)" />hysteresis (<Tex src={String.raw`\gamma = 1`} />)</span>
          <span><i style="background:var(--ml-s3)" />irreversible (<Tex src={String.raw`\gamma = 2`} />)</span>
          <span class="muted">thick line: this module</span>
        </div>
        <p class="small">After {Y} years: {series.map((s, i) => `${names[i]} ${s[Y].toFixed(1)}`).join(", ")} (of 100).{use > 2.5 ? " Use is above 2.5 households, so every case runs down." : ""}</p>
        <p class="small muted">Worked from the catalog's numbers: each case's largest yearly regrowth is 1.25 of 100, and each household takes 0.5 a year, so above 2.5 households the soil runs down in every case. Example numbers, not from any place.</p>
      </div>
    </>
  );
}

function ToblerExample() {
  const [s, setS] = useState(0.1);
  const W = 640, H = 200, x0 = 40, y0 = 10, w = W - 60, h = H - 52, S0 = -0.6, S1 = 0.6;
  const X = (q: number) => x0 + ((q - S0) / (S1 - S0)) * w, Yp = (k: number) => y0 + h - (k / 6) * h;
  const pts: string[] = [];
  for (let q = S0; q <= S1 + 1e-9; q += 0.01) pts.push(`${X(q).toFixed(1)},${Yp(toblerSpeed(q)).toFixed(1)}`);
  return (
    <>
      <p class="small muted">The formula above, with <Tex src="s" /> the step's slope, rise over length, negative downhill.</p>
      <div class="ml-example" data-example="tobler">
        <div class="ctl"><Range label={<>Slope <Tex src="s" /></>} value={s} min={-0.5} max={0.5} step={0.01} onInput={setS} show={`${s >= 0 ? "+" : ""}${s.toFixed(2)}`} /></div>
        <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label="Walking speed against slope">
          {[0, 2, 4, 6].map((k) => <><line x1={x0} x2={x0 + w} y1={Yp(k)} y2={Yp(k)} stroke="var(--border)" /><text x={x0 - 6} y={Yp(k) + 4} text-anchor="end">{k}</text></>)}
          {[-0.6, -0.4, -0.2, 0, 0.2, 0.4, 0.6].map((q) => <text x={X(q)} y={y0 + h + 16} text-anchor="middle">{q.toFixed(1)}</text>)}
          <text x={x0 + w} y={y0 + h + 30} text-anchor="end">slope (rise over length); km/h up the side</text>
          <polyline fill="none" stroke="var(--ml-s1)" stroke-width="2.5" points={pts.join(" ")} />
          <circle cx={X(s)} cy={Yp(toblerSpeed(s))} r="6" fill="var(--ml-s2)" />
          <circle cx={X(-s)} cy={Yp(toblerSpeed(-s))} r="5" fill="none" stroke="var(--ml-s2)" stroke-width="2" />
        </svg>
        <p class="small">At slope {s.toFixed(2)}: {toblerSpeed(s).toFixed(2)} km/h, {toblerSeconds(s).toFixed(0)} s per 100 m. The same ground the other way (slope {(-s).toFixed(2)}, open circle): {toblerSpeed(-s).toFixed(2)} km/h, {toblerSeconds(-s).toFixed(0)} s. Fastest is 6 km/h on a gentle descent of -0.05; level ground gives {toblerSpeed(0).toFixed(2)} km/h.</p>
      </div>
    </>
  );
}

function WindTable({ m, env }: { m: LibModule; env: PageEnv }) {
  return (
    <>
      <p class="small muted">From the library's notes (<code>docs/ecology-process-library.md</code>:199-259): a copy of the Dust Bowl model outside the repository, January 1930 to December 1939, 5 matched seeds per model (10 for the hand-written rules), means at the end. The figures rest on rough soil values and are not a calibration to the record.</p>
      <table class="ml-t">
        <thead><tr><th>Rules</th><th>Loss the model reports, <Tex src={String.raw`\mathrm{kg\,m^{-2}}`} /> a patch</th><th>Plowed land's topsoil</th><th>Families left (of 25)</th><th>Last yield, bu/acre</th></tr></thead>
        <tbody>{env.lib.windTable.map((r) => (
          <tr class={r[5] === m.id ? "me" : ""}>
            <td>{r[5] ? <Link onGo={() => env.go({ v: "module", id: r[5]! })}>{r[0]}</Link> : r[0]}</td>
            <td class="num">{r[1]}</td><td class="num">{r[2]}</td><td class="num">{r[3]}</td><td class="num">{r[4]}</td>
          </tr>
        ))}</tbody>
      </table>
    </>
  );
}

function Example({ m, env }: { m: LibModule; env: PageEnv }) {
  switch (m.example) {
    case "logit": return <LogitExample />;
    case "janssen": return <JanssenExample mine={m.janssen?.gamma ?? 0} />;
    case "tobler": return <ToblerExample />;
    case "windtable": return <WindTable m={m} env={env} />;
    default: return null;
  }
}

// ---- the add box -------------------------------------------------------------------------------

const ADD_ROWS: Record<string, { panel: string; step: string }> = {
  behavior: { panel: "Agent behavior", step: "Pick the breed and its options, preview the changes, then Apply." },
  ecology: { panel: "Environmental modules", step: "Map its inputs to your patch variables, preview, then Apply." },
};

function AddBox({ m, env }: { m: LibModule; env: PageEnv }) {
  const hasModel = !!model.value;
  const showcases = m.usedBy.map((s) => env.lib.showcases[s]?.title).filter(Boolean);
  if (m.panel === "code") {
    const q = env.lib.eqcode[m.id];
    const act = equationInCode(m.id, env.lib.eqcode);
    return (
      <div class="ml-box add">
        <h4>Use it in your code</h4>
        {act.tabId
          ? <>
              <p><button class="ml-btn primary" disabled={!hasModel} title={hasModel ? undefined : "Open a model first"} onClick={() => openEquation({ equation: act.tabId })}>Use in my code…</button></p>
              <p class="small">Adds it to the model's code as plain NetLogo, which NetLogo 7.0.4 and Logos run with the same numbers: choose what it reads, review the changes, then Apply as one undo step.</p>
            </>
          : <>
              <p><button class="ml-btn" disabled aria-disabled="true">Use in my code…</button></p>
              <p class="small">{act.reason}</p>
            </>}
        {q && <p class="small muted">{q.same.replace(/\$/g, "")}</p>}
      </div>
    );
  }
  if (!hasModel) {
    return (
      <div class="ml-box add">
        <h4>Add to this model</h4>
        <p class="small">Adding a module needs an open model.</p>
        <p><button class="ml-btn primary" onClick={() => void newModel()}>New model</button> <button class="ml-btn" onClick={() => openModelDialog()}>Open a model…</button></p>
        {showcases.length > 0 && <><p class="small">Or open a showcase model that uses it:</p><ul class="small" style="margin:0;padding-inline-start:18px">{showcases.map((t) => <li>{t}</li>)}</ul></>}
      </div>
    );
  }
  if (m.panel === "time") {
    return (
      <div class="ml-box add">
        <h4>Add to this model</h4>
        <p><button class="ml-btn primary" onClick={() => void addContinuousTime()}>Add continuous time</button></p>
        <p class="small">Adds it in one step: Logos writes <code>logos-time.nls</code> and includes it, as one undoable step (Edit › Undo model change).</p>
      </div>
    );
  }
  if (m.panel === "data") {
    return (
      <div class="ml-box add">
        <h4>Add to this model</h4>
        <p><button class="ml-btn primary" onClick={() => openLandData({ tick: m.id })}>Add to this model…</button></p>
        <p class="small">Opens the Landscape tab's Data panel, with this source ticked when the panel offers it; nothing is fetched until you press Get there.</p>
      </div>
    );
  }
  const row = ADD_ROWS[m.panel];
  const inOpen = env.inModel.has(m.id);
  return (
    <div class="ml-box add">
      <h4>Add to this model</h4>
      {inOpen && <p class="small"><span class="ml-chip inmodel">In this model{env.inModel.get(m.id) ? ` for ${env.inModel.get(m.id)}` : ""}</span> You can add it for another breed or change its settings.</p>}
      <p><button class="ml-btn primary" onClick={() => addToModel(m)}>Add to this model…</button></p>
      <ol class="small">
        <li>The {row.panel} panel opens with this module chosen.</li>
        <li>{row.step}</li>
      </ol>
      <p class="small muted">The module is written as plain NetLogo; the model still runs in NetLogo without Logos.</p>
    </div>
  );
}

// ---- the page ----------------------------------------------------------------------------------

export function ModulePage({ m, env }: { m: LibModule; env: PageEnv }) {
  const lib = env.lib;
  const cat = lib.categories.find((c) => c.id === m.cat)!;
  const group = cat.groups.find((g) => g.id === m.group);
  const toc: [string, string][] = [];
  const sec = (id: string, title: string, html: ComponentChildren) => { toc.push([id, title]); return <Section id={id} title={title}>{html}</Section>; };
  const texOf = TEX[m.id];
  const descTex = texFor(m.desc, m.snap.desc, DESC_TEX[m.id]);
  const holdsPart = () => { if (lib.holds[m.holds ?? ""]) toc.push(["holds", "What always holds"]); return <Holds m={m} lib={lib} />; };

  const parts: ComponentChildren[] = [];
  if (m.cat === "decisions" || m.cat === "environment" || m.cat === "time") {
    parts.push(sec("what", "What it is", <Catalog from={m.where === "live" ? "From the catalog" : "From the saved snapshot of the catalog"}><Inline tex={descTex} plain={m.desc ?? m.purpose} /></Catalog>));
  }
  if (m.cat === "decisions") {
    if (texOf) parts.push(sec("rule", "The rule, as Logos writes it", <Formulas entry={texOf} />));
    if (m.example) { toc.push(["example", "Try it"]); parts.push(<Section id="example" title="Try it"><Example m={m} env={env} /></Section>); }
    else if (m.group === "decide") parts.push(sec("example", "Try it", <p class="muted">No worked example yet for this module.</p>));
    if (m.group === "decide") {
      parts.push(sec("params", "Parameters", <><ParamTable lib={lib} params={m.params} withSource={false} /><p class="small muted">Sliders the module adds to the Interface. The catalog records no source for decision modules' defaults.</p></>));
      if (m.vars?.length) parts.push(sec("keeps", "What each agent keeps", <div class="ml-row">{m.vars.map((v) => <code class="ml-chip">{v}</code>)}</div>));
      if (m.reports?.length) parts.push(sec("reports", "What it reports", <><div class="ml-row">{m.reports.map((v) => <code class="ml-chip">{v}</code>)}</div><p class="small muted">&lt;breed&gt; and &lt;option&gt; become your breed's and options' names.</p></>));
      if (m.analyses?.length) parts.push(sec("look", "What to look at after a run", <><table class="ml-t"><thead><tr><th>Analysis</th><th>Why</th></tr></thead><tbody>{m.analyses.map((a) => <tr><td><code>{a[0]}</code></td><td>{a[1]}</td></tr>)}</tbody></table><p class="small muted">The analyses the catalog pairs with this module; they run in the model's notebook.</p></>));
    } else {
      parts.push(sec("params", "Parameters", <ParamTable lib={lib} params={m.params} withSource={false} />));
      if (m.code) parts.push(sec("peers", "Who counts as a peer", <><pre class="ml-code">{m.code}</pre><p class="small muted">The NetLogo expression the module uses for a breed's peers (shown for turtles).</p></>));
    }
    parts.push(holdsPart());
    parts.push(sec("fails", "Assumptions and when it fails", <>
      {m.whenFails && <Catalog from="From the catalog's description"><Inline tex={m.id === "q-learning" ? String.raw`From the catalog: with discount $\gamma$ above 0 the values grow toward $\text{payoff}/(1-\gamma)$, so $\gamma$ defaults to 0.` : undefined} plain={m.whenFails} /></Catalog>}
      <p class="muted">The catalog records no assumptions for {m.group === "decide" ? "decision modules" : "peer networks"} yet.</p>
    </>));
  }
  if (m.cat === "environment") {
    parts.push(sec("how", "How it works", <>
      <Formulas entry={texOf} />
      {m.flux && <><h3>Shared by the four flux laws: friction velocity, threshold and field loss</h3><Formulas entry={FLUX_TEX} /></>}
    </>));
    if (m.example) { toc.push(["example", m.example === "windtable" ? "Compared in a test run" : "Try it"]); parts.push(<Section id="example" title={m.example === "windtable" ? "Compared in a test run" : "Try it"}><Example m={m} env={env} /></Section>); }
    parts.push(sec("inputs", "Inputs it reads", <>
      <table class="ml-t">
        <thead><tr><th>Input</th><th>Symbol</th><th>Unit</th><th>What it is</th><th>Placeholder</th></tr></thead>
        <tbody>{(m.inputs ?? []).map((i) => {
          const s = lib.ecoInputs[i] ?? ["", "", ""];
          return <tr><td><code>{i}</code></td><td>{INPUT_SYM[i] && <Tex src={INPUT_SYM[i]} />}</td><td>{UNIT_TEX[s[0]] ? <Tex src={UNIT_TEX[s[0]]} /> : s[0]}</td><td>{s[1]}</td><td class="num">{s[2]}</td></tr>;
        })}</tbody>
      </table>
      <p class="small muted">A placeholder is used until you map the input to one of your patch variables. It is not a fact about any place (<code>ecology.rs</code>:95).</p>
    </>));
    const params = m.paramsAll ? m.params : m.flux ? lib.fluxParams.concat(m.params ?? []) : m.params;
    parts.push(sec("params", "Parameters", <ParamTable lib={lib} params={params} withSource />));
    const key = m.flux ? "flux" : m.janssen ? "janssen" : m.id;
    const snapList = m.flux ? lib.fluxAssumptions : m.janssen ? lib.janssenAssumptions : m.snap.assumptions ?? [];
    const items = m.where === "live" && m.assumptions ? m.assumptions : snapList;
    parts.push(sec("fails", "Assumptions and when it fails", (
      <Catalog from={m.where === "live" ? "From the catalog" : "From the saved snapshot of the catalog"}>
        <ul class="ml-assume">{items.map((a, i) => <li><Inline tex={texFor(a, snapList[i], ASSUME_TEX[key]?.[i])} plain={a} /></li>)}</ul>
        {m.where !== "live" && m.assumptionsMore ? <p class="small muted">and {m.assumptionsMore} more in the catalog.</p> : null}
      </Catalog>
    )));
    parts.push(holdsPart());
  }
  if (m.cat === "equations") {
    parts.push(sec("what", "What it computes", <p><code>{m.prim}</code> → <Inline tex={OUT_TEX[m.id]} plain={m.out ?? ""} /></p>));
    if (texOf) parts.push(sec("formula", "The formula", <Formulas entry={texOf} />));
    parts.push(sec("method", "Method", <Catalog from="From the catalog (primitives.toml)"><Inline tex={METHOD_TEX[m.id]} plain={m.method ?? ""} /></Catalog>));
    if (m.example) { toc.push(["example", "Try it"]); parts.push(<Section id="example" title="Try it"><Example m={m} env={env} /></Section>); }
    const q = lib.eqcode[m.id];
    if (q) {
      parts.push(sec("incode", "In your code", <>
        <table class="ml-t"><tbody>
          <tr><th style="width:190px">Plain NetLogo</th><td><code>{q.fn}</code> in <code>{q.lib}</code> <span class="muted small">({q.libLine})</span></td></tr>
          {q.proc && <tr><th>What Apply adds</th><td>the include, a patch variable <code>{q.result}</code> and a procedure <code>{q.proc}</code></td></tr>}
          <tr><th>Same numbers</th><td><Inline tex={q.same} plain={q.same.replace(/\$/g, "")} /></td></tr>
          {q.prim && <tr><th>Against the primitive</th><td>{q.prim}</td></tr>}
        </tbody></table>
        <p class="small muted"><code>{m.prim}</code> itself is a Logos-only primitive: NetLogo 7.0.4 has no landscape extension, so it cannot be what is inserted.</p>
      </>));
    }
    parts.push(sec("checked", "How it was checked", <Catalog from="Recorded check (level 3)">{m.checked}</Catalog>));
    parts.push(holdsPart());
  }
  if (m.cat === "data") {
    parts.push(sec("what", "What it gives", <p><b>{m.gives}</b>{m.version ? ` · version ${m.version}` : ""}</p>));
    parts.push(sec("license", "License and credit", <><Catalog from="From the catalog">{m.license}</Catalog><p class="small muted">The credit line travels with the data into the model's folder (ATTRIBUTION.md), and the press that gets it is the authorization.</p></>));
    parts.push(sec("release", "Status", <p>{m.status}</p>));
  }
  parts.push(sec("source", "Where it comes from", <RefBox m={m} />));
  parts.push(sec("used", "Used by showcase models", <UsedBlock m={m} lib={lib} />));
  const sib = lib.modules.filter((x) => x.cat === m.cat && x.group === m.group && x.id !== m.id).slice(0, 6);
  const alsoAs = m.alsoAs ? lib.byId[m.alsoAs] : undefined;
  toc.push(["related", m.cat === "environment" ? "Same process" : "Related"]);
  parts.push(
    <>
      {alsoAs && <div class="ml-banner"><b>Also in the library as {alsoAs.cat === "equations" ? "an equation" : "an environmental module"}:</b> <Link onGo={() => env.go({ v: "module", id: alsoAs.id })}>{alsoAs.name}</Link>. The same RWEQ equations in two places: the {alsoAs.cat === "equations" ? "equation moves soil from patch to patch along the wind; the Dust Bowl showcase uses it" : "environmental module gives a field's loss patch by patch"}.</div>}
      <h2 id="ml-related">{m.cat === "environment" ? "Same process, other modules" : "Related modules"}</h2>
      <div class="ml-cards">{sib.map((x) => <ModuleCard m={x} env={env} />)}</div>
      {m.cat === "environment" && <p class="small muted">To compare them on the same seeds, use the Tournament tab of the Environmental modules panel after adding one.</p>}
    </>,
  );
  const reviewed = m.useWhen && m.checkedAgainst.length > 0;
  return (
    <div class="ml-mod" data-module-page={m.id}>
      <div>
        <div class="ml-crumbs">
          <Link onGo={() => env.go({ v: "home" })}>Module Library</Link> › <Link onGo={() => env.go({ v: "cat", cat: cat.id })}>{cat.name}</Link>{group ? ` › ${group.name}` : ""}
        </div>
        <h1>{m.name}</h1>
        <div class="ml-row" style="margin:4px 0 8px"><CiteChips m={m} /><UseChips m={m} env={env} />{m.prim && <code class="ml-chip">{m.prim}</code>}</div>
        <p class="ml-oneline">{m.purpose}</p>
        {m.useWhen && <p class="ml-usewhen"><b>Use this when</b> {m.useWhen}</p>}
        {m.notFit && <p class="ml-usewhen"><b>Not a good fit when</b> {m.notFit}</p>}
        {reviewed && <p class="ml-reviewed">Checked against the catalog text. Says only what the description, assumptions and citation support.</p>}
        {parts}
        <p class="ml-srcline">
          {m.where === "live" ? "Catalog text read from the running app; the worked examples, math and showcase use are from a saved copy of the catalog." : "From a saved copy of the catalog, not read from the running app."}
        </p>
      </div>
      <aside class="ml-aside" aria-label="Add and contents">
        <AddBox m={m} env={env} />
        <div class="ml-box ml-toc"><h4>On this page</h4>{toc.map(([id, t]) => <button onClick={() => document.getElementById(`ml-${id}`)?.scrollIntoView({ behavior: "smooth", block: "start" })}>{t}</button>)}</div>
      </aside>
    </div>
  );
}
