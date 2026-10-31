#!/usr/bin/env python3
"""Build/run the same native ABI probe on Linux and an explicitly selected ADB device.

This validates native components. It does not claim app playback/UI E2E coverage.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[2]


def run(args, **kwargs):
    return subprocess.run([str(a) for a in args], cwd=ROOT, check=True, text=True, **kwargs)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--android-serial', help='Required explicitly to run on a device; never choose the first device')
    parser.add_argument('--output', type=Path, default=ROOT / 'artifacts/plugin-pipeline/native-probes')
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    build = ROOT / 'target/plugin-pipeline'
    report = {'scope': 'native streaming ABI and playback coordinator; application output/UI not covered',
              'status': 'RUNNING', 'startedAtUnix': time.time(), 'platforms': {}}
    report_file = output / 'report.json'
    def save():
        report_file.write_text(json.dumps(report, indent=2) + '\n')
    save()
    try:
        for platform in ['linux'] + (['android'] if args.android_serial else []):
            folder = build / platform
            folder.mkdir(parents=True, exist_ok=True)
            env = os.environ.copy()
            cargo = ['cargo', 'build', '--release', '-p', 'miaobb-plugin-host', '--example', 'streaming_probe']
            if platform == 'android':
                sdk = Path(env.get('ANDROID_HOME', Path.home() / 'Android/Sdk'))
                ndk = Path(env.get('ANDROID_NDK_HOME', sdk / 'ndk/27.0.12077973'))
                compiler = ndk / 'toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang'
                env['CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER'] = str(compiler)
                env['CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS'] = '-C link-arg=-Wl,-z,max-page-size=16384'
                cargo += ['--target', 'aarch64-linux-android']
                executable = ROOT / 'target/aarch64-linux-android/release/examples/streaming_probe'
            else:
                compiler = env.get('CC', 'cc')
                executable = ROOT / 'target/release/examples/streaming_probe'
            libs = []
            for name in ['gain', 'clip']:
                library = folder / f'lib{name}.so'
                command = [compiler, '-std=c11', '-O3', '-shared', '-fPIC', '-fvisibility=hidden', '-Wall', '-Wextra', '-Werror',
                           '-I', ROOT / 'packages/plugin-contracts/include', ROOT / f'examples/plugins/{name}/plugin.c', '-o', library]
                if platform == 'android':
                    command += ['-Wl,-z,max-page-size=16384']
                run(command)
                libs.append(library)
            run(cargo, env=env)
            entry = {'status': 'RUNNING', 'executableSha256': digest(executable),
                     'pluginSha256': {p.name: digest(p) for p in libs}}
            report['platforms'][platform] = entry
            save()
            if platform == 'android':
                adb = ['adb', '-s', args.android_serial]
                entry['serial'] = args.android_serial
                entry['model'] = run(adb + ['shell', 'getprop', 'ro.product.marketname'], capture_output=True).stdout.strip()
                entry['sdk'] = run(adb + ['shell', 'getprop', 'ro.build.version.sdk'], capture_output=True).stdout.strip()
                remote = '/data/local/tmp/miaobb-plugin-pipeline-probe'
                run(adb + ['shell', 'mkdir', '-p', remote])
                run(adb + ['push', executable, f'{remote}/streaming_probe'], capture_output=True)
                for library in libs:
                    run(adb + ['push', library, f'{remote}/{library.name}'], capture_output=True)
                run(adb + ['shell', 'chmod', '755', f'{remote}/streaming_probe'])
                result = run(adb + ['shell', f'{remote}/streaming_probe', *[f'{remote}/{p.name}' for p in libs]], capture_output=True)
                entry['executionContext'] = 'ADB shell; not application UID'
            else:
                result = run([executable, *libs], capture_output=True)
            (output / f'{platform}-stdout.json').write_text(result.stdout)
            (output / f'{platform}-stderr.txt').write_text(result.stderr)
            entry['result'] = json.loads(result.stdout)
            assert entry['result']['status'] == 'PASS'
            entry['status'] = 'PASS'
            save()
        report['status'] = 'PASS'
    except Exception as error:
        report['status'] = 'FAIL'
        report['error'] = str(error)
        raise
    finally:
        report['finishedAtUnix'] = time.time()
        save()
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
