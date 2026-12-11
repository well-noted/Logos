// An open model's Interface on a phone: its buttons, settings, monitors, plots, output and
// notes, one under another in reading order. The layout isn't editable here.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Widget, WidgetData } from "../ipc";
import { drawPens, penColor, type PlotData } from "../interface/plots";
import { render as markdown } from "../info/markdown";
import { normalizeColor, textOn } from "../interface/background";
import { colorCss } from "../interface/widgetcolors";
import { act, type Shown } from "./state";
import { LiveView } from "./view";

type Of<K extends WidgetData["kind"]> = Widget & { data: Extract<WidgetData, { kind: K }> };

const byPlace = (a: Widget, b: Widget) => a.y - b.y || a.x - b.x;

function label(w: Widget): string {
  const d = (w.label ?? w.display)?.trim();
  if (d) return d;
  const data = w.data as { variable?: string; source?: string };
  return data.variable || data.source?.split("\n")[0].trim() || "";
}

function number(text: string): number | null {
  const n = Number(text.trim());
  return text.trim() !== "" && Number.isFinite(n) ? n : null;
}

/** The speed slider's words, as the desktop's Interface says them (`speedText` there). */
function speedText(v: number): string {
  if (v >= 100) return "full speed";
  if (v <= 0) return "slowest";
  if (v === 50) return "normal";
  return v < 50 ? "slower" : "faster";
}

function format(n: number | null): string {
  if (n === null) return "";
  return Number.isInteger(n) ? String(n) : String(Math.round(n * 1e6) / 1e6);
}

export function InterfaceView({ s, canRun }: { s: Shown; canRun: boolean }) {
  const ws = [...s.model.widgets].sort(byPlace);
  const of = <K extends WidgetData["kind"]>(...kinds: K[]) => ws.filter((w): w is Of<K> => (kinds as string[]).includes(w.data.kind));
  const buttons = of("button");
  const settings = of("slider", "switch", "chooser", "input");
  const monitors = of("monitor");
  const plots = of("plot");
  const outputs = of("output");
  const notes = of("note").filter((w) => w.data.text.trim());
  const hasView = ws.some((w) => w.data.kind === "view");
  const hasForever = buttons.some((b) => b.data.forever && b.data.agentKind === "Observer");
  const m = s.model;
  // The model's background, as on the desktop, behind the plain text and between the cards;
  // the cards, buttons and monitors keep their own fills.
  const bg = normalizeColor(m.background);
  const bgStyle = bg ? { "--ifbg": bg, "--bare": textOn(bg), background: bg } : undefined;

  return (
    <div class={bg ? "stack ifbg" : "stack"} style={bgStyle}>
      <section class="runbar" aria-label="Run">
        <div class="runstate">
          <span class={m.running ? "dot on" : "dot"} aria-hidden="true" />
          <span>{m.running ? "Running" : "Stopped"}</span>
          {m.ticks !== null && <span class="muted"> · ticks {format(m.ticks)}</span>}
          {m.dirty && <span class="muted"> · unsaved</span>}
        </div>
        {canRun && (m.running
          ? <button class="small" onClick={() => void act({ action: "stop" })}>Stop</button>
          : hasForever && <button class="small" onClick={() => void act({ action: "step" })}>Step</button>)}
      </section>
      <Speed value={m.speed ?? 100} disabled={!canRun} />
      {s.error && <p class="err" role="alert">{s.error}</p>}
      {!canRun && <p class="muted small">This phone may only view. Choose View and run for it in Logos: Settings, Mobile companion.</p>}

      {hasView && <LiveView id={m.id} />}

      {buttons.length > 0 && (
        <section aria-label="Buttons" class="buttons">
          {buttons.map((b) => {
            const active = m.running && m.button === b.index;
            return (
              <button key={b.index} class={active ? "primary active" : "primary"} disabled={!canRun}
                aria-pressed={b.data.forever ? active : undefined}
                onClick={() => void act({ action: "press", index: b.index })}>
                {label(b)}{b.data.forever && <span class="forever" aria-label="forever"> ↻</span>}
              </button>
            );
          })}
        </section>
      )}

      {settings.length > 0 && (
        <section class="card list" aria-label="Settings">
          {settings.map((w) => <Setting key={w.index} w={w} disabled={!canRun} />)}
        </section>
      )}

      {monitors.length > 0 && (
        <section class="monitors" aria-label="Monitors">
          {monitors.map((w) => {
            const v = s.monitors.get(w.index);
            return (
              <div key={w.index} class="monitor">
                <div class="muted small">{label(w)}</div>
                <div class={v?.error ? "value err" : "value"}>{v?.text ?? "–"}{w.data.units ? ` ${w.data.units}` : ""}</div>
              </div>
            );
          })}
        </section>
      )}

      {plots.map((w) => <Plot key={w.index} w={w} data={s.plots.get(w.display ?? "")} />)}

      {outputs.length > 0 && (
        <section class="card" aria-label="Output">
          <div class="muted small">Output</div>
          <pre class="output">{s.output || " "}</pre>
        </section>
      )}

      {notes.map((w) => (
        w.data.markdown
          ? <div key={w.index} class="note" dangerouslySetInnerHTML={{ __html: markdown(w.data.text) }} />
          : <p key={w.index} class="note">{w.data.text}</p>
      ))}
    </div>
  );
}

function Speed({ value, disabled }: { value: number; disabled: boolean }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  return (
    <label class="setting slider speed">
      <span class="row"><span>Speed</span><span class="value muted">{speedText(v)}</span></span>
      <input type="range" min={0} max={100} step={1} value={v} disabled={disabled} aria-valuetext={speedText(v)}
        onInput={(e) => setV(Number((e.target as HTMLInputElement).value))}
        onChange={(e) => void act({ action: "speed", value: Number((e.target as HTMLInputElement).value) })} />
    </label>
  );
}

function Setting({ w, disabled }: { w: Of<"slider" | "switch" | "chooser" | "input">; disabled: boolean }) {
  const set = (value: { kind: string; value: unknown }) => void act({ action: "set", index: w.index, value });
  const d = w.data;
  if (d.kind === "switch") {
    return (
      <label class="setting switch">
        <span>{label(w)}</span>
        <input type="checkbox" role="switch" checked={d.on} disabled={disabled}
          onChange={(e) => set({ kind: "bool", value: (e.target as HTMLInputElement).checked })} />
      </label>
    );
  }
  if (d.kind === "chooser") {
    return (
      <label class="setting">
        <span>{label(w)}</span>
        <select value={String(d.current)} disabled={disabled}
          onChange={(e) => set({ kind: "choice", value: Number((e.target as HTMLSelectElement).value) })}>
          {d.choices.map((c, i) => <option key={i} value={String(i)}>{c.label}</option>)}
        </select>
      </label>
    );
  }
  if (d.kind === "slider") return <Slider w={w as Of<"slider">} disabled={disabled} set={set} />;
  return <Input w={w as Of<"input">} disabled={disabled} set={set} />;
}

function Slider({ w, disabled, set }: { w: Of<"slider">; disabled: boolean; set: (v: { kind: string; value: unknown }) => void }) {
  const d = w.data;
  const [value, setValue] = useState(d.value);
  useEffect(() => setValue(d.value), [d.value]);
  const min = number(d.min), max = number(d.max), step = number(d.step);
  const units = d.units ? ` ${d.units}` : "";
  const color = colorCss(w.color);
  // A slider whose bounds are reporters (`max-count`) can't be drawn here; its value is typed.
  if (min === null || max === null) {
    return <Input w={{ ...w, data: { kind: "input", variable: d.variable, inputType: "number", value: String(d.value), multiline: false } } as Of<"input">}
      disabled={disabled} set={(v) => set({ kind: "number", value: Number(v.value) })} />;
  }
  return (
    <label class="setting slider">
      <span class="row"><span>{label(w)}</span><span class="value">{format(value)}{units}</span></span>
      <input type="range" style={color ? { "--wc": color } : undefined} min={min} max={max} step={step ?? "any"} value={value} disabled={disabled}
        onInput={(e) => setValue(Number((e.target as HTMLInputElement).value))}
        onChange={(e) => set({ kind: "number", value: Number((e.target as HTMLInputElement).value) })} />
    </label>
  );
}

function Input({ w, disabled, set }: { w: Of<"input">; disabled: boolean; set: (v: { kind: string; value: unknown }) => void }) {
  const d = w.data;
  const [text, setText] = useState(d.value);
  useEffect(() => setText(d.value), [d.value]);
  const numeric = d.inputType === "number" || d.inputType === "color";
  const send = () => { if (text !== d.value) set({ kind: "text", value: text }); };
  return (
    <label class="setting">
      <span>{label(w)}</span>
      {d.multiline
        ? <textarea rows={3} value={text} disabled={disabled} onInput={(e) => setText((e.target as HTMLTextAreaElement).value)} onBlur={send} />
        : <input type="text" inputMode={numeric ? "decimal" : "text"} value={text} disabled={disabled} enterKeyHint="done"
            onInput={(e) => setText((e.target as HTMLInputElement).value)} onBlur={send}
            onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />}
    </label>
  );
}

function Plot({ w, data }: { w: Of<"plot">; data: PlotData | undefined }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const draw = () => {
      const ratio = window.devicePixelRatio || 1;
      const width = c.clientWidth, height = c.clientHeight;
      c.width = Math.round(width * ratio);
      c.height = Math.round(height * ratio);
      const ctx = c.getContext("2d");
      if (!ctx) return;
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      const css = getComputedStyle(c);
      ctx.clearRect(0, 0, width, height);
      const left = 44, right = width - 8, top = 8, bottom = height - 20;
      ctx.strokeStyle = css.getPropertyValue("--border");
      ctx.strokeRect(left + 0.5, top + 0.5, right - left, bottom - top);
      if (!data) return;
      ctx.fillStyle = css.getPropertyValue("--muted");
      ctx.font = "11px system-ui, sans-serif";
      ctx.textAlign = "right";
      ctx.fillText(format(data.yMax), left - 4, top + 9);
      ctx.fillText(format(data.yMin), left - 4, bottom);
      ctx.textAlign = "left";
      ctx.fillText(format(data.xMin), left, height - 5);
      ctx.textAlign = "right";
      ctx.fillText(format(data.xMax), right, height - 5);
      drawPens(ctx, data, left, top, right, bottom);
    };
    draw();
    const ro = new ResizeObserver(draw);
    ro.observe(c);
    return () => ro.disconnect();
  }, [data]);
  const pens = (data?.pens ?? []).filter((p) => !p.hidden && p.inLegend !== false);
  return (
    <section class="card plot" aria-label={`Plot ${w.display ?? ""}`}>
      <div class="row"><span>{w.display}</span>{w.data.yAxis && <span class="muted small">{w.data.yAxis}</span>}</div>
      <canvas ref={canvas} role="img" aria-label={`${w.display ?? "Plot"}: ${pens.map((p) => p.name).join(", ")}`} />
      {w.data.legend && pens.length > 0 && (
        <div class="legend">
          {pens.map((p) => <span key={p.name}><i style={{ background: penColor(p.color) }} />{p.name}</span>)}
        </div>
      )}
    </section>
  );
}
