//! The export's disable rule for the interface and the experiments: an export can't rely on a
//! "don't export" warning. A monitor, a button, a plot's or a pen's code or a
//! BehaviorSpace experiment that names a primitive of an extension NetLogo doesn't have would
//! stop NetLogo opening the whole model. So the export replaces each such field with a stand-in,
//! keeps the original in the Logos block, and opening the export in Logos puts it back.
//!
//! Tried for `multiplex` and `landscape` (Logos's own) and `fetch` (a library extension NetLogo 7.0.4 doesn't
//! ship):
//!
//! - `an_interface_that_names_the_extension_is_exported_and_comes_back` always runs: what
//!   stands in for what, what the report says, that the model file holds no primitive of the
//!   extension outside its code, that a restore gives back exactly the model, and that a field
//!   edited since is left alone.
//! - `the_exported_interface_opens_in_netlogo` needs NetLogo 7.0.4 and the bridge jar and runs
//!   with the NetLogo tests (`--include-ignored`): NetLogo opens each export, compiles it, and
//!   runs its `setup` and a tick.

use std::path::{Path, PathBuf};

use logos_bridge_client::{Bridge, BridgeConfig, find_bridge_jar, find_netlogo_home};
use logos_capabilities::export::{compile_in_netlogo, export_nlogox, write_export};
use logos_nlogox::Nlogox;
use logos_project::carry::{plan_import, restore_widgets, write_restored};

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

/// An extension to try, the id of its row in the feature table, and its primitives as a monitor,
/// a command and a metric would call them.
struct Case {
    extension: &'static str,
    feature: &'static str,
    reporter: &'static str,
    command: &'static str,
}

const CASES: [Case; 3] = [
    Case {
        extension: "multiplex",
        feature: "multiplex-extension",
        reporter: "multiplex:last-removed",
        command: "multiplex:remove-group \"relation\" \"kin\"",
    },
    Case {
        extension: "landscape",
        feature: "landscape-extension",
        reporter: "landscape:last-wind",
        command: "landscape:erosion-step",
    },
    Case {
        extension: "fetch",
        feature: "fetch",
        reporter: "length fetch:url \"https://example.org\"",
        command: "show fetch:url \"https://example.org\"",
    },
];

/// A model with the extension named, a procedure that uses it, and every kind of field that can
/// name it.
fn model_text(c: &Case) -> String {
    let code = format!(
        "extensions [ {ext} ]\n\nglobals [ n ]\n\nto setup\n  clear-all\n  reset-ticks\nend\n\n\
         to go\n  tick\nend\n\nto-report ask-it\n  report {rep}\nend\n",
        ext = c.extension,
        rep = c.reporter
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[{code}]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"-16\" height=\"330\" showTickCounter=\"true\" patchSize=\"10.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"330\" tickCounterLabel=\"ticks\" maxPycor=\"16\" updateMode=\"1\" maxPxcor=\"16\" minPxcor=\"-16\"></view>\n    <button x=\"10\" y=\"10\" height=\"40\" disableUntilTicks=\"false\" forever=\"false\" kind=\"Observer\" width=\"100\" display=\"setup\">setup</button>\n    <button x=\"10\" y=\"60\" height=\"40\" disableUntilTicks=\"false\" forever=\"false\" kind=\"Observer\" width=\"100\" display=\"use it\">{cmd}</button>\n    <monitor x=\"10\" precision=\"3\" y=\"110\" height=\"60\" fontSize=\"11\" width=\"100\" display=\"shown\">{rep}</monitor>\n    <monitor x=\"10\" precision=\"3\" y=\"180\" height=\"60\" fontSize=\"11\" width=\"100\" display=\"plain\">count turtles</monitor>\n    <plot x=\"10\" autoPlotX=\"true\" yMax=\"10.0\" autoPlotY=\"true\" yAxis=\"y\" y=\"250\" xMin=\"0.0\" height=\"150\" legend=\"false\" xMax=\"10.0\" yMin=\"0.0\" width=\"200\" xAxis=\"x\" display=\"measure\">\n      <setup>{cmd}</setup>\n      <update></update>\n      <pen interval=\"1.0\" mode=\"0\" display=\"it\" color=\"-16777216\" legend=\"true\">\n        <setup></setup>\n        <update>plot {rep}</update>\n      </pen>\n      <pen interval=\"1.0\" mode=\"0\" display=\"turtles\" color=\"-2674135\" legend=\"true\">\n        <setup></setup>\n        <update>plot count turtles</update>\n      </pen>\n    </plot>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n  <experiments>\n    <experiment name=\"e\" repetitions=\"1\" sequentialRunOrder=\"true\" runMetricsEveryStep=\"false\" timeLimit=\"3\">\n      <setup>setup</setup>\n      <go>go</go>\n      <metrics>\n        <metric>count turtles</metric>\n        <metric>{rep}</metric>\n      </metrics>\n    </experiment>\n  </experiments>\n</model>\n",
        cmd = c.command,
        rep = c.reporter
    )
}

/// The model file without its code section.
fn without_code(text: &str) -> String {
    let start = text.find("<code>").unwrap();
    let end = text.find("</code>").unwrap();
    format!("{}{}", &text[..start], &text[end..])
}

/// The model's text with the text of the element at `path`.
fn text_at(model: &Nlogox, path: &[usize]) -> String {
    model.element_text(model.root().at(path).unwrap()).unwrap()
}

#[test]
fn an_interface_that_names_the_extension_is_exported_and_comes_back() {
    for c in &CASES {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        let original = model_text(c);
        std::fs::write(&model, &original).unwrap();

        let exported = export_nlogox(&model, &read).unwrap();
        let report = &exported.report;
        assert!(
            report.features.contains(&c.feature.to_string()),
            "{}: {:?}",
            c.extension,
            report.features
        );
        let notes = report.disabled_features.join("\n");
        assert!(
            notes.contains("In the interface and the experiments: "),
            "{}: {notes}",
            c.extension
        );
        for what in [
            "monitor \"shown\"",
            "button \"use it\"",
            "plot \"measure\" setup code",
            "pen \"it\" update code",
            "experiment \"e\" metric",
        ] {
            assert!(notes.contains(what), "{}: {what} in {notes}", c.extension);
        }
        // The fields that don't name the extension are as they were.
        for plain in [
            "<monitor x=\"10\" precision=\"3\" y=\"180\" height=\"60\" fontSize=\"11\" width=\"100\" display=\"plain\">count turtles</monitor>",
            "<update>plot count turtles</update>",
            "<button x=\"10\" y=\"10\" height=\"40\" disableUntilTicks=\"false\" forever=\"false\" kind=\"Observer\" width=\"100\" display=\"setup\">setup</button>",
        ] {
            assert!(exported.nlogox.contains(plain), "{}: {plain}", c.extension);
        }

        // Outside its code, the model file names none of the extension's primitives.
        let outside = without_code(&exported.nlogox);
        assert!(
            !outside.contains(&format!("{}:", c.extension)),
            "{}: {outside}",
            c.extension
        );
        // What stands in for what.
        let out = Nlogox::parse(exported.nlogox.clone()).unwrap();
        let widgets = out.widgets();
        let shown = widgets
            .iter()
            .find(|w| out.attribute_value(w, "display").as_deref() == Some("shown"))
            .unwrap();
        assert_eq!(
            out.element_text(shown).unwrap(),
            format!("\"needs the {} extension\"", c.extension)
        );
        let button = widgets
            .iter()
            .find(|w| out.attribute_value(w, "display").as_deref() == Some("use it"))
            .unwrap();
        assert_eq!(
            out.element_text(button).unwrap(),
            format!("error \"needs the {} extension\"", c.extension)
        );
        assert!(
            outside.contains("<metric>0</metric>"),
            "{}: a metric is 0",
            c.extension
        );
        assert!(
            outside.contains("<setup></setup>\n      <update></update>\n      <pen"),
            "{}: a plot's setup code is gone",
            c.extension
        );

        // Opened in Logos again, the model is what it was.
        let other = tempfile::tempdir().unwrap();
        let exported_model = other.path().join("m.nlogox");
        write_export(&exported, &exported_model, false).unwrap();
        let text = std::fs::read_to_string(&exported_model).unwrap();
        let mut nlogox = Nlogox::parse(text).unwrap();
        let code = nlogox.code().unwrap();
        let plan = plan_import(&exported_model, &code, &read);
        assert_eq!(plan.widgets.len(), 5, "{}: {:?}", c.extension, plan.widgets);
        write_restored(&exported_model, &plan).unwrap();
        nlogox.set_code(&plan.code).unwrap();
        let notes = restore_widgets(&mut nlogox, &plan.widgets);
        assert_eq!(notes.len(), 5, "{notes:?}");
        assert!(notes.iter().all(|n| n.ends_with("is back")), "{notes:?}");
        // Everything but how the code section is encoded is the original's; the code is too.
        assert_eq!(
            without_code(nlogox.text()),
            without_code(&original),
            "{}",
            c.extension
        );
        assert_eq!(
            nlogox.code().unwrap(),
            Nlogox::parse(original.clone()).unwrap().code().unwrap()
        );

        // A field edited after the export is left as it is.
        let text = std::fs::read_to_string(&exported_model).unwrap();
        let mut nlogox = Nlogox::parse(text).unwrap();
        let first = plan.widgets[0].path.clone();
        nlogox.set_text(&first, "99").unwrap();
        let notes = restore_widgets(&mut nlogox, &plan.widgets);
        assert!(
            notes[0].contains("was edited, moved or deleted after the export")
                && notes[0].contains("the original was: "),
            "{notes:?}"
        );
        assert_eq!(text_at(&nlogox, &first), "99");
    }
}

/// A widget deleted in NetLogo shifts the ones after it: the originals go back only into the
/// fields they were taken from, and are kept in the note for the rest.
#[test]
fn a_deleted_widget_cannot_send_an_original_into_another_field() {
    let c = &CASES[0];
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    std::fs::write(&model, model_text(c)).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    let other = tempfile::tempdir().unwrap();
    let out = other.path().join("m.nlogox");
    write_export(&exported, &out, false).unwrap();
    let mut nlogox = Nlogox::parse(std::fs::read_to_string(&out).unwrap()).unwrap();
    let plan = plan_import(&out, &nlogox.code().unwrap(), &read);
    // Delete the button ahead of the monitor, the plot and its pens.
    let button = plan
        .widgets
        .iter()
        .find(|w| w.what.starts_with("button"))
        .unwrap();
    nlogox.remove_element(&button.path).unwrap();
    let notes = restore_widgets(&mut nlogox, &plan.widgets);
    assert_eq!(notes.len(), plan.widgets.len(), "{notes:?}");
    for (w, note) in plan.widgets.iter().zip(&notes) {
        if note.ends_with("is back") {
            // Whatever was put back is in the field it came from.
            let here = nlogox
                .element_text(nlogox.root().at(&w.path).unwrap())
                .unwrap();
            assert_eq!(here, w.original, "{note}");
        } else {
            assert!(note.contains("the original was: "), "{note}");
        }
    }
    // The button is gone, so its original is in a note; the fields after it moved up one place,
    // so none of them is put back into the place the next one left.
    assert!(
        notes
            .iter()
            .any(|n| n.contains("button") && n.contains("the original was: ")),
        "{notes:?}"
    );
    assert!(
        notes.iter().filter(|n| n.ends_with("is back")).count() < plan.widgets.len(),
        "{notes:?}"
    );
}

/// A slider's bounds are code NetLogo evaluates on opening, and no stand-in keeps the slider's
/// meaning, so the export refuses the model and says which slider.
#[test]
fn a_slider_bound_that_names_the_extension_is_refused() {
    for c in &CASES {
        for bound in ["min", "max", "step"] {
            let dir = tempfile::tempdir().unwrap();
            let model = dir.path().join("m.nlogox");
            let name = c.reporter.replace('"', "&quot;");
            let (min, max, step) = match bound {
                "min" => (name.as_str(), "10", "1"),
                "max" => ("0", name.as_str(), "1"),
                _ => ("0", "10", name.as_str()),
            };
            let slider = format!(
                "    <slider x=\"10\" step=\"{step}\" y=\"410\" max=\"{max}\" width=\"200\" display=\"depth\" height=\"50\" min=\"{min}\" direction=\"Horizontal\" default=\"1.0\" variable=\"depth\"></slider>\n  </widgets>"
            );
            let text = model_text(c).replace("  </widgets>", &slider);
            std::fs::write(&model, text).unwrap();
            let err = export_nlogox(&model, &read).unwrap_err().to_string();
            assert!(
                err.contains(&format!("slider \"depth\" ({bound})"))
                    && err.contains(&format!("{} extension", c.extension))
                    && err.contains("export again"),
                "{} {bound}: {err}",
                c.extension
            );
        }
        // A slider with plain bounds is no trouble.
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        let slider = "    <slider x=\"10\" step=\"1\" y=\"410\" max=\"10\" width=\"200\" display=\"depth\" height=\"50\" min=\"0\" direction=\"Horizontal\" default=\"1.0\" variable=\"depth\"></slider>\n  </widgets>";
        std::fs::write(&model, model_text(c).replace("  </widgets>", slider)).unwrap();
        export_nlogox(&model, &read).unwrap();
    }
}

/// An export that hasn't been opened in Logos holds the originals only in its Logos block, which
/// a second export would replace.
#[test]
fn an_export_that_was_not_imported_is_not_exported_again() {
    for c in &CASES {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        std::fs::write(&model, model_text(c)).unwrap();
        let exported = export_nlogox(&model, &read).unwrap();
        let other = tempfile::tempdir().unwrap();
        let out = other.path().join("m.nlogox");
        write_export(&exported, &out, false).unwrap();
        let err = export_nlogox(&out, &read).unwrap_err().to_string();
        assert!(
            err.contains("itself an export that hasn't been opened in Logos yet"),
            "{}: {err}",
            c.extension
        );

        // Opened in Logos (the originals back), it exports again.
        let mut nlogox = Nlogox::parse(std::fs::read_to_string(&out).unwrap()).unwrap();
        let plan = plan_import(&out, &nlogox.code().unwrap(), &read);
        write_restored(&out, &plan).unwrap();
        nlogox.set_code(&plan.code).unwrap();
        restore_widgets(&mut nlogox, &plan.widgets);
        std::fs::write(&out, nlogox.text()).unwrap();
        export_nlogox(&out, &read).unwrap();
    }
}

/// Disabled code keeps its originals in comments of its own, so an export with no interface
/// stand-ins can be exported again without losing anything, and still comes back.
#[test]
fn an_export_of_code_only_can_be_exported_again() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    let original = "extensions [ multiplex ]

to-report ask-it
  report multiplex:last-removed
end
";
    let text = model_text(&CASES[0])
        .replace(
            &Nlogox::parse(model_text(&CASES[0]))
                .unwrap()
                .code()
                .unwrap(),
            original,
        )
        // No field of the interface names the extension.
        .replace("multiplex:last-removed</monitor>", "0</monitor>")
        .replace("multiplex:last-removed</update>", "0</update>")
        .replace("multiplex:last-removed</metric>", "0</metric>")
        .replace("multiplex:remove-group \"relation\" \"kin\"", "setup");
    assert!(!without_code(&text).contains("multiplex:"));
    std::fs::write(&model, &text).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    assert!(
        exported
            .report
            .disabled_features
            .join(
                "
"
            )
            .contains("ask-it")
    );
    let out = dir.path().join("out.nlogox");
    write_export(&exported, &out, false).unwrap();
    // Not yet opened in Logos, and exported again: nothing is refused or lost.
    let again = export_nlogox(&out, &read).unwrap();
    let out2 = dir.path().join("out2.nlogox");
    write_export(&again, &out2, false).unwrap();
    let code = Nlogox::parse(std::fs::read_to_string(&out2).unwrap())
        .unwrap()
        .code()
        .unwrap();
    assert_eq!(plan_import(&out2, &code, &read).code, original);
}

/// A Logos block that can't be read is replaced by the export; the export says so.
#[test]
fn a_block_that_cannot_be_read_is_replaced_with_a_note() {
    let c = &CASES[0];
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.nlogox");
    std::fs::write(&model, model_text(c)).unwrap();
    let exported = export_nlogox(&model, &read).unwrap();
    let out = dir.path().join("out.nlogox");
    write_export(&exported, &out, false).unwrap();
    // Change one character of the block's hash, as an edit in NetLogo might.
    let mut text = std::fs::read_to_string(&out).unwrap();
    let at = text.rfind("; sha256 ").unwrap() + "; sha256 ".len();
    let flipped = if text.as_bytes()[at] == b'0' {
        "1"
    } else {
        "0"
    };
    text.replace_range(at..at + 1, flipped);
    std::fs::write(&out, text).unwrap();
    let again = export_nlogox(&out, &read).unwrap();
    let notes = again.report.carried_features.join(
        "
",
    );
    assert!(
        notes.contains("old Logos block was not carried")
            && notes.contains("was edited after the export"),
        "{notes}"
    );
}

fn netlogo_bridge() -> Bridge {
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = find_bridge_jar().expect("the bridge jar (LOGOS_BRIDGE_JAR)");
    Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("NetLogo's bridge")
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; runs with the NetLogo tests"]
fn the_exported_interface_opens_in_netlogo() {
    let netlogo = netlogo_bridge();
    for c in &CASES {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("m.nlogox");
        std::fs::write(&model, model_text(c)).unwrap();

        // Without the rule NetLogo would refuse this model: its monitor, pen and metric name
        // an extension that isn't there. (The export still lists `compile` in its report.)
        let mut exported = export_nlogox(&model, &read).unwrap();
        compile_in_netlogo(&mut exported, "NetLogo 7.0.4", &|m| {
            let r = netlogo.open(m).map_err(|e| e.to_string())?;
            let _ = netlogo.dispose(r.workspace);
            Ok(r)
        });
        assert_eq!(
            exported.report.compile, "compiles in NetLogo 7.0.4",
            "{}: {:?}",
            c.extension, exported.report.compile_errors
        );

        let other = tempfile::tempdir().unwrap();
        let out: PathBuf = other.path().join("m.nlogox");
        write_export(&exported, &out, false).unwrap();
        // `LOGOS_INTERFACE_OUT` keeps each export (one folder per extension), for opening by hand.
        if let Some(keep) = std::env::var_os("LOGOS_INTERFACE_OUT").map(PathBuf::from) {
            std::fs::create_dir_all(keep.join(c.extension)).unwrap();
            std::fs::copy(&out, keep.join(c.extension).join("m.nlogox")).unwrap();
        }
        let opened = netlogo.open(&out).unwrap();
        assert!(opened.compiled, "{}: {:?}", c.extension, opened.errors);
        let ws = opened.workspace;
        netlogo.command(ws, "setup go").unwrap();
        // The stand-in procedure stops with the message.
        let stopped = netlogo.report_for_test(ws, "ask-it");
        assert!(
            stopped.contains("which is Logos's own and NetLogo doesn't have")
                || stopped.contains("which NetLogo 7.0.4 doesn't ship"),
            "{}: {stopped}",
            c.extension
        );
        let _ = netlogo.dispose(ws);
    }
    let _ = netlogo.shutdown();
}

/// NetLogo's answer to a reporter, or the error it gives.
trait ReportForTest {
    fn report_for_test(&self, ws: logos_bridge_client::protocol::WorkspaceId, text: &str)
    -> String;
}

impl ReportForTest for Bridge {
    fn report_for_test(
        &self,
        ws: logos_bridge_client::protocol::WorkspaceId,
        text: &str,
    ) -> String {
        match self.observe(ws, &[text]) {
            Ok(r) => match r.values.into_iter().next() {
                Some(Ok(v)) => format!("{v:?}"),
                Some(Err(e)) => format!("{e:?}"),
                None => String::new(),
            },
            Err(e) => e.to_string(),
        }
    }
}
