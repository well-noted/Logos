// The engine that runs the open model, with its engine label, and what the app says
// when a run on the native engine stops where NetLogo would not. No DOM, for app/tests.

import type { EngineStatus } from "../ipc";
import { $t } from "../i18n";

export type LabelKind = "verified" | "supported" | "netlogo-only";
export interface EngineLabel { label: LabelKind; reason: string; missing: string[] }

/** What the host offers after a native run stopped where NetLogo would not. */
export interface NetLogoOffer {
  /** The native engine's error, as it said it. */
  reason: string;
  /** Whether NetLogo was found to run the model instead. */
  netlogo: boolean;
}

export const LABEL_NAMES: Record<LabelKind, string> = {
  verified: "Verified", supported: "Supported", "netlogo-only": "NetLogo only",
};
/** The label's name in the language in use. */
const labelName = (k: LabelKind): string => ({ verified: $t("label.verified"), supported: $t("label.supported"), "netlogo-only": $t("label.netlogo_only") })[k];

/** The NetLogo version Logos runs. */
export const NETLOGO_VERSION = "7.0.4";

const STATES = (): Record<Exclude<EngineStatus["state"], "ready">, string> => ({
  searching: $t("engine.searching"), notFound: $t("engine.not_found"), starting: $t("engine.starting"), failed: $t("engine.failed"),
});

/** The status bar's engine. With a model open, the engine it runs on, and its label where the
 *  label says why: on the native engine, and for a NetLogo only model. With none, the engine
 *  that started (NetLogo's bridge names its version; the native engine's names none). */
export function engineIndicator(
  e: EngineStatus, modelEngine?: string | null, label?: EngineLabel | null,
): { text: string; title?: string } {
  if (e.state !== "ready") return { text: STATES()[e.state] };
  const netlogo = `NetLogo ${e.hello?.netlogoVersion?.replace("NetLogo ", "") ?? e.version ?? NETLOGO_VERSION}`;
  const engine = modelEngine === "native" ? $t("engine.native")
    : modelEngine === "netlogo" ? netlogo
    : e.hello && !e.hello.netlogoVersion ? $t("engine.native") : netlogo;
  const shown = label && (modelEngine === "native" || label.label === "netlogo-only") ? label : null;
  if (!shown) return { text: engine };
  return {
    text: `${engine} · ${labelName(shown.label)}`,
    title: `${labelName(shown.label)}: ${shown.reason}.`,
  };
}

/** The run page's line naming the engine, with the model's label when it runs natively. */
export function runsOnText(engine: string, engineNote?: string | null, label?: EngineLabel | null): string {
  if (engineNote) return $t("engine.runs_netlogo_instead", { note: engineNote });
  if (engine !== "native") return $t("engine.runs_netlogo");
  return label && label.label !== "netlogo-only"
    ? $t("engine.runs_native_labeled", { label: labelName(label.label), reason: label.reason })
    : $t("engine.runs_native");
}

/** What the app says after a native run stopped where NetLogo would not, for the open model
 *  or for an experiment, and whether it can offer NetLogo. */
export function offerText(o: NetLogoOffer, what: "model" | "experiment"): { text: string; canReopen: boolean } {
  const reason = o.reason.trim().replace(/[.\s]+$/, "");
  const stopped = `The native engine stopped: ${reason}. NetLogo would go on here.`;
  if (!o.netlogo) {
    return {
      text: `${stopped} NetLogo ${NETLOGO_VERSION} is needed to run this ${what}, and it wasn't found: install it, or choose its folder on the start screen.`,
      canReopen: false,
    };
  }
  return {
    text: what === "model"
      ? `${stopped} Reopened on NetLogo, the model starts afresh from its file; unsaved edits are kept, and run once applied.`
      : `${stopped} The experiment can run on NetLogo instead, into a new results folder.`,
    canReopen: true,
  };
}

/** What the start screen does about the engine. With the native engine chosen, a NetLogo
 *  that is missing or failed is no reason to block it or to show the NetLogo panel: the status may
 *  only be stale, from before the choice (the host restarts the engine only when asked), so the
 *  screen asks for a restart once. `ready`: the buttons that open a model work. */
export function startScreenEngine(chosen: string | undefined, e: EngineStatus): { native: boolean; ready: boolean; restart: boolean } {
  const native = chosen === "native";
  const ready = e.state === "ready";
  // The native engine's own failure is not stale: a restart says the same.
  const stale = e.state === "notFound" || (e.state === "failed" && !/^The native engine/.test(e.error ?? ""));
  return { native, ready, restart: native && stale };
}
