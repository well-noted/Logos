// The values sliders, switches, choosers and input boxes show, kept in step with the model's variables.
import type { Widget, WidgetValue } from "../ipc";

/** `widgets` with each `change` applied to the widget at its index. The value goes to the
 * widget's own kind (a number to a slider, a choice to a chooser, and so on); one that doesn't
 * fit is skipped. Gives `widgets` itself when nothing changes, so a redraw is only made when
 * a widget moved. */
export function withWidgetValues(widgets: Widget[], changes: { index: number; value: WidgetValue }[]): Widget[] {
  let next: Widget[] | null = null;
  for (const { index, value } of changes) {
    const w = (next ?? widgets)[index];
    if (!w) continue;
    const d = w.data;
    let data: Widget["data"] | null = null;
    if (d.kind === "slider" && value.kind === "number" && d.value !== value.value) data = { ...d, value: value.value };
    else if (d.kind === "switch" && value.kind === "bool" && d.on !== value.value) data = { ...d, on: value.value };
    else if (d.kind === "chooser" && value.kind === "choice" && d.current !== value.value) data = { ...d, current: value.value };
    else if (d.kind === "input" && value.kind === "text" && d.value !== value.value) data = { ...d, value: value.value };
    if (!data) continue;
    next ??= widgets.slice();
    next[index] = { ...w, data } as Widget;
  }
  return next ?? widgets;
}
