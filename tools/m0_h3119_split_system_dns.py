"""Distinct owned physical/WSL and tunnel DNS receipts, never public DNS."""
import json
import os
from pathlib import Path
import re
import sys

from m0_h3091_windows_dns_check import TUN, LEASE, authority, ps, query

SYSTEM = "192.0.2.153"
MANUAL = "192.0.2.154"
SUFFIX = ".h3119.test."
SPLIT = ".split" + SUFFIX
OTHER = ".other" + SUFFIX
ROLES = {"system": (SYSTEM, "192.0.2.21"),
         "manual": (MANUAL, "192.0.2.22"),
         "tunnel": (TUN, "192.0.2.23")}


def observe(out, phase):
    assert os.name == "nt" and os.environ["GITHUB_ACTIONS"] == "true"
    assert os.environ["RUNNER_ENVIRONMENT"] == "github-hosted"
    assert os.environ["GITHUB_WORKFLOW"] == "H3119 Windows split DNS live"
    mode = os.environ["WBD_H3119_DNS"]
    assert mode in ("system", "manual")
    out = Path(out)
    idx = int(os.environ["WBD_H3111_TEST_IFINDEX"])
    dns = ps("ConvertTo-Json -Compress -InputObject @("
             f"(Get-DnsClientServerAddress -InterfaceIndex {idx} -AddressFamily IPv4).ServerAddresses)")
    assert dns == [SYSTEM], (phase, dns)
    keys = set()
    physical, expected = set(), set()
    if phase == "active":
        # Actual Go selected the same underlay before Wintun apply. Manual
        # never reads it as an upstream even though it has the same setting.
        lines = (out/"client.log").read_text(errors="replace")
        marker = re.search(r"WBD_WINDOWS_DOMAIN_DNS_SYSTEM generation=1 ifindex=(\d+) upstream4=(\S+) source=PRE_TUN_ADAPTER", lines)
        if mode == "system":
            assert marker and (int(marker[1]),marker[2]) == (idx,SYSTEM), lines[-1600:]
        else:
            assert marker is None, "manual profile unexpectedly selected system DNS"
        chosen = ROLES[mode][1]
        for proto in ("udp", "tcp"):
            physical.add(query(TUN, phase, proto, 1, chosen, suffix=SPLIT))
            expected.add(query(TUN, phase, proto, 1, ROLES["tunnel"][1], suffix=OTHER))
            keys.add(query(TUN, phase, proto, 28, None, suffix=SPLIT))
            keys.add(query(TUN, phase, proto, 28, None, suffix=OTHER))
    else:
        assert phase in ("before","after")
        # No Wintun here: the same configured physical IPv4 resolver works
        # before link and after owned Stop, without rewriting the adapter.
        for proto in ("udp","tcp"):
            physical.add(query(SYSTEM,phase,proto,1,ROLES["system"][1],suffix=SPLIT))
    seen = {role:[json.loads(line) for line in (out/f"h3119-{role}-authority.jsonl").read_text().splitlines()]
            for role in ROLES}
    chosen = mode if phase == "active" else "system"
    host = os.environ["WBD_OUTER_HOST4"]
    wanted = {role:(physical if role == chosen else expected if role == "tunnel" else set()) for role in ROLES}
    for role, receipts in seen.items():
        subset = [r for r in receipts if r["name"].startswith(phase+"-")]
        assert {r["name"] for r in subset} == wanted[role], (role,subset,wanted[role],keys)
        for r in subset:
            sources = {LEASE,TUN} if role == "tunnel" and r["proto"] == "tcp" else {LEASE} if role == "tunnel" else {host}
            assert r["qtype"] == 1 and r["source"] in sources, r
    result={"phase":phase,"mode":mode,"system_dns":dns,
            "split_dns":chosen,"physical_queries":sorted(physical),
            "nonmatching_tunnel_queries":sorted(expected),"local_aaaa":sorted(keys),
            "wrong_upstream":False,"original_physical_configuration_preserved":True}
    (out/f"h3119-{phase}.json").write_text(json.dumps(result,indent=2)+"\n")
    print("H3119_WINDOWS_SPLIT_DNS",json.dumps(result),flush=True)
    return result


if __name__=="__main__":
    role,where=sys.argv[1:]
    authority(where,role,endpoint=ROLES[role],suffix=SUFFIX,fixture="h3119")
