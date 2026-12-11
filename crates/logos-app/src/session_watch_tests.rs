//! Watch the flow in the app on the native engine: the bridge pauses
//! at the markers the copy of the code prints, and the model's file never changes.

use super::*;

type Events = Arc<Mutex<Vec<(String, Json)>>>;

/// Sessions on the native engine only; NetLogo can't start.
fn native_sessions() -> (Arc<Sessions>, Events) {
    let native = Arc::new(logos_native_bridge::start().expect("the native bridge"));
    let events: Events = Arc::default();
    let seen = events.clone();
    let emit: Emit = Arc::new(move |name: &str, payload: Json| {
        seen.lock().unwrap().push((name.to_owned(), payload));
    });
    let choose: ChooseEngine = Arc::new(|_: &Path| EngineKind::Native);
    let start_netlogo: StartNetLogo = Arc::new(|| Err("NetLogo isn't installed".into()));
    (
        Sessions::new(native, None, choose, start_netlogo, emit),
        events,
    )
}

fn count(events: &Events, want: impl Fn(&str, &Json) -> bool) -> usize {
    events
        .lock()
        .unwrap()
        .iter()
        .filter(|(n, p)| want(n, p))
        .count()
}

/// Waits until `count` reaches `n`.
fn wait_count(events: &Events, n: usize, want: impl Fn(&str, &Json) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while count(events, &want) < n {
        assert!(Instant::now() < deadline, "the events never came");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A small fishery with Windows line ends, as a model edited on Windows may have, so a save
/// that rewrote anything would show.
const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\r\n  <code><![CDATA[globals [ harvest ]\r\n\r\nto setup\r\n  clear-all\r\n  create-turtles 5\r\n  reset-ticks\r\nend\r\n\r\nto go\r\n  ask turtles [ swim ]\r\n  set harvest harvest + 1\r\n  tick\r\nend\r\n\r\nto swim\r\n  fd 1\r\nend]]></code>\r\n  <widgets>\r\n    <view x=\"210\" wrappingAllowedX=\"true\" y=\"10\" frameRate=\"30.0\" minPycor=\"-5\" height=\"439\" showTickCounter=\"true\" patchSize=\"4.0\" fontSize=\"10\" wrappingAllowedY=\"true\" width=\"439\" tickCounterLabel=\"ticks\" maxPycor=\"5\" updateMode=\"1\" maxPxcor=\"5\" minPxcor=\"-5\"></view>\r\n    <button x=\"10\" y=\"10\" height=\"40\" disableUntilTicks=\"false\" forever=\"false\" kind=\"Observer\" width=\"80\">setup</button>\r\n    <button x=\"100\" y=\"10\" height=\"40\" disableUntilTicks=\"true\" forever=\"true\" kind=\"Observer\" width=\"80\">go</button>\r\n    <monitor x=\"10\" precision=\"17\" y=\"60\" height=\"60\" fontSize=\"11\" width=\"100\" display=\"harvest\">harvest</monitor>\r\n  </widgets>\r\n  <info><![CDATA[A fishery, to watch.]]></info>\r\n  <turtleShapes></turtleShapes>\r\n  <linkShapes></linkShapes>\r\n</model>\r\n";

fn is_go_step(n: &str, p: &Json) -> bool {
    n == "flow-step" && p["entry"] == "proc:GO" && p["steps"] == json!([0])
}

#[test]
fn watching_pauses_at_the_steps_and_leaves_the_file_byte_for_byte() {
    let (sessions, events) = native_sessions();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Fishery.nlogox");
    std::fs::write(&file, MODEL).unwrap();
    let view = sessions.open(&file).expect("open");
    assert_eq!(view.engine, "native");
    assert!(view.compiled, "{:?}", view.errors);
    sessions.set_speed(view.id, 50).unwrap();
    sessions
        .watch_flow(
            view.id,
            Some(FlowWatch {
                language: logos_syntax::builtin::language(),
                entries: vec!["SETUP".into(), "GO".into()],
                reporters: vec!["count turtles".into(), "harvest".into()],
            }),
        )
        .expect("watch");
    assert!(sessions.flow_watched(view.id).unwrap());

    // At normal speed the steps arrive and nothing waits; `clear-all` in setup is as written.
    let t = Instant::now();
    sessions.command(view.id, "setup go").unwrap();
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    wait_count(&events, 1, is_go_step);
    wait_count(&events, 1, |n, p| {
        n == "flow-step" && p["entry"] == "proc:SETUP" && p["steps"] == json!([])
    });

    // Slower: (50 - 40) / 50 * 1.5 = 0.3 s at each of go's two markers.
    sessions.set_speed(view.id, 40).unwrap();
    let t = Instant::now();
    sessions.command(view.id, "go").unwrap();
    let slow = t.elapsed();
    assert!(
        slow >= Duration::from_millis(550) && slow < Duration::from_secs(5),
        "{slow:?}"
    );
    wait_count(&events, 2, is_go_step);
    // The markers went to the Flowchart, not to the output.
    sessions.command(view.id, "print harvest").unwrap();
    wait_count(&events, 1, |n, p| n == "model-output" && p["text"] == "2\n");
    assert_eq!(
        count(&events, |n, p| {
            n == "model-output"
                && p["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("@logos-flow"))
        }),
        0
    );

    // Saved while watching, and after: byte for byte the file as it was.
    sessions.save(view.id).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), MODEL.as_bytes());
    sessions.watch_flow(view.id, None).unwrap();
    assert!(!sessions.flow_watched(view.id).unwrap());
    let t = Instant::now();
    sessions.command(view.id, "go").unwrap();
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );
    sessions.save(view.id).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), MODEL.as_bytes());
    // The workspace runs the model's own code again: no marker procedure.
    let seen = sessions
        .observe(view.id, &["harvest".into()])
        .expect("observe");
    assert_eq!(seen["values"][0]["text"], "3", "{seen}");
    assert!(sessions.command(view.id, "logos-flow-at \"x\" []").is_err());
    sessions.close(view.id).unwrap();
}
