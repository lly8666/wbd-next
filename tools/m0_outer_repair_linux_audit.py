"""Isolated M0 Linux conformance fixture; no changes to original transport."""
import hashlib
import json
import os
import pathlib
import platform
import re
import shutil
import subprocess
import sys

FILES=("wbd-v4-client","wbd-v4-server","libwbd_engine.so")
GO_BLOB="8522b7ea7143ada7f74820e48e4690b30e610975"
BUILD_BLOB="c78fd4bec267be5a559440fdcd31605f1f2efdde"
BUILDER="tools/arm64_public_go_rust_bundle.sh"
OVERLAY="r0/go_overlay/internal/v4productcli/game_linux.go"
DONOR_PATH="legacy/internal/v4productcli/game_linux.go"
OBS_GAME="        if os.Getenv(\"WBD_M0_OUTER_REPAIR_AUDIT\")==\"1\"{\n            if actual,e:=rec.product.OuterPolicy();e==nil{\n                log.Printf(\"WBD_M0_OUTER_AUDIT_GAME_PRE_CLOSE role=server lanes=%d repair_enabled=%t first_record_wire_bytes=%d repair_wire_bytes=%d repair_packets=%d parity_separate=1 reason=%s\",\n                    rec.key.Lanes,actual.RepairEnabled,actual.FirstWireBytes,actual.RepairWireBytes,actual.DataRetransmitted,reason)\n            }else{\n                log.Printf(\"WBD_M0_OUTER_AUDIT_GAME_PRE_CLOSE_UNAVAILABLE error=%v\",e)\n            }\n        }\n"
OBS_NORMAL="        if os.Getenv(\"WBD_M0_OUTER_REPAIR_AUDIT\")==\"1\"{\n            outer,outerErr:=rec.product.OriginalOuterCounters()\n            logAuthenticOuter(\"server\",outer,outerErr)\n        }\n"
A_GAME="        padErr:=logGameStartupPadding(\"server\",int(rec.key.Lanes),rec.product)\n        if err:=rec.product.Close();err!=nil{\n"
A_NORMAL="        if e:=rec.product.Close();e!=nil{\n            return fmt.Errorf(\"mixed Normal generation native Stop %s: %w\",reason,e)\n"
CELLS={
    "normal-ge20-on":("fixed",20,"down","on"),
    "normal-ge20-off":("fixed",20,"down","off"),
    "normal-ge0-on":("normal",0,"down","on"),
    "game2-ge20-off":("game2fixed",20,"up","off"),
    "game4-ge20-off":("game4fixed",20,"down","off"),
}

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def blob(raw):
    return hashlib.sha1(b"blob "+str(len(raw)).encode()+b"\x00"+raw).hexdigest()

def dump(path,obj):
    path.write_text(json.dumps(obj,sort_keys=True,indent=2)+"\n",encoding="utf-8")

def verified_bundle(path):
    m=json.loads((path/"manifest.json").read_text())
    assert m["architecture"]==platform.machine(),m["architecture"]
    assert m["source_sha"]==os.environ["PRODUCT_SOURCE"],m["source_sha"]
    actual={name:sha(path/name) for name in FILES}
    assert m["sha256"]==actual,(actual,m["sha256"])
    return m

def observer_bytes(original):
    assert blob(original)==GO_BLOB
    text=original.decode("utf-8")
    assert text.count(A_GAME)==text.count(A_NORMAL)==1
    return text.replace(A_GAME,A_GAME.replace("        if err",OBS_GAME+"        if err")).replace(A_NORMAL,OBS_NORMAL+A_NORMAL).encode()

def prepare(src,original,audit,proof):
    baseline=verified_bundle(original)
    source=os.environ["PRODUCT_SOURCE"]
    assert subprocess.check_output(["git","rev-parse","HEAD"],cwd=src,text=True).strip()==source
    audit.mkdir();proof.mkdir()
    for name in FILES:shutil.copy2(original/name,audit/name)
    donor=src/DONOR_PATH
    recipe=(src/BUILDER).read_bytes()
    assert blob(recipe)==BUILD_BLOB
    end=b'if [ ! -d "$RUNNER_TEMP/wbd-isa-l/.git" ]; then'
    assert recipe.count(end)==1
    prelude=recipe.split(end)[0]
    assert prelude.count(b'= aarch64')==1
    if platform.machine()=="x86_64":prelude=prelude.replace(b'= aarch64',b'= x86_64')
    # Source-pinned Go assembly only. No Rust source rebuild or donor replacement.
    subprocess.run(["bash","-s"],cwd=src,input=prelude,check=True,
                   env=dict(os.environ,GITHUB_WORKSPACE=str(src),GITHUB_SHA=source))
    original_go=(src/OVERLAY).read_bytes()
    assert donor.read_bytes()==original_go
    observer=proof/"game_linux.audit.go"
    observer.write_bytes(observer_bytes(original_go))
    overlay=proof/"go-overlay.json"
    dump(overlay,{"Replace":{str(donor):str(observer)}})
    goarch={"aarch64":"arm64","x86_64":"amd64"}[platform.machine()]
    env=dict(os.environ,CGO_ENABLED="1",GOOS="linux",GOARCH=goarch,GOTOOLCHAIN="local",
             CGO_LDFLAGS=f"-L{audit} -lwbd_engine",LD_LIBRARY_PATH=str(audit))
    subprocess.run(["go","build","-overlay",str(overlay),"-trimpath","-buildvcs=false",
                    "-tags","wbd_v4_embedded_go,wbd_v4_fec2_product","-o",str(audit/"wbd-v4-server"),
                    "./cmd/wbd-v4-server"],cwd=src/"legacy",env=env,check=True)
    actual={name:sha(audit/name) for name in FILES}
    frozen=baseline["sha256"]
    assert all(actual[name]==frozen[name] for name in FILES if name!="wbd-v4-server")
    assert actual["wbd-v4-server"]!=frozen["wbd-v4-server"]
    assert verified_bundle(original)==baseline and donor.read_bytes()==original_go
    provenance={
        "scope":"ONLY_RELINKED_GO_SERVER_PRE_CLOSE_READBACK; ORIGINAL_RUST_AND_CLIENT_IDENTICAL",
        "frozen_source":source,"frozen_build_run":os.environ["PRODUCT_RUN"],
        "frozen_artifact_id":os.environ["PRODUCT_ARTIFACT"],
        "fixture_source":os.environ["GITHUB_SHA"],"original_go_blob":GO_BLOB,
        "source_locked_assembly_recipe_blob":BUILD_BLOB,"observer_go_sha256":sha(observer),
        "frozen_product_sha256":frozen,"actually_tested_archive_sha256":actual,
    }
    shutil.copyfile(original/"manifest.json",proof/"frozen-manifest.json")
    shutil.copyfile(original/"SHA256SUMS",proof/"frozen-SHA256SUMS")
    dump(proof/"observer-provenance.json",provenance)
    # Include the actual linked Rust library and test observer in the same
    # final CI archive as the receipts and hash manifest.
    for name in ("wbd-v4-server","libwbd_engine.so"):shutil.copyfile(audit/name,proof/name)
    (proof/"observer-SHA256SUMS").write_text("".join(f"{actual[n]}  {n}\n" for n in ("wbd-v4-server","libwbd_engine.so")))
    dump(audit/"manifest.json",dict(baseline,sha256=actual,test_observer=provenance))
    (audit/"SHA256SUMS").write_text("".join(f"{actual[n]}  {n}\n" for n in FILES))
    print("WBD_M0_OUTER_AUDIT_ASSEMBLED "+json.dumps(provenance),flush=True)

def fields(log,marker):
    lines=[line.split(marker,1)[1] for line in log.splitlines() if marker in line]
    [line]=lines
    return dict(re.findall(r"\b(\w+)=(\w+)",line))

def verify(cell,path):
    mode,loss,direction,policy=CELLS[cell]
    summary=json.loads((path/"summary.json").read_text())
    [data]=summary["rows"]
    assert summary["source_sha"]==os.environ["PRODUCT_SOURCE"]
    assert data["status"]=="MEASURED_EXACT" and data["workload"]=="mixed"
    assert (data["mode"],data["loss_pct"],data["direction"],data["added_rtt_ms"])==(mode,loss,direction,400)
    assert data["identity"]["test_observer"]["scope"].startswith("ONLY_RELINKED_GO_SERVER_")
    assert data["offered_load_overlap_s"]>=0.95*data["seconds"]
    assert set(data["copy_published"])=={"client","server"} and all(data["copy_published"].values())
    bins=data["netem_delta"]
    assert set(bins)=={"rc0","rs0"}
    assert all(v["packets"]>0 and (v["drops"]>0 if loss else v["drops"]==0) for v in bins.values())
    observed_loss={k:v["drops"]/(v["drops"]+v["packets"]) for k,v in bins.items()}
    expected=policy=="on"
    out={}
    for role in ("client","server"):
        log=(path/"case-0"/(role+".log")).read_text()
        if mode.startswith("game"):
            lanes=int(mode[4])
            marker=(f"V4_PUBLIC_GAME_OUTER role=client lanes={lanes} " if role=="client"
                    else f"WBD_M0_OUTER_AUDIT_GAME_PRE_CLOSE role=server lanes={lanes} ")
            x=fields(log,marker)
            assert x["repair_enabled"]==("0" if role=="client" else "false")
            assert x["parity_separate"]=="1"
            r=int(x["copy_record_wire_bytes" if role=="client" else "repair_wire_bytes"])
            f=int(x["first_record_wire_bytes"])
            packets=int(x["outer_data_retransmitted" if role=="client" else "repair_packets"])
            assert f>0 and r==packets==0
            out[role]={"enabled":False,"F":f,"R_accepted":r,"R_packets":packets,
                       "R_uncertain":"NOT_SEPARATE_ON_THIS_OFF_PATH"}
        else:
            x=fields(log,f"V4_PUBLIC_M2_OUTER role={role} ")
            on=x["repair_enabled"]=="1"
            assert on==expected and x["repair_enabled"] in ("0","1")
            f,r,u=(int(x[k]) for k in ("first_wire_bytes","repair_accepted_wire_bytes","repair_uncertain_wire_bytes"))
            assert f>0
            if not on:assert r==u==int(x["original_frozen_retransmitted"])==int(x["candidate_first"])==0
            if on and role=="server":
                assert f>0 and 10*(r+u)<=f
                if loss:assert r>0
                else:assert 2000*(r+u)<=f
            out[role]={"enabled":on,"F":f,"R_accepted":r,"R_uncertain":u,
                       "R_charged_over_F":(r+u)/f if f else None}
    record={"status":"MEASURED_SCOPE","case":cell,"mode":mode,"loss":loss,
            "direction":direction,"duration_s":data["seconds"],"fixture":summary["fixture_sha"],
            "source":summary["source_sha"],"obs":"authenticated owner pre-close then independently verified owned Stop",
            "count_layer":"original sender Linux IPv4 wire","scope":"per-endpoint no physical compatibility claim",
            "window_C_K":"NO_ROLLING_WINDOW_OR_SAME_LAYER_CAPACITY_OR_CONTROL_BYTE_CLAIM",
            "ends":out,"qdisc":bins,"observed_netem_loss":observed_loss,"copy_published":data["copy_published"]}
    dump(path/"outer-audit-verdict.json",record);print("WBD_M0_OUTER_LINUX_AUDIT "+json.dumps(record),flush=True)

if __name__=="__main__":
    if sys.argv[1]=="prepare":
        prepare(*(pathlib.Path(v).resolve() for v in sys.argv[2:]))
    else:
        assert sys.argv[1]=="verify"
        verify(sys.argv[2],pathlib.Path(sys.argv[3]).resolve())
