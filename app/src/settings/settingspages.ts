// The pages of Settings, every setting's name and description,
// and the search over them. The rows in Settings take their names and descriptions from here,
// so what the search finds is what the page shows. Kept apart from the components so the tests
// can run them.

import { S } from "../datastep/strings";
import { featureOn } from "../features";
import { tOr } from "../i18n";

export type PageId = "appearance" | "running" | "places" | "opendata" | "flowchart" | "teaching" | "updates" | "ai" | "providers" | "programs" | "companion";

export interface Page { id: PageId; name: string; icon: string; group: string; title: string;
  /** The build feature the page needs; without it the page and its settings are hidden. */
  feature?: string }

/** In sidebar order. The groups: how Logos looks and runs, the AI features and their providers,
 * and what reaches Logos from outside it. */
export const PAGES: Page[] = [
  { id: "appearance", name: "Appearance", icon: "appearance", group: "Logos", title: "Appearance" },
  { id: "running", name: "Running models", icon: "play", group: "Logos", title: "Running models" },
  { id: "places", name: S["settings.page.name"], icon: "places", group: "Logos", title: S["settings.page.name"], feature: "model-new-from-place" },
  { id: "opendata", name: "Open data", icon: "key", group: "Logos", title: "Open data", feature: "open-data" },
  { id: "flowchart", name: "Flowchart", icon: "flow", group: "Logos", title: "Flowchart" },
  { id: "teaching", name: "Roles and walkthroughs", icon: "experiments", group: "Logos", title: "Roles and walkthroughs" },
  { id: "updates", name: "Updates", icon: "refresh", group: "Logos", title: "Updates" },
  { id: "ai", name: "AI features", icon: "assistant", group: "AI", title: "AI features" },
  { id: "providers", name: "Providers and keys", icon: "key", group: "AI", title: "Providers and keys" },
  { id: "programs", name: "Programs and agents", icon: "link", group: "Connections", title: "Programs and agents" },
  { id: "companion", name: "Mobile companion", icon: "phone", group: "Connections", title: "Mobile companion" },
];

export const GROUPS: string[] = [...new Set(PAGES.map((p) => p.group))];

export interface Setting {
  id: string; page: PageId; section: string; name: string; desc: string;
  /** Other words people may search for. */
  words?: string;
}

export const SETTINGS: Setting[] = [
  // Appearance
  { id: "language", page: "appearance", section: "Language", name: "Language",
    desc: "The language of menus, buttons and messages. Logos starts in your system's language when it has it, and in English otherwise. NetLogo's own words, model code and the engine's error messages stay in English in every language.",
    words: "locale translation translate english spanish chinese arabic hindi portuguese right to left rtl" },
  { id: "theme", page: "appearance", section: "Theme", name: "Theme",
    desc: "The colors of the whole window. Follow the system switches between light and dark with Windows.",
    words: "color colour dark light high contrast mode" },
  { id: "custom-theme", page: "appearance", section: "Theme", name: "Custom themes",
    desc: "Make your own colors starting from a built-in theme, change the one in use, or import a theme file someone shared.",
    words: "new edit import export colors contrast" },
  { id: "interface-style", page: "appearance", section: "Layout", name: "Classic or Modern",
    desc: "Classic: panels side by side, everything in view. Modern: one mode at a time (Explore, Build, Experiment, Analyze, or Alt+1 to Alt+4), with floating tools. Ctrl+Alt+L switches between them at any time.",
    words: "layout interface style classic modern modes panels floating explore build experiment analyze vscode" },
  { id: "floating-places", page: "appearance", section: "Layout", name: "Where floating tools sit",
    desc: "You can drag the mode row and the other floating tools anywhere; Logos keeps them where you left them. This puts them back where they start.",
    words: "reset default position move drag floating mode row" },
  { id: "interface-background", page: "appearance", section: "Interface tab", name: "Interface background",
    desc: "The color behind a model's widgets and view. A model can have its own, chosen from the Background menu on its Interface tab; that one wins. Follow the theme uses the theme's own background.",
    words: "color colour behind widgets canvas default model theme" },
  { id: "zoom", page: "appearance", section: "Text", name: "Size of everything",
    desc: "Enlarges the whole window, labels, monitors and notebook results included. In any window: Ctrl and + or − to change it, Ctrl and 0 for 100%.",
    words: "zoom scale bigger larger smaller magnify text size" },
  { id: "font-size", page: "appearance", section: "Text", name: "Text size",
    desc: "The size of ordinary text in menus, panels and dialogs.", words: "font bigger larger smaller interface" },
  { id: "code-font-size", page: "appearance", section: "Text", name: "Code text size",
    desc: "The size of code in the Code tab, the notebooks and the code boxes.", words: "font bigger larger smaller editor" },
  { id: "font", page: "appearance", section: "Fonts", name: "Font",
    desc: "The typeface of menus, panels and ordinary text.", words: "typeface family interface" },
  { id: "code-font", page: "appearance", section: "Fonts", name: "Code font",
    desc: "The typeface of code. A monospace font keeps the columns of code lined up.", words: "typeface family monospace editor" },

  // Open data
  { id: "opendata-keys", page: "opendata", section: "Keys", name: "Keys for open data sources",
    desc: "Some open data sources are free but ask for an account and a key (Copernicus, OpenTopography, NASA Earthdata, NOAA). Add each key here, test it, or remove it. The key goes to the credential store and is never shown again, written in a model or put in a file.",
    words: "token credentials copernicus cds era5 opentopography earthdata noaa ncei elevation rain download account" },
  { id: "opendata-allowed", page: "opendata", section: "Connections you allowed", name: "Connections you allowed",
    desc: "Logos asks once before it first connects to each open data source. Forget the answers here and it asks again.",
    words: "consent allow permission server host open data" },

  // Running models
  { id: "engine", page: "running", section: "Engine", name: "Engine",
    desc: "What opens and runs models and their experiments. A model that is open can reopen on the new choice at once; a project can choose its own on its Project page, which comes first.",
    words: "netlogo native java behaviorspace" },
  { id: "let-quirk", page: "running", section: "Engine", name: "Match NetLogo's reporter input bug",
    desc: "In NetLogo 7.0.4, an anonymous reporter's input with the same name as a let from a block that has ended reads that let instead of the value it was given. On, the native engine does the same; off, the input reads the value it was given.",
    words: "netlogo bug quirk let anonymous reporter input compatibility" },
  { id: "parallel", page: "running", section: "Speed on the native engine", name: "Parallel mode",
    desc: "Whether the native engine runs an ask's agents on several processor cores.", words: "cores threads cpu fast exact speed" },
  { id: "gpu", page: "running", section: "Speed on the native engine", name: "Diffuse on the graphics card",
    desc: "Runs diffuse and diffuse4 on a GPU. The results are the same as on the processor, bit for bit.",
    words: "gpu graphics card diffusion speed" },
  { id: "jit", page: "running", section: "Speed on the native engine", name: "Compile procedures to machine code",
    desc: "The native engine compiles the procedures that run often to machine code as they run. The results are the same.",
    words: "jit compile machine code cranelift fast speed" },
  { id: "python", page: "running", section: "Python", name: "Python for the py extension",
    desc: "The Python that models using the py extension start on the native engine (py:python3), when their project names none on its Project page. Empty: the first Python 3 found on the path, as NetLogo does.",
    words: "python interpreter py extension path executable numpy" },
  { id: "maplibre", page: "running", section: "Map backgrounds (MapLibre)", name: "Map backgrounds (MapLibre)",
    desc: "An optional download that adds a pan-and-zoom map to the 3D view for models with real coordinates. Logos ships without it; the button shows what will be downloaded, checks it against a fixed SHA-256 and installs it in the app data folder. Remove deletes it again.",
    words: "maplibre map tiles basemap download install gis pmtiles offline" },
  { id: "basemap-relief", page: "running", section: "Map backgrounds (MapLibre)", name: "World relief basemap",
    desc: "An optional 4 MB download: shaded relief of the world (Natural Earth, public domain) for the map under the patch colors. Checked against a fixed SHA-256; Remove deletes it.",
    words: "basemap map relief natural earth tiles pmtiles download world" },
  { id: "basemap-osm", page: "running", section: "Map backgrounds (MapLibre)", name: "World street map basemap",
    desc: "An optional 45 MB download: country borders, roads, water and land cover from OpenStreetMap (ODbL) for the map. The map shows the OpenStreetMap credit while it is used. Checked against a fixed SHA-256.",
    words: "basemap map openstreetmap osm vector borders roads tiles pmtiles download world" },
  { id: "record-clicks", page: "running", section: "Recording the view", name: "Clicks in recordings",
    desc: "What the Record button's GIF or MP4 shows where the view was clicked. Invisible leaves the frames as they were; Pulse draws a ring that spreads and fades from each click. The run is the same either way. Native engine only.",
    words: "mouse click record recording gif mp4 video pulse playback" },
  { id: "confirm-apply", page: "running", section: "Confirmations", name: "Ask before Apply",
    desc: "Apply saves the model and reloads it. When this is on, Logos asks first each time.", words: "confirm save reload prompt" },

  // Real places (only in a build with model-new-from-place)
  { id: "place-data-view", page: "places", section: S["settings.row.section"], name: S["settings.row.name"],
    desc: S["settings.row.desc"], words: S["settings.row.words"] },

  // Flowchart
  { id: "chart-defaults", page: "flowchart", section: "New charts", name: "Shapes, colors and time step",
    desc: "New concept flowcharts start with these. Each chart keeps its own copy, which you change from its Chart button.",
    words: "concept chart shape color colour time unit direction rates thresholds sliders defaults" },
  { id: "chart-assistant", page: "flowchart", section: "The assistant on the flowchart", name: "Approving the assistant's changes",
    desc: "How the assistant's changes to the chart, Build code and Fill in are approved. A chat in Read only changes nothing.",
    words: "approve manual auto by kind proposals" },

  // Roles and walkthroughs
  { id: "roles", page: "teaching", section: "Which describe you?", name: "Roles",
    desc: "Student, Instructor, Researcher: pick as many as apply, and Logos shows what they use. Everything else stays in Tools › More tools and the command palette.",
    words: "student instructor researcher teacher teach classroom course assignment submission preset lock students class role who mode" },
  { id: "walkthroughs", page: "teaching", section: "Walkthroughs", name: "Walkthroughs you added",
    desc: "Guided tours from walkthrough files (*.lgw), which anyone can write and share. Help › Walkthroughs lists them with Logos's own.",
    words: "tour guide tutorial lgw help learn" },

  // Updates (app/src/update)
  { id: "update-check", page: "updates", section: "Updates", name: "Look for new versions",
    desc: "Once a day, Logos asks GitHub whether a newer version is out. The request carries nothing about you or your models; GitHub sees your network address, as it does for any download. Nothing is downloaded until you choose Install and restart.",
    words: "update upgrade new version release download install automatic check github offline privacy" },
  { id: "update-now", page: "updates", section: "Updates", name: "Check now",
    desc: "Asks right away, even with the switch off.",
    words: "update upgrade new version release" },

  // AI features
  { id: "ai-features", page: "ai", section: "On or off", name: "AI features",
    desc: "The assistant, and connections from coding assistants and other agents (MCP). When off, they are hidden and refused, and Logos makes no provider calls of its own. Commands you run in a terminal are never blocked.",
    words: "assistant chat mcp agents turn off disable" },
  { id: "gabm-features", page: "ai", section: "On or off", name: "Models that call language models",
    desc: "For models whose agents call language models or decision APIs (generative agent-based models): the LLM bridge, recording and the call log. Works whether or not AI features are on. Models always run as written.",
    words: "gabm llm bridge call log recording decision" },
  { id: "floating-assistant", page: "ai", section: "The assistant's chat", name: "Floating assistant",
    desc: "In Classic, ask the assistant in a box that floats over the window (Ctrl+K) instead of the panel beside it. Modern always floats. You can drag the box and its Ask button anywhere; Logos keeps them where you leave them.",
    words: "float floating box hover ctrl+k panel ask overlay" },
  { id: "pdfs", page: "ai", section: "The assistant's chat", name: "PDFs you attach",
    desc: "How the PDFs attached to a message are sent to the provider.", words: "pdf attachments text native files" },
  { id: "address-prompts", page: "ai", section: "Models that call language models", name: "Provider address prompts",
    desc: "When a model's agents need a provider's address and none is set, Logos asks for it. If you told it not to ask again for a model, turn the prompts back on here.",
    words: "endpoint ask never" },

  { id: "llm-hosts", page: "ai", section: "Models that call language models", name: "Language model servers you approved",
    desc: "The first time a model sends text to a server, Logos asks. Yes is remembered here, once for each server (host and port). Forget them all to be asked again.",
    words: "consent allow approve server host ask llm send" },
  { id: "llm-max-calls", page: "ai", section: "Models that call language models", name: "Most language model calls per run",
    desc: "Stops a run's next llm: call once this many have been made. Blank means no limit. The Command Center shows the count while a limit is set.",
    words: "limit cap maximum calls cost llm budget" },
  { id: "llm-max-tokens", page: "ai", section: "Models that call language models", name: "Most language model tokens per run",
    desc: "Stops a run's next llm: call once the provider has reported this many tokens. Blank means no limit. Cost in money is not reported by most providers, so tokens are the limit.",
    words: "limit cap maximum tokens cost llm budget" },

  // Providers and keys
  { id: "chat-models", page: "providers", section: "Chat models", name: "Chat models",
    desc: "The providers the assistant uses, and models through the LLM bridge. Tick one to use it, then give its model and its key.",
    words: "provider anthropic claude openai ollama lm studio api key endpoint model" },
  { id: "decision-apis", page: "providers", section: "Decision APIs", name: "Decision APIs",
    desc: "Answer a situation with a probability for each option you define. Used by models through the LLM bridge; the decisions are defined in the bridge editor.",
    words: "provider api key endpoint probability" },

  // Programs and agents
  { id: "allowed-programs", page: "programs", section: "Programs allowed to use Logos", name: "Programs allowed to use Logos",
    desc: "A program that connects to Logos's local API, such as a coding assistant, asks once for each project. Forget one to make it ask again.",
    words: "api clients coding assistant permissions forget mcp" },
  { id: "local-agents", page: "programs", section: "Local agents", name: "Local agents",
    desc: "Mark a script or an agent that runs on this computer, with its model, so a project set to local only can share its data with it.",
    words: "mcp ollama lm studio key local only privacy python client script" },

  // Mobile companion
  { id: "companion", page: "companion", section: "Connection", name: "Mobile companion",
    desc: "A web app for a phone on the same network: the models you turn Remote control on for, the experiments running and the requests waiting for you. It is off whenever Logos starts.",
    words: "mobile phone remote control web app port network" },
  { id: "pair", page: "companion", section: "Connection", name: "Pair a phone",
    desc: "Scan the code with the phone's camera. The first time, the phone is asked to install Logos's certificate. A new phone may only view.",
    words: "qr code pairing certificate" },
  { id: "certificate", page: "companion", section: "Connection", name: "Logos's certificate",
    desc: "Compare this fingerprint with the one the phone shows before you trust the certificate.", words: "sha-256 fingerprint https security" },
  { id: "phones", page: "companion", section: "Paired phones", name: "Paired phones",
    desc: "What each phone may do. View sees everything and can reject requests; View and run also runs models, changes their settings and approves requests that don't edit; Edit also approves requests that edit.",
    words: "devices revoke remove permissions level" },
];

/** A page with its words in the language in use (the English above when a catalog lacks them). */
export function pageLoc(p: Page): Page {
  return { ...p, name: tOr(`settingpage.${p.id}.name`, p.name), title: tOr(`settingpage.${p.id}.title`, p.title), group: tOr(`settinggroup.${p.group}`, p.group) };
}
/** A setting with its words in the language in use. Section names are shared, so they have keys of their own. */
export function settingLoc(s: Setting): Setting {
  return { ...s, section: tOr(`settingsection.${s.section}`, s.section), name: tOr(`setting.${s.id}.name`, s.name),
    desc: tOr(`setting.${s.id}.desc`, s.desc), words: s.words === undefined ? undefined : `${s.words} ${tOr(`setting.${s.id}.words`, "")}`.trim() };
}

export function pageOf(id: PageId): Page { return pageLoc(PAGES.find((p) => p.id === id)!); }

/** The pages to show: those whose build feature (if any) is on. */
export const pagesOn = (on?: readonly string[]): Page[] => PAGES.filter((p) => featureOn(p.feature, on)).map(pageLoc);
export function settingOf(id: string): Setting | undefined { const s = SETTINGS.find((x) => x.id === id); return s && settingLoc(s); }
export function isPage(id: unknown): id is PageId { return PAGES.some((p) => p.id === id); }

/** Where Settings opens: `true` for the page last open (`remembered`), a page's id, or a
 * setting's id for its page, scrolled to that setting. */
/**
 * Maps legacy setting ids to their current ids so older links still resolve (e.g. instructor-mode
 * to roles).
 */
const RENAMED: Record<string, string> = { "instructor-mode": "roles" };

export function resolveTarget(target: boolean | string, remembered: unknown): { page: PageId; setting: string | null } {
  if (typeof target === "string") {
    target = RENAMED[target] ?? target;
    if (isPage(target)) return { page: target, setting: null };
    const s = settingOf(target);
    if (s) return { page: s.page, setting: s.id };
  }
  return { page: isPage(remembered) ? remembered : "appearance", setting: null };
}

const fold = (t: string) => t.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[’']/g, "");

/** The settings whose name, description, section, page or other words contain every word of
 * the query, those with the words in their name first, in page order otherwise. */
export function searchSettings(query: string, on?: readonly string[]): Setting[] {
  const words = fold(query).split(/[^\p{L}\p{N}+−-]+/u).filter(Boolean);
  if (!words.length) return [];
  const scored: { s: Setting; score: number; at: number }[] = [];
  SETTINGS.map(settingLoc).forEach((s, at) => {
    if (on && !featureOn(pageOf(s.page).feature, on)) return;
    const name = fold(s.name);
    const all = `${name} ${fold(s.desc)} ${fold(s.section)} ${fold(pageOf(s.page).name)} ${fold(s.words ?? "")}`;
    if (!words.every((w) => all.includes(w))) return;
    scored.push({ s, score: words.filter((w) => name.includes(w)).length, at });
  });
  const order = (p: PageId) => PAGES.findIndex((x) => x.id === p);
  return scored
    .sort((a, b) => b.score - a.score || order(a.s.page) - order(b.s.page) || a.at - b.at)
    .map((x) => x.s);
}
