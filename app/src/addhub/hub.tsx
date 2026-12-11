// The "Add to this model" tab: five rows, one button each, that open the panels that already do the job.
// It edits nothing itself; its buttons run the same commands the Model menu has (`runCommandId`).

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "preact/hooks";
import { runCommandId } from "../commands";
import { ipc, type ModelView } from "../ipc";
import { model } from "../state";
import "./addhub.css";
import {
  continuousTimeAdded, extentFromObserve, firstOpenRow, hasPlace, hubRows, rowAfterKey, ROW_IDS,
  type BehaviorFacts, type EcologyFacts, type HubFacts, type RowId, type RowView, type WorldFacts,
} from "./hublogic";
import { hubLastRow, hubRequest, placeKnown, timeMarkedFor } from "./open";
import { landWorldStamp } from "../datastep/landstate";
import { addPlaceAvailable, dataStepAvailable, libraryAvailable, openModuleLibrary } from "./registry";

type Read = Omit<HubFacts, "timeAdded" | "canAddPlace" | "dataStepAvailable" | "libraryAvailable">;

const orNull = async <T,>(p: Promise<T>): Promise<T | null> => { try { return await p; } catch { return null; } };

/** Reads what the five rows say from the host (the same commands the panels use); a part that cannot be read leaves its row at "not added". */
async function readFacts(m: ModelView): Promise<Read> {
  const [world, behavior, environment, catalog] = await Promise.all([
    orNull(invoke<WorldFacts | null>("landscape_world_info", { id: m.id })),
    orNull(invoke<BehaviorFacts>("behavior_state", { id: m.id })),
    orNull(invoke<EcologyFacts>("ecology_state", { id: m.id })),
    orNull(invoke<{ paradigms: { id: string; label: string }[] }>("behavior_catalog")),
  ]);
  // The place's size comes from the world's georeference, as the Landscape tab works it out; no answer leaves the name alone.
  let extent: string | null = null;
  if (hasPlace(world)) {
    const r = await orNull(ipc.observe(m.id, ["gis:world-envelope", "world-width", "world-height"]));
    extent = extentFromObserve(r?.values);
  }
  const paradigmLabels = Object.fromEntries((catalog?.paradigms ?? []).map((p) => [p.id, p.label]));
  return { world, extent, behavior, environment, paradigmLabels };
}

export function AddHubDoc() {
  const m = model.value;
  const [read, setRead] = useState<Read | null>(null);
  const [again, setAgain] = useState(0);
  const buttons = useRef<Partial<Record<RowId, HTMLButtonElement | null>>>({});
  const mid = m?.id;
  // A place or a file added from another tab (the Add a place page, Add my own file) changes what the rows say.
  const worldStamp = landWorldStamp.value;

  // Read again each time the tab shows (it is built when it comes to the front) and after the Time row ran.
  useEffect(() => {
    if (!m) return;
    let live = true;
    void readFacts(m).then((r) => { if (!live) return; placeKnown.value = hasPlace(r.world); setRead(r); });
    return () => { live = false; };
  }, [mid, again, worldStamp]);

  const facts: HubFacts | null = read && m ? {
    ...read,
    timeAdded: continuousTimeAdded(m.code) || timeMarkedFor(m.id, m.code),
    canAddPlace: addPlaceAvailable(), dataStepAvailable: dataStepAvailable(), libraryAvailable: libraryAvailable(),
  } : null;
  const rows = facts ? hubRows(facts) : null;

  // Focus: on the row a request names (the first open one for "auto"), else back on the button that last opened a panel.
  const request = hubRequest.value;
  useEffect(() => {
    if (!rows) return;
    const r = hubRequest.peek();
    const target = r ? (r.row === "auto" ? firstOpenRow(rows) : r.row) : hubLastRow.peek();
    if (r) hubRequest.value = null;
    if (target) buttons.current[target]?.focus();
  }, [rows !== null, request?.n]);

  if (!m) return <div class="doc-page addhub"><p class="muted">Open or create a model first.</p></div>;

  const press = async (r: RowView) => {
    if (r.disabled) return;
    hubLastRow.value = r.id;
    await runCommandId(r.command);
    if (r.id === "time") setAgain((n) => n + 1);
  };

  const onKey = (e: KeyboardEvent) => {
    const from = (e.target as HTMLElement).closest<HTMLElement>("[data-hub-row]")?.dataset.hubRow as RowId | undefined;
    if (!from || (e.target as HTMLElement).tagName !== "BUTTON" || (e.target as HTMLElement).classList.contains("hub-lib")) return;
    const to = rowAfterKey(e.key, from);
    if (!to) return;
    e.preventDefault();
    buttons.current[to]?.focus();
  };

  const primary = rows ? firstOpenRow(rows) : null;
  return (
    <div class="doc-page addhub" data-tour="addhub.page" onKeyDown={onKey}>
      <h2 id="addhub-title" tabIndex={-1}>Add to this model</h2>
      <p class="muted small hub-lede">Each row opens the panel that does the job. The Model menu has the same shortcuts.</p>
      {rows?.map((r) => {
        const n = ROW_IDS.indexOf(r.id) + 1;
        const note = r.reason ?? r.hint;
        return (
          <div class={"hub-row" + (r.done ? " done" : "")} role="group" aria-labelledby={`hub-t-${r.id}`} data-hub-row={r.id} data-tour={`addhub.${r.id}`}>
            <div class="hub-ico" aria-hidden="true">{r.done ? "✓" : n}</div>
            <div>
              <h3 id={`hub-t-${r.id}`}>{r.title}</h3>
              <p class="hub-sub">{r.sub}</p>
              <p class={"hub-state" + (r.done ? "" : " none")} id={`hub-s-${r.id}`}>{r.state}</p>
              {r.reason && <p class="hub-reason" id={`hub-r-${r.id}`}>{r.reason}</p>}
              {!r.reason && r.hint && <p class="hub-sub" id={`hub-r-${r.id}`}>{r.hint}</p>}
            </div>
            <div class="hub-acts">
              <button class={"btn" + (r.id === primary && !r.disabled ? " primary" : "")} ref={(el) => { buttons.current[r.id] = el; }}
                aria-disabled={r.disabled ? "true" : undefined} aria-describedby={`hub-s-${r.id}${note ? ` hub-r-${r.id}` : ""}`}
                onClick={() => void press(r)}>{r.button}</button>
              {r.libraryLink && r.libraryKind && <button class="hub-lib" onClick={() => openModuleLibrary({ kind: r.libraryKind! })}>{r.libraryLink}</button>}
            </div>
          </div>
        );
      })}
    </div>
  );
}
