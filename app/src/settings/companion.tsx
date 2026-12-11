// The Mobile companion page of Settings:
// turn the listener on, pair a phone with the QR code, and see paired phones, what each may do,
// and remove them.

import { signal } from "@preact/signals";
import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText, on } from "../ipc";
import { Row, Section } from "./settingrow";
import { addActivity, settings } from "../state";

type Level = "view" | "run" | "edit";
interface DeviceView { id: string; name: string; pairedMs: number; lastSeenMs: number | null; level: Level }
interface Status {
  running: boolean; port: number | null; pairUrl: string | null; pairQr: string | null;
  pairExpiresMs: number | null; url: string | null; setupUrl: string | null; caFingerprint: string | null;
  devices: DeviceView[];
}

const LEVELS: { value: Level; label: string }[] = [
  { value: "view", label: "View" },
  { value: "run", label: "View and run" },
  { value: "edit", label: "Edit" },
];

/** Whether the companion is on, or a phone is paired: then each model shows its Remote control switch. */
const companionInUse = signal(false);

/** Activity from the phone (answers to cards, runs) goes in the Activity list. */
export function listenToCompanion() {
  void on("companion-activity", (e) => addActivity(e.text, "companion"));
  const check = () => invoke<Status>("companion_status").then(noteStatus).catch(() => {});
  void on("companion", check);
  void check();
}

function noteStatus(s: Status) {
  companionInUse.value = s.running || s.devices.length > 0;
}

/** A model's Remote control switch, next to its tabs: paired phones see only models where it is on. */
export function RemoteSwitch({ id }: { id: number }) {
  const [shared, setShared] = useState<boolean | null>(null);
  useEffect(() => {
    let live = true;
    const read = () => invoke<boolean>("model_remote", { id }).then((v) => { if (live) setShared(v); }).catch(() => {});
    void read();
    const un = on("companion-models", read);
    return () => { live = false; void un.then((f) => f()); };
  }, [id]);
  if (!companionInUse.value || shared === null) return null;
  return (
    <button class="btn small switch" role="switch" aria-checked={shared}
      title={shared ? "Paired phones can see this model, and run it if allowed" : "Paired phones can't see this model"}
      onClick={() => invoke<boolean>("model_set_remote", { id, on: !shared }).then(setShared).catch(() => {})}>
      <span class="knob" aria-hidden="true" />Remote control
    </button>
  );
}

export function CompanionPage() {
  const [s, setS] = useState<Status | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [port, setPort] = useState(String(settings.value.companionPort || 47815));
  const [now, setNow] = useState(Date.now());

  const run = (p: Promise<Status>) => p.then((v) => { setS(v); noteStatus(v); setError(null); }).catch((e) => setError(errorText(e)));
  useEffect(() => {
    run(invoke<Status>("companion_status"));
    const un = on("companion", () => run(invoke<Status>("companion_status")));
    const tick = setInterval(() => { setNow(Date.now()); run(invoke<Status>("companion_status")); }, 15000);
    return () => { void un.then((f) => f()); clearInterval(tick); };
  }, []);

  const start = () => {
    const p = Number(port);
    if (!Number.isInteger(p) || p < 1024 || p > 65535) { setError("Choose a port from 1024 to 65535."); return; }
    run(invoke<Status>("companion_start", { port: p }));
  };
  const minutes = s?.pairExpiresMs ? Math.max(0, Math.ceil((s.pairExpiresMs - now) / 60000)) : 0;
  const when = (ms: number) => new Date(ms).toLocaleString();

  return (
    <>
      <Section title="Connection">
        <Row id="companion" note={
          "The phone connects over HTTPS with a certificate Logos makes for itself, which the phone installs once when it pairs. "
          + "What each phone may do, you choose under Paired phones."}>
          {s?.running ? (
            <div class="actions companion-row">
              <span class="ok" role="status">On, port {s.port}</span>
              <button class="btn" onClick={() => run(invoke<Status>("companion_stop"))}>Turn off</button>
            </div>
          ) : (
            <div class="actions companion-row">
              <label class="companion-port">Port <input type="number" min={1024} max={65535} value={port}
                onInput={(e) => setPort((e.target as HTMLInputElement).value)} /></label>
              <button class="btn primary" onClick={start}>Turn on</button>
            </div>
          )}
        </Row>
        {error && <p class="err set-sub" role="alert">{error}</p>}
        {s?.running && (
          <Row id="pair" wide>
            <div class="companion-pair">
              {s.pairQr && s.pairUrl ? (
                <>
                  {/* The SVG is drawn by Logos from its own pairing address. */}
                  <div class="companion-qr" role="img" aria-label="QR code to pair a phone" dangerouslySetInnerHTML={{ __html: s.pairQr }} />
                  <div>
                    <p style="margin: 0 0 6px">The code pairs one phone and works for {minutes} more minute{minutes === 1 ? "" : "s"}.</p>
                    <p class="muted" style="margin: 0 0 6px">Or open this address on the phone:</p>
                    <p class="mono companion-url">{s.pairUrl}</p>
                    <button class="btn" onClick={() => run(invoke<Status>("companion_new_code"))}>New code</button>
                  </div>
                </>
              ) : (
                <div>
                  <p style="margin: 0 0 6px">Paired phones open <span class="mono">{s.url}</span>.</p>
                  <button class="btn" onClick={() => run(invoke<Status>("companion_new_code"))}>Pair another phone</button>
                </div>
              )}
            </div>
          </Row>
        )}
        {s?.caFingerprint && (
          <Row id="certificate" wide>
            <span class="mono companion-url">SHA-256 {s.caFingerprint}</span>
          </Row>
        )}
      </Section>
      <Section title="Paired phones">
        <Row id="phones" wide>
          {!s || s.devices.length === 0 ? <p class="set-desc" style="margin: 0">None yet.</p> : (
            <table class="grid-table companion-devices">
              <thead><tr><th>Paired phone</th><th>May</th><th>Paired</th><th>Last seen</th><th /></tr></thead>
              <tbody>
                {s.devices.map((d) => (
                  <tr key={d.id}>
                    <td>{d.name}</td>
                    <td>
                      <select aria-label={`What ${d.name} may do`} value={d.level}
                        onChange={(e) => run(invoke<Status>("companion_set_level", { id: d.id, level: (e.target as HTMLSelectElement).value }))}>
                        {LEVELS.map((l) => <option key={l.value} value={l.value}>{l.label}</option>)}
                      </select>
                    </td>
                    <td>{when(d.pairedMs)}</td>
                    <td>{d.lastSeenMs ? when(d.lastSeenMs) : "not since Logos started"}</td>
                    <td><button class="btn" onClick={() => run(invoke<Status>("companion_revoke", { id: d.id }))}>Remove</button></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Row>
      </Section>
    </>
  );
}
