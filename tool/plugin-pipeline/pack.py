#!/usr/bin/env python3
"""Package plugin-owned code/assets with streaming SHA-256 metadata; no app source imports."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('manifest', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--file', action='append', default=[], metavar='PACKAGE_PATH=LOCAL_PATH')
    args = parser.parse_args()
    manifest = json.loads(args.manifest.read_text())
    inputs = {}
    for item in args.file:
        name, local = item.split('=', 1)
        path = Path(name)
        if path.is_absolute() or any(part in ('', '.', '..') for part in name.split('/')) or '\\' in name or ':' in name or name == 'manifest.json':
            raise ValueError(f'Invalid package path: {name}')
        if name in inputs:
            raise ValueError(f'Duplicate package path: {name}')
        inputs[name] = Path(local)
    manifest['files'] = {}
    for name, source in sorted(inputs.items()):
        with source.open('rb') as stream:
            manifest['files'][name] = hashlib.file_digest(stream, 'sha256').hexdigest()
    required = [t['nativeEntry'] for t in manifest['targets'] if t.get('nativeEntry')]
    required.extend(library for target in manifest['targets'] for library in target.get('libraries', []))
    if manifest.get('ui'):
        required.append(manifest['ui'])
    if any(name not in inputs for name in required):
        raise ValueError('Every declared entry must have a --file mapping')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.output, 'w', compression=zipfile.ZIP_DEFLATED) as archive:
        archive.writestr('manifest.json', json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
        for name, source in sorted(inputs.items()):
            archive.write(source, name)
    print(args.output.resolve())


if __name__ == '__main__':
    main()
