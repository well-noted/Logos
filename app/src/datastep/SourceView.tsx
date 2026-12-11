// The Source view ("By source"): one row per dataset with its years on one shared axis, a checklist with totals, the terms
// sheet, the single press, the window of years, the rain choice (CHIRPS v3 preselected, v2 selectable) and the entry point
// to "Add mine…". One component, two hosts (the New place page's step 3, the Landscape tab's add mode): the host decides
// only the frame and the press (Next: Build, or Get). Everything it shows comes from the shared model (logic.ts) through
// sourceviewlogic.ts; it keeps no choices of its own except a toast-sized message and the Deep time chip. The host owns
// `selection` and gets every change through `onSelectionChange`, so switching to the Era view keeps it.

import "./datastep.css";
import "./sourceview.css";
import type { ComponentChildren } from "preact";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { Chip, LicenseChip } from "./chips";
import { Grayed, GrayedButton, LaterTag } from "./grayed";
import { CATALOG, NOT_CHECKED, formatYear, grayedFeature, offersFor, readYear, setYears, thisYear, toggleOffer } from "./logic";
import type { Area } from "./logic";
import { pct, widthPct } from "./partslogic";
import {
  ADDED_BY_YOU, ALWAYS_LABEL, NODE_KEY, ALWAYS_TIP, NO_CITATION, NO_LICENSE, OFFLINE_TITLE, TERMS_LATER_WHAT, WINDOW_LATER_WHAT, pressEvent, removeAdded, setAlways, sourceViewModel, termsFor, windowAfterKey,
  type AvailableRow, type QuietRow, type SourcePress, type SpanSpec, type TermsModel,
} from "./sourceviewlogic";
import type { Axis, CatalogSnapshot, DataHost, DataOffer, DataSelection, DownloadMode, EraWindow, WorldInfoWide } from "./types";
import { $t } from "../i18n";

export interface SourceViewFeatures {
  /** The terms sheet. False when the cut line drops it: "Read the terms" is drawn grayed. Default true. */
  terms?: boolean;
  /** "Run the model through…". False when the cut line drops it: drawn grayed. Default true. */
  window?: boolean;
}

export interface SourceViewProps {
  /** picker: step 3 of the New place page (nothing is fetched before Build). land: the Landscape tab's add mode. */
  host: DataHost;
  /** What the open model's folder holds. Null for a place that is not a model yet. */
  worldInfo: WorldInfoWide | null;
  /** The catalog made into rows for the area (offersFor). Leave it out and give `area` and `mode` instead. */
  offers?: DataOffer[];
  /** The area's edges, for coverage and sizes. */
  area?: Area | null;
  /** What this build can get: live, cut2 (rain grayed), cut3 (every Get grayed), offline. */
  mode?: DownloadMode;
  /** The user's choices, one shape for both views and both hosts. Nothing is ticked by default (see defaultSelection("sources", ...)). */
  selection: DataSelection;
  onSelectionChange: (next: DataSelection) => void;
  /** The one press: the Landscape tab's Get (one authorization per source) or the picker's Next: Build. Built like pressFor and buildPlanFor. */
  onPress: (e: SourcePress) => void;
  /** "Add mine…": the row, the footer button. Opens the add-a-file dialog. Left out: the entries are not drawn. */
  onAddMine?: () => void;
  /** The picker's Back. */
  onBack?: () => void;
  /** The Landscape tab's close button. */
  onClose?: () => void;
  /** Offline "Try again". */
  onRetry?: () => void;
  /** The host mounts the By era / By source switch here (a ViewSwitch). */
  switchSlot?: ComponentChildren;
  title?: string;
  subtitle?: string;
  features?: SourceViewFeatures;
  catalog?: CatalogSnapshot;
  today?: number;
}

const IconInfo = () => <span class="sv-i" aria-hidden="true">i</span>;

function Tick(p: { checked: boolean; radio: boolean; label: string; onToggle: () => void }) {
  return (
    <button type="button" role={p.radio ? "radio" : "checkbox"} aria-checked={p.checked} aria-label={p.label} class={`sv-cb ${p.radio ? "rd" : ""} ${p.checked ? "on" : ""}`} onClick={p.onToggle} />
  );
}

/** A row's years on the shared axis: a thin line, a filled stretch for a series, ticks for editions and held eras. */
export function SpanBar(p: { axis: Axis; span: SpanSpec; label?: string }) {
  const { axis, span } = p;
  return (
    <div class="sv-spanbar" role="img" aria-label={p.label ?? span.words}>
      <span class="ln" />
      {span.fill ? <span class={`fill ${span.fillHeld === false ? "get" : ""}`} style={{ left: pct(axis, span.fill[0]), width: widthPct(axis, span.fill[0], span.fill[1]) }} /> : null}
      {span.ticks.map((t) => <span key={t} class="tk" style={{ left: pct(axis, t) }} />)}
      {(span.nodes ?? []).map((n) => <span key={`${n.kind}${n.year}${n.label}`} class={`nd ${n.kind === "user" ? "user" : n.held ? "held" : "get"}`} style={{ left: pct(axis, n.year) }} title={n.label} />)}
    </div>
  );
}

const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), select:not([disabled]), [href], [tabindex]:not([tabindex="-1"])';

/** The terms sheet: each source's license and credit line in full; the one press is the authorization. */
function TermsSheet({ model, onClose }: { model: TermsModel; onClose: () => void }) {
  const sheet = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    (sheet.current?.querySelector<HTMLElement>("[data-first]") ?? sheet.current)?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); onClose(); return; }
      if (e.key !== "Tab" || !sheet.current) return;
      const items = [...sheet.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
      if (!items.length) return;
      const first = items[0], last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    };
    document.addEventListener("keydown", key, true);
    return () => { document.removeEventListener("keydown", key, true); before?.focus?.(); };
  }, []);
  return (
    <>
      <div class="ds-scrim" onClick={onClose} />
      <div class="ds-sheet sv-terms" role="dialog" aria-modal="true" aria-label={model.heading} ref={sheet} tabIndex={-1}>
        <div class="grip" aria-hidden="true" />
        <div class="dh"><h2>{model.heading}</h2><button type="button" class="x" data-first aria-label={$t("datastep.SourceView.close")} onClick={onClose}>×</button></div>
        <div class="db">
          {model.intro ? <p>{model.intro}</p> : null}
          {model.entries.map((e) => (
            <div class="sv-term" key={e.id}>
              <div class="hd"><b>{e.added ? <code>{e.title}</code> : e.title}</b><span class="grow" /><LicenseChip text={e.license} /></div>
              <p>{e.licenseFull}</p>
              <p class="muted">{$t("datastep.SourceView.credit_credit", { credit: e.credit })}</p>
              {e.added ? <p class="muted">{$t("datastep.SourceView.added_by_you_it_is_copied", { ADDED_BY_YOU: ADDED_BY_YOU })}</p> : null}
              {e.endNote ? <p class="warn">{e.endNote}</p> : null}
            </div>
          ))}
          <p class="small">{model.outro}</p>
        </div>
        <div class="df"><span class="grow" /><button type="button" class="ds-btn" onClick={onClose}>{$t("analysis.close")}</button></div>
      </div>
    </>
  );
}

/** One of the window's two thumbs: a slider on the shared axis, whole years, arrow keys. */
function Thumb(p: { axis: Axis; track: { current: HTMLDivElement | null }; year: number; label: string; min: number; max: number; lo: number; hi: number; onYear: (y: number) => void }) {
  const move = (y: number) => p.onYear(Math.max(p.lo, Math.min(p.hi, y)));
  const onPointer = (e: PointerEvent) => {
    const t = p.track.current;
    if (!t) return;
    const r = t.getBoundingClientRect();
    move(Math.round(p.axis.toY((e.clientX - r.left) / r.width)));
  };
  return (
    <span
      class="th" role="slider" tabIndex={0} aria-label={p.label} aria-valuemin={p.min} aria-valuemax={p.max} aria-valuenow={p.year} aria-valuetext={String(p.year)}
      style={{ left: pct(p.axis, p.year) }}
      onPointerDown={(e) => { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); e.preventDefault(); }}
      onPointerMove={(e) => { if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) onPointer(e); }}
      onKeyDown={(e) => {
        const y = windowAfterKey(p.year, e, { min: p.min, max: p.max });
        if (y !== null) { e.preventDefault(); move(y); }
      }}
    />
  );
}

function YearField(p: { value: number; label: string; today: number; onCommit: (y: number | null, text: string) => void }) {
  const [text, setText] = useState(String(p.value));
  useEffect(() => setText(String(p.value)), [p.value]);
  const commit = () => {
    const r = readYear(text, p.today);
    if (r.ok) p.onCommit(r.year, text); else { p.onCommit(null, text); setText(String(p.value)); }
  };
  return (
    <input
      class="sv-year" type="text" inputMode="numeric" aria-label={p.label} value={text}
      onInput={(e) => setText((e.currentTarget as HTMLInputElement).value)} onBlur={commit}
      onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); commit(); } else if (e.key === "Escape") setText(String(p.value)); }}
    />
  );
}

export function SourceView(props: SourceViewProps) {
  const today = props.today ?? thisYear();
  const mode = props.mode ?? "live";
  const catalog = props.catalog ?? CATALOG;
  const area = props.area ?? null;
  const feat = { terms: true, window: true, ...props.features };
  const offers = useMemo(() => props.offers ?? offersFor(area, mode, catalog), [props.offers, area?.west, area?.south, area?.east, area?.north, mode, catalog]);
  const sel = props.selection;
  const [deep, setDeep] = useState(false);
  const [terms, setTerms] = useState<{ only: string | null } | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const track = useRef<HTMLDivElement>(null);

  const m = useMemo(
    () => sourceViewModel({ host: props.host, state: props.worldInfo, offers, selection: sel, mode, area, deep, today, catalog }),
    [props.host, props.worldInfo, offers, sel, mode, area?.west, area?.south, area?.east, area?.north, deep, today, catalog],
  );
  const axis = m.axis;
  const picker = props.host === "picker";
  const title = props.title ?? (picker ? $t("datastep.SourceView.what_should_the_world_know") : $t("datastep.landpanel.data_for_this_model"));
  const set = (next: DataSelection) => { setMsg(null); props.onSelectionChange(next); };
  const tick = (id: string) => set(toggleOffer(sel, id, offers));
  const openTerms = (only: string | null) => feat.terms && setTerms({ only });
  const setWindow = (w: EraWindow) => { const r = setYears(sel, offers, w); props.onSelectionChange(r.sel); setMsg(r.message); };
  const fire = (kind: "get" | "next") => props.onPress(pressEvent({ kind, host: props.host, press: m.press, selection: sel, offers, mode, area }));
  const w = m.window;

  const sizeCell = (r: AvailableRow) => (
    <div class="sv-size"><b>{r.size.text}</b>{r.size.note ? <span class="muted">{r.size.note}</span> : null}</div>
  );

  const availableRowView = (r: AvailableRow) => {
    const off = r.grayedWords !== null;
    const body = (
      <div class={`sv-row ${r.ticked ? "ticked" : ""}`} key={r.id}>
        <div class="cb">{off ? <span class="sv-cb off" aria-hidden="true" /> : <Tick checked={r.ticked} radio={r.radio} label={$t("datastep.SourceView.get_product", { product: r.product })} onToggle={() => tick(r.id)} />}</div>
        <div class="sv-main">
          <div class="nm" onClick={off ? undefined : () => tick(r.id)}>{r.makes}{r.variable ? <span class="var"> → <code>{r.variable}</code></span> : null}</div>
          <div class="src"><b>{r.product}</b> · {r.resolution}</div>
          <div class="lic-row">
            <LicenseChip text={r.license} />
            {!off && feat.terms ? <button type="button" class="sv-link" onClick={() => openTerms(r.id)} aria-label={$t("datastep.SourceView.terms_of_product", { product: r.product })}><IconInfo /> {$t("datastep.SourceView.terms")}</button> : null}
          </div>
          {!off ? <div class="cred">{$t("datastep.SourceView.credit_credit", { credit: r.credit })}</div> : <div class="cred">{r.what ?? ""}</div>}
          {r.gets && !off ? <div class="cred">{r.gets}</div> : null}
          {r.endNote && !off ? <div class="sv-warn" role="note"><span aria-hidden="true">⚠</span> {r.endNote}</div> : null}
          {r.note && !off ? <div class="cred">{r.note}</div> : null}
          {r.nodeLine && !off ? <div class="sv-nodeline"><span class={r.nodeLine.picked ? "use picked" : "use"}>{r.nodeLine.line}</span>{r.nodeLine.distance ? <span class="muted"> · {r.nodeLine.distance}</span> : null}</div> : null}
        </div>
        <div class="span">{off ? <LaterTag words={r.grayedWords!} /> : <><SpanBar axis={axis} span={r.span} /><div class="ribtxt">{r.span.words}</div></>}</div>
        {off ? <div class="sv-size off">–</div> : sizeCell(r)}
      </div>
    );
    return off ? <Grayed key={r.id} what={r.what ?? undefined} words={r.grayedWords!}>{body}</Grayed> : body;
  };

  const quietRowView = (q: QuietRow, words: string = q.words) => (
    <Grayed key={q.id} what={q.what ?? undefined} words={words}>
      <div class="sv-row">
        <div class="cb"><span class="sv-cb off" aria-hidden="true" /></div>
        <div class="sv-main">
          <div class="nm">{q.title} <span class="var">{q.makes}</span></div>
          <div class="cred">{q.what ?? ""}{q.license ? ` · ${q.license}` : ""}</div>
        </div>
        <div class="span">{q.span ? <SpanBar axis={axis} span={q.span} /> : null}<LaterTag words={words} /></div>
        <div class="sv-size off">–</div>
      </div>
    </Grayed>
  );

  const addedRows = picker ? sel.added : [];

  return (
    <section class="sv" data-host={props.host} aria-label={$t("datastep.SourceView.data_by_source")}>
      <div class="sv-body">
        <header class="sv-head">
          <div class="t"><h2>{title}</h2>{props.subtitle ? <p class="sub">{props.subtitle}</p> : null}</div>
          <div class="corner">
            {props.switchSlot}
            {props.onClose ? <button type="button" class="sv-x" aria-label={$t("datastep.SourceView.close")} onClick={props.onClose}>×</button> : null}
          </div>
        </header>

        {m.offlineText ? (
          <div class="sv-banner" role="status">
            <div><b>{OFFLINE_TITLE}</b> {m.offlineText}</div>
            {props.onRetry ? <button type="button" class="ds-btn primary" onClick={props.onRetry}>{$t("getnetlogo.try_again")}</button> : null}
          </div>
        ) : null}

        <p class="sv-catalog"><IconInfo /> <span><b>{m.catalogLine}.</b> {$t("datastep.SourceView.sizes_marked_are_estimates_a_score")}</span></p>

        <div class="sv-chips">
          <span class="muted small">{$t("datastep.SourceView.years_shown")}</span>
          <Chip label={deep ? $t("datastep.SourceView.year_to_today", { year: "1900" }) : $t("datastep.SourceView.year_to_today", { year: formatYear(axis.start, today) })} pressed={!deep} onClick={() => setDeep(false)} />
          <Chip label={$t("datastep.SourceView.deep_time")} pressed={deep} onClick={() => setDeep(true)} />
          <Grayed inline what={grayedFeature("check-newer")?.what}><span class="ds-chip">{grayedFeature("check-newer")?.label ?? $t("datastep.SourceView.check_for_newer_data")}</span></Grayed>
        </div>

        <div class="sv-key" aria-label={$t("datastep.SourceView.where_data_can_be_had")}>
          {NODE_KEY.filter((k) => k.kind !== "user" || sel.added.length).map((k) => <span key={k.kind}><i class={`nd ${k.kind}`} />{k.text}</span>)}
        </div>

        <div class="sv-row axisrow" aria-hidden="true">
          <div class="cb" /><div class="sv-main" />
          <div class="span"><div class="sv-axis">{m.labels.map((l) => <span key={l.year} style={{ left: `${(l.fraction * 100).toFixed(2)}%` }}>{l.text}</span>)}{m.era !== null ? <i class="sv-era" style={{ left: pct(axis, m.era) }} /> : null}</div></div>
          <div class="sv-size" />
        </div>

        {m.folder.length ? (
          <>
            <h3 class="sv-grp">{$t("datastep.SourceView.in_this_model_s_folder")}<span class="cnt">{m.folderCount}</span></h3>
            {m.folder.map((f) => (
              <div class="sv-row" key={f.key}>
                <div class="cb"><span class="sv-check" aria-hidden="true">✓</span></div>
                <div class="sv-main">
                  <div class="nm"><code>{f.file}</code> <span class="var">{f.layersText}</span></div>
                  <div class={`cred ${f.hasSource ? "" : "missing"}`}>{f.source}</div>
                  <div class="lic-row"><LicenseChip text={f.license} /></div>
                </div>
                <div class="span"><SpanBar axis={axis} span={f.span} /><div class="ribtxt">{f.span.words}</div></div>
                <div class="sv-size"><span class="ok">{$t("datastep.SourceView.in_the_folder")}</span></div>
              </div>
            ))}
          </>
        ) : null}

        <h3 class="sv-grp">{$t("datastep.SourceView.available_for_this_area")}<span class="cnt">{$t("datastep.SourceView.nothing_ticked_until_you_tick_it")}</span></h3>
        {m.available.length ? m.available.map((b, i) => (b.kind === "rain"
          ? <div role="radiogroup" aria-label={$t("datastep.SourceView.rain_source")} key={`rain${i}`}>{b.rows.map(availableRowView)}</div>
          : availableRowView(b.rows[0]))) : <p class="sv-empty">{$t("datastep.SourceView.nothing_here_is_available_to_get")}</p>}
        {m.rainCoverage ? (
          <div class="sv-note" role="note">
            <span>{m.rainCoverage.text}</span>
            {m.rainCoverage.useId ? <button type="button" class="ds-btn" onClick={() => set(toggleOffer(sel, m.rainCoverage!.useId!, offers, true))}>{m.rainCoverage.useLabel}</button> : null}
            {props.onAddMine ? <button type="button" class="ds-btn" onClick={props.onAddMine}>{$t("datastep.layercard.add_my_data")}</button> : null}
          </div>
        ) : null}

        {addedRows.map((f) => (
          <div class="sv-row" key={f.name}>
            <div class="cb"><span class="sv-check" aria-hidden="true">+</span></div>
            <div class="sv-main">
              <div class="nm"><code>{f.name}</code> <span class="var">{f.kind} → <code>{f.variable}</code></span></div>
              <div class="cred">{f.source || NO_CITATION}</div>
              <div class="lic-row"><LicenseChip text={f.license || NO_LICENSE} /> <span class="muted small">{$t("datastep.SourceView.added_by_you_will_be_copied", { ADDED_BY_YOU: ADDED_BY_YOU })}</span></div>
            </div>
            <div class="span"><SpanBar axis={axis} span={{ fill: null, ticks: [], words: String(f.era), nodes: [{ year: f.era, from: f.era, to: f.era, kind: "user", held: true, label: `${f.era} · ${f.name}` }] }} /><div class="ribtxt">{f.era}</div></div>
            <div class="sv-size"><button type="button" class="sv-link" onClick={() => set(removeAdded(sel, f.name))}>{$t("aisettings.remove")}</button></div>
          </div>
        ))}

        {props.onAddMine ? (
          <div class="sv-row click" role="button" tabIndex={0} onClick={props.onAddMine} onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); props.onAddMine!(); } }}>
            <div class="cb"><span class="sv-plus" aria-hidden="true">+</span></div>
            <div class="sv-main">
              <div class="nm">{$t("datastep.landpanel.add_your_own_file")}</div>
              <div class="cred">{$t("datastep.SourceView.a_grid_or_a_year")}</div>
            </div>
            <div class="span" /><div class="sv-size" />
          </div>
        ) : null}

        {(() => {
          const body = (
            <div class={`sv-window ${w.enabled ? "" : "off"}`}>
              <div class="head">
                <b id="sv-win">{$t("datastep.SourceView.run_the_model_through")}</b><span class="grow" />
                {w.enabled ? (
                  <span class="yrs">
                    <YearField value={w.from} label={$t("datastep.SourceView.from_year")} today={today} onCommit={(y, text) => (y === null ? setMsg($t("datastep.SourceView.text_isn_t_a_year", { text: text.trim(), example: "1981" })) : setWindow({ from: y, to: w.to }))} />
                    <span> to </span>
                    <YearField value={w.to} label={$t("datastep.SourceView.to_year")} today={today} onCommit={(y, text) => (y === null ? setMsg($t("datastep.SourceView.text_isn_t_a_year", { text: text.trim(), example: "2020" })) : setWindow({ from: w.from, to: y }))} />
                  </span>
                ) : <span class="muted small">{w.disabledWords}</span>}
              </div>
              <div class="trk" ref={track} aria-labelledby="sv-win">
                <span class="ln" />
                {w.enabled ? (
                  <>
                    <span class="sel" style={{ left: pct(axis, w.from), width: widthPct(axis, w.from, w.to) }} />
                    <Thumb axis={axis} track={track} year={w.from} label={$t("datastep.SourceView.run_from_year")} min={w.min} max={w.max} lo={w.min} hi={w.to} onYear={(y) => setWindow({ from: y, to: w.to })} />
                    <Thumb axis={axis} track={track} year={w.to} label={$t("datastep.SourceView.run_to_year")} min={w.min} max={w.max} lo={w.from} hi={w.max} onYear={(y) => setWindow({ from: w.from, to: y })} />
                  </>
                ) : null}
              </div>
              <div class="muted small" aria-live="polite">{msg ?? (w.enabled ? `${w.overlap ?? ""} ${w.helper}`.trim() : w.helper)}</div>
            </div>
          );
          return feat.window ? body : <Grayed what={WINDOW_LATER_WHAT} tag>{body}</Grayed>;
        })()}

        {m.quiet.unchecked.length ? <h3 class="sv-grp">{$t("datastep.SourceView.not_yet_checked_by_the_logos")}</h3> : null}
        {m.quiet.unchecked.map((q) => quietRowView(q, NOT_CHECKED))}
        {m.quiet.later.length ? (
          <details class="sv-fold" data-tour="datastep.later">
            <summary>{$t("datastep.SourceView.coming_later_count", { count: m.quiet.later.length })}</summary>
            {m.quiet.later.map((q) => quietRowView(q))}
          </details>
        ) : null}

        <details class="sv-fold">
          <summary>{$t("datastep.SourceView.not_available_here_count", { count: m.quiet.unavailable.length })}</summary>
          <div class="fb small">
            {m.quiet.unavailable.length ? m.quiet.unavailable.map((q) => <div key={q.id}><b>{q.title}</b>: {q.words}</div>) : $t("datastep.SourceView.every_source_in_the_catalog")}
          </div>
        </details>
        <details class="sv-fold">
          <summary>{$t("datastep.SourceView.not_in_the_first_set_and", { count: m.excluded.length })}</summary>
          <div class="fb small">{m.excluded.map((x) => <div key={x.title}><b>{x.title}</b>: {x.why}</div>)}</div>
        </details>

        <div class="sv-foot">
          {props.onAddMine ? <button type="button" class="ds-btn" onClick={props.onAddMine}>{$t("datastep.SourceView.add_mine")}</button> : null}
          <GrayedButton label={$t("datastep.SourceView.find_me_data_on_this")} what={grayedFeature("find-data")?.what} tag={false} />
          <span class="grow" />
          {picker && props.onBack ? <button type="button" class="ds-btn" onClick={props.onBack}>{$t("newplace.page.back")}</button> : null}
        </div>

        <div class="sv-press" role="group" aria-label={$t("datastep.SourceView.get_data")}>
          <div class="sv-totals">
            <b>{m.press.totals.text}</b>
            {feat.terms
              ? <button type="button" class="ds-btn small" onClick={() => openTerms(null)}>{$t("datastep.SourceView.read_the_terms")}</button>
              : <GrayedButton label={$t("datastep.SourceView.read_the_terms")} what={TERMS_LATER_WHAT} />}
          </div>
          {m.ui.line ? <p class="line">{m.ui.line}</p> : null}
          {m.nodeNotes.length ? <p class="line">{m.nodeNotes.join(" ")}</p> : null}
          <div class="row">
            {mode !== "cut3" ? (
              <label class="sv-always" title={ALWAYS_TIP}><input type="checkbox" checked={sel.always} aria-describedby="sv-always-tip" onChange={(e) => set(setAlways(sel, (e.currentTarget as HTMLInputElement).checked))} /> {ALWAYS_LABEL}<span id="sv-always-tip" class="sv-sr">{ALWAYS_TIP}</span></label>
            ) : null}
            <span class="grow" />
            {m.ui.note ? <span class="muted small">{m.ui.note}</span> : null}
            {m.ui.get ? (
              m.ui.get.grayed
                ? <GrayedButton label={m.ui.get.label} what={$t("datastep.SourceView.getting_data_from_the_internet")} />
                : (
                  <button
                    type="button" class={`ds-btn ${m.ui.get.enabled ? "primary" : ""}`} aria-disabled={m.ui.get.enabled ? undefined : "true"} title={m.ui.get.tooltip ?? undefined}
                    onClick={() => { if (m.ui.get!.enabled) fire("get"); }}
                  >{m.ui.get.label}</button>
                )
            ) : null}
            {m.ui.next ? <button type="button" class="ds-btn primary" onClick={() => fire("next")}>{m.ui.next.label}</button> : null}
          </div>
        </div>
      </div>
      {terms ? <TermsSheet model={termsFor({ offers, selection: sel, state: props.worldInfo, host: props.host, only: terms.only })} onClose={() => setTerms(null)} /> : null}
    </section>
  );
}
