#!/usr/bin/env python3
"""Pinned LGPL libav libraries for the native raw-media pipeline.
CLI programs are development/plugin-export tools and are not app playback IPC.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
VERSION = '7.1.5'
SHA256 = 'de668509caf9e35e3cd162473441fdb29538c6d96ed080292b3cf9e6fc5d558f'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('platform', choices=['linux', 'android'])
    parser.add_argument('--jobs', default=4, type=int)
    args = parser.parse_args()
    workspace = ROOT / 'target/media-toolchain'
    workspace.mkdir(parents=True, exist_ok=True)
    archive = workspace / f'ffmpeg-{VERSION}.tar.xz'
    if not archive.exists():
        urllib.request.urlretrieve(f'https://ffmpeg.org/releases/ffmpeg-{VERSION}.tar.xz', archive)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
        raise RuntimeError('FFmpeg source SHA-256 mismatch')
    source = workspace / f'ffmpeg-{VERSION}'
    if not source.exists():
        with tarfile.open(archive) as tar:
            tar.extractall(workspace, filter='data')
    build = workspace / args.platform
    build.mkdir(exist_ok=True)
    flags = [str(source / 'configure'), '--disable-autodetect', '--disable-everything',
             '--enable-network', '--disable-doc', '--disable-debug', '--disable-shared', '--enable-static',
             '--disable-gpl', '--disable-nonfree', '--disable-x86asm', '--enable-pic',
             '--enable-ffmpeg', '--enable-ffprobe', '--disable-ffplay',
             '--enable-protocol=file,pipe,fd,http,tcp', '--enable-demuxer=mov,wav,mp3,aac,pcm_s16le',
             '--enable-muxer=mp4,wav,null,pcm_s16le', '--enable-decoder=pcm_s16le,pcm_f32le,aac,mp3,h264,hevc,vp9,av1,flac',
             '--enable-encoder=aac,pcm_s16le,flac', '--enable-parser=aac,mpegaudio,h264,hevc,vp9,av1,flac',
             '--enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata',
             '--enable-filter=aresample,anull,aformat,atrim,asetpts,null,atempo,abuffer,abuffersink']
    if args.platform == 'linux':
        flags += ['--enable-libdrm', '--enable-vaapi', '--enable-hwaccel=h264_vaapi,hevc_vaapi,vp9_vaapi,av1_vaapi']
        if os.environ.get('MIAOBB_VA_INCLUDE_DIR'): flags += [f"--extra-cflags=-I{os.environ['MIAOBB_VA_INCLUDE_DIR']} -I{os.environ['MIAOBB_VA_INCLUDE_DIR']}/libdrm"]
        if os.environ.get('MIAOBB_VA_LIBRARY_DIR'): flags += [f"--extra-ldflags=-L{os.environ['MIAOBB_VA_LIBRARY_DIR']}"]
    if args.platform == 'android':
        sdk = Path(os.environ.get('ANDROID_HOME', str(Path.home() / 'Android/Sdk')))
        ndk = Path(os.environ.get('ANDROID_NDK_HOME', str(sdk / 'ndk/27.0.12077973')))
        toolchain = ndk / 'toolchains/llvm/prebuilt/linux-x86_64/bin'
        flags += ['--enable-jni', '--enable-mediacodec', '--enable-decoder=h264_mediacodec,hevc_mediacodec,av1_mediacodec', '--target-os=android', '--arch=aarch64', '--enable-cross-compile',
                  f'--cc={toolchain}/aarch64-linux-android26-clang', f'--cxx={toolchain}/aarch64-linux-android26-clang++',
                  f'--ar={toolchain}/llvm-ar', f'--nm={toolchain}/llvm-nm', f'--ranlib={toolchain}/llvm-ranlib',
                  f'--strip={toolchain}/llvm-strip', '--extra-cflags=-fPIE',
                  '--extra-ldflags=-pie -Wl,-z,max-page-size=16384']
    configuration = json.dumps(flags, indent=2)
    stamp = build / 'miaobb-configuration.json'
    if not stamp.exists() or stamp.read_text() != configuration:
        subprocess.run(flags, cwd=build, check=True)
        stamp.write_text(configuration)
    subprocess.run(['make', f'-j{args.jobs}', 'ffmpeg', 'ffprobe'], cwd=build, check=True)
    binaries = {}
    destination = build / 'bin'
    destination.mkdir(exist_ok=True)
    for program in ['ffmpeg', 'ffprobe']:
        name = f'libmiaobb_{program}.so' if args.platform == 'android' else program
        path = destination / name
        shutil.copy2(build / program, path)
        path.chmod(0o755)
        binaries[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    notices = (ROOT / 'apps/mobile/android/app/src/main/assets/media-toolchain-notices'
               if args.platform == 'android' else destination / 'media-toolchain-notices')
    notices.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source / 'COPYING.LGPLv2.1', notices / 'COPYING.LGPLv2.1')
    shutil.copy2(archive, notices / archive.name)
    shutil.copy2(__file__, notices / 'build-media-toolchain.py')
    (notices / 'build.json').write_text(json.dumps({'version': VERSION, 'source': f'https://ffmpeg.org/releases/ffmpeg-{VERSION}.tar.xz', 'sourceSha256': SHA256, 'configuration': flags, 'binaries': binaries}, indent=2) + '\n')
    print(f'Media toolchain built: {destination}')


if __name__ == '__main__':
    main()
