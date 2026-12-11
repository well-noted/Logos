import { useEffect, useState } from "preact/hooks";
import { type HintScenario } from "../hintdoc";
import { isSwitch, moveAbove, ruleNow, tryIt } from "../legendlogic";
import { type S3 } from "./context";

/** The Title tab: the settings the title shows, the rules that name a case, and trying a rule out. */
export function useTitleRules(c: Pick<S3, "props" | "doc" | "tab" | "edit">) {
  const { props, doc, tab, edit } = c;
  // ---- title ----
  const [now, setNow] = useState<Map<string, number>>(new Map());

  const ruleNames = [...new Set([...doc.scenarios.map((s) => s.name), ...doc.shows.map((s) => s.name)])];

  useEffect(() => {
    if (!ruleNames.length) return;
    let gone = false;
    void props.readNumbers(ruleNames).then((m) => { if (!gone) setNow(m); }).catch(() => {});
    return () => { gone = true; };
  }, [props.tick, ruleNames.join("|"), tab]);

  const win = ruleNow(doc.scenarios, now);

  const [editRule, setEditRule] = useState<number | null>(null);

  const [newRule, setNewRule] = useState<number | null>(null);

  const [tryName, setTryName] = useState<string>("");

  const [tryValue, setTryValue] = useState<string>("");

  /** What a title rule can test: the model's settings, and the names its rules and title already use (a global kept in an included file, say). */
  const ruleVars = [...new Set([...doc.shows.map((x) => x.name), ...doc.scenarios.map((x) => x.name), ...props.settingVars])];

  const numberNames = ruleVars.filter((n) => !isSwitch(n));

  const tryN = tryName || doc.scenarios.find((s) => !isSwitch(s.name))?.name || numberNames[0] || "";

  const tried = tryValue.trim() !== "" && Number.isFinite(Number(tryValue)) ? tryIt(doc.scenarios, now, tryN, Number(tryValue)) : undefined;

  const setRule = (i: number, patch: Partial<HintScenario>, text: string) => edit((d) => { if (d.scenarios[i]) d.scenarios[i] = { ...d.scenarios[i], ...patch }; }, { key: `rule:${i}`, text });

  const moveRule = (i: number, j: number) => edit((d) => { d.scenarios = moveAbove(d.scenarios, i, j); }, { key: `order:${Date.now()}`, text: `rule ${i + 1} moved to ${j + 1}` });
  return { now, win, editRule, setEditRule, newRule, setNewRule, setTryName, tryValue, setTryValue, ruleVars, numberNames, tryN, tried, setRule, moveRule };
}
