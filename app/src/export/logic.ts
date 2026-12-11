// The Publish dialog's choices, kept apart from the dialog so
// they can be tested: which results are chosen at first, and what the dialog says is missing.

export type PublishForm = "comses" | "ro-crate" | "both";

export interface PastResults { experiment: string; dir: string; started?: string }

export const FORMS: { form: PublishForm; label: string; detail: string }[] = [
  { form: "comses", label: "CoMSES's layout", detail: "code, data, docs and results folders, with a checklist for uploading it to CoMSES" },
  { form: "ro-crate", label: "An RO-Crate", detail: "one description of every file and run, for Zenodo and other repositories" },
  { form: "both", label: "Both", detail: "one package of each" },
];

/** The newest results of each experiment, which the dialog chooses at first. `past` is newest
 *  first, as `results_past` gives it. */
export function firstChosen(past: readonly PastResults[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const r of past) {
    if (seen.has(r.experiment)) continue;
    seen.add(r.experiment);
    out.push(r.dir);
  }
  return out;
}

const FIELD_NAMES: Record<string, string> = {
  license: "the model's license",
  authors: "the authors",
  description: "a description",
};

/** What the description still lacks before CoMSES or Zenodo will publish it, in words. */
export function missingText(required: readonly string[]): string {
  if (required.length === 0) return "";
  const names = required.map((r) => FIELD_NAMES[r] ?? r);
  const list = names.length === 1 ? names[0] : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
  return `Still to choose before publishing: ${list}. Set them in logos.toml ([publication] and [[authors]]) and package again.`;
}

/** The package to send to Zenodo: the RO-Crate when there is one, else CoMSES's layout. */
export function zenodoPackage(packages: readonly { layout: string; dir: string }[]): string | null {
  return (packages.find((p) => p.layout === "ro-crate") ?? packages[0])?.dir ?? null;
}
