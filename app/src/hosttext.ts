// Translations of English text that comes from the host (the Rust capability layer), which has no
// languages of its own (docs/i18n.md, "Text from the host"). The catalog holds the host's exact
// English under a prefix, and a host string is looked up by that English: a string the catalog
// does not know (an extension's analysis, a summary built from parameters, a host string changed
// since the catalog was written) is shown as the host sent it. The Rust test
// `crates/logos-capabilities/tests/i18n_catalogs.rs` fails when the catalog and the host drift.
//
// Prefixes:
//   analysiscat.   the analysis catalog of the Add an analysis dialog (titles, purposes, settings,
//                  disciplines; the kind ids and the saved discipline stay English)
//   capsummary.    a capability's summary on tool cards, approval cards and Activity
//                  (the capability's id, such as fire_spread.apply, is never translated)
//   ews.           the resilience indicators' labels, descriptions and expected change near a
//                  transition, keyed by the indicator id (sd, ar1, skew-abs ...); formulas stay as they are

import { $t, type Key } from "./i18n";
import en from "./i18n/en.json";

const byPrefix = new Map<string, Map<string, Key>>();

function index(prefix: string): Map<string, Key> {
  let m = byPrefix.get(prefix);
  if (!m) {
    m = new Map();
    for (const [k, v] of Object.entries(en as Record<string, string>)) {
      if (k.startsWith(prefix) && !m.has(v)) m.set(v, k as Key);
    }
    byPrefix.set(prefix, m);
  }
  return m;
}

/** The host's English `text` in the reader's language, when the catalog has it under `prefix`. */
export function hostText(prefix: "analysiscat." | "capsummary.", text: string): string;
export function hostText(prefix: string, text: string): string {
  const key = index(prefix).get(text);
  return key ? $t(key) : text;
}

/** An analysis catalog string (title, purpose, setting label, discipline) for display. */
export const analysisText = (text: string): string => hostText("analysiscat.", text);

/** A capability's summary for display; summaries built from parameters stay as the host wrote them. */
export const summaryText = (text: string): string => hostText("capsummary.", text);

/** A resilience indicator's label, description or expected change, by its id; English when unknown. */
export function ewsText(id: string, field: "label" | "description" | "expected", english: string): string {
  const key = `ews.${id}.${field}`;
  return key in en && (en as Record<string, string>)[key] === english ? $t(key as Key) : english;
}
