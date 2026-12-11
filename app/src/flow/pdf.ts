// Exporting flowcharts as one PDF: a page for each chart, the size
// of the chart, with the chart drawn as the PNG export draws it, so it looks as it does on the
// screen. The pages are pictures: lossless and at up to three times their size, but their text
// can't be selected.

/** One page: its size in points, and its picture's RGB pixels, deflated (zlib). */
export interface PdfPage { width: number; height: number; image: { w: number; h: number; data: Uint8Array } }

const enc = new TextEncoder();

/** The PDF file of the pages, titled `title`. */
export function pdfBytes(pages: PdfPage[], title: string): Uint8Array {
  const parts: Uint8Array[] = [];
  const offsets: number[] = [];
  let at = 0;
  const put = (x: string | Uint8Array) => { const b = typeof x === "string" ? enc.encode(x) : x; parts.push(b); at += b.length; };
  const obj = (n: number, body: string | (string | Uint8Array)[]) => {
    offsets[n] = at;
    put(`${n} 0 obj\n`);
    for (const p of Array.isArray(body) ? body : [body]) put(p);
    put("\nendobj\n");
  };
  // Objects: 1 the catalog, 2 the pages, 3 the document's information; then for each page its
  // page, its contents and its picture.
  const first = 4;
  const kids = pages.map((_, i) => `${first + 3 * i} 0 R`).join(" ");
  put("%PDF-1.4\n%âãÏÓ\n");
  obj(1, "<< /Type /Catalog /Pages 2 0 R >>");
  obj(2, `<< /Type /Pages /Kids [${kids}] /Count ${pages.length} >>`);
  obj(3, `<< /Title ${pdfString(title)} /Producer (Logos) >>`);
  pages.forEach((p, i) => {
    const n = first + 3 * i;
    const w = num(p.width), h = num(p.height);
    obj(n, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Resources << /XObject << /Im${i} ${n + 2} 0 R >> >> /Contents ${n + 1} 0 R >>`);
    const draw = `q ${w} 0 0 ${h} 0 0 cm /Im${i} Do Q`;
    obj(n + 1, [`<< /Length ${draw.length} >>\nstream\n`, draw, "\nendstream"]);
    obj(n + 2, [`<< /Type /XObject /Subtype /Image /Width ${p.image.w} /Height ${p.image.h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length ${p.image.data.length} >>\nstream\n`,
      p.image.data, "\nendstream"]);
  });
  const count = first + 3 * pages.length;
  const xref = at;
  put(`xref\n0 ${count}\n0000000000 65535 f \n`);
  for (let n = 1; n < count; n++) put(`${String(offsets[n]).padStart(10, "0")} 00000 n \n`);
  put(`trailer\n<< /Size ${count} /Root 1 0 R /Info 3 0 R >>\nstartxref\n${xref}\n%%EOF\n`);
  const out = new Uint8Array(at);
  let k = 0;
  for (const b of parts) { out.set(b, k); k += b.length; }
  return out;
}

const num = (x: number) => String(Math.round(x * 100) / 100);

/** Text as a PDF string: printable ASCII as it is, anything else as UTF-16 in hex. */
function pdfString(s: string): string {
  if (/^[\x20-\x7e]*$/.test(s)) return `(${s.replace(/[\\()]/g, (c) => `\\${c}`)})`;
  let hex = "FEFF";
  for (const c of s) {
    const u = c.codePointAt(0)!;
    const units = u > 0xffff ? [0xd800 + ((u - 0x10000) >> 10), 0xdc00 + ((u - 0x10000) & 0x3ff)] : [u];
    for (const v of units) hex += v.toString(16).padStart(4, "0").toUpperCase();
  }
  return `<${hex}>`;
}

/** RGBA pixels as RGB, deflated (zlib), as a PDF picture takes them. */
export async function deflatedRgb(rgba: Uint8ClampedArray | Uint8Array): Promise<Uint8Array> {
  const rgb = new Uint8Array((rgba.length / 4) * 3);
  for (let i = 0, j = 0; i < rgba.length; i += 4, j += 3) { rgb[j] = rgba[i]; rgb[j + 1] = rgba[i + 1]; rgb[j + 2] = rgba[i + 2]; }
  const stream = new Blob([rgb]).stream().pipeThrough(new CompressionStream("deflate"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** How many times its size a chart of `w` by `h` pixels is drawn: up to three times, smaller for a
 * large chart, so the picture stays within what a canvas can hold. */
export function pdfScale(w: number, h: number): number {
  return Math.max(1, Math.min(3, 8000 / Math.max(w, h), Math.sqrt(60e6 / Math.max(1, w * h))));
}

/** Bytes as base64, for the host. */
export function base64Of(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
