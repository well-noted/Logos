import { PlayerBar } from "../playerbar";
import { stepIndexAt } from "../compare";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The player bar under the picture: the timeline, its words, and Compare and Keep. */
export function Timeline({ c }: { c: LandCtx }) {
  const {
    index, natural, setPanelOpen, setLibraryOpen, setLibraryFrom, keptCount, solo, setSolo, soloTick, setSoloTick, playerNote,
    setPlayerNote, other, comparing, setComparing, scrubTick, backToNewest, ticksSeen, wordsAt, calAnchor, runTotal, keepProps, soloTicks
  } = c;
  return (
    <>
      <PlayerBar seen={solo && other ? soloTicks : ticksSeen} shownTick={solo && other ? soloTick : ticksSeen.length ? ticksSeen[Math.min(index, ticksSeen.length - 1)] : null} total={solo && other ? other.steps : runTotal}
        words={wordsAt} anchor={calAnchor} hasCalendar={!!calAnchor} onScrub={solo ? (t) => setSoloTick(soloTicks[stepIndexAt(soloTicks, t)] ?? t) : scrubTick} onNewest={solo ? () => setSoloTick(soloTicks.at(-1) ?? 0) : backToNewest}
        compare={natural && (other || keptCount) ? {
          label: comparing ? (solo ? $t("landscape3d.back_to_your_run") : $t("landscape3d.stop_comparing")) : keptCount ? $t("landscape3d.compare_with") : $t("landscape3d.compare_with_name", { name: `${other!.label.charAt(0).toLowerCase()}${other!.label.slice(1)}` }),
          on: comparing,
          toggle: () => {
            setPlayerNote(null);
            if (comparing) { setComparing(false); setSolo(false); return; }
            if (keptCount) { setLibraryFrom("compare"); setPanelOpen(false); setLibraryOpen(true); return; }
            setComparing(true);
          },
        } : null}
        onBeforeSetup={() => { setPlayerNote(comparing && other ? $t("landscape3d.setup_started_your_run_again", { setup: "setup", label: other.label, unit: calAnchor ? "month" : "step" }) : null); }} keep={keepProps} note={playerNote} />
    </>
  );
}
