// The launcher and first launch: find NetLogo, check the engine, open
// something. Logos downloads NetLogo only when the user presses Get NetLogo. For a student it leads with
// their assignments: Open an assignment, the recent ones, and the walkthrough for newcomers.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { open as openUrl } from "../links";
import { Icon, LogosMark } from "../icons";
import { errorText, hostLacks, ipc, notInThisBuild } from "../ipc";
import { startScreenEngine } from "../engine/enginelabel";
import { installAdviceText, installNote, NETLOGO_VERSION, notFoundText } from "../engine/netlogoversion";
import { walkthroughOpen } from "./setup";
import { GetNetLogo } from "../engine/getnetlogo";
import { recentEntries } from "../project/recent";
import { helpPage } from "../shell/help";
import { assignmentsFirst, showsLearnAbm, suits } from "../roles/roles";
import { userRoles } from "../roles/userroles";
import { BUILT_IN_TOURS, LEARN_ABM_TOURS, allTours, isLearnAbm, startTour, tourDone, tourPlaces } from "../walkthrough/engine";
import { UNITS } from "../walkthrough/learnabm";
import {
  appInfo, chooseNetLogoFolder, engine, newModel, opening, openModel, openModelDialog, PLACE_COMING, placeAvailable, saveSettings,
  settings, settingsOpen, showToast,
} from "../state";
import { openLibrary } from "../library/library";
import { openLibrary as openModuleLibrary } from "../library/open";
import { openNewPlace } from "../newplace/hooks";
import { $t, tOr } from "../i18n";

/** Opens a Logos assignment (*.lga) the student chooses. */
async function openAssignmentDialog() {
  const path = await openDialog({ multiple: false, directory: false, filters: [{ name: "Logos assignment (*.lga)", extensions: ["lga"] }] });
  if (typeof path === "string") await openModel(path);
}

export function Launcher() {
  const e = engine.value;
  const recent = settings.value.recent;
  const ready = e.state === "ready";
  // With the native engine chosen, a missing or failed NetLogo does not block the start screen: the
  // status may be stale from before the choice, so the engine is restarted once.
  const { native, restart } = startScreenEngine(settings.value.engine as string | undefined, e);
  const [restarted, setRestarted] = useState(false);
  // While that restart is under way the old status (NetLogo's bridge error, say) is not the native engine's.
  const [restarting, setRestarting] = useState(false);
  useEffect(() => {
    if (!restart || restarted) return;
    setRestarted(true);
    setRestarting(true);
    ipc.engineRestart().then((s) => { engine.value = s; }).catch(() => {}).finally(() => setRestarting(false));
  }, [restart, restarted]);
  const starting = native && ((restart && !restarted) || restarting);
  // While a model opens, the buttons that open one wait.
  const busy = !!opening.value;
  const roles = userRoles();
  const student = assignmentsFirst(roles);
  // The recent models an assignment unpacked, with its title: a student's assignments.
  // The Learn ABM panel folds to a slim header; the choice is remembered.
  const [learnOpen, setLearnOpen] = useState(() => {
    try { return localStorage.getItem("logos.learnAbmOpen") !== "0"; } catch { return true; }
  });
  const toggleLearn = () => {
    const next = !learnOpen;
    setLearnOpen(next);
    try { localStorage.setItem("logos.learnAbmOpen", next ? "1" : "0"); } catch { /* not remembered */ }
  };
  const [assignments, setAssignments] = useState<{ path: string; title: string }[]>([]);
  useEffect(() => {
    invoke<{ path: string; title: string }[]>("assignment_recent", { recent }).then(setAssignments).catch(() => setAssignments([]));
  }, [recent.join("\n")]);
  // Every walkthrough, those for the user's roles first (allTours orders them): a student sees the
  // instructors' and researchers' too, marked as theirs, since docs/walkthroughs.md says the rest are still listed.
  const tours = allTours().filter((t) => t.source !== "assignment" && !isLearnAbm(t));
  const firstTour = BUILT_IN_TOURS.find((t) => t.id === "first-model");
  // The walkthrough the user left most recently, unfinished, offered first.
  const places = tourPlaces();
  const resume = allTours().map((t) => ({ t, place: places[t.id] })).filter((x) => x.place && !tourDone(x.t.id) && x.place.step < x.t.tour.steps.length)
    .sort((a, b) => b.place.at - a.place.at)[0] ?? null;
  const learnPanel = showsLearnAbm(roles) && (
    <section class={`card learn-panel${learnOpen ? "" : " collapsed"}`} aria-labelledby="learn-h" data-tour="start.learn-abm">
      <h2 id="learn-h">
        <button type="button" class="learn-toggle" aria-expanded={learnOpen} aria-controls="learn-body" onClick={toggleLearn}>
          <span class="learn-chev" aria-hidden="true">{learnOpen ? "▾" : "▸"}</span> {$t("launcher.learn_agent_based_modeling")}
        </button>
      </h2>
      <div id="learn-body" class="learn-body" hidden={!learnOpen}>
        <p class="muted" style="font-size: 12px; margin-top: 0">{$t("launcher.a_course_in_units_each_a")}</p>
        <ol class="learn-units">
          {UNITS.map((u, i) => {
            const entry = LEARN_ABM_TOURS.find((t) => t.id === u.tour);
            const place = entry ? places[entry.id] : undefined;
            const done = entry ? tourDone(entry.id) : false;
            const status = !entry ? $t("launcher.unit_coming") : done ? $t("launcher.unit_done") : place ? $t("launcher.unit_left_at_step", { step: place.step + 1, total: entry.tour.steps.length }) : "";
            const title = tOr(`learnabm.${u.tour}.title`, u.title), about = tOr(`learnabm.${u.tour}.about`, u.about), time = tOr(`learnabm.${u.tour}.time`, u.time);
            return (
              <li>
                <button class={`walk-card${done ? " done" : ""}`} disabled={!ready || !entry} title={about}
                  aria-labelledby={`learn-unit-${i}-title`}
                  aria-describedby={`learn-unit-${i}-about learn-unit-${i}-status`}
                  onClick={() => entry && startTour(entry, { fresh: done })}>
                  <span class="walk-num">{done ? "✓" : i}</span>
                  <span><strong id={`learn-unit-${i}-title`}>{title}</strong><span id={`learn-unit-${i}-about`} class="muted">{about}</span><span id={`learn-unit-${i}-status`} class="walk-meta">{[time, status].filter(Boolean).join(" · ")}</span></span>
                </button>
              </li>
            );
          })}
        </ol>
      </div>
    </section>
  );
  return (
    // The columns fill the window only with nothing above them; the NetLogo steps push them down, and the page scrolls.
    <main class={`launcher${learnPanel && (ready || starting) ? " fit" : ""}`} aria-label={$t("launcher.start")}>
      <div class="launcher-inner">
        <h1 class="with-mark"><LogosMark size={52} /><span>{$t("launcher.logos")}<small>{$t("launcher.netlogo_models_from_teaching_exercises_to")}</small></span></h1>
        {starting && <p class="muted" role="status">{$t("launcher.starting_the_native_engine")}</p>}
        {!ready && !starting && (native ? nativeCard() : engineCard(true))}

        <div class={`launcher-main${learnPanel ? " with-learn" : ""}`}>
        <div class="launcher-left">

        {student && (
          <section class="card welcome-wide" aria-labelledby="assign-h" data-tour="start.assignments">
            <h2 id="assign-h">{$t("launcher.your_assignments")}</h2>
            <div class="actions" style="margin-top: 8px">
              <button class="btn primary" disabled={!ready || busy} data-tour="start.open-assignment" onClick={() => void openAssignmentDialog()}>{$t("launcher.open_an_assignment")}</button>
              {firstTour && <button class="btn" disabled={!ready} onClick={() => startTour(firstTour)}>New to Logos? {firstTour.tour.title}</button>}
            </div>
            <p class="muted" style="font-size: 12px">{$t("launcher.your_instructor_sends_an_assignment_as")}</p>
            {assignments.length > 0 && (
              <ul class="recent" aria-label={$t("launcher.recent_assignments")}>
                {assignments.map((a) => (
                  <li><button disabled={!ready || busy} title={a.path} onClick={() => openModel(a.path)}>
                    <span class="name">{a.title}</span><span class="p">{recentEntries([a.path])[0]?.folder}</span>
                  </button></li>
                ))}
              </ul>
            )}
          </section>
        )}

        {/* The Welcome page, after VS Code's: Start and Recent, then the walkthroughs, on the left;
            for a student the Learn ABM course sits in its own column on the right. */}
        <section class="welcome-col" aria-labelledby="open-h">
          <h2 id="open-h">{$t("launcher.start")}</h2>
          <div class="actions" style="margin-bottom: 6px">
            <button class="btn primary" disabled={!ready || busy || hostLacks("model_new")} data-tour="start.new-model"
              title={hostLacks("model_new") ? notInThisBuild("File › New model") : undefined} onClick={() => void newModel()}>{$t("launcher.new_model")}</button>
            <button class="btn" disabled={!ready || busy || !placeAvailable()} data-tour="start.new-place"
              title={placeAvailable() ? undefined : PLACE_COMING} onClick={() => openNewPlace()}>{$t("launcher.new_model_from_a_place")}</button>
          </div>
          <ul class="welcome-links">
            <li><button class="link-btn" disabled={!ready || busy} data-tour="start.open-model" onClick={() => openModelDialog()}>{$t("launcher.open_a_model_or_an_assignment")}</button></li>
            <li><button class="link-btn" disabled={!ready || busy} data-tour="start.library" onClick={() => openLibrary()}>{$t("launcher.browse_the_models_library")}</button></li>
            <li><button class="link-btn" disabled={!ready || busy} data-tour="start.module-library" onClick={() => openModuleLibrary()}>{$t("launcher.browse_the_module_library")}</button> <span class="muted small">{$t("launcher.parts_decisions_processes_equations_data_time")}</span></li>
          </ul>
          <p class="muted" style="font-size: 12px">Older .nlogo models are converted to a .nlogox copy through NetLogo; the original stays unchanged.</p>
          <h2 id="recent-h" style="margin-top: 18px">{$t("launcher.recent")}</h2>
          {recent.length === 0 ? <p class="muted">{$t("launcher.models_you_open_appear_here")}</p> : (
            <ul class="recent" aria-labelledby="recent-h">
              {recentEntries(recent).map((r) => (
                <li><button disabled={!ready || busy} title={r.path} onClick={() => openModel(r.path)}>
                  <span class="name">{r.name}</span><span class="p">{r.folder}</span>
                </button></li>
              ))}
            </ul>
          )}
          {ready && (
            <details class="engine-line">
              <summary><span class="ok" aria-hidden="true">●</span> {e.hello?.netlogoVersion ? `NetLogo ${e.hello.netlogoVersion}` : "Logos native engine"} ready · Engine details</summary>
              {native ? nativeNote() : engineCard(false)}
            </details>
          )}
        </section>

        <section class="welcome-col" aria-labelledby="walk-h" data-tour="start.walkthroughs">
          {tours.length > 0 && <>
            <h2 id="walk-h">{$t("launcher.walkthroughs")}</h2>
            <p class="muted" style="font-size: 12px; margin-top: 0">{$t("launcher.guided_tours_that_open_the_real")}</p>
            {resume && (
              <button class="walk-card walk-continue" disabled={!ready} onClick={() => startTour(resume.t)}>
                <span class="walk-num" aria-hidden="true">▶</span>
                <span><span class="walk-eyebrow">{$t("launcher.continue_where_you_left_off")}</span><strong>{resume.t.tour.title}</strong>
                  <span class="muted">Step {resume.place.step + 1} of {resume.t.tour.steps.length}: {resume.t.tour.steps[resume.place.step]?.title}</span>
                  <span class="walk-bar" aria-hidden="true"><i style={{ width: `${Math.round(100 * (resume.place.step / resume.t.tour.steps.length))}%` }} /></span></span>
              </button>
            )}
            {tours.map((t, i) => {
              const done = tourDone(t.id), place = places[t.id];
              const meta = [t.tour.time, t.tour.chapters.length ? `${t.tour.chapters.length} chapters` : `${t.tour.steps.length} steps`,
                suits(t.tour.for, roles) ? "" : `for ${t.tour.for.map((r) => `${r}s`).join(" or ")}`,
                done ? "done" : place ? `left at step ${place.step + 1}` : ""].filter(Boolean).join(" · ");
              return (
                <button class={`walk-card${done ? " done" : ""}`} disabled={!ready} title={t.tour.summary} onClick={() => startTour(t, { fresh: done })}>
                  <span class="walk-num">{done ? "✓" : i + 1}</span>
                  <span><strong>{t.tour.title}</strong><span class="muted">{t.tour.summary}</span><span class="walk-meta">{meta}</span></span>
                </button>
              );
            })}
          </>}
          <h2 id="setup-h" style={tours.length > 0 ? "margin-top: 18px" : undefined}>{$t("launcher.learn_and_set_up")}</h2>
          <ul class="welcome-links">
            <li><button class="link-btn" onClick={() => { helpPage.value = "guide"; }}>{$t("launcher.user_guide")}</button></li>
            <li><button class="link-btn" onClick={() => { helpPage.value = "shortcuts"; }}>{$t("launcher.keyboard_shortcuts")}</button></li>
            <li><button class="link-btn" onClick={() => { settingsOpen.value = "appearance"; }}>{$t("launcher.classic_or_modern_theme_and_text")}</button></li>
            <li><button class="link-btn" onClick={() => { walkthroughOpen.value = true; }}>{$t("launcher.first_launch_setup")}</button></li>
          </ul>
          <p class="muted" style="font-size: 12px; margin-top: 12px">
            Logos {appInfo.value?.version} · settings in <span class="mono">{appInfo.value?.dataDir}</span>
          </p>
        </section>
        </div>
        {learnPanel}
        </div>
      </div>
    </main>
  );

  /** Restarts the engine and shows its new status; a refusal says why. */
  function lookAgain() {
    return ipc.engineRestart().then((s) => { engine.value = s; }).catch((err) => showToast(`Can't restart the engine: ${errorText(err)}`));
  }

  /** Back to NetLogo as the engine, from the native engine's note or error. */
  function useNetLogoInstead() {
    return saveSettings({ engine: "netlogo" }).then(() => ipc.engineRestart()).then((s) => { engine.value = s; setRestarted(false); });
  }

  /** The native engine chosen and working: no NetLogo steps, only how a model that needs NetLogo behaves. */
  function nativeNote() {
    return (
      <div class="engine-note">
        <p class="muted small">{$t("launcher.models_open_and_run_on_the")}</p>
        <button class="btn small" onClick={() => void useNetLogoInstead()}>{$t("launcher.use_netlogo_instead")}</button>
      </div>
    );
  }

  /** The native engine chosen but not running: its own error, not NetLogo's. */
  function nativeCard() {
    return (
      <section class="card engine-card" aria-labelledby="engine-h">
        <h2 id="engine-h">{$t("launcher.native_engine")}</h2>
        {e.state === "failed" && <p class="err">{e.error}</p>}
        {e.state !== "failed" && <p class="muted">{$t("launcher.waiting_for_the_native_engine")}</p>}
        <div class="actions">
          <button class="btn small" onClick={() => void lookAgain()}>{$t("launcher.look_again")}</button>
          <button class="btn small" onClick={() => void useNetLogoInstead()}>{$t("launcher.use_netlogo_instead")}</button>
        </div>
      </section>
    );
  }

  function engineCard(card: boolean) {
    const steps = (
          <ol class="steps">
            <li>
              <div>
                <strong>{$t("launcher.find_netlogo")}</strong>
                {e.state === "searching" && <p class="muted">Looking for NetLogo {appInfo.value?.netlogoVersion ?? NETLOGO_VERSION}…</p>}
                {e.installs.length > 0 && e.installs.map((i) => (
                  <div class={`install${i.path === e.home ? " chosen" : ""}`}>
                    {i.path === e.home ? <Icon name="check" title={$t("launcher.in_use")} /> : <span style="width:16px" />}
                    <span>
                      <div>NetLogo {i.version} {i.version !== NETLOGO_VERSION && <span class="muted">{installNote(i.version)}</span>}</div>
                      <div class="path">{i.path}</div>
                    </span>
                  </div>
                ))}
                {e.state === "notFound" && (
                  <div>
                    <p>{notFoundText(e.installs.length)}</p>
                    <p>{installAdviceText()}</p>
                    <p>{$t("launcher.or_use_logos_s_native_engine")}</p>
                    <GetNetLogo />
                    <div class="actions">
                      <button class="btn" onClick={() => openUrl("https://www.netlogo.org/downloads/")}>{$t("launcher.netlogo_s_download_page")}</button>
                      <button class="btn" onClick={() => saveSettings({ engine: "native" }).then(() => ipc.engineRestart()).then((s) => { engine.value = s; })}>{$t("launcher.use_the_native_engine")}</button>
                    </div>
                  </div>
                )}
                <div class="actions" style="margin-top: 8px">
                  <button class="btn small" onClick={chooseNetLogoFolder}>{$t("launcher.choose_folder")}</button>
                  <button class="btn small" onClick={() => void lookAgain()}>{$t("launcher.look_again")}</button>
                </div>
              </div>
            </li>
            <li>
              <div>
                <strong>{$t("launcher.check_the_engine")}</strong>
                {e.state === "starting" && <p class="muted">{$t("launcher.starting_the_bridge")}</p>}
                {ready && e.hello && (
                  <dl class="kv" style="margin-top: 6px">
                    <dt>{$t("launcher.engine")}</dt><dd class="ok">{e.hello.netlogoVersion ?? "Logos native engine"} ready</dd>
                    {e.hello.javaVersion && <><dt>{$t("launcher.java")}</dt><dd>{e.hello.javaVersion} ({e.hello.javaVendor})</dd></>}
                    <dt>{$t("launcher.bridge")}</dt><dd>{e.hello.bridgeVersion}</dd>
                    <dt>{$t("launcher.extensions")}</dt><dd>{e.hello.extensionsDirs.join("; ")}</dd>
                  </dl>
                )}
                {e.state === "failed" && (
                  <div>
                    <p class="err">{$t("launcher.the_bridge_didn_t_start_error", { error: e.error ?? "" })}</p>
                    {e.home && <p class="muted">{$t("launcher.netlogo_folder_tried")} <span class="mono">{e.home}</span></p>}
                    {e.log && <pre class="log" aria-label={$t("launcher.bridge_log")}>{e.log}</pre>}
                  </div>
                )}
                {!ready && e.state !== "starting" && e.state !== "failed" && <p class="muted">{$t("launcher.waiting_for_netlogo")}</p>}
              </div>
            </li>
          </ol>
    );
    return card
      ? <section class="card engine-card" aria-labelledby="engine-h"><h2 id="engine-h">{$t("launcher.netlogo")}</h2>{steps}</section>
      : steps;
  }
}
