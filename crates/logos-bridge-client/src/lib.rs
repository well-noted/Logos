//! Starts the Logos JVM bridge as a child process and talks to it over stdin/stdout using the
//! protocol in `protocol/PROTOCOL.md`.
//!
//! ```no_run
//! use logos_bridge_client::{Bridge, BridgeConfig};
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
//! let config = BridgeConfig::new(home, "7.0.4", "bridge/build/libs/logos-bridge-0.0.0.jar".into());
//! let bridge = Bridge::spawn(&config)?;
//! let ws = bridge.open("corpus/own/aa4-combined/AA4-Combined.nlogox")?.workspace;
//! bridge.command(ws, "set run-seed 1 setup")?;
//! let values = bridge.observe(ws, &["count households"])?;
//! bridge.shutdown()?;
//! # Ok(()) }
//! ```

mod client;
mod config;

pub use client::{Bridge, ClientError, HubNetServer, Notification};
pub use config::{
    BRIDGE_JAR_ENV, BridgeConfig, BridgeJarNotFound, EnvValue, JAVA_ENV, NETLOGO_HOME_ENV,
    NO_NETLOGO_ENV, app_dir, bridge_jar_near, bundled_java, find_bridge_jar, find_netlogo_home,
    known_install_dirs, locate_bridge_jar, netlogo_hidden, netlogo_jar, resource_dirs_near,
    search_bridge_jar,
};
pub use logos_protocol as protocol;
