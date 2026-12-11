// Closing the Results panel and the inspectors by hand, and remembering it. Kept apart from view.ts, which reaches the floating tools,
// so that panels.tsx and inspector.tsx can use it without an import cycle.

import { signal } from "@preact/signals";
import { activityView, rightOpen, saveSettings } from "../state";

/** Panels the user closed with their own close button or the View > Panels toggle, kept in the
 * settings as `panelsDismissed`: they stay closed when another kind of document comes forward
 * (not carried over, not restored from that kind's memory) until the user opens them again. */
export const dismissed = signal<{ results: boolean; inspectors: boolean }>({ results: false, inspectors: false });

export function saveDismissed() { void saveSettings({ panelsDismissed: dismissed.value }).catch(() => {}); }

/** Closes the Results panel, or whichever side panel is showing, and remembers a Results close. */
export function closeSidePanel() {
  if (activityView.value === "results") { dismissed.value = { ...dismissed.value, results: true }; saveDismissed(); }
  activityView.value = null;
}

/** Closes the inspectors and remembers it. */
export function closeInspectors() {
  dismissed.value = { ...dismissed.value, inspectors: true };
  saveDismissed();
  rightOpen.value = false;
}

/** Shows or hides the inspectors (View > Panels, Ctrl+I, the tab bar's button). */
export function toggleInspectors() {
  if (rightOpen.value) closeInspectors(); else rightOpen.value = true;
}

/** Shows or hides the Results panel (View > Panels). */
export function toggleResults() {
  if (activityView.value === "results") closeSidePanel(); else activityView.value = "results";
}
