#!/usr/bin/env python3
"""Independent wire/tag/row identity conservation and GF(256) rank oracle."""
import collections as c,functools,json,pathlib,re,struct,sys
def mul(a,b):
    v=0
    while b:
        if b&1:v^=a
        a=(a<<1)^(0x11d if a&128 else 0);b>>=1
    return v
MT=[bytes(mul(a,b) for b in range(256)) for a in range(256)]
INV=[0]+[next(x for x in range(1,256) if MT[a][x]==1) for a in range(1,256)]
def rank(matrix):
    a=[list(row) for row in matrix]
    if not a:return 0
    p=0
    for col in range(len(a[0])):
        i=next((i for i in range(p,len(a)) if a[i][col]),None)
        if i is None:continue
        a[p],a[i]=a[i],a[p];v=INV[a[p][col]];a[p]=[MT[v][x] for x in a[p]]
        for i in range(p+1,len(a)):
            if a[i][col]:
                v=a[i][col];a[i]=[x^MT[v][y] for x,y in zip(a[i],a[p])]
        p+=1
        if p==len(a):break
    return p
def coeff(row,col,k):
    return 1 if row==0 or k==1 else MT[32+col][INV[row^(32+col)]]
def pcap(path):
    raw=path.read_bytes();assert len(raw)>=24,path
    endian="<" if raw[:4] in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">"
    assert raw[:4] in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\xc3\xd4",b"\xa1\xb2\x3c\x4d"),path
    assert struct.unpack_from(endian+"I",raw,20)[0]==1
    at=24;counts=c.Counter();n=0
    while at+16<=len(raw):
        _,_,size,wire=struct.unpack_from(endian+"IIII",raw,at);at+=16
        frame=raw[at:at+size];at+=size;n+=1
        assert len(frame)==size and size==wire,(path,n,size,wire)
        if len(frame)<54 or frame[12:14]!=b"\x08\x00":continue
        ip=frame[14:];h=(ip[0]&15)*4;length=int.from_bytes(ip[2:4],"big")
        if ip[9]!=6 or h<20 or length>len(ip) or h+20>length:continue
        t=ip[h:];th=(t[12]>>4)*4;w=t[th:length-h]
        if th>=20 and len(w)>=31 and w[:3]==b"\x17\x03\x03" and 5+int.from_bytes(w[3:5],"big")==len(w):
            counts[w[-16:].hex()]+=1
    assert at==len(raw),path
    log=path.with_suffix(".capture.log").read_text()
    assert re.search(r"\b0 packets dropped by kernel",log),("CAPTURE_DROPS",path,log[-500:])
    m=re.search(r"(\d+) packets captured",log);assert m and int(m[1])==n,("CAPTURE_COUNT",path,n)
    return counts
def meta(row):
    kind,block,index,k,logical,h,frame,app=row
    return {"kind":int(kind),"block":int(block),"index":int(index),"k":int(k),"logical":logical,"hash":h,"frame":frame,"app":app}
def trace(path):
    v=c.defaultdict(list);unclosed=[]
    for p in sorted(path.glob("*.trace")):
        rows=p.read_text().splitlines()
        if not rows or not rows[-1].startswith("END ") or int(rows[-1].split()[1])!=len(rows)-1:unclosed.append(p.name)
        for line in rows:
            a=line.split()
            if a and a[0]!="END":v[a[0]].append(a[1:])
    assert v["T"] and v["D"] and v["O"],("TRACE_EMPTY",path)
    return v,unclosed
def tags(v,stage):return {row[0] for row in v[stage]}
def direction(label,tx,rx,pre,post,app_tx,app_rx,weak):
    t,unclosed_t=tx;r,unclosed_r=rx
    table={}
    for row in t["T"]:
        key=row[0];m=meta(row[2:])
        assert key not in table or table[key]==m,("TX_TAG_CONFLICT",key)
        table[key]=m
    actual=set(table)&set(pre);arrival=actual&set(post)
    repair={tag for tag,m in table.items() if m["kind"]==3}
    m4=tags(t,"M4");raw=tags(r,"RAW");parsed=tags(r,"PARSED");att=tags(r,"ATT");auth=tags(r,"A");unique=tags(r,"U")
    replay={a[0]:a[1:] for a in r["X"]}
    received_auth={a[0]:meta(a[2:]) for a in r["A"] if a[0] in table}
    mismatch={tag for tag,m in received_auth.items() if m!=table[tag]}
    d=c.defaultdict(list);g=c.defaultdict(list)
    for row in r["D"]:
        m=meta(row[2:10]);d[m["hash"]].append((row[-2],row[-1],m))
    for row in r["G"]:
        m=meta(row[1:9]);g[m["hash"]].append(row[-1])
    # Physical duplicate appearances never create new logical repair rows.
    gaps={"accepted_m4_no_pre":(m4&set(table))-set(pre),
        "post_without_pre":(set(post)&set(table))-set(pre),
        "host_ingress_no_raw":arrival-raw,"raw_no_parsed":(arrival&raw)-parsed,
        "parsed_no_attempt":(arrival&parsed)-att,"attempt_no_auth":(arrival&att)-auth,
        "authenticated_no_unique_or_replay_reason":(arrival&auth)-unique-set(replay),
        "unique_symbol_no_decoder":{x for x in arrival&unique if table[x]["hash"] not in d},
        "authenticated_identity_mismatch":mismatch}
    stage_gaps={name:len(s) for name,s in gaps.items()}
    repair_gaps={name:len(s&repair) for name,s in gaps.items()}
    categories=c.Counter()
    for key in {table[x]["hash"] for x in arrival&repair}:
        rows=d.get(key,[]);reasons={(a,b) for a,b,_ in rows}
        if any(a=="accepted" and b=="ok" for a,b in reasons):categories["accepted_row"]+=1
        elif any(a in ("late_complete","retired_complete") for a,b in reasons):categories["already_complete"]+=1
        elif rows:
            categories["local_policy_or_error"]+=1
            for a,b in reasons:categories["reason:"+a+":"+b]+=1
        else:categories["no_decoder_disposition"]+=1
    epochs={a[1] for a in r["D"]}
    blocks=c.defaultdict(lambda:{"k":set(),"tx":{},"sources":set(),"rows":set(),"accepted_sources":set(),"accepted_rows":set()})
    for tag,m in table.items():
        b=blocks[m["block"]];i=m["index"]
        if m["kind"]==3:b["k"].add(m["k"])
        else:
            assert i not in b["tx"] or b["tx"][i]["frame"]==m["frame"],("BLOCK_REUSE",m["block"],i)
            b["tx"][i]=m
        if tag in arrival:b["rows" if m["kind"]==3 else "sources"].add(i)
        if any(a in ("accepted","late_first_source") and z=="ok" for a,z,_ in d.get(m["hash"],[])):
            b["accepted_rows" if m["kind"]==3 else "accepted_sources"].add(i)
    outputs=c.defaultdict(dict);duplicate_outputs=wrong_outputs=0;apps_out=set();recovered_apps=set()
    for row in r["O"]:
        block,i,recovered,frame,app=row;block=int(block);i=int(i)
        if i in outputs[block]:duplicate_outputs+=1
        outputs[block][i]=frame
        expected=blocks[block]["tx"].get(i)
        if expected is None or expected["frame"]!=frame:wrong_outputs+=1
        if app!="-":
            apps_out.add(app)
            if recovered=="1":recovered_apps.add(app)
    rank_witness=ideal_missing=accepted_rank_missing=insufficient=0;examples=[]
    for bid,b in blocks.items():
        if len(b["k"])!=1:continue
        k=next(iter(b["k"]))
        if not 1<=k<=16 or set(b["tx"])!=set(range(k)):continue
        missing=set(range(k))-b["sources"];out=set(outputs[bid])
        if not missing:continue
        rm=rank([[coeff(row,col,k) for col in sorted(missing)] for row in sorted(b["rows"])])
        if rm<len(missing):insufficient+=1;continue
        rank_witness+=1
        absent=set(range(k))-out
        if absent:
            ideal_missing+=len(absent)
            if len(examples)<20:examples.append({"block":bid,"k":k,"source_arrivals":sorted(b["sources"]),"row_arrivals":sorted(b["rows"]),"missing_output":sorted(absent)})
        am=set(range(k))-b["accepted_sources"]
        if rank([[coeff(row,col,k) for col in sorted(am)] for row in sorted(b["accepted_rows"])])>=len(am):
            accepted_rank_missing+=len(absent)
    app_set={app_tx["role"]+":"+str(i) for i in app_rx["received"]}
    tun_ok={row[0] for row in r["TUN"] if row[1]=="1"}
    tun_fail={row[0] for row in r["TUN"] if row[1]=="0"}
    qualified=(not unclosed_t and not unclosed_r and len(epochs)==1 and
        app_tx["sent"]>=.95*app_tx["target"] and app_rx["socket_drops"]==0 and
        not stage_gaps["post_without_pre"] and (not weak or (rank_witness>0 and len(actual-arrival)>0)))
    return {"direction":label,"qualified":qualified,"unclosed_trace":unclosed_t+unclosed_r,"decoder_generation_count":len(epochs),
        "repair_sealed":len(repair),"repair_m4":len(repair&m4),"repair_pre":len(repair&actual),
        "repair_arrival":len(repair&arrival),"repair_network_missing":len((repair&actual)-arrival),
        "repair_arrival_appearances":sum(post[x] for x in repair&arrival),
        "repair_network_missing_appearances":sum(max(0,pre[x]-post[x]) for x in repair&actual),
        "repair_logical_terminal":dict(categories),"replay_only_arrivals":len((arrival&auth&set(replay))-unique),
        "stage_gaps":stage_gaps,"repair_stage_gaps":repair_gaps,
        "stage_gap_examples":{k:sorted(v)[:10] for k,v in gaps.items() if v},
        "rank_sufficient_missing_source_blocks":rank_witness,"rank_insufficient_blocks":insufficient,
        "ideal_rank_missing_outputs":ideal_missing,"accepted_rank_missing_outputs":accepted_rank_missing,"rank_examples":examples,
        "duplicate_outputs":duplicate_outputs,"wrong_outputs":wrong_outputs,"recovered_app_candidates":len(recovered_apps),
        "decoder_app_no_tun":len(apps_out-tun_ok),"explicit_tun_failure":len(tun_fail),
        "tun_accepted_no_app":len(tun_ok-app_set),"app_received_without_decoder_output":len(app_set-apps_out),
        "app_sent":app_tx["sent"],"app_received":len(app_set),"app_duplicate":app_rx["duplicates"],"app_bad":app_rx["bad"],
        "recovered_app_not_received":len(recovered_apps-app_set),
        "retirement_reasons":dict(c.Counter(row[1] for row in r["R"])),
        "limit":"one no-rotation connection; all observed rows ideal rank, not proof of timely rank; local lifetime reported separately"}
def run(root):
    result=json.loads((root/"result.json").read_text())
    assert result["status"]=="MEASURED",result["status"]
    t={r:trace(root/r) for r in ("client","server")}
    a={p:pcap(root/(p+".pcap")) for p in ("pre-c","pre-s","post-c","post-s")}
    directions=[direction("up",t["client"],t["server"],a["pre-c"],a["post-s"],result["app_c"],result["app_s"],result["weak"]),
                direction("down",t["server"],t["client"],a["pre-s"],a["post-c"],result["app_s"],result["app_c"],result["weak"])]
    verdict="MEASURED"
    if any(not d["qualified"] for d in directions):verdict="INCONCLUSIVE_TRACE_OR_WITNESS"
    elif any(any(d["stage_gaps"].values()) or d["wrong_outputs"] or d["duplicate_outputs"] or d["app_bad"] or d["app_duplicate"] or d["decoder_app_no_tun"] or d["tun_accepted_no_app"] or d["app_received_without_decoder_output"] or d["repair_logical_terminal"].get("no_decoder_disposition",0) for d in directions):verdict="LOCAL_GAP_FOUND"
    elif any(d["ideal_rank_missing_outputs"] or d["repair_logical_terminal"].get("local_policy_or_error",0) or d["replay_only_arrivals"] for d in directions):verdict="LOCAL_POLICY_LOSS_REVIEW"
    report={"mode":result["mode"],"weak":result["weak"],"verdict":verdict,"directions":directions}
    (root/"audit.json").write_text(json.dumps(report,indent=2)+"\n")
    print("H2968_AUDIT",json.dumps(report),flush=True)
    return verdict
def selftest():
    for k in range(1,17):
        for m in range(1,k+1):
            cols=list(range(0,k))[-m:]
            rows=list(range((5*k+3)//4))[-m:]
            assert rank([[coeff(r,j,k) for j in cols] for r in rows])==m
            assert rank([[coeff(r,j,k) for j in cols] for r in rows[:-1]])==m-1
    assert rank([[1,1],[1,1]])==1
    print("H2968_RANK_SELFTEST_PASS",flush=True)
if __name__=="__main__":
    selftest()
    if len(sys.argv)==2 and sys.argv[1]=="--selftest":sys.exit(0)
    root=pathlib.Path(sys.argv[1]);verdicts=[]
    for label in ("clean","ge20"):
        try:verdicts.append(run(root/label))
        except Exception as e:
            print("H2968_AUDIT_INVALID",label,repr(e),flush=True);verdicts.append("INCONCLUSIVE")
    # A completed diagnostic is evidence, even when it finds a product issue.
    # Only unusable measurement fails this collection job; product verdict stays in audit.json.
    assert all(v in ("MEASURED","LOCAL_GAP_FOUND","LOCAL_POLICY_LOSS_REVIEW") for v in verdicts),verdicts
