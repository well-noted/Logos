//! The messages the server sends, each a Java object of HubNet's protocol
//! (`org.nlogo.hubnet.protocol`) written as NetLogo 7.0.4's server writes it (recorded,
//! `crates/logos-native-bridge/tests/data/hubnet-bytes.json`), and what a client's messages
//! are when read.

use crate::java::{self, Item, Out, Value};
use crate::mirror::Subject;

/// What a client's message to the server is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FromClient {
    /// The client's user's name and the kind of client.
    Handshake { name: String, kind: String },
    /// The client entered the activity.
    Enter,
    /// A widget's value: a button pressed, a slider moved, the view clicked.
    Activity { tag: String, value: Value },
    /// The client left.
    Exit,
    /// Anything else, which the server passes over.
    Other,
}

/// Reads a message a client sent.
pub(crate) fn from_client(item: &Item) -> FromClient {
    let text = |name: &str| match item.field(name) {
        Some(Item::Str(s)) => s.clone(),
        _ => String::new(),
    };
    match item.class() {
        Some(c) if c == java::HANDSHAKE_CLIENT.name => FromClient::Handshake {
            name: text("userId"),
            kind: text("clientType"),
        },
        Some(c) if c == java::ACTIVITY_COMMAND.name => FromClient::Activity {
            tag: text("tag"),
            value: item
                .field("content")
                .and_then(Item::value)
                .unwrap_or(Value::Nothing),
        },
        Some(c) if c == java::EXIT.name => FromClient::Exit,
        _ if item.module_class() == Some(java::ENTER.name) => FromClient::Enter,
        _ => FromClient::Other,
    }
}

/// `WidgetControl`: a value for the client's widget with this tag.
pub(crate) fn widget(out: &mut Out, tag: &str, value: &Value) {
    out.object(&java::WIDGET_CONTROL);
    out.logo_value(value);
    out.string(tag);
}

/// What a `Text` message does on the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextKind {
    /// Adds text to the client's messages.
    Text,
    /// Clears them.
    Clear,
}

/// `Text`: text for the client's messages area, or its clearing.
pub(crate) fn text(out: &mut Out, content: Option<&str>, kind: TextKind) {
    out.object(&java::TEXT);
    match content {
        Some(s) => out.string(s),
        None => out.null(),
    }
    out.module(match kind {
        TextKind::Text => &java::TEXT_TEXT,
        TextKind::Clear => &java::TEXT_CLEAR,
    });
}

/// `LoginFailure`: why the client can't log in.
pub(crate) fn login_failure(out: &mut Out, why: &str) {
    out.object(&java::LOGIN_FAILURE);
    out.string(why);
}

/// `ExitMessage`: the server is done with the client.
pub(crate) fn exit(out: &mut Out, reason: &str) {
    out.object(&java::EXIT);
    out.string(reason);
}

/// `ViewUpdate`: the world's changes for the client's view ([`crate::mirror`]).
pub(crate) fn view_update(out: &mut Out, data: &[u8]) {
    out.object(&java::VIEW_UPDATE);
    out.bytes_array(data);
}

/// `AgentPerspectiveMessage`: how the client's view looks at the world.
pub(crate) fn perspective(out: &mut Out, data: &[u8]) {
    out.object(&java::AGENT_PERSPECTIVE);
    out.bytes_array(data);
}

/// The class data an override list writes itself: its kind of agent, its variable's
/// number.
fn override_list(out: &mut Out, kind: Subject, variable: i32) {
    let mut data = Vec::with_capacity(8);
    data.extend_from_slice(&kind.kind().to_be_bytes());
    data.extend_from_slice(&variable.to_be_bytes());
    out.block(&data);
    out.end_block();
}

/// `OverrideMessage` with a `SendOverride`: what the client's view shows of a variable of
/// these agents (by number), instead of the world's values.
pub(crate) fn send_override(out: &mut Out, kind: Subject, variable: i32, values: &[(i64, Value)]) {
    out.object(&java::OVERRIDE_MESSAGE);
    out.boolean(false);
    out.object(&java::SEND_OVERRIDE);
    override_list(out, kind, variable);
    // The count and each agent's number, as data, each value after its agent's number.
    let mut data = (values.len() as i32).to_be_bytes().to_vec();
    for (agent, value) in values {
        data.extend_from_slice(&agent.to_be_bytes());
        out.block(&data);
        data.clear();
        out.logo_value(value);
    }
    if !data.is_empty() {
        out.block(&data);
    }
    out.end_block();
}

/// `OverrideMessage` with a `ClearOverride`: the client's view shows the world's values of a
/// variable of these agents again.
pub(crate) fn clear_override(out: &mut Out, kind: Subject, variable: i32, agents: &[i64]) {
    out.object(&java::OVERRIDE_MESSAGE);
    out.boolean(true);
    out.object(&java::CLEAR_OVERRIDE);
    override_list(out, kind, variable);
    let mut data = (agents.len() as i32).to_be_bytes().to_vec();
    for agent in agents {
        data.extend_from_slice(&agent.to_be_bytes());
    }
    out.block(&data);
    out.end_block();
}

/// `ClearOverrideMessage`: the client's view shows the world's values of everything again.
pub(crate) fn clear_overrides(out: &mut Out) {
    out.module(&java::CLEAR_OVERRIDE_MESSAGE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::In;

    #[test]
    fn an_override_reads_back() {
        let mut out = Out::new();
        send_override(
            &mut out,
            Subject::Turtle(0),
            6,
            &[
                (0, Value::String("circle".into())),
                (1, Value::String("circle".into())),
            ],
        );
        clear_overrides(&mut out);
        let mut read = In::new(&out.bytes[..]).unwrap();
        let message = read.next().unwrap();
        assert_eq!(message.class(), Some(java::OVERRIDE_MESSAGE.name));
        let Some(Item::Object { extra, .. }) = message.field("data") else {
            panic!("{message:?}");
        };
        // The list's kind and variable, then the count, the first agent, its value, the
        // second agent and its value.
        assert_eq!(extra[0], Item::Block(vec![0, 0, 0, 0, 0, 0, 0, 6]));
        assert_eq!(
            extra[1],
            Item::Block(vec![0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0])
        );
        assert_eq!(extra[2], Item::Str("circle".into()));
        assert_eq!(extra[3], Item::Block(vec![0, 0, 0, 0, 0, 0, 0, 1]));
        assert_eq!(
            read.next().unwrap().module_class(),
            Some(java::CLEAR_OVERRIDE_MESSAGE.name)
        );
    }

    #[test]
    fn a_client_s_messages() {
        let mut out = Out::new();
        out.object(&java::ACTIVITY_COMMAND);
        out.logo_value(&Value::List(vec![Value::Number(1.5), Value::Number(-2.25)]));
        out.string("View");
        out.module(&java::ENTER);
        let mut read = In::new(&out.bytes[..]).unwrap();
        assert_eq!(
            from_client(&read.next().unwrap()),
            FromClient::Activity {
                tag: "View".into(),
                value: Value::List(vec![Value::Number(1.5), Value::Number(-2.25)])
            }
        );
        assert_eq!(from_client(&read.next().unwrap()), FromClient::Enter);
    }
}
