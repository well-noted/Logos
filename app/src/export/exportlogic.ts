// The words of Export to NetLogo... and Model > Add continuous time. Kept apart from the
// commands so they can be tested without the app.

export interface ExportPreview {
  summary: string;
  translated: string[];
  carried: string[];
  disabled: string[];
  files: string[];
  /** "not compiled", or what NetLogo said when it compiled the export. */
  compile: string;
  compileErrors: string[];
  suggested: string;
}

/** What opening an exported model in Logos would restore. */
export interface ImportPreview {
  features: string[];
  notes: string[];
  files: { name: string; state: "absent" | "same" | "kept" | "updated" }[];
}

export interface ExportTarget { path: string; conflict: boolean }

export interface TimeAdded { fileWritten: boolean; includeAdded: boolean }

/** The report shown before the person chooses where the export goes. */
export function reportText(p: ExportPreview): string {
  const lines = [p.summary];
  if (p.translated.length) lines.push("", "Translated into NetLogo code:", ...p.translated.map((t) => `• ${t}`));
  if (p.carried?.length) lines.push("", "Carried for Logos:", ...p.carried.map((t) => `• ${t}`));
  if (p.disabled.length) lines.push("", "Disabled, because NetLogo cannot run it:", ...p.disabled.map((t) => `• ${t}`));
  if (p.files.length) lines.push("", `Saved beside the model: ${p.files.join(", ")}.`);
  if (p.compile) lines.push("", `NetLogo: ${p.compile}`, ...(p.compileErrors ?? []).map((e) => `• ${e}`));
  return lines.join("\n");
}

/** The question asked when a model exported from Logos is opened; null when there is nothing to restore. */
export function restoreText(p: ImportPreview | null): string | null {
  if (!p || !p.notes.length) return null;
  const head = p.features.length
    ? "This model was exported to NetLogo from Logos. Restore its Logos features?"
    : "This model holds code an export to NetLogo disabled. Put it back?";
  return [head, "", ...p.notes.map((n) => `• ${n}`)].join("\n");
}

export function restoredText(written: string[]): string {
  return written.length ? `Restored the Logos features (${written.length === 1 ? "1 file" : `${written.length} files`} written)` : "Restored the Logos features";
}

/** The files the export would replace with other content. */
export function conflictText(targets: ExportTarget[]): string | null {
  const clash = targets.filter((t) => t.conflict).map((t) => t.path);
  return clash.length ? `These files exist with other content and would be replaced:\n${clash.join("\n")}` : null;
}

export function exportedText(written: string[]): string {
  const [model, ...rest] = written;
  return rest.length ? `Exported ${model} with ${rest.length === 1 ? "1 more file" : `${rest.length} more files`}` : `Exported ${model}`;
}

export function timeAddedText(r: TimeAdded): string {
  if (!r.includeAdded && !r.fileWritten) return "The model has continuous time already";
  if (!r.includeAdded) return "Wrote logos-time.nls beside the model; the model already included it";
  return r.fileWritten ? "Added continuous time: logos-time.nls written and included" : "Included logos-time.nls (the file beside the model was kept)";
}
