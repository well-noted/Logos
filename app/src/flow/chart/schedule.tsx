import { agentName } from "../types";
import { type FlowCtx } from "./context";

/** While the flow is watched: the entry procedures and the steps of the one shown. */
export function ScheduleStrip({ c }: { c: FlowCtx }) {
  const { d, setEntry, selected, setSelected, byId, lv, schedules, schedule, watchOn } = c;
  if (!(watchOn && schedules.length > 0 && schedule)) return null;
  return (
    <div class="fc-schedule" role="group" aria-label="Schedule">
      <div class="fc-entries" role="tablist" aria-label="Entry procedures">
        {schedules.map((s) => (
          <button role="tab" aria-selected={s === schedule} onClick={() => setEntry(s.entry)}>
            {byId.get(s.entry)?.name ?? s.entry}
          </button>
        ))}
      </div>
      <ol class="fc-steps">
        {schedule.steps.length === 0 && <li class="fc-none">Runs no procedures of the model.</li>}
        {schedule.steps.map((s, i) => {
          const b = byId.get(s.block);
          return (
            <li>
              {i > 0 && <span class="fc-then" aria-hidden="true">→</span>}
              <button class={`fc-step${selected === s.block ? " selected" : ""}${lv && lv.entry === schedule.entry && lv.steps.includes(i) ? " running" : ""}`} onClick={() => setSelected(s.block)}
                title={`${i + 1}. ${b?.name ?? s.block}${s.context ? `, as ${agentName(d, s.context)}` : ""}${s.conditional ? ", only when a condition holds" : ""}`}>
                {s.conditional && <span class="fc-if">if</span>}
                {b?.name ?? s.block}
                {s.context && <span class="fc-as">{agentName(d, s.context)}</span>}
              </button>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
