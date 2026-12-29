// Settings: a sidebar of pages in groups, a search over every
// setting, and one row per setting. The pages: Appearance (themes, the custom theme
// editor, text size and fonts), Running models (the engine and its speed), the
// Flowchart (new charts and the assistant's changes), Roles and walkthroughs
// (instructor, student and so on), AI features and
// Providers and keys (aisettings.tsx), Programs and agents and the
// Mobile companion (companion.tsx).

import { useEffect, useRef, useState } from "preact/hooks";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "../icons";
import { errorText, ipc } from "../ipc";
import {
  BUILT_IN, TOKEN_LABELS, TOKEN_NAMES, contrastProblems, customTheme, parseCustomTheme, applyTheme,
  type CustomThemeFile, type Theme, type TokenName,
} from "../themes";
import { aiSetting, AiPage, LocalAgents, ProvidersPage } from "./aisettings";
import { CompanionPage } from "./companion";
import { MapLibreSection } from "../map/maplibresettings";
import { GetNetLogo } from "../engine/getnetlogo";
import { ChartEditor, chartApproval, saveUserChart, userChart, type ChartApproval } from "../flow/concept";
import { CHANGE_KINDS, CHANGE_LABEL } from "../flow/proposals";
import { defaultChart } from "../flow/shapes";
import { nameId, Row, Section, Toggle } from "./settingrow";
import { recordClicks } from "../view2d/viewmouse";
import { buildFeatures, featureOn } from "../features";
import { normalizeColor } from "../interface/background";
import { warningFor } from "../interface/backgroundui";
import { GROUPS, pagesOn, pageOf, resolveTarget, searchSettings, type PageId } from "./settingspages";
import { RealPlacesPage } from "../datastep/RealPlacesPage";
import { OpenDataPage } from "./opendata";
import { UpdatesPage } from "../update/update";
import { addActivity, customThemes, loadCustomThemes, model, openModel, project, refreshTheme, saveSettings, settings, settingsOpen, showToast, theme } from "../state";
import { confirmDialog } from "../shell/dialog";
import { RolePicker } from "../roles/rolepicker";
import { roleNames, rolesOf, rolesPatch } from "../roles/roles";
import { addedList, allTours, openTourFile, removeAdded, startTour } from "../walkthrough/engine";
import { interfaceStyle, resetFloatingPlaces, StylePicker, toggleInterfaceStyle } from "../shell/floating";
import { applyZoom } from "../shell/view";
import { ZOOM_STEPS, zoomLabel, zoomOf } from "../shell/zoom";
import { $t } from "../i18n";
import { LanguagePicker } from "../firstrun/languagepicker";

function Swatch({ t }: { t: Theme }) {
  const k = t.tokens;
  return (
    <span class="sw" aria-hidden="true">
      <span style={{ background: k.bgPanel }} /><span style={{ background: k.bgSide }} />
      <span style={{ background: k.accent }} /><span style={{ background: k.synKeyword }} /><span style={{ background: k.text }} />
    </span>
  );
}

/** Moves the focus among `selector` inside the element with the arrow keys, Home and End. */
function arrowKeys(e: KeyboardEvent, selector: string, onTop?: () => void) {
  if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
  const items = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>(selector)];
  const at = items.indexOf(document.activeElement as HTMLElement);
  if (at < 0) return;
  e.preventDefault();
  if (e.key === "ArrowUp" && at === 0 && onTop) { onTop(); return; }
  const next = e.key === "Home" ? 0 : e.key === "End" ? items.length - 1
    : Math.max(0, Math.min(items.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)));
  items[next]?.focus();
}

export function SettingsDialog() {
  const asked = resolveTarget(settingsOpen.value, settings.value.settingsPage);
  // A page the build does not have (Real places, without model-new-from-place) opens Appearance instead.
  const first = pagesOn(buildFeatures.value).some((p) => p.id === asked.page) ? asked : { page: "appearance" as PageId, setting: null };
  const [page, setPage] = useState<PageId>(first.page);
  const [query, setQuery] = useState("");
  // The setting to scroll to and focus once its page is shown.
  const [jump, setJump] = useState<{ setting: string | null; n: number }>({ setting: first.setting, n: 0 });
  const searchRef = useRef<HTMLInputElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const close = () => { settingsOpen.value = false; refreshTheme(); };
  const go = (p: PageId, setting: string | null = null) => {
    setPage(p); setQuery(""); setJump((j) => ({ setting, n: j.n + 1 }));
    if (settings.value.settingsPage !== p) void saveSettings({ settingsPage: p });
  };
  // Opened again on another page (the Chat panel's gear while Settings is open).
  const target = settingsOpen.value;
  const opened = useRef(target);
  useEffect(() => {
    if (opened.current === target) return;
    opened.current = target;
    const r = resolveTarget(target, settings.value.settingsPage);
    go(r.page, r.setting);
  }, [target]);
  useEffect(() => {
    if (jump.setting) {
      const row = document.getElementById(`set-${jump.setting}`);
      if (row) {
        row.scrollIntoView({ block: "center" });
        (row.querySelector<HTMLElement>(".set-control button, .set-control input, .set-control select") ?? row).focus({ preventScroll: true });
        row.classList.remove("flash"); void row.offsetWidth; row.classList.add("flash");
        return;
      }
    }
    if (bodyRef.current) bodyRef.current.scrollTop = 0;
    if (jump.n === 0) searchRef.current?.focus();
  }, [jump]);
  const shownPages = pagesOn(buildFeatures.value);
  const hits = searchSettings(query, buildFeatures.value);
  const searching = query.trim() !== "";
  const current = pageOf(page);
  return (
    <div class="overlay" onClick={close} onKeyDown={(e) => { if (e.key === "Escape") close(); }}>
      <div class="settings prefs" role="dialog" aria-modal="true" aria-labelledby="settings-h" onClick={(e) => e.stopPropagation()}>
        <nav class="prefs-nav" aria-labelledby="settings-h">
          <h2 id="settings-h">{$t("settings.settings")}</h2>
          <div class="prefs-search">
            <Icon name="search" />
            <input ref={searchRef} type="search" placeholder={$t("settings.search_settings")} aria-label={$t("settings.search_settings")}
              aria-controls="prefs-body" value={query}
              onInput={(e) => setQuery((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => {
                if (e.key === "Escape" && query) { e.stopPropagation(); setQuery(""); }
                else if (e.key === "ArrowDown" && hits.length) { e.preventDefault(); bodyRef.current?.querySelector<HTMLElement>(".set-hit")?.focus(); }
                else if (e.key === "Enter" && hits.length) go(hits[0].page, hits[0].id);
              }} />
          </div>
          <div class="prefs-pages" onKeyDown={(e) => arrowKeys(e, ".prefs-page")}>
            {GROUPS.map((g) => (
              <div class="prefs-group" role="group" aria-label={g}>
                <div class="prefs-group-h" aria-hidden="true">{g}</div>
                {shownPages.filter((p) => p.group === g).map((p) => {
                  const n = searching ? hits.filter((h) => h.page === p.id).length : null;
                  return (
                    <button class={n === 0 ? "prefs-page none" : "prefs-page"} aria-current={!searching && page === p.id ? "page" : undefined}
                      onClick={() => go(p.id)}>
                      <Icon name={p.icon} /><span>{p.name}</span>
                      {n ? <span class="prefs-count" aria-label={`${n} matching`}>{n}</span> : null}
                    </button>
                  );
                })}
              </div>
            ))}
          </div>
        </nav>
        <div class="prefs-body" id="prefs-body" ref={bodyRef}>
          <button class="icon-btn prefs-close" aria-label={$t("settings.close_settings")} title={$t("settings.close_esc")} onClick={close}><Icon name="close" /></button>
          {searching ? (
            <div class="set-page">
              <h3 class="set-page-h">{$t("settings.search_results")}</h3>
              <p class="set-desc" role="status">
                {hits.length === 0 ? <>No setting matches “{query.trim()}”. Try another word, such as theme, text, engine or key.</>
                  : hits.length === 1 ? "1 setting matches." : `${hits.length} settings match.`}
              </p>
              <ul class="set-hits" onKeyDown={(e) => arrowKeys(e, ".set-hit", () => searchRef.current?.focus())}>
                {hits.map((s) => (
                  <li>
                    <button class="set-hit" onClick={() => go(s.page, s.id)}>
                      <span class="set-where">{pageOf(s.page).name} › {s.section}</span>
                      <span class="set-name">{s.name}</span>
                      <span class="set-desc">{s.desc}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          ) : (
            <div class="set-page" key={page}>
              <h3 class="set-page-h">{current.title}</h3>
              {page === "appearance" && <AppearancePage />}
              {page === "running" && <RunningPage />}
              {page === "places" && <RealPlacesPage />}
              {page === "opendata" && <OpenDataPage />}
              {page === "flowchart" && <FlowchartPage />}
              {page === "teaching" && <TeachingPage />}
              {page === "updates" && <UpdatesPage />}
              {page === "ai" && <AiPage />}
              {page === "providers" && <ProvidersPage />}
              {page === "programs" && <ProgramsPage />}
              {page === "companion" && <CompanionPage />}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function AppearancePage() {
  const s = settings.value;
  const [editing, setEditing] = useState<CustomThemeFile | null>(null);
  const all: { id: string; name: string; theme?: Theme }[] = [
    { id: "", name: "Follow the system" },
    ...BUILT_IN.map((t) => ({ id: t.id, name: t.name, theme: t })),
    ...customThemes.value.map((t) => ({ id: t.id, name: t.name, theme: t })),
  ];
  const size = (key: "fontSize" | "codeFontSize", sizes: number[]) => (
    <select aria-labelledby={nameId(key === "fontSize" ? "font-size" : "code-font-size")} value={String(s[key] || 13)}
      onChange={(e) => saveSettings({ [key]: Number((e.target as HTMLSelectElement).value) })}>
      {sizes.map((n) => <option value={String(n)}>{n} px{n === 13 ? " (standard)" : ""}</option>)}
    </select>
  );
  return (
    <>
      <Section title={$t("settings.language")}>
        <Row id="language"><LanguagePicker labelledBy={nameId("language")} /></Row>
      </Section>
      <Section title={$t("settings.theme")}>
        <Row id="theme" wide>
          <div class="theme-grid" role="radiogroup" aria-labelledby={nameId("theme")}>
            {all.map((t) => (
              <button class="theme-card" role="radio" aria-checked={s.theme === t.id}
                onClick={() => saveSettings({ theme: t.id })}>
                {t.theme ? <Swatch t={t.theme} /> : <span class="sw" aria-hidden="true"><span style="background:#fff" /><span style="background:#1e1f22" /></span>}
                <div>{t.name}</div>
              </button>
            ))}
          </div>
        </Row>
        <Row id="custom-theme">
          <div class="actions">
            <button class="btn" onClick={() => setEditing({ format: 1, name: "My theme", base: theme.value.id.startsWith("custom:") ? "light" : theme.value.id, tokens: {} })}>
              <Icon name="add" /> {$t("settings.new")}
            </button>
            {s.theme.startsWith("custom:") && (
              <button class="btn" onClick={() => {
                const t = customThemes.value.find((c) => c.id === s.theme);
                if (t) setEditing({ format: 1, name: t.name, base: baseOf(t), tokens: { ...t.tokens }, font: t.font, codeFont: t.codeFont });
              }}><Icon name="edit" /> {$t("settings.edit_this_theme")}</button>
            )}
            <button class="btn" onClick={importTheme}>{$t("settings.import")}</button>
          </div>
        </Row>
        {editing && <ThemeEditor file={editing} onDone={() => setEditing(null)} />}
      </Section>
      <Section title={$t("settings.layout")}>
        <Row id="interface-style" wide>
          <StylePicker value={interfaceStyle.value} onChange={(st) => { if (st !== interfaceStyle.value) void toggleInterfaceStyle(); }} />
        </Row>
        <Row id="floating-places">
          <button class="btn" onClick={() => void resetFloatingPlaces()}>{$t("settings.put_them_back")}</button>
        </Row>
      </Section>
      <Section title={$t("settings.interface_tab")}>
        <InterfaceBackgroundRow />
      </Section>
      <Section title={$t("settings.text")}>
        <Row id="zoom">
          <select aria-labelledby={nameId("zoom")} value={String(zoomOf(s.zoom))}
            onChange={(e) => saveSettings({ zoom: Number((e.target as HTMLSelectElement).value) }).then(applyZoom)}>
            {ZOOM_STEPS.map((z) => <option value={String(z)}>{zoomLabel(z)}</option>)}
          </select>
        </Row>
        <Row id="font-size">{size("fontSize", [12, 13, 14, 15, 16, 18, 20])}</Row>
        <Row id="code-font-size">{size("codeFontSize", [12, 13, 14, 15, 16, 18, 20, 24])}</Row>
      </Section>
      <Section title={$t("settings.fonts")}>
        <Row id="font" wide>
          <FontPicker id="font" label="Font" value={(s.fontFamily as string) || ""}
            onChange={(f) => saveSettings({ fontFamily: f || null })} />
        </Row>
        <Row id="code-font" wide>
          <FontPicker id="code-font" label="Code font" monoFirst value={(s.codeFontFamily as string) || ""}
            onChange={(f) => saveSettings({ codeFontFamily: f || null })} />
        </Row>
      </Section>
    </>
  );
}

/** The default background of every model's Interface tab. */
function InterfaceBackgroundRow() {
  const saved = normalizeColor(typeof settings.value.interfaceBackground === "string" ? settings.value.interfaceBackground : null);
  const [hex, setHex] = useState(saved ?? "");
  useEffect(() => setHex(saved ?? ""), [saved]);
  const save = (c: string | null) => saveSettings({ interfaceBackground: c });
  const commit = () => {
    const c = normalizeColor(hex);
    if (c) { if (c !== saved) void save(c); } else setHex(saved ?? "");
  };
  const warning = warningFor(saved);
  return (
    <Row id="interface-background" note={warning && <span role="status" style="color: var(--warning)">{warning}</span>}>
      <div class="actions">
        <input type="color" aria-labelledby={nameId("interface-background")} value={saved ?? theme.value.tokens.bgPanel}
          onChange={(e) => void save(normalizeColor((e.target as HTMLInputElement).value))} />
        <input type="text" class="bg-hex" aria-label={$t("settings.color_as_rrggbb")} placeholder={$t("settings.rrggbb")} maxLength={7} spellcheck={false} value={hex}
          onInput={(e) => setHex((e.target as HTMLInputElement).value)} onBlur={commit}
          onKeyDown={(e) => { if (e.key === "Enter") commit(); }} />
        <button class="btn" disabled={!saved} onClick={() => void save(null)}>{$t("settings.follow_the_theme")}</button>
      </div>
    </Row>
  );
}

const PARALLEL_MODES: { value: string; label: string; text: string }[] = [
  { value: "off", label: "Off", text: "Every ask runs its agents one after another, as NetLogo does." },
  {
    value: "exact",
    label: "Exact",
    text: "Asks whose agents don't affect one another and draw no random numbers run on several processor cores. The results are NetLogo's, bit for bit.",
  },
  {
    value: "fast",
    label: "Fast (not NetLogo's numbers)",
    text: "Asks whose agents draw random numbers run on several cores too, each agent drawing from a generator of its own. Results are the same on any number of cores and reproducible from the seed, but they differ from NetLogo's wherever agents draw, and are recorded as the fast mode's.",
  },
];

/** The engine and, on the native engine, the parallel mode and GPU diffusion. A project's own choices in logos.toml win; NetLogo's runs use neither. */
function TeachingPage() {
  const roles = rolesOf(settings.value);
  const added = addedList();
  return (
    <>
      <Section title={$t("settings.which_describe_you")}>
        <Row id="roles" wide note="It tidies the menus and the start page; it guards nothing, and checking a submission is what catches changes.">
          <RolePicker roles={roles} labelledBy={nameId("roles")} onChange={(next) => {
            void saveSettings(rolesPatch(next));
            addActivity(`Roles: ${roleNames(next)}`);
          }} />
        </Row>
      </Section>
      <Section title={$t("settings.walkthroughs")}>
        <Row id="walkthroughs" wide>
          {added.length === 0 ? <p class="muted small" style="margin: 0">{$t("settings.none_added_logos_s_own_are")}</p> : (
            <ul class="tour-added">
              {added.map((a) => (
                <li>
                  <span><strong>{a.title}</strong> <span class="muted small mono">{a.from}</span></span>
                  <span>
                    <button class="btn small" onClick={() => {
                      const e = allTours().find((t) => t.source === "added" && t.tour.title === a.title);
                      if (e) { settingsOpen.value = false; startTour(e); }
                    }}>{$t("settings.start")}</button>{" "}
                    <button class="btn small" onClick={() => void removeAdded(a.title)}>{$t("settings.remove")}</button>
                  </span>
                </li>
              ))}
            </ul>
          )}
          <div class="actions" style="margin-top: 6px"><button class="btn small" onClick={() => void openTourFile()}>{$t("settings.add_a_walkthrough_file")}</button></div>
        </Row>
      </Section>
    </>
  );
}

/** A new engine choice. For the open model it offers to reopen it on that engine now;
 * otherwise the choice applies when a model opens. */
async function changeEngine(engine: string) {
  await saveSettings({ engine });
  const m = model.value;
  if (!m || (m.engine ?? "netlogo") === engine) return;
  const named = engine === "native" ? "the native engine" : "NetLogo";
  const kind = project.value?.engineKind;
  if (kind) {
    showToast(`${m.name} stays on ${kind === "native" ? "the native engine" : "NetLogo"}: its project chooses its engine (its Project page). The new choice applies to other models.`);
    return;
  }
  const r = await confirmDialog({
    title: "Reopen the model?",
    message: `${m.name} is open on ${m.engine === "native" ? "the native engine" : "NetLogo"}. Reopen it on ${named} now? Otherwise the new choice applies the next time a model opens.`,
    okLabel: "Reopen now", cancelLabel: "Later",
  });
  if (!r.ok) return;
  settingsOpen.value = false;
  await openModel(m.path);
}

function RunningPage() {
  const s = settings.value;
  const engine = s.engine === "native" ? "native" : "netlogo";
  const mode = PARALLEL_MODES.some((m) => m.value === s.parallel) ? (s.parallel as string) : "off";
  const chosen = PARALLEL_MODES.find((m) => m.value === mode)!;
  return (
    <>
      <Section title={$t("settings.engine")}>
        <Row id="engine" note={
          "On the native engine a model opens, runs, shows its view and runs its experiments without NetLogo or Java when it uses only "
          + "primitives the engine supports; otherwise it runs on NetLogo, if NetLogo is installed, and Logos names the primitives. "
          + "Each experiment's results record the engine that ran them."}>
          <select aria-labelledby={nameId("engine")} value={engine} onChange={(e) => void changeEngine((e.target as HTMLSelectElement).value)}>
            <option value="netlogo">{$t("settings.netlogo")}</option>
            <option value="native">{$t("settings.logos_native_engine")}</option>
          </select>
        </Row>
        <Row id="let-quirk" note={
          "For the native engine; NetLogo always has this bug. On unless you turn it off. With it off, a model's results can differ from NetLogo's. "
          + "Each experiment's results record which was used. A model that is open changes the next time it opens."}>
          <Toggle id="let-quirk" on={s.netlogoLetQuirk !== false} onChange={(on) => saveSettings({ netlogoLetQuirk: on })} />
        </Row>
        <GetNetLogo />
      </Section>
      <Section title={$t("settings.speed_on_the_native_engine")}>
        <Row id="parallel" note={chosen.text}>
          <select aria-labelledby={nameId("parallel")} value={mode} onChange={(e) => saveSettings({ parallel: (e.target as HTMLSelectElement).value })}>
            {PARALLEL_MODES.map((m) => <option value={m.value}>{m.label}</option>)}
          </select>
        </Row>
        <Row id="gpu" note={
          "Each experiment says which GPU it used, or why it used none (no GPU, a GPU whose results failed Logos's check, or a world too small to gain from it)."}>
          <Toggle id="gpu" on={s.gpu === true} onChange={(on) => saveSettings({ gpu: on })} />
        </Row>
        <Row id="jit" note={
          "On unless you turn it off, on Windows and Linux with a 64-bit Intel or AMD processor; off unless you turn it on elsewhere. "
          + "Each experiment says how many procedures were compiled and how much of them still ran as before, or why none was (a build of Logos without it, or a processor it doesn't know)."}>
          <Toggle id="jit" on={typeof s.jit === "boolean" ? s.jit : featureOn("jit-default")} onChange={(on) => saveSettings({ jit: on })} />
        </Row>
        <p class="set-foot">
          All three also apply when a model runs in the app on the native engine, from the next time it opens; a note under the model says what
          they do. A project can set them in its logos.toml file, with <code>parallel</code>, <code>gpu</code> {$t("settings.and")} <code>jit</code> {$t("settings.under")} <code>[engine]</code>.
        </p>
      </Section>
      <Section title={$t("settings.python")}>
        <Row id="python" note={
          "A project's own Python, set on its Project page, comes first; one written into logos.toml outside Logos isn't started until you allow it there."}>
          <input type="text" aria-labelledby={nameId("python")} placeholder={$t("settings.python_2")} spellcheck={false}
            value={typeof s.python === "string" ? s.python : ""}
            onChange={(e) => saveSettings({ python: (e.target as HTMLInputElement).value.trim() })} />
        </Row>
      </Section>
      <MapLibreSection />
      <Section title="Recording the view">
        <Row id="record-clicks">
          <select aria-labelledby={nameId("record-clicks")} value={recordClicks(s.recordClicks)}
            onChange={(e) => saveSettings({ recordClicks: (e.target as HTMLSelectElement).value })}>
            <option value="invisible">Invisible</option>
            <option value="pulse">Pulse where each click was</option>
          </select>
        </Row>
      </Section>
      <Section title={$t("settings.confirmations")}>
        <Row id="confirm-apply">
          <Toggle id="confirm-apply" on={s.confirmApply !== false} onChange={(on) => saveSettings({ confirmApply: on })} />
        </Row>
      </Section>
    </>
  );
}

const APPROVALS: [ChartApproval["choice"], string, string][] = [
  ["manual", "Manual", "Chart edits wait on the canvas with approve and dismiss buttons; Build code and Fill in show an approval card."],
  ["auto", "Auto", "Changes are made at once as undoable steps, outlined on the canvas and listed in the chat. A card the chat's mode asks for is still shown."],
  ["byKind", "By kind", "Manual or Auto for each kind of change, below."],
];

/** The defaults of new charts, and Manual, Auto or By kind for the assistant's changes on the
 * flowchart (kept as `chartAssistant`). */
function FlowchartPage() {
  const c = userChart();
  const a = chartApproval();
  const save = (n: ChartApproval) => void saveSettings({ chartAssistant: n });
  return (
    <>
      <Section title={$t("settings.new_charts")}>
        <Row id="chart-defaults" wide>
          <ChartEditor value={c} onChange={(n) => void saveUserChart(n)} idPrefix="fq-defaults" />
          <div class="actions" style="margin-top: 8px">
            <button class="btn" onClick={() => void saveUserChart(defaultChart())}>{$t("settings.use_the_suggested_shapes")}</button>
          </div>
        </Row>
      </Section>
      <Section title={$t("settings.the_assistant_on_the_flowchart")}>
        <Row id="chart-assistant" note={APPROVALS.find((x) => x[0] === a.choice)?.[2]}>
          <select aria-labelledby={nameId("chart-assistant")} value={a.choice}
            onChange={(e) => save({ ...a, choice: (e.target as HTMLSelectElement).value as ChartApproval["choice"] })}>
            {APPROVALS.map(([v, label]) => <option value={v}>{label}</option>)}
          </select>
        </Row>
        {a.choice === "byKind" && (
          <table class="fq-shapes set-sub" aria-label={$t("settings.approval_by_kind_of_change")}>
            <tbody>
              {CHANGE_KINDS.map((k) => (
                <tr>
                  <td>{CHANGE_LABEL[k]}</td>
                  <td>
                    <select aria-label={CHANGE_LABEL[k]} value={a.kinds[k] ?? "manual"}
                      onChange={(e) => save({ ...a, kinds: { ...a.kinds, [k]: (e.target as HTMLSelectElement).value as "manual" | "auto" } })}>
                      <option value="manual">{$t("settings.manual")}</option>
                      <option value="auto">{$t("settings.auto")}</option>
                    </select>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Section>
    </>
  );
}

interface AllowedClient { client: string; project: string; allowed: string[] }

/** Programs allowed to use the local API, per project, with what each may do
 * without asking, and the local agents. The host owns the list; it is read fresh each time the
 * page opens. */
function ProgramsPage() {
  const [list, setList] = useState<AllowedClient[]>([]);
  const load = () => {
    invoke<{ apiClients?: AllowedClient[] }>("settings_get")
      .then((s) => setList((s.apiClients ?? []).filter((c) => c && typeof c.client === "string")))
      .catch(() => setList([]));
  };
  useEffect(load, []);
  return (
    <>
      <Section title={$t("settings.programs_allowed_to_use_logos")}>
        <Row id="allowed-programs" wide>
          {list.length === 0
            ? <p class="set-desc" style="margin: 0">{$t("settings.none_yet")}</p>
            : (
              <ul class="allowed-clients">
                {list.map((c) => (
                  <li>
                    <b>{c.client}</b> <span class="muted" title={c.project}>{c.project}</span>
                    <div>{c.allowed.length ? `Allowed without asking: ${c.allowed.join(", ")}` : "Asks before every change"}</div>
                    <button class="btn" onClick={async () => {
                      try { await invoke("api_forget_client", { client: c.client, project: c.project }); load(); }
                      catch (e) { showToast(errorText(e)); }
                    }}>{$t("settings.forget")}</button>
                  </li>
                ))}
              </ul>
            )}
        </Row>
      </Section>
      <Section title={$t("settings.local_agents")}>
        {aiSetting() ? <LocalAgents /> : (
          <Row id="local-agents" note="Turn on AI features, on the AI features page, to mark local agents: agents connect only while it is on." />
        )}
      </Section>
    </>
  );
}

function baseOf(t: Theme): string {
  return t.dark ? (t.highContrast ? "hc-dark" : "dark") : t.highContrast ? "hc-light" : "light";
}

async function importTheme() {
  const path = await openDialog({ multiple: false, filters: [{ name: "Logos theme", extensions: ["json"] }] });
  if (typeof path !== "string") return;
  try {
    const json = await invoke<string>("theme_import", { path });
    const file = parseCustomTheme(json);
    if (!file) throw new Error("This file isn't a Logos theme.");
    await ipc.themeSave(file.name, JSON.stringify(file, null, 2));
    await loadCustomThemes();
    await saveSettings({ theme: `custom:${file.name}` });
    showToast(`Imported theme ${file.name}`);
  } catch (e) {
    showToast(`Can't import: ${errorText(e)}`);
  }
}

function ThemeEditor({ file, onDone }: { file: CustomThemeFile; onDone: () => void }) {
  const [draft, setDraft] = useState<CustomThemeFile>(file);
  const preview = customTheme(draft);
  const problems = contrastProblems(preview.tokens);
  // Live preview: the whole window shows the draft while the editor is open.
  useEffect(() => { applyTheme(preview, settings.value.fontSize, settings.value.codeFontSize,
    settings.value.fontFamily as string | undefined, settings.value.codeFontFamily as string | undefined); }, [JSON.stringify(draft)]);
  useEffect(() => () => refreshTheme(), []);
  const set = (name: TokenName, value: string) => setDraft({ ...draft, tokens: { ...draft.tokens, [name]: value } });
  const save = async () => {
    const json = JSON.stringify({ ...draft, tokens: preview.tokens }, null, 2);
    try {
      await ipc.themeSave(draft.name, json);
      await loadCustomThemes();
      await saveSettings({ theme: `custom:${draft.name}` });
      showToast(`Saved theme ${draft.name}`);
      onDone();
    } catch (e) {
      showToast(`Can't save the theme: ${errorText(e)}`);
    }
  };
  const exportFile = async () => {
    const path = await saveDialog({ defaultPath: `${draft.name}.json`, filters: [{ name: "Logos theme", extensions: ["json"] }] });
    if (!path) return;
    try {
      await invoke("theme_export", { path, json: JSON.stringify({ ...draft, tokens: preview.tokens }, null, 2) });
      showToast($t("settings.theme_exported"));
    } catch (e) { showToast(`Can't export: ${errorText(e)}`); }
  };
  const remove = async () => {
    try {
      await ipc.themeDelete(draft.name);
      await loadCustomThemes();
      if (settings.value.theme === `custom:${draft.name}`) await saveSettings({ theme: "" });
      onDone();
    } catch (e) { showToast(errorText(e)); }
  };
  return (
    <section aria-labelledby="editor-h" class="card set-sub">
      <h4 id="editor-h" style="margin: 0 0 8px">{$t("settings.custom_theme")}</h4>
      <div class="actions" style="margin-bottom: 10px">
        <label>{$t("settings.name")} <input type="text" value={draft.name} onInput={(e) => setDraft({ ...draft, name: (e.target as HTMLInputElement).value })} /></label>
        <label>{$t("settings.start_from")} <select value={draft.base} onChange={(e) => setDraft({ ...draft, base: (e.target as HTMLSelectElement).value, tokens: {} })}>
          {BUILT_IN.map((t) => <option value={t.id}>{t.name}</option>)}
        </select></label>
        <label>{$t("settings.font")} <input type="text" placeholder={$t("settings.ibm_plex_sans")} value={draft.font ?? ""} onInput={(e) => setDraft({ ...draft, font: (e.target as HTMLInputElement).value || undefined })} /></label>
        <label>{$t("settings.code_font")} <input type="text" placeholder={$t("settings.ibm_plex_mono")} value={draft.codeFont ?? ""} onInput={(e) => setDraft({ ...draft, codeFont: (e.target as HTMLInputElement).value || undefined })} /></label>
      </div>
      <div class="token-grid">
        {TOKEN_NAMES.map((n) => (
          <div class="token-row">
            <input type="color" aria-label={TOKEN_LABELS[n]} value={preview.tokens[n]} onInput={(e) => set(n, (e.target as HTMLInputElement).value)} />
            <input class="hex" type="text" aria-label={`${TOKEN_LABELS[n]} hex value`} value={preview.tokens[n]}
              onChange={(e) => set(n, (e.target as HTMLInputElement).value)} />
            <span>{TOKEN_LABELS[n]}</span>
          </div>
        ))}
      </div>
      <div role="status" style="margin-top: 10px">
        {problems.length === 0
          ? <p class="ok" style="margin: 0">{$t("settings.every_text_and_control_color_is")}</p>
          : (
            <div>
              <p style="margin: 0 0 4px; color: var(--warning)">{$t("settings.some_colors_are_below_the_wcag")}</p>
              <ul class="problems-list">
                {problems.map((p) => <li>{TOKEN_LABELS[p.fg]} on {TOKEN_LABELS[p.bg]}: {p.ratio}:1, needs {p.needed}:1</li>)}
              </ul>
            </div>
          )}
      </div>
      <div class="actions" style="margin-top: 10px">
        <button class="btn primary" onClick={save}>{$t("settings.save_theme")}</button>
        <button class="btn" onClick={exportFile}>{$t("settings.export")}</button>
        {customThemes.value.some((t) => t.name === draft.name) && <button class="btn" onClick={remove}>{$t("settings.delete")}</button>}
        <button class="btn" onClick={onDone}>{$t("settings.cancel")}</button>
      </div>
    </section>
  );
}

interface FontFamily { family: string; monospace: boolean }
let fontCache: FontFamily[] | null = null;

/** A searchable list of the fonts installed on the computer, each shown in its own font, named
 * by its row (`id`). */
function FontPicker({ id, label, value, onChange, monoFirst }: { id: string; label: string; value: string; onChange: (f: string) => void; monoFirst?: boolean }) {
  const [fonts, setFonts] = useState<FontFamily[] | null>(fontCache);
  const [filter, setFilter] = useState("");
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (fontCache) return;
    invoke<FontFamily[]>("system_fonts").then((f) => { fontCache = f; setFonts(f); }).catch(() => setFonts([]));
  }, []);
  const list = (fonts ?? [])
    .filter((f) => !filter || f.family.toLowerCase().includes(filter.toLowerCase()))
    .sort((a, b) => (monoFirst ? Number(b.monospace) - Number(a.monospace) : 0) || a.family.localeCompare(b.family));
  return (
    <div class="font-picker">
      <button class="btn font-current" aria-haspopup="listbox" aria-expanded={open} aria-labelledby={`${nameId(id)} ${id}-current`}
        style={value ? { fontFamily: `"${value}"` } : undefined} onClick={() => setOpen(!open)}>
        <span id={`${id}-current`}>{value || "Theme default (IBM Plex)"}</span>
      </button>
      {open && (
        <div class="font-pop">
          <input type="text" placeholder={$t("settings.filter_fonts")} aria-label={`Filter the ${label.toLowerCase()} list`} value={filter} autoFocus
            onInput={(e) => setFilter((e.target as HTMLInputElement).value)}
            onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setOpen(false); } }} />
          <ul role="listbox" aria-label={label}>
            <li role="option" aria-selected={!value}><button onClick={() => { onChange(""); setOpen(false); }}>{$t("settings.theme_default_ibm_plex")}</button></li>
            {fonts === null && <li class="muted">{$t("settings.reading_the_installed_fonts")}</li>}
            {list.slice(0, 400).map((f) => (
              <li role="option" aria-selected={f.family === value}>
                <button style={{ fontFamily: `"${f.family}"` }} onClick={() => { onChange(f.family); setOpen(false); }}>
                  {f.family} <span class="sample">{$t("settings.to_go_ask_turtles_fd_1")}</span>
                  {f.monospace && <span class="tag">{$t("settings.monospace")}</span>}
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
