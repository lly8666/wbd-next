"""Offline original logs only: align same-host receiver app gap with both owner snapshots.
No inference of actual wire transmission from generation/ACK counters."""
import json,pathlib,re,sys
root=pathlib.Path(sys.argv[1])
sources={"16708561627":"bf3c574d9994b7a8c83e84d43008249bb08c60ee","16708141825":"bf3c574d9994b7a8c83e84d43008249bb08c60ee","16710911484":"630e21be899199f517bd6671fc8d1428e3d8b062"}
def emit(x):print(json.dumps(x,separators=(",",":")),flush=True)
def snapshots(path,lo,hi,base):
    out=[]
    for l in path.read_text(errors="replace").splitlines():
        m=re.search(r"(WBD_M0_TCP_(?:INFO|DETAIL|OWNER|FLOW)|WBD_M0_PAWS|WBD_M0_RATE_SAMPLE|WBD_M0_SACK_MERGE|WBD_M0_ACK2|WBD_M0_BBR1\w*) wall_ns=(\d+)",l)
        if not m:continue
        wall=int(m[2])/1e9
        if lo<=wall<=hi:out.append({"s":round(wall-base,3),"kind":m[1],"line":l[m.start():]})
    return out
long=0
for aid,source in sources.items():
    result=sorted((root/aid).rglob("result.json"))
    assert len(result)==4,(aid,result)
    for path in result:
        x=json.loads(path.read_text())
        assert x["source_sha"]==source and x["status"]=="MEASURED_EXACT"
        tx,rx=x["tx"],x["rx"]
        assert tx["sent"]==rx["received"]>0 and tx["tx_sha256"]==rx["rx_sha256"] and rx["rx_end"]=="eof"
        gaps=[g for g in rx["rx_gap_episodes_ge_200ms"] if g["steady_clipped_duration_s"]>=5]
        emit({"kind":"arm","artifact":aid,"arm":path.parent.name,"carrier":x["carrier"],"direction":x["direction"],"source":source,"goodput":x["steady_mbps"],"max_gap":x["max_steady_gap_s"],"gaps5":len(gaps),"sha_exact":True})
        for g in gaps:
            long+=1
            base=rx["window_start_unix"]
            lo,hi=base+g["start_s"]-2,base+g["end_s"]+2
            timeline={role:snapshots(path.parent/(role+".log"),lo,hi,base) for role in ("client","server")}
            coverage={role:{"rows":len(v),"first_s":min((z["s"] for z in v),default=None),"last_s":max((z["s"] for z in v),default=None)} for role,v in timeline.items()}
            # Keep all actual sampled snapshots, including local and Middle;
            # explicit absence remains absence, not reconstructed events.
            emit({"kind":"gap","artifact":aid,"arm":path.parent.name,"carrier":x["carrier"],"sender":x["sender"],"receiver_window_unix":base,"gap":g,"coverage":coverage,"timeline":timeline})
assert long>=2,("historical x86 RAW and L4 >=5s gaps expected",long)
emit({"kind":"audit_done","zip_digests_verified_by_workflow":True,"arms":12,"long_gaps":long,"limit":"1s owner samples only, not exact carrier copy/arrival causal proof"})
