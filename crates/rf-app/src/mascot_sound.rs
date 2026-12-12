//! Offline bell sound system for the Doraemon mascot and UI clicks.
//!
//! Preloads `data/sounds/bell_ting.mp3` (or the bundled `assets/bell_ting.mp3`) via `rf_player`,
//! generates 4 pitch-shifted variations (`0.95`..=`1.15`), throttles concurrent voices to 3,
//! and falls back to synthesized 1200 Hz + 2400 Hz exponential-decay bell tones if no file
//! can be decoded. Never blocks the UI thread.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parking_lot::Mutex;
use rf_player::AudioSink;

const EMBEDDED_BELL_MP3: &[u8] = include_bytes!("../assets/bell_ting.mp3");
const SAMPLE_RATE: u32 = 44_100;
const CHANNELS: u16 = 2;
const MAX_VOICES: usize = 3;
const PITCH_RATES: [f32; 4] = [0.95, 1.01, 1.08, 1.15];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BellTrigger {
    Mascot,
    Toggle,
    UiClick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BellMode {
    #[default]
    EveryClick,
    MascotAndToggles,
}

static ENABLED: AtomicBool = AtomicBool::new(true);
static EVERY_CLICK: AtomicBool = AtomicBool::new(true);
static VOLUME_BITS: AtomicU32 = AtomicU32::new(0x3E99_999A); // 0.30f32
static PLAY_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn set_volume(vol: f32) {
    let clamped = vol.clamp(0.0, 1.0);
    VOLUME_BITS.store(clamped.to_bits(), Ordering::Relaxed);
}

pub fn volume() -> f32 {
    f32::from_bits(VOLUME_BITS.load(Ordering::Relaxed))
}

pub fn set_bell_mode(mode: BellMode) {
    EVERY_CLICK.store(matches!(mode, BellMode::EveryClick), Ordering::Relaxed);
}

/// Synthesizes a short bell chime (1200 Hz + 2400 Hz sine tones with exponential decay).
pub fn synthesize_bell(sample_rate: u32) -> Vec<f32> {
    let duration_secs = 0.22_f32;
    let frames = (sample_rate as f32 * duration_secs) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f32 / sample_rate as f32;
        let env = (-t * 18.0).exp() * (1.0 - (-t * 450.0).exp());
        let f1 = (2.0 * std::f32::consts::PI * 1200.0 * t).sin();
        let f2 = 0.45 * (2.0 * std::f32::consts::PI * 2400.0 * t).sin();
        let sample = ((f1 + f2) * env * 0.45).clamp(-1.0, 1.0);
        out.push(sample);
        out.push(sample);
    }
    out
}

/// Resamples interleaved stereo `f32` samples by `rate` (`0.95`..`1.15`).
pub fn pitch_shift_stereo(samples: &[f32], rate: f32) -> Vec<f32> {
    let in_frames = samples.len() / 2;
    if in_frames < 2 || rate <= 0.0 {
        return samples.to_vec();
    }
    let out_frames = ((in_frames as f32) / rate).ceil().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let pos = i as f32 * rate;
        let idx = (pos.floor() as usize).min(in_frames - 1);
        let next = (idx + 1).min(in_frames - 1);
        let frac = pos - idx as f32;
        for ch in 0..2 {
            let a = samples[idx * 2 + ch];
            let b = samples[next * 2 + ch];
            out.push(a + (b - a) * frac);
        }
    }
    out
}

/// Builds the 4 pitch-shifted variations from a base stereo PCM buffer.
pub fn build_variations(base: &[f32]) -> Vec<Arc<Vec<f32>>> {
    PITCH_RATES
        .iter()
        .map(|&r| Arc::new(pitch_shift_stereo(base, r)))
        .collect()
}

fn load_base_bell(rate: u32) -> Vec<f32> {
    if let Some(pcm) = try_decode_disk_or_embedded(rate) {
        if !pcm.is_empty() {
            return pcm;
        }
    }
    synthesize_bell(rate)
}

fn try_decode_disk_or_embedded(rate: u32) -> Option<Vec<f32>> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("data").join("sounds").join("bell_ting.mp3"));
            candidates.push(dir.join("data").join("sounds").join("bell_ting.wav"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("data").join("sounds").join("bell_ting.mp3"));
        candidates.push(cwd.join("assests").join("bell_ting.mp3"));
    }
    for path in candidates {
        if path.exists() {
            if let Some(pcm) = decode_file(&path, rate) {
                return Some(pcm);
            }
        }
    }
    let tmp = std::env::temp_dir().join("doremon_files_bell_ting.mp3");
    if std::fs::write(&tmp, EMBEDDED_BELL_MP3).is_ok() {
        let pcm = decode_file(&tmp, rate);
        let _ = std::fs::remove_file(&tmp);
        if pcm.is_some() {
            return pcm;
        }
    }
    None
}

fn decode_file(path: &PathBuf, rate: u32) -> Option<Vec<f32>> {
    let media = rf_player::open(path).ok()?;
    let dur = media.duration().clamp(0.05, 1.5);
    let frames = (dur * rate as f64) as usize;
    let raw = media.audio(0, frames, rate).ok()?;
    let ch = media.info().audio().map(|a| a.channels.max(1) as usize).unwrap_or(2);
    if ch == 2 {
        return Some(raw);
    }
    // Convert mono/multi-channel to interleaved stereo.
    let n = raw.len() / ch;
    let mut stereo = Vec::with_capacity(n * 2);
    for i in 0..n {
        let l = raw[i * ch];
        let r = if ch > 1 { raw[i * ch + 1] } else { l };
        stereo.push(l);
        stereo.push(r);
    }
    Some(stereo)
}

struct ActiveVoice {
    samples: Arc<Vec<f32>>,
    cursor: usize,
}

#[derive(Default)]
struct MixerQueue {
    voices: VecDeque<ActiveVoice>,
}

impl MixerQueue {
    fn push(&mut self, samples: Arc<Vec<f32>>) {
        while self.voices.len() >= MAX_VOICES {
            self.voices.pop_front();
        }
        self.voices.push_back(ActiveVoice { samples, cursor: 0 });
    }

    fn mix_into(&mut self, out: &mut [f32], vol: f32) -> bool {
        out.fill(0.0);
        if self.voices.is_empty() {
            return false;
        }
        for v in &mut self.voices {
            let avail = v.samples.len().saturating_sub(v.cursor);
            let n = avail.min(out.len());
            for i in 0..n {
                out[i] += v.samples[v.cursor + i] * vol;
            }
            v.cursor += n;
        }
        self.voices.retain(|v| v.cursor < v.samples.len());
        for s in out.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
        true
    }
}

struct SoundEngine {
    variations: Mutex<Option<Vec<Arc<Vec<f32>>>>>,
    queue: Arc<Mutex<MixerQueue>>,
}

static ENGINE: OnceLock<SoundEngine> = OnceLock::new();

fn engine() -> &'static SoundEngine {
    ENGINE.get_or_init(|| {
        let queue = Arc::new(Mutex::new(MixerQueue::default()));
        let q_bg = queue.clone();
        std::thread::Builder::new()
            .name("mascot-bell".into())
            .spawn(move || {
                let mut sink: Option<Box<dyn AudioSink>> = rf_player::wasapi_sink().ok();
                let rate = sink.as_ref().map(|s| s.sample_rate()).unwrap_or(SAMPLE_RATE);
                // Preload variations off the UI thread at the device sample rate.
                let base = load_base_bell(rate);
                let vars = build_variations(&base);
                *engine().variations.lock() = Some(vars);

                let chunk_frames = 512usize;
                let mut buf = vec![0.0f32; chunk_frames * CHANNELS as usize];
                loop {
                    let active = {
                        let mut q = q_bg.lock();
                        q.mix_into(&mut buf, volume())
                    };
                    if active {
                        if let Some(s) = sink.as_mut() {
                            let _ = s.write(&buf);
                        }
                        std::thread::sleep(Duration::from_millis(8));
                    } else {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
            })
            .ok();
        SoundEngine {
            variations: Mutex::new(None),
            queue,
        }
    })
}

/// Preloads the bell sound on a background thread.
pub fn preload() {
    let _ = engine();
}

/// Plays a pitch-varied bell chime if enabled and permitted by `BellMode`.
/// Never blocks the UI thread.
pub fn play(trigger: BellTrigger) {
    if !ENABLED.load(Ordering::Relaxed) || volume() <= 0.001 {
        return;
    }
    if trigger == BellTrigger::UiClick && !EVERY_CLICK.load(Ordering::Relaxed) {
        return;
    }
    let eng = engine();
    let Some(vars) = eng.variations.lock().as_ref().cloned() else {
        return;
    };
    if vars.is_empty() {
        return;
    }
    let n = PLAY_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let idx = ((n.wrapping_mul(6364136223846793005) ^ nanos) as usize) % vars.len();
    eng.queue.lock().push(vars[idx].clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesized_bell_is_non_empty_and_bounded() {
        let pcm = synthesize_bell(44_100);
        assert!(pcm.len() > 1000);
        assert!(pcm.iter().all(|s| (-1.0..=1.0).contains(s)));
    }

    #[test]
    fn pitch_shift_variations_cover_range() {
        let base = synthesize_bell(44_100);
        let vars = build_variations(&base);
        assert_eq!(vars.len(), 4);
        assert!(vars[0].len() > vars[3].len(), "0.95x should be longer than 1.15x");
    }

    #[test]
    fn voice_throttle_caps_at_three() {
        let base = Arc::new(synthesize_bell(44_100));
        let mut q = MixerQueue::default();
        for _ in 0..10 {
            q.push(base.clone());
        }
        assert_eq!(q.voices.len(), MAX_VOICES);
    }
}
