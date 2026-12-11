// The Module Library in the harness: `&library=home|cat/<category>|m/<module>|search/<words>` opens it once the
// model is open (or the start screen shows, with `&welcome`). The library needs no host commands of its own: it
// reads behavior_catalog and ecology_catalog (fake-behavior.ts, fake-ecology.ts), and shows its saved snapshot
// where the host serves none (`&nohost=behavior_catalog,ecology_catalog`).

import { model } from "../../src/state";
import { libraryRoute, openLibrary } from "../../src/library/open";

const q = new URLSearchParams(location.search);
const want = q.get("library");
if (want !== null) {
  void (async () => {
    const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
    for (let i = 0; i < 100 && !(model.value || q.has("welcome")); i++) await sleep(100);
    await sleep(400);
    const [kind, rest = ""] = want.split("/");
    if (kind === "cat") openLibrary({ kind: rest });
    else if (kind === "m") openLibrary({ module: rest });
    else {
      openLibrary();
      if (kind === "search") libraryRoute.value = { v: "search", q: decodeURIComponent(rest) };
    }
    // `&add` then presses "Add to this model…" on the module page, to see the panel open with the module chosen.
    if (q.has("add")) { await sleep(800); document.querySelector<HTMLElement>(".ml-box.add .ml-btn.primary")?.click(); }
  })();
}
