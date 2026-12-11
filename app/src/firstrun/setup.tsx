// The first-time walkthrough: the setup decisions a new user
// makes once. NetLogo and the engine, the theme, whether to turn on AI and GABM features, and
// who the user is: Student, Instructor, Researcher, as many as apply (skippable: the roles then stay as they are).
// It opens on first launch and again from Help or the launcher; nothing is saved until Finish,
// except the NetLogo folder, which the engine needs at once.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { Icon, LogosMark } from "../icons";
import { ipc } from "../ipc";
import { open as openUrl } from "../links";
import { BUILT_IN } from "../themes";
import { StylePicker } from "../shell/floating";
import { STYLE_NAMES, styleOf, type InterfaceStyle } from "../interface/style";
import { addActivity, appInfo, chooseNetLogoFolder, customThemes, engine, refreshTheme, saveSettings, settings, startupFile } from "../state";
import { RolePicker } from "../roles/rolepicker";
import { Cards } from "./wizardcards";
import { roleNames, rolesChosen, rolesOf, rolesPatch, type Role } from "../roles/roles";
import { featureOn } from "../features";
import { ViewOptions } from "../datastep/ViewOptions";
import { S } from "../datastep/strings";
import { GetNetLogo } from "../engine/getnetlogo";
import { PLACE_VIEW_DEFAULT, PLACE_VIEW_FEATURE, isPlaceView, placeViewOf, placeViewPatch, type PlaceDataView } from "../datastep/placeviewlogic";
import { $t } from "../i18n";
import { LANGUAGE_IN_ALL, LanguagePicker } from "./languagepicker";

/** The walkthrough version a user has finished; a later version with new decisions asks again. */
export const WALKTHROUGH_VERSION = 3;

export const walkthroughOpen = signal(false);

/** Opens the walkthrough on first launch. Not when Logos was started by a Logos assignment
 * (*.lga): a student's first assignment comes first, and the walkthrough waits for a launch
 * without one. Help opens it any time. */
export function maybeOpenWalkthrough() {
  const done = Number(settings.value.walkthrough ?? 0);
  if (done >= WALKTHROUGH_VERSION) return;
  if (/\.lga$/i.test(startupFile.value ?? "")) return;
  walkthroughOpen.value = true;
}

const STEPS = ["Welcome", "NetLogo", "Appearance", "AI features", "About you", "Done"] as const;
const stepName = (i: number): string => [$t("walkthrough.step_welcome"), $t("walkthrough.step_netlogo"), $t("walkthrough.step_appearance"), $t("walkthrough.step_ai"), $t("walkthrough.step_about_you"), $t("walkthrough.step_done")][i];

interface Choices {
  engine: "netlogo" | "native";
  theme: string;
  fontSize: number;
  /** Classic or Modern. */
  style: InterfaceStyle;
  ai: boolean;
  gabm: boolean;
  /** The roles ticked; none: skipped, so the roles stay as they are. */
  roles: Role[];
  /** How the data panel looks (By era or By source); null until picked, which means By era. */
  placeView: PlaceDataView | null;
}

export function Walkthrough() {
  const s = settings.value;
  const [step, setStep] = useState(0);
  const [c, setC] = useState<Choices>(() => ({
    engine: s.engine === "native" ? "native" : "netlogo",
    theme: s.theme ?? "",
    fontSize: s.fontSize || 0,
    style: styleOf(s.interfaceStyle),
    // Preselected with what Finish writes when nothing is touched (on), so Next is never blocked.
    ai: typeof s.aiFeatures === "boolean" ? s.aiFeatures : true,
    gabm: typeof s.gabmFeatures === "boolean" ? s.gabmFeatures : true,
    roles: rolesChosen(s) ? rolesOf(s) : [],
    placeView: isPlaceView(s.placeDataView) ? s.placeDataView : null,
  }));
  const before = useRef({ theme: s.theme, fontSize: s.fontSize });
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => { dialog.current?.querySelector<HTMLElement>("h2")?.focus(); }, [step]);

  // The theme and font size show at once, and go back if the walkthrough is closed unfinished.
  const preview = (patch: Partial<Choices>) => {
    const next = { ...c, ...patch };
    setC(next);
    if ("theme" in patch || "fontSize" in patch) {
      settings.value = { ...settings.value, theme: next.theme, fontSize: next.fontSize };
      refreshTheme();
    }
  };
  const close = () => {
    settings.value = { ...settings.value, theme: before.current.theme, fontSize: before.current.fontSize };
    refreshTheme();
    walkthroughOpen.value = false;
  };
  const finish = async () => {
    await saveSettings({
      engine: c.engine,
      theme: c.theme,
      fontSize: c.fontSize,
      interfaceStyle: c.style,
      aiFeatures: c.ai,
      gabmFeatures: c.gabm,
      ...(c.roles.length === 0 ? {} : rolesPatch(c.roles)),
      // Asked only in a build that has real places; the default is written when it is not picked.
      ...(featureOn(PLACE_VIEW_FEATURE) ? placeViewPatch(c.placeView ?? PLACE_VIEW_DEFAULT) : {}),
      walkthrough: WALKTHROUGH_VERSION,
    });
    // The host restarts the engine only when asked: the choice (or a NetLogo that wasn't ready) takes effect now.
    if (c.engine !== (s.engine === "native" ? "native" : "netlogo") || (c.engine === "native" && engine.value.state !== "ready")) {
      void ipc.engineRestart().then((st) => { engine.value = st; }).catch(() => {});
    }
    addActivity(`Setup: AI features ${c.ai === false ? "off" : "on"}, GABM features ${c.gabm === false ? "off" : "on"}${c.roles.length ? `, ${roleNames(c.roles)}` : ""}`);
    walkthroughOpen.value = false;
  };

  return (
    <div class="overlay wt-overlay" onKeyDown={(e) => { if (e.key === "Escape") close(); }}>
      <div class="settings wt" role="dialog" aria-modal="true" aria-labelledby="wt-title" ref={dialog}>
        <header>
          <ol class="wt-steps" aria-label={$t("walkthrough.steps")}>
            {STEPS.map((_, i) => (
              <li class={i === step ? "current" : i < step ? "done" : ""} aria-current={i === step ? "step" : undefined}>
                <span class="wt-num">{i < step ? <Icon name="check" /> : i + 1}</span>{stepName(i)}
              </li>
            ))}
          </ol>
          <button class="icon-btn" aria-label={$t("walkthrough.close_the_walkthrough")} title={$t("walkthrough.close_nothing_is_saved")} onClick={close}><Icon name="close" /></button>
        </header>
        <div class="wt-body">
          {step === 0 && <Welcome />}
          {step === 1 && <NetLogoStep engine={c.engine} onEngine={(e) => preview({ engine: e })} />}
          {step === 2 && <AppearanceStep theme={c.theme} fontSize={c.fontSize} style={c.style} onChange={preview} />}
          {step === 3 && <AiStep ai={c.ai} gabm={c.gabm} onChange={preview} />}
          {step === 4 && <RolesStep roles={c.roles} onChange={(roles) => preview({ roles })} placeView={c.placeView} onPlaceView={(placeView) => preview({ placeView })} />}
          {step === 5 && <DoneStep c={c} />}
        </div>
        <footer class="wt-foot">
          {step > 0 && <button class="btn" onClick={() => setStep(step - 1)}>{$t("walkthrough.back")}</button>}
          <span style="flex: 1" />
          {step < STEPS.length - 1
            ? <button class="btn primary" onClick={() => setStep(step + 1)}>{step === 0 ? $t("walkthrough.start") : $t("walkthrough.next")}</button>
            : <button class="btn primary" onClick={() => void finish()}>{$t("walkthrough.finish")}</button>}
        </footer>
      </div>
    </div>
  );
}

function Welcome() {
  return (
    <section>
      <h2 tabIndex={-1} id="wt-title" class="with-mark"><LogosMark size={40} />{$t("walkthrough.welcome_to_logos")}</h2>
      <p>{$t("walkthrough.logos_is_an_editor_for_netlogo")}</p>
      <p>{$t("walkthrough.a_few_decisions_first_each_one")}</p>
      <ul class="wt-list">
        <li>{$t("walkthrough.which_netlogo_logos_runs_models_on")}</li>
        <li>{$t("walkthrough.how_logos_looks")}</li>
        <li>{$t("walkthrough.whether_to_turn_on_the_ai")}</li>
        <li>{$t("walkthrough.whether_you_are_a_student_an")}</li>
      </ul>
      <div class="wt-lang">
        <label for="wt-lang">{LANGUAGE_IN_ALL}</label>
        <LanguagePicker id="wt-lang" />
      </div>
      <p class="muted">{$t("walkthrough.logos_never_changes_a_model_file")} <span class="mono">{appInfo.value?.dataDir ?? "the app data folder"}</span>.</p>
    </section>
  );
}

function NetLogoStep({ engine: chosen, onEngine }: { engine: Choices["engine"]; onEngine: (e: Choices["engine"]) => void }) {
  const e = engine.value;
  const want = appInfo.value?.netlogoVersion ?? "7.0.4";
  return (
    <section>
      <h2 tabIndex={-1} id="wt-title">{$t("walkthrough.netlogo")}</h2>
      <p>{$t("walkthrough.logos_can_run_models_on_netlogo", { want: want })}</p>
      <div class="wt-box">
        {e.state === "searching" && <p class="muted">{$t("walkthrough.looking_for_netlogo_want", { want: want })}</p>}
        {e.installs.map((i) => (
          <div class={`install${i.path === e.home ? " chosen" : ""}`}>
            {i.path === e.home ? <Icon name="check" title={$t("walkthrough.in_use")} /> : <span style="width:16px" />}
            <span>
              <div>NetLogo {i.version} {i.version !== want && <span class="muted">{$t("walkthrough.logos_needs_want", { want: want })}</span>}</div>
              <div class="path">{i.path}</div>
            </span>
          </div>
        ))}
        {e.state === "ready" && <p class="ok" role="status">{e.hello?.netlogoVersion ?? "NetLogo"} is ready.</p>}
        {e.state === "notFound" && (
          <p>{$t("walkthrough.netlogo_want_wasn_t_found_in", { want: want })}</p>
        )}
        {e.state === "notFound" && <GetNetLogo />}
        {e.state === "failed" && <p class="err">{$t("walkthrough.the_bridge_didn_t_start_error", { error: e.error ?? "" })}</p>}
        <div class="actions">
          <button class="btn small" onClick={chooseNetLogoFolder}>{$t("walkthrough.choose_folder")}</button>
          <button class="btn small" onClick={() => ipc.engineRestart().then((s) => { engine.value = s; })}>{$t("walkthrough.look_again")}</button>
          {e.state === "notFound" && <button class="btn small" onClick={() => openUrl("https://www.netlogo.org/downloads/")}>{$t("walkthrough.netlogo_s_download_page")}</button>}
        </div>
      </div>
      <h3 class="wt-h3">{$t("walkthrough.engine")}</h3>
      <Cards label={$t("walkthrough.engine")} value={chosen} onPick={onEngine} options={[
        { value: "netlogo", title: $t("walkthrough.netlogo_want", { want: want }), desc: $t("walkthrough.every_model_runs_as_it_does") },
        { value: "native", title: $t("walkthrough.logos_native_engine"), desc: $t("walkthrough.models_that_use_only_primitives_the") },
      ]} />
    </section>
  );
}

function AppearanceStep({ theme, fontSize, style, onChange }: { theme: string; fontSize: number; style: InterfaceStyle; onChange: (p: Partial<Choices>) => void }) {
  const themes = [{ id: "", name: "Follow the system (light or dark)" }, ...BUILT_IN.map((t) => ({ id: t.id, name: t.name })),
    ...customThemes.value.map((t) => ({ id: t.id, name: t.name }))];
  return (
    <section>
      <h2 tabIndex={-1} id="wt-title">{$t("walkthrough.appearance")}</h2>
      <p>{$t("walkthrough.the_theme_and_size_change_as")}</p>
      <h3 class="wt-h3">{$t("walkthrough.interface")}</h3>
      <StylePicker value={style} onChange={(st) => onChange({ style: st })} />
      <h3 class="wt-h3" style="margin-top: 14px">{$t("walkthrough.theme")}</h3>
      <Cards label={$t("walkthrough.theme")} value={theme} onPick={(id) => onChange({ theme: id })}
        options={themes.map((t) => ({ value: t.id, title: t.name }))} />
      <label class="wt-field">{$t("walkthrough.interface_text_size")}
        <select value={String(fontSize)} onChange={(e) => onChange({ fontSize: Number((e.target as HTMLSelectElement).value) })}>
          <option value="0">{$t("walkthrough.default")}</option>
          {[12, 13, 14, 15, 16, 18].map((n) => <option value={String(n)}>{$t("walkthrough.n_px", { n: n })}</option>)}
        </select>
      </label>
    </section>
  );
}

function OnOff({ labelId, value, onChange, onDesc, offDesc }: { labelId: string; value: boolean; onChange: (v: boolean) => void; onDesc: string; offDesc: string }) {
  return (
    <Cards labelledBy={labelId} value={value} onPick={onChange} options={[
      { value: true, title: $t("walkthrough.on"), desc: onDesc, tag: $t("walkthrough.default") },
      { value: false, title: $t("walkthrough.off"), desc: offDesc },
    ]} />
  );
}

function AiStep({ ai, gabm, onChange }: { ai: boolean; gabm: boolean; onChange: (p: Partial<Choices>) => void }) {
  return (
    <section>
      <h2 tabIndex={-1} id="wt-title">{$t("walkthrough.ai_features")}</h2>
      <p>{$t("walkthrough.two_separate_choices_models_experiments_notebooks")} {$t("walkthrough.ai_step_defaults")}</p>
      <div class="wt-decision">
        <div>
          <h3 class="wt-h3" id="wt-ai">{$t("walkthrough.ai_assistant_and_agent_connections")}</h3>
          <p>{$t("walkthrough.the_assistant_panel_and_ai_agents")}</p>
          <OnOff labelId="wt-ai" value={ai} onChange={(v) => onChange({ ai: v })}
            onDesc={$t("walkthrough.ai_on_desc")} offDesc={$t("walkthrough.ai_off_desc")} />
        </div>
      </div>
      <div class="wt-decision">
        <div>
          <h3 class="wt-h3" id="wt-gabm">{$t("walkthrough.gabm_features")}</h3>
          <p>{$t("walkthrough.gabm_explained")}</p>
          <OnOff labelId="wt-gabm" value={gabm} onChange={(v) => onChange({ gabm: v })}
            onDesc={$t("walkthrough.gabm_on_desc")} offDesc={$t("walkthrough.gabm_off_desc")} />
        </div>
      </div>
      <p class="muted">{$t("walkthrough.provider_key_note")}</p>
    </section>
  );
}

function RolesStep({ roles, onChange, placeView, onPlaceView }: { roles: Role[]; onChange: (roles: Role[]) => void; placeView: PlaceDataView | null; onPlaceView: (v: PlaceDataView) => void }) {
  return (
    <section data-tour="setup.roles">
      <h2 tabIndex={-1} id="wt-title">{$t("walkthrough.about_you")}</h2>
      <h3 class="wt-h3" id="wt-roles">{$t("walkthrough.which_describe_you_pick_as_many")}</h3>
      <RolePicker roles={roles} onChange={onChange} labelledBy="wt-roles" />
      <p class="muted">{$t("walkthrough.logos_shows_what_your_roles_use")}</p>
      {featureOn(PLACE_VIEW_FEATURE) && (
        <div class="wt-dataview" data-tour="setup.place-view">
          <h3 class="wt-h3" id="wt-place-view">{S["wizard.dataview.heading"]}</h3>
          <ViewOptions value={placeView ?? PLACE_VIEW_DEFAULT} tagDefault={placeView === null} onPick={onPlaceView}
            label={S["wizard.dataview.group_label"]} name="wt-place-view" />
          <p class="muted">{S["view.same_data"]} {S["view.change_later"]}</p>
        </div>
      )}
    </section>
  );
}

function DoneStep({ c }: { c: Choices }) {
  const themeName = c.theme === "" ? "Follow the system" : BUILT_IN.find((t) => t.id === c.theme)?.name ?? customThemes.value.find((t) => t.id === c.theme)?.name ?? c.theme;
  const e = engine.value;
  return (
    <section>
      <h2 tabIndex={-1} id="wt-title">{$t("walkthrough.ready")}</h2>
      <dl class="kv wt-summary">
        <dt>{$t("walkthrough.netlogo")}</dt>{c.engine === "native"
          ? <dd>{$t("walkthrough.not_needed_the_native_engine_runs")}</dd>
          : <dd class={e.state === "ready" ? "ok" : "err"}>{e.state === "ready" ? `${e.hello?.netlogoVersion ?? "NetLogo"} ready` : "not ready yet: models can't open until it is"}</dd>}
        <dt>{$t("walkthrough.engine")}</dt><dd>{c.engine === "native" ? "Logos native engine" : "NetLogo"}</dd>
        <dt>{$t("walkthrough.interface")}</dt><dd>{STYLE_NAMES[c.style].name}</dd>
        <dt>{$t("walkthrough.theme")}</dt><dd>{themeName}{c.fontSize ? `, ${c.fontSize} px text` : ""}</dd>
        <dt>{$t("walkthrough.ai_assistant")}</dt><dd>{c.ai === false ? "off" : "on"}</dd>
        <dt>{$t("walkthrough.gabm_features")}</dt><dd>{c.gabm === false ? "off" : "on"}</dd>
        <dt>{$t("walkthrough.you")}</dt><dd>{c.roles.length ? roleNames(c.roles) : "not chosen: everything shows"}</dd>
        {featureOn(PLACE_VIEW_FEATURE) && <>
          <dt>{S["done.real_places.label"]}</dt>
          <dd>{placeViewOf({ placeDataView: c.placeView }) === "sources" ? S["done.real_places.source"] : S["done.real_places.era"]}</dd>
        </>}
      </dl>
      <p>Finish saves these. Help › First-launch setup opens this again; Settings changes each one on its own. Help › Walkthroughs has guided tours, starting with <strong>{$t("walkthrough.run_your_first_model")}</strong>.</p>
    </section>
  );
}
