// The hypothesis, reasoning and answers saved with an experiment, and the summary and report of its runs.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import { addActivity, model, noteSaved, showToast, waitSave, workSaved } from "../state";
import { experiments } from "../experiments/panel";
import { exportHtml } from "./mdeditor";
import { type Answer, type Notes, NO_NOTES, answersFor, fmtStat, monitorsOf, type Pick, asksFor, pickFor } from "./logic";
import { besideModel, presets } from "./common";

/** A text box whose text is saved as it is typed: after a short pause, on leaving it, and
 * at once on Ctrl+S or when the window closes (`flushSaves`). It grows with its text. */
export function AutoText({ id, value, onCommit, rows = 3, label, readOnly = false }: {
  id: string; value: string; onCommit: (v: string) => Promise<void> | void; rows?: number; label?: string; readOnly?: boolean;
}) {
  const [v, setV] = useState(value);
  // What was last saved, so the saved text coming back doesn't undo typing since.
  const committed = useRef(value);
  const commitRef = useRef(onCommit);
  commitRef.current = onCommit;
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const waiting = useRef<(() => Promise<void>) | null>(null);
  useEffect(() => { if (value !== committed.current) { committed.current = value; setV(value); } }, [value]);
  const save = async (text: string) => {
    clearTimeout(timer.current);
    waiting.current = null;
    waitSave(id, null);
    if (text === committed.current) return;
    committed.current = text;
    try { await commitRef.current(text); noteSaved(); } catch { noteSaved(false); }
  };
  // A page closed with typing waiting saves it.
  useEffect(() => () => { if (waiting.current) void waiting.current(); }, []);
  const grow = (el: HTMLTextAreaElement) => {
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight + 2}px`;
  };
  return (
    <textarea id={id} aria-label={label} rows={rows} class="auto-text" value={v} readOnly={readOnly}
      ref={(el) => { if (el) grow(el); }}
      onInput={(ev) => {
        const el = ev.target as HTMLTextAreaElement;
        const text = el.value;
        setV(text);
        grow(el);
        clearTimeout(timer.current);
        const later = () => save(text);
        waiting.current = later;
        waitSave(id, later);
        timer.current = setTimeout(() => void later(), 800);
      }}
      onBlur={(ev) => void save((ev.target as HTMLTextAreaElement).value)} />
  );
}

function NoteArea({ id, label, value, onCommit, rows = 3, readOnly = false }: { id: string; label: string; value: string; onCommit: (v: string) => Promise<void> | void; rows?: number; readOnly?: boolean }) {
  return (
    <>
      <label for={id}>{label}</label>
      <AutoText id={id} value={value} onCommit={onCommit} rows={rows} readOnly={readOnly} />
    </>
  );
}

/** A question answered by choosing one of its options: the variable to record, the
 * hypothesis to support. Saved at once. */
function PickField({ id, pick, value, onCommit }: { id: string; pick: Pick; value: string; onCommit: (v: string) => Promise<void> | void }) {
  const save = async (v: string) => { try { await onCommit(v); noteSaved(); } catch { noteSaved(false); } };
  return (
    <>
      <span id={`${id}-label`} class="pick-label">{pick.question}</span>
      <div role="radiogroup" aria-labelledby={`${id}-label`} class="part-choices">
        {pick.options.map((o) => (
          <label>
            <input type="radio" name={id} value={o} checked={value.trim() === o.trim()} onChange={() => void save(o)} />
            <span>{o}</span>
          </label>
        ))}
      </div>
    </>
  );
}

/** The hypothesis, reasoning and answers, saved with the experiment as they are typed, and the
 * report. `onChange` gets how to change the notes, applied to the newest. In a student's part the
 * extra answers and the report stay out of the way. */
export function NotesSection({ name, notes, preset, onChange, student = false, only, kept = false, onUnkeep }: {
  name: string; notes: Notes | undefined; preset: string | null | undefined;
  onChange: (f: (n: Notes) => Notes) => Promise<void> | void; student?: boolean;
  /** A part's steps show the choices, hypothesis and reasoning before Run, the answers after. */
  only?: "before" | "after";
  /** The hypothesis and reasoning kept from Run: read-only, with Change anyway (`onUnkeep`). */
  kept?: boolean; onUnkeep?: () => void;
}) {
  const n = notes ?? NO_NOTES;
  const p = presets.value.find((x) => x.name === preset);
  const questions = p?.questions ?? [];
  const answers = answersFor(questions, n.answers);
  const asked = questions.length;
  const key = name.replace(/\W+/g, "-");
  const setAsked = (question: string, answer: string) => onChange((cur) => ({
    ...cur,
    answers: cur.answers.some((a) => a.question === question)
      ? cur.answers.map((a) => (a.question === question ? { ...a, answer } : a))
      : [...cur.answers, { question, answer }],
  }));
  const setOther = (i: number, patch: Partial<Answer>) => onChange((cur) => {
    const list = answersFor(questions, cur.answers);
    return { ...cur, answers: list.map((a, j) => (j === i ? { ...a, ...patch } : a)).filter((a, j) => j < asked || a.question.trim() || a.answer.trim()) };
  });
  const picks = answers.filter((a, i) => i < asked && pickFor(p, a.question));
  const before = only !== "after", after = only !== "before";
  return (
    <section aria-label="Notes" data-tour="part.notes">
      <h3>{only === "before" ? "Your hypothesis" : student ? "Your answers" : "Hypothesis and answers"}</h3>
      <div class="form-grid" style="grid-template-columns: 200px 1fr">
        {before && picks.map((a) => <PickField id={`nt-${key}-pick-${questions.indexOf(a.question)}`} pick={pickFor(p, a.question)!} value={a.answer}
          onCommit={(answer) => setAsked(a.question, answer)} />)}
        {before && asksFor(p, "hypothesis") && <NoteArea id={`nt-${key}-hyp`} label="Hypothesis" value={n.hypothesis} readOnly={kept} onCommit={(hypothesis) => onChange((cur) => ({ ...cur, hypothesis }))} />}
        {before && asksFor(p, "reasoning") && <NoteArea id={`nt-${key}-why`} label="Reasoning" value={n.reasoning} readOnly={kept} onCommit={(reasoning) => onChange((cur) => ({ ...cur, reasoning }))} />}
        {before && kept && <><span /><p class="muted small" style="margin: 0">Kept as it was when the runs started.{" "}
          {onUnkeep && <button class="link-btn small" onClick={onUnkeep}>Change anyway…</button>}</p></>}
        {after && answers.map((a, i) => i < asked
          ? (pickFor(p, a.question) ? null : <NoteArea id={`nt-${key}-a${i}`} label={a.question} value={a.answer} onCommit={(answer) => setAsked(a.question, answer)} />)
          : <>
              <input type="text" aria-label={`Question ${i + 1}`} placeholder="Question (optional)" value={a.question}
                onChange={(ev) => void setOther(i, { question: (ev.target as HTMLInputElement).value })} />
              <AutoText id={`nt-${key}-x${i}`} label={`Answer ${i + 1}`} value={a.answer} onCommit={(answer) => setOther(i, { answer })} />
            </>)}
      </div>
      <SavedLine />
      {!student && (
        <div class="actions" style="margin-top: 8px">
          <button class="btn small" onClick={() => void onChange((cur) => ({ ...cur, answers: [...answersFor(questions, cur.answers), { question: "", answer: "" }] }))}>Add an answer</button>
          <ReportButton name={name} />
        </div>
      )}
    </section>
  );
}

/** "All your work is saved, 08:06", quietly; "Saving…" while a save waits. */
export function SavedLine() {
  const w = workSaved.value;
  const time = w.at ? new Date(w.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : null;
  return (
    <p class="muted small saved-line" role="status" aria-live="polite">
      {w.failed ? <span class="err">Your last change couldn't be saved; it is tried again as you type.</span>
        : w.waiting ? "Saving…"
        : time ? `All your work is saved, ${time}.` : "Your work is saved as you type."}
    </p>
  );
}

/** Saves the report of `name` from the results in `dir` (the newest complete ones without). */
export function ReportButton({ name, dir }: { name: string; dir?: string }) {
  const make = async () => {
    const m = model.value;
    if (!m) return;
    const out = await saveDialog({
      defaultPath: besideModel(`${name} report.html`),
      filters: [{ name: "Web page (prints to PDF)", extensions: ["html"] }, { name: "Markdown", extensions: ["md"] }],
    });
    if (typeof out !== "string") return;
    try {
      const preset = presets.value.find((p) => p.name === experiments.value?.find((e) => e.name === name)?.settings.preset);
      const instructionsHtml = preset?.instructions.trim() ? await exportHtml(preset.instructions, m.id) : null;
      const files = await invoke<string[]>("experiment_report", { id: m.id, name, dir: dir ?? null, output: out, instructionsHtml });
      addActivity(`Saved the report of ${name}${files.length > 1 ? ` with ${files.length - 1} chart${files.length > 2 ? "s" : ""}` : ""}`);
      showToast(`Report saved: ${files[0]}`);
      revealItemInDir(files[0]).catch(() => {});
    } catch (er) { showToast(errorText(er)); }
  };
  return <button class="btn small" onClick={make}>Make a report…</button>;
}

// ---- on the results ---------------------------------------------------------------------------

interface Stats { n: number; mean: number; sd?: number | null; min: number; max: number }

interface SummaryData {
  varied: string[];
  summary: { parameter: string; metrics: string[]; alsoVaried: string[];
    groups: { value: string; runs: number[]; points: (number | null)[][]; stats: (Stats | null)[] }[] } | null;
  charts: (string | null)[];
  /** For runs made for an assignment: where they deviated from it, as lines. */
  assignment?: string[] | null;
}

/** The mean, standard deviation, minimum and maximum of each metric per value of the
 * parameter, with a chart of each run's final value and the means. */
export function SummaryView({ dir, name }: { dir: string; name: string }) {
  const [parameter, setParameter] = useState<string | null>(null);
  const [data, setData] = useState<SummaryData | null>(null);
  useEffect(() => {
    invoke<SummaryData>("results_summary", { dir, parameter }).then(setData).catch(() => setData(null));
  }, [dir, parameter]);
  const s = data?.summary;
  if (!data || !s) return null;
  return (
    <section class="card" aria-label="Summary by value" style="margin: 10px 0">
      <div class="actions" style="align-items: center">
        <strong>Summary by {s.parameter}</strong>
        {data.varied.length > 1 && (
          <label>By <select value={s.parameter} onChange={(ev) => setParameter((ev.target as HTMLSelectElement).value)}>
            {data.varied.map((v) => <option value={v}>{v}</option>)}</select></label>
        )}
        <span style="flex: 1" />
        <ReportButton name={name} dir={dir} />
      </div>
      {data.assignment && (
        <div class={`deviation-note${data.assignment.length > 1 ? "" : " none"}`} role="note">
          <strong>{data.assignment[0]}</strong>
          {data.assignment.length > 1 && <ul>{data.assignment.slice(1).map((l) => <li>{l}</li>)}</ul>}
        </div>
      )}
      {s.alsoVaried.length > 0 && <p class="muted small">Other variables also differ between the runs ({s.alsoVaried.join(", ")}); each value's runs mix their settings.</p>}
      {s.metrics.map((metric, m) => (
        <div class="summary-metric" style="margin-top: 10px">
          {(() => {
            // A monitor's label reads better than its reporter; the reporter stays beside it.
            const flat = (s: string) => s.replace(/\s+/g, " ").trim();
            const label = monitorsOf(model.value?.widgets ?? []).find((x) => flat(x.reporter) === flat(metric))?.label;
            return label && label !== metric
              ? <h4 style="margin: 0 0 4px">{label} <span class="muted mono small">{metric}</span></h4>
              : <h4 style="margin: 0 0 4px" class="mono">{metric}</h4>;
          })()}
          <div style="display: flex; flex-wrap: wrap; gap: 14px; align-items: flex-start">
            <table class="grid-table" aria-label={`${metric} by ${s.parameter}`} style="width: auto">
              <thead><tr><th>{s.parameter}</th><th>Runs</th><th>Mean</th><th>SD</th><th>Min</th><th>Max</th></tr></thead>
              <tbody>{s.groups.map((g) => {
                const st = g.stats[m];
                return <tr><td class="mono">{g.value}</td><td>{st?.n ?? 0}</td><td>{fmtStat(st?.mean)}</td><td>{fmtStat(st?.sd)}</td><td>{fmtStat(st?.min)}</td><td>{fmtStat(st?.max)}</td></tr>;
              })}</tbody>
            </table>
            {data.charts[m] && <div class="summary-chart" style="flex: 1; min-width: 280px; max-width: 560px" dangerouslySetInnerHTML={{ __html: data.charts[m]! }} />}
          </div>
        </div>
      ))}
      <p class="muted small" style="margin-bottom: 0">Points are each run's final value; the bars and the dashed line are the means. SD is the standard deviation of the runs at that value.</p>
    </section>
  );
}

// ---- assignment packages -------------------------------------------------------------
