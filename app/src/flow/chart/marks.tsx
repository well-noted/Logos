import { type ChartSettings, type LegendItem } from "../shapes";
import { MarkGlyph, ShapeMark } from "../concept";
import { type Drawn, type Proposal, withDependents, withNeeds } from "../proposals";
import { type Block, type Behavior } from "../types";

/** The approve (✓) and dismiss (✕) buttons beside a proposed block or edge. Approving takes
 * along the proposals it needs; dismissing takes along the proposals that need it. */
export function ProposalButtons({ x, y, pr, items, onDecide }: {
  x: number; y: number; pr: Drawn; items: Proposal[]; onDecide: (approve: number[], dismiss: number[]) => Promise<void>;
}) {
  const names = (ids: number[]) => items.filter((p) => ids.includes(p.id)).map((p) => p.summary).join("; ");
  const others = (all: number[]) => all.filter((i) => !pr.ids.includes(i));
  const alsoApproves = others(withNeeds(items, pr.ids)), alsoDismisses = others(withDependents(items, pr.ids));
  const button = (ok: boolean, dy: number) => {
    const label = `${ok ? "Approve" : "Dismiss"}: ${names(pr.ids)}`;
    const more = ok ? alsoApproves : alsoDismisses;
    const act = () => void (ok ? onDecide(pr.ids, []) : onDecide([], pr.ids));
    return (
      <g class={`fc-pbtn ${ok ? "ok" : "no"}`} transform={`translate(0 ${dy})`} role="button" tabIndex={0} aria-label={label}
        onPointerDown={(e) => e.stopPropagation()} onClick={(e) => { e.stopPropagation(); act(); }}
        onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); act(); } }}>
        <circle cx={9} cy={9} r={9} />
        <text x={9} y={13.5} text-anchor="middle">{ok ? "✓" : "✕"}</text>
        <title>{label}{more.length ? `\nAlso ${ok ? "approves what it needs" : "dismisses what needs it"}: ${names(more)}` : ""}</title>
      </g>
    );
  };
  return <g transform={`translate(${x} ${y})`}>{button(true, 0)}{button(false, 22)}</g>;
}

/** An influence's sign: a disc on its line with a thick + or −, which can't be taken for one of
 * the line's dashes. */
export function SignBadge({ sign, x, y }: { sign: "+" | "-"; x: number; y: number }) {
  return (
    <g class={`fc-sign fc-e-influences fc-sign-${sign === "+" ? "plus" : "minus"}`} transform={`translate(${x} ${y})`}>
      <title>{sign === "+" ? "More of one means more of the other" : "More of one means less of the other"}</title>
      <circle r="7.5" />
      <path d={sign === "+" ? "M-4 0H4M0 -4V4" : "M-4 0H4"} />
    </g>
  );
}

export function LegendEntry({ it, chart }: { it: LegendItem; chart: ChartSettings }) {
  const m = it.mark;
  return (
    <g transform={`translate(${it.x} ${it.y})`}>
      {"shape" in m ? <ShapeMark shape={m.shape} kind={m.kind} color={chart.colors?.[m.kind]} x={0} y={3} />
        : "edge" in m ? (m.edge === "influences"
          ? <><path class="fc-edge fc-e-influences" d="M0 10H22" /><SignBadge sign="+" x={11} y={10} /></>
          : <path class={`fc-edge fc-e-${m.edge}`} d="M0 10H22" />)
        : "code" in m ? <rect class={`fc-lcode fc-${m.code}`} x="5" y="5" width="12" height="9" rx="2" />
        : "route" in m ? <path class={`fc-edge fc-route fc-${m.route}`} d="M0 10H22" />
        : "glyph" in m ? <MarkGlyph mark={m.glyph} x={4} y={5} />
        : <path class="fc-ldashed" d="M0 10H22" />}
      <text class="fc-ltext" x="28" y="14">{it.label}</text>
    </g>
  );
}

/** What a behavior row holds: the paradigm, its options, and every name folded into the row. */
export function BehaviorDetails({ b }: { b: Behavior }) {
  const lists: [string, string[]][] = [
    ["Settings (sliders)", b.settings], ["Variables of each agent", b.variables],
    ["Procedures and reporters", b.procedures], ["Outputs (monitors, plots, BehaviorSpace)", b.outputs],
  ];
  return (
    <div class="fc-behavior-details">
      <p class="muted small">
        A behavior module Logos generated into behavior.nls from behavior.toml. It is drawn as this row; the lines to it
        are the model's steps that run it and the reporters it asks.
      </p>
      <dl>
        {b.paradigm && <><dt>Decision model</dt><dd>{b.paradigm}</dd></>}
        {(b.paradigms?.length ?? 0) > 1 && <><dt>Can also be</dt><dd>{b.paradigms!.filter((p) => p !== b.paradigm).join(", ")}</dd></>}
        {(b.options?.length ?? 0) > 0 && <><dt>Chooses</dt><dd>{b.options!.join(", ")}</dd></>}
      </dl>
      {lists.filter(([, names]) => names.length).map(([title, names]) => (
        <details>
          <summary>{title}: {names.length}</summary>
          <ul class="mono small">{names.map((n) => <li>{n}</li>)}</ul>
        </details>
      ))}
    </div>
  );
}

/** A mark on the corner of a block whose code is likely a mistake, with the warning as its tooltip. */
export function WarnMark({ b }: { b: Block }) {
  if (!b.warning) return null;
  return (
    <g class="fc-warnmark" transform={`translate(${b.width} 0)`}>
      <circle r="8" />
      <text y="4" text-anchor="middle">!</text>
      <title>{b.warning}</title>
    </g>
  );
}
