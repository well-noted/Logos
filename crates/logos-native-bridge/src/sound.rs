//! The `sound` extension's player for a workspace that asks for sound (`workspace.sound`, the
//! app): the notes and sound files the engine gives it ([`SoundEvent`]), played through the
//! process's audio output with Logos's own synthesizer (`logos-sound`). The output opens the
//! first time a workspace asks; without one, or built without the `sound` feature, there is no
//! player and nothing sounds, as in NetLogo run headless.

use logos_engine_native::eval::SoundPlayer;

/// A player for one workspace's model, or `None` when the system has no audio output.
#[cfg(feature = "sound")]
pub fn player() -> Option<SoundPlayer> {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, OnceLock};
    use std::time::{Duration, SystemTime};

    use logos_engine_native::SoundEvent;
    use logos_sound::{Clip, Midi, Player};

    static OUTPUT: OnceLock<Option<Player>> = OnceLock::new();
    let sounds = OUTPUT
        .get_or_init(|| Player::start().ok())
        .as_ref()?
        .sounds();
    // Each file read once, again when it changes: a model may play the same file often.
    let mut clips: HashMap<PathBuf, (Option<SystemTime>, Arc<Clip>)> = HashMap::new();
    Some(Box::new(move |event| -> Option<Duration> {
        let midi = |delay, channel, message| {
            sounds.midi(delay, channel, message);
            None
        };
        match event {
            SoundEvent::NoteOn {
                delay,
                channel,
                note,
                velocity,
            } => midi(delay, channel, Midi::NoteOn { note, velocity }),
            SoundEvent::NoteOff {
                delay,
                channel,
                note,
            } => midi(delay, channel, Midi::NoteOff { note }),
            SoundEvent::Program { channel, program } => {
                midi(Duration::ZERO, channel, Midi::Program(program))
            }
            SoundEvent::AllNotesOff { channel } => midi(Duration::ZERO, channel, Midi::AllNotesOff),
            SoundEvent::File {
                path,
                delay,
                looped,
            } => {
                let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                let clip = match clips.get(&path) {
                    Some((when, clip)) if *when == modified && modified.is_some() => clip.clone(),
                    _ => {
                        let clip = Arc::new(logos_sound::read_clip(&path).ok()?);
                        clips.insert(path, (modified, clip.clone()));
                        clip
                    }
                };
                let length = clip.duration();
                sounds.play(clip, delay, looped);
                Some(length)
            }
            SoundEvent::StopLoops => {
                sounds.stop_loops();
                None
            }
        }
    }))
}

/// Built without the `sound` feature: no player.
#[cfg(not(feature = "sound"))]
pub fn player() -> Option<SoundPlayer> {
    None
}
