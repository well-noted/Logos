// Instructor presets: the list, the document that edits one, and what an experiment is made from one.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { addActivity, closeDoc, docs, instructorMode, model, openDoc, showToast } from "../state";
import { experiments } from "../experiments/panel";
import { MarkdownEditor, MarkdownView } from "./mdeditor";
import {
  type Preset, freshName, monitorsOf, parseValues, rangeNote, startingValues, stopText, sweepFromPreset, choiceText, choosing,
  withChoice, type PresetChoice, observing, parseSnapshots, snapshotsText, type PictureSpec, parsePictures, pictureText, picturesText,
  NEXT_NEEDS, RUN_NEEDS, nextNeeds, runNeeds, keysFor,
} from "./logic";
import { $t } from "../i18n";
import { AnswerKeyEditor } from "./submission";
import { ImportButton, More, globals, presets, refreshPresets } from "./common";
import { InstructorOnly, offerInstructorMode } from "./instructor";
import { MetricsPicker, createSweep } from "./sweep";
import { useKept } from "./keep";

export const EMPTY_PRESET = (): Preset => {
  const gs = globals();
  const first = gs.find((g) => g.kind === "slider") ?? gs[0];
  return {
    name: freshName("Assignment", presets.value.map((p) => p.name)), instructions: "",
    parameters: first ? [{ name: first.name, values: startingValues(first), min: first.min ?? null, max: first.max ?? null }] : [],
    locked: [], metrics: monitorsOf(model.value?.widgets ?? []).slice(0, 1).map((m) => m.reporter), repetitions: 4, stopTick: 1000, questions: [],
  };
};

/** Starts a new experiment from `p`. */
/** Starts an experiment from `p`; in a part where the student chooses, varying `chosen` and
 * holding the other choices at their values, as the experiment records. */
export async function experimentFromPreset(p: Preset, chosen?: string, values?: string[], open = true): Promise<boolean> {
  if (choosing(p) && !p.choices!.some((c) => c.name === chosen)) { showToast(`Choose the setting to vary in ${p.name} first.`); return false; }
  const base = chosen ? `${p.name} (${chosen})` : p.name;
  const q = withChoice(p, chosen);
  const set = values && q.parameters[0] ? { ...q, parameters: [{ ...q.parameters[0], values }, ...q.parameters.slice(1)] } : q;
  const spec = sweepFromPreset(set, freshName(base, (experiments.value ?? []).map((x) => x.name)));
  if (typeof spec === "string") { showToast(spec); return false; }
  return createSweep(spec, p.name, chosen, open);
}

/** A preset: what it sets up, a button to start an experiment from it, and its editor. */
export function PresetDoc({ docId, name }: { docId: string; name?: string }) {
  const saved = name ? presets.value.find((p) => p.name === name) : undefined;
  const key = `preset ${docId} `;
  const [p, setP] = useKept<Preset>(`${key}p`, () => saved ?? EMPTY_PRESET());
  const [editing, setEditing] = useKept(`${key}editing`, !saved);
  const [valuesText, setValuesText] = useKept(`${key}values`, (saved ?? p).parameters[0]?.values.join(", ") ?? "");
  const [busy, setBusy] = useState(false);
  const [mode, setMode] = useKept<"instructor" | "student">(`${key}mode`, () => (choosing(saved) ? "student" : "instructor"));
  useEffect(() => { refreshPresets(); }, []);
  const gs = globals();
  if (!model.value) return <div class="doc-page"><p class="muted">Open a model first.</p></div>;
  const param = p.parameters[0];
  const setParam = (patch: Partial<Preset["parameters"][number]>) =>
    setP({ ...p, parameters: [{ ...(param ?? { name: "", values: [] }), ...patch }] });
  const save = async () => {
    const values = parseValues(valuesText);
    if (!observing(p) && mode === "student" && !(p.choices ?? []).length) { showToast($t("classroom.tick_at_least_one_setting_the")); return; }
    if (!observing(p) && mode !== "student" && typeof values === "string" && (param?.min == null || param?.max == null)) { showToast(values); return; }
    const keyed = { ...p, keys: keysFor(p.questions, p.keys) };
    const next: Preset = observing(keyed)
      ? { ...keyed, parameters: [], choices: [], kind: "observe", snapshots: keyed.snapshots ?? [] }
      : mode === "student"
      ? { ...keyed, parameters: [], choices: keyed.choices ?? [] }
      : { ...keyed, parameters: param ? [{ ...param, values: typeof values === "string" ? [] : values }] : [], choices: [] };
    setBusy(true);
    try {
      await invoke("preset_save", { id: model.value!.id, preset: next });
      if (saved && saved.name !== next.name) await invoke("preset_delete", { id: model.value!.id, name: saved.name });
      addActivity(`Saved the preset ${next.name}`);
      await refreshPresets();
      setP(next);
      setEditing(false);
      docs.value = docs.value.map((d) => (d.id === docId && d.kind === "preset" ? { ...d, name: next.name } : d));
    } catch (er) { showToast(errorText(er)); } finally { setBusy(false); }
  };
  const remove = async () => {
    if (!saved) { closeDoc(docId); return; }
    const ok = await ask(`Delete the preset ${saved.name}? Experiments made from it keep their settings but no longer lock anything.`,
      { title: "Delete preset", kind: "warning", okLabel: "Delete", cancelLabel: "Cancel" });
    if (!ok) return;
    try {
      await invoke("preset_delete", { id: model.value!.id, name: saved.name });
      addActivity(`Deleted the preset ${saved.name}`);
      await refreshPresets();
      closeDoc(docId);
    } catch (er) { showToast(errorText(er)); }
  };
  const start = async () => {
    setBusy(true);
    try { await experimentFromPreset(p); } finally { setBusy(false); }
  };
  if (!editing && saved) {
    return (
      <div class="doc-page experiment-editor">
        <h2>{p.name}</h2>
        {p.instructions.trim() && <div class="card"><MarkdownView md={p.instructions} id={model.value.id} /></div>}
        <dl class="kv" style="margin-top: 10px">
          {param && <><dt>Varies</dt><dd><span class="mono">{param.name}</span>: {param.values.join(", ") || "values you choose"}{rangeNote(p, param.name) ? ` (${rangeNote(p, param.name)})` : ""}</dd></>}
          {choosing(p) && <><dt>Varies</dt><dd>one setting you choose; the others stay at their values:
            <ul style="margin: 2px 0; padding-inline-start: 18px">{p.choices!.map((c) => <li>{choiceText(c)}</li>)}</ul></dd></>}
          <dt>Runs per value</dt><dd>{p.repetitions}</dd>
          <dt>Each run stops</dt><dd>{stopText(p.stopTick)}</dd>
          <dt>Records</dt><dd class="mono">{p.metrics.join("; ") || "nothing yet"}</dd>
          {p.locked.length > 0 && <><dt>Locked</dt><dd>{p.locked.map((l) => `${l.name} = ${l.value}`).join(", ")}</dd></>}
          {!observing(p) && (p.pictures?.length ?? 0) > 0 && <><dt>Pictures</dt><dd>{p.pictures!.map(pictureText).join("; ")}</dd></>}
          {p.questions.length > 0 && <><dt>Questions</dt><dd><ol style="margin: 0; padding-inline-start: 18px">{p.questions.map((q) => <li>{q}</li>)}</ol></dd></>}
          {instructorMode.value && keysFor(p.questions, p.keys).length > 0 && <><dt>Answer key</dt><dd>{keysFor(p.questions, p.keys).map((k) => `${k.expected}${k.tolerance != null ? ` ± ${k.tolerance}${k.percent ? " %" : ""}` : ""}`).join("; ")} <span class="muted small">(only you see it)</span></dd></>}
        </dl>
        <div class="actions" style="margin-top: 12px">
          <button class="btn primary" data-tour="preset.start" disabled={busy} onClick={() => (choosing(p) ? openDoc({ id: `part-${p.name}`, kind: "part", name: p.name }) : void start())}>
            {choosing(p) ? "Start…" : "Start an experiment from this preset"}</button>
          {instructorMode.value && <>
            <button class="btn" data-tour="preset.edit" onClick={() => setEditing(true)}>Edit the preset</button>
            <button class="btn" onClick={remove}>Delete</button>
          </>}
        </div>
      </div>
    );
  }
  if (!instructorMode.value) return <InstructorOnly what="Presets are made and edited" />;
  const lockedNames = new Set(p.locked.map((l) => l.name));
  return (
    <div class="doc-page experiment-editor">
      <h2>{saved ? `Edit the preset ${saved.name}` : "New preset"}</h2>
      <p class="muted">A part of an assignment: what students do, and the questions they answer.</p>
      <div class="form-grid" style="grid-template-columns: 200px 1fr">
        <label for="pr-name">Name</label>
        <div><input id="pr-name" data-tour="preset.name" type="text" value={p.name} onInput={(ev) => setP({ ...p, name: (ev.target as HTMLInputElement).value })} /></div>
        <label>Instructions</label>
        <div><MarkdownEditor id={model.value.id} label="The preset's instructions" value={p.instructions} rows={8}
          onChange={(instructions) => setP((cur) => ({ ...cur, instructions }))} extra={<ImportButton onText={(md) => setP((cur) => ({ ...cur, instructions: md }))} />} /></div>
        <label>What students do</label>
        <div role="radiogroup" aria-label="What students do">
          <label><input type="radio" name="pr-kind" checked={!observing(p)} onChange={() => setP({ ...p, kind: "experiment" })} /> Run an experiment</label>{" "}
          <label><input type="radio" name="pr-kind" checked={observing(p)} onChange={() => setP({ ...p, kind: "observe" })} /> Observe the model, with snapshots</label>
        </div>
        {observing(p) && <>
          <label for="pr-snaps">Moments to capture, one per line</label>
          <div><textarea id="pr-snaps" rows={3} style="width: 100%" placeholder={"At tick 200: How many wolves are there?\nWhen the sheep crash"}
            value={snapshotsText(p.snapshots ?? [])} onChange={(ev) => setP({ ...p, snapshots: parseSnapshots((ev.target as HTMLTextAreaElement).value) })} />
            <span class="muted small">Each with its questions after a colon, separated by semicolons. Leave it empty for snapshots the student takes as they like.</span></div>
        </>}
        {!observing(p) && <>
        <label>Who chooses the slider to vary</label>
        <div role="radiogroup" aria-label="Who chooses the slider to vary">
          <label><input type="radio" name="pr-mode" checked={mode === "instructor"} onChange={() => setMode("instructor")} /> This preset varies one slider</label>{" "}
          <label><input type="radio" name="pr-mode" checked={mode === "student"} onChange={() => setMode("student")} /> The student chooses one of several</label>
        </div>
        {mode === "student" && <>
          <label>Settings the student may choose</label>
          <ChoicesEditor choices={p.choices ?? []} locked={p.locked.map((l) => l.name)} onChange={(choices) => setP({ ...p, choices })} detailed={false} />
        </>}
        {mode === "instructor" && <>
        <label for="pr-param">Slider to vary</label>
        <div><select id="pr-param" data-tour="preset.vary" value={param?.name ?? ""} onChange={(ev) => {
          const n = (ev.target as HTMLSelectElement).value;
          const g = gs.find((x) => x.name === n);
          setP({ ...p, locked: p.locked.filter((l) => l.name !== n), parameters: [{ name: n, values: g ? startingValues(g) : [], min: g?.min ?? null, max: g?.max ?? null }] });
          setValuesText(g ? startingValues(g).join(", ") : "");
        }}>{gs.map((g) => <option value={g.name}>{g.name}</option>)}</select></div>
        <label for="pr-values">Values</label>
        <div><input id="pr-values" data-tour="preset.values" type="text" value={valuesText} onInput={(ev) => setValuesText((ev.target as HTMLInputElement).value)} /></div>
        </>}
        </>}
        <label for="pr-q">Questions, one per line</label>
        <div data-tour="preset.questions"><textarea id="pr-q" rows={4} style="width: 100%" value={p.questions.join("\n")}
          onInput={(ev) => setP({ ...p, questions: (ev.target as HTMLTextAreaElement).value.split("\n") })}
          onBlur={() => setP({ ...p, questions: p.questions.map((q) => q.trim()).filter(Boolean) })} /></div>
        {p.questions.some((q) => q.trim()) && <>
          <label>Answer key</label>
          <AnswerKeyEditor questions={p.questions.map((q) => q.trim()).filter(Boolean)} keys={p.keys ?? []}
            onChange={(keys) => setP({ ...p, keys })} />
        </>}
      </div>
      <p class="muted small">Locked settings, runs per value, when each run stops and what to record are under <strong>More</strong>.</p>
      <More>
      <div class="form-grid" style="grid-template-columns: 200px 1fr">
        {!observing(p) && mode === "instructor" && <>
        <label>Values students may choose</label>
        <div>from <input type="number" aria-label="Smallest allowed value" style="width: 90px" value={param?.min ?? ""}
            onInput={(ev) => { const v = (ev.target as HTMLInputElement).value; setParam({ min: v === "" ? null : Number(v) }); }} />
          {" "}to <input type="number" aria-label="Largest allowed value" style="width: 90px" value={param?.max ?? ""}
            onInput={(ev) => { const v = (ev.target as HTMLInputElement).value; setParam({ max: v === "" ? null : Number(v) }); }} />
          <span class="muted small"> (empty for any value)</span></div>
        </>}
        {!observing(p) && mode === "student" && <>
          <label>Each setting's values and range</label>
          <ChoicesEditor choices={p.choices ?? []} locked={p.locked.map((l) => l.name)} onChange={(choices) => setP({ ...p, choices })} detailed />
        </>}
        <label>Locked ("do not change")</label>
        <div>
          <p class="muted small" style="margin: 0 0 4px">A lock is a record, not a barrier: a student who changes a locked setting is asked first, and the change is listed when you check their submission.</p>
          {gs.filter((g) => (mode === "student" ? !(p.choices ?? []).some((c) => c.name === g.name) : g.name !== param?.name)).map((g) => {
            const l = p.locked.find((x) => x.name === g.name);
            return (
              <div style="display: flex; gap: 6px; align-items: center">
                <label><input type="checkbox" checked={lockedNames.has(g.name)} onChange={(ev) => {
                  const on = (ev.target as HTMLInputElement).checked;
                  setP({ ...p, locked: on ? [...p.locked, { name: g.name, value: g.value }] : p.locked.filter((x) => x.name !== g.name) });
                }} /> <span class="mono">{g.name}</span></label>
                {l && <>at <input type="text" aria-label={`Locked value of ${g.name}`} style="width: 90px" value={l.value}
                  onInput={(ev) => setP({ ...p, locked: p.locked.map((x) => (x.name === g.name ? { ...x, value: (ev.target as HTMLInputElement).value } : x)) })} /></>}
              </div>
            );
          })}
        </div>
        {!observing(p) && <>
        <label>Record at the end of each run</label>
        <MetricsPicker metrics={p.metrics} onChange={(metrics) => setP({ ...p, metrics })} idPrefix="pr" />
        <label for="pr-reps">Runs per value</label>
        <div><input id="pr-reps" type="number" min={1} style="width: 80px" value={p.repetitions} onInput={(ev) => setP({ ...p, repetitions: Number((ev.target as HTMLInputElement).value) || 1 })} /></div>
        <label for="pr-stop">Stop at tick (0 lets the model stop itself)</label>
        <div><input id="pr-stop" data-tour="preset.stop" type="number" min={0} style="width: 90px" value={p.stopTick} onInput={(ev) => setP({ ...p, stopTick: Math.max(0, Number((ev.target as HTMLInputElement).value) || 0) })} /></div>
        <label for="pr-pictures">Pictures of the view, one per line</label>
        <PicturesField id="pr-pictures" value={p.pictures ?? []} onChange={(pictures) => setP({ ...p, pictures })} />
        <label>Before Run, the student writes</label>
        <NeedsField all={RUN_NEEDS} value={runNeeds(p)} onChange={(beforeRun) => setP({ ...p, beforeRun })} />
        <span />
        <div><label><input type="checkbox" checked={!!p.keepHypothesis} onChange={(ev) => setP({ ...p, keepHypothesis: (ev.target as HTMLInputElement).checked })} />
          {" "}Keep the hypothesis once the runs start</label>
          <div class="muted small">Changing the hypothesis or reasoning after Run asks first, and the submission and its check show both versions.</div></div>
        </>}
        <label>The part is completed with</label>
        <NeedsField all={NEXT_NEEDS} value={nextNeeds(p)} onChange={(beforeNext) => setP({ ...p, beforeNext })} />
      </div>
      </More>
      <div class="actions" style="margin-top: 12px">
        <button class="btn primary" data-tour="preset.save" disabled={busy} onClick={save}>Save the preset</button>
        {saved && <button class="btn" onClick={() => { setP(saved); setValuesText(saved.parameters[0]?.values.join(", ") ?? ""); setEditing(false); }}>Cancel</button>}
        {saved && <button class="btn" onClick={remove}>Delete</button>}
      </div>
    </div>
  );
}

/** The presets, for the Experiments panel. */
export function PresetsList() {
  const id = model.value?.id;
  useEffect(() => { void refreshPresets().then(() => { if (id !== undefined) void offerInstructorMode(id); }); }, [id]);
  if (presets.value.length === 0 && !instructorMode.value) return null;
  return (
    <>
      <div class="panel-head" style="padding: 8px 6px 0"><span>Presets</span></div>
      {presets.value.length === 0
        ? <p class="empty-note">No presets. An instructor's preset sets up an experiment and locks sliders.</p>
        : (
          <ul class="tree" aria-label="Presets">
            {presets.value.map((p) => (
              <li><button onClick={() => openDoc({ id: `preset-${p.name}`, kind: "preset", name: p.name })}>
                <span class="kind">preset</span><span>{p.name}</span>
              </button></li>
            ))}
          </ul>
        )}
    </>
  );
}

/** The settings a student may choose to vary: each slider ticked, with its starting values, the
 * range they may choose in, and the value it is held at when another is chosen. */
function ChoicesEditor({ choices, locked, onChange, detailed = true }: { choices: PresetChoice[]; locked: string[]; onChange: (c: PresetChoice[]) => void; detailed?: boolean }) {
  const sliders = globals().filter((g) => g.kind === "slider" && !locked.includes(g.name));
  const set = (name: string, patch: Partial<PresetChoice>) => onChange(choices.map((c) => (c.name === name ? { ...c, ...patch } : c)));
  const num = (v: string) => (v.trim() === "" ? null : Number(v));
  if (!detailed) {
    // Which settings, at a glance; their values and ranges are under More.
    return (
      <div class="choice-ticks">
        {sliders.map((g) => (
          <label><input type="checkbox" checked={choices.some((x) => x.name === g.name)} onChange={(ev) => onChange((ev.target as HTMLInputElement).checked
            ? [...choices, { name: g.name, values: startingValues(g), min: g.min ?? null, max: g.max ?? null, value: g.value }]
            : choices.filter((x) => x.name !== g.name))} /> <span class="mono">{g.name}</span></label>
        ))}
      </div>
    );
  }
  return (
    <div>
      {sliders.filter((g) => choices.some((x) => x.name === g.name)).map((g) => {
        const c = choices.find((x) => x.name === g.name);
        return (
          <div style="display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin: 2px 0">
            <label><input type="checkbox" checked={!!c} onChange={(ev) => onChange((ev.target as HTMLInputElement).checked
              ? [...choices, { name: g.name, values: startingValues(g), min: g.min ?? null, max: g.max ?? null, value: g.value }]
              : choices.filter((x) => x.name !== g.name))} /> <span class="mono">{g.name}</span></label>
            {c && <>
              values <input type="text" aria-label={`Starting values of ${g.name}`} style="width: 110px" value={c.values.join(", ")}
                onChange={(ev) => { const v = parseValues((ev.target as HTMLInputElement).value); if (typeof v !== "string") set(g.name, { values: v }); }} />
              from <input type="number" aria-label={`Smallest value of ${g.name}`} style="width: 70px" value={c.min ?? ""} onInput={(ev) => set(g.name, { min: num((ev.target as HTMLInputElement).value) })} />
              to <input type="number" aria-label={`Largest value of ${g.name}`} style="width: 70px" value={c.max ?? ""} onInput={(ev) => set(g.name, { max: num((ev.target as HTMLInputElement).value) })} />
              held at <input type="text" aria-label={`The value ${g.name} is held at when another is chosen`} style="width: 70px" value={c.value}
                onInput={(ev) => set(g.name, { value: (ev.target as HTMLInputElement).value })} />
            </>}
          </div>
        );
      })}
      <span class="muted small">Before the student chooses, none of these is locked. Once one is chosen, the others are held at their values.</span>
    </div>
  );
}

/** The pictures of the view an experiment part asks for, one per line in words ("At tick
 * 500 of the first run of each value"), kept as typed while the list follows it. */
function PicturesField({ id, value, onChange }: { id: string; value: PictureSpec[]; onChange: (v: PictureSpec[]) => void }) {
  const [text, setText] = useState(() => picturesText(value));
  const read = parsePictures(text);
  const unread = text.split("\n").filter((l) => l.trim() && !parsePictures(l).length);
  return (
    <div>
      <textarea id={id} rows={2} style="width: 100%" value={text} placeholder={"At tick 500 of the first run of each value\nAt the end of run 1"}
        onInput={(ev) => { const t = (ev.target as HTMLTextAreaElement).value; setText(t); onChange(parsePictures(t)); }} />
      <span class="muted small">{unread.length ? `Not read: "${unread[0].trim()}". Name a tick ("at tick 500") or the end.`
        : read.length ? "When the runs have finished, Logos runs these again from their seeds on the Interface tab and keeps the view and the monitors, for the exported document and the submission."
        : "A tick or the end, and which runs (the first, the first of each value, every run, or run numbers). Empty for none."}</span>
    </div>
  );
}

/** Ticks for a part's conditions (what Run waits for, what completes the part). */
function NeedsField({ all, value, onChange }: { all: { id: string; label: string }[]; value: string[]; onChange: (v: string[]) => void }) {
  return (
    <div>
      {all.map((n) => (
        <label style="display: block"><input type="checkbox" checked={value.includes(n.id)}
          onChange={(ev) => onChange((ev.target as HTMLInputElement).checked ? all.map((x) => x.id).filter((x) => x === n.id || value.includes(x)) : value.filter((x) => x !== n.id))} />
          {" "}{n.label}</label>
      ))}
    </div>
  );
}

/** A text box of one item per line, kept as typed while the list follows it. */
function LinesField({ id, value, onChange, rows = 3, show = (s) => s, read = (s) => s }: {
  id: string; value: string[]; onChange: (v: string[]) => void; rows?: number; show?: (s: string) => string; read?: (s: string) => string;
}) {
  const [text, setText] = useState(() => value.map(show).join("\n"));
  return <textarea id={id} rows={rows} style="width: 100%" value={text} onInput={(ev) => {
    const t = (ev.target as HTMLTextAreaElement).value;
    setText(t);
    onChange(t.split("\n").map((x) => x.trim()).filter(Boolean).map(read));
  }} />;
}

/** An imported preset's fields, to change before it is saved. */
export function ImportedPresetFields({ p, onChange }: { p: Preset; onChange: (p: Preset) => void }) {
  const m = model.value!;
  const q = p.parameters[0];
  const sliders = globals().filter((g) => g.kind === "slider");
  const [valuesText, setValuesText] = useState(q?.values.join(", ") ?? "");
  const id = (k: string) => `ir-${p.name.replace(/\W+/g, "-")}-${k}`;
  const num = (v: string, min: number) => Math.max(min, Math.floor(Number(v)) || min);
  return (
    <div class="form-grid" style="grid-template-columns: 160px 1fr; margin: 6px 0">
      <label for={id("name")}>Name</label>
      <div><input id={id("name")} type="text" value={p.name} onInput={(ev) => onChange({ ...p, name: (ev.target as HTMLInputElement).value })} /></div>
      {choosing(p) && <>
        <label>The student chooses one of</label>
        <ChoicesEditor choices={p.choices ?? []} locked={p.locked.map((l) => l.name)} onChange={(choices) => onChange({ ...p, choices })} />
      </>}
      {!choosing(p) && <>
      <label for={id("varies")}>Varies</label>
      <div><select id={id("varies")} value={q?.name ?? ""} onChange={(ev) => {
        const g = sliders.find((x) => x.name === (ev.target as HTMLSelectElement).value);
        const values = g ? startingValues(g) : [];
        setValuesText(values.join(", "));
        onChange({ ...p, parameters: g ? [{ name: g.name, values, min: g.min ?? null, max: g.max ?? null }] : [], locked: p.locked.filter((l) => l.name !== g?.name) });
      }}>
        <option value="">Choose a slider</option>
        {sliders.map((g) => <option value={g.name}>{g.name}</option>)}
      </select></div>
      <label for={id("values")}>Values</label>
      <div><input id={id("values")} type="text" value={valuesText} disabled={!q} onInput={(ev) => {
        const t = (ev.target as HTMLInputElement).value;
        setValuesText(t);
        const v = parseValues(t);
        if (q && typeof v !== "string") onChange({ ...p, parameters: [{ ...q, values: v }] });
      }} /></div>
      </>}
      <label for={id("reps")}>Runs per value</label>
      <div><input id={id("reps")} type="number" min={1} value={p.repetitions} onInput={(ev) => onChange({ ...p, repetitions: num((ev.target as HTMLInputElement).value, 1) })} /></div>
      <label for={id("stop")}>Each run stops at tick</label>
      <div><input id={id("stop")} type="number" min={0} value={p.stopTick} onInput={(ev) => onChange({ ...p, stopTick: num((ev.target as HTMLInputElement).value, 0) })} />
        <span class="muted small"> 0: when the model stops itself</span></div>
      <label for={id("records")}>Records, one per line</label>
      <div><LinesField id={id("records")} value={p.metrics} onChange={(metrics) => onChange({ ...p, metrics })} /></div>
      {!observing(p) && <>
        <label for={id("pictures")}>Pictures of the view, one per line</label>
        <PicturesField id={id("pictures")} value={p.pictures ?? []} onChange={(pictures) => onChange({ ...p, pictures })} />
      </>}
      <label for={id("locked")}>Locked, one per line</label>
      <div><LinesField id={id("locked")} rows={5} value={p.locked.map((l) => `${l.name} = ${l.value}`)}
        onChange={(lines) => onChange({ ...p, locked: lines.map((l) => { const at = l.indexOf("="); return at < 0 ? { name: l, value: "" } : { name: l.slice(0, at).trim(), value: l.slice(at + 1).trim() }; }).filter((l) => l.name && l.value) })} /></div>
      <label for={id("questions")}>Questions, one per line</label>
      <div><LinesField id={id("questions")} rows={4} value={p.questions} onChange={(questions) => onChange({ ...p, questions })} /></div>
      <label>Instructions</label>
      <div><MarkdownEditor id={m.id} label="The part's instructions" value={p.instructions} rows={8} onChange={(instructions) => onChange({ ...p, instructions })} /></div>
    </div>
  );
}
