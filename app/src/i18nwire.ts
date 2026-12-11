// Connects the saved language setting (settings.language: "auto" or a code) to the page: the
// catalog loads, and <html lang dir> follow it, so right-to-left languages lay the window out
// from the right. Imported once by main.tsx.

import { effect } from "@preact/signals";
import { language, languageChoice, loadLanguage, locale } from "./i18n";
import { settings } from "./state";

effect(() => {
  const c = settings.value.language;
  languageChoice.value = typeof c === "string" && c ? c : "auto";
});

effect(() => {
  const code = locale.value;
  void loadLanguage(code);
  const l = language.value;
  document.documentElement.lang = l.code;
  document.documentElement.dir = l.dir;
});
