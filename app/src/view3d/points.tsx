// The conversation view's panel (docs/view3d-points.md): a model with a `; @view3d-points` hint is drawn as a bubble for each turn, on
// "Meaning over time" (two meaning axes on the floor, turns rising) or, when the model gives a third axis, "Meaning space". Display only:
// the lists come from the host's `model_list_columns`, which reads through `workspace.observe` on a copy of the random numbers, so the
// same seed gives the same run with this tab open or closed. Logic is in pointslogic.ts, the drawing in pointsscene.ts (loaded on
// first use).

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { model, theme, ticks } from "../state";
import { sampleWait } from "../landscape/player";
import type { HintDoc } from "./hintdoc";
import {
  KEEP_CHOICES, decodeLists, fitBounds, groupCenters, groupOrder, groupPalette, guessesRandom, hasSpace, keepWords, measureText, pointsAsks, shownTurns, turnLine,
  type Decoded, type ListsReply, type Turns,
} from "./pointslogic";
import type { MarkerDraw, PointsScene } from "./pointsscene";

const HALF = 11.2;
const TRAIL_MAX = 400;
/** Steps a second the Play button offers. */
const SPEEDS = [1, 2, 4, 8] as const;

type View = "time" | "space";
interface Trail { x: number; y: number; z: number; turn: number }

export function PointsTab({ doc, name }: { doc: HintDoc; name: string }) {
  const hint = doc.points!;
  const measureHint = doc.measure;
  const m = model.value;
  const host = useRef<HTMLDivElement>(null);
  const scene = useRef<PointsScene | null>(null);
  const labels = useRef(new Map<string, HTMLSpanElement | null>());
  const [status, setStatus] = useState<string | null>(null);
  const [problems, setProblems] = useState<string[]>([]);
  const [data, setData] = useState<Decoded | null>(null);
  const [view, setView] = useState<View>(hint.open ?? "time");
  const [keep, setKeep] = useState(hint.keep ?? 40);
  // The newest turn shown: null follows the model; a number holds the picture at that turn (the Play controls step it).
  const [cursor, setCursor] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<number>(2);
  const [bars, setBars] = useState(false);
  const [list, setList] = useState(false);
  const [hover, setHover] = useState(0);
  const [, setCount] = useState(0);
  const trails = useRef<Trail[][]>([]);
  const lastRead = useRef({ at: 0, cost: 0 });
  const readTimer = useRef<number | undefined>(undefined);
  const lastTick = useRef<number | null>(null);
  const asked = useRef(0);
  const asks = useMemo(() => pointsAsks(hint, doc.markers, measureHint?.reporter ?? null), [doc.points, doc.markers, doc.measure]);
  const supported = useMemo(() => typeof document !== "undefined" && !!document.createElement("canvas").getContext("webgl2"), []);
  const t = theme.value;
  const dark = !!t.dark;
  const turns: Turns | null = data?.turns ?? null;
  const space = hasSpace(turns);
  const shownView: View = view === "space" && space ? "space" : "time";

  // The scene, made on first use.
  useEffect(() => {
    if (!host.current || !supported) return;
    let gone = false;
    void (async () => {
      const mod = await import("./pointsscene");
      if (gone || !host.current) return;
      const s = new mod.PointsScene(host.current);
      s.onDraw = placeLabels;
      s.reset();
      scene.current = s;
      setCount((c) => c + 1);
    })();
    return () => { gone = true; scene.current?.dispose(); scene.current = null; };
  }, [supported]);

  function placeLabels() {
    const spots = scene.current?.labelSpots() ?? [];
    const on = new Set<string>();
    for (const p of spots) {
      const el = labels.current.get(p.id);
      if (!el) continue;
      on.add(p.id);
      el.style.display = "";
      el.style.transform = `translate(${Math.round(p.x)}px, ${Math.round(p.y)}px)`;
    }
    for (const [id, el] of labels.current) if (el && !on.has(id)) el.style.display = "none";
  }

  // ------------------------------------------------------------------------------------------------ reading the model

  async function read(): Promise<Decoded | null> {
    if (!m) return null;
    const t0 = performance.now();
    try {
      const reply = await invoke<ListsReply>("model_list_columns", { id: m.id, reporters: asks.asks });
      lastRead.current = { at: performance.now(), cost: performance.now() - t0 };
      setStatus(null);
      return decodeLists(reply, asks);
    } catch (e) {
      lastRead.current = { at: performance.now(), cost: 0 };
      setStatus(errorText(e));
      return null;
    }
  }

  async function sample() {
    const mine = ++asked.current;
    const d = await read();
    // A reply that a newer read has overtaken, or that belongs to another model, is dropped.
    if (!d || mine !== asked.current) return;
    const n = d.turns?.count ?? 0;
    // The places of the model's named spots, kept as a trail while the turns grow; a new run starts them again.
    d.markers.forEach((p, k) => {
      const tr = (trails.current[k] ??= []);
      if (tr.length && tr[tr.length - 1].turn > n) tr.length = 0;
      if (p && n > 0 && (!tr.length || tr[tr.length - 1].turn !== n)) { tr.push({ ...p, turn: n }); if (tr.length > TRAIL_MAX) tr.shift(); }
    });
    setProblems(d.problems);
    setData(d);
  }

  /** The throttle shared with the terrain: the next read waits three times as long as the last took, so the engine spends at most a quarter of its time here. */
  function sampleSoon() {
    if (readTimer.current !== undefined) return;
    const due = lastRead.current.at + sampleWait(lastRead.current.cost) - performance.now();
    const go = () => { readTimer.current = undefined; if (document.hidden) { readTimer.current = window.setTimeout(go, 250); return; } void sample(); };
    if (due <= 0 && !document.hidden) { void sample(); return; }
    readTimer.current = window.setTimeout(go, Math.max(0, due));
  }
  useEffect(() => () => window.clearTimeout(readTimer.current), []);

  useEffect(() => { trails.current = []; setData(null); setCursor(null); lastTick.current = null; void sample(); }, [m?.id]);
  useEffect(() => {
    const tk = ticks.value;
    if (tk === null || tk === 0 || (lastTick.current !== null && tk < lastTick.current)) {
      trails.current = [];
      setCursor(null);
      lastTick.current = null;
      void sample();
    } else sampleSoon();
    lastTick.current = tk;
  }, [ticks.value, m?.id]);

  // ------------------------------------------------------------------------------------------------ drawing

  const now = turns?.count ?? 0;
  const upTo = cursor === null ? now : Math.max(0, Math.min(now, cursor));
  const win = shownTurns(upTo, keep);
  const order = useMemo(() => (turns ? groupOrder(turns) : []), [turns]);
  const palette = groupPalette(dark);
  const colors = useMemo(() => order.map((_, i) => palette[i % palette.length]), [order.join("|"), dark]);
  const groupIndex = (turn: number) => (turns?.group ? Math.max(0, order.indexOf(turns.group[turn - 1])) : 0);
  const centers = useMemo(() => (turns && win.last >= win.first ? groupCenters(turns, win.first, win.last) : []), [turns, win.first, win.last]);
  const fit = useMemo(() => (turns ? fitBounds(turns, win.first, Math.max(win.first, win.last), shownView === "space", HALF) : null), [turns, win.first, win.last, shownView]);
  const markers: MarkerDraw[] = (data?.markers ?? []).flatMap((p, k) => (p ? [{ label: doc.markers[k].label, x: p.x, y: p.y, z: p.z, trail: trails.current[k] ?? [] }] : []));

  useEffect(() => {
    const s = scene.current;
    if (!s || !turns || !fit || win.last < win.first) return;
    s.build({
      turns, first: win.first, last: win.last, now: upTo, keep, space: shownView === "space", fit, colors, groupIndex, centers, markers, bars,
      theme: { background: t.tokens.bgPanel, plane: t.tokens.textMuted, accent: t.tokens.accent, dark }, half: HALF,
    });
  }, [turns, win.first, win.last, shownView, keep, bars, dark, t.id, scene.current, colors.join("|"), data]);

  useEffect(() => { scene.current?.setHover(hover); }, [hover, scene.current, turns]);

  // Play: steps the picture a turn at a time from where it stands; at the newest turn it goes back to following the model.
  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setCursor((c) => {
        const at = c === null ? now : c;
        if (at >= now) { setPlaying(false); return null; }
        return at + 1;
      });
    }, 1000 / speed);
    return () => window.clearInterval(id);
  }, [playing, speed, now]);

  function step(d: number) {
    if (!now) return;
    setPlaying(false);
    const next = Math.max(1, Math.min(now, upTo + d));
    setCursor(next >= now ? null : next);
  }

  // ------------------------------------------------------------------------------------------------ the pointer and the keys

  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const dragged = useRef(false);
  function onPointerDown(e: PointerEvent) {
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    dragged.current = false;
  }
  function onPointerMove(e: PointerEvent) {
    const s = scene.current;
    if (!s) return;
    const el = e.currentTarget as HTMLElement;
    const ps = pointers.current;
    const prev = ps.get(e.pointerId);
    if (!prev) { setHover(s.pick(e.clientX, e.clientY)); return; }
    const h = Math.max(1, el.clientHeight);
    if (ps.size >= 2) {
      const [a, b] = [...ps.values()];
      const before = Math.hypot(a.x - b.x, a.y - b.y);
      const other = [...ps.entries()].find(([id]) => id !== e.pointerId)![1];
      ps.set(e.pointerId, { x: e.clientX, y: e.clientY });
      const after = Math.hypot(e.clientX - other.x, e.clientY - other.y);
      if (before > 0 && after > 0) s.zoom(before / after);
      s.pan((e.clientX - prev.x) / 2 / h, (e.clientY - prev.y) / 2 / h);
      dragged.current = true;
      return;
    }
    ps.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const dx = e.clientX - prev.x, dy = e.clientY - prev.y;
    if (Math.abs(dx) + Math.abs(dy) > 0) dragged.current = true;
    if (e.shiftKey || e.button === 2 || (e.buttons & 2)) s.pan(dx / h, dy / h);
    else s.orbit(-dx * 0.008, -dy * 0.008);
  }
  function onPointerUp(e: PointerEvent) {
    pointers.current.delete(e.pointerId);
    if (!dragged.current && e.pointerType === "touch") setHover(scene.current?.pick(e.clientX, e.clientY) ?? 0);
  }
  function onWheel(e: WheelEvent) {
    e.preventDefault();
    scene.current?.zoom(Math.exp(e.deltaY * 0.001));
  }
  function onKey(e: KeyboardEvent) {
    const s = scene.current;
    if (!s) return;
    const k = e.key, stepAngle = 0.12;
    if (k === "ArrowLeft" || k === "ArrowRight" || k === "ArrowUp" || k === "ArrowDown") {
      const dx = k === "ArrowLeft" ? -1 : k === "ArrowRight" ? 1 : 0, dy = k === "ArrowUp" ? -1 : k === "ArrowDown" ? 1 : 0;
      if (e.shiftKey) s.pan(-dx * 0.05, -dy * 0.05); else s.orbit(dx * stepAngle, dy * stepAngle);
    } else if (k === "+" || k === "=") s.zoom(0.85);
    else if (k === "-" || k === "_") s.zoom(1 / 0.85);
    else if (k === "0") s.reset();
    else if (k === "[") step(-1);
    else if (k === "]") step(1);
    else if (k === "Escape") setHover(0);
    else return;
    e.preventDefault();
  }
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [scene.current]);

  // ------------------------------------------------------------------------------------------------ the words

  const focusTurn = hover > 0 && turns && hover <= turns.count ? hover : upTo;
  const live = turns && focusTurn > 0 ? turnLine(turns, focusTurn - 1, measureHint?.label ?? null) : null;
  const measureWords = measureHint?.label ?? "measured";
  const rows = turns ? Array.from({ length: Math.max(0, win.last - win.first + 1) }, (_, k) => win.last - k) : [];
  const newest = turns && upTo > 0 ? upTo : 0;
  const gapNow = turns?.measure && newest > 1 && Number.isFinite(turns.measure[newest - 1]) ? measureText(turns.measure[newest - 1]) : null;

  if (!m) return null;
  return (
    <div class="ls3d net3d pts3d">
      <div class="ls3d-bar">
        <strong>{name}</strong>
        <span class="ls3d-hint">{turns ? `${turns.count} turn${turns.count === 1 ? "" : "s"} so far${upTo < turns.count ? `, showing up to turn ${upTo}` : ""}` : "No turns yet: press setup, then go"}</span>
        <span class="spacer" />
        <button type="button" onClick={() => setList((v) => !v)} aria-expanded={list}>List</button>
        <button type="button" onClick={() => scene.current?.reset()}>Reset view</button>
      </div>
      <div class="net3d-body">
        <div class="net3d-panel" role="group" aria-label="View and turns">
          <h3>View</h3>
          <div class="pts3d-views" role="group" aria-label="View">
            <button type="button" aria-pressed={shownView === "time"} onClick={() => setView("time")}>Meaning over time</button>
            {space && <button type="button" aria-pressed={shownView === "space"} onClick={() => setView("space")}>Meaning space</button>}
          </div>
          <h3>Turns</h3>
          <div class="pts3d-play" role="group" aria-label="Play through the turns">
            <button type="button" onClick={() => { setPlaying(false); setCursor(1); }} disabled={!now} aria-label="Start: show only the first turn">Start</button>
            <button type="button" onClick={() => step(-1)} disabled={!now} aria-label="One turn back">◀</button>
            <button type="button" onClick={() => { if (cursor === null) setCursor(1); setPlaying((p) => !p); }} disabled={!now} aria-pressed={playing}>{playing ? "Pause" : "Play"}</button>
            <button type="button" onClick={() => step(1)} disabled={!now} aria-label="One turn forward">▶</button>
          </div>
          <label class="net3d-row">Speed
            <select value={speed} onChange={(e) => setSpeed(Number((e.target as HTMLSelectElement).value))}>
              {SPEEDS.map((s) => <option key={s} value={s}>{s} turn{s === 1 ? "" : "s"} a second</option>)}
            </select></label>
          <label class="net3d-row">Show
            <select value={keep} onChange={(e) => setKeep(Number((e.target as HTMLSelectElement).value))}>
              {[...KEEP_CHOICES, ...(KEEP_CHOICES.includes(keep) ? [] : [keep])].map((k) => <option key={k} value={k}>{keepWords(k)}</option>)}
            </select></label>
          <div class="net3d-row"><button type="button" onClick={() => { setPlaying(false); setCursor(null); }} disabled={cursor === null}>Follow the model</button></div>
          {measureHint && shownView === "time" && (
            <label class="net3d-row"><input type="checkbox" checked={bars} onChange={(e) => setBars((e.target as HTMLInputElement).checked)} /> Bars on the wall: {measureWords}</label>
          )}
          {order.length > 0 && (
            <>
              <h3>Speakers</h3>
              {order.map((g, i) => (
                <div class="net3d-floor" key={g}>
                  <span class="net3d-sw" style={{ background: colors[i] }} aria-hidden="true" />
                  <span>{g}</span>
                </div>
              ))}
            </>
          )}
        </div>
        <div class="net3d-stage">
          {supported ? (
            <div class="ls3d-view net3d-view" ref={host} tabIndex={0} role="application"
              aria-label="Conversation turns. Arrow keys turn, shift and arrows move, plus and minus zoom, 0 resets, left and right brackets step a turn."
              onKeyDown={onKey} onPointerDown={onPointerDown} onPointerMove={onPointerMove} onPointerUp={onPointerUp} onPointerCancel={onPointerUp} onPointerLeave={() => { if (!pointers.current.size) setHover(0); }} onContextMenu={(e) => e.preventDefault()}>
              {newest > 0 && <span class="net3d-label pts3d-newest" ref={(el) => { labels.current.set("newest", el); }}>{turns?.group ? `${turns.group[newest - 1]}, turn ${newest}` : `turn ${newest}`}</span>}
              {gapNow && <span class="net3d-label pts3d-ruler" ref={(el) => { labels.current.set("ruler", el); }}>{measureWords.replace(/\s*\(measured\)\s*$/, "")} {gapNow} (measured)</span>}
              {centers.map((c) => <span key={c.group} class="net3d-label" ref={(el) => { labels.current.set(`center:${c.group}`, el); }}>center of {c.group}'s last {Math.min(5, c.turns.length)} turn{c.turns.length === 1 ? "" : "s"}</span>)}
              {markers.map((k, i) => <span key={`m${i}`} class="net3d-label" ref={(el) => { labels.current.set(`marker:${i}`, el); }}>{k.label}</span>)}
              <span class="net3d-label pts3d-axis" ref={(el) => { labels.current.set("axis-x", el); }}>meaning axis 1</span>
              <span class="net3d-label pts3d-axis" ref={(el) => { labels.current.set("axis-y", el); }}>meaning axis 2</span>
              {shownView === "space"
                ? <span class="net3d-label pts3d-axis" ref={(el) => { labels.current.set("axis-z", el); }}>meaning axis 3</span>
                : <span class="net3d-label pts3d-axis" ref={(el) => { labels.current.set("axis-t", el); }}>turns, rising</span>}
            </div>
          ) : <p class="net3d-note">This computer's web view can't draw 3D graphics (WebGL2 is off). The list still works.</p>}
          {(list || !supported) && turns && (
            <div class="net3d-list" role="region" aria-label="The turns shown">
              <table>
                <caption>Turns shown, newest first</caption>
                <thead><tr><th>Turn</th>{turns.group && <th>Speaker</th>}{turns.label && <th>Text</th>}{turns.measure && <th>{measureWords}</th>}</tr></thead>
                <tbody>{rows.slice(0, 200).map((n) => (
                  <tr key={n}><td>{n}</td>{turns.group && <td>{turns.group[n - 1]}</td>}{turns.label && <td>{turns.label[n - 1]}</td>}{turns.measure && <td>{n > 1 && Number.isFinite(turns.measure[n - 1]) ? measureText(turns.measure[n - 1]) : ""}</td>}</tr>
                ))}</tbody>
              </table>
            </div>
          )}
          <p class="ls3d-hint net3d-line" aria-live="polite">{live ?? "Hover or tap a bubble to read its turn."}</p>
          {status && <p class="net3d-note" role="alert">{status}</p>}
          {problems.map((p) => <p class="net3d-note" key={p}>{p}</p>)}
          {guessesRandom(doc) && <p class="net3d-note">A reporter in this model's hint uses random: the picture will show noise, and the run is not changed.</p>}
          <p class="net3d-caption">
            {shownView === "space"
              ? "Each bubble is one turn, placed by three meaning axes the model reports. "
              : "Each bubble is one turn: its place on the floor comes from the model's own two meaning axes, and later turns stand higher. "}
            The places are the model's own numbers; the ruler's number is the model's {measureWords.replace(/\s*\(measured\)\s*$/, "")}, measured, not the distance you see, so the picture can show close turns that measure far apart. Reading the model does not change the run.
          </p>
        </div>
      </div>
    </div>
  );
}
