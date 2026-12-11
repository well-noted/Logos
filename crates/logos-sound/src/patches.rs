//! The synthesizer's instruments and drums: General MIDI's 128 programs, in its 16 families of
//! eight, and its 47 drum keys (35 to 81). Each instrument is a few oscillators, or a plucked
//! string, through a filter, shaped by an envelope; each drum is a tone that may slide in
//! pitch, filtered noise and a cluster of square waves for metal. The sounds are Logos's own:
//! only the programs' and keys' places and what they name are General MIDI's.

/// An oscillator's wave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Wave {
    Sine,
    Triangle,
    Saw,
    /// A pulse, high for this part of each cycle.
    Pulse(f32),
}

/// One oscillator of an instrument: its wave, its pitch as a multiple of the note's, detuned
/// by `cents`, and its level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Osc {
    pub wave: Wave,
    pub ratio: f32,
    pub cents: f32,
    pub level: f32,
}

const fn osc(wave: Wave, ratio: f32, cents: f32, level: f32) -> Osc {
    Osc {
        wave,
        ratio,
        cents,
        level,
    }
}

const NONE: Osc = osc(Wave::Sine, 1.0, 0.0, 0.0);

/// An instrument.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Patch {
    /// Its oscillators (a level of 0 for one it hasn't).
    pub oscs: [Osc; 3],
    /// Above 0, a plucked string instead: how much of its sound each cycle keeps.
    pub pluck: f32,
    /// The envelope: seconds to rise, seconds to fall to the sustain level (from 0 to 1) while
    /// the key is held, and seconds to fade once it is released.
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    /// Whether it dies away faster up the keyboard, as a struck or plucked string does.
    pub keytrack: bool,
    /// A low-pass filter at this multiple of the note's pitch (0 for none), opened by `sweep`
    /// more multiples as the envelope rises, with this resonance (0 to 0.9).
    pub cutoff: f32,
    pub sweep: f32,
    pub resonance: f32,
    /// Vibrato, in semitones.
    pub vibrato: f32,
    /// Noise, as of breath or a bow.
    pub breath: f32,
    pub gain: f32,
}

const BASE: Patch = Patch {
    oscs: [NONE; 3],
    pluck: 0.0,
    attack: 0.005,
    decay: 1.0,
    sustain: 1.0,
    release: 0.15,
    keytrack: false,
    cutoff: 0.0,
    sweep: 0.0,
    resonance: 0.0,
    vibrato: 0.0,
    breath: 0.0,
    gain: 1.0,
};

use Wave::{Pulse, Saw, Sine, Triangle};

/// A struck sound that dies away: these oscillators, gone in about `decay` seconds.
const fn struck(oscs: [Osc; 3], decay: f32) -> Patch {
    Patch {
        oscs,
        decay,
        sustain: 0.0,
        release: 0.3,
        keytrack: true,
        ..BASE
    }
}

/// A plucked string that keeps this much of its sound each cycle.
const fn plucked(keep: f32, cutoff: f32) -> Patch {
    Patch {
        pluck: keep,
        decay: 6.0,
        sustain: 0.0,
        release: 0.12,
        cutoff,
        ..BASE
    }
}

/// A held sound: these oscillators, rising in `attack` seconds, through a filter at `cutoff`.
const fn held(oscs: [Osc; 3], attack: f32, cutoff: f32) -> Patch {
    Patch {
        oscs,
        attack,
        release: 0.25,
        cutoff,
        ..BASE
    }
}

/// The instrument of General MIDI's program `program` (0 to 127).
pub(crate) fn patch(program: u8) -> Patch {
    let s = |r, l| osc(Sine, r, 0.0, l);
    let t = |r, l| osc(Triangle, r, 0.0, l);
    let w = |c, l| osc(Saw, 1.0, c, l);
    let p = |width, c, l| osc(Pulse(width), 1.0, c, l);
    match program.min(127) {
        // Pianos.
        0 => Patch {
            cutoff: 6.0,
            sweep: 10.0,
            ..struck([t(1.0, 0.6), s(2.0, 0.3), s(3.0, 0.12)], 2.5)
        },
        1 => Patch {
            cutoff: 9.0,
            sweep: 14.0,
            ..struck([w(0.0, 0.35), t(1.0, 0.4), s(2.0, 0.2)], 2.2)
        },
        2 => Patch {
            cutoff: 8.0,
            sweep: 10.0,
            ..struck([t(1.0, 0.5), w(0.0, 0.2), s(2.0, 0.2)], 2.0)
        },
        3 => Patch {
            cutoff: 8.0,
            sweep: 8.0,
            ..struck(
                [
                    osc(Triangle, 1.0, -12.0, 0.45),
                    osc(Triangle, 1.0, 12.0, 0.45),
                    s(2.0, 0.15),
                ],
                2.0,
            )
        },
        4 => struck([s(1.0, 0.8), s(2.0, 0.15), t(1.0, 0.2)], 3.0),
        5 => struck([s(1.0, 0.7), s(4.0, 0.2), s(2.0, 0.1)], 2.5),
        6 => plucked(0.996, 0.0),
        7 => Patch {
            cutoff: 5.0,
            sweep: 12.0,
            resonance: 0.3,
            ..struck([p(0.2, 0.0, 0.6), NONE, NONE], 0.9)
        },
        // Chromatic percussion.
        8 => struck([s(1.0, 0.7), s(4.0, 0.2), NONE], 1.2),
        9 => struck([s(1.0, 0.55), s(2.76, 0.3), s(5.4, 0.15)], 1.5),
        10 => struck([s(1.0, 0.7), s(3.0, 0.25), NONE], 1.0),
        11 => Patch {
            vibrato: 0.08,
            ..struck([s(1.0, 0.8), s(4.0, 0.15), NONE], 3.0)
        },
        12 => struck([s(1.0, 0.8), s(4.0, 0.25), NONE], 0.5),
        13 => struck([s(1.0, 0.7), s(3.0, 0.3), NONE], 0.3),
        14 => struck([s(1.0, 0.55), s(2.76, 0.3), s(5.4, 0.15)], 4.0),
        15 => plucked(0.997, 0.0),
        // Organs.
        16 => held([s(1.0, 0.5), s(2.0, 0.35), s(3.0, 0.25)], 0.005, 0.0),
        17 => Patch {
            decay: 0.6,
            sustain: 0.6,
            ..held([s(1.0, 0.5), s(2.0, 0.3), s(4.0, 0.3)], 0.003, 0.0)
        },
        18 => Patch {
            vibrato: 0.1,
            ..held([s(1.0, 0.5), s(2.0, 0.4), w(0.0, 0.15)], 0.005, 0.0)
        },
        19 => Patch {
            release: 0.6,
            ..held([s(1.0, 0.5), s(2.0, 0.4), s(4.0, 0.3)], 0.05, 0.0)
        },
        20 => held([p(0.5, 0.0, 0.35), s(2.0, 0.2), NONE], 0.05, 4.0),
        21 | 23 => Patch {
            vibrato: 0.05,
            ..held(
                [
                    p(0.3, 0.0, 0.3),
                    p(0.3, if program == 21 { 10.0 } else { 15.0 }, 0.3),
                    NONE,
                ],
                0.03,
                5.0,
            )
        },
        22 => Patch {
            vibrato: 0.15,
            breath: 0.05,
            ..held([p(0.4, 0.0, 0.45), NONE, NONE], 0.03, 4.0)
        },
        // Guitars.
        24 => plucked(0.996, 6.0),
        25 => plucked(0.998, 0.0),
        26 => plucked(0.995, 4.0),
        27 => plucked(0.998, 8.0),
        28 => Patch {
            decay: 0.5,
            ..plucked(0.97, 5.0)
        },
        29 => Patch {
            decay: 2.0,
            sustain: 0.7,
            ..held(
                [w(0.0, 0.4), w(8.0, 0.4), osc(Pulse(0.5), 0.5, 0.0, 0.2)],
                0.005,
                8.0,
            )
        },
        30 => Patch {
            decay: 2.0,
            sustain: 0.7,
            ..held(
                [
                    w(0.0, 0.4),
                    osc(Saw, 1.5, 0.0, 0.3),
                    osc(Saw, 2.0, 0.0, 0.2),
                ],
                0.005,
                10.0,
            )
        },
        31 => struck([s(2.0, 0.6), s(4.0, 0.2), NONE], 1.5),
        // Basses.
        32 => plucked(0.994, 3.0),
        33 => plucked(0.996, 4.0),
        34 => plucked(0.997, 0.0),
        35 => Patch {
            decay: 2.0,
            sustain: 0.3,
            ..held([t(1.0, 0.7), s(2.0, 0.2), NONE], 0.01, 4.0)
        },
        36 | 37 => plucked(0.995, 0.0),
        38 => Patch {
            decay: 0.4,
            sustain: 0.3,
            sweep: 8.0,
            resonance: 0.5,
            ..held([w(0.0, 0.6), NONE, NONE], 0.003, 2.0)
        },
        39 => Patch {
            decay: 0.5,
            sustain: 0.3,
            sweep: 6.0,
            resonance: 0.4,
            ..held([p(0.5, 0.0, 0.5), w(7.0, 0.3), NONE], 0.003, 3.0)
        },
        // Strings.
        40..=44 => Patch {
            vibrato: if program == 44 { 0.3 } else { 0.2 },
            breath: 0.02,
            release: 0.3,
            ..held(
                [w(0.0, 0.5), w(6.0, 0.3), NONE],
                0.08,
                6.0 - f32::from(program.min(43) - 40),
            )
        },
        45 => plucked(0.99, 4.0),
        46 => plucked(0.998, 5.0),
        47 => Patch {
            breath: 0.1,
            ..struck([s(1.0, 0.7), s(1.5, 0.3), s(2.0, 0.2)], 1.5)
        },
        // Ensembles.
        48 | 49 => Patch {
            vibrato: 0.1,
            release: 0.5,
            ..held(
                [w(0.0, 0.35), w(9.0, 0.35), w(-9.0, 0.35)],
                if program == 48 { 0.15 } else { 0.3 },
                5.0,
            )
        },
        50 => Patch {
            sweep: 4.0,
            release: 0.5,
            ..held([w(0.0, 0.35), w(12.0, 0.35), w(-12.0, 0.35)], 0.2, 3.0)
        },
        51 => Patch {
            release: 0.5,
            ..held([p(0.4, 0.0, 0.4), p(0.4, 10.0, 0.4), NONE], 0.2, 3.0)
        },
        52 => Patch {
            resonance: 0.6,
            vibrato: 0.15,
            breath: 0.03,
            release: 0.4,
            ..held([w(0.0, 0.3), w(7.0, 0.3), NONE], 0.2, 3.0)
        },
        53 => Patch {
            vibrato: 0.15,
            release: 0.4,
            ..held([t(1.0, 0.5), s(2.0, 0.1), NONE], 0.15, 2.5)
        },
        54 => held([p(0.3, 0.0, 0.3), t(1.0, 0.4), NONE], 0.1, 3.0),
        55 => Patch {
            cutoff: 10.0,
            ..struck(
                [
                    w(0.0, 0.4),
                    osc(Saw, 2.0, 0.0, 0.3),
                    osc(Saw, 1.5, 0.0, 0.3),
                ],
                0.4,
            )
        },
        // Brass.
        56..=58 => Patch {
            decay: 0.3,
            sustain: 0.8,
            sweep: 8.0,
            vibrato: 0.1,
            ..held(
                [w(0.0, 0.6), NONE, NONE],
                0.03,
                3.0 - 0.5 * f32::from(program - 56),
            )
        },
        59 => Patch {
            resonance: 0.5,
            ..held([p(0.2, 0.0, 0.4), NONE, NONE], 0.03, 5.0)
        },
        60 => held([w(0.0, 0.5), NONE, NONE], 0.06, 1.8),
        61 => Patch {
            sweep: 6.0,
            decay: 0.3,
            sustain: 0.8,
            ..held([w(0.0, 0.4), w(8.0, 0.4), NONE], 0.04, 3.0)
        },
        62 | 63 => Patch {
            sweep: 10.0,
            decay: 0.4,
            sustain: 0.7,
            resonance: 0.4,
            ..held(
                [
                    w(0.0, 0.4),
                    if program == 62 {
                        w(10.0, 0.4)
                    } else {
                        p(0.5, 5.0, 0.3)
                    },
                    NONE,
                ],
                0.03,
                2.0,
            )
        },
        // Reeds.
        64..=67 => Patch {
            sweep: 3.0,
            vibrato: 0.12,
            breath: 0.04,
            ..held([w(0.0, 0.4), p(0.4, 0.0, 0.3), NONE], 0.03, 3.5)
        },
        68 => Patch {
            resonance: 0.5,
            vibrato: 0.1,
            ..held([p(0.3, 0.0, 0.5), NONE, NONE], 0.03, 6.0)
        },
        69 => Patch {
            vibrato: 0.1,
            ..held([p(0.35, 0.0, 0.5), NONE, NONE], 0.04, 5.0)
        },
        70 => held([p(0.3, 0.0, 0.5), NONE, NONE], 0.04, 4.0),
        71 => Patch {
            vibrato: 0.05,
            ..held([p(0.5, 0.0, 0.5), NONE, NONE], 0.03, 4.0)
        },
        // Pipes.
        72..=79 => {
            let breath = match program {
                76 => 0.3,
                78 => 0.02,
                75 | 77 => 0.15,
                _ => 0.08,
            };
            Patch {
                vibrato: 0.1,
                breath,
                release: 0.2,
                ..held(
                    [
                        s(1.0, 0.6),
                        if program == 79 {
                            t(1.0, 0.1)
                        } else {
                            s(2.0, 0.1)
                        },
                        NONE,
                    ],
                    0.05,
                    0.0,
                )
            }
        }
        // Synth leads.
        80 => held([p(0.5, 0.0, 0.5), NONE, NONE], 0.005, 8.0),
        81 => held([w(0.0, 0.5), NONE, NONE], 0.005, 8.0),
        82 => Patch {
            breath: 0.1,
            ..held([s(1.0, 0.5), t(2.0, 0.2), NONE], 0.02, 0.0)
        },
        83 => Patch {
            decay: 0.2,
            sustain: 0.7,
            breath: 0.1,
            ..held([p(0.5, 0.0, 0.4), NONE, NONE], 0.005, 6.0)
        },
        84 => held([w(0.0, 0.4), w(10.0, 0.4), NONE], 0.005, 10.0),
        85 => Patch {
            resonance: 0.6,
            vibrato: 0.15,
            ..held([w(0.0, 0.5), NONE, NONE], 0.03, 3.0)
        },
        86 => held([w(0.0, 0.4), osc(Saw, 1.5, 0.0, 0.35), NONE], 0.005, 8.0),
        87 => held(
            [w(0.0, 0.4), osc(Pulse(0.5), 0.5, 0.0, 0.4), NONE],
            0.005,
            6.0,
        ),
        // Synth pads.
        88 => Patch {
            release: 1.0,
            ..held([s(1.0, 0.5), s(2.0, 0.25), s(5.4, 0.08)], 0.3, 0.0)
        },
        89 => Patch {
            release: 1.0,
            ..held([w(0.0, 0.35), w(8.0, 0.35), NONE], 0.4, 2.0)
        },
        90 => Patch {
            sweep: 3.0,
            release: 0.6,
            ..held([w(0.0, 0.35), w(10.0, 0.35), NONE], 0.02, 4.0)
        },
        91 => Patch {
            resonance: 0.6,
            release: 1.0,
            ..held([w(0.0, 0.3), w(7.0, 0.3), NONE], 0.4, 2.5)
        },
        92 => Patch {
            release: 0.8,
            breath: 0.03,
            ..held([w(0.0, 0.5), NONE, NONE], 0.5, 3.0)
        },
        93 => Patch {
            release: 1.0,
            ..held([s(1.0, 0.4), s(3.5, 0.2), p(0.3, 0.0, 0.2)], 0.3, 0.0)
        },
        94 => Patch {
            release: 1.2,
            ..held(
                [t(1.0, 0.4), osc(Triangle, 1.0, 9.0, 0.4), s(2.0, 0.15)],
                0.5,
                0.0,
            )
        },
        95 => Patch {
            sweep: 10.0,
            release: 1.0,
            ..held([w(0.0, 0.35), w(9.0, 0.35), NONE], 0.8, 1.0)
        },
        // Synth effects.
        96 => Patch {
            breath: 0.2,
            ..struck([s(1.0, 0.4), s(2.76, 0.2), NONE], 1.5)
        },
        97 => Patch {
            release: 1.0,
            ..held([w(0.0, 0.3), w(9.0, 0.3), s(2.0, 0.2)], 0.3, 3.0)
        },
        98 => struck([s(1.0, 0.5), s(2.76, 0.3), s(5.4, 0.2)], 2.0),
        99 => Patch {
            release: 1.0,
            ..held([t(1.0, 0.4), w(7.0, 0.25), s(4.0, 0.1)], 0.2, 4.0)
        },
        100 => Patch {
            release: 1.0,
            ..held([s(1.0, 0.4), s(4.0, 0.25), w(0.0, 0.15)], 0.05, 8.0)
        },
        101 => Patch {
            vibrato: 0.5,
            resonance: 0.6,
            release: 0.8,
            ..held([w(0.0, 0.4), w(15.0, 0.3), NONE], 0.6, 2.0)
        },
        102 => Patch {
            release: 1.5,
            ..held([t(1.0, 0.5), s(2.0, 0.2), NONE], 0.1, 0.0)
        },
        103 => Patch {
            vibrato: 1.0,
            resonance: 0.7,
            release: 0.8,
            ..held([w(0.0, 0.4), p(0.2, 5.0, 0.3), NONE], 0.1, 3.0)
        },
        // Ethnic.
        104 => plucked(0.997, 0.0),
        105 => plucked(0.99, 0.0),
        106 => plucked(0.993, 0.0),
        107 => plucked(0.996, 5.0),
        108 => struck([s(1.0, 0.7), s(5.4, 0.15), NONE], 0.8),
        109 => held([p(0.3, 0.0, 0.3), osc(Saw, 0.5, 0.0, 0.2), NONE], 0.02, 6.0),
        110 => Patch {
            vibrato: 0.2,
            breath: 0.02,
            ..held([w(0.0, 0.5), w(6.0, 0.3), NONE], 0.06, 6.0)
        },
        111 => Patch {
            resonance: 0.5,
            vibrato: 0.15,
            ..held([p(0.25, 0.0, 0.5), NONE, NONE], 0.03, 6.0)
        },
        // Percussive.
        112 => struck([s(1.0, 0.5), s(2.76, 0.3), s(5.4, 0.2)], 1.2),
        113 => struck([s(1.0, 0.6), s(2.2, 0.3), NONE], 0.5),
        114 => struck([s(1.0, 0.5), s(2.0, 0.3), s(3.0, 0.15)], 1.0),
        115 => struck([s(1.0, 0.7), t(2.0, 0.2), NONE], 0.08),
        116 => Patch {
            breath: 0.3,
            ..struck([s(1.0, 0.8), NONE, NONE], 0.5)
        },
        117 => Patch {
            breath: 0.1,
            ..struck([s(1.0, 0.8), NONE, NONE], 0.4)
        },
        118 => struck([s(1.0, 0.8), NONE, NONE], 0.3),
        119 => Patch {
            attack: 1.5,
            decay: 0.05,
            sustain: 0.0,
            breath: 1.0,
            ..BASE
        },
        // Sound effects.
        120 => Patch {
            decay: 0.1,
            sustain: 0.0,
            breath: 0.5,
            cutoff: 8.0,
            ..BASE
        },
        121 => Patch {
            breath: 0.5,
            attack: 0.05,
            cutoff: 6.0,
            ..BASE
        },
        122 => Patch {
            breath: 0.6,
            attack: 1.0,
            release: 2.0,
            cutoff: 2.0,
            ..BASE
        },
        123 => Patch {
            vibrato: 2.0,
            ..held([s(1.0, 0.5), s(2.0, 0.1), NONE], 0.01, 0.0)
        },
        124 => held(
            [p(0.5, 0.0, 0.3), osc(Pulse(0.5), 1.25, 0.0, 0.3), NONE],
            0.005,
            6.0,
        ),
        125 => Patch {
            breath: 0.6,
            vibrato: 3.0,
            ..held([w(0.0, 0.2), NONE, NONE], 0.2, 2.0)
        },
        126 => Patch {
            breath: 0.6,
            attack: 0.3,
            release: 0.8,
            cutoff: 8.0,
            ..BASE
        },
        _ => Patch {
            decay: 0.3,
            sustain: 0.0,
            breath: 1.0,
            cutoff: 3.0,
            ..BASE
        },
    }
}

/// A drum: a tone from `from` hertz toward `to` with this time constant in seconds, a second
/// tone at `partial` times its pitch (0 for none), filtered noise (band-pass, or high-pass),
/// metal (six square waves at `metal` hertz and the fixed ratios of a cluster), each with its
/// level and the seconds it takes to die to about a third; cut off after `length` seconds (0
/// for never); its noise in `bursts` a second for its first `burst_time` seconds (as a clap's
/// or a scraper's), steady after.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Drum {
    pub from: f32,
    pub to: f32,
    pub slide: f32,
    pub tone: f32,
    pub tone_decay: f32,
    pub partial: f32,
    pub noise: f32,
    pub noise_decay: f32,
    pub noise_cut: f32,
    pub band: bool,
    pub metal: f32,
    pub metal_decay: f32,
    pub metal_pitch: f32,
    pub length: f32,
    pub bursts: f32,
    pub burst_time: f32,
}

const DRUM: Drum = Drum {
    from: 200.0,
    to: 200.0,
    slide: 0.05,
    tone: 0.0,
    tone_decay: 0.1,
    partial: 0.0,
    noise: 0.0,
    noise_decay: 0.1,
    noise_cut: 5000.0,
    band: false,
    metal: 0.0,
    metal_decay: 0.1,
    metal_pitch: 300.0,
    length: 0.0,
    bursts: 0.0,
    burst_time: 0.0,
};

/// A tone that slides from `from` to `to` hertz and dies in `decay` seconds.
const fn tone(from: f32, to: f32, decay: f32) -> Drum {
    Drum {
        from,
        to,
        tone: 1.0,
        tone_decay: decay,
        ..DRUM
    }
}

/// Noise past `cut` hertz (band-pass when `band`), dying in `decay` seconds.
const fn noise(cut: f32, band: bool, decay: f32) -> Drum {
    Drum {
        noise: 1.0,
        noise_decay: decay,
        noise_cut: cut,
        band,
        ..DRUM
    }
}

/// Metal at `pitch`, dying in `decay` seconds, with a little noise.
const fn metal(pitch: f32, decay: f32) -> Drum {
    Drum {
        metal: 0.7,
        metal_decay: decay,
        metal_pitch: pitch,
        noise: 0.3,
        noise_decay: decay * 0.8,
        noise_cut: 6000.0,
        ..DRUM
    }
}

/// A tom: a tone sliding down from `from` hertz, with a touch of noise.
const fn tom(from: f32) -> Drum {
    Drum {
        slide: 0.1,
        noise: 0.1,
        noise_decay: 0.05,
        noise_cut: 800.0,
        band: true,
        ..tone(from, from * 0.72, 0.45)
    }
}

/// The drum of General MIDI's drum key `key` (35 to 81), if it is one.
pub(crate) fn drum(key: u8) -> Option<Drum> {
    Some(match key {
        35 => Drum {
            slide: 0.04,
            noise: 0.05,
            noise_decay: 0.02,
            noise_cut: 1000.0,
            band: true,
            ..tone(120.0, 45.0, 0.35)
        },
        36 => Drum {
            slide: 0.03,
            noise: 0.08,
            noise_decay: 0.01,
            noise_cut: 3000.0,
            ..tone(150.0, 50.0, 0.3)
        },
        37 => Drum {
            tone: 0.5,
            noise: 0.4,
            noise_decay: 0.015,
            noise_cut: 3000.0,
            band: true,
            ..tone(1700.0, 1700.0, 0.02)
        },
        38 => Drum {
            tone: 0.5,
            slide: 0.02,
            noise: 0.8,
            noise_decay: 0.18,
            noise_cut: 1800.0,
            ..tone(220.0, 180.0, 0.1)
        },
        39 => Drum {
            bursts: 90.0,
            burst_time: 0.03,
            ..noise(1200.0, true, 0.12)
        },
        40 => Drum {
            tone: 0.6,
            noise: 0.8,
            noise_decay: 0.15,
            noise_cut: 2500.0,
            ..tone(260.0, 200.0, 0.08)
        },
        41 => tom(110.0),
        42 => metal(330.0, 0.05),
        43 => tom(130.0),
        44 => metal(330.0, 0.08),
        45 => tom(150.0),
        46 => metal(330.0, 0.4),
        47 => tom(175.0),
        48 => tom(200.0),
        49 => Drum {
            metal: 0.6,
            noise: 0.5,
            noise_cut: 4000.0,
            ..metal(300.0, 1.5)
        },
        50 => tom(230.0),
        51 => Drum {
            metal: 0.5,
            noise: 0.2,
            ..metal(400.0, 1.2)
        },
        52 => Drum {
            noise: 0.5,
            noise_cut: 3000.0,
            ..metal(250.0, 1.0)
        },
        53 => Drum {
            tone: 0.4,
            from: 2200.0,
            to: 2200.0,
            tone_decay: 0.8,
            metal: 0.4,
            ..metal(450.0, 0.8)
        },
        54 => Drum {
            metal: 0.4,
            noise: 0.4,
            noise_decay: 0.15,
            noise_cut: 8000.0,
            ..metal(700.0, 0.2)
        },
        55 => Drum {
            metal: 0.6,
            noise: 0.4,
            ..metal(350.0, 0.6)
        },
        56 => Drum {
            tone: 0.6,
            partial: 1.48,
            ..tone(560.0, 560.0, 0.25)
        },
        57 => Drum {
            metal: 0.6,
            noise: 0.5,
            noise_cut: 4000.0,
            ..metal(320.0, 1.5)
        },
        58 => Drum {
            noise: 0.6,
            bursts: 30.0,
            burst_time: 0.8,
            ..noise(3000.0, true, 0.8)
        },
        59 => Drum {
            metal: 0.5,
            noise: 0.2,
            ..metal(380.0, 1.2)
        },
        60 => Drum {
            slide: 0.02,
            ..tone(400.0, 350.0, 0.12)
        },
        61 => Drum {
            slide: 0.02,
            ..tone(300.0, 260.0, 0.15)
        },
        62 => tone(340.0, 300.0, 0.06),
        63 => tone(330.0, 300.0, 0.25),
        64 => tone(220.0, 200.0, 0.3),
        65 => Drum {
            partial: 1.5,
            noise: 0.2,
            noise_cut: 3000.0,
            band: true,
            ..tone(600.0, 520.0, 0.25)
        },
        66 => Drum {
            partial: 1.5,
            noise: 0.2,
            noise_cut: 2500.0,
            band: true,
            ..tone(450.0, 400.0, 0.3)
        },
        67 => Drum {
            partial: 2.2,
            ..tone(900.0, 900.0, 0.3)
        },
        68 => Drum {
            partial: 2.2,
            ..tone(660.0, 660.0, 0.35)
        },
        69 => noise(6000.0, false, 0.08),
        70 => noise(7000.0, false, 0.05),
        71 => Drum {
            length: 0.12,
            ..tone(2500.0, 2500.0, 1.0)
        },
        72 => Drum {
            length: 0.45,
            ..tone(2300.0, 2300.0, 1.0)
        },
        73 => Drum {
            bursts: 40.0,
            burst_time: 0.12,
            length: 0.12,
            ..noise(3000.0, true, 1.0)
        },
        74 => Drum {
            bursts: 35.0,
            burst_time: 0.35,
            length: 0.35,
            ..noise(3000.0, true, 1.0)
        },
        75 => tone(2500.0, 2500.0, 0.05),
        76 => Drum {
            noise: 0.2,
            noise_decay: 0.01,
            ..tone(1800.0, 1800.0, 0.05)
        },
        77 => Drum {
            noise: 0.2,
            noise_decay: 0.01,
            ..tone(1300.0, 1300.0, 0.06)
        },
        78 => Drum {
            slide: 0.04,
            ..tone(500.0, 800.0, 0.12)
        },
        79 => Drum {
            slide: 0.1,
            ..tone(700.0, 350.0, 0.3)
        },
        80 => Drum {
            partial: 2.5,
            metal: 0.1,
            metal_decay: 0.05,
            metal_pitch: 900.0,
            ..tone(4000.0, 4000.0, 0.08)
        },
        81 => Drum {
            partial: 2.5,
            metal: 0.1,
            metal_decay: 0.6,
            metal_pitch: 900.0,
            ..tone(4000.0, 4000.0, 1.2)
        },
        _ => return None,
    })
}
