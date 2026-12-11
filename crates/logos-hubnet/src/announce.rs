//! The server's announcement, which lets the HubNet Clients on the network list the server
//! without its address being typed: every second, a UDP datagram to the multicast group
//! 228.5.8.80, port 5885, at most 63 hops, holding four strings as Java's `writeUTF` writes
//! them: NetLogo's version (a client lists only a server of its own version), the server's
//! name, the activity's name and the port. All of this is from NetLogo 7.0.4's documented
//! behavior and source (facts only, no code taken); NetLogo run headless doesn't announce its
//! server, so the announcement could not be recorded.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::java;
use crate::server::VERSION;

const GROUP: Ipv4Addr = Ipv4Addr::new(228, 5, 8, 80);
const PORT: u16 = 5885;
const EVERY: Duration = Duration::from_secs(1);
const HOPS: u32 = 63;

/// The announcement's bytes.
fn message(server: &str, activity: &str, port: u16) -> Vec<u8> {
    let mut out = Vec::new();
    for s in [VERSION, server, activity, &port.to_string()] {
        let data = java::modified_utf8(s);
        out.extend_from_slice(&(data.len().min(0xFFFF) as u16).to_be_bytes());
        out.extend_from_slice(&data[..data.len().min(0xFFFF)]);
    }
    out
}

/// The server's name: the computer's, which the clients list the server by.
pub fn server_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Logos".into())
}

/// Announces the server from `from` (the address it listens on) until `stopped` is set.
pub(crate) fn start(from: Ipv4Addr, activity: &str, port: u16, stopped: Arc<AtomicBool>) {
    let bytes = message(&server_name(), activity, port);
    let _ = thread::Builder::new()
        .name("hubnet-announcer".into())
        .spawn(move || {
            let Ok(socket) = UdpSocket::bind((from, 0)) else {
                return;
            };
            let _ = socket.set_multicast_ttl_v4(HOPS);
            while !stopped.load(Ordering::SeqCst) {
                // A network that takes no multicast loses the announcement, as NetLogo's.
                let _ = socket.send_to(&bytes, (GROUP, PORT));
                thread::sleep(EVERY);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_strings() {
        assert_eq!(
            message("lab", "Disease HubNet", 9173),
            [
                &[0, 13][..],
                b"NetLogo 7.0.4",
                &[0, 3],
                b"lab",
                &[0, 14],
                b"Disease HubNet",
                &[0, 4],
                b"9173"
            ]
            .concat()
        );
    }
}
