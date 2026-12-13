"""H2826: W1Q extra ready RX turn vs W1, keep server ingress-first."""
import ast
import pathlib
w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2826_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('assert row["l4_before_load"] and "WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1" in windows',
   'assert row["l4_before_load"] and ("WBD_M0_ARCH_WIN_OWNER mode="+("w1q" if row["arm"]=="B" else "w1")+" single_bidirectional_worker=1") in windows')
rw('env["WBD_M0_ARCH_WIN"]="w1q"\n                        if MODE=="fixed":env["WBD_FEC_MAX_PIPELINE"]="2"',
   'env["WBD_M0_ARCH_WIN"]="w1q" if arm=="B" else "w1"\n                        row["windows_arch"]=env["WBD_M0_ARCH_WIN"]\n                        if MODE=="fixed":env["WBD_FEC_MAX_PIPELINE"]="2"')
rw('"kind":"server_ingress_first_vs_output_first"','"kind":"windows_w1q_vs_w1_rx_service"')
rw('"requested_ingress_first":arm=="B"','"requested_ingress_first":True')
rw('assert owner_census["publish"]["ingress_first"]==(arm=="B"),owner_census["publish"]','assert owner_census["publish"]["ingress_first"] is True,owner_census["publish"]')
rw('                    safe["transport_last"]={}', '''                    requested="w1q" if arm=="B" else "w1"
                    safe["windows_feedback_census"]={"requested":requested,"owner_receipt":("WBD_M0_ARCH_WIN_OWNER mode="+requested+" single_bidirectional_worker=1") in llog,"extra_rx_observed":"WBD_M0_ARCH_WIN_RX_EXTRA mode=w1q" in llog,"service":[],"rx_stop":[],"tcp_stop":[]}
                    fc=safe["windows_feedback_census"]
                    for line in llog.splitlines():
                        if "WBD_WIN_TCP_SERVICE " in line:fc["service"].append(numeric(line))
                        elif "WBD_XDP_RX_STOP " in line:fc["rx_stop"].append(numeric(line))
                        elif "WBD_WIN_RUST_TCP_STOP " in line:fc["tcp_stop"].append(numeric(line))
                    if safe["verified"]:
                        assert fc["owner_receipt"] and fc["tcp_stop"] and fc["rx_stop"],fc
                        assert requested=="w1q" or not fc["extra_rx_observed"],fc
                    safe["transport_last"]={}''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
w=pathlib.Path("tools/m0_winxdp_pressure_server.py")
s=w.read_text(encoding="utf-8")
rw('pacing.append("WBD_M0_NATIVE_INGRESS_FIRST="+("0" if c.get("server_variant")=="candidate" else "1"))',
   'pacing.append("WBD_M0_NATIVE_INGRESS_FIRST=1")')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
print("WBD_H2826_WIN_RX_SERVICE_FIXTURE")
