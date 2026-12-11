// What a project's logos.toml asks for that waits for the user: grants, privacy settings and a Python interpreter written outside the Data
// control and the Project page apply only once the user allows them in the app. The words of the
// prompt are here, apart from the components, so they can be tested.

export interface HeldGrant {
  path: string;
  subfolders: boolean;
  /** `new` (not confirmed), `subfolders` (confirmed without them) or `moved` (it leads elsewhere now). */
  why: "new" | "subfolders" | "moved";
}

export interface Held {
  grants: HeldGrant[];
  /** An interpreter that isn't the one the user confirmed. */
  interpreter: string | null;
  /** local-only is off in the file, and on in what was confirmed. */
  localOnlyOff: boolean;
  /** allow-hard-links is on in the file, and off in what was confirmed. */
  hardLinksOn: boolean;
  exclusionsRemoved: string[];
  /** Nothing was ever confirmed for this folder on this computer. */
  first: boolean;
}

/** A granted path as the list shows it. */
export function grantName(path: string): string {
  return path === "." ? "this model's folder" : path;
}

/** The prompt's question: "This project's logos.toml grants data (changed outside Logos) — allow?" */
export function heldQuestion(held: Held): string {
  const what: string[] = [];
  if (held.grants.length > 0) {
    what.push(held.grants.length <= 3
      ? `grants ${held.grants.map((g) => `${grantName(g.path)}${g.why === "subfolders" ? " with its subfolders" : ""}`).join(", ")}`
      : `grants ${held.grants.length} locations`);
  }
  if (held.interpreter) what.push(`names the Python interpreter ${held.interpreter}`);
  if (held.localOnlyOff) what.push("lets data go to cloud providers");
  if (held.hardLinksOn) what.push("allows files with other names on disk (hard links)");
  if (held.exclusionsRemoved.length > 0) what.push(`no longer excludes ${held.exclusionsRemoved.join(", ")}`);
  const list = what.length <= 1 ? what.join("") : `${what.slice(0, -1).join(", ")} and ${what[what.length - 1]}`;
  const why = held.first ? "not confirmed on this computer" : "changed outside Logos";
  return `This project's logos.toml ${list} (${why}) — allow?`;
}

/** Why a grant in the list doesn't apply yet; null when it does. */
export function grantWaits(held: Held | null, path: string): string | null {
  const g = held?.grants.find((x) => x.path === path);
  if (!g) return null;
  if (g.why === "subfolders") return "its subfolders wait for you";
  if (g.why === "moved") return "it leads somewhere else now (the folder became a link or was replaced); waits for you";
  return "waits for you";
}

/** What applies meanwhile, under the question. */
export function heldMeanwhile(held: Held): string {
  const python = held.interpreter ? ", and Logos won't start that interpreter" : "";
  return held.first
    ? `Until you allow it, the assistant and connected agents can read none of it${python}.`
    : `Until you allow it, only what you set in Logos applies${python}.`;
}
