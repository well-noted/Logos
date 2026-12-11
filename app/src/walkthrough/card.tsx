// What the walkthrough draws (the studio card): the goal card before the
// first step, the studio card for each step, the chip when the user wanders off, and the finish
// card. The card goes wherever placement.ts says it covers nothing the step is about, and moves
// one way, a glide, fading only when the page itself changed. engine.tsx runs the walkthrough;
// facts.ts reads what the checks look at.

import type { ComponentChildren } from "preact";
import { signal } from "@preact/signals";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Icon } from "../icons";
import { $t } from "../i18n";
import { opening as modelOpening, saveSettings, settings } from "../state";
import { answerKey, answerNow, drafts, revealed, wordCount, WRITE_MIN_WORDS } from "./answers";
import { capSizes, placeCard, planMove, pad, type Placement, type Rect, FADE_MS, GLIDE_MS, MARGIN, PAD_TARGET } from "./placement";
import { setRoomInset, STATUS_BAR } from "./room";
import { findAnchor, pageKey, readChecks } from "./facts";
import { applyLatch } from "./tours";
import { activeTour, enter, finishSteps, leaveTour, pauseTour, recordStep, saveRecord, startSteps, type Running } from "./engine";
import { missingLongEnough, MISSING_GRACE_MS, type Block, type Inline, type Tour, type TourStep } from "./tours";

function Inlines({ parts }: { parts: Inline[] }) {
  return <>{parts.map((p) => p.kind === "b" ? <strong>{p.text}</strong> : p.kind === "i" ? <em>{p.text}</em> : p.kind === "code" ? <code>{p.text}</code> : p.text)}</>;
}

/** Code a step asks the learner to write: shown as it is, with a button that copies it. */
function CodeBlock({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div class="wt-code">
      <pre>{text}</pre>
      <button class="wt-btn ghost sm" title={$t("tourcard.copy_code")}
        onClick={() => { void navigator.clipboard?.writeText(text).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1500); }, () => {}); }}>{copied ? $t("tourcard.copied") : $t("tourcard.copy")}</button>
    </div>
  );
}

/** A step's text, drawn from the parsed blocks (never as HTML: a walkthrough can come from anyone). */
export function StepText({ text }: { text: Block[] }) {
  return <>{text.map((b) => b.kind === "p" ? <p><Inlines parts={b.inlines} /></p> : b.kind === "pre" ? <CodeBlock text={b.text} /> : <ul>{b.items.map((it) => <li><Inlines parts={it} /></li>)}</ul>)}</>;
}

const rectOf = (el: Element): Rect => { const r = el.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; };
const clip = (r: Rect, v: Rect): Rect => {
  const x = Math.max(r.x, v.x), y = Math.max(r.y, v.y);
  return { x, y, w: Math.max(0, Math.min(r.x + r.w, v.x + v.w) - x), h: Math.max(0, Math.min(r.y + r.h, v.y + v.h) - y) };
};
const contains = (a: Element, b: Element) => a === b || a.contains(b) || b.contains(a);
const reduced = () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

/** Controls that are the window's own chrome, never a step's neighbors. */
const CHROME = /^(menu|tab|panel|page|mode|status|start)\./;

/** The chapter a step is in, and the walkthrough's progress by chapter. */
function Progress({ tour, step }: { tour: Tour; step: number }) {
  const n = tour.steps.length;
  const chapters = tour.chapters.length ? tour.chapters : [{ title: "", first: 0 }];
  return (
    <div class="wt-progress" role="img" aria-label={$t("tourcard.step_of", { step: step + 1, total: n })}>
      {chapters.map((c, i) => {
        const end = chapters[i + 1]?.first ?? n;
        const fill = Math.max(0, Math.min(1, (step + 1 - c.first) / (end - c.first)));
        return <span style={{ flex: end - c.first }} title={c.title}><i style={{ width: `${fill * 100}%` }} /></span>;
      })}
    </div>
  );
}

type Variant = "full" | "compact" | "room";

interface CardState {
  checks: { met: boolean; now: string | null }[];
  /** The user has passed this step's checks once: the checklist folds to a line. */
  passedOnce: boolean;
  /** The user has changed something since the step began: hints may show. */
  tried: boolean;
}

/** The studio card's content, in one of its three shapes. */
function CardBody({ r, step, variant, st, expanded, covered, onMore, onShow }: {
  r: Running; step: TourStep; variant: Variant; st: CardState; expanded: boolean; covered: boolean; onMore: () => void; onShow: (anchor: string) => void;
}) {
  const tour = r.entry.tour;
  const last = r.step === tour.steps.length - 1;
  const chapter = step.chapter >= 0 ? tour.chapters[step.chapter]?.title : "";
  const done = st.checks.filter((c) => c.met).length;
  const met = step.checks.length === 0 || done === step.checks.length;
  // While the step opens its model (or any model is opening), Next waits: the step is about it.
  const busy = r.opening || !!modelOpening.value;
  const compact = variant === "compact" && !expanded;
  const firstMiss = step.checks.findIndex((_, i) => !st.checks[i]?.met);
  const [listOpen, setListOpen] = useState(false);
  const folded = st.passedOnce && met && !listOpen;
  const lead = step.text.find((b) => b.kind === "p");
  // A compact card keeps the first paragraph and any code to type: a step that says "add this:" must show it.
  const shown = step.text.filter((b) => b === lead || b.kind === "pre" || b.kind === "ul");
  const hint = firstMiss >= 0 && st.tried ? step.checks[firstMiss].hint.replace(/\{value\}/g, st.checks[firstMiss]?.now ?? "nothing") : "";
  return (
    <>
      <div class="wt-top">
        <span class="wt-where">{boldStep(r.step + 1, tour.steps.length)}{chapter ? <> · <b>{chapter}</b></> : null}</span>
        <span class="wt-sp" />
        <button class="wt-btn ghost sm" title={$t("tourcard.pause_title")} onClick={() => pauseTour(true)}><Icon name="pause" /> {$t("tourcard.pause")}</button>
        <button class="wt-btn ghost sm" title={$t("tourcard.leave_title")} onClick={() => leaveTour()}>{$t("tourcard.leave")}</button>
      </div>
      <Progress tour={tour} step={r.step} />
      <h2 id="tour-step-title" tabIndex={-1}>{step.title}</h2>
      <div class="wt-text">
        {compact
          ? <>{shown.length > 0 && <StepText text={shown} />}{(step.text.length > shown.length || step.more.length > 0) && <button class="wt-more" onClick={onMore}>{$t("tourcard.more")}</button>}</>
          : <>
            <StepText text={step.text} />
            {step.more.length > 0 && (expanded ? <StepText text={step.more} /> : <button class="wt-more" onClick={onMore}>{$t("tourcard.more")}</button>)}
            {step.images.length > 0 && <TourImages tour={r} step={step} />}
          </>}
        <WriteBox r={r} step={step} />
        {r.failed && <p class="wt-note err" role="status">{r.failed}</p>}
        {covered && <p class="wt-note" role="status">{$t("tourcard.dialog_waits")}</p>}
      </div>
      {step.checks.length > 0 && (folded
        ? <button class="wt-checked" onClick={() => setListOpen(true)}><Icon name="check" /> {$t("tourcard.done_show_list", { done, total: step.checks.length })}</button>
        : <ul class="wt-checks" aria-label={$t("tourcard.what_to_do")}>
          {step.checks.map((c, i) => (
            <li class={st.checks[i]?.met ? "met" : ""}><span class="box" aria-hidden="true">{st.checks[i]?.met ? <Icon name="check" /> : null}</span>
              <span>{c.label}</span><span class="sr-only">{st.checks[i]?.met ? $t("tourcard.sr_done") : $t("tourcard.sr_not_yet")}</span></li>
          ))}
        </ul>)}
      {hint && (
        <div class="wt-warn" role="status"><b>{$t("tourcard.not_quite_yet")}</b> {hint}
          {!CHROME.test(step.checks[firstMiss].subject) && /[.:]/.test(step.checks[firstMiss].subject) && <> <button class="wt-link" onClick={() => onShow(step.checks[firstMiss].subject)}>{$t("tourcard.show_me_where")}</button></>}
        </div>
      )}
      <div class="wt-nav">
        {r.step > 0 && <button class="wt-btn" onClick={() => void enter(r.step - 1)}>{$t("tourcard.back")}</button>}
        <span class="wt-sp" />
        {busy && <span class="wt-count" role="status">{$t("tourcard.opening_model")}</span>}
        {!busy && !met && <button class="wt-btn ghost wt-skip" onClick={() => { recordStep(true); if (last) finishSteps(); else void enter(r.step + 1); }}>{$t("tourcard.skip_step")}</button>}
        {busy ? null : met
          ? <button class="wt-btn go" onClick={() => { recordStep(false); if (last) finishSteps(); else void enter(r.step + 1); }}>{last ? $t("tourcard.finish") : $t("tourcard.next")}{!last && <Icon name="chevronRight" />}</button>
          : <span class="wt-count" role="status">{$t("tourcard.done_of", { done, total: step.checks.length })}</span>}
      </div>
    </>
  );
}

/** The step's written-answer box (`write:`): the learner writes, then asks to see a model answer and
 * compares. Nothing is marked; the answer is kept in the settings so it is there next time. */
function WriteBox({ r, step }: { r: Running; step: TourStep }) {
  const w = step.write;
  if (!w) return null;
  const key = answerKey(r.entry.id, r.step);
  const saved = ((settings.value.walkthroughAnswers as Record<string, string> | undefined) ?? {})[key] ?? "";
  const text = drafts.value[key] ?? saved;
  const words = wordCount(text);
  const ready = words >= WRITE_MIN_WORDS;
  const shown = !!revealed.value[key];
  return (
    <div class="wt-write">
      <label class="wt-write-l" for={`wt-write-${key}`}>{w.prompt}</label>
      <textarea id={`wt-write-${key}`} rows={3} value={text} placeholder={$t("tourcard.write_placeholder")}
        onInput={(e) => { const v = (e.target as HTMLTextAreaElement).value; drafts.value = { ...drafts.value, [key]: v }; answerNow.value = v; }}
        onBlur={() => void saveSettings({ walkthroughAnswers: { ...((settings.value.walkthroughAnswers as Record<string, string> | undefined) ?? {}), [key]: text } })} />
      {w.model && (shown
        ? <div class="wt-model" role="note"><b>{$t("tourcard.model_answer")}</b><p>{w.model}</p><p class="wt-muted">{$t("tourcard.model_answer_note")}</p></div>
        : <button class="wt-btn sm" disabled={!ready} onClick={() => { revealed.value = { ...revealed.value, [key]: true }; }}>
          {ready ? $t("tourcard.show_model_answer") : $t("tourcard.write_at_least", { min: WRITE_MIN_WORDS, words })}</button>)}
    </div>
  );
}

/** A step's pictures: bundled with a built-in walkthrough, or beside the walkthrough's file. */
function TourImages({ tour, step }: { tour: Running; step: TourStep }) {
  return (
    <div class="wt-figs">
      {step.images.map((im) => {
        const src = tour.entry.media?.[im.src];
        if (!src) return <p class="wt-note">{im.alt || im.src}</p>;
        return /\.webm$/i.test(im.src)
          ? <video src={src} muted loop playsInline autoPlay={!reduced()} controls={reduced()} aria-label={im.alt} />
          : <img src={src} alt={im.alt} />;
      })}
    </div>
  );
}

/** The step's neighbors: the controls around the target the user reads or uses next. */
function neighbors(target: HTMLElement, step: TourStep, reach: Rect): Rect[] {
  const out: Rect[] = [];
  const seen = new Set<Element>();
  const add = (el: Element) => {
    if (seen.has(el) || contains(el, target) || el.closest(".tour-layer")) return;
    seen.add(el);
    const r = rectOf(el);
    if (r.w > 0 && r.h > 0) out.push(r);
  };
  for (const a of step.near) { const el = findAnchor([a]); if (el) add(el); }
  for (const el of document.querySelectorAll<HTMLElement>("[data-tour]")) {
    const a = el.dataset.tour ?? "";
    if (CHROME.test(a)) continue;
    const r = rectOf(el);
    if (r.w < 8 || r.h < 8 || r.w * r.h > 0.6 * window.innerWidth * window.innerHeight) continue;
    if (r.x > reach.x + reach.w || r.x + r.w < reach.x || r.y > reach.y + reach.h || r.y + r.h < reach.y) continue;
    add(el);
  }
  return out;
}

/** The words a step's text sets in bold or code: the controls and names it talks about. */
const tokensOf = new WeakMap<TourStep, string[]>();
function stepTokens(step: TourStep): string[] {
  let t = tokensOf.get(step);
  if (!t) {
    const words = new Set<string>();
    for (const b of step.text) for (const part of b.kind === "p" ? [b.inlines] : b.kind === "ul" ? b.items : []) for (const i of part) if (i.kind === "b" || i.kind === "code") words.add(i.text.trim().toLowerCase().replace(/[….:]+$/, ""));
    tokensOf.set(step, t = [...words].filter((w) => w.length > 0 && w.length <= 40));
  }
  return t;
}

/** The controls the step's text names in bold or code (a button, a slider by its label) that are on
 * screen: the ones the card must not cover, whether or not the step rings them. */
function namedControls(step: TourStep, target: HTMLElement): Rect[] {
  const tokens = stepTokens(step);
  if (!tokens.length) return [];
  const out: Rect[] = [];
  const seen = new Set<Element>();
  const area = window.innerWidth * window.innerHeight;
  const add = (el: Element) => {
    if (seen.has(el) || contains(el, target) || el.closest(".tour-layer")) return;
    seen.add(el);
    const r = rectOf(el);
    if (r.w >= 8 && r.h >= 8 && r.w * r.h < 0.25 * area) out.push(r);
  };
  for (const el of document.querySelectorAll<HTMLElement>("[data-tour]")) {
    const a = (el.dataset.tour ?? "").toLowerCase();
    const i = a.indexOf(":");
    if (i > 0 && tokens.includes(a.slice(i + 1))) add(el);
  }
  for (const el of document.querySelectorAll<HTMLElement>("button, [role=button], [role=tab], summary")) {
    const text = (el.textContent ?? "").replace(/\s+/g, " ").trim().toLowerCase().replace(/[….:]+$/, "");
    if (text && tokens.includes(text)) add(el);
  }
  return out;
}

interface Inputs {
  /** The step they were read for: until the new step's are read, the old ones place nothing. */
  step?: string;
  target: Rect | null; focus: Rect | null; avoid: Rect[]; near: Rect[]; soft: Rect[]; context: Rect | null;
  /** The step's other numbered controls (`also:`), by their number on the rings (2, 3, ...). */
  also: { n: number; rect: Rect }[];
  /** Controls the card never covers: the `also:` ones and those the text names. */
  must: Rect[];
  viewport: Rect; covered: boolean; inset: boolean;
}

/** The number badge on the ring's top-right corner, and the room it takes. */
function badgeAt(target: Rect, viewportTop: number): { x: number; y: number } {
  const ring = pad(target, PAD_TARGET - 2);
  return { x: Math.min(ring.x + ring.w - 13, window.innerWidth - 30), y: Math.max(viewportTop + 4, ring.y - 11) };
}

/** What the card never covers, in any step: what is marked so, the app's own messages, and the 3D
 * view's own pieces (its title, key, time slider, compass and scale, and the legend panel), which
 * the card must not hide. */
const KEEP = "[data-tour-keep], .toast, [role=alert], .ls3d-title, .ls3d-legend, .ls3d-slider, .ls3d-north, .ls3d-bar-scale, .lp";

function readInputs(step: TourStep): Inputs {
  const top = document.querySelector(".titlebar")?.getBoundingClientRect().bottom ?? 0;
  const bottom = document.querySelector(".window > .statusbar")?.getBoundingClientRect().top ?? window.innerHeight;
  const viewport = { x: 0, y: top, w: window.innerWidth, h: bottom - top };
  const el = step.point.length ? findAnchor(step.point) : null;
  const dialogs = [...document.querySelectorAll('[aria-modal="true"]')].filter((d) => !d.closest(".tour-layer"));
  const covered = dialogs.length > 0 && !(el && dialogs.some((d) => d.contains(el)));
  if (!el) {
    const f = step.focus ? findAnchor([step.focus]) : null;
    return { target: null, focus: f ? rectOf(f) : null, avoid: [], near: [], soft: [], context: null, also: [], must: [], viewport, covered, inset: false };
  }
  const target = rectOf(el);
  const also = step.also.flatMap((a, i) => { const e = findAnchor([a]); return e && e !== el ? [{ n: i + 2, rect: rectOf(e) }] : []; });
  // A step that points near Apply (a code checkpoint) never has the card on Apply: it is how the learner moves on.
  const applyBtns = step.near.some((a) => /apply/i.test(a)) ? [...document.querySelectorAll<HTMLElement>("[data-tour=\"code.apply\"]")].filter((b) => b !== el && !b.contains(el)).map(rectOf) : [];
  const must = [...also.map((a) => a.rect), ...namedControls(step, el), ...applyBtns];
  const f = step.focus ? findAnchor([step.focus]) : null;
  const keep = [...document.querySelectorAll(KEEP)].filter((k) => !k.closest(".tour-layer") && !k.contains(el)).map((k) => pad(rectOf(k), 6));
  const dialog = dialogs.find((d) => d.contains(el));
  if (dialog) keep.push(...[...dialog.querySelectorAll("button, [role=button], footer")].filter((b) => b !== el && !b.contains(el)).map((b) => pad(rectOf(b), 4)));
  const reach = pad(target, 420);
  const box = el.parentElement?.closest(".sidebar, .side-panel, .dialog, [role=dialog], [data-tour-panel]");
  // The 3D view keeps its top-right corner free for the card: over it, an inset, not a strip.
  const inset = !!el.closest(".ls3d, [data-tour-inset]") || !!el.querySelector(".ls3d, [data-tour-inset]");
  return {
    target, focus: f && f !== el ? rectOf(f) : null, avoid: [...keep, ...[target, ...also.map((a) => a.rect)].map((r) => { const b = badgeAt(r, top); return { x: b.x - 4, y: b.y - 4, w: 32, h: 32 }; })], near: neighbors(el, step, reach), also, must,
    soft: box ? [rectOf(box)] : [], context: box ? pad(rectOf(box), 4) : null, viewport, covered, inset,
  };
}

const keyOf = (o: unknown) => JSON.stringify(o, (_, v) => typeof v === "number" ? Math.round(v) : v);

/** The studio card for one step, with its spotlight and number badge. */
function StepCard({ r }: { r: Running }) {
  const step = r.entry.tour.steps[r.step];
  const card = useRef<HTMLDivElement>(null);
  const meas = useRef<HTMLDivElement>(null);
  const [inputs, setInputs] = useState<Inputs | null>(null);
  const [sizes, setSizes] = useState({ full: { w: 400, h: 260 }, compact: { w: 340, h: 140 }, room: { h: 120 } });
  const [st, setSt] = useState<CardState>({ checks: [], passedOnce: false, tried: false });
  const [expanded, setExpanded] = useState(false);
  const [shown, setShown] = useState<Placement | null>(null);
  const [motion, setMotion] = useState<{ anim: "glide" | "none"; opacity: number }>({ anim: "none", opacity: 1 });
  const [holdTick, setHoldTick] = useState(0);
  const [lit, setLit] = useState<string | null>(null);
  const [wander, setWander] = useState<"no" | "chip" | "done">("no");
  const pointer = useRef<{ x: number; y: number } | null>(null);
  const typedAt = useRef(0);
  const lastPage = useRef(pageKey());
  // The step that made room (its key), so a new step never inherits the strip.
  const room = useRef<string | null>(null);
  const stepKey = `${r.entry.id}:${r.step}`;
  const seen = useRef(false);
  const goneSince = useRef(0);
  // When the step opened: its target may come a moment later, and the note waits for that.
  const openedAt = useRef(Date.now());
  // Checks that name a place the learner moves on from stay ticked once met in this step (tours.ts isLatched).
  const held = useRef<boolean[]>([]);
  const [, setGraceTick] = useState(0);

  // A new step: placement starts over from where the card is, the step is unseen, room is freed.
  useEffect(() => {
    seen.current = false; goneSince.current = 0; setWander("no"); setExpanded(false); setLit(null);
    // The step's written answer, if it has one, is what `answer` checks read.
    answerNow.value = step.write ? drafts.value[answerKey(r.entry.id, r.step)] ?? ((settings.value.walkthroughAnswers as Record<string, string> | undefined) ?? {})[answerKey(r.entry.id, r.step)] ?? "" : "";
    held.current = [];
    setSt({ checks: applyLatch(step.checks, readChecks(step.checks), held.current), passedOnce: false, tried: false });
    openedAt.current = Date.now();
    const grace = window.setTimeout(() => setGraceTick((n) => n + 1), MISSING_GRACE_MS + 50);
    return () => { clearTimeout(grace); if (room.current) { room.current = null; setRoomInset(0); } };
  }, [r.entry.id, r.step]);
  useEffect(() => () => setRoomInset(0), []);

  // The pointer, and typing in the target: the card holds still for both.
  useEffect(() => {
    const move = (e: PointerEvent) => { pointer.current = { x: e.clientX, y: e.clientY }; };
    const key = (e: KeyboardEvent) => {
      const el = step.point.length ? findAnchor(step.point) : null;
      if (el && e.target instanceof Node && el.contains(e.target)) typedAt.current = Date.now();
      setSt((s) => s.tried ? s : { ...s, tried: true });
    };
    const input = () => setSt((s) => s.tried ? s : { ...s, tried: true });
    window.addEventListener("pointermove", move, true);
    window.addEventListener("keydown", key, true);
    window.addEventListener("input", input, true);
    window.addEventListener("change", input, true);
    return () => { window.removeEventListener("pointermove", move, true); window.removeEventListener("keydown", key, true); window.removeEventListener("input", input, true); window.removeEventListener("change", input, true); };
  }, [r.step]);

  // The checks, ticked live.
  useEffect(() => {
    if (!step.checks.length) return;
    const t = setInterval(() => {
      const checks = applyLatch(step.checks, readChecks(step.checks), held.current);
      setSt((s) => {
        const all = checks.every((c) => c.met);
        if (keyOf(checks) === keyOf(s.checks) && (s.passedOnce || !all)) return s;
        return { ...s, checks, passedOnce: s.passedOnce || all };
      });
    }, 250);
    return () => clearInterval(t);
  }, [r.entry.id, r.step]);

  // The card's sizes, measured from hidden copies at each width.
  useLayoutEffect(() => {
    const m = meas.current;
    if (!m) return;
    const [f, c, rm] = [...m.children] as HTMLElement[];
    const next = capSizes({ full: { w: f.offsetWidth, h: f.offsetHeight }, compact: { w: c.offsetWidth, h: c.offsetHeight }, room: { h: rm.offsetHeight } }, window.innerHeight);
    if (keyOf(next) !== keyOf(sizes)) setSizes(next);
  });

  // The screen, read every frame; placement runs again when it changed (at most every 150 ms,
  // at once for a new step).
  useEffect(() => {
    if (r.opening) return;
    let frame = 0, last = "", pending = 0, scrolled = false;
    const first = Date.now();
    const tick = () => {
      const el = step.point.length ? findAnchor(step.point) : null;
      if (el && !scrolled) { scrolled = true; el.scrollIntoView({ block: "nearest", inline: "nearest" }); }
      if (el) { seen.current = true; goneSince.current = 0; }
      else if (seen.current && !goneSince.current) goneSince.current = Date.now();
      const next: Inputs = { ...readInputs(step), step: stepKey };
      const k = keyOf(next);
      if (k !== last) {
        last = k;
        clearTimeout(pending);
        if (Date.now() - first < 200) setInputs(next); else pending = window.setTimeout(() => setInputs(next), 150);
      }
      if (goneSince.current && Date.now() - goneSince.current > 400 && !next.covered) {
        const all = step.checks.length > 0 && applyLatch(step.checks, readChecks(step.checks), held.current).every((c) => c.met);
        setWander(all ? "done" : "chip");
      } else if (el) setWander("no");
      frame = requestAnimationFrame(tick);
    };
    tick();
    return () => { cancelAnimationFrame(frame); clearTimeout(pending); };
  }, [r.entry.id, r.step, r.opening]);

  // Where the card should be.
  let want: Placement | null = null;
  if (inputs && inputs.step === stepKey) {
    const v = inputs.viewport;
    if (inputs.covered || !inputs.target || wander !== "no") {
      // Under the app's own dialog, or with nothing to point at: the bottom-right corner, clear of
      // the status bar.
      const s = sizes.compact;
      want = { x: v.x + MARGIN, y: v.y + v.h - s.h - MARGIN, w: s.w, h: s.h, slot: "dock:bottom-left", mode: "dock", side: null, compact: true, covers: 0 };
      if (!inputs.target && !inputs.covered && !step.point.length && inputs.focus) {
        want = placeCard({ target: inputs.focus, viewport: v, sizes, prev: shown, canMakeRoom: true });
      } else if (!inputs.target && !inputs.covered && !step.point.length) {
        const f = sizes.full;
        want = { x: Math.round((v.w - f.w) / 2), y: Math.round(v.y + Math.max(MARGIN, (v.h - f.h) / 3)), w: f.w, h: f.h, slot: "middle", mode: "dock", side: null, compact: false, covers: 0 };
      }
    } else if (room.current === stepKey) {
      want = { ...(shown ?? placeCard({ target: inputs.target, viewport: v, sizes })), mode: "room", slot: "room:bottom" };
    } else {
      want = placeCard({ target: inputs.target, focus: inputs.focus, avoid: inputs.avoid, near: inputs.near, soft: inputs.soft, must: inputs.must, context: inputs.context,
        viewport: v, sizes, prev: shown, pointer: pointer.current, canMakeRoom: !inputs.inset });
    }
    if (want.mode === "room") {
      const h = sizes.room.h;
      want = { ...want, x: MARGIN, w: window.innerWidth - 2 * MARGIN, h, y: window.innerHeight - STATUS_BAR - h - 8 };
    }
  }
  const wantKey = want ? keyOf([want.x, want.y, want.w, want.h, want.slot, want.compact]) : "";

  // Making room: the window gives up a strip for the card; the step's target shrinks above it.
  useEffect(() => {
    if (want?.mode === "room" && room.current !== stepKey) {
      room.current = stepKey; setRoomInset(sizes.room.h + 16);
      // The page above the strip is shorter now: bring the step's target back into view in it.
      const pts = step.point;
      requestAnimationFrame(() => requestAnimationFrame(() => { if (pts.length) findAnchor(pts)?.scrollIntoView({ block: "nearest", inline: "nearest" }); }));
    }
  }, [wantKey]);

  // Getting there: one glide, a fade when the page changed, holding while read or typed in.
  useEffect(() => {
    if (!want) return;
    const el = card.current;
    const page = pageKey();
    const pageChanged = page !== lastPage.current;
    const hard = inputs?.target ? [pad(inputs.target, PAD_TARGET), ...(inputs.focus ? [inputs.focus] : [])] : [];
    const prevForbidden = !!shown && hard.some((h) => !(shown.x + shown.w <= h.x || h.x + h.w <= shown.x || shown.y + shown.h <= h.y || h.y + h.h <= shown.y));
    const mv = planMove(shown, want, { pointerInCard: !!el?.matches(":hover"), typing: Date.now() - typedAt.current < 700, prevForbidden, pageChanged });
    let t = 0;
    if (mv.how === "hold") { t = window.setTimeout(() => setHoldTick((n) => n + 1), mv.retryAfterIdleMs); return () => clearTimeout(t); }
    lastPage.current = page;
    if (mv.how === "fade" && !reduced()) {
      setMotion({ anim: "none", opacity: 0 });
      t = window.setTimeout(() => { setShown(want); setMotion({ anim: "none", opacity: 1 }); }, FADE_MS / 2);
      return () => clearTimeout(t);
    }
    setMotion({ anim: mv.how === "glide" && !reduced() ? "glide" : "none", opacity: 1 });
    setShown(want);
  }, [wantKey, holdTick]);

  // A new step brings its heading into focus, for a screen reader and for the keys (also when the
  // card first appears, which can be after the step began).
  useEffect(() => { card.current?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true }); }, [r.entry.id, r.step, !!shown]);

  const p = shown;
  const t = inputs?.target && !inputs.covered && wander === "no" ? inputs.target : null;
  // The ring stays inside the window's content, so a full-page target's ring never crosses the
  // title bar or the status bar; a target in the title bar itself (a menu) keeps its ring there.
  const inBar = !!t && !!inputs && (t.y < inputs.viewport.y || t.y + t.h > inputs.viewport.y + inputs.viewport.h);
  const ring = t && inputs ? clip(pad(t, PAD_TARGET - 2), inBar ? { x: 2, y: 2, w: window.innerWidth - 4, h: window.innerHeight - 4 } : pad(inputs.viewport, -2)) : null;
  const met = step.checks.length > 0 && st.checks.every((c) => c.met);
  const manyRings = !!inputs && inputs.also.length > 0;
  const badge = t ? badgeAt(t, inputs?.viewport.y ?? 0) : null;
  const litEl = lit ? findAnchor([lit]) : null;
  const litRect = litEl ? pad(rectOf(litEl), 4) : null;
  const missing = !r.opening && !inputs?.covered && step.point.length > 0 && !inputs?.target && !seen.current
    && missingLongEnough(openedAt.current, Date.now());
  const variant: Variant = p?.mode === "room" ? "room" : p?.compact ? "compact" : "full";
  const body = (v: Variant) => <CardBody r={r} step={step} variant={v} st={st} expanded={expanded} covered={!!inputs?.covered} onMore={() => setExpanded(true)} onShow={(a) => { setLit(a); setTimeout(() => setLit(null), 2400); }} />;

  return (
    <>
      {inputs?.covered ? null : ring
        ? <div class={`wt-spot${met ? "" : " act"}${manyRings ? " multi" : ""}`} style={{ left: `${ring.x}px`, top: `${ring.y}px`, width: `${ring.w}px`, height: `${ring.h}px` }} />
        : wander === "no" && !step.point.length ? <div class="wt-dim" /> : null}
      {t && inputs && !inputs.covered && inputs.also.map((a) => {
        const rg = clip(pad(a.rect, PAD_TARGET - 2), pad(inputs.viewport, -2)), b = badgeAt(a.rect, inputs.viewport.y);
        return <>
          <div class="wt-spot2" style={{ left: `${rg.x}px`, top: `${rg.y}px`, width: `${rg.w}px`, height: `${rg.h}px` }} />
          <div class="wt-badge" aria-hidden="true" style={{ left: `${b.x}px`, top: `${b.y}px` }}>{a.n}</div>
        </>;
      })}
      {litRect && <div class="wt-lit" style={{ left: `${litRect.x}px`, top: `${litRect.y}px`, width: `${litRect.w}px`, height: `${litRect.h}px` }} />}
      {badge && <div class={`wt-badge${met ? " done" : ""}`} aria-hidden="true" style={{ left: `${badge.x}px`, top: `${badge.y}px` }}>{met ? <Icon name="check" /> : manyRings ? 1 : r.step + 1}</div>}
      <div class="wt-measure" ref={meas} aria-hidden="true">
        <div class="wt-studio">{body("full")}</div>
        <div class="wt-studio compact">{body("compact")}</div>
        <div class="wt-studio room" style={{ width: `${window.innerWidth - 2 * MARGIN}px` }}>{body("room")}</div>
      </div>
      {wander === "chip" ? <Chip r={r} step={step} /> : p && (
        <div ref={card} role="dialog" aria-modal="false" aria-labelledby="tour-step-title" data-step={r.step + 1}
          class={`wt-studio${variant === "compact" && !expanded ? " compact" : ""}${p.mode === "inset" ? " inset" : ""}${variant === "room" ? " room" : ""}${motion.anim === "glide" ? " gliding" : ""}`}
          style={{ left: `${p.x}px`, top: `${p.y}px`, width: variant === "room" ? `${p.w}px` : undefined, opacity: motion.opacity, ["--wt-glide" as string]: `${GLIDE_MS}ms` }}>
          {p.arrow && t && <span class={`wt-arrow ${p.arrow.side}`} style={p.arrow.side === "top" || p.arrow.side === "bottom" ? { left: `${p.arrow.at - 7}px` } : { top: `${p.arrow.at - 7}px` }} />}
          {missing && <p class="wt-note" role="status">{$t("tourcard.target_appears_later")}</p>}
          {wander === "done" && <p class="wt-good" role="status"><Icon name="check" /> {$t("tourcard.step_done")}</p>}
          {cardNote.value?.(r)}
          {body(variant)}
        </div>
      )}
    </>
  );
}

/** Wandering off: the card folds into a chip by the way back to the step. */
function Chip({ r, step }: { r: Running; step: TourStep }) {
  const [open, setOpen] = useState(false);
  const way = step.open.slice().reverse().map((a) => a.kind === "tab" ? [`tab.${a.tab}`] : a.kind === "panel" ? [`panel.${a.panel}`, `mode.${a.panel === "experiments" ? "experiment" : "explore"}`] : a.kind === "mode" ? [`mode.${a.mode}`] : []).flat();
  const back = way.length ? findAnchor(way) : null;
  const b = back ? rectOf(back) : null;
  const top = document.querySelector(".titlebar")?.getBoundingClientRect().bottom ?? 0;
  const at = b ? { left: Math.min(Math.max(MARGIN, b.x), window.innerWidth - 300), top: Math.max(top + MARGIN, b.y + b.h + 10) }
    : { left: window.innerWidth - 320, top: window.innerHeight - STATUS_BAR - 74 };
  return (
    <>
      {b && <div class="wt-lit" style={{ left: `${b.x - 4}px`, top: `${b.y - 4}px`, width: `${b.w + 8}px`, height: `${b.h + 8}px` }} />}
      <div class={`wt-chip${open ? " open" : ""}`} role="dialog" aria-label={$t("tourcard.paused_at_step", { step: r.step + 1 })} style={{ left: `${at.left}px`, top: `${at.top}px` }}
        onPointerEnter={() => setOpen(true)} onPointerLeave={() => setOpen(false)} onFocusIn={() => setOpen(true)}>
        <span class="wt-chip-ic" aria-hidden="true"><Icon name="pause" /></span>
        <span class="wt-chip-t"><b>{$t("tourcard.paused_step", { step: r.step + 1 })}</b><span>{b ? $t("tourcard.step_is_here", { step: r.step + 1 }) : step.title}</span>
          {open && <span class="wt-chip-b">
            <button class="wt-btn go sm" onClick={() => void enter(r.step)}>{$t("tourcard.take_me_back")}</button>
            <button class="wt-btn sm" onClick={() => setOpen(false)}>{$t("tourcard.keep_exploring")}</button>
            <button class="wt-btn ghost sm" onClick={() => leaveTour()}>{$t("tourcard.leave")}</button>
          </span>}
        </span>
      </div>
    </>
  );
}

/** Paused by the user: a chip in the corner until they go on. */
function PausedChip({ r }: { r: Running }) {
  return (
    <div class="wt-chip open" role="dialog" aria-label={$t("tourcard.walkthrough_paused")} style={{ left: `${MARGIN + 8}px`, bottom: `${STATUS_BAR + MARGIN}px` }}>
      <span class="wt-chip-ic" aria-hidden="true"><Icon name="pause" /></span>
      <span class="wt-chip-t"><b>{$t("tourcard.paused_step_of", { step: r.step + 1, total: r.entry.tour.steps.length })}</b><span>{r.entry.tour.title}</span>
        <span class="wt-chip-b">
          <button class="wt-btn go sm" onClick={() => { pauseTour(false); void enter(r.step); }}>{$t("tourcard.go_on")}</button>
          <button class="wt-btn ghost sm" onClick={() => leaveTour()}>{$t("tourcard.leave")}</button>
        </span>
      </span>
    </div>
  );
}

/** Before the first step: what the walkthrough is for, how long it takes, its chapters. */
function GoalCard({ r }: { r: Running }) {
  const t = r.entry.tour;
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true }); }, []);
  return (
    <div class="wt-splash-wrap">
      <div class="wt-splash" ref={ref} role="dialog" aria-modal="true" aria-labelledby="wt-goal-h">
        <div class="wt-eyebrow">{$t("tourcard.walkthrough")}{t.time ? ` · ${t.time}` : ""} · {stepsText(t.steps.length)}</div>
        <h1 id="wt-goal-h" tabIndex={-1}>{t.title}</h1>
        {t.summary && <p class="wt-lede">{t.summary}</p>}
        <div class="wt-splash-cols">
          <div class="wt-text"><StepText text={t.goal} /></div>
          {t.chapters.length > 0 && (
            <ol class="wt-chapters" aria-label={$t("tourcard.chapters")}>
              {t.chapters.map((c, i) => <li><span class="n">{i + 1}</span>{c.title}<span class="muted"> · {stepsText((t.chapters[i + 1]?.first ?? t.steps.length) - c.first)}</span></li>)}
            </ol>
          )}
        </div>
        {t.needs && <p class="wt-needs"><b>{$t("tourcard.you_need")}</b> {t.needs}</p>}
        <div class="wt-nav">
          <button class="wt-btn ghost" onClick={() => leaveTour()}>{$t("tourcard.not_now")}</button>
          <span class="wt-sp" />
          <button class="wt-btn go big" onClick={() => startSteps()}>{r.records.length ? $t("tourcard.go_on") : $t("tourcard.start")} <Icon name="chevronRight" /></button>
        </div>
      </div>
    </div>
  );
}

/** After the last step: what was done, the questions one at a time, and the record. */
function FinishCard({ r }: { r: Running }) {
  const t = r.entry.tour;
  const qs = t.finish.questions;
  const [qi, setQi] = useState(0);
  const [picked, setPicked] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const q = qs[qi];
  const choices = q ? shuffled([q.right, ...q.wrong], `${t.title}#${qi}`) : [];
  const minutes = Math.max(1, Math.round((Date.now() - r.startedAt) / 60000));
  const skipped = r.records.filter((x) => x.skipped).length;
  return (
    <div class="wt-splash-wrap">
      <div class="wt-splash finish" role="dialog" aria-modal="true" aria-labelledby="wt-fin-h">
        <div class="wt-eyebrow">{$t("tourcard.finished_took", { minutes })}{skipped ? ` · ${$t("tourcard.steps_skipped", { n: skipped })}` : ""}</div>
        <h1 id="wt-fin-h" tabIndex={-1}><span class="wt-done" aria-hidden="true"><Icon name="check" /></span> {t.title}</h1>
        {t.finish.text.length > 0 && <div class="wt-text"><StepText text={t.finish.text} /></div>}
        {skipped > 0 && <p class="wt-note" role="note">{$t("tourcard.skipped_note", { n: skipped, steps: r.records.filter((x) => x.skipped).map((x) => x.title).join(", ") })}</p>}
        {q && (
          <section class="wt-quiz" aria-label={$t("tourcard.question_of", { n: qi + 1, total: qs.length })}>
            <div class="wt-eyebrow">{$t("tourcard.check_understanding", { n: qi + 1, total: qs.length })}</div>
            <p class="q">{q.text}</p>
            <div class="wt-answers" role="radiogroup">
              {choices.map((c) => (
                <button role="radio" aria-checked={picked === c} disabled={picked !== null}
                  class={picked === null ? "" : c === q.right ? "right" : c === picked ? "wrong" : ""} onClick={() => { setPicked(c); r.answers[qi] = c === q.right; }}>{c}</button>
              ))}
            </div>
            {picked !== null && <p class={picked === q.right ? "wt-good" : "wt-warn"} role="status"><b>{picked === q.right ? $t("tourcard.right") : $t("tourcard.not_quite")}</b> {q.why}</p>}
            {picked !== null && qi + 1 < qs.length && <button class="wt-btn" onClick={() => { setQi(qi + 1); setPicked(null); }}>{$t("tourcard.next_question")}</button>}
          </section>
        )}
        {cardNote.value?.(r)}
        <div class="wt-nav">
          <button class="wt-btn" onClick={() => void saveRecord().then(setSaved)}>{$t("tourcard.save_record")}</button>
          {saved && <span class="wt-count" role="status">{saved}</span>}
          <span class="wt-sp" />
          <button class="wt-btn go big" onClick={() => leaveTour(true)}>{$t("tourcard.close")}</button>
        </div>
      </div>
    </div>
  );
}

/** The same order every time for the same question, so going back doesn't reshuffle it. */
/** "1 step", "3 steps". */
/** "Step 3 of 12" with the step's number in bold, in the language's own word order. */
function boldStep(step: number, total: number) {
  const [before, after = ""] = $t("tourcard.step_of", { step: "\u0001", total }).split("\u0001");
  return <>{before}<b>{step}</b>{after}</>;
}

function stepsText(n: number): string { return $t("tourcard.steps_n", { n }); }

function shuffled<T>(xs: T[], seed: string): T[] {
  let h = 2166136261;
  for (const ch of seed) h = Math.imul(h ^ ch.charCodeAt(0), 16777619);
  const out = xs.slice();
  for (let i = out.length - 1; i > 0; i--) { h = Math.imul(h ^ (h >>> 13), 1274126177); const j = Math.abs(h) % (i + 1); [out[i], out[j]] = [out[j], out[i]]; }
  return out;
}

/** What the host adds to a step's or the finish card: nothing in the app. A model exported as a
 * web page (src/web) says what its steps that open models mean there, and links a series' parts. */
export const cardNote = signal<((r: Running) => ComponentChildren) | null>(null);

export function TourOverlay() {
  const r = activeTour.value;
  // Esc pauses the walkthrough (a chip says how to go on), unless a dialog of the app's own is open
  // over it, which Esc closes first. Leave is its own button.
  useEffect(() => {
    if (!r) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if ([...document.querySelectorAll('[aria-modal="true"]')].some((d) => !d.closest(".tour-layer"))) return;
      e.preventDefault(); e.stopPropagation();
      if (!activeTour.value?.paused) pauseTour(true);
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [!!r]);
  // F8 brings the keys into the card (its heading, so Tab goes on to the card's buttons), or into the
  // paused chip's Go on button, from wherever focus is in the app.
  useEffect(() => {
    if (!r) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== "F8" || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
      const into = document.querySelector<HTMLElement>(".tour-layer .wt-studio[role=dialog] h2, .tour-layer .wt-splash h1, .tour-layer .wt-chip .wt-btn");
      if (!into) return;
      e.preventDefault();
      into.focus();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [!!r]);
  // Pausing (Esc or the button) leaves the keys on Go on, not on a control that has just been dimmed.
  useEffect(() => {
    if (r?.paused) document.querySelector<HTMLElement>(".tour-layer .wt-chip .wt-btn.go")?.focus();
  }, [!!r?.paused]);
  if (!r) return null;
  if (r.phase === "goal") return <GoalCard r={r} />;
  if (r.phase === "finish") return <FinishCard r={r} />;
  if (r.paused) return <PausedChip r={r} />;
  return <StepCard key={r.entry.id} r={r} />;
}
