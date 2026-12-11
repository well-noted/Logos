// Jump links in the Info tab (docs/info-html.md, "Jump links"). An HTML comment written
//
//   <!--jump: See the setup code | code:setup-->
//
// is a link in Logos, and nothing at all in NetLogo, whose Info tab draws no comments. Its
// target is `#a heading` of the Info text, `tab:code` (interface, info, code, flowchart or
// landscape), or `code:name`, a procedure, a variable or a breed in the Code tab.

import type { ModelTab } from "../state";

/** A jump comment: its label (no `|` in it) and target. */
export const JUMP = /<!--\s*jump:\s*([^|>]+?)\s*\|\s*([^>]+?)\s*-->/gi;

/** The id a heading gets in the Info tab, from its text: letters and digits, lower case, joined
 * by hyphens (`Setup & go` is `info-setup-go`). */
export function headingSlug(text: string): string {
  const s = text.replace(/<[^>]*>/g, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "");
  return "info-" + (s || "section");
}

export type Jump =
  | { kind: "heading"; id: string }
  | { kind: "tab"; tab: ModelTab }
  | { kind: "code"; name: string };

const TABS: ModelTab[] = ["interface", "info", "code", "flowchart", "landscape"];

/** What a jump target names, or null for one that names nothing (the link is drawn dimmed). */
export function parseTarget(target: string): Jump | null {
  const t = target.trim();
  if (t.startsWith("#")) return t.length > 1 ? { kind: "heading", id: headingSlug(t.slice(1)) } : null;
  const m = /^(tab|code|procedure):\s*(.+)$/i.exec(t);
  if (!m) return null;
  const arg = m[2].trim();
  if (m[1].toLowerCase() === "tab") {
    const tab = TABS.find((x) => x === arg.toLowerCase());
    return tab ? { kind: "tab", tab } : null;
  }
  return { kind: "code", name: arg };
}

/** The start of the Code tab's procedure, variable or breed called `name`, ignoring case. */
export function codeOffset(name: string, outline: { name: string; start: number }[]): number | null {
  const lower = name.toLowerCase();
  return outline.find((e) => e.name.toLowerCase() === lower)?.start ?? null;
}

// ---- Scrolling ------------------------------------------------------------------------
//
// A jump scrolls the Info text pane and nothing else. `Element.scrollIntoView` also scrolls
// every ancestor that can scroll, and the window's `html` and `body` can (`overflow: hidden`
// stops the user, not a script), so a jump near the end of a long Info slid the whole layout up
// and took the tab strip off the top of the window. These helpers move the pane's own scroll
// position and nothing above it.

/** The part of an element the scroll helpers use (a fake one stands in for it in tests). */
export interface Scrollable {
  scrollTop: number;
  getBoundingClientRect(): { top: number };
  scrollTo(o: { top: number; behavior?: "auto" | "smooth" }): void;
}

/** Where `pane` scrolls to so `target` is at its top edge. The first thing in the text (its title,
 * say) goes to 0 so a "back to top" jump shows the padding above it too. */
export function jumpScrollTop(pane: Scrollable, target: Scrollable & { previousElementSibling?: unknown }): number {
  if (!target.previousElementSibling) return 0;
  return Math.max(0, Math.round(pane.scrollTop + target.getBoundingClientRect().top - pane.getBoundingClientRect().top));
}

/** Scrolls `pane` (and only it) to `target`. */
export function scrollPaneTo(pane: Scrollable, target: Scrollable & { previousElementSibling?: unknown }, behavior: "auto" | "smooth" = "smooth") {
  pane.scrollTo({ top: jumpScrollTop(pane, target), behavior });
}

/** The id that means "the top of the Info" when no heading is called that: `<!--jump: Top | #top-->`. */
export const TOP_ID = "info-top";

// ---- The contents block -----------------------------------------------------------------
//
// Three or more jump comments in a row, each on a line of its own and nothing between them but
// white space, are the Info's table of contents (docs/info-html.md, "Contents"). Logos takes the
// first such run out of the text and draws it as a `<nav class="info-toc">`; NetLogo, which draws
// no comments, shows the text as it always did. A `<!--toc-->` line just before a run makes it the
// contents however short it is (one or two entries).

export interface TocEntry { label: string; target: string }

const JUMP_LINE = String.raw`[ \t]*<!--\s*jump:\s*[^|>]+?\s*\|\s*[^>]+?\s*-->[ \t]*`;
const RUN = new RegExp(String.raw`(?:^[ \t]*<!--\s*toc\s*-->[ \t]*(?:\r?\n\s*)?)?(?:^${JUMP_LINE}(?:\r?\n\s*|$))+`, "gim");

/** True when `at` is inside a fenced code block of `md`. */
function inFence(md: string, at: number): boolean {
  let open: string | null = null;
  for (const m of md.slice(0, at).matchAll(/^[ \t]{0,3}(`{3,}|~{3,})/gm)) {
    if (open === null) open = m[1][0];
    else if (m[1][0] === open) open = null;
  }
  return open !== null;
}

/** The Markdown without its contents block, and the block's entries (null when there is none). */
export function takeContents(md: string): { rest: string; toc: TocEntry[] | null } {
  for (const m of md.matchAll(RUN)) {
    const entries = [...m[0].matchAll(JUMP)].map((j) => ({ label: j[1], target: j[2] }));
    const marked = /<!--\s*toc\s*-->/i.test(m[0]);
    if ((entries.length < 3 && !marked) || inFence(md, m.index)) continue;
    return { rest: md.slice(0, m.index) + md.slice(m.index + m[0].length), toc: entries };
  }
  return { rest: md, toc: null };
}
