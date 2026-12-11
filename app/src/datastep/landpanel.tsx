// The data panel on the Landscape tab, for a model that already exists (add mode: one shared component, hosted here and
// on the New place page). The Data panel mounts the Era view or the Source view by the "By era / By source" setting, with
// host "land": the folder is real (`landscape_world_info`), and the press gets data now through the real-places commands
// (landhost.ts). The pure parts are in landlogic.ts.

import "./datastep.css";
import "./landcards.css";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { openAddHub } from "../addhub/open";
import { addPlaceAvailable, openAddPlace } from "../addhub/registry";
import { runButtons } from "../landscape/player";
import { model, pressButton, saveModelAs, showToast } from "../state";
import { GrayedButton } from "./grayed";
import { EraView } from "./EraView";
import { SourceView } from "./SourceView";
import { RainSourceList } from "./RainSourceList";
import { OpenDataLive } from "../settings/opendata";
import { erasOf } from "./rainsources";
import { ViewChooser } from "./ViewChooser";
import { ViewSwitch } from "./ViewSwitch";
import { BuildCard, GetRows, WorldCard } from "./landcards";
import { addFileAvailable, openAddFile } from "./hooks";
import { landHost } from "./landhost";
import {
  areaFromPlace, downloadModeFor, gotLine, panelStateFor, placeLineFor, runSummary, worldCardFor, type GetRun, type LandCaps,
} from "./landlogic";
import { useGetRun } from "./landrun";
import { dismissHandoff, heldSelection, holdSelection, landPanel, landWorldStamp, type LandHandoff } from "./landstate";
import { defaultSelection, loadWorldInfo, offersFor, setEraSet, toggleOffer, type DataSelection, type PressItem, type WorldInfoWide } from "./index";
import { usePlaceDataView } from "./placeview";
import { $t } from "../i18n";

/** "Open the map" on the Landscape tab: a counter the tab watches (the tab owns the map). */
export const landMapRequest = signal(0);

const online = () => (typeof navigator === "undefined" ? true : navigator.onLine !== false);

function useOnline(): [boolean, () => void] {
  const [on, setOn] = useState(online());
  useEffect(() => {
    const up = () => setOn(true), down = () => setOn(false);
    window.addEventListener("online", up);
    window.addEventListener("offline", down);
    return () => { window.removeEventListener("online", up); window.removeEventListener("offline", down); };
  }, []);
  return [on, () => setOn(online())];
}

/** What the folder holds and what this build can get, read when the panel opens and again after a Get. */
function useLand(id: number) {
  const [info, setInfo] = useState<WorldInfoWide | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [caps, setCaps] = useState<LandCaps | null>(null);
  const [again, setAgain] = useState(0);
  const stamp = landWorldStamp.value;
  useEffect(() => {
    let live = true;
    setLoaded(false);
    void Promise.all([loadWorldInfo(id), landHost().capabilities(id).catch((): LandCaps => ({ get: false, rain: false }))]).then(([w, c]) => {
      if (!live) return;
      setInfo(w); setCaps(c); setLoaded(true);
    });
    return () => { live = false; };
  }, [id, again, stamp]);
  return { info, setInfo, loaded, caps, reload: () => setAgain((n) => n + 1) };
}

/** Run as built: setup, then go (the model's own buttons, as the bar on this tab does). */
export async function runAsBuilt(): Promise<void> {
  const m = model.peek();
  if (!m) return;
  const b = runButtons(m.widgets);
  if (!b.setup && !b.go) { showToast($t("datastep.landpanel.this_model_has_no_setup_and")); return; }
  if (b.setup) await pressButton(b.setup.index);
  if (b.go) await pressButton(b.go.index);
}

// ---- the Data panel ------------------------------------------------------------------------------------------------------

export function LandDataPanel(p: { id: number; path: string; name: string; onClose: () => void }) {
  const { view, setView } = usePlaceDataView();
  const land = useLand(p.id);
  const [isOnline, recheck] = useOnline();
  const [said, setSaid] = useState<string | null>(null);
  const [sel, setSel] = useState<DataSelection | null>(null);
  const request = landPanel.value;

  const get = useGetRun(p.id, {
    onInfo: (w) => { if (w) land.setInfo(w); else land.reload(); },
    onFinished: (run, items) => {
      if (runSummary(run).allDone) { setSaid(gotLine(items)); }
      land.reload();
    },
  });

  const state = panelStateFor({ path: p.path, info: land.info, loaded: land.loaded });
  const mode = downloadModeFor({ online: isOnline, caps: land.caps });
  const area = areaFromPlace(land.info?.place ?? null);
  const offers = useMemo(() => offersFor(area, mode), [area?.west, area?.south, area?.east, area?.north, mode]);

  // The choices: held per model, so closing and reopening the panel (or switching views) keeps them.
  useEffect(() => {
    if (state.kind !== "ready" || sel) return;
    setSel(heldSelection(p.id) ?? defaultSelection(view, { state: land.info, offers }));
  }, [state.kind, sel, p.id]);
  const change = (next: DataSelection) => { setSel(next); holdSelection(p.id, next); };

  // "Use this data" from the Module Library opens the panel with a source ticked.
  const ticked = useRef(0);
  useEffect(() => {
    if (!sel || !request.tick || ticked.current === request.n) return;
    ticked.current = request.n;
    change(toggleOffer(sel, request.tick, offers, true));
  }, [sel, request.n]);

  const doGet = (items: PressItem[]) => { const g = items.filter((i) => i.kind === "get"); if (g.length) { setSaid(null); get.start(g); } };
  const setSet = async (name: string) => { const w = await setEraSet(p.id, name); if (w) land.setInfo(w); };
  const addMine = addFileAvailable() ? () => openAddFile({ era: sel?.era }) : undefined;
  const switcher = <ViewSwitch value={view} onChange={(v) => void setView(v)} />;
  const busy = !!get.run && !get.run.finished;

  return (
    <aside class="lnd-panel" role="complementary" aria-label={$t("datastep.landpanel.data_for_this_model")} data-tour="datastep.land-panel">
      {state.kind === "loading" ? <p class="muted" role="status">{$t("datastep.landpanel.reading_this_model_s_folder")}</p> : null}
      {state.kind === "untitled" || state.kind === "no-place" ? (
        <section class="lnd-card lnd-empty" aria-label={state.title}>
          <div class="lnd-head"><h2>{$t("datastep.landpanel.data_for_this_model")}</h2><span class="grow" /><button type="button" class="lnd-x" aria-label={$t("datastep.landpanel.close_the_data_panel")} onClick={p.onClose}>×</button></div>
          <p><b>{state.title}</b> {state.text}</p>
          <div class="row">
            {state.kind === "untitled"
              ? <button type="button" class="ds-btn primary" onClick={() => void saveModelAs()}>{state.button}</button>
              : addPlaceAvailable()
                ? <button type="button" class="ds-btn primary" onClick={() => { p.onClose(); openAddPlace(); }}>{state.button}</button>
                : <>
                    <button type="button" class="ds-btn" aria-disabled="true" aria-describedby="lnd-place-why" title={$t("datastep.landpanel.coming_after_the_release")}>{state.button}</button>
                    <span id="lnd-place-why" class="muted small">{$t("datastep.landpanel.coming_after_the_release")}</span>
                  </>}
          </div>
        </section>
      ) : null}
      {state.kind === "ready" && sel ? (
        <>
          <ViewChooser />
          <div class="lnd-ro" data-tour="datastep.land-place">
            <span><b>{$t("datastep.landpanel.place")}</b> <span class="muted">{placeLineFor(land.info) ?? ""}</span></span>
            <button type="button" class="ds-btn" onClick={() => { landMapRequest.value += 1; }}>{$t("datastep.landpanel.open_the_map")}</button>
            <span class="muted small" title={$t("datastep.landpanel.changing_a_model_s_place_comes")}>{$t("datastep.landpanel.changing_the_place_coming_after")}</span>
          </div>
          {get.run ? (
            <div class="lnd-sticky">
              <section class="lnd-card" aria-label={$t("datastep.landpanel.getting_data")}>
                <h2>{runSummary(get.run).active ? $t("datastep.landpanel.getting_data_2") : runSummary(get.run).allDone ? $t("datastep.landpanel.got_it") : $t("datastep.landpanel.not_everything_came")}</h2>
                <GetRows run={get.run} onCancel={get.cancel} onRetry={get.retry} />
                {get.run.finished ? <div class="lnd-foot"><span class="grow" /><button type="button" class="ds-btn" onClick={get.clear}>{$t("dialog.ok")}</button></div> : <div class="lnd-foot"><span class="muted small">{$t("datastep.landpanel.cancel_keeps_what_has_arrived")}</span><span class="grow" /><button type="button" class="ds-btn" disabled={get.run.cancelling} onClick={get.cancel}>{get.run.cancelling ? $t("datastep.landpanel.stopping") : $t("aisettings.cancel")}</button></div>}
              </section>
            </div>
          ) : null}
          {said && !busy ? <div class="lnd-said" role="status"><span class="grow">{said}</span><button type="button" aria-label={$t("datastep.landpanel.dismiss")} onClick={() => setSaid(null)}>×</button></div> : null}
          {view === "eras" ? (
            <EraView
              host="land" worldInfo={land.info} offers={offers} mode={mode} area={area} selection={sel} onSelectionChange={change}
              onPress={(e) => { if (e.host === "land") doGet(e.press.items); }}
              onSetEraSet={setSet} onAddMine={addMine} onRetry={() => { recheck(); land.reload(); }} onClose={p.onClose}
              switchSlot={switcher}
            />
          ) : (
            <>
              <SourceView
                host="land" worldInfo={land.info} offers={offers} area={area} mode={mode} selection={sel} onSelectionChange={change}
                onPress={(e) => { if (e.kind === "get") doGet(e.press.items); }}
                onAddMine={addMine} onRetry={() => { recheck(); land.reload(); }} onClose={p.onClose} switchSlot={switcher}
              />
              {addMine ? null : <div class="lnd-addmine"><GrayedButton label={$t("datastep.landpanel.add_your_own_file")} what={$t("datastep.landpanel.add_a_map_grid_or")} /></div>}
            </>
          )}
          <RainSourceList area={area} eras={erasOf(land.info)} offers={offers} selection={sel} onSelectionChange={change} />
          <OpenDataLive id={p.id} eras={erasOf(land.info)} onDone={() => land.reload()} />
        </>
      ) : null}
    </aside>
  );
}

// ---- the hand-off cards (after the New place page's Build) ------------------------------------------------------------------

/** The Build card while the Gets run, then the World card. Mounted by the Landscape tab while a hand-off for this model is held. */
export function LandHandoffCards(p: { h: LandHandoff; hidden?: boolean }) {
  const { h } = p;
  const [info, setInfo] = useState<WorldInfoWide | null>(null);
  const [moveOn, setMoveOn] = useState(false);
  const [started, setStarted] = useState(0);
  const items = useMemo(() => h.plan.items.filter((i) => i.kind === "get"), [h.n]);
  const flat = h.plan.flat || items.length === 0;

  const get = useGetRun(h.modelId, {
    onInfo: (w) => { if (w) setInfo(w); },
    onFinished: () => { void loadWorldInfo(h.modelId).then((w) => w && setInfo(w)); },
  });

  // Start once per hand-off. Items the page already finished (h.run rows marked done) are not got again.
  useEffect(() => {
    if (started === h.n) return;
    setStarted(h.n);
    setMoveOn(false);
    void loadWorldInfo(h.modelId).then((w) => w && setInfo(w));
    // A run the page already finished (Build ran the Gets) is shown as it ended; Try again on the card runs a row again.
    const todo = h.run?.finished ? [] : items.filter((i) => h.run?.rows.find((r) => r.id === i.id)?.phase !== "done");
    if (todo.length) get.start(todo);
  }, [h.n]);

  const run: GetRun | null = get.run ?? h.run ?? null;
  const done = !run || (run.finished && (runSummary(run).allDone || moveOn)) || flat;
  // The finished card is shown once: when the user leaves the tab it is closed, so it does not pop up again over the 3D view.
  const doneRef = useRef(done);
  doneRef.current = done;
  useEffect(() => () => { if (doneRef.current) dismissHandoff(); }, []);
  if (p.hidden) return null;
  const model = worldCardFor({ info, run, name: h.name });
  return (
    <div class="lnd-world" data-tour="datastep.handoff">
      {done ? (
        <WorldCard
          model={model} onClose={dismissHandoff}
          onAddToModel={() => { dismissHandoff(); openAddHub({ row: "behavior" }); }}
          onRun={() => { void runAsBuilt(); }}
        />
      ) : (
        <BuildCard
          name={h.name} run={run} flat={flat} cancelling={!!run?.cancelling}
          onCancel={get.cancel} onRetry={get.retry} onSkip={() => setMoveOn(true)}
        />
      )}
    </div>
  );
}
