#!/usr/bin/env python3
"""Repeatable OS-clock A/V marker gate; neither release nor physical I/O gate."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import subprocess
import threading
import uuid

ROOT=Path(__file__).resolve().parents[2]


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('platform',choices=['desktop','android'])
    parser.add_argument('--device')
    parser.add_argument('--codec',choices=['aac','flac'],default='aac')
    parser.add_argument('--seconds',type=int,default=12)
    args=parser.parse_args()
    if args.platform=='android' and not args.device:parser.error('--device required')
    output=ROOT/'artifacts/playback-v1'/('sync-'+datetime.now(timezone.utc).isoformat().replace(':','-'))
    output.mkdir(parents=True)
    source=ROOT/'apps/web/src/playback/SegmentedPlayback.ts'
    source_hash=hashlib.sha256(source.read_bytes()).hexdigest()
    visibility=None; visibility_log=None
    if args.platform=='android':
        visibility_log=(output/'visibility-monitor.log').open('w')
        visibility=subprocess.Popen(['python3',str(ROOT/'tool/playback-v1/watch-visible-device.py'),args.device,str(output)],stdout=visibility_log,stderr=subprocess.STDOUT)
    records=[]; sink_id=None; topology_stop=threading.Event(); topology_thread=None
    def run(label, command, env=None):
        with (output/(label+'.log')).open('w') as log:
            result=subprocess.run(command,cwd=ROOT,env={**os.environ,**(env or {})},stdout=log,stderr=subprocess.STDOUT)
        if result.returncode:print(label,'exit',result.returncode,flush=True)
        return result.returncode
    def control(action,destination=None):
        command=['python3','tool/playback-v1/android-probe.py',args.device,action]
        if destination:command+=['--output',str(destination/'output.s16')]
        return run(action+'-'+uuid.uuid4().hex[:8],command)
    try:
        media=output/'media'
        if run('generate',['python3','tool/playback-v1/generate-media.py',str(media),'--sync','--duration',str(max(18,args.seconds+3)),'--codec',args.codec]):raise RuntimeError('generation failed')
        environment={'MIAOBB_AV_SYNC':'1','MIAOBB_M0_MEDIA':str(media)}
        if args.platform=='desktop':
            sink='miaobb_sync_'+uuid.uuid4().hex[:8]
            if run('sink',['pw-cli','create-node','adapter',f'{{ factory.name=support.null-audio-sink node.name={sink} media.class=Audio/Sink object.linger=true node.virtual=true priority.session=0 audio.position=[ FL FR ] }}']):raise RuntimeError('isolated sink unavailable')
            sink_id=next(n['id'] for n in json.loads(subprocess.check_output(['pw-dump'])) if n.get('info',{}).get('props',{}).get('node.name')==sink)
            environment['PULSE_SINK']=sink
            def watch_topology():
                with (output/'audio-topology.jsonl').open('w') as log:
                    while not topology_stop.is_set():
                        try:
                            nodes=json.loads(subprocess.check_output(['pw-dump'],timeout=3))
                            ids={n['info']['output-node-id'] for n in nodes if n.get('type','').endswith(':Link') and n.get('info',{}).get('input-node-id')==sink_id}
                            streams=[{'id':n['id'],'props':n.get('info',{}).get('props',{})} for n in nodes if n['id'] in ids]
                            log.write(json.dumps({'time':datetime.now(timezone.utc).isoformat(),'streams':streams})+'\n');log.flush()
                        except Exception as error:
                            log.write(json.dumps({'error':str(error)})+'\n');log.flush()
                        topology_stop.wait(1)
            topology_thread=threading.Thread(target=watch_topology,daemon=True);topology_thread.start()
        else:
            environment.update(MIAOBB_PROBE_PORT='18765',MIAOBB_PROBE_CDP='http://127.0.0.1:9228')
        for name,offset in [('baseline','0'),('offset','0.5')]:
            destination=output/name;destination.mkdir()
            if args.platform=='android':
                if control('connect') or control('capture'):raise RuntimeError('capture startup failed')
            try:
                code=run(name,['node','apps/desktop/cdp/run-mse-probe.mjs'],{**environment,'MIAOBB_AV_OFFSET':offset,'MIAOBB_SYNC_SECONDS':str(args.seconds if name=='baseline' else 12),'MIAOBB_M0_OUTPUT':str(destination)})
                if code:raise RuntimeError('displayed frame probe failed')
            finally:
                if args.platform=='android' and control('stop',destination):raise RuntimeError('capture cleanup failed')
            code=run(name+'-measure',['python3','tool/playback-v1/verify-av-sync.py',str(destination)])
            report=json.loads((destination/'av-sync.json').read_text())
            passed=code==0 and report['status']=='PASS' and len(report.get('pairs',[]))>=args.seconds-3 if name=='baseline' else code==1 and report['status']=='FAIL' and report.get('p95Ms',0)>400
            records.append({'id':name,'status':'PASS' if passed else 'FAIL','measurement':report})
            if not passed:raise RuntimeError(name+' gate failed')
        if hashlib.sha256(source.read_bytes()).hexdigest()!=source_hash:raise RuntimeError('controller changed during measurement')
        delta=records[1]['measurement']['p95Ms']-records[0]['measurement']['p95Ms']
        if abs(delta-500)>60:raise RuntimeError('measured injection differs from 500ms beyond calibration tolerance')
    except Exception as error:
        records.append({'id':'runner','status':'FAIL','error':str(error)})
    finally:
        topology_stop.set()
        if topology_thread is not None:topology_thread.join(timeout=5)
        if sink_id is not None:run('sink-cleanup',['pw-cli','destroy',str(sink_id)])
        (output/'results.json').write_text(json.dumps({'scope':'M0 OS-clock markers','platform':args.platform,'codec':args.codec,'controllerHash':source_hash,'records':records,'releaseAcceptance':'NOT_RUN'},indent=2)+'\n')
        if visibility is not None:
            try:
                visibility.wait(timeout=10)
                visible=json.loads((output/'device-visibility-result.json').read_text())
                records.append({'id':'visible-display','status':visible['status'],'audit':visible})
            except Exception as error:
                visibility.terminate();records.append({'id':'visible-display','status':'FAIL','error':str(error)})
            finally:visibility_log.close()
            (output/'results.json').write_text(json.dumps({'scope':'M0 OS-clock markers','platform':args.platform,'codec':args.codec,'controllerHash':source_hash,'records':records,'releaseAcceptance':'NOT_RUN'},indent=2)+'\n')
        print('Evidence:',output,flush=True)
    return 0 if len(records)==(3 if args.platform=='android' else 2) and all(r['status']=='PASS' for r in records) else 1

if __name__=='__main__':raise SystemExit(main())
