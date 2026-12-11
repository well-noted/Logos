//! What running a model's interface needs on any computer: the desktop app, the command line
//! and a model exported as a web page (`logos-web`) share it, so the same model file gives the
//! same model, and the same press of a button the same commands, in each.
//!
//! [`open`] reads a model file (`.nlogox`) into what the native engine builds a model from: the
//! interface's values and plots, the view's world, the shapes' names; [`sdm`] adds the System
//! Dynamics Modeler's procedures. [`commands`] has the commands a button runs and a slider,
//! switch, chooser or input box sets. [`observe`] reads a reporter without changing a run.
//! [`frames`] lays out the view's and the agents' frames as the app's window reads them.
//!
//! Nothing here touches the file system, threads or the clock, so it builds for a web page.

pub mod commands;
pub mod frames;
pub mod open;
pub mod sdm;

pub use commands::{for_agents, set_command, widget_value_of};
pub use open::{
    interface, link_shape_names, observe, patch_size, topology, turtle_shape_names, view_font_size,
};
