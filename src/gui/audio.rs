//! Procedural 8-bit chiptune WAV sound effect & music synthesizer (zero external audio files).

use std::f32::consts::TAU;

use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};

use crate::domain::settings::GameSettings;
use crate::domain::types::WeaponId;

const SAMPLE_RATE: u32 = 22_050;

/// Encodes mono 16-bit PCM samples (`-1.0..=1.0`) into an in-memory RIFF WAV byte buffer.
#[must_use]
pub fn encode_wav_pcm16(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * 32_767.0) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

fn synth_sweep(f0: f32, f1: f32, duration: f32, amp: f32, noise_mix: f32) -> Vec<u8> {
    let count = ((SAMPLE_RATE as f32) * duration).max(1.0) as usize;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut lfsr = 0xACE1u32;

    for i in 0..count {
        let t = (i as f32) / (count as f32);
        let freq = f0 + (f1 - f0) * t;
        phase = (phase + freq / (SAMPLE_RATE as f32)) % 1.0;
        let sq = if phase < 0.5 { 1.0_f32 } else { -1.0_f32 };

        // 16-bit Galois LFSR for authentic NES noise channel grit.
        let bit = lfsr & 1;
        lfsr >>= 1;
        if bit != 0 {
            lfsr ^= 0xB400;
        }
        let noise = if (lfsr & 1) != 0 { 1.0_f32 } else { -1.0_f32 };

        let env = (1.0 - t).powf(1.4);
        let mixed = sq * (1.0 - noise_mix) + noise * noise_mix;
        samples.push(mixed * amp * env);
    }
    encode_wav_pcm16(&samples)
}

fn synth_arpeggio(notes_hz: &[f32], note_dur: f32, amp: f32) -> Vec<u8> {
    let per_note = ((SAMPLE_RATE as f32) * note_dur).max(1.0) as usize;
    let mut samples = Vec::with_capacity(per_note * notes_hz.len());

    for &hz in notes_hz {
        let mut phase = 0.0_f32;
        for i in 0..per_note {
            let t = (i as f32) / (per_note as f32);
            phase = (phase + hz / (SAMPLE_RATE as f32)) % 1.0;
            // 25% duty cycle NES pulse wave
            let pulse = if phase < 0.25 { 1.0_f32 } else { -1.0_f32 };
            let env = (1.0 - t * 0.7).max(0.0);
            samples.push(pulse * amp * env);
        }
    }
    encode_wav_pcm16(&samples)
}

/// Synthesizes a 4-bar minor-key 8-bit chiptune graveyard groove for seamless looping.
fn synth_music_loop() -> Vec<u8> {
    // 16 eighth-note steps at ~140 BPM (0.214s each)
    let bass_notes: [f32; 16] = [
        110.0, 110.0, 130.8, 110.0, 146.8, 146.8, 130.8, 98.0, 87.3, 87.3, 110.0, 87.3, 98.0, 98.0,
        130.8, 123.5,
    ];
    let lead_notes: [f32; 16] = [
        440.0, 0.0, 523.3, 659.3, 587.3, 0.0, 523.3, 440.0, 349.2, 0.0, 440.0, 523.3, 392.0, 493.9,
        523.3, 392.0,
    ];
    let step_samples = ((SAMPLE_RATE as f32) * 0.214) as usize;
    let mut samples = Vec::with_capacity(step_samples * bass_notes.len());

    let mut bass_phase = 0.0_f32;
    let mut lead_phase = 0.0_f32;

    for step in 0..bass_notes.len() {
        let bf = bass_notes[step];
        let lf = lead_notes[step];
        for i in 0..step_samples {
            let t = (i as f32) / (step_samples as f32);
            bass_phase = (bass_phase + bf / (SAMPLE_RATE as f32)) % 1.0;
            // Warm triangle wave for NES bassline
            let tri = (bass_phase * TAU).sin().clamp(-0.85, 0.85);
            let bass_env = (1.0 - t * 0.55).max(0.2);

            let lead = if lf > 0.0 {
                lead_phase = (lead_phase + lf / (SAMPLE_RATE as f32)) % 1.0;
                let pulse = if lead_phase < 0.25 { 1.0_f32 } else { -1.0_f32 };
                pulse * (1.0 - t * 0.8).max(0.0) * 0.16
            } else {
                0.0
            };

            samples.push(tri * bass_env * 0.24 + lead);
        }
    }

    encode_wav_pcm16(&samples)
}

pub struct SoundBank {
    pub ui_blip: Option<Sound>,
    pub shoot_carbine: Option<Sound>,
    pub shoot_scatter: Option<Sound>,
    pub shoot_lance: Option<Sound>,
    pub shoot_volt: Option<Sound>,
    pub shoot_sawblade: Option<Sound>,
    pub zombie_kill: Option<Sound>,
    pub player_hurt: Option<Sound>,
    pub graze: Option<Sound>,
    pub powerup: Option<Sound>,
    pub challenge: Option<Sound>,
    pub boss_roar: Option<Sound>,
    pub music: Option<Sound>,
    music_started: bool,
}

impl SoundBank {
    pub async fn load() -> Self {
        Self {
            ui_blip: load_sound_from_bytes(&synth_arpeggio(&[660.0, 880.0], 0.045, 0.25))
                .await
                .ok(),
            shoot_carbine: load_sound_from_bytes(&synth_sweep(780.0, 260.0, 0.075, 0.20, 0.10))
                .await
                .ok(),
            shoot_scatter: load_sound_from_bytes(&synth_sweep(260.0, 75.0, 0.12, 0.26, 0.65))
                .await
                .ok(),
            shoot_lance: load_sound_from_bytes(&synth_sweep(520.0, 180.0, 0.13, 0.22, 0.35))
                .await
                .ok(),
            shoot_volt: load_sound_from_bytes(&synth_sweep(980.0, 1320.0, 0.09, 0.18, 0.12))
                .await
                .ok(),
            shoot_sawblade: load_sound_from_bytes(&synth_sweep(340.0, 620.0, 0.11, 0.22, 0.25))
                .await
                .ok(),
            zombie_kill: load_sound_from_bytes(&synth_sweep(220.0, 60.0, 0.11, 0.24, 0.55))
                .await
                .ok(),
            player_hurt: load_sound_from_bytes(&synth_sweep(190.0, 55.0, 0.26, 0.34, 0.45))
                .await
                .ok(),
            graze: load_sound_from_bytes(&synth_sweep(1380.0, 1820.0, 0.04, 0.16, 0.05))
                .await
                .ok(),
            powerup: load_sound_from_bytes(&synth_arpeggio(
                &[523.3, 659.3, 784.0, 1046.5],
                0.055,
                0.26,
            ))
            .await
            .ok(),
            challenge: load_sound_from_bytes(&synth_arpeggio(
                &[523.3, 659.3, 784.0, 1046.5, 1318.5],
                0.075,
                0.30,
            ))
            .await
            .ok(),
            boss_roar: load_sound_from_bytes(&synth_sweep(140.0, 48.0, 0.45, 0.36, 0.50))
                .await
                .ok(),
            music: load_sound_from_bytes(&synth_music_loop()).await.ok(),
            music_started: false,
        }
    }

    pub fn play_ui_blip(&self, settings: &GameSettings) {
        self.play_sfx(self.ui_blip.as_ref(), settings, 1.0);
    }

    pub fn play_weapon(&self, weapon: WeaponId, settings: &GameSettings) {
        let sound = match weapon {
            WeaponId::Carbine => self.shoot_carbine.as_ref(),
            WeaponId::Scattergun => self.shoot_scatter.as_ref(),
            WeaponId::CinderLance => self.shoot_lance.as_ref(),
            WeaponId::VoltCoil => self.shoot_volt.as_ref(),
            WeaponId::Sawblade => self.shoot_sawblade.as_ref(),
        };
        self.play_sfx(sound, settings, 0.65);
    }

    pub fn play_sfx(&self, sound: Option<&Sound>, settings: &GameSettings, scale: f32) {
        let vol = settings.effective_sfx_gain() * scale;
        if vol <= 0.001 {
            return;
        }
        if let Some(s) = sound {
            play_sound(
                s,
                PlaySoundParams {
                    looped: false,
                    volume: vol.clamp(0.0, 1.0),
                },
            );
        }
    }

    pub fn sync_music(&mut self, settings: &GameSettings) {
        let vol = settings.effective_music_gain();
        if let Some(ref music) = self.music {
            if vol <= 0.001 {
                if self.music_started {
                    stop_sound(music);
                    self.music_started = false;
                }
            } else if !self.music_started {
                play_sound(
                    music,
                    PlaySoundParams {
                        looped: true,
                        volume: vol.clamp(0.0, 1.0),
                    },
                );
                self.music_started = true;
            } else {
                set_sound_volume(music, vol.clamp(0.0, 1.0));
            }
        }
    }
}
