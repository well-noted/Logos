//! The system's audio output, and each workspace's sounds mixed into it: its synthesizer's
//! notes and the sound files it plays, each at its time.

use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::{Clip, Midi, Synth};

/// The system's default audio output, playing what each [`Sounds`] gives it; dropped, it
/// stops. [`Player::offline`] makes one without a device, whose sound is taken with
/// [`Player::render`].
pub struct Player {
    mixer: Arc<Mutex<Mixer>>,
    stop: Option<mpsc::Sender<()>>,
}

/// One workspace's sounds in a [`Player`]: a synthesizer of its own, and the sound files it
/// plays. Dropped, its sounds stop.
pub struct Sounds {
    mixer: Arc<Mutex<Mixer>>,
    id: u64,
}

impl Player {
    /// The system's default audio output, playing; an error when there is none or it can't
    /// be opened.
    pub fn start() -> Result<Player, String> {
        let mixer = Arc::new(Mutex::new(Mixer::new(48_000)));
        let shared = mixer.clone();
        let (ready, started) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        // The stream stays on a thread of its own, which some systems need, until the player
        // is dropped.
        std::thread::Builder::new()
            .name("logos-sound".into())
            .spawn(move || match open(shared) {
                Ok(stream) => {
                    let _ = ready.send(Ok(()));
                    let _ = stopped.recv();
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready.send(Err(e));
                }
            })
            .map_err(|e| e.to_string())?;
        match started.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(Player {
                mixer,
                stop: Some(stop),
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the audio output didn't start".into()),
        }
    }

    /// A player with no device, making sound at `rate` samples a second for
    /// [`Player::render`].
    pub fn offline(rate: u32) -> Player {
        Player {
            mixer: Arc::new(Mutex::new(Mixer::new(rate.max(1)))),
            stop: None,
        }
    }

    /// The samples a second it plays.
    pub fn rate(&self) -> u32 {
        lock(&self.mixer).rate
    }

    /// A workspace's sounds, playing through this player.
    pub fn sounds(&self) -> Sounds {
        let mut mixer = lock(&self.mixer);
        let id = mixer.next;
        mixer.next += 1;
        let synth = Synth::new(mixer.rate);
        mixer.synths.push((id, synth));
        Sounds {
            mixer: self.mixer.clone(),
            id,
        }
    }

    /// The next `frames` frames of the player's sound, left and right, as the device would
    /// play them; what was due by now is played from the first.
    pub fn render(&self, frames: usize) -> Vec<[f32; 2]> {
        let mut out = vec![[0.0; 2]; frames];
        lock(&self.mixer).fill(&mut out, Instant::now());
        out
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

impl Sounds {
    /// A MIDI message for the synthesizer's channel `channel`, `delay` from now.
    pub fn midi(&self, delay: Duration, channel: u8, message: Midi) {
        self.at(delay, Event::Midi(channel, message));
    }

    /// A sound played `delay` from now, once or over and over.
    pub fn play(&self, clip: Arc<Clip>, delay: Duration, looped: bool) {
        self.at(delay, Event::Clip(clip, looped));
    }

    /// Stops the sounds playing over and over.
    pub fn stop_loops(&self) {
        self.at(Duration::ZERO, Event::StopLoops);
    }

    fn at(&self, delay: Duration, event: Event) {
        let when = Instant::now() + delay;
        let mut mixer = lock(&self.mixer);
        let order = mixer.order;
        mixer.order += 1;
        mixer.pending.push(Pending {
            when,
            order,
            owner: self.id,
            event,
        });
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        let mut mixer = lock(&self.mixer);
        let id = self.id;
        mixer.synths.retain(|(owner, _)| *owner != id);
        mixer.clips.retain(|c| c.owner != id);
        mixer.pending.retain(|p| p.owner != id);
    }
}

/// The mixer, even when a thread holding it panicked.
fn lock(mixer: &Mutex<Mixer>) -> MutexGuard<'_, Mixer> {
    mixer.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the player plays.
struct Mixer {
    rate: u32,
    next: u64,
    order: u64,
    synths: Vec<(u64, Synth)>,
    clips: Vec<Playing>,
    pending: Vec<Pending>,
    mono: Vec<f32>,
}

/// A sound file playing: where in it, and how far each frame of the output moves.
struct Playing {
    owner: u64,
    clip: Arc<Clip>,
    at: f64,
    step: f64,
    looped: bool,
}

/// Something to play at a time, in the order given.
struct Pending {
    when: Instant,
    order: u64,
    owner: u64,
    event: Event,
}

enum Event {
    Midi(u8, Midi),
    Clip(Arc<Clip>, bool),
    StopLoops,
}

impl Mixer {
    fn new(rate: u32) -> Mixer {
        Mixer {
            rate,
            next: 0,
            order: 0,
            synths: Vec::new(),
            clips: Vec::new(),
            pending: Vec::new(),
            mono: Vec::new(),
        }
    }

    /// Fills `out` with the next frames, after what is due by `now`.
    fn fill(&mut self, out: &mut [[f32; 2]], now: Instant) {
        let mut due: Vec<Pending> = Vec::new();
        let mut i = 0;
        while i < self.pending.len() {
            if self.pending[i].when <= now {
                due.push(self.pending.swap_remove(i));
            } else {
                i += 1;
            }
        }
        due.sort_by_key(|p| (p.when, p.order));
        for p in due {
            match p.event {
                Event::Midi(channel, message) => {
                    if let Some((_, synth)) = self.synths.iter_mut().find(|(o, _)| *o == p.owner) {
                        synth.send(channel, message);
                    }
                }
                Event::Clip(clip, looped) => {
                    let step = f64::from(clip.rate) / f64::from(self.rate);
                    self.clips.push(Playing {
                        owner: p.owner,
                        clip,
                        at: 0.0,
                        step,
                        looped,
                    });
                }
                Event::StopLoops => self.clips.retain(|c| c.owner != p.owner || !c.looped),
            }
        }
        self.mono.clear();
        self.mono.resize(out.len(), 0.0);
        for (_, synth) in &mut self.synths {
            synth.render(&mut self.mono);
        }
        for (frame, m) in out.iter_mut().zip(&self.mono) {
            *frame = [*m, *m];
        }
        for playing in &mut self.clips {
            playing.mix(out);
        }
        self.clips
            .retain(|c| c.looped || (c.at as usize) < c.clip.frames.len());
    }
}

impl Playing {
    /// Adds the clip's next frames to `out`, between its samples where the rates differ.
    fn mix(&mut self, out: &mut [[f32; 2]]) {
        let frames = &self.clip.frames;
        let len = frames.len();
        if len == 0 {
            self.looped = false;
            return;
        }
        for frame in out {
            if self.at >= len as f64 {
                if !self.looped {
                    return;
                }
                self.at -= len as f64;
            }
            let i = self.at as usize;
            let frac = (self.at - i as f64) as f32;
            let next = if i + 1 < len {
                frames[i + 1]
            } else if self.looped {
                frames[0]
            } else {
                frames[i]
            };
            for c in 0..2 {
                frame[c] += frames[i][c] + (next[c] - frames[i][c]) * frac;
            }
            self.at += self.step;
        }
    }
}

/// Opens the default output device and plays the mixer through it.
fn open(mixer: Arc<Mutex<Mixer>>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("there is no audio output")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    lock(&mixer).rate = config.sample_rate;
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, config, mixer),
        cpal::SampleFormat::F64 => build::<f64>(&device, config, mixer),
        cpal::SampleFormat::I16 => build::<i16>(&device, config, mixer),
        cpal::SampleFormat::I32 => build::<i32>(&device, config, mixer),
        cpal::SampleFormat::U16 => build::<u16>(&device, config, mixer),
        cpal::SampleFormat::U8 => build::<u8>(&device, config, mixer),
        cpal::SampleFormat::I8 => build::<i8>(&device, config, mixer),
        other => return Err(format!("the audio output's samples are {other}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mixer: Arc<Mutex<Mixer>>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let channels = usize::from(config.channels).max(1);
    let mut frames: Vec<[f32; 2]> = Vec::new();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                frames.clear();
                frames.resize(data.len() / channels, [0.0; 2]);
                lock(&mixer).fill(&mut frames, Instant::now());
                for (out, frame) in data.chunks_mut(channels).zip(&frames) {
                    for (c, sample) in out.iter_mut().enumerate() {
                        let value = match (channels, c) {
                            (1, _) => 0.5 * (frame[0] + frame[1]),
                            (_, 0 | 1) => frame[c],
                            _ => 0.0,
                        };
                        *sample = T::from_sample(soften(value));
                    }
                }
            },
            // The stream's errors (the device gone, an underrun) leave it silent; there is no
            // one to tell from here.
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())
}

/// A sample kept within -1 and 1, passing unchanged below 0.8 and bending smoothly above.
fn soften(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        x
    } else {
        x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(frames: &[[f32; 2]]) -> f32 {
        frames
            .iter()
            .fold(0.0, |m, f| m.max(f[0].abs()).max(f[1].abs()))
    }

    #[test]
    fn notes_and_clips_play_at_their_time_and_stop() {
        let player = Player::offline(48_000);
        let sounds = player.sounds();
        sounds.midi(
            Duration::ZERO,
            0,
            Midi::NoteOn {
                note: 60,
                velocity: 100,
            },
        );
        assert!(peak(&player.render(4800)) > 0.01);
        sounds.midi(Duration::ZERO, 0, Midi::NoteOff { note: 60 });
        player.render(48_000);
        assert_eq!(peak(&player.render(480)), 0.0);
        // A note given for later isn't played yet.
        sounds.midi(
            Duration::from_secs(60),
            0,
            Midi::NoteOn {
                note: 60,
                velocity: 100,
            },
        );
        assert_eq!(peak(&player.render(4800)), 0.0);
        // A clip at half the player's rate takes twice its frames; a loop goes on until
        // stopped.
        let clip = Arc::new(Clip {
            rate: 24_000,
            frames: vec![[0.5, -0.5]; 100],
        });
        sounds.play(clip.clone(), Duration::ZERO, false);
        let out = player.render(400);
        assert_eq!(out[199], [0.5, -0.5]);
        assert_eq!(out[200], [0.0, 0.0]);
        sounds.play(clip, Duration::ZERO, true);
        assert!(peak(&player.render(1000)) > 0.4);
        sounds.stop_loops();
        assert_eq!(peak(&player.render(100)), 0.0);
        // A workspace's sounds end with it.
        sounds.midi(
            Duration::ZERO,
            0,
            Midi::NoteOn {
                note: 60,
                velocity: 100,
            },
        );
        drop(sounds);
        assert_eq!(peak(&player.render(100)), 0.0);
    }

    #[test]
    fn softened_samples_stay_within_one() {
        assert_eq!(soften(0.5), 0.5);
        assert!(soften(5.0) <= 1.0 && soften(-5.0) >= -1.0);
        assert!(soften(0.9) > 0.8 && soften(0.9) < 0.9);
    }
}
