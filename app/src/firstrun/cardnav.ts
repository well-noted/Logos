// Keyboard rules for the first-run setup's choice cards (radio groups), kept apart from the
// components so the tests can run them. Linear navigation as in the ARIA radio group pattern:
// Down and Right go to the next card, Up and Left to the previous, Home and End to the ends,
// all wrapping; in a right-to-left group Left and Right swap. Space and Enter are left to the
// button itself.

/** The index to move to for a key, or null when the key is not for the group. */
export function cardKeyTarget(key: string, index: number, count: number, rtl: boolean): number | null {
  if (!Number.isInteger(count) || count < 1) return null;
  const has = Number.isInteger(index) && index >= 0 && index < count;
  const next = has ? (index + 1) % count : 0;
  const prev = has ? (index - 1 + count) % count : count - 1;
  switch (key) {
    case "ArrowDown": return next;
    case "ArrowUp": return prev;
    case "ArrowRight": return rtl ? prev : next;
    case "ArrowLeft": return rtl ? next : prev;
    case "Home": return 0;
    case "End": return count - 1;
    default: return null;
  }
}

/** The one card in a radio group that is a Tab stop: the selected one, else the first; -1 when empty. */
export function rovingIndex(selected: number | null | undefined, count: number): number {
  if (!Number.isInteger(count) || count < 1) return -1;
  return typeof selected === "number" && Number.isInteger(selected) && selected >= 0 && selected < count ? selected : 0;
}
