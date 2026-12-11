import { Details } from "./support";
import { type FlowViewCtx } from "./context";

/** What a tapped block is. */
export function DetailsSlot({ c }: { c: FlowViewCtx }) {
  const { level, onShowCode, setSelected, d, proposedBlock, shownValue, sel } = c;
  return (
    <>
      {sel && <Details b={sel} d={d} value={shownValue(sel.code ?? sel.id)} drawn={proposedBlock(sel.id)} canMove={level === "edit"}
        onShowCode={onShowCode} onClose={() => setSelected(null)} />}
    </>
  );
}
