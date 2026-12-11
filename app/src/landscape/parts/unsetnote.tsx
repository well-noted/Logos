import { running, ticks } from "../../state";
import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The card before setup, naming the model's own setup and go buttons. */
export function UnsetNote({ c }: { c: LandCtx }) {
  const { meta, unsetNames } = c;
  return (
    <>
      {ticks.value === null && !running.value && (
        <div class="ls3d-unset" role="status" data-tour="landscape.unset" data-tour-keep>
          <b>{$t("landscape3d.this_model_has_not_been")}</b>
          <span>{$t("landscape3d.press")} <b>{unsetNames.setup}</b> {$t("landscape3d.to_make_the_world")}{meta.agents ? $t("landscape3d.the_land_and_everything_on") : ""}{$t("landscape3d.then_press")} <b>{unsetNames.go}</b> {$t("landscape3d.to_run_it")}</span>
          <span class="ls3d-muted">{$t("landscape3d.setup_and_go_are_in_the", { setup: unsetNames.setup, go: unsetNames.go })}</span>
        </div>
      )}
    </>
  );
}
