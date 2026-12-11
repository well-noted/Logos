// One Get run on the open model, as a hook: the Data panel and the hand-off cards both use it, so progress, cancel, retry
// and the log lines are written once. The host calls go through `landHost()` (landhost.ts), so the harness can swap a fake in.

import { useEffect, useRef, useState } from "preact/hooks";
import { addLog } from "../state";
import { landHost, type LandGetJob } from "./landhost";
import { applyProgress, applyResult, failedRun, fetchLogLine, newRun, type GetRun } from "./landlogic";
import type { PressItem } from "./logic";
import type { WorldInfoWide } from "./types";

export interface GetRunControls {
  run: GetRun | null;
  /** The items the run was started with (for the words after it). */
  items: PressItem[];
  start: (items: PressItem[]) => void;
  cancel: () => void;
  retry: (id: string) => void;
  clear: () => void;
}

/** `onInfo` gets the world as the host reports it when a run ends; `onFinished` is called once per run, with its final rows. */
export function useGetRun(modelId: number, hooks: { onInfo?: (w: WorldInfoWide | null) => void; onFinished?: (run: GetRun, items: PressItem[]) => void } = {}): GetRunControls {
  const [run, setRun] = useState<GetRun | null>(null);
  const items = useRef<PressItem[]>([]);
  const job = useRef<LandGetJob | null>(null);
  const live = useRef(true);
  const logged = useRef(new Set<string>());
  const seq = useRef(0);
  const toldSeq = useRef(0);
  const cb = useRef(hooks);
  cb.current = hooks;
  useEffect(() => { live.current = true; return () => { live.current = false; }; }, []);

  const start = (list: PressItem[]) => {
    if (!list.length || (run && !run.finished)) return;
    items.current = list;
    const first = newRun(list);
    setRun(first);
    seq.current += 1;
    job.current = null;
    landHost().get(modelId, list, {
      onProgress: (e) => { if (live.current) setRun((r) => (r ? applyProgress(r, e) : r)); },
      onResult: (e) => {
        if (!live.current) return;
        setRun((r) => (r ? applyResult(r, e) : r));
        cb.current.onInfo?.(e.info);
      },
    }).then((j) => {
      job.current = j;
      if (live.current) setRun((r) => (r && !r.job ? { ...r, job: j.job } : r));
    }).catch((e) => {
      if (live.current) setRun((r) => (r ? failedRun(r, null, typeof e === "string" ? e : e?.message ?? null) : r));
    });
  };

  const cancel = () => {
    setRun((r) => (r && !r.finished ? { ...r, cancelling: true } : r));
    void job.current?.cancel().catch(() => {});
  };

  const retry = (id: string) => start(items.current.filter((i) => i.id === id));

  const clear = () => { setRun(null); items.current = []; };

  // One log line per failure, stop or wait: the row's phase, never a path or fine coordinate.
  useEffect(() => {
    for (const r of run?.rows ?? []) {
      const key = `${run!.job ?? ""}:${r.id}:${r.phase}:${r.tryNo ?? 0}`;
      const line = fetchLogLine(r);
      if (!line || logged.current.has(key)) continue;
      logged.current.add(key);
      addLog(r.phase === "cancelled" ? "info" : "warning", line);
    }
    if (run?.finished && toldSeq.current !== seq.current) {
      toldSeq.current = seq.current;
      cb.current.onFinished?.(run, items.current);
    }
  }, [run]);

  return { run, items: items.current, start, cancel, retry, clear };
}
