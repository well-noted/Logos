import { useRef, useState } from "preact/hooks";
import { type FlowData, type Value, chosen } from "./support";
import { type S0 } from "./context";

/** The phone's Flowchart state: what was read from the host, what is selected, and how the chart is panned, zoomed and moved. */
export function useFlowViewState(c: Pick<S0, "id">) {
  const { id } = c;
  const [data, setData] = useState<FlowData | null>(null);

  const [error, setError] = useState<string | null>(null);

  const [selected, setSelected] = useState<string | null>(null);

  const [choice, setChoice] = useState<"concept" | "code" | null>(null);

  const [watching, setWatching] = useState(false);

  const [running, setRunning] = useState<{ entry: string; steps: number[] } | null>(null);

  const [values, setValues] = useState<Record<string, Value>>({});

  const [busy, setBusy] = useState(false);

  const [note, setNote] = useState<string | null>(null);

  // How the chart is shown: its scale, and where its origin is on the canvas.
  const [{ zoom, x: panX, y: panY }, setView] = useState({ zoom: 1, x: 16, y: 16 });

  const host = useRef<HTMLDivElement>(null);

  const fitted = useRef(false);

  // Blocks being moved, or moved and not yet read back; and the block a finger is dragging.
  const [moved, setMoved] = useState<Record<string, { x: number; y: number }>>({});

  const [dragging, setDragging] = useState<string | null>(null);

  const [chartName, setChartName] = useState<string | null>(chosen.get(id) ?? null);

  // Pointers on the canvas: one moves it, two zoom it; a tap without moving picks a block, and
  // a finger held still on a block, then dragged, moves the block.
  const pointers = useRef(new Map<number, { x: number; y: number }>());

  const gesture = useRef({
    start: { x: 0, y: 0 }, moved: false, dist: 0, target: null as string | null,
    hold: null as ReturnType<typeof setTimeout> | null,
    drag: null as { id: string; x0: number; y0: number; at: { x: number; y: number } } | null,
  });
  return { data, setData, error, setError, selected, setSelected, choice, setChoice, watching, setWatching, running, setRunning, values, setValues, busy, setBusy, note, setNote, zoom, panX, panY, setView, host, fitted, moved, setMoved, dragging, setDragging, chartName, setChartName, pointers, gesture };
}
