// Observations under a chart: an analysis cell prints plain sentences from
// the numbers it drew under "Observations:", the notebook offers to have the assistant write
// them as prose in a Markdown cell below, and that cell is marked as a draft until the
// researcher edits it.

/** The first line of a cell the assistant drafted; removed when the researcher edits the cell. */
export const DRAFT_MARK = "*Draft observations, written by the assistant from the numbers above. Edit this cell to make it yours.*";

/** The sentences a cell's output lists under "Observations:", or null when it has none. */
export function observationsIn(texts: (string | null | undefined)[]): string[] | null {
  const lines = texts.join("").split("\n");
  const at = lines.findIndex((l) => l.trim() === "Observations:");
  if (at < 0) return null;
  const out: string[] = [];
  for (const l of lines.slice(at + 1)) {
    if (!l.startsWith("- ")) break;
    out.push(l.slice(2).trim());
  }
  return out.length ? out : null;
}

/** Whether a Markdown cell is an assistant's draft the researcher hasn't edited yet. */
export function isDraft(source: string): boolean {
  return source.trimStart().startsWith(DRAFT_MARK);
}

/** A draft's text once the researcher has edited it: without the draft line. Anything else is
 * kept as it is. */
export function undraft(before: string, after: string): string {
  if (!isDraft(before) || after === before || !isDraft(after)) return after;
  return after.trimStart().slice(DRAFT_MARK.length).replace(/^\s*\n/, "");
}

/** What the assistant is asked: prose from these sentences only, in a new Markdown cell right
 * after the chart's cell, starting with the draft line. */
export function prosePrompt(notebook: string, cellIndex: number, title: string, sentences: string[]): string {
  return [
    `In the notebook ${notebook}, cell ${cellIndex + 1} (${title}) printed these observations from the numbers its chart drew:`,
    "",
    ...sentences.map((s) => `- ${s}`),
    "",
    "Write them as a short paragraph of plain prose for a researcher reading the chart: use only these numbers, say which differences are large and which conditions overlap, and don't add interpretations the numbers don't support.",
    `Add it with notebook.add_cell as a Markdown cell at index ${cellIndex + 1} (right after that cell), and make its first line exactly:`,
    DRAFT_MARK,
  ].join("\n");
}
