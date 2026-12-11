//! The data the 3D views and the Landscape tab read from a running model.
//!
//! Patch values (`landscape`), per-agent columns for the network view (`agentcols`), the lists of
//! the conversation view (`listcols`), view overlays (`overlay`) and the model's own gis vector
//! data (`gislayers`) all go to the page as bytes it reads without parsing text. `framepace`
//! paces those frames so a slow page is never flooded. The map under the landscape comes from a
//! background picture (`background`) and the optional MapLibre and basemap downloads
//! (`maplibre_pkg`, `basemap_pkg`). `runs` keeps the runs the user records for the 3D tab's player.

pub(crate) mod agentcols;
pub(crate) mod background;
pub(crate) mod basemap_pkg;
pub(crate) mod framepace;
pub(crate) mod gislayers;
pub(crate) mod landscape;
pub(crate) mod listcols;
pub(crate) mod maplibre_pkg;
pub(crate) mod overlay;
pub(crate) mod runs;
