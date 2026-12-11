import { useEffect, useState } from "preact/hooks";
import { type EdgeShow, defaultShow, type KindShow, defaultKinds } from "../types";

/** What the Show and Code menus choose: the kinds of edge and block drawn, which view the chart is in, which menu is open. */
export function useChartOptions() {
  const [show, setShow] = useState<EdgeShow>(defaultShow);
  const [kinds, setKinds] = useState<KindShow>(defaultKinds);
  const [showHidden, setShowHidden] = useState(false);
  // The Flowchart's views: the concept chart alone, the
  // high-level flow of a time step; or the code with it. A model with a concept chart opens on it.
  // Whether the Concept view draws the chart's agent types and states (Show menu).
  const [conceptStates, setConceptStates] = useState(true);
  const [viewChoice, setViewChoice] = useState<"concept" | "code" | null>(null);
  const [entry, setEntry] = useState<string | null>(null);
  // The bar's menus: the chart picker's, Export, Show (the kinds of edge and block to
  // draw) and Code.
  const [menu, setMenu] = useState<"chart" | "export" | "show" | "code" | null>(null);
  const [chartOpen, setChartOpen] = useState(false);
  // A menu closes on a click away.
  useEffect(() => {
    if (!menu) return;
    const away = (e: PointerEvent) => { if (!(e.target as Element).closest?.(".fc-showwrap")) setMenu(null); };
    document.addEventListener("pointerdown", away, true);
    return () => document.removeEventListener("pointerdown", away, true);
  }, [menu]);
  return { show, setShow, kinds, setKinds, showHidden, setShowHidden, conceptStates, setConceptStates, viewChoice, setViewChoice, entry, setEntry, menu, setMenu, chartOpen, setChartOpen };
}
