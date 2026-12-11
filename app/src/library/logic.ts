// The Module Library's pure logic: filters, facets, search, citation chips, which modules the open
// model uses. No page code here, so it is tested on its own (tests/modulelibrary.test.ts).

import type { CategoryId, Library, LibModule } from "./data";

/** A facet a category page can filter by: a title, and the value each module has for it. */
export interface Facet { key: string; title: string; value: (m: LibModule, lib: Library) => string }

const groupName = (m: LibModule, lib: Library) => lib.categories.find((c) => c.id === m.cat)?.groups.find((g) => g.id === m.group)?.name ?? "Other";

/** The filters each category offers, from fields the catalog holds (for decision modules: what it models, needs, gives). */
export function facetsFor(cat: CategoryId): Facet[] {
  switch (cat) {
    case "decisions": return [
      { key: "what", title: "What it models", value: (m) => m.tags?.what ?? "Not described" },
      { key: "inputs", title: "What it needs", value: (m) => m.tags?.inputs ?? "Not described" },
      { key: "output", title: "What it gives", value: (m) => m.tags?.output ?? "Not described" },
    ];
    case "environment": return [
      { key: "what", title: "What it models", value: (m) => m.kind ?? "Other" },
      { key: "inputs", title: "How much it asks for", value: (m) => ((m.inputs?.length ?? 0) <= 6 ? "6 inputs or fewer" : "7 inputs or more") },
      { key: "output", title: "What it gives", value: (m) => (m.output === "Change" ? "Change in the soil level" : "Soil lost over the step") },
    ];
    case "equations": return [
      { key: "what", title: "What it models", value: (m, lib) => groupName(m, lib) },
      { key: "output", title: "What it gives", value: (m) => (/^(patch set|list)/.test(m.out ?? "") ? "A set or list" : "A patch variable filled") },
    ];
    case "data": return [
      { key: "what", title: "What it gives", value: (m) => m.gives ?? "Other" },
      { key: "status", title: "Status", value: (m) => {
        const s = m.status ?? "";
        return /^Downloads|^Fetched|^Used automatically/.test(s) ? "Gets data now" : /^Planned/.test(s) ? "Planned" : "Not checked / not fetched live";
      } },
    ];
    case "time": return [];
  }
}

/** A category page's filters: a radio value per facet ("" is Any), and two checkboxes. */
export interface Filters { [facetKey: string]: string | boolean | undefined; mine?: boolean; full?: boolean }

/** The distinct values of a facet over a category's modules, in the order they first appear. */
export function facetValues(lib: Library, cat: CategoryId, f: Facet): string[] {
  return [...new Set(lib.modules.filter((m) => m.cat === cat).map((m) => f.value(m, lib)))];
}

/** Does a module pass the filters? `mine` is the set of module ids the open model uses. */
export function passes(m: LibModule, lib: Library, filters: Filters, mine: ReadonlySet<string>): boolean {
  for (const f of facetsFor(m.cat)) {
    const want = filters[f.key];
    if (typeof want === "string" && want && f.value(m, lib) !== want) return false;
  }
  if (filters.mine && !mine.has(m.id)) return false;
  if (filters.full && m.refStatus !== "full") return false;
  return true;
}

/** A category's modules that pass, grouped in the category's own order of groups. Empty groups are left out. */
export function filterCategory(lib: Library, cat: CategoryId, filters: Filters, mine: ReadonlySet<string>): { group: LibModule["group"]; name: string; note?: string; modules: LibModule[] }[] {
  const c = lib.categories.find((x) => x.id === cat);
  if (!c) return [];
  return c.groups
    .map((g) => ({ group: g.id, name: g.name, note: g.note, modules: lib.modules.filter((m) => m.cat === cat && m.group === g.id && passes(m, lib, filters, mine)) }))
    .filter((g) => g.modules.length > 0);
}

/** The text a search looks through for a module: name, purpose, description, references, method, tags. */
export function searchText(m: LibModule, lib: Library): string {
  return [m.name, m.label, m.purpose, m.useWhen, m.desc, m.ref, m.cite, m.method, m.gives, m.prim, m.kind, groupName(m, lib),
    lib.categories.find((c) => c.id === m.cat)?.name, m.tags && Object.values(m.tags).join(" ")].filter(Boolean).join(" ").toLowerCase();
}

/** The modules that match every word of a query (case does not matter); none for an empty query. */
export function searchModules(lib: Library, query: string): LibModule[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  return lib.modules.filter((m) => { const t = searchText(m, lib); return words.every((w) => t.includes(w)); });
}

/** Search results grouped by category, in the categories' order. */
export function groupByCategory(lib: Library, modules: LibModule[]): { cat: Library["categories"][number]; modules: LibModule[] }[] {
  return lib.categories.map((cat) => ({ cat, modules: modules.filter((m) => m.cat === cat.id) })).filter((g) => g.modules.length > 0);
}

/** How a module's citation shows on its card: a chip for the short citation and a warning chip when it is incomplete or missing. */
export function citeChips(m: LibModule): { cite?: string; warn?: string; title?: string } {
  if (m.refStatus === "full") return { cite: m.cite ?? undefined };
  if (m.refStatus === "partial") {
    const why = m.cat === "equations" ? "Author and year only" : m.cat === "data" ? "Only in project notes" : "Citation incomplete";
    return { cite: m.cite ?? undefined, warn: why, title: m.refNote };
  }
  return { warn: "No citation recorded", title: m.refNote };
}

/** The modules the open model uses, with the breed (or process) each is for. From the models' own settings. */
export function modulesInModel(behavior: unknown, ecology: unknown): Map<string, string> {
  const out = new Map<string, string>();
  const breeds = (behavior as { present?: boolean; settings?: { breeds?: Record<string, { paradigm?: string; topology?: string; enabled_paradigms?: string[] }> } } | null)?.settings?.breeds;
  if ((behavior as { present?: boolean } | null)?.present !== false && breeds) {
    for (const [breed, b] of Object.entries(breeds)) {
      for (const id of [b.paradigm, b.topology, ...(b.enabled_paradigms ?? [])]) if (id) out.set(id, out.has(id) ? `${out.get(id)}, ${breed}` : breed);
    }
  }
  const procs = (ecology as { present?: boolean; settings?: { processes?: Record<string, { model?: string; models?: string[] }> } } | null)?.settings?.processes;
  if ((ecology as { present?: boolean } | null)?.present !== false && procs) {
    for (const [name, p] of Object.entries(procs)) {
      for (const id of [p.model, ...(p.models ?? [])]) if (id) out.set(id, out.has(id) ? `${out.get(id)}, ${name}` : name);
    }
  }
  return out;
}

/** Plural with a count: "1 module", "2 modules". */
export const count = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;

/** A category from the words the hub and the palette use ("behavior", "behavior modules") or a category's own id. */
export function categoryFor(kind: string | undefined): CategoryId | undefined {
  switch ((kind ?? "").toLowerCase()) {
    case "decisions": case "behavior": case "behaviors": return "decisions";
    case "environment": case "environmental": case "ecology": return "environment";
    case "equations": case "equation": return "equations";
    case "data": return "data";
    case "time": return "time";
    default: return undefined;
  }
}

/** The tex for a catalog text, only while the text is the one the math was written for. */
export function texFor(live: string | undefined, saved: string | undefined, tex: string | undefined): string | undefined {
  return tex && live !== undefined && live === saved ? tex : undefined;
}

/** The three soil cases' yearly regrowth rates (ecology.rs:725-727): gamma, g_r. */
export const JANSSEN_CASES: [number, number][] = [[0, 0.05], [1, 0.0844], [2, 0.1188]];
export function janssenSeries(r0: number, use: number, gamma: number, gr: number, years = 150, C = 100): number[] {
  let R = r0;
  const out = [R];
  for (let t = 1; t <= years; t++) {
    R = R + gr * R * Math.pow(R / C, gamma) * (1 - R / C) - 0.5 * use * C / 100;
    R = Math.max(0, Math.min(C, R));
    out.push(R);
  }
  return out;
}

/** Tobler's hiking function as the catalog writes it: km/h on slope s, and seconds per 100 m. */
export const toblerSpeed = (s: number): number => 6 * Math.exp(-3.5 * Math.abs(s + 0.05));
export const toblerSeconds = (s: number): number => 0.6 * 100 * Math.exp(3.5 * Math.abs(s + 0.05));


/** The sentence for an equation with no plain NetLogo version. */
export const NO_PLAIN_VERSION = "There is no plain NetLogo version of this equation, so it cannot be added to a model's code.";

/** Where the Equation in code tab names an equation by another id than the library does. */
const EQUATION_TAB_ID: Record<string, string> = { "wind-step": "wind-erosion" };

/** What "Use in my code…" does for a library equation: the id to open the Equation in code tab with, or why it cannot. */
export function equationInCode(id: string, eqcode: Record<string, { wave: string }>): { tabId: string; reason?: undefined } | { tabId?: undefined; reason: string } {
  const q = eqcode[id];
  if (!q || (q.wave !== "1" && q.wave !== "1b")) return { reason: NO_PLAIN_VERSION };
  return { tabId: EQUATION_TAB_ID[id] ?? id };
}
