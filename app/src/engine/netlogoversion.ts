// What the start screen says about the NetLogo installs it found: Logos needs
// exactly one version of NetLogo, so every other version is marked and, when no install is the
// right one, the message says whether any other was found.

export const NETLOGO_VERSION = "7.0.4";

/** The note after an install's name: empty for the version Logos needs. */
export function installNote(version: string, needed: string = NETLOGO_VERSION): string {
  return version === needed ? "" : `(Logos needs ${needed})`;
}

/** The first paragraph of the "NetLogo not found" message. */
export function notFoundText(installCount: number, needed: string = NETLOGO_VERSION): string {
  const found = installCount > 0 ? "The installs found are other versions." : "None was found in the usual places.";
  return `Logos runs models on NetLogo itself, so it needs NetLogo ${needed} installed on this computer. ${found}`;
}

/** The second paragraph: what to do about it. */
export function installAdviceText(needed: string = NETLOGO_VERSION): string {
  return `Install NetLogo ${needed} from NetLogo's download page, then come back, or choose the folder if it is installed somewhere else.`;
}
