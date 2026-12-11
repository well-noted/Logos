import { useEffect } from "preact/hooks";
import { declaredView3d, defaultColorVariable, defaultHeightVariable } from "../logic";
import { type S1 } from "./context";

/** The first choices of height and color, made once the model's variables are known. */
export function useFirstChoices(c: Pick<S1,
  "m" | "own" | "hintNames" | "heightVar" | "setHeightVar" | "colorVar" | "setColorVar" | "firstFor">) {
  const { m, own, hintNames, heightVar, setHeightVar, colorVar, setColorVar, firstFor } = c;
  // The first choices, once the model's variables are known.
  useEffect(() => {
    // What the model's code asks for (`; @view3d height=... color=...`) comes first.
    const asked = declaredView3d(m?.code ?? "", hintNames);
    const height = asked.height ?? defaultHeightVariable(own);
    // Another model opened in the same window chooses its own variables: the last model's may not exist in this one.
    const fresh = firstFor.current !== m?.id;
    firstFor.current = m?.id ?? null;
    if (heightVar === null || fresh || !hintNames.includes(heightVar)) setHeightVar(height ?? own[0] ?? "pxcor");
    if (colorVar === null || fresh || !hintNames.includes(colorVar)) setColorVar(asked.color ?? defaultColorVariable(own, height));
  }, [own.join("|"), hintNames.join("|"), m?.id]);
}
