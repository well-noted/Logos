import { type LegendCtx } from "./context";

/** The tabs: Colors, Labels, Title, River and canals, and More. */
export function PanelTabs({ c }: { c: LegendCtx }) {
  const { hasWater, tab, setTab } = c;
  return (
    <div class="lp-tabs" role="tablist" aria-label="What to change">
      {/* Each tab by its own anchor, for the walkthroughs. */}
      <button role="tab" aria-selected={tab === "colors"} class={tab === "colors" ? "on" : ""} data-tour="landscape.panel-colors" onClick={() => setTab("colors")}>Colors</button>
      <button role="tab" aria-selected={tab === "labels"} class={tab === "labels" ? "on" : ""} data-tour="landscape.panel-labels" onClick={() => setTab("labels")}>Labels</button>
      <button role="tab" aria-selected={tab === "title"} class={tab === "title" ? "on" : ""} data-tour="landscape.panel-title" onClick={() => setTab("title")}>Title</button>
      {hasWater && <button role="tab" aria-selected={tab === "water"} class={tab === "water" ? "on" : ""} data-tour="landscape.panel-water" onClick={() => setTab("water")}>River and canals</button>}
      <button role="tab" aria-selected={tab === "more"} class={tab === "more" ? "on" : ""} data-tour="landscape.panel-more" onClick={() => setTab("more")}>More</button>
    </div>
  );
}
