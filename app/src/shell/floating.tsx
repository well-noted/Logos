// Classic and Modern, and what floats over the window: Modern's mode row and the floating
// assistant. Every floating thing can be dragged, and stays where its user left it (in the
// app's settings, `floatingPlaces`, not per model) until they move it again or reset it.

import { computed, effect, signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import {
  activeDoc, activityView, docs, model, modelTab, saveSettings, settings, showToast, type Activity,
} from "../state";
import { usableHeight } from "../walkthrough/room";
import { clampPlace, MODES, modeOfDoc, modeView, readPlaces, STYLE_NAMES, styleOf, type InterfaceStyle, type Mode, type Place } from "../interface/style";
import { $t } from "../i18n";

export const interfaceStyle = computed(() => styleOf(settings.value.interfaceStyle));
export const isModern = computed(() => interfaceStyle.value === "modern");

/** Ctrl+Alt+L: Classic ↔ Modern, at once and with no message. */
export async function toggleInterfaceStyle() {
  const next = isModern.value ? "classic" : "modern";
  await saveSettings({ interfaceStyle: next });
  if (next === "modern") switchMode(currentMode.value, false);
  else if (model.value && activityView.value === null) activityView.value = "model";
}

// ---- Modern's modes ---------------------------------------------------------------------------

/** The mode in front: the one last chosen, followed by the document in front. */
export const currentMode = signal<Mode>("explore");
/** The mode whose entry glows for a moment after a switch. */
const flashing = signal<Mode | null>(null);
let flashTimer: ReturnType<typeof setTimeout> | undefined;

effect(() => {
  const id = activeDoc.value;
  const kind = docs.value.find((d) => d.id === id)?.kind ?? (id === "model" ? "model" : null);
  const m = modeOfDoc(kind, modelTab.value);
  if (m && m !== currentMode.peek()) currentMode.value = m;
});

// In Modern a side bar opened some other way (an assignment opens on Experiments, Ctrl+Shift+G
// opens Git) shows its mode lit.
effect(() => {
  if (!isModern.value) return;
  const side = activityView.value;
  const m = MODES.find((x) => side !== null && modeView(x.id).side === side);
  if (m && m.id !== currentMode.peek()) currentMode.value = m.id;
});

/** For walkthroughs and other callers: the mode in front, and a switch to one by name ("explore",
 * "build", "experiment", "analyze"); an unknown name does nothing. Both work in Classic too, where
 * a mode opens its side bar and tab. */
export function getMode(): Mode { return currentMode.value; }
export function setMode(name: string) {
  const m = MODES.find((x) => x.id === name.toLowerCase());
  if (m) switchMode(m.id);
}

/** Changes to `mode` at once: its side bar, its tab, and its own documents in front. */
export function switchMode(mode: Mode, flash = true) {
  const v = modeView(mode);
  currentMode.value = mode;
  activityView.value = v.side as Activity | null;
  if (model.value) {
    const own = [...docs.value].reverse().find((d) => v.docKinds.includes(d.kind));
    if (own) activeDoc.value = own.id;
    else if (v.tab || mode === "explore" || mode === "build") { activeDoc.value = "model"; if (v.tab) modelTab.value = v.tab; }
  }
  if (flash) {
    flashing.value = mode;
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => { flashing.value = null; }, 1400);
  }
}

// ---- floating places --------------------------------------------------------------------------

const places = computed(() => readPlaces(settings.value.floatingPlaces));

/** Puts every floating thing back where it starts (Settings › Appearance). */
export async function resetFloatingPlaces() {
  await saveSettings({ floatingPlaces: {} });
  showToast($t("floating.floating_tools_are_back_in_their"));
}

/** A floating thing's place and the handlers that drag it: `name` keys its saved place, `start`
 * gives its place before it has been moved. Dragging starts on the element itself, not on its
 * buttons or fields. */
export function useFloatingPlace(name: string, start: () => Place) {
  const ref = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Place | null>(null);
  const [, setSize] = useState(0);
  useEffect(() => {
    const again = () => setSize((n) => n + 1);
    window.addEventListener("resize", again);
    return () => window.removeEventListener("resize", again);
  }, []);
  const el = ref.current;
  const w = el?.offsetWidth ?? 0, h = el?.offsetHeight ?? 0;
  const at = clampPlace(drag ?? places.value[name] ?? start(), w, h, window.innerWidth, usableHeight());
  const onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button, input, select, textarea, a")) return;
    e.preventDefault();
    const dx = e.clientX - at.x, dy = e.clientY - at.y;
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    let last = at;
    const move = (ev: PointerEvent) => { last = { x: ev.clientX - dx, y: ev.clientY - dy }; setDrag(last); };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      const kept = clampPlace(last, target.offsetWidth, target.offsetHeight, window.innerWidth, usableHeight());
      setDrag(null);
      void saveSettings({ floatingPlaces: { ...places.value, [name]: kept } });
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
  };
  return { ref, style: { left: `${at.x}px`, top: `${at.y}px` }, onPointerDown, dragging: drag !== null };
}

/** Modern's modes: a small row near the top, out of the way, the current mode lit; a switch lights
 * the new one brighter for a moment. */
export function ModeRow() {
  const f = useFloatingPlace("modes", () => {
    const bar = document.querySelector(".menubar")?.getBoundingClientRect();
    return { x: Math.round((bar?.right ?? 300) + 18), y: 3 };
  });
  if (!isModern.value || !model.value) return null;
  return (
    <div class={`mode-row${f.dragging ? " dragging" : ""}`} ref={f.ref} style={f.style} role="toolbar" aria-label={$t("floating.modes")}
      onPointerDown={f.onPointerDown}>
      <span class="float-grip" title={$t("floating.drag_to_move")} aria-hidden="true" />
      {MODES.map((m) => (
        <button class={`mode${currentMode.value === m.id ? " on" : ""}${flashing.value === m.id ? " flash" : ""}`}
          data-tour={`mode.${m.id}`}
          aria-pressed={currentMode.value === m.id} title={`${m.name} (${m.key})`} onClick={() => switchMode(m.id)}>
          {m.name}
        </button>
      ))}
    </div>
  );
}

/** A small drawing of each interface, for the choice in setup and Settings: Classic's panels side
 * by side, and Modern's one wide area with its mode row and floating Ask button. */
function StylePreview({ style }: { style: InterfaceStyle }) {
  return style === "classic" ? (
    <span class="style-preview classic" aria-hidden="true">
      <span class="pv-bar" /><span class="pv-side" /><span class="pv-main"><span class="pv-doc" /><span class="pv-bottom" /></span><span class="pv-chat" />
    </span>
  ) : (
    <span class="style-preview modern" aria-hidden="true">
      <span class="pv-main"><span class="pv-modes"><span class="on" /><span /><span /><span /></span><span class="pv-doc" /><span class="pv-ask" /></span>
    </span>
  );
}

/** Classic or Modern, as two cards with a drawing and one line each. */
export function StylePicker({ value, onChange }: { value: InterfaceStyle; onChange: (s: InterfaceStyle) => void }) {
  return (
    <div>
      <div class="style-picker" role="radiogroup" aria-label={$t("floating.interface")}>
        {(["classic", "modern"] as const).map((id) => (
          <button class="style-card" role="radio" aria-checked={value === id} onClick={() => onChange(id)}>
            <StylePreview style={id} />
            <strong>{STYLE_NAMES[id].name}</strong>
            <span class="muted">{STYLE_NAMES[id].line}</span>
          </button>
        ))}
      </div>
      <p class="muted small" style="margin: 6px 0 0">{$t("floating.ctrl_alt_l_switches_between_them")}</p>
    </div>
  );
}

export { STYLE_NAMES };
