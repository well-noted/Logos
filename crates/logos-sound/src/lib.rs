//! Logos's sound, for the `sound` extension: a General MIDI synthesizer of
//! its own, whose 128 instruments and 47 drums are made from oscillators, plucked strings and
//! noise rather than a recorded soundbank ([`Synth`]); a reader of the sound files Java plays,
//! WAV, AIFF and AU ([`read_clip`]); and the system's audio output they play through
//! ([`Player`]). The engine works out what to play and when, as the extension does; the host
//! that has a player plays it.

mod files;
mod output;
mod patches;
mod synth;

pub use files::{Clip, read_clip};
pub use output::{Player, Sounds};
pub use synth::Synth;

/// A MIDI message for one of a synthesizer's 16 channels; channel 9 (from 0) is the drums,
/// whose notes are General MIDI's drum keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Midi {
    /// A key pressed, from 0 to 127 (60 is middle C), with its velocity from 1 to 127 (0
    /// releases it, as MIDI has it).
    NoteOn { note: u8, velocity: u8 },
    /// A key released.
    NoteOff { note: u8 },
    /// The channel's instrument, General MIDI's program from 0 to 127.
    Program(u8),
    /// Every key of the channel released.
    AllNotesOff,
}
