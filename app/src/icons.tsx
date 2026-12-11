// Simple line icons drawn for Logos. Decorative: every control that uses one also has a text
// label or an aria-label.

import markUrl from "../../docs/media/logo/logos-mark.svg";
import mark16Url from "../../docs/media/logo/logos-mark-16.svg";

const paths: Record<string, string> = {
  model: "M3 3h10v10H3z M3 7h10 M7 7v6",
  files: "M2 4h5l1 1.5h6V13H2z",
  search: "M7 3a4 4 0 1 1 0 8 4 4 0 0 1 0-8z M10 10l3.5 3.5",
  experiments: "M6 2v4L3 13h10L10 6V2 M5 2h6 M4.5 10h7",
  results: "M3 13V3 M3 13h10 M5.5 10l2.5-3 2 2 3-4",
  llm: "M3 4h10v7H8l-3 2.5V11H3z M5.5 7.5h5",
  assistant: "M8 2l1.5 3.5L13 7l-3.5 1.5L8 12 6.5 8.5 3 7l3.5-1.5z",
  git: "M5 3v10 M5 9a3 3 0 0 0 3 -3h1 M11 3a2 2 0 1 1 0 4 2 2 0 0 1 0-4z M5 13a1.5 1.5 0 1 0 0-.1",
  play: "M5 3l8 5-8 5z",
  record: "M8 3.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9z",
  pause: "M5 3v10 M11 3v10",
  step: "M4 3l6 5-6 5z M12 3v10",
  stop: "M4 4h8v8H4z",
  forever: "M12.5 6.5A5 5 0 1 0 13 9 M13 3.5v3h-3",
  close: "M4 4l8 8 M12 4l-8 8",
  popout: "M9 3h4v4 M13 3L8 8 M11 9v4H3V5h4",
  inspector: "M3 3h10v10H3z M5 6h6 M5 8.5h6 M5 11h4",
  gear: "M8 5.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z M8 1.5v2 M8 12.5v2 M1.5 8h2 M12.5 8h2 M3.4 3.4l1.4 1.4 M11.2 11.2l1.4 1.4 M3.4 12.6l1.4-1.4 M11.2 4.8l1.4-1.4",
  edit: "M3 13l1-3 7-7 2 2-7 7z",
  add: "M8 3v10 M3 8h10",
  check: "M3 8.5l3 3 7-7",
  // Two links of a chain: a connected program.
  link: "M6.5 9.5l3-3 M7 4.5l1.5-1.5a2.5 2.5 0 0 1 3.5 3.5L10.5 8 M9 11.5L7.5 13A2.5 2.5 0 0 1 4 9.5L5.5 8",
  palette: "M3 4h10 M3 8h10 M3 12h6",
  // A painter's palette, for the Interface's background color.
  swatch: "M8 2.5a5.5 5.5 0 1 0 0 11c1 0 1.3-.9.8-1.6-.5-.7 0-1.4.9-1.4h1.3A2.5 2.5 0 0 0 13.5 8 5.5 5.5 0 0 0 8 2.5z M5.2 7.4h.01 M6.8 5h.01 M9.6 4.9h.01",
  panelBottom: "M2.5 2.5h11v11h-11z M2.5 10h11",
  // Git panel and diffs
  branch: "M5 2.5v11 M5 10.5c0-3 6-2 6-5 M11 2.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z M5 13.5a1.5 1.5 0 1 1 0-.1",
  chevronDown: "M4 6l4 4 4-4",
  chevronRight: "M6 4l4 4-4 4",
  refresh: "M12.5 8a4.5 4.5 0 1 1-1.3-3.2 M12.5 2.5v3h-3",
  arrowUp: "M8 13V3 M4 7l4-4 4 4",
  arrowDown: "M8 3v10 M4 9l4 4 4-4",
  minus: "M3.5 8h9",
  discard: "M4 6.5h6a3 3 0 0 1 0 6H7 M6.5 4L4 6.5 6.5 9",
  file: "M4 2h5l3 3v9H4z M9 2v3h3",
  commit: "M8 5.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5z M1.5 8h4 M10.5 8h4",
  code: "M5.5 4.5L2 8l3.5 3.5 M10.5 4.5L14 8l-3.5 3.5",
  info: "M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11z M8 7v4 M8 5v.5",
  widget: "M2.5 4h11v8h-11z M5 8h6 M9 6.5v3",
  section: "M3 3h10v10H3z M3 6.5h10",
  // Chat panel
  history: "M3.5 8a4.5 4.5 0 1 0 1.3-3.2 M3.5 2.5v2.5H6 M8 5.5V8l2 1.5",
  send: "M8 13V3.5 M4 7.5l4-4 4 4",
  trash: "M3.5 4.5h9 M6.5 4.5V3h3v1.5 M4.5 4.5l.6 8.5h5.8l.6-8.5",
  chat: "M2.5 3.5h11v7h-6l-3 2.5v-2.5h-2z",
  panelRight: "M2.5 2.5h11v11h-11z M10 2.5v11",
  // Settings' pages: a half-filled circle (appearance), two linked boxes (flowchart), a key, a phone.
  appearance: "M8 2a6 6 0 1 1 0 12A6 6 0 0 1 8 2z M8 2v12 M8 4.5h4 M8 7h5.5 M8 9.5h5.5 M8 12h3.5",
  flow: "M2 2.5h6v4H2z M8 9.5h6v4H8z M5 6.5v5h3",
  key: "M5.5 6.5a3 3 0 1 1 0 3 3 3 0 0 1 0-3z M8.5 8h5 M11.5 8v2.5 M13.5 8v2",
  phone: "M5 1.5h6v13H5z M7 12.5h2",
  places: "M8 14s4.5-4.2 4.5-7.5a4.5 4.5 0 1 0-9 0C3.5 9.8 8 14 8 14z M8 5.3a1.4 1.4 0 1 1 0 2.8 1.4 1.4 0 0 1 0-2.8z",
};

/** Icons that point somewhere: a right-to-left window mirrors them (styles.css, html[dir="rtl"] .icon-flip). */
const FLIPS = new Set(["chevronRight", "send", "step", "panelRight", "popout"]);

export function Icon({ name, title }: { name: keyof typeof paths | string; title?: string }) {
  return (
    <svg class={FLIPS.has(name) ? "icon icon-flip" : "icon"} viewBox="0 0 16 16" aria-hidden={title ? undefined : "true"} role={title ? "img" : undefined}>
      {title && <title>{title}</title>}
      <path d={paths[name] ?? ""} />
    </svg>
  );
}

/** Logos's mark (docs/media/logo): a full-color tile that reads
 * on light and dark themes alike. Decorative beside the name, so it has no text of its own. */
export function LogosMark({ size }: { size: number }) {
  // At 16 px, the version drawn for that size (fewer, larger shapes), as in the title bar.
  return <img class="logos-mark" src={size <= 20 ? mark16Url : markUrl} width={size} height={size} alt="" />;
}
