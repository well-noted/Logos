// A notebook's export and the ODD elements' check and copy into
// the Info tab.
import { test } from "node:test";
import assert from "node:assert/strict";
import { type ExportFacts, exportHtml, infoWithOdd, isChanged, isDrafted, isStale, llmPart, methodsMarkdown, tablesAsLists } from "../src/notebook/export";

const facts = (over: Partial<ExportFacts> = {}): ExportFacts => ({
  notebook: "tournament.ipynb", model: "Dust-Bowl.nlogox", logosVersion: "0.9.0",
  experiments: [{
    name: "tournament", results: "results/tournament-20261029", created: "2026-10-29T20:09:46-07:00",
    runCount: 70, savedRuns: 70, repetitions: 10, timeLimit: 120, exitCondition: "not any? homesteads", measuredEveryStep: true,
    setup: "setup", go: "go", variables: [["logos-homesteads-paradigm", ["consumat", "satisficing"]], ["storm-chance", ["0.1"]]],
    metrics: ["count homesteads", "mean [wealth] of homesteads"], paradigms: [["logos-homesteads-paradigm", ["consumat", "satisficing"]]],
    engine: "NetLogo 7.0.4", logosVersion: "0.9.0", os: "windows (x86_64)",
    seeds: { byLogos: 60, byExperiment: 0, unknown: 10 }, llm: null,
    measuring: "Measuring doesn't change the run: with seed 12345 over 50 steps, the model ran the same with and without the experiment's metrics.",
  }],
  dataFiles: [{ path: "data/rain.csv", role: "input", description: "Rainfall by year", source: "NOAA", retrieved: "2026-10-28", sha256: "abcdef0123456789" }],
  dictionary: [{ experiment: "tournament", column: "count homesteads", kind: "metric", valueType: "number", min: 0, max: 40, distinct: 41, missing: 0, measured: "after setup and after every step" }],
  written: ["tournament-results.csv", "tournament-results.json", "tournament-dictionary.csv"], notes: [],
  ...over,
});

test("the Methods say what ran, how it was designed, seeded and measured, and where the data came from", () => {
  const m = methodsMarkdown(facts());
  assert.match(m, /^## Methods/);
  assert.match(m, /run on NetLogo 7\.0\.4 through Logos 0\.9\.0 on windows/);
  assert.match(m, /70 runs \(BehaviorSpace\): 10 repetitions of each combination of `logos-homesteads-paradigm` \(consumat, satisficing\)/);
  assert.match(m, /Fixed: `storm-chance` = 0\.1/);
  assert.match(m, /stopping after 120 steps or when `not any\? homesteads` reports true/);
  assert.match(m, /Measured after setup and after every step: `count homesteads`, `mean \[wealth\] of homesteads`/);
  assert.match(m, /Decision models compared/);
  assert.match(m, /60 runs started from a seed Logos set before setup and 10 runs with no seed recorded by Logos or the experiment/);
  assert.match(m, /Measuring doesn't change the run/);
  assert.match(m, /`data\/rain\.csv`: Rainfall by year\. Source: NOAA\. Retrieved 2026-10-28/);
  assert.match(m, /### Language model calls\n\nThe runs made no language model calls/);
});

test("recorded language model calls are counted by model, with whether they were replayed", () => {
  const f = facts();
  f.experiments[0].llm = { mode: "replay", calls: 12, inputTokens: 1000, outputTokens: 200, models: [["anthropic claude-x", 12]], replayOf: "results/a" };
  const part = llmPart(f);
  assert.match(part, /12 calls, 1200 tokens, to anthropic claude-x \(12 calls\)/);
  assert.match(part, /answered from the recording in `results\/a`, without network access/);
  assert.match(part, /prompt and answer are kept in `results\/tournament-20261029\/llm\/`/);
  assert.match(part, /Agreement of the decisions with a baseline: not measured/);
});

test("agreement with a baseline, once measured, goes in the Methods (item 54)", () => {
  const f = facts();
  f.experiments[0].llm = {
    mode: "record", calls: 7, inputTokens: 700, outputTokens: 70, models: [["anthropic claude-x", 7]],
    agreement: ["satisficing: 60% of 5 decisions agree", "human coding: 86% of 7 decisions agree, Cohen's kappa 0.77"],
    agreementDecisions: 7, agreementAgent: "homesteads",
  };
  const part = llmPart(f);
  assert.match(part, /can be replayed without network access/);
  assert.match(part, /Agreement with a baseline, over 7 decisions of homesteads read from the recorded calls: satisficing: 60% of 5 decisions agree; human coding: 86% of 7 decisions agree, Cohen's kappa 0\.77\./);
  assert.doesNotMatch(part, /not measured/);
});

test("the page puts each cell's code and an analysis's settings in expandable sections", () => {
  const md = (s: string) => `<p>${s}</p>`;
  const html = exportHtml([
    { cellType: "markdown", source: "Intro", outputs: [] },
    { cellType: "code", source: "df = load()", outputs: [], data: "results/t" },
    { cellType: "code", source: "plot()", executionCount: 3, analysis: { kind: "line_over_ticks", bindings: { metric: "count homesteads" } },
      outputs: [{ kind: "display_data", pngBase64: "AAAA" }, { kind: "stream", text: "a < b\n" }] },
  ], facts(), md, (k) => k === "line_over_ticks" ? "Metrics over time" : k);
  assert.match(html, /<title>tournament<\/title>/);
  assert.match(html, /<section class="methods"><p>## Methods/);
  assert.match(html, /<details class="code"><summary>Code: loads the results in results\/t<\/summary><pre>df = load\(\)<\/pre><\/details>/);
  assert.match(html, /<details class="settings"><summary>Settings of the analysis: Metrics over time<\/summary>/);
  assert.match(html, /<summary>Code \[3\]<\/summary>/);
  assert.match(html, /<img alt="Chart" src="data:image\/png;base64,AAAA">/);
  assert.match(html, /<pre class="out">a &lt; b<\/pre>/);
  assert.match(html, /<h2>Data dictionary<\/h2>/);
  assert.match(html, /<li>tournament-results\.json<\/li>/);
});

test("an ODD element is checked once it has no drafted line, and checked ones go to the Info tab", () => {
  const drafted = "#### 1. Purpose and patterns\n\n> **Drafted by Logos from the model.** Check it and edit it, then mark it checked.\n\nA model of farms.";
  assert.ok(isDrafted(drafted));
  const checked = "#### 1. Purpose and patterns\n\nA model of farms.";
  assert.ok(!isDrafted(checked));
  const cells = [
    { source: "# A heading", odd: null },
    { source: checked, odd: "purpose" },
    { source: "#### 2. Entities\n\n> **Drafted by Logos from the model.** x\n\nTurtles.", odd: "entities" },
  ];
  assert.equal(infoWithOdd("## WHAT IS IT?\n\nFarms.", [cells[2]]), null, "nothing checked");
  const r = infoWithOdd("## WHAT IS IT?\n\nFarms.\n", cells)!;
  assert.equal(r.copied, 1);
  assert.equal(r.drafted, 1);
  assert.equal(r.info, "## WHAT IS IT?\n\nFarms.\n\n## ODD protocol\n\n### 1. Purpose and patterns\n\nA model of farms.\n");
  // Copying again replaces the section and keeps what follows it.
  const again = infoWithOdd(r.info + "\n## CREDITS\n\nMe.\n", [{ source: "#### 1. Purpose and patterns\n\nFarms, edited.", odd: "purpose" }])!;
  assert.equal(again.info, "## WHAT IS IT?\n\nFarms.\n\n## ODD protocol\n\n### 1. Purpose and patterns\n\nFarms, edited.\n\n## CREDITS\n\nMe.\n");
});

test("a stale ODD element (the ODD kept as data) needs checking again and keeps its text", () => {
  const stale = "#### 2. Entities\n\n> **The model changed since this was checked.** Its sources changed: parameters. Check it against the model, edit it, and mark it checked again.\n\nPatches are forest.";
  assert.ok(isStale(stale));
  assert.ok(isDrafted(stale), "it is left out of the Info tab until checked again");
  assert.equal(infoWithOdd("", [{ source: stale, odd: "entities" }]), null);
});

test("an element changed since it was drafted is left out, and one checked before keeps its Info tab copy", () => {
  const changed = "#### 2. Entities\n\n> **Drafted by Logos from the model.** x\n\n> **The model changed since this was drafted.** Logos drafted it again.\n\nTurtles.";
  assert.ok(isChanged(changed) && isDrafted(changed));
  const info = "## ODD protocol\n\n### 1. Purpose and patterns\n\nOld purpose.\n\n### 2. Entities\n\nMy checked entities.\n\n## CREDITS\n\nMe.\n";
  const r = infoWithOdd(info, [
    { source: "#### 1. Purpose and patterns\n\nNew purpose.", odd: "purpose" },
    { source: changed, odd: "entities" },
  ])!;
  assert.equal(r.copied, 1);
  assert.equal(r.drafted, 1);
  assert.equal(r.info, "## ODD protocol\n\n### 1. Purpose and patterns\n\nNew purpose.\n\n### 2. Entities\n\nMy checked entities.\n\n## CREDITS\n\nMe.\n");
});

test("a table in a checked element goes to the Info tab as a list, which NetLogo can draw", () => {
  const source = "#### 2. Entities\n\nText.\n\n| Variable | Of | Unit |\n|---|---|---|\n| `x` | turtles | m |\n| `y` | observer |  |\n\nAfter.";
  assert.equal(tablesAsLists(source), "#### 2. Entities\n\nText.\n\n- `x`: Of: turtles; Unit: m\n- `y`: Of: observer; Unit: (to write)\n\nAfter.");
});
