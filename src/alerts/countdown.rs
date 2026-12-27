//! The sound of the final alert when it also speaks: one track, laid out on the clock, that runs
//! from the alert to the start of the event.
//!
//!   notification sound - "sixty seconds" - sound x n - "thirty seconds" - sound x n -
//!   "fifteen seconds" - sound x n - "the event has started" (at the start)
//!
//! The voices sit at their seconds before the start; the sounds are spread evenly in the gaps,
//! at most `MAX_BETWEEN` of them, as many as fit.

use std::time::Duration;

use super::{sound, voice};
use crate::config::{Loudness, Sound, VoiceKind};

/// At most this many notification sounds between two voices.
pub const MAX_BETWEEN: usize = 3;
/// Quiet moment between the first sound and the first voice.
const GAP: f32 = 0.35;
/// Least quiet time between a sound and what is next to it.
const MIN_SPACE: f32 = 0.5;
/// The clips are loudness-matched near full scale; this brings them to the level of the sounds at
/// the tuned volume, and the volume setting then moves both alike.
const VOICE_LEVEL: f32 = 0.5;

/// What goes where, in seconds from the start of the track.
#[derive(Debug, PartialEq)]
pub struct Plan {
    /// Start of each notification sound.
    pub sounds: Vec<f32>,
    /// Start of each voice and what it says (a mark of `voice::MARKS`, or 0 for "started").
    pub voices: Vec<(f32, u32)>,
    /// When the last thing ends.
    pub end: f32,
}

/// Lay out the track for an alert that appears `left` seconds before the start. `sound_len` is
/// the length of the notification sound (0 for none), `clip_len` that of a voice clip.
pub fn plan(left: f32, nearest: Option<u32>, sound_len: f32, clip_len: &dyn Fn(u32) -> f32) -> Plan {
    let has_sound = sound_len > 0.0;
    let mut sounds = Vec::new();
    let mut voices: Vec<(f32, u32)> = Vec::new();
    let mut cursor = 0.0;
    if has_sound {
        sounds.push(0.0);
        cursor = sound_len;
    }
    // Voices first (they are fixed), then the sounds go in the gaps.
    let mut fixed: Vec<(f32, u32)> = Vec::new();
    let mut end = cursor;
    if let Some(first) = nearest {
        let at = cursor + if has_sound { GAP } else { 0.0 };
        fixed.push((at, first));
        end = at + clip_len(first);
        for m in voice::MARKS.into_iter().filter(|&m| m < first) {
            let at = left - m as f32;
            if at >= end + 1.0 {
                fixed.push((at, m));
                end = at + clip_len(m);
            }
        }
    }
    let started = left.max(end + MIN_SPACE);
    fixed.push((started, 0));
    let mut prev_end = cursor;
    for (at, say) in fixed {
        if has_sound {
            sounds.extend(fill(prev_end, at, sound_len));
        }
        voices.push((at, say));
        prev_end = at + clip_len(say);
    }
    Plan { sounds, voices, end: prev_end }
}

/// Starts of the sounds that fit between `from` and `to`, evenly spaced.
fn fill(from: f32, to: f32, sound_len: f32) -> Vec<f32> {
    let gap = to - from;
    let Some(n) = (1..=MAX_BETWEEN).rev().find(|&n| gap >= n as f32 * sound_len + MIN_SPACE * (n + 1) as f32) else { return Vec::new() };
    let space = (gap - n as f32 * sound_len) / (n + 1) as f32;
    (0..n).map(|k| from + space * (k + 1) as f32 + sound_len * k as f32).collect()
}

fn scaled(samples: &[i16], gain: f32) -> Vec<i16> {
    samples.iter().map(|&s| (f32::from(s) * gain).clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16).collect()
}

/// The samples of a plan. Volumes follow the time: after `LOUDER_AFTER_SECS` they are as loud as
/// "louder if ignored" allows. With `fade_in` the first sound rises from silence.
pub fn render(kind: Sound, loud: Loudness, voice_kind: VoiceKind, plan: &Plan) -> Vec<i16> {
    let base = sound::base(kind).unwrap_or_default();
    let percent_at = |t: f32| loud.repeat_percent(t as u64);
    let mut parts: Vec<(f32, Vec<i16>)> = Vec::new();
    for (i, &at) in plan.sounds.iter().enumerate() {
        let mut s = scaled(base, sound::gain(percent_at(at)));
        if i == 0 && loud.fade_in {
            let n = s.len() as f32;
            for (k, v) in s.iter_mut().enumerate() {
                *v = (f32::from(*v) * (k as f32 / n)) as i16;
            }
        }
        parts.push((at, s));
    }
    for &(at, say) in &plan.voices {
        parts.push((at, scaled(&voice::clip(voice_kind, say), sound::gain(percent_at(at)) * VOICE_LEVEL)));
    }
    sound::mix(&parts)
}

/// Silence before the first sample. Windows wakes the sound device when something plays and loses
/// the first moments, which cut "thirty" down to "ty" when the voice came first.
const LEAD_SECS: f32 = 0.7;

/// Puts the silence in front, in the same buffer (`mix` leaves room for it).
fn with_lead(mut samples: Vec<i16>) -> Vec<i16> {
    let lead = (LEAD_SECS * sound::RATE as f32) as usize;
    samples.splice(0..0, std::iter::repeat_n(0, lead));
    samples
}

/// Starts the countdown for an alert `left` seconds before the start; says how long it lasts.
/// Without `with_sound` only the voice is heard.
pub fn play(kind: Sound, loud: Loudness, left: i64, voice_kind: VoiceKind, with_sound: bool) -> Duration {
    let kind = if with_sound { kind } else { Sound::Silent };
    let sound_len = sound::base(kind).map_or(0.0, |b| b.len() as f32 / sound::RATE as f32);
    // The lead-in delays everything, so the plan starts that much early to keep the voices on the clock.
    let plan = plan((left as f32 - LEAD_SECS).max(0.0), voice::nearest_mark(left), sound_len, &|secs| voice::seconds_of(voice_kind, secs));
    sound::play_samples(with_lead(render(kind, loud, voice_kind, &plan)))
}

/// Plays the seconds of a mark in a voice, to hear it when it is picked in Settings; says how long the
/// silence in front and the voice last.
pub fn preview(voice_kind: VoiceKind, percent: u32, secs: u32) -> (Duration, Duration) {
    let total = sound::play_samples(with_lead(scaled(&voice::clip(voice_kind, secs), sound::gain(percent) * VOICE_LEVEL)));
    let lead = Duration::from_secs_f32(LEAD_SECS);
    (lead, total.saturating_sub(lead))
}

/// An alert in short, as Settings draws and plays it: the sound, then the voice with its mark or, without
/// one, the sound again as loud as an ignored alert gets. Also says how many samples the first part has.
fn short(kind: Sound, loud: Loudness, voice: Option<(VoiceKind, u32)>) -> (Vec<i16>, usize) {
    let base = sound::base(kind).unwrap_or_default();
    let louder = loud.repeat_percent(crate::config::LOUDER_AFTER_SECS);
    let mut samples = scaled(base, sound::gain(loud.percent));
    let first = samples.len();
    match voice {
        Some((who, secs)) => {
            if first == 0 {
                samples = with_lead(samples);
            }
            samples.extend(scaled(&voice::clip(who, secs), sound::gain(loud.percent) * VOICE_LEVEL));
        }
        None if louder > loud.percent => samples.extend(scaled(base, sound::gain(louder))),
        None => {}
    }
    (samples, first)
}

/// Plays an alert in short, and says how long each of its two parts lasts (zero when there is none).
pub fn listen(kind: Sound, loud: Loudness, voice: Option<(VoiceKind, u32)>) -> (Duration, Duration) {
    let (samples, first) = short(kind, loud, voice);
    if samples.is_empty() {
        sound::stop();
        return Default::default();
    }
    let first = Duration::from_secs_f32(first as f32 / sound::RATE as f32);
    (first, sound::play_samples(samples).saturating_sub(first))
}

/// How loud what `listen` plays is, in `n` equal slices of its length: 0 to 1, at most as high as the
/// volume. Also says where the second part starts, 0 to 1. No slices when nothing plays.
pub fn levels(kind: Sound, loud: Loudness, voice: Option<(VoiceKind, u32)>, n: usize) -> (Vec<f32>, f32) {
    let (samples, first) = short(kind, loud, voice);
    if samples.is_empty() || n == 0 {
        return (Vec::new(), 1.0);
    }
    let slice = |i: usize| &samples[i * samples.len() / n..(i + 1) * samples.len() / n];
    let power = |s: &[i16]| (s.iter().map(|&v| f32::from(v).powi(2)).sum::<f32>() / s.len().max(1) as f32).sqrt();
    let mut out: Vec<f32> = (0..n).map(|i| power(slice(i))).collect();
    let top = out.iter().copied().fold(1.0, f32::max);
    let loudest = if voice.is_some() { loud.percent } else { loud.repeat_percent(crate::config::LOUDER_AFTER_SECS) };
    // A bar twice as high should sound about twice as loud, which takes more than twice the power; and the
    // quietest volume must still show its bars.
    let height = 0.4 + 0.6 * loudest as f32 / 100.0;
    out.iter_mut().for_each(|v| *v = (*v / top).powf(0.7) * height);
    (out, first as f32 / samples.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_levels_follow_what_is_played() {
        let loud = Loudness { percent: 40, fade_in: false, louder: true, step: 30 };
        let (bars, split) = levels(Sound::Chirp, loud, None, 40);
        assert_eq!((bars.len(), split), (40, 0.5), "the sound twice");
        assert!((0..20).all(|i| bars[i + 20] >= bars[i]), "the second time louder: {bars:?}");
        assert!(bars.iter().all(|b| (0.0..=1.0).contains(b)));
        let (once, split) = levels(Sound::Chirp, Loudness { louder: false, ..loud }, None, 40);
        assert_eq!((once.len(), split), (40, 1.0));
        assert_ne!(once, levels(Sound::Harp, Loudness { louder: false, ..loud }, None, 40).0, "each sound has its own");
        let (_, split) = levels(Sound::Chirp, loud, Some((VoiceKind::Female, 30)), 40);
        assert!(split > 0.2 && split < 0.9, "the voice comes after: {split}");
        let (voice, split) = levels(Sound::Silent, loud, Some((VoiceKind::Female, 30)), 40);
        assert_eq!((voice[0], split), (0.0, 0.0), "the voice alone, after the silence in front");
        assert!(levels(Sound::Silent, loud, None, 40).0.is_empty());
    }

    #[test]
    fn the_lead_in_and_the_wav_header_fit_in_the_mix_buffer() {
        let lead = (LEAD_SECS * sound::RATE as f32) as usize;
        assert!(lead + 22 <= sound::HEADROOM);
        let mixed = sound::mix(&[(0.0, vec![1; 1000])]);
        let cap = mixed.capacity();
        let led = with_lead(mixed);
        assert_eq!(led.len(), lead + 1000);
        assert_eq!(led.capacity(), cap, "no new buffer for the silence in front");
    }

    const SOUND: f32 = 2.4;
    const CLIP: f32 = 2.0;
    fn len(_: u32) -> f32 {
        CLIP
    }

    fn overlaps(p: &Plan) -> bool {
        let mut items: Vec<(f32, f32)> = p.sounds.iter().map(|&a| (a, a + SOUND)).chain(p.voices.iter().map(|&(a, _)| (a, a + CLIP))).collect();
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        items.windows(2).any(|w| w[1].0 < w[0].1)
    }

    #[test]
    fn from_sixty_seconds_it_counts_down_with_three_sounds_in_each_gap() {
        let p = plan(60.0, Some(60), SOUND, &len);
        let said: Vec<u32> = p.voices.iter().map(|v| v.1).collect();
        assert_eq!(said, vec![60, 30, 15, 0]);
        let at: Vec<f32> = p.voices.iter().map(|v| v.0).collect();
        assert_eq!(&at[1..], &[30.0, 45.0, 60.0], "on the clock: 30, 15 and 0 seconds before the start");
        assert_eq!(p.sounds.len(), 1 + 3 * 3, "the opening one, then three in each gap");
        assert_eq!(p.sounds[0], 0.0);
        assert!(!overlaps(&p));
        assert!((p.end - 62.0).abs() < 0.01);
    }

    #[test]
    fn a_thirty_second_alert_skips_the_sixty() {
        let p = plan(30.0, Some(30), SOUND, &len);
        assert_eq!(p.voices.iter().map(|v| v.1).collect::<Vec<_>>(), vec![30, 15, 0]);
        assert!(!overlaps(&p));
    }

    #[test]
    fn a_fifteen_second_alert_says_fifteen_then_started() {
        let p = plan(15.0, Some(15), SOUND, &len);
        assert_eq!(p.voices.iter().map(|v| v.1).collect::<Vec<_>>(), vec![15, 0]);
        assert!(p.sounds.len() >= 2 && p.sounds.len() <= 1 + MAX_BETWEEN);
        assert!(!overlaps(&p));
    }

    #[test]
    fn a_long_sound_leaves_fewer_or_no_sounds_in_a_gap() {
        // 4 s sounds: the 8.65 s gap before "started" holds one (two would need 9.5 s).
        let p = plan(15.0, Some(15), 4.0, &|_| 2.0);
        assert_eq!(p.sounds.len(), 1 + 1);
        assert_eq!(fill(0.0, 7.9, 7.0), Vec::<f32>::new());
        assert_eq!(fill(0.0, 8.0, 7.0).len(), 1);
    }

    #[test]
    fn late_alerts_keep_what_is_still_ahead() {
        // Seen 20 s before the start: the nearest mark is 15 (not 30).
        let p = plan(20.0, voice::nearest_mark(20), SOUND, &len);
        assert_eq!(p.voices.iter().map(|v| v.1).collect::<Vec<_>>(), vec![15, 0]);
        // Under 5 s: no mark, only the sound and "started".
        let p = plan(3.0, voice::nearest_mark(3), SOUND, &len);
        assert_eq!(p.voices.iter().map(|v| v.1).collect::<Vec<_>>(), vec![0]);
        assert_eq!(p.sounds, vec![0.0]);
    }

    #[test]
    fn silent_sound_means_voices_only() {
        let p = plan(30.0, Some(30), 0.0, &len);
        assert!(p.sounds.is_empty());
        assert_eq!(p.voices[0], (0.0, 30));
        assert_eq!(p.voices.last().unwrap().1, 0);
    }

    #[test]
    fn sounds_are_spread_evenly_and_never_more_than_three() {
        let s = fill(0.0, 40.0, 2.0);
        assert_eq!(s.len(), MAX_BETWEEN);
        let d: Vec<f32> = s.windows(2).map(|w| w[1] - w[0]).collect();
        assert!((d[0] - d[1]).abs() < 0.001);
        assert!(s[0] >= MIN_SPACE && s[2] + 2.0 <= 40.0 - MIN_SPACE + 0.001);
    }

    #[test]
    fn the_rendered_track_covers_the_plan_and_the_voices_are_audible() {
        let loud = Loudness { percent: 70, fade_in: true, louder: false, step: 20 };
        let p = plan(30.0, Some(30), SOUND, &|s| voice::seconds_of(VoiceKind::Female, s));
        let samples = render(Sound::Chime, loud, VoiceKind::Female, &p);
        let rate = sound::RATE as f32;
        assert!(samples.len() as f32 / rate >= p.end - 0.01);
        let peak = |a: f32, b: f32| samples[(a * rate) as usize..(b * rate) as usize].iter().map(|v| v.unsigned_abs()).max().unwrap();
        // The opening sound rises; the voice at the start is at full level.
        let sound_len = sound::base(Sound::Chime).unwrap().len() as f32 / rate;
        assert!(peak(0.0, 0.3) < peak(sound_len - 0.5, sound_len), "fade in");
        let (at, _) = *p.voices.last().unwrap();
        assert!(peak(at, at + 1.0) > 5_000, "the last voice is heard");
    }
}
