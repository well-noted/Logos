import { $t } from "../../i18n";
import { type LandCtx } from "./context";

/** The notes shown while a label is placed or a kind of land is picked. */
export function PlacingNotes({ c }: { c: LandCtx }) {
  const { placing, setPlacing, picking, setPicking } = c;
  return (
    <>
      {picking && <div class="ls3d-placing-note" role="status">{$t("landscape3d.click_the_map_on_the_kind")} <button onClick={() => setPicking(null)}>{$t("landscape3d.cancel")}</button></div>}
      {placing && <div class="ls3d-placing-note" role="status">{$t("landscape3d.click_the_map_where_the_label")} <button onClick={() => setPlacing(false)}>{$t("landscape3d.cancel")}</button></div>}
    </>
  );
}
