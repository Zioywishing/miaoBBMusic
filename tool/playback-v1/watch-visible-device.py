#!/usr/bin/env python3
"""Audit physical-device display state throughout a running sync gate."""
import argparse,json,subprocess,time,urllib.request
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('device');p.add_argument('gate',type=Path);a=p.parse_args()
rows=[]
while True:
    row={'wallMs':time.time()*1000}
    try:
        power=subprocess.check_output(['adb','-s',a.device,'shell','dumpsys','power'],text=True,timeout=5)
        targets=json.load(urllib.request.urlopen('http://127.0.0.1:9228/json/list',timeout=3))
        descriptions=[json.loads(t.get('description','{}')) for t in targets]
        row.update(awake='mWakefulness=Awake' in power,stayOn='mStayOn=true' in power,visible=sum(bool(d.get('attached') and d.get('visible') and d.get('width',0)>0 and d.get('height',0)>0) for d in descriptions))
    except Exception as error:row['error']=str(error)
    rows.append(row)
    (a.gate/'device-visibility.json').write_text(json.dumps(rows,indent=2)+'\n')
    if (a.gate/'results.json').exists():break
    time.sleep(3)
result=json.loads((a.gate/'results.json').read_text());records=[]
for run in result['records']:
    pairs=run.get('measurement',{}).get('pairs',[])
    if not pairs:continue
    first,last=pairs[0]['videoWallMs'],pairs[-1]['videoWallMs']
    relevant=[r for r in rows if first<=r['wallMs']<=last]
    passed=bool(relevant) and rows[0]['wallMs']<=first and rows[-1]['wallMs']>=last and all(r.get('awake') and r.get('visible')==1 for r in relevant)
    passed=passed and len(relevant)>=max(1,int((last-first)/4000)-1)
    records.append({'id':run['id'],'status':'PASS' if passed else 'FAIL','samples':len(relevant),'firstMediaMs':first,'lastMediaMs':last})
report={'scope':'display power plus attached visible WebView audit; not external photometry','records':records,'status':'PASS' if len(records)==2 and all(r['status']=='PASS' for r in records) else 'FAIL'}
(a.gate/'device-visibility-result.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report))
