#!/usr/bin/env python3
"""Generate v2 TS/Dart from the same proto compiled by Rust; --check never edits outputs."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--protoc', type=Path)
parser.add_argument('--check', action='store_true')
args = parser.parse_args()
protoc = args.protoc
if protoc is None:
    candidates = sorted((Path.home() / '.cargo/registry/src').glob('*/protoc-bin-vendored-linux-x86_64-3.2.0/bin/protoc'))
    if not candidates:
        raise SystemExit('Pass --protoc (libprotoc 31.1) or run cargo fetch first')
    protoc = candidates[0]
if subprocess.check_output([str(protoc), '--version'], text=True).strip() != 'libprotoc 31.1':
    raise SystemExit('Expected libprotoc 31.1; review generated contracts before changing generator versions')
base = root / 'packages/contracts'
schema = 'miaobb/v2/playback.proto'
plugin = base / 'node_modules/.bin/protoc-gen-ts_proto'
if not plugin.exists():
    raise SystemExit('Run npm ci in packages/contracts first')
lock = Path.home() / '.pub-cache/global_packages/protoc_plugin/pubspec.lock'
if not lock.exists() or not re.search(r'^  protoc_plugin:\n(?:(?!^  \w)[\s\S])*?    version: "25\.0\.0"', lock.read_text(), re.M):
    raise SystemExit('Install the pinned Dart generator: dart pub global activate protoc_plugin 25.0.0')
with tempfile.TemporaryDirectory(prefix='miaobb-contracts-') as temporary:
    outputs = [(Path(temporary) / 'ts', base / 'src/generated'), (Path(temporary) / 'dart', base / 'dart/lib/src/generated')]
    for generated, _ in outputs:
        generated.mkdir()
    subprocess.run([str(protoc), '-I', str(base / 'proto'), f'--plugin=protoc-gen-ts_proto={plugin}', f'--ts_proto_out={outputs[0][0]}', '--ts_proto_opt=outputEncodeMethods=false,outputJsonMethods=false,outputClientImpl=false,outputPartialMethods=false,useOptionals=messages,useNullAsOptional=true,forceLong=number', schema], check=True)
    subprocess.run([str(protoc), '-I', str(base / 'proto'), f'--dart_out={outputs[1][0]}', schema], env={**os.environ, 'PATH': str(Path.home() / '.pub-cache/bin') + os.pathsep + os.environ['PATH']}, check=True)
    changed = []
    for generated, destination in outputs:
        for source in sorted(generated.rglob('*')):
            if not source.is_file():
                continue
            target = destination / source.relative_to(generated)
            data = source.read_bytes()
            if not target.exists() or target.read_bytes() != data:
                changed.append(str(target.relative_to(root)))
                if not args.check:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(data)
    if args.check and changed:
        raise SystemExit('Generated contract drift:\n' + '\n'.join(changed))
print('Playback v2 TS/Dart generation ' + ('verified' if args.check else 'complete') + '; Rust compiles the same schema.')
