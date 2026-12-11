import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ipc } from "../../ipc";
import { type RecordedRun } from "../compare";
import { referenceNote, settingsDiffer, settingNumber } from "../publicview";
import { type S7 } from "./context";

/** The recording the model ships, shown beside or in place of the live run. */
export function useReferenceRun(c: Pick<S7,
  "m" | "index" | "meta" | "flowSeen" | "heights" | "history" | "showRef" | "setShowRef" | "refInfo" | "setRefInfo" | "refGrids" |
  "setRefNote" | "setOther" | "otherNow" | "live" | "loadGeoref" | "loadShown" | "loadCanalNames" | "showNatural" | "sample" | "scrub">) {
  const {
    m, index, meta, flowSeen, heights, history, showRef, setShowRef, refInfo, setRefInfo, refGrids, setRefNote, setOther, otherNow, live,
    loadGeoref, loadShown, loadCanalNames, showNatural, sample, scrub
  } = c;
  useEffect(() => { void loadGeoref(); void loadShown(); flowSeen.current = 0; }, [m?.id]);

  /** The recording the model ships, if it names one and the app can read it; the settings it was made with, to say when the run's others differ. */
  async function loadReference() {
    refGrids.current = null;
    setRefInfo(null); setShowRef(false); setRefNote(null);
    const r = meta.reference;
    if (!m || !r) return;
    try {
      const got = await invoke<{ recording: { label?: string; settings?: Record<string, number | boolean>; counts?: { label: string; part: number; whole: number }[] }; grids: Record<string, number[]> }>("landscape_reference", { id: m.id, folder: r.folder });
      refGrids.current = new Map(Object.entries(got.grids).map(([k, v]) => [k.toLowerCase(), Float32Array.from(v)]));
      setRefInfo({ label: got.recording.label ?? r.label, settings: Object.fromEntries(Object.entries(got.recording.settings ?? {}).map(([k, v]) => [k, typeof v === "boolean" ? (v ? 1 : 0) : v])), counts: got.recording.counts ?? [] });
      if (!otherNow.current || otherNow.current.folder === r.folder) setOther(await loadRun(r.folder, r.label));
    } catch { refGrids.current = null; setRefInfo(null); }
  }

  /**
   * A run from its folder for Compare: every step when the recording kept them (the host's `landscape_run`), else its end (as
   * `landscape_reference` reads it). Nothing is run; the files are read.
   */
  async function loadRun(folder: string, label: string): Promise<RecordedRun | null> {
    if (!m) return null;
    type Got = { recording: { label?: string; settings?: Record<string, number | boolean | string>; counts?: { label: string; part: number; whole: number }[]; steps?: number }; grids: Record<string, number[]>;
      frames?: { ticks: number[]; grids: Record<string, number[][]>; steps: { tick: number; counts: { part: number; whole: number }[]; shows: Record<string, string>; haze: number | null }[]; turtles: (number | string | number[])[][][] } | null; stale?: boolean; olderStamp?: boolean };
    let got: Got;
    try { got = await invoke<Got>("landscape_run", { id: m.id, folder }); } catch { got = await invoke<Got>("landscape_reference", { id: m.id, folder }); }
    if (!got) got = await invoke<Got>("landscape_reference", { id: m.id, folder });
    const num = (v: number | boolean | string) => (typeof v === "boolean" ? (v ? 1 : 0) : typeof v === "number" ? v : Number(v));
    const f = got.frames;
    return {
      folder, label: got.recording.label ?? label,
      settings: Object.fromEntries(Object.entries(got.recording.settings ?? {}).map(([k, v]) => [k, num(v)])),
      end: new Map(Object.entries(got.grids).map(([k, v]) => [k.toLowerCase(), Float32Array.from(v)])),
      endCounts: got.recording.counts ?? [], steps: got.recording.steps ?? 0, stale: !!got.stale, olderStamp: !!got.olderStamp,
      frames: f ? { ticks: f.ticks, grids: new Map(Object.entries(f.grids).map(([k, v]) => [k.toLowerCase(), v.map((g) => Float32Array.from(g))])), steps: f.steps, turtles: f.turtles } : null,
    };
  }

  async function noteReference() {
    if (!m || !meta.reference || !refInfo) { setRefNote(null); return; }
    try {
      const names = meta.reference.compare;
      const r = await ipc.observe(m.id, names);
      const now = new Map(names.flatMap((n, i) => (r.values[i]?.ok && Number.isFinite(settingNumber(r.values[i].text)) ? [[n, settingNumber(r.values[i].text)] as [string, number]] : [])));
      setRefNote(referenceNote(settingsDiffer(refInfo.settings, now, names)));
    } catch { setRefNote(null); }
  }

  useEffect(() => { void loadReference(); }, [m?.id, m?.code]);

  // The hints changed (typed in the Code tab or set in the panel): the picture, the title's settings and the canals' names follow.
  useEffect(() => {
    if (!heights.current) return;
    void loadShown();
    void loadCanalNames();
    if (!live.current.natural) return;
    const ticks = history.current.ticks();
    if (ticks.length) scrub(Math.min(index, ticks.length - 1));
    // A river, tint, haze or lines hint that is new has no grids kept for the ticks already seen: read the model's state now, so the picture shows it at once.
    void sample();
  }, [meta]);

  useEffect(() => { if (showRef) void noteReference(); }, [showRef, refInfo]);

  // Showing the recording or the run again when the choice changes: a redraw of what is already known.
  useEffect(() => {
    if (!live.current.natural || !heights.current) return;
    const ticks = history.current.ticks();
    if (ticks.length) scrub(Math.min(index, ticks.length - 1));
    else if (showRef && refGrids.current) showNatural(new Float32Array(0));
  }, [showRef]);
  return { loadReference, loadRun };
}
