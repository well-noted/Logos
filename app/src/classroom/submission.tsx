// Checking a student's submission: the runs again, the answers marked, and the document to hand back.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import { model, openDoc, showToast } from "../state";
import { roundTexts, type AnswerKey } from "./logic";
import { DOCUMENT_FILE, documentPdf } from "./handout";
import { DocumentFrame, SUBMISSION_FILTER, besideModel } from "./common";

/** Picks a Logos submission and opens its check. */
export async function checkSubmissionDialog() {
  const path = await openDialog({ multiple: false, directory: false, defaultPath: besideModel(""), filters: [SUBMISSION_FILTER] });
  if (typeof path === "string") openDoc({ id: `sub-${path}`, kind: "submission", path });
}

interface RerunRun {
  part: string; run: number; snapshot?: string; engine?: string; seed?: string | null; same?: boolean; setting?: string | null;
  measures?: string[]; submitted?: string[]; again?: string[]; error?: string;
  /** Not run again: it holds code that isn't the open model's; `error` says what. */
  refused?: boolean;
  /** A picture an experiment part asked for, checked against its run's seed. */
  picture?: boolean; seedChecked?: boolean;
  /** A snapshot's or picture's monitors' decimal places: the value now is shown as they were. */
  precisions?: (number | null)[];
}

interface RerunData { runs: RerunRun[] }

/** The runs run again, a table per part: what each run varied, each measure by name, the
 * submitted value and, where it differs, the value now, rounded alike. */
function RerunTables({ runs, parts }: { runs: RerunRun[]; parts: { part: string; runs: number }[] }) {
  // A part's pictures have a table of their own, after its runs.
  const group = (r: RerunRun) => (r.picture ? `${r.part}: pictures of the view` : r.part);
  const names = [...new Set(runs.map(group))];
  return (
    <>
      {names.map((part) => {
        const mine = runs.filter((r) => group(r) === part);
        const pictures = mine.some((r) => r.picture);
        const measures = mine.find((r) => r.measures?.length)?.measures ?? [];
        const width = Math.max(measures.length, ...mine.map((r) => r.submitted?.length ?? 0));
        const total = parts.find((p) => p.part === part)?.runs;
        const snaps = mine.some((r) => r.snapshot);
        return (
          <section>
            <h4 style="margin: 10px 0 2px">{part}</h4>
            <p class="muted small" style="margin: 0 0 4px">{pictures ? `${mine.map((r) => r.snapshot).join(", ")}: each checked against the seed and settings of the run it is of; the first ${Math.min(3, mine.length)} run again from it to the picture's tick, and their monitors compared.`
              : snaps ? `Snapshots ${mine.map((r) => r.snapshot ?? r.run).join(", ")}, run again from their seeds.`
              : `Runs ${mine.map((r) => r.run).join(", ")}${total ? ` of ${total}` : ""}, spread from the first to the last, run again from their seeds.`}</p>
            <table class="grid-table" aria-label={`${part} run again`}>
              <thead><tr><th>{pictures ? "Picture" : snaps ? "Snapshot" : "Run"}</th>{!snaps && <th>Varied</th>}
                {Array.from({ length: width }, (_, i) => <th>{measures[i] ?? `Value ${i + 1}`}</th>)}<th /></tr></thead>
              <tbody>{mine.map((r) => (
                <tr>
                  <td>{r.snapshot ?? r.run}{!r.same && r.engine ? <span class="muted small"> on {r.engine}</span> : null}</td>
                  {!snaps && <td class="mono">{r.setting ?? ""}</td>}
                  {r.error ? <td colSpan={width}>{r.error}</td> : Array.from({ length: width }, (_, i) => {
                    const p = r.precisions?.[i];
                    const now = r.again?.[i] ?? "";
                    const [a, b] = p != null && now.trim() !== "" && Number.isFinite(Number(now))
                      ? [r.submitted?.[i] ?? "", Number(now).toFixed(Math.max(0, Math.min(17, p)))]
                      : roundTexts([r.submitted?.[i] ?? "", now]);
                    return <td class="mono">{a === b || a.trim() !== "" && Number(a) === Number(b) ? a : <>{a} <span class="err">→ {b}</span></>}</td>;
                  })}
                  {r.picture && !r.error && r.same === undefined
                    ? <td class="ok">its run's seed</td>
                    : <td class={r.same ? "ok" : "err"}>{r.refused ? "not run" : r.error ? (r.picture ? "not its run" : "could not run") : r.same ? "same" : "different"}</td>}
                </tr>
              ))}</tbody>
            </table>
          </section>
        );
      })}
      <p class="muted small">Each cell is the value the student submitted; where the run again gave another, it follows the arrow.</p>
    </>
  );
}

/** A submitted answer marked against the instructor's key. */
interface MarkedAnswer { question: string; answer: string; expected: string; tolerance: string; mark: "within" | "outside" | "review" | "missing"; note: string }

const MARK_WORDS: Record<MarkedAnswer["mark"], string> = {
  within: "In tolerance", outside: "Out of tolerance", review: "To read", missing: "No answer",
};

/** The answers the instructor's presets have a key for, part by part, the ones outside their
 * tolerance flagged. Shown only here, on the instructor's check page. */
function AnswerMarks({ parts }: { parts: SubmissionCheck["parts"] }) {
  const keyed = parts.filter((p) => (p.answers ?? []).length > 0);
  if (keyed.length === 0) {
    return <><h3>Answers</h3><p class="muted small">None of the parts has an answer key. Set one in each preset, under Answer key; students never see it.</p></>;
  }
  const flagged = keyed.flatMap((p) => p.answers!).filter((a) => a.mark !== "within").length;
  return (
    <div data-tour="submission.answers">
      <h3>Answers</h3>
      <p class={flagged ? "err" : "ok"} role="note">{flagged
        ? `${flagged} answer${flagged === 1 ? "" : "s"} to check: outside the tolerance of your key, or for you to read.`
        : "Every answer with a key is within its tolerance."}</p>
      <table class="grid-table" aria-label="Answers against the key">
        <thead><tr><th>Part</th><th>Question</th><th>Answer</th><th>Expected</th><th>Result</th></tr></thead>
        <tbody>{keyed.flatMap((p) => p.answers!.map((a, i) => (
          <tr>
            <td>{i === 0 ? p.part : ""}</td>
            <td>{a.question}</td>
            <td>{a.answer || <span class="muted">none</span>}</td>
            <td>{a.expected}{a.tolerance && <span class="muted"> {a.tolerance}</span>}</td>
            <td class={a.mark === "within" ? "ok" : "err"}>{!a.tolerance && a.mark === "within" ? "Matches" : !a.tolerance && a.mark === "outside" ? "Doesn't match" : MARK_WORDS[a.mark]}<div class="muted small">{a.note}</div></td>
          </tr>
        )))}</tbody>
      </table>
    </div>
  );
}

/** The instructor's expected answers to a preset's questions: a number with a tolerance, or a
 * text to match. Left out of the assignment students get. */
export function AnswerKeyEditor({ questions, keys, onChange }: { questions: string[]; keys: AnswerKey[]; onChange: (k: AnswerKey[]) => void }) {
  const keyOf = (q: string): AnswerKey => keys.find((k) => k.question === q) ?? { question: q, expected: "", tolerance: null, percent: false };
  const set = (q: string, patch: Partial<AnswerKey>) =>
    onChange([...keys.filter((k) => k.question !== q), { ...keyOf(q), ...patch }]);
  return (
    <div data-tour="preset.keys">
      <p class="muted small">Only you see this: it isn't in the assignment students get. On the check page, each answer is marked against it, and those outside the tolerance are flagged. Give a number with a tolerance (± a value, or ± a percent of it), or, with no tolerance, the words the answer must match. Leave a question empty to read its answers yourself.</p>
      <table class="grid-table" aria-label="Answer key">
        <thead><tr><th>Question</th><th>Expected answer</th><th>Tolerance</th></tr></thead>
        <tbody>{questions.map((q) => {
          const k = keyOf(q);
          return (
            <tr>
              <td>{q}</td>
              <td><input type="text" aria-label={`Expected answer to ${q}`} value={k.expected} style="width: 140px"
                onInput={(ev) => set(q, { expected: (ev.target as HTMLInputElement).value })} /></td>
              <td>± <input type="number" min={0} step="any" aria-label={`Tolerance for ${q}`} placeholder="none" value={k.tolerance ?? ""} style="width: 80px"
                onInput={(ev) => { const v = (ev.target as HTMLInputElement).value; set(q, { tolerance: v === "" ? null : Math.abs(Number(v)) }); }} />
                {" "}<select aria-label={`Tolerance unit for ${q}`} value={k.percent ? "percent" : "absolute"} disabled={k.tolerance == null}
                  onChange={(ev) => set(q, { percent: (ev.target as HTMLSelectElement).value === "percent" })}>
                  <option value="absolute">in the answer's units</option>
                  <option value="percent">percent of the expected</option>
                </select></td>
            </tr>
          );
        })}</tbody>
      </table>
    </div>
  );
}

interface SubmissionCheck {
  manifest: { student: string; submitted: string; madeWith: string; assignment: string; assistantOff?: boolean; assistantChats?: number };
  sameAssignment: boolean;
  parts: { part: string; experiment: string; runs: number; unmodifiedRuns: number; otherModelRuns: number[]; deviations: string[]; chosen?: string | null; answers?: MarkedAnswer[] }[];
  reports: string[];
  document?: boolean;
}

/** A student's submission checked against the open model: each part's runs, whether they came
 * from the unmodified model, where they deviated from the assignment, and the reports. */
export function SubmissionDoc({ path }: { path: string }) {
  const m = model.value;
  const [data, setData] = useState<{ check: SubmissionCheck; reports: string; documentHtml?: string | null; reportHtml?: Record<string, string> } | null>(null);
  // The page shown below: the worked assignment, or a part's report.
  const [shown, setShown] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rerun, setRerun] = useState<RerunData | "running" | null>(null);
  useEffect(() => {
    if (!m) return;
    invoke<{ check: SubmissionCheck; reports: string; documentHtml?: string | null; reportHtml?: Record<string, string> }>("submission_check", { id: m.id, path })
      .then(setData, (e) => setError(errorText(e)));
  }, [m?.id, path]);
  if (!m) return <div class="doc-page"><p class="muted">Open the assignment's model first: the submission is checked against it.</p></div>;
  if (error) return <div class="doc-page"><p class="err">{error}</p></div>;
  if (!data) return <div class="doc-page"><p class="muted">Reading the submission…</p></div>;
  const c = data.check;
  const sep = data.reports.includes("\\") ? "\\" : "/";
  const rerunRuns = async () => {
    setRerun("running");
    try { setRerun(await invoke<RerunData>("submission_rerun", { id: m.id, path })); } catch (e) { setRerun(null); showToast(errorText(e)); }
  };
  return (
    <div class="doc-page">
      <h2>{c.manifest.assignment}: {c.manifest.student}</h2>
      <p class="muted">Submitted {c.manifest.submitted.replace("T", " ").slice(0, 16)} with {c.manifest.madeWith}. Checked against {m.name}.</p>
      {!c.sameAssignment && <p class="err" role="note">This submission names another model than the open one: open the assignment's model to check it.</p>}
      {c.manifest.assistantOff && (c.manifest.assistantChats
        ? <p class="err" role="note">The assistant was turned off for this assignment, but {c.manifest.assistantChats} assistant chat{c.manifest.assistantChats === 1 ? " was" : "s were"} recorded in the student's copy of it.</p>
        : <p class="ok" role="note">The assistant was turned off for this assignment, and no assistant chat was recorded.</p>)}
      <table class="grid-table" aria-label="Parts">
        <thead><tr><th>Part</th><th>Runs</th><th>From the unmodified model</th><th>Deviations from the assignment</th></tr></thead>
        <tbody>{c.parts.map((p) => (
          <tr>
            <td>{p.part}{p.chosen && <div class="muted small">chose {p.chosen}</div>}</td>
            <td>{p.runs}</td>
            <td class={p.otherModelRuns.length ? "err" : "ok"}>{p.otherModelRuns.length ? `${p.unmodifiedRuns} of ${p.runs}; runs ${p.otherModelRuns.join(", ")} came from another model` : `all ${p.runs}`}</td>
            <td>{p.deviations.length === 0 ? <span class="muted">no record</span>
              : <><div class={p.deviations.length > 1 ? "err" : "ok"}>{p.deviations[0]}</div>{p.deviations.length > 1 && <ul style="margin: 2px 0; padding-inline-start: 16px">{p.deviations.slice(1).map((d) => <li>{d}</li>)}</ul>}</>}</td>
          </tr>
        ))}</tbody>
      </table>
      <AnswerMarks parts={c.parts} />
      <h3>Running again</h3>
      <p class="muted small">Runs 3 runs of each part (and each snapshot) again, as the student ran them, and compares the results.</p>
      {rerun === null && <button class="btn small" data-tour="submission.rerun" onClick={rerunRuns}>Run 3 runs of each part again</button>}
      {rerun === "running" && <p class="muted" role="status">Running…</p>}
      {rerun && rerun !== "running" && <RerunTables runs={rerun.runs} parts={c.parts} />}
      {c.document && <>
        <h3>The assignment with the answers</h3>
        <p><button class="btn small" onClick={() => void documentPdf(`${data.reports}${sep}${DOCUMENT_FILE}`, `${c.manifest.assignment} - ${c.manifest.student}`)}>Save as PDF…</button>{" "}
          <button class="btn small" title="Shows the folder the check unpacked the submission's reports into"
            onClick={() => revealItemInDir(`${data.reports}${sep}${DOCUMENT_FILE}`).catch((e) => showToast(errorText(e)))}>Show the file</button></p>
      </>}
      <h3>Reports</h3>
      <p class="muted small">Each part's own report, with every run's seed; the check unpacked them beside the submission. Choose one to read it below.</p>
      <ul>
        {c.document && data.documentHtml && <li><button class="link-btn" aria-pressed={shown === null} onClick={() => setShown(null)}>The assignment with the answers</button></li>}
        {c.reports.filter((r) => /\.html$/i.test(r) && data.reportHtml?.[r]).map((r) => (
          <li><button class="link-btn" aria-pressed={shown === r} onClick={() => setShown(r)}>{r.replace(/\.html$/i, "")}</button></li>
        ))}
      </ul>
      {(shown ? data.reportHtml?.[shown] : data.documentHtml) && (
        <DocumentFrame html={(shown ? data.reportHtml![shown] : data.documentHtml)!}
          title={shown ? shown.replace(/\.html$/i, "") : `${c.manifest.assignment}: ${c.manifest.student}'s work`} />
      )}
    </div>
  );
}

// ---- importing and the handout --------------------------------------------------------
