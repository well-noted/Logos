import { api } from "../api";
import { type S5 } from "./context";

/** What the buttons do: watching the flow, and approving or dismissing the chart edits waiting. */
export function useFlowActions(c: Pick<S5,
  "id" | "setWatching" | "setRunning" | "setValues" | "setBusy" | "setNote" | "load" | "shownChart">) {
  const { id, setWatching, setRunning, setValues, setBusy, setNote, load, shownChart } = c;
  const watch = async (on: boolean) => {
    setBusy(true);
    setNote(null);
    try {
      setValues({});
      await api("POST", "/api/flow/watch", { id, chart: shownChart, on });
      setWatching(on);
      if (!on) setRunning(null);
    } catch (e) { setNote(e instanceof Error ? e.message : String(e)); }
    setBusy(false);
  };

  const decide = async (approve: number[], dismiss: number[]) => {
    setBusy(true);
    setNote(null);
    try {
      await api("POST", "/api/flow/decide", { id, chart: shownChart, approve, dismiss });
      await load();
    } catch (e) { setNote(e instanceof Error ? e.message : String(e)); }
    setBusy(false);
  };
  return { watch, decide };
}
