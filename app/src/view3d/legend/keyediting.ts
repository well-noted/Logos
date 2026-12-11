import { useEffect, useState } from "preact/hooks";
import { type HintClass } from "../hintdoc";
import { type KeyEdit } from "./support";
import { type S2 } from "./context";

/** The Colors tab: the lines of the key, and the kinds of land the picked variable takes. */
export function useKeyEditing(c: Pick<S2, "props" | "doc" | "tab" | "setTab" | "edit">) {
  const { props, doc, tab, setTab, edit } = c;
  // ---- the key ----
  const [cv, setCv] = useState<string>(doc.classes[0]?.variable ?? props.colorVar ?? props.patchVars[0] ?? "");

  const [values, setValues] = useState<number[] | null | undefined>(undefined);

  const [focusKey, setFocusKey] = useState<string | null>(null);

  useEffect(() => {
    const f = props.focus;
    if (!f) return;
    setTab("colors");
    if ("key" in f) setFocusKey(f.key);
    else { setCv(f.variable); setFocusKey(`class:${f.variable.toLowerCase()}:${f.value}`); }
  }, [props.focus]);

  useEffect(() => { window.setTimeout(() => document.querySelector(".lp-focus")?.scrollIntoView({ block: "center", behavior: "smooth" }), 80); }, [focusKey, tab]);

  useEffect(() => {
    let gone = false;
    setValues(undefined);
    if (cv) void props.readValues(cv).then((v) => { if (!gone) setValues(v); }).catch(() => { if (!gone) setValues(null); });
    return () => { gone = true; };
  }, [cv]);

  const keyName = (e: KeyEdit) => e.kind === "class" ? `class:${e.variable.toLowerCase()}:${e.value}` : e.kind === "tint" || e.kind === "lines" ? `${e.kind}:${e.i}` : e.kind;

  const setKeyLabel = (e: KeyEdit, label: string, was: string) => edit((d) => {
    if (e.kind === "class") {
      const i = d.classes.findIndex((c) => c.variable.toLowerCase() === e.variable.toLowerCase() && c.value === e.value);
      if (i >= 0) { if (label.trim()) d.classes[i].label = label; else d.classes.splice(i, 1); }
      else if (label.trim()) d.classes.push({ variable: e.variable, value: e.value, label, style: "ground" });
      if (d.classes.length && !d.look) d.look = true;
    } else if (e.kind === "tint" && d.tints[e.i] && label.trim()) d.tints[e.i].label = label;
    else if (e.kind === "lines" && d.lines[e.i] && label.trim()) d.lines[e.i].label = label;
    else if (e.kind === "haze" && d.haze && label.trim()) d.haze.label = label;
    else if (e.kind === "agents") d.agents = label.trim() || null;
    else if (e.kind === "river") d.riverLabel = label.trim() || null;
  }, { key: `name:${keyName(e)}`, text: `"${was}" renamed "${label}"` });

  const setKeyColor = (e: KeyEdit, color: string, label: string) => edit((d) => {
    if (e.kind === "class") {
      const i = d.classes.findIndex((c) => c.variable.toLowerCase() === e.variable.toLowerCase() && c.value === e.value);
      if (i >= 0) d.classes[i].style = color;
    } else if (e.kind === "tint" && d.tints[e.i]) d.tints[e.i].color = color;
    else if (e.kind === "lines" && d.lines[e.i]) d.lines[e.i].color = color;
    else if (e.kind === "haze" && d.haze) d.haze.color = color;
  }, { key: `color:${keyName(e)}`, text: `a new color for "${label}"` });

  const mine = doc.classes.filter((c) => c.variable.toLowerCase() === cv.toLowerCase());

  const unnamed = (values ?? []).filter((v) => !mine.some((c) => c.value === v));

  const editClass = (value: number, patch: Partial<HintClass>) => edit((d) => {
    const i = d.classes.findIndex((c) => c.variable.toLowerCase() === cv.toLowerCase() && c.value === value);
    const cur: HintClass = i >= 0 ? d.classes[i] : { variable: cv, value, label: "", style: "ground" };
    const next = { ...cur, ...patch };
    if (!next.label.trim()) { if (i >= 0) d.classes.splice(i, 1); }
    else if (i >= 0) d.classes[i] = next;
    else { d.classes.push(next); d.classes.sort((a, b) => (a.variable === b.variable ? a.value - b.value : 0)); }
    if (d.classes.length && !d.look) d.look = true;
  }, { key: `name:class:${cv.toLowerCase()}:${value}`, text: `a name for kind ${value}: "${patch.label ?? ""}"` });

  // ---- labels ----
  const [openLabel, setOpenLabel] = useState<number | null>(null);
  return { cv, setCv, values, focusKey, keyName, setKeyLabel, setKeyColor, mine, unnamed, editClass, openLabel, setOpenLabel };
}
