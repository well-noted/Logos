//! The server: it listens on HubNet's port, logs clients in, queues what they send for the
//! model, and sends them what the model sends and its view. Each connection has a thread
//! that reads the client's messages and one that writes what the server queued for it, so
//! that a client that reads slowly never holds up the model.
//!
//! What the server does when a client logs in, leaves or is kicked, and its messages' texts,
//! are NetLogo 7.0.4's (recorded, `crates/logos-native-bridge/tests/hubnet.rs`): a client is
//! refused for an empty name, a kind other than a computer or a name already taken; a client
//! that logs in gets the activity's interface, and every client then gets the whole view
//! again; a client that leaves, is kicked or is shut down leaves an exit message.

use std::collections::VecDeque;
use std::io::{self, BufReader, BufWriter, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::Duration;

use crate::interface::Interface;
use crate::java::{In, Out, Value};
use crate::messages::{self, FromClient, TextKind};
use crate::mirror::{Mirror, Perspective, Subject, WorldView};

/// NetLogo's HubNet port, which a server takes when it is free; otherwise the next free one.
pub const PORT: u16 = 9173;

/// The address a server listens on, unless `LOGOS_HUBNET_ADDRESS` names another (127.0.0.1
/// keeps the server to this computer): every network the computer is on, as NetLogo's.
const ADDRESS: &str = "0.0.0.0";

/// The NetLogo whose HubNet the server speaks, which it names to its clients.
pub const VERSION: &str = "NetLogo 7.0.4";

/// The kind of client the server takes: NetLogo's HubNet Client.
const COMPUTER: &str = "COMPUTER";

/// Told the server's port and its clients' names, in the order they logged in, when it starts
/// being told, each time a client logs in or leaves, and with no port once the server stops,
/// so that a host can show the clients without asking again and again. It is called with the
/// server's state held, so that what it is told comes in order: it must not call the server.
pub type Watch = Arc<dyn Fn(Option<u16>, &[String]) + Send + Sync>;

/// A message from a client, for the model to fetch.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The client entered the activity.
    Enter { source: String },
    /// The client left, was kicked, or the server shut down.
    Exit { source: String },
    /// A widget's value: a button pressed, a slider moved, the view clicked.
    Activity {
        source: String,
        tag: String,
        value: Value,
    },
}

impl Message {
    /// The name of the client the message came from.
    pub fn source(&self) -> &str {
        match self {
            Message::Enter { source } | Message::Exit { source } => source,
            Message::Activity { source, .. } => source,
        }
    }
}

/// A message for clients.
#[derive(Debug, Clone, PartialEq)]
pub enum ToClient {
    /// A value for a widget, by its tag.
    Widget { tag: String, value: Value },
    /// Text for the client's messages area.
    Text(String),
    /// Clears the client's messages area.
    ClearText,
    /// How the client's view looks at the world.
    Perspective(Perspective),
    /// What the client's view shows of a variable of some agents (each by number) instead of
    /// the world's values; `kind` names the kind of agent.
    Override {
        kind: Subject,
        variable: i32,
        values: Vec<(i64, Value)>,
    },
    /// The world's values of a variable of some agents again.
    ClearOverride {
        kind: Subject,
        variable: i32,
        agents: Vec<i64>,
    },
    /// The world's values of everything again.
    ClearOverrides,
}

/// A logged-in client.
struct Client {
    name: String,
    /// The connection's number, which tells a client that logs in again from the one before.
    connection: u64,
    /// The stream of Java objects to the client, which remembers what it has written.
    out: Out,
    /// To the thread that writes to the client; dropping it ends the connection.
    to_writer: mpsc::Sender<Vec<u8>>,
    stream: TcpStream,
}

impl Client {
    fn send(&mut self, message: impl FnOnce(&mut Out)) {
        message(&mut self.out);
        let _ = self.to_writer.send(self.out.take());
    }

    /// Sends a last message and ends the connection.
    fn close(mut self, reason: &str) {
        self.send(|o| messages::exit(o, reason));
        drop(self.to_writer);
        // The writer shuts the connection down once it has written everything.
    }
}

struct State {
    clients: Vec<Client>,
    messages: VecDeque<Message>,
    mirror: Mirror,
    /// The world as the model last gave it, which a client that logs in is sent.
    world: WorldView,
    next_connection: u64,
    watch: Option<Watch>,
}

impl State {
    /// Tells the watcher, if there is one, the port and the clients.
    fn tell(&self, port: Option<u16>) {
        if let Some(watch) = &self.watch {
            let names: Vec<String> = self.clients.iter().map(|c| c.name.clone()).collect();
            watch(port, &names);
        }
    }
}

struct Shared {
    interface: Interface,
    port: u16,
    state: Mutex<State>,
    stopped: Arc<AtomicBool>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A HubNet server for an activity.
pub struct Server {
    shared: Arc<Shared>,
    port: u16,
    /// Where a connection reaches the listener, which wakes it to see the server stopped.
    wake: SocketAddr,
    /// The listener's thread, until the server stops.
    listener: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// Starts a server for an activity with this interface, its view showing `world` until
    /// the model gives another, with these messages already waiting (those of a server
    /// before it). It takes HubNet's port when it is free, else the next free one.
    pub fn start(
        interface: Interface,
        world: WorldView,
        waiting: VecDeque<Message>,
    ) -> io::Result<Server> {
        let address = std::env::var("LOGOS_HUBNET_ADDRESS").unwrap_or_else(|_| ADDRESS.into());
        let address = address.as_str();
        let listener = (PORT..PORT.saturating_add(100))
            .find_map(|p| TcpListener::bind((address, p)).ok())
            .map_or_else(|| TcpListener::bind((address, 0)), Ok)?;
        let port = listener.local_addr()?.port();
        let mut wake = listener.local_addr()?;
        if wake.ip().is_unspecified() {
            wake.set_ip(Ipv4Addr::LOCALHOST.into());
        }
        let shared = Arc::new(Shared {
            interface,
            port,
            state: Mutex::new(State {
                clients: Vec::new(),
                messages: waiting,
                mirror: Mirror::default(),
                world,
                next_connection: 0,
                watch: None,
            }),
            stopped: Arc::new(AtomicBool::new(false)),
        });
        // The clients on the network hear of a server that they can reach.
        if let std::net::IpAddr::V4(from) = listener.local_addr()?.ip()
            && !from.is_loopback()
        {
            crate::announce::start(
                from,
                &shared.interface.activity,
                port,
                shared.stopped.clone(),
            );
        }
        let listening = shared.clone();
        let listener = thread::Builder::new()
            .name("hubnet-listener".into())
            .spawn(move || listen(listener, listening))?;
        Ok(Server {
            shared,
            port,
            wake,
            listener: Some(listener),
        })
    }

    /// Stops listening and lets the port go, then tells the clients the server is shutting
    /// down. Reports whether the server was still running.
    fn stop(&mut self) -> bool {
        let Some(listener) = self.listener.take() else {
            return false;
        };
        self.shared.stopped.store(true, Ordering::SeqCst);
        // Wakes the listener so that it sees the server stopped.
        if TcpStream::connect_timeout(&self.wake, Duration::from_secs(1)).is_ok() {
            let _ = listener.join();
        }
        true
    }

    /// The port the server listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Tells `watch` the port and the clients now, and again whenever they change (see
    /// [`Watch`]), until the server stops.
    pub fn watch(&self, watch: Watch) {
        let mut state = self.shared.lock();
        state.watch = Some(watch);
        state.tell(Some(self.port));
    }

    /// Whether a message is waiting.
    pub fn message_waiting(&self) -> bool {
        !self.shared.lock().messages.is_empty()
    }

    /// The next message, if one is waiting.
    pub fn next_message(&self) -> Option<Message> {
        self.shared.lock().messages.pop_front()
    }

    /// The logged-in clients' names, in the order they logged in.
    pub fn clients(&self) -> Vec<String> {
        self.shared
            .lock()
            .clients
            .iter()
            .map(|c| c.name.clone())
            .collect()
    }

    /// Whether the activity's client interface has a widget the server can send a value to
    /// with this tag.
    pub fn takes_tag(&self, tag: &str) -> bool {
        self.shared.interface.takes_tag(tag)
    }

    /// Sends a message to the client with this name, if one is logged in.
    pub fn send(&self, client: &str, message: &ToClient) {
        let mut state = self.shared.lock();
        if let Some(c) = state.clients.iter_mut().find(|c| c.name == client) {
            c.send(|o| write(o, message));
        }
    }

    /// Sends a message to every client.
    pub fn broadcast(&self, message: &ToClient) {
        let mut state = self.shared.lock();
        for c in &mut state.clients {
            c.send(|o| write(o, message));
        }
    }

    /// Ends the connection of the client with this name, telling it why, and leaves its exit
    /// message for the model.
    pub fn kick(&self, client: &str, reason: &str) {
        let mut state = self.shared.lock();
        if let Some(i) = state.clients.iter().position(|c| c.name == client) {
            let c = state.clients.remove(i);
            state.messages.push_back(Message::Exit {
                source: c.name.clone(),
            });
            c.close(reason);
            state.tell(Some(self.port));
        }
    }

    /// Ends every client's connection, as [`Server::kick`].
    pub fn kick_all(&self, reason: &str) {
        for name in self.clients() {
            self.kick(&name, reason);
        }
    }

    /// Drops the connection of the client with this name without a word, as NetLogo's
    /// connection breaks when it is given something it can't send.
    pub fn drop_client(&self, client: &str) {
        let mut state = self.shared.lock();
        if let Some(i) = state.clients.iter().position(|c| c.name == client) {
            let c = state.clients.remove(i);
            state.messages.push_back(Message::Exit {
                source: c.name.clone(),
            });
            let _ = c.stream.shutdown(Shutdown::Both);
            state.tell(Some(self.port));
        }
    }

    /// Sends the clients the view's changes since they were last sent it, and keeps the
    /// world for a client that logs in.
    pub fn update_view(&self, world: WorldView) {
        let mut state = self.shared.lock();
        let update = state.mirror.update(&world);
        state.world = world;
        if let Some(data) = update {
            for c in &mut state.clients {
                c.send(|o| messages::view_update(o, &data));
            }
        }
    }

    /// Stops the server: its clients are told it is shutting down and leave their exit
    /// messages. Reports the messages still waiting, for a server that follows it.
    pub fn shut_down(mut self) -> VecDeque<Message> {
        self.stop();
        let mut state = self.shared.lock();
        let clients = std::mem::take(&mut state.clients);
        for c in clients {
            state.messages.push_back(Message::Exit {
                source: c.name.clone(),
            });
            c.close("Shutting Down.");
        }
        state.tell(None);
        std::mem::take(&mut state.messages)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.stop() {
            let mut state = self.shared.lock();
            for c in std::mem::take(&mut state.clients) {
                c.close("Shutting Down.");
            }
            state.tell(None);
        }
    }
}

fn write(out: &mut Out, message: &ToClient) {
    match message {
        ToClient::Widget { tag, value } => messages::widget(out, tag, value),
        ToClient::Text(text) => messages::text(out, Some(text), TextKind::Text),
        ToClient::ClearText => messages::text(out, None, TextKind::Clear),
        ToClient::Perspective(p) => messages::perspective(out, &p.bytes()),
        ToClient::Override {
            kind,
            variable,
            values,
        } => messages::send_override(out, *kind, *variable, values),
        ToClient::ClearOverride {
            kind,
            variable,
            agents,
        } => messages::clear_override(out, *kind, *variable, agents),
        ToClient::ClearOverrides => messages::clear_overrides(out),
    }
}

fn listen(listener: TcpListener, shared: Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stopped.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        let _ = stream.set_nodelay(true);
        let serving = shared.clone();
        let _ = thread::Builder::new()
            .name("hubnet-client".into())
            .spawn(move || {
                let _ = serve(stream, serving);
            });
    }
}

/// Writes what the server queued for a client, then shuts the connection down.
fn writer(stream: TcpStream, from_server: mpsc::Receiver<Vec<u8>>) {
    let mut to_client = BufWriter::new(&stream);
    while let Ok(bytes) = from_server.recv() {
        if to_client.write_all(&bytes).is_err() {
            break;
        }
        // Writes what is queued together, then sends it.
        while let Ok(more) = from_server.try_recv() {
            if to_client.write_all(&more).is_err() {
                break;
            }
        }
        if to_client.flush().is_err() {
            break;
        }
    }
    let _ = to_client.flush();
    drop(to_client);
    let _ = stream.shutdown(Shutdown::Both);
}

/// Why a client that wants to log in can't.
fn refusal(state: &State, name: &str, kind: &str) -> Option<String> {
    if name.is_empty() {
        Some("Server received empty username.".into())
    } else if kind != COMPUTER {
        Some(format!(
            "The HubNet model you are connected to does not support your client type: {kind}"
        ))
    } else if state.clients.iter().any(|c| c.name == name) {
        Some(format!(
            "\"{name}\" is already taken by another user.\nPlease choose another name."
        ))
    } else {
        None
    }
}

/// A connection, from its log-in to its end. Each side speaks in turn: the server's stream
/// header (a client reads it before it says anything, as Java opens a stream of objects), the
/// client's version of NetLogo and the server's, the client's handshake and the server's.
fn serve(stream: TcpStream, shared: Arc<Shared>) -> io::Result<()> {
    let mut out = Out::new();
    let send = |out: &mut Out| -> io::Result<()> {
        let mut s = &stream;
        s.write_all(&out.take())?;
        s.flush()
    };
    send(&mut out)?;
    let mut from_client = In::new(BufReader::new(stream.try_clone()?))?;
    let _version = from_client.next()?;
    out.string(VERSION);
    send(&mut out)?;
    let FromClient::Handshake { name, kind } = messages::from_client(&from_client.next()?) else {
        return Ok(());
    };
    let connection = {
        let mut state = shared.lock();
        if shared.stopped.load(Ordering::SeqCst) {
            return Ok(());
        }
        if let Some(why) = refusal(&state, &name, &kind) {
            messages::login_failure(&mut out, &why);
            let mut s = &stream;
            let _ = s.write_all(&out.take());
            let _ = s.flush();
            let _ = stream.shutdown(Shutdown::Both);
            return Ok(());
        }
        shared.interface.write(&mut out);
        let (to_writer, from_server) = mpsc::channel();
        let writing = stream.try_clone()?;
        thread::Builder::new()
            .name("hubnet-writer".into())
            .spawn(move || writer(writing, from_server))?;
        let connection = state.next_connection;
        state.next_connection += 1;
        let mut client = Client {
            name: name.clone(),
            connection,
            out,
            to_writer,
            stream: stream.try_clone()?,
        };
        client.send(|_| {});
        state.clients.push(client);
        // Every client is sent the whole view again.
        let State {
            mirror,
            world,
            clients,
            ..
        } = &mut *state;
        let data = mirror.whole(world);
        for c in clients {
            c.send(|o| messages::view_update(o, &data));
        }
        state.tell(Some(shared.port));
        connection
    };
    loop {
        let message = match from_client.next() {
            Ok(item) => messages::from_client(&item),
            Err(_) => FromClient::Exit,
        };
        let mut state = shared.lock();
        // A client the server let go of already left its exit message.
        let Some(i) = state
            .clients
            .iter()
            .position(|c| c.connection == connection)
        else {
            return Ok(());
        };
        match message {
            FromClient::Enter => state.messages.push_back(Message::Enter {
                source: name.clone(),
            }),
            FromClient::Activity { tag, value } => state.messages.push_back(Message::Activity {
                source: name.clone(),
                tag,
                value,
            }),
            FromClient::Exit => {
                let c = state.clients.remove(i);
                state.messages.push_back(Message::Exit {
                    source: name.clone(),
                });
                drop(c.to_writer);
                state.tell(Some(shared.port));
                return Ok(());
            }
            FromClient::Handshake { .. } | FromClient::Other => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::{self, Item};

    fn log_in(port: u16, name: &str) -> (In<TcpStream>, TcpStream) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // As NetLogo's client: the server's header, then each side in turn.
        let mut read = In::new(stream.try_clone().unwrap()).unwrap();
        let mut out = Out::new();
        out.string(VERSION);
        stream.write_all(&out.take()).unwrap();
        assert_eq!(read.next().unwrap(), Item::Str(VERSION.into()));
        out.object(&java::HANDSHAKE_CLIENT);
        out.string("COMPUTER");
        out.string(name);
        stream.write_all(&out.take()).unwrap();
        (read, stream)
    }

    #[test]
    fn a_client_logs_in_and_gets_the_interface_and_the_view() {
        // SAFETY: read only by the server this test starts.
        unsafe { std::env::set_var("LOGOS_HUBNET_ADDRESS", "127.0.0.1") };
        let server =
            Server::start(Interface::new("Test"), WorldView::empty(), VecDeque::new()).unwrap();
        let told = Arc::new(Mutex::new(Vec::new()));
        let telling = told.clone();
        server.watch(Arc::new(move |port, clients: &[String]| {
            telling.lock().unwrap().push((port, clients.to_vec()));
        }));
        let (mut read, _stream) = log_in(server.port(), "ann");
        let handshake = read.next().unwrap();
        assert_eq!(handshake.class(), Some(java::HANDSHAKE_SERVER.name));
        assert_eq!(
            handshake.field("activityName"),
            Some(&Item::Str("Test".into()))
        );
        assert_eq!(read.next().unwrap().class(), Some(java::VIEW_UPDATE.name));
        assert_eq!(server.clients(), ["ann"]);
        // The same name again is refused.
        let (mut again, _s) = log_in(server.port(), "ann");
        let failure = again.next().unwrap();
        assert_eq!(failure.class(), Some(java::LOGIN_FAILURE.name));
        server.kick("ann", "Kicked out.");
        assert_eq!(
            read.next().unwrap().field("reason"),
            Some(&Item::Str("Kicked out.".into()))
        );
        assert_eq!(
            server.next_message(),
            Some(Message::Exit {
                source: "ann".into()
            })
        );
        // The watcher was told of the log-in and the kick, not of the refusal.
        let port = Some(server.port());
        server.shut_down();
        assert_eq!(
            *told.lock().unwrap(),
            [
                (port, vec![]),
                (port, vec!["ann".to_string()]),
                (port, vec![]),
                (None, vec![]),
            ]
        );
    }
}
