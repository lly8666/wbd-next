"""Check the already-existing padding selector and accepted-owner receipts.

The captured payload remains encrypted. Owner accounting, exact application
delivery and bounded wire records are separate observations, not an inference
about an encrypted record's plaintext based on its length.
"""
import re

def read_pad(log, role, selected, mode, *, windows=False):
    s = log.read_text(errors="replace")
    if windows:
        expr = (r"WBD_PLAN029_GAME_PADDING_NPF_RECEIPT mode=(\w+) lanes=[24] copied_records=(\d+) copied_bytes=(\d+)"
                if mode.startswith("game") else
                r"WBD_PLAN029_M1_STARTUP_PADDING_NPF_RECEIPT mode=(\w+) copied_records=(\d+) copied_bytes=(\d+)")
    else:
        expr = (rf"V4_PUBLIC_GAME_PADDING_RAW_RECEIPT role={role} lanes=[24]"
                if mode.startswith("game") else
                rf"V4_PUBLIC_{'NORMAL' if mode=='normal' else 'FEC_SOURCE'}_PADDING_RAW_RECEIPT role={role}")
        expr += r" mode=(\w+) padded_records=(\d+) padded_bytes=(\d+)"
    hits = re.findall(expr, s)
    assert len(hits) == 1 and hits[0][0] == selected, (role, selected, hits)
    n, b = map(int, hits[0][1:])
    assert 0 <= b <= n*500 and bool(b) == bool(n), (role, n, b)
    if selected == "off":
        assert n == b == 0, (role, n, b)
    if selected == "flows":
        assert n > 0, (role, n, b)
    return {"effective": selected, "accepted_records": n, "accepted_padding_bytes": b}
