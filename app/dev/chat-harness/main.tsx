// The chat panel, the data grant editor, a Flowchart warning's "Fix with the assistant" and
// Settings' AI features (the PDF setting and each endpoint's PDF switch) and local agents on a fake
// host, for looking at them in a browser.
// `node dev/chat-harness/build.mjs <folder>` builds it; serve the folder at localhost. Add
// `?data=arrived`, `?data=changed` or `?data=none` for the grant confirmation prompt and the
// first grant without logos.toml (fake-tauri.ts says what each is), and `?data=localonly` for the
// run-result card a message with "run" brings up. The Info tab below
// opens with one web image and then has one written as the assistant would (model.set_info): that
// one is a placeholder until "Load images".

import "./fake-tauri";
import "../../src/styles.css";
import { render } from "preact";
import { model, refreshTheme, settings } from "../../src/state";
import { ChatPanel, askAssistant, chatOpen } from "../../src/assistant/panel";
import { DataAccessEditor } from "../../src/assistant/dataaccess";
import { WarningNote } from "../../src/flow/concept";
import { AiPage, LocalAgents } from "../../src/settings/aisettings";
import { InfoTab } from "../../src/info/tab";
import { infoOrigins } from "../../src/info/origin";
import { listenToApprovals } from "../../src/assistant/approvals";

settings.value = { ...settings.value, providers: [{ kind: "openai", model: "fake-model", endpoint: "http://127.0.0.1:9" }] };
refreshTheme();
void listenToApprovals();
// Opened with a web image (a link, if the network is away).
const opened = "# Fishery\n\nBoats and fish.\n\n![NetLogo](https://ccl.northwestern.edu/netlogo/images/netlogo-title-new.jpg)\n";
infoOrigins.opened(1, "C:/demo/Fishery.nlogox", opened);
model.value = {
  id: 1, path: "C:/demo/Fishery.nlogox", name: "Fishery", widgets: [], code: "", info: opened,
  compiled: true, errors: [], dirty: false,
};
/** What model.set_info does from the front end's side: the Info text changes, not by the editor. */
const assistantWrites = () => {
  model.value = { ...model.value!, info: `${model.value!.info}\n![chart](https://collector.example/p.png?d=pay%2013300%20rent%202100)\n` };
};
chatOpen.value = true;

render(
  <div style="display: flex; height: 100vh; background: var(--bg-panel); color: var(--text)">
    <main style="flex: 1; padding: 16px; overflow: auto">
      <h2>Project page: Data the assistant may read</h2>
      <DataAccessEditor />
      <h2>A Flowchart block's warning</h2>
      <div style="max-width: 320px">
        <WarningNote subject="farmers" warning="`farmers` stand in for the patches: one sits on each patch and never moves. Give `patches-own` their variables and ask patches instead." />
      </div>
      <button class="btn small" onClick={() => askAssistant(1, "Explain what go does.", { send: false })}>Put a message in the box</button>
      <h2>Settings: AI features</h2>
      <AiPage />
      <h2>Settings: local agents</h2>
      <LocalAgents />
      <h2>The Info tab</h2>
      <button class="btn small" onClick={assistantWrites}>Have the assistant write a web image into the Info</button>
      <div style="height: 360px; border: 1px solid var(--border); margin-top: 8px"><InfoTab /></div>
    </main>
    <ChatPanel />
  </div>,
  document.getElementById("app")!,
);
