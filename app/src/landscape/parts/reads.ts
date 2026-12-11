import { useMemo } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ipc } from "../../ipc";
import { outline } from "../../state";
import { decodeGrid, georefFor, parseEnvelope, type PatchGrid } from "../logic";
import { listOfStrings, countText, settingNumber } from "../publicview";
import { classValues } from "../../view3d/legendpanel";
import { $t } from "../../i18n";
import { type ShownLine } from "./support";
import { type S1 } from "./context";

/** Reading the running model: the title's settings and counts, the canals' names, the world's position, and the numbers the legend panel asks for. */
export function useModelReads(c: Pick<S1,
  "m" | "size" | "setGeoref" | "meta" | "setShown" | "setCountLines" | "shownSnaps" | "setCanalNames" | "lastTick">) {
  const { m, size, setGeoref, meta, setShown, setCountLines, shownSnaps, setCanalNames, lastTick } = c;
  async function ask(exprs: string[]): Promise<PatchGrid> {
    if (!m) throw new Error($t("landscape3d.no_model_is_open"));
    const g = decodeGrid(await invoke<ArrayBuffer>("model_patch_grid", { id: m.id, reporters: exprs }));
    const bad = g.errors.find((e) => e);
    if (bad) throw new Error(bad);
    if (size && g.n !== size.w * size.h) throw new Error($t("landscape3d.the_world_has_expected_patches", { expected: size.w * size.h, got: g.n }));
    return g;
  }

  /** The model's real-world position, when it has one (`gis:world-envelope` answers once a dataset sets it). */
  async function loadGeoref() {
    if (!m || !size) return;
    try {
      const r = await ipc.observe(m.id, ["gis:world-envelope"]);
      // A model that sets no GIS envelope can say where its world lies with a hint (`view3d-extent`): its places and labels then have a spot.
      const own = r.values[0]?.ok ? georefFor(parseEnvelope(r.values[0].text), size.w, size.h) : null;
      setGeoref(own ?? (meta.extent ? georefFor(meta.extent, size.w, size.h) : null));
    } catch { setGeoref(meta.extent ? georefFor(meta.extent, size.w, size.h) : null); }
  }

  /** Reads the title's settings and counts now (read only); null when the model has none or they could not be read. */
  async function readShown(): Promise<{ shown: ShownLine[]; counts: string[]; numbers: { part: number; whole: number }[]; ticks?: number | null } | null> {
    if (!m || (!meta.shows.length && !meta.counts.length)) return null;
    const r = await ipc.observe(m.id, [...meta.shows.map((x) => x.name), ...meta.counts.flatMap((c) => [c.part, c.whole])]);
    const shownNow = meta.shows.flatMap((x, i) => (r.values[i]?.ok ? [{ name: x.name, label: x.label, text: r.values[i].text, note: x.note }] : []));
    const readAt = r.ticks;
    const base = meta.shows.length;
    const counts: string[] = [], numbers: { part: number; whole: number }[] = [];
    meta.counts.forEach((c, i) => {
      const a = r.values[base + i * 2], b = r.values[base + i * 2 + 1];
      const t = a?.ok && b?.ok ? countText(c.label, a.text, b.text) : null;
      if (t) counts.push(t);
      numbers.push({ part: a?.ok ? Number(a.text) : NaN, whole: b?.ok ? Number(b.text) : NaN });
    });
    return { shown: shownNow, counts, numbers, ticks: readAt };
  }

  async function loadShown() {
    try {
      const got = await readShown();
      setShown(got?.shown ?? []); setCountLines(got?.counts ?? []);
      if (got && lastTick.current !== null) shownSnaps.current.set(lastTick.current, got);
    } catch { setShown([]); setCountLines([]); }
  }

  // The canals' names are a global the model keeps; they are read again after each setup.
  async function loadCanalNames() {
    if (!m || !meta.water?.names) { setCanalNames([]); return; }
    try {
      const r = await ipc.observe(m.id, [meta.water.names]);
      setCanalNames(r.values[0]?.ok ? listOfStrings(r.values[0].text) : []);
    } catch { setCanalNames([]); }
  }

  /** The model's settings: its sliders, switches, choosers and globals, for the panel's "show a setting" and "name a case". */
  const settingVars = useMemo(() => {
    const out = new Set<string>();
    for (const wd of m?.widgets ?? []) if (wd.data.kind === "slider" || wd.data.kind === "switch" || wd.data.kind === "chooser" || wd.data.kind === "input") out.add(wd.data.variable);
    for (const e of outline.value) if (e.kind === "variables" && e.group === "globals" && e.name) out.add(e.name);
    return [...out];
  }, [m?.widgets, outline.value]);

  /** The whole numbers a patch variable takes now (to list its kinds in the panel), or null. */
  async function readClassValues(variable: string): Promise<number[] | null> {
    if (!m || !size) return null;
    try { return classValues((await ask([variable])).columns[0]); } catch { return null; }
  }

  /** The model's settings now as numbers (switches as 1 and 0), for the title's Right now box. Read only. */
  async function readNumbers(names: string[]): Promise<Map<string, number>> {
    const out = new Map<string, number>();
    if (!m || !names.length) return out;
    const r = await ipc.observe(m.id, names);
    names.forEach((n, i) => { const v = r.values[i]; if (v?.ok) { const x = settingNumber(v.text); if (Number.isFinite(x)) out.set(n, x); } });
    return out;
  }
  return { ask, loadGeoref, readShown, loadShown, loadCanalNames, settingVars, readClassValues, readNumbers };
}
