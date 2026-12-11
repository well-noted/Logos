// The Era view ("By era", the default view of the data panel). One component, two hosts: step 3 of the New place page
// (host "picker": choices only, nothing fetched before Build) and an existing model's Landscape tab (host "land": the folder
// is real, the press gets data now). The host owns the map, the step bar, the toggle (passed in as `switchSlot`), the
// selection's state and every host call; this component draws and reports. The arithmetic lives in logic.ts and eraviewlogic.ts (tested), not here.

import "./datastep.css";
import "./eraview.css";
import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { BandBar } from "./bandbar";
import { BasisChip, Chip, Tag } from "./chips";
import { Grayed, GrayedButton, LaterTag } from "./grayed";
import { ConfidenceRibbon, CoverageRibbon, RibbonText } from "./ribbon";
import { LayerCardSheet } from "./layercard";
import {
  CATALOG, NODE_WORDS, buildPlanFor, nearestNode, setStandIn, eraValueText, formatYear, grayedFeature, groupEraLines, headlineFor, layerCardForLayer, layerCardForOffer, nextStop,
  prevStop, previewLine, setRainSource, setYears, thisYear, toggleOffer, yearAfterKey, yearAtPointer, yearRange,
  type Area, type BuildPlan,
} from "./logic";
import {
  ALWAYS_LABEL, ALWAYS_TIP, WHY_BARS, aboutLine, toggleAlways, addMineWords, applyTypedYear, catalogLine, eraLayout, eraPressFor, eraSlider, mixedForView, nodeChoiceText, offlineBanner, stopNodeKind,
  quickChips, rainCoverageWords, stopLabelPlaces, whenChoice,
  type EraPress, type EraRowView, type RowNodes, type EraSlider, type FolderRowView, type GroupSummaryView, type SlotRowView,
} from "./eraviewlogic";
import type { DataHost, DataOffer, DataSelection, DownloadMode, LayerCardData, PendingFile, WorldInfoWide } from "./types";
import { $t } from "../i18n";

/** What a press reports. Landscape tab: get now (one authorization record per source, one undoable edit). Picker: go to Build with this plan. */
export type EraPressEvent =
  | { host: "land"; press: EraPress; selection: DataSelection }
  | { host: "picker"; plan: BuildPlan; selection: DataSelection };

export interface EraViewProps {
  host: DataHost;
  /** What the model's folder holds (`landscape_world_info`, widened). Null in the picker: the model does not exist yet. */
  worldInfo: WorldInfoWide | null;
  /** `offersFor(area, mode)`: the catalog made into rows for this area and this build. */
  offers: DataOffer[];
  /** What getting data can do in this build: live, cut2 (rain grayed), cut3 (every Get grayed), offline. */
  mode: DownloadMode;
  area?: Area | null;
  /** The user's choices; the host keeps it (switching views keeps it). Start from `defaultSelection("eras", …)`. */
  selection: DataSelection;
  onSelectionChange: (sel: DataSelection) => void;
  /** Get this era (land) or Next: Build (picker). */
  onPress: (e: EraPressEvent) => void;
  /** My eras: make an era set the model's current one (`landscape_set_era_set`, one undoable model edit). Absent: the menu is read-only. */
  onSetEraSet?: (name: string) => Promise<unknown> | void;
  /** "Add mine…" (opens the add-a-file dialog). Absent: drawn grayed. */
  onAddMine?: () => void;
  /** Offline banner's Try again. */
  onRetry?: () => void;
  /** Picker: back to step 2, Detail. */
  onBack?: () => void;
  /** Landscape tab: close the data panel. */
  onClose?: () => void;
  /** Show a toast (with Undo when given). Absent: the view shows its own status line. */
  onToast?: (text: string, undo?: () => void) => void;
  /** Where the host mounts the "Show: By era · By source" switch (a ViewSwitch). */
  switchSlot?: ComponentChildren;
  /** "Penàguila valley, Alicante, Spain · 36 × 27 km · 75 m patches". */
  placeLine?: string | null;
  today?: number;
  catalogAsOf?: string;
}

export function EraView(p: EraViewProps) {
  const today = p.today ?? thisYear();
  const sel = p.selection;
  const st = p.worldInfo;
  const area = p.area ?? null;
  const asOf = p.catalogAsOf ?? CATALOG.asOf;
  const [deepOn, setDeepOn] = useState(false);
  const [typed, setTyped] = useState("");
  const [card, setCard] = useState<LayerCardData | null>(null);
  const [menu, setMenu] = useState(false);
  const [why, setWhy] = useState(false);
  const [status, setStatus] = useState<{ text: string; undo?: () => void } | null>(null);
  const lastEra = useRef<number | null>(null);
  // The latest selection, for an Undo that runs after other changes.
  const selRef = useRef(sel);
  selRef.current = sel;
  if (sel.era < today) lastEra.current = sel.era;

  const slider = eraSlider({ state: st, offers: p.offers, selection: sel, deep: deepOn, today });
  const layout = eraLayout({ state: st, offers: p.offers, selection: sel, area, mode: p.mode, today });
  // Rows for data Logos cannot get yet sit under one "Coming later" line, still reachable.
  const laterRows = layout.groups.flatMap((g) => g.rows.filter((r) => r.type === "later"));
  const press = eraPressFor({ host: p.host, selection: sel, offers: p.offers, state: st, mode: p.mode, area, today });
  const chips = quickChips(slider.stops, st, today);
  const when = whenChoice(st, sel.era, today);
  const head = headlineFor({ state: st, era: sel.era, offers: p.offers, selection: sel, today });
  const mixed = mixedForView({ state: st, selection: sel, offers: p.offers, today });
  const lines = groupEraLines(st, today);
  const preview = previewLine(st, sel.era, today);
  const f = (y: number) => formatYear(y, today);

  const say = (text: string, undo?: () => void) => { if (p.onToast) p.onToast(text, undo); else setStatus({ text, undo }); };
  useEffect(() => { if (!status) return; const t = setTimeout(() => setStatus(null), 8000); return () => clearTimeout(t); }, [status]);

  const setEra = (y: number) => p.onSelectionChange({ ...sel, era: Math.min(today, Math.round(y)) });
  const applyTyped = () => {
    if (!typed.trim()) return;
    const r = applyTypedYear(typed, slider.axis.start, today);
    if (!r.ok) { say(r.message); return; }
    if (r.deep) setDeepOn(true);
    setTyped("");
    setEra(r.year);
  };
  const pickSet = async (name: string) => {
    setMenu(false);
    if (!p.onSetEraSet || !st || name === st.eraSet) return;
    const prev = st.eraSet;
    const gloss = chips.myEras.find((m) => m.name === name)?.gloss ?? "";
    try {
      await p.onSetEraSet(name);
      say($t("datastep.EraView.the_model_now_runs_the", { name, gloss }), prev ? () => { void p.onSetEraSet?.(prev); } : undefined);
    } catch (e) {
      say($t("datastep.EraView.the_era_set_was_not", { reason: e instanceof Error ? e.message : String(e) }));
    }
  };
  const doPress = () => {
    if (p.host === "picker") p.onPress({ host: "picker", plan: buildPlanFor({ view: "eras", selection: sel, offers: p.offers, mode: p.mode, area }), selection: sel });
    else if (press.enabled) p.onPress({ host: "land", press, selection: sel });
  };
  const openSlot = (v: SlotRowView) => setCard(layerCardForOffer(v.offer, { era: sel.era, held: v.held, years: v.years, today }));
  const openLayer = (v: FolderRowView) => { if (st) setCard(layerCardForLayer(v.layer, st, v.era, today)); };
  const chooseNode = (rn: RowNodes, label: string, id: string | null) => {
    const prev = sel.standIns?.[rn.key] ?? null;
    if (prev === id) return;
    p.onSelectionChange(setStandIn(sel, rn.key, id));
    const n = id ? rn.nodes.find((x) => x.id === id) : null;
    say(n ? NODE_WORDS.chose(label, n.yearText) : NODE_WORDS.cleared(label), () => p.onSelectionChange(setStandIn(selRef.current, rn.key, prev)));
  };
  const ctx: RowCtx = { p, sel, f, today, slider, area, openSlot, openLayer, say, chooseNode };

  return (
    <section class={`ev ${p.host === "land" ? "land" : "picker"}`} aria-label={p.host === "land" ? $t("datastep.landpanel.data_for_this_model") : $t("datastep.EraView.step_3_data")}>
      <div class="ev-head">
        <div class="grow">
          <h2>{p.host === "land" ? $t("datastep.landpanel.data_for_this_model") : $t("datastep.SourceView.what_should_the_world_know")}</h2>
          {p.placeLine ? <p class="ev-place">{p.placeLine}</p> : null}
        </div>
        {p.switchSlot ? <div class="ev-switch">{p.switchSlot}</div> : null}
        {p.host === "land" && p.onClose ? <button type="button" class="ev-x" aria-label={$t("datastep.EraView.close_the_data_panel")} onClick={p.onClose}>×</button> : null}
      </div>

      {p.mode === "offline" ? (
        <div class="ev-box warn" role="status">
          <b>{offlineBanner(asOf).title}</b> {offlineBanner(asOf).text}
          <div class="btns">
            {p.onRetry ? <button type="button" class="ds-btn primary" onClick={p.onRetry}>{$t("getnetlogo.try_again")}</button> : null}
            <button type="button" class="ds-btn" disabled title={$t("datastep.EraView.needs_the_internet")}>{$t("datastep.EraView.get_off_needs_the_internet")}</button>
          </div>
        </div>
      ) : null}

      <div class="ev-when">
        <span class="lab" id="ev-when-lab">{$t("datastep.EraView.when")}</span>
        <span role="radiogroup" aria-labelledby="ev-when-lab" class="ev-opts">
          <button type="button" role="radio" aria-checked={when.todayOn} class="ev-opt" onClick={() => setEra(today)}><span class="radio" aria-hidden="true" />{$t("datastep.EraView.today")}</button>
          <button type="button" role="radio" aria-checked={!when.todayOn} class="ev-opt"
            onClick={() => setEra(when.eraTarget ?? lastEra.current ?? prevStop(slider.stops, today) ?? slider.axis.start)}>
            <span class="radio" aria-hidden="true" />{when.eraName}
          </button>
        </span>
        <input class="ev-typed" value={typed} placeholder={$t("datastep.EraView.type_a_year_1935_ad_1100")} aria-label={$t("datastep.EraView.type_a_year_then_press_enter")}
          onInput={(e) => setTyped((e.target as HTMLInputElement).value)}
          onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); applyTyped(); } else if (e.key === "Escape") { setTyped(""); } }} />
      </div>

      <EraTrack slider={slider} value={sel.era} today={today} onChange={setEra} />
      <div class="ev-key">
        {slider.bands.length ? <span><i class="band" />{$t("datastep.EraView.series_years_shaded")}</span> : null}
        <span><i class="node held" />{NODE_WORDS.inFolder}</span>
        <span><i class="node get" />{NODE_WORDS.canGet}</span>
        {sel.added.length ? <span><i class="node user" />{NODE_WORDS.yours}</span> : null}
        <span class="ev-hint">{$t("datastep.EraView.drag_it_snaps_to_stops")}</span>
      </div>
      <div class="ev-step">
        <button type="button" class="ds-btn" onClick={() => setEra(prevStop(slider.stops, sel.era) ?? slider.axis.start)}>{$t("datastep.EraView.stop")}</button>
        <button type="button" class="ds-btn" onClick={() => setEra(nextStop(slider.stops, sel.era) ?? today)}>{$t("datastep.EraView.stop_2")}</button>
        <span class="grow" />
        <button type="button" class="ds-btn" onClick={() => setEra(today)}>{$t("datastep.EraView.today")}</button>
      </div>

      <div class="ev-chips">
        {chips.quick.map((c) => (
          <Chip key={c.id} label={c.label} disabled={!c.enabled} reason={c.reason} pressed={c.id === "today" ? sel.era >= today : c.year !== null && sel.era === c.year}
            onClick={() => (c.year !== null ? setEra(c.year) : undefined)} />
        ))}
        <span class="ev-menuwrap">
          <Chip id="ev-myeras" label={$t("datastep.EraView.my_eras_2")} menu expanded={menu} onClick={() => setMenu(!menu)} />
          {menu ? <MyErasMenu choices={chips.myEras} empty={chips.myErasEmpty} canPick={!!p.onSetEraSet} onPick={pickSet} onClose={() => setMenu(false)} /> : null}
        </span>
        <Chip label={$t("datastep.SourceView.deep_time")} pressed={slider.deep} onClick={() => setDeepOn(!deepOn)} />
        {chips.grayed.map((g) => <Grayed key={g.id} inline what={g.what}><span class="ds-chip">{g.label}</span></Grayed>)}
      </div>

      <p class="ev-cat">
        <span aria-hidden="true">ⓘ </span><b>{catalogLine(asOf).title}</b> {catalogLine(asOf).text}{" "}
        <Grayed inline what={grayedFeature("check-newer")?.what ?? $t("datastep.EraView.a_live_check_of_the")}><span class="ds-chip">{$t("datastep.EraView.check_what_s_live")}</span></Grayed>
      </p>

      <div class="ev-lines">
        {lines.map((l) => <div key={l.group}>› <b>{l.label}:</b> {f(l.era)}{$t("datastep.EraView.from_the_era_set")} <code>{l.setName}</code></div>)}
        {preview ? (
          <div class="ev-box warn">{preview}{" "}<GrayedButton label={$t("datastep.EraView.make_this_the_model_s")} what={grayedFeature("make-model-era")?.what} /></div>
        ) : null}
        {mixed.sentence ? <div class="ev-box warn"><span aria-hidden="true">⚠ </span>{$t("datastep.EraView.sentence_a_result_from_a_mix", { sentence: mixed.sentence })}</div> : null}
        <Grayed what={grayedFeature("per-group")?.what}><div class="ev-perg">› {$t("datastep.EraView.different_eras_for_some_layers")} <LaterTag /></div></Grayed>
      </div>


      <div class="ev-hl" aria-live="polite">
        <div class="big">{head.text}</div>
        <div class="small">{head.detail}</div>
        {head.lowest ? <BandBar value={head.bar.value} label={$t("datastep.EraView.world_confidence_lowest_used_layer")} labels valueText={head.bar.valueText} /> : null}
      </div>

      <div class="ev-rows">
        {layout.groups.filter((g) => g.rows.some((r) => r.type !== "later")).map((g) => (
          <div key={g.key} role="group" aria-label={g.label}>
            <div class="ev-grp">{g.label}{g.count ? <span class="cnt">{g.count}</span> : null}</div>
            {g.rows.filter((r) => r.type !== "later").map((r) => <Row key={r.key} r={r} c={ctx} />)}
          </div>
        ))}
        {laterRows.length ? (
          <details class="ev-fold" data-tour="datastep.later">
            <summary>{$t("datastep.EraView.coming_later_count", { count: laterRows.length })}</summary>
            {laterRows.map((r) => <Row key={r.key} r={r} c={ctx} />)}
          </details>
        ) : null}
        {layout.added.length ? (
          <div role="group" aria-label={$t("datastep.EraView.added_by_you")}>
            <div class="ev-grp">{$t("datastep.EraView.added_by_you")}</div>
            {layout.added.map((a) => <AddedRow key={a.name} a={a} host={p.host} f={f} />)}
          </div>
        ) : null}
        {layout.also ? (
          <details class="ev-fold" open={layout.also.rows.some((r) => r.type === "slot" && r.v.ticked)}>
            <summary>{$t("datastep.EraView.also_for_this_area")} <span class="muted">{$t("datastep.EraView.not_used_by_this_model")}</span></summary>
            {layout.also.rows.map((r) => <Row key={r.key} r={r} c={ctx} />)}
            {layout.also.laterNames.length ? (
              <Grayed what={$t("datastep.EraView.more_sources_for_this_area")}>
                <div class="ev-laterline">{layout.also.laterNames.join(", ")} <LaterTag /></div>
              </Grayed>
            ) : null}
          </details>
        ) : null}
        {layout.unavailable.length ? (
          <details class="ev-fold">
            <summary>{$t("datastep.EraView.not_available_here_count", { count: layout.unavailable.length })}</summary>
            {layout.unavailable.map((u) => <div key={u.title} class="ev-unav">{u.title}: {u.why}</div>)}
          </details>
        ) : null}
      </div>

      <PressArea p={p} press={press} sel={sel} doPress={doPress} />

      <div class="ev-foot">
        <button type="button" class="ds-btn" aria-expanded={why} onClick={() => setWhy(!why)}>{$t("datastep.EraView.why_these_bars")}</button>
        <AddMine p={p} label={$t("datastep.SourceView.add_mine")} />
        <GrayedButton label={$t("datastep.EraView.search_articles")} what={grayedFeature("search-articles")?.what} tag={false} />
        <GrayedButton label={$t("datastep.SourceView.find_me_data_on_this")} what={grayedFeature("find-data")?.what} tag={false} />
        <span class="grow" />
        {p.host === "picker" && p.onBack ? <button type="button" class="ds-btn" onClick={p.onBack}>{$t("newplace.page.back")}</button> : null}
      </div>
      {why ? <p class="ev-why">{WHY_BARS}</p> : null}

      {status ? (
        <div class="ev-status" role="status">
          {status.text}
          {status.undo ? <button type="button" class="ds-btn" onClick={() => { status.undo?.(); setStatus(null); }}>{$t("experiments.undo")}</button> : null}
        </div>
      ) : <div class="ev-status empty" role="status" />}

      {card ? <LayerCardSheet card={card} onClose={() => setCard(null)} onAddMine={p.onAddMine ? () => { setCard(null); p.onAddMine?.(); } : undefined} /> : null}
    </section>
  );
}

// ---- the slider -------------------------------------------------------------------------------------------------------

/** Year marks under the slider, never closer than 44 px. Deep time marks 1000 BC and AD 1 (years -999 and 1), not the raw start. */
function axisMarks(s: EraSlider, width: number, today: number): number[] {
  const c = [s.axis.start > -999 ? s.axis.start : -999, 1, 500, 1000, 1500, 1800, 1900, 1950, 2000].filter((y) => y >= s.axis.start && y < today - 10);
  const out: number[] = [];
  for (const y of [...new Set([...c, today])]) {
    const x = s.axis.toF(y) * width;
    if (!out.length || x - s.axis.toF(out[out.length - 1]) * width >= 44) out.push(y);
    else if (y === today) { out.pop(); out.push(y); }
  }
  return out;
}

function EraTrack(p: { slider: EraSlider; value: number; today: number; onChange: (y: number) => void }) {
  const { stops, bands, axis } = p.slider;
  const box = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(0);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    setW(el.clientWidth);
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => setW(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const compact = w > 0 && w < 520;
  const places = stopLabelPlaces(stops, axis, w, compact);
  const f = (y: number) => formatYear(y, p.today);
  const pos = (y: number) => `${(axis.toF(y) * 100).toFixed(2)}%`;
  const drag = useRef<{ free: boolean; timer: number | null } | null>(null);

  const yearAt = (clientX: number, free: boolean) => {
    const r = box.current!.getBoundingClientRect();
    return yearAtPointer((clientX - r.left) / Math.max(1, r.width), r.width, axis, stops, free);
  };
  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    const d = { free: e.altKey, timer: null as number | null };
    // A long press on a phone places freely, as Alt does with a mouse.
    if (e.pointerType === "touch") d.timer = window.setTimeout(() => { d.free = true; }, 500);
    drag.current = d;
    p.onChange(yearAt(e.clientX, d.free));
    (box.current?.querySelector(".ev-thumb") as HTMLElement | null)?.focus();
  };
  const move = (e: PointerEvent) => { const d = drag.current; if (d) p.onChange(yearAt(e.clientX, d.free || e.altKey)); };
  const up = () => { if (drag.current?.timer) clearTimeout(drag.current.timer); drag.current = null; };
  const key = (e: KeyboardEvent) => {
    const y = yearAfterKey(p.value, { key: e.key, shift: e.shiftKey, ctrl: e.ctrlKey || e.metaKey }, stops, axis);
    if (y === null) return;
    e.preventDefault();
    p.onChange(y);
  };

  return (
    <div class="ev-slider">
      <div class="ev-era" ref={box} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
        <div class="bands">
          {bands.map((b) => <span key={`${b.from}-${b.row}`} class="band" title={b.label} style={{ left: pos(b.from), width: `${Math.max(0.6, (axis.toF(b.to) - axis.toF(b.from)) * 100).toFixed(2)}%`, top: `${b.row * 6}px` }} />)}
        </div>
        <span class="track" />
        <span class="fill" style={{ width: pos(p.value) }} />
        {stops.map((s, i) => (
          <span key={`${s.year}-${i}`} class={`stop ${stopNodeKind(s) ?? "none"}`} style={{ left: pos(s.year) }} title={`${f(s.year)}: ${s.notes.join(", ")}`}>
            {places[i] ? <span class={`sl ${places[i]}`}>{s.label}</span> : null}
          </span>
        ))}
        <span
          class="ev-thumb" role="slider" tabIndex={0} aria-label={$t("datastep.EraView.era")}
          aria-valuemin={axis.start} aria-valuemax={axis.end} aria-valuenow={p.value} aria-valuetext={eraValueText(stops, p.value, p.today)}
          style={{ left: pos(p.value) }} onKeyDown={key}
        />
        <span class="tlab" style={{ left: pos(p.value) }} aria-hidden="true">{f(p.value)}</span>
      </div>
      <div class="ev-axis" aria-hidden="true">
        {axisMarks(p.slider, w || 600, p.today).map((y) => <span key={y} style={{ left: pos(y) }}>{f(y)}</span>)}
      </div>
    </div>
  );
}

// ---- My eras ------------------------------------------------------------------------------------------------------------

function MyErasMenu(p: { choices: { name: string; gloss: string; current: boolean }[]; empty: string | null; canPick: boolean; onPick: (n: string) => void; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    (ref.current?.querySelector<HTMLElement>("[role=menuitemradio]:not([aria-disabled=true])") ?? ref.current)?.focus();
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); p.onClose(); document.getElementById("ev-myeras")?.focus(); } };
    const click = (e: MouseEvent) => { if (!ref.current?.parentElement?.contains(e.target as Node)) p.onClose(); };
    document.addEventListener("keydown", key, true);
    document.addEventListener("pointerdown", click, true);
    return () => { document.removeEventListener("keydown", key, true); document.removeEventListener("pointerdown", click, true); };
  }, []);
  const arrows = (e: KeyboardEvent) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const items = [...(ref.current?.querySelectorAll<HTMLElement>("[role=menuitemradio], [aria-disabled=true][tabindex]") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
  };
  return (
    <div class="ev-menu" role="menu" aria-label={$t("datastep.EraView.my_eras")} ref={ref} tabIndex={-1} onKeyDown={arrows}>
      {p.choices.length ? p.choices.map((c) => (
        <div key={c.name} class="mi" role="menuitemradio" aria-checked={c.current} aria-disabled={p.canPick ? undefined : "true"} tabIndex={0}
          onClick={() => (p.canPick ? p.onPick(c.name) : undefined)} onKeyDown={(e) => { if ((e.key === "Enter" || e.key === " ") && p.canPick) { e.preventDefault(); p.onPick(c.name); } }}>
          <span class="ck" aria-hidden="true">{c.current ? "✓" : ""}</span>
          <div><div><b>{c.name}</b></div><div class="muted">{c.gloss}{c.current ? " · " + $t("datastep.EraView.the_model_runs_this_one") : ""}</div></div>
        </div>
      )) : <div class="mi" aria-disabled="true"><span class="ck" /><div class="muted">{p.empty}</div></div>}
      <div class="sep" />
      <Grayed what={grayedFeature("save-combination")?.what}><div class="mi">{$t("datastep.EraView.save_this_combination_as")} <LaterTag /></div></Grayed>
      <Grayed what={grayedFeature("compare-eras")?.what}><div class="mi">{$t("datastep.EraView.compare_eras")} <LaterTag /></div></Grayed>
    </div>
  );
}

// ---- rows ---------------------------------------------------------------------------------------------------------------

interface RowCtx {
  p: EraViewProps;
  sel: DataSelection;
  f: (y: number) => string;
  today: number;
  slider: EraSlider;
  area: Area | null;
  openSlot: (v: SlotRowView) => void;
  openLayer: (v: FolderRowView) => void;
  say: (t: string) => void;
  chooseNode: (rn: RowNodes, label: string, id: string | null) => void;
}

const stopIn = (e: Event) => { if ((e.target as HTMLElement).closest("button, input, a, select, details, .ev-seg, .ds-later")) return true; return false; };
const onRowKey = (open: () => void) => (e: KeyboardEvent) => { if ((e.key === "Enter" || e.key === " ") && e.target === e.currentTarget) { e.preventDefault(); open(); } };

function Row({ r, c }: { r: EraRowView; c: RowCtx }) {
  if (r.type === "slot") return <SlotRow v={r.v} c={c} />;
  if (r.type === "folder") return <FolderRow v={r.v} c={c} />;
  if (r.type === "summary") return <SummaryRow v={r.v} c={c} />;
  if (r.type === "note") return <div class="ev-row note"><span class="cbcell" /><div class="ev-main"><div class="nm">{r.title}</div><div class="src">{r.text}</div></div></div>;
  const o = r.offer;
  return (
    <Grayed what={o.what ?? undefined} words={r.words}>
      <div class="ev-row later">
        <span class="cbcell"><input type="checkbox" disabled aria-hidden="true" tabIndex={-1} /></span>
        <div class="ev-main">
          <div class="nm">{o.makes} {o.variable ? <span class="var">→ <code>{o.variable}</code></span> : null}</div>
          <div class="src">{o.title}{o.resolution ? ` · ${o.resolution}` : ""}{o.license ? ` · ${o.license}` : ""}</div>
        </div>
        <div class="ev-mid"><LaterTag words={r.words} />{o.what ? <div class="muted small">{o.what}</div> : null}</div>
        <div class="sz">–</div>
      </div>
    </Grayed>
  );
}

function SlotRow({ v, c }: { v: SlotRowView; c: RowCtx }) {
  const { p, sel } = c;
  const o = v.offer;
  const rain = v.rain;
  const series = o.shape === "series";
  const rainWords = rain ? rainCoverageWords(c.area, p.offers) : null;
  const open = () => c.openSlot(v);
  return (
    <div class="ev-row click" tabIndex={0} aria-label={$t("datastep.EraView.title_open_its_card", { title: v.slot.title })} onClick={(e) => { if (!stopIn(e)) open(); }} onKeyDown={onRowKey(open)}>
      <span class="cbcell">
        {v.held ? <span class="ev-held" title={$t("datastep.EraView.in_the_model_s_folder")} aria-label={$t("datastep.EraView.in_the_model_s_folder")}>✓</span> : (
          <input type="checkbox" checked={v.ticked} disabled={!v.tickable} aria-label={$t("datastep.SourceView.get_product", { product: v.slot.title.toLowerCase() })}
            onChange={() => p.onSelectionChange(toggleOffer(sel, o.id, p.offers))} />
        )}
      </span>
      <div class="ev-main">
        <div class="nm">{v.slot.title} {o.variable ? <span class="var">→ <code>{o.variable}</code>{o.variableProposed ? " " + $t("datastep.EraView.name_proposed") : ""}</span> : null}</div>
        <div class="src">
          {o.title} · {series ? `${o.cadence ?? ""} · ` : ""}{o.resolution}{!series && o.from !== null && o.to !== null ? ` · ${yearRange(o.from, o.to)}` : ""}
          {v.held ? <> · <span class="ok">{$t("datastep.SourceView.in_the_folder")}</span></> : null}
        </div>
        {rain && !v.held ? (
          <div class="ev-seg" role="radiogroup" aria-label={$t("datastep.EraView.rain_source")}>
            {rain.map((r) => (
              <button key={r.id} type="button" role="radio" aria-checked={o.id === r.id} aria-disabled={r.available ? undefined : "true"} title={r.reason ?? undefined}
                onClick={() => (r.available ? p.onSelectionChange(setRainSource(sel, r.id, p.offers)) : c.say(rainWords?.v2 ?? r.reason ?? ""))}>
                {r.title}{r.preselected ? " " + $t("datastep.EraView.current") : ""}
              </button>
            ))}
          </div>
        ) : null}
        <div class="cred">{$t("datastep.EraView.license_credit_credit", { license: o.license, credit: o.credit })}</div>
        {o.endNote ? <div class="note warn"><span aria-hidden="true">⚠ </span>{o.endNote}</div> : null}
        {rain && rainWords?.v2 ? <div class="note warn">{rainWords.v2}</div> : null}
        {v.nodes ? <NodeLine rn={v.nodes} label={v.slot.title} c={c} /> : null}
        {rain ? <div class="note">{$t("datastep.EraView.what_the_model_gets_each_year")}</div> : null}
        {series && v.years ? <YearsFields v={v} c={c} /> : null}
        {rain ? <Grayed inline what={grayedFeature("monthly-rain")?.what}><span class="small">{$t("datastep.EraView.monthly")} <LaterTag /></span></Grayed> : null}
      </div>
      <div class="ev-mid">
        <BasisChip basis={v.basis} extra={v.basisWords} />
        <BandBar value={null} label={$t("datastep.layercard.confidence")} caption={v.bar.caption} />
        <div class="ribwrap">
          <CoverageRibbon axis={c.slider.axis} segments={v.segments} ticks={v.ticks} now={series ? null : sel.era}
            label={`${v.slot.title}: ${v.ribLeft}${series ? "" : `; ${v.ribRight}`}`} />
          <RibbonText left={v.ribLeft} right={v.ribRight} />
        </div>
      </div>
      <div class="sz">{v.held ? <span class="ok">{v.size}</span> : p.mode === "cut3" ? "–" : v.size}{v.sizeNote ? <span class="muted">{v.sizeNote}</span> : null}</div>
    </div>
  );
}

function YearsFields({ v, c }: { v: SlotRowView; c: RowCtx }) {
  const { p, sel } = c;
  const y = v.years!;
  const [a, setA] = useState(String(y.from));
  const [b, setB] = useState(String(y.to));
  useEffect(() => { setA(String(y.from)); setB(String(y.to)); }, [y.from, y.to]);
  const apply = (from: number, to: number) => {
    const r = setYears(sel, p.offers, { from: Number.isFinite(from) ? from : y.from, to: Number.isFinite(to) ? to : y.to });
    if (r.message) c.say(r.message);
    // Show what was kept (the source's own span), even when the selection did not change.
    if (r.sel.years) { setA(String(r.sel.years.from)); setB(String(r.sel.years.to)); }
    p.onSelectionChange(r.sel);
  };
  const keys = (which: "a" | "b") => (e: KeyboardEvent) => {
    if (e.key === "Enter") { e.preventDefault(); apply(parseInt(a, 10), parseInt(b, 10)); return; }
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    const d = e.key === "ArrowUp" ? 1 : -1;
    if (which === "a") apply(y.from + d, y.to); else apply(y.from, y.to + d);
  };
  const off = v.held;
  return (
    <div class="years">
      {$t("datastep.EraView.years")} <input class="ev-num" value={a} aria-label={$t("datastep.EraView.first_year")} disabled={off} onInput={(e) => setA((e.target as HTMLInputElement).value)} onBlur={() => apply(parseInt(a, 10), parseInt(b, 10))} onKeyDown={keys("a")} />
      {$t("aisettings.to")} <input class="ev-num" value={b} aria-label={$t("datastep.EraView.last_year")} disabled={off} onInput={(e) => setB((e.target as HTMLInputElement).value)} onBlur={() => apply(parseInt(a, 10), parseInt(b, 10))} onKeyDown={keys("b")} />
      <span class="muted">{$t("datastep.EraView.title_has_from_to", { title: v.offer.title, from: v.offer.from ?? "", to: v.offer.to ?? "" })}</span>
    </div>
  );
}

function FolderRow({ v, c }: { v: FolderRowView; c: RowCtx }) {
  const L = v.layer;
  const variantFiles = L.variants.filter((x) => x.present && x.file).map((x) => $t("datastep.EraView.variant_tag_file", { tag: String(x.eraTag), file: x.file ?? "" }));
  const open = () => c.openLayer(v);
  return (
    <div class={`ev-row click ${L.usedByModel ? "" : "unused"}`} tabIndex={0} aria-label={$t("datastep.EraView.title_open_its_card", { title: L.name })} onClick={(e) => { if (!stopIn(e)) open(); }} onKeyDown={onRowKey(open)}>
      <span class="cbcell"><span class="ev-held" title={$t("datastep.EraView.in_the_model_s_folder")} aria-label={$t("datastep.EraView.in_the_model_s_folder")}>✓</span></span>
      <div class="ev-main">
        <div class="nm"><code>{L.name}</code> {L.kind ? <span class="var">{L.kind}</span> : null}</div>
        <div class="src">{[L.file, ...variantFiles].filter(Boolean).join(" · ")}</div>
        {L.source ? <div class="cred">{L.source}{L.license ? ` · ${L.license}` : ""}</div> : <div class="cred">{$t("datastep.EraView.no_source_line_recorded")}</div>}
        {L.usedByModel ? null : <div class="muted small">{$t("datastep.EraView.not_used_by_this_model_2")}</div>}
        <NodeLine rn={v.nodes} label={L.name} c={c} />
      </div>
      <div class="ev-mid">
        {v.basis ? <BasisChip basis={v.basis} extra={v.basisWords} /> : <Tag>{$t("datastep.layercard.basis_not_recorded")}</Tag>}
        <BandBar value={v.bar.value} label={$t("datastep.EraView.name_confidence", { name: L.name })} caption={v.bar.caption} valueText={v.bar.valueText} />
        <div class="ribwrap">
          {v.ribbon ? <ConfidenceRibbon layer={L} baseEra={c.p.worldInfo?.era ?? null} axis={c.slider.axis} now={v.era ?? c.sel.era} label={L.name} format={c.f} /> : null}
          <RibbonText left={v.ribLeft} right={v.ribRight ?? undefined} />
        </div>
      </div>
      <div class="sz"><span class="ok">{$t("datastep.SourceView.in_the_folder")}</span></div>
    </div>
  );
}

function SummaryRow({ v }: { v: GroupSummaryView; c: RowCtx }) {
  const w = v.words;
  return (
    <div class="ev-row">
      <span class="cbcell"><span class="ev-held" title={$t("datastep.EraView.in_the_model_s_folder")} aria-label={$t("datastep.EraView.in_the_model_s_folder")}>✓</span></span>
      <div class="ev-main">
        <div class="nm">{$t("datastep.EraView.count_layers", { count: v.layers.length })} <span class="var">{$t("datastep.EraView.used_used_by_this_model", { used: v.used })}</span></div>
        <div class="src">{v.file ?? $t("datastep.EraView.several_files")}{v.source ? ` · ${v.source}` : ""}</div>
        {w ? <div class="ev-nodeline"><span class="use">{w.line}</span>{w.distance ? <span class="muted"> · {w.distance}</span> : null}</div> : null}
        <details class="ev-sub">
          <summary>{$t("datastep.EraView.the_count_layers", { count: v.layers.length })}</summary>
          {v.lines.map((l) => <div key={l}><code>{l.split(" · ")[0]}</code>{l.slice(l.indexOf(" · "))}</div>)}
        </details>
      </div>
      <div class="ev-mid">
        {v.basis ? <BasisChip basis={v.basis} extra={v.basisWords} /> : <Tag>{$t("datastep.EraView.bases_differ")}</Tag>}
        <BandBar value={v.bar.value} label={$t("datastep.EraView.name_confidence", { name: v.group })} caption={v.bar.caption} valueText={v.bar.valueText} />
      </div>
      <div class="sz"><span class="ok">{$t("datastep.SourceView.in_the_folder")}</span></div>
    </div>
  );
}

function AddedRow({ a, host, f }: { a: PendingFile; host: DataHost; f: (y: number) => string }) {
  return (
    <div class="ev-row">
      <span class="cbcell"><span class="ev-held" aria-hidden="true">✓</span></span>
      <div class="ev-main">
        <div class="nm">{a.kind} <span class="var">→ <code>{a.variable}</code></span></div>
        <div class="src">{a.name} · {f(a.era)} · <Tag>{$t("datastep.EraView.added_by_you")}</Tag></div>
        <div class="cred">{a.source} · {a.license}{a.attested ? " · " + $t("datastep.EraView.you_confirmed_you_have_the") : ""}</div>
      </div>
      <div class="ev-mid">
        <BasisChip basis="observed" extra={$t("datastep.EraView.as_you_described_it")} />
        <BandBar value={null} label={$t("datastep.layercard.confidence")} caption={$t("datastep.layercard.no_score_recorded")} />
      </div>
      <div class="sz">{host === "picker" ? <span class="muted">{$t("datastep.EraView.copied_at_build")}</span> : <span class="ok">in the folder</span>}</div>
    </div>
  );
}

function AddMine({ p, label }: { p: EraViewProps; label: string }) {
  if (!p.onAddMine) return <GrayedButton label={label} what={$t("datastep.landpanel.add_a_map_grid_or")} />;
  return <button type="button" class="ds-btn" title={addMineWords(p.host)} onClick={p.onAddMine}>{label}</button>;
}

// ---- the press ----------------------------------------------------------------------------------------------------------

function PressArea({ p, press, sel, doPress }: { p: EraViewProps; press: EraPress; sel: DataSelection; doPress: () => void }) {
  const picker = p.host === "picker";
  const next = picker ? <button type="button" class="ds-btn primary ev-go" onClick={doPress}>{press.next ?? $t("datastep.EraView.next_build")}</button> : null;
  // The standing choice only changes selection.always; the press button above is the only call to onPress.
  const always = (
    <>
      <label class="ev-always" title={ALWAYS_TIP}>
        <input type="checkbox" checked={sel.always} aria-describedby="ev-always-tip" onChange={() => p.onSelectionChange(toggleAlways(sel))} />
        {ALWAYS_LABEL}
      </label>
      <span id="ev-always-tip" class="ev-sr">{ALWAYS_TIP}</span>
    </>
  );
  const extra = press.extra ? <p class="line warn">{press.extra}</p> : null;

  if (press.kind === "later") {
    return (
      <div class="ev-press">
        <p class="line"><GrayedButton label={$t("datastep.EraView.get_this_era")} what={$t("datastep.EraView.getting_elevation_and_rain_from")} /></p>
        {press.line ? <p class="line">{press.line}</p> : null}
        {next ? <div class="row"><span class="grow" />{next}</div> : null}
      </div>
    );
  }
  if (press.kind === "offline") {
    return (
      <div class="ev-press">
        <div class="row">
          <button type="button" class="ds-btn" disabled title={press.note ?? undefined}>{press.label ?? $t("datastep.EraView.get_this_era")}</button>
          <span class="note">{press.note}</span>{always}<span class="grow" />{next}
        </div>
        {press.line ? <p class="line">{press.line}</p> : null}
      </div>
    );
  }
  if (picker) {
    const about = aboutLine(press);
    return (
      <div class="ev-press">
        {press.line ? <p class="line">{press.line}</p> : null}
        {extra}
        <div class="row">{about ? <span class="muted small">{about}</span> : null}{always}<span class="grow" />{next}</div>
      </div>
    );
  }
  if (press.kind === "get") {
    return (
      <div class="ev-press">
        {press.line ? <p class="line">{press.line}</p> : null}
        {extra}
        <div class="row">
          <button type="button" class="ds-btn primary ev-go" onClick={doPress}>{press.label}</button>
          {always}
          <GrayedButton label={$t("datastep.EraView.get_the_whole_slider")} what={grayedFeature("era-pack")?.what} tag={false} />
        </div>
      </div>
    );
  }
  if (press.kind === "in-folder") {
    return (
      <div class="ev-press">
        <p class="line ok"><span aria-hidden="true">✓ </span>{press.line}</p>
        {press.alsoHint ? <p class="line muted">{press.alsoHint}</p> : null}
      </div>
    );
  }
  return (
    <div class="ev-press">
      <div class="row">
        <button type="button" class="ds-btn" disabled aria-describedby="ev-press-note">{press.label ?? $t("datastep.EraView.get_this_era")}</button>
        <span class="note" id="ev-press-note">{press.note}</span>
        {always}
      </div>
      {press.line ? <p class="line">{press.line}</p> : null}
    </div>
  );
}

// ---- nodes: the row's line and the stand-in chooser -----------------------------------------------------------------

/** "Using the data for 2011–15 (nearest available) · 61 years from 1950", and "Use other data…" when there is a choice. */
function NodeLine({ rn, label, c }: { rn: RowNodes; label: string; c: RowCtx }) {
  const [open, setOpen] = useState(false);
  if (!rn.words && !rn.chooser) return null;
  const btnId = `ev-nodes-${rn.key.replace(/[^a-z0-9-]/gi, "_")}`;
  return (
    <div class="ev-nodeline">
      {rn.words ? <span class={rn.use?.picked ? "use picked" : "use"}>{rn.words.line}</span> : null}
      {rn.words?.distance ? <span class="muted"> · {rn.words.distance}</span> : null}
      {rn.chooser ? (
        <span class="ev-menuwrap">
          <button type="button" id={btnId} class="ev-link" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>{NODE_WORDS.chooser}</button>
          {open ? <NodeMenu rn={rn} label={label} c={c} anchor={btnId} onClose={() => setOpen(false)} /> : null}
        </span>
      ) : null}
    </div>
  );
}

function NodeMenu({ rn, label, c, anchor, onClose }: { rn: RowNodes; label: string; c: RowCtx; anchor: string; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    (ref.current?.querySelector<HTMLElement>("[aria-checked=true]") ?? ref.current?.querySelector<HTMLElement>("[role=menuitemradio]"))?.focus();
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); onClose(); document.getElementById(anchor)?.focus(); } };
    const click = (e: MouseEvent) => { if (!ref.current?.parentElement?.contains(e.target as Node)) onClose(); };
    document.addEventListener("keydown", key, true);
    document.addEventListener("pointerdown", click, true);
    return () => { document.removeEventListener("keydown", key, true); document.removeEventListener("pointerdown", click, true); };
  }, []);
  const picked = rn.use?.picked ? rn.use.node.id : null;
  const pick = (id: string | null) => { onClose(); c.chooseNode(rn, label, id); document.getElementById(anchor)?.focus(); };
  const keys = (e: KeyboardEvent) => {
    const items = [...(ref.current?.querySelectorAll<HTMLElement>("[role=menuitemradio]") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus(); }
    else if (e.key === "Home") { e.preventDefault(); items[0]?.focus(); }
    else if (e.key === "End") { e.preventDefault(); items[items.length - 1]?.focus(); }
  };
  const item = (id: string | null, title: string, detail: string) => (
    <div key={id ?? "auto"} class="mi" role="menuitemradio" aria-checked={picked === id} tabIndex={-1}
      onClick={(e) => { e.stopPropagation(); pick(id); }} onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); pick(id); } }}>
      <span class="ck" aria-hidden="true">{picked === id ? "✓" : ""}</span>
      <div><div>{title}</div><div class="muted">{detail}</div></div>
    </div>
  );
  const nearest = nearestNode(c.sel.era, rn.nodes)?.node ?? null;
  return (
    <div class="ev-menu" role="menu" aria-label={`${NODE_WORDS.chooserTitle}: ${label}`} ref={ref} tabIndex={-1} onKeyDown={keys} onClick={(e) => e.stopPropagation()}>
      <div class="mh">{NODE_WORDS.chooserTitle}</div>
      {item(null, NODE_WORDS.automatic, nearest ? nodeChoiceText(nearest, c.sel.era, c.today).title : "")}
      <div class="sep" />
      {rn.nodes.map((n) => { const t = nodeChoiceText(n, c.sel.era, c.today); return item(n.id, t.title, t.detail); })}
    </div>
  );
}
