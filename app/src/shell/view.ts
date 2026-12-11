// The window's own view settings, connected to the page: text size (zoom.ts) and the panels
// remembered per kind of document (layout.ts).

import { batch, effect } from "@preact/signals";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { chatOpen } from "../assistant/panel";
import { closeBottoms, panelStep, readMemory, samePanels, type PanelMemory, type Panels } from "./layout";
import { activeDoc, activityView, bottomOpen, docs, model, rightOpen, saveSettings, settings, showToast, type Activity } from "../state";
import { stepZoom, zoomLabel, zoomOf } from "./zoom";
import { isModern } from "./floating";
import { dismissed, saveDismissed } from "./panelclose";

/** Zooms the web view to the `zoom` setting. */
export function applyZoom() {
  getCurrentWebview().setZoom(zoomOf(settings.value.zoom)).catch(() => {});
}

/** Larger (1) or smaller (-1) text, or back to 100% (0). */
export async function changeZoom(step: 1 | -1 | 0) {
  const z = step === 0 ? 1 : stepZoom(zoomOf(settings.value.zoom), step);
  await saveSettings({ zoom: z });
  applyZoom();
  showToast(`Text size ${zoomLabel(z)}`);
}

/** `p` with a dismissed panel closed. */
function withoutDismissed(p: Panels): Panels {
  const d = dismissed.peek();
  return { ...p, side: d.results && p.side === "results" ? null : p.side, right: d.inspectors ? false : p.right };
}

function panelsNow(): Panels {
  return { side: activityView.value, bottom: bottomOpen.value, right: rightOpen.value, chat: chatOpen.value };
}

/** The kind of document in front, or null when no model is open. */
function kindNow(): string | null {
  if (!model.value) return null;
  const id = activeDoc.value;
  return docs.value.find((d) => d.id === id)?.kind ?? (id === "model" ? "model" : null);
}

function readDismissed(stored: unknown): { results: boolean; inspectors: boolean } {
  const s = (stored && typeof stored === "object" ? stored : {}) as Record<string, unknown>;
  return { results: s.results === true, inspectors: s.inspectors === true };
}

/** Starts remembering the panels per kind of document; call once the settings are loaded. */
export function installPanelMemory() {
  let memory: PanelMemory = readMemory(settings.value.panels);
  // Models saved before the bottom panel defaulted to closed remember it as open. Once,
  // close it in the memory too, so the default (closed until used) shows.
  if (settings.value.bottomClosedByDefault !== true) {
    memory = closeBottoms(memory);
    void saveSettings({ panels: memory, bottomClosedByDefault: true });
  }
  const d = readDismissed(settings.value.panelsDismissed);
  dismissed.value = d;
  batch(() => { if (d.results && activityView.peek() === "results") activityView.value = null; if (d.inspectors) rightOpen.value = false; });
  // Opening a dismissed panel again (its bar icon, a menu, clicking an agent) lifts the dismissal.
  // Nothing here ever opens one, so an open dismissed panel is the user's doing.
  effect(() => {
    const open = { results: activityView.value === "results", inspectors: rightOpen.value };
    const cur = dismissed.peek();
    if ((cur.results && open.results) || (cur.inspectors && open.inspectors)) {
      dismissed.value = { results: cur.results && !open.results, inspectors: cur.inspectors && !open.inspectors };
      saveDismissed();
    }
  });
  let last: string | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  effect(() => {
    const kind = kindNow();
    // In Modern the mode decides the panels (floating.tsx), so nothing is remembered or restored.
    if (isModern.value) { last = kind; return; }
    const now = panelsNow();
    const kept = withoutDismissed(now);
    const step = panelStep(memory, last, kind, kept);
    last = kind;
    // A dismissed panel that a change of document would leave open (carried over) is closed.
    if (!step.show && !samePanels(kept, now)) {
      batch(() => { activityView.value = kept.side as Activity | null; rightOpen.value = kept.right; });
      return;
    }
    if (step.show) {
      const show = withoutDismissed(step.show);
      // Setting the panels runs this again, which remembers them.
      batch(() => {
        activityView.value = show.side as Activity | null;
        bottomOpen.value = show.bottom;
        rightOpen.value = show.right;
        chatOpen.value = show.chat;
      });
      return;
    }
    if (step.memory === memory) return;
    memory = step.memory;
    clearTimeout(timer);
    timer = setTimeout(() => { void saveSettings({ panels: memory }); }, 800);
  });
}
