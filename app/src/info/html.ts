// The HTML an Info text may contain, as NetLogo 7.0.4's Info tab shows it (docs/info-html.md):
// tables, inline formatting, line breaks, blocks, lists, links, images and a few style
// properties. NetLogo's pane draws HTML 3.2 with a little CSS; this keeps the tags and
// properties it draws and nothing else. The Info text comes from the model, so it is filtered
// tag by tag against allow-lists, and what isn't on a list is dropped: no scripts, no styles,
// no frames, no event handlers, no address in a style (`url(...)`), no link but to the web, a
// mail address, a file or the same page. An `<img>` goes to the caller, which decides what may
// load (markdown.ts). The filter works on one tag at a time, so it needs no matching end
// tags, and what it returns can't open more than it was given.

/** Tags kept, with the attributes each may carry (`style` and `align` are on every one). */
const TAGS: Record<string, string[]> = {
  table: ["border", "cellpadding", "cellspacing", "width", "bgcolor"],
  thead: ["valign", "bgcolor"], tbody: ["valign", "bgcolor"], tfoot: ["valign", "bgcolor"],
  tr: ["valign", "bgcolor"],
  th: ["colspan", "rowspan", "valign", "width", "height", "bgcolor", "nowrap"],
  td: ["colspan", "rowspan", "valign", "width", "height", "bgcolor", "nowrap"],
  caption: [], colgroup: ["span", "width"], col: ["span", "width"],
  b: [], i: [], u: [], s: [], strike: [], em: [], strong: [], sub: [], sup: [], small: [], big: [],
  tt: [], kbd: [], code: [], mark: [], abbr: [], cite: [], del: [], ins: [], q: [],
  br: [], hr: ["width"], p: [], div: [], span: [], center: [], blockquote: [], pre: [],
  ul: [], ol: ["start"], li: [], dl: [], dt: [], dd: [],
  h1: [], h2: [], h3: [], h4: [], h5: [], h6: [],
  font: ["color", "size", "face"], a: ["href"], img: [],
};
const VOID = new Set(["br", "hr", "col", "img"]);

/** Elements dropped with everything inside them. */
const DROPPED = "script|style|iframe|object|embed|noscript|template|textarea|title|svg|math|head|form|select|button";

const TAG = new RegExp(
  `<!--[\\s\\S]*?-->|<(${DROPPED})\\b[\\s\\S]*?<\\/\\1\\s*>`
    + `|<(\\/?)([a-zA-Z][a-zA-Z0-9]*)((?:\\s+[^\\s"'<>\\/=]+(?:\\s*=\\s*(?:"[^"]*"|'[^']*'|[^\\s"'<>]+))?)*)\\s*\\/?>`
    + "|<",
  "gi",
);
const ATTR = /([^\s"'<>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'<>]+)))?/g;

const ENTITY = /^&(?:#\d{1,7}|#x[0-9a-f]{1,6}|[a-z][a-z0-9]{1,31});/i;

/** Text between tags: `<` and `>` escaped, entities left alone. */
function text(s: string): string {
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "&") out += ENTITY.test(s.slice(i, i + 40)) ? "&" : "&amp;";
    else if (c === "<") out += "&lt;";
    else if (c === ">") out += "&gt;";
    else out += c;
  }
  return out;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The text of an attribute value, entities for the two characters HTML would read. */
function decode(s: string): string {
  return s.replace(/&quot;/g, '"').replace(/&#34;/g, '"').replace(/&amp;/g, "&").replace(/&#39;/g, "'");
}

// ---- values -----------------------------------------------------------------------------

const NAMED: Record<string, [number, number, number]> = {
  black: [0, 0, 0], white: [255, 255, 255], red: [255, 0, 0], green: [0, 128, 0], blue: [0, 0, 255],
  yellow: [255, 255, 0], gray: [128, 128, 128], grey: [128, 128, 128], silver: [192, 192, 192],
  lightgray: [211, 211, 211], lightgrey: [211, 211, 211], darkgray: [169, 169, 169], darkgrey: [169, 169, 169],
  orange: [255, 165, 0], purple: [128, 0, 128], navy: [0, 0, 128], teal: [0, 128, 128], maroon: [128, 0, 0],
  lime: [0, 255, 0], aqua: [0, 255, 255], cyan: [0, 255, 255], fuchsia: [255, 0, 255], magenta: [255, 0, 255],
  brown: [165, 42, 42], pink: [255, 192, 203], olive: [128, 128, 0], gold: [255, 215, 0],
  lightblue: [173, 216, 230], lightgreen: [144, 238, 144], lightyellow: [255, 255, 224], beige: [245, 245, 220],
  khaki: [240, 230, 140], tan: [210, 180, 140], wheat: [245, 222, 179], whitesmoke: [245, 245, 245],
  darkblue: [0, 0, 139], darkgreen: [0, 100, 0], darkred: [139, 0, 0], skyblue: [135, 206, 235],
};

const HEX = /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FUNC = /^(?:rgb|rgba|hsl|hsla)\(\s*[\d.]+%?(?:\s*,\s*[\d.]+%?){2}(?:\s*,\s*[\d.]+%?)?\s*\)$/i;

/** A colour value, or null: a hex colour, a name, `rgb(...)` or `hsl(...)`. */
export function colorValue(v: string): string | null {
  const s = v.trim();
  if (HEX.test(s) || FUNC.test(s)) return s.toLowerCase();
  if (/^[a-z]{3,20}$/i.test(s)) return s.toLowerCase();
  return null;
}

/** The red, green and blue of a colour this module can read, or null. */
export function rgbOf(c: string): [number, number, number] | null {
  const s = c.trim().toLowerCase();
  if (NAMED[s]) return NAMED[s];
  let m = /^#([0-9a-f])([0-9a-f])([0-9a-f])[0-9a-f]?$/.exec(s);
  if (m) return [m[1], m[2], m[3]].map((h) => parseInt(h + h, 16)) as [number, number, number];
  m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})(?:[0-9a-f]{2})?$/.exec(s);
  if (m) return [m[1], m[2], m[3]].map((h) => parseInt(h, 16)) as [number, number, number];
  m = /^rgba?\(\s*([\d.]+)(%?)\s*,\s*([\d.]+)(%?)\s*,\s*([\d.]+)(%?)/.exec(s);
  if (m) {
    const ch = (n: string, pct: string) => Math.min(255, Math.round(pct ? (parseFloat(n) * 255) / 100 : parseFloat(n)));
    return [ch(m[1], m[2]), ch(m[3], m[4]), ch(m[5], m[6])];
  }
  return null;
}

/** Black or white, whichever reads better on `background`; null when it can't be read. */
export function contrastOn(background: string): string | null {
  const rgb = rgbOf(background);
  if (!rgb) return null;
  const lin = (u: number) => { const c = u / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const l = 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
  return l > 0.4 ? "#000000" : "#ffffff";
}

const LEN = /^\d{1,4}(?:\.\d{1,3})?(?:px|em|rem|pt|%)?$/i;
const lengths = (v: string, max: number) => {
  const p = v.trim().split(/\s+/);
  return p.length >= 1 && p.length <= max && p.every((x) => LEN.test(x) || x === "0" || x === "auto");
};
const KEYWORD = (...words: string[]) => (v: string) => words.includes(v.trim().toLowerCase());

/** Style properties kept, each with a check on its value. */
const PROPS: Record<string, (v: string) => string | null> = {
  "color": colorValue,
  "background-color": colorValue,
  "border-color": colorValue,
  "background": colorValue,
  "border": border, "border-top": border, "border-bottom": border, "border-left": border, "border-right": border,
  "padding": (v) => (lengths(v, 4) ? v.trim() : null),
  "margin": (v) => (lengths(v, 4) ? v.trim() : null),
  "text-align": (v) => (KEYWORD("left", "right", "center", "justify")(v) ? v.trim().toLowerCase() : null),
  "vertical-align": (v) => (KEYWORD("top", "middle", "bottom", "baseline")(v) ? v.trim().toLowerCase() : null),
  "font-size": (v) => (LEN.test(v.trim()) || KEYWORD("small", "medium", "large", "x-small", "x-large", "xx-large", "smaller", "larger")(v) ? v.trim().toLowerCase() : null),
  "font-weight": (v) => (/^(?:normal|bold|[1-9]00)$/i.test(v.trim()) ? v.trim().toLowerCase() : null),
  "font-style": (v) => (KEYWORD("normal", "italic", "oblique")(v) ? v.trim().toLowerCase() : null),
  "font-family": (v) => (/^[A-Za-z0-9 ,-]{1,80}$/.test(v.trim()) ? v.trim() : null),
  "text-decoration": (v) => (KEYWORD("none", "underline", "line-through")(v) ? v.trim().toLowerCase() : null),
  "width": (v) => (LEN.test(v.trim()) || v.trim() === "auto" ? v.trim() : null),
  "height": (v) => (LEN.test(v.trim()) ? v.trim() : null),
  "white-space": (v) => (KEYWORD("normal", "nowrap", "pre", "pre-wrap")(v) ? v.trim().toLowerCase() : null),
  "border-collapse": (v) => (KEYWORD("collapse", "separate")(v) ? v.trim().toLowerCase() : null),
  "line-height": (v) => (/^\d(?:\.\d{1,2})?$/.test(v.trim()) || LEN.test(v.trim()) ? v.trim() : null),
};

function border(v: string): string | null {
  const parts = v.trim().split(/\s+(?![^(]*\))/);
  const ok = parts.every((p) => LEN.test(p) || p === "0" || KEYWORD("solid", "dashed", "dotted", "double", "none")(p) || colorValue(p) !== null);
  return ok && parts.length <= 3 ? v.trim().toLowerCase() : null;
}

/** The kept declarations of a `style` attribute, in order, later ones replacing earlier. */
export function styleOf(style: string): Map<string, string> {
  const out = new Map<string, string>();
  const clean = style.replace(/\/\*[\s\S]*?\*\//g, "");
  for (const decl of clean.split(";")) {
    const at = decl.indexOf(":");
    if (at < 0) continue;
    const name = decl.slice(0, at).trim().toLowerCase();
    const value = decl.slice(at + 1).replace(/!\s*important\s*$/i, "");
    const check = PROPS[name];
    if (!check || /[\\@{}<>"']|url|expression|var\(|image/i.test(value)) continue;
    const ok = check(value);
    if (ok === null) continue;
    out.set(name === "background" ? "background-color" : name, ok);
  }
  return out;
}

const digits = (v: string, max = 4) => (new RegExp(`^\\d{1,${max}}$`).test(v.trim()) ? v.trim() : null);
const size = (v: string) => (/^\d{1,4}%?$/.test(v.trim()) ? v.trim() : null);
const ALIGN = ["left", "right", "center", "justify"];
const VALIGN = ["top", "middle", "bottom", "baseline"];

/** Whether a link may be followed from the Info tab. */
export function linkOk(href: string): boolean {
  const s = href.replace(/[\t\n\r]/g, "").trim();
  if (s.startsWith("#")) return true;
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(s)?.[1].toLowerCase();
  return scheme === "http" || scheme === "https" || scheme === "mailto" || scheme === "file";
}

/** The attributes of one tag as written, names lower-cased, values decoded. */
export function attributesOf(raw: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const a of raw.matchAll(ATTR)) {
    const name = a[1].toLowerCase();
    if (!(name in out)) out[name] = decode(a[2] ?? a[3] ?? a[4] ?? "");
  }
  return out;
}

function openTag(name: string, attrs: Record<string, string>): string {
  const allowed = TAGS[name];
  const css = styleOf(attrs.style ?? "");
  let out = `<${name}`;
  const put = (k: string, v: string | null) => { if (v !== null && v !== "") out += ` ${k}="${esc(v)}"`; };
  for (const k of allowed) {
    const v = attrs[k];
    if (v === undefined) continue;
    switch (k) {
      case "border": case "cellpadding": case "cellspacing": case "colspan": case "rowspan": case "span": case "start":
        put(k, digits(v)); break;
      case "width": case "height": put(k, size(v)); break;
      case "valign": put(k, VALIGN.includes(v.toLowerCase()) ? v.toLowerCase() : null); break;
      case "nowrap": put(k, "nowrap"); break;
      case "bgcolor": { const c = colorValue(v); if (c && !css.has("background-color")) css.set("background-color", c); break; }
      case "color": put(k, colorValue(v)); break;
      case "size": put(k, /^[+-]?[1-7]$/.test(v.trim()) ? v.trim() : null); break;
      case "face": put(k, /^[A-Za-z0-9 ,-]{1,80}$/.test(v.trim()) ? v.trim() : null); break;
      case "href":
        if (linkOk(v)) { put("href", v.replace(/[\t\n\r]/g, "").trim()); out += ' rel="noopener noreferrer"'; }
        break;
    }
  }
  const align = (attrs.align ?? "").toLowerCase();
  if (ALIGN.includes(align)) put("align", align);
  if (attrs.title) put("title", attrs.title.slice(0, 300));
  // NetLogo draws a cell's text black unless the author says otherwise, so an author who sets a
  // background alone gets readable text there; here too, in either theme.
  const bg = css.get("background-color");
  if (bg && !css.has("color")) {
    const fg = contrastOn(bg);
    if (fg) css.set("color", fg);
  }
  if (css.size) put("style", [...css].map(([k, v]) => `${k}:${v}`).join(";"));
  return `${out}>`;
}

/** The kept part of some Info HTML. `img` renders an `<img>` tag from its attributes. */
export function sanitizeHtml(html: string, img: (attrs: Record<string, string>) => string): string {
  let out = "";
  let last = 0;
  for (const m of html.matchAll(TAG)) {
    out += text(html.slice(last, m.index));
    last = m.index + m[0].length;
    if (m[0] === "<") { out += "&lt;"; continue; }
    const name = m[3]?.toLowerCase();
    if (!name || !(name in TAGS)) continue; // a comment, a dropped element, or a tag NetLogo doesn't draw
    if (m[2]) { if (!VOID.has(name)) out += `</${name}>`; continue; }
    if (name === "img") { out += img(attributesOf(m[4] ?? "")); continue; }
    out += openTag(name, attributesOf(m[4] ?? ""));
  }
  return out + text(html.slice(last));
}

/** Hints for an author whose Info HTML NetLogo 7.0.4 would draw wrongly (docs/info-html.md).
 * Code blocks and code spans are left out; each hint is one plain sentence, once. */
export function infoHtmlHints(md: string): string[] {
  const src = md.replace(/^(```|~~~)[\s\S]*?^\1[^\n]*$/gm, "").replace(/`[^`\n]*`/g, "");
  const hints: string[] = [];
  if (/<details\b/i.test(src)) hints.push("NetLogo doesn't fold <details>: its summary and text run together.");
  if (/<style\b/i.test(src)) hints.push("NetLogo shows the text of a <style> block as text.");
  let cells = 0, depth = 0, unreadable = false, markdown = false;
  let table = { bg: false, fg: false }, row = { bg: false, fg: false };
  let cell: { bg: boolean; fg: boolean } | null = null;
  const end = () => { if (cell && !(cell.bg && cell.fg)) unreadable = true; cell = null; };
  const own = (a: Record<string, string>) => {
    const css = styleOf(a.style ?? "");
    return { bg: !!colorValue(a.bgcolor ?? "") || css.has("background-color"), fg: css.has("color") };
  };
  let last = 0;
  for (const m of src.matchAll(TAG)) {
    if (cell !== null || depth > 0) {
      const t = src.slice(last, m.index);
      if (/\*\*[^*\n]+\*\*|\[[^\]\n]+\]\([^)\n]+\)/.test(t)) markdown = true;
    }
    last = m.index + m[0].length;
    const name = m[3]?.toLowerCase();
    if (!name) continue;
    const a = attributesOf(m[4] ?? "");
    const closing = !!m[2];
    if (name === "table") {
      end();
      if (closing) depth = Math.max(0, depth - 1);
      else { depth++; table = own(a); row = { bg: false, fg: false }; }
    } else if (name === "tr" && !closing) {
      end();
      row = own(a);
    } else if ((name === "td" || name === "th") && !closing) {
      end();
      cells++;
      const c = own(a);
      cell = { bg: c.bg || row.bg || table.bg, fg: c.fg || row.fg || table.fg };
    } else if ((name === "td" || name === "th") && closing) end();
    else if (name === "font" && !closing && cell && colorValue(a.color ?? "")) cell.fg = true;
  }
  end();
  if (cells && unreadable) hints.push("A table cell has no background color and text color of its own, so NetLogo's dark theme draws it unreadable (black text on dark). Give each row a bgcolor and its text a font color.");
  if (markdown) hints.push("Markdown inside an HTML block, such as **bold**, `code` or a [link](...), shows as typed in NetLogo. Use <b>, <code> and <a> there.");
  return hints;
}
