"""Verify the signed APK, its host-facing entry points and ARM64 library closure."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

apk=Path(sys.argv[1]).resolve()
sdk=Path(os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT") or Path.home()/"Android/Sdk")
tools=sdk/"build-tools"/os.getenv("BUILD_TOOLS","35.0.0")
ndk=Path(os.getenv("ANDROID_NDK_HOME") or sdk/"ndk/28.2.13676358")
llvm=ndk/"toolchains/llvm/prebuilt"/os.getenv("NDK_HOST_TAG","linux-x86_64")
syslibs=llvm/"sysroot/usr/lib/aarch64-linux-android/27"
def run(*args):
    return subprocess.check_output(args,text=True,errors='replace')
def sha(b):
    return hashlib.sha256(b).hexdigest()
sign=run(tools/"apksigner","verify","--verbose",apk)
run(tools/"zipalign","-c","-P","16","4",apk)
xml=run(tools/"aapt2","dump","xmltree",apk,"--file","AndroidManifest.xml")
assert xml.count("E: service ")==1 and "E: uses-permission" not in xml
assert "dev.miaobili.separation" in xml and ".SeparationService" in xml
assert "com.miaobili.lim.AUDIO_PLUGIN_V1" in xml and "libOpenCL.so" in xml
service=xml.split("E: service ",1)[1].split("E: intent-filter",1)[0]
assert re.search(r'android:process\([^)]+\)=":model"',service)
assert 'isolatedProcess' not in xml and 'sharedUserId' not in xml
assert re.search(r'android:exported\([^)]+\)=true',service)
assert re.search(r'android:versionCode\([^)]+\)=4\b',xml)
assert re.search(r'android:versionName\([^)]+\)="1.1.1"',xml)
assert apk.stat().st_size<=256*1024**2
report={'sha256':sha(apk.read_bytes()),'bytes':apk.stat().st_size,
        'signature':[s for s in sign.splitlines() if s.endswith(': true')],
        'version':'1.1.1','versionCode':4,'alignment_16K':True,'isolated':False,'process':':model','permissions':[],'libraries':{}}
with tempfile.TemporaryDirectory(dir=apk.parent) as tmp,zipfile.ZipFile(apk) as z:
    assert z.testzip() is None and len(z.infolist())<8192
    assert len(set(z.namelist()))==len(z.namelist())
    js=z.read('assets/miaobili/panel.js')
    meta=z.read('assets/miaobili/plugin.json')
    assert 0<len(js)<=262144 and 0<len(meta)<=16384
    assert json.loads(meta)['api']==1
    assert '隔离' not in meta.decode() and '隔离' not in js.decode()
    assert json.loads(meta)['name']=='人声分离'
    assert '离线验证' not in xml
    assert [i['default'] for i in json.loads(meta)['parameters']]==[0,1,0]
    assert b'WindowSession;' in z.read('classes.dex')
    assert b'OpenClCache;' in z.read('classes.dex')
    assert b'5a4d97e51579be342817f6db0f87e8b840b191e93e0e08c7dbfbd82154407223' in z.read('classes.dex')
    assert b'7bd8c46c8e756d5b8cea55d9530d07fe7bbfb52d89050a11078f9f0def558489' in z.read('classes.dex')
    assert not any(path.endswith(('.bin','.part','.cache')) for path in z.namelist())
    for key,digest in {
        'kara.mnn':'5a4d97e51579be342817f6db0f87e8b840b191e93e0e08c7dbfbd82154407223',
        'input.f32':'815fd04e10f5df7d47b5220d4a6e7d268c09f91159ff2d7055ab96b55f4636a4',
        'reference.f32':'fad2f13672d72e0695cb4179738eaf3bcb68ed020ba125c40f920cccf40ffcd3',
    }.items():
        assert sha(z.read('assets/fast/'+key))==digest
    keys=[t['id'] for t in json.loads(meta)['tasks']]
    assert keys==['cold','startup','warm','window']
    report.update(tasks=keys,panel_bytes=len(js))
    dex=z.read('classes.dex')
    for name in [b'SeparationService;',b'FastSeparator;',b'AudioPluginService;',b'ActivationActivity;']:
        assert name in dex
    paths={}
    for key in z.namelist():
        if not key.endswith('.so'):continue
        assert key.startswith('lib/arm64-v8a/')
        name=Path(key).name
        f=Path(tmp)/name
        f.write_bytes(z.read(key))
        paths[name]=f
    assert set(paths)=={'libc++_shared.so','libMNN.so','libseparation.so'}
    assert b'MIAOBB_GPU_ONLY rejected op=' in paths['libMNN.so'].read_bytes()
    def readelf(path,*args):
        return run(llvm/'bin/llvm-readelf',*args,path)
    def symbols(path):
        exp,imp=set(),set()
        for line in readelf(path,'--dyn-syms','--wide').splitlines():
            p=line.split()
            if len(p)<8 or p[4] not in ('GLOBAL','WEAK'): continue
            name=p[7].split('@')[0]
            if p[6]!='UND': exp.add(name)
            elif p[4]!='WEAK': imp.add(name)
        return exp,imp
    for name,path in paths.items():
        assert 'AArch64' in readelf(path,'-h')
        needed=re.findall(r'NEEDED.*?\[(.*?)\]',readelf(path,'-d'))
        align=[int(l.split()[-1],16) for l in readelf(path,'-lW').splitlines() if l.strip().startswith('LOAD ')]
        assert align and min(align)>=16384
        exp,imp=symbols(path)
        assert imp and exp
        if name=='libseparation.so':
            for method in ('setCacheFile', 'updateCacheFile', 'releaseSession', 'getVersion'):
                assert any(method in symbol for symbol in imp),method
            report['opencl_cache_api']=True
            for fn in ['nativeOpen','nativeCheck','nativeWindow','nativeClose','nativeVersion','nativeUpdateCache']:
                assert 'Java_dev_miaobili_separation_FastSeparator_'+fn in exp and fn.encode() in dex
        for lib in needed:
            assert Path(lib).name==lib
            target=paths.get(lib,syslibs/lib)
            assert target.is_file(),lib
            imp-=symbols(target)[0]
        report['libraries'][name]={'needed':needed,'missing_api27':sorted(imp),'min_load_alignment':min(align)}
print(json.dumps(report,indent=2))
assert not any(item['missing_api27'] for item in report['libraries'].values())
