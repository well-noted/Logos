// What a walkthrough's `check:` lines read (tours.ts parses them; the card ticks them live). Only
// reading: a walkthrough can come from anyone, so a check never changes anything. A subject is an
// app fact (CHECK_FACTS) or an anchor, whose control's value or text is read off the screen, so a
// check needs no wiring in the component it looks at.

import { currentMode, isModern } from "../shell/floating";
import { activeDoc, activityView, docs, inspected, model, modelTab, notApplied, running, settingsOpen, ticks } from "../state";
import { CHECK_FACTS, checkMet, type TourCheck } from "./tours";
import { answerNow } from "./answers";
import { noteTicks, readNumeric, ticksSinceSetup } from "./fresh";

/** The first visible element with one of these anchors, outside the walkthrough's own layer. */
export function findAnchor(anchors: string[]): HTMLElement | null {
  for (const anchor of anchors) {
    for (const el of document.querySelectorAll<HTMLElement>(`[data-tour="${CSS.escape(anchor)}"]`)) {
      if (el.closest(".tour-layer")) continue;
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) return el;
    }
  }
  return null;
}

/** What a control holds: a field's value, a checkbox's on or off, else its text. */
export function valueOf(el: HTMLElement): string {
  const field = el.matches("input, select, textarea") ? el as HTMLInputElement : el.querySelector<HTMLInputElement>("input, select, textarea");
  if (field) {
    if (field.type === "checkbox" || field.type === "radio") return field.checked ? "on" : "off";
    return field.value;
  }
  return (el.textContent ?? "").replace(/\s+/g, " ").trim();
}

/** The open model's code as a walkthrough reads it: comments left out, brackets spaced, so a check
 * for `breed [ wolves wolf ]` holds however the learner spaced it. Null when no model is open. */
function codeOf(): string | null {
  const code = model.value?.code;
  if (code === undefined) return null;
  return code.split(/\r?\n/).map((l) => l.replace(/;.*$/, "")).join("\n").replace(/\[/g, " [ ").replace(/\]/g, " ] ");
}

// A new setup, seen from the tick counter, is what `ticks-since-setup` waits for.
ticks.subscribe(noteTicks);

/** What the app has now for a check's subject, or null when it isn't there. */
export function readFact(subject: string): string | null {
  if (!CHECK_FACTS.includes(subject)) {
    const el = findAnchor([subject]);
    return el ? valueOf(el) : null;
  }
  switch (subject) {
    case "engine": {
      const el = findAnchor(["status.engine"]);
      if (!el) return null;
      return /native/i.test(el.textContent ?? "") ? "native" : "netlogo";
    }
    case "tab": return model.value && activeDoc.value === "model" ? modelTab.value : null;
    case "panel": return activityView.value ?? null;
    case "mode": return isModern.value ? currentMode.value : null;
    case "ticks": return ticks.value === null ? null : String(ticks.value);
    case "running": return running.value ? "yes" : "no";
    case "model": return model.value?.name.replace(/\.nlogox?$/i, "") ?? null;
    case "doc": return docs.value.find((d) => d.id === activeDoc.value)?.kind ?? (activeDoc.value === "model" ? "model" : null);
    case "theme": return document.documentElement.style.colorScheme === "dark" ? "dark" : "light";
    case "style": return isModern.value ? "modern" : "classic";
    case "code": return codeOf();
    case "breeds": { const c = codeOf(); return c === null ? null : String((c.match(/(?<![a-z-])breed \s*\[/g) ?? []).length); }
    case "procedures": { const c = codeOf(); return c === null ? null : String((c.match(/(^|\s)(to|to-report)\s+[^\s\[]/g) ?? []).length); }
    case "comments": return model.value ? String((model.value.code.match(/;/g) ?? []).length) : null;
    // Comment lines that begin CHANGED: the learner marking what they changed (Learn ABM), whatever else the code holds.
    case "changed": return model.value ? String((model.value.code.match(/;\s*CHANGED/gi) ?? []).length) : null;
    case "answer": return answerNow.value;
    case "inspecting": return inspected.value ? "yes" : "no";
    // "yes" when the open model's code is the code applied (nothing typed since Apply).
    case "applied": return model.value ? (notApplied.value ? "no" : "yes") : null;
    case "ticks-since-setup": return ticksSinceSetup(ticks.value);
  }
  return null;
}

/** The words a drop-down shows for its choice (its value is the choice's number), or null when the
 * subject is not a drop-down. */
function choiceLabel(subject: string): string | null {
  if (CHECK_FACTS.includes(subject)) return null;
  const el = findAnchor([subject]);
  const sel = el?.matches("select") ? el as HTMLSelectElement : el?.querySelector<HTMLSelectElement>("select");
  return sel?.selectedOptions[0]?.text ?? null;
}

/** Each check's state now: met, and what the app has (for the hint's `{value}`). */
export function readChecks(checks: TourCheck[]): { met: boolean; now: string | null }[] {
  return checks.map((c) => {
    const now = readNumeric(c.op, readFact(c.subject));
    // A value that starts with @ is read off the screen too: `answer = @widget:wolves` compares what
    // the learner wrote with the monitor's number now.
    // A monitor's text is its label and its number: the number is what is compared.
    const read = c.value.startsWith("@") ? readFact(c.value.slice(1)) ?? "" : null;
    const value = read === null ? c.value : (/-?\d+(\.\d+)?\s*$/.exec(read)?.[0] ?? read).trim();
    const label = choiceLabel(c.subject);
    // A drop-down shows its choice in the hint, not the number it holds.
    return { met: checkMet({ op: c.op, value }, now, label), now: label ?? now };
  });
}

/** Which page the user is on: a change of it is when the card fades instead of gliding. */
export function pageKey(): string {
  return [activeDoc.value, modelTab.value, isModern.value ? currentMode.value : activityView.value ?? "", String(settingsOpen.value)].join("|");
}

