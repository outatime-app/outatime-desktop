#!/usr/bin/env python3
"""Makes the spoken announcements of the final alert countdown: assets/voice/<lang>_<f|m|b>_<secs>.ulaw.

Run it again only to change a phrase or a voice; the results are committed. It needs

  pip install piper-tts          (the speech synthesiser; GPL, used as a tool only)
  ffmpeg on the PATH

and downloads the voice models into --voices (default: tools/.voices, not committed):

  python tools/make-voices.py

Each clip is trimmed, loudness-matched and stored as raw 8-bit mu-law, 22050 Hz mono (half the
size of PCM). `src/alerts/voice.rs` decodes it. Voices and their licences are listed in
assets/voice/CREDITS.md.
"""
import argparse
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
RATE = 22050

# Seconds said before the start (the choices of Settings > Alerts > Final alert, as in FINALS in
# prefs.rs), and 0 for the announcement that the event has begun.
SECONDS = (15, 30, 60, 0)

# language -> {seconds: phrase}
PHRASES = {
    "en": {15: "Fifteen seconds to the next event.", 30: "Thirty seconds to the next event.", 60: "Sixty seconds to the next event.", 0: "The event has started."},
    "it": {15: "Quindici secondi al prossimo evento.", 30: "Trenta secondi al prossimo evento.", 60: "Sessanta secondi al prossimo evento.", 0: "L'evento è iniziato."},
    "es": {15: "Quince segundos para el próximo evento.", 30: "Treinta segundos para el próximo evento.", 60: "Sesenta segundos para el próximo evento.", 0: "El evento ha comenzado."},
    "fr": {15: "Quinze secondes avant le prochain événement.", 30: "Trente secondes avant le prochain événement.", 60: "Soixante secondes avant le prochain événement.", 0: "L'événement a commencé."},
    "de": {15: "Fünfzehn Sekunden bis zum nächsten Termin.", 30: "Dreißig Sekunden bis zum nächsten Termin.", 60: "Sechzig Sekunden bis zum nächsten Termin.", 0: "Der Termin hat begonnen."},
}

# (The French male voice pauses 1.5 s at a full stop, so its lines use commas.)
# The butler ("b"): the male voice of each language, a little lower and slower, saying formal,
# faintly ironic versions of the phrases.
BUTLER = {
    "en": {15: "Fifteen seconds. In your place, I would make my way.", 30: "Thirty seconds. I would not wish to rush you.", 60: "Pardon the interruption: sixty seconds until your next engagement.", 0: "The engagement has begun. I took the liberty of mentioning it."},
    "it": {15: "Quindici secondi. Al suo posto, mi avvierei.", 30: "Trenta secondi. Non vorrei metterle fretta.", 60: "Perdoni l'interruzione: sessanta secondi al suo prossimo impegno.", 0: "L'impegno è iniziato. Mi sono permesso di segnalarlo."},
    "es": {15: "Quince segundos. En su lugar, yo me pondría en marcha.", 30: "Treinta segundos. No quisiera meterle prisa.", 60: "Disculpe la interrupción: sesenta segundos para su próximo compromiso.", 0: "El compromiso ha comenzado. Me he permitido avisarle."},
    "fr": {15: "Quinze secondes, à votre place je me mettrais en route.", 30: "Trente secondes, je ne voudrais pas vous presser.", 60: "Pardonnez l'interruption : soixante secondes avant votre rendez-vous.", 0: "Le rendez-vous a commencé, je me permets de le signaler."},
    "de": {15: "Fünfzehn Sekunden. An Ihrer Stelle würde ich mich auf den Weg machen.", 30: "Dreißig Sekunden. Ich möchte Sie nicht drängen.", 60: "Verzeihen Sie die Störung: sechzig Sekunden bis zu Ihrem nächsten Termin.", 0: "Der Termin hat begonnen. Ich erlaube mir, es zu erwähnen."},
}
BUTLER_FX = "rubberband=pitch=0.94:tempo=0.92,"

# The Italian male model is small (x_low) and sounds rough as it comes. A calmer synthesis (less
# random variation, a little slower), a slightly lower pitch and a gentle clean-up (no hiss above
# 5 kHz, a warmer low end, a softer upper mid, even level, a trace of room) make it easier to
# listen to.
CALM = ["--noise-scale", "0.45", "--noise-w-scale", "0.55", "--length-scale", "1.08"]
WARM = (
    "highpass=f=90,lowpass=f=5200,equalizer=f=180:t=q:w=1:g=2.5,equalizer=f=3200:t=q:w=1.2:g=-3,"
    "acompressor=threshold=-20dB:ratio=3:attack=5:release=80,aecho=0.8:0.85:30:0.10,"
)

# (language, voice kind) -> (Piper voice, speaker or None, effect applied before the common
# filter, extra Piper options). "f" female, "m" male. Only voices whose licence allows use in an
# app (CC0, CC BY, public domain, Apache); see assets/voice/CREDITS.md.
VOICES = {
    ("en", "f"): ("en_GB-alba-medium", None, "", []),
    ("en", "m"): ("en_US-joe-medium", None, "", []),
    ("it", "f"): ("it_IT-paola-medium", None, "", []),
    ("it", "m"): ("it_IT-riccardo-x_low", None, "rubberband=pitch=0.95," + WARM, CALM),
    ("es", "f"): ("es_ES-sharvard-medium", 1, "", []),
    ("es", "m"): ("es_ES-davefx-medium", None, "", []),
    ("fr", "f"): ("fr_FR-siwis-medium", None, "", []),
    ("fr", "m"): ("fr_FR-gilles-low", None, "", []),
    ("de", "f"): ("de_DE-kerstin-medium", None, "", []),
    ("de", "m"): ("de_DE-thorsten-medium", None, "", []),
}

# Cut silence at both ends, match the loudness of every clip, and fade the edges (no clicks).
FILTER = (
    "silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.03,"
    "areverse,silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.05,areverse,"
    "loudnorm=I=-17:TP=-2:LRA=7,afade=t=in:d=0.02,areverse,afade=t=in:d=0.05,areverse"
)


def run(cmd):
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--voices", default=str(ROOT / "tools" / ".voices"))
    ap.add_argument("--kinds", default="fmb", help="which voices to make: f, m, b")
    ap.add_argument("--langs", default="en it es fr de", help="which languages to make")
    ap.add_argument("--out", default=str(ROOT / "assets" / "voice"))
    args = ap.parse_args()
    args.langs = args.langs.split()
    voices, out = pathlib.Path(args.voices), pathlib.Path(args.out)
    voices.mkdir(parents=True, exist_ok=True)
    out.mkdir(parents=True, exist_ok=True)

    kinds, langs = args.kinds, args.langs
    with tempfile.TemporaryDirectory() as tmp:
        jobs = [(lang, kind, v, PHRASES[lang]) for (lang, kind), v in VOICES.items()]
        jobs += [(lang, "b", (voice, speaker, fx + BUTLER_FX, opts), BUTLER[lang]) for (lang, kind), (voice, speaker, fx, opts) in VOICES.items() if kind == "m"]
        for lang, kind, (voice, speaker, fx, opts), phrases in jobs:
            if kind not in kinds or lang not in langs:
                continue
            if not (voices / f"{voice}.onnx").exists():
                run([sys.executable, "-m", "piper.download_voices", voice, "--data-dir", str(voices)])
            for secs in SECONDS:
                raw = pathlib.Path(tmp) / f"{lang}_{kind}_{secs}.wav"
                cmd = [sys.executable, "-m", "piper", "-m", voice, "--data-dir", str(voices), "-f", str(raw)] + opts
                if speaker is not None:
                    cmd += ["-s", str(speaker)]
                run(cmd + ["--", phrases[secs]])
                target = out / f"{lang}_{kind}_{secs}.ulaw"
                run(["ffmpeg", "-y", "-i", str(raw), "-af", fx + FILTER, "-ar", str(RATE), "-ac", "1", "-f", "mulaw", str(target)])
                print(f"{target.name}: {target.stat().st_size / RATE:.2f} s")


if __name__ == "__main__":
    main()
