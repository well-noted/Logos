// Add a place to an open model (`model_set_place`). The same map, edges and patch-size controls as the New place page,
// on one card, with one press. The model must be saved: the place is files beside it (data/place.prj, logos.toml).
//
//   "Resize the world to fit the place" (the default): the host writes the place for the box's own grid and this page resizes
//   the model's view to match (the world's corner at 0, 0), as one interface edit, so one Undo takes the resize back. The
//   place files stay.
//   Not resizing: the world keeps its size and coordinates; the box must be the world's shape, or the host says so.
//
// It is a mode of the "newplace" document tab: `addPlaceFor` holds the model it is for.

import { useEffect, useMemo, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { invoke } from "@tauri-apps/api/core";
import { activeDoc, applyCode, closeDoc, dirty, model, modelTab, notApplied, openDoc, running, saveModelAs, showToast, stopModel } from "../state";
import { editWidget } from "../interface/editor";
import { errorText, ipc } from "../ipc";
import { areaFromText, areaProblem, estimateGrid, sizeClassOf } from "./placelogic";
import { PlaceDetail, PlaceEdges, PlaceMap, textFromArea } from "./placepicker";
import { edges, patchSizeM, sliderPos, summary } from "./store";
import { applyAfterPlace, fitWorld } from "./logic";
import { online, recheckOnline } from "./hooks";
import { placeKnown } from "../addhub/open";
import { bumpLandWorld } from "../datastep/landstate";
import { $t } from "../i18n";

/** The model the page adds a place to, or null when the tab is the New place page. */
export const addPlaceFor = signal<number | null>(null);

export function openAddPlacePage(): void {
  const m = model.value;
  if (!m) return;
  addPlaceFor.value = m.id;
  openDoc({ id: "newplace", kind: "newplace" });
}

const viewIndex = (): number | undefined => model.value?.widgets.find((w) => w.data.kind === "view")?.index;

/** Resizes the model's view to `width` by `height` patches with the world's corner at 0, 0: one interface edit, one undo step. */
async function fitView(width: number, height: number): Promise<boolean> {
  const index = viewIndex();
  if (index === undefined) return true;
  return editWidget({ op: "world", index, world: fitWorld(width, height) },
    "Fit the world to the place");
}

export function AddPlacePage() {
  const m = model.value;
  const [fit, setFit] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fitRequest, setFitRequest] = useState(0);
  const [placeName, setPlaceName] = useState("");

  const e = edges.value;
  const area = useMemo(() => areaFromText(e), [e.west, e.south, e.east, e.north]);
  const problem = area ? areaProblem(area) : null;
  const valid = !!area && !problem;
  const patch = patchSizeM();
  const key = valid && area ? `${area.west},${area.south},${area.east},${area.north}@${patch}` : "";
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

  const saved = !!m?.path;
  const close = () => { addPlaceFor.value = null; closeDoc("newplace"); };
  const add = async () => {
    if (!m || !area || !valid) return;
    setBusy(true); setError(null);
    // Edits made before the place: Apply is then left to the user, since it would apply them too.
    const hadEdits = dirty.peek();
    try {
      const info = await invoke<{ width: number; height: number }>("model_set_place", { id: m.id, area, patchSizeM: patch, fitWorld: fit, name: placeName.trim() || null });
      if (fit) {
        if (!(await fitView(info.width, info.height))) showToast($t("newplace.addplace.the_place_was_added_but_the"));
        else if (applyAfterPlace({ hadEdits, running: !!running.peek() }) === "leave") {
          notApplied.value = true;
          showToast($t("newplace.addplace.the_place_was_added_the_model"));
        } else {
          // Nothing else to apply: the new world size is applied now (a running model is paused first, and says so).
          if (running.value) { await stopModel(); showToast($t("newplace.addplace.paused_the_model_to_apply_the")); }
          notApplied.value = true;
          await applyCode();
        }
      }
      placeKnown.value = true;
      bumpLandWorld();
      showToast($t("newplace.addplace.added_the_place_data_for_it"));
      addPlaceFor.value = null;
      closeDoc("newplace");
      activeDoc.value = "model";
      modelTab.value = "landscape";
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="np-page" data-tour="addplace.page">
      <header class="np-head">
        <h1 class="np-title">Add a place to {m?.name ?? "this model"}</h1>
        <span class="np-grow" />
        <button class="btn" onClick={close} disabled={busy}>{$t("newplace.addplace.close")}</button>
      </header>
      <div class="np-body step-where">
        <PlaceMap area={valid ? area : null} grid={exact ? exact.gridLonLat : null} canDraw online={online.value}
          onRetryOnline={() => { recheckOnline(); }} fitRequest={fitRequest} onBox={(a) => { edges.value = textFromArea(a); }} />
        <section class="np-card" aria-label={$t("newplace.addplace.add_a_place")}>
          {!saved && <div class="np-banner" role="note"><strong>{$t("newplace.addplace.save_the_model_first")}</strong> {$t("newplace.addplace.the_place_is_kept_in_a")} <button class="btn small primary" onClick={() => void saveModelAs()}>{$t("newplace.addplace.save_as")}</button></div>}
          <h2>Where is the world?</h2>
          <p class="muted small np-lead">Draw a box on the map, or type its four edges. Nothing is downloaded; the model is laid on these real coordinates.</p>
          <PlaceEdges edges={e} onEdges={(x) => { edges.value = x; }} onTyped={() => { if (valid) setFitRequest((n) => n + 1); }} problem={problem} />
          <h2>How fine is the world?</h2>
          <PlaceDetail pos={sliderPos.value} onPos={(n) => { sliderPos.value = n; }} grid={grid} klass={klass}
            exact={exact ? { utmZone: exact.utmZone, south: exact.south, areaKm2: exact.areaKm2 } : null} />
          <label class="np-name">
            Name this place (optional){" "}
            <input type="text" value={placeName} placeholder={$t("newplace.addplace.e_g_pen_guila")} onInput={(ev) => setPlaceName((ev.target as HTMLInputElement).value)} />
          </label>
          <label class="np-fit">
            <input type="checkbox" checked={fit} onChange={(ev) => setFit((ev.target as HTMLInputElement).checked)} />
            {" "}Resize the world to fit the place
          </label>
          <p class="small muted">{fit ? "The world gets the box's own grid, with its corner at 0, 0. Undo takes the resize back in one step; the place files stay." : "The world keeps its size and coordinates. The box has to be the world's shape, or Logos says so."}</p>
          {error && <p class="np-note" role="alert">{error}</p>}
          <div class="np-actions">
            <span class="np-grow" />
            <button class="btn primary" disabled={!valid || !saved || busy} onClick={() => void add()} data-tour="addplace.add">{$t("newplace.addplace.add_the_place")}</button>
          </div>
        </section>
      </div>
    </div>
  );
}
