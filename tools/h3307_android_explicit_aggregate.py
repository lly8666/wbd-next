import json, pathlib, re, sys
root=pathlib.Path(sys.argv[1])
all_rows=[]
for p in sorted(root.rglob("h3307-android-explicit-verdict.json")):
    v=json.loads(p.read_text());assert v["pair"]["qualification"] and len(v["rows"])==4
    assert all(x["status"]=="VALID" for x in v["rows"])
    for r in v["rows"]:
        path=p.parent/f"{r['profile']}-{r['direction']}-{r['arm']}"
        m=json.loads((path/f"h3246-{r['direction']}"/"receipt.json").read_text())
        assert m["tcp_exact"] and r["stop"]["owned_tuns_removed"]
        assert r["stop"]["android"]["joined_reader"] and r["stop"]["linux"]["joined_reader"]
        tx="client" if r["direction"]=="up" else "server"
        rx="server" if tx=="client" else "client"
        a,b=m["app"]["tcp"][0],m["origin"]["tcp"][0]
        assert a["bytes"]==b["bytes"]==r["tcp_total_bytes"] and a["sha256"]==b["sha256"] and a["eof"] and b["eof"]
        pair={role:dict(copy=int(r[role]["stop"]["actual_copied"]),nocopy=int(r[role]["stop"]["not_copied"]),marked=sum(int(x["marked"]) for x in r[role]["pair_tx"]),suppressed=r[role]["suppressed"],decoded=r[role]["decoded"],delay_min=int(r[role]["stop"]["min_dispatch_delay_us"]),delay_max=int(r[role]["stop"]["max_dispatch_delay_us"])) for role in ("client","server")}
        raw={role:[s for s in r["raw_path"][role] if re.search(r"M0_GAME_M4_TX_REJECT_BREAKDOWN|WBD_M0_TCP_M4_CLOCK|H328[56]_.*STALL_RECOVERY_STOP|WBD_M0_WORK_CREDIT_STOP|H3305_RAW_SNDBUF_ADAPT_RESULT|H3305_RAW_SNDBUF_ADAPT_STOP",s)] for role in ("client","server")}
        o=dict(profile=r["profile"],direction=r["direction"],arm=r["arm"],mbps=r["tcp_mbps"],first30=r["first30_mbps"],last30=r["last30_mbps"],bytes=a["bytes"],sha256=a["sha256"],eof=True,stop=r["stop"],logical=r["logical_retry"],pair=pair,actual_sender_copy=pair[tx]["copy"],receiver_supp=pair[rx]["suppressed"],unit_cpu=r["unit_cpu_s_gib"],ge95={k:[q["ge95"] for q in d.values()] for k,d in r["cpu_cores"].items()},voice=dict(sent=r["voice"]["sent"],loss=r["voice"]["loss"],p99=r["voice"]["echo_rtt_ms"]["99"]),bulk=dict(sent=r["bulk"]["sent"],loss=r["bulk"]["loss"]),ping={k:r["ping"][k] for k in ("received","sent","p99")},raw_samples=r["raw_samples"],raw=raw,bypass=r["bypass"])
        all_rows.append(o);print("H3307_EXPLICIT_ARCHIVED",json.dumps(o,separators=(",",":")))
assert len(all_rows)==16 and len({(x["profile"],x["direction"],x["arm"]) for x in all_rows})==16
(root/"combined-receipts.json").write_text(json.dumps(all_rows,indent=2))
