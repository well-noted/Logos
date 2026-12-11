import { type LegendCtx } from "./context";

/** The panel's title and close button, and the line that says only the picture changes. */
export function PanelHead({ c }: { c: LegendCtx }) {
  const { props } = c;
  return (
    <>
      <div class="lp-head">
        <b>Legend and labels</b>
        <button class="lp-close" onClick={props.onClose} aria-label="Close this panel" title="Close">×</button>
      </div>
      <p class="lp-top">These change only the words and colors of the picture, never the model's results.</p>
    </>
  );
}
