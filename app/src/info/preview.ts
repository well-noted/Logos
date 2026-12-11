// The Info tab's live preview: which of editor, split and preview is showing, how long
// to wait after typing before the preview is drawn again, and how the preview follows the editor's
// scroll. Kept apart from the component so the tests can run it.

export const INFO_VIEWS = ["editor", "split", "preview"] as const;
export type InfoView = (typeof INFO_VIEWS)[number];

/** The key in the app settings. */
export const INFO_VIEW_KEY = "infoView";

export const DEFAULT_VIEW: InfoView = "split";

/** The setting as saved; anything missing or unknown is the default. */
export function infoViewOf(v: unknown): InfoView {
  return typeof v === "string" && (INFO_VIEWS as readonly string[]).includes(v) ? (v as InfoView) : DEFAULT_VIEW;
}

export const showsEditor = (v: InfoView): boolean => v !== "preview";
export const showsPreview = (v: InfoView): boolean => v !== "editor";

/** The preview follows the editor's scroll only when both are on screen. */
export const syncsScroll = (v: InfoView): boolean => v === "split";

/** Milliseconds to wait after the last keystroke: 150, plus 1 for every 1000 characters, at most 600. */
export function previewDelay(length: number): number {
  const n = Number.isFinite(length) && length > 0 ? Math.floor(length) : 0;
  return Math.min(600, 150 + Math.floor(n / 1000));
}

/** The preview's scrollTop for an editor scrolled to `srcTop` of `srcMax`: the same fraction of
 * the way down, always a whole number within [0, dstMax]. */
export function syncedTop(srcTop: number, srcMax: number, dstMax: number): number {
  if (![srcTop, srcMax, dstMax].every(Number.isFinite) || srcMax <= 0 || dstMax <= 0) return 0;
  return Math.round(Math.min(1, Math.max(0, srcTop / srcMax)) * dstMax);
}

/** Whether the preview is behind the text and may be drawn: not while an input method is composing. */
export function shouldRefresh(composing: boolean, shown: string, text: string): boolean {
  return !composing && shown !== text;
}

/** Escape leaves editing, except when it is cancelling an input method's composition. */
export function isLeaveKey(key: string, isComposing: boolean, keyCode = 0): boolean {
  return key === "Escape" && !isComposing && keyCode !== 229;
}
