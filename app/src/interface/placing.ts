// Placing a new widget: what ends it. A click that falls outside the interface ends placing and
// takes the "Click where..." message away; otherwise the next clicks would seem to do nothing.

/** The part of a DOM element the check needs. */
export interface Clicked { closest(selector: string): unknown }

/** Whether a click at `target` is outside the interface the widget would be placed on. The Add menu
 * and the placing message don't count as outside: the click that opened them has already happened. */
export function endsPlacing(target: Clicked | null): boolean {
  if (!target) return true;
  return !target.closest(".interface");
}

/** The toast that placing started with, so it can be taken away when placing ends. */
export function isPlacingToast(text: string | null): boolean {
  return !!text && text.startsWith("Click where the ");
}
