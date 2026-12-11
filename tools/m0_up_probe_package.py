"""Locked native CI preparation only: one Windows UP sender or Linux UP receiver overlay."""
import hashlib,json,os,pathlib,re,subprocess,sys

PINS=json.loads(r'''{"windows":{"base":"234bd76f29a7a5b71fef4b319bcf85067b9ac464","patch":"tools/m0_route4_win_up_retry.patch","digest":"54f7cf0184511b9e4bd4711411541cc1e38e2062d36129668f383712fcdb8d02","paths":["crates/wbd-engine/src/v4_rust_tcp/client_owner.rs","crates/wbd-engine/src/v4_rust_tcp/flow.rs","crates/wbd-engine/src/v4_rust_tcp/mod.rs","crates/wbd-engine/src/v4_rust_tcp/win_up_retry.rs","crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs","crates/wbd-engine/src/v4_windows_native_runtime.rs","crates/wbd-engine/src/v4_windows_rust_tcp.rs"],"tree":"bc81a7ef6101166a1161ebdcbd531a6558f78665","postimage":{"crates/wbd-engine/src/v4_rust_tcp/client_owner.rs":"232746cf208f3ad1ecf1f2432d4898e8c591854c","crates/wbd-engine/src/v4_rust_tcp/flow.rs":"3b2ac8119744cfb53d62b795f0b16abf66e24b37","crates/wbd-engine/src/v4_rust_tcp/mod.rs":"690d866bb5ea150e61893bdb4224f9c94012425c","crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs":"f103ecc2ce8cd3f96e52b1a664a7dcad91c0414c","crates/wbd-engine/src/v4_rust_tcp/win_up_retry.rs":"e05c04b77961c11451ba994ae6aceb953cff9e19","crates/wbd-engine/src/v4_windows_native_runtime.rs":"50f9e080446c6ec6ffa313f99d563cd81f5664b5","crates/wbd-engine/src/v4_windows_rust_tcp.rs":"637005e13f2f825826125d63e3cd513ea7e36477"}},"linux":{"base":"40984f4e7817dea685754cd7d50b6f23fe27f1b8","patch":"tools/m0_route4_linux_up_receive.patch","digest":"39e04627ada48ac870e9511dec8bbb8e1899a8976539875e07402d83e3a4f710","paths":["crates/wbd-engine/src/lib.rs","crates/wbd-engine/src/v4_fec2_live_rx.rs","crates/wbd-engine/src/v4_owner_crypto.rs","crates/wbd-engine/src/v4_embedded_go.rs","crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs","crates/wbd-engine/src/v4_rust_tcp/flow.rs","crates/wbd-engine/src/v4_rust_tcp/linux_owner.rs","crates/wbd-engine/src/v4_route4_up_probe.rs"],"tree":"4038774f771d62a86673abd6aeb15613cbb73d84","postimage":{"crates/wbd-engine/src/lib.rs":"eb9154e5ece6d77a4f5c6d8acfcaa991340b210a","crates/wbd-engine/src/v4_fec2_live_rx.rs":"a48ee2a95a53ddd6b0a10001c0eabcff8fd5ab80","crates/wbd-engine/src/v4_owner_crypto.rs":"1e80ef96eac2e4dacdf435f406e36e370806cb26","crates/wbd-engine/src/v4_embedded_go.rs":"90e810140bd70d0f41698c2f4883b75b6e5f262a","crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs":"ee8b43276f27c9a043c274b1e9af18b276787fa2","crates/wbd-engine/src/v4_rust_tcp/flow.rs":"21f0814cb31c33359a155b84d42eb034057685a2","crates/wbd-engine/src/v4_rust_tcp/linux_owner.rs":"dcdd21085ec4eaa3961e4ff6454669eb65a0cc62","crates/wbd-engine/src/v4_route4_up_probe.rs":"aeafe194ef1f4f37c1e92e4f7db45a446c68bc4a"}}}''')

def git(*args,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*args],input=data,env=env,stdout=subprocess.PIPE,check=True).stdout

def rev(ref):
    return git("rev-parse",ref).decode().strip()

def prepare(role):
    p=PINS[role]
    fixture=os.environ["GITHUB_SHA"]
    assert os.environ["GITHUB_ACTIONS"]=="true" and re.fullmatch(r"[0-9a-f]{40}",fixture) and rev("HEAD")==fixture
    raw=git("show",f'{fixture}:{p["patch"]}')
    assert hashlib.sha256(raw).hexdigest()==p["digest"],"UP overlay digest differs"
    assert not git("status","--porcelain","--untracked-files=no"),"fixture already changed"
    git("checkout","--detach",p["base"])
    assert rev("HEAD")==p["base"]
    git("apply","--index","--check",data=raw)
    git("apply","--index",data=raw)
    changed=git("diff","--cached","--name-only").decode().splitlines()
    assert sorted(changed)==sorted(p["paths"]),"UP overlay write set differs"
    tree=git("write-tree").decode().strip()
    if p["tree"]:assert tree==p["tree"],"exact whole-tree postimage differs"
    for path,oid in p["postimage"].items():
        assert rev(f'{tree}:{path}')==oid,(path,"exact postimage differs")
    env={**os.environ,"GIT_AUTHOR_NAME":"M0 native test","GIT_COMMITTER_NAME":"M0 native test",
         "GIT_AUTHOR_EMAIL":"m0-probe@invalid.example","GIT_COMMITTER_EMAIL":"m0-probe@invalid.example",
         "GIT_AUTHOR_DATE":"2000-01-01T00:00:00Z","GIT_COMMITTER_DATE":"2000-01-01T00:00:00Z"}
    s=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",p["base"],"-F","-",
          data=f"lab: bounded owned UP diagnostic ({role})\n".encode(),env=env).decode().strip()
    git("checkout","--detach",s)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(s,p["base"],tree)
    receipt={"schema":"M0_ROUTE4_UP_1","role":role,"fixture_sha":fixture,"base_sha":p["base"],
             "patch_sha256":p["digest"],"tree_sha":tree,"source_sha":s,"changed_paths":changed}
    out=pathlib.Path(os.environ["RUNNER_TEMP"])/"up-probe-source.json"
    out.write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8") as f:f.write(f"WBD_UP_PROBE_SOURCE={s}\n")
    print("WBD_UP_PROBE_EXACT_SOURCE "+json.dumps(receipt))

if __name__=="__main__":
    prepare(sys.argv[1])
