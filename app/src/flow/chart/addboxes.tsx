import { CHART_SETUP, SetBox, setAdditions } from "../setup";
import { nextConceptId, storedAs } from "../shapes";
import { QuickAdd, RenameBox } from "../concept";
import { type FlowCtx } from "./context";

/** The small boxes that add a block, set a variable's starting value, and rename a block, over the canvas. */
export function AddBoxes({ c }: { c: FlowCtx }) {
  const {
    d, setAdding, setting, setSetting, quick, setQuick, renaming, setRenaming, lastKind, zoom, host, screen, byId, vars, pos, rect, edit,
    addConcept, newText
  } = c;
  return (
    <>
      {quick && (
        <QuickAdd key={`${quick.at.x},${quick.at.y},${quick.from ?? ""}`} req={quick} last={lastKind}
          onAdd={(k, n) => void addConcept(k, n, quick)} onCancel={() => { setQuick(null); host.current?.focus(); }}
          onText={(plain) => newText({ x: quick.at.x + 90, y: quick.at.y + 20 }, plain)} />
      )}
      {setting && d && (
        <SetBox key={`${setting.from}>${setting.owner}`} req={setting}
          names={setting.from === CHART_SETUP
            ? d.blocks.filter((b) => b.kind === "state" && b.owner === setting.owner).map((b) => b.name)
            : (vars.get(setting.owner) ?? []).map((v) => v.name)}
          onCancel={() => { setSetting(null); host.current?.focus(); }}
          onDone={(name, value) => {
            const r = setting;
            setSetting(null);
            if (r.from === CHART_SETUP) {
              const s = storedAs("state");
              void edit([{ op: "add", block: { id: nextConceptId(d.blocks.map((b) => b.id)), kind: s.kind, role: s.role, name, owner: r.owner, x: r.at.x, y: r.at.y, description: `Starts at ${value}.` } }]);
            } else {
              setAdding({ kind: "variable", additions: setAdditions(d, r, name, value), at: r.at });
            }
          }} />
      )}
      {renaming && (() => {
        const b = byId.get(renaming);
        if (!b) return null;
        // A state's row moves with its container.
        const r = rect(b.id) ?? { ...pos(b), w: b.width, h: b.height };
        const s = screen({ x: r.x, y: r.y + r.h / 2 });
        return (
          <RenameBox left={s.left} top={s.top - 14} width={Math.max(140, b.width * zoom)} value={b.name}
            onDone={(n) => { setRenaming(null); host.current?.focus(); if (n) void edit([{ op: "change", id: b.id, name: n }]); }} />
        );
      })()}
    </>
  );
}
