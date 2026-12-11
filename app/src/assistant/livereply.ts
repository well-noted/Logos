// A turn's replies as they arrive: the app streams each provider's reply and
// sends `assistant-live` events with its text and the items the turn adds, so the chat shows
// them before the turn ends. Kept apart from the components so the tests can run it. The events
// match `live_for` in `crates/logos-app/src/assistant.rs`.

/** One `assistant-live` event: text of the reply now coming, or an item the turn added. */
export interface LivePayload<Item> {
  model: number;
  /** The chat's id. */
  session: string;
  /** Text after what was shown, or in its place when `replace`. */
  text?: string;
  replace?: boolean;
  /** A step's reply with its tool cards (holding the text shown so far), or a note. */
  item?: Item;
}

/** What a running turn shows after the conversation: its items so far, then the reply coming. */
export interface LiveTurn<Item> {
  items: Item[];
  text: string;
}

export function emptyTurn<Item>(): LiveTurn<Item> {
  return { items: [], text: "" };
}

/** The turn after one event. An item ends the reply that was coming: its text is in the item. */
export function applyLive<Item>(turn: LiveTurn<Item>, p: LivePayload<Item>): LiveTurn<Item> {
  if (p.item) return { items: [...turn.items, p.item], text: "" };
  if (typeof p.text === "string") return { items: turn.items, text: p.replace ? p.text : turn.text + p.text };
  return turn;
}

/** Whether a scrolled box is at (or within `slack` pixels of) its end, so growing text may
 * keep it there; a user who scrolled up to read stays where they are. */
export function atEnd(box: { scrollTop: number; scrollHeight: number; clientHeight: number }, slack = 48): boolean {
  return box.scrollHeight - box.scrollTop - box.clientHeight <= slack;
}
