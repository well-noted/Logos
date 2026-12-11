// The error banner of a tool panel (Agent behavior, Environmental modules). When the write
// failed because the model sits in a read-only place, such as NetLogo's Models Library under
// Program Files, it also offers the way out: a copy of the model in the user's folder, with
// the Apply run again there.

import { isWriteDenied, writeErrorWords } from "../library/librarylogic";
import { $t } from "../i18n";

export function PanelError({ error, busy, onCopy }: { error: string; busy?: boolean; onCopy: () => void }) {
  const denied = isWriteDenied(error);
  return (
    <div class="bh-error bh-error-row" role="alert" data-write-denied={denied ? "" : undefined}>
      <span>
        {writeErrorWords(error)}
        {denied && <> This model is in a folder Logos can't write to, such as NetLogo's Models Library. Save a copy in a folder of yours and the change is applied there; the library's model stays as it was.</>}
      </span>
      {denied && <button class="btn small primary" disabled={busy} onClick={onCopy}>{$t("writedenied.save_a_copy_and_apply_there")}</button>}
    </div>
  );
}
