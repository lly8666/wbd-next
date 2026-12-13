import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:100],s.count(a))
    s=s.replace(a,b)
rw('                    row["load_start_unix"]=time.time()',
'''                    if os.environ.get("H2830_CAPTURE")=="1":
                        for side,space,dev,way in (("ack-tx",h.S,"wan0","out"),("ack-rx",h.C,"wan0","in")):
                            capture.append(h.spawn(space,d/("h2830-"+side+".log"),"sh","-c",'sleep 8; exec timeout -s INT 10 "$@"',"capture","tcpdump","-n","-Q",way,"-B","16384","-s","96","-i",dev,"-w",str(d/("h2830-"+side+".pcap")),"tcp and src host 10.248.82.2 and dst host 10.248.81.2 and src port 443"))
                    row["load_start_unix"]=time.time()''')
rw('                    row["outer_arrival_ledger"]=ledger(d)',
'''                    row["outer_arrival_ledger"]=ledger(d)
                    from m0_h2831_ack_ledger import correlate
                    row["ack_ledger"]=correlate(d)''')
ast.parse(s)
p.write_text(s)
