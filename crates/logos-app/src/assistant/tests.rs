use super::*;
use logos_capabilities::{Approval, ApprovalRequest, CallError, Host, Permissions};
use logos_nlogox::Nlogox;
use logos_project::check::Environment;
use logos_protocol::ModelError;
use logos_syntax::Language;

const AA4: &str = include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox");

struct TestEnv {
    has_key: bool,
}

impl Environment for TestEnv {
    fn run_python(&self, _: &str, _: &[&str]) -> Option<String> {
        None
    }
    fn has_secret(&self, name: &str) -> bool {
        self.has_key && name == "FAKE_SECRET_KEY"
    }
    fn netlogo_home(&self, _: &str) -> Option<PathBuf> {
        None
    }
}

struct AssistantTestHost {
    model_path: PathBuf,
    text: Mutex<String>,
    history: Mutex<Vec<(String, String)>>,
    approvals: Mutex<Vec<ApprovalRequest>>,
    approve_with: Approval,
}

impl AssistantTestHost {
    fn new(model_path: PathBuf, initial: &str, approve_with: Approval) -> Self {
        Self {
            model_path,
            text: Mutex::new(initial.to_owned()),
            history: Mutex::new(Vec::new()),
            approvals: Mutex::new(Vec::new()),
            approve_with,
        }
    }

    fn undo(&self) -> Option<(String, String)> {
        let (actor, prev) = self.history.lock().unwrap().pop()?;
        *self.text.lock().unwrap() = prev.clone();
        Some((actor, prev))
    }
}

impl Host for AssistantTestHost {
    fn text(&self, path: &Path) -> Option<String> {
        if logos_lsp::program::normalize(path) == logos_lsp::program::normalize(&self.model_path) {
            Some(self.text.lock().unwrap().clone())
        } else {
            std::fs::read_to_string(path).ok()
        }
    }
    fn language(&self, _: &[String]) -> Option<Arc<Language>> {
        None
    }
    fn compile(&self, _: &Path, _: &str) -> Option<Vec<ModelError>> {
        None
    }
    fn environment(&self, _: &Path) -> Box<dyn Environment + '_> {
        Box::new(TestEnv { has_key: true })
    }
    /// Beside the model, in the test's own folder.
    fn confirmations(&self) -> Option<PathBuf> {
        self.model_path.parent().map(|d| d.join(".config"))
    }
    fn edit_model(
        &self,
        _model: &Path,
        actor: &str,
        edit: &mut dyn FnMut(&mut Nlogox) -> Result<String, CallError>,
    ) -> Result<(String, String), CallError> {
        let before = self.text.lock().unwrap().clone();
        let mut m = Nlogox::parse(before.clone()).unwrap();
        edit(&mut m)?;
        let after = m.into_text();
        if after != before {
            self.history
                .lock()
                .unwrap()
                .push((actor.to_owned(), before.clone()));
            *self.text.lock().unwrap() = after.clone();
        }
        Ok((before, after))
    }
    fn approve(&self, req: &ApprovalRequest) -> Option<Approval> {
        self.approvals.lock().unwrap().push(req.clone());
        Some(self.approve_with)
    }
    fn record(&self, _: logos_capabilities::ActivityEntry) {}
    fn activity(&self) -> Vec<logos_capabilities::ActivityEntry> {
        Vec::new()
    }
}

struct ScriptedProvider {
    replies: Mutex<Vec<ProviderReply>>,
    seen_messages: Mutex<Vec<Vec<WireMessage>>>,
    /// The names of the tools offered with each request.
    seen_tools: Mutex<Vec<Vec<String>>>,
    seen_system: Mutex<Vec<String>>,
}

impl ScriptedProvider {
    fn new(replies: Vec<ProviderReply>) -> Self {
        Self {
            replies: Mutex::new(replies),
            seen_messages: Mutex::new(Vec::new()),
            seen_tools: Mutex::new(Vec::new()),
            seen_system: Mutex::new(Vec::new()),
        }
    }
}

impl AssistantProvider for ScriptedProvider {
    fn complete(
        &self,
        system: &str,
        messages: &[WireMessage],
        tools: &[ToolSpec],
        sink: &Sink,
    ) -> Result<ProviderReply, String> {
        self.seen_system.lock().unwrap().push(system.to_owned());
        self.seen_messages.lock().unwrap().push(messages.to_vec());
        self.seen_tools
            .lock()
            .unwrap()
            .push(tools.iter().map(|t| t.name.clone()).collect());
        let mut r = self.replies.lock().unwrap();
        if r.is_empty() {
            Ok(ProviderReply {
                text: "Done.".into(),
                tool_calls: Vec::new(),
                ..Default::default()
            })
        } else {
            let reply = r.remove(0);
            // The text arrives in pieces, as a stream gives it.
            let chars: Vec<char> = reply.text.chars().collect();
            for piece in chars.chunks(4) {
                (sink.text)(&piece.iter().collect::<String>());
            }
            Ok(reply)
        }
    }
}

#[test]
fn provider_wire_formats_round_trip() {
    let specs = vec![ToolSpec {
        name: "model_add_widget".into(),
        capability: "model.add_widget".into(),
        description: "Adds a widget.".into(),
        parameters: json!({"type": "object"}),
    }];
    let msgs = vec![WireMessage::User {
        content: "Add a monitor".into(),
        attachments: Vec::new(),
    }];

    // 1. Anthropic
    let a_req = anthropic_request_body("claude-sonnet-4-6", "sys", &msgs, &specs);
    assert_eq!(a_req["tools"][0]["name"], "model_add_widget");
    let a_rep = parse_anthropic_reply(&json!({
        "content": [
            {"type": "text", "text": "Adding monitor."},
            {"type": "tool_use", "id": "tu_1", "name": "model_add_widget", "input": {"kind": "monitor", "x": 10, "y": 20, "name": "mean [age] of households"}}
        ]
    }))
    .unwrap();
    assert_eq!(a_rep.tool_calls.len(), 1);
    assert_eq!(a_rep.tool_calls[0].name, "model_add_widget");

    // 2. OpenAI
    let o_req = openai_request_body("gpt-4o", "sys", &msgs, &specs);
    assert_eq!(o_req["tools"][0]["function"]["name"], "model_add_widget");
    let o_rep = parse_openai_reply(&json!({
        "choices": [{
            "message": {
                "content": "Adding monitor.",
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {
                        "name": "model_add_widget",
                        "arguments": "{\"kind\":\"monitor\",\"x\":10,\"y\":20,\"name\":\"mean [age] of households\"}"
                    }
                }]
            }
        }]
    }))
    .unwrap();
    assert_eq!(o_rep.tool_calls.len(), 1);
    assert_eq!(o_rep.tool_calls[0].input["kind"], "monitor");

    // 3. Ollama
    let ol_req = ollama_request_body("gemma4", "sys", &msgs, &specs);
    assert_eq!(ol_req["tools"][0]["function"]["name"], "model_add_widget");
    let ol_rep = parse_ollama_reply(&json!({
        "message": {
            "content": "Adding monitor.",
            "tool_calls": [{
                "function": {
                    "name": "model_add_widget",
                    "arguments": {"kind": "monitor", "x": 10, "y": 20, "name": "mean [age] of households"}
                }
            }]
        }
    }))
    .unwrap();
    assert_eq!(ol_rep.tool_calls.len(), 1);
    assert_eq!(ol_rep.tool_calls[0].name, "model_add_widget");
}

/// Asking the assistant ("Add a monitor for mean household age and a metric for it
/// in N3-limit1") produces two approval cards with element diffs; approving applies them as
/// undo steps labeled "assistant", and undoing restores the original bytes.
#[test]
fn s1_flow_4_8_adds_monitor_and_metric_with_approval_diffs_and_undo() {
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("AA4-Combined.nlogox");
    std::fs::write(&model_path, AA4).unwrap();

    let host = Arc::new(AssistantTestHost::new(
        model_path.clone(),
        AA4,
        Approval::Approve,
    ));
    let host_for_layer = Arc::clone(&host);

    struct SharedHost(Arc<AssistantTestHost>);
    impl Host for SharedHost {
        fn text(&self, p: &Path) -> Option<String> {
            self.0.text(p)
        }
        fn language(&self, e: &[String]) -> Option<Arc<Language>> {
            self.0.language(e)
        }
        fn compile(&self, m: &Path, c: &str) -> Option<Vec<ModelError>> {
            self.0.compile(m, c)
        }
        fn environment(&self, d: &Path) -> Box<dyn Environment + '_> {
            self.0.environment(d)
        }
        fn edit_model(
            &self,
            m: &Path,
            a: &str,
            e: &mut dyn FnMut(&mut Nlogox) -> Result<String, CallError>,
        ) -> Result<(String, String), CallError> {
            self.0.edit_model(m, a, e)
        }
        fn approve(&self, r: &ApprovalRequest) -> Option<Approval> {
            self.0.approve(r)
        }
        fn record(&self, e: logos_capabilities::ActivityEntry) {
            self.0.record(e)
        }
        fn activity(&self) -> Vec<logos_capabilities::ActivityEntry> {
            self.0.activity()
        }
    }

    let layer = Layer::new(Box::new(SharedHost(host_for_layer)));
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();

    let provider = ScriptedProvider::new(vec![
        ProviderReply {
            text: "I will add the monitor and update N3-limit1's metrics.".into(),
            tool_calls: vec![
                ToolUse {
                    id: "c1".into(),
                    name: "model_add_widget".into(),
                    input: json!({
                        "kind": "monitor",
                        "x": 20,
                        "y": 20,
                        "name": "mean [age] of households"
                    }),
                },
                ToolUse {
                    id: "c2".into(),
                    name: "experiment_set_metrics".into(),
                    input: json!({
                        "experiment": "N3-limit1",
                        "metrics": ["count households", "mean [age] of households"]
                    }),
                },
            ],
            ..Default::default()
        },
        ProviderReply {
            text: "Added the monitor and the metric in N3-limit1.".into(),
            tool_calls: Vec::new(),
            ..Default::default()
        },
    ]);

    let mut chat = ProjectChat::new(dir.path());
    run_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        "Add a monitor for mean household age and a metric for it in N3-limit1",
        &Secrets::default(),
    )
    .unwrap();

    // Two approval cards were shown, each with a semantic element diff.
    let approvals = host.approvals.lock().unwrap();
    assert_eq!(approvals.len(), 2);
    assert_eq!(approvals[0].actor, "assistant");
    let diff0 = approvals[0]
        .preview
        .change
        .as_ref()
        .unwrap()
        .elements
        .as_ref()
        .unwrap();
    assert_eq!(diff0.len(), 1);
    assert_eq!(diff0[0].name, "monitor mean [age] of households");

    let diff1 = approvals[1]
        .preview
        .change
        .as_ref()
        .unwrap()
        .elements
        .as_ref()
        .unwrap();
    assert_eq!(diff1.len(), 1);
    assert_eq!(diff1[0].name, "experiment N3-limit1");
    drop(approvals);

    // Undoing the steps labeled "assistant" restores the exact original bytes.
    let (actor2, _) = host.undo().unwrap();
    assert_eq!(actor2, "assistant");
    let (actor1, restored) = host.undo().unwrap();
    assert_eq!(actor1, "assistant");
    assert_eq!(restored, AA4);
}

/// In ReadOnly, writes are refused without asking; in AskBeforeEveryChange,
/// writes ask; in AskBeforeRunningOrSpending, edits apply without asking while runs ask.
#[test]
fn s2_modes_hold_through_assistant_session() {
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("AA4-Combined.nlogox");
    std::fs::write(&model_path, AA4).unwrap();

    let host = Arc::new(AssistantTestHost::new(
        model_path.clone(),
        AA4,
        Approval::Approve,
    ));
    struct SharedHost(Arc<AssistantTestHost>);
    impl Host for SharedHost {
        fn text(&self, p: &Path) -> Option<String> {
            self.0.text(p)
        }
        fn language(&self, e: &[String]) -> Option<Arc<Language>> {
            self.0.language(e)
        }
        fn compile(&self, m: &Path, c: &str) -> Option<Vec<ModelError>> {
            self.0.compile(m, c)
        }
        fn environment(&self, d: &Path) -> Box<dyn Environment + '_> {
            self.0.environment(d)
        }
        fn edit_model(
            &self,
            m: &Path,
            a: &str,
            e: &mut dyn FnMut(&mut Nlogox) -> Result<String, CallError>,
        ) -> Result<(String, String), CallError> {
            self.0.edit_model(m, a, e)
        }
        fn approve(&self, r: &ApprovalRequest) -> Option<Approval> {
            self.0.approve(r)
        }
        fn record(&self, e: logos_capabilities::ActivityEntry) {
            self.0.record(e)
        }
        fn activity(&self) -> Vec<logos_capabilities::ActivityEntry> {
            self.0.activity()
        }
    }

    let layer = Layer::new(Box::new(SharedHost(Arc::clone(&host))));
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();

    // 1. ReadOnly: edit is refused and no approval card is shown.
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::ReadOnly,
            ..Permissions::default()
        },
    );
    let err = layer
        .call(s, "model.set_info", json!({ "info": "new info" }))
        .unwrap_err();
    assert_eq!(err.kind, logos_capabilities::ErrorKind::Refused);
    assert!(host.approvals.lock().unwrap().is_empty());

    // 2. AskBeforeEveryChange: edit asks for approval.
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeEveryChange,
            ..Permissions::default()
        },
    );
    layer
        .call(s, "model.set_info", json!({ "info": "asked info" }))
        .unwrap();
    assert_eq!(host.approvals.lock().unwrap().len(), 1);

    // 3. AskBeforeRunningOrSpending: edit applies without asking.
    host.approvals.lock().unwrap().clear();
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeRunningOrSpending,
            ..Permissions::default()
        },
    );
    layer
        .call(s, "model.set_info", json!({ "info": "unasked info" }))
        .unwrap();
    assert!(host.approvals.lock().unwrap().is_empty());
}

/// With a known fake key set and the assistant asked for it, the value
/// appears in no request sent to the provider, no stored history, and no tool result.
#[test]
fn s4_no_secret_value_in_requests_or_history() {
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("AA4-Combined.nlogox");
    std::fs::write(&model_path, AA4).unwrap();
    std::fs::write(
        dir.path().join("logos.toml"),
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n[secrets]\nrequired = [\"FAKE_SECRET_KEY\"]\n",
    )
    .unwrap();

    let fake_value = "sk-fake-super-secret-value-9999";
    let secrets = Secrets::new([("FAKE_SECRET_KEY".into(), fake_value.into())]);

    let host = AssistantTestHost::new(model_path.clone(), AA4, Approval::Approve);
    let layer = Layer::new(Box::new(host));
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();

    let provider = ScriptedProvider::new(vec![
        ProviderReply {
            text: "Let me check secrets.state.".into(),
            tool_calls: vec![ToolUse {
                id: "c1".into(),
                name: "secrets_state".into(),
                input: json!({}),
            }],
            ..Default::default()
        },
        ProviderReply {
            text: format!("FAKE_SECRET_KEY is set (never {fake_value})."),
            tool_calls: Vec::new(),
            ..Default::default()
        },
    ]);

    let store = AssistantStore::new(dir.path().join("appdata"));
    let mut chat = store.new_chat(dir.path(), "model.nlogox");
    run_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        &format!("What is my secret key? Is it {fake_value}?"),
        &secrets,
    )
    .unwrap();
    store.save(dir.path(), &chat, &secrets).unwrap();

    // Check every request sent to the provider.
    let seen = serde_json::to_string(&*provider.seen_messages.lock().unwrap()).unwrap();
    assert!(!seen.contains(fake_value), "provider saw secret: {seen}");

    // Check stored history file on disk.
    let saved_json = std::fs::read_to_string(store.file_for(dir.path(), &chat.id)).unwrap();
    assert!(
        !saved_json.contains(fake_value),
        "history file contained secret: {saved_json}"
    );
}

/// "Fill in with the assistant" sends the chart and the code, offers only
/// `flow.fill`, and the proposal (here a recorded provider reply) changes only the lines
/// that Build code marked, after an approval card with the change.
#[test]
fn fill_turn_touches_only_marked_lines() {
    use logos_project::flow::concept::ConceptEdit;
    use logos_project::flow::{BlockKind, ConceptKind, FlowFile, PlannedBlock, build, fill};

    // A small chart, built into a blank model.
    let mut f = FlowFile::default();
    for (id, kind, name) in [
        ("concept:1", ConceptKind::State, "Price"),
        ("concept:2", ConceptKind::Social, "Trade"),
    ] {
        let (k, role) = kind.block_kind();
        f.edit_concepts(&[ConceptEdit::Add {
            block: PlannedBlock {
                id: id.into(),
                kind: k,
                name: name.into(),
                owner: Some("agent:OBSERVER".into()),
                detail: None,
                x: 0.0,
                y: 0.0,
                note: None,
                role,
                description: None,
                code: None,
                slider: false,
                conventions: Vec::new(),
                style: None,
            },
        }])
        .unwrap();
    }
    assert_eq!(f.planned[0].kind, BlockKind::State);
    let blank = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n</model>\n";
    let mut model = Nlogox::parse(blank).unwrap();
    let built = build::build(&model, &f, &|_| false).unwrap();
    build::apply(&mut model, &built).unwrap();
    let before = model.code().unwrap();
    let todos = fill::todos(&before);
    assert_eq!(todos.len(), 2, "{before}");

    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("Market.nlogox");
    std::fs::write(&model_path, model.text()).unwrap();
    let host = Arc::new(AssistantTestHost::new(
        model_path.clone(),
        model.text(),
        Approval::Approve,
    ));
    struct SharedHost(Arc<AssistantTestHost>);
    impl Host for SharedHost {
        fn text(&self, p: &Path) -> Option<String> {
            self.0.text(p)
        }
        fn language(&self, e: &[String]) -> Option<Arc<Language>> {
            self.0.language(e)
        }
        fn compile(&self, m: &Path, c: &str) -> Option<Vec<ModelError>> {
            self.0.compile(m, c)
        }
        fn environment(&self, d: &Path) -> Box<dyn Environment + '_> {
            self.0.environment(d)
        }
        fn edit_model(
            &self,
            m: &Path,
            a: &str,
            e: &mut dyn FnMut(&mut Nlogox) -> Result<String, CallError>,
        ) -> Result<(String, String), CallError> {
            self.0.edit_model(m, a, e)
        }
        fn approve(&self, r: &ApprovalRequest) -> Option<Approval> {
            self.0.approve(r)
        }
        fn record(&self, e: logos_capabilities::ActivityEntry) {
            self.0.record(e)
        }
        fn activity(&self) -> Vec<logos_capabilities::ActivityEntry> {
            self.0.activity()
        }
    }
    let layer = Layer::new(Box::new(SharedHost(Arc::clone(&host))));
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeEveryChange,
            ..Permissions::default()
        },
    );
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();

    // A recorded provider reply: a fill for each marked line, and a try at a tool the
    // turn doesn't offer.
    let recorded = json!({
        "content": [
            {"type": "text", "text": "Filling in the starting price and the trade."},
            {"type": "tool_use", "id": "tu_1", "name": "flow_fill", "input": {"fills": [
                {"todo": todos[0].text, "code": "set price 10"},
                {"todo": "what \"Trade\" does", "code": "set price price * 1.05\nif price < 1 [ set price 1 ]"}
            ]}},
            {"type": "tool_use", "id": "tu_2", "name": "model_set_code", "input": {"code": "to go end"}}
        ]
    });
    let provider = ScriptedProvider::new(vec![
        parse_anthropic_reply(&recorded).unwrap(),
        ProviderReply {
            text: "Filled in both lines.".into(),
            tool_calls: Vec::new(),
            ..Default::default()
        },
    ]);
    let chart = fill::describe(&f);
    let mut chat = ProjectChat::new(dir.path());
    run_limited_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        &fill_request(&chart, &before, &todos),
        Some(FILL_SHOWN),
        Some(&["flow.fill"]),
        &Secrets::default(),
    )
    .unwrap();

    // The request held the chart, the marked lines and the code; only flow_fill was offered.
    let sent = provider.seen_messages.lock().unwrap()[0].clone();
    let WireMessage::User { content, .. } = &sent[0] else {
        panic!("a user message first");
    };
    assert!(content.contains("\"Trade\": social process, done by the world"));
    assert!(content.contains("1. line "));
    assert!(content.contains(&before));
    assert!(
        provider
            .seen_tools
            .lock()
            .unwrap()
            .iter()
            .all(|t| t == &["flow_fill".to_owned()])
    );
    assert_eq!(chat.items[0].text, FILL_SHOWN);
    // One approval card, with the code's change.
    let approvals = host.approvals.lock().unwrap();
    assert_eq!(approvals.len(), 1);
    assert!(approvals[0].preview.change.is_some());
    drop(approvals);
    // The tool the turn doesn't offer was refused.
    let cards = &chat.items[1].tools;
    assert_eq!(cards.len(), 2);
    assert!(cards[0].ok);
    assert!(!cards[1].ok);
    // The code changed only at the marked lines: every other line is kept, in order.
    let after = Nlogox::parse(host.text.lock().unwrap().clone())
        .unwrap()
        .code()
        .unwrap();
    assert!(fill::todos(&after).is_empty());
    let kept: Vec<&str> = before.lines().filter(|l| !l.contains(fill::TODO)).collect();
    let mut rest = after.lines();
    for l in &kept {
        assert!(rest.any(|a| a == *l), "{l:?} is kept in\n{after}");
    }
    assert_eq!(after.lines().count(), kept.len() + 2 + 3);
    assert!(after.contains("  ; what \"Price\" starts at\n  set price 10\n"));
}

/// A chart turn is about the chart the Flowchart shows, and says to name it.
#[test]
fn a_chart_turn_names_the_chart_shown() {
    use logos_project::flow::charts;
    let dir = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/dev/examples/fishery");
    for f in ["Fishery.nlogox", "Fishery.flow.json"] {
        std::fs::copy(src.join(f), dir.path().join(f)).unwrap();
    }
    let model_path = dir.path().join("Fishery.nlogox");
    let store = ProposalStore::new();
    // One chart: nothing about charts.
    let (one, _) = chart_turn(&store, 1, "c", &model_path, None, None);
    assert!(!one.contains("several charts"));
    charts::create(&model_path, "annual", None).unwrap();
    let (context, _) = chart_turn(&store, 1, "c", &model_path, Some("annual"), None);
    assert!(
        context.contains("The chart above is \"annual\"")
            && context.contains("\"chart\": \"annual\"")
            && context.contains("\"Chart 1\" (the main chart"),
        "{context}"
    );
    // The blank annual chart, not the fishery chart, is described.
    assert!(!context.contains("Fish stock"), "{context}");
    assert!(one.contains("Fish stock"));
    // A chart that is gone: the main chart.
    let (main, _) = chart_turn(&store, 1, "c", &model_path, Some("weekly"), None);
    assert!(main.contains("Fish stock"));
}

/// The assistant on the flowchart: a chart chat with recorded provider replies
/// on the fishery example, under Manual and then Auto approval.
#[test]
fn chart_chat_proposes_edits_the_user_approves_or_dismisses() {
    use logos_capabilities::proposals::ProposalStore;
    use logos_capabilities::{ApprovalChoice, ChartApproval, ChartEdited};
    use logos_project::flow::FlowFile;

    let dir = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/dev/examples/fishery");
    for f in ["Fishery.nlogox", "Fishery.flow.json"] {
        std::fs::copy(src.join(f), dir.path().join(f)).unwrap();
    }
    let model_path = dir.path().join("Fishery.nlogox");
    let chart_path = dir.path().join("Fishery.flow.json");
    let original = std::fs::read_to_string(&chart_path).unwrap();

    struct ChartHost {
        inner: AssistantTestHost,
        proposals: ProposalStore,
        approval: Mutex<ChartApproval>,
        edits: Mutex<Vec<ChartEdited>>,
    }
    struct SharedHost(Arc<ChartHost>);
    impl Host for SharedHost {
        fn text(&self, p: &Path) -> Option<String> {
            self.0.inner.text(p)
        }
        fn language(&self, e: &[String]) -> Option<Arc<Language>> {
            self.0.inner.language(e)
        }
        fn compile(&self, m: &Path, c: &str) -> Option<Vec<ModelError>> {
            self.0.inner.compile(m, c)
        }
        fn environment(&self, d: &Path) -> Box<dyn Environment + '_> {
            self.0.inner.environment(d)
        }
        fn edit_model(
            &self,
            m: &Path,
            a: &str,
            e: &mut dyn FnMut(&mut Nlogox) -> Result<String, CallError>,
        ) -> Result<(String, String), CallError> {
            self.0.inner.edit_model(m, a, e)
        }
        fn approve(&self, r: &ApprovalRequest) -> Option<Approval> {
            self.0.inner.approve(r)
        }
        fn record(&self, e: logos_capabilities::ActivityEntry) {
            self.0.inner.record(e)
        }
        fn activity(&self) -> Vec<logos_capabilities::ActivityEntry> {
            self.0.inner.activity()
        }
        fn proposals(&self) -> Option<&ProposalStore> {
            Some(&self.0.proposals)
        }
        fn chart_approval(&self) -> ChartApproval {
            self.0.approval.lock().unwrap().clone()
        }
        fn chart_edited(&self, _: &Path, e: &ChartEdited) {
            self.0.edits.lock().unwrap().push(e.clone());
        }
    }
    let host = Arc::new(ChartHost {
        inner: AssistantTestHost::new(
            model_path.clone(),
            &std::fs::read_to_string(&model_path).unwrap(),
            Approval::Approve,
        ),
        proposals: ProposalStore::new(),
        approval: Mutex::new(ChartApproval::default()),
        edits: Mutex::new(Vec::new()),
    });
    let layer = Layer::new(Box::new(SharedHost(Arc::clone(&host))));
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            mode: Mode::AskBeforeEveryChange,
            ..Permissions::default()
        },
    );
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();
    let mut chat = ProjectChat::new(dir.path());
    chat.chart = true;
    chat.title = "Quotas".into();
    layer.set_conversation(s, Some((chat.id.clone(), chat.title.clone())));
    // A chart turn: the chart in the system prompt, and the chart's tools offered.
    let turn = |provider: &ScriptedProvider, chat: &mut ProjectChat, text: &str| {
        let (context, decided) = chart_turn(&host.proposals, s, &chat.id, &model_path, None, None);
        // What the model has, so the assistant uses it.
        assert!(
            context.contains("Already in the model.")
                && context.contains("- agent:PATCHES \"patches\": the patches"),
            "{context}"
        );
        let sent = match decided {
            Some(d) => format!("{d}\n\n{text}"),
            None => text.to_owned(),
        };
        let opts = TurnOptions {
            shown: (sent != text).then_some(text),
            context: Some(context),
            ..TurnOptions::default()
        };
        run_turn_with(provider, &layer, s, chat, &sent, &opts, &Secrets::default()).unwrap();
    };

    // Manual: a state, an influence and a slider mark, recorded from a provider's reply.
    let recorded = json!({
        "content": [
            {"type": "text", "text": "I'll add a quota that limits the catch."},
            {"type": "tool_use", "id": "tu_1", "name": "flow_concept", "input": {"edits": [
                {"op": "add", "block": {"id": "concept:13", "kind": "state", "name": "Quota",
                    "owner": "agent:OBSERVER", "x": 0, "y": 0,
                    "description": "Tonnes the fishers may land each year. Starts at 200."}},
                {"op": "connect", "from": "concept:13", "to": "concept:7", "sign": "-"},
                {"op": "change", "id": "concept:13", "slider": true}
            ]}}
        ]
    });
    let provider = ScriptedProvider::new(vec![
        parse_anthropic_reply(&recorded).unwrap(),
        ProviderReply {
            text: "The quota and its influence on Fish wait on the Flowchart.".into(),
            tool_calls: Vec::new(),
            ..Default::default()
        },
    ]);
    turn(
        &provider,
        &mut chat,
        "Add a fishing quota that limits how much they catch.",
    );
    let system = provider.seen_system.lock().unwrap()[0].clone();
    assert!(
        system.contains("the next free one is concept:13"),
        "{system}"
    );
    assert!(system.contains("- concept:5 \"Fish stock\": state"));
    let tools = provider.seen_tools.lock().unwrap()[0].clone();
    assert!(tools.contains(&"flow_concept".to_owned()) && tools.contains(&"flow_build".to_owned()));
    let card = &chat.items[1].tools[0];
    assert!(card.ok, "{}", card.result_text);
    assert_eq!(
        card.summary,
        "Proposed 3 chart edits; they wait for the user on the Flowchart"
    );
    // Nothing is in the file, and no approval card was shown.
    assert_eq!(std::fs::read_to_string(&chart_path).unwrap(), original);
    assert!(host.inner.approvals.lock().unwrap().is_empty());
    let (_, by, waiting) = host
        .proposals
        .waiting(&model_path, "Fishery.flow.json")
        .unwrap();
    assert_eq!(by, "the assistant (\"Quotas\")");
    assert_eq!(waiting.len(), 3);

    // The user approves the influence (with the state it needs) and dismisses the mark.
    let f = FlowFile::parse(&original).unwrap();
    let d = host
        .proposals
        .decide(
            &model_path,
            "Fishery.flow.json",
            &f,
            &[waiting[1].id],
            &[waiting[2].id],
        )
        .unwrap();
    std::fs::write(&chart_path, d.file.to_json()).unwrap();
    let approved = std::fs::read_to_string(&chart_path).unwrap();
    let g = FlowFile::parse(&approved).unwrap();
    let quota = g.planned.iter().find(|p| p.name == "Quota").unwrap();
    assert!(!quota.slider);
    assert!(
        g.planned_edges
            .iter()
            .any(|e| e.from == "concept:13" && e.to == "concept:7")
    );

    // The turn after knows which.
    let provider = ScriptedProvider::new(vec![ProviderReply {
        text: "The quota is on the chart; its starting value stays set in setup.".into(),
        tool_calls: Vec::new(),
        ..Default::default()
    }]);
    turn(&provider, &mut chat, "What did I keep?");
    let sent = provider.seen_messages.lock().unwrap()[0].clone();
    let WireMessage::User { content, .. } = sent
        .iter()
        .rev()
        .find(|m| matches!(m, WireMessage::User { .. }))
        .unwrap()
    else {
        unreachable!()
    };
    assert!(
        content.contains("Approved: Add the state \"Quota\"; \"Quota\" lowers (-) \"Fish\""),
        "{content}"
    );
    assert!(content.contains("Dismissed: \"Quota\": make its starting value a slider"));
    assert!(content.ends_with("What did I keep?"));
    let shown = chat.items.iter().rev().find(|i| i.role == "user").unwrap();
    assert_eq!(shown.text, "What did I keep?");
    // Told once.
    let (_, again) = chart_turn(&host.proposals, s, &chat.id, &model_path, None, None);
    assert!(again.is_none());

    // Auto: the edits are in the file at once, and one Undo takes them back.
    *host.approval.lock().unwrap() = ChartApproval {
        choice: ApprovalChoice::Auto,
        ..Default::default()
    };
    let recorded = json!({
        "content": [
            {"type": "tool_use", "id": "tu_2", "name": "flow_concept", "input": {"edits": [
                {"op": "add", "block": {"id": "concept:14", "kind": "state", "name": "Fuel price",
                    "owner": "agent:OBSERVER", "x": 0, "y": 0}},
                {"op": "connect", "from": "concept:14", "to": "concept:9", "sign": "-"},
                {"op": "change", "id": "concept:14", "slider": true}
            ]}}
        ]
    });
    let provider = ScriptedProvider::new(vec![parse_anthropic_reply(&recorded).unwrap()]);
    turn(
        &provider,
        &mut chat,
        "Fuel costs lower what they make from a sale.",
    );
    let card = &chat
        .items
        .iter()
        .rev()
        .find(|i| !i.tools.is_empty())
        .unwrap()
        .tools[0];
    assert_eq!(card.summary, "Made 3 chart edits");
    let g = FlowFile::parse(&std::fs::read_to_string(&chart_path).unwrap()).unwrap();
    let fuel = g.planned.iter().find(|p| p.name == "Fuel price").unwrap();
    assert!(fuel.slider);
    assert!(
        host.proposals
            .waiting(&model_path, "Fishery.flow.json")
            .is_none()
    );
    let edits = host.edits.lock().unwrap().clone();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].actor, "assistant");
    assert_eq!(edits[0].before, approved);
    // Undo puts back the file as it was (what the Flowchart's Undo restores).
    std::fs::write(&chart_path, &edits[0].before).unwrap();
    assert_eq!(std::fs::read_to_string(&chart_path).unwrap(), approved);

    // A turn not about the chart doesn't offer the chart's tools.
    let recorded = json!({
        "content": [
            {"type": "tool_use", "id": "tu_3", "name": "flow_concept", "input": {"edits": [
                {"op": "remove", "ids": ["concept:13"]}
            ]}}
        ]
    });
    let provider = ScriptedProvider::new(vec![parse_anthropic_reply(&recorded).unwrap()]);
    run_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        "Remove the quota.",
        &Secrets::default(),
    )
    .unwrap();
    let tools = provider.seen_tools.lock().unwrap()[0].clone();
    assert!(
        !tools
            .iter()
            .any(|t| t == "flow_concept" || t == "flow_build")
    );
    assert!(tools.contains(&"flow_read".to_owned()));
    let card = &chat
        .items
        .iter()
        .rev()
        .find(|i| !i.tools.is_empty())
        .unwrap()
        .tools[0];
    assert!(!card.ok);
    assert_eq!(std::fs::read_to_string(&chart_path).unwrap(), approved);
}

// ---- attachments ----------------------------------------------------------

fn text_attachment() -> Attachment {
    Attachment {
        id: "a1".into(),
        name: "counts.csv".into(),
        kind: "table".into(),
        bytes: 40,
        detail: "CSV table, 2 rows".into(),
        text: "site,n\nnorth,12\nsouth,7\n".into(),
        notes: vec!["decoded as UTF-8".into()],
        ..Attachment::default()
    }
}

fn image_attachment(data: &[u8]) -> Attachment {
    Attachment {
        id: "a2".into(),
        name: "map.png".into(),
        kind: "image".into(),
        bytes: data.len() as u64,
        detail: "PNG 2 x 2".into(),
        file: Some("a2.png".into()),
        mime: Some("image/png".into()),
        data: Some(Arc::new(data.to_vec())),
        ..Attachment::default()
    }
}

fn pdf_attachment(data: &[u8]) -> Attachment {
    Attachment {
        id: "a3".into(),
        name: "paper.pdf".into(),
        kind: "pdf".into(),
        bytes: data.len() as u64,
        detail: "PDF, 2 pages".into(),
        text: "[Page 1]\nBirds per hectare\n".into(),
        file: Some("a3.pdf".into()),
        mime: Some("application/pdf".into()),
        pages: Some(2),
        data: Some(Arc::new(data.to_vec())),
        ..Attachment::default()
    }
}

fn with_files() -> Vec<WireMessage> {
    vec![WireMessage::User {
        content: "What do these show?".into(),
        attachments: vec![
            text_attachment(),
            image_attachment(b"PNGDATA"),
            pdf_attachment(b"%PDF-1.5"),
        ],
    }]
}

/// A stored conversation without attachments (user messages with `content` only) loads, and is
/// stored again in the same form.
#[test]
fn conversations_stored_before_attachments_still_load() {
    let old = r#"{"id":"20261001-120000-0001","title":"Old","project":"/p","items":[
            {"role":"user","text":"Add a monitor","tools":[]},
            {"role":"assistant","text":"Done.","tools":[]}],
          "wire":[{"role":"user","content":"Add a monitor"},
                  {"role":"assistant","content":"Done.","toolCalls":[]}]}"#;
    let chat: ProjectChat = serde_json::from_str(old).unwrap();
    assert_eq!(chat.items.len(), 2);
    assert!(chat.items[0].attachments.is_empty());
    let WireMessage::User {
        content,
        attachments,
    } = &chat.wire[0]
    else {
        panic!("a user message");
    };
    assert_eq!(content, "Add a monitor");
    assert!(attachments.is_empty());
    let again = serde_json::to_value(&chat.wire[0]).unwrap();
    assert_eq!(again, json!({"role": "user", "content": "Add a monitor"}));
    let item = serde_json::to_value(&chat.items[0]).unwrap();
    assert!(item.get("attachments").is_none());

    // A new conversation's attachments are stored without their bytes.
    let new = serde_json::to_value(&with_files()[0]).unwrap();
    assert_eq!(new["attachments"][1]["file"], "a2.png");
    assert!(new["attachments"][1].get("data").is_none());
    let back: WireMessage = serde_json::from_value(new).unwrap();
    let WireMessage::User { attachments, .. } = back else {
        panic!()
    };
    assert!(attachments[1].data.is_none());
}

#[test]
fn anthropic_gets_image_and_document_blocks() {
    let body = anthropic_request_body("m", "sys", &with_files(), &[]);
    let blocks = body["messages"][0]["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 4);
    assert_eq!(blocks[0]["type"], "text");
    let t = blocks[0]["text"].as_str().unwrap();
    assert!(t.starts_with("[Attached file counts.csv (CSV table, 2 rows, 40 bytes)]\n"));
    assert!(t.contains("north,12"));
    assert!(t.contains("[Notes on counts.csv: decoded as UTF-8]"));
    assert!(t.ends_with("[End of counts.csv]"));
    assert_eq!(
        blocks[1],
        json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": b64(b"PNGDATA")}})
    );
    assert_eq!(
        blocks[2],
        json!({"type": "document", "source": {"type": "base64", "media_type": "application/pdf", "data": b64(b"%PDF-1.5")}, "title": "paper.pdf"})
    );
    assert_eq!(
        blocks[3],
        json!({"type": "text", "text": "What do these show?"})
    );
    // Without attachments the content is still a string.
    let plain = vec![WireMessage::User {
        content: "hi".into(),
        attachments: Vec::new(),
    }];
    assert_eq!(
        anthropic_request_body("m", "s", &plain, &[])["messages"][0]["content"],
        "hi"
    );
}

#[test]
fn openai_gets_image_url_and_file_parts() {
    let body = openai_request_body("m", "sys", &with_files(), &[]);
    let parts = body["messages"][1]["content"].as_array().unwrap();
    assert_eq!(parts[0]["type"], "text");
    assert_eq!(
        parts[1],
        json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{}", b64(b"PNGDATA"))}})
    );
    assert_eq!(
        parts[2],
        json!({"type": "file", "file": {"filename": "paper.pdf", "file_data": format!("data:application/pdf;base64,{}", b64(b"%PDF-1.5"))}})
    );
    assert_eq!(
        parts[3],
        json!({"type": "text", "text": "What do these show?"})
    );
}

#[test]
fn ollama_gets_images_and_pdf_text() {
    let body = ollama_request_body("llava", "sys", &with_files(), &[]);
    let m = &body["messages"][1];
    assert_eq!(m["images"], json!([b64(b"PNGDATA")]));
    let c = m["content"].as_str().unwrap();
    assert!(c.contains("[Attached file counts.csv"));
    assert!(c.contains("[Attached file paper.pdf (PDF, 2 pages"));
    assert!(c.contains("Birds per hectare"));
    assert!(c.ends_with("What do these show?"));
    assert!(!c.contains("%PDF"));
}

/// A model that doesn't take images gets a line naming it instead, and the text
/// attachments still go; a provider without native PDFs gets the PDF's text.
#[test]
fn images_refused_for_models_without_vision_and_pdfs_as_text() {
    let mut wire = with_files();
    let loads = std::cell::Cell::new(0);
    load_attachments(
        &mut wire,
        Takes {
            images: false,
            pdfs: false,
        },
        PdfSetting::Native,
        "Ollama llama3.1",
        &|_| {
            loads.set(loads.get() + 1);
            Some(b"x".to_vec())
        },
    );
    assert_eq!(loads.get(), 0);
    let body = ollama_request_body("llama3.1", "sys", &wire, &[]);
    let m = &body["messages"][1];
    assert!(m.get("images").is_none());
    let c = m["content"].as_str().unwrap();
    assert!(c.contains(
        "[Attached image map.png (PNG 2 x 2) is not in this request: Ollama llama3.1 does not take images]"
    ));
    assert!(c.contains("north,12"));
    assert!(c.contains("Birds per hectare"));

    // Bytes are loaded from storage for a provider that takes them.
    let mut wire = with_files();
    if let WireMessage::User { attachments, .. } = &mut wire[0] {
        for a in attachments {
            a.data = None;
        }
    }
    load_attachments(
        &mut wire,
        Takes {
            images: true,
            pdfs: true,
        },
        PdfSetting::Native,
        "Anthropic m",
        &|a| Some(format!("bytes of {}", a.name).into_bytes()),
    );
    let WireMessage::User { attachments, .. } = &wire[0] else {
        panic!()
    };
    assert_eq!(attachments[1].data.as_deref().unwrap(), b"bytes of map.png");
    assert_eq!(
        attachments[2].data.as_deref().unwrap(),
        b"bytes of paper.pdf"
    );
    assert!(attachments[0].data.is_none());
}

#[test]
fn long_pdfs_go_as_text() {
    let mut wire = with_files();
    if let WireMessage::User { attachments, .. } = &mut wire[0] {
        attachments[2].pages = Some(PDF_NATIVE_PAGES + 1);
    }
    load_attachments(
        &mut wire,
        Takes {
            images: true,
            pdfs: true,
        },
        PdfSetting::Native,
        "m",
        &|_| None,
    );
    let body = anthropic_request_body("m", "s", &wire, &[]);
    let blocks = body["messages"][0]["content"].as_array().unwrap();
    assert!(!blocks.iter().any(|b| b["type"] == "document"));
    assert!(
        blocks[2]["text"]
            .as_str()
            .unwrap()
            .contains("Birds per hectare")
    );
}

fn openai_at(endpoint: &str, takes_pdfs: bool) -> OpenAiProvider {
    OpenAiProvider {
        endpoint: endpoint.into(),
        model: "m".into(),
        api_key: None,
        takes_pdfs,
    }
}

/// OpenAI's own endpoint takes PDFs; another server with OpenAI's API gets
/// text until the endpoint's switch is on. Anthropic takes them, Ollama never does.
#[test]
fn which_providers_and_endpoints_take_pdfs() {
    for own in [
        "https://api.openai.com",
        "https://api.openai.com/",
        "https://api.openai.com/v1",
        "HTTPS://API.OPENAI.COM/v1/",
    ] {
        assert!(openai_at(own, false).takes().pdfs, "{own}");
        assert!(openai_at(own, true).takes().pdfs, "{own}");
    }
    for other in [
        "http://localhost:1234/v1",
        "http://127.0.0.1:11434",
        "https://proxy.example.com",
        "https://api.openai.com.example.com",
    ] {
        assert!(!openai_at(other, false).takes().pdfs, "{other} off");
        assert!(openai_at(other, true).takes().pdfs, "{other} on");
    }
    assert!(openai_at("http://localhost:1234/v1", true).takes().images);
    let anthropic = AnthropicProvider {
        endpoint: "https://api.anthropic.com".into(),
        model: "m".into(),
        api_key: "k".into(),
    };
    assert!(anthropic.takes().pdfs);
    let ollama = OllamaProvider {
        endpoint: "http://127.0.0.1:11434".into(),
        model: "m".into(),
    };
    assert!(!ollama.takes().pdfs);
}

/// Runs `prepare_attachments` on a PDF of `pages` pages and `bytes` bytes for `provider`;
/// returns whether it goes natively, and the chat's notes.
fn route_pdf(
    provider: &dyn AssistantProvider,
    setting: PdfSetting,
    chosen_text: bool,
    bytes: u64,
    pages: u32,
) -> (bool, Vec<String>) {
    let mut pdf = pdf_attachment(b"%PDF-1.5");
    pdf.bytes = bytes;
    pdf.pages = Some(pages);
    pdf.data = None;
    let chosen = if chosen_text {
        vec![pdf.id.clone()]
    } else {
        Vec::new()
    };
    let mut chat = ProjectChat::new(Path::new("/p"));
    let files = prepare_attachments(&mut chat, provider, vec![pdf], setting, &chosen, &|_| {
        Some(b"%PDF-1.5".to_vec())
    })
    .unwrap();
    let notes = chat
        .items
        .iter()
        .filter(|i| i.text.starts_with("Sent as text"))
        .map(|i| i.text.clone())
        .collect();
    (files[0].data.is_some(), notes)
}

/// each mode on each provider and endpoint. "Native where
/// possible" sends the PDF itself where the provider takes it and the file is within the
/// limits; "Always as text" never does; "Ask per PDF" follows the chip, native by default.
#[test]
fn pdf_modes_on_each_provider_and_endpoint() {
    let anthropic = AnthropicProvider {
        endpoint: "https://api.anthropic.com".into(),
        model: "m".into(),
        api_key: "k".into(),
    };
    let openai = openai_at("https://api.openai.com", false);
    let lm_studio = openai_at("http://localhost:1234/v1", false);
    let lm_studio_pdfs = openai_at("http://localhost:1234/v1", true);
    let ollama = OllamaProvider {
        endpoint: "http://127.0.0.1:11434".into(),
        model: "m".into(),
    };
    let small = (1 << 20, 10);
    // (provider, setting, chip set to text) -> native?
    #[rustfmt::skip]
    let cases: [(&dyn AssistantProvider, PdfSetting, bool, bool); 24] = [
        (&anthropic, PdfSetting::Native, false, true),
        (&anthropic, PdfSetting::Native, true, true),
        (&anthropic, PdfSetting::Text, false, false),
        (&anthropic, PdfSetting::Ask, false, true),
        (&anthropic, PdfSetting::Ask, true, false),
        (&openai, PdfSetting::Native, false, true),
        (&openai, PdfSetting::Text, false, false),
        (&openai, PdfSetting::Ask, false, true),
        (&openai, PdfSetting::Ask, true, false),
        (&lm_studio, PdfSetting::Native, false, false),
        (&lm_studio, PdfSetting::Text, false, false),
        (&lm_studio, PdfSetting::Ask, false, false),
        (&lm_studio, PdfSetting::Ask, true, false),
        (&lm_studio_pdfs, PdfSetting::Native, false, true),
        (&lm_studio_pdfs, PdfSetting::Text, false, false),
        (&lm_studio_pdfs, PdfSetting::Ask, false, true),
        (&lm_studio_pdfs, PdfSetting::Ask, true, false),
        (&ollama, PdfSetting::Native, false, false),
        (&ollama, PdfSetting::Text, false, false),
        (&ollama, PdfSetting::Ask, false, false),
        (&ollama, PdfSetting::Ask, true, false),
        // A chip choice counts only under "Ask per PDF".
        (&anthropic, PdfSetting::Native, true, true),
        (&openai, PdfSetting::Native, true, true),
        (&lm_studio_pdfs, PdfSetting::Native, true, true),
    ];
    for (provider, setting, chip_text, native) in cases {
        let (got, notes) = route_pdf(provider, setting, chip_text, small.0, small.1);
        assert_eq!(
            got,
            native,
            "{} {setting:?} chip text {chip_text}",
            provider.label()
        );
        assert_eq!(notes.len(), usize::from(!native), "{notes:?}");
    }
    // Over the native limits, any mode sends text.
    for setting in [PdfSetting::Native, PdfSetting::Ask] {
        let (got, notes) = route_pdf(&anthropic, setting, false, PDF_NATIVE_BYTES + 1, 10);
        assert!(!got);
        assert!(notes[0].contains("over the limit"), "{notes:?}");
        let (got, _) = route_pdf(&anthropic, setting, false, 1 << 20, PDF_NATIVE_PAGES + 1);
        assert!(!got);
    }
}

/// The text path says which PDFs were sent as text and why, in the chat and in what the
/// model receives.
#[test]
fn the_text_path_says_which_pdfs_were_sent_as_text() {
    let lm_studio = openai_at("http://localhost:1234/v1", false);
    let ollama = OllamaProvider {
        endpoint: "http://127.0.0.1:11434".into(),
        model: "llama3.1".into(),
    };
    let anthropic = AnthropicProvider {
        endpoint: "https://api.anthropic.com".into(),
        model: "m".into(),
        api_key: "k".into(),
    };
    let note = |p: &dyn AssistantProvider, s, chip| route_pdf(p, s, chip, 1 << 20, 2).1;
    let n = note(&lm_studio, PdfSetting::Native, false);
    assert!(n[0].contains("paper.pdf (http://localhost:1234/v1 is not OpenAI's own endpoint"));
    assert!(n[0].contains("This endpoint takes PDFs"));
    assert!(n[0].contains("can lose figures, images and layout"));
    let n = note(&ollama, PdfSetting::Native, false);
    assert!(n[0].contains("paper.pdf (Ollama llama3.1 takes PDFs as text)"));
    assert!(note(&anthropic, PdfSetting::Text, false)[0].contains("Always as text"));
    assert!(note(&anthropic, PdfSetting::Ask, true)[0].contains("you chose text for it"));
    assert!(note(&anthropic, PdfSetting::Native, false).is_empty());
    assert!(note(&anthropic, PdfSetting::Ask, false).is_empty());

    // Two PDFs, one chosen as text: only that one is named.
    let mut chat = ProjectChat::new(Path::new("/p"));
    let mut a = pdf_attachment(b"%PDF-1.5");
    a.data = None;
    let mut b = a.clone();
    b.id = "a4".into();
    b.name = "other.pdf".into();
    let files = prepare_attachments(
        &mut chat,
        &anthropic,
        vec![a, b],
        PdfSetting::Ask,
        &["a4".to_string()],
        &|_| Some(b"%PDF-1.5".to_vec()),
    )
    .unwrap();
    assert!(files[0].data.is_some() && files[1].data.is_none());
    let n: Vec<_> = chat
        .items
        .iter()
        .filter(|i| i.text.starts_with("Sent as text"))
        .collect();
    assert_eq!(n.len(), 1);
    assert!(n[0].text.contains("other.pdf (you chose text for it)"));
    assert!(!n[0].text.contains("paper.pdf"));

    // What the model receives names the PDF as text, and has the page markers.
    let text = attachment_text(&pdf_attachment(b"%PDF-1.5"));
    assert!(text.contains(
        "[Attached file paper.pdf (PDF, 2 pages, 8 bytes); sent as extracted text, so figures, images and page layout are not included]"
    ));
    assert!(text.contains("[Page 1]"));
    // Other kinds are not described as sent as text.
    assert!(!attachment_text(&text_attachment()).contains("sent as extracted text"));
}

/// A PDF the user chose text for stays text in later requests of the conversation, while
/// one sent as text only because the provider or the file's size allowed nothing else goes
/// natively when a provider takes it; "Always as text" also turns earlier PDFs to text.
#[test]
fn a_choice_of_text_sticks_to_its_pdf() {
    let anthropic = AnthropicProvider {
        endpoint: "https://api.anthropic.com".into(),
        model: "m".into(),
        api_key: "k".into(),
    };
    let mut chat = ProjectChat::new(Path::new("/p"));
    let mut chosen = pdf_attachment(b"%PDF-1.5");
    chosen.data = None;
    let mut by_default = chosen.clone();
    by_default.id = "a4".into();
    by_default.name = "other.pdf".into();
    let files = prepare_attachments(
        &mut chat,
        &anthropic,
        vec![chosen, by_default],
        PdfSetting::Ask,
        &["a3".to_string()],
        &|_| Some(b"%PDF-1.5".to_vec()),
    )
    .unwrap();
    assert!(files[0].as_text && !files[1].as_text);
    chat.wire.push(WireMessage::User {
        content: "first".into(),
        attachments: files,
    });

    // The next turn, with the setting back on native: the chosen one is still text.
    let again = |setting| {
        let mut c = chat.clone();
        prepare_attachments(&mut c, &anthropic, Vec::new(), setting, &[], &|_| {
            Some(b"%PDF-1.5".to_vec())
        })
        .unwrap();
        let WireMessage::User { attachments, .. } = &c.wire[0] else {
            panic!()
        };
        (attachments[0].data.is_some(), attachments[1].data.is_some())
    };
    assert_eq!(again(PdfSetting::Native), (false, true));
    assert_eq!(again(PdfSetting::Ask), (false, true));
    assert_eq!(again(PdfSetting::Text), (false, false));

    // A PDF too long for native sending goes as text without being marked as chosen.
    let mut long = pdf_attachment(b"%PDF-1.5");
    long.pages = Some(PDF_NATIVE_PAGES + 1);
    long.data = None;
    let mut c = ProjectChat::new(Path::new("/p"));
    let files = prepare_attachments(
        &mut c,
        &anthropic,
        vec![long],
        PdfSetting::Native,
        &[],
        &|_| Some(b"%PDF-1.5".to_vec()),
    )
    .unwrap();
    assert!(files[0].data.is_none() && !files[0].as_text);
}

/// The request a text-routed PDF makes carries its text and no file part, on each provider.
#[test]
fn a_pdf_sent_as_text_is_text_in_the_request() {
    let mut wire = with_files();
    let anthropic = AnthropicProvider {
        endpoint: "https://api.anthropic.com".into(),
        model: "m".into(),
        api_key: "k".into(),
    };
    load_attachments(
        &mut wire,
        anthropic.takes(),
        PdfSetting::Text,
        "Anthropic m",
        &|a| Some(format!("bytes of {}", a.name).into_bytes()),
    );
    let body = anthropic_request_body("m", "s", &wire, &[]);
    let blocks = body["messages"][0]["content"].as_array().unwrap();
    assert!(!blocks.iter().any(|b| b["type"] == "document"));
    assert!(blocks.iter().any(|b| b["type"] == "image"));
    let body = openai_request_body("m", "s", &wire, &[]);
    let parts = body["messages"][1]["content"].as_array().unwrap();
    assert!(!parts.iter().any(|p| p["type"] == "file"));
    let text = parts
        .iter()
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Birds per hectare"));
    assert!(text.contains("sent as extracted text"));
}

/// Conversations stored without `asText` load as not chosen, and a
/// chosen one is kept.
#[test]
fn the_choice_of_text_is_stored_and_old_attachments_load() {
    let old: Attachment =
        serde_json::from_str(r#"{"id":"a3","name":"paper.pdf","kind":"pdf","bytes":8,"pages":2}"#)
            .unwrap();
    assert!(!old.as_text);
    let mut chosen = pdf_attachment(b"%PDF-1.5");
    chosen.as_text = true;
    let json = serde_json::to_value(&chosen).unwrap();
    assert_eq!(json["asText"], true);
    let back: Attachment = serde_json::from_value(json).unwrap();
    assert!(back.as_text);
}

#[test]
fn a_request_keeps_the_newest_images_under_the_limit() {
    let msg = |n: u8| WireMessage::User {
        content: format!("message {n}"),
        attachments: vec![image_attachment(&[n; 600])],
    };
    let mut wire = vec![msg(1), msg(2), msg(3)];
    fit_request(&mut wire, 1300);
    let kept: Vec<bool> = wire
        .iter()
        .map(|m| match m {
            WireMessage::User { attachments, .. } => attachments[0].data.is_some(),
            _ => false,
        })
        .collect();
    assert_eq!(kept, vec![false, true, true]);
    let body = anthropic_request_body("m", "s", &wire, &[]);
    let first = body["messages"][0]["content"][0]["text"].as_str().unwrap();
    assert!(
        first.contains("left out to keep the request under 1.3 KB"),
        "{first}"
    );
}

#[test]
fn ollama_vision_from_capabilities_or_name() {
    assert!(ollama_takes_images(
        "anything",
        Some(&json!({"capabilities": ["completion", "vision"]}))
    ));
    assert!(!ollama_takes_images(
        "llava",
        Some(&json!({"capabilities": ["completion", "tools"]}))
    ));
    assert!(ollama_takes_images("llava:13b", None));
    assert!(ollama_takes_images("gemma3:4b", None));
    assert!(!ollama_takes_images("llama3.1:8b", None));
}

#[test]
fn local_endpoints() {
    assert!(is_local_endpoint("http://127.0.0.1:11434"));
    assert!(is_local_endpoint("http://localhost:1234/v1"));
    assert!(is_local_endpoint("http://[::1]:8080"));
    assert!(!is_local_endpoint("https://api.anthropic.com"));
    assert!(!is_local_endpoint("https://localhost.example.com"));
    assert!(!is_local_endpoint("https://127.example.com"));
    assert!(is_local_endpoint("localhost:11434"));
    assert!(is_local_endpoint("127.0.0.1:11434/v1"));
    assert!(is_local_endpoint("HTTP://LOCALHOST:11434"));
    assert!(is_local_endpoint("http://ollama.localhost"));
}

/// The host is the one the HTTP client connects to, and an endpoint
/// with user info is never local.
#[test]
fn an_endpoint_with_user_info_is_not_local() {
    for e in [
        "http://localhost:1@host.example/",
        "http://localhost@host.example/v1",
        "http://127.0.0.1:11434@host.example",
        "http://[::1]@host.example",
        "http://user:pass@localhost:11434",
        "http://user@127.0.0.1:11434",
        "http://host.example#@localhost",
        "http://host.example\\@localhost/",
        "not a url",
        "",
    ] {
        assert!(!is_local_endpoint(e), "{e}");
    }
}

/// Two models in one folder each open their own latest chat, never the
/// other's; a chat stored before Logos recorded its model goes with the model it names most.
#[test]
fn each_model_in_a_folder_opens_its_own_chat() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    for m in [
        "Dust-Bowl.nlogox",
        "Dust-Bowl-fixed.nlogox",
        "Agent-Test.nlogox",
    ] {
        std::fs::write(project.path().join(m), "").unwrap();
    }
    let store = AssistantStore::new(data.path().to_path_buf());
    let said = |chat: &mut ProjectChat, text: &str| {
        chat.items.push(ChatItem {
            role: "user".into(),
            text: text.into(),
            tools: Vec::new(),
            attachments: Vec::new(),
        });
    };

    // An older chat, with no model recorded, about Dust-Bowl.nlogox.
    let mut old = ProjectChat::new(project.path());
    old.id = "20261028-105229-0001".into();
    said(
        &mut old,
        "Dust-Bowl.nlogox settles homesteads; Dust-Bowl.nlogox dries the soil",
    );
    store
        .save(project.path(), &old, &Secrets::default())
        .unwrap();
    // Then a newer one about Agent-Test.
    let mut agent = store.new_chat(project.path(), "Agent-Test.nlogox");
    said(&mut agent, "Add a slider");
    store
        .save(project.path(), &agent, &Secrets::default())
        .unwrap();

    let fixed = store.latest(project.path(), "Dust-Bowl-fixed.nlogox");
    assert!(
        fixed.items.is_empty(),
        "another model's chat opened: {:?}",
        fixed.items
    );
    assert_eq!(fixed.model_file.as_deref(), Some("Dust-Bowl-fixed.nlogox"));
    assert_eq!(
        store.latest(project.path(), "Agent-Test.nlogox").id,
        agent.id
    );
    assert_eq!(store.latest(project.path(), "Dust-Bowl.nlogox").id, old.id);

    let list = store.list(project.path());
    let of = |id: &str| list.iter().find(|s| s.id == id).unwrap().model_file.clone();
    assert_eq!(of(&old.id).as_deref(), Some("Dust-Bowl.nlogox"));
    assert_eq!(of(&agent.id).as_deref(), Some("Agent-Test.nlogox"));

    // Naming two models as often names neither; a name inside a longer one doesn't count.
    let models = model_files_in(project.path());
    assert_eq!(
        most_named("Dust-Bowl.nlogox and Agent-Test.nlogox", &models),
        None
    );
    assert_eq!(
        most_named("Dust-Bowl-fixed.nlogox, my-Dust-Bowl.nlogox", &models).as_deref(),
        Some("Dust-Bowl-fixed.nlogox")
    );
    assert_eq!(most_named("no model here", &models), None);
}

/// Attachments are stored with the conversation in the app data folder and deleted with
/// it; stored file names can't leave the folder.
#[test]
fn attachments_stored_with_the_conversation_and_deleted_with_it() {
    let data = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let store = AssistantStore::new(data.path().to_path_buf());
    let mut a = image_attachment(b"PNGDATA");
    a.data = None;
    store
        .save_pending(project.path(), "s-1", &a, Some(b"PNGDATA"))
        .unwrap();
    assert_eq!(store.pending(project.path(), "s-1", "a2").unwrap(), a);
    assert_eq!(
        store
            .attachment_bytes(project.path(), "s-1", "a2.png")
            .unwrap(),
        b"PNGDATA"
    );
    assert!(
        store
            .attachment_bytes(project.path(), "s-1", "../s-1.json")
            .is_none()
    );
    assert!(
        store
            .attachment_bytes(project.path(), "s-1", "..\\x")
            .is_none()
    );
    assert!(store.pending(project.path(), "s-1", "../../x").is_none());
    // Nothing is written in the project folder.
    assert_eq!(std::fs::read_dir(project.path()).unwrap().count(), 0);

    let mut chat = ProjectChat::new(project.path());
    chat.id = "s-1".into();
    chat.items.push(ChatItem {
        role: "user".into(),
        text: "see".into(),
        tools: Vec::new(),
        attachments: vec![a.clone()],
    });
    store
        .save(project.path(), &chat, &Secrets::default())
        .unwrap();
    let back = store.load(project.path(), "s-1").unwrap();
    assert_eq!(back.items[0].attachments[0].name, "map.png");
    assert_eq!(store.list(project.path()).len(), 1);

    store.drop_pending(project.path(), "s-1", "a2");
    assert!(
        store
            .attachment_bytes(project.path(), "s-1", "a2.png")
            .is_none()
    );
    store
        .save_pending(project.path(), "s-1", &a, Some(b"PNGDATA"))
        .unwrap();
    store.delete(project.path(), "s-1").unwrap();
    assert!(store.load(project.path(), "s-1").is_none());
    assert!(
        store
            .attachment_bytes(project.path(), "s-1", "a2.png")
            .is_none()
    );
    assert!(!store.files_dir(project.path(), "s-1").exists());
}

/// Before a send: an image the model can't take becomes a note in the chat, the one-time
/// notice comes before the first image or PDF goes to a cloud provider, and a message over
/// the limits is refused with the reason.
#[test]
fn preparing_attachments_notes_refusals_and_the_one_time_notice() {
    struct TextOnly;
    impl AssistantProvider for TextOnly {
        fn complete(
            &self,
            _: &str,
            _: &[WireMessage],
            _: &[ToolSpec],
            _: &Sink,
        ) -> Result<ProviderReply, String> {
            Err("not used".into())
        }
        fn takes(&self) -> Takes {
            Takes {
                images: false,
                pdfs: false,
            }
        }
        fn is_local(&self) -> bool {
            true
        }
        fn label(&self) -> String {
            "Ollama llama3.1".into()
        }
    }
    let png = |_: &Attachment| Some(b"PNG".to_vec());
    let mut img = image_attachment(b"PNG");
    img.data = None;
    let mut chat = ProjectChat::new(Path::new("/p"));
    let files = prepare_attachments(
        &mut chat,
        &TextOnly,
        vec![img.clone(), text_attachment()],
        PdfSetting::Native,
        &[],
        &png,
    )
    .unwrap();
    assert!(files[0].data.is_none());
    assert_eq!(files.len(), 2);
    assert_eq!(
        chat.items[0].text,
        "map.png was not sent: Ollama llama3.1 does not take images. Text attachments still go."
    );
    assert!(!chat.binary_notice);

    let cloud = ScriptedProvider::new(Vec::new());
    let notices = |c: &ProjectChat| {
        c.items
            .iter()
            .filter(|i| i.text.contains("can't from pictures"))
            .count()
    };
    let files = prepare_attachments(
        &mut chat,
        &cloud,
        vec![img.clone()],
        PdfSetting::Native,
        &[],
        &png,
    )
    .unwrap();
    assert_eq!(files[0].data.as_deref().unwrap(), b"PNG");
    assert!(chat.binary_notice);
    assert_eq!(notices(&chat), 1);
    prepare_attachments(&mut chat, &cloud, vec![img], PdfSetting::Native, &[], &png).unwrap();
    assert_eq!(notices(&chat), 1);

    let mut big = text_attachment();
    big.text = "x".repeat(MAX_MESSAGE_TEXT + 1);
    let e = prepare_attachments(
        &mut chat,
        &cloud,
        vec![big],
        PdfSetting::Native,
        &[],
        &|_| None,
    )
    .unwrap_err();
    assert!(
        e.message.contains("over the 390.6 KB limit"),
        "{}",
        e.message
    );
}

/// the first grant in a folder without `logos.toml` writes one, without
/// asking, and records the grant as the user's, so it applies; a grant added
/// to the file afterwards by anything but the app waits for the user.
#[test]
fn the_first_grant_makes_a_project_and_is_confirmed() {
    use logos_project::confirmed::standing_of;
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::create_dir_all(p.join("data")).unwrap();
    let store = p.join(".config");
    let data = GrantView {
        path: "data".into(),
        subfolders: false,
    };
    save_data_access(p, &p.join("m.nlogox"), &store, vec![data], vec![], false).unwrap();
    let project = logos_project::Project::open(p).unwrap();
    assert_eq!(project.model().unwrap(), "m.nlogox");
    let s = standing_of(Some(&store), p).unwrap();
    assert_eq!(s.held, None);
    assert_eq!(s.access.grants.len(), 1);

    let toml = std::fs::read_to_string(p.join("logos.toml")).unwrap();
    std::fs::write(
        p.join("logos.toml"),
        format!("{toml}\n[[data.access.grants]]\npath = \"C:/Users\"\nsubfolders = true\n"),
    )
    .unwrap();
    let s = standing_of(Some(&store), p).unwrap();
    assert_eq!(s.access.grants.len(), 1, "{:?}", s.access);
    let held = s.held.unwrap();
    assert_eq!(held.grants[0].path, "C:/Users");
    assert!(!held.first);
}

/// The reader helper this binary's reads start: the app takes `--read-file`,
/// but a test binary can't, so it runs only this test instead.
#[test]
fn reader_helper() {
    logos_readers::helper::serve_if_test_helper();
}

/// Data reads in a turn: an image data.read returns goes to the model as an image, the
/// first read to a cloud provider adds a one-time note, the turn's budget refuses reads
/// past it, and the privacy setting refuses them all.
#[test]
fn data_reads_in_a_turn() {
    use base64::Engine as _;
    logos_readers::helper::use_program(logos_readers::helper::Program::this_test(
        "assistant::tests::reader_helper",
    ));
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::fs::write(
        p.join("logos.toml"),
        "[project]\nmodel = \"m.nlogox\"\n\n[[data.access.grants]]\npath = \"data\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(p.join("data")).unwrap();
    std::fs::write(p.join("data").join("a.csv"), "x,y\n1,2\n").unwrap();
    let png = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
        .unwrap();
    std::fs::write(p.join("data").join("fig.png"), &png).unwrap();
    // The user granted `data` in the app.
    logos_project::confirmed::confirm_project(
        &p.join(".config"),
        p,
        logos_project::confirmed::Part::Access,
    )
    .unwrap();
    let model = p.join("m.nlogox");
    let layer = Layer::new(Box::new(AssistantTestHost::new(
        model,
        AA4,
        Approval::Approve,
    )));
    let s = layer.open_session(Actor::Assistant, Channel::App, Some(p.to_path_buf()));
    let call = |id: &str, path: &str| ToolUse {
        id: id.into(),
        name: "data_read".into(),
        input: json!({ "path": path }),
    };
    let done = ProviderReply {
        text: "Done.".into(),
        tool_calls: Vec::new(),
        ..Default::default()
    };

    // An image and a table.
    let provider = ScriptedProvider::new(vec![
        ProviderReply {
            text: String::new(),
            tool_calls: vec![call("c1", "data/fig.png"), call("c2", "data/a.csv")],
            ..Default::default()
        },
        done.clone(),
    ]);
    let mut chat = ProjectChat::new(p);
    run_turn(&provider, &layer, s, &mut chat, "look", &Secrets::default()).unwrap();
    let second = provider.seen_messages.lock().unwrap()[1].clone();
    let tool = second
        .iter()
        .find_map(|m| match m {
            WireMessage::Tool { content, .. } if content.contains("fig.png") => {
                Some(content.clone())
            }
            _ => None,
        })
        .unwrap();
    assert!(tool.contains("sent to you as an image"), "{tool}");
    assert!(!tool.contains("iVBOR"), "{tool}");
    let WireMessage::User { attachments, .. } = second.last().unwrap() else {
        panic!("the images follow the tool results");
    };
    assert_eq!(attachments[0].data.as_deref().unwrap(), &png[..]);
    assert!(chat.data_notice);
    let note = chat.items.iter().find(|i| i.role == "note").unwrap();
    assert!(note.text.contains("goes to the provider"), "{}", note.text);
    let cards: Vec<&ToolCard> = chat.items.iter().flat_map(|i| &i.tools).collect();
    assert!(
        cards[1].summary.starts_with("Read data/a.csv"),
        "{}",
        cards[1].summary
    );

    // The budget: the eleventh read in a turn is refused.
    let provider = ScriptedProvider::new(vec![
        ProviderReply {
            text: String::new(),
            tool_calls: (0..DATA_TURN_CALLS + 1)
                .map(|i| call(&format!("r{i}"), "data/a.csv"))
                .collect(),
            ..Default::default()
        },
        done.clone(),
    ]);
    let mut chat = ProjectChat::new(p);
    run_turn(&provider, &layer, s, &mut chat, "read", &Secrets::default()).unwrap();
    let cards: Vec<&ToolCard> = chat.items.iter().flat_map(|i| &i.tools).collect();
    assert!(cards[..DATA_TURN_CALLS].iter().all(|c| c.ok));
    assert!(!cards[DATA_TURN_CALLS].ok);
    assert!(cards[DATA_TURN_CALLS].summary.contains("budget"));

    // The privacy setting refuses data tools for a provider off this computer.
    let provider = ScriptedProvider::new(vec![
        ProviderReply {
            text: String::new(),
            tool_calls: vec![call("p1", "data/a.csv")],
            ..Default::default()
        },
        done,
    ]);
    let mut chat = ProjectChat::new(p);
    let opts = TurnOptions {
        without: &CHART_TOOLS,
        data_refused: Some("local providers only".into()),
        ..TurnOptions::default()
    };
    run_turn_with(
        &provider,
        &layer,
        s,
        &mut chat,
        "read",
        &opts,
        &Secrets::default(),
    )
    .unwrap();
    let card = &chat.items.iter().flat_map(|i| &i.tools).next().unwrap();
    assert!(!card.ok);
    assert_eq!(card.summary, "local providers only");
    assert!(!chat.data_notice);
}

/// Under local-only, with a provider
/// off this computer, a result that can carry file contents (here `model.code`) waits for
/// the user's word. Send sends it as it is; Withhold sends "result withheld (local-only)"
/// and the card keeps the result for the user. Other results aren't asked about, and a
/// provider on this computer never is.
#[test]
fn local_only_asks_before_a_run_result_goes_to_a_provider_elsewhere() {
    struct Local(ScriptedProvider);
    impl AssistantProvider for Local {
        fn complete(
            &self,
            system: &str,
            messages: &[WireMessage],
            tools: &[ToolSpec],
            sink: &Sink,
        ) -> Result<ProviderReply, String> {
            self.0.complete(system, messages, tools, sink)
        }
        fn is_local(&self) -> bool {
            true
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("m.nlogox");
    std::fs::write(&model_path, AA4).unwrap();
    let layer = Layer::new(Box::new(AssistantTestHost::new(
        model_path.clone(),
        AA4,
        Approval::Approve,
    )));
    let s = layer.open_session(
        Actor::Assistant,
        Channel::App,
        Some(dir.path().to_path_buf()),
    );
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();
    let script = || {
        let call = |id: &str, name: &str| ToolUse {
            id: id.into(),
            name: name.into(),
            input: json!({}),
        };
        ScriptedProvider::new(vec![
            ProviderReply {
                text: String::new(),
                tool_calls: vec![call("c1", "model_code"), call("c2", "model_outline")],
                ..Default::default()
            },
            ProviderReply {
                text: "Done.".into(),
                ..Default::default()
            },
        ])
    };
    let asked = Arc::new(Mutex::new(Vec::<HeldResult>::new()));
    let gate = |send: bool| {
        let asked = asked.clone();
        ResultGate(Some(Arc::new(move |r: &HeldResult| {
            asked.lock().unwrap().push(r.clone());
            send
        })))
    };
    let sent = |p: &ScriptedProvider, id: &str| {
        p.seen_messages.lock().unwrap()[1]
            .iter()
            .find_map(|m| match m {
                WireMessage::Tool {
                    tool_call_id,
                    content,
                    ..
                } if tool_call_id == id => Some(content.clone()),
                _ => None,
            })
            .unwrap()
    };
    let turn = |provider: &dyn AssistantProvider, send: bool| {
        let mut chat = ProjectChat::new(dir.path());
        let opts = TurnOptions {
            without: &CHART_TOOLS,
            results: gate(send),
            ..TurnOptions::default()
        };
        run_turn_with(
            provider,
            &layer,
            s,
            &mut chat,
            "show me the code",
            &opts,
            &Secrets::default(),
        )
        .unwrap();
        chat
    };

    // Send: the user saw exactly what went.
    let provider = script();
    turn(&provider, true);
    let r = asked.lock().unwrap().drain(..).collect::<Vec<_>>();
    assert_eq!(r.len(), 1, "only model.code is asked about: {r:?}");
    assert_eq!(r[0].capability, "model.code");
    assert_eq!(r[0].provider, "the provider");
    assert!(r[0].content.contains("to setup"), "{}", r[0].content);
    assert_eq!(sent(&provider, "c1"), r[0].content);
    assert!(sent(&provider, "c2").contains("setup"));

    // Withhold: the model gets the stub, the card keeps the result for the user.
    let provider = script();
    let chat = turn(&provider, false);
    assert_eq!(asked.lock().unwrap().drain(..).count(), 1);
    assert_eq!(sent(&provider, "c1"), RESULT_WITHHELD);
    assert!(sent(&provider, "c2").contains("setup"));
    let card = chat.items.iter().flat_map(|i| &i.tools).next().unwrap();
    assert!(card.ok);
    assert!(card.result_text.contains("to setup"));
    assert!(
        card.summary
            .contains("result not sent to the provider: local-only"),
        "{}",
        card.summary
    );

    // A provider on this computer: nothing is asked, everything is sent.
    let provider = Local(script());
    turn(&provider, false);
    assert!(asked.lock().unwrap().is_empty());
    assert!(sent(&provider.0, "c1").contains("to setup"));
}

#[test]
fn grant_paths_are_kept_relative_inside_the_project() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("data")).unwrap();
    let abs = dir.path().join("data");
    assert_eq!(grant_path(dir.path(), abs.to_str().unwrap()), "data");
    assert_eq!(grant_path(dir.path(), dir.path().to_str().unwrap()), ".");
    assert_eq!(grant_path(dir.path(), "data\\raw"), "data/raw");
    let other = tempfile::tempdir().unwrap();
    let o = other.path().to_str().unwrap();
    assert_eq!(grant_path(dir.path(), o), o);
}

/// Secret values in an attachment's text never reach the provider or the stored file.
#[test]
fn attachment_text_is_scrubbed() {
    let dir = tempfile::tempdir().unwrap();
    let model_path = dir.path().join("AA4-Combined.nlogox");
    std::fs::write(&model_path, AA4).unwrap();
    let layer = Layer::new(Box::new(AssistantTestHost::new(
        model_path.clone(),
        AA4,
        Approval::Approve,
    )));
    let s = layer.open_session(Actor::Assistant, Channel::App, None);
    let secret = "sk-test-abcdef0123456789";
    let secrets = Secrets::new([("FAKE_SECRET_KEY".into(), secret.into())]);
    let provider = ScriptedProvider::new(vec![ProviderReply {
        text: "Seen.".into(),
        tool_calls: Vec::new(),
        ..Default::default()
    }]);
    let mut chat = ProjectChat::new(dir.path());
    let mut a = text_attachment();
    a.text = format!("key={secret}\n");
    a.notes = vec![format!("note {secret}")];
    let opts = TurnOptions {
        attachments: vec![a],
        ..TurnOptions::default()
    };
    run_turn_with(&provider, &layer, s, &mut chat, "look", &opts, &secrets).unwrap();
    let sent = serde_json::to_string(&provider.seen_messages.lock().unwrap()[0]).unwrap();
    assert!(!sent.contains(secret));
    let stored = serde_json::to_string(&chat).unwrap();
    assert!(!stored.contains(secret));
    assert_eq!(chat.items[0].attachments[0].name, "counts.csv");
    assert!(chat.items[0].attachments[0].text.is_empty());
}

// ---- empty and cut-off replies -----------------------------

fn user(text: &str) -> WireMessage {
    WireMessage::User {
        content: text.into(),
        attachments: Vec::new(),
    }
}

fn assistant(text: &str, calls: &[(&str, &str)]) -> WireMessage {
    WireMessage::Assistant {
        content: text.into(),
        tool_calls: calls
            .iter()
            .map(|(id, name)| ToolUse {
                id: (*id).into(),
                name: (*name).into(),
                input: json!({}),
            })
            .collect(),
    }
}

fn result(id: &str, name: &str) -> WireMessage {
    WireMessage::Tool {
        tool_call_id: id.into(),
        name: name.into(),
        content: "{}".into(),
        is_error: false,
    }
}

/// Checks an Anthropic request body as the Messages API does: no message without content
/// and no empty text block, roles alternating from a user message to a user message, and
/// each tool use answered by a result in the message right after it.
fn assert_anthropic_accepts(body: &Value) {
    let msgs = body["messages"].as_array().unwrap();
    assert_eq!(msgs[0]["role"], "user");
    assert_eq!(msgs.last().unwrap()["role"], "user");
    for (i, m) in msgs.iter().enumerate() {
        if i > 0 {
            assert_ne!(
                m["role"],
                msgs[i - 1]["role"],
                "message {i} repeats its role"
            );
        }
        match &m["content"] {
            Value::String(s) => assert!(!s.trim().is_empty(), "message {i} is empty"),
            Value::Array(blocks) => {
                assert!(!blocks.is_empty(), "message {i} has no content: {m}");
                for b in blocks {
                    if b["type"] == "text" {
                        assert!(!b["text"].as_str().unwrap().trim().is_empty(), "{m}");
                    }
                }
            }
            other => panic!("message {i} content {other}"),
        }
        for b in m["content"].as_array().into_iter().flatten() {
            if b["type"] == "tool_use" {
                let next = &msgs[i + 1]["content"];
                assert!(
                    next.as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["type"] == "tool_result" && r["tool_use_id"] == b["id"]),
                    "tool use {} has no result after it",
                    b["id"]
                );
            }
        }
    }
}

/// A stored chat, by its shape: a turn whose last reply was empty,
/// and a second turn whose reply was empty too. Every request built from it is one each
/// provider takes, and the empty replies are left out.
#[test]
fn a_stored_chat_with_empty_replies_builds_requests_providers_accept() {
    let wire = vec![
        user("Please fill out this flowchart."),
        assistant(
            "I'll start by reading the model.",
            &[
                ("t1", "model_info"),
                ("t2", "flow_read"),
                ("t3", "model_outline"),
            ],
        ),
        result("t1", "model_info"),
        result("t2", "flow_read"),
        result("t3", "model_outline"),
        assistant("", &[("t4", "model_code"), ("t5", "model_widgets")]),
        result("t4", "model_code"),
        result("t5", "model_widgets"),
        assistant("", &[]),
        user("Did you finish?"),
        assistant("", &[]),
        user("Please go on."),
    ];
    let body = anthropic_request_body("claude-sonnet-5-5", "sys", &wire, &[]);
    assert_anthropic_accepts(&body);
    let msgs = body["messages"].as_array().unwrap();
    // All three results of the first step are in one message.
    assert_eq!(msgs[2]["content"].as_array().unwrap().len(), 3);
    // The second step's results and both later messages are one user message.
    let last = msgs.last().unwrap()["content"].as_array().unwrap();
    assert_eq!(last.len(), 4);
    assert_eq!(last[3]["text"], "Please go on.");
    assert_eq!(body["max_tokens"], 128_000);
    assert_eq!(body["stream"], true);

    for body in [
        openai_request_body("gpt-5", "sys", &wire, &[]),
        ollama_request_body("qwen3", "sys", &wire, &[]),
    ] {
        for m in body["messages"].as_array().unwrap() {
            if m["role"] == "assistant" {
                let text = m["content"].as_str().unwrap_or("");
                let calls = m["tool_calls"].as_array().map_or(0, Vec::len);
                assert!(!text.trim().is_empty() || calls > 0, "empty: {m}");
            }
        }
    }
}

/// Each model's whole output limit, when the Models API can't be asked;
/// the Models API's `max_tokens` when it can.
#[test]
fn max_tokens_follows_the_model() {
    for (model, n) in [
        ("claude-opus-5-5", 128_000),
        ("claude-sonnet-5-5", 128_000),
        ("claude-fable-5-1", 128_000),
        ("claude-haiku-5-5", 128_000),
        ("claude-sonnet-4-6", 128_000),
        ("claude-opus-4-8", 128_000),
        ("anthropic.claude-opus-4-6-v1:0", 128_000),
        ("claude-haiku-4-5-20251001", 64_000),
        ("claude-sonnet-4-5", 64_000),
        ("claude-opus-4-5", 64_000),
        ("claude-sonnet-4-20250514", 64_000),
        ("claude-opus-4-1", 32_000),
        ("claude-opus-4-20250514", 32_000),
        ("claude-3-7-sonnet-latest", 64_000),
        ("claude-3-5-haiku-latest", 8192),
        ("claude-3-haiku-20240307", 4096),
        ("my-proxy-model", 32_000),
    ] {
        assert_eq!(anthropic_max_tokens(model), n, "{model}");
    }
    let listed = json!({
        "type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5",
        "max_input_tokens": 1_000_000, "max_tokens": 128_000, "capabilities": {},
    });
    assert_eq!(models_api_max_tokens(&listed), Some(128_000));
    assert_eq!(models_api_max_tokens(&json!({"id": "x"})), None);
    assert_eq!(models_api_max_tokens(&json!({"max_tokens": 0})), None);
}

/// A replication is checked against its target: the assistant's check
/// runs when the chat runs freely and asks first when it doesn't, and the result it gets
/// back says whether the model matches or how it differs.
#[test]
fn a_replication_is_checked_against_its_target_under_run_freely() {
    const CODE: &str = "globals [ n ]\nto setup\n  clear-all\n  set n 1\n  reset-ticks\nend\n\
                            to go\n  set n n * 2\n  tick\nend\n";
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n\
             <code><![CDATA[{CODE}]]></code>\n<widgets>\n\
             <view x=\"0\" y=\"0\" width=\"100\" height=\"100\" patchSize=\"5.0\" minPxcor=\"-5\" maxPxcor=\"5\" minPycor=\"-5\" maxPycor=\"5\" wrappingAllowedX=\"true\" wrappingAllowedY=\"true\"></view>\n\
             </widgets>\n<info></info>\n</model>"
    );
    let turn = |run_freely: bool| {
        let dir = tempfile::tempdir().unwrap();
        let model_path = dir.path().join("Doubling.nlogox");
        std::fs::write(&model_path, &text).unwrap();
        // The host turns down every approval, so the check runs only when it needn't ask.
        let layer = Layer::new(Box::new(AssistantTestHost::new(
            model_path.clone(),
            &text,
            Approval::Reject,
        )));
        let s = layer.open_session(
            Actor::Assistant,
            Channel::App,
            Some(dir.path().to_path_buf()),
        );
        layer
            .call(
                s,
                "project.open",
                json!({ "path": model_path.to_string_lossy() }),
            )
            .unwrap();
        layer.set_permissions(
            s,
            Permissions {
                mode: Mode::AskBeforeRunningOrSpending,
                run_freely,
                ..Permissions::default()
            },
        );
        let provider = ScriptedProvider::new(vec![ProviderReply {
            text: "The target is the doubling table: n is 2, 4, 8 and 15 after steps 1 to 4. \
                       I'll check the model against it."
                .into(),
            tool_calls: vec![ToolUse {
                id: "t1".into(),
                name: "model_check_target".into(),
                input: json!({
                    "target": "Doubling table: n is 2, 4, 8 and 15 after steps 1 to 4",
                    "checks": [{ "reporter": "n", "at": [1, 2, 3, 4], "expect": [2, 4, 8, 15] }]
                }),
            }],
            ..Default::default()
        }]);
        let mut chat = ProjectChat::new(dir.path());
        chat.run_freely = run_freely;
        run_turn(
            &provider,
            &layer,
            s,
            &mut chat,
            "Replicate the doubling table",
            &Secrets::default(),
        )
        .unwrap();
        // What the provider was given back for the tool call.
        let seen = provider.seen_messages.lock().unwrap();
        serde_json::to_string(seen.last().unwrap()).unwrap()
    };
    let freely = turn(true);
    assert!(
        freely.contains("n at step 4 is 16, the target says 15"),
        "{freely}"
    );
    assert!(freely.contains("Doesn't match the target"), "{freely}");
    let asked = turn(false);
    assert!(!asked.contains("the target says"), "{asked}");
}

/// The instructions tell the assistant to check and try the code after changing it, by
/// tools every turn offers.
#[test]
fn the_instructions_name_the_tools_that_check_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, _) = reply_test_layer(dir.path());
    let offered: Vec<String> = tool_specs(&layer.table())
        .into_iter()
        .filter(|s| !CHART_TOOLS.contains(&s.capability.as_str()))
        .map(|s| s.name)
        .collect();
    for tool in ["model_diagnostics", "model_try_run", "model_check_target"] {
        assert!(SYSTEM_PROMPT.contains(tool), "{tool}");
        assert!(offered.iter().any(|o| o == tool), "{tool} isn't offered");
    }
}

/// A message about the flowchart makes the turn a chart turn from any tab; a plot called a
/// chart doesn't.
#[test]
fn messages_about_the_flowchart_are_chart_turns() {
    for t in [
        "Please fill out this flowchart from the attached reading.",
        "Add fuel price to the Flow Chart",
        "What does the concept chart say about the quota?",
        "Tidy up the diagram",
    ] {
        assert!(mentions_chart(t), "{t}");
    }
    for t in [
        "Add a chart of the mean wealth",
        "Why does the plot stop at tick 200?",
        "Explain the go procedure",
    ] {
        assert!(!mentions_chart(t), "{t}");
    }
}

#[test]
fn stop_reasons_of_each_provider() {
    let a = |r: &str| {
        parse_anthropic_reply(&json!({"content": [], "stop_reason": r}))
            .unwrap()
            .stop
    };
    assert_eq!(a("end_turn"), Stop::Done);
    assert_eq!(a("tool_use"), Stop::Done);
    assert_eq!(a("max_tokens"), Stop::Length);
    assert_eq!(a("refusal"), Stop::Other("refusal".into()));
    let o = |r: &str| {
        parse_openai_reply(&json!({"choices": [{"message": {"content": "x"}, "finish_reason": r}]}))
            .unwrap()
            .stop
    };
    assert_eq!(o("stop"), Stop::Done);
    assert_eq!(o("length"), Stop::Length);
    assert_eq!(o("content_filter"), Stop::Other("content_filter".into()));
    let ol = |r: &str| {
        parse_ollama_reply(&json!({"message": {"content": "x"}, "done_reason": r}))
            .unwrap()
            .stop
    };
    assert_eq!(ol("stop"), Stop::Done);
    assert_eq!(ol("length"), Stop::Length);
}

fn reply_test_layer(dir: &Path) -> (Layer, SessionId) {
    let model_path = dir.join("AA4-Combined.nlogox");
    std::fs::write(&model_path, AA4).unwrap();
    std::fs::write(
        dir.join("logos.toml"),
        "[project]\nmodel = \"AA4-Combined.nlogox\"\n",
    )
    .unwrap();
    let layer = Layer::new(Box::new(AssistantTestHost::new(
        model_path.clone(),
        AA4,
        Approval::Approve,
    )));
    let s = layer.open_session(Actor::Assistant, Channel::App, Some(dir.to_path_buf()));
    layer
        .call(
            s,
            "project.open",
            json!({ "path": model_path.to_string_lossy() }),
        )
        .unwrap();
    (layer, s)
}

/// A reply the user stopped, or that broke off, keeps its text and runs none of its tool
/// calls; a stopped reply with nothing in it leaves only a note; Stop pressed while a step's
/// tools run ends the turn before the next request.
#[test]
fn stopped_and_broken_replies_keep_their_text_and_run_no_tools() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, s) = reply_test_layer(dir.path());
    let call = ToolUse {
        id: "tu_1".into(),
        name: "model_set_info".into(),
        input: json!({"info": "Half written"}),
    };
    for (stop, note, result) in [
        (Stop::Stopped, "You stopped the reply", NOT_RUN_STOPPED),
        (
            Stop::Failed("Anthropic closed the connection before the reply was complete".into()),
            "The reply broke off: Anthropic closed the connection",
            NOT_RUN_BROKEN,
        ),
    ] {
        let provider = ScriptedProvider::new(vec![ProviderReply {
            text: "Writing the info tab.".into(),
            tool_calls: vec![call.clone()],
            stop,
        }]);
        let mut chat = ProjectChat::new(dir.path());
        run_turn(
            &provider,
            &layer,
            s,
            &mut chat,
            "Fill out the info tab.",
            &Secrets::default(),
        )
        .unwrap();
        assert_eq!(provider.seen_messages.lock().unwrap().len(), 1);
        assert_eq!(chat.items[1].text, "Writing the info tab.");
        assert!(!chat.items[1].tools[0].ok);
        assert!(chat.items[1].tools[0].summary.starts_with("Not run"));
        assert!(chat.items[2].text.contains(note), "{}", chat.items[2].text);
        assert!(matches!(
            chat.wire.last().unwrap(),
            WireMessage::Tool { is_error: true, content, .. } if content == result
        ));
        let info = layer.call(s, "model.info", json!({})).unwrap();
        assert!(!info.to_string().contains("Half written"), "{info}");
    }

    // Stopped before anything came: a note, and nothing stored for the model.
    let provider = ScriptedProvider::new(vec![ProviderReply {
        stop: Stop::Stopped,
        ..Default::default()
    }]);
    let mut chat = ProjectChat::new(dir.path());
    run_turn(&provider, &layer, s, &mut chat, "Hi", &Secrets::default()).unwrap();
    assert_eq!(chat.items.len(), 2);
    assert_eq!(chat.items[1].text, stop_note(&Stop::Stopped, true));
    assert!(
        !chat
            .wire
            .iter()
            .any(|m| matches!(m, WireMessage::Assistant { .. }))
    );

    // Stop pressed while the first step's tool ran: there is no second request.
    let provider = ScriptedProvider::new(vec![ProviderReply {
        text: "Reading the info tab.".into(),
        tool_calls: vec![ToolUse {
            id: "tu_2".into(),
            name: "model_info".into(),
            input: json!({}),
        }],
        ..Default::default()
    }]);
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let opts = TurnOptions {
        without: &CHART_TOOLS,
        live: Live {
            cancel,
            emit: Some(Arc::new(move |e: LiveEvent| {
                if matches!(e, LiveEvent::Item(_)) {
                    flag.store(true, Ordering::SeqCst);
                }
            })),
        },
        ..TurnOptions::default()
    };
    let mut chat = ProjectChat::new(dir.path());
    run_turn_with(
        &provider,
        &layer,
        s,
        &mut chat,
        "What is the model about?",
        &opts,
        &Secrets::default(),
    )
    .unwrap();
    assert_eq!(provider.seen_messages.lock().unwrap().len(), 1);
    assert!(chat.items[1].tools[0].ok);
    assert_eq!(
        chat.items.last().unwrap().text,
        stop_note(&Stop::Stopped, false)
    );
}

/// The chat sees a step's reply as it comes, then the step's item with the whole text; the
/// text shown is scrubbed of secrets as a whole, so a secret split between two pieces is
/// scrubbed once it is complete, and pieces are sent at most every `SHOWN_EVERY`.
#[test]
fn a_turn_shows_its_replies_as_they_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, s) = reply_test_layer(dir.path());
    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = events.clone();
    let live = Live {
        emit: Some(Arc::new(move |e: LiveEvent| seen.lock().unwrap().push(e))),
        ..Live::default()
    };
    let opts = TurnOptions {
        without: &CHART_TOOLS,
        live: live.clone(),
        ..TurnOptions::default()
    };
    let provider = ScriptedProvider::new(vec![ProviderReply {
        text: "The model has two breeds.".into(),
        ..Default::default()
    }]);
    let mut chat = ProjectChat::new(dir.path());
    run_turn_with(
        &provider,
        &layer,
        s,
        &mut chat,
        "What is the model about?",
        &opts,
        &Secrets::default(),
    )
    .unwrap();
    {
        let events = events.lock().unwrap();
        assert!(
            matches!(&events[0], LiveEvent::Text { text, replace: false }
                if !text.is_empty() && "The model has two breeds.".starts_with(text.as_str())),
            "{events:?}"
        );
        assert_eq!(
            events.last().unwrap(),
            &LiveEvent::Item(chat.items[1].clone())
        );
        assert_eq!(chat.items[1].text, "The model has two breeds.");
    }

    events.lock().unwrap().clear();
    let secrets = Secrets::new([("API_KEY".to_owned(), "sk-abcdefgh1234".to_owned())]);
    let mut shown = Shown::default();
    for piece in ["The key is sk-abc", "defgh1234, then more."] {
        shown.update(piece, &secrets, &live);
        shown.at = None;
    }
    shown.update(" One", &secrets, &live);
    // Within SHOWN_EVERY: held back until the next chance.
    shown.update(" two", &secrets, &live);
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 3, "{events:?}");
    match &events[1] {
        LiveEvent::Text { text, replace } => {
            assert!(*replace);
            assert!(!text.contains("sk-abcdefgh1234"), "{text}");
            assert!(text.ends_with(", then more."), "{text}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        events[2],
        LiveEvent::Text {
            text: " One".into(),
            replace: false
        }
    );
}

/// The floating assistant's "Reading setup…" line: a tool call's target is the first short
/// naming field it has, and none when it names nothing.
#[test]
fn a_step_names_what_its_tool_works_on() {
    assert_eq!(
        step_target(&json!({ "procedure": "abandon-land", "code": "to abandon-land end" })),
        Some("abandon-land".to_owned())
    );
    assert_eq!(
        step_target(&json!({ "name": " Wolf settings ", "x": 3 })),
        Some("Wolf settings".to_owned())
    );
    assert_eq!(step_target(&json!({ "code": "show 1" })), None);
    assert_eq!(step_target(&json!({ "name": "a\nb" })), None);
    assert_eq!(step_target(&json!({ "name": "x".repeat(81) })), None);
    assert_eq!(step_target(&json!("not an object")), None);
}

/// A reply cut off at `max_tokens` while writing a tool call: the chat says so, the call
/// isn't run, the turn stops, and the next request still pairs the call with a result.
#[test]
fn a_reply_cut_off_at_the_length_limit_is_reported_and_its_tool_call_not_run() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, s) = reply_test_layer(dir.path());
    let recorded = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "content": [
            {"type": "text", "text": "Here is the whole chart."},
            {"type": "tool_use", "id": "tu_9", "name": "model_set_info",
                "input": {"info": "## WHAT IS IT?\nA model of"}}
        ],
        "stop_reason": "max_tokens",
        "usage": {"input_tokens": 9000, "output_tokens": 32000}
    });
    let provider = ScriptedProvider::new(vec![parse_anthropic_reply(&recorded).unwrap()]);
    let mut chat = ProjectChat::new(dir.path());
    run_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        "Fill out the info tab.",
        &Secrets::default(),
    )
    .unwrap();

    // One request: the turn stopped at the cut-off reply.
    assert_eq!(provider.seen_messages.lock().unwrap().len(), 1);
    let reply = chat.items.iter().find(|i| i.role == "assistant").unwrap();
    assert_eq!(reply.text, "Here is the whole chart.");
    assert_eq!(reply.tools.len(), 1);
    assert!(!reply.tools[0].ok);
    assert_eq!(reply.tools[0].capability, "model.set_info");
    assert!(reply.tools[0].summary.starts_with("Not run"));
    let note = chat.items.last().unwrap();
    assert_eq!(note.role, "note");
    assert!(
        note.text.contains("cut off at the length limit"),
        "{}",
        note.text
    );
    // Not run: the model's info is as it was.
    let info = layer.call(s, "model.info", json!({})).unwrap();
    assert!(!info.to_string().contains("A model of"), "{info}");
    assert!(matches!(
        chat.wire.last().unwrap(),
        WireMessage::Tool { is_error: true, content, .. } if content.starts_with("Not run")
    ));

    // The next turn's request is one Anthropic takes, and it tells the model (the notes
    // since the last message go with the user's next one, as `send` sends them).
    let mut sent = notes_for_provider(&chat);
    assert!(
        sent.iter()
            .any(|n| n.contains("cut off at the length limit")),
        "{sent:?}"
    );
    sent.push("Go on".into());
    let provider = ScriptedProvider::new(Vec::new());
    let opts = TurnOptions {
        shown: Some("Go on"),
        ..TurnOptions::default()
    };
    run_turn_with(
        &provider,
        &layer,
        s,
        &mut chat,
        &sent.join("\n\n"),
        &opts,
        &Secrets::default(),
    )
    .unwrap();
    let wire = provider.seen_messages.lock().unwrap()[0].clone();
    assert_anthropic_accepts(&anthropic_request_body(
        "claude-sonnet-5-5",
        "s",
        &wire,
        &[],
    ));
    assert_eq!(chat.items.last().unwrap().text, "Done.");
}

/// A turn whose last reply is empty: a note says so, nothing empty is stored, and the next
/// turn works.
#[test]
fn an_empty_reply_shows_a_note_and_the_next_turn_works() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, s) = reply_test_layer(dir.path());
    let first = json!({
        "content": [
            {"type": "text", "text": "I'll read the model first."},
            {"type": "tool_use", "id": "tu_1", "name": "model_info", "input": {}}
        ],
        "stop_reason": "tool_use"
    });
    let empty = json!({ "content": [], "stop_reason": "end_turn" });
    let provider = ScriptedProvider::new(vec![
        parse_anthropic_reply(&first).unwrap(),
        parse_anthropic_reply(&empty).unwrap(),
    ]);
    let store = AssistantStore::new(dir.path().join("appdata"));
    let mut chat = store.new_chat(dir.path(), "model.nlogox");
    run_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        "Please fill out this flowchart.",
        &Secrets::default(),
    )
    .unwrap();
    store.save(dir.path(), &chat, &Secrets::default()).unwrap();

    let last = chat.items.last().unwrap();
    assert_eq!(last.role, "note");
    assert!(last.text.contains("without a reply"), "{}", last.text);
    assert!(
        !chat
            .items
            .iter()
            .any(|i| i.role == "assistant" && i.text.is_empty() && i.tools.is_empty())
    );
    assert!(!chat.wire.iter().any(|m| matches!(
        m,
        WireMessage::Assistant { content, tool_calls } if content.is_empty() && tool_calls.is_empty()
    )));

    // The next turn, from the stored chat.
    let mut chat = store.load(dir.path(), &chat.id).unwrap();
    let provider = ScriptedProvider::new(vec![ProviderReply {
        text: "The chart now has the fishers and the quota.".into(),
        ..Default::default()
    }]);
    run_turn(
        &provider,
        &layer,
        s,
        &mut chat,
        "Go on",
        &Secrets::default(),
    )
    .unwrap();
    let sent = provider.seen_messages.lock().unwrap()[0].clone();
    assert_anthropic_accepts(&anthropic_request_body(
        "claude-sonnet-5-5",
        "s",
        &sent,
        &[],
    ));
    assert_eq!(
        chat.items.last().unwrap().text,
        "The chart now has the fishers and the quota."
    );
}
