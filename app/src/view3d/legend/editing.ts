import { useEffect } from "preact/hooks";
import { parseHintDoc, writeHints, type HintDoc } from "../hintdoc";
import { noteChange, saveLine, type Change } from "../legendlogic";
import { type S1 } from "./context";

/** Changing the hints in the model's code, each change an undo step, and saving the model. */
export function useHintEditing(c: Pick<S1,
  "props" | "codeRef" | "changes" | "setChanges" | "saved" | "setSaved" | "setSaving" | "wasDirty">) {
  const { props, codeRef, changes, setChanges, saved, setSaved, setSaving, wasDirty } = c;
  useEffect(() => {
    if (wasDirty.current && !props.dirty && changes.length) { setSaved({ at: "just now", list: changes.map((c) => c.text) }); setChanges([]); }
    wasDirty.current = props.dirty;
  }, [props.dirty]);

  /** Changes the hints: the code is read again each time, so a change that arrives late never undoes another. */
  const edit = (f: (d: HintDoc) => void, change?: Change) => {
    const d = parseHintDoc(codeRef.current);
    f(d);
    const next = writeHints(codeRef.current, d);
    if (next !== codeRef.current) {
      codeRef.current = next;
      props.setCode(next);
      if (change) { setChanges((c) => noteChange(c, change)); setSaved(null); }
    }
  };

  const save = async () => {
    setSaving(true);
    const list = changes.map((c) => c.text);
    if (await props.onSave()) { setSaved({ at: "just now", list }); setChanges([]); }
    setSaving(false);
  };

  useEffect(() => {
    const k = (e: KeyboardEvent) => { if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s" && changes.length) { e.preventDefault(); e.stopPropagation(); void save(); } };
    window.addEventListener("keydown", k, true);
    return () => window.removeEventListener("keydown", k, true);
  }, [changes]);

  const line = saveLine({ changes, saved, dirty: props.dirty });
  return { edit, save, line };
}
