//! The `sound` extension's primitives, from its documentation, research
//! into its source (facts only, no code taken) and NetLogo 7.0.4's answers
//! (`crates/logos-native-bridge/tests/sound.rs`). The engine does what the extension does with
//! a General MIDI synthesizer's 16 channels: which channel each instrument plays on, and when
//! each note starts and stops. It gives the host what to play ([`SoundEvent`]) through the
//! player the host sets ([`crate::Model::set_sound_player`]), which plays it with Logos's own
//! synthesizer (`crates/logos-sound`). Without a player, as in NetLogo run headless, which
//! opens no synthesizer, nothing sounds; names are still checked, and `sound:__synth-dump`
//! is empty.

use std::path::PathBuf;
use std::time::Duration;

use crate::code::Node;
use crate::eval::{Env, Exec, Flow, Machine, Result, SoundPlayerBox};
use crate::value::Value;

use super::Prim;
use super::exchange::failed;

/// A `sound:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundOp {
    Drums,
    Instruments,
    PlayDrum,
    PlayNote,
    PlayNoteLater,
    PlaySound,
    PlaySoundAndWait,
    PlaySoundLater,
    LoopSound,
    StopSound,
    StartNote,
    StopNote,
    StopInstrument,
    StopMusic,
    SynthDump,
}

const NAMES: &[(&str, SoundOp)] = &[
    ("sound:drums", SoundOp::Drums),
    ("sound:instruments", SoundOp::Instruments),
    ("sound:play-drum", SoundOp::PlayDrum),
    ("sound:play-note", SoundOp::PlayNote),
    ("sound:play-note-later", SoundOp::PlayNoteLater),
    ("sound:play-sound", SoundOp::PlaySound),
    ("sound:play-sound-and-wait", SoundOp::PlaySoundAndWait),
    ("sound:play-sound-later", SoundOp::PlaySoundLater),
    ("sound:loop-sound", SoundOp::LoopSound),
    ("sound:stop-sound", SoundOp::StopSound),
    ("sound:start-note", SoundOp::StartNote),
    ("sound:stop-note", SoundOp::StopNote),
    ("sound:stop-instrument", SoundOp::StopInstrument),
    ("sound:stop-music", SoundOp::StopMusic),
    ("sound:__synth-dump", SoundOp::SynthDump),
];

impl SoundOp {
    /// The `sound:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<SoundOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// General MIDI's instruments, by program number, as `sound:instruments` names them (recorded
/// from NetLogo 7.0.4).
pub const INSTRUMENTS: [&str; 128] = [
    "ACOUSTIC GRAND PIANO",
    "BRIGHT ACOUSTIC PIANO",
    "ELECTRIC GRAND PIANO",
    "HONKY-TONK PIANO",
    "ELECTRIC PIANO 1",
    "ELECTRIC PIANO 2",
    "HARPSICHORD",
    "CLAVI",
    "CELESTA",
    "GLOCKENSPIEL",
    "MUSIC BOX",
    "VIBRAPHONE",
    "MARIMBA",
    "XYLOPHONE",
    "TUBULAR BELLS",
    "DULCIMER",
    "DRAWBAR ORGAN",
    "PERCUSSIVE ORGAN",
    "ROCK ORGAN",
    "CHURCH ORGAN",
    "REED ORGAN",
    "ACCORDION",
    "HARMONICA",
    "TANGO ACCORDION",
    "NYLON STRING GUITAR",
    "STEEL ACOUSTIC GUITAR",
    "JAZZ ELECTRIC GUITAR",
    "CLEAN ELECTRIC GUITAR",
    "MUTED ELECTRIC GUITAR",
    "OVERDRIVEN GUITAR",
    "DISTORTION GUITAR",
    "GUITAR HARMONICS",
    "ACOUSTIC BASS",
    "FINGERED ELECTRIC BASS",
    "PICKED ELECTRIC BASS",
    "FRETLESS BASS",
    "SLAP BASS 1",
    "SLAP BASS 2",
    "SYNTH BASS 1",
    "SYNTH BASS 2",
    "VIOLIN",
    "VIOLA",
    "CELLO",
    "CONTRABASS",
    "TREMOLO STRINGS",
    "PIZZICATO STRINGS",
    "ORCHESTRAL HARP",
    "TIMPANI",
    "STRING ENSEMBLE 1",
    "STRING ENSEMBLE 2",
    "SYNTH STRINGS 1",
    "SYNTH STRINGS 2",
    "CHOIR AAHS",
    "VOICE OOHS",
    "SYNTH VOICE",
    "ORCHESTRA HIT",
    "TRUMPET",
    "TROMBONE",
    "TUBA",
    "MUTED TRUMPET",
    "FRENCH HORN",
    "BRASS SECTION",
    "SYNTH BRASS 1",
    "SYNTH BRASS 2",
    "SOPRANO SAX",
    "ALTO SAX",
    "TENOR SAX",
    "BARITONE SAX",
    "OBOE",
    "ENGLISH HORN",
    "BASSOON",
    "CLARINET",
    "PICCOLO",
    "FLUTE",
    "RECORDER",
    "PAN FLUTE",
    "BLOWN BOTTLE",
    "SHAKUHACHI",
    "WHISTLE",
    "OCARINA",
    "SQUARE WAVE",
    "SAWTOOTH WAVE",
    "CALLIOPE",
    "CHIFF",
    "CHARANG",
    "VOICE",
    "FIFTHS",
    "BASS AND LEAD",
    "NEW AGE",
    "WARM",
    "POLYSYNTH",
    "CHOIR",
    "BOWED",
    "METAL",
    "HALO",
    "SWEEP",
    "RAIN",
    "SOUNDTRACK",
    "CRYSTAL",
    "ATMOSPHERE",
    "BRIGHTNESS",
    "GOBLINS",
    "ECHOES",
    "SCI-FI",
    "SITAR",
    "BANJO",
    "SHAMISEN",
    "KOTO",
    "KALIMBA",
    "BAG PIPE",
    "FIDDLE",
    "SHANAI",
    "TINKLE BELL",
    "AGOGO",
    "STEEL DRUMS",
    "WOODBLOCK",
    "TAIKO DRUM",
    "MELODIC TOM",
    "SYNTH DRUM",
    "REVERSE CYMBAL",
    "GUITAR FRET NOISE",
    "BREATH NOISE",
    "SEASHORE",
    "BIRD TWEET",
    "TELEPHONE RING",
    "HELICOPTER",
    "APPLAUSE",
    "GUNSHOT",
];

/// General MIDI's drums, from key 35, as `sound:drums` names them (recorded from NetLogo
/// 7.0.4).
pub const DRUMS: [&str; 47] = [
    "ACOUSTIC BASS DRUM",
    "BASS DRUM 1",
    "SIDE STICK",
    "ACOUSTIC SNARE",
    "HAND CLAP",
    "ELECTRIC SNARE",
    "LOW FLOOR TOM",
    "CLOSED HI HAT",
    "HI FLOOR TOM",
    "PEDAL HI HAT",
    "LOW TOM",
    "OPEN HI HAT",
    "LOW MID TOM",
    "HI MID TOM",
    "CRASH CYMBAL 1",
    "HI TOM",
    "RIDE CYMBAL 1",
    "CHINESE CYMBAL",
    "RIDE BELL",
    "TAMBOURINE",
    "SPLASH CYMBAL",
    "COWBELL",
    "CRASH CYMBAL 2",
    "VIBRASLAP",
    "RIDE CYMBAL 2",
    "HI BONGO",
    "LOW BONGO",
    "MUTE HI CONGA",
    "OPEN HI CONGA",
    "LOW CONGA",
    "HI TIMBALE",
    "LOW TIMBALE",
    "HI AGOGO",
    "LOW AGOGO",
    "CABASA",
    "MARACAS",
    "SHORT WHISTLE",
    "LONG WHISTLE",
    "SHORT GUIRO",
    "LONG GUIRO",
    "CLAVES",
    "HI WOOD BLOCK",
    "LOW WOOD BLOCK",
    "MUTE CUICA",
    "OPEN CUICA",
    "MUTE TRIANGLE",
    "OPEN TRIANGLE",
];

/// The key of General MIDI's first drum.
const FIRST_DRUM: u8 = 35;

/// The channel of the drums.
const DRUM_CHANNEL: u8 = 9;

/// What the host plays for the `sound` extension, each `delay` after it is given.
#[derive(Debug, Clone, PartialEq)]
pub enum SoundEvent {
    /// A key of channel `channel` (0 to 15; 9 plays the drums, by General MIDI's drum keys)
    /// pressed, from 0 to 127, with its velocity (0 releases it, as MIDI has it).
    NoteOn {
        delay: Duration,
        channel: u8,
        note: u8,
        velocity: u8,
    },
    /// A key released.
    NoteOff {
        delay: Duration,
        channel: u8,
        note: u8,
    },
    /// The channel's instrument: General MIDI's program, from 0 to 127.
    Program { channel: u8, program: u8 },
    /// Every key of the channel released.
    AllNotesOff { channel: u8 },
    /// The sound file at `path` played once, or over and over until [`SoundEvent::StopLoops`].
    /// The player answers how long it plays, or `None` when it can't play it, which the
    /// extension ignores.
    File {
        path: PathBuf,
        delay: Duration,
        looped: bool,
    },
    /// Stops the files playing over and over.
    StopLoops,
}

/// The synthesizer's channels as the extension uses them: each one's instrument, and the next
/// to take a new instrument.
#[derive(Debug)]
pub(crate) struct Channels {
    player: SoundPlayerBox,
    programs: [u8; 16],
    next: u8,
}

impl Channels {
    /// The channels of a new synthesizer, every one playing the piano, as the extension sets
    /// them when it loads.
    pub(crate) fn new(player: SoundPlayerBox) -> Channels {
        Channels {
            player,
            programs: [0; 16],
            next: 0,
        }
    }

    fn play(&mut self, event: SoundEvent) -> Option<Duration> {
        (self.player.0)(event)
    }

    /// The channel playing `instrument`, but the drums'.
    fn find(&self, instrument: u8) -> Option<u8> {
        (0..16u8).find(|&c| c != DRUM_CHANNEL && self.programs[usize::from(c)] == instrument)
    }

    /// The channel playing `instrument`; when none does, the next channel in turn (but the
    /// drums') is silenced and given it.
    fn ensure(&mut self, instrument: u8) -> u8 {
        if let Some(channel) = self.find(instrument) {
            return channel;
        }
        let channel = self.next;
        self.play(SoundEvent::AllNotesOff { channel });
        self.play(SoundEvent::Program {
            channel,
            program: instrument,
        });
        self.programs[usize::from(channel)] = instrument;
        self.next += 1;
        if self.next == DRUM_CHANNEL {
            self.next += 1;
        }
        if self.next >= 16 {
            self.next = 0;
        }
        channel
    }

    /// A note's key pressed now or later, and released `duration` milliseconds after it
    /// starts unless the duration is below 0; a key past MIDI's 128 plays nothing.
    fn note(&mut self, channel: u8, note: i32, velocity: i32, delay: i32, duration: Option<i32>) {
        let Ok(note) = u8::try_from(note) else {
            return;
        };
        if note > 127 {
            return;
        }
        let velocity = velocity.clamp(0, 127) as u8;
        let start = millis(delay);
        self.play(SoundEvent::NoteOn {
            delay: start,
            channel,
            note,
            velocity,
        });
        if let Some(duration) = duration.filter(|&d| d > -1) {
            self.play(SoundEvent::NoteOff {
                delay: start + millis(duration),
                channel,
                note,
            });
        }
    }

    /// `sound:__synth-dump`: each channel, its instrument, and which is the drums'.
    fn dump(&self) -> String {
        let mut text = String::new();
        for (c, &program) in self.programs.iter().enumerate() {
            let name = INSTRUMENTS[usize::from(program)];
            let drums = if c == usize::from(DRUM_CHANNEL) {
                " <PERCUSSION>"
            } else {
                ""
            };
            text.push_str(&format!("{c}\t{program}. {name}{drums}\n"));
        }
        text
    }
}

fn millis(ms: i32) -> Duration {
    Duration::from_millis(ms.max(0) as u64)
}

/// A number's whole part as Java's `intValue` takes it: toward zero, 0 for NaN, and the
/// largest or smallest `int` beyond them.
fn int_value(n: f64) -> i32 {
    n as i32
}

/// Seconds as the extension makes them milliseconds: in single precision, rounded half up.
fn milliseconds(seconds: f64) -> i32 {
    let ms = seconds as f32 * 1000.0;
    (f64::from(ms) + 0.5).floor() as i32
}

/// The instrument named `name`, any case, by its program number.
fn instrument(name: &str) -> Result<u8> {
    let upper = name.to_uppercase();
    match INSTRUMENTS.iter().position(|i| *i == upper) {
        Some(i) => Ok(i as u8),
        None => Err(failed(format!("No such instrument: {upper}"))),
    }
}

/// The drum named `name`, any case, by its key.
fn drum(name: &str) -> Result<u8> {
    let upper = name.to_uppercase();
    match DRUMS.iter().position(|d| *d == upper) {
        Some(i) => Ok(FIRST_DRUM + i as u8),
        None => Err(failed(format!("No such drum: {upper}"))),
    }
}

impl Machine<'_> {
    /// Each primitive takes its inputs in the extension's order, and checks a name as soon
    /// as it has it, before the inputs after it.
    pub(super) fn exec_sound(&mut self, op: SoundOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Sound(op);
        match op {
            SoundOp::PlayDrum => {
                let key = drum(&self.string_arg(prim, args, 0, env)?)?;
                let velocity = int_value(self.number_arg(prim, args, 1, env)?);
                if let Some(channels) = self.io.sound.as_deref_mut() {
                    channels.note(DRUM_CHANNEL, i32::from(key), velocity, 0, None);
                }
            }
            SoundOp::PlayNote | SoundOp::StartNote => {
                let program = instrument(&self.string_arg(prim, args, 0, env)?)?;
                let note = int_value(self.number_arg(prim, args, 1, env)?);
                let velocity = int_value(self.number_arg(prim, args, 2, env)?);
                let duration = match op {
                    SoundOp::PlayNote => Some(milliseconds(self.number_arg(prim, args, 3, env)?)),
                    _ => None,
                };
                if let Some(channels) = self.io.sound.as_deref_mut() {
                    let channel = channels.ensure(program);
                    channels.note(channel, note, velocity, 0, duration);
                }
            }
            SoundOp::PlayNoteLater => {
                let delay = milliseconds(self.number_arg(prim, args, 0, env)?);
                let program = instrument(&self.string_arg(prim, args, 1, env)?)?;
                let note = int_value(self.number_arg(prim, args, 2, env)?);
                let velocity = int_value(self.number_arg(prim, args, 3, env)?);
                let duration = milliseconds(self.number_arg(prim, args, 4, env)?);
                if let Some(channels) = self.io.sound.as_deref_mut() {
                    let channel = channels.ensure(program);
                    // The extension's thread fails to sleep a time below 0, and the note
                    // never plays; its channel is taken all the same.
                    if delay >= 0 {
                        channels.note(channel, note, velocity, delay, Some(duration));
                    }
                }
            }
            SoundOp::StopNote => {
                let program = instrument(&self.string_arg(prim, args, 0, env)?)?;
                let note = int_value(self.number_arg(prim, args, 1, env)?);
                if let Some(channels) = self.io.sound.as_deref_mut()
                    && let Some(channel) = channels.find(program)
                    && let Ok(note) = u8::try_from(note)
                    && note < 128
                {
                    channels.play(SoundEvent::NoteOff {
                        delay: Duration::ZERO,
                        channel,
                        note,
                    });
                }
            }
            // The documentation's stop: every note of the instrument (the extension mutes its
            // channel and lets it sound again, which Java's synthesizer may not stop notes by).
            SoundOp::StopInstrument => {
                let program = instrument(&self.string_arg(prim, args, 0, env)?)?;
                if let Some(channels) = self.io.sound.as_deref_mut()
                    && let Some(channel) = channels.find(program)
                {
                    channels.play(SoundEvent::AllNotesOff { channel });
                }
            }
            // The documentation's stop: every channel's notes (the extension stops the first
            // channel's, taking the others to stop with it).
            SoundOp::StopMusic => {
                if let Some(channels) = self.io.sound.as_deref_mut() {
                    for channel in 0..16 {
                        channels.play(SoundEvent::AllNotesOff { channel });
                    }
                }
            }
            SoundOp::PlaySound
            | SoundOp::PlaySoundAndWait
            | SoundOp::PlaySoundLater
            | SoundOp::LoopSound => {
                let name = self.string_arg(prim, args, 0, env)?;
                let delay = match op {
                    SoundOp::PlaySoundLater => milliseconds(self.number_arg(prim, args, 1, env)?),
                    _ => 0,
                };
                let path = self.path(&name);
                let length = self.io.sound.as_deref_mut().and_then(|channels| {
                    channels.play(SoundEvent::File {
                        path,
                        delay: millis(delay),
                        looped: op == SoundOp::LoopSound,
                    })
                });
                // A file that can't be played is ignored, as the extension's thread ignores it.
                if op == SoundOp::PlaySoundAndWait
                    && let Some(length) = length
                {
                    self.io.wait(length.as_secs_f64())?;
                }
            }
            SoundOp::StopSound => {
                if let Some(channels) = self.io.sound.as_deref_mut() {
                    channels.play(SoundEvent::StopLoops);
                }
            }
            SoundOp::Drums | SoundOp::Instruments | SoundOp::SynthDump => {
                unreachable!("{op:?} is a reporter")
            }
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_sound(&mut self, op: SoundOp, _args: &[Node], _env: Env) -> Result<Value> {
        let names = |names: &[&str]| Value::list(names.iter().map(|n| Value::string(n)).collect());
        Ok(match op {
            SoundOp::Instruments => names(&INSTRUMENTS),
            SoundOp::Drums => names(&DRUMS),
            SoundOp::SynthDump => Value::string(
                &self
                    .io
                    .sound
                    .as_deref()
                    .map(Channels::dump)
                    .unwrap_or_default(),
            ),
            _ => unreachable!("{op:?} is a command"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_rounded_as_the_extension_rounds_them() {
        assert_eq!(milliseconds(0.1), 100);
        assert_eq!(milliseconds(0.0005), 1);
        assert_eq!(milliseconds(-0.0005), 0);
        assert_eq!(milliseconds(-0.0015), -1);
        assert_eq!(milliseconds(f64::NAN), 0);
        assert_eq!(milliseconds(1e12), i32::MAX);
        assert_eq!(int_value(-2.7), -2);
    }

    #[test]
    fn names_in_any_case() {
        assert_eq!(instrument("Acoustic Grand Piano").ok(), Some(0));
        assert_eq!(instrument("gunshot").ok(), Some(127));
        assert_eq!(drum("open triangle").ok(), Some(81));
        assert_eq!(drum("Acoustic Bass Drum").ok(), Some(35));
        assert!(instrument("piano").is_err());
    }
}
