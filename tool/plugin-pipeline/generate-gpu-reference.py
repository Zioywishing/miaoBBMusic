"""Offline FP32 reference, to run in the concentrated verification stage only.
Input is interleaved PCM already decoded from a real music sample at 48 kHz.
WASM DSP supplies the exact spectrum to this script; no Python FFT convention is substituted.
"""
import argparse, json, pathlib, hashlib
import numpy as np
import onnxruntime as ort
p=argparse.ArgumentParser();p.add_argument('--model',required=True);p.add_argument('--spectrum',required=True);p.add_argument('--output',required=True);a=p.parse_args()
model=pathlib.Path(a.model);spectrum=np.fromfile(a.spectrum,dtype='<f4').reshape(1,4,2048,256)
options=ort.SessionOptions();options.intra_op_num_threads=3;options.inter_op_num_threads=1
session=ort.InferenceSession(str(model),sess_options=options,providers=['CPUExecutionProvider'])
output=session.run(None,{session.get_inputs()[0].name:spectrum})[0].astype('<f4');output.tofile(a.output)
pathlib.Path(a.output+'.json').write_text(json.dumps({'reference':'ONNX Runtime CPU FP32','modelSha256':hashlib.sha256(model.read_bytes()).hexdigest(),'shape':list(output.shape),'inputSha256':hashlib.sha256(spectrum.tobytes()).hexdigest(),'finite':bool(np.isfinite(output).all())},indent=2)+'\n')
