// The Tidy button and command: arranges the interface's widgets in one undo step.
// The layout itself is in widgetlayout.ts (pure); this only reads the model and sends the moves.

import { editWidget, type Op } from "./editor";
import { $t } from "../i18n";
import { Icon } from "../icons";
import { model, showToast } from "../state";
import { tidy } from "./widgetlayout";

/** Tidies all widgets (the app selects one at a time, so a selection never limits it). */
export async function tidyInterface() {
  const m = model.value;
  if (!m) return;
  const moves = tidy(m.widgets.map((w) => ({ index: w.index, kind: w.data.kind, x: w.x, y: w.y, width: w.width, height: w.height })), null);
  if (!moves.length) { showToast($t("layout.already_tidy")); return; }
  const ops: Op[] = moves.flatMap((mv) => {
    const w = m.widgets.find((x) => x.index === mv.index);
    return w ? [{ op: "bounds" as const, index: w.index, x: mv.x, y: mv.y, width: w.width, height: w.height }] : [];
  });
  if (await editWidget({ op: "batch", ops }, `Tidied ${ops.length} widget${ops.length === 1 ? "" : "s"}`)) {
    showToast(ops.length === 1 ? $t("layout.tidied_one") : $t("layout.tidied_many", { n: ops.length }));
  }
}

export function TidyButton() {
  return (
    <button class="btn small" title={$t("layout.tidy_tip")} onClick={() => void tidyInterface()}>
      <Icon name="section" /> {$t("layout.tidy")}
    </button>
  );
}
