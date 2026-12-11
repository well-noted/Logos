import { useState } from "preact/hooks";
import { isReader, refWord } from "../../landscape/publicview";
import { type S5 } from "./context";

/** The More tab: the counts the title shows, and the recording the model's reference line names. */
export function useMoreTab(c: Pick<S5, "doc">) {
  const { doc } = c;
  // ---- more ----
  const [pendingCount, setPendingCount] = useState({ label: "", part: "", whole: "" });

  const [recAt, setRecAt] = useState("");

  const refExtended = !!doc.reference && (refWord(doc.reference.scenario)?.kind !== "setting" || (refWord(doc.reference.scenario) as { fixed: unknown }).fixed !== null || doc.reference.others.some((x) => { const r = refWord(x); return !r || r.kind !== "setting" || r.fixed !== null; }));

  const [recBusy, setRecBusy] = useState(false);

  const [recSaid, setRecSaid] = useState<{ ok: boolean; text: string } | null>(null);

  const countBad = (pendingCount.part && !isReader(pendingCount.part)) || (pendingCount.whole && !isReader(pendingCount.whole));
  return { pendingCount, setPendingCount, recAt, setRecAt, refExtended, recBusy, setRecBusy, recSaid, setRecSaid, countBad };
}
