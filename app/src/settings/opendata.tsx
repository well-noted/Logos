// Open data that needs your own key: Settings' Open data page (add, test or remove each source's key) and the
// "Get live" panel of the model's Data panel (elevation and rain, with the saved key). Logic is in
// crates/logos-app/src/opendata.rs; docs/open-data.md. The page never learns a key: it is told only whether one is
// saved. The first time Logos connects to a source it asks, and the answer is kept in Settings (`openDataApproved`),
// as for the language model servers.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { errorText } from "../ipc";
import { confirmDialog } from "../shell/dialog";
import { Row, Section } from "./settingrow";
import { saveSettings, settings, settingsOpen, showToast } from "../state";
import { featureOn } from "../features";
import { approvedSources, readYears, withSource } from "./opendatalogic";
import { $t } from "../i18n";
import "./opendata.css";

export interface OdCard {
  id: string; name: string; provider: string; kind: "elevation" | "rain" | "key-only"; gives: string; secret: string;
  keyUrl: string; termsUrl: string; keySteps: string; host: string; sends: string; license: string; licenseUrl: string; note: string;
  saved: boolean; fromEnvironment: boolean; live: string | null; canTest: boolean;
}
interface OdView { needsPassphrase: boolean; cards: OdCard[] }
interface OdConsent { id: string; host: string; provider: string; question: string }
interface OdEvent { job: number; source: string; state: "running" | "waiting" | "done" | "failed" | "cancelled"; text: string }
interface OdDone { job: number; source: string; ok: boolean; cancelled: boolean; text: string; files: string[]; credit: string | null; unchanged: boolean }

/** Whether the build has open data (the host says so once at start). */
export const openDataOn = (): boolean => featureOn("open-data");

function useCards() {
  const [view, setView] = useState<OdView | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const load = () => { invoke<OdView>("opendata_cards").then((v) => { setView(v); setFailed(null); }).catch((e) => setFailed(errorText(e))); };
  useEffect(load, []);
  return { view, failed, reload: load };
}

// ---- Settings, Open data --------------------------------------------------------------------------------------------

export function OpenDataPage() {
  const { view, failed, reload } = useCards();
  const approved = approvedSources(settings.value.openDataApproved);
  return (
    <>
      <Section title={$t("opendata.keys")}>
        <Row id="opendata-keys" wide>
          {failed ? <p class="muted small" role="alert">{$t("opendata.the_list_could_not_be_made", { failed: failed })}</p> : null}
          {view?.needsPassphrase ? <p class="muted small">{$t("opendata.unlock_the_secrets_file_in_a_project")}</p> : null}
          <div class="od-cards">
            {(view?.cards ?? []).map((c) => <KeyCard card={c} locked={!!view?.needsPassphrase} approved={approved.includes(c.id)} onChanged={reload} />)}
          </div>
        </Row>
      </Section>
      <Section title={$t("opendata.connections_you_allowed")}>
        <Row id="opendata-allowed" note={approved.length ? $t("opendata.allowed_sources", { sources: approved.join(", ") }) : $t("opendata.none_yet_logos_asks_the_first_time")}>
          <button class="btn" disabled={!approved.length} onClick={() => { void saveSettings({ openDataApproved: [] }); }}>{$t("aisettings.forget_them_all")}</button>
        </Row>
      </Section>
    </>
  );
}

function KeyCard({ card: c, locked, approved, onChanged }: { card: OdCard; locked: boolean; approved: boolean; onChanged: () => void }) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState("");
  const [result, setResult] = useState<{ ok: boolean; words: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    try {
      await invoke("opendata_key_set", { id: c.id, value });
      setValue(""); setEditing(false); setResult(null); onChanged();
      showToast($t("opendata.the_key_for_provider_is_saved_in_the", { provider: c.provider }));
    } catch (e) { showToast(errorText(e)); }
  };
  const remove = async () => {
    try { await invoke("opendata_key_remove", { id: c.id }); setResult(null); onChanged(); showToast($t("opendata.the_key_for_provider_is_removed", { provider: c.provider })); }
    catch (e) { showToast(errorText(e)); }
  };
  const runTest = async () => {
    setBusy(true); setResult(null);
    try { setResult(await invoke<{ ok: boolean; words: string }>("opendata_test", { id: c.id })); }
    catch (e) { setResult({ ok: false, words: errorText(e) }); }
    finally { setBusy(false); }
  };
  return (
    <div class="od-card" role="group" aria-label={c.name}>
      <div><b>{c.name}</b> <span class="muted small">{c.provider}</span></div>
      <div class="muted small">{c.gives}</div>
      <div class="muted small">
        {$t("opendata.where_to_get_a_key")} <a href={c.keyUrl} target="_blank" rel="noreferrer noopener">{$t("opendata.provider_s_page", { provider: c.provider })}</a>. {c.keySteps}
      </div>
      <div class="muted small">
        {$t("opendata.terms_you_accept_them_on")} <a href={c.termsUrl} target="_blank" rel="noreferrer noopener">{$t("opendata.the_provider_s_page")}</a>; {$t("opendata.logos_never_clicks_accept_for_you")} {$t("opendata.license_of_the_data", { license: c.license })}
      </div>
      {c.note ? <div class="muted small">{c.note}</div> : null}
      <div class="key-field">
        <span>{c.secret}: {c.saved ? <b>{$t("status.saved")}{c.fromEnvironment ? ` ${$t("opendata.from_the_environment_logos_started_in")}` : ""}</b> : <span class="muted">{$t("opendata.not_saved")}</span>}</span>
        {locked ? null : editing ? (
          <>
            <input type="password" autocomplete="off" aria-label={$t("opendata.key_for_provider", { provider: c.provider })} value={value} autoFocus
              onInput={(e) => setValue((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => { if (e.key === "Enter" && value.trim()) void save(); if (e.key === "Escape") { e.stopPropagation(); setValue(""); setEditing(false); } }} />
            <button class="btn small primary" disabled={!value.trim()} onClick={save}>{$t("aisettings.save")}</button>
            <button class="btn small" onClick={() => { setValue(""); setEditing(false); }}>{$t("aisettings.cancel")}</button>
          </>
        ) : (
          <>
            <button class="btn small" onClick={() => setEditing(true)}>{c.saved ? $t("notebooks.change") : $t("opendata.add_key")}</button>
            <button class="btn small" disabled={!c.saved || busy || !c.canTest} title={c.canTest ? $t("opendata.asks_the_provider_whether_it_accepts_the_key") : $t("opendata.this_key_cannot_be_checked_without_using_it")} onClick={runTest}>{busy ? $t("opendata.testing") : $t("opendata.test")}</button>
            <button class="btn small" disabled={!c.saved || c.fromEnvironment} onClick={remove}>{$t("settings.remove")}</button>
          </>
        )}
      </div>
      {!c.canTest && c.saved ? <div class="muted small">{c.kind === "key-only" ? $t("opendata.there_is_no_test_for_this_one_nothing_in") : $t("opendata.there_is_no_test_for_this_one_checking_it")}</div> : null}
      {result ? <div class={`od-result ${result.ok ? "ok" : "no"}`} role="status">{result.words}</div> : null}
      {c.live ? <div class="muted small">{$t("opendata.get_live_live", { live: c.live })}</div> : null}
      <div class="muted small">{approved ? $t("opendata.you_allowed_logos_to_connect_to_host", { host: c.host }) : $t("opendata.logos_asks_before_it_first_connects_to_host", { host: c.host })}</div>
    </div>
  );
}

// ---- the Data panel: Get live ---------------------------------------------------------------------------------------

/** Allowed already, or ask once; the answer is kept. */
async function allowed(id: string): Promise<boolean> {
  const list = approvedSources(settings.value.openDataApproved);
  if (list.includes(id)) return true;
  const q = await invoke<OdConsent>("opendata_consent", { id });
  const r = await confirmDialog({ title: $t("opendata.connect_to_provider", { provider: q.provider }), message: q.question, okLabel: $t("opendata.allow"), cancelLabel: $t("recovery.not_now") });
  if (!r.ok) return false;
  await saveSettings({ openDataApproved: withSource(list, id) });
  return true;
}

export function OpenDataLive({ id, eras, onDone }: { id: number; eras?: [number, number][]; onDone: () => void }) {
  const { view } = useCards();
  const first = eras && eras.length ? Math.min(...eras.map((e) => e[0])) : 1991;
  const last = eras && eras.length ? Math.max(...eras.map((e) => e[1])) : 2020;
  const [from, setFrom] = useState(String(Math.max(first, 1940)));
  const [to, setTo] = useState(String(Math.max(last, 1940)));
  const [job, setJob] = useState<{ n: number; source: string } | null>(null);
  const [line, setLine] = useState<{ source: string; text: string; state: string } | null>(null);
  useEffect(() => {
    const offs: Array<() => void> = [];
    let gone = false;
    const keep = (p: Promise<() => void>) => p.then((u) => { if (gone) u(); else offs.push(u); });
    keep(listen<OdEvent>("opendata-progress", (e) => setLine({ source: e.payload.source, text: e.payload.text, state: e.payload.state })));
    keep(listen<OdDone>("opendata-done", (e) => {
      setJob(null);
      setLine({ source: e.payload.source, text: e.payload.text, state: e.payload.ok ? "done" : e.payload.cancelled ? "cancelled" : "failed" });
      if (e.payload.ok) { showToast(e.payload.text); onDone(); }
    }));
    return () => { gone = true; offs.forEach((u) => u()); };
  }, []);
  if (!openDataOn()) return null;
  const cards = (view?.cards ?? []).filter((c) => c.kind !== "key-only");
  if (!cards.length) return null;
  const years = readYears(from, to);
  const start = async (c: OdCard) => {
    if (c.kind === "rain" && !years) { setLine({ source: c.id, text: $t("opendata.type_whole_years_such_as_1950_and_2000"), state: "failed" }); return; }
    try {
      if (!(await allowed(c.id))) return;
      setLine({ source: c.id, text: $t("opendata.starting"), state: "running" });
      const n = await invoke<number>("opendata_live", { id, source: c.id, from: years?.from ?? null, to: years?.to ?? null });
      setJob({ n, source: c.id });
    } catch (e) { setLine({ source: c.id, text: errorText(e), state: "failed" }); }
  };
  return (
    <section class="rs-card od-live" aria-label={$t("opendata.get_live_with_your_own_key")} data-tour="datastep.open-data">
      <h3>{$t("opendata.get_live_with_your_own_key_2")}</h3>
      <p class="muted small">
        {$t("opendata.for_sources_that_need_an_account_your_key")}
      </p>
      {cards.map((c) => {
        const mine = line?.source === c.id ? line : null;
        const running = job?.source === c.id;
        return (
          <div class="od-live-row" key={c.id}>
            <div><b>{c.name}</b></div>
            <div class="muted small">{c.gives}</div>
            {c.kind === "rain" ? (
              <div class="rs-span">
                <label>{$t("opendata.from")} <input type="text" inputMode="numeric" aria-label={$t("opendata.first_year_of_rain")} value={from} onInput={(e) => setFrom((e.target as HTMLInputElement).value)} /></label>
                <label>{$t("aisettings.to")} <input type="text" inputMode="numeric" aria-label={$t("opendata.last_year_of_rain")} value={to} onInput={(e) => setTo((e.target as HTMLInputElement).value)} /></label>
                <span class="muted small">{$t("opendata.replaces_the_rain_series_the_model_has")}</span>
              </div>
            ) : null}
            <div class="od-actions">
              {c.live ? <span class="muted small">{c.live}</span> : !c.saved ? (
                <>
                  <span class="muted small">{$t("opendata.no_key_saved_yet")}</span>
                  <button type="button" class="ds-btn" onClick={() => { settingsOpen.value = "opendata"; }}>{$t("opendata.add_your_key_in_settings")}</button>
                </>
              ) : running ? (
                <button type="button" class="ds-btn" onClick={() => { void invoke("real_places_cancel", { job: job!.n }); }}>{$t("opendata.stop")}</button>
              ) : (
                <button type="button" class="ds-btn" disabled={!!job} onClick={() => void start(c)}>{$t("opendata.get_live")}</button>
              )}
            </div>
            {mine ? <div class={`od-result ${mine.state === "done" ? "ok" : mine.state === "failed" || mine.state === "cancelled" ? "no" : ""}`} role="status">{mine.text}</div> : null}
          </div>
        );
      })}
    </section>
  );
}
