// The Interface tab: NetLogo's toolbar, the run strip, and the model's
// widgets at their saved positions, drawn by Logos.

import { signal } from "@preact/signals";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { render as renderMarkdown } from "../info/tab";
import type { Widget } from "../ipc";
import { bindCanvas, frames } from "../view2d/frames";
import { bindOverlayCanvas } from "../map/overlays";
import { FeatureLabels } from "../map/featurelabelsview";
import { ViewCards, cardOpen } from "../view2d/cards";
import type { ViewWorld } from "../view2d/viewmouse";
import type { ViewUpdates } from "../state";
import { bindViewMouse } from "../view2d/viewmousebind";
import { Icon } from "../icons";
import { RecordButton, RecordNote } from "../experiments/recordbutton";
import {
  observePart, replaying,   applyCode, inspect, interfaceLock, model, monitors, notApplied, outline, output, pressButton, running, setSpeed, setWidgetValue, speed, stepModel,
  seedField, settings, stopModel, theme, ticks, viewUpdates, viewPopped,
} from "../state";
import { parseSeed } from "./seedlogic";
import { errorText, ipc } from "../ipc";
import { AddMenu, EditFrame, addAt, canRedo, canUndo, editMode, editWidget, guides, interfaceMenu, placing, selected, undoInterface } from "./editor";
import { TidyButton } from "./layoutactions";
import { DRAG_MIME, type Draft, UnboundButton, UnboundTray, place } from "../editor/unbound";
import type { UnboundItem } from "../ipc";
import { hit } from "./snap";
import { drawPens, penColor, plotData, plotWaitingText } from "./plots";
import { chartChanged } from "../flow/concept";
import { backgroundStyle, noteBackground } from "./background";
import { labelMismatches, mismatchText, repairText } from "./widgetlabels";
import { monitorLines, wrapProblems, wrapsOf } from "./widgetwrap";
import { COLORED, colorCss } from "./widgetcolors";
import { BackgroundMenu, currentBackground } from "./backgroundui";
import { fontsVersion, lineHeight, nameCut, textWidth } from "./measure";
import {
  type DescribedBlock, type WidgetTip, descriptionsFrom, nameLines, sliderLayout, widgetName, widgetTip, widgetVariable,
} from "./widgetlabel";
import { $t, L } from "../i18n";

/** A NetLogo color (Java ARGB integer) as CSS. */
export function noteColor(c: number | null | undefined): string | undefined {
  return c != null ? argb(c) : undefined;
}

function argb(c: number): string {
  const v = c >>> 0;
  return `rgb(${(v >> 16) & 255},${(v >> 8) & 255},${v & 255})`;
}

/** The speed slider: 50 is NetLogo's normal speed, 100 runs without pacing. */
export function speedText(v: number): string {
  if (v >= 100) return "full speed";
  if (v <= 0) return "slowest";
  if (v === 50) return "normal";
  return v < 50 ? "slower" : "faster";
}

function ticksText(t: number | null): string {
  if (t === null || t === undefined) return "";
  return Number.isInteger(t) ? String(t) : t.toFixed(2);
}

export function InterfaceTab() {
  const m = model.value;
  useEffect(() => { if (m) void loadDescriptions(m.id); }, [m?.id, chartChanged.value]);
  useEffect(() => closeTip(), [editMode.value]);
  if (!m) return null;
  const right = Math.max(600, ...m.widgets.map((w) => w.x + w.width + 40));
  const bottom = Math.max(400, ...m.widgets.map((w) => w.y + w.height + 40));
  const oldSize = m.widgets.some((w) => w.oldSize);
  const labels = labelMismatches(m.widgets);
  const wrapNotes = wrapProblems(m.code, m.widgets.filter((x) => x.data.kind === "monitor").map(widgetName));
  // The model's own background, else the Settings default; none leaves the theme's.
  const bg = backgroundStyle(currentBackground().color);
  return (
    <div class="split">
      <Toolbar />
      <RecordNote />
      {labels.length > 0 && (
        <div class="toolbar label-warning" role="alert" style="color: var(--warning); flex-wrap: wrap; gap: 8px; height: auto; padding: 6px 10px">
          <span>{mismatchText(labels)}</span>
          <button class="btn small" title={repairText(labels)}
            onClick={() => void editWidget({ op: "repairLabels" }, `Set ${labels.length} widget label${labels.length === 1 ? "" : "s"} to their variables`)}>
            {$t("interface.repair_labels")}
          </button>
          <span class="muted small">{repairText(labels)}</span>
        </div>
      )}
      {wrapNotes.length > 0 && (
        <div class="toolbar" role="note" style="color: var(--warning); flex-wrap: wrap; height: auto; padding: 6px 10px">
          {wrapNotes.map((n) => <span key={n}>{n}</span>)}
        </div>
      )}
      {oldSize && (
        <div class="toolbar" role="note" style="color: var(--warning)">
          {$t("interface.this_model_was_converted_from_an")}
        </div>
      )}
      <div class="interface-body">
        <div class="canvas-scroll" style={bg} onScroll={followTip}>
          <div class={"interface" + (editMode.value ? " editing" : "") + (placing.value ? " placing" : "")} style={{ width: right + "px", height: bottom + "px", ...bg }}
            role="region" aria-label={editMode.value ? "Model interface, editing" : "Model interface"} data-tour="interface.widgets"
            onDragOver={(e) => {
              if (e.dataTransfer?.types.includes(DRAG_MIME)) {
                e.preventDefault();
                e.dataTransfer.dropEffect = "copy";
              }
            }}
            onDrop={(e) => {
              const raw = e.dataTransfer?.getData(DRAG_MIME);
              if (!raw) return;
              e.preventDefault();
              try {
                const { item, draft } = JSON.parse(raw) as { item: UnboundItem; draft: Draft };
                void place(item, draft, pointIn(e));
              } catch { /* not a drag from the tray */ }
            }}
            onPointerDownCapture={(e) => {
              const kind = placing.value;
              if (!kind || e.button !== 0) return;
              e.preventDefault(); e.stopPropagation();
              const p = pointIn(e);
              void addAt(kind, p.x, p.y);
            }}
            onPointerDown={(e) => { if (editMode.value && e.target === e.currentTarget) selected.value = null; }}
            onContextMenu={(e) => {
              const p = pointIn(e);
              interfaceMenu(e, p.x, p.y, hit(m.widgets, p.x, p.y));
            }}
>
            {m.widgets.map((w) => <WidgetView key={m.id + "-" + w.index} w={w} />)}
            {editMode.value && m.widgets.map((w) => <EditFrame key={"e-" + m.id + "-" + w.index} w={w} />)}
            {guides.value.x.map((x) => <div class="snap-guide v" style={{ left: x + "px" }} aria-hidden="true" />)}
            {guides.value.y.map((y) => <div class="snap-guide h" style={{ top: y + "px" }} aria-hidden="true" />)}
          </div>
        </div>
        <UnboundTray />
      </div>
      <WidgetTipView />
    </div>
  );
}

/** A pointer position in the interface's own coordinates. */
function pointIn(e: MouseEvent): { x: number; y: number } {
  const el = (e.currentTarget as HTMLElement);
  const r = el.getBoundingClientRect();
  return { x: e.clientX - r.left, y: e.clientY - r.top };
}

function Toolbar() {
  const t = ticks.value;
  const view = model.value?.widgets.find((w) => w.data.kind === "view");
  const tickLabel = view?.data.kind === "view" ? view.data.tickCounterLabel || "ticks" : "ticks";
  const isRunning = !!running.value;
  return (
    <div class="toolbar iface-bar" role="toolbar" aria-label={$t("interface.interface_toolbar")}>
      <div class="group">
        <button class="btn small" aria-pressed={editMode.value} title={$t("interface.edit_the_interface_move_resize_add")}
          onClick={() => { editMode.value = !editMode.value; if (!editMode.value) selected.value = null; }}>
          <Icon name="edit" /> {editMode.value ? "Done editing" : "Edit"}
        </button>
        <AddMenu />
        <TidyButton />
        <UnboundButton />
        <BackgroundMenu />
        {editMode.value && (
          <>
            <button class="icon-btn" aria-label={$t("interface.undo_interface_change")} title={$t("interface.undo_ctrl_z")} disabled={!canUndo.value} onClick={() => undoInterface(false)}>↶</button>
            <button class="icon-btn" aria-label={$t("interface.redo_interface_change")} title={$t("interface.redo_ctrl_y")} disabled={!canRedo.value} onClick={() => undoInterface(true)}>↷</button>
            {notApplied.value && <button class="btn small primary" title={$t("interface.save_and_reload_the_model_so")} onClick={() => applyCode()}>{$t("interface.apply")}</button>}
          </>
        )}
      </div>
      {observePart.value && <>
        <span class="sep" />
        <button class="btn small primary" title={`Keep a snapshot of the view and the monitors for ${observePart.value}`}
          onClick={() => void import("../classroom/tab").then((x) => x.takeSnapshot(observePart.value!))}>{$t("interface.snapshot")}</button>
      </>}
      {replaying.value && <>
        <span class="sep" />
        <span class="replay-note muted small" role="status">{replaying.value.why === "watch" ? "Watching" : "Taking pictures of"} run {replaying.value.run} of {replaying.value.experiment}
          {replaying.value.about ? ` (${replaying.value.about})` : ""}{replaying.value.alongside ? "; the other runs go on at full speed" : ""}</span>
        <button class="btn small" onClick={() => void import("../experiments/replay").then((x) => x.stopReplay())}>{replaying.value.why === "watch" ? "Stop watching" : "Stop"}</button>
      </>}
      <span class="sep" />
      <div class="group">
        <label for="speed" class="sr-only">{$t("interface.speed")}</label>
        <input id="speed" class="speed" type="range" min={0} max={100} step={1} value={speed.value}
          data-tour="interface.speed"
          aria-valuetext={speedText(speed.value)} title={`Speed: ${speedText(speed.value)}`}
          onInput={(e) => setSpeed(Number((e.target as HTMLInputElement).value))} />
        <span class="muted tb-word speed-text">{speedText(speed.value)}</span>
      </div>
      <span class="sep" />
      <div class="group">
        <label for="vu" class="sr-only">{$t("interface.view_updates")}</label>
        <select id="vu" value={viewUpdates.value} title={$t("interface.view_updates")}
          onChange={(e) => {
            const v = (e.target as HTMLSelectElement).value as ViewUpdates;
            viewUpdates.value = v;
            const m = model.value;
            if (m) ipc.viewUpdates(m.id, v);
          }}>
          <option value="ticks">{$t("interface.on_ticks")}</option>
          <option value="iteration">{$t("interface.every_iteration")}</option>
          <option value="continuous">{$t("interface.continuous")}</option>
        </select>
      </div>
      <button class="icon-btn" title={$t("interface.pop_out_view")} aria-label={$t("interface.pop_out_view")} aria-pressed={viewPopped.value}
        onClick={() => { viewPopped.value = !viewPopped.value; }}>
        <Icon name="popout" />
      </button>
      <div class="runstrip" role="group" aria-label={$t("interface.run")}>
        <span class="ticks" data-tour="interface.ticks" aria-live="off">{tickLabel}: {ticksText(t) || "–"}</span>
        <button class="icon-btn" title={$t("interface.step_one_tick_f10")} aria-label={$t("interface.step_one_tick")} disabled={isRunning} onClick={stepModel}>
          <Icon name="step" />
        </button>
        <button class="icon-btn" title={$t("interface.pause_f6")} aria-label={$t("interface.pause")} disabled={!isRunning} onClick={stopModel}>
          <Icon name="pause" />
        </button>
        <SeedField />
        <RecordButton />
        <span role="status" class="muted tb-word run-state">{isRunning ? L("running") : L("stopped")}</span>
      </div>
    </div>
  );
}

/** The seed for the next setup press: empty for a fresh seed each time, or a whole number (the seed `random-seed` takes). */
function SeedField() {
  const entry = parseSeed(seedField.value);
  const bad = entry.kind === "invalid";
  return (
    <span class="seed-field">
      <label for="run-seed" class="muted tb-word">{$t("seed.label")}</label>
      <input id="run-seed" type="text" inputMode="numeric" autocomplete="off" spellcheck={false} value={seedField.value}
        placeholder={$t("seed.placeholder")} title={$t("seed.tip")} aria-invalid={bad} aria-describedby={bad ? "run-seed-problem" : undefined}
        onInput={(e) => { seedField.value = (e.target as HTMLInputElement).value; }} />
      {bad && <span id="run-seed-problem" role="alert" class="seed-problem">{$t(entry.problem)}</span>}
    </span>
  );
}

/** `w` showing `value` (a NetLogo literal): the value the open part of an assignment holds the
 * world at, which the model file doesn't have. */
function heldWidget(w: Widget, value: string): Widget {
  const d = w.data;
  const v = value.trim();
  if (d.kind === "slider" && Number.isFinite(Number(v))) return { ...w, data: { ...d, value: Number(v) } };
  if (d.kind === "switch") return { ...w, data: { ...d, on: v === "true" } };
  if (d.kind === "chooser") {
    const i = d.choices.findIndex((c) => c.code.trim() === v);
    return i < 0 ? w : { ...w, data: { ...d, current: i } };
  }
  if (d.kind === "input") return { ...w, data: { ...d, value: d.inputType === "number" || d.inputType === "color" ? v : v.replace(/^"|"$/g, "") } };
  return w;
}

function WidgetView({ w: own }: { w: Widget }) {
  const lock = "variable" in own.data ? interfaceLock(own.data.variable) : null;
  const w = lock ? heldWidget(own, lock.value) : own;
  // Sliders, switches, choosers and input boxes share the theme's control color, or the author's own (widgetcolors.ts).
  const valued = COLORED.includes(w.element);
  const wc = valued ? colorCss(w.color) : null;
  const style: Record<string, string> = { left: `${w.x}px`, top: `${w.y}px`, width: `${w.width}px`, height: `${w.height}px`, ...(wc ? { "--wc": wc } : {}) };
  const locked = lock !== null;
  const cls = `w${valued ? " w-value" : ""}${w.oldSize ? " old-size" : ""}${locked ? " assignment-locked" : ""}`;
  const d = w.data;
  switch (d.kind) {
    case "view": return <ViewWidget w={w} style={style} cls={cls} />;
    case "button": {
      const isRunning = running.value?.button === w.index;
      const blocked = d.disableUntilTicks && (ticks.value === null || ticks.value === undefined);
      const name = widgetName(w);
      return (
        <button class={`${cls} w-button`} style={style} aria-pressed={d.forever ? isRunning : undefined}
          data-tour={`widget:${name}`}
          disabled={blocked} title={blocked ? "Available after the ticks start (reset-ticks)" : d.source}
          aria-label={`${name}${d.forever ? ", forever button" : ""}`}
          onClick={() => pressButton(w.index)}
          accessKey={d.actionKey ?? undefined}>
          <span>{name}</span>
          {d.forever && <Icon name="forever" />}
          {d.actionKey && <span class="key" aria-hidden="true">{d.actionKey}</span>}
        </button>
      );
    }
    case "slider": return <SliderWidget w={w} style={style} cls={cls} />;
    case "switch": return <SwitchWidget w={w} style={style} cls={cls} />;
    case "chooser": return <ChooserWidget w={w} style={style} cls={cls} />;
    case "input": return <InputWidget w={w} style={style} cls={cls} />;
    case "monitor": return <MonitorWidget w={w} style={style} cls={cls} />;
    case "plot": return <PlotWidget w={w} style={style} cls={cls} />;
    case "output":
      return (
        <div class={`${cls} w-output`} style={style} role="log" aria-label={$t("interface.model_output")}>
          <pre style={{ fontSize: `${d.fontSize}px` }}>{output.value}</pre>
        </div>
      );
    case "note": {
      const fill = noteBackground(d, theme.value.dark);
      const noteStyle = { ...style, fontSize: `${d.fontSize}px`, ...(fill ? { background: fill } : {}) };
      return d.markdown
        ? <div class={`${cls} w-note w-note-md`} style={noteStyle}
            dangerouslySetInnerHTML={{ __html: renderMarkdown(d.text) }} />
        // A note keeps a color for each of NetLogo's themes; a dark theme takes the dark one.
        : <div class={`${cls} w-note`} style={{ ...noteStyle, color: noteColor(theme.value.dark ? d.textColorDark : d.textColorLight) }}>{d.text}</div>;
    }
    default:
      return <div class={`${cls} w-unknown`} style={style} title={`<${w.element}> isn't a widget NetLogo 7.0.4 reads; Logos keeps it unchanged`}>{w.element}</div>;
  }
}

type WProps = { w: Widget; style: Record<string, string>; cls: string };

// ---- the full name and description of a widget -------------

/** What the open model's Flowchart says about its interface variables. */
const descriptions = signal<Map<string, string>>(new Map());

async function loadDescriptions(id: number) {
  try {
    const v = await invoke<{ diagram: { blocks: DescribedBlock[] } }>("flow_read", { id });
    if (model.value?.id === id) descriptions.value = descriptionsFrom(v.diagram.blocks);
  } catch {
    descriptions.value = new Map();
  }
}

type Lock = { name: string; value: string; preset: string };
const shownTip = signal<{ el: HTMLElement; rect: DOMRect; tip: WidgetTip | null; cut: boolean; lock: Lock | null } | null>(null);
let showTimer: ReturnType<typeof setTimeout> | undefined;
/** The widget whose tip is about to show. */
let pending: HTMLElement | null = null;
let hideTimer: ReturnType<typeof setTimeout> | undefined;
/** The widget the pointer pressed, whose tip stays away until the pointer leaves it. */
let pressed = -1;

function openTip(w: Widget, el: HTMLElement, delay: number) {
  if (editMode.value) return;
  const tip = widgetTip(w, descriptions.value);
  // An assignment's locked setting says what the parts use, which the widget may not show.
  const lock = "variable" in w.data ? interfaceLock(w.data.variable) : null;
  if (!tip && !lock) return;
  clearTimeout(hideTimer);
  clearTimeout(showTimer);
  pending = el;
  showTimer = setTimeout(() => { pending = null; shownTip.value = { el, rect: el.getBoundingClientRect(), tip, cut: nameCut(el), lock }; }, delay);
}

function closeTip(delay = 0) {
  clearTimeout(showTimer);
  pending = null;
  clearTimeout(hideTimer);
  if (delay) hideTimer = setTimeout(() => { shownTip.value = null; }, delay);
  else shownTip.value = null;
}

/** A scroll takes a hovered widget's tip away, but a focused widget's tip moves with it: Tab
 * scrolls the widget it reaches into view. */
function followTip() {
  const focused = (el: HTMLElement | null | undefined) => !!el && el.contains(document.activeElement);
  const t = shownTip.value;
  if (t && focused(t.el)) shownTip.value = { ...t, rect: t.el.getBoundingClientRect() };
  else if (!(pending && focused(pending))) closeTip();
}

/** On a widget's element: its tip after a moment's hover, and at once on keyboard focus. */
function tipProps(w: Widget) {
  return {
    "data-widget": w.index,
    "data-tour": `widget:${widgetName(w)}`,
    onPointerEnter: (e: PointerEvent) => {
      if (e.pointerType !== "touch" && pressed !== w.index) openTip(w, e.currentTarget as HTMLElement, 400);
    },
    onPointerLeave: () => { pressed = -1; closeTip(150); },
    onPointerDown: () => { pressed = w.index; closeTip(); },
    onFocusCapture: (e: FocusEvent) => {
      if ((e.target as HTMLElement).matches(":focus-visible")) openTip(w, e.currentTarget as HTMLElement, 0);
    },
    onBlurCapture: () => closeTip(),
  };
}

/** The description a screen reader reads after the widget's name, hidden from sight. */
function Described({ w }: { w: Widget }) {
  const v = widgetVariable(w);
  const text = v ? descriptions.value.get(v) : undefined;
  return text ? <span id={`w-desc-${w.index}`} class="sr-only">{text}</span> : null;
}

function describedBy(w: Widget): string | undefined {
  const v = widgetVariable(w);
  return v && descriptions.value.has(v) ? `w-desc-${w.index}` : undefined;
}

/** The tip under (or over) the widget: its whole name, range or reporter, and description. */
function WidgetTipView() {
  const t = shownTip.value;
  useEffect(() => {
    if (!t) return;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") closeTip(); };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [t]);
  if (!t) return null;
  const left = Math.max(8, Math.min(t.rect.left, window.innerWidth - 376));
  const below = t.rect.bottom + 160 < window.innerHeight;
  const pos = below ? { left: `${left}px`, top: `${t.rect.bottom + 4}px` } : { left: `${left}px`, bottom: `${window.innerHeight - t.rect.top + 4}px` };
  // Screen readers have the name and the description on the widget itself.
  return (
    <div class="widget-tip" style={pos} aria-hidden="true"
      onPointerEnter={() => clearTimeout(hideTimer)} onPointerLeave={() => closeTip(150)}>
      {t.tip && <strong>{t.tip.name}</strong>}
      {t.tip?.detail && <div class="detail">{t.tip.detail}</div>}
      {t.tip?.description && <p>{t.tip.description}</p>}
      {t.lock && <p class="lock-tip">{$t("interface.locked_by_the_assignment_at")} <span class="mono">{t.lock.value}</span> {$t("interface.preset_preset_the_parts_experiments_use", { preset: t.lock.preset })}</p>}
      {t.cut && <div class="hint">{$t("interface.to_show_the_whole_name_edit")}</div>}
    </div>
  );
}

/** Re-measure when the widget's size, the fonts or the app's text size change. */
const measureDeps = (w: Widget) => [w.width, w.height, fontsVersion.value, settings.value.fontSize];

/**
 * How many lines a name may wrap onto, measured once it is drawn: as many as it needs and as
 * the room left by the widget's control allows (`room` gets the label).
 */
function useNameLines(label: { current: HTMLElement | null }, w: Widget, text: string, across: number, room: () => number): number {
  const [lines, setLines] = useState(1);
  useLayoutEffect(() => {
    const l = label.current;
    if (!l) return;
    const n = nameLines(room(), lineHeight(l), textWidth(l.textContent ?? text, l), across);
    if (n !== lines) setLines(n);
  }, [text, across, ...measureDeps(w)]);
  return lines;
}

const wrapped = (lines: number) => lines > 1 ? { class: "label wrap", style: { "--lines": String(lines) } } : { class: "label" };

function SwitchWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const ref = useRef<HTMLSpanElement>(null);
  const name = widgetName(w);
  const lines = useNameLines(ref, w, name, w.width - 2 - 16 - 28 - 8, () => w.height - 2 - 8);
  if (d.kind !== "switch") return null;
  return (
    <div class={`${cls} w-switch`} style={style} role="switch" tabIndex={0} aria-checked={d.on}
      aria-label={name} aria-describedby={describedBy(w)} {...tipProps(w)}
      onClick={() => setWidgetValue(w.index, { kind: "bool", value: !d.on })}
      onKeyDown={(e) => { if (e.key === " " || e.key === "Enter") { e.preventDefault(); setWidgetValue(w.index, { kind: "bool", value: !d.on }); } }}>
      <span class="track" aria-hidden="true" />
      <span ref={ref} {...wrapped(lines)}>{name}</span>
      <Described w={w} />
    </div>
  );
}

function ChooserWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const ref = useRef<HTMLLabelElement>(null);
  const select = useRef<HTMLSelectElement>(null);
  const name = widgetName(w);
  const lines = useNameLines(ref, w, name, w.width - 2 - 12, () => w.height - 2 - 6 - 2 - (select.current?.offsetHeight ?? 22));
  if (d.kind !== "chooser") return null;
  const id = `w-${w.index}`;
  return (
    <div class={`${cls} w-chooser`} style={style} {...tipProps(w)}>
      <label ref={ref} {...wrapped(lines)} for={id}>{name}</label>
      <select ref={select} id={id} value={String(d.current)} aria-describedby={describedBy(w)}
        onChange={(e) => setWidgetValue(w.index, { kind: "choice", value: Number((e.target as HTMLSelectElement).value) })}>
        {d.choices.map((c, i) => <option value={String(i)}>{c.label}</option>)}
      </select>
      <Described w={w} />
    </div>
  );
}

/** Whether a CSS color (#rgb, #rrggbb or rgb()) is dark. */
function isDark(color: string): boolean {
  const c = color.trim();
  let rgb: number[] | null = null;
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(c);
  if (hex) {
    const h = hex[1].length === 3 ? hex[1].split("").map((x) => x + x).join("") : hex[1];
    rgb = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
  } else {
    const m = /rgba?\(([^)]+)\)/.exec(c);
    if (m) rgb = m[1].split(/[ ,]+/).slice(0, 3).map(Number);
  }
  if (!rgb || rgb.some((x) => !Number.isFinite(x))) return false;
  return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2] < 110;
}

function MonitorWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const ref = useRef<HTMLSpanElement>(null);
  const name = widgetName(w);
  // The value's box keeps at least a line of its 12 px text.
  const lines = useNameLines(ref, w, name, w.width - 2 - 12, () => w.height - 2 - 6 - 2 - 18);
  // A monitor the code asks to wrap (`; @widget-wrap`, docs/widget-wrap.md) shows its text on as many lines as its height allows.
  const wrapOn = wrapsOf(model.value?.code ?? "").includes(name.toLowerCase());
  const valRef = useRef<HTMLSpanElement>(null);
  const shown = monitors.value[w.index]?.text ?? "";
  useLayoutEffect(() => {
    const el = valRef.current;
    if (!wrapOn || !el) return;
    el.style.setProperty("--vlines", String(monitorLines(el.clientHeight - 2, lineHeight(el), textWidth(shown, el), el.clientWidth - 12)));
  }, [wrapOn, shown, w.width, w.height, ...measureDeps(w)]);
  if (d.kind !== "monitor") return null;
  const v = monitors.value[w.index];
  return (
    <div class={`${cls} w-monitor`} style={style} role="group" aria-label={`Monitor ${name}`} {...tipProps(w)}>
      <span ref={ref} {...wrapped(lines)}>{name}</span>
      {/* N/A, as NetLogo shows a reporter that can't be worked out yet (before setup, say), is
          gray rather than red: it isn't an error. */}
      <span ref={valRef} class={`value${v?.error ? " na" : ""}${wrapOn ? " wrap" : ""}`} aria-live="off"
        title={v?.error ? "No value yet: the reporter can't be worked out now (before setup, or while what it reads doesn't exist)" : v?.text}>
        {v?.text ?? ""}{d.units && v ? ` ${d.units}` : ""}
      </span>
    </div>
  );
}

function SliderWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const [local, setLocal] = useState<number | null>(null);
  const [fit, setFit] = useState<{ layout: "row" | "split"; nameLines: number }>({ layout: "row", nameLines: 1 });
  const labelRef = useRef<HTMLLabelElement>(null);
  const valRef = useRef<HTMLSpanElement>(null);
  const controlRef = useRef<HTMLElement>(null);
  const slider = d.kind === "slider" ? d : null;
  const min = Number(slider?.min), max = Number(slider?.max), step = Number(slider?.step);
  const numeric = Number.isFinite(min) && Number.isFinite(max) && Number.isFinite(step) && step > 0;
  const value = local ?? slider?.value ?? 0;
  const decimals = numeric ? Math.max(0, (String(slider?.step).split(".")[1] ?? "").length) : 3;
  const units = slider?.units ? ` ${slider.units}` : "";
  const valueText = `${numeric ? Number(value).toFixed(decimals) : value}${units}`;
  // The value's widest text, so the layout doesn't change as the slider moves.
  const widest = numeric ? [min, max, value].map((n) => `${Number(n).toFixed(decimals)}${units}`).join("\n") : valueText;
  const name = widgetName(w);
  const vertical = !!slider?.vertical;
  useLayoutEffect(() => {
    const l = labelRef.current, v = valRef.current;
    if (!l || !v) return;
    const across = (vertical ? w.height : w.width) - 2 - 14, down = (vertical ? w.width : w.height) - 2 - 8;
    const next = sliderLayout({
      inner: across, height: down, name: textWidth(name, l), value: Math.max(...widest.split("\n").map((t) => textWidth(t, v))),
      line: lineHeight(l), track: Math.max(controlRef.current?.offsetHeight ?? 16, lineHeight(v)), gap: 6, lineGap: 2,
    });
    if (next.layout !== fit.layout || next.nameLines !== fit.nameLines) setFit(next);
  }, [name, widest, vertical, ...measureDeps(w)]);
  if (!slider) return null;
  // How far along the bar the value is, for the filled part of the track.
  const pct = numeric && max > min ? Math.max(0, Math.min(100, ((Number(value) - min) / (max - min)) * 100)) : 0;
  const shown = Number(value).toFixed(decimals).replace(/\.?0+$/, (m) => (decimals > 0 && m.length ? "" : m));
  const id = `w-${w.index}`;
  const inner = vertical
    ? { position: "absolute", left: "0", top: `${w.height}px`, width: `${w.height}px`, height: `${w.width}px`,
        transform: "rotate(-90deg)", transformOrigin: "0 0", padding: "4px 7px", display: "flex",
        flexDirection: "column", justifyContent: "center", gap: "2px" }
    : undefined;
  const nameEl = <label ref={labelRef} {...wrapped(fit.nameLines)} for={id}>{name}</label>;
  const valEl = <span ref={valRef} class="val" data-widest={widest} title={valueText}>{valueText}</span>;
  const control = numeric
    ? <input ref={controlRef as { current: HTMLInputElement | null }} id={id} type="range" min={min} max={max} step={step} value={value}
        aria-valuetext={`${shown}${units}`} aria-describedby={describedBy(w)}
        onInput={(e) => setLocal(Number((e.target as HTMLInputElement).value))}
        onChange={(e) => { const v = Number((e.target as HTMLInputElement).value); setLocal(null); setWidgetValue(w.index, { kind: "number", value: v }); }} />
    : <span ref={controlRef} class="muted" title={`min ${slider.min}, max ${slider.max}, step ${slider.step}`}>{$t("interface.range_set_by_reporters")}</span>;
  // NetLogo's layout when the name and the value fit on a line; otherwise the value moves
  // beside the track and the name has the line to itself.
  const body = fit.layout === "row"
    ? <><div class="row">{nameEl}{valEl}</div>{control}</>
    : <>{nameEl}<div class="row beside">{control}{valEl}</div></>;
  return (
    <div class={`${cls} w-slider`} style={{ ...style, ...(vertical ? { padding: "0" } : {}), "--pct": `${pct}%` }} {...tipProps(w)}>
      {inner ? <div style={inner}>{body}</div> : body}
      <Described w={w} />
    </div>
  );
}

function InputWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const initial = d.kind === "input" ? d.value : "";
  const [text, setText] = useState(initial);
  useEffect(() => setText(initial), [initial]);
  const ref = useRef<HTMLLabelElement>(null);
  const field = useRef<HTMLElement>(null);
  const name = widgetName(w);
  const multiline = d.kind === "input" && d.multiline;
  const lines = useNameLines(ref, w, name, w.width - 2 - 12,
    () => w.height - 2 - 6 - 2 - (multiline ? 20 : field.current?.offsetHeight ?? 22));
  if (d.kind !== "input") return null;
  const commit = () => { if (text !== d.value) setWidgetValue(w.index, { kind: "text", value: text }); };
  const id = `w-${w.index}`;
  return (
    <div class={`${cls} w-input`} style={style} {...tipProps(w)}>
      <label ref={ref} {...wrapped(lines)} for={id}>{name} <span class="muted">({d.inputType})</span></label>
      {d.multiline
        ? <textarea id={id} value={text} aria-describedby={describedBy(w)} onInput={(e) => setText((e.target as HTMLTextAreaElement).value)} onBlur={commit} />
        : <input ref={field as { current: HTMLInputElement | null }} id={id} type="text" value={text} aria-describedby={describedBy(w)}
            onInput={(e) => setText((e.target as HTMLInputElement).value)}
            onBlur={commit} onKeyDown={(e) => { if (e.key === "Enter") commit(); }} />}
      <Described w={w} />
    </div>
  );
}

function fmtAxis(v: number): string {
  return Number.isInteger(v) ? String(v) : String(Number(v.toPrecision(4)));
}

function PlotWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const ref = useRef<HTMLCanvasElement>(null);
  const data = plotData.value.get(w.display ?? "");
  useEffect(() => {
    const c = ref.current;
    if (!c || d.kind !== "plot") return;
    const r = c.getBoundingClientRect();
    c.width = Math.max(10, Math.floor(r.width));
    c.height = Math.max(10, Math.floor(r.height));
    const ctx = c.getContext("2d")!;
    const css = getComputedStyle(document.documentElement);
    const fg = css.getPropertyValue("--widget-text").trim() || "#000";
    const muted = css.getPropertyValue("--text-muted").trim() || "#666";
    ctx.clearRect(0, 0, c.width, c.height);
    const l = 30, b = 16, t = 4, rr = 6;
    const range = data ?? d;
    // Pen colors are chosen for NetLogo's white plotting area, so it stays light in every theme;
    // on a dark theme a softer white with a quiet frame, so plots aren't the brightest thing on
    // screen.
    const dark = isDark(css.getPropertyValue("--bg-panel"));
    ctx.fillStyle = dark ? "#e4e4e0" : "#ffffff";
    ctx.fillRect(l, t, c.width - l - rr, c.height - t - b);
    ctx.strokeStyle = dark ? muted : fg;
    ctx.strokeRect(l + 0.5, t + 0.5, c.width - l - rr, c.height - t - b);
    ctx.fillStyle = muted;
    ctx.font = "10px sans-serif";
    ctx.fillText(fmtAxis(range.yMax), 2, t + 9);
    ctx.fillText(fmtAxis(range.yMin), 2, c.height - b);
    ctx.fillText(fmtAxis(range.xMin), l, c.height - 4);
    const xm = fmtAxis(range.xMax);
    ctx.fillText(xm, c.width - rr - ctx.measureText(xm).width, c.height - 4);
    if (data) drawPens(ctx, data, l + 1, t + 1, c.width - rr, c.height - b);
    const waiting = plotWaitingText(data);
    if (waiting) {
      ctx.fillStyle = muted;
      ctx.textAlign = "center";
      ctx.fillText(waiting, l + (c.width - l - rr) / 2, t + (c.height - t - b) / 2, c.width - l - rr - 8);
      ctx.textAlign = "start";
    }
  }, [d, w.width, w.height, data]);
  if (d.kind !== "plot") return null;
  const name = widgetName(w);
  const described = data
    ? data.pens.filter((p) => !p.hidden).map((p) => {
      const last = p.points[p.points.length - 1];
      return last ? `${p.name} ${p.points.length} points, last ${fmtAxis(last[1])}` : `${p.name} no points`;
    }).join("; ")
    : "no data";
  const legendPens = data
    ? data.pens.filter((p) => p.inLegend).map((p) => ({ name: p.name, color: penColor(p.color) }))
    : d.pens.filter((p) => p.legend).map((p) => ({ name: p.display, color: argb(p.color) }));
  return (
    <div class={`${cls} w-plot`} data-tour={`widget:${name}`} style={style} role="img" aria-label={`Plot ${name}: ${described}.`}>
      <div class="title">{name}</div>
      <canvas ref={ref} aria-hidden="true" />
      {d.legend && legendPens.length > 0 && (
        <div class="legend" aria-hidden="true">
          {legendPens.map((p) => <span><i style={{ background: p.color }} />{p.name}</span>)}
        </div>
      )}
    </div>
  );
}

/** The last "Describe view" text, shown under the view and read by screen readers. */
export const viewDescription = signal<string | null>(null);

/** A text summary of the view: ticks, world size and how many agents of each kind. Reads
 * through workspace.observe. */
export async function describeView() {
  const m = model.value;
  const v = m?.widgets.find((w) => w.data.kind === "view");
  if (!m || !v || v.data.kind !== "view") return;
  const d = v.data;
  const breeds = outline.value
    .filter((e) => e.kind === "breed")
    .map((e) => ({ plural: e.name, link: (e.group ?? "").includes("link") }));
  const reporters = ["count turtles", "count links", ...breeds.map((b) => `count ${b.plural}`)];
  try {
    const r = await ipc.observe(m.id, reporters);
    const n = (i: number) => (r.values[i]?.ok ? r.values[i].text : "?");
    const turtleBreeds = breeds.map((b, i) => ({ ...b, n: n(i + 2) })).filter((b) => !b.link);
    const linkBreeds = breeds.map((b, i) => ({ ...b, n: n(i + 2) })).filter((b) => b.link);
    const parts = [
      `${d.tickCounterLabel || "Ticks"}: ${ticksText(ticks.value)}.`,
      `World ${d.maxPxcor - d.minPxcor + 1} by ${d.maxPycor - d.minPycor + 1} patches.`,
      `${n(0)} turtles${turtleBreeds.length ? `: ${turtleBreeds.map((b) => `${b.n} ${b.plural}`).join(", ")}` : ""}.`,
      `${n(1)} links${linkBreeds.length ? `: ${linkBreeds.map((b) => `${b.n} ${b.plural}`).join(", ")}` : ""}.`,
    ];
    viewDescription.value = parts.join(" ");
  } catch (e) {
    viewDescription.value = `Can't describe the view: ${errorText(e)}`;
  }
}

function ViewWidget({ w, style, cls }: WProps) {
  const d = w.data;
  const ref = useRef<HTMLCanvasElement>(null);
  const [hasFrame, setHasFrame] = useState(!!frames.view);
  const [tip, setTip] = useState<{ x: number; y: number; text: string } | null>(null);
  /** A patch chosen with the arrow keys, for inspecting without a mouse. */
  const [cursor, setCursor] = useState<{ x: number; y: number } | null>(null);
  // The pointer goes to the model's mouse primitives; the right button opens the view's menu (view2d/viewmousebind.tsx).
  const live = useRef({ d, cursor, index: w.index });
  live.current = { d, cursor, index: w.index };
  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const unbind = bindCanvas(c);
    const off = frames.subscribe(() => setHasFrame(true));
    const view = () => live.current.d as ViewWorld;
    const unmouse = bindViewMouse(c, () => ({ ...view(), index: live.current.index }), () => live.current.cursor);
    return () => { unbind(); off(); unmouse(); };
  }, []);
  if (d.kind !== "view") return null;
  const toPatch = (e: MouseEvent) => {
    const c = ref.current!;
    const r = c.getBoundingClientRect();
    const fx = (e.clientX - r.left) / r.width, fy = (e.clientY - r.top) / r.height;
    const x = d.minPxcor - 0.5 + fx * (d.maxPxcor - d.minPxcor + 1);
    const y = d.maxPycor + 0.5 - fy * (d.maxPycor - d.minPycor + 1);
    return { x, y };
  };
  const onMove = (e: MouseEvent) => {
    const { x, y } = toPatch(e);
    const i = frames.turtleAt(x, y, 1);
    const a = frames.agents;
    const px = Math.round(x), py = Math.round(y);
    const text = i !== null && a
      ? `turtle ${a.who[i]}  breed ${a.breed[i]}  (${a.xcor[i].toFixed(2)}, ${a.ycor[i].toFixed(2)})`
      : `patch ${px} ${py}`;
    setTip({ x: e.clientX + 12, y: e.clientY + 12, text });
  };
  const onKey = (e: KeyboardEvent) => {
    const moves: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
    if (moves[e.key]) {
      e.preventDefault();
      const step = e.shiftKey ? 10 : 1;
      const [mx, my] = moves[e.key];
      const c = cursor ?? { x: Math.round((d.minPxcor + d.maxPxcor) / 2), y: Math.round((d.minPycor + d.maxPycor) / 2) };
      const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
      setCursor({ x: clamp(c.x + mx * step, d.minPxcor, d.maxPxcor), y: clamp(c.y + my * step, d.minPycor, d.maxPycor) });
    } else if (e.key === "Enter" && cursor) {
      e.preventDefault();
      const i = frames.turtleAt(cursor.x, cursor.y, 0.5);
      const a = frames.agents;
      if (i !== null && a) inspect({ kind: "turtle", who: a.who[i] });
      else inspect({ kind: "patch", x: cursor.x, y: cursor.y });
    } else if (e.key === "d" || e.key === "D") {
      e.preventDefault();
      void describeView();
    } else if (e.key === "Escape") {
      setCursor(null);
    }
  };
  const cursorBox = cursor && (() => {
    const wx = d.maxPxcor - d.minPxcor + 1, wy = d.maxPycor - d.minPycor + 1;
    return { left: `${((cursor.x - d.minPxcor) / wx) * 100}%`, top: `${((d.maxPycor - cursor.y) / wy) * 100}%`, width: `${100 / wx}%`, height: `${100 / wy}%` };
  })();
  const counts = [...frames.countsByBreed().entries()].map(([b, n]) => `${n} ${b === 0 ? "turtles" : `of breed ${b}`}`).join(", ");
  return (
    <div class={`${cls} w-view`} data-tour="widget:view" style={style}>
      {d.showTickCounter && (
        <div class="tickbar"><span>{d.tickCounterLabel || "ticks"}: {ticksText(ticks.value)}</span></div>
      )}
      <div class="view-area">
        <canvas ref={ref} role="img" tabIndex={0}
          aria-label={`Live view, ${d.maxPxcor - d.minPxcor + 1} by ${d.maxPycor - d.minPycor + 1} patches. ${counts || "No agent data yet."} Clicks go to the model. Right-click, or press and hold, for the view's menu, where agents are inspected. The arrow keys choose a patch: Space clicks it, Enter inspects it, Shift+F10 opens the menu. D describes the view.`}
          aria-describedby="view-description"
          onMouseMove={onMove} onMouseLeave={() => setTip(null)} onKeyDown={onKey} onBlur={() => setCursor(null)} />
        <ViewOverlays />
        <ViewCards canvas={ref} d={d} />
        <FeatureLabels shape={{ w: d.maxPxcor - d.minPxcor + 1, h: d.maxPycor - d.minPycor + 1, minPxcor: d.minPxcor, maxPycor: d.maxPycor }} />
        {cursorBox && <div class="view-cursor" style={cursorBox} aria-hidden="true" />}
      </div>
      {cursor && <div class="sr-only" role="status">{$t("interface.patch_x_y", { x: cursor.x, y: cursor.y })}</div>}
      <div id="view-description" class={viewDescription.value ? "view-description" : "sr-only"} role="status">
        {viewDescription.value}
        {viewDescription.value && <button class="icon-btn" aria-label={$t("interface.close_the_description")} onClick={() => { viewDescription.value = null; }}><Icon name="close" /></button>}
      </div>
      {!hasFrame && <div class="placeholder">{$t("interface.the_view_appears_when_netlogo_has")}</div>}
      {tip && !cardOpen.value && <div class="view-tip" style={{ left: `${tip.x}px`, top: `${tip.y}px` }}>{tip.text}</div>}
    </div>
  );
}

/**
 * The model's view overlays (docs/view-overlays.md): a canvas over the view's, the same size,
 * and, when something went wrong reading or sampling them, what. The model's own interface
 * turns an overlay on and off (its `show` reporter), so there is no toggle here.
 */
function ViewOverlays() {
  const ref = useRef<HTMLCanvasElement>(null);
  const [described, setDescribed] = useState(frames.overlays?.described ?? "");
  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const unbind = bindOverlayCanvas(c, frames, () => frames.view && { width: frames.view.width, height: frames.view.height },
      () => running.value !== null, (l) => running.subscribe(l));
    const off = frames.subscribe(() => setDescribed(frames.overlays?.described ?? ""));
    return () => { unbind(); off(); };
  }, []);
  const o = described ? frames.overlays : null;
  const notes = o ? [
    ...o.overlays.flatMap((d) => d.error ? [`Overlay ${d.name} can't be drawn: ${d.error}`]
      : d.kind !== "vector" ? [`Overlay ${d.name}: ${d.kind} overlays aren't drawn yet.`] : []),
    ...o.problems.map((p) => `Code line ${p.line}: ${p.message}`),
  ] : [];
  return (
    <>
      <canvas ref={ref} class="view-overlay" aria-hidden="true" />
      {notes.length > 0 && (
        <div class="overlay-list" role="status" aria-label={$t("interface.view_overlays")}>
          {notes.map((n) => <div key={n} class="overlay-error">{n}</div>)}
        </div>
      )}
    </>
  );
}

/** The same frames in a movable panel. */
export function PopOutView() {
  const ref = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null);
  useEffect(() => { if (ref.current) return bindCanvas(ref.current); }, []);
  // Drag by the title bar. The position is kept on screen.
  const start = (e: PointerEvent) => {
    if ((e.target as HTMLElement).closest("button")) return;
    const el = box.current;
    if (!el) return;
    e.preventDefault();
    const r = el.getBoundingClientRect();
    const dx = e.clientX - r.left, dy = e.clientY - r.top;
    const head = e.currentTarget as HTMLElement;
    head.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const x = Math.min(Math.max(0, ev.clientX - dx), window.innerWidth - 80);
      const y = Math.min(Math.max(0, ev.clientY - dy), window.innerHeight - 40);
      setPos({ x, y });
    };
    const up = () => { head.removeEventListener("pointermove", move); head.removeEventListener("pointerup", up); };
    head.addEventListener("pointermove", move);
    head.addEventListener("pointerup", up);
  };
  const onKey = (e: KeyboardEvent) => {
    const el = box.current;
    if (!el) return;
    const step = e.shiftKey ? 50 : 10;
    const r = el.getBoundingClientRect();
    const moves: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (moves[e.key]) { e.preventDefault(); setPos({ x: Math.max(0, r.left + moves[e.key][0]), y: Math.max(0, r.top + moves[e.key][1]) }); }
  };
  return (
    <div class="popout" role="dialog" aria-label={$t("interface.view")} ref={box}
      style={pos ? { left: `${pos.x}px`, top: `${pos.y}px`, right: "auto", bottom: "auto" } : undefined}>
      <header onPointerDown={(e) => start(e as unknown as PointerEvent)} tabIndex={0} onKeyDown={onKey}
        title="Drag to move; arrow keys move it too" aria-label={$t("interface.move_the_view_arrow_keys")}>
        <span>View{model.value ? ` - ${model.value.name}` : ""}</span>
        <button class="icon-btn" aria-label={$t("interface.close_the_pop_out_view")} onClick={() => { viewPopped.value = false; }}><Icon name="close" /></button>
      </header>
      <div class="view-area">
        <canvas ref={ref} role="img" aria-label={$t("interface.live_view")} />
        <ViewOverlays />
      </div>
    </div>
  );
}
