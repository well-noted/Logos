//! The synthesizer: 16 MIDI channels, each playing one of General MIDI's instruments
//! ([`crate::patches`]), channel 9 its drums; up to 48 notes at once, the oldest given up for a
//! new one past that.

use std::f32::consts::{PI, TAU};

use crate::Midi;
use crate::patches::{self, Drum, Patch, Wave};

/// How many notes sound at once, at most.
const VOICES: usize = 48;

/// The channel of the drums.
const DRUMS: u8 = 9;

/// How loud a note is, all told: General MIDI's default channel volume (100 of 127), and room
/// for several notes at once.
const LOUDNESS: f32 = 0.62 * 0.3;

/// A General MIDI synthesizer of Logos's own: give it MIDI messages ([`Synth::send`]) and take
/// its sound ([`Synth::render`]).
pub struct Synth {
    rate: f32,
    programs: [u8; 16],
    voices: Vec<Voice>,
    seed: u32,
}

impl Synth {
    /// A synthesizer making sound at `rate` samples a second, every channel's instrument the
    /// piano.
    pub fn new(rate: u32) -> Synth {
        Synth {
            rate: rate.max(1) as f32,
            programs: [0; 16],
            voices: Vec::new(),
            seed: 0x9E37_79B9,
        }
    }

    /// A MIDI message for channel `channel` (0 to 15).
    pub fn send(&mut self, channel: u8, message: Midi) {
        if channel > 15 {
            return;
        }
        match message {
            Midi::NoteOn { note, velocity: 0 } => self.release(channel, Some(note)),
            Midi::NoteOn { note, velocity } if note < 128 => self.press(channel, note, velocity),
            Midi::NoteOn { .. } => {}
            Midi::NoteOff { note } => self.release(channel, Some(note)),
            Midi::Program(program) => self.programs[usize::from(channel)] = program.min(127),
            Midi::AllNotesOff => self.release(channel, None),
        }
    }

    /// How many notes are sounding.
    pub fn sounding(&self) -> usize {
        self.voices.len()
    }

    /// The next `out.len()` samples of the synthesizer's sound, added to `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        let rate = self.rate;
        for voice in &mut self.voices {
            for sample in out.iter_mut() {
                *sample += voice.next(rate);
                if voice.done {
                    break;
                }
            }
        }
        self.voices.retain(|v| !v.done);
    }

    fn press(&mut self, channel: u8, note: u8, velocity: u8) {
        let loud = (f32::from(velocity.min(127)) / 127.0).powf(1.6) * LOUDNESS;
        self.seed = self
            .seed
            .wrapping_mul(747_796_405)
            .wrapping_add(2_891_336_453)
            | 1;
        let kind = if channel == DRUMS {
            match patches::drum(note) {
                Some(drum) => Kind::Drum {
                    drum,
                    phases: [0.0; 8],
                    metal: Filter::default(),
                },
                None => return,
            }
        } else {
            let patch = patches::patch(self.programs[usize::from(channel)]);
            let pitch = 440.0 * ((f32::from(note) - 69.0) / 12.0).exp2();
            if patch.pluck > 0.0 {
                let mut seed = self.seed;
                Kind::String {
                    line: string(self.rate, pitch, velocity, &mut seed),
                    at: 0,
                    last: 0.0,
                    patch,
                    pitch,
                }
            } else {
                Kind::Tone {
                    patch,
                    pitch,
                    phases: [0.0; 3],
                }
            }
        };
        // A key pressed again is released first, as MIDI has it.
        for v in &mut self.voices {
            if v.channel == channel && v.note == note && v.released.is_none() {
                v.release();
            }
        }
        if self.voices.len() >= VOICES {
            let quietest = self
                .voices
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.stealing().total_cmp(&b.stealing()))
                .map(|(i, _)| i);
            if let Some(i) = quietest {
                self.voices.remove(i);
            }
        }
        self.voices.push(Voice {
            channel,
            note,
            loud,
            time: 0.0,
            released: None,
            env: 0.0,
            kind,
            filter: Filter::default(),
            noise: self.seed,
            done: false,
        });
    }

    /// Releases `note` on `channel`, or every note on it.
    fn release(&mut self, channel: u8, note: Option<u8>) {
        for v in &mut self.voices {
            if v.channel == channel && note.is_none_or(|n| n == v.note) && v.released.is_none() {
                v.release();
            }
        }
    }
}

/// A plucked string's delay line for a note at `pitch` hertz: noise, darker the softer it is
/// plucked (the Karplus-Strong string).
fn string(rate: f32, pitch: f32, velocity: u8, seed: &mut u32) -> Vec<f32> {
    let len = ((rate / pitch - 0.5).round() as usize).max(2);
    let bright = 0.2 + 0.8 * f32::from(velocity.min(127)) / 127.0;
    let mut smooth = 0.0;
    let mut line: Vec<f32> = (0..len)
        .map(|_| {
            smooth += bright * (white(seed) - smooth);
            smooth
        })
        .collect();
    let mean = line.iter().sum::<f32>() / len as f32;
    for x in &mut line {
        *x -= mean;
    }
    line
}

/// White noise from -1 to 1.
fn white(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// A note sounding.
struct Voice {
    channel: u8,
    note: u8,
    /// Its loudness, from the velocity.
    loud: f32,
    /// Seconds since the key was pressed.
    time: f32,
    /// Seconds since it was released, and the envelope's level then.
    released: Option<(f32, f32)>,
    /// The envelope's level now.
    env: f32,
    kind: Kind,
    filter: Filter,
    noise: u32,
    done: bool,
}

enum Kind {
    Tone {
        patch: Patch,
        pitch: f32,
        phases: [f32; 3],
    },
    String {
        patch: Patch,
        pitch: f32,
        line: Vec<f32>,
        at: usize,
        last: f32,
    },
    Drum {
        drum: Drum,
        /// The tone's, the partial's and the metal's six oscillators' phases.
        phases: [f32; 8],
        metal: Filter,
    },
}

/// The frequencies of the metal's six square waves at a pitch of 300 hertz: the cluster of
/// a classic analog drum machine's cymbal.
const METAL: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

impl Voice {
    fn release(&mut self) {
        self.released = Some((0.0, self.env));
    }

    /// How readily it is given up for a new note: released notes first, the quietest first.
    fn stealing(&self) -> f32 {
        self.env + if self.released.is_some() { 0.0 } else { 1.0 }
    }

    /// Its next sample.
    fn next(&mut self, rate: f32) -> f32 {
        let dt = 1.0 / rate;
        let out = match &mut self.kind {
            Kind::Drum {
                drum,
                phases,
                metal,
            } => {
                let t = self.time;
                let mut out = 0.0;
                if drum.tone > 0.0 {
                    let f = drum.to + (drum.from - drum.to) * (-t / drum.slide).exp();
                    phases[0] = (phases[0] + f * dt).fract();
                    let mut tone = (TAU * phases[0]).sin();
                    if drum.partial > 0.0 {
                        phases[1] = (phases[1] + f * drum.partial * dt).fract();
                        tone += 0.6 * (TAU * phases[1]).sin();
                    }
                    out += drum.tone * tone * (-t / drum.tone_decay).exp();
                }
                if drum.noise > 0.0 {
                    let x = white(&mut self.noise);
                    let (_, band, high) = self.filter.run(x, drum.noise_cut, 1.0, rate);
                    let mut level = (-t / drum.noise_decay).exp();
                    if t < drum.burst_time {
                        level *= 1.0 - (t * drum.bursts).fract();
                    }
                    out += drum.noise * level * if drum.band { band } else { high };
                }
                if drum.metal > 0.0 {
                    let mut sum = 0.0;
                    for (i, f) in METAL.iter().enumerate() {
                        let p = &mut phases[2 + i];
                        *p = (*p + f * drum.metal_pitch / 300.0 * dt).fract();
                        sum += if *p < 0.5 { 1.0 } else { -1.0 };
                    }
                    let (_, _, high) = metal.run(sum / 6.0, 5000.0, 1.4, rate);
                    out += drum.metal * high * (-t / drum.metal_decay).exp();
                }
                let longest = drum.tone_decay.max(drum.noise_decay).max(drum.metal_decay);
                let mut level = 1.0;
                if drum.length > 0.0 && t > drum.length {
                    level = (1.0 - (t - drum.length) / 0.005).max(0.0);
                    self.done |= level == 0.0;
                }
                self.done |= t > 6.0 * longest;
                out * level * 1.6
            }
            Kind::Tone {
                patch,
                pitch,
                phases,
            } => {
                let (patch, pitch) = (*patch, *pitch);
                self.env = envelope(&patch, self.note, self.time, self.released);
                let vibrato = vibrato(&patch, self.time);
                let mut out = 0.0;
                for (o, phase) in patch.oscs.iter().zip(phases.iter_mut()) {
                    if o.level == 0.0 {
                        continue;
                    }
                    let f = pitch * o.ratio * (o.cents / 1200.0).exp2() * vibrato;
                    let step = (f * dt).min(0.5);
                    *phase += step;
                    if *phase >= 1.0 {
                        *phase -= 1.0;
                    }
                    out += o.level * wave(o.wave, *phase, step);
                }
                out += patch.breath * white(&mut self.noise);
                out = self.filter_tone(&patch, pitch, out, rate);
                out * self.env * patch.gain
            }
            Kind::String {
                patch,
                pitch,
                line,
                at,
                last,
            } => {
                let (patch, pitch) = (*patch, *pitch);
                self.env = envelope(&patch, self.note, self.time, self.released);
                let y = line[*at];
                let keep = if self.released.is_some() {
                    patch.pluck.min(0.9)
                } else {
                    patch.pluck
                };
                line[*at] = keep * 0.5 * (y + *last);
                *last = y;
                *at = (*at + 1) % line.len();
                let out = self.filter_tone(&patch, pitch, y, rate);
                out * self.env * patch.gain * 1.4
            }
        };
        self.time += dt;
        if let Some((since, _)) = &mut self.released {
            *since += dt;
        }
        if !matches!(self.kind, Kind::Drum { .. }) {
            let attacked = self.time > patch_of(&self.kind).attack;
            if self.env < 1e-4 && attacked && (self.released.is_some() || self.dies_away()) {
                self.done = true;
            }
        }
        out * self.loud
    }

    /// Whether the note dies away even while the key is held.
    fn dies_away(&self) -> bool {
        patch_of(&self.kind).sustain == 0.0
    }

    fn filter_tone(&mut self, patch: &Patch, pitch: f32, x: f32, rate: f32) -> f32 {
        if patch.cutoff == 0.0 {
            return x;
        }
        let cutoff = (pitch * (patch.cutoff + patch.sweep * self.env)).clamp(20.0, 0.45 * rate);
        let k = 2.0 - 2.0 * patch.resonance.clamp(0.0, 0.9);
        self.filter.run(x, cutoff, k, rate).0
    }
}

fn patch_of(kind: &Kind) -> &Patch {
    match kind {
        Kind::Tone { patch, .. } | Kind::String { patch, .. } => patch,
        Kind::Drum { .. } => unreachable!("a drum has no patch"),
    }
}

/// The envelope's level `time` seconds after the key was pressed, and since its release.
fn envelope(patch: &Patch, note: u8, time: f32, released: Option<(f32, f32)>) -> f32 {
    if let Some((since, from)) = released {
        return from * (-since * 5.0 / patch.release.max(0.005)).exp();
    }
    if time < patch.attack {
        return time / patch.attack;
    }
    let mut decay = patch.decay.max(0.005);
    if patch.keytrack {
        decay *= (-(f32::from(note) - 60.0) / 24.0).exp2();
    }
    let s = patch.sustain;
    s + (1.0 - s) * (-(time - patch.attack) * 3.0 / decay).exp()
}

/// The vibrato's factor on the pitch, which comes in over the first quarter second.
fn vibrato(patch: &Patch, time: f32) -> f32 {
    if patch.vibrato == 0.0 {
        return 1.0;
    }
    let onset = (time / 0.25).min(1.0);
    (patch.vibrato * onset * (TAU * 5.5 * time).sin() / 12.0).exp2()
}

/// A wave at `phase` (0 to 1), smoothed where it jumps (PolyBLEP) for a step of `step` a
/// sample, so high notes don't alias.
fn wave(wave: Wave, phase: f32, step: f32) -> f32 {
    match wave {
        Wave::Sine => (TAU * phase).sin(),
        Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
        Wave::Saw => 2.0 * phase - 1.0 - blep(phase, step),
        Wave::Pulse(width) => {
            let high = if phase < width { 1.0 } else { -1.0 };
            high + blep(phase, step) - blep((phase + 1.0 - width).fract(), step)
        }
    }
}

/// The correction at a wave's jump (a polynomial band-limited step).
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// A state-variable filter (the trapezoidal form, stable as its cutoff moves).
#[derive(Debug, Default, Clone, Copy)]
struct Filter {
    ic1: f32,
    ic2: f32,
}

impl Filter {
    /// One sample through the filter at `cutoff` hertz, damped by `k` (2 for none, less for
    /// resonance): its low-, band- and high-pass outputs.
    fn run(&mut self, x: f32, cutoff: f32, k: f32, rate: f32) -> (f32, f32, f32) {
        let g = (PI * (cutoff / rate).min(0.49)).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if self.ic1.abs() < 1e-20 {
            self.ic1 = 0.0;
        }
        if self.ic2.abs() < 1e-20 {
            self.ic2 = 0.0;
        }
        (v2, v1, x - k * v1 - v2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn render(synth: &mut Synth, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0; (seconds * RATE as f32) as usize];
        synth.render(&mut out);
        out
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    /// The pitch of a sound: the period at which it is most like itself (between 40 and
    /// 2000 hertz).
    fn pitch(samples: &[f32]) -> f32 {
        let s = &samples[..samples.len().min(8192)];
        let rate = RATE as usize;
        let (lag, _) = (rate / 2000..rate / 40)
            .map(|lag| {
                let c: f32 = s[..s.len() - lag]
                    .iter()
                    .zip(&s[lag..])
                    .map(|(a, b)| a * b)
                    .sum();
                (lag, c)
            })
            .fold((0, f32::MIN), |best, c| if c.1 > best.1 { c } else { best });
        RATE as f32 / lag as f32
    }

    #[test]
    fn every_instrument_and_drum_sounds_and_stays_in_range() {
        for program in 0..128u8 {
            let mut synth = Synth::new(RATE);
            synth.send(0, Midi::Program(program));
            synth.send(
                0,
                Midi::NoteOn {
                    note: 60,
                    velocity: 100,
                },
            );
            let held = render(&mut synth, 1.6);
            synth.send(0, Midi::NoteOff { note: 60 });
            let after = render(&mut synth, 0.1);
            assert!(peak(&held) > 0.01, "program {program} is silent");
            assert!(
                peak(&held) < 1.0 && peak(&after) < 1.0,
                "program {program} too loud"
            );
            assert!(held.iter().all(|s| s.is_finite()), "program {program}");
        }
        for key in 35..=81u8 {
            let mut synth = Synth::new(RATE);
            synth.send(
                9,
                Midi::NoteOn {
                    note: key,
                    velocity: 127,
                },
            );
            let out = render(&mut synth, 0.3);
            assert!(peak(&out) > 0.01, "drum {key} is silent");
            assert!(peak(&out) < 1.0, "drum {key} too loud");
        }
    }

    #[test]
    fn notes_have_their_pitch() {
        // An organ's lowest partial is the note's pitch: A above middle C is 440 hertz.
        let mut synth = Synth::new(RATE);
        synth.send(3, Midi::Program(16));
        synth.send(
            3,
            Midi::NoteOn {
                note: 69,
                velocity: 100,
            },
        );
        let out = render(&mut synth, 0.5);
        assert!(
            (pitch(&out[4800..]) - 440.0).abs() < 2.0,
            "{}",
            pitch(&out[4800..])
        );
        // A plucked string, an octave lower.
        let mut synth = Synth::new(RATE);
        synth.send(0, Midi::Program(25));
        synth.send(
            0,
            Midi::NoteOn {
                note: 57,
                velocity: 100,
            },
        );
        let out = render(&mut synth, 0.5);
        let f = pitch(&out[9600..]);
        assert!((f - 220.0).abs() < 3.0, "{f}");
    }

    #[test]
    fn notes_end_when_released_or_dying_away() {
        let mut synth = Synth::new(RATE);
        synth.send(0, Midi::Program(16));
        synth.send(
            0,
            Midi::NoteOn {
                note: 60,
                velocity: 100,
            },
        );
        render(&mut synth, 0.5);
        assert_eq!(synth.sounding(), 1);
        synth.send(0, Midi::NoteOff { note: 60 });
        render(&mut synth, 0.5);
        assert_eq!(synth.sounding(), 0);
        // A struck note dies away while held; a drum ends of itself.
        synth.send(1, Midi::Program(13));
        synth.send(
            1,
            Midi::NoteOn {
                note: 72,
                velocity: 100,
            },
        );
        synth.send(
            9,
            Midi::NoteOn {
                note: 42,
                velocity: 100,
            },
        );
        render(&mut synth, 3.0);
        assert_eq!(synth.sounding(), 0);
        // All notes off releases a channel's notes, and only its.
        synth.send(
            2,
            Midi::NoteOn {
                note: 60,
                velocity: 100,
            },
        );
        synth.send(
            2,
            Midi::NoteOn {
                note: 64,
                velocity: 100,
            },
        );
        synth.send(4, Midi::Program(16));
        synth.send(
            4,
            Midi::NoteOn {
                note: 67,
                velocity: 100,
            },
        );
        synth.send(2, Midi::AllNotesOff);
        render(&mut synth, 1.0);
        assert_eq!(synth.sounding(), 1);
        // A velocity of 0 releases the key.
        synth.send(
            4,
            Midi::NoteOn {
                note: 67,
                velocity: 0,
            },
        );
        render(&mut synth, 1.0);
        assert_eq!(synth.sounding(), 0);
    }

    #[test]
    fn at_most_48_notes_sound() {
        let mut synth = Synth::new(RATE);
        synth.send(0, Midi::Program(16));
        for note in 20..100 {
            synth.send(
                0,
                Midi::NoteOn {
                    note,
                    velocity: 100,
                },
            );
        }
        assert_eq!(synth.sounding(), VOICES);
        let out = render(&mut synth, 0.2);
        assert!(out.iter().all(|s| s.is_finite()));
    }
}
