"""H3298 exact Android flow-fair uplink admission/service crossover."""
import json,os,re,sys,struct,socket
from pathlib import Path
def fields(line):
    return dict(re.findall(r'([A-Za-z_][A-Za-z0-9_]*)=([^\s]+)',line))
def get(log,tag):
    return [fields(x) for x in log.splitlines() if tag+" " in x]
def tuple_id(lease,src_port,dst_port):
    key=bytes([17])+socket.inet_aton(lease)+socket.inet_aton("198.19.79.2")+struct.pack("!HH",src_port,dst_port)
    assert len(key)==13
    h=0xcbf29ce484222325
    for b in key:h=((h^b)*0x100000001b3)&((1<<64)-1)
    return str(h)
def witness(log,a,b,carrier,role):
    for tag,on in [("H3296_FAIR_ADMISSION",a),("H3297_FAIR_ELASTIC_SERVICE",b)]:
        start=get(log,tag+"_START");stop=get(log,tag+"_STOP")
        if on:
            assert start and all(x["role"]==role and x["carrier"]==carrier for x in start),start
            assert stop and all(x["consistent"]=="true" for x in stop),stop
        else:assert not start and not stop,(tag,start,stop)
    age=get(log,"H3296_QUEUE_AGE_STOP");inv=get(log,"H3296_QUEUE_AGE_SUMMARY")
    assert age and inv and all(x["pending_consistent"]=="true" for x in age) and all(x["inventory_consistent"]=="true" for x in inv)
    return dict(admission=get(log,"H3296_FAIR_ADMISSION_STOP"),service=get(log,"H3297_FAIR_ELASTIC_SERVICE_STOP"),age=age,inventory=inv,refusal=get(log,"H3296_QUEUE_AGE_REFUSAL_STOP"))
def parse(root,profile,direction,arm):
    d=root/f"{profile}-{direction}-{arm}";a=int(arm[1]);b=int(arm[3]);carrier="normal" if profile=="normal4" else "game2"
    client=(d/"android-root-client.log").read_text(errors="replace");server=(d/"linux-server.log").read_text(errors="replace")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in client
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in server
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO|H3288_SPARSE_ISOLATION_OWNER_START",client+server)
    expected={"WBD_H3296_FAIR_ADMISSION":str(a),"WBD_H3297_FAIR_ELASTIC_SERVICE":str(b),"WBD_H3296_QUEUE_AGE":"1","WBD_M0_RX_PACKET_STATS":"1"}
    e=json.loads((d/"h3261-selector.json").read_text());assert e["client"]==expected and e["server_actual"]==dict(expected,WBD_H3296_FAIR_ADMISSION="1",WBD_H3297_FAIR_ELASTIC_SERVICE=str(int(carrier=="normal")))
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    cw=witness(client,a,b,carrier,"client")
    sw=witness(server,1,int(carrier=="normal"),carrier,"server")
    m=json.loads((d/"h3246-up/receipt.json").read_text());full=json.loads((root/"result.json").read_text())["direct_cli_business"][d.name]
    assert full["profile"]==profile and full["stop"]["owned_tuns_removed"]
    assert m["tcp_exact"] and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==1
    assert "received" in m["ping"] and len(m["short"]["rows"])==60
    age_by_flow={}
    for kind,port in (("voice",45942),("bulk",45943),("bulk2",45944),("large",45946)):
        id=tuple_id(m["app"]["lease"],m["app"][kind]["local_port"],port)
        age_by_flow[kind]=dict(id=id,samples=[x for x in cw["age"] if x["kind"]=="udp_meta_flow" and x["id"]==id])
    bins=m["origin"]["tcp"][0]["bins"]
    return dict(profile=profile,direction=direction,arm=arm,status="VALID",client=cw,server=sw,source_age_by_flow=age_by_flow,selectors=e,network=net,tcp_mbps=m["tcp_mbps"],tcp_positive_bins=sum(x>0 for x in bins),tcp_last5_bytes=sum(bins[-5:]),tcp_total_bytes=m["tcp_total_bytes"],tcp_formal_bytes=m["tcp_formal_bytes"],voice=m["voice"],bulk=m["bulk"],bulk2=m["bulk2"],large=m["large"],short=m["short"],short_origin=m["short_origin"],ping=m["ping"],cpu=m["cpu"],configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=full["stop"])
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r);print("H3298_ANDROID_FAIR_LEG",json.dumps({k:v for k,v in r.items() if k not in ("client","server","short","short_origin")}),flush=True)
    ok=all(x["status"]=="VALID" for x in rows)
    pair=dict(profile=rows[0]["profile"],qualification=ok)
    if ok:
        comparable=all(min(x[k]["sent"] for x in rows)>=.9*max(x[k]["sent"] for x in rows) for k in ("voice","large","bulk","bulk2"))
        pair.update(offer_comparable=comparable,tcp_mbps=[x["tcp_mbps"] for x in rows],voice_loss_pct=[x["voice"]["loss_pct"] for x in rows],voice_p99=[x["voice"]["echo_rtt_ms"]["99"] for x in rows],bulk_loss_pct=[[x[k]["loss_pct"] for k in ("bulk","bulk2")] for x in rows],short_ok=[sum(y["ok"] for y in x["short"]["rows"]) for x in rows])
        ok &= comparable
    pair["qualification"]=ok
    (root/"h3298-android-uplink-fair-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3298_ANDROID_FAIR_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
