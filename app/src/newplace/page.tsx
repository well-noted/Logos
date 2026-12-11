// The New place page: a document tab, "New place", with four steps, Where · Detail · Data ·
// Build. Map on the left for every step; the card on the right holds the step. Nothing is written or fetched before the
// one press in step 4, which makes the model, copies your files, runs the Gets and hands off to the Landscape tab.

import "./newplace.css";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { closeDoc, showToast } from "../state";
import { featureOn } from "../features";
import { hostLacks, ipc } from "../ipc";
import { areaFromText, areaProblem, defaultModelName, estimateGrid, sizeClassOf } from "./placelogic";
import { PlaceDetail, PlaceEdges, PlaceMap, textFromArea } from "./placepicker";
import { CATALOG, buildPlanFor, defaultSelection, offersFor } from "../datastep/logic";
import { EraView } from "../datastep/EraView";
import { SourceView } from "../datastep/SourceView";
import { ViewSwitch } from "../datastep/ViewSwitch";
import { ViewChooser } from "../datastep/ViewChooser";
import { usePlaceDataView } from "../datastep/placeview";
import { Grayed } from "../datastep/grayed";
import { RainSourceList } from "../datastep/RainSourceList";
import type { DataSelection } from "../datastep/types";
import {
  NOTHING_HERE, STEPS, areaKey, bboxOfCorners, buildRows, canEnter, downloadModeFor, fileStem, filesForPlan, nextStep, nothingForArea, placeLineFor, prevStep, railKey,
  railStates, staleFiles, stepIndex, stepProblem, withCarried, type BuildRow, type PendingAddFile, type StepFacts, type StepId,
} from "./logic";
import { ADD_FILE_COMING, addFileAvailable, newPlaceStandalone, online, openAddFileFor, pendingInbox, recheckOnline } from "./hooks";
import {
  build, buildPhase, buildWithout, cancelBuild, carried, carryEntry, dropEntry, edges, resetPage, retry, selection, sliderPos, startBuild, step, summary,
  patchSizeM as currentPatch, waitingForSave, shownFolder, prepareFolder,
} from "./store";
import { placeAvailable } from "../state";
import { $t } from "../i18n";

export interface NewPlacePageProps {
  /** Checked "Add my own file" entries to carry until Build (the PendingAddFile shape); also `addPendingFile()` in hooks.ts. */
  pending?: PendingAddFile[];
}

/** The page as a document tab beside an open model. */
export function NewPlaceDoc(props: NewPlacePageProps) {
  return <NewPlacePage {...props} />;
}

/** The page on the start screen, when no model is open. */
export function NewPlaceStandalone(props: NewPlacePageProps) {
  return <div class="np-solo"><NewPlacePage {...props} /></div>;
}

function NewPlacePage(props: NewPlacePageProps) {
  const dataView = usePlaceDataView();
  const card = useRef<HTMLDivElement>(null);
  const rail = useRef<HTMLOListElement>(null);
  const [fitRequest, setFitRequest] = useState(0);

  const e = edges.value;
  const area = useMemo(() => areaFromText(e), [e.west, e.south, e.east, e.north]);
  const problem = area ? areaProblem(area) : null;
  const valid = !!area && !problem;
  const patch = currentPatch();
  const key = valid ? areaKey(area, patch) : "";

  // Make the folder the Save window will open in now, so the page can name it.
  useEffect(() => { prepareFolder(); }, []);

  // The host's exact grid a moment after the last change; an estimate meanwhile and if it can't answer.
  useEffect(() => {
    if (!valid || !area) { summary.value = null; return; }
    let stale = false;
    const t = setTimeout(() => {
      ipc.placeSummary(area, patch).then((s) => { if (!stale && s) summary.value = { ...s, key }; }).catch(() => { if (!stale) summary.value = null; });
    }, 250);
    return () => { stale = true; clearTimeout(t); };
  }, [key]);
  const exact = valid && summary.value?.key === key ? summary.value : null;
  const grid = exact ?? (valid && area ? estimateGrid(area, patch) : null);
  const klass = exact ? exact.sizeClass : sizeClassOf(grid?.patches ?? 0);

  const b = build.value;
  const phase = buildPhase();
  const building = !!b && phase !== "ready";
  const facts: StepFacts = { edges: e, patchSizeM: patch, exactPatches: exact?.patches ?? null, canCreate: placeAvailable(), building };
  const at = step.value;

  // What getting data can do in this build: downloads and rain are build features; offline wins.
  const mode = downloadModeFor({ online: online.value, fetch: featureOn("real-places-fetch") && !hostLacks("real_places_import"), rain: featureOn("real-places-rain") });
  // Sizes are for the tiles the host will fetch: those under its grid, which reaches past the typed box by up to a patch.
  const sizeArea = exact ? bboxOfCorners(exact.gridLonLat as [number, number][]) : valid ? area : null;
  const offers = useMemo(() => offersFor(sizeArea, mode), [key, mode, !!exact]);

  // Step 3's choices start once, for the view in use; switching views keeps them.
  useEffect(() => {
    if (at === "data" && selection.value === null) selection.value = defaultSelection(dataView.view, { state: null, offers });
  }, [at]);
  // Files handed in (the prop, or addPendingFile) join the carried list against the current area.
  useEffect(() => {
    const incoming = [...(props.pending ?? []), ...pendingInbox.value];
    if (!incoming.length || !key) return;
    for (const p of incoming) { const err = carryEntry(p, key); if (err) showToast(err); }
    pendingInbox.value = [];
  }, [props.pending, pendingInbox.value, key]);

  const sel: DataSelection | null = selection.value ? withCarried(selection.value, carried.value, key) : null;
  const stale = staleFiles(carried.value, key);
  const setSel = (next: DataSelection) => {
    // A file removed in a view leaves the carried list too.
    for (const c of carried.value) if (c.checkedFor === key && !next.added.some((f) => f.name === c.entry.summary.name)) dropEntry(c.entry.layer.name);
    selection.value = next;
  };

  const go = (s: StepId | null) => { if (s && canEnter(s, facts)) step.value = s; };
  // Focus rule: a new step puts focus on its heading, so a screen reader reads where it is and Tab goes on from there.
  useEffect(() => {
    const h = card.current?.querySelector<HTMLElement>("h2");
    if (h) { h.tabIndex = -1; h.focus({ preventScroll: true }); }
  }, [at]);

  const placeLine = grid && area ? placeLineFor(area, patch, grid) : null;
  const onAddMine = addFileAvailable() && valid && area
    ? async () => {
      const r = await openAddFileFor({ area, patchSizeM: patch, taken: carried.value.map((c) => c.entry.layer.name) });
      if (r) { const err = carryEntry(r, key); showToast(err ?? "Will be copied into the model's folder at Build."); }
    }
    : undefined;

  const close = () => {
    if (b?.busy) return;
    resetPage();
    if (newPlaceStandalone.value) newPlaceStandalone.value = false;
    else closeDoc("newplace");
  };

  const states = railStates(at, facts);
  const onRailKey = (ev: KeyboardEvent, i: number) => {
    const n = railKey(ev.key, i);
    if (n === null) return;
    ev.preventDefault();
    rail.current?.querySelectorAll<HTMLButtonElement>("button")[n]?.focus();
  };

  const next = nextStep(at, facts);
  const back = prevStep(at, facts);
  const nextTip = stepProblem(at, facts);

  return (
    <div class="np-page" data-tour="newplace.page">
      <header class="np-head">
        <h1 class="np-title">{$t("newplace.page.new_place")}</h1>
        <ol class="np-rail" aria-label={`Step ${stepIndex(at) + 1} of 4`} ref={rail}>
          {STEPS.map((s, i) => (
            <li class={`np-st ${states[i]}`}>
              <button type="button" aria-current={states[i] === "on" ? "step" : undefined} disabled={states[i] === "locked"}
                tabIndex={states[i] === "on" ? 0 : -1} data-tour={`newplace.step-${s.id}`}
                title={states[i] === "locked" ? "Finish the steps before it first" : undefined}
                onClick={() => go(s.id)} onKeyDown={(ev) => onRailKey(ev, i)}>
                <span class="n" aria-hidden="true">{states[i] === "done" ? "✓" : i + 1}</span>{s.name}
                {states[i] === "done" && <span class="sr-only"> {$t("newplace.page.done")}</span>}
              </button>
              {i < STEPS.length - 1 && <span class="bar" aria-hidden="true" />}
            </li>
          ))}
        </ol>
        <span class="np-grow" />
        <button class="btn" onClick={close} disabled={!!b?.busy} title={b?.busy ? "Wait for Build, or press Cancel in the list" : "Close this page; nothing is made"}>{$t("newplace.page.close")}</button>
      </header>

      <div class={`np-body step-${at}`}>
        <PlaceMap area={valid ? area : null} grid={exact ? exact.gridLonLat : null} canDraw={at === "where"} online={online.value}
          onRetryOnline={() => { recheckOnline(); }} fitRequest={fitRequest}
          onBox={(a) => { edges.value = textFromArea(a); }} />

        <section class="np-card" ref={card} aria-label={`Step ${stepIndex(at) + 1}, ${STEPS[stepIndex(at)]!.name}`}>
          {at === "where" && <>
            <h2>Where is the world?</h2>
            <p class="muted small np-lead">Draw a box on the map, or type its four edges. Nothing is downloaded yet; the world is laid on these real coordinates.</p>
            <PlaceEdges edges={e} onEdges={(x) => { edges.value = x; }} onTyped={() => { if (valid) setFitRequest((n) => n + 1); }} problem={problem} />
          </>}

          {at === "detail" && <>
            <h2>How fine is the world?</h2>
            <p class="muted small np-lead">{$t("newplace.page.each_patch_is_a_square_of")}</p>
            <PlaceDetail pos={sliderPos.value} onPos={(n) => { sliderPos.value = n; }} grid={grid} klass={klass}
              exact={exact ? { utmZone: exact.utmZone, south: exact.south, areaKm2: exact.areaKm2 } : null} />
          </>}

          {at === "data" && sel && <>
            <ViewChooser />
            {nothingForArea(offers) && mode !== "cut3" && (
              <div class="np-note" role="note"><strong>{NOTHING_HERE.title}</strong> {NOTHING_HERE.text}</div>
            )}
            {dataView.view === "sources" ? (
              <SourceView host="picker" worldInfo={null} offers={offers} area={sizeArea} mode={mode} selection={sel} onSelectionChange={setSel}
                subtitle={placeLine ?? undefined} onPress={() => go("build")} onAddMine={onAddMine} onBack={() => go("detail")} onRetry={() => { recheckOnline(); }}
                switchSlot={<ViewSwitch value={dataView.view} onChange={(v) => void dataView.setView(v)} />} />
            ) : (
              <EraView host="picker" worldInfo={null} offers={offers} area={sizeArea} mode={mode} selection={sel} onSelectionChange={setSel}
                placeLine={placeLine} onPress={() => go("build")} onAddMine={onAddMine} onBack={() => go("detail")} onRetry={() => { recheckOnline(); }}
                onToast={(t) => showToast(t)} catalogAsOf={CATALOG.asOf}
                switchSlot={<ViewSwitch value={dataView.view} onChange={(v) => void dataView.setView(v)} />} />
            )}
            <RainSourceList area={valid ? area : null} offers={offers} selection={sel} onSelectionChange={setSel} onBox={(a) => { edges.value = textFromArea(a); }} />
            {!addFileAvailable() && (
              <p class="small muted np-addcoming"><Grayed inline what="Add a map grid or a date,value table you have the right to use."><span class="ds-btn later-btn">{$t("newplace.page.add_my_own_file")}</span></Grayed> {ADD_FILE_COMING}</p>
            )}
          </>}

          {at === "build" && area && grid && (
            <BuildStep area={area} sizeArea={sizeArea} patch={patch} placeLine={placeLine ?? ""} selection={sel ?? defaultSelection(dataView.view, { state: null, offers })}
              view={dataView.view} offers={offers} mode={mode} staleNames={stale.map((c) => c.entry.fileName)} onBack={() => go("data")} />
          )}

          {(at === "where" || at === "detail") && (
            <div class="np-actions">
              {back && <button class="btn" onClick={() => go(back)}>{$t("newplace.page.back")}</button>}
              <span class="np-grow" />
              <button class="btn primary" disabled={!next} title={nextTip ?? undefined} data-tour="newplace.next" onClick={() => go(next)}>
                Next: {STEPS[stepIndex(at) + 1]!.name}
              </button>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}

// ---- step 4 ---------------------------------------------------------------------------------------------------------------

function BuildStep(p: {
  area: NonNullable<ReturnType<typeof areaFromText>>; sizeArea: { west: number; south: number; east: number; north: number } | null; patch: number; placeLine: string; selection: DataSelection;
  view: "eras" | "sources"; offers: ReturnType<typeof offersFor>; mode: ReturnType<typeof downloadModeFor>; staleNames: string[]; onBack: () => void;
}) {
  const b = build.value;
  const phase = buildPhase();
  const plan = useMemo(() => buildPlanFor({ view: p.view, selection: p.selection, offers: p.offers, mode: p.mode, area: p.sizeArea ?? p.area }), [p.view, p.selection, p.offers, p.mode, p.area, p.sizeArea]);
  const previewName = fileStem(defaultModelName(p.area));
  const rows: BuildRow[] = b ? b.rows : buildRows(plan, previewName);
  const ready = !b || phase === "ready";
  const canCreate = placeAvailable();
  const press = async () => {
    const files = filesForPlan(plan, carried.value);
    await startBuild({ plan, area: p.area, patchSizeM: p.patch, placeLine: p.placeLine, files });
  };
  const heading = phase === "creating" || phase === "working" ? "Building…" : phase === "stopped" ? "Something did not arrive" : "Build the world";

  return (
    <div class="np-build" aria-busy={phase === "creating" || phase === "working"}>
      <h2>{heading}</h2>
      <p class="muted small np-lead">{p.placeLine}{plan.request.era ? ` · ${plan.request.era >= new Date().getFullYear() ? "Today" : plan.request.era}` : ""}</p>
      {p.mode === "offline" && ready && (
        <div class="np-banner" role="status">
          <span><strong>{$t("newplace.page.you_re_offline")}</strong> {$t("newplace.page.getting_data_works_when_you_re")}</span>
          <button class="btn small" onClick={() => { recheckOnline(); }}>{$t("newplace.page.try_again")}</button>
        </div>
      )}
      <ul class="np-plist" aria-label={$t("newplace.page.what_build_makes")}>
        {rows.map((r) => <BuildRowItem row={r} canAct={!b?.busy} />)}
        {plan.flat && ready && (
          <li class="np-pitem">
            <span class="np-ic" aria-hidden="true">ⓘ</span>
            <div><b>{$t("newplace.page.a_flat_world")}</b><div class="small muted">Labeled “{plan.flatLabel}”. {p.mode === "cut3" ? "Getting elevation and rain: Coming soon." : "Nothing ticked to get."}</div></div>
            <span />
          </li>
        )}
        {ready && (
          <li class="np-pitem">
            <span class="np-ic" aria-hidden="true">✎</span>
            <div><b>{$t("newplace.page.write_the_credits")}</b><div class="small muted">{$t("newplace.page.attribution_md_a_dictionary_per_file")}</div></div>
            <span />
          </li>
        )}
      </ul>
      {p.staleNames.length > 0 && ready && (
        <p class="small pp-caution" role="note">Checked for another area or patch size, so not added at Build: {p.staleNames.join(", ")}. Add {p.staleNames.length === 1 ? "it" : "them"} again from the Data panel.</p>
      )}
      {ready && plan.terms.length > 0 && (
        <details class="np-terms"><summary>{$t("newplace.page.read_the_terms")}</summary>
          <ul>{plan.terms.map((t) => <li><b>{t.title}</b>: {t.license}. {t.credit}{t.endNote ? ` ${t.endNote}` : ""}</li>)}</ul>
          <p class="small muted">{$t("newplace.page.logos_itself_uploads_nothing")}</p>
        </details>
      )}

      <div class="np-press">
        {waitingForSave.value && <p class="line" role="status"><b>{$t("newplace.page.a_save_window_is_open_and")}</b> {$t("newplace.page.it_may_be_behind_this_window", { shownFolder: shownFolder() })}</p>}
        {ready && <>
          <p class="line">{plan.line}</p>
          <p class="small muted">{$t("newplace.page.build_opens_a_save_window_first", { previewName: previewName, shownFolder: shownFolder() })}</p>
          <div class="np-actions">
            <button class="btn" onClick={p.onBack}>{$t("newplace.page.back")}</button>
            <span class="np-grow" />
            <button class="btn primary" disabled={!canCreate || !!b?.busy} data-tour="newplace.build" onClick={() => void press()}
              title={canCreate ? "Choose where to save, then make the model and get the data" : "This build of Logos can't make a model from a place yet."}>{plan.button}</button>
          </div>
        </>}
        {(phase === "creating" || phase === "working") && <>
          <p class="line">Cancel stops the download that is running. The model keeps what has arrived; the list says what is missing.</p>
          <div class="np-actions">
            <span class="np-grow" />
            <button class="btn" disabled={!b?.job} data-tour="newplace.cancel" onClick={() => void cancelBuild()}>{$t("newplace.page.cancel")}</button>
          </div>
        </>}
        {phase === "stopped" && <>
          <p class="line">{$t("newplace.page.the_model_is_made_and_open")}</p>
          <div class="np-actions">
            <span class="np-grow" />
            <button class="btn" onClick={() => buildWithout()}>{$t("newplace.page.build_without_it")}</button>
            <button class="btn primary" onClick={() => void retry()}>{$t("newplace.page.try_again")}</button>
          </div>
        </>}
      </div>
    </div>
  );
}

const ICON: Record<BuildRow["kind"], string> = { create: "▣", get: "⤓", copy: "⧉" };
function BuildRowItem({ row, canAct }: { row: BuildRow; canAct: boolean }) {
  const st = row.state;
  return (
    <li class={`np-pitem ${st}`} data-row={row.id}>
      <span class={`np-ic ${st === "done" ? "ok" : st === "failed" || st === "cancelled" ? "bad" : ""}`} aria-hidden="true">{st === "done" ? "✓" : st === "failed" ? "!" : ICON[row.kind]}</span>
      <div>
        <b>{row.title}</b>
        <div class="small muted">{row.detail}</div>
        {(st === "running" || st === "throttled") && row.fraction !== null && (
          <div class="np-pbar" role="progressbar" aria-label={row.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(row.fraction * 100)}><i style={{ width: `${(row.fraction * 100).toFixed(1)}%` }} /></div>
        )}
        {row.card && (
          <div class={`np-rowcard ${st}`} role={st === "failed" ? "alert" : "status"}>
            <strong>{row.card.title}</strong> {row.card.text}
            {(st === "failed" || st === "cancelled") && row.kind !== "create" && (
              <div class="np-rowacts">
                <button class="btn small primary" disabled={!canAct} onClick={() => void retry(row.id)}>{st === "cancelled" ? "Get again" : "Try again"}</button>
              </div>
            )}
          </div>
        )}
      </div>
      <span class="small np-pr">{st === "waiting" ? row.size : st === "running" || st === "throttled" ? row.progress ?? "…" : st === "done" ? "done" : st === "skipped" ? "left out" : st === "cancelled" ? "stopped" : st === "failed" ? "not added" : ""}</span>
    </li>
  );
}
