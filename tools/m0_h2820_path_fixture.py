"""H2820 add matched lifetime/measurement-window path counters to the generated fixture."""
import ast
import pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2820_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('            route4_keys=[];route4_ambiguities=[]',
   '            route4_keys=[];route4_ambiguities=[]\n            path_scope=None')
rw('                    f=(d/"client.log").open("w");p=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=f,stderr=subprocess.STDOUT,text=True,cwd=h.BIN,env=env)',
'''                    port=args[args.index("--source-port")+1]
                    path_scope=(physical,peer,port)
                    row["path_census"]={}
                    def path_count(action):
                        return json.loads(h.wsl("python3",h.wpath(root/"tools/m0_h2820_path_census.py"),action,*path_scope))
                    def adapter_stats():
                        raw=h.ps("Get-NetAdapter -InterfaceIndex "+str(idx)+" | Get-NetAdapterStatistics | Select-Object ReceivedBytes,SentBytes,ReceivedUnicastPackets,SentUnicastPackets,ReceivedDiscardedPackets,OutboundDiscardedPackets,ReceivedPacketErrors,OutboundPacketErrors | ConvertTo-Json -Compress")
                        return json.loads(raw)
                    row["path_census"]["open"]=path_count("open")
                    try:row["path_census"]["win_adapter_open"]=adapter_stats()
                    except Exception as exc:row["path_census"]["win_adapter_open_error"]=type(exc).__name__
                    f=(d/"client.log").open("w");p=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=f,stderr=subprocess.STDOUT,text=True,cwd=h.BIN,env=env)''')
rw('                        row["long_qdisc_stable_before_tcp"]=stable',
   '                        row["long_qdisc_stable_before_tcp"]=stable\n                        row["path_census"]["before_business"]=path_count("snap")')
rw('                            before=row["netem_before"];after=path_cmd("snapshot") if ROUTED_L4 else h.snapshot();row["netem_after"]=after',
   '                            before=row["netem_before"];after=path_cmd("snapshot") if ROUTED_L4 else h.snapshot();row["netem_after"]=after\n                            if path_scope:row["path_census"]["after_business"]=path_count("snap")')
rw('                    row["peer_drain_seconds"]=time.monotonic()-t',
'''                    row["peer_drain_seconds"]=time.monotonic()-t
                    if path_scope:
                        try:
                            row["path_census"]["after_peer_drain"]=path_count("snap")
                            # Keep original clear/Stop behavior. Record any residual
                            # qdisc backlog rather than silently claiming it left.
                        except Exception as exc:row["path_census"]["drain_error"]=type(exc).__name__''')
rw('                if started:\n                    try:row["server"]=h.control("server","/stop")\n                    except Exception as e:row["server_error"]=repr(e)',
'''                if started:
                    try:row["server"]=h.control("server","/stop")
                    except Exception as e:row["server_error"]=repr(e)
                if path_scope:
                    try:
                        row["path_census"]["after_both_stop"]=path_count("snap")
                        try:row["path_census"]["win_adapter_stop"]=adapter_stats()
                        except Exception as exc:row["path_census"]["win_adapter_stop_error"]=type(exc).__name__
                    except Exception as exc:row["path_census"]["stop_error"]=type(exc).__name__
                    finally:
                        try:row["path_census"]["closed"]=path_count("close")
                        except Exception as exc:row["path_census"]["close_error"]=type(exc).__name__''')
rw('                    safe["transport_last"]={}',
'''                    safe["path_census"]=row.get("path_census")
                    if safe["verified"]:
                        pc=safe["path_census"] or {}
                        required=("open","before_business","after_business","after_peer_drain","after_both_stop")
                        safe["path_census_qualified"]=all(k in pc for k in required) and len(pc.get("closed",{}))==3 and all(pc["closed"].values())
                        safe["path_census_delta"]={}
                        if safe["path_census_qualified"]:
                            for window,lo,hi in (("lifetime","open","after_both_stop"),("business","before_business","after_business"),("including_peer_drain","before_business","after_peer_drain")):
                                a,b=pc[lo]["counters"],pc[hi]["counters"]
                                safe["path_census_delta"][window]={k:{f:b[k][f]-a[k][f] for f in ("packets","bytes")} for k in a}
                            # Qdisc sent packet count and IP hooks can have different
                            # units after GRO/GSO; do not infer packet identity.
                            safe["path_census_qualified"]=all(v>=0 for w in safe["path_census_delta"].values() for stage in w.values() for v in stage.values())
                    safe["transport_last"]={}''')
ast.parse(s);p.write_bytes(s.encode("utf-8"))
print("WBD_H2820_PATH_CENSUS_GENERATED")
