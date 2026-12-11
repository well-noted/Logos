// File > Export as web page and Export series as web page (crates/logos-app/src/exportpage.rs):
// the open model, or it and other models with a picker, as one HTML file that runs in a browser
// with nothing installed. A series takes its title from the page's file name. Walkthroughs found
// beside the models go along when the user says so.

import { invoke } from "@tauri-apps/api/core";
import { message, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { confirmDialog } from "../shell/dialog";
import { errorText } from "../ipc";
import { addActivity, model, showToast } from "../state";

interface ExportedPage { path: string; megabytes: number; titles: string[]; leftOut: string[] }

/** What the export says it wrote, and what it left out. */
export function exportedText(p: ExportedPage): string {
  const what = p.titles.length > 1 ? `${p.titles.length} models (${p.titles.join(", ")})` : p.titles[0];
  const size = `${p.megabytes.toFixed(1)} MB`;
  const left = p.leftOut.length ? ` Left out, as it couldn't be read: ${p.leftOut.join("; ")}.` : "";
  return `Saved ${what} as a web page: ${p.path} (${size}). It opens in a browser with nothing installed.${left}`;
}

export async function exportWebPage(series: boolean) {
  const m = model.value;
  if (!m) return;
  try {
    let others: string[] = [];
    if (series) {
      const picked = await openDialog({
        title: `The other models of the series (${m.name} comes first)`,
        multiple: true,
        filters: [{ name: "Models", extensions: ["nlogox"] }],
      });
      if (!picked) return;
      others = (Array.isArray(picked) ? picked : [picked]).filter((p) => p !== m.path);
    }
    // The walkthroughs beside the models go along if the user wants (the page runs them as Logos does).
    const found = (await invoke<(string | null)[]>("export_page_walkthroughs", { id: m.id, others })).filter((w): w is string => !!w);
    let walkthroughs = false;
    if (found.length) {
      const r = await confirmDialog({
        title: "Walkthroughs",
        message: `${found.length === 1 ? "A walkthrough is" : `${found.length} walkthroughs are`} beside ${series ? "the models" : "the model"}: ${found.join(", ")}. Put ${found.length === 1 ? "it" : "them"} in the page? The page runs ${found.length === 1 ? "it" : "them"} step by step, as Logos does.`,
        okLabel: "With walkthroughs", cancelLabel: "Without",
      });
      walkthroughs = r.ok;
    }
    const stem = m.name.replace(/\.[^.]*$/, "");
    let out = await saveDialog({
      title: series ? "Save the series as a web page (its name is the series' title)" : "Save as a web page",
      defaultPath: series ? "Model series.html" : `${stem}.html`,
      filters: [{ name: "Web pages", extensions: ["html"] }],
    });
    if (!out) return;
    if (!/\.html?$/i.test(out)) out += ".html";
    const p = await invoke<ExportedPage>("export_page", { id: m.id, others, out, series, walkthroughs });
    const text = exportedText(p);
    addActivity(text);
    showToast(text);
  } catch (e) {
    await message(errorText(e), { title: "Can't export as a web page", kind: "error" });
  }
}
