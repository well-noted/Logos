// Attachments in the assistant chat: what the composer checks before it sends, kept
// apart from the components so the tests can run them. The limits match
// `crates/logos-app/src/assistant.rs` (MAX_MESSAGE_BINARY, MAX_MESSAGE_TEXT).

/** A file attached to a message, as the app returns it. */
export interface Attachment {
  id: string;
  name: string;
  /** text, pdf, table, spreadsheet, document, image or geo */
  kind: string;
  /** The original file's size. */
  bytes: number;
  detail: string;
  notes: string[];
  file?: string | null;
  mime?: string | null;
  pages?: number | null;
}

/** An attachment waiting in the composer: with the size of its text and, for an image, a
 * small preview. */
export interface Pending extends Attachment {
  textBytes: number;
  preview?: string | null;
}

/** Pasted text longer than this becomes an attachment. */
export const PASTE_AS_FILE_CHARS = 4000;
/** Images and PDFs in one message. */
export const MESSAGE_BINARY_BYTES = 30 * 1024 * 1024;
/** Attachment text in one message. */
export const MESSAGE_TEXT_BYTES = 400_000;

/** A size for people, as the app writes it: "512 bytes", "3.4 KB", "25.0 MB". */
export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** Whether pasted text goes in as an attachment rather than into the message. */
export function pasteAsFile(text: string): boolean {
  return text.length > PASTE_AS_FILE_CHARS;
}

/** Why the waiting attachments can't go in one message, or null when they can. */
export function overLimit(pending: Pending[]): string | null {
  const binary = pending.filter((a) => a.kind === "image" || a.kind === "pdf").reduce((n, a) => n + a.bytes, 0);
  if (binary > MESSAGE_BINARY_BYTES) {
    return `Images and PDFs in this message come to ${sizeText(binary)}, over the ${sizeText(MESSAGE_BINARY_BYTES)} limit for one message. Remove some, or send them in separate messages.`;
  }
  const text = pending.reduce((n, a) => n + a.textBytes, 0);
  if (text > MESSAGE_TEXT_BYTES) {
    return `The attached files' text comes to ${sizeText(text)}, over the ${sizeText(MESSAGE_TEXT_BYTES)} limit for one message. Remove some, or send them in separate messages.`;
  }
  return null;
}

/** The icon for an attachment's kind. */
export function kindIcon(kind: string): string {
  switch (kind) {
    case "table": case "spreadsheet": return "results";
    case "geo": return "palette";
    case "image": return "inspector";
    default: return "file";
  }
}

/** Whether a point (in CSS pixels) is inside a rectangle: the chat panel, for a drop. */
export function inside(r: { left: number; top: number; right: number; bottom: number }, x: number, y: number): boolean {
  return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
}

/** Bytes as base64, in chunks so a large file doesn't overflow the call stack. */
export function base64Of(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) {
    s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(s);
}

/** The file name of a path from the dialog or a drop, on Windows or elsewhere. */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}
