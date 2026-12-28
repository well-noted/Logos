// The Landscape tab: the model's patches drawn as terrain, the
// height from one patch variable and the color from another, with a slider over the ticks seen
// so far and a Follow switch that tracks a run. The data work is in logic.ts, the
// drawing in scene.ts (loaded on first use). The tab's own state and behavior are in hooks under parts/, each taking what
// the ones before it made (context.ts names those steps), and what it draws is in the components there.

import { $t } from "../i18n";
import { useLandscapeState } from "./parts/state";
import { useFirstChoices } from "./parts/choices";
import { useModelReads } from "./parts/reads";
import { useLandscapeDrawing } from "./parts/drawing";
import { useLiveFrames } from "./parts/liveframes";
import { useNameLabels } from "./parts/namelabels";
import { useTurtleCards } from "./parts/turtlecards";
import { useOverlayDrawing } from "./parts/overlays";
import { useSceneLifecycle } from "./parts/scenelife";
import { useTimeline } from "./parts/timeline";
import { useReferenceRun } from "./parts/reference";
import { useGisLayers } from "./parts/gis";
import { useSceneSettings } from "./parts/settings";
import { useCompareSplit } from "./parts/compare";
import { useLegendPanelFeed } from "./parts/legendfeed";
import { useKeptRuns } from "./parts/keptruns";
import { landscapeFacts } from "./parts/facts";
import { LandscapeBar } from "./parts/bar";
import { ViewFrame } from "./parts/viewframe";
import { type LandCtx } from "./parts/context";

export function LandscapeTab() {
  const c1 = useLandscapeState();
  useFirstChoices(c1);
  const c2 = { ...c1, ...useModelReads(c1) };
  const c3 = { ...c2, ...useLandscapeDrawing(c2) };
  const c4 = { ...c3, ...useNameLabels(c3) };
  const c5 = { ...c4, ...useTurtleCards(c4) };
  const c6 = { ...c5, ...useOverlayDrawing(c5) };
  useSceneLifecycle(c6);
  useLiveFrames(c6);
  const c7 = { ...c6, ...useTimeline(c6) };
  const c8 = { ...c7, ...useReferenceRun(c7) };
  const c9 = { ...c8, ...useGisLayers(c8) };
  useSceneSettings(c9);
  useCompareSplit(c9);
  const c10 = { ...c9, ...useLegendPanelFeed(c9) };
  const c11 = { ...c10, ...useKeptRuns(c10) };
  const facts = landscapeFacts(c11);
  const { m, size } = c11;
  if (!m) return null;
  if (!size) return <div class="ls3d-note">{$t("landscape3d.this_model_has_no_view_so")}</div>;
  const c: LandCtx = { ...c11, m, ...facts };
  return (
    <div class="ls3d">
      <LandscapeBar c={c} />
      <ViewFrame c={c} />
    </div>
  );
}
