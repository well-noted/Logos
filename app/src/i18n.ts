// Interface translation (docs/i18n.md). English is the source and the fallback: every key lives in
// i18n/en.json, whose values are the exact English text the screens always showed. Another language
// is a catalog of the same keys; a key it lacks shows the English. Never translated: NetLogo words,
// model code, engine messages (docs/i18n.md, "What is never translated").
//
// t("key", { n: 3 }) reads the `locale` signal, so a component that calls it draws again when the
// language changes. Messages hold {name} and ICU-style plural and select:
//   "{n, plural, one {# run} other {# runs}}"   "{who, select, a {...} other {...}}"
// Numbers are written as plain digits (no grouping), as the English screens always did; number() groups.
// Braces are reserved for placeholders; no message holds a literal one.

import { computed, signal } from "@preact/signals";
import en from "./i18n/en.json";

export type Key = keyof typeof en;
export type Params = Record<string, string | number>;
type Catalog = Record<string, string>;

export interface Language {
  code: string;
  /** The language's own name, shown in its own script in the picker. */
  name: string;
  dir: "ltr" | "rtl";
  /** Whether a native speaker has reviewed the catalog. Every non-English catalog starts as a machine draft. */
  reviewed: boolean;
  /** The BCP 47 tag Intl uses; digits stay Western so numbers read the same as the engine's. */
  intl: string;
}

export const LANGUAGES: Language[] = [
  { code: "en", name: "English", dir: "ltr", reviewed: true, intl: "en" },
  { code: "es", name: "Español", dir: "ltr", reviewed: false, intl: "es" },
  { code: "zh-Hans", name: "简体中文", dir: "ltr", reviewed: false, intl: "zh-Hans" },
  { code: "ar", name: "العربية", dir: "rtl", reviewed: false, intl: "ar-u-nu-latn" },
  { code: "hi", name: "हिन्दी", dir: "ltr", reviewed: false, intl: "hi-u-nu-latn" },
  { code: "pt-BR", name: "Português (Brasil)", dir: "ltr", reviewed: false, intl: "pt-BR" },
  { code: "ru", name: "Русский", dir: "ltr", reviewed: false, intl: "ru" },
  { code: "de", name: "Deutsch", dir: "ltr", reviewed: false, intl: "de" },
  { code: "sw", name: "Kiswahili", dir: "ltr", reviewed: false, intl: "sw" },
  { code: "ko", name: "한국어", dir: "ltr", reviewed: false, intl: "ko" },
];

const loaders: Record<string, () => Promise<{ default: Catalog }>> = {
  es: () => import("./i18n/es.json"),
  "zh-Hans": () => import("./i18n/zh-Hans.json"),
  ar: () => import("./i18n/ar.json"),
  hi: () => import("./i18n/hi.json"),
  "pt-BR": () => import("./i18n/pt-BR.json"),
  ru: () => import("./i18n/ru.json"),
  ko: () => import("./i18n/ko.json"),
  de: () => import("./i18n/de.json"),
  sw: () => import("./i18n/sw.json"),
};

/** The saved choice: "auto" (follow the system) or a language code. */
export const languageChoice = signal<string>("auto");
const loaded = signal<Record<string, Catalog>>({});

/** The language code to use for a saved choice and the system's languages. */
export function resolveLanguage(choice: string | undefined, system: readonly string[]): string {
  if (choice && choice !== "auto") return LANGUAGES.some((l) => l.code === choice) ? choice : "en";
  for (const tag of system) {
    const l = tag.toLowerCase();
    const hit = LANGUAGES.find((x) => x.code !== "en" && (l === x.code.toLowerCase()
      || l.split("-")[0] === x.code.toLowerCase().split("-")[0]
      && (x.code !== "zh-Hans" || !/^zh-(hant|tw|hk|mo)/.test(l))));
    if (hit) return hit.code;
    if (l.split("-")[0] === "en") return "en";
  }
  return "en";
}

export const locale = computed(() => {
  const sys = typeof navigator !== "undefined" ? (navigator.languages?.length ? navigator.languages : [navigator.language]) : [];
  return resolveLanguage(languageChoice.value, sys.filter(Boolean));
});

export const language = computed(() => LANGUAGES.find((l) => l.code === locale.value) ?? LANGUAGES[0]);

/** Loads a language's catalog (English is always in). */
export async function loadLanguage(code: string): Promise<void> {
  const load = loaders[code];
  if (!load || loaded.value[code]) return;
  try { loaded.value = { ...loaded.value, [code]: (await load()).default }; } catch { /* English stays */ }
}

/** Sets the language choice and loads what it needs. */
export async function setLanguageChoice(choice: string | undefined): Promise<void> {
  languageChoice.value = choice || "auto";
  await loadLanguage(locale.value);
}

/** Registers a catalog directly (tests, previews). */
export function registerCatalog(code: string, catalog: Catalog) { loaded.value = { ...loaded.value, [code]: catalog }; }

/** A message by a key built at run time (a setting's id, say), else the given English. */
export function tOr(key: string, english: string, params?: Params): string {
  const code = locale.value;
  const msg = (code === "en" ? undefined : loaded.value[code]?.[key]) ?? english;
  return msg.includes("{") ? format(msg, params ?? {}, code) : msg;
}

/** A short label kept in a data table (an activity, a tab), by its English text: key `lbl.<English>`. */
export const L = (english: string): string => tOr(`lbl.${english}`, english);

export function t(key: Key, params?: Params): string {
  const code = locale.value;
  const msg = (code === "en" ? undefined : loaded.value[code]?.[key]) ?? (en as Catalog)[key] ?? key;
  return params || msg.includes("{") ? format(msg, params ?? {}, code) : msg;
}

// ---- message format ----------------------------------------------------------------------------

/** Formats a message: {name}, {n, plural, one {..} other {..}} with # for the number, {x, select, ..}. */
export function format(msg: string, params: Params, code: string): string {
  let out = "";
  for (let i = 0; i < msg.length;) {
    const c = msg[i];
    if (c !== "{") { out += c; i++; continue; }
    const end = matchBrace(msg, i);
    if (end < 0) { out += msg.slice(i); break; }
    out += expr(msg.slice(i + 1, end), params, code);
    i = end + 1;
  }
  return out;
}

function matchBrace(s: string, open: number): number {
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    if (s[i] === "{") depth++;
    else if (s[i] === "}" && --depth === 0) return i;
  }
  return -1;
}

function expr(body: string, params: Params, code: string): string {
  const comma = body.indexOf(",");
  if (comma < 0) {
    const v = params[body.trim()];
    return v === undefined ? `{${body}}` : String(v);
  }
  const name = body.slice(0, comma).trim();
  const rest = body.slice(comma + 1);
  const comma2 = rest.indexOf(",");
  const kind = rest.slice(0, comma2).trim();
  const branches = parseBranches(rest.slice(comma2 + 1));
  const v = params[name];
  let pick: string | undefined;
  if (kind === "plural") {
    const n = Number(v);
    pick = branches[`=${n}`] ?? branches[new Intl.PluralRules(intlTag(code)).select(n)] ?? branches.other;
    return format((pick ?? "").replace(/#/g, String(v)), params, code);
  }
  pick = branches[String(v)] ?? branches.other;
  return format(pick ?? "", params, code);
}

/** The branches of a plural or select: `one {..} other {..}` → { one, other }. */
export function parseBranches(s: string): Record<string, string> {
  const out: Record<string, string> = {};
  let i = 0;
  while (i < s.length) {
    while (i < s.length && /\s/.test(s[i])) i++;
    const start = i;
    while (i < s.length && !/[\s{]/.test(s[i])) i++;
    const label = s.slice(start, i);
    while (i < s.length && /\s/.test(s[i])) i++;
    if (s[i] !== "{") break;
    const end = matchBrace(s, i);
    if (end < 0) break;
    if (label) out[label] = s.slice(i + 1, end);
    i = end + 1;
  }
  return out;
}

/** The placeholder names a message uses, including those inside plural and select branches. */
export function placeholders(msg: string): string[] {
  const names = new Set<string>();
  const walk = (s: string) => {
    for (let i = 0; i < s.length;) {
      if (s[i] !== "{") { i++; continue; }
      const end = matchBrace(s, i);
      if (end < 0) { names.add("<unbalanced>"); return; }
      const body = s.slice(i + 1, end);
      const comma = body.indexOf(",");
      if (comma < 0) names.add(body.trim());
      else {
        names.add(body.slice(0, comma).trim());
        const rest = body.slice(comma + 1);
        const c2 = rest.indexOf(",");
        const branches = parseBranches(rest.slice(c2 + 1));
        for (const b of Object.values(branches)) walk(b);
      }
      i = end + 1;
    }
  };
  walk(msg);
  return [...names].sort();
}

// ---- numbers and dates -------------------------------------------------------------------------

function intlTag(code: string): string { return LANGUAGES.find((l) => l.code === code)?.intl ?? "en"; }

export function number(n: number, code: string = locale.value, opts?: Intl.NumberFormatOptions): string {
  return new Intl.NumberFormat(intlTag(code), opts).format(n);
}

export function date(d: Date | number, opts: Intl.DateTimeFormatOptions = { dateStyle: "medium" }): string {
  return new Intl.DateTimeFormat(intlTag(locale.value), opts).format(d);
}
export const $t = t;
