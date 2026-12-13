"""H2851 composition after H2849: isolate forward data vs reverse feedback jitter."""
import ast,pathlib
p=pathlib.Path("tools/m0_w2_direct_batch.py")
s=p.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw("jitter=(i==0)!=PAIR_REVERSE\n                row.update(jitter_ms=20 if jitter else 0,ge0_delay_arm=\"jitter20\" if jitter else \"constant\")","forward=(i==0)!=PAIR_REVERSE\n                row.update(jitter_ms=20,ge0_delay_arm=\"forward\" if forward else \"reverse\")")
rw("            expected_jitter={\"jitter20\":.02,\"constant\":0}[row[\"ge0_delay_arm\"]]","            data_dev=\"l4router0\" if row[\"direction\"]==\"up\" else \"eth0\"")
rw("                    assert delay[\"delay\"]==.2 and delay.get(\"jitter\",0)==expected_jitter","                    expected_jitter=.02 if ((leaf==data_dev)==(row[\"ge0_delay_arm\"]==\"forward\")) else 0\n                    assert delay[\"delay\"]==.2 and delay.get(\"jitter\",0)==expected_jitter")
rw("                for q in qdiscs.values():\n                    opt=q[\"options\"];delay=opt[\"delay\"]","                for leaf,q in qdiscs.items():\n                    opt=q[\"options\"];delay=opt[\"delay\"]")
rw("                    assert delay.get(\"correlation\",0)==(.5 if expected_jitter else 0)","                    if expected_jitter:assert delay.get(\"correlation\",0)==.5")
rw("                    row[\"netem_before\"]=iid_router(\"damage\",str(ROUTED_IID)) if ROUTED_IID else path_cmd(shape_action,physical)","                    if GE0_JITTER_CONTROL:shape_action=\"shape-ge0-one-\"+(\"up\" if (row[\"direction\"]==\"up\")==(row[\"ge0_delay_arm\"]==\"forward\") else \"down\")\n                    row[\"netem_before\"]=iid_router(\"damage\",str(ROUTED_IID)) if ROUTED_IID else path_cmd(shape_action,physical)")
ast.parse(s)
p.write_text(s,encoding="utf-8")
p=pathlib.Path("tools/m0_w3_wsl_l4_path.py")
s=p.read_text(encoding="utf-8")
rw("    elif action==\"shape-ge0-long\":print(json.dumps(shape(sys.argv[2],loss_free=True,keep_jitter=True)))","    elif action==\"shape-ge0-long\":print(json.dumps(shape(sys.argv[2],loss_free=True,keep_jitter=True)))\n    elif action in (\"shape-ge0-one-up\",\"shape-ge0-one-down\"):\n        dev=VETH if action.endswith(\"-up\") else \"eth0\"\n        other=\"eth0\" if dev==VETH else VETH\n        shape(sys.argv[2],loss_free=True,keep_jitter=True,devices=(dev,))\n        shape(sys.argv[2],loss_free=True,devices=(other,))\n        print(json.dumps(snapshot()))")
ast.parse(s)
p.write_text(s,encoding="utf-8")
