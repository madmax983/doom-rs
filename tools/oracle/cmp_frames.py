#!/usr/bin/env python3
"""Compare doom-rs and Chocolate Doom frame dumps pixel by pixel.

Usage: cmp_frames.py OURS_DIR CHOCO_DIR SCREENBLOCKS [TIC_OFFSET]

Both directories hold `shot_NNNNN.raw` files (320x200 palette indices):
doom-app writes them with `--capture-dir`, the oracle with CHOCO_SHOT_DIR
(renderer-dump.patch). Compares the 3D view window for SCREENBLOCKS and, when
that leaves room for it, the status bar (rows 168-199); not the border.
Prints one "tic view_pixels bar_pixels" line per Chocolate frame, with the
number of pixels that differ in each.
"""
import sys,os
import numpy as np
od,cd,blocks=sys.argv[1],sys.argv[2],int(sys.argv[3]); off=int(sys.argv[4]) if len(sys.argv)>4 else 0
if blocks>=11: x0,y0,w,h=0,0,320,200
elif blocks==10: x0,y0,w,h=0,0,320,168
else:
    w=blocks*32; h=(blocks*168//10)&~7; x0=(320-w)//2; y0=(168-h)//2
for f in sorted(os.listdir(cd)):
    n=int(f[5:10]); o=f"{od}/shot_{n+off:05d}.raw"
    if not os.path.exists(o): continue
    a=np.fromfile(o,np.uint8).reshape(200,320)
    b=np.fromfile(f"{cd}/{f}",np.uint8).reshape(200,320)
    diff=a!=b
    view=int(diff[y0:y0+h,x0:x0+w].sum())
    bar=int(diff[168:].sum()) if blocks<11 else 0
    print(n,view,bar)
