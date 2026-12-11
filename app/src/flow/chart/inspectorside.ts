import { useEffect, useState } from "preact/hooks";
import { conceptKindOf } from "../shapes";
import { isNote } from "../textui";
import { type S11 } from "./context";

/** An inspector opens over the canvas on the side away from what was selected, and the canvas pans that out from under it if it would still be covered: a click never narrows or covers what was clicked. */
export function useInspectorSide(c: Pick<S11,
  "selected" | "noteDetails" | "picked" | "zoom" | "pan" | "setPan" | "host" | "byId" | "pos" | "rect">) {
  const { selected, noteDetails, picked, zoom, pan, setPan, host, byId, pos, rect } = c;
  // An inspector opens over the canvas, on the side away from what was selected, and the canvas
  // pans that out from under it if it would still be covered: a click never narrows or covers
  // what was clicked.
  const selBlock = selected ? byId.get(selected) : undefined;
  const inspecting = !!selBlock && picked.length < 2 && (conceptKindOf(selBlock) ? !isNote(selBlock) || noteDetails : true);
  const [inspectorSide, setInspectorSide] = useState<"left" | "right">("right");
  useEffect(() => {
    const el = host.current;
    if (!inspecting || !selBlock || !el) return;
    const r = rect(selBlock.id) ?? { ...pos(selBlock), w: selBlock.width, h: selBlock.height };
    const left = pan.x + r.x * zoom, right = left + r.w * zoom, room = el.clientWidth, panel = 300;
    const side = (left + right) / 2 > room / 2 ? "left" : "right";
    setInspectorSide(side);
    const dx = side === "right" ? Math.min(0, room - panel - 12 - right) : Math.max(0, panel + 12 - left);
    if (dx) setPan((p) => ({ ...p, x: p.x + dx }));
  }, [selected, inspecting]);
  return { inspectorSide };
}
