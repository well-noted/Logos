//! What the `sound` extension gives the host's player on the native engine: the channel each
//! instrument takes, as the extension gives its synthesizer's channels out; each note's key
//! pressed and released at its time; the drums on their channel; the sound files, and the wait
//! of `sound:play-sound-and-wait`. NetLogo run headless opens no synthesizer, so these are
//! from the extension's documentation and research into its source; its names and errors are
//! compared with NetLogo's in `crates/logos-native-bridge/tests/sound.rs`.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use logos_engine_native::{Interface, Model, SoundEvent, Topology, Value};
use logos_syntax::Language;

/// A blank model that uses `sound`, compiled with NetLogo's primitive table and the bundled
/// extensions' primitives.
fn model() -> Model {
    let language =
        Language::from_table(&logos_syntax::builtin::with_extensions(common::table())).unwrap();
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(
        Arc::new(language),
        &["extensions [ sound ]"],
        &interface,
        topology,
        0,
    )
    .unwrap()
}

/// A player that keeps what it is given, and says a file plays for `length`.
fn player(model: &mut Model, length: Option<Duration>) -> Arc<Mutex<Vec<SoundEvent>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let kept = events.clone();
    model.set_sound_player(Some(Box::new(move |event| {
        let file = matches!(event, SoundEvent::File { .. });
        kept.lock().unwrap().push(event);
        if file { length } else { None }
    })));
    events
}

fn taken(events: &Arc<Mutex<Vec<SoundEvent>>>) -> Vec<SoundEvent> {
    std::mem::take(&mut *events.lock().unwrap())
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn on(delay: u64, channel: u8, note: u8, velocity: u8) -> SoundEvent {
    SoundEvent::NoteOn {
        delay: ms(delay),
        channel,
        note,
        velocity,
    }
}

fn off(delay: u64, channel: u8, note: u8) -> SoundEvent {
    SoundEvent::NoteOff {
        delay: ms(delay),
        channel,
        note,
    }
}

/// The two messages that give a channel a new instrument.
fn take(channel: u8, program: u8) -> [SoundEvent; 2] {
    [
        SoundEvent::AllNotesOff { channel },
        SoundEvent::Program { channel, program },
    ]
}

#[test]
fn notes_go_to_the_channel_of_their_instrument() {
    let mut m = model();
    let events = player(&mut m, None);
    // Every channel starts with the piano, so the piano needs no channel of its own; a new
    // instrument takes the next channel in turn, first the piano's.
    m.run("sound:play-note \"acoustic grand piano\" 60 64 0.25")
        .unwrap();
    assert_eq!(taken(&events), vec![on(0, 0, 60, 64), off(250, 0, 60)]);
    m.run("sound:play-note \"violin\" 67 200 1.5 sound:play-note \"Violin\" 69 -3 0")
        .unwrap();
    let mut want = take(0, 40).to_vec();
    want.extend([
        on(0, 0, 67, 127),
        off(1500, 0, 67),
        on(0, 0, 69, 0),
        off(0, 0, 69),
    ]);
    assert_eq!(taken(&events), want);
    // The piano is still on channel 1 (it was on every channel), and a note past MIDI's keys
    // plays nothing; the cello takes channel 1, and a note with a time below 0 is never
    // released.
    m.run("sound:play-note \"acoustic grand piano\" 128 64 1 sound:start-note \"cello\" 48 90 sound:play-note \"cello\" 50 90 -0.5")
        .unwrap();
    let mut want = take(1, 42).to_vec();
    want.extend([on(0, 1, 48, 90), on(0, 1, 50, 90)]);
    assert_eq!(taken(&events), want);
    // Stopping finds the instrument's channel, and gives none out.
    m.run("sound:stop-note \"cello\" 48 sound:stop-instrument \"cello\" sound:stop-note \"tuba\" 40 sound:stop-instrument \"tuba\"")
        .unwrap();
    assert_eq!(
        taken(&events),
        vec![off(0, 1, 48), SoundEvent::AllNotesOff { channel: 1 }]
    );
    m.run("sound:stop-music").unwrap();
    let all: Vec<SoundEvent> = (0..16)
        .map(|channel| SoundEvent::AllNotesOff { channel })
        .collect();
    assert_eq!(taken(&events), all);
}

#[test]
fn channels_are_given_out_in_turn_but_the_drums() {
    let mut m = model();
    let events = player(&mut m, None);
    // 16 instruments past the piano: channels 0 to 8, 10 to 15, then 0 again.
    let names = [
        "violin",
        "viola",
        "cello",
        "trumpet",
        "tuba",
        "flute",
        "oboe",
        "clarinet",
        "banjo",
        "sitar",
        "koto",
        "kalimba",
        "fiddle",
        "shanai",
        "agogo",
        "woodblock",
    ];
    for name in names {
        m.run(&format!("sound:start-note \"{name}\" 60 64"))
            .unwrap();
    }
    let channels: Vec<u8> = taken(&events)
        .iter()
        .filter_map(|e| match e {
            SoundEvent::Program { channel, .. } => Some(*channel),
            _ => None,
        })
        .collect();
    assert_eq!(
        channels,
        vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 0]
    );
    let dump = m.report("sound:__synth-dump").unwrap();
    let Value::String(dump) = dump else {
        panic!("{dump:?}")
    };
    let lines: Vec<&str> = dump.lines().collect();
    assert_eq!(lines.len(), 16);
    assert_eq!(lines[0], "0\t115. WOODBLOCK");
    assert_eq!(lines[1], "1\t41. VIOLA");
    assert_eq!(lines[9], "9\t0. ACOUSTIC GRAND PIANO <PERCUSSION>");
    assert_eq!(lines[15], "15\t113. AGOGO");
    assert!(dump.ends_with('\n'));
}

#[test]
fn drums_and_later_notes() {
    let mut m = model();
    let events = player(&mut m, None);
    m.run("sound:play-drum \"acoustic bass drum\" 100 sound:play-drum \"OPEN TRIANGLE\" 300")
        .unwrap();
    assert_eq!(taken(&events), vec![on(0, 9, 35, 100), on(0, 9, 81, 127)]);
    // Later: pressed after the delay, released the duration after that; a delay below 0
    // plays nothing, though the instrument has its channel.
    m.run("sound:play-note-later 0.5 \"trumpet\" 60 80 0.25 sound:play-note-later -0.5 \"tuba\" 40 80 1")
        .unwrap();
    let mut want = take(0, 56).to_vec();
    want.extend([on(500, 0, 60, 80), off(750, 0, 60)]);
    want.extend(take(1, 58));
    assert_eq!(taken(&events), want);
}

#[test]
fn sound_files_and_the_wait_for_them() {
    let mut m = model();
    m.set_directory(std::env::temp_dir());
    let events = player(&mut m, Some(ms(300)));
    let start = Instant::now();
    m.run("sound:play-sound \"a.wav\" sound:play-sound-later \"b.wav\" 1.5 sound:loop-sound \"c.wav\" sound:stop-sound")
        .unwrap();
    assert!(start.elapsed() < ms(250));
    let file = |name: &str, delay: u64, looped: bool| SoundEvent::File {
        path: std::env::temp_dir().join(name),
        delay: ms(delay),
        looped,
    };
    assert_eq!(
        taken(&events),
        vec![
            file("a.wav", 0, false),
            file("b.wav", 1500, false),
            file("c.wav", 0, true),
            SoundEvent::StopLoops,
        ]
    );
    m.run("sound:play-sound-and-wait \"d.wav\"").unwrap();
    assert!(start.elapsed() >= ms(300));
    assert_eq!(taken(&events), vec![file("d.wav", 0, false)]);
    // A file the player can't play is no wait.
    let mut m = model();
    let events = player(&mut m, None);
    let start = Instant::now();
    m.run("sound:play-sound-and-wait \"/no/such/file.wav\"")
        .unwrap();
    assert!(start.elapsed() < ms(250));
    assert_eq!(taken(&events).len(), 1);
}

#[test]
fn without_a_player_nothing_sounds_and_names_are_still_checked() {
    let mut m = model();
    m.run("sound:play-note \"violin\" 60 64 1 sound:play-drum \"cowbell\" 64 sound:play-sound-and-wait \"x.wav\"")
        .unwrap();
    assert_eq!(m.report("sound:__synth-dump").unwrap(), Value::string(""));
    let error = m.run("sound:play-note \"kazoo\" 60 64 1").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Extension exception: No such instrument: KAZOO"
    );
}
