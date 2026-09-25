#!/usr/bin/env python3
"""Verify captured output contains sustained original then replacement tones.
This is output identity evidence, not a calibrated A/V synchronization test.
"""
import argparse
import array
import cmath
import json
import math
from pathlib import Path


def verify(path):
    samples = array.array('h')
    samples.frombytes(path.read_bytes())
    phase_file = path.parent / 'mse-probe.json'
    phases = json.loads(phase_file.read_text()).get('audioWindows', [])
    if len(phases) != 2 or any(p['end'] <= p['start'] for p in phases):
        raise ValueError('Missing capture byte boundaries for original/instrumental phases')
    windows = []
    # Fixed, non-overlapping 500ms windows. Require consecutive steady windows;
    # isolated transients and switching noise cannot satisfy a tone assertion.
    oscillators = [[cmath.exp(2j * math.pi * frequency * i / 48000) for i in range(24000)] for frequency in [440, 880]]
    starts = [start for phase in phases for start in range(phase['start'] // 2 + 2400, min(phase['end'] // 2, len(samples)) - 23999, 24000)]
    for start in starts:
        values = [v / 32768 for v in samples[start:start + 24000]]
        rms = math.sqrt(sum(v * v for v in values) / len(values))
        magnitudes = [abs(sum(v * c for v, c in zip(values, oscillator))) / len(values) for oscillator in oscillators]
        windows.append({'startSeconds': start / 48000, 'rms': rms, 'magnitudes': magnitudes})
    def matching(index):
        return [i for i, w in enumerate(windows) if w['rms'] > .01 and w['magnitudes'][index] > .015 and w['magnitudes'][index] > 5 * w['magnitudes'][1-index]]
    original, instrumental = matching(0), matching(1)
    # Samples outside the measured phase can belong to an earlier or later
    # session. They must never make this phase pass.
    def phase_matches(index, matches):
        phase = phases[index]
        return [i for i in matches if windows[i]['startSeconds'] * 96000 >= phase['start'] and (windows[i]['startSeconds'] + .5) * 96000 <= phase['end']]
    original, instrumental = phase_matches(0, original), phase_matches(1, instrumental)
    def steady(indices):
        return any(i + 1 in indices for i in indices)
    results = [
        {'id': 'M0-ANDROID-ORIGINAL-OUTPUT', 'status': 'PASS' if steady(original) else 'FAIL'},
        {'id': 'M0-ANDROID-INSTRUMENTAL-OUTPUT', 'status': 'PASS' if steady(instrumental) and original and min(instrumental) > min(original) else 'FAIL'},
    ]
    return {'sampleRate': 48000, 'channels': 1, 'format': 's16le', 'results': results, 'windows': windows, 'phases': phases,
            'limits': ['Synthetic tone identity only', 'Not calibrated A/V synchronization', 'Debug capture permits own UID output temporarily; does not capture microphone']}


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('pcm', type=Path)
    args = parser.parse_args()
    report = verify(args.pcm)
    args.pcm.with_suffix('.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report['results']))
    raise SystemExit(0 if all(r['status'] == 'PASS' for r in report['results']) else 1)
