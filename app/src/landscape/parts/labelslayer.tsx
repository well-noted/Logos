import { inspect } from "../../state";
import { HoverCard } from "../../view2d/hovercard";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The names on the picture: the outline of one pointed at, its card, the turtles' card, the canal's name, and the place labels. */
export function LabelsLayer({ c }: { c: LandCtx }) {
  const {
    natural, hoverOn, hcard, hcardEl, hcardSticky, canalTip, preview, litPlace, labels, nameFile, namesShown, nameHover, nameHoverRef,
    nameShapes, nameLine, nameLineHalo, nameCard, labelEls, showTurtles, solo, comparing, labelEls2, pointAtName, placeCard, barTick
  } = c;
  return (
    <>
      {natural && namesShown && !!nameFile.file?.labels.length && (
        <svg class="ls3d-name-outline" aria-hidden="true"><path ref={nameLineHalo} class="halo" /><path ref={nameLine} /></svg>
      )}
      {natural && namesShown && nameCard && (() => {
        const f = nameShapes.current[nameCard.i]?.label;
        return f && (f.note || f.source) ? (
          <div class="names-card ls3d-name-card" role="status" style={{ left: `${nameCard.x}px`, top: `${nameCard.y}px`, maxWidth: `${nameCard.w}px` }}>
            {f.note && <div>{f.note}</div>}
            {f.source && <small>{$t("landscape3d.source_source", { source: f.source })}</small>}
          </div>
        ) : null;
      })()}
      {hcard && hoverOn && showTurtles && !(comparing && solo) && (
        <HoverCard state={hcard} shownTick={barTick} setRef={(el) => { hcardEl.current = el; if (el) placeCard(); }}
          onInspect={hcardSticky.current && hcard.agent.kind === "turtle" ? () => inspect({ kind: "turtle", who: (hcard.agent as { who: number }).who }) : undefined} />
      )}
      {natural && canalTip && !hcard && <div class="ls3d-tip" style={{ transform: `translate(${Math.round(canalTip.x + 12)}px, ${Math.round(canalTip.y - 30)}px)` }}>{canalTip.text}</div>}
      {natural && comparing && labels.filter((l) => l.kind === "place" || l.kind === "river").map((l, i) => <div class={`ls3d-label ls3d-label-2 ls3d-label-${l.kind}`} ref={(el) => { labelEls2.current[i] = el; }}>{l.text}</div>)}
      {natural && labels.map((l0, i) => {
        const pv = preview && "place" in preview && preview.place === l0.place ? preview : null;
        const l = pv ? { ...l0, text: pv.label || " ", note: pv.note ?? undefined } : l0;
        const lit = l0.place !== undefined && litPlace === l0.place;
        if (l0.feature !== undefined) {
          const f = nameShapes.current[l0.feature]?.label;
          const k = f?.kind === "river" ? "river" : f?.kind === "canal" ? "canal" : "place";
          const state = nameHover === l0.feature ? " on" : nameHover !== null ? " dim" : "";
          return <div class={`ls3d-label ls3d-label-feature ls3d-name-${k}${state}`} ref={(el) => { labelEls.current[i] = el; }} tabIndex={0} role="note"
            aria-label={f ? [f.name, f.note, f.source && $t("landscape3d.source_source", { source: f.source })].filter(Boolean).join(". ") : l0.text}
            onPointerEnter={(e) => pointAtName(l0.feature!, e.currentTarget as HTMLElement)} onPointerLeave={() => { if (nameHoverRef.current === l0.feature) pointAtName(null); }}
            onFocus={(e) => pointAtName(l0.feature!, e.currentTarget as HTMLElement)} onBlur={() => { if (nameHoverRef.current === l0.feature) pointAtName(null); }}>{l0.text}</div>;
        }
        return <div class={`ls3d-label ls3d-label-${l.kind}${l.note ? " ls3d-label-note" : ""}${lit ? " ls3d-label-lit" : ""}`} title={l.note} ref={(el) => { labelEls.current[i] = el; }}>{l.text}{l.note ? " " + $t("landscape3d.what_s_this") : ""}{l.sub && <div class="ls3d-sub">{l.sub}</div>}{lit && l.note && <div class="ls3d-sub ls3d-seen">{$t("landscape3d.what_people_see_note", { note: l.note })}</div>}</div>;
      })}
    </>
  );
}
