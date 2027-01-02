#!/usr/bin/env python3
"""Separate causal claims in a real H3454 witness already validated by assess().
Old aggregate verdict is preserved. No new packet, PN, or auth evidence invented.
"""
import json,sys
from pathlib import Path

def classify(w):
    missing=w["missing"]["ns"]
    b=w["origin"]["b_arrived"]["ns"]
    a=w["origin"]["a_complete"]["ns"]
    r=w.get("identical_record_replay")
    replay=r["ns"] if r else None
    later=bool(w["later_records_before_udp"])
    independent=bool(w["independent_udp_before_a"])
    # B actually arrives while the exact original wire gap is still open.
    # This is independent of how the TCP A bytes were eventually delivered.
    gap_proven=independent and later and b>missing and (replay is None or b<replay)
    if replay is None: cause="EXACT_RECORD_REPLAY_NOT_OBSERVED"
    elif a<replay: cause="A_COMPLETED_BEFORE_EXACT_RECORD_REPLAY_CANNOT_BE_CAUSED_BY_IT"
    else: cause="TEMPORALLY_COMPATIBLE_BUT_ENCRYPTED_RECORD_CONTENT_NOT_MAPPED"
    return {"scope":"single real owned C2S record gap; not all directions or traffic",
            "original_fixture_verdict":w["verdict"],
            "independent_business_without_outer_hol":"PASS_DURING_OBSERVED_EXACT_GAP" if gap_proven else "INCONCLUSIVE",
            "exact_original_record_reappeared":"PASS_SEQ_LENGTH_DIGEST_MATCH" if r else "NOT_OBSERVED",
            "tcp_A_exact_business_completed":"PASS",
            "causal_attribution_of_A_to_exact_record_replay":cause,
            "outer_packet_number":"NOT_OBSERVED",
            "times_ms_from_initial_missing_record":{"independent_udp_origin":(b-missing)/1e6,
                "tcp_A_complete":(a-missing)/1e6,
                "exact_record_reappears":None if replay is None else (replay-missing)/1e6}}

if __name__=="__main__":
    print(json.dumps(classify(json.loads(Path(sys.argv[1]).read_text())),indent=2))
