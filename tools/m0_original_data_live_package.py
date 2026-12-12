"""Stage proven Rust diagnostic libraries over the original two normal Go binaries."""
import hashlib,json,os,pathlib,shutil
P=pathlib.Path
def h(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def read(p):return json.loads(p.read_text(encoding="utf-8-sig"))
def write(p,o):p.write_text(json.dumps(o,indent=2)+"\n",encoding="utf-8")
B=P("linux-dual-tcp-bundle");C=P("linux-dual-tcp-candidate")
shutil.copytree(B,C)
repair=os.environ.get("WBD_M0_HEAD_PAIR")=="1"
patch=os.environ["RETRY_PATCH_SHA256"]
win_base=os.environ["EXPECTED_PRODUCT_SHA"];linux_base=os.environ["EXPECTED_LINUX_SHA"]
features="m0_v4_embedded_go,m0_v4_probe,fec2_product_record,native_fec_acceleration,winxdp_native_trial"
full={}
for arm,out,lp,wp in (("B",B,P("orig-native-linux-b"),P("orig-native-win-b")),
                       ("C",C,P("orig-native-linux-c"),P("orig-native-win-c"))):
    c=arm=="C";need=patch if c else "none"
    lr=read(lp/"down-ack-source.json");wr=read(wp/"down-ack-source.json")
    assert lr["schema"]==wr["schema"]=="M0_ORIGINAL_DATA_V1" and lr["role"]=="linux" and wr["role"]=="windows"
    assert lr["base_sha"]==linux_base and wr["base_sha"]==win_base
    assert lr["exact_acked_tree"]=="26ced2f9b1c6200d591ea71e2ff910b9db774824"
    assert wr["exact_acked_tree"]=="35bb5671bd81e6e4409c1c5db1fdd4925aa2c0a3"
    if repair:
        assert lr.get("retx_overlay_sha256","none")==wr.get("retx_overlay_sha256","none")=="none"
        assert lr.get("head_repair_sha256","none")==need
        if c:
            assert lr["head_repair"]=="54ee67f2a5237ea3a6ad1508b7f42dc8ab2ab84b"
            assert lr["head_repair_tests"]=="54ee67f2a5237ea3a6ad1508b7f42dc8ab2ab84b"
            assert lr["source_sha"]=="276250bbd45eb88b73f33d61050bb82d438b3434"
            assert lr["baseline_source"]==full["B"]["linux"]["source_sha"]=="ce78b8894c0f7bc931c28f9b7230406ade497687"
    else:
        assert lr.get("retx_overlay_sha256","none")==wr.get("retx_overlay_sha256","none")==need
    if os.environ.get("WBD_W3_ORIGINAL_COVER_LIVE")=="2":
        assert lr["rolling_cover_witness"]==wr["rolling_cover_witness"]=="THREE_EDGE_WINDOWS_LATE_COPY_V1"
    if os.environ.get("WBD_W3_ORIGINAL_FRONTIER")=="1":
        assert lr["frontier_owner_witness"]==wr["frontier_owner_witness"]=="OWNER_ADVANCE_SAME_HEAD_NATIVE_COPY_V1"
    assert lr["fixture_sha"]==os.environ["WBD_ORIGINAL_LINUX_"+arm+"_FIXTURE"]
    assert wr["fixture_sha"]==os.environ["WBD_ORIGINAL_WINDOWS_"+arm+"_FIXTURE"]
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
                                  retry_patch_sha256=('none' if repair else need),rust_library_provenance=wr))
    full[arm]=dict(windows=wr,windows_dll=dll["dll"],linux=lr,linux_so=lm["sha256"]["libwbd_engine.so"])
assert (full["B"]["windows_dll"]==full["C"]["windows_dll"])==repair
if repair:assert full["B"]["windows"]==full["C"]["windows"]
assert full["B"]["linux_so"]!=full["C"]["linux_so"]
if repair:
    # Both original pins have passed. Stage the same OFF-by-default library
    # on both sides for a within-runner switchback, never label it old B.
    full["archived_reference_not_run"]=full["B"]["linux"]
    for n in ("libwbd_engine.so","manifest.json","SHA256SUMS"):shutil.copy2(C/n,B/n)
    assert all(h(B/n)==h(C/n) for n in ("libwbd_engine.so","wbd-v4-server","wbd-v4-client"))
    full["B"].update(linux=full["C"]["linux"],linux_so=full["C"]["linux_so"])
    print("WBD_M0_CROSSOVER_IDENTICAL_LINUX",full["C"]["linux_so"])
write(P("h2442-out")/"original-package-provenance.json",full)
print("WBD_M0_ORIGINAL_DATA_LIVE_PROVENANCE_B_AND_C_CHECKED")


