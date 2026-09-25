#!/usr/bin/env python3
"""Build an attributed evaluation remix from licensed real stems. Requires NumPy."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import wave
import zipfile
import numpy as np

RATE=44100

def decode(path):
    data=subprocess.check_output(['ffmpeg','-hide_banner','-loglevel','error','-i',str(path),'-ar',str(RATE),'-ac','2','-f','f32le','pipe:1'])
    return np.frombuffer(data,dtype='<f4').reshape(-1,2).copy()

def write(path,audio):
    with wave.open(str(path),'wb') as file:
        file.setnchannels(2);file.setsampwidth(2);file.setframerate(RATE)
        file.writeframes(np.rint(np.clip(audio,-1,1)*32767).astype('<i2').tobytes())


def main():
    parser=argparse.ArgumentParser();parser.add_argument('sources',type=Path);parser.add_argument('output',type=Path);args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    stems=args.output/'source-stems';stems.mkdir()
    names=['bass','drums','gitar1','gitar2','strings','synth']
    with zipfile.ZipFile(args.sources/'hansatom_-_Rich.zip') as archive:
        for name in names:
            (stems/(name+'.mp3')).write_bytes(archive.read('stems/'+name+'.mp3'))
    instrumental=np.zeros((1,2),dtype=np.float64)
    for name in names:
        stem=decode(stems/(name+'.mp3'))
        if len(stem)>len(instrumental):instrumental=np.pad(instrumental,((0,len(stem)-len(instrumental)),(0,0)))
        instrumental[:len(stem)]+=stem
    vocal=decode(args.sources/'adisa_-_Rich.mp3')
    length=max(len(vocal),len(instrumental))
    instrumental=np.pad(instrumental,((0,length-len(instrumental)),(0,0)))
    vocal=np.pad(vocal,((0,length-len(vocal)),(0,0)))
    instrumental_gain=.10/np.sqrt(np.mean(instrumental**2))
    vocal_gain=.07/np.sqrt(np.mean(vocal**2))
    instrumental*=instrumental_gain;vocal*=vocal_gain
    peak=float(np.max(np.abs(instrumental+vocal)));gain=min(1,.95/peak)
    instrumental*=gain;vocal*=gain
    for name,signal in [('reference-instrumental',instrumental),('reference-vocal',vocal),('mixture',instrumental+vocal)]:write(args.output/(name+'.wav'),signal)
    clips=[]
    for index,start in enumerate([10,40,70,100,130]):
        clip={'id':f'rich-{index+1}','startSeconds':start,'durationSeconds':30}
        clips.append(clip)
    manifest={'id':'ccmixter-rich-evaluation-remix-v1','sourceAttribution':'Hans Atom (Rich stems) and Adisa McKenzie (Rich vocals), CC BY 3.0; see docs/playback-v1/test-media-attribution.md','sampleRate':RATE,'channels':2,'frames':length,'durationSeconds':length/RATE,'mixing':{'instrumentalGain':float(instrumental_gain),'vocalGain':float(vocal_gain),'commonGain':gain,'vocalOffsetFrames':0,'excludedStems':['choir','vocoder'],'note':'New evaluation remix; not the artist-released mix'},'clips':clips,'files':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in args.output.glob('*.wav')},'sources':{p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in args.sources.iterdir() if p.suffix in ['.zip','.mp3']}}
    (args.output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');print(json.dumps({k:manifest[k] for k in ['id','frames','durationSeconds']}))

if __name__=='__main__':main()
