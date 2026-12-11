//! HubNet on the native engine, against NetLogo 7.0.4 run headless, as the bridge runs it (its
//! HubNet server works headless): sessions of scripted steps, the model's commands and reporters
//! on the server and HubNet clients that log in, send what their widgets send and take what the
//! server sends. The clients are NetLogo's own test client (`hubnet.*` in the Java bridge), so
//! they read the server's messages as NetLogo's HubNet Client does, whichever server sent them.
//! NetLogo's answers are in `tests/data/hubnet.json`, and the bytes each client sent and got in
//! `tests/data/hubnet-bytes.json` (for reading the protocol; not compared). The Models Library's
//! HubNet models' log-ins (the activity, the client interface, the first messages) are in
//! `tests/data/hubnet-models.json`. The native server's view updates are compared decoded: each
//! field by name, the agents that died in number order, a blank drawing left out.
//!
//! The tests need NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR` names one), for the
//! clients; without them each says so and checks nothing. The native servers listen on this
//! computer only (`LOGOS_HUBNET_ADDRESS`). To record again:
//! `cargo test -p logos-native-bridge --test hubnet -- --ignored record` (and `record_models`).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// The port NetLogo's HubNet server takes first.
const PORT: u16 = 9173;

/// A step of a session.
enum Step {
    /// Commands on the server's model; their error, if any, is recorded.
    Run(&'static str),
    /// A reporter on the server's model; its value or error is recorded.
    Report(&'static str),
    /// Waits (up to 5 seconds) for a reporter to report true, and records whether it did.
    WaitFor(&'static str),
    /// A client logs in with this name and type.
    Connect(&'static str, &'static str),
    /// A client sends a widget's value: its tag and the value (JSON).
    Send(&'static str, &'static str, &'static str),
    /// The messages that came to a client.
    Receive(&'static str),
    /// A client logs out.
    Close(&'static str),
}

use Step::{Close, Connect, Receive, Report, Run, Send, WaitFor};

/// Fetches the next message.
const FETCH: &str = "hubnet-fetch-message";

const SESSIONS: &[(&str, &[Step])] = &[
    (
        "before-reset",
        &[
            Report("hubnet-message-waiting?"),
            Report("hubnet-clients-list"),
            Run("hubnet-send \"ann\" \"score\" 1"),
            Run("hubnet-broadcast \"score\" 1"),
            Run("hubnet-fetch-message"),
        ],
    ),
    (
        "log-in-and-messages",
        &[
            Run("hubnet-reset"),
            Report("hubnet-message-waiting?"),
            Report("hubnet-clients-list"),
            Connect("ann", "COMPUTER"),
            WaitFor("hubnet-message-waiting?"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-message-tag"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Report("hubnet-message"),
            Report("hubnet-message-waiting?"),
            Report("hubnet-clients-list"),
            Receive("ann"),
            Send("ann", "speed", "1.5"),
            Send("ann", "Change Shape", "false"),
            Send("ann", "behavior-dna", "\"FFR\""),
            Send("ann", "gray-out-others?", "true"),
            Send("ann", "Die_A", "3"),
            Send("ann", "View", "[1.5, -2.25]"),
            WaitFor("hubnet-message-waiting?"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-message-tag"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Report("hubnet-message"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-message-tag"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Report("hubnet-message"),
            Run(FETCH),
            Report("hubnet-message"),
            Run(FETCH),
            Report("hubnet-message"),
            Run(FETCH),
            Report("hubnet-message"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-message-tag"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Report("hubnet-message"),
            Report("hubnet-message-waiting?"),
            Run("hubnet-fetch-message"),
        ],
    ),
    (
        "sending",
        &[
            Run("hubnet-reset"),
            Connect("ann", "COMPUTER"),
            Connect("bob", "COMPUTER"),
            Receive("ann"),
            Receive("bob"),
            Run("hubnet-send \"ann\" \"score\" 42"),
            Run("hubnet-send \"ann\" \"score\" \"text\""),
            Run("hubnet-send \"ann\" \"speed\" 0.5"),
            Run("hubnet-send [\"ann\" \"bob\"] \"score\" true"),
            Run("hubnet-broadcast \"score\" [1 2 3]"),
            Run("hubnet-send-message \"ann\" \"hello\""),
            Run("hubnet-broadcast-message \"all\""),
            Run("hubnet-send-clear-output \"ann\""),
            Run("hubnet-broadcast-clear-output"),
            Receive("ann"),
            Receive("bob"),
            Report("sort hubnet-clients-list"),
            Run("hubnet-send \"nobody-here\" \"score\" 1"),
            Run("hubnet-send \"ann\" \"no-such-widget\" 1"),
            Receive("ann"),
        ],
    ),
    (
        "view",
        &[
            Run("hubnet-reset"),
            Connect("ann", "COMPUTER"),
            Receive("ann"),
            Run(
                "clear-all random-seed 1 crt 3 [ setxy who who set color 15 + 10 * who ] ask patch 1 1 [ set pcolor blue ] display",
            ),
            Receive("ann"),
            Run("ask turtle 1 [ fd 1 ] display"),
            Receive("ann"),
            Run("hubnet-send-watch \"ann\" turtle 0"),
            Receive("ann"),
            Run("hubnet-send-follow \"ann\" turtle 1 5"),
            Receive("ann"),
            Run("hubnet-reset-perspective \"ann\""),
            Receive("ann"),
            Run("hubnet-send-override \"ann\" turtle 0 \"color\" [ red ]"),
            Receive("ann"),
            Run("hubnet-send-override \"ann\" turtles \"shape\" [ \"circle\" ]"),
            Receive("ann"),
            Run("hubnet-clear-override \"ann\" turtle 0 \"color\""),
            Receive("ann"),
            Run("hubnet-clear-overrides \"ann\""),
            Receive("ann"),
            Run("hubnet-send-override \"ann\" turtle 0 \"no-such-variable\" [ 1 ]"),
        ],
    ),
    (
        "log-in-twice-and-out",
        &[
            Run("hubnet-reset"),
            Connect("ann", "COMPUTER"),
            Connect("ann", "COMPUTER"),
            Connect("bob", "COMPUTER"),
            WaitFor("length hubnet-clients-list = 2"),
            Report("sort hubnet-clients-list"),
            Run("hubnet-kick-client \"bob\""),
            Receive("bob"),
            Close("ann"),
            WaitFor("hubnet-clients-list = []"),
            Report("hubnet-clients-list"),
            Run("while [ hubnet-message-waiting? ] [ hubnet-fetch-message ]"),
            Report("hubnet-message-source"),
            Report("hubnet-message-tag"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Run("hubnet-kick-all-clients"),
        ],
    ),
    (
        "sending-values",
        &[
            Run("hubnet-reset"),
            Connect("ann", "COMPUTER"),
            Connect("bob", "COMPUTER"),
            Receive("ann"),
            Receive("bob"),
            Run("hubnet-send \"ann\" \"score\" (list 1 \"a\" true [2])"),
            Run("hubnet-send \"ann\" \"score\" nobody"),
            Run("hubnet-send \"ann\" \"score\" turtle 0"),
            Run("crt 1 hubnet-send \"ann\" \"score\" turtle 0"),
            Run("hubnet-send \"ann\" \"score\" patch 0 0"),
            Run("hubnet-send \"ann\" \"score\" turtles"),
            Run("hubnet-send \"ann\" \"View\" 1"),
            Run("hubnet-send \"ann\" \"Change Shape\" 1"),
            Run("hubnet-send \"ann\" \"scores\" 1"),
            Run("hubnet-send \"ann\" \"speed\" 1"),
            Run("hubnet-send \"ann\" \"gray-out-others?\" 1"),
            Run("hubnet-send \"ann\" \"behavior-dna\" 1"),
            Run("hubnet-send \"ann\" \"Die_A\" 1"),
            Run("hubnet-send \"ann\" \"A note for the clients.\" 1"),
            Run("hubnet-send \"ann\" \"score\" 15.5"),
            Run("hubnet-send-message \"ann\" 42"),
            Run("hubnet-send-message [\"ann\" \"bob\"] \"both\""),
            Run("hubnet-send-message [\"ann\" \"nobody-here\"] \"some\""),
            Run("hubnet-broadcast-message [1 \"b\"]"),
            Run("hubnet-send-clear-output [\"ann\" \"bob\"]"),
            Receive("ann"),
            Receive("bob"),
            Run("hubnet-broadcast \"no-such-widget\" 1"),
            Run("hubnet-send [\"ann\" \"nobody-here\"] \"score\" 2"),
            Run("hubnet-send [\"ann\" 1] \"score\" 3"),
            Run("hubnet-send-message [\"ann\" 1] \"x\""),
            Run("hubnet-send 1 \"score\" 3"),
            Run("hubnet-kick-client \"nobody-here\""),
            Receive("ann"),
            Run("hubnet-send \"ann\" \"score\" [ -> 1 ]"),
            Receive("ann"),
            Report("sort hubnet-clients-list"),
            Run("hubnet-send \"ann\" \"score\" 4"),
            WaitFor("hubnet-message-waiting?"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Report("hubnet-message-waiting?"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Report("hubnet-message-waiting?"),
        ],
    ),
    (
        "log-in-details",
        &[
            Run("hubnet-reset"),
            Report("hubnet-message-source"),
            Report("hubnet-message-tag"),
            Report("hubnet-message"),
            Report("hubnet-enter-message?"),
            Report("hubnet-exit-message?"),
            Connect("", "COMPUTER"),
            Connect("phil", "PHONE"),
            Connect("ann", "COMPUTER"),
            Connect("bob", "COMPUTER"),
            WaitFor("length hubnet-clients-list = 2"),
            Report("hubnet-clients-list"),
            Run("hubnet-kick-client \"ann\""),
            Receive("ann"),
            WaitFor("length hubnet-clients-list = 1"),
            Report("hubnet-clients-list"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-enter-message?"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-enter-message?"),
            Report("hubnet-message-waiting?"),
            Run("hubnet-kick-all-clients"),
            Receive("bob"),
            WaitFor("hubnet-clients-list = []"),
            Report("hubnet-message-waiting?"),
            Connect("ann", "COMPUTER"),
            WaitFor("hubnet-message-waiting?"),
            Run(FETCH),
            Report("hubnet-message-source"),
            Report("hubnet-enter-message?"),
            Run("hubnet-reset"),
            Receive("ann"),
            Report("hubnet-message-waiting?"),
            Report("hubnet-message-source"),
        ],
    ),
    (
        "mirror",
        &[
            Run("hubnet-reset"),
            Connect("ann", "COMPUTER"),
            Receive("ann"),
            Run(
                "clear-all random-seed 1 crt 3 [ setxy who who set color 15 + 10 * who ] ask patch 1 1 [ set pcolor blue ] display",
            ),
            Receive("ann"),
            Run("ask turtle 1 [ fd 1 ]"),
            Receive("ann"),
            Run("display"),
            Receive("ann"),
            Run(
                "ask turtle 0 [ set shape \"circle\" set color [255 0 0 128] set heading 90 set size 2 set label 3.5 set label-color 45 __set-line-thickness 0.25 ] display",
            ),
            Receive("ann"),
            Run(
                "ask turtle 0 [ set hidden? true ] ask patch 0 0 [ set pcolor [0 255 0] set plabel \"p\" set plabel-color 15 ] display",
            ),
            Receive("ann"),
            Run(
                "create-cats 1 [ set label \"cat\" set label-color [1 2 3] ] create-dogs 1 [ set breed cats ] create-dogs 1 display",
            ),
            Receive("ann"),
            Run(
                "ask turtle 0 [ create-link-with turtle 1 ] ask turtle 1 [ create-arrow-to turtle 2 ] ask turtle 2 [ create-bond-with turtle 3 ] display",
            ),
            Receive("ann"),
            Run(
                "ask link 0 1 [ set color red set thickness 0.5 set label \"l\" set label-color 55 ] ask arrow 1 2 [ set hidden? true ] ask turtle 2 [ set size 3 ] display",
            ),
            Receive("ann"),
            Run("ask turtle 2 [ die ] display"),
            Receive("ann"),
            Run(
                "ask turtle 3 [ create-links-with other turtles ] ask turtle 4 [ setxy 4.5 4.5 ] ask turtle 5 [ setxy -4.5 -4.5 create-link-with turtle 4 ] display",
            ),
            Receive("ann"),
            Run("ask link 0 3 [ die ] ask turtle 1 [ create-link-with turtle 5 ] display"),
            Receive("ann"),
            Run("display"),
            Receive("ann"),
            Run("reset-ticks tick"),
            Receive("ann"),
            Run("tick-advance 1"),
            Receive("ann"),
            Run("watch turtle 0 display"),
            Receive("ann"),
            Run("follow turtle 1 display"),
            Receive("ann"),
            Run("ride turtle 1 display"),
            Receive("ann"),
            Run("reset-perspective display"),
            Receive("ann"),
            Run("ask turtle 1 [ pen-down fd 2 pen-up ] display"),
            Receive("ann"),
            Run("ask turtle 1 [ stamp ] ask link 0 1 [ stamp ] display"),
            Receive("ann"),
            Run("clear-drawing display"),
            Receive("ann"),
            Run("ask patch 0 0 [ set plabel 2 ] ask turtle 1 [ set label [1 2] ] display"),
            Receive("ann"),
            Run("resize-world -2 2 -1 3 display"),
            Receive("ann"),
            Connect("bob", "COMPUTER"),
            Receive("bob"),
            Run("crt 2 [ set color 15 ] ask turtle 0 [ create-link-with turtle 1 ] display"),
            Receive("ann"),
            Receive("bob"),
            Run("watch turtle 0 display"),
            Receive("ann"),
            Connect("cy", "COMPUTER"),
            Receive("cy"),
            Receive("ann"),
            Run("reset-perspective"),
            Run("hubnet-send-watch \"ann\" turtle 0"),
            Run("hubnet-send-watch \"ann\" patch 1 1"),
            Run("hubnet-send-follow \"ann\" turtle 1 1.5"),
            Run("hubnet-reset-perspective \"ann\""),
            Receive("ann"),
            Run("hubnet-send-override \"ann\" patch 0 0 \"pcolor\" [ red ]"),
            Run("hubnet-send-override \"ann\" patches \"plabel\" [ pxcor ]"),
            Run("hubnet-send-override \"ann\" links \"color\" [ blue ]"),
            Run("hubnet-send-override \"ann\" link 0 1 \"thickness\" [ 2 ]"),
            Run("hubnet-send-override \"ann\" turtles \"label\" [ who ]"),
            Run("hubnet-send-override \"ann\" turtle 1 \"hidden?\" [ true ]"),
            Run("hubnet-send-override \"ann\" turtle 1 \"heading\" [ 45 ]"),
            Run("hubnet-send-override \"ann\" turtle 1 \"size\" [ 3 ]"),
            Run("hubnet-send-override \"ann\" turtle 1 \"label-color\" [ 15 ]"),
            Run("hubnet-send-override \"ann\" turtle 1 \"pen-size\" [ 15 ]"),
            Run("hubnet-send-override \"bob\" turtle 1 \"xcor\" [ 1 ]"),
            Run("hubnet-send-override \"nobody-here\" turtle 1 \"color\" [ 1 ]"),
            Run("hubnet-clear-override \"ann\" patches \"pcolor\""),
            Run("hubnet-clear-override \"ann\" links \"color\""),
            Receive("ann"),
            Receive("bob"),
            Run("hubnet-reset"),
            Receive("ann"),
            Report("hubnet-clients-list"),
        ],
    ),
    (
        "plot-mirroring",
        &[
            Run("hubnet-reset"),
            Connect("ann", "COMPUTER"),
            Receive("ann"),
            Run("clear-all reset-ticks"),
            Receive("ann"),
            Run("set-current-plot \"scores\" plot 3 plotxy 4 5"),
            Receive("ann"),
            Run(
                "set-plot-pen-color red set-plot-pen-mode 1 set-plot-pen-interval 2 plot-pen-up plotxy 1 1 plot-pen-down",
            ),
            Receive("ann"),
            Run("set-plot-x-range 0 20 set-plot-y-range -1 1 auto-plot-off"),
            Receive("ann"),
            Run("create-temporary-plot-pen \"extra\" plot 9"),
            Receive("ann"),
            Run("clear-plot"),
            Receive("ann"),
            Run("set-current-plot \"server only\" plot 1"),
            Receive("ann"),
            Run("setup-plots update-plots tick"),
            Receive("ann"),
        ],
    ),
];

fn model() -> String {
    r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ g ]
breed [ cats cat ]
breed [ dogs dog ]
undirected-link-breed [ bonds bond ]
directed-link-breed [ arrows arrow ]
]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="99" showTickCounter="true" patchSize="9.0" fontSize="10" wrappingAllowedY="true" width="99" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
    <plot x="10" autoPlotX="true" yMax="10.0" autoPlotY="true" y="120" xMin="0.0" height="150" legend="true" xMax="10.0" yMin="0.0" display="scores" width="200" sizeVersion="0">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="mine" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
    <plot x="10" autoPlotX="true" yMax="10.0" autoPlotY="true" y="280" xMin="0.0" height="150" legend="true" xMax="10.0" yMin="0.0" display="server only" width="200" sizeVersion="0">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="default" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
  </widgets>
  <info></info>
  <turtleShapes>
    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true">
        <point x="150" y="5"></point>
        <point x="40" y="250"></point>
        <point x="150" y="205"></point>
        <point x="260" y="250"></point>
      </polygon>
    </shape>
    <shape name="circle" rotatable="false" editableColorIndex="0">
      <circle x="0" y="0" marked="true" color="-1920102913" diameter="300" filled="true"></circle>
    </shape>
  </turtleShapes>
  <linkShapes>
    <shape name="default" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
        <line x="0.0" visible="true">
          <dash value="1.0"></dash>
          <dash value="0.0"></dash>
        </line>
        <line x="0.2" visible="false">
          <dash value="0.0"></dash>
          <dash value="1.0"></dash>
        </line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
  </linkShapes>
  <hubNetClient>
    <view x="250" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="99" showTickCounter="true" patchSize="9.0" fontSize="10" wrappingAllowedY="true" width="99" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
    <button x="10" y="10" height="33" disableUntilTicks="false" forever="false" kind="Observer" display="Change Shape" width="95" sizeVersion="0"></button>
    <slider x="10" step="0.01" y="50" max="2.0" display="speed" height="33" min="0.0" direction="Horizontal" default="1.0" variable="speed" width="133" sizeVersion="0"></slider>
    <switch x="10" y="90" height="33" on="false" variable="gray-out-others?" display="gray-out-others?" width="160" sizeVersion="0"></switch>
    <input x="10" multiline="false" y="130" height="60" variable="behavior-dna" type="string" width="225" sizeVersion="0">FFFFL</input>
    <chooser x="10" y="200" height="60" variable="Die_A" current="0" width="117" display="Die_A">
      <choice type="string" value="--"></choice>
      <choice type="double" value="1.0"></choice>
      <choice type="double" value="2.0"></choice>
    </chooser>
    <monitor x="10" precision="3" y="270" height="49" fontSize="11" display="score" width="98" sizeVersion="0"></monitor>
    <plot x="10" autoPlotX="true" yMax="10.0" autoPlotY="true" yAxis="y" y="330" xMin="0.0" height="150" legend="true" xMax="10.0" yMin="0.0" xAxis="x" display="scores" width="200" sizeVersion="0">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="mine" color="-2674135" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
    <note x="10" y="490" backgroundDark="0" fontSize="11" width="128" markdown="false" height="63" textColorDark="-1" textColorLight="-16777216" backgroundLight="0">A note for the clients.</note>
  </hubNetClient>
</model>
"#
    .to_string()
}

/// NetLogo on Windows writes some of a client's interface text (the default link shape) with
/// Windows line ends; on Linux its Java writes plain ones (checked with NetLogo 7.0.4 for
/// Linux). A recording made on Windows is read here with the line ends of this system.
fn local_line_ends(v: &mut Json) {
    if cfg!(windows) {
        return;
    }
    match v {
        Json::String(t) if t.starts_with("ClientInterface(") => *t = t.replace("\r\n", "\n"),
        Json::Array(a) => a.iter_mut().for_each(local_line_ends),
        Json::Object(o) => o.values_mut().for_each(local_line_ends),
        _ => {}
    }
}

fn data_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

/// What a proxy has carried: for each connection, in order, the bytes from the client and the
/// bytes from the server.
type Carried = Arc<Mutex<Vec<(Arc<Mutex<Vec<u8>>>, Arc<Mutex<Vec<u8>>>)>>>;

/// A proxy on a port of its own that passes each connection on to the server at the port
/// `target` holds when the connection comes, keeping what goes each way.
fn proxy(target: Arc<AtomicU16>) -> (u16, Carried) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let carried: Carried = Arc::default();
    let kept = carried.clone();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(server) = TcpStream::connect(("127.0.0.1", target.load(Ordering::SeqCst)))
            else {
                continue;
            };
            // Bytes pass on at once, as between the client and the server, not held for an
            // acknowledgment (Nagle's algorithm).
            let _ = client.set_nodelay(true);
            let _ = server.set_nodelay(true);
            let up = Arc::new(Mutex::new(Vec::new()));
            let down = Arc::new(Mutex::new(Vec::new()));
            kept.lock().unwrap().push((up.clone(), down.clone()));
            let pipe = |mut from: TcpStream, mut to: TcpStream, log: Arc<Mutex<Vec<u8>>>| {
                std::thread::spawn(move || {
                    let mut buf = [0u8; 65536];
                    loop {
                        match from.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                log.lock().unwrap().extend_from_slice(&buf[..n]);
                                if to.write_all(&buf[..n]).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    let _ = to.shutdown(std::net::Shutdown::Write);
                });
            };
            pipe(client.try_clone().unwrap(), server.try_clone().unwrap(), up);
            pipe(server, client, down);
        }
    });
    (port, carried)
}

/// Checks that no server listens on HubNet's port already (one left from an earlier run),
/// as the recordings' clients reach NetLogo's server there.
fn port_free() {
    assert!(
        TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], PORT)),
            Duration::from_millis(500)
        )
        .is_err(),
        "a server listens on port {PORT} already"
    );
}

/// The answer of a call: its result, or its error's message.
fn answer(result: Result<Json, logos_bridge_client::ClientError>) -> Json {
    match result {
        Ok(v) => v,
        Err(e) => json!({ "error": e.to_string() }),
    }
}

/// The port of the server a workspace's `hubnet-reset` started: where the native bridge says
/// (`workspace.hubnet`); NetLogo's bridge doesn't say, and its server takes HubNet's port.
fn server_port(server: &Bridge, ws: logos_bridge_client::protocol::WorkspaceId) -> u16 {
    server
        .call(
            "workspace.hubnet",
            json!({ "workspace": ws }),
            Duration::from_secs(10),
        )
        .ok()
        .and_then(|r| r["port"].as_u64())
        .map_or(PORT, |p| p as u16)
}

/// A session's record: each step's answer, and each connection's bytes.
fn session(server: &Bridge, clients: &Bridge, steps: &[Step]) -> (Json, Json) {
    let opened = server.open_string(&model()).expect("open");
    assert!(opened.compiled, "{:?}", opened.errors);
    let ws = opened.workspace;
    let target = Arc::new(AtomicU16::new(PORT));
    let (port, carried) = proxy(target.clone());
    let mut ids: BTreeMap<&str, Json> = BTreeMap::new();
    let mut record = Vec::new();
    let long = Duration::from_secs(60);
    for step in steps {
        let entry = match step {
            Run(commands) => {
                let ran = server.command_with_timeout(ws, commands, long);
                if commands.contains("hubnet-reset") {
                    target.store(server_port(server, ws), Ordering::SeqCst);
                }
                json!({ "run": commands, "answer": answer(ran.map(|()| json!("ok"))) })
            }
            Report(reporter) => {
                let observed = server
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": [reporter] }),
                        long,
                    )
                    .expect("observe");
                let v = &observed["values"][0];
                let v = match v.get("error") {
                    Some(e) => json!({ "error": e["message"] }),
                    None => v.clone(),
                };
                json!({ "report": reporter, "answer": v })
            }
            WaitFor(reporter) => {
                let deadline = Instant::now() + Duration::from_secs(5);
                let came = loop {
                    let observed = server
                        .call(
                            "workspace.observe",
                            json!({ "workspace": ws, "reporters": [reporter] }),
                            long,
                        )
                        .expect("observe");
                    if observed["values"][0]["ok"] == json!(true) {
                        break true;
                    }
                    if Instant::now() > deadline {
                        break false;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                };
                json!({ "waitFor": reporter, "answer": came })
            }
            Connect(user, kind) => {
                let connected = clients.call(
                    "hubnet.connect",
                    json!({ "port": port, "userId": user, "clientType": kind }),
                    long,
                );
                if let Ok(c) = &connected {
                    ids.insert(user, c["client"].clone());
                    // The client's enter message reaches the model a moment after the log-in
                    // returns (it comes on the client's own connection); a step that kicks
                    // right after must not overtake it.
                    std::thread::sleep(Duration::from_millis(300));
                }
                json!({ "connect": user, "answer": answer(connected.map(|mut c| {
                    c.as_object_mut().unwrap().remove("client");
                    c
                })) })
            }
            Send(user, tag, value) => {
                let value: Json = serde_json::from_str(value).unwrap();
                let sent = clients.call(
                    "hubnet.send",
                    json!({ "client": ids.get(user), "tag": tag, "value": value }),
                    long,
                );
                json!({ "send": [user, tag, value], "answer": answer(sent) })
            }
            Receive(user) => {
                let got = clients.call(
                    "hubnet.receive",
                    json!({ "client": ids.get(user), "timeoutMs": 1500 }),
                    long,
                );
                json!({ "receive": user, "answer": answer(got) })
            }
            Close(user) => {
                let closed = clients.call(
                    "hubnet.close",
                    json!({ "client": ids.get(user), "reason": "done" }),
                    long,
                );
                json!({ "close": user, "answer": answer(closed) })
            }
        };
        record.push(entry);
    }
    for id in ids.values() {
        let _ = clients.call(
            "hubnet.close",
            json!({ "client": id, "reason": "" }),
            Duration::from_secs(10),
        );
    }
    let _ = server.dispose(ws);
    std::thread::sleep(Duration::from_millis(300));
    let b64 = |b: &Arc<Mutex<Vec<u8>>>| {
        base64::engine::general_purpose::STANDARD.encode(&*b.lock().unwrap())
    };
    let bytes: Vec<Json> = carried
        .lock()
        .unwrap()
        .iter()
        .map(|(up, down)| json!({ "fromClient": b64(up), "fromServer": b64(down) }))
        .collect();
    (Json::Array(record), Json::Array(bytes))
}

/// A Java bridge, for the clients (and, for the recording, NetLogo's server); `None` without
/// NetLogo 7.0.4 and the bridge jar.
fn java_bridge() -> Option<Bridge> {
    let home = logos_bridge_client::find_netlogo_home("7.0.4")?;
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    if !jar.is_file() {
        return None;
    }
    Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).ok()
}

fn sessions(server: &Bridge, clients: &Bridge) -> (Json, Json) {
    let mut answers = serde_json::Map::new();
    let mut bytes = serde_json::Map::new();
    for (name, steps) in SESSIONS {
        let (record, carried) = session(server, clients, steps);
        answers.insert((*name).into(), record);
        bytes.insert((*name).into(), carried);
    }
    (Json::Object(answers), Json::Object(bytes))
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/hubnet.json"]
fn record() {
    let netlogo = java_bridge().expect("NetLogo 7.0.4 and the bridge jar");
    port_free();
    let (answers, bytes) = sessions(&netlogo, &netlogo);
    std::fs::write(
        data_file("hubnet.json"),
        serde_json::to_string_pretty(&answers).unwrap() + "\n",
    )
    .unwrap();
    std::fs::write(
        data_file("hubnet-bytes.json"),
        serde_json::to_string_pretty(&bytes).unwrap() + "\n",
    )
    .unwrap();
    let _ = netlogo.shutdown();
}

/// The Models Library's HubNet models: each one's path from the library's folder.
fn library_models(home: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![home.join("models")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "nlogox")
                && std::fs::read_to_string(&path).is_ok_and(|s| s.contains("hubnet-reset"))
            {
                let rel = path.strip_prefix(home.join("models")).unwrap();
                found.push(rel.display().to_string().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// Each library HubNet model's log-in on a server: what the client got (the activity, the
/// interface as NetLogo's client reads it, the first messages), and the bytes it got.
fn model_log_ins(server: &Bridge, clients: &Bridge, home: &Path) -> (Json, Json) {
    let mut answers = serde_json::Map::new();
    let mut bytes = serde_json::Map::new();
    for rel in library_models(home) {
        let opened = match server.open(home.join("models").join(&rel)) {
            Ok(o) if o.compiled => o,
            Ok(o) => {
                answers.insert(rel, json!({ "error": format!("{:?}", o.errors) }));
                continue;
            }
            Err(e) => {
                answers.insert(rel, json!({ "error": e.to_string() }));
                continue;
            }
        };
        let ws = opened.workspace;
        let long = Duration::from_secs(60);
        let reset = server.command_with_timeout(ws, "hubnet-reset", long);
        let (port, carried) = proxy(Arc::new(AtomicU16::new(server_port(server, ws))));
        let connected = clients.call(
            "hubnet.connect",
            json!({ "port": port, "userId": "ann", "clientType": "COMPUTER" }),
            long,
        );
        let mut answer = json!({ "reset": answer(reset.map(|()| json!("ok"))) });
        if let Ok(c) = &connected {
            let got = clients.call(
                "hubnet.receive",
                json!({ "client": c["client"], "timeoutMs": 1500 }),
                long,
            );
            answer["activityName"] = c["activityName"].clone();
            answer["interface"] = c["interface"].clone();
            // The messages' kinds, which are compared; their bytes go to the bytes' file.
            let mut received = self::answer(got);
            if let Some(messages) = received["messages"].as_array_mut() {
                for m in messages.iter_mut() {
                    *m = json!({ "kind": m["kind"] });
                }
            }
            answer["received"] = received;
            let _ = clients.call(
                "hubnet.close",
                json!({ "client": c["client"], "reason": "" }),
                long,
            );
        } else {
            answer["connect"] = self::answer(connected);
        }
        let _ = server.dispose(ws);
        std::thread::sleep(Duration::from_millis(300));
        let down: Vec<u8> = carried
            .lock()
            .unwrap()
            .first()
            .map(|(_, d)| d.lock().unwrap().clone())
            .unwrap_or_default();
        bytes.insert(
            rel.clone(),
            json!(base64::engine::general_purpose::STANDARD.encode(&down)),
        );
        answers.insert(rel, answer);
    }
    (Json::Object(answers), Json::Object(bytes))
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/hubnet-models.json"]
fn record_models() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let netlogo = java_bridge().expect("NetLogo 7.0.4 and the bridge jar");
    port_free();
    let (answers, bytes) = model_log_ins(&netlogo, &netlogo, &home);
    std::fs::write(
        data_file("hubnet-models.json"),
        serde_json::to_string_pretty(&answers).unwrap() + "\n",
    )
    .unwrap();
    // The bytes are for reading the protocol, kept outside the repository.
    let out = std::env::var_os("HUBNET_MODEL_BYTES")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("hubnet-model-bytes.json"));
    std::fs::write(out, serde_json::to_string_pretty(&bytes).unwrap()).unwrap();
    let _ = netlogo.shutdown();
}

/// One server at a time listens on HubNet's port.
static ONE_SERVER: Mutex<()> = Mutex::new(());

/// Reads what Java's `DataOutputStream` wrote: big-endian numbers, strings in modified UTF-8
/// after a 16-bit length.
struct Data<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Data<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0u8; N];
        let start = self.at.min(self.bytes.len());
        let end = (self.at + N).min(self.bytes.len());
        out[..end - start].copy_from_slice(&self.bytes[start..end]);
        self.at += N;
        out
    }
    fn i16(&mut self) -> u16 {
        u16::from_be_bytes(self.take())
    }
    fn i32(&mut self) -> i32 {
        i32::from_be_bytes(self.take())
    }
    fn i64(&mut self) -> i64 {
        i64::from_be_bytes(self.take())
    }
    fn f64(&mut self) -> f64 {
        f64::from_be_bytes(self.take())
    }
    fn bool(&mut self) -> bool {
        self.take::<1>()[0] != 0
    }
    fn utf(&mut self) -> String {
        let n = usize::from(self.i16());
        let start = self.at.min(self.bytes.len());
        let end = (self.at + n).min(self.bytes.len());
        let s = String::from_utf8_lossy(&self.bytes[start..end]).into_owned();
        self.at += n;
        s
    }
    /// A field by its kind: a double, a string, a boolean or an int.
    fn field(&mut self, kind: char) -> Json {
        match kind {
            'd' => json!(self.f64()),
            's' => json!(self.utf()),
            'b' => json!(self.bool()),
            _ => json!(self.i32()),
        }
    }
}

fn perspective_json(d: &mut Data) -> Json {
    let who = d.i64();
    let kind = ["turtle", "patch", "link", "observer"]
        .get(d.i32() as usize)
        .copied()
        .unwrap_or("?");
    let looking = ["observe", "ride", "follow", "watch"]
        .get(d.i32() as usize)
        .copied()
        .unwrap_or("?");
    json!({ "agent": [kind, who], "looking": looking, "radius": d.f64(), "servers": d.bool() })
}

/// Whether a PNG shows nothing: every pixel transparent.
fn blank(png_bytes: &[u8]) -> bool {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let Ok(info) = reader.next_frame(&mut pixels) else {
        return false;
    };
    let step = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::GrayscaleAlpha => 2,
        _ => return false,
    };
    pixels[..info.buffer_size()]
        .chunks(step)
        .all(|p| p[step - 1] == 0)
}

/// The agents of one kind in a view update: the living as sent, then those that died, by
/// number.
fn agents(living: Vec<Json>, mut dead: Vec<i64>) -> Json {
    dead.sort();
    let mut all = living;
    all.extend(dead.into_iter().map(|n| json!({ "dead": n })));
    Json::Array(all)
}

/// A view update's world data as JSON, for comparing: its parts by name, each agent's
/// fields by name, the agents that died after the others in number order (NetLogo writes
/// them in the order of a Java hash map), and a drawing that shows nothing left out (NetLogo
/// sends its blank drawing; the native server sends none).
fn view_json(bytes: &[u8]) -> Json {
    let mut d = Data { bytes, at: 0 };
    let flags = d.i16();
    let mut out = serde_json::Map::new();
    for (flag, name, kind) in [
        (0x0001, "minPxcor", 'i'),
        (0x0002, "minPycor", 'i'),
        (0x0010, "maxPxcor", 'i'),
        (0x0020, "maxPycor", 'i'),
        (0x0004, "shapes", 'b'),
        (0x0008, "fontSize", 'i'),
        (0x0400, "wrapX", 'b'),
        (0x0800, "wrapY", 'b'),
    ] {
        if flags & flag != 0 {
            out.insert(name.into(), d.field(kind));
        }
    }
    if flags & 0x1000 != 0 {
        out.insert("perspective".into(), perspective_json(&mut d));
    }
    if flags & 0x0080 != 0 {
        let n = d.i32();
        let mut patches = Vec::new();
        for _ in 0..n {
            let mut p = serde_json::Map::new();
            p.insert("id".into(), json!(d.i64()));
            let f = d.i16();
            for (flag, name, kind) in [
                (0x08, "pxcor", 'i'),
                (0x10, "pycor", 'i'),
                (0x01, "pcolor", 'i'),
                (0x02, "plabel", 's'),
                (0x04, "plabelColor", 'i'),
            ] {
                if f & flag != 0 {
                    p.insert(name.into(), d.field(kind));
                }
            }
            patches.push(Json::Object(p));
        }
        out.insert("patches".into(), Json::Array(patches));
    }
    if flags & 0x0040 != 0 {
        let n = d.i32();
        let (mut living, mut dead) = (Vec::new(), Vec::new());
        for _ in 0..n {
            let who = d.i64();
            let f = d.i16();
            let mut t = serde_json::Map::new();
            t.insert("who".into(), json!(who));
            for (flag, name, kind) in [
                (0x001, "xcor", 'd'),
                (0x002, "ycor", 'd'),
                (0x004, "shape", 's'),
                (0x008, "color", 'i'),
                (0x010, "heading", 'd'),
                (0x020, "size", 'd'),
                (0x040, "hidden", 'b'),
                (0x080, "label", 's'),
                (0x100, "labelColor", 'i'),
            ] {
                if f & flag != 0 {
                    t.insert(name.into(), d.field(kind));
                }
            }
            t.insert("breed".into(), json!(d.i32()));
            if f & 0x400 != 0 {
                t.insert("lineThickness".into(), json!(d.f64()));
            }
            if f == 0 {
                dead.push(who);
            } else {
                living.push(Json::Object(t));
            }
        }
        out.insert("turtles".into(), agents(living, dead));
    }
    if flags & 0x0100 != 0 {
        let n = d.i32();
        let (mut living, mut dead) = (Vec::new(), Vec::new());
        for _ in 0..n {
            let id = d.i64();
            let f = d.i16();
            let mut l = serde_json::Map::new();
            l.insert("id".into(), json!(id));
            if f & 0x0001 != 0 {
                l.insert("ends".into(), json!([d.i64(), d.i64()]));
            }
            for (flag, name, kind) in [
                (0x0002, "x1", 'd'),
                (0x0004, "y1", 'd'),
                (0x0008, "x2", 'd'),
                (0x0010, "y2", 'd'),
                (0x0020, "shape", 's'),
                (0x0040, "color", 'i'),
                (0x0080, "hidden", 'b'),
                (0x0100, "label", 's'),
                (0x0200, "labelColor", 'i'),
                (0x0400, "thickness", 'd'),
                (0x0800, "destinationSize", 'd'),
                (0x1000, "heading", 'd'),
                (0x2000, "size", 'd'),
            ] {
                if f & flag != 0 {
                    l.insert(name.into(), d.field(kind));
                }
            }
            if f & 0x4000 != 0 {
                l.insert("breed".into(), json!(d.i32()));
                l.insert("directed".into(), json!(d.bool()));
            }
            if f == 0 {
                dead.push(id);
            } else {
                living.push(Json::Object(l));
            }
        }
        out.insert("links".into(), agents(living, dead));
    }
    if flags & 0x0200 != 0 {
        let png_bytes = &bytes[d.at.min(bytes.len())..];
        if !blank(png_bytes) {
            out.insert("drawing".into(), json!(png_bytes.len()));
        }
        d.at = bytes.len();
    }
    if d.at != bytes.len() {
        out.insert("left over".into(), json!(bytes.len() as i64 - d.at as i64));
    }
    Json::Object(out)
}

/// A step's answer as the comparison takes it: a client's view updates and perspectives
/// decoded.
fn canonical(step: &Json) -> Json {
    let mut step = step.clone();
    if step.get("receive").is_some()
        && let Some(messages) = step["answer"]["messages"].as_array_mut()
    {
        for m in messages.iter_mut() {
            let Some(bytes) = m["bytes"]
                .as_str()
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
            else {
                continue;
            };
            *m = match m["kind"].as_str() {
                Some("ViewUpdate") => json!({ "kind": "ViewUpdate", "view": view_json(&bytes) }),
                _ => json!({
                    "kind": m["kind"],
                    "perspective": perspective_json(&mut Data { bytes: &bytes, at: 0 }),
                }),
            };
        }
    }
    step
}

/// The steps whose answers differ from NetLogo's, by session and step number, and why.
const KNOWN: &[(&str, usize, &str)] = &[
    (
        "sending-values",
        10,
        "an agentset in HUBNET-SEND's error: NetLogo names it as Java prints the object \
         (org.nlogo.agent.TreeAgentSet@4750587b), the native engine as `print` shows it",
    ),
    (
        "mirror",
        10,
        "a turtle's line thickness, which the native engine doesn't keep \
         (`__set-line-thickness`)",
    ),
];

/// The native bridge, its HubNet servers kept to this computer.
fn native_bridge() -> Bridge {
    // SAFETY: set before the native bridge starts its threads, which only read it.
    unsafe { std::env::set_var("LOGOS_HUBNET_ADDRESS", "127.0.0.1") };
    logos_native_bridge::start().expect("the native bridge")
}

#[test]
fn sessions_match_netlogo() {
    let Some(clients) = java_bridge() else {
        eprintln!("HubNet's clients need NetLogo 7.0.4 and the bridge jar; nothing checked");
        return;
    };
    let _one = ONE_SERVER.lock().unwrap_or_else(|e| e.into_inner());
    let mut want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file("hubnet.json")).unwrap()).unwrap();
    local_line_ends(&mut want);
    let native = native_bridge();
    let (got, _) = sessions(&native, &clients);
    let _ = clients.shutdown();
    let mut differ = Vec::new();
    for (name, steps) in SESSIONS {
        let (Some(w), Some(g)) = (want[name].as_array(), got[name].as_array()) else {
            differ.push(format!("{name}: not recorded"));
            continue;
        };
        for i in 0..steps.len() {
            let (ws, gs) = (canonical(&w[i]), canonical(&g[i]));
            let known = KNOWN.iter().any(|(s, n, _)| s == name && *n == i);
            if (ws == gs) != known {
                continue;
            }
            if known {
                differ.push(format!(
                    "{name} #{i}: now matches NetLogo; take it out of KNOWN"
                ));
            } else {
                differ.push(format!(
                    "{name} #{i}\n  NetLogo: {}\n  native:  {}",
                    serde_json::to_string(&ws).unwrap(),
                    serde_json::to_string(&gs).unwrap()
                ));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn library_models_log_in_as_on_netlogo() {
    let Some(clients) = java_bridge() else {
        eprintln!("HubNet's clients need NetLogo 7.0.4 and the bridge jar; nothing checked");
        return;
    };
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let _one = ONE_SERVER.lock().unwrap_or_else(|e| e.into_inner());
    let mut want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file("hubnet-models.json")).unwrap())
            .unwrap();
    local_line_ends(&mut want);
    let native = native_bridge();
    let (got, _) = model_log_ins(&native, &clients, &home);
    let _ = clients.shutdown();
    let kinds = |answer: &Json| -> Json {
        answer["received"]["messages"]
            .as_array()
            .map(|ms| ms.iter().map(|m| m["kind"].clone()).collect())
            .unwrap_or(Json::Null)
    };
    let mut differ = Vec::new();
    for (model, w) in want.as_object().unwrap() {
        let g = &got[model];
        let mut found = Vec::new();
        for part in ["reset", "activityName", "interface"] {
            if w[part] != g[part] {
                found.push(format!(
                    "{model}: {part}\n  NetLogo: {}\n  native:  {}",
                    w[part], g[part]
                ));
            }
        }
        if kinds(w) != kinds(g) {
            found.push(format!(
                "{model}: messages\n  NetLogo: {}\n  native:  {}",
                kinds(w),
                kinds(g)
            ));
        }
        match (
            KNOWN_MODELS.iter().any(|(m, _)| m == model),
            found.is_empty(),
        ) {
            (true, true) => differ.push(format!(
                "{model}: now logs in as on NetLogo; take it out of KNOWN_MODELS"
            )),
            (true, false) => {}
            (false, _) => differ.extend(found),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The library's HubNet models that don't open on the native engine, and why.
const KNOWN_MODELS: &[(&str, &str)] = &[];

/// Waits up to 10 seconds for a `workspace.hubnetChanged` with these clients, and reports its
/// params; other notifications are passed over.
fn hubnet_changed(bridge: &Bridge, clients: &[&str]) -> Json {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let Some(n) = bridge.next_notification(Duration::from_millis(200)) else {
            continue;
        };
        if n.method != "workspace.hubnetChanged" {
            continue;
        }
        if n.params["clients"] == json!(clients) {
            return n.params;
        }
        seen.push(n.params);
    }
    panic!("no workspace.hubnetChanged with clients {clients:?}; came: {seen:?}");
}

/// The app's HubNet panel: the bridge reports the server's name, port and clients, tells
/// of each log-in and departure, and kicks a client, which is told so and leaves its exit
/// message for the model, as NetLogo's Control Center kicks one.
#[test]
fn the_panel_lists_and_kicks_clients() {
    let Some(clients) = java_bridge() else {
        eprintln!("HubNet's clients need NetLogo 7.0.4 and the bridge jar; nothing checked");
        return;
    };
    let _one = ONE_SERVER.lock().unwrap_or_else(|e| e.into_inner());
    let native = native_bridge();
    let ws = native.open_string(&model()).expect("open").workspace;
    // Before hubnet-reset there is no server.
    let before = native
        .hubnet(ws)
        .unwrap()
        .expect("the native bridge reports HubNet");
    assert_eq!(before.port, None);
    assert_eq!(before.server, None);
    assert!(before.clients.is_empty());
    native.command(ws, "hubnet-reset").unwrap();
    let started = hubnet_changed(&native, &[]);
    let port = started["port"].as_u64().expect("a port") as u16;
    assert!(
        started["server"].as_str().is_some_and(|s| !s.is_empty()),
        "{started}"
    );
    let connect = |user: &str| {
        clients
            .call(
                "hubnet.connect",
                json!({ "port": port, "userId": user }),
                Duration::from_secs(60),
            )
            .expect("log in")["client"]
            .clone()
    };
    let ann = connect("ann");
    hubnet_changed(&native, &["ann"]);
    let bob = connect("bob");
    hubnet_changed(&native, &["ann", "bob"]);
    let listed = native.hubnet(ws).unwrap().unwrap();
    assert_eq!(listed.port, Some(port));
    assert_eq!(listed.server.as_deref(), started["server"].as_str());
    assert_eq!(listed.clients, ["ann", "bob"]);

    let observe = |reporters: &[&str]| -> Vec<Json> {
        let v = native
            .call(
                "workspace.observe",
                json!({ "workspace": ws, "reporters": reporters }),
                Duration::from_secs(10),
            )
            .unwrap();
        v["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["ok"].clone())
            .collect()
    };
    // A client's enter message reaches the model a moment after the client shows in the list
    // (it comes on the client's own connection), so the model fetches both before the kick.
    let mut fetched = Vec::new();
    let fetch = |fetched: &mut Vec<Vec<Json>>, count: usize| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while fetched.len() < count && Instant::now() < deadline {
            if observe(&["hubnet-message-waiting?"]) != [json!(true)] {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            native.command(ws, "hubnet-fetch-message").unwrap();
            fetched.push(observe(&[
                "hubnet-message-source",
                "hubnet-enter-message?",
                "hubnet-exit-message?",
            ]));
        }
    };
    fetch(&mut fetched, 2);

    // A client that isn't logged in isn't kicked.
    assert!(!native.hubnet_kick(ws, "nobody-here").unwrap());
    assert!(native.hubnet_kick(ws, "ann").unwrap());
    hubnet_changed(&native, &["bob"]);
    let got = clients
        .call(
            "hubnet.receive",
            json!({ "client": ann, "timeoutMs": 3000 }),
            Duration::from_secs(60),
        )
        .unwrap();
    assert_eq!(got["dead"], json!(true), "{got}");
    let last = got["messages"].as_array().and_then(|m| m.last()).cloned();
    assert_eq!(
        last,
        Some(json!({ "kind": "ExitMessage", "text": "ExitMessage(Kicked from Control Center.)" })),
        "{got}"
    );
    assert_eq!(native.hubnet(ws).unwrap().unwrap().clients, ["bob"]);
    fetch(&mut fetched, 3);
    assert_eq!(
        fetched,
        [
            vec![json!("ann"), json!(true), json!(false)],
            vec![json!("bob"), json!(true), json!(false)],
            vec![json!("ann"), json!(false), json!(true)],
        ]
    );

    // A server started again tells of no clients; bob is shut down with it.
    native.command(ws, "hubnet-reset").unwrap();
    hubnet_changed(&native, &[]);
    let _ = clients.call(
        "hubnet.close",
        json!({ "client": bob, "reason": "" }),
        Duration::from_secs(10),
    );
    // NetLogo's bridge doesn't report NetLogo's HubNet.
    let on_netlogo = clients
        .open_string(&model())
        .expect("open on NetLogo")
        .workspace;
    assert_eq!(clients.hubnet(on_netlogo).unwrap(), None);
    let _ = native.dispose(ws);
    let _ = clients.shutdown();
}
