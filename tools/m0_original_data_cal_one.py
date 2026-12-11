"""One ordinary small source write at a time, short observer calibration only."""
import ast,os,pathlib
assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ.get("WBD_ORIGINAL_CAL_SPARSE_WRITES")=="1"
d=pathlib.Path("tools/m0_w2_direct_batch.py");t=pathlib.Path("tools/m0_winxdp_pressure_tcp.py")
def one(s,a,b):
    assert s.count(a)==1,("TARGET_SINGLE_DATA_CAL_ANCHOR",a[:85],s.count(a));return s.replace(a,b)
s=d.read_text(encoding="utf-8")
mark='        "WBD_W3_ORIGINAL_CAL="+str(int(ORIGINAL_CAL)),\n'
s=one(s,mark,mark+'        "WBD_ORIGINAL_CAL_SPARSE_WRITES="+str(int(os.environ.get("WBD_ORIGINAL_CAL_SPARSE_WRITES")=="1")),\n')
line=next(l for l in s.splitlines() if 'b.spawn(key,b.ORIGIN,["env","WBD_DIRECT_BATCH="+SCENE' in l and '"WBD_W3_UP_PROBE300="' in l)
s=one(s,line+"\n",line.replace(',sys.executable,b.ROOT/',',"WBD_ORIGINAL_CAL_SPARSE_WRITES="+os.environ.get("WBD_ORIGINAL_CAL_SPARSE_WRITES","0"),sys.executable,b.ROOT/')+"\n")
ast.parse(s);d.write_bytes(s.encode("utf-8"))
s=t.read_text(encoding="utf-8")
s=one(s,"        app_diag=None\n        try:\n", """        app_diag=None
        sparse=send and not windows and os.environ.get("WBD_ORIGINAL_CAL_SPARSE_WRITES")=="1"
        if sparse and (receive or seconds!=12 or rate!=2 or not app_pacing or pressure or long_tcp):
            raise ValueError("selected-data calibration requires only the real paced short Linux sender")
        write_block=BLOCK[:421] if sparse else BLOCK
        fresh_due=start
        try:
""")
s=one(s,'                    if app_pacing and rate:\n',
        '                    if sparse:\n'
        '                        left=fresh_due-clock()\n'
        '                        if left>0:time.sleep(min(left,.025));continue\n'
        '                    if app_pacing and rate:\n')
s=one(s,'                    try:n=sock.send(BLOCK)\n',
        '                    try:n=sock.send(write_block)\n')
s=one(s,'                    result["sent"]+=n;h.update(BLOCK[:n])\n',
        '                    result["sent"]+=n;h.update(write_block[:n])\n'
        '                    if sparse:fresh_due=clock()+.65\n')
ast.parse(s);t.write_bytes(s.encode("utf-8"))
print("WBD_ORIGINAL_SINGLE_DATA_CAL 421_bytes minimum_gap_ms=650 rate_comparison=0")
