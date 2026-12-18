//! The spoken parts of the final alert countdown: "Thirty seconds to the next event" and "The
//! event has started", in every language of the app. The clips are recorded ahead of time
//! (`tools/make-voices.py`) and stored as 8-bit mu-law, 22050 Hz mono, so nothing depends on the
//! voices installed in Windows.

use crate::config::VoiceKind;

/// Seconds the clips say before the start, longest first.
pub const MARKS: [u32; 3] = [60, 30, 15];

/// Below this many seconds left the first announcement is skipped.
const MIN_LEFT: i64 = 5;

macro_rules! clips {
    ($($lang:literal),+) => {
        &[$(($lang, [
            [
                include_bytes!(concat!("../../assets/voice/", $lang, "_f_60.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_f_30.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_f_15.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_f_0.ulaw")).as_slice(),
            ],
            [
                include_bytes!(concat!("../../assets/voice/", $lang, "_m_60.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_m_30.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_m_15.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_m_0.ulaw")).as_slice(),
            ],
            [
                include_bytes!(concat!("../../assets/voice/", $lang, "_b_60.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_b_30.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_b_15.ulaw")).as_slice(),
                include_bytes!(concat!("../../assets/voice/", $lang, "_b_0.ulaw")).as_slice(),
            ],
        ])),+]
    };
}

type Clips = [&'static [u8]; 4];

/// (language, the clips of each voice in the order of `VoiceKind::ALL`: those for `MARKS`, then
/// the one for "started"). Same languages as `i18n::LANGS`; a test checks it.
const CLIPS: &[(&str, [Clips; 3])] = clips!("en", "it", "es", "fr", "de");

/// G.711 mu-law byte to a 16-bit sample.
fn ulaw(byte: u8) -> i16 {
    let u = !byte;
    let magnitude = ((i32::from(u & 0x0f) << 3) + 0x84) << ((u & 0x70) >> 4);
    (if u & 0x80 != 0 { 0x84 - magnitude } else { magnitude - 0x84 }) as i16
}

/// The clip for `secs` (one of `MARKS`, or 0 for "started") in `lang` and `kind`; English when
/// the language has none.
fn bytes(lang: &str, kind: VoiceKind, secs: u32) -> &'static [u8] {
    let (_, voices) = CLIPS.iter().find(|(l, _)| *l == lang).unwrap_or(&CLIPS[0]);
    let set = &voices[kind.index() as usize];
    match MARKS.iter().position(|&m| m == secs) {
        Some(i) => set[i],
        None => set[MARKS.len()],
    }
}

/// The mark closest to `left` seconds; None when almost no time is left.
pub fn nearest_mark(left: i64) -> Option<u32> {
    if left < MIN_LEFT {
        return None;
    }
    MARKS.into_iter().min_by_key(|&m| (i64::from(m) - left).abs())
}

/// Length in seconds of a clip in the current language.
pub fn seconds_of(kind: VoiceKind, secs: u32) -> f32 {
    bytes(crate::i18n::current(), kind, secs).len() as f32 / super::sound::RATE as f32
}

/// The samples of a clip in the current language: a mark, or 0 for "started".
pub fn clip(kind: VoiceKind, secs: u32) -> Vec<i16> {
    bytes(crate::i18n::current(), kind, secs).iter().map(|&b| ulaw(b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 22_050.0;

    fn samples(bytes: &[u8]) -> Vec<i16> {
        bytes.iter().map(|&b| ulaw(b)).collect()
    }

    #[test]
    fn every_language_has_every_clip() {
        let langs: Vec<_> = crate::i18n::LANGS.iter().map(|(c, _)| *c).collect();
        let have: Vec<_> = CLIPS.iter().map(|(c, _)| *c).collect();
        assert_eq!(langs, have, "same languages, same order (English is the fallback)");
    }

    #[test]
    fn clips_are_speech_sized_and_audible() {
        for (lang, voices) in CLIPS {
            for (v, set) in voices.iter().enumerate() {
                for (i, bytes) in set.iter().enumerate() {
                    let s = samples(bytes);
                    let len = s.len() as f32 / RATE;
                    assert!((0.9..=5.0).contains(&len), "{lang} voice {v} #{i}: {len} s");
                    let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
                    assert!((8_000..=32_000).contains(&peak), "{lang} voice {v} #{i}: peak {peak}");
                    assert!(s[0].unsigned_abs() < 2_000 && s[s.len() - 1].unsigned_abs() < 2_000, "{lang} voice {v} #{i}: starts and ends quiet");
                }
            }
        }
    }

    #[test]
    fn mulaw_decodes_the_g711_extremes() {
        assert_eq!(ulaw(0xff), 0, "silence");
        assert_eq!(ulaw(0x00), -32124);
        assert_eq!(ulaw(0x80), 32124);
    }

    #[test]
    fn the_nearest_mark_is_said() {
        assert_eq!(nearest_mark(60), Some(60));
        assert_eq!(nearest_mark(100), Some(60));
        assert_eq!(nearest_mark(30), Some(30));
        assert_eq!(nearest_mark(27), Some(30));
        assert_eq!(nearest_mark(14), Some(15));
        assert_eq!(nearest_mark(4), None, "too late to announce");
    }

    #[test]
    fn clips_differ_by_mark_and_language() {
        let f = VoiceKind::Female;
        assert_ne!(bytes("it", f, 60), bytes("it", f, 30));
        assert_ne!(bytes("it", f, 30), bytes("it", f, 0));
        assert_ne!(bytes("it", f, 30), bytes("de", f, 30));
        assert_ne!(bytes("it", f, 30), bytes("it", VoiceKind::Male, 30), "two voices per language");
        assert_eq!(bytes("ja", f, 30), bytes("en", f, 30), "unknown language: English");
    }
}
