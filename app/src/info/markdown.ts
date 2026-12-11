// The Info tab's Markdown, with images as NetLogo 7's Info Tab Guide writes them and videos
// written the same way (crates/logos-app/src/infomedia.rs). Raw HTML from the file is shown as
// text, except an <img> tag, which NetLogo allows for an image's size. An image or video is
// rendered without its address (data-info-src holds it), and the Info tab fills it in from the
// host. One on the web loads in place;
// the Info tab makes it a link that opens in the browser if it doesn't load. Only those the
// Info tab allows load, though (origin.ts): any other is a
// placeholder naming its host, with "Load images", so nothing is fetched until the user asks.

import { Marked } from "marked";
import { attributesOf, sanitizeHtml } from "./html";
import { blockEntries, CITE, type Reference } from "../citation/record";
import { citeButtons } from "../citation/infocite";
import { latexOf, typesetLatex } from "./latex";
import { headingSlug, JUMP, parseTarget, takeContents, type TocEntry } from "./jump";

export const escapeHtml = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const attr = (s: string) => escapeHtml(s).replace(/"/g, "&quot;");

/** Whether an address is on the web rather than beside the model or bundled in it. */
export const isWeb = (src: string) => /^(https?:)?\/\//i.test(src.trim());

const VIDEO = /\.(mp4|m4v|webm|mov|ogv)$/i;

/** Whether an address names a video file (a bundled video is known only once the host reads it). */
export const isVideo = (src: string) => VIDEO.test(src.trim().split(/[?#]/)[0]);

interface Size { width?: string; height?: string }

/** The player address for a YouTube or Vimeo video's page, which isn't a video file. YouTube's
 * is its privacy-enhanced one, which sets no cookies until the video plays. */
export function embedOf(src: string): string | null {
  let u: URL;
  try { u = new URL(src.trim().replace(/^\/\//, "https://")); } catch { return null; }
  const host = u.hostname.replace(/^(www\.|m\.)/, "");
  const id = (s: string | null | undefined) => (s && /^[\w-]+$/.test(s) ? s : null);
  let yt: string | null = null;
  if (host === "youtu.be") yt = id(u.pathname.slice(1));
  else if (host === "youtube.com" || host === "youtube-nocookie.com") {
    yt = u.pathname === "/watch" ? id(u.searchParams.get("v")) : id(/^\/(?:embed|shorts|live)\/([^/]+)/.exec(u.pathname)?.[1]);
  }
  if (yt) return `https://www.youtube-nocookie.com/embed/${yt}`;
  if (host === "vimeo.com" || host === "player.vimeo.com") {
    const v = /^\/(?:video\/)?(\d+)/.exec(u.pathname)?.[1];
    if (v) return `https://player.vimeo.com/video/${v}`;
  }
  return null;
}

/** An address as a browser reads it: tabs and line breaks dropped, spaces trimmed. */
const clean = (src: string) => src.replace(/[\t\n\r]/g, "").trim();

/** The network path a `file:` address names (`file://server/share/x.png`, `file:\\server\x.png`,
 * percent-encoded or not), or null for a file on this computer. Reading one reaches the server. */
function networkFile(src: string): string | null {
  const m = /^file:(.*)$/i.exec(clean(src));
  if (!m) return null;
  let path = m[1];
  try { path = decodeURIComponent(path); } catch { /* left as written */ }
  return /^[\\/]{2}/.test(path) ? path : null;
}

/** Whether showing an image or video may reach another computer: anything with a scheme but
 * `file:` on this computer, `data:` and `blob:` (the web, a YouTube or Vimeo page among it), a
 * file on a network path, and an address starting with two slashes either way, which a browser
 * takes as a web address (`\\host\x.png` is `//host/x.png`). A bare name is a bundled resource
 * or a file beside the model, and a drive letter (`C:`) is a path on this computer. */
export function isRemote(src: string): boolean {
  const s = clean(src);
  if (/^[\\/]{2}/.test(s)) return true;
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(s)?.[1].toLowerCase();
  if (!scheme || scheme.length === 1) return false;
  if (scheme === "file") return networkFile(s) !== null;
  return scheme !== "data" && scheme !== "blob";
}

/** The computer showing `src` would reach: the web host, or the server of a network path. */
export function hostOf(src: string): string {
  const s = clean(src);
  const net = networkFile(s) ?? (/^[\\/]{2}/.test(s) ? s : null);
  if (net !== null) return net.replace(/^[\\/]+/, "").split(/[\\/?#:]/)[0] || "another computer";
  try { return new URL(embedOf(s) ?? s).hostname || s; } catch { return s; }
}

/** Every address in Info Markdown whose image or video would reach another computer, in
 * order, each once: Markdown images and `<img>` tags. */
export function remoteMedia(md: string): string[] {
  const found = new Set<string>();
  const add = (src: string | undefined) => { if (src && isRemote(src)) found.add(clean(src)); };
  infoMarkdown.walkTokens(infoMarkdown.lexer(md), (t) => {
    if (t.type === "image") add(t.href);
    else if (t.type === "html") for (const a of imgTags(t.text)) add(a.src);
  });
  return [...found];
}

/** Which remote addresses may load while rendering; set by `renderInfo` for its one call. */
let allowRemote: (src: string) => boolean = () => false;

/** What shows in place of a remote image or video that may not load yet: its host, its full
 * address on hover, and "Load images", which the Info tab handles. */
function heldTag(src: string, alt: string): string {
  const what = isVideo(src) || embedOf(src) ? "Video" : "Image";
  const host = hostOf(src);
  return `<span class="info-held" data-info-held="${attr(clean(src))}" title="${attr(`Not loaded, so nothing was sent to ${host}. The full address is ${clean(src)}`)}">`
    + `<span>${what}${alt ? ` "${escapeHtml(alt)}"` : ""} from <b>${escapeHtml(host)}</b>, not loaded</span>`
    + `<button type="button" class="btn small" data-info-load>Load images</button></span>`;
}

/** The video a picture's title names (`video:info/clip.mp4`, with or without `file:` after the
 * colon) when it is a file beside the model; null for any other title. */
export function videoTitle(title?: string | null): string | null {
  const m = /^\s*video:\s*(.+?)\s*$/i.exec(title ?? "");
  if (!m) return null;
  const path = m[1];
  return isRemote(path) || isWeb(path) || embedOf(path) ? null : path;
}

/** The tag for an image or a video named in the Info text. */
export function mediaTag(src: string, alt: string, title?: string | null, size: Size = {}): string {
  if (isRemote(src) && !allowRemote(clean(src))) return heldTag(src, alt);
  const dims = (["width", "height"] as const)
    .map((k) => (size[k] && /^\d+%?$/.test(size[k]!) ? ` ${k}="${size[k]}"` : ""))
    .join("");
  const t = title ? ` title="${attr(title)}"` : "";
  const embed = embedOf(src);
  if (embed) {
    return `<iframe class="info-embed" src="${attr(embed)}" title="${attr(alt || title || "Video")}"${dims} `
      + `sandbox="allow-scripts allow-same-origin allow-presentation allow-popups" `
      + `allow="encrypted-media; fullscreen; picture-in-picture" allowfullscreen></iframe>`;
  }
  if (isWeb(src)) {
    const at = `src="${attr(src)}" data-info-web="${attr(alt)}"`;
    if (isVideo(src)) return `<video controls preload="metadata" ${at} aria-label="${attr(alt)}"${t}${dims}></video>`;
    return `<img ${at} alt="${attr(alt)}" referrerpolicy="no-referrer"${t}${dims}>`;
  }
  if (isVideo(src)) return `<video controls preload="metadata" data-info-src="${attr(src)}" aria-label="${attr(alt)}"${t}${dims}></video>`;
  // A picture titled `video:<path>` is a still that Logos plays as that video (NetLogo shows the still).
  const clip = videoTitle(title);
  if (clip) {
    return `<video controls preload="metadata" data-info-src="${attr(clip)}" data-info-poster="${attr(src)}" aria-label="${attr(alt)}"${dims}></video>`;
  }
  return `<img data-info-src="${attr(src)}" alt="${attr(alt)}"${t}${dims}>`;
}

/** The `<img>` tags in some HTML, with their attributes. */
function imgTags(html: string): Record<string, string>[] {
  return [...html.matchAll(/<img\b([^<>]*?)\/?>/gi)].map((m) => attributesOf(m[1]));
}

/** Whether the equation being rendered stands alone (display style) rather than in a line. */
let displayEquation = false;

/** A Markdown image's alt text as written, with its backslash escapes undone: marked hands over
 * the text with only some of them undone, and LaTeX is full of backslashes. */
function markdownAlt(t: { raw?: string; text: string }): string {
  const raw = t.raw ?? "";
  if (!raw.startsWith("![")) return t.text;
  let i = 2;
  while (i < raw.length && raw[i] !== "]") i += raw[i] === "\\" ? 2 : 1;
  return raw.slice(2, i).replace(/\\([!-/:-@[-`{-~])/g, "$1");
}

/** An equation's HTML, or the picture of it when KaTeX can't typeset it. */
function equationOr(alt: string, picture: () => string): string {
  const latex = latexOf(alt);
  return (latex !== null && typesetLatex(latex, displayEquation)) || picture();
}

/** Heading ids given so far in this render, so a repeated heading gets `-2`, `-3`. */
const headingIds = new Map<string, number>();

/** The References block of the Info being rendered (citation/record.ts). */
let refs = new Map<string, Reference>();

const MARKS = new RegExp(`${JUMP.source}|${CITE.source}`, "gi");

/** A jump comment as a link (jump.ts): a link in Logos, nothing in NetLogo. A target that
 * names nothing is drawn dimmed, and does nothing. */
function jumpLink(label: string, target: string): string {
  const ok = parseTarget(target) !== null;
  return `<a class="info-jump${ok ? "" : " info-jump-broken"}" href="#" data-info-jump="${attr(target)}" `
    + `title="${attr(ok ? `Jumps to ${target}` : `No such place: ${target}`)}">${escapeHtml(label)}</a>`;
}

/** `html` with each jump comment made a link, each cite comment (citeinfo.ts) a reference
 * button, and the rest passed through `rest`. */
function withJumps(html: string, rest: (html: string) => string): string {
  let out = "", last = 0;
  for (const m of html.matchAll(MARKS)) {
    out += rest(html.slice(last, m.index)) + (m[3] === undefined ? jumpLink(m[1], m[2]) : citeButtons(m[3], refs));
    last = m.index + m[0].length;
  }
  return out + rest(html.slice(last));
}

/** An `<img>` tag from the Info HTML: the media rules of a Markdown image, plus its size. */
const htmlImg = (a: Record<string, string>) =>
  a.src ? equationOr(a.alt ?? "", () => mediaTag(a.src, a.alt ?? "", a.title, a)) : "";

type Image = { href: string; title?: string | null; text: string; raw?: string };

const infoMarkdown = new Marked({
  gfm: true,
  renderer: {
    html(token: { text: string; block?: boolean }) {
      // A picture alone in an HTML block is a display equation, as a Markdown image alone in its paragraph is.
      displayEquation = !!token.block && /^\s*<img\b[^<>]*>\s*$/i.test(token.text);
      try { return withJumps(token.text, (html) => sanitizeHtml(html, htmlImg)); } finally { displayEquation = false; }
    },
    heading(this: { parser: { parseInline(t: unknown): string } }, token: { tokens: unknown[]; depth: number; text: string }) {
      const base = headingSlug(token.text);
      const n = (headingIds.get(base) ?? 0) + 1;
      headingIds.set(base, n);
      return `<h${token.depth} id="${n === 1 ? base : `${base}-${n}`}">${this.parser.parseInline(token.tokens)}</h${token.depth}>\n`;
    },
    image: (token: Image) => equationOr(markdownAlt(token), () => mediaTag(token.href, token.text, token.title)),
    paragraph(token: { tokens: { type: string; text?: string; raw?: string }[] }) {
      const only = token.tokens.length === 1 && token.tokens[0].type === "image" ? token.tokens[0] : null;
      if (!only || latexOf(markdownAlt({ raw: only.raw, text: only.text ?? "" })) === null) return false;
      displayEquation = true;
      try { return `<div class="info-latex-block">${(this as unknown as { parser: { parseInline(t: unknown): string } }).parser.parseInline(token.tokens)}</div>
`; }
      finally { displayEquation = false; }
    },
  },
});

/** Rendered Markdown without raw HTML from the file: the Info text comes from the model, so
 * HTML in it is shown as text (only the Info tab filters and draws it). Notes, notebook cells and the phone's Info and chat render with
 * it; only the Info tab loads images from the web, so here an image that would reach another
 * computer is a link (the content policy would load it), and nothing is fetched until it is
 * followed. */
export const safeMarkdown = new Marked({
  gfm: true,
  renderer: {
    html: (token: { text: string }) => escapeHtml(token.text),
    image: (token: { href: string; text: string }) =>
      isRemote(token.href) ? `<a href="${attr(token.href)}">${escapeHtml(token.text || token.href)}</a>` : false,
  },
});

export function render(md: string): string {
  return safeMarkdown.parse(md, { async: false }) as string;
}

/** The Info tab's HTML. Images and videos that would reach another computer load only when
 * `allowed` says so; the rest are placeholders with "Load images". */
export function renderInfo(md: string, allowed: (src: string) => boolean): string {
  allowRemote = allowed;
  headingIds.clear();
  refs = new Map(blockEntries(md).entries.map((r) => [r.key, r]));
  try {
    const { rest, toc } = takeContents(md);
    const html = infoMarkdown.parse(rest, { async: false }) as string;
    return toc ? contentsNav(toc) + `<div class="info-text">${html}</div>` : html;
  } finally {
    allowRemote = () => false;
    refs = new Map();
  }
}

/** The contents block (jump.ts, `takeContents`) as a navigation landmark, one link a line. */
function contentsNav(toc: TocEntry[]): string {
  const items = toc.map((e) => `<li>${jumpLink(e.label, e.target)}</li>`).join("");
  return `<nav class="info-toc" aria-label="Contents"><span class="info-toc-title" aria-hidden="true">Contents</span><ul>${items}</ul></nav>`;
}

const MEDIA = /\.(png|jpe?g|gif|svg|webp|bmp|mp4|m4v|webm|mov|ogv)$/i;

/** The name a pasted file is saved under: its own, or for a picture copied from a screen or a
 * program (which the clipboard calls image.png), one with the time it was pasted. */
export function pastedName(name: string, type: string, now = new Date()): string {
  if (name && name !== "image.png") return name;
  const ext = type.split("/")[1]?.replace("jpeg", "jpg").replace(/[^a-z0-9].*$/, "") || "png";
  const p = (n: number) => String(n).padStart(2, "0");
  const stamp = `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())} ${p(now.getHours())}${p(now.getMinutes())}${p(now.getSeconds())}`;
  return `Pasted ${stamp}.${ext}`;
}

/** The Markdown for a pasted file at `src`: an image or video shown in place, anything else a
 * link that opens it. */
export function pastedMarkdown(name: string, src: string): string {
  const label = name.replace(/[[\]]/g, "");
  return MEDIA.test(name) ? `![${label.replace(/\.[^.]*$/, "")}](${src})` : `[${label}](${src})`;
}
