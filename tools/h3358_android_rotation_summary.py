"""H3358 real Android stock Wi-Fi RAW rotation receipt, one continuous UDP socket."""
import base64,json,os,re,sys
from pathlib import Path
def parse(root,plan):
    profile,direction,arm=plan.split(":")
    d=root/(profile+"-"+direction+"-"+arm);w=d/("h3246-"+direction)
    c=(d/"android-root-client.log").read_text(errors="replace")
    srv=(d/"linux-server.log").read_text(errors="replace")
    rows=lambda pat,log:[tuple(map(int,x)) for x in re.findall(pat,log)]
    result={"profile":profile,"mode":profile.split("-")[0],"source":os.environ["PRODUCT_SOURCE"],"strict":False}
    result["client_markers"]=[x for x in c.splitlines() if any(k in x for k in ("V4_PUBLIC_PATH_","V4_PUBLIC_TIMER_ROTATION","SINGLE_LANE","OLD_COLD_TUPLE","REMOTE_M4_","H3358","SHARED_TUN_STOP"))]
    result["server_markers"]=[x for x in srv.splitlines() if any(k in x for k in ("SINGLE_LANE","OLD_COLD_TUPLE","B_CLIENT_READY","OLD_SERVER_RETIRE","MIXED_NORMAL_STOP_DRAINED","GAME_GROUP_STOP_DRAINED","H3358"))]
    errors=[]
    def require(ok,why):
        if not ok:errors.append(why)
    whole=json.loads((root/"result.json").read_text());full=whole["direct_cli_business"].get(d.name,{})
    result["fixture"]=full
    require(full.get("profile")==profile,"full real fixture did not qualify")
    livefile=d/"h3358-rotation-live.json"
    if livefile.exists():
        live=json.loads(livefile.read_text());result["live"]=live
        require(live["before"]["pid"]==live["after"]["pid"] and live["before"]["tun"].split(":",1)[0]==live["after"]["tun"].split(":",1)[0],"TUN/PID changed")
    else:errors.append("missing real pre/post TUN/PID")
    receipt=w/"receipt.json"
    if receipt.exists():
        m=json.loads(receipt.read_text());v=m["voice"];bits=base64.b64decode(m["app"]["voice"]["bits"],validate=True)
        got={i for i in range(v["sent"]) if i//8<len(bits) and bits[i//8]&(1<<(i%8))}
        longest=run=0
        for i in range(v["sent"]):
            if i in got:run=0
            else:run+=1;longest=max(longest,run)
        result["business"]={**v,"max_consecutive_missing_echo":longest,"same_socket":True}
        require(v["sent"]==6000 and len(got)==v["echo_received"],"exact offered/echo set failed")
        require(v["echo_received"]>0 and longest<=50,"business continuity failed >1s sequence gap")
    else:errors.append("no real app receipt")
    n=int(profile[4]) if profile.startswith("game") else 1
    if n==1:
        ready=rows(r"V4_PUBLIC_PATH_NEW_GENERATION_READY role=client generation=(\d+) old_generation=\w+.*client_port=(\d+)",c)
        remote=rows(r"V4_PUBLIC_NORMAL_REMOTE_M4_PROVEN role=client generation=(\d+) client_port=(\d+) native_authenticated_control_or_ipv4=1 tun_route_promoted=1",c)
        grace=rows(r"V4_PUBLIC_PATH_OLD_RETIRE_SCHEDULED role=client new_generation=(\d+) old_generation=(\d+) delay_ms=(\d+) old_rx_alive=1 new_route_active=1",c)
        elapsed=[int(x) for x in re.findall(r"V4_PUBLIC_PATH_OLD_GRACE_ELAPSED role=client generation=(\d+) exact_stop_requested=1",c)]
        stops=[int(x) for x in re.findall(r"V4_PUBLIC_PATH_OLD_EXACT_STOP role=client generation=(\d+) class=(?!client-close)",c)]
        peer=[int(x) for x in re.findall(r"V4_PUBLIC_MIXED_NORMAL_B_CLIENT_READY role=server client_port=(\d+) source=authenticated_client_native_Health promoted=1",srv)]
        result.update(ready=ready,remote_m4_proof=remote,grace=grace,grace_elapsed=elapsed,old_exact_stop=stops,server_promoted_ports=peer)
        require(len(ready)>=3 and len(stops)>=2 and len(set(x[1] for x in ready))==len(ready),"Normal fewer than two completed actual rotations")
        require(all(x in remote and x[1] in peer for x in ready[1:]),"missing authenticated B proof")
        require(all(10000<=ms<=20000 and new>old for new,old,ms in grace) and all(x in elapsed for x in stops),"old exact grace not demonstrated")
        require("V4_PUBLIC_PATH_OLD_STOP_INCOMPLETE" not in c,"old native Stop incomplete")
    else:
        initial=rows(r"V4_PUBLIC_GAME_GROUP_LANE_READY role=client group_generation=(\d+) lane=(\d+) local_port=(\d+) server_port=443 protected_TLS=1 original_Rust_M4=1 grouped_commit=1",c)
        ready=rows(r"V4_PUBLIC_GAME_SINGLE_LANE_READY role=client generation=(\d+) lane=(\d+) cycle=(\d+) old_client_port=(\d+) new_client_port=(\d+) unchanged_siblings=(\d+) original_TLS_Rust_M4=1",c)
        remote=rows(r"V4_PUBLIC_GAME_SINGLE_LANE_READY role=server lane=(\d+) rotation=(\d+) client_port=(\d+) server_port=443 same_game_adapter=1 sibling_lane_restarts=0 original_TLS=1 Rust_M4=1",srv)
        grace=rows(r"V4_PUBLIC_GAME_OLD_COLD_TUPLE_RETIRE_SCHEDULED role=client lane=(\d+) old_port=(\d+) delay_ms=(\d+) same_M4_slot=1",c)
        result.update(initial=initial,ready=ready,remote=remote,old_cold_tuple_grace=grace,old_native_rx_grace="NOT_CLAIMED: native swap exact fence, Go cold tuple lingers")
        require(len(initial)==n and len({x[0] for x in initial})==1,"initial group/rebuild mismatch")
        current={lane:port for gen,lane,port in initial};gens={x[0] for x in initial}
        matched=[]
        for i,(gen,lane,cycle,old,new,siblings) in enumerate(ready):
            good=(gen in gens and lane==i%n+1 and current.get(lane)==old and new not in current.values() and siblings==n-1)
            require(good,"selected lane or sibling identity mismatch")
            current[lane]=new
            require(any(r[0]==lane and r[2]==new for r in remote),"server missing exact new lane")
            require(any(g[0]==lane and g[1]==old and 10000<=g[2]<=20000 for g in grace),"cold tuple grace marker missing")
            matched.append(lane)
        require(len(ready)>=n and set(matched)==set(range(1,n+1)),"not all lanes rotated")
        require(c.count("V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client")==1,"Game native group Stop count mismatch")
    result["errors"]=errors;result["strict"]=not errors
    return result
if __name__=="__main__":
    root=Path(sys.argv[1]);out=[]
    for plan in os.environ["H3261_PLAN"].split(","):
        try:r=parse(root,plan)
        except Exception as e:r={"plan":plan,"strict":False,"errors":[repr(e)]}
        out.append(r)
        print("H3358_ANDROID_ROTATION_ACTUAL "+json.dumps(r,separators=(",",":")),flush=True)
    (root/"h3358-android-rotation-receipt.json").write_text(json.dumps(out,indent=2))
    sys.exit(0 if out and all(r["strict"] for r in out) else 1)
