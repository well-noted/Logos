//! Reading a model never changes its run, LevelSpace children included: an experiment's metric
//! (or a monitor: both are `logos_interface::observe`) or a plot that reads inside a child, or
//! inside a child's child, leaves every generator as it was, as in NetLogo 7.0.4, whose
//! readings and plots draw from a generator other than the model's own, so that LevelSpace runs
//! the children's code on copies of theirs. Before, a metric such as `[ mean [ energy ] of
//! sheep ] ls:of w` drew from the child's generator (`of` visits the sheep in a random order)
//! and changed the run.
//!
//! A parent keeps Wolf Sheep Predation (sheep-wolves-grass) as a child seeded 7, directly or
//! through a middle model, and runs it 60 steps, reading every step as BehaviorSpace does
//! (after setup and after each `go`). NetLogo 7.0.4's values, headless BehaviorSpace,
//! 2026-12-27: the child at step 60 is `60 233 32 737` (ticks, sheep, wolves, green patches)
//! with or without the readings, the plot or a `with-local-randomness` in the parent reading
//! the child's child; a reading's own draws in the child come from a copy of its generator
//! (`CHILD_DRAWS`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_engine_native::Model;
use logos_experiment::native::{build_model, find_primitive_table, observe};
use logos_syntax::Language;

/// The child at step 60, in NetLogo.
const END: &str = "60 233 32 737";

/// `[ random 1000 ] ls:of w` read after setup and after each of 60 steps, in NetLogo.
const CHILD_DRAWS: &str = "6 419 349 464 146 208 274 833 726 117 139 228 960 143 887 820 644 386 230 146 152 345 775 775 359 763 286 901 62 435 611 468 99 357 397 617 144 400 985 584 743 568 505 8 537 396 705 283 748 220 280 558 707 75 692 498 174 395 51 438 98";

/// `[ mean [ energy ] of sheep ] ls:of w` at step 60, in NetLogo.
const ENERGY_AT_END: &str = "14.995691389484978";

fn language() -> Arc<Language> {
    find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .unwrap()
}

/// Wolf Sheep Predation as NetLogo 7.0.4's library has it, with `/` in its path for a string.
fn wolf_sheep() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Biology/Wolf Sheep Predation.nlogox");
    let path = path.canonicalize().unwrap();
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
}

fn model_file(code: &str, plot: Option<&str>) -> String {
    let plot = plot.map_or(String::new(), |update| {
        format!(
            r#"<plot x="5" autoPlotX="true" yMax="100.0" autoPlotY="true" yAxis="y" y="200" xMin="0.0" height="200" legend="false" xMax="100.0" yMin="0.0" width="300" xAxis="x" display="p"><setup></setup><update></update><pen interval="1.0" mode="0" display="e" color="-612749" legend="true"><setup></setup><update>{update}</update></pen></plot>"#
        )
    });
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4">
  <code><![CDATA[{code}]]></code>
  <widgets><view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-3" height="100" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="100" tickCounterLabel="ticks" maxPycor="2" updateMode="1" maxPxcor="2" minPxcor="-3"></view>{plot}</widgets>
  <info></info>
</model>
"#
    )
}

/// The parent holding the child directly.
fn direct() -> String {
    format!(
        r#"extensions [ ls ]
globals [ w ]
to setup
  clear-all
  random-seed 11
  ls:reset
  ls:create-models 1 "{}" set w last ls:models
  ls:ask w [ random-seed 7 set model-version "sheep-wolves-grass" setup ]
  reset-ticks
end
to go ls:ask w [ go ] tick end
to-report state report [ (word ticks " " count sheep " " count wolves " " count patches with [ pcolor = green ]) ] ls:of w end
to-report energy-read report [ mean [ energy ] of sheep ] ls:of w end
to-report random-read report [ random 1000 ] ls:of w end
"#,
        wolf_sheep()
    )
}

/// The middle model, which holds the child itself.
fn middle() -> String {
    format!(
        r#"extensions [ ls ]
globals [ g ]
to setup-mid
  ls:create-models 1 "{}" set g last ls:models
  ls:ask g [ random-seed 7 set model-version "sheep-wolves-grass" setup ]
end
to go-mid ls:ask g [ go ] end
to-report g-state report [ (word ticks " " count sheep " " count wolves " " count patches with [ pcolor = green ]) ] ls:of g end
to-report g-energy report [ mean [ energy ] of sheep ] ls:of g end
"#,
        wolf_sheep()
    )
}

/// The parent holding the middle model, whose `go` may read the child's child under
/// `with-local-randomness`.
fn nested(middle: &Path, local_read: bool) -> String {
    let read = if local_read {
        "with-local-randomness [ let x [ g-energy ] ls:of c ]"
    } else {
        ""
    };
    format!(
        r#"extensions [ ls ]
globals [ c ]
to setup
  clear-all
  random-seed 11
  ls:reset
  ls:create-models 1 "{}" set c last ls:models
  ls:ask c [ setup-mid ]
  reset-ticks
end
to go ls:ask c [ go-mid ] {read} tick end
to-report state report [ g-state ] ls:of c end
to-report energy-read report [ g-energy ] ls:of c end
to-report deep-read report [ [ mean [ energy ] of sheep ] ls:of g ] ls:of c end
"#,
        middle.to_string_lossy().replace('\\', "/")
    )
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder() -> Folder {
    let dir = std::env::temp_dir().join(format!(
        "logos-levelspace-readings-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    Folder(dir)
}

fn shown(m: &Model, v: &logos_engine_native::Value) -> String {
    logos_engine_native::dump::dump(m.world(), v, false)
}

/// Opens the model, runs setup and 60 steps, reading `readings` after setup and after each
/// step; the child's state at the end and each reading's values.
fn run(file: &Path, readings: &[&str]) -> (String, Vec<Vec<String>>) {
    let mut m = build_model(&language(), file, 0).unwrap();
    let mut seen = vec![Vec::new(); readings.len()];
    let mut read = |m: &mut Model| {
        for (i, r) in readings.iter().enumerate() {
            let v = observe(m, r).unwrap_or_else(|e| panic!("{r}: {e}"));
            seen[i].push(shown(m, &v));
        }
    };
    m.run("setup").unwrap();
    read(&mut m);
    for _ in 0..60 {
        m.run("go").unwrap();
        read(&mut m);
    }
    let state = observe(&mut m, "state").unwrap();
    (shown(&m, &state), seen)
}

#[test]
fn readings_inside_a_child_leave_its_run_as_netlogo_does() {
    let dir = folder();
    let parent = dir.0.join("direct.nlogox");
    std::fs::write(&parent, model_file(&direct(), None)).unwrap();
    assert_eq!(run(&parent, &[]).0, END, "no readings");
    let (end, seen) = run(&parent, &["energy-read"]);
    assert_eq!(end, END, "reading the sheep's energy");
    assert_eq!(seen[0].last().unwrap(), ENERGY_AT_END);
    let (end, seen) = run(&parent, &["random-read"]);
    assert_eq!(end, END, "drawing in the child");
    assert_eq!(seen[0].join(" "), CHILD_DRAWS);
}

#[test]
fn plots_inside_a_child_leave_its_run_as_netlogo_does() {
    let dir = folder();
    for update in [
        "plot [ mean [ energy ] of sheep ] ls:of w",
        "plot [ random 1000 ] ls:of w",
    ] {
        let parent = dir.0.join("plotted.nlogox");
        std::fs::write(&parent, model_file(&direct(), Some(update))).unwrap();
        assert_eq!(run(&parent, &[]).0, END, "{update}");
    }
}

#[test]
fn readings_inside_a_childs_child_leave_its_run_as_netlogo_does() {
    let dir = folder();
    let mid = dir.0.join("mid.nlogox");
    std::fs::write(&mid, model_file(&middle(), None)).unwrap();
    let parent = dir.0.join("nested.nlogox");
    std::fs::write(&parent, model_file(&nested(&mid, false), None)).unwrap();
    assert_eq!(run(&parent, &[]).0, END, "no readings");
    for reading in ["energy-read", "deep-read"] {
        let (end, seen) = run(&parent, &[reading]);
        assert_eq!(end, END, "{reading}");
        assert_eq!(seen[0].last().unwrap(), ENERGY_AT_END, "{reading}");
    }
    let plotted = dir.0.join("nested-plot.nlogox");
    let code = nested(&mid, false);
    std::fs::write(
        &plotted,
        model_file(&code, Some("plot [ g-energy ] ls:of c")),
    )
    .unwrap();
    assert_eq!(run(&plotted, &[]).0, END, "a plot");
    let local = dir.0.join("nested-local.nlogox");
    std::fs::write(&local, model_file(&nested(&mid, true), None)).unwrap();
    assert_eq!(run(&local, &[]).0, END, "with-local-randomness");
}
