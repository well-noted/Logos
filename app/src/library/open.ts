// How the Module Library is opened, and what a visit remembers. Light on purpose: the commands, the menu,
// the start screen and the two panels import this file, not the page.
//
// `openLibrary({ kind?, module? })` is the one way in (the hub's "Browse the Module Library" links and
// "Learn more" links call it): `kind` is a category (or the hub's words behavior, environment, data, time),
// `module` a module's id (its page opens). With a model open it is a tab of the model; with none it is a page
// of its own over the start screen, with a way back to Start.

import { signal } from "@preact/signals";
import { model, openDoc } from "../state";
import { categoryFor } from "./logic";
import type { CategoryId, LibModule } from "./data";
import type { Filters } from "./logic";

export type LibRoute =
  | { v: "home" }
  | { v: "cat"; cat: CategoryId }
  | { v: "module"; id: string }
  | { v: "search"; q: string };

/** Where the library is now. One instance: the tab and the standalone page share it. */
export const libraryRoute = signal<LibRoute>({ v: "home" });
/** The filters set on each category's page, kept while the library stays open. */
export const libraryFilters = signal<Partial<Record<CategoryId, Filters>>>({});
/** True while the library is shown as a page of its own (no model open), over the start screen. */
export const libraryStandalone = signal(false);

export interface OpenLibraryOptions { kind?: string; module?: string }

export function openLibrary(opts: OpenLibraryOptions = {}): void {
  const cat = categoryFor(opts.kind);
  if (opts.module) libraryRoute.value = { v: "module", id: opts.module };
  else if (cat) libraryRoute.value = { v: "cat", cat };
  else if (libraryRoute.value.v === "search") libraryRoute.value = { v: "home" };
  if (model.value) { libraryStandalone.value = false; openDoc({ id: "library", kind: "library" }); }
  else libraryStandalone.value = true;
}
export { openLibrary as openModuleLibrary };

// ---- handing a picked module to the panels -------------------------------

/** A module chosen on its library page and waiting for the panel that adds it. */
export interface ModulePick { panel: "behavior" | "ecology"; id: string; name: string }
export const modulePick = signal<ModulePick | null>(null);

/** Opens the panel that adds a module, with the module already chosen. Nothing changes in the model until Apply there. */
export function addToModel(m: Pick<LibModule, "id" | "name" | "panel">): boolean {
  if (m.panel !== "behavior" && m.panel !== "ecology") return false;
  if (!model.value) return false;
  modulePick.value = { panel: m.panel, id: m.id, name: m.name };
  openDoc(m.panel === "behavior" ? { id: "behavior", kind: "behavior" } : { id: "ecology", kind: "ecology" });
  return true;
}
