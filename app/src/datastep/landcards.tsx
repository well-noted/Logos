// The cards the Landscape tab shows around the data panel: the progress of a Get, the Build card (after
// the New place page created the model) and the World card ("<name> is ready", with Next). Drawing only: the
// panel owns the run and the host calls. The New place page can mount the same cards.

import "./datastep.css";
import "./landcards.css";
import { BasisChip } from "./chips";
import { rowFraction, rowWords, failureCard, buildHeading, runSummary, type GetRow, type GetRun, type WorldCardModel } from "./landlogic";
import { $t } from "../i18n";

const ICON: Record<GetRow["layer"], string> = { elevation: "⛰", rain: "☂" };

/** One line per source being got: a bar, the words beside it, and the failure card under a row that needs one. */
export function GetRows(p: {
  run: GetRun;
  /** The Build card also offers a second button (Build a flat world, Build without rain); the panel does not. */
  withSecondary?: boolean;
  onCancel: () => void;
  onRetry: (id: string) => void;
  onSkip?: (id: string) => void;
}) {
  return (
    <div class="lnd-rows" role="list" aria-label={$t("datastep.landcards.what_is_being_got")}>
      {p.run.rows.map((r) => {
        const frac = rowFraction(r);
        const card = failureCard(r);
        return (
          <div key={r.id} class={`lnd-row ${r.phase}`} role="listitem">
            <span class="lnd-ic" aria-hidden="true">{r.phase === "done" ? "✓" : ICON[r.layer]}</span>
            <div class="lnd-main">
              <div class="lnd-t"><b>{r.layer === "elevation" ? $t("datastep.landcards.height_of_the_land") : $t("datastep.landcards.rain_year_by_year")}</b> <span class="muted">· {r.title}</span></div>
              {r.phase === "running" || r.phase === "throttled" || r.phase === "waiting" ? (
                <div class={`ds-progress ${frac === null && r.phase !== "waiting" ? "indet" : ""}`} role="progressbar" aria-label={$t("datastep.landcards.title_progress", { title: r.title })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={frac === null ? undefined : Math.round(frac * 100)}>
                  <i style={frac === null ? (r.phase === "waiting" ? { width: "0%" } : undefined) : { width: `${Math.round(frac * 100)}%` }} />
                </div>
              ) : null}
              {card ? (
                <div class={`lnd-fail ${card.id}`} role={card.waiting ? "status" : "alert"}>
                  <b>{card.title}</b> {card.text}
                  <div class="lnd-fail-btns">
                    {card.waiting
                      ? <button type="button" class="ds-btn" onClick={p.onCancel}>{card.primary}</button>
                      : <button type="button" class="ds-btn primary" onClick={() => p.onRetry(r.id)}>{card.primary}</button>}
                    {!card.waiting && p.withSecondary && card.secondary
                      ? <button type="button" class="ds-btn" onClick={() => p.onSkip?.(r.id)}>{card.secondary}</button> : null}
                  </div>
                </div>
              ) : null}
            </div>
            <span class="lnd-w small" aria-live="off">{rowWords(r)}</span>
          </div>
        );
      })}
    </div>
  );
}

/** The Build card: the rows of what Build is getting for the model just made, with Cancel while it runs. */
export function BuildCard(p: {
  name: string;
  run: GetRun | null;
  flat: boolean;
  /** "Penàguila valley.nlogox" or null. */
  file?: string | null;
  cancelling?: boolean;
  onCancel: () => void;
  onRetry: (id: string) => void;
  onSkip: (id: string) => void;
}) {
  const h = buildHeading(p.run, p.flat, p.name);
  const active = !!p.run && runSummary(p.run).active;
  return (
    <section class="lnd-card" aria-label={$t("datastep.landcards.building_the_world")} data-tour="datastep.build-card">
      <h2>{h.heading}</h2>
      <div class="lnd-made-row"><span class="ok" aria-hidden="true">✓</span> <b>{$t("datastep.landcards.model_created")}</b>{p.file ? <span class="muted small"> · {p.file}</span> : null}</div>
      {p.flat ? <p class="lnd-flat">{h.sub}</p> : null}
      {p.run ? <GetRows run={p.run} withSecondary onCancel={p.onCancel} onRetry={p.onRetry} onSkip={p.onSkip} /> : null}
      {active ? (
        <div class="lnd-foot">
          <span class="muted small">{h.sub}</span><span class="grow" />
          <button type="button" class="ds-btn" disabled={p.cancelling} onClick={p.onCancel}>{p.cancelling ? $t("datastep.landpanel.stopping") : $t("aisettings.cancel")}</button>
        </div>
      ) : null}
    </section>
  );
}

/** The World card: what was made, then Next: Add to this model… (primary) and Run. Nothing else. */
export function WorldCard(p: { model: WorldCardModel; onAddToModel: () => void; onRun: () => void; onClose: () => void }) {
  const m = p.model;
  return (
    <section class="lnd-card" aria-label={$t("datastep.landcards.what_was_made")} data-tour="datastep.world-card">
      <div class="lnd-head"><h2>{m.heading}</h2><span class="grow" /><button type="button" class="lnd-x" aria-label={$t("datastep.landcards.close_this_card")} onClick={p.onClose}>×</button></div>
      {m.flat ? <p class="lnd-flat"><b>{m.flatCaption}</b> {$t("datastep.landcards.your_place_and_patch_size")}</p> : null}
      <div class="lnd-made" role="table" aria-label={$t("datastep.landcards.what_was_made")}>
        {m.rows.map((r, i) => (
          <div class="lnd-mrow" role="row" key={i}>
            <span role="cell">{r.label}{r.variable ? <> → <code>{r.variable}</code></> : null}</span>
            <span role="cell">{r.basis ? <BasisChip basis={r.basis} extra={r.basisExtra} /> : <span class="muted">{r.muted}</span>}</span>
          </div>
        ))}
        <div class="lnd-mrow" role="row"><span role="cell">{$t("datastep.EraView.era")}</span><span role="cell">{m.eraText}</span></div>
        <div class="lnd-mrow" role="row"><span role="cell">{$t("datastep.landcards.scores")}</span><span role="cell" class="muted">{m.scoresText}</span></div>
        {m.patchesText ? <div class="lnd-mrow" role="row"><span role="cell">{$t("datastep.landcards.patches")}</span><span role="cell">{m.patchesText}</span></div> : null}
      </div>
      {m.creditsLine ? <p class="muted small">{m.creditsLine}</p> : null}
      <div class="lnd-next"><b>{$t("datastep.landcards.next")}</b>
        <button type="button" class="ds-btn primary" data-tour="datastep.add-to-model" onClick={p.onAddToModel}>{m.next.addToModel}</button>
        <button type="button" class="ds-btn" onClick={p.onRun}>{m.next.run}</button>
      </div>
    </section>
  );
}
