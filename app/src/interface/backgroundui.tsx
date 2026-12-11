// The Interface tab's Background menu: a color for this model, which wins over the default in
// Settings (Appearance), and a way back to the default. The choice is a comment line in the
// model's code, one undo step (see background.ts).

import { Icon } from "../icons";
import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { errorText, ipc } from "../ipc";
import {
  backgroundProblems, backgroundWarning, effectiveBackground, normalizeColor,
} from "./background";
import { addActivity, model, settings, showToast, theme } from "../state";

/** Whether the Background menu is open; the Interface's context menu opens it too. */
export const backgroundOpen = signal(false);

/** The background in force for the open model, and where it comes from. */
export function currentBackground() {
  return effectiveBackground(model.value?.code ?? "", settings.value.interfaceBackground);
}

/** Sets this model's background, or with null takes its own choice off. */
export async function setModelBackground(color: string | null) {
  const m = model.value;
  if (!m) return;
  try {
    await ipc.setBackground(m.id, color);
    addActivity(color ? `Set the Interface background to ${color}` : "Cleared the Interface background");
  } catch (e) {
    showToast(`Can't change the background: ${errorText(e)}`);
  }
}

const SOURCE_TEXT = {
  model: "This model's own choice. It is kept in the model's code, so it travels with the file.",
  default: "The default from Settings, Appearance. Choose a color here to give this model its own.",
  theme: "The theme's background. Choose a color here for this model, or set a default in Settings, Appearance.",
};

/** The warning for a color against the theme in use, or null. Shared with Settings. */
export function warningFor(color: string | null): string | null {
  return backgroundWarning(backgroundProblems(color, theme.value.tokens));
}

export function BackgroundMenu() {
  const open = backgroundOpen.value;
  const root = useRef<HTMLDivElement>(null);
  const [hex, setHex] = useState("");
  const eff = currentBackground();
  useEffect(() => { setHex(eff.color ?? ""); }, [eff.color, open]);
  useEffect(() => {
    if (!open) return;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") backgroundOpen.value = false; };
    const away = (e: PointerEvent) => { if (!root.current?.contains(e.target as Node)) backgroundOpen.value = false; };
    document.addEventListener("keydown", key);
    document.addEventListener("pointerdown", away);
    return () => { document.removeEventListener("keydown", key); document.removeEventListener("pointerdown", away); };
  }, [open]);
  if (!model.value) return null;
  const warning = warningFor(eff.color);
  const commitHex = () => {
    const c = normalizeColor(hex);
    if (c && c !== eff.color) void setModelBackground(c);
    else setHex(eff.color ?? "");
  };
  return (
    <div class="menu" ref={root}>
      <button class="btn small" aria-haspopup="true" aria-expanded={open} title="Background: the color behind the widgets and the view"
        aria-label="Background" onClick={() => { backgroundOpen.value = !open; }}>
        <Icon name="swatch" />{eff.color && <span class="bg-chip" style={{ background: eff.color }} aria-hidden="true" />} <span class="tb-word">Background</span>
      </button>
      {open && (
        <div class="menu-list bg-pop" role="dialog" aria-label="Interface background">
          <p class="muted" id="bg-source">{SOURCE_TEXT[eff.source]}</p>
          <div class="bg-row">
            <label for="bg-color">Color</label>
            <input id="bg-color" type="color" value={eff.color ?? theme.value.tokens.bgPanel} aria-describedby="bg-source"
              onChange={(e) => void setModelBackground(normalizeColor((e.target as HTMLInputElement).value))} />
            <input id="bg-hex" class="bg-hex" type="text" value={hex} spellcheck={false} maxLength={7} placeholder="#rrggbb"
              aria-label="Color as #rrggbb"
              onInput={(e) => setHex((e.target as HTMLInputElement).value)} onBlur={commitHex}
              onKeyDown={(e) => { if (e.key === "Enter") commitHex(); }} />
          </div>
          {warning && <p class="bg-warning" role="status">{warning}</p>}
          <div class="actions">
            <button class="btn small" disabled={eff.source !== "model"} onClick={() => void setModelBackground(null)}>
              Use the default
            </button>
            <button class="btn small" onClick={() => { backgroundOpen.value = false; }}>Close</button>
          </div>
        </div>
      )}
    </div>
  );
}
