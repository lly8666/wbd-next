"""H2825: server ingress-first vs output-first, identical calibrated jitter topology.
Only existing product switch; preserve actual ACK/SACK behavior and queue size.
"""
import ast
import pathlib
w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2825_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('shape_action="shape-ge0" if arm=="B" else "shape-ge0-data"','shape_action="shape-ge0-data"')
rw('jitter=(dev=="l4router0" and row["arm"]=="C")','jitter=(dev=="l4router0")')
rw('"kind":"isolated_topology_fixed_delay_vs_forward_jitter"','"kind":"server_ingress_first_vs_output_first"')
rw('                    safe["transport_last"]={}', '''                    safe["owner_service_census"]={"requested_ingress_first":arm=="B","publish":None,"ingress_live":[],"service_live":[],"ack_timeline":[]}
                    owner_census=safe["owner_service_census"]
                    server_path=h.SERVER/("case-"+str(i))/"server.log"
                    server_lines=server_path.read_text(errors="replace").splitlines() if server_path.exists() else []
                    for line in server_lines:
                        if "WBD_M0_TCP_PUBLISH " in line:
                            vals=numeric(line)
                            mode=head_re.search(r"ingress_first=(true|false)",line)
                            if mode:owner_census["publish"]={**vals,"ingress_first":mode[1]=="true"}
                        elif "WBD_M0_TCP_INGRESS_LIVE " in line or "WBD_M0_TCP_INGRESS_SERVICE " in line:
                            stamp=head_re.search(r"tv_sec:\\s*(\\d+),\\s*tv_nsec:\\s*(\\d+)",line)
                            vals=numeric(line)
                            if stamp:vals["monotonic_ns"]=int(stamp[1])*1000000000+int(stamp[2])
                            owner_census["ingress_live" if "WBD_M0_TCP_INGRESS_LIVE " in line else "service_live"].append(vals)
                        elif ("WBD_M0_ACK2 " in line or "WBD_M0_SACK_MERGE " in line) and "leg=server-middle " in line:
                            owner_census["ack_timeline"].append({"marker":"ACK2" if "WBD_M0_ACK2 " in line else "SACK_MERGE",**numeric(line)})
                    if safe["verified"]:
                        assert owner_census["publish"] is not None,owner_census
                        assert owner_census["publish"]["ingress_first"]==(arm=="B"),owner_census["publish"]
                    safe["transport_last"]={}''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
w=pathlib.Path("tools/m0_winxdp_pressure_server.py")
s=w.read_text(encoding="utf-8")
rw('        pacing.append("WBD_M0_RX_PACKET_STATS=1")',
'''        pacing.append("WBD_M0_RX_PACKET_STATS=1")
        pacing.append("WBD_M0_NATIVE_INGRESS_FIRST="+("0" if c.get("server_variant")=="candidate" else "1"))''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
print("WBD_H2825_INGRESS_SERVICE_FIXTURE")
