#!/usr/bin/env python3
"""Verify packaged executables and matching redistributable FFmpeg sources."""
import argparse
import hashlib
import json
from pathlib import Path

VERSION='7.1.5'
SOURCE_SHA256='de668509caf9e35e3cd162473441fdb29538c6d96ed080292b3cf9e6fc5d558f'

def digest(path):
    with path.open('rb') as stream:return hashlib.file_digest(stream,'sha256').hexdigest()

def verify(binaries,notices,android):
    manifest=json.loads((notices/'build.json').read_text())
    if manifest.get('version')!=VERSION or manifest.get('sourceSha256')!=SOURCE_SHA256:raise ValueError('Unpinned FFmpeg source')
    if digest(notices/f'ffmpeg-{VERSION}.tar.xz')!=SOURCE_SHA256:raise ValueError('Packaged source digest mismatch')
    for name in ['COPYING.LGPLv2.1','build-media-toolchain.py']:
        if not (notices/name).is_file() or (notices/name).stat().st_size==0:raise ValueError('Missing redistribution material: '+name)
    config=manifest['configuration']
    if '--disable-gpl' not in config or '--disable-nonfree' not in config or any(flag in config for flag in ['--enable-gpl','--enable-nonfree']):raise ValueError('Unapproved license configuration')
    expected=[f'libmiaobb_{name}.so' if android else name for name in ['ffmpeg','ffprobe']]
    if sorted(manifest['binaries'])!=sorted(expected):raise ValueError('Unexpected media tool inventory')
    for name in expected:
        path=binaries/name
        if not path.is_file() or digest(path)!=manifest['binaries'][name]:raise ValueError('Packaged executable digest mismatch: '+name)
    return {'status':'PASS','version':VERSION,'sourceSha256':SOURCE_SHA256,'binaries':manifest['binaries']}

if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('binaries',type=Path);parser.add_argument('notices',type=Path);parser.add_argument('--android',action='store_true');args=parser.parse_args()
    try:print(json.dumps(verify(args.binaries,args.notices,args.android)))
    except Exception as error:
        print(json.dumps({'status':'FAIL','error':str(error)}));raise SystemExit(1)
