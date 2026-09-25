#!/usr/bin/env python3
"""Reference-stem metrics and progressive codec regression. Requires NumPy."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import wave
import numpy as np


def read(path):
    with wave.open(str(path),'rb') as f:
        if f.getframerate()!=44100 or f.getnchannels()!=2 or f.getsampwidth()!=2:raise ValueError('Expected 44.1kHz stereo s16')
        return np.frombuffer(f.readframes(f.getnframes()),dtype='<i2').reshape(-1,2).astype(np.float64)/32768

def si_sdr(reference,estimate):
    r=reference-reference.mean(axis=0);e=estimate-estimate.mean(axis=0)
    power=np.sum(r*r)
    if power<1e-10:return None
    target=r*(np.sum(e*r)/power)
    return float(10*np.log10((np.sum(target*target)+1e-12)/(np.sum((e-target)**2)+1e-12)))

def write(path,audio):
    with wave.open(str(path),'wb') as f:
        f.setnchannels(2);f.setsampwidth(2);f.setframerate(44100)
        f.writeframes(np.rint(np.clip(audio,-1,1)*32767).astype('<i2').tobytes())

def main():
    parser=argparse.ArgumentParser();parser.add_argument('media',type=Path);parser.add_argument('generation',type=Path);parser.add_argument('output',type=Path);parser.add_argument('--inject-original',action='store_true',help='Negative control: substitute mixture for decoded accompaniment');args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    source=json.loads((args.media/'manifest.json').read_text())
    fragment=json.loads((args.generation/'instrumental/manifest.json').read_text())
    if not fragment['finalized']:raise ValueError('Generation is not finalized')
    packed=args.output/'progressive.mp4'
    with packed.open('wb') as f:
        for name in [fragment['init']['path']]+[s['path'] for s in fragment['fragments']]:f.write((args.generation/'instrumental'/name).read_bytes())
    raw=subprocess.check_output(['ffmpeg','-hide_banner','-loglevel','error','-i',str(packed),'-ar','44100','-ac','2','-f','f32le','pipe:1'])
    decoded=np.frombuffer(raw,dtype='<f4').reshape(-1,2)
    trim=-fragment['timestampOffsetTicks'];frames=fragment['validDurationTicks']
    if trim<0 or frames!=source['frames'] or len(decoded)<trim+frames:raise ValueError('Invalid source time mapping')
    encoded=decoded[trim:trim+frames].astype(np.float64)
    reference=read(args.media/'reference-instrumental.wav');vocal=read(args.media/'reference-vocal.wav');mixture=read(args.media/'mixture.wav')
    if args.inject_original: encoded=mixture.copy()
    baseline=read(args.generation/'stems/instrumental.wav')
    if len(baseline)!=frames:raise ValueError('Separation length mismatch')
    records=[]
    for clip in source['clips']+[{'id':'complete-remix','startSeconds':0,'durationSeconds':frames/44100}]:
        a=int(clip['startSeconds']*44100);b=min(frames,a+round(clip['durationSeconds']*44100))
        original_score=si_sdr(reference[a:b],mixture[a:b]);model_score=si_sdr(reference[a:b],baseline[a:b]);coded_score=si_sdr(reference[a:b],encoded[a:b])
        records.append({**clip,'mixtureSiSdrDb':original_score,'modelSiSdrDb':model_score,'progressiveSiSdrDb':coded_score,'modelImprovementDb':model_score-original_score,'codecDeltaDb':coded_score-model_score,'outputRms':float(np.sqrt(np.mean(encoded[a:b]**2))),'vocalReferenceRms':float(np.sqrt(np.mean(vocal[a:b]**2))),'clippedFraction':float(np.mean(np.abs(encoded[a:b])>=1)),'outputVsOriginalRms':float(np.sqrt(np.mean((encoded[a:b]-mixture[a:b])**2)))})
    for record in records:
        # A reference containing no vocal is deliberately retained in codec regression.
        # Unchanged output there cannot establish wrong-track substitution: silence in
        # the vocal stem means the mixture already IS the requested instrumental.
        record['originalSubstitutionCheck'] = ('NOT_APPLICABLE_NO_REFERENCE_VOCAL'
            if record['vocalReferenceRms'] < .001 else
            ('PASS' if record['outputVsOriginalRms'] > .001 else 'FAIL'))
    for i,sequence in enumerate([5,25,50]):
        boundary=fragment['fragments'][sequence]['startTicks']+fragment['timestampOffsetTicks']
        a=max(0,boundary-44100);b=min(frames,boundary+44100)
        write(args.output/f'seam-{i+1}.wav',encoded[a:b])
    write(args.output/'progressive-aligned.wav',encoded)
    report={'faultInjection':'original-substitution' if args.inject_original else None,'dataset':source['id'],'records':records,'timeline':{'encoderOffsetTicks':fragment['timestampOffsetTicks'],'validFrames':frames,'decodedFramesBeforeTrim':len(decoded),'sourceFrames':len(reference)},'pipelineRegression':'PASS' if all(r['codecDeltaDb']>=-.5 and r['outputRms']>.001 and r['originalSubstitutionCheck']!='FAIL' for r in records) else 'FAIL','modelQualityApproval':'PENDING','limits':['One attributed evaluation remix, not a multi-song baseline','Metrics do not replace listening for vocal leakage and seams','Original model PCM is the pipeline regression reference, not ground-truth accompaniment'],'modelManifestHash':hashlib.sha256((args.generation/'instrumental/manifest.json').read_bytes()).hexdigest()}
    (args.output/'quality.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if report['pipelineRegression'] != 'PASS': raise SystemExit(1)

if __name__=='__main__':main()
