// Settings > Real places: how the data panel looks. Later rows (the "always get" boxes, uploads) land here.

import { Row, Section } from "../settings/settingrow";
import { S } from "./strings";
import { usePlaceDataView } from "./placeview";
import { ViewOptions } from "./ViewOptions";
import "./datastep.css";

export function RealPlacesPage() {
  const { view, chosen, setView } = usePlaceDataView();
  return (
    <>
      <Section title={S["settings.row.section"]}>
        <Row id="place-data-view" wide note={S["settings.row.hint"]}>
          <ViewOptions value={view} tagDefault={!chosen} onPick={(v) => void setView(v)} label={S["settings.row.name"]} name="set-place-view" />
        </Row>
      </Section>
      <Section title={S["rain.group_label"]}>
        <div class="set-row wide">
          <div class="set-text ds-rain">
            <div><strong>{S["rain.v3.name"]}</strong> <span class="ds-tag">{S["rain.v3.tag"]}</span></div>
            <div class="set-desc">{S["rain.v3.credit"]}</div>
            <div><strong>{S["rain.v2.name"]}</strong></div>
            <div class="set-desc"><b>{S["rain.v2.note"]}</b> {S["rain.v2.credit"]}</div>
          </div>
        </div>
      </Section>
    </>
  );
}
