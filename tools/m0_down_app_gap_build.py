"""Pin a Windows-only application-gap diagnostic on the proven bounded c62 source tree."""
import hashlib,json,os,pathlib,re,subprocess,sys

OLD="e5643a57c232b2527c1c60d9cc20d93a721fd6ee"
OLD_TREE="c62fc3befcf67f0334ac691316ced5a0a27efb1b"
OLD_SOURCE="a35a362cadc0ad6a6817dc173a2d0a1cebf26251"
STOCK="234bd76f29a7a5b71fef4b319bcf85067b9ac464"
PATCH_SHA="63a2717d0b57473e9a1c19b6b17c8b10e863fef979c0d9cc654b3dc07c787bb9"
FILES=json.loads(r'''{"crates/wbd-engine/src/v4_rust_tcp/route4.rs":{"before":"d082d25f552058d98e2525805b3c054e2a3d2b87bd910ea7adb8cb2179113d3c","after":"566100a45babd00cd222d937609d4cf3122166f9944d2964c3d076b5751a84de"},"crates/wbd-engine/src/v4_windows_native_runtime.rs":{"before":"54c901e24776c89a33128c4d97a7eb2a8b800164d9826c0574b0aacc167ef00d","after":"34e0b9432907e3cdeea2fa0e7938845993c7216e22ed65f073027f0bacb2cb43"}}''')

def git(*args,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*args],input=data,env=env,stdout=subprocess.PIPE,check=True).stdout
def rev(x):return git("rev-parse",x).decode().strip()
def sha(raw):return hashlib.sha256(raw).hexdigest()

def prepare():
    event=os.environ["GITHUB_SHA"]
    assert sys.platform=="win32" and os.environ["GITHUB_ACTIONS"]=="true" and re.fullmatch("[0-9a-f]{40}",event)
    assert rev("HEAD")==event
    out=pathlib.Path(os.environ["RUNNER_TEMP"])
    patch=git("show",event+":tools/m0_route4_down_app_gap.patch")
    assert sha(patch)==PATCH_SHA,"diagnostic overlay bytes changed"
    original=out/"m0-gap-frozen-prepare.py"
    original.write_bytes(git("show",OLD+":tools/m0_route4_fixture.py"))
    git("checkout","--detach",OLD)
    subprocess.run([sys.executable,str(original),"prepare"],env={**os.environ,"GITHUB_SHA":OLD},check=True)
    assert (rev("HEAD"),rev("HEAD^{tree}"),rev("HEAD^"))==(OLD_SOURCE,OLD_TREE,STOCK)
    for p,v in FILES.items():assert sha(git("show","HEAD:"+p))==v["before"],p
    git("apply","--index","--check","-",data=patch)
    git("apply","--index","-",data=patch)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==sorted(FILES)
    for p,v in FILES.items():assert sha(git("show",":"+p))==v["after"],p
    tree=git("write-tree").decode().strip()
    env=dict(os.environ)
    for key in ("AUTHOR","COMMITTER"):
        env.update({f"GIT_{key}_NAME":"M0 CI",f"GIT_{key}_EMAIL":"m0-ci@example.invalid",f"GIT_{key}_DATE":"1735689600 +0000"})
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",STOCK,"-F","-",
        data=b"lab: one application event diagnostic (windows)\n",env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,STOCK,tree)
    receipt=dict(schema="M0_DOWN_APP_GAP_NATIVE_1",role="windows",base_sha=STOCK,fixture_sha=event,
                 old_tree=OLD_TREE,tree_sha=tree,source_sha=source,patch_sha256=PATCH_SHA,paths=sorted(FILES))
    (out/"up-probe-source.json").write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8") as f:f.write("WBD_UP_PROBE_SOURCE="+source+"\n")
    print("WBD_DOWN_APP_GAP_BUILD "+json.dumps(receipt))

if __name__=="__main__":
    prepare()
