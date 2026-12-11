import { type FlowViewCtx } from "./context";

/** The line about watching the flow, with its button, and what went wrong. */
export function WatchBar({ c }: { c: FlowViewCtx }) {
  const { watching, running, busy, note, watch, canWatch } = c;
  return (
    <>
      <div class="row watchbar">
        <span class="small watchtext">
          {watching ? (running ? "Watching the flow: the steps running are outlined." : "Watching the flow.") : "Watch the flow to see which steps run, and the values, while the model runs."}
        </span>
        {canWatch && (
          <button class="small" disabled={busy} aria-pressed={watching} onClick={() => void watch(!watching)}>
            {watching ? "Stop watching" : "Watch"}
          </button>
        )}
      </div>
      {note && <p class="err small" role="alert">{note}</p>}
    </>
  );
}
