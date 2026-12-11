// The user's roles (roles.ts) as the settings give them, for the parts of the window that
// show a tool for some roles only.

import { settings } from "../state";
import { inMenus, rolesOf, type Audience, type Role } from "./roles";

export function userRoles(): Role[] {
  return rolesOf(settings.value);
}

/** The research and teaching tools a window region may show or keep for More tools. */
const FEATURES = {
  git: "research", notebooks: "research", calibration: "research", "compare-engines": "research", "behavior-library": "research",
  "llm-bridge": "research", assignments: "teaching",
} as const satisfies Record<string, Audience>;

export type RoleFeature = keyof typeof FEATURES;

/** Whether the user's roles show `feature` where it usually is (the Git activity, say); when
 * not, it stays in Tools › More tools and the command palette. It tidies and guards nothing. */
export function roleShows(feature: RoleFeature): boolean {
  return inMenus(FEATURES[feature], userRoles());
}
