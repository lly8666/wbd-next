"""Streaming original receipt gate; no full-file Get-Content of native traces."""
import json,pathlib,re,sys
root=pathlib.Path(sys.argv[1]);arm=sys.argv[2];source=sys.argv[3];fixture=sys.argv[4]
r=json.loads((root/"report.json").read_text())
assert r["product_binary_source"]==r["linux_binary_source"]==source and r["source"]==r["fixture_source"]==fixture
assert r["stop"]=="PASS_BOTH_OWNED" and r["recovery_selector"]=="unset" and r["mode_public"]=="PASS_ACTUAL_WINDOWS_LINUX_NATIVE_"+r["mode"]
iso=r["h2955_isolation"]
assert iso["before_apply"] and iso["after_apply"] and iso["cleanup_ok"]
cleanup=iso["cleanup_attempts"][-1]
assert not cleanup["errors"] and len(cleanup["checks"])==len(iso["routes"])+len(iso["rules"])
assert all(x["after"]==0 for x in cleanup["checks"])
assert sorted(tuple(x["route"]) for x in cleanup["checks"] if "route" in x)==sorted(map(tuple,iso["routes"]))
assert sorted(x["rule"] for x in cleanup["checks"] if "rule" in x)==sorted(x["rule"]["Name"] for x in iso["rules"])
assert all(x["persistent_rule"]["Name"]==x["rule"]["Name"] for x in iso["rules"])
assert all(x["persistent_after"]==x["active_after"]==0 for x in cleanup["checks"] if "rule" in x)
assert len(r["work_credit_mixed"])==2 and len(r["work_credit_practical"])==6
result={"source":source,"fixture":fixture,"arm":arm,"mode":r["mode"],"roles":{},"clock_unqualified":[]}
for item in r["work_credit_mixed"]+r["work_credit_practical"]:
    assert item["status"]=="MEASURED",(item["scenario"],item["direction"],item["status"])
    if item["clock_status"]!="ESTIMATED_WITH_BOUND":result["clock_unqualified"].append([item["scenario"],item["direction"],item["clock_bound_ms"]])
errors=[]
for role in ("client","server"):
    progress={};terminal=set();tuples={};stops=[];lines=0;bad=0
    markers=set();service=[]
    p=re.compile(r"WBD_M0_RECOVERY_PROGRESS leg="+role+r"-middle id=(\d+) first=(\d+) extra=(\d+) deferred=(\d+) converted=(\d+)")
    f=re.compile(r"WBD_M0_TCP_FLOW_(?:FINAL|STOP) wall_ns=\d+ id=(\d+) leg="+role+r"-middle")
    t=re.compile(r"WBD_M0_TCP_FLOW wall_ns=\d+ id=(\d+) tuple=Tuple \{ src: [^,]+, dst: ([^ }]+)")
    l4=re.compile(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=\d+ kicks=\d+ pending=(\d+)")
    with (root/(role+".log")).open(errors="replace") as log:
        for line in log:
            lines+=1
            if "WBD_M0_RECOVERY_PROGRESS " in line:
                m=p.search(line)
                if m:
                    i,a,b,d,c=map(int,m.groups());bad+=int(b*10>a);progress[i]=(a,b)
            if "WBD_M0_TCP_FLOW_" in line:
                m=f.search(line)
                if m:terminal.add(int(m[1]))
            if role=="server" and "WBD_M0_TCP_FLOW " in line:
                m=t.search(line)
                if m:tuples[int(m[1])]=m[2]
            if "WBD_M0_ARCH_L4_STOP " in line:
                m=l4.search(line)
                if m:stops.append(list(map(int,m.groups())))
            for mark in ("WBD_XDP_RX_READY","WBD_XDP_TX_READY","WBD_XDP_RX_STOP","WBD_XDP_TX_STOP","WBD_M0_WORK_CREDIT_STOP","WBD_M0_WORK_SOURCE_STOP"):
                if mark in line:markers.add(mark)
            if "WBD_M0_WORK_SOURCE_STOP " in line:service.append(line.strip())
            if re.search(r"WBD_M0_ARCH_L4 active=1.*routed=1",line):markers.add("routed")
            if re.search(r"WBD_M0_TCP_MONITOR_STOP captured=[1-9]\d* skipped=0 capacity=32768 after_owner_exit=true",line):markers.add("monitor")
            if re.search(r"WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1",line):markers.add("normal-owner")
            if re.search(r"WBD_M0_ARCH_WIN_GAME_OWNER mode=w1q lanes=[24] single_bidirectional_worker=1 rx_tid=(\d+) tx_tid=\1",line):markers.add("game-owner")
            if re.search(r"WBD_WINDOWS_GAME_NATIVE_STARTUP_READY lanes=[24] workers=1",line):markers.add("game-ready")
    first=sum(a for a,b in progress.values());extra=sum(b for a,b in progress.values())
    outside={k:v for k,v in tuples.items() if v not in ("10.66.0.1:45902","1.1.1.1:53")}
    result["roles"][role]={"lines":lines,"flows":len(progress),"first":first,"extra":extra,"budget_violations":bad,"missing_terminal":sorted(set(progress)-terminal),"markers":sorted(markers),"service":service,"stops":stops,"observed_destination_flows":len(tuples),"off_target_flows":len(outside),"off_target_examples":sorted(set(outside.values()))[:20]}
    if not(first>0 and not bad and set(progress)<=terminal and service):errors.append(role+" recovery or work receipt")
    if role=="server":
        if not(stops and all(a==b>0 and q==0 for a,b,q in stops) and {"routed","WBD_M0_WORK_CREDIT_STOP"}<=markers):errors.append("L4/credit Stop")
        if not tuples or outside:errors.append("off-target server tuples or missing tuple evidence")
    else:
        if not({"WBD_XDP_RX_READY","WBD_XDP_TX_READY","WBD_XDP_RX_STOP","WBD_XDP_TX_STOP","monitor"}<=markers):errors.append("XDP or monitor receipt")
        if not(({"game-owner","game-ready"}<=markers) if r["mode"].startswith("game") else ("normal-owner" in markers)):errors.append("W1Q owner")
        if arm=="candidate" and not any(re.search(r"pressure_deferrals=\d+ pressure_qualified_turns=\d+",s) for s in service):errors.append("new pressure receipt")
        if arm=="baseline" and any("pressure_qualified_turns=" in s for s in service):errors.append("wrong baseline policy")
result["errors"]=errors
(root/"h2955-receipts.json").write_text(json.dumps(result,indent=2))
print("H2955_STREAM_RECEIPTS "+json.dumps(result,separators=(",",":")),flush=True)
assert not errors,errors
