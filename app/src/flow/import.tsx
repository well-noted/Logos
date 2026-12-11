// "Paste a list" on the Flowchart: a box that takes a chart written
// as lines of text (`outline.ts`, `docs/flowchart-text.md`), says what it will add and what
// it can't read, and adds it as one change that Undo takes back.

import { useMemo, useState } from "preact/hooks";
import type { ConceptEdit } from "./concept";
import { type ChartBlock, type ChartLine, outlineOf, parseOutline } from "./outline";
import { $t } from "../i18n";

export function ImportDialog({ blocks, lines, initial, onApply, onClose }: {
  blocks: ChartBlock[]; lines: ChartLine[]; initial: string;
  /** Adds the edits to the chart; false when it couldn't. */
  onApply: (edits: ConceptEdit[]) => Promise<boolean>;
  onClose: () => void;
}) {
  const [text, setText] = useState(initial);
  const [busy, setBusy] = useState(false);
  const read = useMemo(() => parseOutline(text, blocks, lines), [text, blocks, lines]);
  const nothing = read.blocks === 0 && read.lines === 0;
  const apply = async () => {
    setBusy(true);
    const ok = await onApply(read.edits);
    setBusy(false);
    if (ok) onClose();
  };
  return (
    <div class="dialog-backdrop" role="dialog" aria-modal="true" aria-label={$t("flowimport.title")}
      onKeyDown={(e) => { if (e.key === "Escape") onClose(); }}>
      <div class="dialog fp-dialog fi-dialog">
        <h2>{$t("flowimport.title")}</h2>
        <p class="muted small">{$t("flowimport.help")}</p>
        <textarea class="fi-text" rows={14} spellcheck={false} value={text} aria-label={$t("flowimport.title")}
          placeholder={$t("flowimport.example")} autofocus
          onInput={(e) => setText((e.target as HTMLTextAreaElement).value)} />
        <p class="small" role="status">
          {nothing ? $t("flowimport.nothing")
            : <>{$t("flowimport.summary", { blocks: read.blocks, lines: read.lines })}{read.implied > 0 && <> {$t("flowimport.implied", { n: read.implied })}</>}</>}
        </p>
        {read.problems.length > 0 && (
          <ul class="small err fi-problems" aria-label={$t("flowimport.problems")}>
            {read.problems.slice(0, 8).map((p) => <li>{$t("flowimport.problem", { line: p.line, message: p.message })}</li>)}
            {read.problems.length > 8 && <li>{$t("flowimport.more", { n: read.problems.length - 8 })}</li>}
          </ul>
        )}
        <div class="dialog-actions">
          <button class="btn" onClick={() => setText(outlineOf(blocks, lines))} disabled={busy || blocks.length === 0}
            title={$t("flowimport.fromChartTitle")}>{$t("flowimport.fromChart")}</button>
          <button class="btn" onClick={onClose} disabled={busy}>{$t("flowimport.cancel")}</button>
          <button class="btn primary" onClick={() => void apply()} disabled={busy || nothing}>{$t("flowimport.add")}</button>
        </div>
      </div>
    </div>
  );
}
