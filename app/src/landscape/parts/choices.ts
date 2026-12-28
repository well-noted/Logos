import { useEffect } from "preact/hooks";
import { FLAT, automaticChoice, declaredView3d } from "../logic";
import { type S1 } from "./context";

/** The first choices of height and color, made once the model's variables are known. */
export function useFirstChoices(c: Pick<S1,
  "m" | "own" | "hintNames" | "heightVar" | "setHeightVar" | "colorVar" | "setColorVar" | "firstFor" | "chosen" | "noDataSeen">) {
  const { m, own, hintNames, heightVar, setHeightVar, colorVar, setColorVar, firstFor, chosen, noDataSeen } = c;
  // The first choices, once the model's variables are known.
  useEffect(() => {
    // What the model's code asks for (`; @view3d height=... color=...`) comes first.
    const asked = declaredView3d(m?.code ?? "", hintNames);
    // Another model opened in the same window chooses its own variables: the last model's may not exist in this one.
    const fresh = firstFor.current !== m?.id;
    firstFor.current = m?.id ?? null;
    // New code may give a variable another kind of value, so every one is a candidate again.
    chosen.current.unfit.clear(); noDataSeen.current.clear();
    const auto = automaticChoice(own, chosen.current.unfit);
    if (heightVar === null || fresh || (heightVar !== FLAT && !hintNames.includes(heightVar))) {
      chosen.current.height = asked.height ? null : auto.height;
      setHeightVar(asked.height ?? auto.height);
    }
    if (colorVar === null || fresh || !hintNames.includes(colorVar)) {
      chosen.current.color = asked.color ? null : auto.color;
      setColorVar(asked.color ?? auto.color);
    }
  }, [own.join("|"), hintNames.join("|"), m?.id]);
}
