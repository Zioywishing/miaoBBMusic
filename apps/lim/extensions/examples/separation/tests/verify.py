"""Local synthetic tensors only. Compare both DSP directions and the complete model."""
import hashlib, json, subprocess, sys, zipfile
from pathlib import Path
import numpy as np
import onnxruntime as ort

here=Path(__file__).resolve().parent
tool,apk,base=map(Path,sys.argv[1:])
web=base/'plugins/web/org.miaobb.separation-2.2.0-web.mbplugin'
def asset(z,name,sha):
    data=z.read(name)
    assert hashlib.sha256(data).hexdigest()==sha
    return data
with zipfile.ZipFile(apk) as z:
    model=asset(z,'assets/fast/kara.mnn','5a4d97e51579be342817f6db0f87e8b840b191e93e0e08c7dbfbd82154407223')
    x=asset(z,'assets/fast/input.f32','815fd04e10f5df7d47b5220d4a6e7d268c09f91159ff2d7055ab96b55f4636a4')
    ref=asset(z,'assets/fast/reference.f32','fad2f13672d72e0695cb4179738eaf3bcb68ed020ba125c40f920cccf40ffcd3')
with zipfile.ZipFile(web) as z:
    onnx=asset(z,'UVR_MDXNET_KARA.onnx','e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63')
def call(cmd, data):
    return subprocess.run(list(map(str,cmd)),input=data,stdout=subprocess.PIPE,check=True).stdout
def floats(data):return np.frombuffer(data,dtype='<f4')
def compare(a,b):
    assert a.shape==b.shape and np.isfinite(a).all() and np.isfinite(b).all()
    d=a.astype('float64')-b
    return dict(l2=float(np.linalg.norm(d)/np.linalg.norm(b.astype('float64'))),maxAbs=float(abs(d).max()))
def rms(a):return float(np.sqrt(np.mean(a.astype('float64')**2)))
def wasm(mode,data):return floats(call(['node',here/'reference.mjs',mode,hz,n,web],data))
def native(mode,data):return floats(call([tool,mode,hz,n],data))

report={'desktop':'Linux x86_64 CPU only','ort':ort.__version__,'dsp':[]}
for hz,n in [(44100,1),(44100,1001),(44100,254898),(48000,257),(48000,277440)]:
    pcm=x[:n*8]
    actual=native('encode',pcm)
    expected=wasm('encode',pcm)
    assert actual.size==2097152
    a=compare(actual,expected)
    b=compare(native('decode',ref),wasm('decode',ref))
    report['dsp'].append({'hz':hz,'frames':n,'stft':a,'istft':b})
    assert (a['l2']<1e-5 or a['maxAbs']<1e-6) and (b['l2']<1e-5 or b['maxAbs']<1e-7),report
native('reject',pcm)
report['negative_tests']=9

# Use the same C++ Model wrapper as the APK, on a separate CPU-only test build.
out=call([tool,'mnn',hz,n],model+x+ref)
cold,error,peak,memory,window=np.frombuffer(out,'<f8',count=5).tolist()
mnn_v,mnn_b=floats(out[40:]).reshape(2,-1)
report['mnn_cpu']=dict(first_ms=cold,tensor_l2=error,tensor_max=peak,pool_MiB=memory,
                       passes_android_numeric_threshold=error<=1e-5,window_ms=window)
ort.disable_telemetry_events()
opts=ort.SessionOptions()
opts.intra_op_num_threads=4
opts.inter_op_num_threads=1
session=ort.InferenceSession(onnx,opts,providers=['CPUExecutionProvider'])
def infer(data):
    return session.run(None,{'input':data.reshape(1,4,2048,256)})[0].reshape(-1)
report['onnx_tensor']=compare(infer(floats(x)),floats(ref))
assert report['onnx_tensor']['l2']<1e-5
gold=wasm('decode',infer(expected).tobytes())
v=native('decode',infer(actual).tobytes())
src=floats(pcm)
back=src-gold
def points(a):return a.reshape(n,2)[np.arange(32)*8670+4335].reshape(-1)
table=(here.parent/'SeparationService.java').read_text().split("VOICE_REFERENCE = {",1)[1].split("};",1)[0]
fixed=np.array([float(item) for item in table.split(',') if item.strip()])
assert len(fixed)==64 and compare(points(gold),fixed)['l2']<1e-6
report['mnn_cpu']['voice_sample_l2']=compare(points(mnn_v),fixed)['l2']
assert report['mnn_cpu']['voice_sample_l2']<1e-3
report['window_48000']={'frames':n,'reference_voice_rms':rms(gold),'reference_backing_rms':rms(back),
    'cpp_onnx_vs_wasm_onnx':compare(v,gold),'mnn_voice_vs_wasm_onnx':compare(mnn_v,gold),
    'mnn_backing_vs_wasm_onnx':compare(mnn_b,back),'remix_max':float(np.max(abs(mnn_v.astype(float)+mnn_b-src)))}
w=report['window_48000']
assert w['cpp_onnx_vs_wasm_onnx']['l2']<1e-4

# Exercise the complete no-resampling path with the same packaged test vector.
hz,n=44100,254898
pcm=x[:n*8]
out=call([tool,'mnn',hz,n],model+x+ref)
mnn_v,mnn_b=floats(out[40:]).reshape(2,-1)
gold=wasm('decode',infer(wasm('encode',pcm)).tobytes())
src=floats(pcm)
report['window_44100']={'frames':n,'window_ms':float(np.frombuffer(out,'<f8',count=5)[4]),
    'mnn_voice_vs_wasm_onnx':compare(mnn_v,gold),'mnn_backing_vs_wasm_onnx':compare(mnn_b,src-gold),
    'remix_max':float(np.max(abs(mnn_v.astype(float)+mnn_b-src)))}
print(json.dumps(report,indent=2))
for w in (report['window_48000'], report['window_44100']):
    assert w['remix_max']<1e-5
    assert w['mnn_voice_vs_wasm_onnx']['l2']<1e-3 and w['mnn_backing_vs_wasm_onnx']['l2']<1e-3
