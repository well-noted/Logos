//! A HubNet server that NetLogo's HubNet Client logs in to: the activity's client interface
//! sent when a client logs in, the messages clients send queued for the model, the messages
//! the model sends, and the view mirrored to the clients. HubNet's messages are Java objects
//! in Java's serialization format ([`java`]); the view's changes travel inside them in a
//! format of their own ([`mirror`]). The server announces itself on the network
//! ([`announce`]), so that clients list it.

mod announce;
mod interface;
mod java;
mod messages;
mod mirror;
mod server;

pub use announce::server_name;
pub use interface::Interface;
pub use java::Value;
pub use mirror::{LinkView, Looking, PatchView, Perspective, Subject, TurtleView, WorldView};
pub use server::{Message, PORT, Server, ToClient, VERSION, Watch};
