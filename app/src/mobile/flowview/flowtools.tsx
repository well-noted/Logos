import { type FlowViewCtx } from "./context";

/** The row of Concept and Code, and zoom and Fit. */
export function FlowTools({ c }: { c: FlowViewCtx }) {
  const { setChoice, fitted, anyConcept, conceptView, fit, zoomBy } = c;
  return (
    <>
      <div class="row flow-tools">
        {anyConcept && (
          <div class="segmented small-seg" role="tablist" aria-label="What the chart shows">
            <button role="tab" aria-selected={conceptView} onClick={() => { setChoice("concept"); fitted.current = false; }}>Concept</button>
            <button role="tab" aria-selected={!conceptView} onClick={() => { setChoice("code"); fitted.current = false; }}>Code</button>
          </div>
        )}
        <button class="small" aria-label="Zoom out" onClick={() => zoomBy(1 / 1.3)}>−</button>
        <button class="small" onClick={() => fit()}>Fit</button>
        <button class="small" aria-label="Zoom in" onClick={() => zoomBy(1.3)}>+</button>
      </div>
    </>
  );
}
