// Entry point of the Logos front end. The host is crates/logos-app.

import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "katex/dist/katex.min.css";
import "./info/katex";
// Italic, for notes on the Flowchart.
import "@fontsource/ibm-plex-sans/latin-400-italic.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "./styles.css";
import { render } from "preact";
import { App } from "./app";
import "./wiring";
import "./i18nwire";
import { installShortcuts } from "./commands";
import { interceptLinks } from "./links";
import { installRecovery } from "./project/recovery";
import { listenToFallback } from "./engine/fallback";
import { listenToGetNetLogo } from "./engine/getnetlogo";
import { init, refreshTheme } from "./state";
import { maybeOpenWalkthrough } from "./firstrun/setup";
import { applyZoom, installPanelMemory } from "./shell/view";
import { loadLogosExtensions } from "./engine/extensions";
import { listenToCompanion } from "./settings/companion";

import { invoke } from "@tauri-apps/api/core";
import { listenToApi } from "./assistant/apievents";
import { listenToApprovals } from "./assistant/approvals";
import { listenToProposals } from "./flow/concept";
import { listenLlmCalls } from "./assistant/calllog";
import { watchUpdates } from "./update/update";

const uiLog = (level: string, text: string) => { invoke("ui_log", { level, text }).catch(() => {}); };
window.addEventListener("error", (e) => uiLog("error", `${e.message} at ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => uiLog("error", `unhandled: ${JSON.stringify(e.reason)}`));

// The web view's own menu (Back, Reload, Inspect) means nothing in Logos; text fields keep
// theirs for copy and paste.
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement | null;
  if (t && (t.isContentEditable || ["INPUT", "TEXTAREA"].includes(t.tagName))) return;
  e.preventDefault();
});

refreshTheme();
installShortcuts();
interceptLinks();
installRecovery();
// A newer Logos, when the host's check finds one (Settings > Updates).
watchUpdates();
// The walkthrough opens once settings are loaded, on first launch only; so do the text size
// and the panels remembered per kind of document.
init().then(() => { applyZoom(); installPanelMemory(); return maybeOpenWalkthrough(); }).catch((e) => console.error(e));
void loadLogosExtensions();
listenToApi();
void listenToApprovals();
listenToProposals();
void listenLlmCalls();
listenToCompanion();
listenToFallback();
listenToGetNetLogo();
render(<App />, document.getElementById("app")!);
