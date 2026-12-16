#!/usr/bin/env python3
"""Reuse H2982 actual routed fixture for H2974 age/PN binary pairs, no product patch."""
import ast,pathlib,runpy
runpy.run_path("tools/m0_h2982_download_fixture.py")
ops=[["tools/m0_h2953_wl_mixed.py","    for scenario,direction in ((\"h2982-download\",\"down\"),):","    for scenario,direction in ((\"h2982-download\",os.environ[\"H2984_DIRECTION\"]),):"],["tools/m0_h2953_wl_mixed.py","            scope=\"download 60s uncapped TCP plus 5Mbps numbered UDP; CPU envelope includes tail\")","            scope=\"60s uncapped TCP plus 5Mbps numbered UDP; CPU envelope includes tail\",\n            tcp_sent=t[\"sent\"],tcp_received=u[\"received\"],tcp_exact=True,\n            tcp_steady_mbps=sum(u[\"rx_bytes_per_second\"][10:55])*8/45/1e6,\n            tcp_max_no_rx_s=u[\"mixed_tcp_max_no_rx_s\"],\n            tcp_receive_eof_s=u[\"rx_eof_elapsed_s\"],tcp_after_window_bytes=u[\"rx_after_business_bytes\"],\n            udp_sent=offered[\"sent\"],udp_received=received[\"received\"],\n            qdisc_delta={dev:{k:qafter[\"qdiscs\"][dev].get(k,0)-old.get(k,0)\n                for k in (\"bytes\",\"packets\",\"drops\")} for dev,old in qbefore[\"qdiscs\"].items()})"],["tools/m0_h2953_wl_mixed.py","print(\"H2982_DOWNLOAD\",","print(\"H2984_SATURATION\","]]
for name,old,new in ops:
    p=pathlib.Path(name);s=p.read_text()
    assert s.count(old)==1,(name,old[:100],s.count(old))
    s=s.replace(old,new);ast.parse(s);p.write_text(s,encoding="utf-8",newline="\n")
