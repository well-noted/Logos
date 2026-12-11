import { useRef, useState } from "preact/hooks";
import { parseHintDoc, type HintWater } from "../hintdoc";
import { isReader } from "../../landscape/publicview";
import { NO_WATER } from "./support";
import { type S4 } from "./context";

/** The River and canals tab: the river's rule, the canals, and the reporter that decides them. */
export function useWaterEditing(c: Pick<S4, "props" | "doc" | "edit">) {
  const { props, doc, edit } = c;
  // ---- water ----
  const w: HintWater = doc.water ?? NO_WATER;

  const riverMode = doc.riverWhere ? "rule" : w.river ? "number" : "none";

  const canalsOn = !!(w.canal || w.order || w.flow || w.names);

  const [canalsAsked, setCanalsAsked] = useState<boolean | null>(null);

  const showCanals = canalsAsked ?? canalsOn;

  const [riverOpen, setRiverOpen] = useState(riverMode === "none");

  /** The model came with its own river rule (its author's): the panel offers to keep it, and does not steer people away from it. */
  const ownRule = useRef(!!parseHintDoc(props.code).riverWhere).current;

  const setWater = (patch: Partial<HintWater>, text: string) => edit((d) => {
    const n = { ...(d.water ?? NO_WATER), ...patch };
    d.water = n.river || n.canal || n.order || n.flow || n.names ? n : null;
  }, { key: `water:${Object.keys(patch).join(",")}`, text });

  const [reporter, setReporter] = useState(doc.riverWhere?.reporter ?? "");

  const reporterBad = reporter.trim() !== "" && !isReader(reporter);
  return { w, riverMode, canalsOn, setCanalsAsked, showCanals, riverOpen, setRiverOpen, ownRule, setWater, reporter, setReporter, reporterBad };
}
