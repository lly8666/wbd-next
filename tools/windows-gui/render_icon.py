"""Render the source mark: Inkscape and Pillow, no build-time dependency."""
from pathlib import Path
import io
import struct
import subprocess

from PIL import Image

here=Path(__file__).resolve().parent
frames=[]
for size in (16,20,24,32,40,48,64,96,128,256):
    png=subprocess.check_output(["inkscape",str(here/"wbd.svg"),"--export-type=png",
        "--export-filename=-","--export-width="+str(size*4)],stderr=subprocess.DEVNULL)
    with Image.open(io.BytesIO(png)) as source:
        frame=source.convert("RGBA").resize((size,size),Image.Resampling.LANCZOS)
    data=io.BytesIO()
    frame.save(data,format="PNG",optimize=True)
    frames.append((size,data.getvalue()))
offset=6+16*len(frames)
parts=[struct.pack("<HHH",0,1,len(frames))]
for size,data in frames:
    parts.append(struct.pack("<BBBBHHII",size%256,size%256,0,0,1,32,len(data),offset))
    offset+=len(data)
(here/"wbd.ico").write_bytes(b"".join(parts+[data for _,data in frames]))
