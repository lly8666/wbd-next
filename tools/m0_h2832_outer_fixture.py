import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
a='                    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log'
b=a+'''
                    if role=="client":
                        outer=[x for x in log.splitlines() if "V4_PUBLIC_M2_OUTER role=client " in x]
                        assert outer,log[-3000:]
                        vals={k:int(v) for k,v in re.findall(r"(\w+)=(\d+)(?:\s|$)",outer[-1])}
                        assert vals["repair_enabled"]==1,outer[-1]
                        row["client_outer_receipt"]=vals'''
assert s.count(a)==1
s=s.replace(a,b)
ast.parse(s)
p.write_text(s)
