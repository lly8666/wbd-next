#!/usr/bin/env python3
"""H3454 continuation with an independently proven, exact H3452 APK.
No product rebuild, no permission substitute, no launch unless prior gate verifies.
Copy this file and the other H3454 test files into a disposable exact H3452 checkout.
"""
import argparse,hashlib,json,os,pathlib,re,subprocess,sys,zipfile
ROOT=pathlib.Path(__file__).resolve().parents[2]
CLIENT_SOURCE="8b3263679c26ea550eb7c8babfb162a21170b62a"
BUILD_RUN=53335458048
PACKAGE_ARTIFACT=18481441115
PACKAGE_ZIP_SHA="57205824d664c24206718d42b96a0e20c0d75f6d3cf705893b54023ddb6ae3f5"
ORIGINAL_REPORT_ARTIFACT=18480549831
ORIGINAL_REPORT_SHA="3cc19cabf6cb4df5933ef6b44ae14ecc0e62c74c82a7acf8992b582e4942406a"
BASELINE_RUN=53336636652
BASELINE_REPORT_ARTIFACT=18479984312
BASELINE_REPORT_ZIP_SHA="4eaab908af202ac09c6d3b78b29ce86897c6adf7dbdaa8b731b46086f66255de"
BASELINE_HARNESS_SOURCE="526dd0f26b75a312f8fbc017d9c25dc36f1e1d60"
SERVER_SOURCE="f331a891593953a43bf372c6ae3057174a416f69"
WITNESS_SOURCE="b82a9fba58a72c8438677e4589efac7dbe540721"
WITNESS_RUN=53332261157
WITNESS_ARTIFACT=18480090246
WITNESS_ZIP_SHA="121ab95dccfba41534bc62e33bbfa478bef7667d9e269355692f88ae1f951619"
PEER_ZIP_SHA="b85c55a6d530f99b8d8afff459f0563e7fc850cbbb7057057a9ee2b04cf75853"
def sha_bytes(data):return hashlib.sha256(data).hexdigest()
def sha(path):return sha_bytes(path.read_bytes())
def read(path):return json.loads(path.read_text())
def member(z,name):
    names=[x for x in z.namelist() if pathlib.PurePosixPath(x).name==name and not x.endswith("/")]
    assert len(names)==1,(name,names)
    return z.read(names[0])
def find_artifacts(meta,name,run_id,head):
    a=[x for x in meta["artifacts"] if x["name"]==name]
    assert len(a)==1,a
    x=a[0]
    assert not x["expired"] and x["workflow_run"]["id"]==run_id and x["workflow_run"]["head_sha"]==head
    assert re.fullmatch(r"sha256:[0-9a-f]{64}",x["digest"]),x["id"]
    return x
def check_zip(path,meta):
    digest=sha(path);assert meta["digest"]=="sha256:"+digest,(meta["id"],digest)
    return digest
def verify_business(r):
    w=r["readiness"];app=r["app"];origin=r["original_origin"]
    assert w["client_source_sha"]==CLIENT_SOURCE and w["client_uid"]!=w["business_uid"] and w["vpn_handle"]>0
    assert "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_virtual_tun=1" in w["client_ready_receipt"]
    assert "WBD_ANDROID_VIRTUAL_AUTH_LEASE " in w["client_auth_lease_receipt"] and "lease="+w["lease"] in w["client_auth_lease_receipt"]
    assert "V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server lease="+w["lease"] in w["server_auth_receipt"]
    assert app["result"]=="PASS" and app["socket_path"]=="default-unbound" and app["foreground"]=="true"
    assert app["udp_source"]==app["tcp_source"]==app["nonce_udp_source"]==w["lease"]
    assert app["nonce_ids"]=="0,1,2" and len(r["nonce_peer"])==3
    for k in ("udp_up","udp_down","udp_datagrams","tcp_up","tcp_down","tcp_eof"):assert app[k]==origin[k],k
    assert origin["udp_datagrams"]=="4" and origin["tcp_bytes"]==[65573,131101]
    assert app["before_network_handle"]==app["after_network_handle"] and app["before_iface"]==app["after_iface"]
    return True
def prior_gate(a):
    run=read(a.baseline_run_json);jobs=read(a.baseline_jobs_json);arts=read(a.baseline_artifacts_json)
    build=read(a.build_run_json);buildjobs=read(a.build_jobs_json);buildarts=read(a.build_artifacts_json)
    assert build["id"]==BUILD_RUN and build["head_sha"]==CLIENT_SOURCE and build["head_branch"]=="experiment/h3452-android16-product-host"
    assert build["head_repository"]["full_name"]==build["repository"]["full_name"]=="lly8666/wbd-next"
    assert build["status"]=="completed" and build["conclusion"]=="failure" # old actual header capture failed; not a qualification
    package=[x for x in buildjobs["jobs"] if x["name"]=="package"]
    assert len(package)==1 and package[0]["status"]=="completed" and package[0]["conclusion"]=="success"
    old=find_artifacts(buildarts,"h3452-actual-stock-x86-report",BUILD_RUN,CLIENT_SOURCE)
    assert old["id"]==ORIGINAL_REPORT_ARTIFACT and check_zip(a.original_report_zip,old)==ORIGINAL_REPORT_SHA
    with zipfile.ZipFile(a.original_report_zip) as z:
        assert member(z,"host-stop-verdict.txt").strip()==b"DRAINED"
        # Old harness ran verify_receipts() before the header assertion, but
        # did not persist structured business summary; use its actual raw logs.
        old_app_raw=member(z,"ordinary-app.log").decode(errors="replace")
        old_app=dict(re.findall(r"(?m)^INSTRUMENTATION_RESULT: ([a-z][a-z0-9_]*)=([^\r\n]+)$",old_app_raw.replace("\r","")))
        old_origin=json.loads(member(z,"origin.log").decode().splitlines()[-1])
        old_events=[json.loads(x) for x in member(z,"nonce.log").decode().splitlines() if x.startswith("{")]
        old_nonce=[e for e in old_events if e.get("event")=="rx_reply"]
        old_client=member(z,"client-native.log").decode(errors="replace")
        old_server=member(z,"linux-server.log").decode(errors="replace")
    assert "INSTRUMENTATION_CODE: -1" in old_app_raw and old_app["result"]=="PASS"
    assert int(old_app["uid"])>=10000 and old_app["socket_path"]=="default-unbound" and old_app["foreground"]=="true"
    lease=old_app["udp_source"]
    assert lease==old_app["tcp_source"]==old_app["nonce_udp_source"] and old_app["nonce_ids"]=="0,1,2"
    assert old_app["before_network_handle"]==old_app["after_network_handle"] and old_app["before_iface"]==old_app["after_iface"]
    assert len(old_nonce)==3 and sorted(e["id"] for e in old_nonce)==[0,1,2] and old_events[-1]["event"]=="complete"
    for k in ("udp_up","udp_down","udp_datagrams","tcp_up","tcp_down","tcp_eof"):assert old_app[k]==old_origin[k],k
    assert old_origin["udp_datagrams"]=="4" and old_origin["tcp_bytes"]==[65573,131101]
    assert "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_virtual_tun=1" in old_client
    assert re.search(r"WBD_ANDROID_VIRTUAL_AUTH_LEASE lease="+re.escape(lease)+r"/32",old_client)
    assert re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server lease="+re.escape(lease)+r"/32",old_server)
    assert "V4_PUBLIC_NATIVE_STOP_DRAINED role=client" in old_client
    for marker in ("V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=server-close remaining=0","V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=server","V4_PUBLIC_SERVER_FULL_CONE_STOP_DRAINED owned_table_deleted=1 backend=nft-netlink","V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1"):
        assert marker in old_server,marker
    assert re.search(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=\d+ flows_and_sockets_dropped=1 carrier=normal",old_server)
    assert run["id"]==BASELINE_RUN and run["head_sha"]==BASELINE_HARNESS_SOURCE and run["head_branch"]=="experiment/h3452-android16-product-host"
    assert run["head_repository"]["full_name"]=="lly8666/wbd-next" and run["repository"]["full_name"]=="lly8666/wbd-next"
    assert run["status"]=="completed" and run["conclusion"]=="success","baseline workflow not green"
    actual=[x for x in jobs["jobs"] if x["name"]=="actual-x86-exact-apk"]
    assert len(actual)==1 and actual[0]["status"]=="completed" and actual[0]["conclusion"]=="success","actual product job not green"
    p=find_artifacts(buildarts,"h3452-same-source-private-fixture",BUILD_RUN,CLIENT_SOURCE)
    q=find_artifacts(arts,"h3452-exact-apk-header-recheck-report",BASELINE_RUN,BASELINE_HARNESS_SOURCE)
    pd=check_zip(a.package_zip,p);qd=check_zip(a.report_zip,q)
    assert p["id"]==PACKAGE_ARTIFACT and pd==PACKAGE_ZIP_SHA
    assert q["id"]==BASELINE_REPORT_ARTIFACT and qd==BASELINE_REPORT_ZIP_SHA
    with zipfile.ZipFile(a.package_zip) as z:
        manifest=member(z,"manifest.json")
        assert a.manifest.read_bytes()==manifest
        m=json.loads(manifest);assert m["combined_source_sha"]==CLIENT_SOURCE and m["product_base"]==SERVER_SOURCE
        assert sha(a.apk)==m["apk_sha256"]==sha_bytes(member(z,"H3452-private-fixture.apk"))
        assert sha(a.business)==sha_bytes(member(z,"H3452-ordinary-witness.apk"))
    with zipfile.ZipFile(a.report_zip) as z:
        b=json.loads(member(z,"h3452-result.json"))
        raw=json.loads(member(z,"h3452-runner-raw-result.json"))
        prov=json.loads(member(z,"provenance.json"))
        assert member(z,"exact-product-manifest.json")==manifest
        assert member(z,"host-stop-verdict.txt").strip()==b"DRAINED"
    assert prov=={"apk_source_sha":CLIENT_SOURCE,"harness_source_sha":BASELINE_HARNESS_SOURCE,"frozen_apk_artifact_id":PACKAGE_ARTIFACT,"original_peer_artifact_id":18479523968}
    assert raw["source_sha"]==BASELINE_HARNESS_SOURCE
    assert b["source_sha"]==CLIENT_SOURCE and b["harness_source_sha"]==BASELINE_HARNESS_SOURCE and b["server_source"]==SERVER_SOURCE
    assert dict(b,source_sha=BASELINE_HARNESS_SOURCE)==dict(raw,harness_source_sha=BASELINE_HARNESS_SOURCE)
    assert b["verdict"]=="PASS_ACTUAL_ROOTLESS_NORMAL_OFF_PRIVATE_BUSINESS_STOP",b.get("verdict")
    for k in ("private_session_removed","server_tun_removed","server_policy_restored","host_links_removed","host_namespaces_removed"):assert b[k] is True,k
    assert b["server_exit"]==0
    for role in ("client","server"):
        s=b["original_owner_stop"][role];assert s["joined_reader"] is True and s["generations"]
    verify_business(b["actual_business"])
    wire=b["actual_business"]["wire_header_summary"]
    assert wire["snaplen"]==54 and wire["protected_payload_capture"] is False
    assert wire["up"]>0 and wire["down"]>0 and wire["matched_header_frames"]==wire["up"]+wire["down"]
    h=find_artifacts(read(a.hol_artifacts_json),"h3454-independent-hol-witness-apk",WITNESS_RUN,WITNESS_SOURCE)
    assert h["id"]==WITNESS_ARTIFACT and check_zip(a.hol_zip,h)==WITNESS_ZIP_SHA
    with zipfile.ZipFile(a.hol_zip) as z:assert sha(a.hol)==sha_bytes(member(z,"hol-witness.apk"))
    assert sha(a.peer_zip)==PEER_ZIP_SHA
    return {"build_run":BUILD_RUN,"original_partial_report_artifact":ORIGINAL_REPORT_ARTIFACT,"original_partial_report_sha256":ORIGINAL_REPORT_SHA,"baseline_harness_source":BASELINE_HARNESS_SOURCE,"baseline_run":BASELINE_RUN,"baseline_actual_job":actual[0]["id"],"client_source":CLIENT_SOURCE,"server_source":SERVER_SOURCE,"baseline_report_artifact":q["id"],"baseline_report_zip_sha256":qd,"package_artifact":p["id"],"package_zip_sha256":pd,"product_apk_sha256":sha(a.apk),"ordinary_apk_sha256":sha(a.business),"hol_app_artifact":WITNESS_ARTIFACT,"hol_app_sha256":sha(a.hol),"hol_source":WITNESS_SOURCE,"baseline_business_receipts_verified":True,"baseline_original_stop_verified":True}

def main():
    ap=argparse.ArgumentParser()
    for key in ("out","bundle","apk","manifest","shizuku","business","hol","icmp","build_run_json","build_jobs_json","build_artifacts_json","original_report_zip","baseline_run_json","baseline_jobs_json","baseline_artifacts_json","package_zip","report_zip","hol_artifacts_json","hol_zip","peer_zip"):
        ap.add_argument("--"+key.replace("_","-"),dest=key,type=pathlib.Path,required=True)
    ap.add_argument("--verify-only",action="store_true")
    a=ap.parse_args()
    for k,v in vars(a).items():
        if isinstance(v,pathlib.Path):setattr(a,k,v.resolve())
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3454-no-hol-calibration"
    # Exact checkout, no tracked changes. Test-only untracked overlay allowed.
    assert subprocess.check_output(["git","-C",str(ROOT),"rev-parse","HEAD"],text=True).strip()==CLIENT_SOURCE
    subprocess.run(["git","-C",str(ROOT),"diff","--exit-code","HEAD"],check=True)
    rec={"scope":"new isolated stock Android16 actual Normal Off one C2S record gap; not production or broad no-HOL qualification","runner_source":os.environ["GITHUB_SHA"],"rootless_hol":"NOT_RUN"}
    a.out.mkdir(parents=True,exist_ok=True)
    try:
        # Prior artifact gate happens before imports of lab runner and before any Android command.
        rec["prior_gate"]=prior_gate(a)
        if a.verify_only:
            rec["verdict"]="PRIOR_GATE_VERIFIED_NO_ANDROID_COMMANDS"
            return
        for d in ("tools","tools/android16-original-peer-fixture","tools/android16-ordinary-business-harness","tools/android16-product-host"):
            sys.path.insert(0,str(ROOT/d))
        import launcher
        from peer_fixture import stock_network,original_peer,PRODUCT
        from harness import verify_native_owner_stop,validate_product_ready
        from hol_harness import run_android_record_gap
        from icmp_structure import run_icmp,structural_audit
        assert PRODUCT==SERVER_SOURCE
        m=launcher.validate_real_artifact(a.apk,a.manifest)
        assert m["combined_source_sha"]==CLIENT_SOURCE and m["apk_sha256"]==rec["prior_gate"]["product_apk_sha256"]
        # Fresh, independently authenticated/ready original session. The prior exact-APK
        # baseline already passed full business. Avoid overlapping old application flows.
        with stock_network(a.out,rec,True):
            with original_peer(a.out,a.bundle,rec) as session:
                original_business=launcher.run_authenticated_business
                def only_hol(live,ready,out,mtu=1200,weak=False):
                    assert live is session and ready.client_source_sha==CLIENT_SOURCE and not weak
                    validate_product_ready(live,ready)
                    rec["real_ready"]=True
                    gapout=a.out/"h3454-actual-record-gap"
                    result=run_android_record_gap(live,ready,a.hol,gapout)
                    try:result["record_structure"]=structural_audit(gapout)
                    except Exception as e:result["record_structure"]={"verdict":"INCONCLUSIVE","error":type(e).__name__+":"+str(e)}
                    # A separate ordinary App and capture interval; no extra pings
                    # are injected during the one-record loss experiment.
                    try:result["icmp"]=run_icmp(live,ready,a.icmp,a.out/"h3454-actual-icmp")
                    except Exception as e:result["icmp"]={"verdict":"INCONCLUSIVE","error":type(e).__name__+":"+str(e)}
                    return result
                # Runner-only dependency substitution: original launcher still performs
                # real profile import, consent, actual_ready, and its original finally Stop.
                launcher.run_authenticated_business=only_hol
                try:
                    rec["actual_record_gap"]=launcher.integrate_real_session(session,a.apk,a.manifest,a.shizuku,a.business)
                finally:launcher.run_authenticated_business=original_business
            rec["original_owner_stop"]=verify_native_owner_stop(a.out/"h3452-host/client-native.log",a.out/"linux-server.log")
        assert (a.out/"h3452-host/host-stop-verdict.txt").read_text().strip()=="DRAINED"
        verdict=rec["actual_record_gap"]["separate_verdicts"]
        rec["rootless_hol"]=verdict["independent_business_without_outer_hol"]
        assert rec["rootless_hol"]=="PASS_DURING_OBSERVED_EXACT_GAP","actual Android no-HOL incomplete"
        rec["verdict"]="PASS_REAL_ANDROID_C2S_GAP_AND_STOP"
    except Exception as e:
        rec["error"]=type(e).__name__+":"+str(e);raise
    finally:
        (a.out/"h3454-android-result.json").write_text(json.dumps(rec,indent=2)+"\n")
        print(json.dumps(rec,indent=2))
if __name__=="__main__":main()
