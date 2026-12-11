import { useMemo, useRef, useState } from "preact/hooks";
import { parseHintDoc } from "../hintdoc";
import { likelyRiver, plainName, type Change } from "../legendlogic";
import { type PanelTab } from "./support";
import { type S0 } from "./context";

/** The panel's own state: the code's hints as parsed, the tab open, and what has been changed and saved. */
export function useLegendState(c: Pick<S0, "props">) {
  const { props } = c;
  const codeRef = useRef(props.code);

  codeRef.current = props.code;

  const doc = useMemo(() => parseHintDoc(props.code), [props.code]);

  const plain = (n: string) => plainName(n, doc.shows);

  const riverGuess = likelyRiver(props.patchVars);

  const hasWater = !!(doc.water || doc.riverWhere || riverGuess);

  const [tab, setTab] = useState<PanelTab>("colors");

  // ---- changes and saving ----
  const [changes, setChanges] = useState<Change[]>([]);

  const [saved, setSaved] = useState<{ at: string; list: string[] } | null>(null);

  const [saving, setSaving] = useState(false);

  // Saved from somewhere else (Ctrl+S, the File menu): the list is saved with it.
  const wasDirty = useRef(props.dirty);
  return { codeRef, doc, plain, riverGuess, hasWater, tab, setTab, changes, setChanges, saved, setSaved, saving, setSaving, wasDirty };
}
