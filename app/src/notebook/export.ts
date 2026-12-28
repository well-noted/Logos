// A notebook's export and "ODD from the model", kept
// free of the page so they can be tested on their own. The host writes the results as CSV and
// JSON and their dictionary, and says what it knows (ExportFacts, crates/logos-app/src/
// nbexport.rs); this writes the Methods section from that and the notebook as one HTML file,
// where what the app lets you open and change (each cell's code, an analysis's settings)
// becomes an expandable section. The ODD cells' drafted marker and the copy into the Info tab
// are here too (crates/logos-app/src/share/odd.rs drafts them).

export interface Seeds { byLogos: number; byExperiment: number; unknown: number }
export interface LlmFacts {
  mode: string; calls: number; inputTokens: number; outputTokens: number;
  models: [string, number][]; replayOf?: string | null;
  /** Agreement with each baseline, as sentences, once the notebook analysis has measured it;
   *  the decisions compared, and whose. */
  agreement?: string[]; agreementDecisions?: number; agreementAgent?: string | null;
}
export interface ExperimentFacts {
  name: string; results: string; created: string; runCount: number; savedRuns: number;
  repetitions?: number | null; timeLimit?: number | null; exitCondition: string; measuredEveryStep?: boolean | null;
  setup: string; go: string; variables: [string, string[]][]; metrics: string[]; paradigms: [string, string[]][];
  engine: string; logosVersion: string; os: string; seeds: Seeds; llm?: LlmFacts | null; measuring?: string | null;
}
export interface DataFileFacts {
  path: string; role: string; description?: string | null; source?: string | null; retrieved?: string | null;
  dictionary?: string | null; sha256?: string | null;
}
export interface DictionaryRow {
  experiment: string; column: string; kind: string; valueType: string; min?: number | null; max?: number | null;
  distinct: number; missing: number; measured?: string | null;
}
export interface ExportFacts {
  notebook: string; model: string; logosVersion: string; experiments: ExperimentFacts[];
  dataFiles: DataFileFacts[]; dictionary: DictionaryRow[]; written: string[]; notes: string[];
}

/** The cells as the export reads them (a subset of document.tsx's NotebookCell). */
export interface ExportCell {
  cellType: string; source: string; executionCount?: number | null;
  outputs: { kind: string; text?: string | null; pngBase64?: string | null; ename?: string | null; evalue?: string | null }[];
  analysis?: { kind: string; bindings?: Record<string, string>; metric?: string; metrics?: string[] } | null;
  data?: string | null; odd?: string | null;
}

const code = (s: string) => "`" + s.replace(/`/g, "'") + "`";
const plural = (n: number, one: string, many = one + "s") => `${n} ${n === 1 ? one : many}`;
const andList = (xs: string[]) => xs.length <= 1 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`;

function seedsSentence(s: Seeds, folder: string): string {
  const parts: string[] = [];
  if (s.byLogos) parts.push(`${plural(s.byLogos, "run")} started from a seed Logos set before setup`);
  if (s.byExperiment) parts.push(`${plural(s.byExperiment, "run")} from the seed the experiment sets with \`random-seed\``);
  if (s.unknown) parts.push(`${plural(s.unknown, "run")} with no seed recorded by Logos or the experiment (unless the model sets one itself, these can't be made again exactly)`);
  if (parts.length === 0) return "";
  return `Random seeds: ${andList(parts)}. Each run's seed is in ${code(folder + "/runs/")}.`;
}

/** The "Language model calls" part of the Methods: calls, models and replay status,
 *  then generative ABM's three problems as Logos answers them: replication (the recording,
 *  replayed without network access), the model as a black box (each call's prompt and answer,
 *  kept) and validation (agreement with a baseline). */
export function llmPart(facts: ExportFacts): string {
  const withCalls = facts.experiments.filter((e) => e.llm && e.llm.calls > 0);
  const lines = ["### Language model calls", ""];
  if (withCalls.length === 0) {
    lines.push("The runs made no language model calls that Logos recorded.");
    return lines.join("\n");
  }
  for (const e of withCalls) {
    const l = e.llm!;
    const models = l.models.map(([m, n]) => `${m} (${plural(n, "call")})`);
    const whose = l.agreementAgent ? ` of ${l.agreementAgent}` : "";
    lines.push(`- Experiment ${code(e.name)}: ${plural(l.calls, "call")}, ${l.inputTokens + l.outputTokens} tokens`
      + (models.length ? `, to ${andList(models)}` : "") + ". "
      + (l.mode === "replay"
        ? `The calls were answered from the recording${l.replayOf ? ` in ${code(l.replayOf)}` : ""}, without network access.`
        : "Every call and its answer were recorded, so the runs can be replayed without network access.")
      + ` Each call's prompt and answer are kept in ${code(e.results + "/llm/")}, so every decision can be read with what the agent was told. `
      + (l.agreement?.length
        ? `Agreement with a baseline, over ${plural(l.agreementDecisions ?? 0, "decision")}${whose} read from the recorded calls: ${l.agreement.join("; ")}.`
        : "Agreement of the decisions with a baseline: not measured for these runs (the notebook analysis \"Agents' decisions against a baseline\" measures it)."));
  }
  return lines.join("\n");
}

/** The Methods section, in Markdown, from what Logos knows. */
export function methodsMarkdown(f: ExportFacts): string {
  const out: string[] = ["## Methods", ""];
  const engines = [...new Set(f.experiments.map((e) => e.engine))];
  const versions = [...new Set(f.experiments.map((e) => e.logosVersion).filter(Boolean))];
  out.push(`The model ${code(f.model)} was run${engines.length ? ` on ${andList(engines)}` : ""} through Logos ${versions.length ? andList(versions) : f.logosVersion}`
    + (f.experiments[0]?.os ? ` on ${f.experiments[0].os}` : "") + ". This notebook was exported with Logos " + f.logosVersion + ".", "");
  for (const e of f.experiments) {
    out.push(`### Experiment ${code(e.name)}`, "");
    const reps = e.repetitions ?? 1;
    const swept = e.variables.filter(([, v]) => v.length > 1);
    const fixed = e.variables.filter(([, v]) => v.length <= 1);
    let design = `${plural(e.runCount, "run")} (BehaviorSpace)`;
    if (swept.length) design += `: ${plural(reps, "repetition")} of each combination of ${andList(swept.map(([n, v]) => `${code(n)} (${v.join(", ")})`))}`;
    else if (reps > 1) design += `: ${plural(reps, "repetition")} of the same settings`;
    out.push(design + `. ${e.savedRuns} of them are in ${code(e.results)}, made ${e.created.slice(0, 16).replace("T", " ")}.`);
    if (fixed.length) out.push(`Fixed: ${fixed.map(([n, v]) => `${code(n)} = ${v[0] ?? "?"}`).join("; ")}.`);
    const stop = [e.timeLimit ? `after ${plural(e.timeLimit, "step")}` : "", e.exitCondition.trim() ? `when ${code(e.exitCondition.trim())} reports true` : ""].filter(Boolean);
    if (e.setup || e.go) out.push(`Each run ran ${code(e.setup.trim() || "setup")}, then ${code(e.go.trim() || "go")} each step` + (stop.length ? `, stopping ${stop.join(" or ")}` : "") + ".");
    if (e.metrics.length) {
      const when = e.measuredEveryStep === true ? " after setup and after every step" : e.measuredEveryStep === false ? " at the end of each run" : "";
      out.push(`Measured${when}: ${e.metrics.map(code).join(", ")}.`);
    }
    if (e.paradigms.length) out.push(`Decision models compared: ${e.paradigms.map(([n, v]) => `${code(n)}: ${v.join(", ")}`).join("; ")}.`);
    const seeds = seedsSentence(e.seeds, e.results);
    if (seeds) out.push(seeds);
    if (e.measuring) out.push(e.measuring);
    out.push("");
  }
  out.push("### Data", "");
  if (f.dataFiles.length === 0) out.push("The model reads no data files listed in its project.");
  for (const d of f.dataFiles) {
    const bits = [d.description, d.source ? `Source: ${d.source}` : "", d.retrieved ? `Retrieved ${d.retrieved}` : "",
      d.sha256 ? `SHA-256 ${d.sha256.slice(0, 12)}…` : ""].filter(Boolean);
    out.push(`- ${code(d.path)}${bits.length ? ": " + bits.join(". ") : ""}.`);
  }
  out.push("", llmPart(f), "");
  for (const n of f.notes) out.push(`*${n}*`, "");
  return out.join("\n");
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

function dictionaryTable(rows: DictionaryRow[]): string {
  if (rows.length === 0) return "";
  const num = (v?: number | null) => v == null ? "" : String(Math.round(v * 1e6) / 1e6);
  const several = new Set(rows.map((r) => r.experiment)).size > 1;
  return `<section class="dictionary"><h2>Data dictionary</h2>
<p>The columns of the results files, as exported beside this page.</p>
<table><thead><tr>${several ? "<th>Experiment</th>" : ""}<th>Column</th><th>Kind</th><th>Values</th><th>Min</th><th>Max</th><th>Distinct</th><th>Missing</th><th>Measured</th></tr></thead><tbody>
${rows.map((r) => `<tr>${several ? `<td>${esc(r.experiment)}</td>` : ""}<td><code>${esc(r.column)}</code></td><td>${esc(r.kind)}</td><td>${esc(r.valueType)}</td><td>${num(r.min)}</td><td>${num(r.max)}</td><td>${r.distinct}</td><td>${r.missing}</td><td>${esc(r.measured ?? "")}</td></tr>`).join("\n")}
</tbody></table></section>`;
}

function outputHtml(o: ExportCell["outputs"][number]): string {
  if (o.kind === "error") return `<div class="error"><strong>${esc(`${o.ename ?? "Error"}: ${o.evalue ?? ""}`)}</strong>${o.text ? `<pre>${esc(o.text)}</pre>` : ""}</div>`;
  if (o.pngBase64) return `<img alt="Chart" src="data:image/png;base64,${o.pngBase64}">`;
  return `<pre class="out">${esc((o.text ?? "").replace(/\n$/, ""))}</pre>`;
}

function cellHtml(c: ExportCell, md: (s: string) => string, titleOf: (kind: string) => string): string {
  if (c.cellType === "markdown") return `<div class="md">${md(c.source)}</div>`;
  const parts: string[] = [];
  if (c.analysis) {
    const b = Object.entries(c.analysis.bindings ?? {}).filter(([, v]) => v);
    const rows = [...(c.analysis.metric ? [["metric", c.analysis.metric]] : []), ...b, ...((c.analysis.metrics ?? []).length ? [["metrics", (c.analysis.metrics ?? []).join(", ")]] : [])];
    parts.push(`<details class="settings"><summary>Settings of the analysis: ${esc(titleOf(c.analysis.kind))}</summary><dl>${rows.map(([k, v]) => `<dt>${esc(k)}</dt><dd><code>${esc(v)}</code></dd>`).join("")}</dl></details>`);
  }
  const label = c.data ? `Code: loads the results in ${c.data}` : `Code${c.executionCount != null ? ` [${c.executionCount}]` : ""}`;
  parts.push(`<details class="code"><summary>${esc(label)}</summary><pre>${esc(c.source)}</pre></details>`);
  parts.push(...c.outputs.map(outputHtml));
  return `<div class="cell">${parts.join("\n")}</div>`;
}

const STYLE = `body{font:16px/1.55 system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem;color:#1d1d1f}
h1{font-size:1.7rem}h2{margin-top:2rem;border-bottom:1px solid #ddd}code,pre{font-family:ui-monospace,monospace;font-size:.9em}
pre{background:#f5f5f7;padding:.6rem;overflow:auto;white-space:pre-wrap}img{max-width:100%}
details{margin:.4rem 0}summary{cursor:pointer;color:#555}.cell{margin:1rem 0}.error{color:#b3261e}
table{border-collapse:collapse;font-size:.9em}td,th{border:1px solid #ddd;padding:.25rem .5rem;text-align:left}
.files li{font-family:ui-monospace,monospace}`;

/** The notebook as one HTML page: the Methods first, then the cells, the data dictionary and
 *  the files beside it. `md` renders Markdown; `titleOf` names an analysis kind. */
export function exportHtml(cells: ExportCell[], facts: ExportFacts, md: (s: string) => string, titleOf: (kind: string) => string): string {
  const title = facts.notebook.replace(/\.ipynb$/i, "");
  const files = facts.written.length
    ? `<section><h2>Files</h2><p>Beside this page:</p><ul class="files">${facts.written.map((w) => `<li>${esc(w)}</li>`).join("")}</ul></section>`
    : "";
  return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(title)}</title><style>${STYLE}</style></head>
<body><h1>${esc(title)}</h1>
<section class="methods">${md(methodsMarkdown(facts))}</section>
<h2>Notebook</h2>
${cells.map((c) => cellHtml(c, md, titleOf)).join("\n")}
${dictionaryTable(facts.dictionary)}
${files}
</body></html>
`;
}

// ---- ODD from the model -----------------------------------------------------

/** The first line of a drafted ODD element (crates/logos-app/src/share/odd.rs, `DRAFTED`). */
export const DRAFTED_MARK = "> **Drafted by Logos from the model.**";
/** The first line of a checked element whose sources changed since (`STALE`): only a build with
 *  the `llm-and-publishing` feature writes it, from the ODD kept as data. */
export const STALE_MARK = "> **The model changed since this was checked.**";
/** Under the drafted line of an element whose sources changed after it was drafted (`CHANGED`). */
export const CHANGED_MARK = "> **The model changed since this was drafted.**";

const marked = (l: string) => l.startsWith(DRAFTED_MARK) || l.startsWith(STALE_MARK) || l.startsWith(CHANGED_MARK);

/** The element still needs checking: drafted, stale or changed. */
export const isDrafted = (source: string) => source.split("\n").some(marked);

export const isStale = (source: string) => source.split("\n").some((l) => l.startsWith(STALE_MARK));

export const isChanged = (source: string) => source.split("\n").some((l) => l.startsWith(CHANGED_MARK));

const ODD_HEADING = "## ODD protocol";

/** A Markdown table's rows as a list, since NetLogo's Info tab draws no tables: the first cell
 *  names the item and each other column follows with its heading, an empty one as "(to write)". */
export function tablesAsLists(markdown: string): string {
  const cells = (line: string) => line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
  const lines = markdown.split("\n");
  const out: string[] = [];
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].trim().startsWith("|") && /^\s*\|[\s|:-]+\|\s*$/.test(lines[i + 1] ?? "")) {
      const headings = cells(lines[i]);
      for (i += 2; i < lines.length && lines[i].trim().startsWith("|"); i++) {
        const [name, ...rest] = cells(lines[i]);
        out.push(`- ${name}: ${rest.map((c, k) => `${headings[k + 1]}: ${c || "(to write)"}`).join("; ")}`);
      }
      i--;
    } else out.push(lines[i]);
  }
  return out.join("\n");
}

/** An element's title from its heading, without its number: "### 2. Entities" is "Entities". */
const titleOfHeading = (heading: string) => heading.replace(/^#+\s*(\d+\.\s*)?/, "").trim();

/** The Info tab's text with the checked ODD elements in an "ODD protocol" section: the section
 *  replaces one Logos wrote before, else goes at the end. Headings drop a level (#### to ###).
 *  An element not checked (drafted, or changed with the model) keeps the copy the section
 *  already has of it, so copying never takes text out of the Info tab for it. Returns null when
 *  no element is checked. */
export function infoWithOdd(info: string, cells: { source: string; odd?: string | null }[]): { info: string; copied: number; drafted: number } | null {
  const odd = cells.filter((c) => c.odd);
  const checked = odd.filter((c) => !isDrafted(c.source));
  if (checked.length === 0) return null;
  const lines = info.split("\n");
  const start = lines.findIndex((l) => l.trim() === ODD_HEADING);
  let end = start < 0 ? -1 : lines.findIndex((l, i) => i > start && /^#{1,2}\s/.test(l));
  if (end < 0) end = lines.length;
  // The blocks the section already has, by element title.
  const before = new Map<string, string>();
  if (start >= 0) {
    for (const block of lines.slice(start + 1, end).join("\n").split(/^(?=###\s)/m)) {
      if (block.startsWith("### ")) before.set(titleOfHeading(block.split("\n")[0]), block.trim());
    }
  }
  const blocks = odd.map((c) => {
    if (!isDrafted(c.source)) return tablesAsLists(c.source.trim().replace(/^####\s/gm, "### "));
    return before.get(titleOfHeading(c.source.trim().split("\n")[0])) ?? null;
  });
  const section = `${ODD_HEADING}\n\n${blocks.filter((b) => b !== null).join("\n\n")}\n`;
  let next: string;
  if (start >= 0) {
    next = [...lines.slice(0, start), ...section.trimEnd().split("\n"), "", ...lines.slice(end)].join("\n").replace(/\n{3,}/g, "\n\n");
  } else {
    next = `${info.trimEnd()}${info.trim() ? "\n\n" : ""}${section}`;
  }
  return { info: next, copied: checked.length, drafted: odd.length - checked.length };
}
