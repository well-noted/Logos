// Adding the phone app to the home screen, from the This phone tab. Chromium browsers (Chrome,
// Vivaldi, Edge, Samsung Internet) offer it through `beforeinstallprompt`, which comes once at
// load, so it is kept from the start; Safari on iOS has no such prompt, so the steps are shown.

import { signal } from "@preact/signals";

interface InstallPrompt extends Event {
  prompt(): Promise<void>;
  userChoice: Promise<{ outcome: "accepted" | "dismissed" }>;
}

const offer = signal<InstallPrompt | null>(null);
const installed = signal(standalone());

function standalone(): boolean {
  return matchMedia("(display-mode: standalone)").matches || (navigator as { standalone?: boolean }).standalone === true;
}

/** Listens for the browser's offer; call once, before the app renders. */
export function listenForInstall() {
  addEventListener("beforeinstallprompt", (e) => {
    e.preventDefault();
    offer.value = e as InstallPrompt;
  });
  addEventListener("appinstalled", () => { installed.value = true; offer.value = null; });
}

const ios = /iPhone|iPad|iPod/.test(navigator.userAgent);

export function Install() {
  if (installed.value) {
    return <p class="muted small">Logos is on this phone's home screen. If the computer's address changes, open the new address and pair again.</p>;
  }
  const o = offer.value;
  const install = async () => {
    if (!o) return;
    await o.prompt();
    const { outcome } = await o.userChoice;
    // The browser offers it only once per page.
    offer.value = null;
    if (outcome === "accepted") installed.value = true;
  };
  return (
    <section class="card stack" aria-label="Home screen">
      <div class="title">Home screen</div>
      <p class="muted small">Add Logos to the home screen to open it full screen, without the browser's address bar.</p>
      {o ? <button class="primary" onClick={() => void install()}>Add to home screen</button>
        : ios ? <p class="small">In Safari, tap Share, then Add to Home Screen.</p>
        : <p class="small">Open the browser's menu and choose Add to home screen, or Install app.</p>}
      <p class="muted small">It opens this computer's address. If that changes, open the new address and pair again.</p>
    </section>
  );
}
