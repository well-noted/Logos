// Which data panel a user sees for a real place: By era (the year slider, `eras`) or By source (the
// list of datasets, `sources`). The choice is the setting `placeDataView` in settings.json, written
// through the ordinary settings mechanism (saveSettings). Unset means the default, By era.
// Pure, so the tests can run it without the app's state.

export type PlaceDataView = "eras" | "sources";

/** The view everybody starts with. */
export const PLACE_VIEW_DEFAULT: PlaceDataView = "eras";

/** The settings key. */
export const PLACE_VIEW_KEY = "placeDataView";

/** The build feature that turns real places on; the toggle shows only with it (as placeAvailable does). */
export const PLACE_VIEW_FEATURE = "model-new-from-place";

export const isPlaceView = (v: unknown): v is PlaceDataView => v === "eras" || v === "sources";

type HasView = { placeDataView?: unknown } & Record<string, unknown>;

/** The view in use: the stored choice, or By era when none is stored (or the value is not one of the two). */
export const placeViewOf = (s: HasView): PlaceDataView => (isPlaceView(s.placeDataView) ? s.placeDataView : PLACE_VIEW_DEFAULT);

/** Whether the user (or the setup wizard, or the chooser) has recorded a choice. */
export const placeViewChosen = (s: HasView): boolean => isPlaceView(s.placeDataView);

/** The one-time chooser is due until a choice is recorded. Every button on it records one (Not now
 * records By era), so once answered it never returns. Finishing setup also records a choice. */
export const chooserDue = (s: HasView): boolean => !placeViewChosen(s);

/** What a button on the chooser records. */
export type ChooserAnswer = "era" | "source" | "not-now";
export const chooserAnswer = (a: ChooserAnswer): PlaceDataView => (a === "source" ? "sources" : "eras");

/** The patch for saveSettings. */
export const placeViewPatch = (v: PlaceDataView): { placeDataView: PlaceDataView } => ({ placeDataView: v });
