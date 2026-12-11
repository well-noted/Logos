// The view setting as a component reads it: `usePlaceDataView()`. Reading it inside a component
// subscribes that component to the settings, so it redraws when the choice changes anywhere (the
// wizard, Settings, the chooser, the in-step switch).

import { saveSettings, settings } from "../state";
import { chooserAnswer, chooserDue, placeViewChosen, placeViewOf, placeViewPatch, type ChooserAnswer, type PlaceDataView } from "./placeviewlogic";

export interface PlaceDataViewHandle {
  /** The view to show: "eras" (By era, the default) or "sources" (By source). */
  view: PlaceDataView;
  /** Writes the choice to settings.json. */
  setView: (v: PlaceDataView) => Promise<void>;
  /** Whether a choice has been recorded (false: the view is the default, not picked). */
  chosen: boolean;
  /** Whether the one-time chooser should show now. */
  chooserDue: boolean;
  /** Records what a chooser button means; the chooser then stops being due. */
  answerChooser: (a: ChooserAnswer) => Promise<void>;
}

export function usePlaceDataView(): PlaceDataViewHandle {
  const s = settings.value;
  const setView = (v: PlaceDataView) => saveSettings(placeViewPatch(v));
  return {
    view: placeViewOf(s),
    setView,
    chosen: placeViewChosen(s),
    chooserDue: chooserDue(s),
    answerChooser: (a) => setView(chooserAnswer(a)),
  };
}
