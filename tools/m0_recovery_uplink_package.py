"""Stage proven Rust diagnostic libraries over the original two normal Go binaries."""
import hashlib,json,os,pathlib,shutil
P=pathlib.Path
def h(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def read(p):return json.loads(p.read_text(encoding="utf-8-sig"))
def write(p,o):p.write_text(json.dumps(o,indent=2)+"\n",encoding="utf-8")
B=P("linux-dual-tcp-bundle");C=P("linux-dual-tcp-candidate")
shutil.copytree(B,C)
patch=os.environ["RETRY_PATCH_SHA256"]
win_base=os.environ["EXPECTED_PRODUCT_SHA"];linux_base=os.environ["EXPECTED_LINUX_SHA"]
features="m0_v4_embedded_go,m0_v4_probe,fec2_product_record,native_fec_acceleration,winxdp_native_trial"
full={}
lp=P("orig-native-linux-c");wp=P("orig-native-win-c")
for arm,out in (("B",B),("C",C)):
    need=patch
    lr=read(lp/"down-ack-source.json");wr=read(wp/"down-ack-source.json")
    assert lr["schema"]==wr["schema"]=="M0_ORIGINAL_DATA_V1" and lr["role"]=="linux" and wr["role"]=="windows"
    assert lr["base_sha"]==linux_base and wr["base_sha"]==win_base
    assert lr["exact_acked_tree"]=="26ced2f9b1c6200d591ea71e2ff910b9db774824"
    assert wr["exact_acked_tree"]=="35bb5671bd81e6e4409c1c5db1fdd4925aa2c0a3"
    for record in (wr,lr):
        assert "retx_overlay_sha256" not in record and record["head_repair_sha256"]==patch
        assert record["head_repair"]==record["head_repair_tests"]=="54ee67f2a5237ea3a6ad1508b7f42dc8ab2ab84b"
    assert wr["source_sha"]=="5a5e6b5b4c3d66167bb78c62f53e253538de3ab9" and wr["fixture_sha"]=="b489dcb174abc5ff6eaddd9c112ebef2ee666a2d"
    assert lr["source_sha"]=="276250bbd45eb88b73f33d61050bb82d438b3434" and lr["fixture_sha"]=="15e1007e146cb0f889a77a3406d25855c5b4f4af"
    lm=read(lp/"manifest.json")
    assert lm["source_sha"]==lr["source_sha"] and lm["architecture"]=="x86_64"
    assert h(lp/"libwbd_engine.so")==lm["sha256"]["libwbd_engine.so"]
    d=read(out/"manifest.json")
    assert d["source_sha"]==linux_base and d["architecture"]=="x86_64"
    assert h(out/"wbd-v4-server")=="ddb7edf21c7e887ec1eda6d648cd18ecaab004591c22bd18a0ee571912bbc22b"
    shutil.copy2(lp/"libwbd_engine.so",out/"libwbd_engine.so")
    d["sha256"]["libwbd_engine.so"]=lm["sha256"]["libwbd_engine.so"]
    d["retry_patch_sha256"]=need
    d["rust_library_provenance"]=lr
    d["scope"]="SAME_RUNNER_ORIGINAL_DATA_DIAGNOSTIC_NOT_RELEASE"
    d.pop("build_glibc",None);d.pop("build_container_image_id",None)
    d.get("elf_version_needs",{}).pop("libwbd_engine.so",None)
    write(out/"manifest.json",d)
    (out/"SHA256SUMS").write_text("".join(h(out/n)+"  "+n+"\n" for n in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so")))
    dll=read(wp/"current-dll-manifest.json");go=read(wp/"timer-go-manifest.json")
    assert dll["source_sha"]==go["source_sha"]==wr["source_sha"] and dll["features"]==features and dll["lab"] is False
    assert dll["dll"]==h(wp/"wbd_engine.dll")
    assert go["exe"]==h(wp/"wbd-client-embedded.exe")=="c613fc0eb38a846f7f71b54d6dfb87688c4625176cdd403a4cab73d108695a0f"
    dest=P("carrier-ab")/arm;dest.mkdir(parents=True)
    for n in ("wbd_engine.dll","wbd-client-embedded.exe"):shutil.copy2(wp/n,dest/n)
    write(dest/"identity.json",dict(source_sha=win_base,carrier="WinXDP",exe=go["exe"],dll=dll["dll"],features=features,lab=False,
                                  retry_patch_sha256=need,rust_library_provenance=wr))
    full[arm]=dict(windows=wr,windows_dll=dll["dll"],linux=lr,linux_so=lm["sha256"]["libwbd_engine.so"])
assert full["B"]==full["C"]
assert all(h(B/n)==h(C/n) for n in ("libwbd_engine.so","wbd-v4-server","wbd-v4-client"))
print("WBD_M0_RECOVERY_IDENTICAL_BINARIES",full["C"]["windows_dll"],full["C"]["linux_so"])
write(P("h2442-out")/"original-package-provenance.json",full)
print("WBD_M0_ORIGINAL_DATA_LIVE_PROVENANCE_B_AND_C_CHECKED")


