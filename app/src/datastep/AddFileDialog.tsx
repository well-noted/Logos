// "Add my own file": a dialog (a bottom sheet on a phone) that picks a file, checks it without writing anything, asks the few
// things Logos can't read from the file, and adds it to the model or, on the new-place page, hands it to Build. The Era view and the
// Source view call `openAddFile` from their "Add mine…" controls; neither draws anything of this.

import "./datastep.css";
import "./addfile.css";
import { Fragment, render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { Grayed } from "./grayed";
import { addFileApi, type AddFileApi } from "./addfilehost";
import {
  ADD_BASES, ANOTHER_ERA, ATTEST_LABEL, ATTEST_NOTE, KINDS, LICENSE_CHIPS, NEW_GROUP, NOT_ATTESTED, OTHER_UNITS, SITE_CHOICES, SITE_NOTE, SITE_QUESTION,
  SOURCE_CHIPS, TONE_GLYPH, TONE_LABEL, addedToast, baseName, cardLines, errorWords, extOf, extensionRefusal, fixableByForm, goesInto, groupsFor, initialForm,
  isAttestRefusal, kindSpec, pendingEntry, refusalLog, sizeWords, unitsValue, validate, whatIs, withKind,
  type AddArea, type AddForm, type CheckTarget, type FileCheck, type NewLayer, type PendingAddFile,
} from "./addfilelogic";
import { thisYear } from "./logic";
import { addLog, showToast } from "../state";
import type { DataHost, WorldInfoWide } from "./types";
import { $t } from "../i18n";

export interface AddFileOptions {
  /** Where the data panel is: the Landscape tab of an open model ("land"), or the new-place page before Create ("picker"). */
  host: DataHost;
  /** The model's world: its groups and layer names. Null when it has none yet (the picker). */
  worldInfo: WorldInfoWide | null;
  /** The open model ("land"). */
  modelId?: number | null;
  modelName?: string | null;
  /** The area and patch size the page holds ("picker"), so the file can be checked before the model exists. */
  area?: AddArea | null;
  patchSizeM?: number | null;
  /** Preselects the kind ("Add my data…" on a layer card). */
  kind?: string | null;
  /** False for an untitled model: the add is refused before any file is chosen. */
  saved?: boolean;
  /** A file already chosen (dropped on the window): checked on open. */
  path?: string | null;
  /** The file was added to the open model. The caller highlights the new row. */
  onAdded?: (world: WorldInfoWide | null, layer: NewLayer) => void;
  /** The picker only: the checked file, kept until Build, which calls `data_add_file` with `entry.path` and `entry.layer`. */
  onPending?: (entry: PendingAddFile) => void;
  /** Stands in for the host (tests, the harness). */
  api?: AddFileApi;
  /** One line for the app log; never a file name or path. */
  log?: (line: string) => void;
  toast?: (text: string) => void;
}

export type AddFileResult =
  | { kind: "added"; world: WorldInfoWide | null; layer: NewLayer }
  | { kind: "pending"; entry: PendingAddFile }
  | { kind: "cancelled" };

const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), select:not([disabled]), [href], [tabindex]:not([tabindex="-1"])';

let openNow: Promise<AddFileResult> | null = null;

/** Opens the dialog over the window. Resolves when it closes: added, pending (picker) or cancelled. One at a time. */
export function openAddFile(o: AddFileOptions): Promise<AddFileResult> {
  if (openNow) return openNow;
  const box = document.createElement("div");
  box.className = "af-root";
  document.body.appendChild(box);
  openNow = new Promise<AddFileResult>((resolve) => {
    const done = (r: AddFileResult) => { render(null, box); box.remove(); openNow = null; resolve(r); };
    render(<AddFileDialog {...o} onDone={done} />, box);
  });
  return openNow;
}

function targetOf(o: AddFileOptions): CheckTarget | null {
  if (o.host === "land") return o.modelId != null ? { id: o.modelId } : null;
  return o.area && o.patchSizeM ? { area: o.area, patchSizeM: o.patchSizeM } : null;
}

/** A host that failed to answer, drawn as a refusal of the file card. */
const hostRefusal = (text: string): FileCheck => ({
  format: "asc", bytes: 0, sha256: "", suggestedName: "", suggestedKind: "relief", warnings: [], notes: [],
  refusals: [{ id: "E-HOST", text }],
});

export function AddFileDialog(o: AddFileOptions & { onDone: (r: AddFileResult) => void }) {
  const api = o.api ?? addFileApi;
  const today = thisYear();
  const logIt = (line: string | null) => { if (line) (o.log ?? defaultLog)(line); };
  const [path, setPath] = useState<string | null>(null);
  const [prj, setPrj] = useState<string | null>(null);
  const [check, setCheck] = useState<FileCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [form, setForm] = useState<AddForm>(() => initialForm(null, { kind: o.kind, world: o.worldInfo }));
  const [attempt, setAttempt] = useState(false);
  const [adding, setAdding] = useState(false);
  const [addError, setAddError] = useState<{ title: string | null; body: string } | null>(null);
  const seq = useRef(0);
  const box = useRef<HTMLDivElement>(null);

  const target = targetOf(o);
  const noPlace = o.host === "land" && o.worldInfo !== null && o.worldInfo.place === null;
  const untitled = o.host === "land" && o.saved === false;
  const blocked = untitled ? $t("datastep.AddFileDialog.save_the_model_first_an") : noPlace ? $t("datastep.AddFileDialog.this_model_has_no_place") : null;

  const fileName = path ? baseName(path) : "";
  const csv = check?.format === "csv";
  const valid = validate(form, check, { world: o.worldInfo, today, busy: checking });

  // ---- the file -----------------------------------------------------------------------------------------------------

  const runCheck = async (p: string, f: AddForm | null, thePrj: string | null, first: boolean) => {
    const mine = ++seq.current;
    setChecking(true);
    let res: FileCheck;
    const pre = extensionRefusal(p);
    if (pre) res = pre;
    else if (!target) res = hostRefusal(o.host === "land" ? $t("datastep.AddFileDialog.this_window_doesn_t_know") : $t("datastep.AddFileDialog.choose_the_area_first_the"));
    else {
      try { res = await api.check(target, p, { kind: f ? f.kind : o.kind ?? null, units: f ? unitsValue(f) : null, prj: thePrj }); }
      catch (e) { res = hostRefusal(errorWords(e)); }
    }
    if (mine !== seq.current) return;
    setChecking(false);
    setCheck(res);
    for (const r of res.refusals) logIt(refusalLog(r.id, res, p));
    if (first) setForm(initialForm(res, { kind: o.kind, world: o.worldInfo, fileName: baseName(p) }));
  };

  const loadFile = async (p: string) => {
    setPath(p); setPrj(null); setAddError(null); setAttempt(false);
    await runCheck(p, null, null, true);
  };
  const choose = async () => {
    let p: string | null = null;
    try { p = await api.pick(); } catch { p = null; }
    if (p) await loadFile(p);
  };
  const choosePrj = async () => {
    let p: string | null = null;
    try { p = await api.pick({ prj: true }); } catch { p = null; }
    if (p && path) { setPrj(p); await runCheck(path, form, p, false); }
  };
  useEffect(() => { if (o.path && !blocked) void loadFile(o.path); }, []);

  /** A change that the host's checks depend on (kind, units): check again, keeping what the user typed. */
  const edit = (next: AddForm, recheck = false) => {
    setForm(next);
    if (recheck && path && check && !extensionRefusal(path) && !check.refusals.some((r) => r.id === "E-HOST")) void runCheck(path, next, prj, false);
  };
  const set = (patch: Partial<AddForm>, touched?: keyof AddForm["touched"]) => setForm((f) => ({ ...f, ...patch, touched: touched ? { ...f.touched, [touched]: true } : f.touched }));

  // ---- keyboard: Escape closes, Tab stays inside, focus returns -----------------------------------------------------

  const cancel = () => { if (!adding) o.onDone({ kind: "cancelled" }); };
  const cancelRef = useRef(cancel);
  cancelRef.current = cancel;
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    (box.current?.querySelector<HTMLElement>("[data-first]") ?? box.current)?.focus();
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); e.preventDefault(); cancelRef.current(); return; }
      if (e.key !== "Tab" || !box.current) return;
      const items = [...box.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((x) => x.offsetParent !== null);
      if (!items.length) return;
      const first = items[0], last = items[items.length - 1];
      if (e.shiftKey && (document.activeElement === first || !box.current.contains(document.activeElement))) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && (document.activeElement === last || !box.current.contains(document.activeElement))) { e.preventDefault(); first.focus(); }
    };
    document.addEventListener("keydown", key, true);
    return () => { document.removeEventListener("keydown", key, true); before?.focus?.(); };
  }, []);

  // ---- Add ----------------------------------------------------------------------------------------------------------

  const submit = async (e: Event) => {
    e.preventDefault();
    if (adding || checking) return;
    if (!valid.canAdd || !valid.layer || !path || !check) {
      setAttempt(true);
      if (!form.attested) logIt(refusalLog("R-1", check, path ?? ""));
      return;
    }
    const layer = valid.layer;
    if (o.host === "picker") {
      const entry = pendingEntry(path, check, layer, today);
      o.onPending?.(entry);
      o.onDone({ kind: "pending", entry });
      return;
    }
    if (o.modelId == null) { setAddError({ title: null, body: $t("datastep.AddFileDialog.this_window_doesn_t_know") }); return; }
    setAdding(true); setAddError(null);
    try {
      const world = await api.add(o.modelId, path, layer, { prj });
      (o.toast ?? defaultToast)(addedToast(layer, today));
      o.onAdded?.(world, layer);
      o.onDone({ kind: "added", world, layer });
    } catch (err) {
      const words = errorWords(err);
      if (isAttestRefusal(words)) { logIt(refusalLog("R-1", check, path)); setAddError(NOT_ATTESTED); }
      else { setAddError({ title: $t("datastep.AddFileDialog.the_file_wasn_t_added"), body: words }); }
      setAdding(false);
    }
  };

  // ---- drawing ------------------------------------------------------------------------------------------------------

  const card = check && path ? cardLines(check, { fileName, units: unitsValue(form), kind: form.kind }) : null;
  const bad = !!check && check.refusals.length > 0;
  const unreadable = bad && check!.refusals.some((r) => r.id === "R-2" || r.id === "R-3" || r.id === "E-HOST");
  const off = !check || (bad && !fixableByForm(check)) || !!blocked;
  const spec = kindSpec(form.kind);
  const groups = groupsFor(o.worldInfo, form.kind);
  const showProb = (k: keyof ReturnType<typeof validate>["problems"]) => (attempt ? valid.problems[k] : undefined);
  const basisKeys = (ev: KeyboardEvent, i: number) => {
    if (ev.key !== "ArrowRight" && ev.key !== "ArrowLeft" && ev.key !== "ArrowDown" && ev.key !== "ArrowUp") return;
    ev.preventDefault();
    const n = (i + (ev.key === "ArrowRight" || ev.key === "ArrowDown" ? 1 : -1) + ADD_BASES.length) % ADD_BASES.length;
    set({ basis: ADD_BASES[n].id });
    (box.current?.querySelectorAll<HTMLElement>('[data-basis]')[n])?.focus();
  };
  const addLabel = o.host === "picker" ? $t("datastep.AddFileDialog.add_at_build") : $t("datastep.AddFileDialog.add_to_the_model");
  const sub = o.host === "picker" ? $t("datastep.AddFileDialog.to_the_new_place") : o.modelName ? $t("datastep.AddFileDialog.to_name", { name: o.modelName }) : "";
  const attestProblem = attempt && !form.attested;

  return (
    <>
      <div class="af-scrim" />
      <div class="af-dialog" role="dialog" aria-modal="true" aria-labelledby="af-title" ref={box} tabIndex={-1}>
        <div class="grip" aria-hidden="true" />
        <form noValidate onSubmit={submit}>
          <div class="afh">
            <h2 id="af-title">{$t("datastep.AddFileDialog.add_my_own_file")}</h2>
            <span class="sub">{sub}</span>
            <button type="button" class="afx" aria-label={$t("datastep.AddFileDialog.close")} onClick={cancel}>×</button>
          </div>

          <div class="afb">
            {blocked ? <div class="af-error" role="alert"><div class="t">{untitled ? $t("newplace.addplace.save_the_model_first") : $t("datastep.AddFileDialog.no_place_yet")}</div><div>{blocked}</div></div> : null}

            {/* the file and what the host found out about it */}
            {card && check && path ? (
              <div class={`af-card ${bad ? "bad" : ""}`} role="status" aria-live="polite">
                <div class="top">
                  <span class="nm">{fileName}</span>
                  {check.bytes ? <span class="small muted">{sizeWords(check.bytes)}</span> : null}
                  <span style="flex:1" />
                  <button type="button" class="btn small" data-first onClick={choose} disabled={!!blocked}>{$t("datastep.AddFileDialog.choose_another")}</button>
                </div>
                <div class="small muted">{unreadable ? extOf(path) || $t("datastep.AddFileDialog.no_extension") : whatIs(check)}</div>
                <div class="lines">
                  {card.lines.map((l, i) => (
                    <Fragment key={i}>
                      <span class={`g ${l.tone === "ok" ? "okc" : l.tone === "warn" ? "warnc" : "muted"}`} role="img" aria-label={TONE_LABEL[l.tone]}>{TONE_GLYPH[l.tone]}</span>
                      <span class={l.tone === "warn" ? "warnc" : l.tone === "note" ? "muted" : ""}>{l.text}</span>
                    </Fragment>
                  ))}
                </div>
                {card.refusals.map((r) => (
                  <div class="refuse" role="alert" key={r.id}>
                    <span class="g" aria-hidden="true">✕</span>
                    <span>{r.title ? <div class="t">{r.title}</div> : null}<div class="errc">{r.body}</div></span>
                    <div class="acts">
                      {r.action === "prj" ? <button type="button" class="btn primary small" onClick={choosePrj}>{$t("datastep.AddFileDialog.choose_a_prj_file")}</button> : null}
                      <button type="button" class={`btn small ${r.action === "prj" ? "" : "primary"}`} onClick={choose}>{$t("datastep.AddFileDialog.choose_another_file")}</button>
                    </div>
                  </div>
                ))}
                {card.large ? (
                  <div class="refuse" style="border-top-color: var(--warning)">
                    <span class="g warnc" aria-hidden="true" style="color: var(--warning)">▲</span>
                    <span>{form.largeOk ? $t("datastep.AddFileDialog.you_chose_to_add_this") : card.large}</span>
                    {!form.largeOk ? <div class="acts"><button type="button" class="btn small primary" onClick={() => set({ largeOk: true })}>{$t("datastep.AddFileDialog.add_anyway")}</button><button type="button" class="btn small" onClick={choose}>{$t("datastep.AddFileDialog.choose_another_file")}</button></div> : null}
                  </div>
                ) : null}
              </div>
            ) : (
              <div class="af-card">
                <div class="af-choose">
                  <button type="button" class="btn primary" data-first onClick={choose} disabled={!!blocked}>{checking ? $t("plotedit.checking") : $t("datastep.AddFileDialog.choose_a_file")}</button>
                  <span class="small muted">{$t("datastep.AddFileDialog.a_grid_asc_with_its")}</span>
                </div>
                {checking ? <div class="small muted" role="status" style="margin-top:6px">{$t("datastep.AddFileDialog.checking_the_file")}</div> : null}
              </div>
            )}

            <fieldset class="af-fields" disabled={off} aria-disabled={off ? "true" : undefined}>
              <div class="af-f">
                <label class="lab" for="af-name">{$t("datastep.AddFileDialog.layer_name")}</label>
                <div>
                  <input id="af-name" type="text" class={showProb("name") ? "bad" : ""} value={form.name} autocomplete="off" spellcheck={false}
                    aria-invalid={showProb("name") ? "true" : undefined} aria-describedby="af-name-p"
                    onInput={(e) => set({ name: (e.target as HTMLInputElement).value }, "name")} />
                  <div class="prob" id="af-name-p">{showProb("name") ?? ""}</div>
                </div>
              </div>

              <div class="af-f">
                <label class="lab" for="af-kind">{$t("datastep.AddFileDialog.what_it_is")}</label>
                <select id="af-kind" value={form.kind} disabled={csv}
                  onChange={(e) => edit(withKind(form, (e.target as HTMLSelectElement).value, o.worldInfo), true)}>
                  {(csv ? KINDS.filter((k) => k.id === "series") : KINDS.filter((k) => k.id !== "series")).map((k) => <option value={k.id}>{k.label}</option>)}
                </select>
              </div>

              <div class="af-f">
                <label class="lab" for="af-group">{$t("datastep.AddFileDialog.group")}</label>
                <div>
                  <div class="row">
                    <select id="af-group" value={form.group} onChange={(e) => set({ group: (e.target as HTMLSelectElement).value }, "group")}>
                      {groups.map((g) => <option value={g}>{g}</option>)}
                      <option value={NEW_GROUP}>{$t("datastep.AddFileDialog.new_group")}</option>
                    </select>
                    {form.group === NEW_GROUP ? <input type="text" aria-label={$t("datastep.AddFileDialog.name_of_the_new_group")} placeholder="new-group" value={form.newGroup} style="width:160px"
                      onInput={(e) => set({ newGroup: (e.target as HTMLInputElement).value })} /> : null}
                  </div>
                  <div class="prob">{showProb("group") ?? ""}</div>
                </div>
              </div>

              <div class="af-f">
                <span class="lab" id="af-era-l">{$t("datastep.AddFileDialog.when_does_it_show")}</span>
                {csv ? (
                  <span>{check?.from != null && check?.to != null ? $t("datastep.AddFileDialog.from_to_to", { from: Math.floor(check.from), to: Math.floor(check.to) }) : $t("datastep.AddFileDialog.read_from_the_file")} <span class="small muted">{$t("datastep.AddFileDialog.from_the_file")}</span></span>
                ) : (
                  <div>
                    <div class="row" role="group" aria-labelledby="af-era-l">
                      <select aria-label={$t("datastep.AddFileDialog.kind_of_date")} value={form.eraMode} onChange={(e) => set({ eraMode: (e.target as HTMLSelectElement).value as AddForm["eraMode"] })}>
                        <option value="year">{$t("datastep.AddFileDialog.a_year")}</option><option value="range">{$t("datastep.AddFileDialog.a_range")}</option><option value="unsure">{$t("datastep.AddFileDialog.not_sure")}</option>
                      </select>
                      {form.eraMode !== "unsure" ? <input class="yr" type="text" aria-label={form.eraMode === "range" ? $t("datastep.EraView.first_year") : $t("datastep.AddFileDialog.year")} value={form.eraFrom} placeholder="1912"
                        onInput={(e) => set({ eraFrom: (e.target as HTMLInputElement).value })} /> : null}
                      {form.eraMode === "range" ? <><span aria-hidden="true">{$t("datastep.AddFileDialog.to")}</span><input class="yr" type="text" aria-label={$t("datastep.AddFileDialog.last_year")} value={form.eraTo} placeholder="1920"
                        onInput={(e) => set({ eraTo: (e.target as HTMLInputElement).value })} /></> : null}
                    </div>
                    <div class="small muted">{form.eraMode === "unsure" ? $t("datastep.AddFileDialog.logos_shows_it_as_era") : $t("datastep.AddFileDialog.ad_1100_and_850_bp")}</div>
                    <div class="prob">{showProb("era") ?? ""}</div>
                  </div>
                )}
              </div>

              <div class="af-f">
                <span class="lab" id="af-basis-l">{$t("datastep.AddFileDialog.how_were_the_data_made")}</span>
                <div>
                  <div class="chips" role="radiogroup" aria-labelledby="af-basis-l" style="margin-top:0">
                    {ADD_BASES.map((b, i) => (
                      <button type="button" class="ds-chip" role="radio" data-basis={b.id} aria-checked={form.basis === b.id} title={b.tip}
                        tabIndex={form.basis === b.id || (!form.basis && i === 0) ? 0 : -1}
                        onClick={() => set({ basis: b.id })} onKeyDown={(ev) => basisKeys(ev as KeyboardEvent, i)}>
                        <span aria-hidden="true">{b.glyph}</span> {b.word}
                      </button>
                    ))}
                  </div>
                  <div class="small muted" style="margin-top:3px">{form.basis ? ADD_BASES.find((b) => b.id === form.basis)?.tip : $t("datastep.AddFileDialog.pick_one_logos_shows_it")}</div>
                  <div class="prob">{showProb("basis") ?? ""}</div>
                </div>
              </div>

              <div class="af-f">
                <label class="lab" for="af-var">{$t("datastep.AddFileDialog.fills_the_variable")}</label>
                <div>
                  <div class="row" style="flex-wrap:nowrap">
                    <input id="af-var" type="text" style="flex:1" value={form.variable} autocomplete="off" spellcheck={false} class={showProb("variable") ? "bad" : ""}
                      onInput={(e) => set({ variable: (e.target as HTMLInputElement).value }, "variable")} />
                    {spec.units.length ? (
                      <select aria-label={$t("datastep.AddFileDialog.units")} style="width:auto" value={form.units}
                        onChange={(e) => edit({ ...form, units: (e.target as HTMLSelectElement).value, touched: { ...form.touched, units: true } }, true)}>
                        {spec.units.map((u) => <option value={u.value}>{u.label}</option>)}
                        {spec.freeToo ? <option value={OTHER_UNITS}>{$t("datastep.AddFileDialog.something_else")}</option> : null}
                      </select>
                    ) : null}
                    {!spec.units.length || (spec.freeToo && form.units === OTHER_UNITS) ? (
                      <input type="text" aria-label={$t("datastep.AddFileDialog.units")} placeholder={$t("datastep.AddFileDialog.units_if_it_has_any")} style="width:150px" value={form.unitsText}
                        onInput={(e) => set({ unitsText: (e.target as HTMLInputElement).value })} />
                    ) : null}
                  </div>
                  <div class="prob">{showProb("variable") ?? ""}</div>
                </div>
              </div>

              <div class="af-f">
                <label class="lab" for="af-src">{$t("datastep.AddFileDialog.where_it_came_from")}</label>
                <div>
                  <input id="af-src" type="text" class={showProb("source") ? "bad" : ""} value={form.source} placeholder={$t("datastep.AddFileDialog.a_citation_a_web_address_or")}
                    aria-invalid={showProb("source") ? "true" : undefined} onInput={(e) => set({ source: (e.target as HTMLInputElement).value })} />
                  <div class="chips">
                    {SOURCE_CHIPS.map((c) => <button type="button" class="ds-chip" onClick={() => set({ source: c.text })}>{c.label}</button>)}
                  </div>
                  <div class="prob">{showProb("source") ?? ""}</div>
                </div>
              </div>

              <div class="af-f">
                <label class="lab" for="af-lic">{$t("datastep.AddFileDialog.license_or_terms")}</label>
                <div>
                  <input id="af-lic" type="text" value={form.license} placeholder={$t("datastep.AddFileDialog.not_recorded")} onInput={(e) => set({ license: (e.target as HTMLInputElement).value })} />
                  <div class="chips">
                    {LICENSE_CHIPS.map((l) => <button type="button" class="ds-chip" aria-pressed={form.license === l || (l === "I don't know" && !form.license.trim())} onClick={() => set({ license: l === "I don't know" ? "" : l })}>{l}</button>)}
                  </div>
                </div>
              </div>

              <div class="af-gray">
                <Grayed inline what={ANOTHER_ERA.what} tag>
                  <label class="row" style="display:inline-flex;gap:6px;align-items:center"><input type="radio" disabled tabIndex={-1} /> {ANOTHER_ERA.label}</label>
                </Grayed>
              </div>

              <div class="af-site" role="radiogroup" aria-labelledby="af-site-q">
                <span id="af-site-q" style="font-weight:500">{SITE_QUESTION} <span class="small muted">{$t("datastep.AddFileDialog.optional")}</span></span>
                <div class="opts">
                  {SITE_CHOICES.map((c) => (
                    <label><input type="radio" name="af-site" value={c.id} checked={form.site === c.id} onChange={() => set({ site: c.id })} /> {c.label}</label>
                  ))}
                </div>
                <span class="small muted">{SITE_NOTE}</span>
              </div>

              <div class={`af-attest ${attestProblem ? "bad" : ""}`}>
                <label class="big"><input type="checkbox" id="af-attest" checked={form.attested} aria-describedby="af-attest-n" onChange={(e) => set({ attested: (e.target as HTMLInputElement).checked })} /> {ATTEST_LABEL}</label>
                <div class="small muted" id="af-attest-n" style="margin: 4px 0 0 26px">{ATTEST_NOTE}</div>
                {attestProblem ? <div role="alert" style="margin: 6px 0 0 26px"><div style="font-weight:600">{NOT_ATTESTED.title}</div><div class="errc">{NOT_ATTESTED.body}</div></div> : null}
              </div>

              {check && !bad ? <div class="small muted">{goesInto(form.name || "…", o.host)}</div> : null}
            </fieldset>

            {addError ? (
              <div class="af-error" role="alert">
                {addError.title ? <div class="t">{addError.title}</div> : null}
                <div class="errc">{addError.body}</div>
              </div>
            ) : null}
          </div>

          <div class="aff">
            <span class={`small grow ${valid.canAdd ? "muted" : "warnc"}`} role="status" aria-live="polite" id="af-why">{valid.canAdd ? $t("datastep.AddFileDialog.ready_to_add") : valid.hint}</span>
            <button type="button" class="btn" onClick={cancel}>{$t("aisettings.cancel")}</button>
            <button type="submit" class="btn primary" aria-disabled={!valid.canAdd || adding ? "true" : undefined} aria-describedby="af-why"
              title={!valid.canAdd ? (form.attested ? valid.hint ?? undefined : $t("datastep.AddFileDialog.tick_the_box_first")) : o.host === "picker" ? $t("datastep.AddFileDialog.logos_copies_the_file_into") : undefined}
              style={!valid.canAdd || adding ? "opacity:.55; cursor:not-allowed" : undefined}>
              {adding ? $t("datastep.AddFileDialog.adding") : addLabel}
            </button>
          </div>
        </form>
      </div>
    </>
  );
}

const defaultLog = (line: string) => addLog("info", line);
const defaultToast = (text: string) => showToast(text);

