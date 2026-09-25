#!/usr/bin/env python3
"""Correlate displayed white transitions and captured audio pulses on OS clocks.
requestVideoFrameCallback reports compositor presentation estimates. This is not
an external camera/photodiode measurement of the physical panel or speaker.
"""
import argparse
import array
import json
import math
from pathlib import Path
import statistics


def verify(directory):
    timings = json.loads((directory / 'output.timing.json').read_text())['timestamps']
    frames = json.loads((directory / 'sync-frames.json').read_text())
    if len(timings) < 10 or len(frames) < 10:
        raise ValueError('Insufficient audio timestamps or displayed frame transitions')
    warm = [t for t in timings if t['framePosition'] >= 96000]
    if len(warm) < 10: raise ValueError('Insufficient timestamps after two-second capture warmup')
    wall_offset = statistics.median(t['wallOffsetMs'] for t in timings[:10])
    xs = [t['framePosition'] / 48 for t in warm]
    ys = [t['nanoTime'] / 1e6 + wall_offset for t in warm]
    xm,ym=statistics.mean(xs),statistics.mean(ys)
    slope=sum((x-xm)*(y-ym) for x,y in zip(xs,ys))/sum((x-xm)**2 for x in xs)
    if not .999 <= slope <= 1.001: raise ValueError('Capture sample clock differs by more than 1000ppm')
    origin=ym-slope*xm
    residuals=sorted(abs(y-(origin+slope*x)) for x,y in zip(xs,ys))
    uncertainty=residuals[int(.95*(len(residuals)-1))]
    if uncertainty > 10: raise ValueError(f'Audio clock calibration unstable: {uncertainty}ms')
    pcm = array.array('h'); pcm.frombytes((directory / 'output.s16').read_bytes())
    pulses = []
    active = False
    for i in range(0, len(pcm) - 239, 240):
        rms = math.sqrt(sum((v / 32768)**2 for v in pcm[i:i+240]) / 240)
        on = rms > .02
        if on and not active: pulses.append(origin + slope * i / 48)
        active = on
    if len(pulses) < 10:
        raise ValueError('Missing captured audio pulses')
    if any(abs((b-a)-1000)>30 for a,b in zip(pulses,pulses[1:])):
        raise ValueError('Missing, duplicate, or unstable audio pulse sequence')
    pairs = []
    for frame in frames:
        # Drop startup and final partial measurement windows.
        if not 2 <= frame['mediaTime'] <= frames[-1]['mediaTime'] - 1.9: continue
        video = frame['displayWallMs']
        index = round(frame['mediaTime'])
        if index >= len(pulses): raise ValueError('Audio pulse sequence ended early')
        audio = pulses[index]
        pairs.append({'mediaTime': frame['mediaTime'], 'videoWallMs': video, 'audioWallMs': audio, 'offsetMs': audio - video})
    if len(pairs) < 8: raise ValueError('Insufficient matched pulses')
    if any(round(b['mediaTime']) - round(a['mediaTime']) != 1 for a,b in zip(pairs,pairs[1:])):
        raise ValueError('Missing or duplicate displayed video marker')
    offsets = sorted(abs(p['offsetMs']) for p in pairs)
    p95 = offsets[math.ceil(.95 * len(offsets)) - 1]
    maximum = max(offsets)
    return {'status': 'PASS' if p95 <= 80 and maximum <= 150 else 'FAIL', 'p95Ms': p95, 'maxMs': maximum,
            'clockUncertaintyP95Ms': uncertainty, 'captureWarmupSeconds': 2, 'estimatedCaptureRate': 48000/slope, 'audioOriginWallMs': origin, 'pairs': pairs,
            'limits': ['Compositor timestamp plus OS output-capture timestamp, not physical panel/speaker latency', 'Synthetic markers, isolated test host', 'Single marker run, not release/soak acceptance']}


if __name__ == '__main__':
    parser=argparse.ArgumentParser();parser.add_argument('directory', type=Path);args=parser.parse_args()
    try:
        report=verify(args.directory)
    except Exception as error:
        report={'status':'FAIL','error':str(error)}
    (args.directory/'av-sync.json').write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps({k:v for k,v in report.items() if k!='pairs'}))
    raise SystemExit(0 if report['status']=='PASS' else 1)
