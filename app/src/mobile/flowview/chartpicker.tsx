import { type FlowViewCtx } from "./context";

/** The menu that switches between the model's charts. */
export function ChartPicker({ c }: { c: FlowViewCtx }) {
  const { data, pickChart } = c;
  return (
    <>
      {data.charts.length > 1 && (
        <select aria-label="Chart" value={data.chart.name} onChange={(e) => pickChart((e.target as HTMLSelectElement).value)}>
          {data.charts.map((c) => <option value={c.name}>{c.name}{c.main ? " (main)" : ""}</option>)}
        </select>
      )}
    </>
  );
}
