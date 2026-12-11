//! The `llm-and-publishing` switch: what this build was compiled with, and the capabilities that
//! exist only under the Cargo feature `llm-and-publishing`. The programs build with it by default; a build
//! with `--no-default-features` leaves it off, and then none of these is in its table, its MCP tool
//! list or `logos serve`. `protocol/API.md` and the Python client describe the build with it on.

use schemars::JsonSchema;
use serde::Serialize;

use crate::read::NoParams;
use crate::{CallError, Capability, Category, Context, Entry};

/// The optional features compiled into this build, by name. Empty in a build without them.
pub fn build_features() -> Vec<&'static str> {
    let mut features = Vec::new();
    if cfg!(feature = "llm-and-publishing") {
        features.push("llm-and-publishing");
    }
    features
}

/// Every capability registered only under `llm-and-publishing`; each is added here behind the same `cfg`.
#[cfg(feature = "llm-and-publishing")]
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        crate::entry::<BuildFeatures>(),
        crate::entry::<crate::publish::Describe>(),
        crate::entry::<crate::publish::MakePackage>(),
    ]
}

#[cfg(not(feature = "llm-and-publishing"))]
pub(crate) fn entries() -> Vec<Entry> {
    Vec::new()
}

/// The names of the capabilities that exist only under `llm-and-publishing`, in either build.
pub fn gated_names() -> &'static [&'static str] {
    // The publish capabilities' names are written out: their module is compiled only with the feature.
    &[BuildFeatures::NAME, "publish.describe", "publish.package"]
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BuiltWith {
    /// The optional features compiled in, such as `llm-and-publishing`.
    pub features: Vec<String>,
}

/// A gated capability that shows the switch end to end (table, MCP, `logos serve`).
pub struct BuildFeatures;

impl Capability for BuildFeatures {
    const NAME: &'static str = "build.features";
    const DESCRIPTION: &'static str =
        "Lists the optional features this build of Logos was compiled with.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = NoParams;
    type Output = BuiltWith;

    fn call(_: &Context, _: NoParams) -> Result<BuiltWith, CallError> {
        Ok(BuiltWith {
            features: build_features().into_iter().map(String::from).collect(),
        })
    }
}
