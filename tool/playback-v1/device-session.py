#!/usr/bin/env python3
"""Scoped awake settings for an explicitly authorized physical-device test session."""
import argparse,json,subprocess
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('device');p.add_argument('action',choices=['start','status','restore']);a=p.parse_args()
root=Path(__file__).resolve().parents[2]/'artifacts/playback-v1';root.mkdir(parents=True,exist_ok=True)
state=root/('device-session-'+a.device.replace(':','-')+'.json')
def adb(*args):return subprocess.check_output(['adb','-s',a.device,*args],text=True).strip()
def read(namespace,key):return adb('shell','settings','get',namespace,key)
changes=[('global','stay_on_while_plugged_in','7'),('system','screen_off_timeout','86400000')]
if a.action=='start':
    if not state.exists() or json.loads(state.read_text()).get('restored'):
        state.write_text(json.dumps({'device':a.device,'original':[{'namespace':n,'key':k,'value':read(n,k),'applied':v} for n,k,v in changes],'restored':False},indent=2)+'\n')
    for n,k,v in changes:adb('shell','settings','put',n,k,v)
    adb('shell','input','keyevent','KEYCODE_WAKEUP')
    print('Test-session awake settings applied; security lock unchanged.')
if a.action=='restore':
    saved=json.loads(state.read_text())
    for item in saved['original']:
        if read(item['namespace'],item['key'])==item['applied']:
            operation=['delete',item['namespace'],item['key']] if item['value']=='null' else ['put',item['namespace'],item['key'],item['value']]
            adb('shell','settings',*operation)
    saved['restored']=True;state.write_text(json.dumps(saved,indent=2)+'\n');print('Original settings restored where session still owned the value.')
print(json.dumps({k:read(n,k) for n,k,_ in changes}))
print('\n'.join(l.strip() for l in adb('shell','dumpsys','power').splitlines() if 'mWakefulness=' in l or 'mStayOn=' in l))
