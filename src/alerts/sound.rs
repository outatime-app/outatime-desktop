//! Alert sounds. The tones are generated here (no audio files to ship) and played from memory.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::config::{Sound, VOLUME_MAX, VOLUME_MIN};

pub(super) const RATE: u32 = 22_050;

/// A sine tone with a fast attack and an exponential decay, as 16-bit samples. `bright` adds a
/// soft second harmonic (a bell-like color).
fn tone(freq: f32, secs: f32, volume: f32, bright: bool) -> Vec<i16> {
    let n = (RATE as f32 * secs) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.005).min(1.0);
            let decay = (-4.0 * t / secs).exp();
            let phase = t * freq * std::f32::consts::TAU;
            let wave = if bright { phase.sin() + 0.3 * (phase * 2.0).sin() } else { phase.sin() };
            (wave * attack * decay * volume * f32::from(i16::MAX)) as i16
        })
        .collect()
}

/// A tone that glides from `from` to `to` Hz, with a quick attack and release.
fn sweep(from: f32, to: f32, secs: f32, volume: f32) -> Vec<i16> {
    let n = (RATE as f32 * secs) as usize;
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            phase += (from + (to - from) * t) * std::f32::consts::TAU / RATE as f32;
            let env = (t / 0.08).min(1.0) * ((1.0 - t) / 0.3).min(1.0);
            (phase.sin() * env * volume * f32::from(i16::MAX)) as i16
        })
        .collect()
}

/// A struck bell: partials that are not whole multiples of the base note, higher ones dying first.
fn bell(freq: f32, secs: f32, volume: f32) -> Vec<i16> {
    let n = (RATE as f32 * secs) as usize;
    const PARTIALS: [(f32, f32, f32); 4] = [(1.0, 1.0, 1.0), (2.76, 0.5, 1.8), (5.4, 0.25, 3.0), (8.93, 0.12, 4.5)];
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.003).min(1.0);
            let wave: f32 = PARTIALS.iter().map(|&(m, a, d)| a * (-d * 2.2 * t / secs * 2.0).exp() * (t * freq * m * std::f32::consts::TAU).sin()).sum();
            (wave * attack * volume * f32::from(i16::MAX)) as i16
        })
        .collect()
}

/// A gentle note: a slow attack, a soft second harmonic and a long smooth decay.
fn soft(freq: f32, secs: f32, volume: f32) -> Vec<i16> {
    let n = (RATE as f32 * secs) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.04).min(1.0);
            let decay = (-3.2 * t / secs).exp();
            let phase = t * freq * std::f32::consts::TAU;
            let wave = phase.sin() + 0.1 * (phase * 2.0).sin();
            (wave * attack * decay * volume * f32::from(i16::MAX)) as i16
        })
        .collect()
}

fn silence(secs: f32) -> Vec<i16> {
    vec![0; (RATE as f32 * secs) as usize]
}

/// Room left in front of a mix for the WAV header (22 words) and the countdown's lead-in
/// (0.7 s is 15 435 samples), so adding them later does not copy a buffer of several megabytes.
pub(super) const HEADROOM: usize = 16_000;

/// Parts played together, each starting at its offset in seconds.
pub(super) fn mix(parts: &[(f32, Vec<i16>)]) -> Vec<i16> {
    let len = parts.iter().map(|(at, s)| (*at * RATE as f32) as usize + s.len()).max().unwrap_or(0);
    // Summed in place in 16 bits (clipping where parts add up past full scale): no wider
    // intermediate buffer, which for a minute of audio would be several megabytes.
    let mut out = Vec::with_capacity(len + HEADROOM);
    out.resize(len, 0i16);
    for (at, s) in parts {
        let start = (*at * RATE as f32) as usize;
        for (o, v) in out[start..].iter_mut().zip(s) {
            *o = o.saturating_add(*v);
        }
    }
    out
}

/// Samples for a sound; None for `Silent`. Every sound lasts two to three seconds.
pub fn samples(kind: Sound) -> Option<Vec<i16>> {
    match kind {
        // Three bell notes, rising, left to ring out.
        Sound::Chime => Some(mix(&[(0.0, tone(659.3, 1.9, 0.3, true)), (0.45, tone(784.0, 1.9, 0.3, true)), (0.9, tone(987.8, 1.8, 0.3, true))])),
        // Three groups of three short beeps.
        Sound::Pulse => {
            let beeps = [tone(523.3, 0.11, 0.45, false), silence(0.07), tone(523.3, 0.11, 0.45, false), silence(0.07), tone(523.3, 0.11, 0.45, false)].concat();
            Some([beeps.clone(), silence(0.5), beeps.clone(), silence(0.5), beeps].concat())
        }
        // Two deep bell strikes.
        Sound::Bell => Some(mix(&[(0.0, bell(523.3, 2.2, 0.3)), (1.3, bell(392.0, 1.6, 0.3))])),
        // A rising little melody, played twice: short woody notes.
        Sound::Marimba => {
            let run = |at: f32| [523.3, 659.3, 784.0, 1046.5].iter().enumerate().map(|(i, &f)| (at + i as f32 * 0.22, tone(f, 0.45, 0.4, true))).collect::<Vec<_>>();
            let mut parts = run(0.0);
            parts.extend(run(1.5));
            Some(mix(&parts))
        }
        // A fast arpeggio up, and another down, each note ringing.
        Sound::Harp => {
            let up = [392.0, 493.9, 587.3, 784.0, 987.8, 1174.7];
            let mut parts: Vec<(f32, Vec<i16>)> = up.iter().enumerate().map(|(i, &f)| (i as f32 * 0.12, tone(f, 1.3, 0.22, true))).collect();
            parts.extend(up.iter().rev().enumerate().map(|(i, &f)| (1.2 + i as f32 * 0.12, tone(f, 1.3, 0.22, true))));
            Some(mix(&parts))
        }
        // Two alternating tones, like an old alarm clock.
        Sound::Alarm => {
            let hi = tone(880.0, 0.2, 0.4, true);
            let lo = tone(660.0, 0.2, 0.4, true);
            Some((0..6).flat_map(|_| [hi.clone(), silence(0.05), lo.clone(), silence(0.05)].concat()).collect::<Vec<_>>())
        }
        // A sonar ping, three times.
        Sound::Sonar => Some(mix(&[(0.0, tone(1046.5, 1.1, 0.35, false)), (0.95, tone(1046.5, 1.1, 0.35, false)), (1.9, tone(1046.5, 1.1, 0.35, false))])),
        // Two groups of four little bird chirps.
        Sound::Chirp => {
            let chirp = [sweep(1500.0, 2700.0, 0.13, 0.32), silence(0.07)].concat();
            let group = [chirp.clone(), chirp.clone(), chirp.clone(), chirp].concat();
            Some([group.clone(), silence(0.6), group].concat())
        }
        // Two soft falling notes, like a polite doorbell: the gentlest of the sounds.
        Sound::Soft => Some(mix(&[(0.0, soft(659.3, 1.8, 0.26)), (0.6, soft(523.3, 2.0, 0.26))])),
        Sound::Silent => None,
    }
}

/// The 44 bytes that turn `samples` mono 16-bit PCM samples into a WAV file, as 22 little-endian
/// words: put in front of the samples they make the file, in the same buffer (no second copy).
fn header(samples: usize) -> [i16; 22] {
    let data_len = (samples * 2) as u32;
    let mut b = Vec::with_capacity(44);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    let mut words = [0i16; 22];
    for (i, w) in words.iter_mut().enumerate() {
        *w = i16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
    }
    words
}

/// The unscaled samples of a sound, made once.
pub(super) fn base(kind: Sound) -> Option<&'static [i16]> {
    static CACHE: [OnceLock<Vec<i16>>; Sound::ALL.len()] = [const { OnceLock::new() }; Sound::ALL.len()];
    if kind == Sound::Silent {
        return None;
    }
    let cell = &CACHE[kind.index() as usize];
    Some(cell.get_or_init(|| samples(kind).unwrap_or_default()).as_slice())
}

/// The sounds were tuned at this volume; 100 is about 1.4 times louder.
const REFERENCE_PERCENT: f32 = 70.0;
/// Length of the rise from silence.
pub const FADE_SECS: f32 = 5.0;

pub(super) fn gain(percent: u32) -> f32 {
    percent.clamp(VOLUME_MIN, VOLUME_MAX) as f32 / REFERENCE_PERCENT
}

/// Samples at `percent` volume. With `fade_in` the sound is repeated to fill `FADE_SECS` and rises
/// linearly from silence over that time.
pub fn render(kind: Sound, percent: u32, fade_in: bool) -> Option<Vec<i16>> {
    let base = base(kind)?;
    if base.is_empty() {
        return None;
    }
    let g = gain(percent);
    let mut out: Vec<i16> = if fade_in {
        let want = (FADE_SECS * RATE as f32) as usize;
        let mut v = Vec::with_capacity(want + base.len());
        while v.len() < want {
            v.extend_from_slice(base);
        }
        v
    } else {
        base.to_vec()
    };
    let ramp = (FADE_SECS * RATE as f32) as usize;
    for (i, s) in out.iter_mut().enumerate() {
        let f = if fade_in { (i as f32 / ramp as f32).min(1.0) } else { 1.0 };
        *s = (f32::from(*s) * g * f).clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
    }
    Some(out)
}

fn stop_playback() {
    use windows_sys::Win32::Media::Audio::PlaySoundW;
    // SAFETY: a null sound name stops the current sound; no pointer is read.
    unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
}

/// Changes whenever a sound starts or is stopped: tells whether the one started before still plays.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

pub fn stop() {
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    stop_playback();
    GENERATION.fetch_add(1, Ordering::Relaxed);
    *playing = Vec::new();
}

/// Keeps the file (as 16-bit words) of the sound being played: PlaySound reads it while it plays.
static PLAYING: Mutex<Vec<i16>> = Mutex::new(Vec::new());
/// Which sound `PLAYING` holds, so a late clean-up never frees the buffer of a newer one.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Starts a sound and says how long it lasts (zero for `Silent`).
pub fn play(kind: Sound, percent: u32, fade_in: bool) -> std::time::Duration {
    match render(kind, percent, fade_in) {
        Some(samples) => play_samples(samples),
        None => {
            stop();
            std::time::Duration::ZERO
        }
    }
}

/// Starts these samples (replacing what plays now) and says how long they last. The buffer is
/// kept only while it plays: a minute of countdown is several megabytes.
pub fn play_samples(mut samples: Vec<i16>) -> std::time::Duration {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let length = std::time::Duration::from_secs_f32(samples.len() as f32 / RATE as f32);
    samples.splice(0..0, header(samples.len()));
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    // The new sound replaces the old one inside PlaySound; only then is the old buffer freed.
    // SAFETY: `samples` now holds a complete WAV file (little-endian words, as on every Windows
    // target) that stays alive in `PLAYING` while it plays (SND_MEMORY).
    let ok = unsafe { PlaySoundW(samples.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    if ok == 0 {
        tracing::warn!("cannot play sound");
    }
    *playing = samples;
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    drop(playing);
    // Once it has finished, let go of the buffer (unless something newer has started).
    std::thread::spawn(move || {
        std::thread::sleep(length + std::time::Duration::from_millis(1500));
        let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
        if GENERATION.load(Ordering::Relaxed) == generation {
            stop_playback();
            *playing = Vec::new();
        }
    });
    length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sounds_have_audio_and_silent_has_none() {
        assert!(samples(Sound::Chime).is_some_and(|s| s.len() as f32 / RATE as f32 >= 2.5));
        for kind in Sound::ALL.into_iter().filter(|&k| k != Sound::Silent) {
            let secs = samples(kind).map_or(0.0, |s| s.len() as f32 / RATE as f32);
            assert!((2.0..=3.5).contains(&secs), "{kind:?} lasts {secs} s");
            assert!(samples(kind).is_some_and(|s| s.iter().any(|v| v.abs() > 3000)), "{kind:?} is audible");
        }
        assert!(samples(Sound::Silent).is_none());
    }

    #[test]
    fn tones_are_audible_and_not_clipped() {
        let s = samples(Sound::Chime).unwrap();
        let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
        assert!(peak > 5_000 && peak < 30_000, "peak {peak}");
        // Fades out instead of ending with a click.
        assert!(s[s.len() - 1].unsigned_abs() < 500);
    }

    fn peak(s: &[i16]) -> u16 {
        s.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0)
    }

    #[test]
    fn silent_is_the_last_choice() {
        // settings.slint hides the volume rows for this index (9).
        assert_eq!(Sound::Silent.index(), 9);
    }

    #[test]
    fn volume_scales_the_samples() {
        let quiet = peak(&render(Sound::Chime, 10, false).unwrap());
        let normal = peak(&render(Sound::Chime, 70, false).unwrap());
        let loud = peak(&render(Sound::Chime, 100, false).unwrap());
        assert!(quiet < normal && normal < loud, "{quiet} {normal} {loud}");
        assert_eq!(normal, peak(&samples(Sound::Chime).unwrap()), "70 is the tuned level");
        assert_eq!(render(Sound::Chime, 500, false), render(Sound::Chime, 100, false), "above 100 is clamped");
        assert_eq!(render(Sound::Chime, 0, false), render(Sound::Chime, 10, false), "below 10 is clamped");
    }

    #[test]
    fn fade_in_starts_silent_and_reaches_full_volume() {
        let s = render(Sound::Chirp, 70, true).unwrap();
        assert!(s.len() as f32 / RATE as f32 >= FADE_SECS, "covers the whole rise");
        assert!(s[..200].iter().all(|v| v.unsigned_abs() < 100), "starts near silence");
        let ramp = (FADE_SECS * RATE as f32) as usize;
        let early = peak(&s[..ramp / 4]);
        let late = peak(&s[ramp..]);
        assert!(early < late, "rises: {early} < {late}");
        assert!(render(Sound::Silent, 70, true).is_none());
    }

    #[test]
    fn wav_header_is_consistent() {
        let mut file: Vec<i16> = header(4).to_vec();
        file.extend([1, -1, 2, -2]);
        let w: Vec<u8> = file.iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 8);
        assert_eq!(w.len(), 44 + 8);
    }
}
