// The handout of an assignment: its parts read from the model, saved as a page or a PDF, and printed.

import { invoke } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import { addActivity, model, showToast } from "../state";
import { exportHtml } from "./mdeditor";
import { type HandoutPart, handoutHtml } from "./mdformat";
import { rangeNote, stopText, choiceText, observing, pictureText } from "./logic";
import { besideModel, presets, refreshPresets } from "./common";

/** The handout's parts, from the model's presets. */
async function handoutParts(names: string[], id: number): Promise<HandoutPart[]> {
  const out: HandoutPart[] = [];
  for (const name of names) {
    const p = presets.value.find((x) => x.name === name);
    if (!p) continue;
    const q = p.parameters[0];
    out.push({
      name: p.name,
      instructionsHtml: p.instructions.trim() ? await exportHtml(p.instructions, id) : "",
      varies: q?.name ?? "",
      values: q?.values ?? [],
      range: q ? rangeNote(p, q.name) : null,
      repetitions: p.repetitions,
      stop: stopText(p.stopTick),
      locked: p.locked,
      questions: p.questions,
      choices: (p.choices ?? []).map(choiceText),
      observe: observing(p) ? (p.snapshots ?? []).map((s) => (s.questions.length ? `${s.name}: ${s.questions.join(" ")}` : s.name)) : undefined,
      pictures: observing(p) ? undefined : (p.pictures ?? []).map(pictureText),
    });
  }
  return out;
}

/** Saves the assignment's handout as a PDF. On Windows the app writes the file itself (WebView2's
 * own PrintToPdf); elsewhere the page is printed, and the print dialog's "Save as PDF" writes it. */
export async function saveHandout(title: string, instructions: string, parts: string[], credit: string, author = "") {
  const m = model.value;
  if (!m) return;
  await refreshPresets();
  const page = handoutHtml(title, instructions.trim() ? await exportHtml(instructions, m.id) : "", await handoutParts(parts, m.id), credit, author);
  if (!(await invoke<boolean>("handout_pdf_direct"))) { printPage(page, title); return; }
  const out = await saveDialog({ defaultPath: besideModel(`${title.trim() || "assignment"} handout.pdf`), filters: [PDF_FILTER] });
  if (typeof out !== "string") return;
  try {
    await invoke("handout_pdf", { html: page, output: out });
    addActivity(`Saved the handout of ${title}`);
    showToast(`Handout saved: ${out}`);
    revealItemInDir(out).catch(() => {});
  } catch (er) { showToast(errorText(er)); }
}

export const PDF_FILTER = { name: "PDF document (*.pdf)", extensions: ["pdf"] };

export const PAGE_FILTER = { name: "Web page (*.html)", extensions: ["html"] };
/** The whole assignment with the answers in a submission, as the check unpacks it. */

export const DOCUMENT_FILE = "assignment with answers.html";

/** Saves a page the check unpacked as a PDF; where Logos can't write one, the page opens in the
 * browser, which prints it. */
export async function documentPdf(page: string, name: string) {
  if (!(await invoke<boolean>("handout_pdf_direct"))) { openPath(page).catch((e) => showToast(errorText(e))); return; }
  const out = await saveDialog({ defaultPath: page.replace(/[^\\/]*$/, `${name}.pdf`), filters: [PDF_FILTER] });
  if (typeof out !== "string") return;
  try {
    await invoke("page_pdf", { page, output: out });
    showToast(`Saved: ${out}`);
    revealItemInDir(out).catch(() => {});
  } catch (er) { showToast(errorText(er)); }
}

/** Prints `html` on its own, from a frame the app removes after. */
export function printPage(html: string, title: string) {
  const frame = document.createElement("iframe");
  frame.setAttribute("aria-hidden", "true");
  frame.title = title;
  frame.style.cssText = "position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden";
  frame.srcdoc = html;
  frame.onload = () => {
    const w = frame.contentWindow;
    if (!w) return;
    w.addEventListener("afterprint", () => setTimeout(() => frame.remove(), 500));
    w.focus();
    w.print();
  };
  document.body.appendChild(frame);
}
