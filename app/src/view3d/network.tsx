// The network view's panel (docs/view3d-network.md): a model with a `; @view3d-network` hint is drawn as floors, one per layer, each
// node in the same place on every floor. Display only: the numbers come from the host's `model_network_columns`, which reads through
// `workspace.observe` on a copy of the random numbers, so the same seed gives the same run with this tab open or closed. Logic is in
// networklogic.ts, the drawing in networkscene.ts (loaded on first use).

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { model, theme, ticks } from "../state";
import { PlayerBar } from "../landscape/playerbar";
import { sampleWait } from "../landscape/player";
import { FLOOR_ORDERS, type FloorOrder, type HintDoc } from "./hintdoc";
import {
  MAX_FLOORS, RING_ORDERS, buildNetwork, columnsTick, decodeAgentColumns, floorPalette, splitNetworkColumns, liftHeights, linkReporters, networkModes, nodeReporters, placeNodes, stackedFloors,
  type Network, type NetworkMode, type RingOrder,
} from "./networklogic";
import type { NetworkScene } from "./networkscene";

const HALF = 11.2;
const HISTORY_BYTES = 256 * 1024 * 1024;

const ORDER_WORDS: Record<FloorOrder, string> = {
  listed: "As listed (no meaning)", value: "By value, the smallest at the bottom", weight: "By weight (most at the bottom)", links: "By number of links (most at the bottom)", group: "By group, as the model's floor lines name them",
};
const RING_WORDS: Record<RingOrder, string> = { model: "As in the model (xcor, ycor)", size: "By size, the largest first", partners: "By partners on all floors" };

/** One tick's two reads, kept as the bytes the host sent so the timeline can show it again. */
interface Snap { tick: number | null; nodes: ArrayBuffer; links: ArrayBuffer; breeds: string[]; model: number }

const shown = (v: number) => (Number.isFinite(v) ? String(Number(v.toPrecision(6))) : "no value");

export function NetworkTab({ doc }: { doc: HintDoc }) {
  const hint = doc.network!;
  const m = model.value;
  const host = useRef<HTMLDivElement>(null);
  const scene = useRef<NetworkScene | null>(null);
  const labels = useRef<(HTMLSpanElement | null)[]>([]);
  const [status, setStatus] = useState<string | null>(null);
  const [net, setNet] = useState<Network | null>(null);
  const [topN, setTopN] = useState(hint.top ?? 60);
  const [visible, setVisible] = useState<boolean[]>([]);
  const [gap, setGap] = useState(6.5);
  const [project, setProject] = useState(false);
  const [columns, setColumns] = useState(false);
  const [order, setOrder] = useState<FloorOrder | null>(hint.order);
  const [ring, setRing] = useState<RingOrder>("model");
  const [focus, setFocus] = useState(-1);
  const [hover, setHover] = useState<{ node: number; floor: number } | null>(null);
  const modes = useMemo(() => networkModes(hint), [hint.height, hint.floors]);
  const [mode, setMode] = useState<NetworkMode>(modes[0]);
  const lifted = mode === "lifted" && modes.includes("lifted");
  const [list, setList] = useState(false);
  const [index, setIndex] = useState(-1);
  const [, setCount] = useState(0);
  const history = useRef<Snap[]>([]);
  const lastRead = useRef({ at: 0, cost: 0 });
  const readTimer = useRef<number | undefined>(undefined);
  const lastTick = useRef<number | null>(null);
  const live = useRef({ follow: true });
  const [follow, setFollow] = useState(true);
  live.current.follow = follow;
  const supported = useMemo(() => typeof document !== "undefined" && !!document.createElement("canvas").getContext("webgl2"), []);
  const t = theme.value;
  const dark = !!t.dark;
  const floorHints = doc.floors;
  const guessesRandom = [hint.height, hint.weight, hint.size, hint.floors].some((x) => x && /random/i.test(x));

  // The scene, made on first use.
  useEffect(() => {
    if (!host.current || !supported) return;
    let gone = false;
    void (async () => {
      const mod = await import("./networkscene");
      if (gone || !host.current) return;
      const s = new mod.NetworkScene(host.current);
      s.onDraw = placeLabels;
      scene.current = s;
      setCount((c) => c + 1);
    })();
    return () => { gone = true; scene.current?.dispose(); scene.current = null; };
  }, [supported]);

  function placeLabels() {
    const spots = scene.current?.labelSpots() ?? [];
    // With many floors the labels would lie on one another: a label is shown only when it is clear of the one drawn just above it.
    const order = spots.map((p, i) => i).filter((i) => spots[i]).sort((x, y) => spots[x]!.y - spots[y]!.y);
    const shownLabels = new Set<number>();
    let lastY = -Infinity;
    for (const i of order) { if (spots[i]!.y - lastY >= 16) { shownLabels.add(i); lastY = spots[i]!.y; } }
    spots.forEach((p, i) => {
      const el = labels.current[i];
      if (!el) return;
      if (!p || !shownLabels.has(i)) { el.style.display = "none"; return; }
      el.style.display = "";
      el.style.transform = `translate(${Math.round(p.x)}px, ${Math.round(p.y)}px)`;
    });
  }

  // ------------------------------------------------------------------------------------------------ reading the model

  async function read(): Promise<Snap | null> {
    if (!m) return null;
    const t0 = performance.now();
    try {
      // One read for both lists, so a link never names a node the same moment does not list.
      const { nodes, links, breeds } = splitNetworkColumns(await invoke<ArrayBuffer>("model_network_columns", {
        id: m.id, nodeAgents: hint.of ?? "turtles", nodeReporters: nodeReporters(hint).map((text) => ({ text, kind: "num" })), breeds: [], linkReporters: linkReporters(hint),
      }));
      lastRead.current = { at: performance.now(), cost: performance.now() - t0 };
      setStatus(null);
      return { tick: columnsTick(links), nodes, links, breeds, model: m.id };
    } catch (e) {
      lastRead.current = { at: performance.now(), cost: 0 };
      setStatus(errorText(e));
      return null;
    }
  }

  function make(s: Snap): Network {
    const nodes = decodeAgentColumns(s.nodes), links = decodeAgentColumns(s.links);
    return buildNetwork({ nodes, links, xcol: 0, ycol: 1, sizeCol: hint.size ? 2 : -1, heightCol: hint.height ? (hint.size ? 3 : 2) : -1, weightCol: hint.weight ? 0 : -1, floorCol: hint.floors && hint.floors !== "breed" ? (hint.weight ? 1 : 0) : -1, breeds: s.breeds, hint, floorHints });
  }

  const asked = useRef(0);
  async function sample() {
    const mine = ++asked.current;
    const s = await read();
    // A reply that a newer read has overtaken, or that belongs to another model, is dropped.
    if (!s || mine !== asked.current || s.model !== model.value?.id) return;
    const h = history.current;
    // Two reads of the same tick are one: the newer replaces the older.
    if (h.length && h[h.length - 1].tick === s.tick) h[h.length - 1] = s; else h.push(s);
    let bytes = h.reduce((a, x) => a + x.nodes.byteLength + x.links.byteLength, 0);
    while (bytes > HISTORY_BYTES && h.length > 1) { const d = h.shift()!; bytes -= d.nodes.byteLength + d.links.byteLength; }
    setCount((c) => c + 1);
    if (live.current.follow) { setIndex(h.length - 1); setNet(make(s)); }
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

  useEffect(() => {
    history.current = []; setIndex(-1); setNet(null); lastTick.current = null;
  }, [m?.id]);
  useEffect(() => {
    const tk = ticks.value;
    if (tk === null || tk === 0 || (lastTick.current !== null && tk < lastTick.current)) {
      history.current = []; setIndex(-1); setFollow(true); live.current.follow = true;
      lastTick.current = null;
      void sample();
    } else sampleSoon();
    lastTick.current = tk;
  }, [ticks.value, m?.id]);

  function scrub(i: number) {
    const h = history.current;
    const k = Math.max(0, Math.min(h.length - 1, i));
    if (!h[k]) return;
    setIndex(k);
    setFollow(k >= h.length - 1);
    setNet(make(h[k]));
  }

  // ------------------------------------------------------------------------------------------------ drawing

  const places = useMemo(() => (net ? placeNodes(net, lifted ? "model" : ring, HALF) : null), [net, ring, lifted]);
  const lift = useMemo(() => (net && lifted ? liftHeights(net.heights ?? new Float64Array(net.count)) : null), [net, lifted]);
  const palette = floorPalette(dark);
  const floorColors = useMemo(() => (net ? net.floors.map((f, i) => f.color ?? palette[i % palette.length]) : []), [net, dark]);
  const stack = useMemo(() => (net ? stackedFloors(net, order) : []), [net, order]);

  useEffect(() => {
    if (net) setVisible((v) => (v.length === net.floors.length ? v : net.floors.map(() => true)));
  }, [net?.floors.length]);

  // The geometry is made again only when the data, the places, the links shown or the colors change.
  useEffect(() => {
    const s = scene.current;
    if (!s || !net || !places) return;
    s.build({ net, places, topN, colors: { background: t.tokens.bgPanel, plane: t.tokens.textMuted, accent: t.tokens.accent, dark }, floorColors, half: HALF, lift });
    s.layout({ y: layoutY(), visible: visibleNow(), columns: columns && !lifted, project: project || lifted });
  }, [net, places, lift, topN, dark, t.id, scene.current, floorColors.join("|")]);

  function layoutY(): number[] {
    const y = new Array<number>(net?.floors.length ?? 0).fill(0);
    stack.forEach((fi, pos) => { y[fi] = pos * gap; });
    return y;
  }
  const visibleNow = () => (net ? net.floors.map((_, i) => visible[i] !== false) : []);

  // Many floors start closer together so the whole stack fits the view: 6.5 up to 8 floors, then less (not below 3).
  const gapSet = useRef(0);
  useEffect(() => {
    const n = net?.floors.length ?? 0;
    if (n > 0 && gapSet.current !== n) { gapSet.current = n; setGap(n <= 8 ? 6.5 : Math.max(3, Math.round((6.5 * 8 / n) * 2) / 2)); window.setTimeout(() => scene.current?.reset(), 50); }
  }, [net?.floors.length]);

  // Where floors stand and which show: positions only.
  const firstLayout = useRef(true);
  useEffect(() => {
    const s = scene.current;
    if (!s || !net) return;
    s.layout({ y: layoutY(), visible: visibleNow(), columns: columns && !lifted, project: project || lifted });
    if (firstLayout.current) { firstLayout.current = false; s.reset(); }
  }, [gap, project, columns, order, lifted, visible.join(","), net?.floors.length, scene.current]);

  // A change of view starts from the first camera again.
  const modeSeen = useRef(lifted);
  useEffect(() => { if (modeSeen.current !== lifted) { modeSeen.current = lifted; scene.current?.reset(); } }, [lifted, lift]);

  useEffect(() => { scene.current?.setFocus(hover ? hover.node : focus); }, [hover?.node, focus, scene.current, net]);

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
    if (!prev) { // no button: hover
      setHover(s.pick(e.clientX, e.clientY));
      return;
    }
    const h = Math.max(1, el.clientHeight);
    if (ps.size >= 2) {
      // Two fingers: pinch to zoom, drag to move.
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
    // A tap (touch) picks: there is no hover without a pointer.
    if (!dragged.current && e.pointerType === "touch") setHover(scene.current?.pick(e.clientX, e.clientY) ?? null);
  }
  function onWheel(e: WheelEvent) {
    e.preventDefault();
    scene.current?.zoom(Math.exp(e.deltaY * 0.001));
  }
  function onKey(e: KeyboardEvent) {
    const s = scene.current;
    if (!s) return;
    const step = 0.12;
    const k = e.key;
    const arrows = k === "ArrowLeft" || k === "ArrowRight" || k === "ArrowUp" || k === "ArrowDown";
    if (arrows) {
      const dx = k === "ArrowLeft" ? -1 : k === "ArrowRight" ? 1 : 0, dy = k === "ArrowUp" ? -1 : k === "ArrowDown" ? 1 : 0;
      if (e.shiftKey) s.pan(-dx * 0.05, -dy * 0.05); else s.orbit(dx * step, dy * step);
    } else if (k === "+" || k === "=") s.zoom(0.85);
    else if (k === "-" || k === "_") s.zoom(1 / 0.85);
    else if (k === "0") s.reset();
    else if (k === "[") scrub(index - 1);
    else if (k === "]") scrub(index + 1);
    else if (k === "Escape") { setFocus(-1); setHover(null); }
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

  const focusNode = hover ? hover.node : focus;
  const nodeChoices = useMemo(() => {
    if (!net) return [] as number[];
    const key = (i: number) => (net.sizes && Number.isFinite(net.sizes[i]) ? net.sizes[i] : net.partners[i]);
    return [...Array(net.count).keys()].sort((a, b) => key(b) - key(a) || a - b).slice(0, 300);
  }, [net]);
  const card = net && focusNode >= 0 && focusNode < net.count ? (() => {
    const i = focusNode;
    const fl = hover && !lifted ? net.floors[hover.floor] : null;
    return `Node ${shown(net.whos[i])}${net.sizes ? `, ${hint.size}: ${shown(net.sizes[i])}` : ""}${net.heights ? `, ${hint.height}: ${shown(net.heights[i])}` : ""}, ${net.partners[i]} partner${net.partners[i] === 1 ? "" : "s"} on all floors${fl ? `, on floor ${fl.label}` : ""}`;
  })() : null;
  const drawn = net ? net.floors.reduce((a, f, i) => a + (visible[i] !== false ? Math.min(topN, f.links.length) : 0), 0) : 0;
  const total = net ? net.floors.reduce((a, f, i) => a + (visible[i] !== false ? f.links.length : 0), 0) : 0;
  const seen = history.current.map((s, i) => s.tick ?? i);
  const only = (k: number) => setVisible(net!.floors.map((_, j) => j === k));
  const allOn = () => setVisible(net!.floors.map(() => true));

  if (!m) return null;
  return (
    <div class="ls3d net3d">
      <div class="ls3d-bar">
        <strong>{lifted ? "Network, lifted" : "Network"}</strong>
        <span class="ls3d-hint">{net ? `${net.count} nodes, ${net.linkCount} links on ${net.floors.length} ${lifted ? "layer" : "floor"}${net.floors.length === 1 ? "" : "s"}` : "No nodes yet: press setup"}</span>
        <span class="spacer" />
        <button type="button" onClick={() => setList((v) => !v)} aria-expanded={list}>List</button>
        <button type="button" onClick={() => scene.current?.reset()}>Reset view</button>
      </div>
      <div class="net3d-body">
        <div class="net3d-panel" role="group" aria-label="Floors and view">
          {modes.length > 1 && (
            <div class="net3d-row" role="group" aria-label="View">
              <span>View</span>
              <button type="button" aria-pressed={!lifted} onClick={() => setMode("floors")}>Floors</button>
              <button type="button" aria-pressed={lifted} onClick={() => setMode("lifted")}>Lifted</button>
            </div>
          )}
          <h3>{lifted ? "Layers" : "Floors"}</h3>
          {net?.floors.map((f, k) => (
            <div class="net3d-floor" key={String(f.key)}>
              <label>
                <input type="checkbox" checked={visible[k] !== false} onChange={(e) => setVisible(net.floors.map((_, j) => (j === k ? (e.target as HTMLInputElement).checked : visible[j] !== false)))} />
                <span class="net3d-sw" style={{ background: floorColors[k] }} aria-hidden="true" />
                <span>{f.label}</span>
              </label>
              <span class="net3d-n">{f.links.length} links</span>
              <button type="button" onClick={() => only(k)} aria-label={`Show only ${f.label}`}>only</button>
            </div>
          ))}
          <div class="net3d-row"><button type="button" onClick={allOn} disabled={!net}>Show all</button></div>
          {lifted ? (
            <p class="net3d-note">Each node stands at its own place and rises with {hint.height}. Arcs are colored by layer.</p>
          ) : (<>
            <label class="net3d-row"><input type="checkbox" checked={project} onChange={(e) => setProject((e.target as HTMLInputElement).checked)} /> Project shown floors onto one plane</label>
            <label class="net3d-row"><input type="checkbox" checked={columns} onChange={(e) => setColumns((e.target as HTMLInputElement).checked)} /> Show every node's column</label>
            <label class="net3d-row">Floor spacing <span class="net3d-n">{gap.toFixed(1)}</span>
              <input type="range" min="1" max="16" step="0.5" value={gap} onInput={(e) => setGap(Number((e.target as HTMLInputElement).value))} /></label>
            <label class="net3d-row">Floor order
              <select value={order ?? (net?.byVariable ? "value" : "listed")} onChange={(e) => setOrder((e.target as HTMLSelectElement).value as FloorOrder)}>
                {FLOOR_ORDERS.map((o) => <option key={o} value={o}>{ORDER_WORDS[o]}</option>)}
              </select></label>
            <h3>Ring order</h3>
            <select aria-label="Ring order" value={ring} onChange={(e) => setRing((e.target as HTMLSelectElement).value as RingOrder)}>
              {RING_ORDERS.map((o) => <option key={o} value={o} disabled={o === "size" && !net?.sizes}>{RING_WORDS[o]}</option>)}
            </select>
          </>)}
          <h3>Links</h3>
          <label class="net3d-row">Top links per floor <span class="net3d-n">{topN}</span>
            <input type="range" min="1" max="5000" step="1" value={topN} onInput={(e) => setTopN(Number((e.target as HTMLInputElement).value))} /></label>
          {net && total > drawn && <p class="net3d-note">Showing the top {topN} links of {total} on the floors shown.</p>}
          <h3>Focus node</h3>
          <select aria-label="Focus node" value={focus} onChange={(e) => setFocus(Number((e.target as HTMLSelectElement).value))}>
            <option value={-1}>None</option>
            {net && nodeChoices.map((i) => <option key={i} value={i}>{`Node ${shown(net.whos[i])}${net.sizes ? ` (${shown(net.sizes[i])})` : ""}`}</option>)}
          </select>
        </div>
        <div class="net3d-stage">
          {supported ? (
            <div class="ls3d-view net3d-view" ref={host} tabIndex={0} role="application" aria-label={`${lifted ? "Network lifted over the ground" : "Network floors"}. Arrow keys turn, shift and arrows move, plus and minus zoom, 0 resets, left and right brackets step the ticks seen.`}
              onKeyDown={onKey} onPointerDown={onPointerDown} onPointerMove={onPointerMove} onPointerUp={onPointerUp} onPointerCancel={onPointerUp} onPointerLeave={() => { if (!pointers.current.size) setHover(null); }} onContextMenu={(e) => e.preventDefault()}>
              {net?.floors.map((f, k) => <span key={String(f.key)} class="net3d-label" ref={(el) => { labels.current[k] = el; }} style={{ borderColor: floorColors[k] }}>{f.label}</span>)}
            </div>
          ) : <p class="net3d-note">This computer's web view can't draw 3D graphics (WebGL2 is off). The list still works.</p>}
          {(list || !supported) && net && (
            <div class="net3d-list" role="region" aria-label={lifted ? "Layers and largest nodes" : "Floors and largest nodes"}>
              <table>
                <caption>{lifted ? "Layers" : "Floors, bottom first"}</caption>
                <thead><tr><th scope="col">{lifted ? "Layer" : "Floor"}</th><th scope="col">Shown</th><th scope="col">Links</th><th scope="col">Total{hint.weight ? ` ${hint.weight}` : ""}</th></tr></thead>
                <tbody>{(lifted ? net.floors.map((_, i) => i) : stack).map((fi) => <tr key={String(net.floors[fi].key)}>
                  <th scope="row">{net.floors[fi].label}</th><td>{visible[fi] !== false ? "yes" : "no"}</td><td>{net.floors[fi].links.length}</td><td>{shown(net.floors[fi].total)}</td></tr>)}</tbody>
              </table>
              <table>
                <caption>Largest nodes{net.sizes ? ` by ${hint.size}` : " by partners"}</caption>
                <thead><tr><th scope="col">Node</th>{net.sizes && <th scope="col">{hint.size}</th>}{net.heights && <th scope="col">{hint.height}</th>}<th scope="col">Partners</th><th scope="col">Light its links</th></tr></thead>
                <tbody>{nodeChoices.slice(0, 20).map((i) => <tr key={i}><th scope="row">{shown(net.whos[i])}</th>{net.sizes && <td>{shown(net.sizes[i])}</td>}{net.heights && <td>{shown(net.heights[i])}</td>}<td>{net.partners[i]}</td>
                  <td><button type="button" aria-pressed={focus === i} onClick={() => setFocus(focus === i ? -1 : i)}>{focus === i ? "Clear" : "Focus"}</button></td></tr>)}</tbody>
              </table>
            </div>
          )}
          <p class="ls3d-hint net3d-line" aria-live="polite">{card ?? "Hover or tap a node to light its column and fade the links that do not touch it."}</p>
          {status && <p class="net3d-note" role="alert">{status}</p>}
          {guessesRandom && <p class="net3d-note">A reporter in this model's hint uses random: the picture will show noise, and the run is not changed.</p>}
          {net && net.floorsCut > 0 && <p class="net3d-note">This view draws at most {MAX_FLOORS} floors. It left out the {net.floorsCut} with the fewest links: {net.floorsCutNames.join(", ")}.</p>}
          {net && net.dropped > 0 && <p class="net3d-note">{net.dropped} link{net.dropped === 1 ? "" : "s"} end at a node this view does not list, and {net.dropped === 1 ? "is" : "are"} left out.</p>}
          <p class="net3d-caption">{lifted ? "Each node stands at its own place and rises with its height. " : "Each node stands in the same place on every floor. "}Sizes, weights and floor values are the model's own numbers, read without changing the run. Arrows show direction only on directed links; elsewhere a link is drawn evenly. A ring order other than the model's moves nodes for the eye and says nothing about the model.</p>
        </div>
      </div>
      <PlayerBar seen={seen} shownTick={index >= 0 ? seen[index] ?? null : null} total={null} words={(tk) => `step ${tk}`} anchor={null} hasCalendar={false}
        onScrub={(tk) => { const i = seen.indexOf(tk); if (i >= 0) scrub(i); else { const j = seen.findIndex((x) => x >= tk); scrub(j < 0 ? seen.length - 1 : j); } }}
        onNewest={() => { setFollow(true); scrub(history.current.length - 1); }}
        compare={null} onBeforeSetup={() => {}} keep={null} note={null} />
    </div>
  );
}

