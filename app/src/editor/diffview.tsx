// Diffs as Logos shows them: a model file's changes by element, each element as a
// card with its settings before and after or its changed lines, and plain line diffs for other
// files. The Git diff tab and the approval cards use the same pieces.

import { Icon } from "../icons";
import type { DiffLine, ElementChange } from "../assistant/approvals";

const PART_ICON: Record<ElementChange["part"], string> = {
  code: "code", info: "info", widget: "widget", experiment: "experiments", section: "section",
};

const ACTION_LABEL: Record<ElementChange["action"], string> = {
  added: "Added", removed: "Removed", changed: "Changed", moved: "Moved",
};

/** "procedure go" → ["procedure", "go"]; the kind is shown smaller than the name. */
function splitName(name: string): [string, string] {
  const i = name.indexOf(" ");
  return i < 0 ? ["", name] : [name.slice(0, i), name.slice(i + 1)];
}

/** "default: 0.155 → 0.2" → ["default", "0.155", "0.2"]; other details stay one string. */
function splitDetail(d: string): [string, string, string] | null {
  const colon = d.indexOf(": ");
  const arrow = d.indexOf(" → ");
  if (colon < 0 || arrow < colon) return null;
  return [d.slice(0, colon), d.slice(colon + 2, arrow), d.slice(arrow + 3)];
}

/** Changed lines with old and new line numbers. Unchanged runs between hunks show as a gap. */
export function LineDiff({ lines, label }: { lines: DiffLine[]; label?: string }) {
  if (lines.length === 0) return <p class="muted small diff-empty">No line changes.</p>;
  return (
    <div class="line-diff" role="table" aria-label={label ?? "Line changes"}>
      {lines.map((l) => l.kind === "gap" ? (
        <div class="ld-row ld-gap" role="row"><span role="cell">⋯</span></div>
      ) : (
        <div class={`ld-row ld-${l.kind}`} role="row"
          aria-label={l.kind === "added" ? `Added line ${l.new}` : l.kind === "removed" ? `Removed line ${l.old}` : undefined}>
          <span class="ld-n" role="cell">{l.old ?? ""}</span>
          <span class="ld-n" role="cell">{l.new ?? ""}</span>
          <span class="ld-s" role="cell" aria-hidden="true">{l.kind === "added" ? "+" : l.kind === "removed" ? "−" : ""}</span>
          <span class="ld-t" role="cell">{l.text || " "}</span>
        </div>
      ))}
    </div>
  );
}

/** One changed element: kind, name, what happened, and its settings or lines. */
export function ElementCard({ el, compact }: { el: ElementChange; compact?: boolean }) {
  const [kind, name] = splitName(el.name);
  const rows = el.details.map((d) => ({ d, parts: splitDetail(d) }));
  const lines = compact && el.lines.length > 14 ? [...el.lines.slice(0, 14), { kind: "gap" as const, text: "" }] : el.lines;
  return (
    <section class={`el-card el-${el.action}`} aria-label={`${el.name}: ${ACTION_LABEL[el.action]}`}>
      <header class="el-head">
        <span class="el-icon"><Icon name={PART_ICON[el.part]} /></span>
        {kind && <span class="el-kind">{kind}</span>}
        <span class="el-name mono">{name}</span>
        <span class={`el-badge el-badge-${el.action}`}>{ACTION_LABEL[el.action]}</span>
      </header>
      {rows.length > 0 && (
        <table class="el-settings">
          {rows.some((r) => r.parts) && !compact && (
            <thead><tr><th>Setting</th><th>Before</th><th>After</th></tr></thead>
          )}
          <tbody>
            {rows.map(({ d, parts }) => parts ? (
              <tr>
                <td class="el-key">{parts[0]}</td>
                <td class="el-old mono">{parts[1]}</td>
                <td class="el-new mono">{parts[2]}</td>
              </tr>
            ) : (
              <tr><td colSpan={3} class="muted">{d}</td></tr>
            ))}
          </tbody>
        </table>
      )}
      {lines.length > 0 && <LineDiff lines={lines} label={`Lines of ${el.name}`} />}
    </section>
  );
}

export function ElementList({ elements, compact }: { elements: ElementChange[]; compact?: boolean }) {
  return (
    <div class={`el-list${compact ? " el-compact" : ""}`}>
      {elements.map((el) => <ElementCard el={el} compact={compact} />)}
    </div>
  );
}

/** "2 procedures, 1 widget" for a summary line. */
export function summarize(elements: ElementChange[]): string {
  const counts = new Map<string, number>();
  for (const e of elements) {
    const [kind] = splitName(e.name);
    const k = kind || e.part;
    counts.set(k, (counts.get(k) ?? 0) + 1);
  }
  return [...counts].map(([k, n]) => `${n} ${n === 1 ? k : k.endsWith("s") ? k : `${k}s`}`).join(", ");
}
