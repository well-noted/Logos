// Who the user is: Student, Instructor and Researcher, as many as apply, chosen in the first-launch
// setup and in Settings › Teaching. Logos caters to the roles picked: a student's start page leads
// with assignments and the research tools sit in Tools › More tools; an instructor sees everything
// for making, checking and grading assignments; a researcher sees the full set; several roles get
// the union. The roles only tidy the menus and guard nothing: every command stays in More tools and
// the command palette, and checking a submission is what catches changes. Kept apart from the
// components so the tests can run it.

export type Role = "student" | "instructor" | "researcher";

export const ROLES: { id: Role; name: string; desc: string }[] = [
  { id: "student", name: "Student", desc: "You open assignments, run their parts and hand them back. Logos leads with your assignments and keeps research tools in Tools › More tools." },
  { id: "instructor", name: "Instructor", desc: "You make assignments from models, write their instructions, and check and grade what students hand back." },
  { id: "researcher", name: "Researcher", desc: "You build and study models: experiments, calibration, notebooks, Git, engine comparisons and the agent behavior library." },
];

/** The part of the settings the roles are read from. */
export interface RoleSettings { roles?: unknown; instructorMode?: unknown; [other: string]: unknown }

/**
 * The roles the settings give, in ROLES order. With no roles chosen, instructorMode on gives
 * Instructor and Researcher; otherwise none. With none, research tools show and teaching tools
 * don't. Ticking none in Settings is the same as not choosing.
 */
export function rolesOf(s: RoleSettings): Role[] {
  if (Array.isArray(s.roles)) return ROLES.map((r) => r.id).filter((id) => (s.roles as unknown[]).includes(id));
  return s.instructorMode === true ? ["instructor", "researcher"] : [];
}

/** Whether the user has chosen roles (in setup or Settings), as against Logos's defaults. */
export function rolesChosen(s: RoleSettings): boolean {
  return Array.isArray(s.roles) && rolesOf(s).length > 0;
}

/**
 * The settings to save for `roles`. Instructor mode is true when the Instructor role is selected,
 * so the role-independent instructor setting stays in step.
 */
export function rolesPatch(roles: Role[]): { roles: Role[]; instructorMode: boolean; instructorAsked: true } {
  const chosen = ROLES.map((r) => r.id).filter((id) => roles.includes(id));
  return { roles: chosen, instructorMode: chosen.includes("instructor"), instructorAsked: true };
}

/** Who a tool is for: a researcher's (Git, notebooks, calibration, engine comparison, the agent
 * behavior library) or an instructor's (making and checking assignments). */
export type Audience = "research" | "teaching";

/**
 * Whether a tool for `audience` sits in its usual menu or panel for these roles; when it doesn't,
 * it is in Tools › More tools and the palette. With no roles chosen, research tools show and
 * teaching tools don't.
 */
export function inMenus(audience: Audience, roles: Role[]): boolean {
  if (audience === "teaching") return roles.includes("instructor");
  return roles.length === 0 || roles.includes("researcher");
}

/** Whether labels use plain words: a student who isn't also a researcher. */
export function plainWords(roles: Role[]): boolean {
  return roles.includes("student") && !roles.includes("researcher");
}

/** Whether the start page leads with assignments: anyone who picked Student. */
export function assignmentsFirst(roles: Role[]): boolean {
  return roles.includes("student");
}

/** Whether a walkthrough for `forRoles` suits these roles: one for everyone, or one sharing a
 * role with the user; with no roles chosen, every walkthrough. */
export function suits(forRoles: Role[], roles: Role[]): boolean {
  return forRoles.length === 0 || roles.length === 0 || forRoles.some((r) => roles.includes(r));
}

/** Whether the Learn ABM course shows (start page, Help): to a student, and to anyone who skipped the role question, as everything else does with no role chosen. */
export function showsLearnAbm(roles: Role[]): boolean {
  return roles.length === 0 || roles.includes("student");
}

/** A role list as words: "Student and Instructor". */
export function roleNames(roles: Role[]): string {
  const names = ROLES.filter((r) => roles.includes(r.id)).map((r) => r.name);
  if (names.length <= 1) return names[0] ?? "None chosen";
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}
