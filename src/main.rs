use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use fundsp::prelude::*;

const BPM: f64 = 136.0;
const BEAT: f64 = 60.0 / BPM;
const SIXTEENTH: f64 = BEAT / 4.0;
const TAU: f64 = std::f64::consts::TAU;

fn midi_to_freq(note: i32) -> f64 {
    440.0 * 2.0_f64.powf((note - 69) as f64 / 12.0)
}

/// The iconic main riff - more accurate transcription
fn lead_synth() -> Box<dyn AudioUnit> {
    let pattern: [i32; 32] = [
        71, 71, 71, 71, 71, 71, 71, 71, // B B B B B B B B
        71, 69, 67, 66, 71, 69, 67, 66, // B A G F# B A G F#
        71, 71, 71, 71, 71, 71, 71, 71, // B B B B B B B B
        74, 74, 73, 71, 69, 67, 66, 64, // D D C# B A G F# E
    ];
    let pattern_len = pattern.len() as f64 * SIXTEENTH;

    let freq_fn = move |t: f64| {
        let idx = ((t % pattern_len) / SIXTEENTH) as usize % pattern.len();
        midi_to_freq(pattern[idx])
    };

    // Supersaw: 7 detuned oscillators for thick trance sound
    let detune = [0.94, 0.97, 0.99, 1.0, 1.01, 1.03, 1.06];
    let supersaw = lfo(move |t| {
        (
            freq_fn(t) * detune[0],
            freq_fn(t) * detune[1],
            freq_fn(t) * detune[2],
            freq_fn(t) * detune[3],
            freq_fn(t) * detune[4],
            freq_fn(t) * detune[5],
            freq_fn(t) * detune[6],
        )
    }) >> (saw() | saw() | saw() | saw() | saw() | saw() | saw())
        >> join::<U7>() * (1.0 / 7.0);

    Box::new(
        supersaw * 0.25
            >> lowpass_hz(3500.0, 0.5)
            >> (pass() * lfo(move |t: f64| 0.7 + 0.3 * (t * 0.25 * TAU).sin()))
            >> shape(Tanh(0.3)),
    )
}

/// Secondary arpeggio layer for thickness
fn arp_synth() -> Box<dyn AudioUnit> {
    let arp_notes: [i32; 16] = [
        59, 62, 66, 71, 59, 62, 66, 71, // B2 D3 F#3 B3 (Bm arp)
        57, 61, 64, 69, 57, 61, 64, 69, // A2 C#3 E3 A3 (A arp)
    ];
    let pattern_len = arp_notes.len() as f64 * SIXTEENTH;

    let freq_fn = move |t: f64| {
        let idx = ((t % pattern_len) / SIXTEENTH) as usize;
        midi_to_freq(arp_notes[idx])
    };

    let arp = lfo(move |t| (freq_fn(t), freq_fn(t) * 1.005)) >> (saw() | saw()) >> join::<U2>();

    Box::new(arp * 0.08 >> lowpass_hz(4000.0, 0.5))
}

/// Punchy 909-style kick
fn kick() -> Box<dyn AudioUnit> {
    let kick_signal = lfo(move |t: f64| {
        let beat_t = t % BEAT;
        let env = (-beat_t * 25.0).exp();
        let pitch_env = (-beat_t * 40.0).exp();
        let freq = 45.0 + 120.0 * pitch_env;
        (freq, env)
    }) >> (sine::<f64>() * pass());

    let click = lfo(move |t: f64| {
        let beat_t = t % BEAT;
        if beat_t < 0.003 { 0.5 } else { 0.0 }
    }) >> (noise() * pass());

    Box::new((kick_signal + click * 0.2) * 0.7 >> shape(Tanh(0.8)))
}

/// Clap on 2 and 4
fn clap() -> Box<dyn AudioUnit> {
    let clap_env = move |t: f64| {
        let bar_t = t % (BEAT * 4.0);
        let beat2 = bar_t - BEAT;
        let beat4 = bar_t - BEAT * 3.0;

        let env2 = if beat2 >= 0.0 && beat2 < 0.15 {
            (-beat2 * 20.0).exp()
        } else {
            0.0
        };
        let env4 = if beat4 >= 0.0 && beat4 < 0.15 {
            (-beat4 * 20.0).exp()
        } else {
            0.0
        };
        (env2 + env4) * 0.4
    };

    Box::new(noise() * lfo(clap_env) >> bandpass_hz(1200.0, 2.0) >> shape(Tanh(0.5)))
}

/// Open hihat on offbeats
fn hihat_open() -> Box<dyn AudioUnit> {
    let env = move |t: f64| {
        let eighth = BEAT / 2.0;
        let beat_pos = (t / eighth) as i32;
        let local_t = t % eighth;
        if beat_pos % 2 == 1 {
            (-local_t * 12.0).exp() * 0.25
        } else {
            0.0
        }
    };

    Box::new(noise() * lfo(env) >> highpass_hz(7000.0, 0.7))
}

/// Closed hihat on every 16th
fn hihat_closed() -> Box<dyn AudioUnit> {
    let env = move |t: f64| {
        let local_t = t % SIXTEENTH;
        (-local_t * 60.0).exp() * 0.15
    };

    Box::new(noise() * lfo(env) >> highpass_hz(9000.0, 0.5))
}

/// Deep sub bass
fn sub_bass() -> Box<dyn AudioUnit> {
    let pattern: [i32; 32] = [
        47, 47, 47, 47, 47, 47, 47, 47, 47, 45, 43, 42, 47, 45, 43, 42, 47, 47, 47, 47, 47, 47, 47,
        47, 50, 50, 49, 47, 45, 43, 42, 40,
    ];
    let pattern_len = pattern.len() as f64 * SIXTEENTH;

    let freq_fn = move |t: f64| {
        let idx = ((t % pattern_len) / SIXTEENTH) as usize;
        midi_to_freq(pattern[idx])
    };

    let env = move |t: f64| {
        let beat_t = t % BEAT;
        0.6 + 0.4 * (-beat_t * 8.0).exp()
    };

    // Sine bass with envelope
    let bass = (lfo(freq_fn) >> sine::<f64>()) * lfo(env) * 0.35;

    Box::new(bass >> lowpass_hz(150.0, 0.7))
}

/// Pad for atmosphere
fn pad() -> Box<dyn AudioUnit> {
    let chord = [47, 50, 54, 59, 62, 66]; // Bm spread voicing

    let pad = lfo(move |t: f64| {
        let d = 1.0 + 0.002 * (t * 0.1).sin();
        (
            midi_to_freq(chord[0]) * d,
            midi_to_freq(chord[1]) * d,
            midi_to_freq(chord[2]) * d,
            midi_to_freq(chord[3]) * d,
            midi_to_freq(chord[4]) * d,
            midi_to_freq(chord[5]) * d,
        )
    }) >> (saw() | saw() | saw() | saw() | saw() | saw())
        >> join::<U6>() * (1.0 / 6.0);

    Box::new(pad * 0.06 >> lowpass_hz(800.0, 0.3) >> chorus(0, 0.02, 0.005, 0.5))
}

/// Build-up riser effect
fn riser() -> Box<dyn AudioUnit> {
    let cycle = BEAT * 32.0;
    let rise_time = BEAT * 8.0;

    let env = move |t: f64| {
        let pos = t % cycle;
        let rise_start = cycle - rise_time;
        if pos > rise_start {
            let rise_t = (pos - rise_start) / rise_time;
            rise_t.powi(2) * 0.3
        } else {
            0.0
        }
    };

    // Riser with increasing pitch
    let pitch = move |t: f64| {
        let pos = t % cycle;
        let rise_start = cycle - rise_time;
        if pos > rise_start {
            let rise_t = (pos - rise_start) / rise_time;
            200.0 + 2000.0 * rise_t
        } else {
            200.0
        }
    };

    Box::new(
        (noise() * lfo(env) + (lfo(pitch) >> saw()) * lfo(env) * 0.3) >> bandpass_hz(2000.0, 1.0),
    )
}

struct Mixer {
    tracks: Vec<Box<dyn AudioUnit>>,
}

impl Mixer {
    fn new() -> Self {
        Self {
            tracks: vec![
                lead_synth(),
                arp_synth(),
                kick(),
                clap(),
                hihat_open(),
                hihat_closed(),
                sub_bass(),
                pad(),
                riser(),
            ],
        }
    }

    fn set_sample_rate(&mut self, rate: f64) {
        for track in &mut self.tracks {
            track.set_sample_rate(rate);
        }
    }

    fn get_sample(&mut self) -> f32 {
        let mut sum = 0.0;
        for track in &mut self.tracks {
            sum += track.get_mono();
        }
        (sum * 1.2).tanh() * 0.9
    }
}

fn main() {
    println!("▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓");
    println!("▓  DARUDE - SANDSTORM (136 BPM)  ▓");
    println!("▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓");
    println!();
    println!("Press Ctrl+C to stop");

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .expect("No output device available");

    let config = device.default_output_config().unwrap();
    let sample_rate = config.sample_rate().0 as f64;

    let mut mixer = Mixer::new();
    mixer.set_sample_rate(sample_rate);

    let mixer = Arc::new(std::sync::Mutex::new(mixer));

    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let mixer = Arc::clone(&mixer);
            device
                .build_output_stream(
                    &config.into(),
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        let mut guard = mixer.lock().unwrap();
                        for sample in data.chunks_mut(2) {
                            let out = guard.get_sample();
                            sample[0] = out;
                            sample[1] = out;
                        }
                    },
                    |err| eprintln!("Stream error: {err}"),
                    None,
                )
                .unwrap()
        }
        format => panic!("Unsupported sample format: {format:?}"),
    };

    stream.play().unwrap();

    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
