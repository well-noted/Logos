// Citations in the Info tab (docs/citations.md): a `<!--cite: key-->` comment after the visible
// author-year text is a small button that opens the full reference; NetLogo draws no comments,
// so there the text stands alone. The button works from the keyboard (Enter or Space opens the
// note, Escape closes it) and carries the reference in its title for a hover.

import { cleanKey, citeKeys, plainReference, type Reference } from "./record";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The buttons for the keys of one cite comment; a key with no entry is drawn dimmed. */
export function citeButtons(list: string, refs: Map<string, Reference>): string {
  return citeKeys(list).map((raw) => {
    const key = cleanKey(raw);
    const r = refs.get(key);
    const text = r ? plainReference(r) : `No reference with key ${key}`;
    return `<button type="button" class="info-cite${r ? "" : " info-cite-broken"}" data-info-cite="${esc(key)}" `
      + `data-cite-text="${esc(text)}" aria-expanded="false" title="${esc(text)}" `
      + `aria-label="${esc(r ? `Reference: ${key}` : `Missing reference: ${key}`)}">ref</button>`;
  }).join("");
}

/** Opens or closes the note under a cite button. */
export function toggleCite(button: HTMLElement): void {
  const next = button.nextElementSibling;
  if (next?.classList.contains("info-cite-note")) { next.remove(); button.setAttribute("aria-expanded", "false"); return; }
  const note = button.ownerDocument.createElement("span");
  note.className = "info-cite-note";
  note.setAttribute("role", "note");
  note.textContent = button.dataset.citeText ?? "";
  button.after(note);
  button.setAttribute("aria-expanded", "true");
}

/** Closes every open note under `root`; true when there was one (so Escape was used). */
export function closeCites(root: ParentNode): boolean {
  const open = [...root.querySelectorAll<HTMLElement>(".info-cite-note")];
  for (const n of open) { n.previousElementSibling?.setAttribute("aria-expanded", "false"); n.remove(); }
  return open.length > 0;
}
