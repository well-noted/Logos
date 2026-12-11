// The Module Library document: home, the five category pages, module pages and
// search. It reads and teaches; it never edits a model. Adding a module hands it to the existing
// panels (open.ts `addToModel`). With a model open it is a tab; with none it is a page of its own over
// the start screen (`LibraryStandalone`).
//
// Data (data.ts): the host's catalogs for decision and environmental modules when it serves them, else
// the saved snapshot, and the snapshot for the rest. The pages say which is which.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import "./library.css";
import { buildLibrary, type CategoryId, type Library, type LiveCatalogs } from "./data";
import { count, facetValues, facetsFor, filterCategory, groupByCategory, modulesInModel, searchModules, type Filters } from "./logic";
import { libraryFilters, libraryRoute, libraryStandalone, type LibRoute } from "./open";
import { Link, ModuleCard, ModulePage, type PageEnv } from "./modulepage";
import { model } from "../state";
import { openLibrary as openModelsLibrary } from "./library";

/** The host's catalogs and the open model's state, read once per model (an absent command is not an error: the snapshot shows). */
async function readLive(modelId: number | null): Promise<{ live: LiveCatalogs; inModel: Map<string, string> }> {
  const ask = async <T,>(cmd: string, args?: Record<string, unknown>): Promise<T | null> => { try { return await invoke<T>(cmd, args); } catch { return null; } };
  const [behavior, ecology] = await Promise.all([ask<LiveCatalogs["behavior"]>("behavior_catalog"), ask<LiveCatalogs["ecology"]>("ecology_catalog")]);
  let inModel = new Map<string, string>();
  if (modelId !== null) {
    const [bs, es] = await Promise.all([ask("behavior_state", { id: modelId }), ask("ecology_state", { id: modelId })]);
    inModel = modulesInModel(bs, es);
  }
  return { live: { behavior, ecology }, inModel };
}

/** The route as the page's own words, for the status and tests. */
export function routeTitle(r: LibRoute, lib: Library): string {
  switch (r.v) {
    case "home": return "Module Library";
    case "cat": return lib.categories.find((c) => c.id === r.cat)?.name ?? "Module Library";
    case "module": return lib.byId[r.id]?.name ?? "Module Library";
    case "search": return `Search: ${r.q}`;
  }
}

function SearchBox({ q, onQuery, onSubmit }: { q: string; onQuery?: (q: string) => void; onSubmit: (q: string) => void }) {
  const [value, setValue] = useState(q);
  useEffect(() => setValue(q), [q]);
  return (
    <form class="ml-search" role="search" onSubmit={(e) => { e.preventDefault(); onSubmit(value.trim()); }}>
      <input type="search" value={value} placeholder="Search modules: what it does, its name, an author (try: erosion, peers, Tobler)" aria-label="Search the Module Library"
        onInput={(e) => { const v = (e.target as HTMLInputElement).value; setValue(v); onQuery?.(v.trim()); }} />
      <button class="ml-btn primary" type="submit">Search</button>
    </form>
  );
}

function Home({ env }: { env: PageEnv }) {
  const { lib } = env;
  const used = lib.modules.filter((m) => env.inModel.has(m.id));
  const m = model.value;
  const snapshotOnly = (["decisions", "environment"] as const).filter((c) => lib.sources[c] === "snapshot");
  return (
    <>
      <h1>Module Library</h1>
      <p class="ml-lede">The building blocks Logos has built in: ways agents decide, processes the land runs on its own, equations, real data and time. Find one, learn what it does and where it comes from, then add it to your model.</p>
      <SearchBox q="" onSubmit={(q) => { libraryRoute.value = { v: "search", q }; }} />
      <p class="muted small">{lib.modules.length} modules. Whole models are in the <a href="#models-library" onClick={(e) => { e.preventDefault(); openModelsLibrary(); }}>Models Library</a> instead.</p>
      {snapshotOnly.length > 0 && <p class="ml-note snap" role="status">The decision and environmental modules are shown from a saved snapshot of the catalog (snapshot, not live): the app did not serve its catalog. Equations, data and time are always from the snapshot.</p>}
      <h2>Browse by category</h2>
      <div class="ml-tiles">{lib.categories.map((c) => (
        <a class="ml-tile" href="#module-library" onClick={(e) => { e.preventDefault(); env.go({ v: "cat", cat: c.id }); }} data-category={c.id}>
          <span class="ic" aria-hidden="true">{c.icon}</span><b>{c.name}</b><span class="n">{count(lib.modules.filter((x) => x.cat === c.id).length, "module")}</span><p>{c.blurb}</p>
        </a>
      ))}</div>
      <h2>Start from a question</h2>
      <div class="ml-questions">{lib.categories.map((c) => <Link onGo={() => env.go({ v: "cat", cat: c.id })}>{c.question}</Link>)}</div>
      {m && used.length > 0 && (
        <>
          <h2>In this model</h2>
          <div class="ml-strip"><b>{m.name}</b> uses {count(used.length, "module")} from the library:
            <div class="ml-row">{used.map((x) => <a class="ml-chip inmodel" href="#module-library" onClick={(e) => { e.preventDefault(); env.go({ v: "module", id: x.id }); }}>{x.name}{env.inModel.get(x.id) ? ` (${env.inModel.get(x.id)})` : ""}</a>)}</div>
          </div>
        </>
      )}
      <h2>How to read a module page</h2>
      <p class="ml-lede" style="font-size:13px">Each page says, in this order: what the module is for and when to use it; what it is, in the catalog's own words; how it works, with a small example you can change; what it assumes and when it fails; its parameters and where their defaults come from; where it comes from (the citation); and which showcase models use it. The last step is <b>Add to this model</b>. Where Logos has no citation recorded, the page says so instead of guessing.</p>
    </>
  );
}

function CategoryPage({ cat, env }: { cat: CategoryId; env: PageEnv }) {
  const { lib } = env;
  const c = lib.categories.find((x) => x.id === cat)!;
  const filters: Filters = libraryFilters.value[cat] ?? {};
  const mine = useMemo(() => new Set(env.inModel.keys()), [env.inModel]);
  const set = (patch: Filters) => { libraryFilters.value = { ...libraryFilters.value, [cat]: { ...filters, ...patch } }; };
  const groups = filterCategory(lib, cat, filters, mine);
  const hasModel = !!model.value;
  return (
    <>
      <div class="ml-crumbs"><Link onGo={() => env.go({ v: "home" })}>Module Library</Link> › {c.name}</div>
      <h1>{c.name}</h1>
      <p class="ml-lede">{c.blurb}</p>
      <div class="ml-catlayout">
        <form class="ml-filters" aria-label="Filters" onSubmit={(e) => e.preventDefault()}>
          {facetsFor(cat).map((f) => (
            <fieldset>
              <legend>{f.title}</legend>
              <label><input type="radio" name={`f-${f.key}`} checked={!filters[f.key]} onChange={() => set({ [f.key]: "" })} /> Any</label>
              {facetValues(lib, cat, f).map((v) => <label><input type="radio" name={`f-${f.key}`} checked={filters[f.key] === v} onChange={() => set({ [f.key]: v })} /> {v}</label>)}
            </fieldset>
          ))}
          <fieldset>
            <legend>Cost and speed</legend>
            <label class="dis"><input type="radio" disabled checked /> Any</label>
            <label class="dis"><input type="radio" disabled /> Light</label>
            <label class="dis"><input type="radio" disabled /> Heavy</label>
            <p class="note">Not measured yet: no module has a recorded run time.</p>
          </fieldset>
          <fieldset>
            <legend>Your models</legend>
            <label class={hasModel ? "" : "dis"}><input type="checkbox" checked={!!filters.mine} disabled={!hasModel} onChange={(e) => set({ mine: (e.target as HTMLInputElement).checked })} /> Only modules this model uses</label>
            <p class="note">{hasModel ? "Read from the open model's behavior and environment settings." : "Open a model to use this."}</p>
          </fieldset>
          <fieldset>
            <legend>Citation</legend>
            <label><input type="checkbox" checked={!!filters.full} onChange={(e) => set({ full: (e.target as HTMLInputElement).checked })} /> Only modules with a full citation</label>
          </fieldset>
        </form>
        <div data-results={cat}>
          {groups.length === 0 ? (
            <div class="ml-empty" style="margin-top:14px">
              <b>No module in {c.name} matches these filters.</b>
              <p class="muted">{filters.full ? "Only modules with a full citation are shown; many have none recorded yet. " : ""}<a href="#clear" onClick={(e) => { e.preventDefault(); libraryFilters.value = { ...libraryFilters.value, [cat]: {} }; }}>Clear the filters</a></p>
            </div>
          ) : groups.map((g) => (
            <>
              <h2>{g.name} <span class="ml-count">{g.modules.length}</span></h2>
              {g.note && <p class="ml-group-note">{g.note}</p>}
              <div class="ml-cards">{g.modules.map((m) => <ModuleCard m={m} env={env} />)}</div>
            </>
          ))}
        </div>
      </div>
    </>
  );
}

function SearchPage({ q, env }: { q: string; env: PageEnv }) {
  const { lib } = env;
  const hits = searchModules(lib, q);
  return (
    <>
      <div class="ml-crumbs"><Link onGo={() => env.go({ v: "home" })}>Module Library</Link> › Search</div>
      <h1>Search</h1>
      <SearchBox q={q} onQuery={(v) => { libraryRoute.value = { v: "search", q: v }; }} onSubmit={(v) => { libraryRoute.value = { v: "search", q: v }; }} />
      <div data-search-results>
        {!q.trim() ? <p class="muted">Type what you are looking for.</p>
          : hits.length === 0 ? (
            <div class="ml-empty">
              <h2>No module matches “{q}”</h2>
              <p class="muted">The Module Library looked through the name, purpose, description and references of all {lib.modules.length} modules.</p>
              <ul>
                <li><b>Fewer or other words.</b> Search for one word, or for what the module does rather than its name.</li>
                <li><b>Browse a category:</b> {lib.categories.map((c, i) => <>{i > 0 ? " · " : ""}<Link onGo={() => env.go({ v: "cat", cat: c.id })}>{c.short}</Link></>)}.</li>
                <li><b>Looking for a whole model?</b> The <a href="#models-library" onClick={(e) => { e.preventDefault(); openModelsLibrary(); }}>Models Library</a> (File › Models Library…) holds Logos's showcase models and NetLogo's own.</li>
                <li><b>Nothing built in fits?</b> Write the rule yourself in the Code tab; a module close to it can be a starting point you change after adding it.</li>
              </ul>
            </div>
          ) : (
            <>
              <p class="muted">{count(hits.length, "module")} match “{q}”.</p>
              {groupByCategory(lib, hits).map(({ cat, modules }) => (
                <><h2>{cat.name} <span class="ml-count">{modules.length}</span></h2><div class="ml-cards">{modules.map((m) => <ModuleCard m={m} env={env} />)}</div></>
              ))}
            </>
          )}
      </div>
    </>
  );
}

/** The library itself: the side list and the page for the current route. */
export function LibraryBody() {
  const route = libraryRoute.value;
  const modelId = model.value?.id ?? null;
  const [loaded, setLoaded] = useState<{ live: LiveCatalogs; inModel: Map<string, string> } | null>(null);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let off = false;
    void readLive(modelId).then((r) => { if (!off) setLoaded(r); });
    return () => { off = true; };
  }, [modelId]);
  const live = loaded?.live;
  const lib = useMemo(() => buildLibrary(live ?? {}), [live]);
  const inModel = loaded?.inModel ?? new Map<string, string>();
  useEffect(() => { if (root.current) root.current.scrollTop = 0; }, [route.v, route.v === "cat" ? route.cat : route.v === "module" ? route.id : ""]);
  const go = (r: LibRoute) => { libraryRoute.value = r; };
  const env: PageEnv = { lib, inModel, go };
  const active = route.v === "cat" ? route.cat : route.v === "module" ? lib.byId[route.id]?.cat : route.v === "home" ? "home" : null;
  const nav = (r: LibRoute, label: string, n?: number, on?: boolean) => (
    <a href="#module-library" aria-current={on ? "page" : undefined} onClick={(e) => { e.preventDefault(); go(r); }}><span>{label}</span>{n !== undefined && <span class="n">{n}</span>}</a>
  );
  const mod = route.v === "module" ? lib.byId[route.id] : undefined;
  return (
    <div class="modlib" ref={root} data-route={route.v} aria-label="Module Library">
      <nav class="ml-side" aria-label="Module Library">
        {nav({ v: "home" }, "Library home", undefined, active === "home")}
        <h4>Categories</h4>
        {lib.categories.map((c) => nav({ v: "cat", cat: c.id }, c.short, lib.modules.filter((m) => m.cat === c.id).length, active === c.id))}
        <h4>Your models</h4>
        {model.value
          ? <a href="#module-library" onClick={(e) => { e.preventDefault(); libraryFilters.value = { ...libraryFilters.value, decisions: { ...libraryFilters.value.decisions, mine: true } }; go({ v: "cat", cat: "decisions" }); }}><span>In this model</span><span class="n">{inModel.size}</span></a>
          : <span class="muted small" style="padding:0 8px">No model open</span>}
        <h4>Elsewhere</h4>
        <a href="#models-library" onClick={(e) => { e.preventDefault(); openModelsLibrary(); }}><span>Models Library (whole models)</span></a>
      </nav>
      <div class="ml-main">
        {route.v === "home" && <Home env={env} />}
        {route.v === "cat" && <CategoryPage cat={route.cat} env={env} />}
        {route.v === "search" && <SearchPage q={route.q} env={env} />}
        {route.v === "module" && (mod ? <ModulePage key={mod.id} m={mod} env={env} /> : (
          <div class="ml-empty"><h2>No module called “{route.id}”</h2><p><Link onGo={() => go({ v: "home" })}>Back to the Module Library</Link></p></div>
        ))}
      </div>
    </div>
  );
}

/** The Module Library as a tab of the open model. */
export function LibraryDoc() {
  return <LibraryBody />;
}

/** The Module Library with no model open: a page of its own over the start screen, with a way back. */
export function LibraryStandalone() {
  return (
    <div class="modlib-solo">
      <div class="modlib-solo-bar"><button class="btn" onClick={() => { libraryStandalone.value = false; }}>← Start</button><b>Module Library</b></div>
      <LibraryBody />
    </div>
  );
}
