#!/usr/bin/env python3
"""Build standalone platform plugins; never copies inference libraries into the app."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

PLUGIN = Path(__file__).resolve().parents[1]
ROOT = PLUGIN.parents[1]

def run(*args, **kwargs):
    subprocess.run([str(value) for value in args], check=True, **kwargs)

def android_backend():
    source = ROOT / 'target/mnn-source'
    build = ROOT / 'target/mnn-android-gpu'
    output = ROOT / 'target/plugin-toolchain/separation/android'
    ndk = Path(os.environ.get('ANDROID_NDK_HOME', str(Path.home() / 'Android/Sdk/ndk/27.0.12077973')))
    revision = '7e3c6fb5225d3ccf22807ee641332669df34650d'
    if not source.exists():
        run('git', 'clone', '--depth', '1', '--branch', '3.6.2', 'https://github.com/alibaba/MNN.git', source)
    actual = subprocess.check_output(['git', '-C', str(source), 'rev-parse', 'HEAD'], text=True).strip()
    if actual != revision:
        raise SystemExit(f'Unexpected MNN source revision: {actual}')
    patch = ROOT / 'tool/patches/mnn-gpu-only.patch'
    if subprocess.run(['git', '-C', str(source), 'apply', '--reverse', '--check', str(patch)], capture_output=True).returncode != 0:
        run('git', '-C', source, 'apply', patch)
    run('cmake', '-S', source, '-B', build, '-G', 'Ninja',
        f'-DCMAKE_TOOLCHAIN_FILE={ndk}/build/cmake/android.toolchain.cmake',
        '-DANDROID_ABI=arm64-v8a', '-DANDROID_PLATFORM=android-26', '-DANDROID_STL=c++_shared',
        '-DCMAKE_BUILD_TYPE=Release', '-DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON', '-DCMAKE_SHARED_LINKER_FLAGS=-Wl,-z,max-page-size=16384', '-DMNN_OPENCL=ON', '-DMNN_SEP_BUILD=OFF',
        '-DMNN_BUILD_TOOLS=OFF', '-DMNN_BUILD_DEMO=OFF', '-DMNN_BUILD_CONVERTER=ON',
        '-DMNN_SME2=OFF', '-DMNN_USE_LOGCAT=OFF', '-Dprotobuf_BUILD_TESTS=OFF', '-Dprotobuf_BUILD_PROTOC_BINARIES=OFF')
    run('cmake', '--build', build, '--target', 'MNN', 'MNNConvertDeps', '-j', os.environ.get('MIAOBB_NATIVE_BUILD_JOBS', '3'))
    output.mkdir(parents=True, exist_ok=True)
    for name in ['libMNN.so', 'libMNNConvertDeps.so']:
        shutil.copyfile(next(build.rglob(name)), output / name)
    compiler = ndk / 'toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang++'
    common = ['-std=c++17', '-O2', '-shared', '-fPIC', '-Wl,-z,max-page-size=16384', '-Wl,-rpath,$ORIGIN', '-I', source / 'include', '-L', output]
    run(compiler, *common, PLUGIN / 'gpu/mnn_bridge.cpp', '-lMNN', '-o', output / 'libmiaobb_gpu.so')
    run(compiler, *common, '-I', source / 'tools/converter/include', PLUGIN / 'gpu/converter_bridge.cpp', '-lMNNConvertDeps', '-lMNN', '-o', output / 'libmiaobb_convert.so')
    shutil.copyfile(ndk / 'toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so', output / 'libc++_shared.so')
    return output

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('platform', choices=['linux-x64', 'android-arm64'])
    parser.add_argument('--backend-only', action='store_true')
    parser.add_argument('--profile', choices=['debug', 'release'], default='release')
    parser.add_argument('--model', type=Path, action='append', default=[], help='Optional model or license file to bundle')
    args = parser.parse_args()
    manifest = json.loads((PLUGIN / 'plugin.json').read_text())
    staging = ROOT / 'target/plugin-toolchain/separation' / args.platform
    staging.mkdir(parents=True, exist_ok=True)
    files = {}
    dependencies = []
    if args.platform == 'android-arm64':
        backend = android_backend()
        if args.backend_only:
            return
        for name in ['libc++_shared.so', 'libMNN.so', 'libMNNConvertDeps.so']:
            dependencies.append(f'native/{name}')
            files[f'native/{name}'] = backend / name
        for name in ['libmiaobb_gpu.so', 'libmiaobb_convert.so']:
            files[f'native/{name}'] = backend / name
        cargo_target = ['--target', 'aarch64-linux-android']
        artifact = ROOT / 'target/aarch64-linux-android' / args.profile
        ndk = Path(os.environ.get('ANDROID_NDK_HOME', str(Path.home() / 'Android/Sdk/ndk/27.0.12077973')))
        compiler = str(ndk / 'toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang')
        os.environ.setdefault('CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER', compiler)
        os.environ.setdefault('CC_aarch64_linux_android', compiler)
        os.environ.setdefault('AR_aarch64_linux_android', str(ndk / 'toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar'))
        os.environ['CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS'] = os.environ.get('CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS', '') + ' -C link-arg=-Wl,-z,max-page-size=16384'
        files['licenses/MNN.txt'] = ROOT / 'target/mnn-source/LICENSE.txt'
        files['licenses/protobuf.txt'] = ROOT / 'target/mnn-source/3rd_party/protobuf/LICENSE'
    else:
        cargo_target = []
        artifact = ROOT / 'target' / args.profile
    run('cargo', 'build', '-p', 'miaobb-separation-plugin', *cargo_target, *(['--release'] if args.profile == 'release' else []), cwd=ROOT)
    files['native/libmiaobb_separation_plugin.so'] = artifact / 'libmiaobb_separation_plugin.so'
    if args.platform == 'linux-x64':
        import re
        dynamic = subprocess.check_output(['readelf', '-d', str(files['native/libmiaobb_separation_plugin.so'])], text=True)
        candidates = list(artifact.glob('libonnxruntime.so*'))
        if candidates:
            runtime = max(candidates, key=lambda path: path.stat().st_size)
            soname = subprocess.check_output(['readelf', '-d', str(runtime)], text=True)
            name = re.search(r'\(SONAME\).*\[(.+?)\]', soname).group(1)
            files[f'native/{name}'] = runtime
            dependencies.append(f'native/{name}')
            runtime_version = re.search(r'libonnxruntime\.so\.(.+)', name).group(1)
        else:
            # ort rc.13 publishes a static ORT archive plus shared Dawn. Package
            # the actual linked dependency; do not invent a libonnxruntime.so.
            metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--format-version=1', '--locked', '--filter-platform=x86_64-unknown-linux-gnu'], cwd=ROOT, text=True))
            source = Path(next(item['manifest_path'] for item in metadata['packages'] if item['name'] == 'ort-sys')).parent
            rows = (source / 'build/download/dist.tsv').read_text().splitlines()
            selected = next(row.split('\t') for row in rows if row.startswith('x86_64-unknown-linux-gnu\twebgpu\t'))
            runtime_version = re.search(r'ms@([^/]+)', selected[2]).group(1)
        dawn = artifact / 'libwebgpu_dawn.so'
        if 'libwebgpu_dawn.so' in dynamic:
            if not dawn.is_file():
                raise SystemExit('Linked Dawn shared library is missing')
            files['native/libwebgpu_dawn.so'] = dawn.resolve()
            dependencies.insert(0, 'native/libwebgpu_dawn.so')
        for provider in artifact.glob('libonnxruntime_providers*.so'):
            files[f'native/{provider.name}'] = provider
            dependencies.append(f'native/{provider.name}')
        ort_license = ROOT / f'target/plugin-toolchain/onnxruntime-{runtime_version}-LICENSE.txt'
        if not ort_license.exists():
            import urllib.request
            urllib.request.urlretrieve(f'https://raw.githubusercontent.com/microsoft/onnxruntime/v{runtime_version}/LICENSE', ort_license)
        files['licenses/onnxruntime.txt'] = ort_license
    panel = (PLUGIN / 'panel.html').read_text().replace('__SDK__', (ROOT / 'packages/plugin-sdk/src/panel.js').read_text()).replace('__MODELS__', (PLUGIN / 'models.json').read_text())
    (staging / 'panel.html').write_text(panel)
    files['panel.html'] = staging / 'panel.html'
    files['models.json'] = PLUGIN / 'models.json'
    for model in args.model:
        files[f'models/{model.name}'] = model
    manifest['targets'] = [{'platform': args.platform, 'nativeEntry': 'native/libmiaobb_separation_plugin.so', 'libraries': dependencies}]
    (staging / 'manifest.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2))
    package = ROOT / 'target/plugins' / f'{manifest["id"]}-{manifest["version"]}-{args.platform}.mbplugin'
    mappings = [value for name, source in files.items() for value in ['--file', f'{name}={source}']]
    run('python3', ROOT / 'tool/plugin-pipeline/pack.py', staging / 'manifest.json', package, *mappings)

if __name__ == '__main__':
    main()
