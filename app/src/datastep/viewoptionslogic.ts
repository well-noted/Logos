// What the two view cards do with the keyboard and which chooser button follows the selection. Kept
// apart from the components so a test can run it without a page.

import type { PlaceDataView } from "./placeviewlogic";

/** The card an arrow key moves to from card `at` of `count` (the radio group wraps), or null for any other key. */
export function arrowTarget(at: number, count: number, key: string): number | null {
  const step = key === "ArrowRight" || key === "ArrowDown" ? 1 : key === "ArrowLeft" || key === "ArrowUp" ? -1 : 0;
  return step ? (at + step + count) % count : null;
}

/** Which of the chooser's two "Use" buttons is the primary one: the one that matches the selected card. */
export function primaryUseButton(selected: PlaceDataView): "era" | "source" {
  return selected === "sources" ? "source" : "era";
}
