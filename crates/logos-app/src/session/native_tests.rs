use super::*;

type Events = Arc<Mutex<Vec<(String, Json)>>>;

fn fire() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox")
}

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

/// Waits for an event that `want` accepts.
fn wait_for(events: &Events, want: impl Fn(&str, &Json) -> bool) -> Json {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some((_, p)) = events.lock().unwrap().iter().find(|(n, p)| want(n, p)) {
            return p.clone();
        }
        assert!(Instant::now() < deadline, "the event never came");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn button(view: &ModelView, forever: bool) -> usize {
    view.widgets
        .iter()
        .position(|w| matches!(&w.data, WidgetData::Button { forever: f, .. } if *f == forever))
        .expect("the button")
}

/// File > New model: a blank, unsaved model with no path, which Save As writes as a file
/// NetLogo can open and Logos reopens the same.
#[test]
fn a_new_model_is_unsaved_until_save_as_and_reopens_as_it_was() {
    let (sessions, _events) = native_sessions();
    let view = sessions.new_model().expect("new model");
    assert_eq!(view.path, PathBuf::new());
    assert_eq!(view.name, "Untitled");
    assert!(!view.dirty && view.code.is_empty() && view.compiled);
    assert!(NEW_MODEL.contains("<shape name=\"default\"") && NEW_MODEL.contains("<linkShapes>"));
    assert!(view.errors.is_empty(), "{:?}", view.errors);
    assert_eq!(view.widgets.len(), 1);
    assert!(matches!(view.widgets[0].data, WidgetData::View { .. }));
    assert!(sessions.save(view.id).is_err());
    assert!(sessions.texts().is_empty());
    assert!(sessions.get(view.id).unwrap().untitled);
    sessions
        .set_code(
            view.id,
            "to go
end
",
        )
        .unwrap();
    assert!(
        sessions
            .get(view.id)
            .unwrap()
            .view(true, Vec::new(), None)
            .dirty
    );
    let scratch = sessions.get(view.id).unwrap().path.clone();
    assert!(scratch.exists());
    // A second new model is its own model.
    let other = sessions.new_model().expect("another");
    assert_ne!(other.id, view.id);
    sessions.close(other.id).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("fresh.nlogox");
    let saved = sessions.save_as(view.id, &target).expect("save as");
    assert_eq!(saved.path, target);
    assert_eq!(saved.name, "fresh.nlogox");
    assert!(!saved.dirty && saved.compiled && saved.errors.is_empty());
    assert!(!scratch.exists(), "the scratch file goes with the old id");
    assert!(sessions.get(view.id).is_err());
    // The file is NetLogo's own blank model, and reopens with the same widgets.
    let text = std::fs::read_to_string(&target).unwrap();
    assert!(text.contains("<model version=\"NetLogo 7.0.4\""));
    assert!(text.contains("minPxcor=\"-16\"") && text.contains("maxPycor=\"16\""));
    sessions.close(saved.id).unwrap();
    let again = sessions.open(&target).expect("reopen");
    assert_eq!(
        again.code,
        "to go
end
"
    );
    assert_eq!(again.widgets.len(), 1);
    assert_eq!(
        serde_json::to_value(&again.widgets).unwrap(),
        serde_json::to_value(&saved.widgets).unwrap()
    );
    assert!(!again.dirty);
}

/// A long full-speed Wolf Sheep run whose page stops fetching frames would keep every view
/// frame in the channel's queue and grow the app without bound. With the frames paced
/// (`framepace`), a page that never takes a frame leaves the app holding a few frames,
/// however long the run.
#[test]
fn a_page_that_stops_fetching_leaves_the_frames_held_bounded() {
    let (sessions, _events) = native_sessions();
    let model = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Biology/Wolf Sheep Predation.nlogox");
    let view = sessions.open(&model).expect("open");
    assert!(view.compiled && view.errors.is_empty(), "{:?}", view.errors);
    // The channel's queue: what Tauri keeps until the page fetches it. Nothing is fetched.
    let queued: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let kept = queued.clone();
    let pacer = Arc::new(crate::view3d::framepace::FramePacer::new(
        1,
        3,
        Box::new(move |b| kept.lock().unwrap().push(b)),
    ));
    let offered = Arc::new(Mutex::new((0usize, 0usize)));
    let (p, o) = (pacer.clone(), offered.clone());
    sessions
        .attach_view(
            view.id,
            Arc::new(move |b: Vec<u8>| {
                let mut o = o.lock().unwrap();
                o.0 += 1;
                o.1 = o.1.max(b.len());
                drop(o);
                p.offer(b);
            }),
        )
        .unwrap();
    sessions
        .command(
            view.id,
            "set model-version \"sheep-wolves-grass\" random-seed 1",
        )
        .unwrap();
    sessions
        .press_button(view.id, button(&view, false))
        .unwrap();
    sessions.press_button(view.id, button(&view, true)).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    sessions.stop(view.id).unwrap();
    let (frames, largest) = *offered.lock().unwrap();
    // The run made many frames (30 view frames a second, 10 agent frames)...
    assert!(frames > 40, "only {frames} frames were made");
    // ...and the app holds three sent and at most one waiting of each kind.
    let held: usize =
        queued.lock().unwrap().iter().map(Vec::len).sum::<usize>() + pacer.waiting_bytes();
    assert_eq!(queued.lock().unwrap().len(), 3);
    assert!(pacer.counts().1 <= 3, "{:?}", pacer.counts());
    assert!(
        held <= 6 * largest,
        "{held} bytes held, largest frame {largest}"
    );
    sessions.close(view.id).unwrap();
}

#[test]
fn fire_runs_in_the_app_without_netlogo() {
    let (sessions, events) = native_sessions();
    let view = sessions.open(&fire()).expect("open");
    assert_eq!(view.engine, "native");
    assert!(view.compiled && view.errors.is_empty(), "{:?}", view.errors);
    let frames: Arc<Mutex<usize>> = Arc::default();
    let counted = frames.clone();
    sessions
        .attach_view(
            view.id,
            Arc::new(move |_bytes: Vec<u8>| *counted.lock().unwrap() += 1),
        )
        .unwrap();
    // Setup, then go as a forever button: Fire stops by itself when the fire is out. How far
    // the fire spreads, and so how long Fire runs, depends on the draws (from 45 ticks to
    // more than 400 for the seeds 0 to 15); this seed's run is one of the shortest, so the
    // test takes about the same time each run, in a debug build too.
    sessions.command(view.id, "random-seed 4").unwrap();
    sessions
        .press_button(view.id, button(&view, false))
        .unwrap();
    sessions.press_button(view.id, button(&view, true)).unwrap();
    let end = wait_for(&events, |n, p| n == "model-run" && p["running"] == false);
    assert_eq!(end["reason"], "stopped", "{end}");
    assert!(end["ticks"].as_f64().unwrap() > 10.0, "{end}");
    assert!(*frames.lock().unwrap() > 2, "the view's frames");
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|(n, _)| n == "model-monitors"),
        "monitors"
    );
    // The Command Center.
    sessions.command(view.id, "print count patches").unwrap();
    let out = wait_for(&events, |n, p| {
        n == "model-output" && p["text"] == "63001\n"
    });
    assert_eq!(out["outputArea"], false);
    // A slider's new value runs as a command.
    let density = view
        .widgets
        .iter()
        .position(|w| w.data.variable() == Some("density"))
        .unwrap();
    sessions
        .set_value(view.id, density, &WidgetValue::Number(30.0))
        .unwrap();
    let seen = sessions.observe(view.id, &["density".into()]).unwrap();
    assert_eq!(seen["values"][0]["text"], "30", "{seen}");
    // A command that sets the variable moves its widget too, as in NetLogo.
    events.lock().unwrap().clear();
    sessions.command(view.id, "set density 62").unwrap();
    let moved = wait_for(&events, |n, p| {
        n == "model-widget-values"
            && p["values"].as_array().is_some_and(|v| {
                v.iter().any(|w| {
                    w["index"] == density
                        && w["value"] == json!({ "kind": "number", "value": 62.0 })
                })
            })
    });
    assert_eq!(moved["model"], view.id);
    sessions.close(view.id).unwrap();
}

const OVERLAY_MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ show-wind? ]
patches-own [ u v ]
; @logos:overlay wind vector u v color=white show=show-wind?
; @logos:overlay gone scalar nothing-here
; @logos:overlay odd breeze u v
to setup
  clear-all
  set show-wind? true
  ask patches [ set u pxcor set v pycor * 10 ]
  reset-ticks
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-1" maxPxcor="1" minPycor="-1" maxPycor="1" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#;

/// View overlays (docs/view-overlays.md): after a command, the host samples the declared
/// patch values and sends them as a message of kind 3, a column per value in the order of
/// the agent state's patches; an overlay whose value can't be read carries the error, and
/// a declaration that can't be read is a problem with its line. An overlay the code no
/// longer declares leaves the view.
#[test]
fn overlays_are_sampled_and_sent_to_the_view() {
    let (sessions, _) = native_sessions();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Overlay.nlogox");
    std::fs::write(&file, OVERLAY_MODEL).unwrap();
    let view = sessions.open(&file).expect("open");
    assert!(view.compiled, "{:?}", view.errors);
    let sent: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let kept = sent.clone();
    sessions
        .attach_view(
            view.id,
            Arc::new(move |b: Vec<u8>| {
                if b.first() == Some(&3) {
                    kept.lock().unwrap().push(b);
                }
            }),
        )
        .unwrap();
    sessions.command(view.id, "setup").unwrap();
    let wait = |count: usize| {
        let deadline = Instant::now() + Duration::from_secs(60);
        while sent.lock().unwrap().len() < count {
            assert!(Instant::now() < deadline, "no overlay message");
            std::thread::sleep(Duration::from_millis(10));
        }
        sent.lock().unwrap().last().unwrap().clone()
    };
    // Overlays sampled before setup are all zero; wait for setup's.
    let deadline = Instant::now() + Duration::from_secs(60);
    let b = loop {
        let b = wait(1);
        let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
        if f32::from_le_bytes(b[56 + len..60 + len].try_into().unwrap()) == -1.0 {
            break b;
        }
        assert!(Instant::now() < deadline, "setup's values never came");
        sessions.command(view.id, "display").unwrap();
        std::thread::sleep(Duration::from_millis(50));
    };
    let i32_at = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    assert_eq!(
        [i32_at(32), i32_at(36), i32_at(40), i32_at(44)],
        [-1, 1, -1, 1]
    );
    let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
    assert_eq!(u32::from_le_bytes(b[52..56].try_into().unwrap()), 3);
    let desc: Json = serde_json::from_slice(&b[56..56 + len]).unwrap();
    assert_eq!(desc["overlays"][0]["name"], "wind");
    assert_eq!(desc["overlays"][0]["options"]["color"], "white");
    assert_eq!(desc["overlays"][0]["shown"], true, "{desc}");
    assert!(desc["overlays"][0]["error"].is_null(), "{desc}");
    assert!(desc["overlays"][1]["error"].is_string(), "{desc}");
    assert_eq!(desc["problems"][0]["line"], 5, "{desc}");
    let f: Vec<f32> = b[56 + len..]
        .chunks(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(&f[..9], &[-1.0, 0.0, 1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0]);
    assert_eq!(
        &f[9..18],
        &[10.0, 10.0, 10.0, 0.0, 0.0, 0.0, -10.0, -10.0, -10.0]
    );
    assert!(f[18..27].iter().all(|x| x.is_nan()));
    // Without the declarations, an empty message clears the view's overlays.
    let n = sent.lock().unwrap().len();
    let code = sessions.get(view.id).unwrap().code();
    let plain: String = code
        .lines()
        .filter(|l| !l.contains("@logos:overlay"))
        .map(|l| format!("{l}\n"))
        .collect();
    sessions.set_code(view.id, &plain).unwrap();
    sessions.apply(view.id).unwrap();
    let b = wait(n + 1);
    assert_eq!(u32::from_le_bytes(b[52..56].try_into().unwrap()), 0);
    let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
    let desc: Json = serde_json::from_slice(&b[56..56 + len]).unwrap();
    assert_eq!(desc["overlays"].as_array().unwrap().len(), 0);
    sessions.close(view.id).unwrap();
}

const STORM_MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ storm? storms ]
patches-own [ u v ]
; @logos:overlay dust vector u v max=2 color=#c8a165 show=storm?
to setup
  clear-all
  set storm? false
  ask patches [ set u 1 set v 0 ]
  reset-ticks
end
to go
  ; A calm month, then a month with a storm, drawn with display while it blows.
  if ticks mod 2 = 1 [
    set storm? true
    set storms storms + 1
    ask patches [ set u 2 ]
    repeat 30 [ display wait 0.02 ]
    set storm? false
    ask patches [ set u 1 ]
  ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-1" maxPxcor="1" minPycor="-1" maxPycor="1" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#;

/// An overlay's `show` reporter is asked with every sample, and during a run a sample is
/// answered at a `display` inside an iteration as well as between iterations. So a
/// reporter that is true only while the model draws a storm shows the overlay during the
/// storm, with the storm's field, and hides it again when the storm is over. No sample
/// carries an error, from the first one before setup on.
#[test]
fn an_overlay_shows_only_while_its_storm_is_drawn() {
    let (sessions, events) = native_sessions();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Storm.nlogox");
    std::fs::write(&file, STORM_MODEL).unwrap();
    let view = sessions.open(&file).expect("open");
    assert!(view.compiled, "{:?}", view.errors);
    // Each overlay message: the ticks, whether the overlay is shown, the first patch's u.
    let seen: Arc<Mutex<Vec<(f64, bool, f32)>>> = Arc::default();
    let kept = seen.clone();
    sessions
        .attach_view(
            view.id,
            Arc::new(move |b: Vec<u8>| {
                if b.first() != Some(&3) {
                    return;
                }
                let ticks = f64::from_le_bytes(b[16..24].try_into().unwrap());
                let len = u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize;
                let desc: Json = serde_json::from_slice(&b[56..56 + len]).unwrap();
                let Some(shown) = desc["overlays"][0]["shown"].as_bool() else {
                    return;
                };
                assert!(desc["overlays"][0]["error"].is_null(), "{desc}");
                let u = f32::from_le_bytes(b[56 + len..60 + len].try_into().unwrap());
                kept.lock().unwrap().push((ticks, shown, u));
            }),
        )
        .unwrap();
    // Before setup the global is NetLogo's 0, not true or false: a sample taken then (the
    // view can ask for one at any time) hides the overlay and reports nothing wrong.
    sessions.command(view.id, "display").unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while seen.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "no sample before setup");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(seen.lock().unwrap()[0], (_, false, u) if u == 0.0));
    sessions.command(view.id, "setup").unwrap();
    // Four months: calm, storm, calm, storm.
    sessions.run_steps(view.id, "go", Some(4), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    while !events.lock().unwrap().iter().any(|(n, _)| n == "model-run") {
        assert!(Instant::now() < deadline, "the run never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The last sample comes after the run's last frame.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let last = seen.lock().unwrap().last().copied();
        if matches!(last, Some((ticks, false, _)) if ticks == 4.0) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "no sample of the end state: {last:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = seen.lock().unwrap().clone();
    let storm: Vec<_> = seen.iter().filter(|s| s.1).collect();
    assert!(!storm.is_empty(), "the overlay never showed: {seen:?}");
    for (ticks, _, u) in &storm {
        // Shown only part way through a storm month's step, with the storm's wind.
        assert!(
            *ticks == 1.0 || *ticks == 3.0,
            "shown at ticks {ticks}: {seen:?}"
        );
        assert_eq!(*u, 2.0, "{seen:?}");
    }
    for (_, shown, u) in &seen {
        // Hidden whenever the wind is the calm one: between storms and after the run.
        assert_eq!(*shown, *u == 2.0, "{seen:?}");
    }
    assert!(
        storm.iter().any(|s| s.0 == 1.0) && storm.iter().any(|s| s.0 == 3.0),
        "both storms showed: {seen:?}"
    );
    let after = sessions.observe(view.id, &["storms".into()]).unwrap();
    assert_eq!(after["values"][0]["text"], "2", "{after}");
    sessions.close(view.id).unwrap();
}

/// A slider's or chooser's Logos-only label is a comment line in the code: the model compiles
/// the same and computes exactly the same with it as without, and the widget carries it.
#[test]
fn a_widgets_logos_label_changes_nothing_the_model_computes() {
    const BASE: &str = "to setup\n  clear-all\n  ask patches [ set pcolor random 10 ]\n  reset-ticks\nend\n\nto go\n  ask patches [ set pcolor (pcolor + rate * (random 3)) mod 140 ]\n  tick\nend\n";
    let file = |code: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"0\" y=\"0\" width=\"55\" height=\"55\" patchSize=\"5.0\" minPxcor=\"-5\" maxPxcor=\"5\" minPycor=\"-5\" maxPycor=\"5\" wrappingAllowedX=\"true\" wrappingAllowedY=\"true\"></view>\n    <slider x=\"1\" step=\"1\" y=\"1\" max=\"9\" width=\"170\" display=\"rate\" height=\"50\" min=\"0\" direction=\"Horizontal\" default=\"3.0\" variable=\"rate\"></slider>\n  </widgets>\n  <info></info>\n</model>\n"
        )
    };
    let labeled = logos_nlogox::labels::set(BASE, "rate", Some("Birth rate (assumption)"));
    assert_ne!(labeled, BASE);
    let run = |code: &str| {
        let (sessions, _) = native_sessions();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Label.nlogox");
        std::fs::write(&path, file(code)).unwrap();
        let view = sessions.open(&path).expect("open");
        assert!(view.compiled, "{:?}", view.errors);
        let label = view.widgets[1].label.clone();
        sessions.command(view.id, "random-seed 7 setup").unwrap();
        sessions.command(view.id, "repeat 20 [ go ]").unwrap();
        let seen = sessions
            .observe(
                view.id,
                &[
                    "ticks".into(),
                    "sum [ pcolor ] of patches".into(),
                    "map [ p -> [ pcolor ] of p ] sort patches".into(),
                    "random 1000000".into(),
                ],
            )
            .unwrap();
        sessions.close(view.id).unwrap();
        (label, seen["values"].to_string())
    };
    let (plain_label, plain) = run(BASE);
    let (label, with) = run(&labeled);
    assert_eq!(plain_label, None);
    assert_eq!(label.as_deref(), Some("Birth rate (assumption)"));
    assert!(plain.contains("\"20\""), "{plain}");
    assert_eq!(plain, with, "the label changed what the model computed");
}

/// Copies a folder, for a model and the files it reads.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            std::fs::copy(e.path(), target).unwrap();
        }
    }
}

/// On the native engine: AA4-Combined opened, set up and run, then saved, is
/// byte for byte the file it was; a slider's new value changes that one line; a code edit
/// that is applied and undone leaves the file as it was.
#[test]
fn a_native_model_saves_byte_for_byte() {
    let (sessions, _) = native_sessions();
    let dir = std::env::temp_dir().join(format!("logos-native-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/own/aa4-combined"),
        &dir,
    );
    let file = dir.join("AA4-Combined.nlogox");
    let original = std::fs::read(&file).unwrap();
    let view = sessions.open(&file).expect("open");
    assert_eq!(view.engine, "native");
    assert!(view.compiled, "{:?}", view.errors);
    sessions
        .command(view.id, "setup go go")
        .expect("setup and go");
    sessions.save(view.id).unwrap();
    assert!(
        std::fs::read(&file).unwrap() == original,
        "saved without edits"
    );

    let slider = view
        .widgets
        .iter()
        .position(|w| matches!(w.data, WidgetData::Slider { .. }))
        .expect("a slider");
    let WidgetData::Slider { value, .. } = view.widgets[slider].data else {
        unreachable!()
    };
    sessions
        .set_value(view.id, slider, &WidgetValue::Number(value + 1.0))
        .unwrap();
    sessions.save(view.id).unwrap();
    let saved = std::fs::read_to_string(&file).unwrap();
    let before = String::from_utf8(original.clone()).unwrap();
    let changed: Vec<(&str, &str)> = before
        .lines()
        .zip(saved.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(before.lines().count(), saved.lines().count());
    sessions
        .set_value(view.id, slider, &WidgetValue::Number(value))
        .unwrap();

    let code = sessions.get(view.id).unwrap().code();
    sessions
        .set_code(
            view.id,
            &format!(
                "{code}
; a note"
            ),
        )
        .unwrap();
    sessions.apply(view.id).expect("apply");
    sessions.undo_redo(view.id, false).expect("undo");
    sessions.apply(view.id).expect("apply the undone code");
    sessions.save(view.id).unwrap();
    assert!(
        std::fs::read(&file).unwrap() == original,
        "edited, undone and saved"
    );
    sessions.close(view.id).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Save As writes the unsaved edits to the new file, leaves the old file as it was, and
/// puts the new file in the old model's place; a name that isn't .nlogox writes nothing,
/// and the model's own name is a plain save.
#[test]
fn save_as_takes_the_included_code_files_along() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    std::fs::write(a.path().join("behavior.nls"), "to x end").unwrap();
    std::fs::create_dir_all(a.path().join("lib")).unwrap();
    std::fs::write(a.path().join("lib/terrain.nls"), "to y end").unwrap();
    std::fs::write(b.path().join("kept.nls"), "mine").unwrap();
    std::fs::write(a.path().join("kept.nls"), "theirs").unwrap();
    let code = "__includes [ \"behavior.nls\" \"lib/terrain.nls\" \"kept.nls\" \"../outside.nls\" ]\nto setup end";
    std::fs::write(
        a.path().join("behavior.toml"),
        "[breeds]
",
    )
    .unwrap();
    std::fs::write(
        a.path().join("ecology.toml"),
        "[processes]
",
    )
    .unwrap();
    std::fs::write(b.path().join("ecology.toml"), "mine").unwrap();
    copy_included_files(&a.path().join("m.nlogox"), &b.path().join("m.nlogox"), code);
    assert_eq!(
        std::fs::read_to_string(b.path().join("behavior.nls")).unwrap(),
        "to x end"
    );
    assert_eq!(
        std::fs::read_to_string(b.path().join("lib/terrain.nls")).unwrap(),
        "to y end"
    );
    assert_eq!(
        std::fs::read_to_string(b.path().join("kept.nls")).unwrap(),
        "mine"
    );
    // The settings files follow, and one already there is kept.
    assert_eq!(
        std::fs::read_to_string(b.path().join("behavior.toml")).unwrap(),
        "[breeds]
"
    );
    assert_eq!(
        std::fs::read_to_string(b.path().join("ecology.toml")).unwrap(),
        "mine"
    );
    assert!(!b.path().join("..").join("outside.nls").exists());
}

#[test]
fn save_as_moves_the_model_to_the_new_file() {
    let (sessions, _) = native_sessions();
    let dir = std::env::temp_dir().join(format!("logos-native-save-as-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/own/aa4-combined"),
        &dir,
    );
    let file = dir.join("AA4-Combined.nlogox");
    let original = std::fs::read(&file).unwrap();
    let view = sessions.open(&file).expect("open");
    let slider = view
        .widgets
        .iter()
        .position(|w| matches!(w.data, WidgetData::Slider { .. }))
        .expect("a slider");
    let WidgetData::Slider { value, .. } = view.widgets[slider].data else {
        unreachable!()
    };
    sessions
        .set_value(view.id, slider, &WidgetValue::Number(value + 1.0))
        .unwrap();
    let edited = sessions.texts()[0].1.clone();

    let wrong = dir.join("copy.nlogo");
    assert!(sessions.save_as(view.id, &wrong).is_err());
    assert!(!wrong.exists(), "nothing written");
    assert!(sessions.get(view.id).is_ok(), "still open");

    let copy = dir.join("sub").join("Copy.nlogox");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    let moved = sessions.save_as(view.id, &copy).expect("save as");
    assert!(
        std::fs::read(&file).unwrap() == original,
        "the old file is untouched"
    );
    assert_eq!(
        std::fs::read_to_string(&copy).unwrap(),
        edited,
        "the edits are in the copy"
    );
    assert_ne!(moved.id, view.id);
    assert_eq!(moved.path, copy);
    assert_eq!(moved.name, "Copy.nlogox");
    assert!(!moved.dirty && moved.compiled, "{:?}", moved.errors);
    assert!(sessions.get(view.id).is_err(), "the old model is closed");
    assert_eq!(sessions.id_of(&copy), Some(moved.id));
    assert_eq!(sessions.id_of(&file), None);

    // Its own name: saved in place, still the same model.
    sessions
        .set_value(moved.id, slider, &WidgetValue::Number(value))
        .unwrap();
    let same = sessions.save_as(moved.id, &copy).expect("save as itself");
    assert_eq!(same.id, moved.id);
    assert!(!same.dirty);
    assert!(std::fs::read(&copy).unwrap() == original, "saved in place");
    sessions.close(moved.id).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A change on disk is reported once and reloads nothing; reloading takes the file and
/// applies it, so the new code runs; unsaved edits are reported as such; a deleted file
/// is reported as missing.
#[test]
fn a_change_on_disk_waits_for_the_user() {
    let (sessions, _) = native_sessions();
    let dir = std::env::temp_dir().join(format!("logos-native-disk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/own/aa4-combined"),
        &dir,
    );
    let file = dir.join("AA4-Combined.nlogox");
    let original = std::fs::read_to_string(&file).unwrap();
    let view = sessions.open(&file).expect("open");
    assert!(sessions.disk_changes().is_empty());

    let changed = original.replacen("to setup", "to logos-reloaded\nend\n\nto setup", 1);
    assert_ne!(changed, original);
    std::fs::write(&file, &changed).unwrap();
    let c = sessions.disk_changes();
    assert_eq!(c.len(), 1);
    assert!(
        !c[0].dirty && !c[0].missing && c[0].modified_ms.is_some(),
        "{c:?}"
    );
    assert!(sessions.disk_changes().is_empty(), "reported once");
    assert!(
        !sessions
            .get(view.id)
            .unwrap()
            .code()
            .contains("logos-reloaded"),
        "not reloaded"
    );
    assert!(sessions.command(view.id, "logos-reloaded").is_err());

    let reloaded = sessions.reload(view.id).expect("reload");
    assert!(
        reloaded.compiled && !reloaded.dirty,
        "{:?}",
        reloaded.errors
    );
    assert!(reloaded.code.contains("logos-reloaded"));
    sessions
        .command(view.id, "logos-reloaded")
        .expect("the reloaded code runs");

    // Unsaved edits here: reported as such, and kept.
    let code = sessions.get(view.id).unwrap().code();
    sessions
        .set_code(view.id, &format!("{code}\n; mine"))
        .unwrap();
    std::fs::write(&file, &original).unwrap();
    let c = sessions.disk_changes();
    assert_eq!(c.len(), 1);
    assert!(c[0].dirty && !c[0].missing, "{c:?}");
    assert!(sessions.get(view.id).unwrap().code().ends_with("; mine"));

    std::fs::remove_file(&file).unwrap();
    let c = sessions.disk_changes();
    assert_eq!(c.len(), 1);
    assert!(c[0].missing, "{c:?}");
    assert!(sessions.reload(view.id).is_err());
    sessions.close(view.id).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_model_the_engine_cant_run_says_so_and_stays_native_without_netlogo() {
    let (sessions, _) = native_sessions();
    let dir = std::env::temp_dir().join(format!("logos-native-app-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("hubnet.nlogox");
    let text = std::fs::read_to_string(fire()).unwrap().replace(
        "to go",
        "to add-client\n  __hubnet-create-client\nend\n\nto go",
    );
    std::fs::write(&file, text).unwrap();
    let view = sessions.open(&file).expect("open");
    assert_eq!(view.engine, "native");
    let note = view.errors.last().expect("the note").message.clone();
    assert!(
        note.contains("__hubnet-create-client") && note.contains("NetLogo isn't installed"),
        "{note}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A model with this code, a slider `zeta` (10) and a slider `alpha` (0.1), in that order,
/// and, when `n_random` is set, a slider `n-random` (10) added after them, as the Agent
/// behavior panel adds its sliders.
fn apply_model(code: &str, n_random: bool) -> String {
    let added = if n_random {
        r#"<slider x="10" step="1.0" y="135" max="50.0" width="250" display="n-random" height="50" min="0.0" direction="Horizontal" default="10.0" variable="n-random"></slider>"#
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="439" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
    <slider x="10" step="1.0" y="15" max="99.0" width="250" display="zeta" height="50" min="0.0" direction="Horizontal" default="10.0" variable="zeta"></slider>
    <slider x="10" step="0.01" y="75" max="1.0" width="250" display="alpha" height="50" min="0.0" direction="Horizontal" default="0.1" variable="alpha"></slider>
    {added}
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn observed(sessions: &Sessions, id: u64, reporters: &[&str]) -> Vec<String> {
    let reporters: Vec<String> = reporters.iter().map(|r| r.to_string()).collect();
    let seen = sessions.observe(id, &reporters).unwrap();
    seen["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            assert!(v["ok"].as_bool().unwrap(), "{v}");
            v["text"].as_str().unwrap().to_owned()
        })
        .collect()
}

/// A recording started from the app's Record button writes a GIF, refuses a bad name, and
/// leaves the run alone: the same seed gives the same numbers and the same next random
/// number with and without it.
#[test]
fn recording_from_the_app_does_not_change_the_run() {
    let code = "globals [ g ]
to setup clear-all random-seed 7 reset-ticks end
to go set g random 1000 display tick end";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.nlogox");
    std::fs::write(&file, apply_model(code, false)).unwrap();
    let mut numbers = Vec::new();
    for recording in [false, true] {
        let (sessions, events) = native_sessions();
        let id = sessions.open(&file).expect("open").id;
        sessions.command(id, "setup").unwrap();
        let gif = dir.path().join("run.gif");
        if recording {
            let e = sessions.record_start(id, &dir.path().join("run.txt"), None, false);
            assert!(e.unwrap_err().message.contains(".gif or .mp4"));
            assert!(sessions.record_start(id, &gif, Some(0), false).is_err());
            assert!(
                sessions
                    .record_start(id, &gif, None, false)
                    .unwrap()
                    .is_none()
            );
        }
        sessions.run_steps(id, "go", Some(5), "").unwrap();
        wait_for(&events, |n, p| n == "model-run" && p["running"] == false);
        if recording {
            let summary = sessions.record_stop(id).unwrap();
            assert_eq!(summary["error"], Json::Null, "{summary}");
            assert!(summary["frames"].as_u64().unwrap() >= 5, "{summary}");
            let bytes = std::fs::read(&gif).unwrap();
            assert!(bytes.starts_with(b"GIF8"), "not a GIF");
        }
        numbers.push(observed(&sessions, id, &["g", "ticks", "random 1000"]));
    }
    assert_eq!(numbers[0], numbers[1]);
}

/// Add a place resizes the view's world in the file; Apply gives the live workspace that
/// world, so the 3D view and every reporter see the same patches as the file. A world the
/// model sized itself (`resize-world` in a command) is left alone while the view is unchanged.
#[test]
fn apply_gives_the_workspace_the_views_new_world() {
    let (sessions, _) = native_sessions();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.nlogox");
    let plain = "globals [ g ]
to setup clear-turtles set g zeta end";
    std::fs::write(&file, apply_model(plain, false)).unwrap();
    let id = sessions.open(&file).expect("open").id;
    assert_eq!(observed(&sessions, id, &["count patches"]), ["121"]);

    // The file's view changes (as Add a place does); the workspace has not heard of it yet.
    let world = logos_nlogox::widgets::World {
        min_pxcor: 0,
        max_pxcor: 9,
        min_pycor: 0,
        max_pycor: 6,
        patch_size: 3.0,
    };
    sessions
        .edit_widgets(id, |n| n.set_world(0, &world).map_err(|e| e.to_string()))
        .unwrap();
    assert_eq!(observed(&sessions, id, &["count patches"]), ["121"]);
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    assert_eq!(
        observed(
            &sessions,
            id,
            &[
                "count patches",
                "world-width",
                "world-height",
                "min-pxcor",
                "patch-size"
            ]
        ),
        ["70", "10", "7", "0", "3"]
    );

    // A world the model sized itself stays while the view is unchanged.
    sessions.command(id, "resize-world -2 2 -2 2").unwrap();
    sessions
        .set_code(
            id,
            &format!(
                "{plain}
; edited"
            ),
        )
        .unwrap();
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    assert_eq!(observed(&sessions, id, &["count patches"]), ["25"]);
}

/// Apply after the Agent behavior panel's kind of change (an include file written, its
/// `__includes` line and a slider added, then the file changed and removed): each Apply
/// compiles the include files as they are now, and every slider keeps its value, the
/// added one too, without saving and reopening the model.
#[test]
fn apply_reads_includes_now_and_keeps_widget_values() {
    let (sessions, _) = native_sessions();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.nlogox");
    let plain = "globals [ g ]\nto setup clear-turtles set g zeta end";
    std::fs::write(&file, apply_model(plain, false)).unwrap();
    let view = sessions.open(&file).expect("open");
    let id = view.id;
    sessions.command(id, "set zeta 12").unwrap();

    // Without includes: a code edit keeps the values.
    let edited = "globals [ g ]\nto setup clear-turtles set g zeta + 1 end";
    sessions.set_code(id, edited).unwrap();
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    assert_eq!(observed(&sessions, id, &["zeta", "alpha"]), ["12", "0.1"]);

    // The panel writes behavior.nls, names it in __includes and adds a slider.
    std::fs::write(
        dir.path().join("behavior.nls"),
        "to init-behavior set g alpha end\n",
    )
    .unwrap();
    let with_include = "__includes [ \"behavior.nls\" ]\nglobals [ g ]\nto setup clear-turtles init-behavior crt n-random end";
    sessions
        .restore(id, apply_model(with_include, true))
        .unwrap();
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    assert_eq!(
        observed(&sessions, id, &["zeta", "alpha", "n-random"]),
        ["12", "0.1", "10"]
    );
    sessions.command(id, "setup").unwrap();
    assert_eq!(
        observed(&sessions, id, &["g", "count turtles"]),
        ["0.1", "10"]
    );

    // Another rule: the file changes and the next Apply compiles the new text.
    std::fs::write(
        dir.path().join("behavior.nls"),
        "to init-behavior set g q-action-index end\nto-report q-action-index report n-random * 2 end\n",
    )
    .unwrap();
    sessions
        .set_code(id, &format!("{with_include}\n; another rule"))
        .unwrap();
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    sessions.command(id, "setup").unwrap();
    assert_eq!(
        observed(&sessions, id, &["g", "zeta", "alpha", "n-random"]),
        ["20", "12", "0.1", "10"]
    );

    // The include removed from the code: Apply compiles without it.
    let without = "globals [ g ]\nto setup clear-turtles set g n-random + zeta end";
    sessions.set_code(id, without).unwrap();
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    sessions.command(id, "setup").unwrap();
    assert_eq!(observed(&sessions, id, &["g"]), ["22"]);
    sessions.close(id).unwrap();
}

/// A plot added in the interface to a model that is open is the model's at once, and the world
/// goes on as it was: the agents, the ticks and the random numbers.
fn plot_sync_scenario(sessions: &Sessions) {
    let code = "globals [ g ]
to setup clear-all create-turtles 7 [ setxy random-xcor random-ycor ] reset-ticks end
to go ask turtles [ fd 1 ] tick end
to note-trees set-current-plot \"trees\" plot count turtles end";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.nlogox");
    std::fs::write(&file, apply_model(code, false)).unwrap();
    // The model as it was; a copy that never gets the plot is the control.
    let steps = "random-seed 91 setup go go go";
    let view = sessions.open(&file).expect("open");
    let id = view.id;
    sessions.command(id, steps).unwrap();
    let control_file = dir.path().join("control.nlogox");
    std::fs::write(&control_file, apply_model(code, false)).unwrap();
    let control = sessions.open(&control_file).expect("open control").id;
    sessions.command(control, steps).unwrap();

    // Before the plot is added, the plot is not there.
    let e = sessions.command(id, "note-trees").unwrap_err();
    assert!(e.message.contains("no such plot"), "{}", e.message);

    let edit = sessions
        .edit_widgets(id, |n| {
            n.add_widget(&logos_nlogox::widgets::new_widget_xml("plot", 10, 200, "trees").unwrap())
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .unwrap();
    assert!(
        !edit.plots_changed,
        "the code is applied, so the plot goes in at once"
    );
    sessions
        .command(id, "note-trees")
        .expect("the engine has the plot now");
    let plots = sessions.plots_now(id).unwrap();
    assert!(
        plots
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "trees"),
        "{plots}"
    );
    // The world is the one it was.
    let same = [
        "count turtles",
        "ticks",
        "[who] of turtles",
        "[xcor] of turtle 0",
        "random 1000000",
    ];
    assert_eq!(
        observed(sessions, id, &same),
        observed(sessions, control, &same)
    );
    sessions.command(id, "go go").unwrap();
    sessions.command(control, "go go").unwrap();
    assert_eq!(
        observed(sessions, id, &same),
        observed(sessions, control, &same)
    );

    // With code still to apply, the plot waits for Apply, which gives it.
    sessions
        .set_code(
            id,
            &format!(
                "{code}
; edited"
            ),
        )
        .unwrap();
    let edit = sessions
        .edit_widgets(id, |n| {
            n.add_widget(&logos_nlogox::widgets::new_widget_xml("plot", 10, 400, "more").unwrap())
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .unwrap();
    assert!(edit.plots_changed);
    let applied = sessions.apply(id).unwrap();
    assert!(applied.compiled, "{:?}", applied.errors);
    sessions
        .command(id, "set-current-plot \"more\" plot 1")
        .expect("Apply gave the engine the plot");
    sessions.close(id).unwrap();
    sessions.close(control).unwrap();
}

/// A plot added to an open model is the model's at once, on the native engine.
#[test]
fn a_plot_added_to_an_open_model_is_known_to_the_native_engine() {
    let (sessions, _) = native_sessions();
    plot_sync_scenario(&sessions);
}

/// Sessions that open every model on NetLogo, through the Java bridge.
fn netlogo_sessions() -> (Arc<Sessions>, Events) {
    let native = Arc::new(logos_native_bridge::start().expect("the native bridge"));
    let events: Events = Arc::default();
    let seen = events.clone();
    let emit: Emit = Arc::new(move |name: &str, payload: Json| {
        seen.lock().unwrap().push((name.to_owned(), payload));
    });
    let choose: ChooseEngine = Arc::new(|_: &Path| EngineKind::NetLogo);
    let start_netlogo: StartNetLogo = Arc::new(|| {
        let installs = crate::netlogo::engine::find_installs(None);
        let install =
            crate::netlogo::engine::choose(&installs).ok_or("NetLogo 7.0.4 wasn't found")?;
        let jar = logos_bridge_client::locate_bridge_jar().map_err(|e| e.to_string())?;
        let config = crate::netlogo::engine::run_config(&install.path, &install.version, jar, 0);
        logos_bridge_client::Bridge::spawn(&config)
            .map(Arc::new)
            .map_err(|e| e.to_string())
    });
    (
        Sessions::new(native, None, choose, start_netlogo, emit),
        events,
    )
}

/// The same on NetLogo, through the bridge.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn a_plot_added_to_an_open_model_is_known_to_netlogo() {
    let (sessions, _) = netlogo_sessions();
    plot_sync_scenario(&sessions);
    sessions.shutdown();
}

/// The Record button on a model that runs on NetLogo: the Java bridge takes NetLogo's view and
/// the native recorder's encoder writes the GIF. The run is the same with and without it, a
/// new recording saves the one under way, and closing the model saves the last.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn recording_on_netlogo_does_not_change_the_run() {
    let code = "globals [ g ]
to setup clear-all random-seed 7 create-turtles 5 [ pen-down ] reset-ticks end
to go set g random 1000 ask turtles [ rt random 90 fd 1 ] display tick end";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.nlogox");
    std::fs::write(&file, apply_model(code, false)).unwrap();
    let mut numbers = Vec::new();
    for recording in [false, true] {
        let (sessions, events) = netlogo_sessions();
        let id = sessions.open(&file).expect("open").id;
        assert_eq!(sessions.get(id).unwrap().engine, EngineKind::NetLogo);
        sessions.command(id, "setup").unwrap();
        let gif = dir.path().join("run.gif");
        if recording {
            let e = sessions.record_start(id, &dir.path().join("run.txt"), None, false);
            assert!(e.unwrap_err().message.contains(".gif or .mp4"));
            assert!(sessions.record_start(id, &gif, Some(0), false).is_err());
            let missing = dir.path().join("no-such-folder").join("run.gif");
            assert!(sessions.record_start(id, &missing, None, false).is_err());
            assert!(
                sessions
                    .record_start(id, &gif, None, false)
                    .unwrap()
                    .is_none()
            );
        }
        sessions.run_steps(id, "go", Some(5), "").unwrap();
        wait_for(&events, |n, p| n == "model-run" && p["running"] == false);
        if recording {
            let summary = sessions.record_stop(id).unwrap();
            assert_eq!(summary["error"], Json::Null, "{summary}");
            // Five displays and the final state.
            assert_eq!(summary["frames"], 6, "{summary}");
            let bytes = std::fs::read(&gif).unwrap();
            assert!(bytes.starts_with(b"GIF8"), "not a GIF");
            assert_eq!(summary["bytes"], bytes.len() as u64);
            assert!(
                sessions.record_stop(id).is_err(),
                "nothing is being recorded"
            );
            // A new recording ends the one under way and saves it; closing the model saves
            // the last.
            let first = dir.path().join("first.gif");
            let second = dir.path().join("second.mp4");
            sessions.record_start(id, &first, Some(1), false).unwrap();
            sessions.command(id, "go").unwrap();
            let ended = sessions.record_start(id, &second, None, false).unwrap();
            let ended = ended.expect("the first recording's summary");
            assert_eq!(ended["frames"], 2, "{ended}");
            assert!(std::fs::read(&first).unwrap().starts_with(b"GIF8"));
            sessions.command(id, "go").unwrap();
            numbers.push(observed(&sessions, id, &["g", "ticks", "random 1000"]));
            sessions.close(id).unwrap();
            assert!(second.is_file(), "closing the model saved the recording");
            // No spool is left behind.
            let left: Vec<_> = std::fs::read_dir(std::env::temp_dir())
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with(&format!("logos-record-{}-{id}-", std::process::id()))
                })
                .collect();
            assert!(left.is_empty(), "{left:?}");
        } else {
            sessions.command(id, "go").unwrap();
            sessions.command(id, "go").unwrap();
            numbers.push(observed(&sessions, id, &["g", "ticks", "random 1000"]));
        }
        sessions.shutdown();
    }
    assert_eq!(numbers[0], numbers[1]);
}

/// Apply says what is wrong with a widget before it installs anything.
#[test]
fn apply_names_the_widget_that_cannot_work() {
    let (sessions, _) = native_sessions();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("model.nlogox");
    std::fs::write(&file, apply_model("to setup clear-all end", false)).unwrap();
    let id = sessions.open(&file).expect("open").id;
    sessions
        .edit_widgets(id, |n| {
            n.add_widget(r#"<slider x="1" y="300" width="100" height="40" min="0" max="four" step="1" default="1" direction="Horizontal"></slider>"#)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .unwrap();
    let applied = sessions.apply(id).unwrap();
    assert!(!applied.compiled);
    let messages: Vec<&str> = applied.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("slider (widget 4)") && m.contains("no variable")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("max=\"four\" is not a number")),
        "{messages:?}"
    );
    sessions.close(id).unwrap();
}

#[test]
fn view_hints_are_no_change_to_apply() {
    let before = "extensions [ landscape ]\n; @logos:view3d look=natural\n; @logos:view3d-class cover 1 \"Field\" water\nto setup\n  clear-all\nend\n";
    let after =
        "extensions [ landscape ]\n;@logos:view3d-about \"A map.\"\nto setup\n  clear-all\nend\n";
    assert_eq!(strip_view_hints(before), strip_view_hints(after));
    assert_eq!(
        strip_view_hints(before),
        "extensions [ landscape ]\nto setup\n  clear-all\nend\n"
    );
    // A real code change still counts, and an ordinary comment is code to the stripper.
    let changed = "extensions [ landscape ]\nto setup\n  clear-all\n  reset-ticks\nend\n";
    assert_ne!(strip_view_hints(before), strip_view_hints(changed));
    assert_eq!(strip_view_hints("; ordinary\nx\n"), "; ordinary\nx\n");
    assert_eq!(
        strip_view_hints("a\r\n; @logos:view3d look=natural\r\nb\r\n"),
        "a\r\nb\r\n"
    );
}

/// The run strip's seed field gives the app's setup press the seed to send, in place of a drawn
/// one: it sends `random-seed N` as an observer command and then presses setup. That is the run
/// `random-seed N setup ...` typed in the model gives, on any model: the same world, the same
/// ticks and the same next random number. A different seed gives a different run.
#[test]
fn a_seed_from_the_run_strip_gives_the_run_random_seed_typed_in_the_model_gives() {
    let models = [
        "Earth Science/Fire.nlogox",
        "Biology/Wolf Sheep Predation.nlogox",
        "Social Science/Segregation.nlogox",
        "Biology/Flocking.nlogox",
    ];
    let reporters = [
        "ticks",
        "count turtles",
        "sum [pcolor] of patches",
        "sum [xcor + 3 * ycor] of turtles",
        "random 1000000",
    ];
    let (sessions, _) = native_sessions();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models");
    for name in models {
        let file = root.join(name);
        let mut runs = Vec::new();
        // The seeds at both ends of NetLogo's range as well as an ordinary one, written as the app writes them.
        for seed in [42_i64, -1_234_567, -2_147_483_648, 2_147_483_647] {
            let from_field = sessions.open(&file).expect(name).id;
            let setup = {
                let view = sessions
                    .get(from_field)
                    .unwrap()
                    .view(true, Vec::new(), None);
                view.widgets
                    .iter()
                    .position(|w| matches!(&w.data, WidgetData::Button { forever: false, source, .. } if source.trim() == "setup"))
                    .unwrap_or_else(|| panic!("{name} has no setup button"))
            };
            sessions
                .command(from_field, &format!("random-seed {seed}"))
                .unwrap();
            sessions.press_button(from_field, setup).unwrap();
            sessions.command(from_field, "repeat 30 [ go ]").unwrap();
            let pressed = observed(&sessions, from_field, &reporters);

            let typed = sessions.open(&file).expect(name).id;
            sessions
                .command(typed, &format!("random-seed {seed} setup repeat 30 [ go ]"))
                .unwrap();
            let by_hand = observed(&sessions, typed, &reporters);

            assert_eq!(pressed, by_hand, "{name}, seed {seed}");
            runs.push(pressed);
            sessions.close(from_field).unwrap();
            sessions.close(typed).unwrap();
        }
        runs.dedup();
        assert!(runs.len() > 1, "{name}: four seeds all gave the same run");
    }
    sessions.shutdown();
}

/// A phone that may only look gets the model's variables from the open model, while it runs
/// too, and can't run its code: by a procedure's name, or by a reporter a variable holds.
fn a_phone_that_only_looks_runs_none_of_the_model(sessions: Arc<Sessions>) {
    use logos_capabilities::{Actor, Category, Channel, Permissions};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.nlogox");
    let model = NEW_MODEL.replace(
        "<code></code>",
        "<code><![CDATA[globals [ total rule ]
to setup
  clear-all
  set total 3
  set rule [ -> leave 1 ]
  reset-ticks
end
to go
  wait 0.02
  tick
end
to-report leave [ n ]
  file-open \"ran.txt\"
  file-print n
  file-close
  report n
end]]></code>",
    );
    assert_ne!(model, NEW_MODEL);
    std::fs::write(&path, model).unwrap();
    let ran = dir.path().join("ran.txt");
    let settings = tempfile::tempdir().unwrap();
    let core = Arc::new(crate::state::Core::new(
        settings.path().to_owned(),
        Arc::new(|_: &str, _: Json| {}),
    ));
    *core.sessions.lock().unwrap() = Some(sessions.clone());
    let layer = crate::api::new_layer(core);
    let phone = |granted: &[Category]| {
        let id = layer.open_session(Actor::User, Channel::Companion, Some(dir.path().to_owned()));
        layer.set_permissions(
            id,
            Permissions {
                granted: Some(granted.to_vec()),
                ..Permissions::default()
            },
        );
        id
    };
    let ask = |phone: u64, reporter: &str| -> String {
        let v = layer
            .call(
                phone,
                "workspace.observe",
                json!({ "model": "m.nlogox", "reporters": [reporter] }),
            )
            .unwrap();
        v[0]["value"]
            .as_str()
            .or(v[0]["error"].as_str())
            .unwrap()
            .to_owned()
    };
    let view = sessions.open(&path).unwrap();
    assert!(view.compiled, "{:?}", view.errors);
    sessions.command(view.id, "setup").unwrap();
    let looks = phone(&[Category::Read]);
    let check = |when: &str| {
        assert_eq!(ask(looks, "total"), "3", "{when}");
        for reporter in ["leave 1", "map rule [ 1 2 ]", "runresult rule"] {
            let said = ask(looks, reporter);
            assert!(
                said.contains("may only read the model"),
                "{when}: {reporter}: {said}"
            );
        }
        assert!(!ran.exists(), "{when}");
    };
    check("at rest");
    std::thread::scope(|scope| {
        let run = scope.spawn(|| sessions.run_for(view.id, "go", Some(150), None));
        let deadline = Instant::now() + Duration::from_secs(60);
        while ask(looks, "ticks").parse::<f64>().unwrap() < 2.0 {
            assert!(Instant::now() < deadline, "the run never started");
        }
        check("in a run");
        let ticks: f64 = ask(looks, "ticks").parse().unwrap();
        assert!(ticks < 150.0, "the run was over");
        run.join().unwrap().unwrap();
    });
    // One that may run the model can.
    assert_eq!(ask(phone(&[Category::Read, Category::Run]), "leave 1"), "1");
    assert!(ran.exists());
}

#[test]
fn a_phone_that_only_looks_runs_none_of_the_model_on_the_native_engine() {
    a_phone_that_only_looks_runs_none_of_the_model(native_sessions().0);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn a_phone_that_only_looks_runs_none_of_the_model_on_netlogo() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = logos_bridge_client::find_bridge_jar().expect("the bridge jar");
    let config = logos_bridge_client::BridgeConfig::new(home, "7.0.4", jar);
    let netlogo = Arc::new(Bridge::spawn(&config).expect("NetLogo starts"));
    a_phone_that_only_looks_runs_none_of_the_model(Sessions::new(
        Arc::new(logos_native_bridge::start().expect("the native bridge")),
        Some(netlogo),
        Arc::new(|_: &Path| EngineKind::NetLogo),
        Arc::new(|| Err("NetLogo isn't running".into())),
        Arc::new(|_: &str, _: Json| {}),
    ));
}

/// A tick that draws itself with `display`: walkers and links made, moved and gone before the
/// tick ends, and patch colors as RGB lists.
const WITHIN_A_TICK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[patches-own [ tint land ]
to setup
  clear-all
  ask patches [ set pcolor [30 60 90] ]
  ask patch 0 0 [ set pcolor red ]
  reset-ticks
end
to go
  ask patches with [ pxcor > 0 ] [ set tint [10 20 30] ]
  create-turtles 2 [ setxy 0 who ]
  ask turtle 0 [ create-link-to turtle 1 [ set thickness 0.5 set color [1 2 3] ] ]
  repeat 40 [ ask turtles [ set xcor xcor + 0.1 ] display wait 0.02 ]
  clear-turtles
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="110" height="110" patchSize="10.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true" updateMode="1" frameRate="30.0"></view>
    <button x="1" y="1" height="40" width="90" disableUntilTicks="false" forever="false" kind="Observer">setup</button>
    <button x="1" y="50" height="40" width="90" disableUntilTicks="false" forever="true" kind="Observer">go</button>
  </widgets>
  <info></info>
</model>
"#;

/// What moves within a tick reaches the page at `display`, several frames a tick: the 3D view
/// draws them as they come and asks the model nothing.
#[test]
fn the_page_gets_the_motion_within_a_tick() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("within.nlogox");
    std::fs::write(&path, WITHIN_A_TICK).unwrap();
    let (sessions, events) = native_sessions();
    let view = sessions.open(&path).unwrap();
    assert!(view.compiled, "{:?}", view.errors);
    sessions
        .press_button(view.id, button(&view, false))
        .unwrap();
    let seen: Arc<Mutex<Vec<f64>>> = Arc::default();
    let sink = seen.clone();
    let frames: FrameSink = Arc::new(move |b: Vec<u8>| {
        // An agent frame (kind 2) of the first tick with turtles: header 32, bounds and count 24,
        // 11 x 11 patches of 4 bytes padded to 8, then `who` and `xcor`.
        let at = 32 + 24 + (11 * 11 * 4_usize).next_multiple_of(8);
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let f = |i: usize| f64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        if b[0] == 2 && f(16) == 0.0 && n(48) == 2 {
            sink.lock().unwrap().push(f(at + 2 * 8));
        }
    });
    sessions.attach_view(view.id, frames).unwrap();
    sessions.set_pause_when(view.id, "ticks >= 1").unwrap();
    sessions.press_button(view.id, button(&view, true)).unwrap();
    wait_for(&events, |n, p| n == "model-run" && p["running"] == false);
    let xs = seen.lock().unwrap().clone();
    assert!(xs.len() >= 4, "{xs:?}");
    assert!(xs.windows(2).all(|w| w[1] > w[0]), "{xs:?}");
}

/// The 3D view's reads of a model whose patches hold RGB lists, with the reporters the page
/// sends (app/src/landscape), and the links in the agent state.
#[test]
fn patch_colors_and_links_are_read_for_the_3d_view() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("within.nlogox");
    std::fs::write(&path, WITHIN_A_TICK).unwrap();
    let (sessions, _events) = native_sessions();
    let view = sessions.open(&path).unwrap();
    sessions
        .press_button(view.id, button(&view, false))
        .unwrap();

    let page = include_str!("../../../../app/src/landscape/patchcolors.ts");
    let reporter = page
        .split_once("PATCH_COLOR_REPORTER =\n  \"")
        .and_then(|(_, rest)| rest.split_once("\";"))
        .unwrap()
        .0;
    let bytes = sessions
        .patch_grid(view.id, &[reporter.to_owned()])
        .unwrap();
    let column = &bytes[bytes.len() - 121 * 4..];
    let color = |i: usize| f32::from_le_bytes(column[i * 4..i * 4 + 4].try_into().unwrap()) as u32;
    assert_eq!(color(0), (30 << 16) + (60 << 8) + 90);
    assert_eq!(color(60), (215 << 16) + (50 << 8) + 41); // NetLogo's red, a color number

    let page = include_str!("../../../../app/src/landscape/logic.ts");
    let unfit = page
        .split_once("unfitReporter = (name: string): string =>\n  `")
        .and_then(|(_, rest)| rest.split_once("`;"))
        .unwrap()
        .0;
    let ask = |name: &str| {
        let r = sessions
            .observe(view.id, &[unfit.replace("${name}", name)])
            .unwrap();
        r["values"][0]["text"].as_str().unwrap().to_owned()
    };
    assert_eq!((ask("tint"), ask("land")), ("false".into(), "false".into()));
    sessions
        .command(
            view.id,
            "ask patch 1 1 [ set tint [1 2 3] ] ask patches [ set land \"wood\" ]",
        )
        .unwrap();
    assert_eq!((ask("tint"), ask("land")), ("true".into(), "true".into()));

    sessions
        .command(
            view.id,
            "create-turtles 2 ask turtle 0 [ create-link-to turtle 1 ]",
        )
        .unwrap();
    let agents = sessions.agent_state(view.id).unwrap();
    let u32_at = |i: usize| u32::from_le_bytes(agents[i..i + 4].try_into().unwrap()) as usize;
    let links = 8 + u32_at(0) + u32_at(4) * 41;
    assert_eq!((u32_at(4), u32_at(links)), (2, 1));
    assert_eq!(agents.len(), links + 4 + 26);
}
