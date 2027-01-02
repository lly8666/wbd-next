"""H3454 ordinary Android continuation: invoke ONLY after H3450 genuine Ready.
Import from the integration fixture. No launch/mocked auth, no guest-root loss.
"""
import json,os,re,secrets,subprocess,sys,time
from contextlib import contextmanager,ExitStack
from pathlib import Path
HERE=Path(__file__).resolve().parent
TOOLS=HERE.parent
sys.path.insert(0,str(TOOLS))
sys.path.insert(0,str(TOOLS/"android16-ordinary-business-harness"))
from h3454_no_hol import capture,assess,wait
from h3454_record_verdict import classify
from harness import validate_product_ready,proc_uid,fields
from wire_observation import owned_ports,PEER_VETH
from m0_android_root_fixture import TAP,CLIENT4,SERVER4,SERVER,ORIGIN,ORIGIN4,SERIAL,adb
PACKAGE="org.wbdnext.holwitness"

@contextmanager
def bridge_one_loss(tuple_,out):
    # This is the test-owned AVD bridge only. No system/VPN policy changes.
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    owned_ports();src,dst,sp,dp=tuple_
    def nft(*args):
        return subprocess.run(["sudo","-n","nft",*map(str,args)],text=True,capture_output=True,check=True).stdout
    table="h3454_"+secrets.token_hex(4)
    nft("add","table","bridge",table)
    try:
        nft("add","chain","bridge",table,"forward","{","type","filter","hook","forward","priority","0",";","policy","accept",";","}")
        nft("add","rule","bridge",table,"forward","iifname",TAP,"oifname",PEER_VETH,"ip","saddr",src,"ip","daddr",dst,"tcp","sport",sp,"tcp","dport",dp,"ip","length",">=","950","limit","rate","1/hour","burst","1","packets","counter","drop")
        yield
        stats=nft("-j","list","table","bridge",table);out.write_text(stats)
        counters=[e["counter"] for x in json.loads(stats)["nftables"] for e in x.get("rule",{}).get("expr",[]) if "counter" in e]
        assert len(counters)==1 and counters[0]["packets"]==1,counters
    finally:nft("delete","table","bridge",table)

def run_android_record_gap(session,ready,apk,out):
    """Caller must provide same actual H3450 session/ready and built separate witness APK."""
    out=Path(out).resolve();out.mkdir(parents=True)
    proof=validate_product_ready(session,ready)
    port=int(re.search(r" client_port=(\d+)",proof["server_auth_receipt"])[1])
    tuple_=(CLIENT4,SERVER4,port,443);nonce=secrets.token_hex(16);gate=out/"armed"
    children=[]
    adb("install",Path(apk).resolve(),timeout=70)
    try:
        assert proc_uid(PACKAGE) not in (proof["client_uid"],proof["business_uid"])
        log=out/"origin.jsonl"
        with log.open("w") as f:
            p=subprocess.Popen(["sudo","-n","ip","netns","exec",ORIGIN,sys.executable,str(TOOLS/"h3454_no_hol.py"),"origin-android",ORIGIN4,nonce,str(gate)],stdout=f)
        children.append(p);wait(log,'"event": "bound"',p)
        with (out/"app.log").open("w") as f:
            app=subprocess.Popen(["adb","-s",SERIAL,"shell","am","instrument","-w","-r","-e","lease",ready.lease,"-e","nonce",nonce,"-e","tun_iface",ready.vpn_iface,"-e","vpn_handle",str(ready.vpn_handle),PACKAGE+"/.HolTraffic"],stdout=f,stderr=subprocess.STDOUT)
        children.append(app);wait(log,'"event": "warm"',p)
        with capture(None,TAP,out/"before.pcap",tuple_),capture(SERVER,"wan0",out/"after.pcap",tuple_),bridge_one_loss(tuple_,out/"drop-rule.json"):
            gate.touch()
            assert p.wait(timeout=20)==0
            assert app.wait(timeout=25)==0
            time.sleep(.1)
        raw=(out/"app.log").read_text();f=fields(raw)
        assert "INSTRUMENTATION_CODE: -1" in raw and f["result"]=="PASS" and int(f["uid"])==proc_uid(PACKAGE),raw
        assert f["a_ack"]==f["b_echo"]==f["foreground"]=="true" and f["socket_path"]=="default-unbound",f
        result=assess(out,tuple_,f);result["readiness"]=proof
        result["separate_verdicts"]=classify(result)
        print("H3454_ANDROID_RECORD_GAP "+json.dumps(result["separate_verdicts"]),flush=True)
        (out/"android-result.json").write_text(json.dumps(result,indent=2)+"\n")
        return result
    finally:
        for q in children:
            if q.poll() is None:q.terminate();q.wait(timeout=5)
        adb("uninstall",PACKAGE)
