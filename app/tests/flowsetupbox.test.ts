import { test } from "node:test";
import assert from "node:assert/strict";
import { setupRows } from "../src/flow/setupbox";

test("the Setup box lists what setup starts the model with, by owner", () => {
  const rows = setupRows({
    starts: [
      { owner: "agent:HOMESTEADS", variable: "debt", source: "formula", value: "800 * initial-farm-size", note: "the mortgage" },
      { owner: "agent:PATCHES", variable: "topsoil", source: "widget", widget: "slider", value: "initial-topsoil" },
      { owner: "agent:OBSERVER", variable: "normal-rain", source: "data", value: "map [ m -> ... ]", via: "read-data" },
      { owner: "agent:OBSERVER", variable: "base-yield", source: "value", value: "15" },
    ],
    counts: [{ owner: "agent:HOMESTEADS", count: "initial-number-homesteads" }],
  }, (o) => o.replace("agent:", "").toLowerCase());
  assert.deepEqual(rows.map((r) => (r.kind === "owner" ? r.label : `${r.start.variable} ${r.tag} ${r.shown}`)), [
    "globals",
    "normal-rain data from read-data",
    "base-yield = 15",
    "patches",
    "topsoil slider initial-topsoil",
    "homesteads: initial-number-homesteads of them",
    "debt = 800 * initial-farm-size",
  ]);
  const debt = rows.find((r) => r.kind === "start" && r.start.variable === "debt");
  assert.equal(debt && debt.kind === "start" && debt.title, "debt starts at 800 * initial-farm-size, a formula\nthe mortgage");
});
