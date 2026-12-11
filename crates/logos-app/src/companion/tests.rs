use super::*;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

type Decided = (u64, Vec<u64>, Vec<u64>, String);

#[derive(Default)]
struct Fake {
    answers: Mutex<Vec<(u64, bool, String)>>,
    acts: Mutex<Vec<(u64, Action, String)>>,
    saved: Mutex<Vec<Device>>,
    /// Models with Remote control on. 2 is shared but not open.
    shared: Mutex<Vec<u64>>,
    redraws: Mutex<Vec<u64>>,
    sent: Mutex<Vec<(u64, String, String, String)>>,
    /// Each decision: the model, the edits approved and dismissed, and the phone.
    decided: Mutex<Vec<Decided>>,
    watched: Mutex<Vec<(u64, bool, String)>>,
    moved: Mutex<Vec<(u64, Vec<BlockMove>, String)>>,
    /// The chart each flow call named.
    charts: Mutex<Vec<(&'static str, Option<String>)>>,
}

impl Source for Fake {
    fn state(&self) -> Value {
        json!({ "experiments": [{ "name": "sweep", "done": 3, "total": 10 }],
                "approvals": [{ "id": 7, "summary": "Run the model" },
                              { "id": 8, "summary": "Edit the code" }] })
    }
    fn card(&self, card: u64) -> Option<(String, Vec<Category>)> {
        match card {
            7 => Some(("call".into(), vec![Category::Run])),
            8 => Some(("call".into(), vec![Category::Edit])),
            9 => Some(("connect".into(), vec![])),
            _ => None,
        }
    }
    fn answer(&self, card: u64, approve: bool, device: &str) -> Result<(), String> {
        if self.card(card).is_none() {
            return Err("That request has already ended.".into());
        }
        self.answers
            .lock()
            .unwrap()
            .push((card, approve, device.into()));
        Ok(())
    }
    fn devices_changed(&self, devices: &[Device]) {
        *self.saved.lock().unwrap() = devices.to_vec();
    }
    fn models(&self) -> Value {
        json!([{ "id": 1, "name": "Fire.nlogox", "running": false },
               { "id": 3, "name": "Private.nlogox", "running": false }])
    }
    fn shared(&self, id: u64) -> bool {
        self.shared.lock().unwrap().contains(&id)
    }
    // Model 3 is open but not shared: the companion, not the app, must keep it from phones.
    fn model(&self, id: u64) -> Result<Value, String> {
        match id {
            1 => Ok(json!({ "id": 1, "name": "Fire.nlogox", "info": "## WHAT IS IT?" })),
            3 => Ok(json!({ "id": 3, "name": "Private.nlogox", "info": "secret" })),
            _ => Err(format!("no open model {id}")),
        }
    }
    fn act(&self, id: u64, action: &Action, device: &str) -> Result<(), String> {
        if id != 1 && id != 3 {
            return Err(format!("no open model {id}"));
        }
        self.acts
            .lock()
            .unwrap()
            .push((id, action.clone(), device.into()));
        Ok(())
    }
    fn redraw(&self, id: u64) {
        self.redraws.lock().unwrap().push(id);
    }
    fn chats(&self, id: u64) -> Result<Value, String> {
        Ok(json!([{ "id": "20261029-120000-0001", "title": format!("chat of {id}") }]))
    }
    fn chat(&self, id: u64, session: Option<&str>) -> Result<Value, String> {
        Ok(json!({ "id": session.unwrap_or("latest"), "model": id, "items": [] }))
    }
    fn new_chat(&self, _id: u64) -> Result<String, String> {
        Ok("20261029-130000-0002".into())
    }
    // A chat called `edits` lets the assistant edit without asking.
    fn chat_mode(&self, _id: u64, session: &str) -> Result<(Mode, bool), String> {
        Ok(if session == "edits" {
            (Mode::AskBeforeRunningOrSpending, false)
        } else {
            (Mode::AskBeforeEveryChange, false)
        })
    }
    fn chat_send(&self, id: u64, session: &str, text: &str, device: &str) -> Result<(), String> {
        self.sent
            .lock()
            .unwrap()
            .push((id, session.into(), text.into(), device.into()));
        Ok(())
    }
    fn chat_stop(&self, session: &str) -> bool {
        session == "running"
    }
    fn code(&self, id: u64) -> Result<Value, String> {
        Ok(json!({ "model": id, "code": "to go\nend", "outline": [], "diagnostics": null }))
    }
    fn language(&self) -> Result<Value, String> {
        Ok(json!({ "commands": ["ask"], "reporters": ["count"] }))
    }
    fn flow(&self, id: u64, chart: Option<&str>) -> Result<Value, String> {
        self.charts
            .lock()
            .unwrap()
            .push(("flow", chart.map(Into::into)));
        Ok(json!({ "model": id, "diagram": { "blocks": [], "edges": [] }, "watching": false }))
    }
    fn flow_decide(
        &self,
        id: u64,
        chart: Option<&str>,
        approve: &[u64],
        dismiss: &[u64],
        device: &str,
    ) -> Result<Value, String> {
        self.charts
            .lock()
            .unwrap()
            .push(("decide", chart.map(Into::into)));
        self.decided
            .lock()
            .unwrap()
            .push((id, approve.to_vec(), dismiss.to_vec(), device.into()));
        Ok(json!({ "approved": [], "dismissed": [] }))
    }
    fn flow_watch(
        &self,
        id: u64,
        chart: Option<&str>,
        on: bool,
        device: &str,
    ) -> Result<(), String> {
        self.charts
            .lock()
            .unwrap()
            .push(("watch", chart.map(Into::into)));
        self.watched.lock().unwrap().push((id, on, device.into()));
        Ok(())
    }
    fn flow_move(
        &self,
        id: u64,
        chart: Option<&str>,
        moves: &[BlockMove],
        device: &str,
    ) -> Result<(), String> {
        self.charts
            .lock()
            .unwrap()
            .push(("move", chart.map(Into::into)));
        if moves.iter().any(|m| m.id == "var:FIRES:AGE") {
            return Err("Only a block, not a row of one, can be moved.".into());
        }
        self.moved
            .lock()
            .unwrap()
            .push((id, moves.to_vec(), device.into()));
        Ok(())
    }
}

fn loopback() -> Vec<IpAddr> {
    vec![IpAddr::from([127, 0, 0, 1])]
}

struct Setup {
    fake: Arc<Fake>,
    hub: Arc<Hub>,
    c: Arc<Companion>,
    port: u16,
    _dir: tempfile::TempDir,
}

fn setup(devices: Vec<Device>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(Fake::default());
    *fake.shared.lock().unwrap() = vec![1, 2];
    let hub = Arc::new(Hub::default());
    let c = Companion::new(
        fake.clone(),
        devices,
        hub.clone(),
        dir.path().to_path_buf(),
        loopback,
    );
    c.start("127.0.0.1", 0).unwrap();
    let port = c.port().unwrap();
    Setup {
        fake,
        hub,
        c,
        port,
        _dir: dir,
    }
}

fn client(ca: &[u8]) -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(CertificateDer::from(ca.to_vec())).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

fn request(method: &str, path: &str, token: Option<&str>, body: &str) -> String {
    let auth = token
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    format!(
        "{method} {path} HTTP/1.1\r\nHost: x\r\n{auth}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn parse(out: &[u8]) -> (u16, String) {
    let out = String::from_utf8_lossy(out);
    let code = out[9..12].parse().unwrap();
    let body = out.split_once("\r\n\r\n").unwrap().1.to_owned();
    (code, body)
}

impl Setup {
    fn ca(&self) -> Vec<u8> {
        self.c.authority().unwrap().der().to_vec()
    }

    fn tls(&self) -> rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
        let name = ServerName::IpAddress(IpAddr::from([127, 0, 0, 1]).into());
        let conn = rustls::ClientConnection::new(client(&self.ca()), name).unwrap();
        let tcp = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        rustls::StreamOwned::new(conn, tcp)
    }

    /// Sends one request over HTTPS and returns the status and the body.
    fn call(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
        let mut s = self.tls();
        s.write_all(request(method, path, token, body).as_bytes())
            .unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        parse(&out)
    }

    /// The same over plain HTTP.
    fn plain(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.write_all(request(method, path, token, body).as_bytes())
            .unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let code = String::from_utf8_lossy(&out[9..12]).parse().unwrap();
        (code, out[at + 4..].to_vec())
    }

    fn pair(&self, name: &str) -> String {
        self.c.new_pairing();
        let code = self
            .c
            .pairing
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .code
            .clone();
        let body = json!({ "code": code, "name": name }).to_string();
        let (status, reply) = self.call("POST", "/api/pair", None, &body);
        assert_eq!(status, 200, "{reply}");
        serde_json::from_str::<Value>(&reply).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    fn id_of(&self, name: &str) -> String {
        let d = self.c.devices.lock().unwrap();
        d.iter().find(|d| d.name == name).unwrap().id.clone()
    }
}

/// Every call that needs a paired phone, with a body it accepts.
const PAIRED_CALLS: &[(&str, &str, &str)] = &[
    ("GET", "/api/state", ""),
    ("POST", "/api/answer", r#"{"card":7,"approve":false}"#),
    ("GET", "/api/events", ""),
    ("GET", "/api/models", ""),
    ("GET", "/api/model?id=1", ""),
    ("POST", "/api/act", r#"{"id":1,"action":"step"}"#),
    ("GET", "/api/view?id=1", ""),
    ("GET", "/api/chats?id=1", ""),
    ("GET", "/api/chat?id=1", ""),
    (
        "POST",
        "/api/chat/send",
        r#"{"id":1,"text":"Why does dust rise?"}"#,
    ),
    ("POST", "/api/chat/stop", r#"{"id":1,"session":"running"}"#),
    ("GET", "/api/code?id=1", ""),
    ("GET", "/api/language", ""),
    ("GET", "/api/flow?id=1", ""),
    ("POST", "/api/flow/decide", r#"{"id":1,"dismiss":[4]}"#),
    ("POST", "/api/flow/watch", r#"{"id":1,"on":true}"#),
    (
        "POST",
        "/api/flow/move",
        r#"{"id":1,"blocks":[{"id":"proc:GO","x":8,"y":16}]}"#,
    ),
    ("POST", "/api/forget", ""),
];

#[test]
fn pairs_reads_answers_and_forgets() {
    let t = setup(Vec::new());
    let (code, page) = t.call("GET", "/", None, "");
    assert_eq!(code, 200);
    assert!(page.contains("mobile.js"));
    // A wrong code doesn't pair.
    let bad = json!({ "code": "0".repeat(64), "name": "x" }).to_string();
    assert_eq!(t.call("POST", "/api/pair", None, &bad).0, 403);

    t.c.new_pairing();
    let pairing = t.c.pairing.lock().unwrap().as_ref().unwrap().code.clone();
    let body = json!({ "code": pairing, "name": "Test phone" }).to_string();
    let (code, reply) = t.call("POST", "/api/pair", None, &body);
    assert_eq!(code, 200, "{reply}");
    let token = serde_json::from_str::<Value>(&reply).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(token.len(), 64);
    // The code works once, and the token is kept only as its hash.
    assert_eq!(t.call("POST", "/api/pair", None, &body).0, 403);
    let saved = t.fake.saved.lock().unwrap().clone();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].token_hash, hash(&token));
    assert_eq!(saved[0].level, Level::View, "a new phone may only view");
    assert!(!serde_json::to_string(&saved).unwrap().contains(&token));

    let (code, state) = t.call("GET", "/api/state", Some(&token), "");
    assert_eq!(code, 200);
    let state: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["experiments"][0]["done"], 3);
    assert_eq!(state["device"], "Test phone");
    assert_eq!(state["level"], "view");
    assert!(
        t.c.status(None).devices[0].last_seen_ms.is_some(),
        "last seen is kept"
    );
    let (code, models) = t.call("GET", "/api/models", Some(&token), "");
    assert_eq!(code, 200);
    assert!(models.contains("Fire.nlogox"));
    let (code, model) = t.call("GET", "/api/model?id=1", Some(&token), "");
    assert_eq!(code, 200);
    assert!(model.contains("WHAT IS IT"));
    assert_eq!(t.call("GET", "/api/model?id=2", Some(&token), "").0, 404);
    assert_eq!(t.call("GET", "/api/model", Some(&token), "").0, 400);

    // Rejecting is always allowed; an ended card is a conflict.
    let no = json!({ "card": 7, "approve": false }).to_string();
    assert_eq!(t.call("POST", "/api/answer", Some(&token), &no).0, 200);
    let gone = json!({ "card": 5, "approve": true }).to_string();
    assert_eq!(t.call("POST", "/api/answer", Some(&token), &gone).0, 409);
    assert_eq!(
        t.fake.answers.lock().unwrap().as_slice(),
        [(7, false, "Test phone".to_owned())]
    );

    assert_eq!(t.call("POST", "/api/forget", Some(&token), "").0, 200);
    assert_eq!(t.call("GET", "/api/state", Some(&token), "").0, 401);
    assert!(t.fake.saved.lock().unwrap().is_empty());
    t.c.stop();
    assert!(t.c.port().is_none());
}

#[test]
fn every_paired_call_needs_a_paired_phone() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    t.c.set_level(&t.id_of("Phone"), Level::Edit);
    let stranger = new_token();
    for (method, path, body) in PAIRED_CALLS {
        assert_eq!(
            t.call(method, path, None, body).0,
            401,
            "{path} without a token"
        );
        assert_eq!(
            t.call(method, path, Some(&stranger), body).0,
            401,
            "{path} from an unpaired phone"
        );
    }
    // Removed in Settings: every call is refused from then on.
    t.c.revoke(&t.id_of("Phone"));
    for (method, path, body) in PAIRED_CALLS {
        assert_eq!(
            t.call(method, path, Some(&token), body).0,
            401,
            "{path} after the phone was removed"
        );
    }
    assert!(t.fake.acts.lock().unwrap().is_empty());
    assert!(t.fake.answers.lock().unwrap().is_empty());
}

#[test]
fn plain_http_serves_only_the_first_visit() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    t.c.set_level(&t.id_of("Phone"), Level::Edit);
    let (code, page) = t.plain("GET", "/", None, "");
    assert_eq!(code, 200);
    assert!(String::from_utf8_lossy(&page).contains("certificate"));
    let (code, der) = t.plain("GET", CA_PATH, None, "");
    assert_eq!(code, 200);
    assert_eq!(der, t.ca());
    // Nothing of the API, even with a good token, and no pairing.
    for (method, path, body) in PAIRED_CALLS {
        assert_eq!(t.plain(method, path, Some(&token), body).0, 403, "{path}");
    }
    t.c.new_pairing();
    let code = t.c.pairing.lock().unwrap().as_ref().unwrap().code.clone();
    let body = json!({ "code": code }).to_string();
    assert_eq!(t.plain("POST", "/api/pair", None, &body).0, 403);
    assert!(
        t.c.pairing.lock().unwrap().is_some(),
        "the code still works"
    );
    assert_eq!(t.plain("GET", "/mobile.js", None, "").0, 404);
    // The app installs from the HTTPS address only.
    for path in ["/manifest.webmanifest", "/icon.png", "/icon-square.png"] {
        assert_eq!(t.plain("GET", path, None, "").0, 404, "{path}");
        assert_eq!(t.call("GET", path, None, "").0, 200, "{path}");
    }
    assert!(t.fake.acts.lock().unwrap().is_empty());
    assert!(t.fake.answers.lock().unwrap().is_empty());
    assert_eq!(t.c.devices.lock().unwrap().len(), 1);
}

#[test]
fn levels_decide_what_a_phone_does() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    let id = t.id_of("Phone");
    let step = r#"{"id":1,"action":"step"}"#;
    let speed = r#"{"id":1,"action":"speed","value":30}"#;
    let set = r#"{"id":1,"action":"set","index":3,"value":{"kind":"number","value":50}}"#;
    let approve = |card: u64| json!({ "card": card, "approve": true }).to_string();

    // View: reads, rejects, nothing else.
    assert_eq!(t.call("POST", "/api/act", Some(&token), step).0, 403);
    assert_eq!(t.call("POST", "/api/act", Some(&token), speed).0, 403);
    assert_eq!(t.call("POST", "/api/act", Some(&token), set).0, 403);
    assert_eq!(
        t.call("POST", "/api/answer", Some(&token), &approve(7)).0,
        403
    );
    assert!(t.fake.acts.lock().unwrap().is_empty());

    // View and run: runs and changes settings; approves cards that don't edit.
    t.c.set_level(&id, Level::Run);
    assert_eq!(t.fake.saved.lock().unwrap()[0].level, Level::Run, "saved");
    assert_eq!(t.call("POST", "/api/act", Some(&token), step).0, 200);
    assert_eq!(t.call("POST", "/api/act", Some(&token), set).0, 200);
    assert_eq!(
        t.call(
            "POST",
            "/api/act",
            Some(&token),
            r#"{"id":2,"action":"stop"}"#
        )
        .0,
        409
    );
    assert_eq!(
        t.call("POST", "/api/act", Some(&token), r#"{"id":1}"#).0,
        400
    );
    assert_eq!(
        t.call("POST", "/api/answer", Some(&token), &approve(7)).0,
        200
    );
    assert_eq!(
        t.call("POST", "/api/answer", Some(&token), &approve(8)).0,
        403
    );
    assert_eq!(
        t.call("POST", "/api/answer", Some(&token), &approve(9)).0,
        403
    );

    // Edit: also cards that edit, and connections.
    t.c.set_level(&id, Level::Edit);
    assert_eq!(
        t.call("POST", "/api/answer", Some(&token), &approve(8)).0,
        200
    );
    assert_eq!(
        t.call("POST", "/api/answer", Some(&token), &approve(9)).0,
        200
    );

    let acts = t.fake.acts.lock().unwrap().clone();
    assert_eq!(
        acts,
        [
            (1, Action::Step, "Phone".to_owned()),
            (
                1,
                Action::Set {
                    index: 3,
                    value: WidgetValue::Number(50.0)
                },
                "Phone".to_owned()
            ),
        ]
    );
    let approved: Vec<u64> = t.fake.answers.lock().unwrap().iter().map(|a| a.0).collect();
    assert_eq!(approved, [7, 8, 9]);
}

#[test]
fn only_models_with_remote_control_reach_a_phone() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    t.c.set_level(&t.id_of("Phone"), Level::Edit);
    let (code, list) = t.call("GET", "/api/models", Some(&token), "");
    assert_eq!(code, 200);
    assert!(list.contains("Fire.nlogox"));
    assert!(!list.contains("Private"), "{list}");
    let (code, reply) = t.call("GET", "/api/model?id=3", Some(&token), "");
    assert_eq!(code, 404);
    assert!(!reply.contains("secret"));
    let stop = r#"{"id":3,"action":"stop"}"#;
    assert_eq!(t.call("POST", "/api/act", Some(&token), stop).0, 403);
    assert!(t.fake.acts.lock().unwrap().is_empty());

    // Its events aren't sent either.
    let mut s = t.tls();
    s.write_all(request("GET", "/api/events", Some(&token), "").as_bytes())
        .unwrap();
    let mut seen = Vec::new();
    let mut buf = [0u8; 4096];
    while !String::from_utf8_lossy(&seen).contains(": connected") {
        let n = s.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    t.hub
        .publish("model-ticks", &json!({ "model": 3, "ticks": 99 }));
    t.hub.publish("approval-done", &json!({ "id": 7 }));
    t.hub
        .publish("model-ticks", &json!({ "model": 1, "ticks": 5 }));
    while !String::from_utf8_lossy(&seen).contains("\"ticks\":5") {
        let n = s.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    let text = String::from_utf8_lossy(&seen).into_owned();
    assert!(!text.contains("99"), "{text}");
    assert!(
        text.contains("approval-done"),
        "events about no model still go"
    );

    // Turning Remote control off takes the model away at once.
    t.fake.shared.lock().unwrap().retain(|&m| m != 1);
    assert_eq!(t.call("GET", "/api/model?id=1", Some(&token), "").0, 404);
    assert!(
        !t.call("GET", "/api/models", Some(&token), "")
            .1
            .contains("Fire")
    );
    t.c.revoke(&t.id_of("Phone"));
}

#[test]
fn a_level_never_grants_spending_or_network_access() {
    for level in [Level::View, Level::Run, Level::Edit] {
        let s = phone_session(level);
        for c in [Category::Spend, Category::Network] {
            assert_eq!(policy::decide(&s, &[Category::Read, c]), Decision::Refuse);
        }
    }
    assert_eq!(
        policy::decide(&phone_session(Level::Run), &[Category::Edit]),
        Decision::Refuse
    );
}

#[test]
fn events_stream_until_the_phone_is_removed() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    let mut s = t.tls();
    s.write_all(request("GET", "/api/events", Some(&token), "").as_bytes())
        .unwrap();
    let mut seen = Vec::new();
    let mut buf = [0u8; 4096];
    while !String::from_utf8_lossy(&seen).contains(": connected") {
        let n = s.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    assert!(String::from_utf8_lossy(&seen).starts_with("HTTP/1.1 200"));
    t.hub.publish("settings-changed", &json!({ "secret": 1 }));
    t.hub
        .publish("model-ticks", &json!({ "model": 1, "ticks": 5 }));
    while !String::from_utf8_lossy(&seen).contains("\"ticks\":5") {
        let n = s.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    let text = String::from_utf8_lossy(&seen).into_owned();
    assert!(text.contains("event: model-ticks\ndata: {"));
    assert!(
        !text.contains("settings-changed"),
        "only the phone's events"
    );

    // A fourth stream from the same phone is refused.
    let mut others: Vec<_> = (0..2)
        .map(|_| {
            let mut o = t.tls();
            o.write_all(request("GET", "/api/events", Some(&token), "").as_bytes())
                .unwrap();
            let n = o.read(&mut buf).unwrap();
            assert!(String::from_utf8_lossy(&buf[..n]).contains("200 OK"));
            o
        })
        .collect();
    assert_eq!(t.call("GET", "/api/events", Some(&token), "").0, 429);

    // Removing the phone ends its streams.
    t.c.revoke(&t.id_of("Phone"));
    let mut rest = Vec::new();
    let _ = s.read_to_end(&mut rest);
    for o in &mut others {
        let _ = o.read_to_end(&mut rest);
    }
    assert!(t.hub.subscribers.lock().unwrap().is_empty());
}

#[test]
fn the_authority_is_kept_and_limited_to_private_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let a = Authority::load_or_make(dir.path()).unwrap();
    let b = Authority::load_or_make(dir.path()).unwrap();
    assert_eq!(a.der(), b.der(), "made once, then loaded");
    assert_eq!(a.fingerprint(), b.fingerprint());
    assert_eq!(a.fingerprint().len(), 32 * 3 - 1);

    let mut roots = rustls::RootCertStore::empty();
    roots.add(CertificateDer::from(a.der().to_vec())).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier =
        rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
            .build()
            .unwrap();
    let check = |ip: [u8; 4]| {
        let ip = IpAddr::from(ip);
        // A server certificate signed after a restart, by the authority loaded from disk.
        let leaf = b.leaf(&[ip]).unwrap();
        verifier.verify_server_cert(
            &leaf.cert[0],
            &[],
            &ServerName::IpAddress(ip.into()),
            &[],
            UnixTime::now(),
        )
    };
    assert!(check([192, 168, 1, 20]).is_ok());
    assert!(check([10, 0, 0, 5]).is_ok());
    assert!(check([172, 20, 1, 1]).is_ok());
    // Outside its name constraints, a certificate it signed is not trusted.
    assert!(check([8, 8, 8, 8]).is_err());
    assert!(check([172, 32, 0, 1]).is_err());
}

#[test]
fn expired_codes_and_large_requests() {
    let t = setup(Vec::new());
    t.c.pairing.lock().unwrap().as_mut().unwrap().expires = Instant::now();
    let code = t.c.pairing.lock().unwrap().as_ref().unwrap().code.clone();
    let body = json!({ "code": code }).to_string();
    assert_eq!(t.call("POST", "/api/pair", None, &body).0, 403);
    assert!(t.c.status(None).pair_url.is_none());
    t.c.new_pairing();
    let s = t.c.status(Some([192, 168, 1, 5].into()));
    assert!(
        s.pair_url
            .unwrap()
            .starts_with(&format!("http://192.168.1.5:{}/#", t.port))
    );
    assert_eq!(s.url.unwrap(), format!("https://192.168.1.5:{}/", t.port));
    assert!(s.pair_qr.unwrap().contains("<svg"));
    assert!(s.ca_fingerprint.is_some());
    // Oversized requests are refused before they are read.
    let mut st = t.tls();
    st.write_all(b"POST /api/pair HTTP/1.1\r\nContent-Length: 999999\r\n\r\n")
        .unwrap();
    let mut out = Vec::new();
    st.read_to_end(&mut out).unwrap();
    assert_eq!(parse(&out).0, 413);
}

#[test]
fn devices_from_before_levels_may_only_view() {
    let old = r#"{"id":"abc","name":"Old phone","tokenHash":"00","pairedMs":1}"#;
    let d: Device = serde_json::from_str(old).unwrap();
    assert_eq!(d.level, Level::View);
}

/// A rendered view frame as the session sends it (`session::encode_view`), all red.
fn view_frame(ticks: f64, width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![1u8, 0, 0, 0, 0, 0, 0, 0];
    out.extend_from_slice(&7u64.to_le_bytes());
    out.extend_from_slice(&ticks.to_le_bytes());
    out.extend_from_slice(&0f64.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    for _ in 0..width * height {
        out.extend_from_slice(&[255, 0, 0, 255]);
    }
    out
}

/// Opens a live view and reads its head; the stream follows.
fn open_view(
    t: &Setup,
    path: &str,
    token: &str,
) -> (
    u16,
    rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
) {
    let mut s = t.tls();
    s.write_all(request("GET", path, Some(token), "").as_bytes())
        .unwrap();
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut b).unwrap();
        head.push(b[0]);
    }
    let code = String::from_utf8_lossy(&head[9..12]).parse().unwrap();
    (code, s)
}

/// The next message of a live view, after any heartbeats.
fn next_message(s: &mut impl Read) -> Vec<u8> {
    loop {
        let mut n = [0u8; 4];
        s.read_exact(&mut n).unwrap();
        let n = u32::from_le_bytes(n) as usize;
        if n == 0 {
            continue;
        }
        let mut m = vec![0u8; n];
        s.read_exact(&mut m).unwrap();
        return m;
    }
}

/// The next rendered frame of a live view: ticks, width, height and the JPEG.
fn next_frame(s: &mut impl Read) -> (f64, u32, u32, Vec<u8>) {
    loop {
        let m = next_message(s);
        if m[0] != PICTURE {
            continue;
        }
        let ticks = f64::from_le_bytes(m[8..16].try_into().unwrap());
        let w = u32::from_le_bytes(m[16..20].try_into().unwrap());
        let h = u32::from_le_bytes(m[20..24].try_into().unwrap());
        return (ticks, w, h, m[24..].to_vec());
    }
}

#[test]
fn the_live_view_sends_capped_frames_of_shared_models_only() {
    let t = setup(Vec::new());
    // With no phone's app open, no frame is kept.
    t.hub.offer_frame(1, &view_frame(0.0, 40, 30));
    assert!(t.hub.views.lock().unwrap().is_empty());

    let token = t.pair("Phone");
    assert_eq!(t.call("GET", "/api/view?id=3", Some(&token), "").0, 404);
    assert_eq!(t.call("GET", "/api/view", Some(&token), "").0, 400);
    let (code, mut s) = open_view(&t, "/api/view?id=1&fps=2", &token);
    assert_eq!(code, 200);

    // The model sends frames far faster than the phone asked for.
    let feeding = Arc::new(AtomicBool::new(true));
    // Held by the test while it offers frames itself, so the feeder offers none then.
    let pause = Arc::new(Mutex::new(()));
    let feeder = {
        let (hub, feeding, pause) = (t.hub.clone(), feeding.clone(), pause.clone());
        std::thread::spawn(move || {
            let mut ticks = 0.0;
            while feeding.load(Ordering::Relaxed) {
                ticks += 1.0;
                {
                    let _free = pause.lock().unwrap();
                    hub.offer_frame(1, &view_frame(ticks, 40, 30));
                    hub.offer_frame(3, &view_frame(ticks, 40, 30));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    };
    let start = Instant::now();
    let frames: Vec<_> = (0..3).map(|_| next_frame(&mut s)).collect();
    // Two frames a second: the third comes a second after the first, at least.
    assert!(
        start.elapsed() >= Duration::from_millis(900),
        "{:?}",
        start.elapsed()
    );
    for (ticks, w, h, jpeg) in &frames {
        assert!(*ticks >= 1.0);
        assert_eq!((*w, *h), (40, 30));
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "a JPEG");
    }
    // A frame offered while the view waits out its gap isn't queued: the view sends the
    // latest. The test offers a burst itself, so it doesn't depend on how fast a loaded
    // machine runs the feeder. The view can't have sent again until a gap after its last
    // send, which was before the test read it; a burst that took longer than that to offer
    // (the test thread stalled) proves nothing, so the round is run again.
    {
        let _quiet = pause.lock().unwrap();
        let mut proved = false;
        for round in 1..=20 {
            let base = 1_000_000.0 * f64::from(round);
            t.hub.offer_frame(1, &view_frame(base, 40, 30));
            while next_frame(&mut s).0 != base {}
            let sent = Instant::now();
            for n in 1..=10 {
                t.hub
                    .offer_frame(1, &view_frame(base + f64::from(n), 40, 30));
            }
            let offered_in = sent.elapsed();
            let next = next_frame(&mut s).0;
            if offered_in < Duration::from_millis(400) {
                assert_eq!(next, base + 10.0, "the latest frame, not the next");
                proved = true;
                break;
            }
        }
        assert!(
            proved,
            "the machine was too busy to offer ten frames in 400 ms"
        );
    }
    assert!(t.fake.redraws.lock().unwrap().contains(&1));

    // Overlay samples pass on as the view stream has them.
    let sample = [vec![OVERLAYS, 0, 0, 0, 0, 0, 0, 0], vec![9; 40]].concat();
    t.hub.offer_frame(1, &sample);
    loop {
        let m = next_message(&mut s);
        if m[0] == OVERLAYS {
            assert_eq!(m, sample);
            break;
        }
    }
    // Agent state (kind 2) isn't kept.
    t.hub.offer_frame(1, &[2, 0, 0, 0, 0, 0, 0, 0]);
    assert!(!t.hub.views.lock().unwrap().contains_key(&(1, 2)));

    // Two live views at once; a third is refused.
    let (code, mut other) = open_view(&t, "/api/view?id=1", &token);
    assert_eq!(code, 200);
    next_frame(&mut other);
    assert_eq!(t.call("GET", "/api/view?id=1", Some(&token), "").0, 429);

    // Turning Remote control off ends the views of that model.
    t.fake.shared.lock().unwrap().clear();
    let mut rest = Vec::new();
    let _ = other.read_to_end(&mut rest);
    let _ = s.read_to_end(&mut rest);
    feeding.store(false, Ordering::Relaxed);
    feeder.join().unwrap();
    assert!(t.hub.watchers.lock().unwrap().is_empty());

    // Removing the phone ends its view.
    t.fake.shared.lock().unwrap().push(1);
    let (code, mut s) = open_view(&t, "/api/view?id=1", &token);
    assert_eq!(code, 200);
    t.c.revoke(&t.id_of("Phone"));
    let _ = s.read_to_end(&mut rest);
    assert!(t.hub.watchers.lock().unwrap().is_empty());
    assert!(t.hub.views.lock().unwrap().is_empty());
}

#[test]
fn a_phone_reads_and_sends_to_chats_by_its_level() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    let id = t.id_of("Phone");
    let send = |session: &str| {
        json!({ "id": 1, "session": session, "text": "Why does dust rise?" }).to_string()
    };
    let new = r#"{"id":1,"text":"Start here"}"#;
    let stop = r#"{"id":1,"session":"running"}"#;

    // View: reads chats, sends and stops nothing.
    assert_eq!(t.call("GET", "/api/chats?id=1", Some(&token), "").0, 200);
    let (code, chat) = t.call("GET", "/api/chat?id=1&session=abc-1", Some(&token), "");
    assert_eq!((code, chat.contains("abc-1")), (200, true));
    assert_eq!(
        t.call("POST", "/api/chat/send", Some(&token), &send("abc-1"))
            .0,
        403
    );
    assert_eq!(t.call("POST", "/api/chat/send", Some(&token), new).0, 403);
    assert_eq!(t.call("POST", "/api/chat/stop", Some(&token), stop).0, 403);

    // View and run: sends to a chat that asks before every change, not to one that edits
    // without asking.
    t.c.set_level(&id, Level::Run);
    assert_eq!(
        t.call("POST", "/api/chat/send", Some(&token), &send("abc-1"))
            .0,
        200
    );
    assert_eq!(
        t.call("POST", "/api/chat/send", Some(&token), &send("edits"))
            .0,
        403
    );
    let (code, reply) = t.call("POST", "/api/chat/send", Some(&token), new);
    assert_eq!(code, 200);
    assert!(
        reply.contains("20261029-130000-0002"),
        "a new chat's id: {reply}"
    );
    let (code, reply) = t.call("POST", "/api/chat/stop", Some(&token), stop);
    assert_eq!((code, reply.as_str()), (200, r#"{"stopped":true}"#));

    // Edit: that one too.
    t.c.set_level(&id, Level::Edit);
    assert_eq!(
        t.call("POST", "/api/chat/send", Some(&token), &send("edits"))
            .0,
        200
    );
    let sent = t.fake.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        sent[0],
        (
            1,
            "abc-1".into(),
            "Why does dust rise?".into(),
            "Phone".into()
        )
    );

    // A chat's id names a file: nothing else is passed on.
    for bad in ["../x", "a/b", "a b", ""] {
        assert_eq!(
            t.call("POST", "/api/chat/send", Some(&token), &send(bad)).0,
            400,
            "{bad}"
        );
    }
    assert_eq!(
        t.call("GET", "/api/chat?id=1&session=..%2Fx", Some(&token), "")
            .0,
        400
    );
    let empty = r#"{"id":1,"session":"abc-1","text":"  "}"#;
    assert_eq!(t.call("POST", "/api/chat/send", Some(&token), empty).0, 400);
    let long = json!({ "id": 1, "text": "x".repeat(MAX_CHAT_TEXT + 1) }).to_string();
    assert_eq!(t.call("POST", "/api/chat/send", Some(&token), &long).0, 400);

    // A model without Remote control: no chats, no messages.
    assert_eq!(t.call("GET", "/api/chats?id=3", Some(&token), "").0, 404);
    assert_eq!(t.call("GET", "/api/chat?id=3", Some(&token), "").0, 404);
    let other = r#"{"id":3,"text":"hello"}"#;
    assert_eq!(t.call("POST", "/api/chat/send", Some(&token), other).0, 403);
    assert_eq!(t.fake.sent.lock().unwrap().len(), 3);
}

#[test]
fn a_phone_reads_code_and_the_flowchart_and_decides_chart_edits_by_its_level() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    let id = t.id_of("Phone");
    let decide = |a: &[u64], d: &[u64]| json!({ "id": 1, "approve": a, "dismiss": d }).to_string();
    let watch = r#"{"id":1,"on":true}"#;

    // View: reads the code, NetLogo's names and the chart; dismisses chart edits, approves
    // none, and doesn't watch the flow.
    let (code, reply) = t.call("GET", "/api/code?id=1", Some(&token), "");
    assert_eq!((code, reply.contains("to go")), (200, true));
    assert_eq!(t.call("GET", "/api/language", Some(&token), "").0, 200);
    let (code, reply) = t.call("GET", "/api/flow?id=1", Some(&token), "");
    assert_eq!((code, reply.contains("diagram")), (200, true));
    assert_eq!(
        t.call("POST", "/api/flow/decide", Some(&token), &decide(&[], &[4]))
            .0,
        200
    );
    assert_eq!(
        t.call("POST", "/api/flow/decide", Some(&token), &decide(&[3], &[]))
            .0,
        403
    );
    assert_eq!(
        t.call("POST", "/api/flow/watch", Some(&token), watch).0,
        403
    );

    // View and run: watches the flow; still approves no chart edits.
    t.c.set_level(&id, Level::Run);
    assert_eq!(
        t.call("POST", "/api/flow/watch", Some(&token), watch).0,
        200
    );
    assert_eq!(
        t.call(
            "POST",
            "/api/flow/decide",
            Some(&token),
            &decide(&[3], &[4])
        )
        .0,
        403
    );

    // Edit: approves them.
    t.c.set_level(&id, Level::Edit);
    assert_eq!(
        t.call("POST", "/api/flow/decide", Some(&token), &decide(&[3], &[]))
            .0,
        200
    );
    assert_eq!(
        *t.fake.decided.lock().unwrap(),
        vec![
            (1, vec![], vec![4], "Phone".into()),
            (1, vec![3], vec![], "Phone".into())
        ]
    );
    assert_eq!(
        *t.fake.watched.lock().unwrap(),
        vec![(1, true, "Phone".into())]
    );

    // Too many at once, or not a list of numbers: refused.
    let many: Vec<u64> = (0..=MAX_CHART_EDITS as u64).collect();
    assert_eq!(
        t.call(
            "POST",
            "/api/flow/decide",
            Some(&token),
            &decide(&many, &[])
        )
        .0,
        400
    );
    let bad = r#"{"id":1,"approve":["go"]}"#;
    assert_eq!(t.call("POST", "/api/flow/decide", Some(&token), bad).0, 400);

    // A model without Remote control: no code, no chart, nothing decided or watched.
    assert_eq!(t.call("GET", "/api/code?id=3", Some(&token), "").0, 404);
    assert_eq!(t.call("GET", "/api/flow?id=3", Some(&token), "").0, 404);
    let other = r#"{"id":3,"approve":[3]}"#;
    assert_eq!(
        t.call("POST", "/api/flow/decide", Some(&token), other).0,
        403
    );
    let other = r#"{"id":3,"on":true}"#;
    assert_eq!(
        t.call("POST", "/api/flow/watch", Some(&token), other).0,
        403
    );
    assert_eq!(t.fake.decided.lock().unwrap().len(), 2);
    assert_eq!(t.fake.watched.lock().unwrap().len(), 1);
}

#[test]
fn a_phone_names_the_chart_it_reads_decides_watches_and_moves() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    t.c.set_level(&t.id_of("Phone"), Level::Edit);
    let calls = [
        (
            "GET",
            "/api/flow?id=1&chart=Fish%20market%20%C3%A9t%C3%A9",
            "",
        ),
        ("GET", "/api/flow?id=1", ""),
        (
            "POST",
            "/api/flow/decide",
            r#"{"id":1,"chart":"Fish market été","dismiss":[4]}"#,
        ),
        (
            "POST",
            "/api/flow/watch",
            r#"{"id":1,"chart":"Fish market été","on":true}"#,
        ),
        (
            "POST",
            "/api/flow/move",
            r#"{"id":1,"chart":"Fish market été","blocks":[{"id":"proc:GO","x":0,"y":0}]}"#,
        ),
    ];
    for (method, path, body) in calls {
        assert_eq!(t.call(method, path, Some(&token), body).0, 200, "{path}");
    }
    let named = Some("Fish market été".to_string());
    assert_eq!(
        *t.fake.charts.lock().unwrap(),
        vec![
            ("flow", named.clone()),
            ("flow", None),
            ("decide", named.clone()),
            ("watch", named.clone()),
            ("move", named),
        ]
    );

    // A name over several lines, or longer than any chart's: refused before Logos looks.
    let long = "a".repeat(MAX_CHART_NAME + 1);
    let bad = [
        (
            "GET",
            "/api/flow?id=1&chart=a%0Ab".to_string(),
            String::new(),
        ),
        ("GET", format!("/api/flow?id=1&chart={long}"), String::new()),
        (
            "POST",
            "/api/flow/decide".into(),
            json!({ "id": 1, "chart": long, "dismiss": [4] }).to_string(),
        ),
        (
            "POST",
            "/api/flow/watch".into(),
            json!({ "id": 1, "chart": "a\nb", "on": true }).to_string(),
        ),
        (
            "POST",
            "/api/flow/move".into(),
            json!({ "id": 1, "chart": long, "blocks": [{ "id": "proc:GO", "x": 0, "y": 0 }] })
                .to_string(),
        ),
    ];
    for (method, path, body) in &bad {
        assert_eq!(
            t.call(method, path, Some(&token), body).0,
            400,
            "{path} {body}"
        );
    }
    assert_eq!(t.fake.charts.lock().unwrap().len(), 5);
}

#[test]
fn only_a_phone_at_edit_moves_flowchart_blocks() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    let id = t.id_of("Phone");
    let go = r#"{"id":1,"blocks":[{"id":"proc:GO","x":120,"y":-48}]}"#;

    for level in [Level::View, Level::Run] {
        t.c.set_level(&id, level);
        let (code, reply) = t.call("POST", "/api/flow/move", Some(&token), go);
        assert_eq!(
            (code, reply.contains("needs Edit")),
            (403, true),
            "{level:?}"
        );
    }
    t.c.set_level(&id, Level::Edit);
    assert_eq!(t.call("POST", "/api/flow/move", Some(&token), go).0, 200);
    let moved = t.fake.moved.lock().unwrap().clone();
    assert_eq!(
        moved,
        vec![(
            1,
            vec![BlockMove {
                id: "proc:GO".into(),
                x: 120.0,
                y: -48.0
            }],
            "Phone".into()
        )]
    );

    // Nothing, too many, too far, not a number, or not a block: refused.
    let many: Vec<Value> = (0..=MAX_MOVES)
        .map(|i| json!({ "id": format!("proc:P{i}"), "x": 0, "y": 0 }))
        .collect();
    for bad in [
        json!({ "id": 1, "blocks": [] }).to_string(),
        json!({ "id": 1, "blocks": many }).to_string(),
        json!({ "id": 1, "blocks": [{ "id": "proc:GO", "x": 1e9, "y": 0 }] }).to_string(),
        r#"{"id":1,"blocks":[{"id":"proc:GO","x":"left","y":0}]}"#.into(),
        json!({ "id": 1, "blocks": [{ "id": "", "x": 0, "y": 0 }] }).to_string(),
    ] {
        assert_eq!(
            t.call("POST", "/api/flow/move", Some(&token), &bad).0,
            400,
            "{bad}"
        );
    }
    let row = r#"{"id":1,"blocks":[{"id":"var:FIRES:AGE","x":0,"y":0}]}"#;
    assert_eq!(t.call("POST", "/api/flow/move", Some(&token), row).0, 409);

    // A model without Remote control: not moved.
    let other = r#"{"id":3,"blocks":[{"id":"proc:GO","x":0,"y":0}]}"#;
    assert_eq!(t.call("POST", "/api/flow/move", Some(&token), other).0, 403);
    assert_eq!(t.fake.moved.lock().unwrap().len(), 1);
}

#[test]
fn chart_events_tell_a_phone_only_which_shared_model_changed() {
    let t = setup(Vec::new());
    let token = t.pair("Phone");
    let mut s = t.tls();
    s.write_all(request("GET", "/api/events", Some(&token), "").as_bytes())
        .unwrap();
    let mut seen = Vec::new();
    let mut buf = [0u8; 4096];
    while !String::from_utf8_lossy(&seen).contains(": connected") {
        let n = s.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    t.hub.publish("flow-proposals", &json!({ "id": 3 }));
    t.hub.publish(
        "flow-chart-edited",
        &json!({ "id": 1, "before": "{\"secret chart\":1}", "summary": "s" }),
    );
    t.hub.publish(
        "flow-step",
        &json!({ "model": 1, "entry": "proc:GO", "steps": [2] }),
    );
    while !String::from_utf8_lossy(&seen).contains("proc:GO") {
        let n = s.read(&mut buf).unwrap();
        seen.extend_from_slice(&buf[..n]);
    }
    let text = String::from_utf8_lossy(&seen).into_owned();
    assert!(
        text.contains("event: flow-chart-edited\ndata: {\"model\":1}\n"),
        "{text}"
    );
    assert!(!text.contains("secret"), "{text}");
    assert!(
        !text.contains("flow-proposals"),
        "model 3 isn't shared: {text}"
    );
    t.c.revoke(&t.id_of("Phone"));
}

#[test]
fn a_large_view_is_scaled_down_before_it_is_sent() {
    let m = view_message(PICTURE, &view_frame(f64::NAN, 2100, 10)).unwrap();
    let (_, w, h, jpeg) = next_frame(&mut m.as_slice());
    assert_eq!((w, h), (700, 4));
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    assert!(view_message(PICTURE, &view_frame(1.0, 2100, 10)[..100]).is_none());
}
