//! HubNet's primitives: the model runs a HubNet server of Logos's own
//! ([`logos_hubnet`]) that NetLogo's HubNet Client logs in to, as `hubnet-reset` starts
//! NetLogo's; the host gives it the activity's client interface
//! ([`crate::Model::set_hubnet_interface`]). What each primitive sends, when it fails and in
//! what words are NetLogo 7.0.4's (recorded, `crates/logos-native-bridge/tests/hubnet.rs`).
//! The clients' views are sent the world's changes on `display`, as NetLogo run headless sends
//! them, and whenever the host draws its own view ([`crate::Model::hubnet_view_update`]), as
//! NetLogo's window sends them when it draws.

use std::sync::Arc;
use std::time::Duration;

use crate::platform::Instant;

use logos_hubnet::{
    Interface, LinkView, Looking, Message, PatchView, Perspective, Server, Subject, ToClient,
    TurtleView, Value as HubValue, Watch, WorldView,
};

use crate::code::Node;
use crate::eval::{
    DrawingExporterBox, Env, Error, Exec, Flow, Machine, Perspective as View, Result, reporter,
};
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, PatchId, Value};
use crate::world::{LinkVar, PatchVar, TurtleVar, World};

use super::Prim;

/// A HubNet primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubNetOp {
    Reset,
    MessageWaiting,
    FetchMessage,
    Message,
    MessageSource,
    MessageTag,
    EnterMessage,
    ExitMessage,
    ClientsList,
    Send,
    Broadcast,
    SendMessage,
    BroadcastMessage,
    SendClearOutput,
    BroadcastClearOutput,
    KickClient,
    KickAllClients,
    SendWatch,
    SendFollow,
    ResetPerspective,
    SendOverride,
    ClearOverride,
    ClearOverrides,
    MakePlotNarrowcast,
    ClearPlot,
    Plot,
}

const NAMES: &[(&str, HubNetOp)] = &[
    ("hubnet-reset", HubNetOp::Reset),
    ("hubnet-message-waiting?", HubNetOp::MessageWaiting),
    ("hubnet-fetch-message", HubNetOp::FetchMessage),
    ("hubnet-message", HubNetOp::Message),
    ("hubnet-message-source", HubNetOp::MessageSource),
    ("hubnet-message-tag", HubNetOp::MessageTag),
    ("hubnet-enter-message?", HubNetOp::EnterMessage),
    ("hubnet-exit-message?", HubNetOp::ExitMessage),
    ("hubnet-clients-list", HubNetOp::ClientsList),
    ("hubnet-send", HubNetOp::Send),
    ("hubnet-broadcast", HubNetOp::Broadcast),
    ("hubnet-send-message", HubNetOp::SendMessage),
    ("hubnet-broadcast-message", HubNetOp::BroadcastMessage),
    ("hubnet-send-clear-output", HubNetOp::SendClearOutput),
    (
        "hubnet-broadcast-clear-output",
        HubNetOp::BroadcastClearOutput,
    ),
    ("hubnet-kick-client", HubNetOp::KickClient),
    ("hubnet-kick-all-clients", HubNetOp::KickAllClients),
    ("hubnet-send-watch", HubNetOp::SendWatch),
    ("hubnet-send-follow", HubNetOp::SendFollow),
    ("hubnet-reset-perspective", HubNetOp::ResetPerspective),
    ("hubnet-send-override", HubNetOp::SendOverride),
    ("hubnet-clear-override", HubNetOp::ClearOverride),
    ("hubnet-clear-overrides", HubNetOp::ClearOverrides),
    (
        "__hubnet-make-plot-narrowcast",
        HubNetOp::MakePlotNarrowcast,
    ),
    ("__hubnet-clear-plot", HubNetOp::ClearPlot),
    ("__hubnet-plot", HubNetOp::Plot),
];

impl HubNetOp {
    /// The HubNet primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<HubNetOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// The variables of each kind of agent a client's view can be told to show otherwise, by
/// their numbers in HubNet's override messages (those NetLogo 7.0.4 uses). A
/// label is sent as the text the view shows.
const TURTLE_OVERRIDES: &[&str] = &[
    "COLOR",
    "LABEL",
    "LABEL-COLOR",
    "LINE-THICKNESS",
    "HIDDEN?",
    "HEADING",
    "SHAPE",
    "SIZE",
];
const PATCH_OVERRIDES: &[&str] = &["PCOLOR", "PLABEL", "PLABEL-COLOR"];
const LINK_OVERRIDES: &[&str] = &[
    "COLOR",
    "LABEL",
    "LABEL-COLOR",
    "LINE-THICKNESS",
    "HIDDEN?",
    "SHAPE",
];

/// How long the drawing sent to a client that logs in may lag the model's: making it a PNG
/// each time something is drawn would slow a model that draws.
const DRAWING_LAG: Duration = Duration::from_secs(2);

/// What a client kicked from the Control Center, or by `hubnet-kick-all-clients`, is told.
const KICKED: &str = "Kicked from Control Center.";

/// The model's HubNet: the client interface the host gave, the server once `hubnet-reset`
/// started it, the message fetched last, and the drawing as last made for the clients.
pub(crate) struct HubNet {
    interface: Interface,
    font_size: i32,
    server: Option<Server>,
    /// The host's watcher, which each server `hubnet-reset` starts tells of its clients.
    watch: Option<Watch>,
    current: Option<Message>,
    drawing: Option<Arc<[u8]>>,
    /// The world's drawing changes when the drawing was last made, and when.
    drawn: Option<(u64, Instant)>,
    /// The world's size when the view was last sent, which tells a world of a new size.
    size: Option<(i32, i32, i32, i32)>,
}

impl std::fmt::Debug for HubNet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HubNet")
            .field("activity", &self.interface.activity)
            .field("port", &self.server.as_ref().map(Server::port))
            .finish()
    }
}

impl HubNet {
    pub(crate) fn new(interface: Interface, font_size: i32) -> HubNet {
        HubNet {
            interface,
            font_size,
            server: None,
            watch: None,
            current: None,
            drawing: None,
            drawn: None,
            size: None,
        }
    }

    pub(crate) fn set_interface(&mut self, interface: Interface, font_size: i32) {
        self.interface = interface;
        self.font_size = font_size;
    }

    pub(crate) fn port(&self) -> Option<u16> {
        self.server.as_ref().map(Server::port)
    }

    pub(crate) fn set_watch(&mut self, watch: Watch) {
        if let Some(server) = &self.server {
            server.watch(watch.clone());
        }
        self.watch = Some(watch);
    }

    /// Kicks a client from the host's Control Center; false when no client of that name is
    /// logged in.
    pub(crate) fn kick(&self, client: &str) -> bool {
        let Some(server) = &self.server else {
            return false;
        };
        if !server.clients().iter().any(|c| c == client) {
            return false;
        }
        server.kick(client, KICKED);
        true
    }

    pub(crate) fn clients(&self) -> Vec<String> {
        self.server
            .as_ref()
            .map(Server::clients)
            .unwrap_or_default()
    }

    /// The world as the clients' views show it. The drawing is made again when it changed,
    /// at most every [`DRAWING_LAG`], or at once for a world of a new size.
    fn view(
        &mut self,
        world: &World,
        perspective: View,
        exporter: Option<&mut DrawingExporterBox>,
    ) -> WorldView {
        let t = world.topology();
        let size = (t.min_pxcor, t.min_pycor, t.max_pxcor, t.max_pycor);
        let resized = self.size.is_some_and(|s| s != size);
        self.size = Some(size);
        let changes = world.drawing_changes();
        let due = match self.drawn {
            None => changes > 0,
            Some((at, when)) => at != changes && (resized || when.elapsed() >= DRAWING_LAG),
        };
        if due && let Some(exporter) = exporter {
            self.drawing = (exporter.0)(world).and_then(|(w, h, rgba)| png(w, h, &rgba));
            self.drawn = Some((changes, Instant::now()));
        }
        world_view(world, perspective, self.font_size, self.drawing.clone())
    }

    /// Sends the clients' views the world's changes, when a server runs.
    pub(crate) fn update_view(
        &mut self,
        world: &World,
        perspective: View,
        exporter: Option<&mut DrawingExporterBox>,
    ) {
        if self.server.is_none() {
            return;
        }
        let view = self.view(world, perspective, exporter);
        if let Some(server) = &self.server {
            server.update_view(view);
        }
    }
}

/// A drawing's pixels (RGBA, not premultiplied) as a PNG.
fn png(width: u32, height: u32, rgba: &[u8]) -> Option<Arc<[u8]>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(bytes.into())
}

/// A NetLogo color (a number, or a list of red, green, blue and maybe alpha) as Java's ARGB.
fn argb(v: &Value) -> i32 {
    let [r, g, b, a] = match v {
        Value::Number(n) => {
            let [r, g, b] = crate::color::rgb(*n);
            [r, g, b, 255]
        }
        Value::List(items) => {
            let part = |i: usize, default: u8| match items.get(i) {
                Some(Value::Number(n)) => n.clamp(0.0, 255.0) as u8,
                _ => default,
            };
            [part(0, 0), part(1, 0), part(2, 0), part(3, 255)]
        }
        _ => [0, 0, 0, 255],
    };
    i32::from_be_bytes([a, r, g, b])
}

fn number(v: std::result::Result<Value, crate::world::WorldError>) -> f64 {
    match v {
        Ok(Value::Number(n)) => n,
        _ => 0.0,
    }
}

/// A breed's number in the view: its place among the model's breeds of its kind, from 0;
/// `turtles` and `links` are 0 as well (NetLogo 7.0.4's views, recorded).
fn breed_number(world: &World, breed: Option<BreedId>) -> i32 {
    let Some(breed) = breed else { return 0 };
    let breeds = &world.layout().breeds;
    let Some(this) = breeds.get(usize::from(breed.0)) else {
        return 0;
    };
    if breed == BreedId::TURTLES || breed == BreedId::LINKS {
        return 0;
    }
    breeds[2..usize::from(breed.0)]
        .iter()
        .filter(|b| b.is_link == this.is_link)
        .count() as i32
}

/// A label as the view shows it.
fn label(world: &World, v: &Value) -> String {
    crate::dump::dump(world, v, false)
}

/// An agent as HubNet's messages name it.
fn subject(world: &World, agent: Agent) -> Subject {
    match agent {
        Agent::Observer => Subject::Observer,
        Agent::Turtle(w) => Subject::Turtle(w.0 as i64),
        Agent::Patch(p) => Subject::Patch(i64::from(p.0)),
        Agent::Link(k) => Subject::Link(world.link_id(k).unwrap_or(0) as i64),
    }
}

/// The world as the clients' views show it.
fn world_view(
    world: &World,
    perspective: View,
    font_size: i32,
    drawing: Option<Arc<[u8]>>,
) -> WorldView {
    let t = world.topology();
    let patches = (0..world.patch_count())
        .map(|i| {
            let id = PatchId(i as u32);
            let (pxcor, pycor) = t.patch_coords(id);
            PatchView {
                id: i as i64,
                pxcor,
                pycor,
                color: argb(&world.get_patch(id, PatchVar::Pcolor)),
                label: label(world, &world.get_patch(id, PatchVar::Plabel)),
                label_color: argb(&world.get_patch(id, PatchVar::PlabelColor)),
            }
        })
        .collect();
    let mut turtles = Vec::new();
    let mut links = Vec::new();
    for agent in world.members(&AgentSet::Turtles) {
        let Agent::Turtle(who) = agent else { continue };
        let get = |var| world.get_turtle(who, var);
        turtles.push(TurtleView {
            who: who.0 as i64,
            xcor: number(get(TurtleVar::Xcor)),
            ycor: number(get(TurtleVar::Ycor)),
            shape: match get(TurtleVar::Shape) {
                Ok(Value::String(s)) => s.to_string(),
                _ => String::new(),
            },
            color: argb(&get(TurtleVar::Color).unwrap_or(Value::ZERO)),
            heading: number(get(TurtleVar::Heading)),
            size: number(get(TurtleVar::Size)),
            hidden: matches!(get(TurtleVar::Hidden), Ok(Value::Boolean(true))),
            label: label(world, &get(TurtleVar::Label).unwrap_or(Value::ZERO)),
            label_color: argb(&get(TurtleVar::LabelColor).unwrap_or(Value::ZERO)),
            breed: breed_number(world, world.turtle_breed(who)),
            // The engine draws no shape's lines, so it keeps no thickness for them
            // (`__set-line-thickness`).
            line_thickness: 0.0,
        });
    }
    for agent in world.members(&AgentSet::Links) {
        let Agent::Link(key) = agent else { continue };
        if let Some(l) = link_view(world, key) {
            links.push(l);
        }
    }
    WorldView {
        min_pxcor: t.min_pxcor,
        min_pycor: t.min_pycor,
        max_pxcor: t.max_pxcor,
        max_pycor: t.max_pycor,
        font_size,
        wrap_x: t.wrap_x,
        wrap_y: t.wrap_y,
        looking: match perspective {
            View::Observe => (Subject::Observer, Looking::Observe),
            View::Watch(a) => (subject(world, a), Looking::Watch),
            View::Follow(a) => (subject(world, a), Looking::Follow),
            View::Ride(a) => (subject(world, a), Looking::Ride),
        },
        patches,
        turtles,
        links,
        drawing,
    }
}

/// The second end's coordinate as seen from the first: in a world that wraps, a world's size
/// away when that is nearer (at exactly half the size, the place itself).
fn seen_from(from: f64, to: f64, size: i32, wraps: bool) -> f64 {
    if !wraps {
        return to;
    }
    let size = f64::from(size);
    let other = if from > to { to + size } else { to - size };
    if (other - from).abs() < (to - from).abs() {
        other
    } else {
        to
    }
}

fn link_view(world: &World, key: LinkKey) -> Option<LinkView> {
    let get = |var| world.get_link(key, var);
    let (x1, y1) = world.turtle_xy(key.end1)?;
    let (tx, ty) = world.turtle_xy(key.end2)?;
    let t = world.topology();
    let x2 = seen_from(x1, tx, t.max_pxcor - t.min_pxcor + 1, t.wrap_x);
    let y2 = seen_from(y1, ty, t.max_pycor - t.min_pycor + 1, t.wrap_y);
    let (dx, dy) = t.towards_offsets((x1, y1), (tx, ty));
    let directed = world.link_directed(key);
    Some(LinkView {
        id: world.link_id(key)? as i64,
        end1: key.end1.0 as i64,
        end2: key.end2.0 as i64,
        x1,
        y1,
        x2,
        y2,
        shape: match get(LinkVar::Shape) {
            Ok(Value::String(s)) => s.to_string(),
            _ => String::new(),
        },
        color: argb(&get(LinkVar::Color).unwrap_or(Value::ZERO)),
        hidden: matches!(get(LinkVar::Hidden), Ok(Value::Boolean(true))),
        label: label(world, &get(LinkVar::Label).unwrap_or(Value::ZERO)),
        label_color: argb(&get(LinkVar::LabelColor).unwrap_or(Value::ZERO)),
        thickness: number(get(LinkVar::Thickness)),
        destination_size: if directed {
            number(world.get_turtle(key.end2, TurtleVar::Size))
        } else {
            1.0
        },
        heading: super::turtles::towards_heading(dx, dy).unwrap_or(0.0),
        size: t.distance((x1, y1), (tx, ty)),
        breed: breed_number(world, Some(key.breed)),
        directed,
    })
}

/// What a value is on the network: a number, a string, a boolean, a list of them or
/// `nobody`. An agent or agentset can't be sent (an error); nor can an anonymous procedure,
/// which breaks the connection that tries (`None`), as NetLogo's does.
enum Sendable {
    Value(HubValue),
    Breaks,
    Refused(&'static str),
}

fn sendable(world: &World, v: &Value) -> Sendable {
    match v {
        Value::Number(n) => Sendable::Value(HubValue::Number(*n)),
        Value::String(s) => Sendable::Value(HubValue::String(s.to_string())),
        Value::Boolean(b) => Sendable::Value(HubValue::Boolean(*b)),
        Value::Nobody => Sendable::Value(HubValue::Nobody),
        Value::Turtle(w) if !world.turtle_alive(*w) => Sendable::Value(HubValue::Nobody),
        Value::Link(k) if !world.link_alive(*k) => Sendable::Value(HubValue::Nobody),
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                match sendable(world, item) {
                    Sendable::Value(v) => out.push(v),
                    _ => return Sendable::Refused("list"),
                }
            }
            Sendable::Value(HubValue::List(out))
        }
        Value::Anonymous(_) => Sendable::Breaks,
        other => Sendable::Refused(other.type_name()),
    }
}

/// A message's value as the model's.
fn model_value(v: &HubValue) -> Value {
    match v {
        HubValue::Number(n) => Value::Number(*n),
        HubValue::String(s) => Value::String(s.as_str().into()),
        HubValue::Boolean(b) => Value::Boolean(*b),
        HubValue::List(items) => Value::list(items.iter().map(model_value).collect()),
        HubValue::Nobody | HubValue::Nothing => Value::Nobody,
    }
}

fn not_logged_in() -> Error {
    Error::runtime("Not logged in.  Please use the hubnet-reset command.")
}

fn not_fetched() -> Error {
    Error::runtime(
        "The data has not been fetched.  Always fetch the data with HUBNET-FETCH-MESSAGE before \
         you try to access the data with HUBNET-MESSAGE or HUBNET-MESSAGE-SOURCE or \
         HUBNET-MESSAGE-TAG",
    )
}

impl Machine<'_> {
    fn hubnet(&mut self) -> &mut HubNet {
        self.io
            .hubnet
            .get_or_insert_with(|| Box::new(HubNet::new(Interface::new("Untitled"), 10)))
    }

    fn server(&self) -> Result<&Server> {
        self.io
            .hubnet
            .as_ref()
            .and_then(|h| h.server.as_ref())
            .ok_or_else(not_logged_in)
    }

    /// Sends the clients' views the world's changes, when a server runs (`display`).
    pub(crate) fn hubnet_display(&mut self) {
        let crate::eval::Io {
            hubnet,
            drawing_exporter,
            perspective,
            ..
        } = &mut *self.io;
        if let Some(h) = hubnet {
            h.update_view(self.world, *perspective, drawing_exporter.as_mut());
        }
    }

    /// The clients a primitive sends to: a name, or a list of names.
    fn client_names(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Vec<String>> {
        match self.arg(args, i, env)? {
            Value::String(s) => Ok(vec![s.to_string()]),
            Value::List(items) => items
                .iter()
                .map(|item| match item {
                    Value::String(s) => Ok(s.to_string()),
                    other => Err(Error::runtime(format!(
                        "HUBNET-SEND expected a string or list of strings as the first input, but \
                         one item is {} instead",
                        crate::dump::describe(self.world, other)
                    ))),
                })
                .collect(),
            other => Err(self.type_error(prim, "a string or list", &other)),
        }
    }

    /// A widget's value for the clients, or the error of one that can't be sent.
    fn widget_value(&self, prim: Prim, v: &Value) -> Result<Option<HubValue>> {
        match sendable(self.world, v) {
            Sendable::Value(v) => Ok(Some(v)),
            Sendable::Breaks => Ok(None),
            Sendable::Refused(kind) => {
                // An agent as Java prints it: "turtle 0", without `print`'s parentheses.
                let text = crate::dump::dump(self.world, v, false);
                let text = match v {
                    Value::Turtle(_) | Value::Patch(_) | Value::Link(_) => text
                        .strip_prefix('(')
                        .and_then(|t| t.strip_suffix(')'))
                        .map(str::to_string)
                        .unwrap_or(text),
                    _ => text,
                };
                Err(Error::runtime(format!(
                    "{} is unable to send the message {text} of type {kind} because it could not \
                     be transmitted over the network",
                    prim.name()
                )))
            }
        }
    }

    /// The agents of a primitive's input, of one kind, by their numbers in HubNet's
    /// messages, with the kind.
    fn override_agents(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<(Subject, Vec<Agent>)> {
        let v = self.arg(args, i, env)?;
        let (kind, agents) = match &v {
            Value::AgentSet(set) => (set.kind(), self.world.members(set)),
            other => {
                let a = self.single_agent(prim, other)?;
                let kind = match a {
                    Agent::Patch(_) => AgentKind::Patches,
                    Agent::Link(_) => AgentKind::Links,
                    _ => AgentKind::Turtles,
                };
                (kind, vec![a])
            }
        };
        let kind = match kind {
            AgentKind::Patches => Subject::Patch(0),
            AgentKind::Links => Subject::Link(0),
            _ => Subject::Turtle(0),
        };
        Ok((kind, agents))
    }

    /// A variable's number among those a client's view can be told to show otherwise.
    fn override_variable(
        &mut self,
        prim: Prim,
        kind: Subject,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<i32> {
        let name = self.string_arg(prim, args, i, env)?;
        let names = match kind {
            Subject::Patch(_) => PATCH_OVERRIDES,
            Subject::Link(_) => LINK_OVERRIDES,
            _ => TURTLE_OVERRIDES,
        };
        names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(&name))
            .map(|i| i as i32)
            .ok_or_else(|| Error::runtime(format!("you cannot override {name}")))
    }

    fn agent_number(&self, a: Agent) -> i64 {
        match subject(self.world, a) {
            Subject::Observer => 0,
            Subject::Turtle(n) | Subject::Patch(n) | Subject::Link(n) => n,
        }
    }

    pub(super) fn exec_hubnet(&mut self, op: HubNetOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::HubNet(op);
        match op {
            HubNetOp::Reset => {
                let crate::eval::Io {
                    hubnet,
                    drawing_exporter,
                    perspective,
                    ..
                } = &mut *self.io;
                let hub = hubnet
                    .get_or_insert_with(|| Box::new(HubNet::new(Interface::new("Untitled"), 10)));
                let waiting = hub.server.take().map(Server::shut_down).unwrap_or_default();
                hub.size = None;
                let view = hub.view(self.world, *perspective, drawing_exporter.as_mut());
                let server = Server::start(hub.interface.clone(), view, waiting).map_err(|e| {
                    Error::runtime(format!("The HubNet server could not start: {e}"))
                })?;
                if let Some(watch) = &hub.watch {
                    server.watch(watch.clone());
                }
                hub.server = Some(server);
            }
            HubNetOp::FetchMessage => {
                let next = self.server()?.next_message();
                match next {
                    Some(m) => self.hubnet().current = Some(m),
                    None => {
                        return Err(Error::runtime(
                            "There is no data waiting.  Always check for data using \
                             HUBNET-MESSAGE-WAITING? before fetching data with \
                             HUBNET-FETCH-MESSAGE.",
                        ));
                    }
                }
            }
            HubNetOp::Send => {
                let clients = self.client_names(prim, args, 0, env)?;
                let tag = self.string_arg(prim, args, 1, env)?;
                let value = self.arg(args, 2, env)?;
                let server = self.server()?;
                if !server.takes_tag(&tag) {
                    return Err(Error::runtime(format!(
                        "{tag} is not a valid tag on the client."
                    )));
                }
                let value = self.widget_value(prim, &value)?;
                let server = self.server()?;
                for c in &clients {
                    match &value {
                        Some(v) => server.send(
                            c,
                            &ToClient::Widget {
                                tag: tag.to_string(),
                                value: v.clone(),
                            },
                        ),
                        None => server.drop_client(c),
                    }
                }
            }
            HubNetOp::Broadcast => {
                let tag = self.string_arg(prim, args, 0, env)?;
                let value = self.arg(args, 1, env)?;
                let Ok(server) = self.server() else {
                    return Ok(Flow::Next);
                };
                if !server.takes_tag(&tag) {
                    return Err(Error::runtime(format!(
                        "{tag} is not a valid tag on the client."
                    )));
                }
                let value = self.widget_value(prim, &value)?;
                let server = self.server()?;
                match value {
                    Some(value) => server.broadcast(&ToClient::Widget {
                        tag: tag.to_string(),
                        value,
                    }),
                    None => {
                        for c in server.clients() {
                            server.drop_client(&c);
                        }
                    }
                }
            }
            HubNetOp::SendMessage => {
                let clients = self.client_names(prim, args, 0, env)?;
                let value = self.arg(args, 1, env)?;
                let text = format!("{}\n", crate::dump::dump(self.world, &value, false));
                let server = self.server()?;
                for c in &clients {
                    server.send(c, &ToClient::Text(text.clone()));
                }
            }
            HubNetOp::BroadcastMessage => {
                let value = self.arg(args, 0, env)?;
                let text = crate::dump::dump(self.world, &value, false);
                if let Ok(server) = self.server() {
                    server.broadcast(&ToClient::Text(text));
                }
            }
            HubNetOp::SendClearOutput => {
                let clients = self.client_names(prim, args, 0, env)?;
                let server = self.server()?;
                for c in &clients {
                    server.send(c, &ToClient::ClearText);
                }
            }
            HubNetOp::BroadcastClearOutput => {
                if let Ok(server) = self.server() {
                    server.broadcast(&ToClient::ClearText);
                }
            }
            HubNetOp::KickClient => {
                let name = self.string_arg(prim, args, 0, env)?;
                self.server()?.kick(&name, "Kicked out.");
            }
            HubNetOp::KickAllClients => {
                self.server()?.kick_all(KICKED);
            }
            HubNetOp::SendWatch | HubNetOp::SendFollow => {
                let client = self.string_arg(prim, args, 0, env)?;
                let v = self.arg(args, 1, env)?;
                let agent = self.single_agent(prim, &v)?;
                let radius = if op == HubNetOp::SendFollow {
                    self.number_arg(prim, args, 2, env)?
                } else {
                    spotlight(self.world)
                };
                let perspective = Perspective {
                    subject: subject(self.world, agent),
                    looking: if op == HubNetOp::SendFollow {
                        Looking::Follow
                    } else {
                        Looking::Watch
                    },
                    radius,
                    servers: false,
                };
                self.server()?
                    .send(&client, &ToClient::Perspective(perspective));
            }
            HubNetOp::ResetPerspective => {
                let client = self.string_arg(prim, args, 0, env)?;
                let perspective = Perspective {
                    subject: Subject::Observer,
                    looking: Looking::Observe,
                    radius: spotlight(self.world),
                    servers: true,
                };
                self.server()?
                    .send(&client, &ToClient::Perspective(perspective));
            }
            HubNetOp::SendOverride => {
                let client = self.string_arg(prim, args, 0, env)?;
                let (kind, agents) = self.override_agents(prim, args, 1, env)?;
                let variable = self.override_variable(prim, kind, args, 2, env)?;
                self.server()?;
                let what = reporter(args, 3)?;
                let mut values = Vec::with_capacity(agents.len());
                for a in agents {
                    let v = self.eval_as(a, what, env)?;
                    let v = if variable == 1 {
                        HubValue::String(label(self.world, &v))
                    } else {
                        match sendable(self.world, &v) {
                            Sendable::Value(v) => v,
                            _ => {
                                return Err(Error::runtime(format!(
                                    "{} is unable to send the message {} of type {} because \
                                     it could not be transmitted over the network",
                                    prim.name(),
                                    crate::dump::dump(self.world, &v, false),
                                    v.type_name()
                                )));
                            }
                        }
                    };
                    values.push((self.agent_number(a), v));
                }
                self.server()?.send(
                    &client,
                    &ToClient::Override {
                        kind,
                        variable,
                        values,
                    },
                );
            }
            HubNetOp::ClearOverride => {
                let client = self.string_arg(prim, args, 0, env)?;
                let (kind, agents) = self.override_agents(prim, args, 1, env)?;
                let variable = self.override_variable(prim, kind, args, 2, env)?;
                let agents = agents.into_iter().map(|a| self.agent_number(a)).collect();
                self.server()?.send(
                    &client,
                    &ToClient::ClearOverride {
                        kind,
                        variable,
                        agents,
                    },
                );
            }
            HubNetOp::ClearOverrides => {
                let client = self.string_arg(prim, args, 0, env)?;
                self.server()?.send(&client, &ToClient::ClearOverrides);
            }
            // The plots of Oil Cartel HubNet, one for each client. The model side is here
            // (the arguments are read, so a wrong kind of input is an error as in NetLogo); the
            // points are not sent to the client's plot, so a HubNet Client's plot stays
            // empty (docs/native-coverage.md, Oil Cartel HubNet).
            HubNetOp::MakePlotNarrowcast | HubNetOp::ClearPlot => {
                self.string_arg(prim, args, 0, env)?;
            }
            HubNetOp::Plot => {
                self.string_arg(prim, args, 0, env)?;
                self.number_arg(prim, args, 1, env)?;
            }
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    prim.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_hubnet(&mut self, op: HubNetOp, _args: &[Node], _env: Env) -> Result<Value> {
        let current = || -> Result<&Message> {
            self.io
                .hubnet
                .as_ref()
                .and_then(|h| h.current.as_ref())
                .ok_or_else(not_fetched)
        };
        // The message's tag or value, which an enter or exit message doesn't have.
        let activity = |name: &str| -> Result<(String, HubValue)> {
            match current()? {
                Message::Activity { tag, value, .. } => Ok((tag.clone(), value.clone())),
                Message::Enter { .. } => Err(Error::runtime(format!(
                    "{name} cannot be used on an enter message. Use hubnet-enter-message? instead."
                ))),
                Message::Exit { .. } => Err(Error::runtime(format!(
                    "{name} cannot be used on an exit message. Use hubnet-exit-message? instead."
                ))),
            }
        };
        Ok(match op {
            HubNetOp::MessageWaiting => Value::Boolean(
                self.io
                    .hubnet
                    .as_ref()
                    .and_then(|h| h.server.as_ref())
                    .is_some_and(Server::message_waiting),
            ),
            HubNetOp::ClientsList => Value::list(
                self.io
                    .hubnet
                    .as_ref()
                    .map(|h| h.clients())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|c| Value::String(c.into()))
                    .collect(),
            ),
            HubNetOp::MessageSource => Value::String(current()?.source().into()),
            HubNetOp::MessageTag => Value::String(activity("hubnet-message-tag")?.0.into()),
            HubNetOp::Message => model_value(&activity("hubnet-message")?.1),
            HubNetOp::EnterMessage => Value::Boolean(matches!(current()?, Message::Enter { .. })),
            HubNetOp::ExitMessage => Value::Boolean(matches!(current()?, Message::Exit { .. })),
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a command, not a reporter",
                    Prim::HubNet(op).name()
                )));
            }
        })
    }
}

/// The radius of the spotlight a client's view puts on an agent it watches: half the world's
/// width, less half a patch, in whole patches.
fn spotlight(world: &World) -> f64 {
    let t = world.topology();
    f64::from((t.max_pxcor - t.min_pxcor) / 2)
}
