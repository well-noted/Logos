/** Typing in the Code tab reaches the host a moment after the last key, one send at a time.
 *
 * Apply must first send what was typed and wait for every send to be answered. Otherwise it
 * compiles the code as it was before the last keys, and a send answered after Apply marks the
 * code "Changes not applied" while the toast says "Code applied". */
export interface CodeSync {
  /** The editor's text changed: send it after the pause, unless more typing comes first. */
  typed(text: string): void;
  /** Sends typing not yet sent, now, and resolves once every send has been answered. */
  flush(): Promise<void>;
  /** Drops typing not yet sent (the editor closed, or another model opened). */
  cancel(): void;
  /** Whether typing waits to be sent. */
  readonly waiting: boolean;
}

export function createCodeSync(send: (text: string) => Promise<unknown>, pauseMs = 250): CodeSync {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let unsent: string | null = null;
  // Sends go one after another, so the host sees them in the order they were typed.
  let chain: Promise<void> = Promise.resolve();
  const sendNow = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    if (unsent === null) return;
    const text = unsent;
    unsent = null;
    chain = chain.then(() => send(text)).then(() => undefined, () => undefined);
  };
  return {
    typed(text) {
      unsent = text;
      if (timer !== null) clearTimeout(timer);
      timer = setTimeout(sendNow, pauseMs);
    },
    async flush() {
      sendNow();
      await chain;
    },
    cancel() {
      if (timer !== null) clearTimeout(timer);
      timer = null;
      unsent = null;
    },
    get waiting() { return unsent !== null; },
  };
}
