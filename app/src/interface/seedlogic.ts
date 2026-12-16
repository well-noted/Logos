// The seed field on the run strip. Logos draws a seed at every setup press and sends it as
// `random-seed N` before the setup button's own code; a number typed in the field is sent in the same
// place and the same way, so for a given seed the run is the one `random-seed N` typed in the model
// gives. An empty field means a fresh seed each time.

/** NetLogo's seed range: `random-seed` takes an integer from -2147483648 to 2147483647. */
export const SEED_MIN = -2147483648;
export const SEED_MAX = 2147483647;

export type SeedEntry =
  | { kind: "none" }
  | { kind: "seed"; seed: number }
  | { kind: "invalid"; problem: "seed.not_a_whole_number" | "seed.out_of_range" };

/** What the field holds: nothing (draw a seed), a seed to use, or a problem to tell the user about. */
export function parseSeed(text: string): SeedEntry {
  const s = text.trim();
  if (s === "") return { kind: "none" };
  if (!/^[+-]?\d+$/.test(s)) return { kind: "invalid", problem: "seed.not_a_whole_number" };
  const n = Number(s);
  if (!Number.isSafeInteger(n) || n < SEED_MIN || n > SEED_MAX) return { kind: "invalid", problem: "seed.out_of_range" };
  return { kind: "seed", seed: n === 0 ? 0 : n };
}

/** A fresh seed in NetLogo's range, as Logos has always drawn one (`random` is a number in [0, 1)). */
export function drawSeed(random: () => number = Math.random): number {
  return Math.floor(random() * 4294967296) - 2147483648;
}
