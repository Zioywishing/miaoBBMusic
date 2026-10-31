#!/usr/bin/env python3
"""Compatibility build entry for the independent separation plugin backend."""
import subprocess
import sys
from pathlib import Path
root=Path(__file__).resolve().parents[1]
subprocess.run([sys.executable,str(root/'plugins/separation/tool/build.py'),'android-arm64','--backend-only'],check=True)
