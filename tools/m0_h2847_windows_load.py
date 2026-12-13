"""H2847 fixture-only: fixed frozen source B/C, reduced offered loads.
Apply after H2843 pair fixture. No product runtime changes."""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw("identity[\"source_sha\"]==(os.environ[\"EXPECTED_PRODUCT_SHA\"] if arm==\"B\" else os.environ[\"GITHUB_SHA\"])","identity[\"source_sha\"]==(os.environ[\"EXPECTED_PRODUCT_SHA\"] if arm==\"B\" else os.environ[\"EXPECTED_CANDIDATE_SHA\"])")
rw("row[\"server_source_sha\"]==(os.environ[\"EXPECTED_PRODUCT_SHA\"] if arm==\"B\" else os.environ[\"GITHUB_SHA\"])","row[\"server_source_sha\"]==(os.environ[\"EXPECTED_PRODUCT_SHA\"] if arm==\"B\" else os.environ[\"EXPECTED_CANDIDATE_SHA\"])")
rw("\"WBD_H2476_PEER=\"+peer,\"WBD_W3_ROUTED_L4=\"","\"WBD_UDP_RATE_MBPS=\"+os.environ[\"WBD_UDP_RATE_MBPS\"],\"WBD_H2476_PEER=\"+peer,\"WBD_W3_ROUTED_L4=\"")
rw("row.update(seconds=UDP_SECONDS,rate_mbps=400,protocol=\"udp-\"+row[\"direction\"],payload_size=UDP_SIZE)","row.update(seconds=UDP_SECONDS,rate_mbps=int(os.environ[\"WBD_UDP_RATE_MBPS\"]),protocol=\"udp-\"+row[\"direction\"],payload_size=UDP_SIZE)")
rw("        try:result=original_start(i)","        if UDP_UP:\n            from m0_h2847_cold_capacity import measure\n            capacity=measure()\n        try:result=original_start(i)")
rw("        b.stop(\"probe\");b.stop(\"source\")","        b.stop(\"probe\");b.stop(\"source\")\n        if UDP_UP:\n            save(b.folder/\"cold-guest.json\",capacity)\n            if not MODE.startswith(\"game\") and case_direction(i)==\"down\":\n                b.spawn(\"batch-outer-tap\",b.NODE,[\"tcpdump\",\"-n\",\"-p\",\"-Q\",\"out\",\"-i\",\"eth0\",\"-s\",\"96\",\"-B\",\"8192\",\"-w\",b.folder/\"outer-tx.pcap\",\"ip and tcp src port 443\"],b.folder)\n                b.waitmark(\"batch-outer-tap\",\"listening on\")")
rw("        boundary=None\n        if BOUNDARY","        boundary=None\n        if \"batch-outer-tap\" in b.procs:\n            cap=b.procs[\"batch-outer-tap\"]\n            if cap.poll() is None:cap.send_signal(signal.SIGINT)\n            cap.wait(10);b.stop(\"batch-outer-tap\")\n        if BOUNDARY")
rw("            try:\n                h.control(\"server\",\"/start\",{\"case\":i});started=True","            try:\n                if UDP_UP:\n                    from m0_h2847_cold_capacity import measure\n                    save(d/\"cold-windows.json\",measure())\n                h.control(\"server\",\"/start\",{\"case\":i});started=True")
ast.parse(s)
p.write_text(s,encoding="utf-8")
