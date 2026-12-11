import { type FlowCtx } from "./context";

/** The note over the canvas while the assistant's edits to the chart wait for the user. */
export function ProposalNote({ c }: { c: FlowCtx }) {
  const { view, merged, items, decide } = c;
  if (!(merged && view?.proposals)) return null;
  return (
    <div class="fc-proposals" role="status" aria-label="Proposed chart edits">
      <p>
        {view.proposals.by[0].toUpperCase() + view.proposals.by.slice(1)} proposes {items.length === 1 ? "an edit" : `${items.length} edits`} to the chart.
        {items.length > merged.chart.length && " Translucent blocks and edges wait for you: ✓ approves one, ✕ dismisses it."}
        {" "}Nothing is in the diagram file until you approve.
      </p>
      {merged.chart.map((p) => (
        <p class="fc-pchart">
          <b>{p.summary}.</b>
          <button class="btn small primary" aria-label={`Approve: ${p.summary}`} onClick={() => void decide([p.id], [])}>✓ Approve</button>
          <button class="btn small" aria-label={`Dismiss: ${p.summary}`} onClick={() => void decide([], [p.id])}>✕ Dismiss</button>
        </p>
      ))}
    </div>
  );
}
