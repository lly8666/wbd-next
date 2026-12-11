"""Prepare only a pinned, incremental ACK-diagnostic tree in the CI runner."""
import hashlib,json,os,pathlib,re,subprocess,sys
PINS = json.loads(r'''{"windows":{"stock":"234bd76f29a7a5b71fef4b319bcf85067b9ac464","source":"50445eba671f6b20702612999f5940cc5742c696","fixture":"49c45d19a3d982c4cd5acc1c1bb36bac1a8795e8","tree":"556ece4d79dbb6460cbcbb168c9ac4f6ddf70f6f","prepare":"tools/m0_down_app_gap_build.py","patch":"tools/m0_route4_down_win_ack.patch","digest":"4c356edf179a769016f74d6b9cdf36db08073ed742e0a78126bc02c3dd54d2f1","newtree":"35bb5671bd81e6e4409c1c5db1fdd4925aa2c0a3","paths":["crates/wbd-engine/src/v4_rust_tcp/flow.rs","crates/wbd-engine/src/v4_rust_tcp/route4.rs","crates/wbd-engine/src/v4_rust_tcp/route4_win_ack.rs","crates/wbd-engine/src/v4_windows_native_runtime.rs","crates/wbd-engine/src/v4_windows_rust_tcp.rs"],"blobs":{"crates/wbd-engine/src/v4_rust_tcp/route4.rs":"18cc25303fc3a5cbcd35f404b995d15b43ad1430","crates/wbd-engine/src/v4_rust_tcp/flow.rs":"8cabf127e4582ab8058a8d45eefbf9e0899849b0","crates/wbd-engine/src/v4_windows_rust_tcp.rs":"747d523b8f3943e2a372cc5a24f4a4e79d626467","crates/wbd-engine/src/v4_windows_native_runtime.rs":"fc20e3d69e62983deb03599bf283d8eec5d2635e","crates/wbd-engine/src/v4_rust_tcp/route4_win_ack.rs":"c41baf381731dd126909fdd27a1761d5f1759ddf"}},"linux":{"stock":"40984f4e7817dea685754cd7d50b6f23fe27f1b8","source":"79ca06a144f6ef051e1437712c5874686f252525","fixture":"dcb21bff445591f58e45ebce892795c9b9d65a44","tree":"cf218b40e2c5f6ad390e070dfe51611a3787a40c","prepare":"tools/m0_route4_fixture.py","patch":"tools/m0_route4_down_linux_ack.patch","digest":"82f6b40d4a05976e6028746692e8ac0548e46e3d6645ba863b71ad570e15b86f","newtree":"26ced2f9b1c6200d591ea71e2ff910b9db774824","blobs":{"crates/wbd-engine/src/v4_rust_tcp/route4.rs":"4f2dfa37bdd960635d14a0ba74a9373323bb6293","crates/wbd-engine/src/v4_fec2_live_rx.rs":"0504287edc96ea48dfe3342ad8f3745fd112ae70","crates/wbd-engine/src/v4_owner_crypto.rs":"31aa8f5d7f21afce5b56448e9615dca48a553162","crates/wbd-engine/src/v4_embedded_go.rs":"793c021fbe8f7f213c3418a45bc8d6e4b0f6af94","crates/wbd-engine/src/v4_rust_tcp/flow.rs":"4a955945dfcbee14884151ee4c85d25aeb4a7e7a","crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs":"baddf1cea8deeb9d8e2c069216531f18d66472f7","crates/wbd-engine/src/v4_rust_tcp/linux_owner.rs":"a2352eb51f4c7acfd605c7ebebe34bc4548a90c9"},"paths":["crates/wbd-engine/src/v4_rust_tcp/route4.rs","crates/wbd-engine/src/v4_fec2_live_rx.rs","crates/wbd-engine/src/v4_owner_crypto.rs","crates/wbd-engine/src/v4_embedded_go.rs","crates/wbd-engine/src/v4_rust_tcp/flow.rs","crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs","crates/wbd-engine/src/v4_rust_tcp/linux_owner.rs"]}}''')

def git(*a,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*a],input=data,env=env,
                          check=True,stdout=subprocess.PIPE).stdout
def rev(x):return git("rev-parse",x).decode().strip()

def prepare(role):
    pins=PINS[role]
    fixture=os.environ["GITHUB_SHA"]
    assert os.environ["GITHUB_ACTIONS"]=="true" and re.fullmatch(r"[0-9a-f]{40}",fixture)
    assert (sys.platform=="win32")== (role=="windows") and rev("HEAD")==fixture
    assert not git("status","--porcelain","--untracked-files=no")
    out=pathlib.Path(os.environ["RUNNER_TEMP"])
    raw=git("show",fixture+":"+pins["patch"])
    assert hashlib.sha256(raw).hexdigest()==pins["digest"],"ACK_DIAGNOSTIC_OVERLAY_DIGEST"
    # Replay the original exact, separately verified DOWN diagnostic source.
    prior=out/("m0-ack-submit-base-"+role+".py")
    prior.write_bytes(git("show",pins["fixture"]+":"+pins["prepare"]))
    git("checkout","--detach",pins["fixture"])
    args=pins.get("prepare_args",[] if role=="windows" else ["prepare"])
    subprocess.run([sys.executable,str(prior),*args],check=True,
                   env={**os.environ,"GITHUB_SHA":pins["fixture"],"GITHUB_ENV":str(out/"m0-ack-submit-base.env")})
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(pins["source"],pins["stock"],pins["tree"])
    got={s.rsplit("\t",1)[1] for s in git("apply","--numstat","-",data=raw).decode().splitlines()}
    assert got==set(pins["paths"]),"ACK_DIAGNOSTIC_OVERLAY_SCOPE"
    git("apply","--index","--check","-",data=raw)
    git("apply","--index","-",data=raw)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==sorted(got)
    tree=git("write-tree").decode().strip()
    assert tree==pins["newtree"],"ACK_DIAGNOSTIC_OVERLAY_TREE"
    for path,digest in pins.get("blobs",{}).items():assert rev(tree+":"+path)==digest
    env={**os.environ,"GIT_AUTHOR_NAME":"M0 CI","GIT_COMMITTER_NAME":"M0 CI",
         "GIT_AUTHOR_EMAIL":"m0-ci@example.invalid","GIT_COMMITTER_EMAIL":"m0-ci@example.invalid",
         "GIT_AUTHOR_DATE":"1735689600 +0000","GIT_COMMITTER_DATE":"1735689600 +0000"}
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",pins["stock"],"-F","-",
               data=("lab: bounded DOWN reverse ACK diagnostic ("+role+")\n").encode(),env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,pins["stock"],tree)
    receipt=dict(schema="M0_DOWN_ACK_NATIVE_V1",role=role,fixture_sha=fixture,base_sha=pins["stock"],
                 prior_source=pins["source"],prior_tree=pins["tree"],source_sha=source,tree_sha=tree,
                 patch_sha256=pins["digest"],paths=sorted(got))
    (out/"down-ack-source.json").write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8") as f:
        f.write("WBD_DOWN_ACK_SOURCE="+source+"\n")
    print("WBD_DOWN_ACK_EXACT_SOURCE "+json.dumps(receipt))


def verify():
    event=os.environ["GITHUB_SHA"]
    assert rev("HEAD")==event and os.environ["GITHUB_ACTIONS"]=="true"
    common=os.environ.get("WBD_DOWN_ACK_EXPECTED_SOURCE_FIXTURE",event)
    common_run=os.environ.get("WBD_DOWN_ACK_PACKAGE_RUN",os.environ["GITHUB_RUN_ID"])
    issued={}
    for role in ("windows","linux"):
        prefix="WBD_DOWN_ACK_"+role.upper()+"_"
        pin=os.environ.get(prefix+"FIXTURE",common)
        producer=os.environ.get(prefix+"RUN",common_run)
        assert re.fullmatch(r"[0-9a-f]{40}",pin) and producer.isdecimal()
        assert (pin==event)==(producer==os.environ["GITHUB_RUN_ID"])
        issued[role]=(pin,producer)
    w=pathlib.Path("current-ab");l=pathlib.Path("linux-dual-tcp-candidate")
    frames={}
    ex={}
    def read(d,name):return json.loads((d/name).read_text(encoding="utf-8-sig"))
    def digest(d,name):
        with (d/name).open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
    def envline(k,v):
        assert re.fullmatch(r"[0-9a-f]+",v)
        return k+"="+v+"\n"
    for role,folder in (("windows",w),("linux",l)):
        p=PINS[role]
        r=read(folder,"down-ack-source.json")
        expected=dict(schema="M0_DOWN_ACK_NATIVE_V1",role=role,fixture_sha=issued[role][0],base_sha=p["stock"],
                      prior_source=p["source"],prior_tree=p["tree"],tree_sha=p["newtree"],
                      patch_sha256=p["digest"],paths=sorted(p["paths"]))
        assert all(r.get(k)==v for k,v in expected.items()),"ACK_PACKAGE_SOURCE_PROVENANCE"
        assert re.fullmatch("[0-9a-f]{40}",r["source_sha"]) and r["source_sha"]!=p["source"]
        frames[role]=r
    dll=read(w,"current-dll-manifest.json");go=read(w,"timer-go-manifest.json");lm=read(l,"manifest.json")
    assert frames["windows"]["source_sha"]==dll["source_sha"]==go["source_sha"] and dll["lab"] is False
    assert frames["linux"]["source_sha"]==lm["source_sha"] and lm["architecture"]=="x86_64"
    assert dll["dll"]==digest(w,"wbd_engine.dll") and go["exe"]==digest(w,"wbd-client-embedded.exe")
    assert go["exe"]=="c613fc0eb38a846f7f71b54d6dfb87688c4625176cdd403a4cab73d108695a0f","ACK_WINDOWS_GO_BUILD_DIVERGED"
    out=pathlib.Path("h2442-out")
    (out/"inner-stall-build-identity.json").write_text(json.dumps(frames)+"\n",encoding="utf-8")
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8") as f:
        for k,v in (("EXPECTED_PRODUCT_SHA",frames["windows"]["source_sha"]),
                    ("EXPECTED_LINUX_SHA",frames["linux"]["source_sha"]),("HELD300_WIN_EXE",go["exe"]),
                    ("HELD300_WIN_DLL",dll["dll"]),("FROZEN_WIN_RUN",issued["windows"][1])):
            f.write(envline(k,v))
    print("WBD_DOWN_ACK_CHECKED_PACKAGE_PAIR "+json.dumps(frames),flush=True)
if __name__=="__main__":
    if sys.argv[1]=="verify":verify()
    else:prepare(sys.argv[1])
