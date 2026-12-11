//! The local API service: local binding, tokens, the handshake, and calls through to the
//! capability layer.

use std::path::Path;
use std::sync::Arc;

use logos_api::protocol::code;
use logos_api::server::Config;
use logos_api::{Client, ClientError, Connection, Server, connection};
use logos_capabilities::{Category, DiskHost, Layer, NoEnvironment, Permissions};
use serde_json::json;

fn aa4() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/own/aa4-combined");
    std::fs::copy(
        src.join("AA4-Combined.nlogox"),
        dir.path().join("AA4-Combined.nlogox"),
    )
    .unwrap();
    dir
}

/// A `logos serve`-like server on `folder` whose sessions may use `granted` without asking.
fn serve(connections: &Path, folder: &Path, granted: Vec<Category>) -> Server {
    let layer = Arc::new(Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment)))));
    Server::start(
        layer,
        Config {
            host: "serve".into(),
            connection_dir: connections.to_path_buf(),
            folder: Some(folder.to_path_buf()),
            admit: Box::new(move |_| {
                Ok(Permissions {
                    granted: Some(granted.clone()),
                    ..Permissions::default()
                })
            }),
            on_change: None,
        },
    )
    .unwrap()
}

fn info(server: &Server) -> Connection {
    serde_json::from_str(&std::fs::read_to_string(server.connection_file()).unwrap()).unwrap()
}

fn rpc_code(e: ClientError) -> i64 {
    match e {
        ClientError::Rpc(e) => e.code,
        other => panic!("expected an error response, got {other:?}"),
    }
}

#[test]
fn serves_the_capabilities_on_loopback_only() {
    let conns = tempfile::tempdir().unwrap();
    let model = aa4();
    let server = serve(conns.path(), model.path(), vec![Category::Edit]);
    assert!(server.addr().ip().is_loopback());

    let c = info(&server);
    assert_eq!(c.port, server.addr().port());
    assert_eq!(c.host, "serve");
    assert_eq!(c.token.len(), 64);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(server.connection_file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "only the user can read the token");
    }

    let mut client = Client::connect(&c, "test-script", "api", None).unwrap();
    assert_eq!(client.welcome.host, "serve");
    client
        .call("project.open", json!({ "path": "AA4-Combined.nlogox" }))
        .unwrap();
    let code = client.call("model.code", json!({})).unwrap();
    assert!(code["code"].as_str().unwrap().contains("to setup"));
    // The token granted edits, so an edit runs; the session is limited to the folder.
    client
        .call("model.set_info", json!({ "info": "From the API." }))
        .unwrap();
    let log = client.call("activity.read", json!({})).unwrap();
    assert_eq!(log[0]["actor"], "test-script");
    let e = client
        .call("project.open", json!({ "path": "/" }))
        .unwrap_err();
    assert_eq!(rpc_code(e), code::REFUSED);
    // Not granted: refused, since no one can approve it here.
    let e = client
        .call("workspace.command", json!({ "command": "setup" }))
        .unwrap_err();
    assert_eq!(rpc_code(e), code::REFUSED);
    client.close();
}

#[test]
fn tokens_are_checked_and_new_for_each_run() {
    let conns = tempfile::tempdir().unwrap();
    let model = aa4();
    let mut first = serve(conns.path(), model.path(), vec![]);
    let old = info(&first);
    first.stop();
    assert!(
        !first.connection_file().exists(),
        "stopping removes the file"
    );

    let second = serve(conns.path(), model.path(), vec![]);
    let new = info(&second);
    assert_ne!(old.token, new.token);
    let stale = Connection {
        port: new.port,
        ..old.clone()
    };
    assert_eq!(
        rpc_code(Client::connect(&stale, "x", "api", None).err().unwrap()),
        code::UNAUTHORIZED
    );
    let wrong = Connection {
        token: "0".repeat(64),
        ..new.clone()
    };
    assert_eq!(
        rpc_code(Client::connect(&wrong, "x", "api", None).err().unwrap()),
        code::UNAUTHORIZED
    );
    // Without logos.hello, nothing else is answered.
    let mut c = Client::connect(&new, "x", "api", None).unwrap();
    let r = c
        .send_raw(r#"{"jsonrpc":"2.0","id":7,"method":"logos.hello","params":{"token":"bad","client":"x","protocol":1}}"#)
        .unwrap();
    assert_eq!(r["error"]["code"], code::UNAUTHORIZED);
    let r = c
        .send_raw(r#"{"jsonrpc":"2.0","id":8,"method":"model.code","params":{}}"#)
        .unwrap();
    assert_eq!(
        r["error"]["code"],
        code::UNAUTHORIZED,
        "a failed hello ends the session"
    );
}

#[test]
fn the_handshake_and_messages() {
    let conns = tempfile::tempdir().unwrap();
    let model = aa4();
    let server = serve(conns.path(), model.path(), vec![]);
    let c = info(&server);

    // A different protocol version is refused.
    let (mut ws, _) = tungstenite::connect(c.url()).unwrap();
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "logos.hello",
        "params": { "token": c.token, "client": "x", "protocol": 99 } });
    ws.send(tungstenite::Message::text(hello.to_string()))
        .unwrap();
    let r: serde_json::Value =
        serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
    assert_eq!(r["error"]["code"], code::PROTOCOL_MISMATCH);

    // A web page's handshake (with an Origin header) is refused.
    use tungstenite::client::IntoClientRequest;
    let mut req = c.url().into_client_request().unwrap();
    req.headers_mut()
        .insert("Origin", "https://example.com".parse().unwrap());
    assert!(tungstenite::connect(req).is_err());

    let mut client = Client::connect(&c, "x", "api", None).unwrap();
    let r = client.send_raw("{ not json").unwrap();
    assert_eq!(r["error"]["code"], code::PARSE_ERROR);
    let r = client
        .send_raw(r#"{"jsonrpc":"1.0","id":2,"method":"model.code"}"#)
        .unwrap();
    assert_eq!(r["error"]["code"], code::INVALID_REQUEST);
    // A notification (no id) gets no response: the next response is the next request's.
    client.notify("capabilities.list", json!({})).unwrap();
    let r = client
        .send_raw(r#"{"jsonrpc":"2.0","id":3,"method":"capabilities.list"}"#)
        .unwrap();
    assert_eq!(r["id"], 3);
    let e = client.call("no.such", json!({})).unwrap_err();
    assert_eq!(rpc_code(e), code::METHOD_NOT_FOUND);
    let e = client
        .call("project.open", json!({ "nope": 1 }))
        .unwrap_err();
    assert_eq!(rpc_code(e), code::INVALID_PARAMS);
    let e = client.call("model.code", json!({})).unwrap_err();
    assert_eq!(rpc_code(e), code::NOT_FOUND, "no model opened yet");
}

#[test]
fn a_server_removes_files_left_by_killed_servers() {
    let conns = tempfile::tempdir().unwrap();
    // A port nothing listens on: bind one, note it, close it.
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dead = Connection {
        protocol: 1,
        host: "app".into(),
        port,
        token: "t".into(),
        pid: 999_999,
        folder: None,
    };
    let left = connection::write(conns.path(), &dead).unwrap();
    let model = aa4();
    let live = serve(conns.path(), model.path(), vec![]);
    assert!(!left.exists(), "the dead server's file is gone");
    assert!(live.connection_file().exists());
    // A second server keeps the first one's file: it still listens.
    let other = serve(conns.path(), model.path(), vec![]);
    assert!(live.connection_file().exists());
    drop(other);
}

#[test]
fn clients_find_the_app_first() {
    let conns = tempfile::tempdir().unwrap();
    let mk = |host: &str, pid: u32| Connection {
        protocol: 1,
        host: host.into(),
        port: 1,
        token: "t".into(),
        pid,
        folder: None,
    };
    connection::write(conns.path(), &mk("serve", 2)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    connection::write(conns.path(), &mk("app", 1)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    connection::write(conns.path(), &mk("serve", 3)).unwrap();
    let order: Vec<(String, u32)> = connection::list(conns.path())
        .into_iter()
        .map(|c| (c.host, c.pid))
        .collect();
    assert_eq!(
        order,
        [("app".into(), 1), ("serve".into(), 3), ("serve".into(), 2)]
    );
}

#[test]
fn admission_clients_and_disconnecting() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let conns = tempfile::tempdir().unwrap();
    let model = aa4();
    let changes = Arc::new(AtomicUsize::new(0));
    let counted = changes.clone();
    let layer = Arc::new(Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment)))));
    let server = Server::start(
        layer,
        Config {
            host: "app".into(),
            connection_dir: conns.path().to_path_buf(),
            folder: None,
            // As the app does: a project must be named, and one client is turned away.
            admit: Box::new(|h| match (&h.project, h.client.as_str()) {
                (None, _) => Err("name the project folder".into()),
                (_, "unwanted") => Err("the user refused this client".into()),
                _ => Ok(Permissions::default()),
            }),
            on_change: Some(Box::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            })),
        },
    )
    .unwrap();
    let c = info(&server);
    let project = model.path().to_string_lossy().to_string();

    let e = Client::connect(&c, "agent", "mcp", None).err().unwrap();
    assert_eq!(rpc_code(e), code::REFUSED);
    let e = Client::connect(&c, "unwanted", "api", Some(&project))
        .err()
        .unwrap();
    assert_eq!(rpc_code(e), code::REFUSED);
    assert!(server.clients().is_empty());

    let mut agent = Client::connect(&c, "agent", "mcp", Some(&project)).unwrap();
    let clients = server.clients();
    assert_eq!(clients.len(), 1);
    assert_eq!(clients[0].client, "agent");
    assert_eq!(clients[0].channel, "mcp");
    assert_eq!(clients[0].project.as_deref(), Some(model.path()));
    assert_eq!(changes.load(Ordering::SeqCst), 1);

    // Disconnecting from the app ends the session and closes the socket.
    assert!(server.disconnect(agent.welcome.session));
    assert!(server.clients().is_empty());
    assert!(agent.call("capabilities.list", json!({})).is_err());
    assert_eq!(changes.load(Ordering::SeqCst), 2);

    // A client that closes its connection leaves the list too.
    let other = Client::connect(&c, "script", "api", Some(&project)).unwrap();
    assert_eq!(server.clients().len(), 1);
    other.close();
    let start = std::time::Instant::now();
    while !server.clients().is_empty() {
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// a local agent's key goes in `logos.hello`; the host's admission turns it into
/// the session's local mark, which the client list shows. A key Logos didn't make is refused,
/// and the name alone carries nothing.
#[test]
fn local_agents_are_known_by_their_key() {
    use logos_api::local_clients;
    let conns = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let model = aa4();
    let (agent, key) = local_clients::add(config.path(), "Ollama agent").unwrap();
    let dir = config.path().to_path_buf();
    let layer = Arc::new(Layer::new(Box::new(DiskHost::new(Box::new(NoEnvironment)))));
    let server = Server::start(
        layer,
        Config {
            host: "serve".into(),
            connection_dir: conns.path().to_path_buf(),
            folder: Some(model.path().to_path_buf()),
            admit: Box::new(move |h| {
                let local = local_clients::check(Some(&dir), h.key.as_deref())?;
                Ok(Permissions {
                    local: local.map(|c| c.id),
                    ..Permissions::default()
                })
            }),
            on_change: None,
        },
    )
    .unwrap();
    let c = info(&server);
    let marked = Client::connect_with_key(&c, "anything", "mcp", None, Some(&key)).unwrap();
    let named = Client::connect(&c, "Ollama agent", "mcp", None).unwrap();
    let mut clients = server.clients();
    clients.sort_by_key(|c| c.session);
    assert_eq!(clients[0].session, marked.welcome.session);
    assert_eq!(clients[0].local.as_deref(), Some(agent.id.as_str()));
    assert_eq!(clients[1].session, named.welcome.session);
    assert_eq!(clients[1].local, None);
    let e = Client::connect_with_key(&c, "x", "mcp", None, Some("logos-local-0123"))
        .err()
        .unwrap();
    assert_eq!(rpc_code(e), code::REFUSED);
}

/// Under local-only, a client that
/// names the `api` channel in its handshake gets the project's data only with a local agent's
/// key, as an MCP client does; the channel is only what the client says.
#[test]
fn under_local_only_an_api_client_needs_a_local_agents_key_for_data() {
    use logos_api::local_clients;
    let conns = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let project = aa4();
    std::fs::create_dir(project.path().join("data")).unwrap();
    std::fs::write(project.path().join("data/runs.csv"), "tick,pay\n1,13300\n").unwrap();
    std::fs::write(
        project.path().join("logos.toml"),
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n\n[data.access]\nlocal-only = true\n\n\
         [[data.access.grants]]\npath = \"data\"\n",
    )
    .unwrap();
    // The user confirmed these grants in the app.
    let confirmations = config.path().join("confirmed");
    logos_project::confirmed::confirm_project(
        &confirmations,
        project.path(),
        logos_project::confirmed::Part::All,
    )
    .unwrap();
    let (_, key) = local_clients::add(config.path(), "my script").unwrap();
    let dir = config.path().to_path_buf();
    let layer = Arc::new(Layer::new(Box::new(
        DiskHost::new(Box::new(NoEnvironment)).confirming_in(Some(confirmations)),
    )));
    let server = Server::start(
        layer,
        Config {
            host: "serve".into(),
            connection_dir: conns.path().to_path_buf(),
            folder: Some(project.path().to_path_buf()),
            // As `logos serve` and the app admit: the key, whatever the channel.
            admit: Box::new(move |h| {
                let local = local_clients::check(Some(&dir), h.key.as_deref())?;
                Ok(Permissions {
                    local: local.map(|c| c.id),
                    ..Permissions::default()
                })
            }),
            on_change: None,
        },
    )
    .unwrap();
    let c = info(&server);
    let mut plain = Client::connect(&c, "my script", "api", None).unwrap();
    let e = plain.call("data.list", json!({})).err().unwrap();
    let message = match &e {
        ClientError::Rpc(r) => r.message.clone(),
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert_eq!(rpc_code(e), code::REFUSED);
    assert!(message.contains("local agent's key"), "{message}");
    let mut keyed = Client::connect_with_key(&c, "my script", "api", None, Some(&key)).unwrap();
    let listed = keyed.call("data.list", json!({})).unwrap();
    assert!(listed.to_string().contains("runs.csv"), "{listed}");
}
