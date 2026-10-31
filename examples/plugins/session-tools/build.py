#!/usr/bin/env python3
"""Package the platform-independent control example; no native compilation."""
import json,subprocess,sys
from pathlib import Path
HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[2]
OUTPUT=ROOT/'target/plugin-pipeline/session-tools'
OUTPUT.mkdir(parents=True,exist_ok=True)
(OUTPUT/'panel.html').write_text((HERE/'panel.html').read_text().replace('__SDK__',(ROOT/'packages/plugin-sdk/src/panel.js').read_text()))
subprocess.run([sys.executable,str(ROOT/'tool/plugin-pipeline/pack.py'),str(HERE/'plugin.json'),str(OUTPUT/'session-tools-universal.mbplugin'),'--file',f'panel.html={OUTPUT}/panel.html'],check=True)
