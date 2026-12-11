// The build features: feature-gated entries are in the code but shown only in a build compiled
// with the matching Cargo feature. The host reports its features once at start (`build_features`);
// until it has, and when it can't (the mock engine in a browser), none is on.

import { signal } from "@preact/signals";

/** The features the host was compiled with. */
export const buildFeatures = signal<readonly string[]>([]);

export const featureOn = (feature: string | undefined, on: readonly string[] = buildFeatures.value): boolean =>
  feature === undefined || on.includes(feature);

/**
 * Hides the entries (menu items, palette commands, settings sections, panels) whose `feature` is not
 * on. Every list of entries that can be gated goes through this, and a gated entry names its
 * feature in `feature`. An entry without a `feature` always shows.
 */
export function shown<T extends { feature?: string }>(entries: readonly T[], on: readonly string[] = buildFeatures.value): T[] {
  return entries.filter((e) => featureOn(e.feature, on));
}
