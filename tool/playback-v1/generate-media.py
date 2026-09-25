#!/usr/bin/env python3
"""Deterministic test media, never linked by production. Requires local FFmpeg."""
import argparse
import hashlib
import json
import struct
import subprocess
from pathlib import Path


def split_mp4(path, output):
    data = path.read_bytes()
    boxes = []
    offset = 0
    while offset < len(data):
        size, kind = struct.unpack_from('>I4s', data, offset)
        if size == 1:
            size = struct.unpack_from('>Q', data, offset + 8)[0]
        if size < 8 or offset + size > len(data):
            raise ValueError(f'Invalid MP4 box at {offset}')
        boxes.append((kind, data[offset:offset + size]))
        offset += size
    init, segments, current = bytearray(), [], bytearray()
    for kind, value in boxes:
        if kind == b'moof':
            if current:
                segments.append(bytes(current))
            current = bytearray(value)
        elif kind == b'mdat':
            current.extend(value)
        elif kind in (b'ftyp', b'moov'):
            init.extend(value)
    if current:
        segments.append(bytes(current))
    if not init or not segments:
        raise ValueError('Missing init or media')
    output.mkdir(parents=True, exist_ok=True)
    (output / 'init.mp4').write_bytes(init)
    names = []
    for index, segment in enumerate(segments):
        name = f'{index:04d}.m4s'
        (output / name).write_bytes(segment)
        names.append(name)
    return {'init': f'{output.name}/init.mp4', 'segments': [f'{output.name}/{name}' for name in names]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('output', type=Path)
    parser.add_argument('--sync', action='store_true')
    parser.add_argument('--codec', choices=['aac', 'flac'], default='aac')
    parser.add_argument('--duration', type=int, default=18)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    common = ['ffmpeg', '-hide_banner', '-loglevel', 'error', '-y']
    calibration = args.output / 'aac-priming.m4a'
    subprocess.run(common + ['-f','lavfi','-i','sine=frequency=1000:sample_rate=48000','-t','0.25','-c:a','aac','-b:a','128k',str(calibration)],check=True)
    packet_report=json.loads(subprocess.check_output(['ffprobe','-v','error','-select_streams','a:0','-read_intervals','%+#1','-show_packets','-of','json',str(calibration)]))
    (args.output/'aac-priming.json').write_text(json.dumps(packet_report,indent=2)+'\n')
    first=packet_report['packets'][0]
    skip=next(d['skip_samples'] for d in first['side_data_list'] if d['side_data_type']=='Skip Samples')
    if skip!=1024 or first['pts']!=-skip:raise ValueError('Unexpected AAC encoder priming; fixture mapping must be reviewed')
    flags = ['-movflags', '+empty_moov+default_base_moof', '-frag_duration', '2000000']
    video = args.output / 'video.mp4'
    video_source = "color=black:size=320x180:rate=30,drawbox=x=0:y=0:w=iw:h=ih:color=white:t=fill:enable='lt(mod(t,1),0.1)'" if args.sync else 'testsrc2=size=320x180:rate=30'
    subprocess.run(common + ['-f', 'lavfi', '-i', video_source, '-t', str(args.duration), '-an', '-c:v', 'libx264', '-profile:v', 'baseline', '-level:v', '3.0', '-g', '60', '-keyint_min', '60', '-sc_threshold', '0', '-bf', '0'] + flags + [str(video)], check=True)
    manifest = {'duration': args.duration, 'video': split_mp4(video, args.output / 'video')}
    avcc = video.read_bytes().index(b'avcC')
    manifest['video']['mime'] = 'video/mp4; codecs="avc1.' + video.read_bytes()[avcc + 5:avcc + 8].hex() + '"'
    for name, frequency in [('original', 440), ('instrumental', 880), ('silence', 0)]:
        path = args.output / f'{name}.mp4'
        source = "aevalsrc='if(lt(mod(t,1),0.1),sin(2*PI*1000*t)*0.5,0)':s=48000" if args.sync else f'sine=frequency={frequency}:sample_rate=48000'
        codec_args = ['-c:a', 'aac', '-b:a', '128k'] if args.codec == 'aac' else ['-c:a', 'flac', '-strict', '-2', '-sample_fmt', 's16', '-ac', '2']
        subprocess.run(common + ['-f', 'lavfi', '-i', source, '-t', str(args.duration), '-vn'] + codec_args + flags + [str(path)], check=True)
        manifest[name] = split_mp4(path, args.output / name)
        manifest[name]['mime'] = 'audio/mp4; codecs="mp4a.40.2"' if args.codec == 'aac' else 'audio/mp4; codecs="fLaC"'
        manifest[name]['timestampOffset'] = -skip / 48000 if args.codec == 'aac' else 0
        manifest[name]['encoderPrimingSamples'] = skip if args.codec == 'aac' else 0
    manifest['files'] = {str(p.relative_to(args.output)): hashlib.sha256(p.read_bytes()).hexdigest() for p in args.output.rglob('*') if p.is_file() and p.name != 'manifest.json'}
    (args.output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps({'output': str(args.output), 'video_segments': len(manifest['video']['segments']), 'mime': manifest['video']['mime']}))


if __name__ == '__main__':
    main()
