// What a learner has typed in a walkthrough step's write: box (Learn ABM), kept apart from the
// player and the card so the checks can read it (`check: answer = @widget:wolves`).

import { signal } from "@preact/signals";

/** The text in the box of the step now on the card; empty when the step has none. */
export const answerNow = signal("");

/** The key a step's answer is kept under in the settings. */
export const answerKey = (tourId: string, step: number): string => `${tourId}#${step}`;

/** How many words a text has. A written answer counts once it has a few. Chinese and Japanese put
 * no spaces between words, so text with Han or kana is counted by the language's word breaks. */
export function wordCount(text: string): number {
  const t = text.trim();
  if (!t) return 0;
  if (/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(t) && typeof Intl !== "undefined" && "Segmenter" in Intl) {
    let n = 0;
    for (const s of new Intl.Segmenter(undefined, { granularity: "word" }).segment(t)) if (s.isWordLike) n++;
    return n;
  }
  return t.split(/\s+/).length;
}

/** Words a written answer needs before the model answer can be shown: enough to be an attempt. */
export const WRITE_MIN_WORDS = 6;

/** What is typed so far in each step's box, by answerKey, kept here so a card that redraws in
 * another shape (full, compact, room) doesn't lose it. Saved to the settings when the box loses focus. */
export const drafts = signal<Record<string, string>>({});

/** The steps whose model answer the learner has asked to see. */
export const revealed = signal<Record<string, boolean>>({});
