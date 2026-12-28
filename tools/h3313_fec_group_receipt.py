"""Validate cold FEC accounting without inferring fill from aggregate repairs."""
import re
FLAG="WBD_H3313_FEC_MTU_GROUP_FILL"
def group_witness(log, expected, mode):
    rows=[]
    for l in log.splitlines():
        if "H3313_FEC_GROUP_STOP " not in l: continue
        row=dict(re.findall(r"([A-Za-z_][A-Za-z0-9_]*)=(\[[^\]]*\]|[^\s]+)",l.split("H3313_FEC_GROUP_STOP ",1)[1]))
        h=[int(v) for v in re.findall(r"\d+",row.pop("k_hist"))]
        assert len(h)==17 and h[0]==0,(row,h)
        keys=("fill_enabled","configured_depth","effective_mtu_depth","mtu_single_blocks","mtu_dual_blocks","accepted","closed","full","partial","r_planned","r_sent","pressure_sources","pressure_jobs","expired_jobs","source_not_ready","age_max_ns","lambda_q16","raw_latest_q16","raw_prior_q16","mtu_switches","cap_ns","open_sources","open_bytes","pending_jobs","outstanding_jobs")
        for k in keys:
            assert row.get(k,"").isdigit(),(k,row)
            row[k]=int(row[k])
        assert row["fill_enabled"]==int(expected) and row["mode"]==mode,row
        assert row["class"] in ("Small","Medium","Mtu"),row
        assert row["configured_depth"] in (1,2) and row["effective_mtu_depth"] in (1,2),row
        assert row["closed"]==sum(h)==row["full"]+row["partial"] and row["full"]==h[16],(row,h)
        assert row["accepted"]>=sum(i*v for i,v in enumerate(h)),(row,h)
        assert row["r_sent"]<=row["r_planned"],row
        row["k_hist"]=h
        rows.append(row)
    assert rows and all(any(r["class"]==c for r in rows) for c in ("Small","Medium","Mtu")),rows
    assert sum(r["accepted"] for r in rows)>0,rows
    wire=[]
    for l in log.splitlines():
        if any(k in l for k in ("V4_PUBLIC_M2_OUTER role=","V4_PUBLIC_GAME_OUTER role=","WBD_GAME_FEC_LINUX_NORMAL_OUTER_STOP","WBD_FEC_MAX_PIPELINE_STOP","WBD_H3066_FIXED_REPAIR_STOP","WBD_GAME_FEC_PIPELINE_STOP","V4_PUBLIC_GAME_FEC_COUNTERS")):
            wire.append({"raw":l,"fields":dict(re.findall(r"(\w+)=(\d+)",l))})
    return {"groups":rows,"raw_wire_receipts":wire}
