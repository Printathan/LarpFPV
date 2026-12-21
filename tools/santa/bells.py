"""Prepare natural sleigh bell strokes for the 48 kHz waveOut mixer.

Source: se2001, Sleigh Bells Shaking, Freesound 478601, CC0 1.0.
See README.md for provenance. The original recording is not required to play.
"""
import argparse
import hashlib
from pathlib import Path
import subprocess
import wave

import numpy as np

RATE = 48000
LENGTH = 14400
# Singles, then double shakes. Start shortly before the first clapper impact.
STARTS = (25.496, 25.856, 26.194, 26.558, 26.923, 27.299, 27.629, 28.772,
          2.284, 2.614, 3.273, 3.591, 4.232, 4.542, 4.898, 5.200)
DIGEST = 'e2dd17ad3528181bc6be8c52975ee5808371b923bfb7a9c8eb1ac28d15db4b82'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('--ffmpeg', default='ffmpeg')
    parser.add_argument('--out', type=Path, default=Path('fpvhost/santa/bells.wav'))
    args = parser.parse_args()
    if hashlib.sha256(args.source.read_bytes()).hexdigest() != DIGEST:
        parser.error('Expected the 478601_8472935-hq.mp3 recording')
    pcm = subprocess.check_output([
        args.ffmpeg, '-v', 'error', '-i', str(args.source), '-af',
        'highpass=f=320,treble=g=-3:f=6200,lowpass=f=14500',
        '-ar', str(RATE), '-ac', '1', '-f', 's16le', '-'])
    data = np.frombuffer(pcm, dtype='<i2')
    with wave.open(str(args.out), 'wb') as out:
        out.setparams((1, 2, RATE, 0, 'NONE', 'not compressed'))
        for t in STARTS:
            start = round(t*RATE)
            y = data[start:start+LENGTH].astype(float)
            if len(y) != LENGTH:
                raise ValueError('short bell recording')
            y[:240] *= np.linspace(0, 1, 240)
            y[-2400:] *= np.linspace(1, 0, 2400)
            y *= min(1700 / np.sqrt(np.mean(y*y)), 27500 / np.max(np.abs(y)))
            out.writeframes(np.rint(y).astype('<i2').tobytes())


if __name__ == '__main__':
    main()
