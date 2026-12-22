//! Pen scratches and a few notes, synthesized at startup so there are no files
//! to ship.

use crate::{
    game::Rng,
    table::{Sound, Table},
};
use bevy::{prelude::*, utils::HashMap};
use std::f32::consts::TAU;

const RATE: u32 = 22_050;
/// A pentatonic scale: any run of boxes sounds in tune.
const SCALE: [f32; 8] = [262.0, 294.0, 330.0, 392.0, 440.0, 523.0, 587.0, 659.0];

#[derive(Resource, Default)]
pub struct Sounds(HashMap<String, Handle<AudioSource>>);

pub fn play(
    mut commands: Commands,
    mut table: ResMut<Table>,
    mut sounds: ResMut<Sounds>,
    mut sources: ResMut<Assets<AudioSource>>,
) {
    if table.sounds.is_empty() {
        return;
    }
    let muted = table.muted;
    for sound in std::mem::take(&mut table.sounds) {
        if muted {
            continue;
        }
        let source = sounds
            .0
            .entry(format!("{sound:?}"))
            .or_insert_with(|| sources.add(synthesize(sound)))
            .clone();
        commands.spawn(AudioBundle {
            source,
            settings: PlaybackSettings::DESPAWN,
        });
    }
}

fn synthesize(sound: Sound) -> AudioSource {
    match sound {
        Sound::Click => wav(0.05, |t, _| tone(700.0, t, 60.0) * 0.15),
        Sound::Line => wav(0.17, |t, noise| noise * swell(t, 0.17) * 0.5),
        Sound::Boxes(streak) => {
            let note = SCALE[(streak - 1).min(SCALE.len() - 1)];
            wav(0.5, move |t, noise| {
                let back_and_forth = (t * TAU * 11.0).sin().abs();
                noise * swell(t, 0.42) * back_and_forth * 0.45 + tone(note, t, 9.0) * 0.22
            })
        }
        Sound::Tick => wav(0.04, |t, _| tone(1200.0, t, 90.0) * 0.2),
        Sound::Win => wav(1.1, |t, _| melody(&[392.0, 523.0, 659.0, 784.0], t)),
        Sound::Lose => wav(0.9, |t, _| melody(&[330.0, 294.0, 220.0], t)),
    }
}

/// A plucked note that fades at the given rate.
fn tone(pitch: f32, t: f32, fade: f32) -> f32 {
    let attack = (t * 400.0).min(1.0);
    let wave = (t * pitch * TAU).sin() + 0.3 * (t * pitch * 2.0 * TAU).sin();
    wave * attack * (-t * fade).exp()
}

fn melody(notes: &[f32], t: f32) -> f32 {
    let starts = notes.iter().enumerate().map(|(i, &n)| (n, i as f32 * 0.13));
    let playing = starts.filter(|(_, start)| t >= *start);
    playing
        .map(|(n, start)| tone(n, t - start, 5.0))
        .sum::<f32>()
        * 0.2
}

fn swell(t: f32, length: f32) -> f32 {
    (t / length * TAU / 2.0).sin().max(0.0)
}

/// Renders a sound given the time and the hiss of a pen on paper at that time.
fn wav(seconds: f32, sound: impl Fn(f32, f32) -> f32) -> AudioSource {
    let mut rng = Rng(1);
    let (mut low, mut lower) = (0.0, 0.0);
    let samples: Vec<u8> = (0..(seconds * RATE as f32) as u32)
        .flat_map(|i| {
            low += (rng.wobble() - low) * 0.55;
            lower += (low - lower) * 0.2;
            let sample = sound(i as f32 / RATE as f32, low - lower).clamp(-1.0, 1.0);
            ((sample * i16::MAX as f32) as i16).to_le_bytes()
        })
        .collect();
    let size = samples.len() as u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0"); // PCM, one channel
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data"); // 16 bits
    bytes.extend(size.to_le_bytes());
    bytes.extend(samples);
    AudioSource {
        bytes: bytes.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::{Decodable, Source};

    #[test]
    fn every_sound_can_be_decoded() {
        for sound in [
            Sound::Click,
            Sound::Line,
            Sound::Boxes(1),
            Sound::Boxes(30),
            Sound::Tick,
            Sound::Win,
            Sound::Lose,
        ] {
            let decoder = synthesize(sound).decoder();
            assert_eq!((decoder.channels(), decoder.sample_rate()), (1, RATE));
            assert!(decoder.map(i32::from).any(|s| s.abs() > 1000), "{sound:?}");
        }
    }
}
