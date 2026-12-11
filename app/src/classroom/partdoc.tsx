// A part of an assignment: its snapshots and observations, or its experiment, with the tools to run it.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import {
  activeDoc, addActivity, closeDoc, dirty, docs, model, modelTab, monitors as shownMonitors, observePart, observeRun, flushSaves,
  observationVersion, openDoc, openPart, rememberOpenWork, saveModel, shownGlobals, replaying, showToast, ticks,
} from "../state";
import { type ReplayPlan, partRunStarted, replayPlan, takePictures, watchRun } from "../experiments/replay";
import { confirmDialog } from "../shell/dialog";
import { Icon } from "../icons";
import { editExperiment, experiments, past, studies } from "../experiments/panel";
import { MarkdownView } from "./mdeditor";
import {
  type Notes, NO_NOTES, outsideRange, parseValues, rangeNote, stopText, choosing, orderAttempts, withChoice, type Observation,
  type Snapshot, observationFolder, observing, joinWords, runMissing,
} from "./logic";
import { $t } from "../i18n";
import { AutoText, NotesSection, SavedLine, SummaryView } from "./notes";
import { EMPTY_PRESET, experimentFromPreset } from "./presetdoc";
import { More, presets, refreshPresets } from "./common";
import { useKept } from "./keep";

/** The experiments made from the part `name`: the one set up and not run yet first (the
 * current attempt), then the newest run, as the host orders them (`experiments_of`). */
function partExperiments(name: string): { name: string; chosen: string | null; values: string[]; runs: number }[] {
  const runsOf = (exp: string) => past.value.filter((r) => r.experiment === exp).reduce((n, r) => n + r.saved, 0);
  const newest = (exp: string) => past.value.filter((r) => r.experiment === exp).map((r) => r.created).sort().pop() ?? "";
  const mine = (experiments.value ?? []).filter((e) => e.settings.preset === name).map((e, i) => {
    const q = presets.value.find((p) => p.name === name);
    const varied = withChoice(q ?? EMPTY_PRESET(), e.settings.chosen).parameters[0]?.name;
    const vs = e.valueSets.find((v) => v.variable === varied);
    return { name: e.name, chosen: e.settings.chosen ?? null, values: vs && vs.kind === "enumerated" ? vs.values : [], runs: runsOf(e.name), at: newest(e.name), i };
  });
  return orderAttempts(mine);
}

/** A part's page, where Start leads: its instructions; in a part where the student
 * chooses, the choice, with each setting's values and range; then the experiment it sets up,
 * filled in from the choice. Nothing runs until Run on the experiment's page. Before the first
 * run the choice can change; after it, only by starting over, which keeps the runs. */
export function PartDoc({ name }: { name: string }) {
  return observing(presets.value.find((x) => x.name === name)) ? <ObservePartDoc name={name} /> : <ExperimentPartDoc name={name} />;
}

/** Keeps a snapshot of the observation part `part`: the view's picture, the tick, every
 * monitor's value, and the run since setup, for re-running. Named for the next moment the part
 * names that has none yet. */
export async function takeSnapshot(part: string): Promise<void> {
  const m = model.value;
  const p = presets.value.find((x) => x.name === part);
  if (!m || !p) return;
  const canvas = document.querySelector<HTMLCanvasElement>(".w-view .view-area canvas[role=img]")
    ?? document.querySelector<HTMLCanvasElement>(".popout canvas[role=img]");
  if (!canvas) { showToast($t("classroom.show_the_interface_tab_to_take")); return; }
  try {
    const o = await invoke<Observation>("observation_get", { id: m.id, part });
    const named = (p.snapshots ?? []).find((s) => !o.snapshots.some((x) => x.name === s.name));
    const name = named?.name ?? `Snapshot ${o.snapshots.length + 1}`;
    const run = observeRun.value;
    const snapshot: Snapshot = {
      name, tick: ticks.value ?? 0, picture: "",
      monitors: m.widgets.flatMap((w, i) => (w.data.kind === "monitor"
        ? [{ label: w.display || w.data.source, reporter: w.data.source, text: shownMonitors.value[i]?.text ?? "", precision: w.data.precision }] : [])),
      settings: run?.settings ?? shownGlobals(m.widgets).map((g) => ({ name: g.name, value: g.value })),
      seed: run?.seed ?? null, setup: run?.setup ?? "", go: run?.go ?? "", log: run?.log ?? [],
      engine: m.engine ?? "netlogo", note: "", answers: (named?.questions ?? []).map((q) => ({ question: q, answer: "" })), at: "", modelCoreSha256: "",
    };
    await invoke("observation_snapshot", { id: m.id, part, snapshot, picture: canvas.toDataURL("image/png") });
    observationVersion.value++;
    addActivity(`Took ${name} of ${part} at tick ${snapshot.tick}`);
    showToast(`${name} kept, at tick ${snapshot.tick}. Add your note on the part's page.`);
  } catch (er) { showToast(errorText(er)); }
}

/** An observation part's page: its instructions, where to run the model, and each snapshot
 * with its picture, note and answers, then the part's questions. Notes and answers save as they
 * are typed. */
function ObservePartDoc({ name }: { name: string }) {
  const m = model.value!;
  const p = presets.value.find((x) => x.name === name)!;
  const [o, setO] = useState<Observation | null>(null);
  // The newest observation, so saves made one after another build on each other.
  const latest = useRef<Observation | null>(null);
  latest.current = o;
  useEffect(() => {
    observePart.value = name;
    // The part's held settings are the world's while it is open (`holdInWorld`).
    openPart.value = name;
    rememberOpenWork(m.path, { kind: "part", name });
  }, [name]);
  useEffect(() => { void invoke<Observation>("observation_get", { id: m.id, part: name }).then(setO).catch(() => setO(null)); }, [name, observationVersion.value]);
  if (!o) return <div class="doc-page"><p class="muted">Reading…</p></div>;
  const save = async (change: (o: Observation) => Observation) => {
    if (!latest.current) return;
    const next = change(latest.current);
    latest.current = next;
    setO(next);
    try { await invoke<Observation>("observation_save", { id: m.id, observation: next }); } catch (er) { showToast(errorText(er)); throw er; }
  };
  const same = (a: Snapshot, b: Snapshot) => a.name === b.name && a.at === b.at;
  const answers = p.questions.map((q) => ({ question: q, answer: o.answers.find((a) => a.question === q)?.answer ?? "" }));
  const named = p.snapshots ?? [];
  const extra = o.snapshots.filter((s) => !named.some((n) => n.name === s.name));
  const edit = (s: Snapshot, patch: (s: Snapshot) => Partial<Snapshot>) =>
    save((cur) => ({ ...cur, snapshots: cur.snapshots.map((x) => (same(x, s) ? { ...x, ...patch(x) } : x)) }));
  const remove = (s: Snapshot) => void save((cur) => ({ ...cur, snapshots: cur.snapshots.filter((x) => !same(x, s)) })).catch(() => {});
  const setAnswer = (question: string, answer: string) => save((cur) => ({
    ...cur,
    answers: cur.answers.some((a) => a.question === question)
      ? cur.answers.map((a) => (a.question === question ? { ...a, answer } : a))
      : [...cur.answers, { question, answer }],
  }));
  return (
    <div class="doc-page experiment-editor part-page">
      <h2>{name}</h2>
      {p.instructions.trim() && <div class="card"><MarkdownView md={p.instructions} id={m.id} /></div>}
      <p>{!p.instructions.trim() && <>Run the model on the Interface tab: press setup, then go. Press <strong>Snapshot</strong> there at {named.length ? "each moment below" : "each moment you want to keep"}.{" "}</>}
        <button class="btn small" onClick={() => { activeDoc.value = "model"; modelTab.value = "interface"; }}>Go to the Interface tab</button></p>
      {named.map((n) => {
        const s = o.snapshots.find((x) => x.name === n.name);
        return (
          <section class="card snapshot-card">
            <h3>{n.name}</h3>
            {s ? <SnapshotView part={name} s={s} onEdit={(patch) => edit(s, patch)} onRemove={() => remove(s)} />
              : <><p class="muted small">Not taken yet.</p>{n.questions.length > 0 && <ol class="small">{n.questions.map((q) => <li>{q}</li>)}</ol>}</>}
          </section>
        );
      })}
      {extra.map((s) => (
        <section class="card snapshot-card">
          <h3>{s.name}</h3>
          <SnapshotView part={name} s={s} onEdit={(patch) => edit(s, patch)} onRemove={() => remove(s)} />
        </section>
      ))}
      {!named.length && !extra.length && <p class="muted">No snapshots yet.</p>}
      {answers.length > 0 && (
        <section>
          <h3>Questions</h3>
          {answers.map((a, i) => (
            <label class="answer">{a.question}
              <AutoText id={`ob-${name.replace(/\W+/g, "-")}-q${i}`} value={a.answer} onCommit={(v) => setAnswer(a.question, v)} />
            </label>
          ))}
        </section>
      )}
      <SavedLine />
    </div>
  );
}

/** A snapshot: its picture, the tick and monitors, the student's note and its answers. */
function SnapshotView({ part, s, onEdit, onRemove }: {
  part: string; s: Snapshot; onEdit: (patch: (s: Snapshot) => Partial<Snapshot>) => Promise<void>; onRemove: () => void;
}) {
  const m = model.value!;
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    if (!s.picture) return;
    void invoke<{ address: string | null }>("info_media", { id: m.id, src: `file:${encodeURI(`${observationFolder(part)}/${s.picture}`)}` })
      .then((r) => setSrc(r.address)).catch(() => setSrc(null));
  }, [s.picture]);
  const key = `sn-${`${part}-${s.name}-${s.at}`.replace(/\W+/g, "-")}`;
  return (
    <div>
      <p class="muted small">At tick {s.tick}{s.monitors.length ? ": " + s.monitors.map((x) => `${x.label} ${x.text}`).join(", ") : ""}</p>
      {src && <img class="snapshot-picture" src={src} alt={`The view at tick ${s.tick}`} />}
      <label class="answer">Your note
        <AutoText id={`${key}-note`} rows={2} value={s.note} onCommit={(note) => onEdit(() => ({ note }))} />
      </label>
      {s.answers.map((a, i) => (
        <label class="answer">{a.question}
          <AutoText id={`${key}-a${i}`} rows={2} value={a.answer}
            onCommit={(v) => onEdit((cur) => ({ answers: cur.answers.map((x, j) => (j === i ? { ...x, answer: v } : x)) }))} />
        </label>
      ))}
      <button class="link-btn small" onClick={onRemove}>Remove this snapshot</button>
    </div>
  );
}

/** An experiment part in one tab, in three steps: choose the
 * setting and its values; write the hypothesis and reasoning, then Run, which waits for what the
 * part asks first; the results with the questions, and, once the part is completed, the next
 * part. Before the first run the choice can change; after it, only by starting over, which keeps
 * the runs. The experiment's own page is one click away for the details. */
function ExperimentPartDoc({ name }: { name: string }) {
  const m = model.value;
  const p = presets.value.find((x) => x.name === name);
  const current = partExperiments(name)[0];
  const ran = !!current && current.runs > 0;
  const [restart, setRestart] = useState(false);
  const fixed = ran && !restart;
  const [chosen, setChosen] = useState(current?.chosen ?? "");
  const [valuesText, setValuesText] = useState("");
  const [busy, setBusy] = useState(false);
  const [watch, setWatch] = useState(false);
  const [unkept, setUnkept] = useState(false);
  const [left, setLeft] = useState<{ complete: boolean; left: string[]; next: string | null } | null>(null);
  const e = current ? experiments.value?.find((x) => x.name === current.name) : undefined;
  // The notes as last saved here, so saves one after another build on each other.
  const settingsRef = useRef<{ name: string; settings: NonNullable<typeof e>["settings"] } | null>(null);
  if (e && settingsRef.current?.name !== e.name) settingsRef.current = { name: e.name, settings: e.settings };
  const [notes, setNotes] = useState<Notes>(e?.settings.notes ?? NO_NOTES);
  useEffect(() => { setNotes(settingsRef.current?.settings.notes ?? NO_NOTES); }, [e?.name]);
  const running = current ? Object.values(studies.value).find((v) => v.name === current.name && ["starting", "running", "stopping"].includes(v.state)) : undefined;
  const done = current ? past.value.filter((r) => r.experiment === current.name && r.complete).sort((a, b) => b.created.localeCompare(a.created))[0] : undefined;
  const [step, setStep] = useKept<1 | 2 | 3>(`part ${m?.path ?? ""} ${name} step`, () => (!current ? 1 : done || running ? 3 : 2));
  useEffect(() => { void refreshPresets(); }, []);
  useEffect(() => { if (m) rememberOpenWork(m.path, { kind: "part", name }); }, [name]);
  // What the part still needs before the next one, as the host counts it.
  const refreshLeft = () => {
    if (!m) return;
    invoke<{ parts: { part: string; complete?: boolean; left?: string[] }[] } | null>("assignment_view", { id: m.id }).then((v) => {
      const i = v?.parts.findIndex((x) => x.part === name) ?? -1;
      if (!v || i < 0) { setLeft(null); return; }
      setLeft({ complete: v.parts[i].complete !== false, left: v.parts[i].left ?? [], next: v.parts[i + 1]?.part ?? null });
    }).catch(() => setLeft(null));
  };
  useEffect(refreshLeft, [m?.id, done?.dir, running?.state, step]);
  // The values start as the experiment has them, or as the part offers them for the choice.
  const q = p ? withChoice(p, chosen || null) : null;
  const param = q?.parameters[0];
  const startValues = !restart && current && current.chosen === (chosen || null) && current.values.length ? current.values : param?.values ?? [];
  useEffect(() => { setValuesText(startValues.join(", ")); }, [chosen, current?.name, restart, param?.name]);
  if (!m) return <div class="doc-page"><p class="muted">Open a model first.</p></div>;
  if (!p || !q) return <div class="doc-page"><p class="muted">This model's settings have no part named {name}.</p></div>;
  const parsed = parseValues(valuesText);
  const values = typeof parsed === "string" ? [] : parsed;
  const outside = param ? outsideRange(q, param.name, values) : [];
  const problem = choosing(p) && !chosen ? "Choose the setting you'll vary first."
    : typeof parsed === "string" ? parsed
    : outside.length ? `${outside.join(", ")} ${outside.length === 1 ? "is" : "are"} outside the range of ${param!.name} (${rangeNote(q, param!.name)})`
    : null;
  const changed = !current || restart || current.chosen !== (chosen || null) || current.values.join(",") !== values.join(",");
  const setUp = async () => {
    if (problem) { showToast(problem); return; }
    setBusy(true);
    try {
      // Before the first run, the part's experiment is set up again with the new choice.
      if (current && !ran && await editExperiment({ op: "delete", name: current.name }, `Set up ${name} again`)) {
        for (const d of docs.value) if (d.kind === "experiment" && d.name === current.name) closeDoc(d.id);
      }
      if (await experimentFromPreset(p, chosen || undefined, values, false)) { setRestart(false); setStep(2); }
    } finally { setBusy(false); }
  };
  const startOver = async () => {
    const r = await confirmDialog({
      title: "Start over with another setting?",
      message: `The runs of ${current!.name} are kept, and stay on record. The part's choice changes to the setting you pick now, in a new experiment, and Submit takes that one once it has run.`,
      okLabel: "Start over", cancelLabel: "Cancel",
    });
    if (r.ok) { setRestart(true); setChosen(""); setStep(1); }
  };
  // The notes save as they are typed, into the experiment's settings, as its own page saves them.
  const updateNotes = (change: (n: Notes) => Notes): Promise<void> => {
    const cur = settingsRef.current;
    if (!cur) return Promise.resolve();
    const next = { ...cur.settings, notes: change(cur.settings.notes ?? NO_NOTES) };
    settingsRef.current = { name: cur.name, settings: next };
    setNotes(next.notes);
    if (experiments.value) experiments.value = experiments.value.map((x) => (x.name === cur.name ? { ...x, settings: next } : x));
    return invoke<void>("experiment_save_settings", { id: m.id, name: cur.name, settings: next }).then(refreshLeft);
  };
  const missing = e ? runMissing(withChoice(p, current?.chosen ?? null), notes) : [];
  const kept = !!p.keepHypothesis && ran && !unkept;
  const unkeep = async () => {
    const ok = await ask("This part keeps your hypothesis and reasoning as they were when the runs started. If you change them now, "
      + "your submission shows both versions, and your instructor sees that they changed.",
      { title: "Change the hypothesis?", kind: "warning", okLabel: "Change anyway", cancelLabel: "Cancel" });
    if (ok) { setUnkept(true); addActivity(`Changed the hypothesis of ${name} after its runs`); }
  };
  const run = async () => {
    const cur = settingsRef.current;
    if (!cur || missing.length) return;
    if (dirty.value) await saveModel();
    await flushSaves();
    try {
      const id = await invoke<number>("experiment_run", { id: m.id, name: cur.name, settings: cur.settings, resume: null, replay: null });
      addActivity(`Started experiment ${cur.name}`);
      setStep(3);
      void partRunStarted(cur.name, id, watch);
    } catch (er) { showToast(errorText(er)); }
  };
  const nextPart = () => {
    if (!left?.next) return;
    openDoc({ id: `part-${left.next}`, kind: "part", name: left.next });
    // One tab per part: this one closes; the card and the side bar still open it.
    for (const d of docs.value) if (d.kind === "part" && d.name === name) closeDoc(d.id);
  };
  const can2 = !!current && !restart, can3 = can2 && (ran || !!running);
  const steps: { n: 1 | 2 | 3; label: string; on: boolean }[] = [
    { n: 1, label: "Choose", on: true }, { n: 2, label: "Hypothesis and Run", on: can2 }, { n: 3, label: "Results and answers", on: can3 },
  ];
  const openExperiment = () => current && openDoc({ id: `exp-${current.name}`, kind: "experiment", name: current.name });
  return (
    <div class="doc-page experiment-editor part-page">
      <h2>{name}</h2>
      <nav class="part-steps" aria-label={`${name}'s steps`} style="display: flex; gap: 6px; flex-wrap: wrap; margin: 4px 0 12px" data-tour="part.steps">
        {steps.map((x) => (
          <button class={step === x.n ? "btn small primary" : "btn small"} aria-current={step === x.n ? "step" : undefined} disabled={!x.on}
            onClick={() => setStep(x.n)}>{x.n}. {x.label}</button>
        ))}
        {left?.complete && <span class="ok small" style="align-self: center">Completed</span>}
      </nav>

      {step === 1 && <>
        {p.instructions.trim() && <div class="card"><MarkdownView md={p.instructions} id={m.id} /></div>}
        {choosing(p) && (
          <section aria-labelledby="part-choose">
            <h3 id="part-choose">Choose the setting you'll vary</h3>
            <div role="radiogroup" aria-labelledby="part-choose" class="part-choices">
              {p.choices!.map((c) => (
                <label class={fixed ? "disabled" : ""}>
                  <input type="radio" name="part-choice" value={c.name} checked={chosen === c.name} disabled={fixed}
                    onChange={() => setChosen(c.name)} />
                  <span class="mono">{c.name}</span>
                  <span class="muted small">{c.values.join(", ")}{c.min != null && c.max != null ? `; from ${c.min} to ${c.max}` : ""}; otherwise held at {c.value}</span>
                </label>
              ))}
            </div>
            {fixed && <p class="small">You chose {current!.chosen}, and {current!.name} has {current!.runs} run{current!.runs === 1 ? "" : "s"}.{" "}
              <button class="btn small" onClick={() => void startOver()}>Start over with another setting…</button></p>}
          </section>
        )}
        {param && (
          <section aria-labelledby="part-setup">
            <h3 id="part-setup">The experiment</h3>
            <dl class="kv">
              <dt>Varies</dt>
              <dd><span class="mono">{param.name}</span>{" "}
                <input type="text" aria-label={`The values of ${param.name}`} style="width: 160px" value={valuesText} disabled={fixed}
                  onInput={(ev) => setValuesText((ev.target as HTMLInputElement).value)} />
                {rangeNote(q, param.name) && <span class="muted small"> {rangeNote(q, param.name)}</span>}</dd>
              <dt>Runs</dt><dd>{q.repetitions} per value, each {stopText(q.stopTick)}</dd>
            </dl>
            <More>
              <dl class="kv">
                <dt>Held at</dt><dd>{q.locked.map((l) => `${l.name} = ${l.value}`).join(", ") || "nothing"}</dd>
                <dt>Records</dt><dd class="mono">{q.metrics.join("; ") || "nothing yet"}</dd>
              </dl>
            </More>
            {problem && <p class="small err" role="status">{problem}</p>}
          </section>
        )}
        <div class="actions" style="margin-top: 12px">
          {(!current || changed && !fixed)
            ? <button class="btn primary" disabled={busy || !!problem} onClick={() => void setUp()}>{current && !restart ? "Set it up again with these" : "Set up the experiment"}</button>
            : <button class="btn primary" onClick={() => setStep(2)}>Next: your hypothesis</button>}
        </div>
        {!current && <p class="muted small">Nothing runs yet: next you write your hypothesis, then Run.</p>}
      </>}

      {step === 2 && current && <>
        <p class="small">{current.chosen ? <>You vary <span class="mono">{current.chosen}</span></> : <>Varies <span class="mono">{param?.name}</span></>}
          {current.values.length ? `: ${current.values.join(", ")}` : ""}; {q.repetitions} run{q.repetitions === 1 ? "" : "s"} per value, each {stopText(q.stopTick)}.{" "}
          {!ran && <button class="link-btn small" onClick={() => setStep(1)}>Change it</button>}</p>
        <NotesSection name={current.name} notes={notes} preset={name} student only="before" kept={kept} onUnkeep={() => void unkeep()}
          onChange={(change) => updateNotes(change)} />
        <div class="card run-bar" style="margin-top: 12px">
          {missing.length > 0
            ? <span class="muted">Before Run, write {joinWords(missing)}.</span>
            : <span class="muted">{ran ? `Ran before: ${current.runs} runs.` : "Ready to run."}</span>}
          <span style="flex: 1" />
          <PartRunTools experiment={current.name} watch={watch} onWatch={setWatch} />
          <button class="btn primary" disabled={missing.length > 0 || !!running} onClick={() => void run()}><Icon name="play" /> {running ? "Running…" : "Run"}</button>
        </div>
        <p class="muted small"><button class="link-btn small" onClick={openExperiment}>Open the experiment's own page</button> for every setting it holds.</p>
      </>}

      {step === 3 && current && <>
        {running && <p role="status">Running: {running.done} of {running.total || "…"} runs.{watch ? " The first plays on the Interface tab." : ""}</p>}
        {done && <SummaryView dir={done.dir} name={current.name} />}
        {done && <div class="actions" style="align-items: center">
          <PartRunTools experiment={current.name} watch={watch} onWatch={setWatch} firstRun={false} />
          <button class="link-btn small" onClick={() => openDoc({ id: `res-${done.dir}`, kind: "dashboard", runId: -1, name: current.name, dir: done.dir })}>Every run</button>
        </div>}
        {!done && !running && <p class="muted">No finished runs yet: Run them in step 2.</p>}
        <NotesSection name={current.name} notes={notes} preset={name} student only="after" onChange={(change) => updateNotes(change)} />
        {left && (left.complete
          ? <div class="card" role="status" style="margin-top: 12px">
              <strong>{name} is done.</strong>{" "}
              {left.next ? <button class="btn primary" onClick={nextPart}>Start {left.next}</button>
                : <span>That was the last part: Submit… is on the assignment's card.</span>}
            </div>
          : <div class="card" style="margin-top: 12px">
              <span class="muted">Left in {name}: {joinWords(left.left)}.</span>{" "}
              {left.next && <button class="btn" disabled title={`Complete ${name} first`}>Start {left.next}</button>}
            </div>)}
      </>}
    </div>
  );
}

/** Beside Run in a part's experiment: watch the first run as it goes; once it has run,
 * watch any of its runs again, and take the pictures of the view the part asks for. A watched run
 * runs again from its seed on the Interface tab, apart from the experiment's runs, so watching
 * changes no result. */
export function PartRunTools({ experiment, watch, onWatch, firstRun = true }: { experiment: string; watch: boolean; onWatch: (on: boolean) => void; firstRun?: boolean }) {
  const done = past.value.filter((p) => p.experiment === experiment && p.complete).sort((a, b) => b.created.localeCompare(a.created))[0];
  const [plan, setPlan] = useState<ReplayPlan | null>(null);
  const [run, setRun] = useState(1);
  const busy = replaying.value !== null;
  useEffect(() => {
    if (!done) { setPlan(null); return; }
    replayPlan(experiment, done.dir).then(setPlan, () => setPlan(null));
  }, [experiment, done?.dir, busy]);
  const taken = plan ? plan.pictures.filter((p) => plan.taken.some((t) => t.name === p.name)).length : 0;
  return (
    <span class="part-run-tools" style="display: inline-flex; flex-wrap: wrap; gap: 8px; align-items: center">
      {done && plan && plan.runs.length > 0 && <>
        <label>Watch run <select aria-label="The run to watch" value={run} onChange={(ev) => setRun(Number((ev.target as HTMLSelectElement).value))}>
          {plan.runs.map((r) => <option value={r.run}>{r.run}{r.value ? ` (${plan.parameter} ${r.value})` : ""}</option>)}
        </select></label>
        <button class="btn small" disabled={busy} title="Runs it again from its seed on the Interface tab, at a speed you can follow"
          onClick={() => void watchRun(experiment, run, done.dir)}>Watch</button>
      </>}
      {done && plan && plan.pictures.length + plan.missed.length > 0 && <>
        <span class={taken < plan.pictures.length ? "err" : "muted"} title={plan.missed.length ? `No picture where ${plan.missed.join("; ")}.` : undefined}>
          {taken} of {plan.pictures.length} pictures{plan.missed.length ? ` (${plan.missed.length} past a run's end)` : ""}</span>
        <button class="btn small" title={plan.pictures.map((p) => p.name).join(", ")}
          disabled={busy || !plan.pictures.length}
          onClick={() => void takePictures(experiment, done.dir, taken >= plan.pictures.length)}>{taken >= plan.pictures.length ? "Take them again" : "Take the pictures"}</button>
      </>}
      {firstRun && <label title="Run 1 plays on the Interface tab at a speed you can follow, from its own seed, while the other runs go on at full speed. The results are the same either way.">
        <input type="checkbox" checked={watch} onChange={(ev) => onWatch((ev.target as HTMLInputElement).checked)} /> Watch the first run</label>}
    </span>
  );
}
