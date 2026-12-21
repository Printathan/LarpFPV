"""Offline generator for four original spoken lines. See README.md for weights."""
import argparse
import json
from pathlib import Path
import wave

import numpy as np
import onnxruntime as ort
from scipy import signal

RATE = 24000

# Hand-authored pronunciation. The lead-in and tail set the laugh's inflection.
LINES = (
    ("laugh", "wˈɛl, hˈO, hˈO, hˈO! mˈɛɹi kɹˈɪsməs!", .87),
    ("dasher", "fˈæstɚ, dˈæʃɚ! ðɛɹz ə ɹˈizən I nˈAmd ju ðˈæt!", 1.),
    ("presents", "ɡˈɪdi ˈʌp, tˈim! ˈɛvɹi kˈɪd ɪn vˈIs sˈɪɾi ɡɛts ə pɹˈɛzᵊnt tənˈIt!", 1.),
    ("stars", "fˈIv stˈɑɹz? Im ʧˈɛkɪŋ mI nˈɔɾi lˈɪst, nˈɑt tɹˈIɪŋ tə ɡˈɛt ɑn ɪt!", .99),
)


def finish(name, y):
    active = np.flatnonzero(np.abs(y) > .0018)
    y = y[max(0, active[0]-1600):active[-1]+3000]
    if name == "laugh":
        # Rise to the second 'ho', fall and stretch into a long final one.
        assert 3.22 < len(y)/RATE < 3.36
        pieces = []
        for a, b, stretch, gain in ((.46, .93, 110, 1.), (.95, 1.40, 100, .98),
                                     (1.42, 2.04, 121, 1.17)):
            part = y[round(a*RATE):round(b*RATE)]
            part = signal.resample_poly(part, stretch, 100) * gain
            part[:200] *= np.linspace(0, 1, 200)
            part[-300:] *= np.linspace(1, 0, 300)
            pieces.append(part)
        y = np.concatenate(pieces)
    else:
        y = signal.resample_poly(y, 108, 100)
    y = signal.sosfilt(signal.butter(2, 67, btype="highpass", fs=RATE, output="sos"), y)
    # A little chest resonance, compression and a short diffuse tail.
    chest = signal.butter(2, 320, fs=RATE, output="sos")
    y += .28 * signal.sosfiltfilt(chest, y)
    y = np.tanh(y * (.22 / np.sqrt(np.mean(y*y))))
    out = np.pad(y, (0, RATE//4))
    for t, g in ((.041, .095), (.076, .07), (.107, .045), (.148, .033), (.219, .018)):
        i = round(t*RATE)
        out[i:i+len(y)] += y*g
    out[:200] *= np.linspace(0, 1, 200)
    return np.rint(30200 * out/np.max(np.abs(out))).astype("<i2")


def generate(folder, output):
    output.mkdir(parents=True, exist_ok=True)
    vocab = json.loads((folder/"config.json").read_text(encoding="utf8"))["vocab"]
    with np.load(folder/"voices-v1.0.bin", allow_pickle=False) as styles:
        voice = styles["am_santa"]
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 5
    opts.inter_op_num_threads = 1
    session = ort.InferenceSession(str(folder/"kokoro-v1.0.onnx"), sess_options=opts,
                                   providers=["CPUExecutionProvider"])
    for name, phones, speed in LINES:
        ids = [vocab[c] for c in phones]
        samples = session.run(None, dict(tokens=np.array([[0, *ids, 0]], np.int64),
                                         style=voice[len(ids)], speed=np.array([speed], np.float32)))
        pcm = finish(name, samples[0].flatten())
        print(name, len(pcm)/RATE)
        with wave.open(str(output/(name+".wav")), "wb") as wav:
            wav.setparams((1, 2, RATE, 0, "NONE", "NONE"))
            wav.writeframes(pcm.tobytes())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path)
    parser.add_argument("--out", type=Path, default=Path("fpvhost/santa"))
    args = parser.parse_args()
    generate(args.model, args.out)
