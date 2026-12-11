import { useEffect, useState } from "preact/hooks";
import { Icon } from "../../icons";
import { openDoc } from "../../state";
import { type AddRequest, plannedAdditions, sliderAdditions } from "../plan";
import { WarningNote } from "../concept";
import {
  type EdgeKind, type Block, type Edge, type Diagram, type BlockChange, KIND_LABEL, agentName, openLocation,
} from "../types";
import { BehaviorDetails } from "./marks";

export function Details({ block, diagram, byId, onSelect, onSave, onAdd, onUnplan, onRename, onSlider }: {
  block: Block; diagram: Diagram; byId: Map<string, Block>; onSelect: (id: string) => void; onSave: (c: BlockChange[]) => Promise<void>;
  onAdd: (r: Omit<AddRequest, "at">) => void; onUnplan: (ids: string[]) => Promise<void>; onRename: (name: string) => Promise<void>;
  /** For a planned variable: whether its starting value comes from a slider. */
  onSlider: (on: boolean) => Promise<void>;
}) {
  const [note, setNote] = useState(block.note ?? "");
  useEffect(() => setNote(block.note ?? ""), [block.id, block.note]);
  // A variable or procedure of the model's own code can be renamed here, everywhere it is used.
  const renamable = block.state === "bound" && !!block.location && !block.location.file
    && (block.kind === "variable" || block.kind === "process" || block.kind === "reporter");
  const [name, setName] = useState(block.name);
  useEffect(() => setName(block.name), [block.id, block.name]);
  const rename = () => { const n = name.trim(); if (n && n !== block.name) void onRename(n); else setName(block.name); };
  const ids = new Set([block.id, ...diagram.blocks.filter((b) => b.kind === "variable" && b.owner === block.id).map((b) => b.id)]);
  const out = (k: EdgeKind) => diagram.edges.filter((e) => e.kind === k && ids.has(e.from));
  const inc = (k: EdgeKind) => diagram.edges.filter((e) => e.kind === k && ids.has(e.to));
  const list = (title: string, edges: Edge[], end: "from" | "to") => {
    if (edges.length === 0) return null;
    const seen = new Map<string, Edge[]>();
    for (const e of edges) seen.set(e[end], [...(seen.get(e[end]) ?? []), e]);
    return (
      <section>
        <h4>{title}</h4>
        <ul>
          {[...seen.entries()].map(([id, es]) => {
            const b = byId.get(id);
            const ctx = es.map((e) => e.context).filter(Boolean).map((c) => agentName(diagram, c)).join(", ");
            return (
              <li>
                <button class="link-btn small" onClick={() => onSelect(b?.kind === "variable" && b.owner ? b.owner : id)}>
                  {b ? (b.kind === "variable" && b.owner ? `${agentName(diagram, b.owner, true)}: ${b.name}` : b.name) : id}
                </button>
                {ctx && <span class="fc-as">{ctx}</span>}
                {es.every((e) => e.conditional) && <span class="fc-if">if</span>}
              </li>
            );
          })}
        </ul>
      </section>
    );
  };
  const owner = block.owner && block.kind !== "variable" ? agentName(diagram, block.owner) : null;
  return (
    <aside class="fc-details" aria-label={`${block.name} details`}>
      <div class="fc-dhead">
        <div>
          <div class="fc-dkind">{block.behavior ? `Behavior of ${agentName(diagram, block.owner ?? "", true)}` : KIND_LABEL[block.kind]}{block.state === "planned" ? ", planned" : ""}</div>
          {renamable ? (
            <h3>
              <input class="fc-dname mono" type="text" value={name} spellcheck={false} aria-label={`Name of ${block.name}`}
                title="Type a new name and press Enter to rename it everywhere in the code, as F2 does in the Code tab"
                onInput={(e) => setName((e.target as HTMLInputElement).value)}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === "Enter") { e.preventDefault(); rename(); }
                  if (e.key === "Escape") { e.preventDefault(); setName(block.name); }
                }}
                onBlur={rename} />
            </h3>
          ) : <h3>{block.name}</h3>}
        </div>
        <button class="icon-btn" aria-label="Close details" onClick={() => onSelect("")}><Icon name="close" /></button>
      </div>
      {block.warning && <WarningNote warning={block.warning} subject={block.name} />}
      <dl>
        {block.detail && <><dt>{block.state === "planned" && block.kind === "agent" ? "One of them" : block.state === "planned" && block.kind === "parameter" ? "Widget" : "What"}</dt><dd>{block.detail}</dd></>}
        {block.entry && <><dt>Run by</dt><dd>{block.entry}</dd></>}
        {owner && <><dt>Runs as</dt><dd>{owner}</dd></>}
        {block.kind === "variable" && block.owner && <><dt>Owned by</dt><dd>{agentName(diagram, block.owner, true)}</dd></>}
        {block.group && <><dt>Section</dt><dd>{block.group}</dd></>}
        {block.location?.file && <><dt>File</dt><dd>{block.location.file}</dd></>}
      </dl>
      {block.behavior && <BehaviorDetails b={block.behavior} />}
      {block.kind === "variable" && block.state === "planned" && block.owner && (
        <label class="fp-check">
          <input type="checkbox" checked={!!block.slider} onChange={(e) => void onSlider((e.target as HTMLInputElement).checked)} />
          Starting value from a slider
          <span class="muted small">{block.owner === "agent:OBSERVER" ? " (the global becomes the slider)" : ` (a slider initial-${block.name} that setup sets it from)`}</span>
        </label>
      )}
      <div class="fc-dactions">
        {block.location && <button class="btn small" onClick={() => openLocation(block.location!)}><Icon name="code" /> Show in code</button>}
        {block.kind !== "variable" && block.state === "bound" && (
          <button class="btn small" onClick={() => void onSave([{ id: block.id, hidden: !block.hidden }])}>{block.hidden ? "Show block" : "Hide block"}</button>
        )}
        {block.state === "planned" && (
          <>
            <button class="btn small primary" onClick={() => onAdd({ kind: "process", additions: plannedAdditions(diagram, [block.id]) })}
              title="Write its code, after a preview">Write its code…</button>
            <button class="btn small" onClick={() => void onUnplan([block.id])}>Remove from the plan</button>
          </>
        )}
        {block.kind === "variable" && block.state === "bound" && block.owner && renamable && (
          <button class="btn small" onClick={() => onAdd({ kind: "variable", additions: sliderAdditions(block.owner!, block.name, false) })}
            title={`Add a slider initial-${block.name} and set ${block.name} from it in setup, after a preview`}>Add a slider for its starting value…</button>
        )}
        {block.kind === "process" && <button class="btn small" onClick={() => onAdd({ kind: "step", caller: block.id })}>Add a step…</button>}
        {block.kind === "decision" && <button class="btn small" onClick={() => openDoc({ id: "behavior", kind: "behavior" })}>Open agent behavior</button>}
        {block.kind === "analysis" && (() => {
          const exp = /^analysis:(.+):\d+$/.exec(block.id)?.[1];
          return exp ? <button class="btn small" onClick={() => openDoc({ id: `exp-${exp}`, kind: "experiment", name: exp })}>Open experiment</button> : null;
        })()}
        {block.kind === "agent" && (
          <>
            <button class="btn small" onClick={() => onAdd({ kind: "variable", owner: block.id })}>Add a variable…</button>
            {block.id !== "agent:OBSERVER" && <button class="btn small" onClick={() => onAdd({ kind: "process", owner: block.id })}>Add a procedure…</button>}
          </>
        )}
      </div>
      {list("Calls", out("calls"), "to")}
      {list("Called by", inc("calls"), "from")}
      {list("Creates", out("creates"), "to")}
      {list("Removes", out("removes"), "to")}
      {list("Created by", inc("creates"), "from")}
      {list("Removed by", inc("removes"), "from")}
      {list("Reads", out("reads"), "to")}
      {list("Writes", out("writes"), "to")}
      {list("Read by", inc("reads"), "from")}
      {list("Written by", inc("writes"), "from")}
      {list("Runs after", inc("runsAfter"), "from")}
      {list("Runs before", out("runsAfter"), "to")}
      <section>
        <h4><label for="fc-note">Note</label></h4>
        <textarea id="fc-note" class="fc-note" rows={3} value={note} placeholder="A note kept in the diagram file, not in the model"
          onInput={(e) => setNote((e.target as HTMLTextAreaElement).value)}
          onBlur={() => { if (note !== (block.note ?? "")) void onSave([{ id: block.id, note }]); }} />
      </section>
    </aside>
  );
}
