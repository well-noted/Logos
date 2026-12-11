import { type FlowCtx } from "./context";

/** What went wrong reading the model, and blocks the diagram file keeps that the code no longer has. */
export function Notices({ c }: { c: FlowCtx }) {
  const { view, error, d, forgetMissing } = c;
  if (!(view?.problem || (d?.missing.length ?? 0) > 0 || (view?.unreadIncludes.length ?? 0) > 0 || error)) return null;
  return (
    <div class="fc-notes" role="status">
      {error && <p class="err">{error}</p>}
      {view?.problem && <p class="err">{view.problem} The diagram is laid out from scratch, and moves are not saved until the file is fixed or removed.</p>}
      {view && view.unreadIncludes.length > 0 && <p>Not read: {view.unreadIncludes.join(", ")} (listed in <code>__includes</code> but not found).</p>}
      {d && d.missing.length > 0 && (
        <p>
          {d.missing.length === 1 ? "1 block in the diagram file is" : `${d.missing.length} blocks in the diagram file are`} no longer in the code
          ({d.missing.slice(0, 4).map((id) => id.replace(/^[a-z]+:/, "").toLowerCase()).join(", ")}{d.missing.length > 4 ? ", ..." : ""}).
          {" "}<button class="link-btn small" onClick={() => void forgetMissing()}>Forget them</button>
        </p>
      )}
    </div>
  );
}
