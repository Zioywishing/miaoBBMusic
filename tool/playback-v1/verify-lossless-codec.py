#!/usr/bin/env python3
"""Encode finalized worker PCM with the candidate codec; assert exact decoded frames.

This is an offline codec gate, not streaming, MSE, model-quality or release acceptance.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import wave


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--ffmpeg', required=True, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    with wave.open(str(args.source), 'rb') as wav:
        if (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) != (44100, 2, 2):
            raise ValueError('Expected worker 44.1 kHz stereo s16 PCM')
        frames = wav.getnframes()
        expected = wav.readframes(frames)
    executable = str(args.ffmpeg.resolve())
    packed = args.output / 'instrumental.mp4'
    subprocess.run([executable, '-hide_banner', '-loglevel', 'error', '-i', str(args.source),
                    '-c:a', 'flac', '-strict', '-2', '-movflags', '+empty_moov+default_base_moof',
                    '-frag_duration', '2000000', str(packed)], check=True)
    actual = subprocess.check_output([executable, '-hide_banner', '-loglevel', 'error',
                                      '-i', str(packed), '-f', 's16le', '-c:a', 'pcm_s16le', 'pipe:1'])
    report = {'scope': 'Offline lossless fMP4 codec round-trip; no browser or progressive inference claim',
              'status': 'PASS' if actual == expected else 'FAIL', 'sourceFrames': frames,
              'decodedFrames': len(actual) // 4, 'sourcePcmSha256': hashlib.sha256(expected).hexdigest(),
              'decodedPcmSha256': hashlib.sha256(actual).hexdigest(),
              'ffmpegSha256': hashlib.sha256(args.ffmpeg.read_bytes()).hexdigest(),
              'sourceWavSha256': hashlib.sha256(args.source.read_bytes()).hexdigest(),
              'encodedSha256': hashlib.sha256(packed.read_bytes()).hexdigest(),
              'encodedBytes': packed.stat().st_size}
    (args.output / 'results.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))
    if actual != expected:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
