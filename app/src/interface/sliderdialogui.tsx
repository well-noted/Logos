// The slider editor: one dialog for a slider's variable, limits, step, value, units and orientation,
// instead of four separate edits in the property sheet. Opens from the sheet's "Edit slider..." button,
// a double click on the slider in edit mode, or Enter on its focused frame. Problems show as you type
// (sliderdialog.ts, the rules of logos_nlogox::validate); Apply writes every changed attribute as one
// interface edit, so one Undo takes the whole change back.

import { useEffect, useRef, useState } from "preact/hooks";
import { editWidget } from "./editor";
import type { Widget } from "../ipc";
import { closeSliderEditor, sliderEditorFor } from "./sliderdialogopen";
import {
  type DraftField, type DraftProblem, type SliderDraft, canApply, contextFor, draftFrom, toOp, validateDraft,
} from "./sliderdialog";
import { model, outline, showToast } from "../state";
import { $t, type Key } from "../i18n";

function problemText(p: DraftProblem): string {
  const [field, kind] = p.key.split(".");
  if (field === "min" || field === "max" || field === "step") {
    return $t(`sliderdialog.problem.bound_${kind}` as Key, { field: $t(`sliderdialog.${field}` as Key), ...p.params });
  }
  return $t(`sliderdialog.problem.${field}_${kind}` as Key, p.params);
}

export function SliderEditor() {
  const index = sliderEditorFor.value;
  const w = index === null ? undefined : model.value?.widgets[index];
  const open = index !== null && w?.data.kind === "slider";
  // A slider that was deleted or undone away closes the editor.
  useEffect(() => { if (index !== null && !open) closeSliderEditor(); }, [index, open]);
  if (!open || !w) return null;
  return <SliderForm key={`${model.value?.id}-${index}`} w={w} />;
}

function SliderForm({ w }: { w: Widget }) {
  const index = w.index;
  const d = w.data as Extract<Widget["data"], { kind: "slider" }>;
  const from = useRef<SliderDraft>(draftFrom(d)).current;
  const [draft, setDraft] = useState<SliderDraft>(from);
  const ref = useRef<HTMLDivElement>(null);
  const opener = useRef<Element | null>(document.activeElement);
  useEffect(() => {
    ref.current?.querySelector<HTMLElement>("input, select")?.focus();
    return () => { (opener.current as HTMLElement | null)?.focus?.(); };
  }, []);
  const m = model.value;
  const ctx = contextFor(m?.widgets ?? [], outline.value.map((o) => o.name), m?.code ?? "", index);
  const problems = validateDraft(draft, ctx, from);
  const blocked = !canApply(from, draft, ctx);
  const set = <K extends keyof SliderDraft>(k: K, v: SliderDraft[K]) => setDraft((o) => ({ ...o, [k]: v }));
  const apply = async () => {
    if (blocked) return;
    // The slider must still be what the dialog opened on (an undo, a client's edit or Apply could have changed it).
    const now = model.value?.widgets[index];
    if (!now || now.data.kind !== "slider" || JSON.stringify(draftFrom(now.data)) !== JSON.stringify(from)) {
      showToast($t("sliderdialog.changed_meanwhile"));
      closeSliderEditor();
      return;
    }
    const op = toOp(index, from, draft);
    if (!op) { closeSliderEditor(); return; }
    if (await editWidget(op, "Edited a slider")) closeSliderEditor();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeSliderEditor(); return; }
    if (e.key === "Enter" && !e.isComposing) {
      const t = e.target as HTMLElement;
      if (t.tagName === "INPUT") { e.preventDefault(); e.stopPropagation(); void apply(); }
      return;
    }
    if (e.key !== "Tab") return;
    // Keep Tab inside the dialog.
    const items = [...(ref.current?.querySelectorAll<HTMLElement>("input:not([disabled]), select, button:not([disabled])") ?? [])];
    if (!items.length) return;
    const first = items[0], last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };
  const anchored = (f: DraftField) => problems.filter((p) => p.field === f || (p.field === "range" && f === "max"));
  const row = (f: DraftField, label: string, value: string, mono = false) => {
    const ps = anchored(f);
    const eid = `sliderdlg-err-${f}`;
    return (
      <>
        <label for={`sliderdlg-${f}`}>{label}</label>
        <div>
          <input id={`sliderdlg-${f}`} type="text" class={mono ? "mono" : undefined} value={value} spellcheck={false}
            aria-invalid={ps.some((p) => p.blocking) ? "true" : undefined} aria-describedby={ps.length ? eid : undefined}
            onInput={(e) => set(f as "variable", (e.target as HTMLInputElement).value)} />
          {ps.length > 0 && (
            <span id={eid} class="field-problem">
              {ps.map((p) => <span class={p.blocking ? undefined : "field-warning"} style="display: block">{problemText(p)}{p.blocking ? "" : ` ${$t("sliderdialog.already_in_model")}`}</span>)}
            </span>
          )}
        </div>
      </>
    );
  };
  const blocking = problems.filter((p) => p.blocking);
  const renamed = from.variable.trim() !== draft.variable.trim() && draft.variable.trim() !== "";
  return (
    <div class="overlay" onKeyDown={onKey}>
      <div class="settings slider-editor" role="dialog" aria-modal="true" aria-labelledby="sliderdlg-title" aria-describedby="sliderdlg-intro" ref={ref}>
        <header>
          <h2 id="sliderdlg-title">{$t("sliderdialog.title", { name: from.variable || "slider" })}</h2>
        </header>
        <div class="body">
          <p id="sliderdlg-intro" class="muted small" style="margin: 0">{$t("sliderdialog.intro")}</p>
          <div class="form-grid" style="grid-template-columns: 130px 1fr">
            {row("variable", $t("sliderdialog.variable"), draft.variable)}
            {row("min", $t("sliderdialog.min"), draft.min, true)}
            {row("max", $t("sliderdialog.max"), draft.max, true)}
            {row("step", $t("sliderdialog.step"), draft.step, true)}
            {row("value", $t("sliderdialog.value"), draft.value, true)}
            {row("units", $t("sliderdialog.units"), draft.units)}
            <label for="sliderdlg-vertical">{$t("sliderdialog.orientation")}</label>
            <select id="sliderdlg-vertical" value={draft.vertical ? "Vertical" : "Horizontal"}
              onChange={(e) => set("vertical", (e.target as HTMLSelectElement).value === "Vertical")}>
              <option value="Horizontal">{$t("sliderdialog.horizontal")}</option>
              <option value="Vertical">{$t("sliderdialog.vertical")}</option>
            </select>
          </div>
          {renamed && <p class="muted small" style="margin: 0">{$t("sliderdialog.rename_note")}</p>}
          <p class="field-problem" role="status" aria-live="polite" style="margin: 0">
            {blocking.length ? $t("sliderdialog.problem_count", { n: blocking.length }) : ""}
          </p>
          <div class="actions" style="justify-content: flex-end">
            <button class="btn" onClick={closeSliderEditor}>{$t("sliderdialog.cancel")}</button>
            <button class="btn primary" disabled={blocked} onClick={() => void apply()}>{$t("sliderdialog.apply")}</button>
          </div>
        </div>
      </div>
    </div>
  );
}
