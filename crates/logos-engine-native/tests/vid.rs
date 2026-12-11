//! The `vid` extension's sources on the native engine, with a pretend host whose cameras and
//! movies are made up: opening, choosing and closing them, their states, capturing their
//! pictures as bitmaps (scaled too), moving a movie's time, and recording from them. NetLogo
//! opens movies and cameras only in its window, so these are from the extension's
//! documentation and research into its source; what NetLogo run headless answers is compared
//! in `crates/logos-native-bridge/tests/vid.rs`.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use logos_engine_native::eval::{UserAnswer, UserRequest};
use logos_engine_native::{
    Interface, Model, MovieError, Opened, Picture, Topology, Value, VideoHost, VideoSource,
};
use logos_syntax::Language;

fn model() -> Model {
    let language =
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-2, 2), (-2, 2), true, true).unwrap();
    Model::new(
        Arc::new(language),
        &["extensions [ vid bitmap ]", "globals [ g ]"],
        &interface,
        topology,
        0,
    )
    .unwrap()
}

/// A made-up source: a picture of one color, 4 by 2, its red the source's time in seconds.
struct Pretend {
    playing: bool,
    time: f64,
    opaque: bool,
    log: Arc<Mutex<Vec<String>>>,
}

impl VideoSource for Pretend {
    fn play(&mut self) {
        self.playing = true;
    }

    fn stop(&mut self) {
        self.playing = false;
    }

    fn is_playing(&self) -> bool {
        self.playing
    }

    fn capture(&mut self) -> Result<Picture, String> {
        let alpha = if self.opaque { 255 } else { 128 };
        Ok(Picture {
            width: 4,
            height: 2,
            rgba: [self.time as u8, 20, 30, alpha].repeat(8),
            opaque: self.opaque,
        })
    }

    fn set_time(&mut self, seconds: f64) -> bool {
        if !(0.0..=10.0).contains(&seconds) {
            return false;
        }
        self.time = seconds;
        true
    }
}

impl Drop for Pretend {
    fn drop(&mut self) {
        self.log.lock().unwrap().push("closed".into());
    }
}

/// A made-up host: cameras "front" and "back", and movies at paths that end in `.mp4`, but
/// `bad.mp4`, which isn't a movie.
struct Host {
    log: Arc<Mutex<Vec<String>>>,
}

impl Host {
    fn source(&self, playing: bool, opaque: bool) -> Box<dyn VideoSource> {
        Box::new(Pretend {
            playing,
            time: 0.0,
            opaque,
            log: self.log.clone(),
        })
    }
}

impl VideoHost for Host {
    fn camera_names(&mut self) -> Vec<String> {
        vec!["front".into(), "back".into()]
    }

    fn open_camera(&mut self, name: &str) -> Option<Box<dyn VideoSource>> {
        self.log.lock().unwrap().push(format!("camera {name}"));
        ["front", "back"]
            .contains(&name)
            .then(|| self.source(true, true))
    }

    fn open_movie(&mut self, path: &Path) -> Opened {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        self.log.lock().unwrap().push(format!("movie {name}"));
        match name.as_str() {
            "bad.mp4" => Err(MovieError::Format),
            n if n.ends_with(".mp4") => Ok(Some(self.source(false, false))),
            _ => Ok(None),
        }
    }

    fn open_remote(&mut self, uri: &str) -> Opened {
        if uri.starts_with("ftp:") {
            Err(MovieError::Protocol)
        } else {
            Ok(None)
        }
    }
}

fn with_host(m: &mut Model) -> Arc<Mutex<Vec<String>>> {
    let log = Arc::new(Mutex::new(Vec::new()));
    m.set_video_host(Some(Box::new(Host { log: log.clone() })));
    log
}

fn text(m: &mut Model, reporter: &str) -> String {
    match m.report(reporter).unwrap() {
        Value::String(s) => s.to_string(),
        other => panic!("{reporter}: {other:?}"),
    }
}

fn error(m: &mut Model, commands: &str) -> String {
    m.run(commands).unwrap_err().to_string()
}

#[test]
fn cameras_open_play_and_stop() {
    let mut m = model();
    let log = with_host(&mut m);
    assert_eq!(
        m.report("vid:camera-names").unwrap(),
        Value::list(vec![Value::string("front"), Value::string("back")])
    );
    m.run("vid:camera-open").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "playing");
    m.run("vid:stop").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "stopped");
    m.run("vid:start").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "playing");
    // A camera of another name: the one before is closed first.
    assert_eq!(
        error(&mut m, "(vid:camera-open \"side\")"),
        "Extension exception: vid: camera \"side\" not found"
    );
    assert_eq!(text(&mut m, "vid:status"), "inactive");
    m.run("(vid:camera-open \"back\") vid:close").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "inactive");
    assert_eq!(
        *log.lock().unwrap(),
        [
            "camera front",
            "closed",
            "camera side",
            "camera back",
            "closed"
        ]
    );
}

#[test]
fn choosing_a_camera_asks_the_user_when_there_is_a_window() {
    let mut m = model();
    with_host(&mut m);
    // Without a window, as NetLogo run headless: nothing is asked, and nothing opens.
    m.run("vid:camera-select vid:movie-select").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "inactive");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    m.set_user_dialog(Some(Box::new(move |request| {
        let answer = match &request {
            UserRequest::OneOf(_, choices) => UserAnswer::Choice(choices.len() - 1),
            UserRequest::File => UserAnswer::Path(Some("C:/movies/clip.mp4".into())),
            _ => UserAnswer::Ok,
        };
        kept.lock().unwrap().push(request);
        answer
    })));
    m.run("vid:camera-select").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "playing");
    m.run("vid:movie-select").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "stopped");
    assert_eq!(
        *asked.lock().unwrap(),
        [
            UserRequest::OneOf(
                "Choose a camera from the list".into(),
                vec!["front".into(), "back".into()]
            ),
            UserRequest::File
        ]
    );
}

#[test]
fn movies_open_and_move_in_time() {
    let mut m = model();
    with_host(&mut m);
    assert_eq!(
        error(&mut m, "vid:movie-open \"notes.txt\""),
        "Extension exception: vid: no movie found"
    );
    assert_eq!(
        error(&mut m, "vid:movie-open \"bad.mp4\""),
        "Extension exception: vid: format not supported"
    );
    assert_eq!(
        error(&mut m, "vid:movie-open-remote \"ftp://x/y.mp4\""),
        "Extension exception: vid: protocol not supported"
    );
    m.run("vid:movie-open \"clip.mp4\"").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "stopped");
    // Whole seconds, toward 0: 3.9 is 3.
    m.run("vid:set-time 3.9 set g vid:capture-image").unwrap();
    assert_eq!(
        m.report("item 0 bitmap:average-color g").unwrap(),
        Value::Number(3.0)
    );
    assert_eq!(
        error(&mut m, "vid:set-time 11"),
        "Extension exception: vid: invalid time"
    );
    assert_eq!(
        error(&mut m, "vid:set-time -1"),
        "Extension exception: vid: invalid time"
    );
    m.run("vid:start").unwrap();
    assert_eq!(text(&mut m, "vid:status"), "playing");
}

#[test]
fn captured_pictures_are_bitmaps() {
    let mut m = model();
    with_host(&mut m);
    m.run("vid:camera-open set g vid:capture-image").unwrap();
    assert_eq!(text(&mut m, "(word g)"), "{{bitmap: 4x2}}");
    m.run("set g (vid:capture-image 8 6)").unwrap();
    assert_eq!(
        m.report("(list bitmap:width g bitmap:height g)").unwrap(),
        Value::list(vec![Value::Number(8.0), Value::Number(6.0)])
    );
    for bad in [
        "(vid:capture-image 0 6)",
        "(vid:capture-image 8)",
        "(vid:capture-image 8 6 4)",
    ] {
        assert_eq!(
            error(&mut m, &format!("set g {bad}")),
            "Extension exception: vid: invalid dimensions",
            "{bad}"
        );
    }
}

#[test]
fn recording_a_source() {
    let mut m = model();
    with_host(&mut m);
    let dir = std::env::temp_dir().join(format!("logos-vid-engine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    m.set_directory(&dir);
    m.run("vid:movie-open \"clip.mp4\" vid:start-recorder vid:record-source vid:record-source")
        .unwrap();
    assert_eq!(text(&mut m, "vid:recorder-status"), "recording");
    m.run("vid:save-recording \"out\"").unwrap();
    assert_eq!(text(&mut m, "vid:recorder-status"), "inactive");
    let saved = std::fs::read(dir.join("out.mp4")).unwrap();
    assert_eq!(&saved[4..8], b"ftyp");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_host_there_is_nothing_to_open() {
    let mut m = model();
    assert_eq!(m.report("vid:camera-names").unwrap(), Value::list(vec![]));
    assert_eq!(
        error(&mut m, "vid:camera-open"),
        "Extension exception: vid: no cameras found"
    );
    assert_eq!(
        error(&mut m, "vid:movie-open \"clip.mp4\""),
        "Extension exception: vid: no movie found"
    );
    assert_eq!(
        error(&mut m, "set g vid:capture-image"),
        "Extension exception: vid: no selected source"
    );
}
