// The data panel's host commands for the harness: the widened `landscape_world_info` and `landscape_set_era_set`.
// `?datastep=dustbowl` (the Dust Bowl folder, two era sets) or `?datastep=fetched` (a new place after Build) makes the
// open model answer with that world; without it the answer is null, as the host gives a model with no [landscape] table.
import { DUSTBOWL_WORLD, FETCHED_WORLD } from "./datastep-fixtures";
import type { WorldInfoWide } from "../../src/datastep/types";

type Args = Record<string, any>;
const q = new URLSearchParams(location.search);
const which = q.get("datastep");
let world: WorldInfoWide | null = which === "dustbowl" ? structuredClone(DUSTBOWL_WORLD) : which === "fetched" ? structuredClone(FETCHED_WORLD) : null;

export const datastepCalls: string[] = [];
(window as any).__datastepCalls = datastepCalls;

export const datastepHandlers: Record<string, (a: Args) => unknown> = {
  landscape_world_info: () => (world ? structuredClone(world) : null),
  landscape_set_era_set: (a) => {
    if (!world || !world.eraSets[a.name]) throw `The era set ${a.name} is not in this model.`;
    datastepCalls.push(`landscape_set_era_set ${a.name}`);
    world = { ...world, eraSet: a.name };
    return structuredClone(world);
  },
};
