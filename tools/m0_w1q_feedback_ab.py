"""CI-only sequential W1Q Normal OFF TCP300 A/B; keep stock binary and candidate separate."""
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
WIN="234bd76f29a7a5b71fef4b319bcf85067b9ac464"
WIN_EXE="c613fc0eb38a846f7f71b54d6dfb87688c4625176cdd403a4cab73d108695a0f"
WIN_DLL="d78efe40c8af854d8bc0168548f7b055ff33ef09406e3652c3653f2432aa5f57"
PATCH="tools/m0_w1q_feedback_ab.patch"
FILES=["crates/wbd-engine/src/v4_windows_native_runtime.rs","crates/wbd-engine/src/v4_windows_rust_tcp.rs"]
FEATURES="m0_v4_embedded_go,m0_v4_probe,fec2_product_record,native_fec_acceleration,winxdp_native_trial"
def git(*a,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*a],check=True,input=data,env=env,stdout=subprocess.PIPE).stdout
def rev(x):return git("rev-parse",x).decode().strip()
def sha(x):return hashlib.sha256(x).hexdigest()
def local_manifest():
    fixture=os.environ["GITHUB_SHA"]
    assert os.environ["GITHUB_ACTIONS"]=="true" and sys.platform=="win32" and rev("HEAD")==fixture
    patch=git("show",fixture+":"+PATCH)
    return fixture,patch
def env(k,v):
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8",newline="\n") as f:f.write(f"{k}={v}\n")
def prepare():
    fixture,patch=local_manifest()
    git("checkout","--detach",WIN)
    git("apply","--check","--index","-",data=patch);git("apply","--index","-",data=patch)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==FILES
    tree=git("write-tree").decode().strip()
    g=os.environ.copy()
    for k in ("AUTHOR","COMMITTER"):
        g.update({f"GIT_{k}_NAME":"M0 CI",f"GIT_{k}_EMAIL":"m0-ci@example.invalid",f"GIT_{k}_DATE":"1735689600 +0000"})
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",WIN,"-F","-",
        data=b"lab: W1Q optional RX gate with a queued inner turn\n",env=g).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,WIN,tree)
    r=dict(schema="W1Q_FEEDBACK_AB_1",base_sha=WIN,fixture_sha=fixture,source_sha=source,tree_sha=tree,patch_sha256=sha(patch),paths=FILES)
    (pathlib.Path(os.environ["RUNNER_TEMP"])/"w1q-feedback-source.json").write_text(json.dumps(r)+"\n",encoding="utf-8")
    env("WBD_W1Q_FEEDBACK_AB_SOURCE",source)
    print("WBD_W1Q_FEEDBACK_AB_BUILD "+json.dumps(r))
def stage():
    fixture,patch=local_manifest()
    src=pathlib.Path("feedback-ready")
    base=pathlib.Path("carrier-ab/B")
    def read(root,name):
        return json.loads((root/name).read_text(encoding="utf-8-sig"))
    r=read(src,"w1q-feedback-source.json"); b=read(base,"identity.json")
    dll=read(src,"current-dll-manifest.json"); go=read(src,"timer-go-manifest.json")
    reverse=os.environ.get("WBD_W3_W1Q_FEEDBACK_REVERSE")=="1"
    build_fixture="c473fad0605ce1d1c5e7986fb85a8484fae5bddf" if reverse else fixture
    build_run="48264872381" if reverse else os.environ["GITHUB_RUN_ID"]
    assert r["schema"]=="W1Q_FEEDBACK_AB_1" and r["base_sha"]==WIN and r["fixture_sha"]==build_fixture and r["patch_sha256"]==sha(patch)
    if reverse:
        assert r["source_sha"]=="2679889427648bc806f0d0553c0283185930a9a7"
        assert dll["dll"]=="bdda79ff8c06b5021ce340aaf74046eb82fafd203f4563583c0655837244bcc2"
    assert r["paths"]==FILES and all(re.fullmatch("[0-9a-f]{40}",r[k]) for k in ("source_sha","tree_sha"))
    assert r["source_sha"]!=WIN and r["source_sha"]==dll["source_sha"]==go["source_sha"]
    assert dll["lab"] is False and b["lab"] is False and dll["features"]==b["features"]==FEATURES
    assert b["source_sha"]==WIN and b["dll"]==WIN_DLL and b["exe"]==go["exe"]==WIN_EXE
    for file,v in (("wbd_engine.dll",dll["dll"]),("wbd-client-embedded.exe",go["exe"])):
        assert sha((src/file).read_bytes())==v
    assert dll["dll"]!=WIN_DLL
    dst=pathlib.Path("carrier-ab/C");dst.mkdir(exist_ok=False)
    for f in ("wbd_engine.dll","wbd-client-embedded.exe"):shutil.copyfile(src/f,dst/f)
    c=dict(source_sha=r["source_sha"],artifact_run=build_run,carrier="WinXDP",exe=go["exe"],dll=dll["dll"],features=dll["features"],lab=dll["lab"])
    (dst/"identity.json").write_text(json.dumps(c)+"\n",encoding="utf-8")
    out=pathlib.Path("h2442-out");out.mkdir(exist_ok=True)
    (out/"w1q-feedback-build.json").write_text(json.dumps({"candidate_source":r,"candidate":c,"baseline":b,"test_fixture_sha":fixture,"reverse":reverse})+"\n",encoding="utf-8")
    env("EXPECTED_W1Q_FEEDBACK_CANDIDATE_SHA",r["source_sha"])
    print("WBD_W1Q_FEEDBACK_PAIR "+json.dumps({"baseline":b,"candidate":c,"patch":r["patch_sha256"]}))
def receipt(row,win_log):
    variant={"B":"baseline","C":"candidate"}[row["arm"]]
    def record(tag):
        a=re.findall(r"\b"+tag+r"\s+([^\r\n]+)",win_log)
        [line]=a
        return {k:int(v) for k,v in re.findall(r"\b(\w+)=(\d+)",line)}
    native=record("WBD_WIN_RUST_TCP_STOP")
    wire=record("WBD_XDP_RX_STOP")
    deferred=re.findall(r"\bWBD_M0_W1Q_FEEDBACK_DEFER_STOP turns=(\d+)\b",win_log)
    if variant=="candidate":[turns]=map(int,deferred)
    else:
        assert not deferred
        turns=None
    [rx]=row["server"]["peers"]
    g=rx["rx_gap_episodes_ge_200ms"]
    bins=rx["rx_bytes_per_second"]
    return dict(variant=variant,windows_source=row["identity"]["source_sha"],windows_dll=row["identity"]["dll"],
        linux_source=row["server_source_sha"],gate_deferrals=turns,middle_ingress_full=native["ingress_full"],middle_attempts=native["middle_attempts"],
        xdp_dropped=wire["dropped"],xdp_truncated=wire["truncated"],steady_mbps=row["normal_tcp300"]["steady_goodput_mbps"],
        gap_ge1_n=sum(e["duration_s"]>=1 for e in g),gap_ge1_total_s=sum(e["duration_s"] for e in g if e["duration_s"]>=1),
        gap_ge200ms_n=len(g),gap_ge200ms_total_s=sum(e["duration_s"] for e in g),
        max_full_gap_s=row["normal_tcp300"]["max_full_window_rx_gap_s"],zero_bins=[i for i,e in enumerate(bins) if not e],received_bytes=rx["received"])
if __name__=="__main__":
    {"prepare":prepare,"stage":stage}[sys.argv[1]]()
