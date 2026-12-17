//! Procedural stereo 48 kHz soundtrack + tactile UI SFX synthesizer for `shiv-showcase`.
//! Writes `music.wav`, `sfx_click.wav`, `sfx_drop.wav`, `sfx_whoosh.wav`, and `sfx_chime.wav`
//! into `showcase/media/`. Zero external dependencies.

use std::f64::consts::TAU;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

const SAMPLE_RATE: u32 = 48_000;

fn write_wav_stereo(path: &Path, samples: &[(f64, f64)]) -> std::io::Result<()> {
    let num_samples = samples.len() as u32;
    let data_bytes = num_samples * 4;
    let riff_size = 36 + data_bytes;

    let file = File::create(path)?;
    let mut w = BufWriter::new(file);
    w.write_all(b"RIFF")?;
    w.write_all(&riff_size.to_le_bytes())?;
    w.write_all(b"WAVE")?;
    w.write_all(b"fmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?; // PCM
    w.write_all(&2u16.to_le_bytes())?; // Stereo
    w.write_all(&SAMPLE_RATE.to_le_bytes())?;
    w.write_all(&(SAMPLE_RATE * 4).to_le_bytes())?;
    w.write_all(&4u16.to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_bytes.to_le_bytes())?;

    for &(l, r) in samples {
        let il = (l.clamp(-0.98, 0.98) * 32767.0) as i16;
        let ir = (r.clamp(-0.98, 0.98) * 32767.0) as i16;
        w.write_all(&il.to_le_bytes())?;
        w.write_all(&ir.to_le_bytes())?;
    }
    w.flush()
}

fn soft_clip(x: f64) -> f64 {
    x.tanh()
}

fn midi_to_hz(midi: f64) -> f64 {
    440.0 * 2.0_f64.powf((midi - 69.0) / 12.0)
}

/// Deterministic white noise in [-1, 1] via xorshift64.
struct Rng(u64);
impl Rng {
    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 11) as f64 / ((1u64 << 53) as f64)) * 2.0 - 1.0
    }
}

fn synth_music(duration_s: f64) -> Vec<(f64, f64)> {
    let total = (duration_s * f64::from(SAMPLE_RATE)) as usize;
    let mut out = vec![(0.0_f64, 0.0_f64); total];
    let mut rng = Rng(0x5EED_C0DE_BEEF_1234);

    // 120 BPM = 0.5 s per beat, 2.0 s per 4/4 bar (total 14 bars = 28.0 s)
    // Progression in D Dorian / minor-9th with an uplifting lift on Bar 12-14.
    let chord_roots = [
        // Bars 0..3: D minor 9 (Cold open + Memory + Browse entry)
        (38.0, [50.0, 57.0, 60.0, 64.0]),
        (38.0, [50.0, 57.0, 60.0, 64.0]),
        (38.0, [50.0, 57.0, 60.0, 64.0]),
        // Bars 3..5: Bb maj7 (Reorder + Profiles)
        (34.0, [46.0, 53.0, 57.0, 60.0]),
        (34.0, [46.0, 53.0, 57.0, 62.0]),
        // Bars 5..7: G minor 9 (CompLock)
        (31.0, [43.0, 50.0, 53.0, 57.0]),
        (31.0, [43.0, 50.0, 55.0, 58.0]),
        // Bars 7..9: F maj7 -> A minor 7 (Themes)
        (29.0, [41.0, 48.0, 52.0, 57.0]),
        (33.0, [45.0, 52.0, 55.0, 60.0]),
        // Bars 9..11: D minor 9 -> C add9 (Details carousel)
        (38.0, [50.0, 57.0, 60.0, 64.0]),
        (36.0, [48.0, 55.0, 59.0, 62.0]),
        // Bars 11..14: Warm D major9 / sus2 resolve (Cross-platform -> Finale)
        (38.0, [50.0, 57.0, 62.0, 66.0]),
        (38.0, [50.0, 57.0, 64.0, 66.0]),
        (38.0, [50.0, 57.0, 62.0, 69.0]),
    ];

    let mut lp_bass = 0.0_f64;
    let mut lp_pad_l = 0.0_f64;
    let mut lp_pad_r = 0.0_f64;
    let mut hp_hat = 0.0_f64;
    let mut prev_noise = 0.0_f64;

    for (i, sample) in out.iter_mut().enumerate() {
        let t = i as f64 / f64::from(SAMPLE_RATE);
        let beat = t * 2.0; // 120 BPM
        let bar = ((beat / 4.0).floor() as usize).min(chord_roots.len() - 1);
        let beat_in_bar = beat % 4.0;
        let sub = beat % 1.0;
        let step16 = (beat * 4.0) % 1.0;
        let (root_midi, chord) = chord_roots[bar];

        // Overall arrangement energy curve
        let groove_on = if t >= 4.0 && t < 25.4 { 1.0 } else { 0.0 };
        let kick_on = if (t >= 4.0 && t < 16.2) || (t >= 19.8 && t < 25.4) {
            1.0
        } else {
            0.0
        };
        let arp_on = if t >= 4.0 && t < 25.6 { 1.0 } else { 0.0 };

        // 1. Warm stereo detuned analog pad (continuous bed across entire film)
        let mut pad_l = 0.0;
        let mut pad_r = 0.0;
        for (idx, &note) in chord.iter().enumerate() {
            let hz = midi_to_hz(note);
            let detune = 1.0 + 0.0022 * ((idx as f64) - 1.5);
            let s1 = (TAU * hz * detune * t).sin();
            let s2 = 0.45 * (TAU * hz * 1.0018 * t + 0.7).sin();
            let pan = 0.5 + 0.32 * (((idx as f64) - 1.5) / 1.5);
            pad_l += (s1 + s2) * (1.0 - pan * 0.4);
            pad_r += (s1 + s2) * (0.6 + pan * 0.4);
        }
        // Subtle filter movement peaking gently in CompLock / Finale
        let pad_cutoff = 0.035 + 0.03 * ((t / 28.0) * std::f64::consts::PI).sin();
        lp_pad_l += pad_cutoff * (pad_l * 0.14 - lp_pad_l);
        lp_pad_r += pad_cutoff * (pad_r * 0.14 - lp_pad_r);

        // 2. Pulsing analog sub/bassline (8th-note ducked groove after t=4.0s, sustained sub before)
        let bass_hz = midi_to_hz(root_midi);
        let bass_wave = (TAU * bass_hz * t).sin() + 0.35 * (TAU * bass_hz * 2.0 * t).sin();
        let duck = 1.0 - 0.55 * (-sub * 10.0).exp() * kick_on;
        let bass_env = if t < 1.6 {
            0.35
        } else if t < 4.0 {
            0.55
        } else if t >= 25.6 {
            0.45 * (1.0 - ((t - 25.6) / 3.0).clamp(0.0, 1.0))
        } else {
            0.85 * duck
        };
        lp_bass += 0.12 * (bass_wave * bass_env * 0.28 - lp_bass);

        // 3. Soft muted punchy kick on every beat (when active)
        let kick = if kick_on > 0.5 {
            let k_t = sub * 0.5;
            let k_freq = 44.0 + 95.0 * (-k_t * 36.0).exp();
            let k_env = (-k_t * 14.0).exp() * (k_t / 0.003).min(1.0);
            (TAU * k_freq * k_t).sin() * k_env * 0.42
        } else {
            0.0
        };

        // 4. Tactile minimal 16th-note pulse & soft closed hat
        let noise = rng.next_f64();
        hp_hat = 0.86 * (hp_hat + noise - prev_noise);
        prev_noise = noise;
        let step_idx = ((beat * 4.0).floor() as usize) % 4;
        let hat_amp = if groove_on > 0.5 && step_idx == 2 {
            0.07
        } else if groove_on > 0.5 {
            0.025
        } else {
            0.0
        };
        let hat = hp_hat * (-step16 * 22.0).exp() * hat_amp;

        // 5. Soft muted pluck arpeggio in stereo (enters in Act 3 Browse, opens gently)
        let arp = if arp_on > 0.5 {
            let note_idx = ((beat * 2.0).floor() as usize) % chord.len();
            let arp_t = (beat * 2.0) % 1.0 * 0.25;
            let a_hz = midi_to_hz(chord[note_idx] + 12.0);
            let env = (-arp_t * 11.0).exp() * (arp_t / 0.004).min(1.0);
            let tone = ((TAU * a_hz * t).sin() + 0.25 * (TAU * a_hz * 2.0 * t).sin()) * env * 0.11;
            let pan = if note_idx % 2 == 0 { 0.65 } else { 0.35 };
            (tone * (1.0 - pan), tone * pan)
        } else {
            (0.0, 0.0)
        };

        // Master intro & outro envelope (clean tail at 28.0..28.8s)
        let intro_env = (t / 0.08).min(1.0);
        let tail_env = if t > 26.8 {
            (1.0 - (t - 26.8) / 2.0).clamp(0.0, 1.0).powi(2)
        } else {
            1.0
        };
        let _ = beat_in_bar;

        let mix_l =
            soft_clip((lp_pad_l + lp_bass + kick + hat * 0.8 + arp.0) * intro_env * tail_env);
        let mix_r =
            soft_clip((lp_pad_r + lp_bass + kick + hat * 1.1 + arp.1) * intro_env * tail_env);
        *sample = (mix_l, mix_r);
    }
    out
}

fn synth_click() -> Vec<(f64, f64)> {
    let n = (0.09 * f64::from(SAMPLE_RATE)) as usize;
    let mut rng = Rng(0xC11C_B007);
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(SAMPLE_RATE);
            let env = (-t * 75.0).exp() * (t / 0.0008).min(1.0);
            let body = (TAU * (180.0 + 480.0 * (-t * 110.0).exp()) * t).sin();
            let snap = rng.next_f64() * (-t * 180.0).exp() * 0.35;
            let v = soft_clip((body * 0.65 + snap) * env * 0.8);
            (v, v * 0.96)
        })
        .collect()
}

fn synth_drop() -> Vec<(f64, f64)> {
    let n = (0.65 * f64::from(SAMPLE_RATE)) as usize;
    let mut rng = Rng(0xD809_F4A5);
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(SAMPLE_RATE);
            let env = (-t * 5.8).exp() * (t / 0.003).min(1.0);
            let freq = 40.0 + 90.0 * (-t * 24.0).exp();
            let sub = (TAU * freq * t).sin() + 0.25 * (TAU * freq * 2.0 * t).sin();
            let transient = rng.next_f64() * (-t * 95.0).exp() * 0.22;
            let v = soft_clip((sub * 0.78 + transient) * env * 0.9);
            (v, v)
        })
        .collect()
}

fn synth_whoosh() -> Vec<(f64, f64)> {
    let n = (0.48 * f64::from(SAMPLE_RATE)) as usize;
    let mut rng = Rng(0xAA00_5511);
    let mut lp_l = 0.0;
    let mut lp_r = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(SAMPLE_RATE);
            let bell = (std::f64::consts::PI * (t / 0.48)).sin().powf(1.5);
            let cutoff = 0.02 + 0.14 * bell;
            let n_l = rng.next_f64();
            let n_r = rng.next_f64();
            lp_l += cutoff * (n_l * 0.65 - lp_l);
            lp_r += cutoff * (n_r * 0.65 - lp_r);
            let sub_sweep = (TAU * (55.0 + 45.0 * bell) * t).sin() * 0.25;
            let l = soft_clip((lp_l + sub_sweep) * bell * 0.75);
            let r = soft_clip((lp_r + sub_sweep) * bell * 0.75);
            (l, r)
        })
        .collect()
}

fn synth_chime() -> Vec<(f64, f64)> {
    let n = (2.2 * f64::from(SAMPLE_RATE)) as usize;
    let freqs = [
        midi_to_hz(62.0),
        midi_to_hz(69.0),
        midi_to_hz(74.0),
        midi_to_hz(78.0),
    ];
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(SAMPLE_RATE);
            let mut l = 0.0;
            let mut r = 0.0;
            for (k, &hz) in freqs.iter().enumerate() {
                let onset = (t - (k as f64) * 0.035).max(0.0);
                let env = (-onset * 1.9).exp() * (onset / 0.008).min(1.0);
                let sig = ((TAU * hz * t).sin() + 0.22 * (TAU * hz * 2.0 * t).sin()) * env * 0.26;
                let pan = 0.35 + (k as f64) * 0.1;
                l += sig * (1.0 - pan * 0.4);
                r += sig * (0.6 + pan * 0.4);
            }
            (soft_clip(l), soft_clip(r))
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let media_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("media");
    std::fs::create_dir_all(&media_dir)?;

    write_wav_stereo(&media_dir.join("music.wav"), &synth_music(29.0))?;
    write_wav_stereo(&media_dir.join("sfx_click.wav"), &synth_click())?;
    write_wav_stereo(&media_dir.join("sfx_drop.wav"), &synth_drop())?;
    write_wav_stereo(&media_dir.join("sfx_whoosh.wav"), &synth_whoosh())?;
    write_wav_stereo(&media_dir.join("sfx_chime.wav"), &synth_chime())?;

    println!(
        "Generated stereo 48kHz audio assets in {}",
        media_dir.display()
    );
    Ok(())
}
