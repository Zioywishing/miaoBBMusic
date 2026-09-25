#!/usr/bin/env python3
"""Build a reproducible, attributed reference remix from explicitly selected real stems."""
import argparse, hashlib, importlib.util, json
from pathlib import Path
import numpy as np
import zipfile
spec=importlib.util.spec_from_file_location('quality_media',Path(__file__).with_name('prepare-quality-media.py'))
media=importlib.util.module_from_spec(spec);spec.loader.exec_module(media)
p=argparse.ArgumentParser();p.add_argument('recipe',type=Path);p.add_argument('output',type=Path);a=p.parse_args()
recipe=json.loads(a.recipe.read_text());base=a.recipe.parent
if not recipe.get('attribution') or not recipe.get('id'):raise ValueError('attribution and dataset identity are required')
a.output.mkdir(parents=True,exist_ok=False);staged=a.output/'selected-stems';staged.mkdir()
source_hashes={};selected=[]
def resolve(item):
 source=(base/item['source']).resolve();source_hashes[str(source)]=hashlib.sha256(source.read_bytes()).hexdigest()
 if 'member' not in item:return source
 with zipfile.ZipFile(source) as archive:data=archive.read(item['member'])
 target=staged/(str(len(selected))+'-'+Path(item['member']).name);target.write_bytes(data)
 selected.append({'source':str(source),'member':item['member'],'sha256':hashlib.sha256(data).hexdigest()})
 return target
def combine(items):
 signal=np.zeros((1,2),dtype=np.float64)
 for item in items:
  decoded=media.decode(resolve(item))
  if len(decoded)>len(signal):signal=np.pad(signal,((0,len(decoded)-len(signal)),(0,0)))
  signal[:len(decoded)]+=decoded
 return signal
instrumental=combine(recipe['instrumental']);vocal=combine(recipe['vocal'])
length=max(len(instrumental),len(vocal));instrumental=np.pad(instrumental,((0,length-len(instrumental)),(0,0)));vocal=np.pad(vocal,((0,length-len(vocal)),(0,0)))
irms=float(np.sqrt(np.mean(instrumental**2)));vrms=float(np.sqrt(np.mean(vocal**2)))
if min(irms,vrms)<1e-5:raise ValueError('silent reference source')
ig=.10/irms;vg=.07/vrms;instrumental*=ig;vocal*=vg
common=min(1,.95/float(np.max(np.abs(instrumental+vocal))));instrumental*=common;vocal*=common
for name,signal in [('reference-instrumental',instrumental),('reference-vocal',vocal),('mixture',instrumental+vocal)]:media.write(a.output/(name+'.wav'),signal)
manifest={'id':recipe['id'],'sourceAttribution':recipe['attribution'],'sampleRate':44100,'channels':2,'frames':length,'durationSeconds':length/44100,'mixing':{'instrumentalGain':ig,'vocalGain':vg,'commonGain':common,'vocalOffsetFrames':0,'note':'New reference evaluation remix; not the artist-released arrangement'},'recipe':recipe,'selectedArchiveMembers':selected,'sources':source_hashes,'clips':[{'id':recipe['id']+'-'+str(i+1),'startSeconds':start,'durationSeconds':30}for i,start in enumerate([10,40,70,100,130]) if start+30<=length/44100],'files':{f.name:hashlib.sha256(f.read_bytes()).hexdigest()for f in a.output.glob('*.wav')}}
(a.output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');print(json.dumps({'id':manifest['id'],'durationSeconds':manifest['durationSeconds'],'frames':length}))
