//! Writes a demonstration of the synthesizer to a WAV file, to listen to: a phrase on one
//! instrument of each of General MIDI's 16 families, then two bars of drums. With `--output`,
//! it only says whether the system's audio output opens, and at what rate.
//!
//! `cargo run --release -p logos-sound --example demo -- demo.wav`

use logos_sound::{Midi, Player, Synth};

const RATE: u32 = 44_100;

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| "demo.wav".into());
    if arg == "--output" {
        match Player::start() {
            Ok(player) => println!("the audio output opens, at {} hertz", player.rate()),
            Err(e) => println!("no audio output: {e}"),
        }
        return;
    }
    let mut synth = Synth::new(RATE);
    let mut samples: Vec<f32> = Vec::new();
    let mut play = |synth: &mut Synth, seconds: f32| {
        let mut block = vec![0.0; (seconds * RATE as f32) as usize];
        synth.render(&mut block);
        samples.extend(block);
    };
    // The first instrument of each family: a rising phrase, held, then released.
    for family in 0..16u8 {
        let channel = family % 9;
        synth.send(channel, Midi::Program(family * 8));
        for note in [60u8, 64, 67, 72] {
            synth.send(
                channel,
                Midi::NoteOn {
                    note,
                    velocity: 100,
                },
            );
            play(&mut synth, 0.2);
            synth.send(channel, Midi::NoteOff { note });
        }
        play(&mut synth, 0.4);
    }
    // Two bars of drums: bass drum, snare, hi-hats, a crash at the start.
    synth.send(
        9,
        Midi::NoteOn {
            note: 49,
            velocity: 100,
        },
    );
    for step in 0..16 {
        if step % 4 == 0 {
            synth.send(
                9,
                Midi::NoteOn {
                    note: 36,
                    velocity: 120,
                },
            );
        }
        if step % 8 == 4 {
            synth.send(
                9,
                Midi::NoteOn {
                    note: 38,
                    velocity: 110,
                },
            );
        }
        synth.send(
            9,
            Midi::NoteOn {
                note: 42,
                velocity: 80,
            },
        );
        play(&mut synth, 0.125);
    }
    play(&mut synth, 1.0);
    std::fs::write(&arg, wav(&samples)).expect("the WAV file");
    println!(
        "wrote {arg}, {:.1} seconds",
        samples.len() as f32 / RATE as f32
    );
}

/// 16-bit mono WAV.
fn wav(samples: &[f32]) -> Vec<u8> {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}
