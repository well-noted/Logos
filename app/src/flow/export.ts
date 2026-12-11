// Exporting the Flowchart as SVG, PNG or PDF, as it is shown: the
// whole diagram, not just the part in view, with its legend and the colors of the
// current theme and the chart written into each element, so the file looks the same in any
// viewer.

import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { type PdfPage, base64Of, deflatedRgb, pdfBytes, pdfScale } from "./pdf";

/** Style properties copied from the screen into the exported file. */
const PROPS = [
  "fill", "stroke", "stroke-width", "stroke-dasharray", "opacity", "font-family", "font-size",
  "font-weight", "font-style", "stroke-linecap", "stroke-linejoin",
];

/** Copies the computed styles of `live` and its descendants onto the matching elements of
 * `copy` (same tree shape), and drops the classes, which mean nothing outside Logos. */
function inline(live: Element, copy: Element) {
  const cs = getComputedStyle(live);
  const style = PROPS.map((p) => `${p}:${cs.getPropertyValue(p)}`).join(";");
  copy.setAttribute("style", style);
  copy.removeAttribute("class");
  copy.removeAttribute("tabindex");
  copy.removeAttribute("role");
  copy.removeAttribute("aria-label");
  copy.removeAttribute("aria-pressed");
  for (let i = 0; i < live.children.length; i++) inline(live.children[i], copy.children[i]);
}

/** The whole diagram as SVG text, with the legend under it when there is one. `content` is
 * the group with the blocks and edges (its own transform is the view's pan and zoom, which the
 * file doesn't keep); `legend` is the legend's group, drawn on the screen in a corner. */
export function diagramSvg(svg: SVGSVGElement, content: SVGGElement, background: string, legend?: SVGGElement | null,
  opts: { drop?: string[]; keep?: string[] } = {}): string {
  // What the file leaves out (`drop`: notes, the setup box) is out of its size too, and what it
  // keeps of the screen-only parts (`keep`: the code view's setup) stays.
  const dropped = (opts.drop ?? []).flatMap((q) => [...content.querySelectorAll<SVGElement>(q)]);
  const kept = (opts.keep ?? []).flatMap((q) => [...content.querySelectorAll<SVGElement>(q)]);
  const was = dropped.map((el) => el.style.display);
  for (const el of dropped) { el.style.display = "none"; el.setAttribute("data-export-drop", ""); }
  for (const el of kept) el.setAttribute("data-export-keep", "");
  const box = content.getBBox();
  const pad = 24, gap = 20;
  const lbox = legend ? legend.getBBox() : null;
  const legendH = lbox && lbox.height > 0 ? lbox.height + gap : 0;
  const w = Math.ceil(Math.max(box.width, lbox?.width ?? 0) + 2 * pad), h = Math.ceil(box.height + legendH + 2 * pad);
  const out = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  out.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  out.setAttribute("width", String(w));
  out.setAttribute("height", String(h));
  out.setAttribute("viewBox", `${box.x - pad} ${box.y - pad} ${w} ${h}`);
  const bg = document.createElementNS("http://www.w3.org/2000/svg", "rect");
  bg.setAttribute("x", String(box.x - pad));
  bg.setAttribute("y", String(box.y - pad));
  bg.setAttribute("width", String(w));
  bg.setAttribute("height", String(h));
  bg.setAttribute("fill", background);
  out.appendChild(bg);
  const defs = svg.querySelector("defs");
  if (defs) {
    const d = defs.cloneNode(true) as Element;
    inline(defs, d);
    out.appendChild(d);
  }
  const g = content.cloneNode(true) as SVGGElement;
  inline(content, g);
  dropped.forEach((el, i) => { el.style.display = was[i]; el.removeAttribute("data-export-drop"); });
  for (const el of kept) el.removeAttribute("data-export-keep");
  g.removeAttribute("transform");
  // Handles and the wider lines that make edges easy to click are for the screen only.
  for (const el of g.querySelectorAll("[data-export-drop]")) el.remove();
  for (const el of g.querySelectorAll("[data-screen-only]")) if (!el.closest("[data-export-keep]")) el.remove();
  for (const el of g.querySelectorAll("[data-export-keep]")) el.removeAttribute("data-export-keep");
  out.appendChild(g);
  if (legend && legendH > 0) {
    const l = legend.cloneNode(true) as SVGGElement;
    inline(legend, l);
    l.setAttribute("transform", `translate(${box.x} ${box.y + box.height + gap})`);
    out.appendChild(l);
  }
  return `<?xml version="1.0" encoding="UTF-8"?>\n${new XMLSerializer().serializeToString(out)}\n`;
}

/** The SVG as an image, loaded. */
async function loaded(svgText: string): Promise<HTMLImageElement> {
  const img = new Image();
  const url = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgText)}`;
  await new Promise<void>((resolve, reject) => {
    img.onload = () => resolve();
    img.onerror = () => reject(new Error("the diagram couldn't be drawn as an image"));
    img.src = url;
  });
  return img;
}

/** The SVG drawn at twice its size, as PNG data in base64. */
async function pngBase64(svgText: string): Promise<string> {
  const img = await loaded(svgText);
  const scale = 2;
  const canvas = document.createElement("canvas");
  canvas.width = img.width * scale;
  canvas.height = img.height * scale;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("no canvas");
  ctx.scale(scale, scale);
  ctx.drawImage(img, 0, 0);
  return canvas.toDataURL("image/png").replace(/^data:image\/png;base64,/, "");
}

/** The SVG as a PDF page its size (96 pixels to the inch), drawn as a picture. */
async function pdfPage(svgText: string): Promise<PdfPage> {
  const img = await loaded(svgText);
  const scale = pdfScale(img.width, img.height);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(img.width * scale);
  canvas.height = Math.round(img.height * scale);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("no canvas");
  ctx.scale(scale, scale);
  ctx.drawImage(img, 0, 0);
  const px = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
  return { width: img.width * 0.75, height: img.height * 0.75, image: { w: canvas.width, h: canvas.height, data: await deflatedRgb(px) } };
}

/** Asks where to save, then writes the charts as one PDF, a page each. False when the user
 * cancelled. */
export async function exportPdf(svgTexts: string[], baseName: string, title: string): Promise<boolean> {
  const path = await saveDialog({
    defaultPath: `${baseName}.pdf`,
    filters: [{ name: "PDF document", extensions: ["pdf"] }],
  });
  if (!path) return false;
  const pages: PdfPage[] = [];
  for (const t of svgTexts) pages.push(await pdfPage(t));
  await invoke("flow_export", { path, pdf: base64Of(pdfBytes(pages, title)) });
  return true;
}

/** Asks where to save, then writes the diagram. False when the user cancelled. */
export async function exportDiagram(kind: "svg" | "png", svgText: string, baseName: string): Promise<boolean> {
  const path = await saveDialog({
    defaultPath: `${baseName} flowchart.${kind}`,
    filters: [{ name: kind === "svg" ? "SVG image" : "PNG image", extensions: [kind] }],
  });
  if (!path) return false;
  if (kind === "svg") await invoke("flow_export", { path, svg: svgText });
  else await invoke("flow_export", { path, png: await pngBase64(svgText) });
  return true;
}
