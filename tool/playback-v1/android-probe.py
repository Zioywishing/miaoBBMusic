#!/usr/bin/env python3
"""Operate only the app's debug probe and its observed consent dialogs."""
import argparse
import json
import urllib.request
from pathlib import Path
import re
import subprocess
import time
import xml.etree.ElementTree as ET

ROOT=Path(__file__).resolve().parents[2]
PACKAGE='com.miaobb.music.miaobbmusic_mobile.mediaprobe'
ACTIVITY='com.miaobb.music.miaobbmusic_mobile.'

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('device')
    parser.add_argument('action',choices=['install','capture','stop','connect'])
    parser.add_argument('--output',type=Path)
    args=parser.parse_args()
    adb=['adb','-s',args.device]
    def call(*items,check=True):return subprocess.run(adb+list(items),check=check,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    def consent(labels, required):
        call('shell','uiautomator','dump','/sdcard/miaobb-probe-window.xml')
        xml=call('shell','cat','/sdcard/miaobb-probe-window.xml').stdout
        tree=ET.fromstring(xml)
        if required not in xml:return False
        for node in tree.iter('node'):
            if node.get('text') in labels and node.get('enabled')=='true':
                x1,y1,x2,y2=map(int,re.findall(r'\d+',node.get('bounds')))
                call('shell','input','tap',str((x1+x2)//2),str((y1+y2)//2))
                print('Accepted observed probe dialog:',node.get('text'),flush=True)
                return True
        return False
    if args.action=='install':
        process=subprocess.Popen(adb+['install','-r',str(ROOT/'apps/mobile/build/app/outputs/flutter-apk/app-debug.apk')],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
        deadline=time.monotonic()+90
        while process.poll() is None and time.monotonic()<deadline:
            consent(['继续安装'],'miaoBBMusic')
            time.sleep(.2)
        if process.poll() is None:process.terminate()
        print(process.communicate(timeout=10)[0]);raise SystemExit(process.returncode)
    if args.action=='capture':
        call('shell','run-as',PACKAGE,'rm','-f','files/probe-output.s16','files/probe-output-timing.json','files/probe-output-error.txt')
        call('shell','pm','grant',PACKAGE,'android.permission.RECORD_AUDIO')
        call('shell','am','start','-f','0x18000000','-n',PACKAGE+'/'+ACTIVITY+'OutputCaptureActivity','--ez','stop','false')
        for _ in range(8):
            if consent(['立即开始','开始录制','Start now'],'miaoBBMusic'):break
            time.sleep(.3)
        else:raise RuntimeError('Probe capture consent was not observed')
        for _ in range(30):
            size=call('shell','run-as',PACKAGE,'stat','-c','%s','files/probe-output.s16',check=False)
            if size.returncode==0 and int(size.stdout.strip())>0:break
            time.sleep(.2)
        else:raise RuntimeError('Fresh output capture did not start')
        if 'mWakefulness=Awake' not in call('shell','dumpsys','power').stdout:
            raise RuntimeError('Visible measurement requires an awake screen')
    if args.action=='stop':
        call('shell','am','start','-f','0x18000000','-n',PACKAGE+'/'+ACTIVITY+'OutputCaptureActivity','--ez','stop','true')
        time.sleep(1)
        if args.output:
            args.output.parent.mkdir(parents=True,exist_ok=True)
            with args.output.open('wb') as output:
                subprocess.run(adb+['exec-out','run-as',PACKAGE,'cat','files/probe-output.s16'],stdout=output,check=True)
            timing=call('exec-out','run-as',PACKAGE,'cat','files/probe-output-timing.json',check=False)
            if timing.returncode==0:args.output.with_suffix('.timing.json').write_text(timing.stdout)
    if args.action=='connect':
        call('shell','input','keyevent','KEYCODE_WAKEUP')
        call('shell','wm','dismiss-keyguard')
        policy=call('shell','dumpsys','window','policy').stdout
        if re.search(r'(?m)^\s+showing=true$',policy) and re.search(r'(?m)^\s+secure=true$',policy):
            raise RuntimeError('Device is securely locked; unlock on the device before visible playback tests')
        call('reverse','tcp:18765','tcp:18765')
        call('shell','am','start','-n',PACKAGE+'/'+ACTIVITY+'ProbePlayerActivity')
        for _ in range(30):
            pid=call('shell','pidof',PACKAGE,check=False).stdout.strip()
            if pid and 'webview_devtools_remote_'+pid in call('shell','cat','/proc/net/unix').stdout:break
            time.sleep(.2)
        else:raise RuntimeError('Probe WebView unavailable')
        call('forward','tcp:9228','localabstract:webview_devtools_remote_'+pid)
        for _ in range(40):
            try:
                targets=json.load(urllib.request.urlopen('http://127.0.0.1:9228/json/list',timeout=2))
                attached=[t for t in targets if (lambda d:d.get('attached') and d.get('visible') and d.get('width',0)>0 and d.get('height',0)>0)(json.loads(t.get('description','{}')))]
                if len(attached)==1:break
            except Exception:pass
            time.sleep(.2)
        else:raise RuntimeError('Exactly one attached visible probe WebView required')
        print('Probe CDP ready',pid,'attached target',attached[0]['id'])

if __name__=='__main__':main()
