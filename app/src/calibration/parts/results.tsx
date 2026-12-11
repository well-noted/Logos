import { profileSpec } from "../logic";
import { editable, SavedList, ResultCard } from "./support";
import { type CalibrationCtx } from "./context";

/** The result shown, and the saved calibrations to open. */
export function Results({ c }: { c: CalibrationCtx }) {
  const { setSpec, setRunning, saved, setShown, prefix, start, toNotebook, view, active, checkCost } = c;
  return (
    <>
      {view && view.result.runs > 0 && <ResultCard result={view.result} spec={view.spec} folder={view.folder} onNotebook={toNotebook}
        onContinue={!active && !view.result.done ? () => void start(view.folder, view.spec) : undefined}
        onCheck={!active && view.result.done && view.result.method !== "profile" && view.result.best.length > 0
          ? () => void start(undefined, profileSpec(view.spec, view.result.best)) : undefined}
        checkRuns={checkCost(view.spec)} />}

      {saved.length > 0 && <SavedList saved={saved} prefix={prefix} onShow={(s) => {
        setShown({ folder: s.path, result: s.result, spec: s.spec }); setSpec(editable(s.spec)); setRunning(null);
      }} />}
    </>
  );
}
