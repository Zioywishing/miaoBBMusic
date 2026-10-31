#!/usr/bin/env python3
"""Build independently packaged public-ABI examples. Does not run tests/devices."""
import argparse,json,os,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
def main():
    parser=argparse.ArgumentParser();parser.add_argument('platform',choices=['linux-x64','android-arm64']);parser.add_argument('--version',default='1.0.0');parser.add_argument('--output',type=Path,default=ROOT/'target/plugin-pipeline/packages');args=parser.parse_args()
    android=args.platform=='android-arm64';output=args.output.resolve()/args.platform;output.mkdir(parents=True,exist_ok=True)
    ndk=Path(os.environ.get('ANDROID_NDK_HOME',Path.home()/'Android/Sdk/ndk/27.0.12077973'))
    compiler=str(ndk/'toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang') if android else os.environ.get('CC','cc')
    for name in ['gain','clip','media-gain','delay']:
        folder=output/name;folder.mkdir(exist_ok=True);library=folder/'libplugin.so';manifest=json.loads((ROOT/f'examples/plugins/{name}/plugin.json').read_text());manifest['version']=args.version;manifest['targets']=[{'platform':args.platform,'nativeEntry':'native/libplugin.so',**({'minSystem':26} if android else {})}]
        command=[compiler,'-std=c11','-O3','-shared','-fPIC','-fvisibility=hidden','-Wall','-Wextra','-Werror','-I',str(ROOT/'packages/plugin-contracts/include'),str(ROOT/f'examples/plugins/{name}/plugin.c'),'-o',str(library),'-lm']
        if android:command+=['-Wl,-z,max-page-size=16384']
        subprocess.run(command,check=True,cwd=ROOT);path=folder/'plugin.json';path.write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
        subprocess.run([sys.executable,str(ROOT/'tool/plugin-pipeline/pack.py'),str(path),str(output/f'{name}.mbplugin'),'--file',f'native/libplugin.so={library}'],check=True,cwd=ROOT)
if __name__=='__main__':main()
