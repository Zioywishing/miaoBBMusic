#!/usr/bin/env python3
"""Compare actual page output with its Native accompaniment and original, using NumPy."""
import argparse,json,subprocess
from pathlib import Path
import numpy as np

def main():
    parser=argparse.ArgumentParser();parser.add_argument('output',type=Path);args=parser.parse_args();p=args.output
    record=next(r for r in json.loads((p/'results.json').read_text())['records'] if r['id']=='FORMAL-KTV-SWITCH')
    capture=np.frombuffer((p/'output.s16').read_bytes()[record['audioStart']:record['audioEnd']],dtype='<i2').astype(float)/32768
    if len(capture)<24000:raise ValueError('At least 500ms actual captured output required')
    paths=list((p/'native/separation-v2/artifacts').glob('*/generation-1/instrumental/manifest.json'))
    if len(paths)!=1:raise ValueError('One unambiguous producer required')
    path=paths[0];manifest=json.loads(path.read_text());packed=b''.join((path.parent/name).read_bytes() for name in [manifest['init']['path']]+[f['path'] for f in manifest['fragments']]);(p/'reference-instrumental.mp4').write_bytes(packed)
    # Restrict matching to the observed playback neighborhood, never the entire song.
    lower=max(0,int(record['position']-len(capture)/48000-2));upper=int(record['position']+2)
    def compare(source):
        raw=subprocess.check_output(['ffmpeg','-v','error','-i',str(source),'-ac','1','-ar','48000','-f','f32le','pipe:1'])
        ref=np.frombuffer(raw,dtype='<f4').astype(float)[lower*48000:upper*48000];y=capture-capture.mean();n=len(y)
        if len(ref)<n:raise ValueError('Reference does not cover output interval')
        size=1<<(len(ref)+n-2).bit_length()
        scores=np.fft.irfft(np.fft.rfft(ref,size)*np.fft.rfft(y[::-1],size),size)[n-1:len(ref)]
        sums=np.concatenate(([0],np.cumsum(ref)));powers=np.concatenate(([0],np.cumsum(ref*ref)))
        energy=powers[n:]-powers[:-n]-(sums[n:]-sums[:-n])**2/n
        normalized=scores/np.sqrt(np.maximum(energy,1e-15)*max(np.sum(y*y),1e-15));idx=int(np.argmax(normalized))
        return {'correlation':float(normalized[idx]),'matchedSourceSeconds':lower+idx/48000}
    accompaniment=compare(p/'reference-instrumental.mp4');original=compare(path.parent.parent.parent/'input.audio')
    report={'scope':'Actual formal page output matched to its Native artifact in the observed source-time neighborhood; not model-quality or calibrated A/V sync',
            'instrumental':accompaniment,'original':original,'rms':float(np.sqrt(np.mean(capture*capture))),
            'status':'PASS' if accompaniment['correlation']>.9 and accompaniment['correlation']>original['correlation']+.1 else 'FAIL'}
    (p/'captured-track-match.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report))
    if report['status']!='PASS':raise SystemExit(1)
if __name__=='__main__':main()
