//! The bridge protocol (`protocol/PROTOCOL.md`) answered by the native engine
//! (`logos-engine-native`), so the app, the capability layer and the command line run a model
//! with no NetLogo and no Java installed.
//!
//! [`start`] gives a [`Bridge`] whose server runs on threads in this process: the same client,
//! messages, notifications and binary frames as the Java bridge, so code that uses a `Bridge`
//! needs nothing else to run on the native engine. Each workspace is a model on a thread of its
//! own ([`workspace`]); [`server`] answers the engine's methods and hands each workspace its
//! requests.
//!
//! [`coverage`] is the Models Library sweep that measures which models the engine can run
//! (`docs/native-coverage.md`), and [`speed`] times them against NetLogo.

#[cfg(feature = "server")]
use logos_bridge_client::{Bridge, ClientError};

pub mod click_pulse;
pub mod color;
#[cfg(feature = "server")]
pub mod coverage;
#[cfg(feature = "server")]
pub mod equality;
pub mod flow_pause;
pub mod frames;
pub mod gif_out;
pub mod java2d;
pub mod journal;
#[cfg(feature = "server")]
pub mod label;
pub mod model_file;
#[cfg(feature = "server")]
pub mod outbox;
pub mod overlay_draw;
pub mod pace;
pub mod plot_sync;
pub mod recorder;
pub mod render;
#[cfg(feature = "server")]
pub mod server;
pub mod shapes;
#[cfg(feature = "server")]
pub mod sound;
#[cfg(feature = "server")]
pub mod speed;
pub mod stamp;
pub mod text;
#[cfg(feature = "server")]
pub mod video;
#[cfg(feature = "server")]
pub mod workspace;
pub mod world_hash;

/// Starts a native bridge in this process and performs the handshake.
#[cfg(feature = "server")]
pub fn start() -> Result<Bridge, ClientError> {
    Bridge::in_process("logos-native-bridge", server::serve)
}
