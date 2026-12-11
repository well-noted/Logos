// Which tab comes forward when the active one closes: the one active just before it, as an
// editor's tabs do, not a neighbor or the first. Kept apart from the components so the tests can
// run it.

/** `order` (most recently active first) with `id` moved to the front. */
export function touch(order: string[], id: string): string[] {
  return [id, ...order.filter((x) => x !== id)];
}

/** The tab to show after `closed` closes: the most recently active of those still `open`, else
 * the first open one, else the model. */
export function afterClose(order: string[], closed: string, open: string[]): string {
  const left = open.filter((x) => x !== closed);
  return order.find((x) => x !== closed && left.includes(x)) ?? left[0] ?? "model";
}

/** The tab Ctrl+W closes, as in VS Code: the one in front, or none when that is the
 * model's own tab, which only Close model (Ctrl+Shift+W) closes. */
export function tabToClose(active: string, open: string[]): string | null {
  return active !== "model" && open.includes(active) ? active : null;
}
