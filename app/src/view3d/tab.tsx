// The 3D tab's front door (docs/view3d-network.md, docs/view3d-points.md): a model whose code carries a `; @view3d-points` hint opens on
// its conversation, drawn as a bubble for each turn; one with a `; @view3d-network` hint opens on its network, drawn as floors;
// everything else opens on the terrain as before. A model with several can switch. A model that says `; @view3d off` has no meaningful
// 3D picture of its patches: the tab says so in one line, with a button that draws them anyway (for this session only; the choice is
// never written into the model). `off` covers the terrain only: it does not turn off a conversation or a network.

import { useMemo, useState } from "preact/hooks";
import { model } from "../state";
import { parseHintDocWithIncludes } from "./hintdoc";
import { LandscapeTab } from "../landscape/tab";
import { NetworkTab } from "./network";
import { PointsTab } from "./points";
import { $t } from "../i18n";

/** The models whose patches the user asked to see anyway. */
const showAnyway = new Set<number>();

type Mode = "points" | "network" | "terrain";

export function View3DTab() {
  const m = model.value;
  const doc = useMemo(() => parseHintDocWithIncludes(m?.code ?? "", m?.viewHintLines), [m?.code, m?.viewHintLines]);
  const [show, setShow] = useState<Mode | null>(null);
  const [, redraw] = useState(0);
  const forced = m ? showAnyway.has(m.id) : false;
  const terrain = !doc.off || forced;
  // The conversation's choice says Conversation when the model names its agents (`; @view3d-agents`), else Points.
  const modes: Mode[] = [...(doc.points ? (["points"] as const) : []), ...(doc.network ? (["network"] as const) : [])];
  if (!modes.length) {
    if (terrain) return <LandscapeTab />;
    return (
      <div class="view3d-front view3d-off" role="region" aria-label={$t("view3dtab.3d_picture_turned_off")}>
        <p class="view3d-off-note">{$t("view3dtab.this_model_s_author_turned_off")}</p>
        <div><button type="button" onClick={() => { if (m) showAnyway.add(m.id); redraw((n) => n + 1); }}>{$t("view3dtab.show_the_patches_anyway")}</button></div>
      </div>
    );
  }
  const now: Mode = show === "terrain" && terrain ? "terrain" : show && modes.includes(show) ? show : modes[0];
  const label: Record<Mode, string> = { points: doc.agents ? "Conversation" : "Points", network: "Network", terrain: "Terrain" };
  return (
    <div class="view3d-front">
      <div class="view3d-show" role="group" aria-label={$t("view3dtab.show")}>
        <span>{$t("view3dtab.show")}</span>
        {modes.map((k) => <button type="button" key={k} aria-pressed={now === k} onClick={() => setShow(k)}>{label[k]}</button>)}
        {terrain
          ? <button type="button" aria-pressed={now === "terrain"} onClick={() => setShow("terrain")}>{$t("view3dtab.terrain")}</button>
          : <button type="button" onClick={() => { if (m) showAnyway.add(m.id); setShow("terrain"); redraw((n) => n + 1); }}>{$t("view3dtab.show_the_patches_anyway")}</button>}
      </div>
      <div class="view3d-body">
        {now === "points" ? <PointsTab doc={doc} name={label.points} /> : now === "network" ? <NetworkTab doc={doc} /> : <LandscapeTab />}
      </div>
    </div>
  );
}
