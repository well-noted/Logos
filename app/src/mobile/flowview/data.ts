import { useEffect } from "preact/hooks";
import { api } from "../api";
import { listeners } from "../state";
import { type FlowData, HISTORY, chosen } from "./support";
import { type S1 } from "./context";

/** Reading the chart from the host, and again when it, the code or the watched values change. */
export function useFlowData(c: Pick<S1,
  "id" | "data" | "setData" | "setError" | "setSelected" | "setWatching" | "setRunning" | "setValues" | "setNote" | "fitted" | "setMoved" |
  "chartName" | "setChartName" | "gesture">) {
  const {
    id, data, setData, setError, setSelected, setWatching, setRunning, setValues, setNote, fitted, setMoved, chartName, setChartName,
    gesture
  } = c;
  const load = async () => {
    try {
      const q = chartName ? `&chart=${encodeURIComponent(chartName)}` : "";
      const v = await api<FlowData>("GET", `/api/flow?id=${id}${q}`);
      setData(v);
      if (!gesture.current.drag) setMoved({});
      setWatching(v.watching);
      if (!v.watching) setRunning(null);
      setError(null);
    } catch (e) {
      // A chart renamed or deleted on the computer: back to the main chart.
      if (chartName && e instanceof Error && e.message.includes("no chart named")) {
        chosen.delete(id);
        setChartName(null);
        return;
      }
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  useEffect(() => { fitted.current = false; void load(); }, [id, chartName]);

  /** Shows another of the model's charts. */
  const pickChart = (name: string) => {
    chosen.set(id, name);
    setChartName(name);
    setSelected(null);
    setMoved({});
    setValues({});
    setNote(null);
  };

  /** The chart the phone's changes are for: the one shown. */
  const shownChart = data?.chart?.name;

  useEffect(() => {
    const l = (name: string, e: any) => {
      if (e?.model !== id) return;
      if (name === "flow-step") setRunning(e.steps.length > 0 ? { entry: e.entry, steps: e.steps } : null);
      else if (name === "flow-values") {
        setValues((before) => {
          const next = { ...before };
          for (const v of e.values) {
            const h = next[v.reporter]?.history ?? [];
            next[v.reporter] = { text: v.text, history: v.number === null ? h : [...h, v.number].slice(-HISTORY) };
          }
          return next;
        });
      } else if (name === "flow-watch") {
        setWatching(!!e.on);
        if (!e.on) { setRunning(null); if (e.reason) setNote(`Stopped watching the flow: ${e.reason}`); }
      } else if (name === "model-run" && !e.running) setRunning(null);
      else if (name === "flow-proposals" || name === "flow-chart-edited" || name === "model-applied") void load();
    };
    const back = () => { if (document.visibilityState === "visible") void load(); };
    listeners.add(l);
    document.addEventListener("visibilitychange", back);
    return () => { listeners.delete(l); document.removeEventListener("visibilitychange", back); };
  }, [id, chartName]);
  return { load, pickChart, shownChart };
}
