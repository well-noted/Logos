import { CHANGE_LABEL, withDependents, withNeeds } from "../../flow/proposals";
import { type FlowViewCtx } from "./context";

/** The chart edits waiting for approval, as cards under the chart. */
export function ProposalCards({ c }: { c: FlowViewCtx }) {
  const { level, busy, items, decide, waiting } = c;
  return (
    <>
      {waiting && waiting.items.length > 0 && (
        <section class="card stack proposals" aria-label="Chart edits waiting">
          <div class="title">Chart edits waiting</div>
          <p class="muted small">Proposed by {waiting.by}. On the chart they are drawn faintly; removals are dashed.
            {level !== "edit" && " Approving needs Edit; this phone may dismiss them."}</p>
          {waiting.items.map((p) => (
            <div key={p.id} class="proposal-item">
              <div>{p.summary}</div>
              <div class="muted small">{CHANGE_LABEL[p.kind] ?? p.kind}{p.needs.length ? " · needs an earlier one" : ""}</div>
              <div class="row">
                <button class="small" disabled={busy} onClick={() => void decide([], withDependents(items, [p.id]))}>Dismiss</button>
                <button class="small primary" disabled={busy || level !== "edit"} onClick={() => void decide(withNeeds(items, [p.id]), [])}>Approve</button>
              </div>
            </div>
          ))}
          {waiting.items.length > 1 && (
            <div class="row">
              <button disabled={busy} onClick={() => void decide([], items.map((p) => p.id))}>Dismiss all</button>
              <button class="primary" disabled={busy || level !== "edit"} onClick={() => void decide(items.map((p) => p.id), [])}>Approve all</button>
            </div>
          )}
        </section>
      )}
    </>
  );
}
