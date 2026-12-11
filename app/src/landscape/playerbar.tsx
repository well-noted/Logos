// The 3D tab's player bar: the model's own setup, go (which turns into Pause) and go once, a timeline of the run that
// replaces the time slider, the state line, Speed and Compare; and the card at the end of a run with Keep this run. It keeps no run
// state of its own: it reads the shared signals (`running`, `ticks`, `speed`, `runEnd`) and presses through the shared run path
// (state.ts), the same calls as the Interface tab and the flowchart, so one engine run shows in all three. Logic: player.ts.

import { useState } from "preact/hooks";
import { Icon } from "../icons";
import { model, pressButton, running, runEnd, setSpeed, speed, stepModel, stopModel, ticks } from "../state";
import { endCardText, runButtons, runState, showingLine, speedWord, stateWords, unitWord, yearMarks, type RunState } from "./player";
import { $t } from "../i18n";

export interface PlayerBarProps {
  /** The ticks read so far (the history the timeline scrubs), the one shown, and the newest. */
  seen: number[];
  shownTick: number | null;
  /** The run's length when known (the reference run's steps, say), else null: the timeline then grows with the run. */
  total: number | null;
  /** The words for a step ("April 1935"), and the calendar of one step for the year marks (null for a model without one). */
  words: (tick: number) => string;
  anchor: { tick: number; month: number; year: number } | null;
  hasCalendar: boolean;
  onScrub: (tick: number) => void;
  onNewest: () => void;
  /** Compare: offered when a run to compare with exists. */
  compare: { label: string; on: boolean; toggle: () => void } | null;
  /** A recording on screen in place of the run (no split): setup puts the live run back first. */
  onBeforeSetup: () => void;
  /** Keep this run: what it was kept as, busy, a message, and the action (null when it can't be offered). */
  keep: { kept: string | null; busy: boolean; said: { ok: boolean; text: string } | null; run: () => void; library: () => void } | null;
  /** A line under the bar, said once (setup while comparing, say). */
  note: string | null;
}

export function PlayerBar(p: PlayerBarProps) {
  const m = model.value;
  const [confirm, setConfirm] = useState(false);
  if (!m) return null;
  const b = runButtons(m.widgets);
  const isRunning = running.value !== null;
  const goRunning = isRunning && running.value?.button === b.go?.index;
  const t = ticks.value;
  const state: RunState = runState({ ticks: t, running: isRunning, end: runEnd.value, setupDone: t !== null });
  const setupName = b.setup?.name ?? "setup", goName = b.go?.name ?? "go";
  const newest = p.seen.length ? p.seen[p.seen.length - 1] : null;
  const total = Math.max(p.total ?? 0, newest ?? 0, t ?? 0);
  const shown = p.shownTick ?? newest;
  const back = shown !== null && newest !== null && shown < newest;
  const pct = (x: number) => `${total > 0 ? Math.max(0, Math.min(100, (x / total) * 100)) : 0}%`;
  const marks = p.hasCalendar ? yearMarks(p.anchor, total) : [];
  const unit = unitWord(p.hasCalendar);

  const doSetup = () => {
    if (!b.setup) return;
    setConfirm(false);
    p.onBeforeSetup();
    void pressButton(b.setup.index);
  };
  const goDisabled = !b.go || (b.go.waits && state === "unset") || state === "finished" || (isRunning && !goRunning);
  const onceDisabled = isRunning || state === "unset" || state === "finished";

  return (
    <div class="lpb-wrap" data-tour-keep>
      {state === "finished" && !p.compare?.on && shown !== null && p.keep && (
        <div class="lpb-end" role="status" data-tour="landscape.end" data-tour-keep>
          <Icon name="info" />
          <span>{endCardText({ when: p.words(newest ?? shown), kept: p.keep.kept, setupName })}
            {!p.keep.kept && <button class="wt-btn go lpb-keep" data-tour="landscape.keep" disabled={p.keep.busy} onClick={p.keep.run}>
              <Icon name="check" /> {p.keep.busy ? $t("landscapeplayerbar.keeping_it_this_takes_a") : $t("runlibrarypanel.keep_this_run")}</button>}
            {p.keep.kept && <button class="wt-btn lpb-keep" onClick={p.keep.library}>{$t("landscapeplayerbar.kept_runs")}</button>}
            {p.keep.said && <span class={p.keep.said.ok ? "lpb-said" : "lpb-bad"}>{p.keep.said.text}</span>}
          </span>
        </div>
      )}
      {confirm && (
        <div class="lpb-confirm" role="alertdialog" aria-label={$t("landscapeplayerbar.start_a_new_run")} data-tour-keep>
          <span><b>{$t("landscapeplayerbar.start_a_new_run")}</b> {p.keep?.kept ? $t("landscapeplayerbar.setup_replaces_your_run_your", { setup: setupName }) : $t("landscapeplayerbar.setup_replaces_your_run_it", { setup: setupName })}</span>
          <button class="wt-btn" onClick={() => setConfirm(false)}>{$t("aisettings.cancel")}</button>
          <button class="wt-btn go" onClick={doSetup}><Icon name="refresh" /> {$t("landscapeplayerbar.start_a_new_run_2")}</button>
        </div>
      )}
      <div class="lpb" role="group" aria-label={$t("landscapeplayerbar.run_the_model")} data-tour="landscape.player">
        <div class="lpb-btns">
          {b.setup && <button class="lpb-btn" data-tour="landscape.setup" title={$t("landscapeplayerbar.setup_makes_a_new_world", { setup: setupName })}
            disabled={isRunning} onClick={() => (p.compare?.on && state !== "unset" ? setConfirm(true) : doSetup())}>
            <Icon name="refresh" /> {setupName} <small>{$t("landscapeplayerbar.new_run")}</small></button>}
          {b.go && <button class={`lpb-go${goRunning ? " running" : ""}`} data-tour="landscape.go" aria-pressed={goRunning} disabled={goDisabled}
            title={goRunning ? $t("landscapeplayerbar.pause_the_run_it_goes", { go: "go" }) : $t("landscapeplayerbar.go_runs_until_it_stops", { go: goName })}
            onClick={() => (goRunning ? void stopModel() : void pressButton(b.go!.index))}>
            <Icon name={goRunning ? "pause" : "play"} /><span>{goRunning ? $t("cmd.run.pause") : goName}</span></button>}
          {b.go && <button class="lpb-btn" data-tour="landscape.once" disabled={onceDisabled} title={$t("landscapeplayerbar.run_go_once", { go: goName })}
            onClick={() => (b.once ? void pressButton(b.once.index) : void stepModel())}>
            <Icon name="step" /> {b.once?.name ?? $t("landscapeplayerbar.go_once", { go: goName })} <small>{$t("landscapeplayerbar.1_unit", { unit })}</small></button>}
          {!b.setup && !b.go && <span class="lpb-none">{$t("landscapeplayerbar.this_model_has_no_setup", { setup: "setup", go: "go" })}</span>}
        </div>
        <div class="lpb-right">
          <label class="lpb-speed" data-tour="landscape.speed">{$t("landscapeplayerbar.speed_word", { word: speedWord(speed.value) })}
            <span class="lpb-speedrow"><small>{$t("landscapeplayerbar.slower")}</small><input type="range" min={0} max={100} step={1} value={speed.value} aria-label={$t("landscapeplayerbar.speed")} aria-valuetext={speedWord(speed.value)}
              onInput={(e) => void setSpeed(Number((e.target as HTMLInputElement).value))} /><small>{$t("landscapeplayerbar.faster")}</small></span></label>
          {p.compare && <button class={`wt-btn lpb-cmp${p.compare.on ? " on" : ""}`} data-tour="landscape.compare" aria-pressed={p.compare.on}
            disabled={state === "unset" && !p.compare.on} onClick={p.compare.toggle}
            title={$t("landscapeplayerbar.side_by_side_your_run_and")}>{p.compare.label}</button>}
        </div>
        <div class="lpb-tl" data-tour="landscape.time">
          <div class="lpb-head">
            <span class={`lpb-st${state === "running" ? " on" : ""}`}>{stateWords(state, setupName, goName)}</span>
            {shown !== null && state !== "unset" && <span class="lpb-when">{showingLine({ shown: p.words(shown), tick: shown, total: p.total && (newest ?? 0) <= p.total ? p.total : null, unit, newest: back ? p.words(newest!) : null })}
              {back && <button class="lpb-link" onClick={p.onNewest}>{$t("landscapeplayerbar.back_to_newest")}</button>}</span>}
            {newest !== null && newest > 0 && !isRunning && <span class="lpb-drag">{$t("landscapeplayerbar.drag_the_dot_to_look")}</span>}
          </div>
          <div class="lpb-track">
            <div class="lpb-rail" />
            {newest !== null && <div class="lpb-fill" style={{ width: pct(newest) }} />}
            <input type="range" min={0} max={Math.max(1, total)} step={1} value={shown ?? 0} disabled={newest === null}
              aria-label={$t("landscapeplayerbar.which_step_to_show")} aria-valuetext={shown !== null ? p.words(shown) : $t("landscapeplayerbar.nothing_yet")}
              onInput={(e) => p.onScrub(Math.min(newest ?? 0, Number((e.target as HTMLInputElement).value)))} />
          </div>
          {marks.length > 0 && <div class="lpb-yrs" aria-hidden="true">{marks.map((k) => <span style={{ left: pct(k.tick) }}>{k.label}</span>)}</div>}
        </div>
      </div>
      {p.note && <div class="lpb-note" role="status">{p.note}</div>}
    </div>
  );
}
