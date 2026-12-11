import { type FlowViewCtx } from "./context";

/** What went wrong reading the chart's file or its includes. */
export function ChartNotices({ c }: { c: FlowViewCtx }) {
  const { data } = c;
  return (
    <>
      {data.problem && <p class="err small">The chart's file couldn't be read, so it is laid out from the code: {data.problem}</p>}
      {data.unreadIncludes.length > 0 && <p class="muted small">Not read: {data.unreadIncludes.join(", ")}.</p>}
    </>
  );
}
