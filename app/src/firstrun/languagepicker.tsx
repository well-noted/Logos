// The language choice: Settings › Appearance and the first-run walkthrough. The names are each
// language's own, in its own script, so a person who cannot read the current language can still
// find theirs. The choice saves at once and the whole window changes.

import { LANGUAGES, $t, language, languageChoice, locale, setLanguageChoice } from "../i18n";
import { saveSettings } from "../state";

/** Says "Language" in every language Logos has, for the first screen, where the current language may be the wrong one. */
export const LANGUAGE_IN_ALL = "Language · Idioma · 语言 · اللغة · भाषा · Idioma";

export function LanguagePicker({ id, labelledBy, everyLanguage }: { id?: string; labelledBy?: string; everyLanguage?: boolean }) {
  const choice = languageChoice.value;
  const pick = (value: string) => {
    void setLanguageChoice(value).then(() => saveSettings({ language: value }));
  };
  const cur = language.value;
  return (
    <div class="lang-picker">
      <select id={id} aria-labelledby={labelledBy} aria-label={labelledBy ? undefined : everyLanguage ? LANGUAGE_IN_ALL : $t("language.language")}
        value={choice} onChange={(e) => pick((e.target as HTMLSelectElement).value)}>
        <option value="auto">{$t("language.automatic")}</option>
        {LANGUAGES.map((l) => <option value={l.code} lang={l.code} dir={l.dir}>{l.name}</option>)}
      </select>
      {locale.value !== "en" && !cur.reviewed && <p class="muted small lang-draft" role="note">{$t("language.machine_draft")}</p>}
    </div>
  );
}
