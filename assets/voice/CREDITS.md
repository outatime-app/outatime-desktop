# Voice announcements

The files `<language>_<seconds>.ulaw` are the spoken announcements of the final alert ("Thirty
seconds to the next event"). They were synthesised with [Piper](https://github.com/OHF-Voice/piper1-gpl)
by `tools/make-voices.py`, which also lists the phrases. Piper is used as a tool only; no Piper code
is part of the app.

File names are `<language>_<f|m>_<seconds>.ulaw` (f: female, m: male, b: another voice made from the male one; 0 seconds is "the event has started").

| Language | Female | Male |
|---|---|---|
| English | `en_GB-alba-medium` (CC BY 4.0, University of Edinburgh) | `en_US-joe-medium` (CC0) |
| Italiano | `it_IT-paola-medium` (CC0) | `it_IT-riccardo-x_low` (M-AILABS dataset, see below), smoothed and slightly lowered |
| Español | `es_ES-sharvard-medium`, speaker 1 (CC BY 3.0, University of Edinburgh) | `es_ES-davefx-medium` (CC0) |
| Français | `fr_FR-siwis-medium` (CC BY 4.0, University of Edinburgh) | `fr_FR-gilles-low` (CC0) |
| Deutsch | `de_DE-kerstin-medium` (CC0) | `de_DE-thorsten-medium` (CC0) |

Models: <https://huggingface.co/rhasspy/piper-voices>.

`it_IT-riccardo-x_low` was trained on the M-AILABS Speech Dataset (recordings by LibriVox, in the public domain).
Copyright (c) 2017-2019 by the original creators @ M-AILABS; Copyright (c) 2020 I. Celeste Aurora Solak.
Its licence allows redistribution and use in any form, including commercial use, provided the copyright
notice is kept and the names of the copyright holders are not used to endorse the product.
Source: <https://github.com/imdatceleste/m-ailabs-dataset>.

