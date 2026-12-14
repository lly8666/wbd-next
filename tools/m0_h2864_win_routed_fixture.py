"""Use genuine unset Linux L4 product path in H2864, no global peer/MAC overrides."""
import pathlib,ast
p=pathlib.Path("tools/m0_winxdp_pressure_server.py")
s=p.read_text(encoding="utf-8")
a='''        if "joint_xsk" in c:
            pacing.append("WBD_M0_NATIVE_EDT=0")
            if c["joint_xsk"]:
                hop="WBD_W3_ROUTED_L4_NEXT_HOP" if ROUTED_L4 else "WBD_W3_ARCH_HOST_MAC"
                pacing.extend(["WBD_M0_ARCH_XSK_NEXT_HOP="+os.environ[hop],"WBD_M0_ARCH_XSK_PEER="+os.environ["WBD_W3_HOST"]])
                if c.get("joint_xsk_credit"):pacing.append("WBD_M0_ARCH_L7=1")
'''
b='''        if "joint_xsk" in c:
            assert c["joint_xsk"] and not c.get("joint_xsk_credit")
            assert not any(k in os.environ for k in ("WBD_M0_NATIVE_EDT","WBD_M0_ARCH_XSK_NEXT_HOP","WBD_M0_ARCH_XSK_PEER"))
'''
assert s.count(a)==1,s.count(a)
s=s.replace(a,b)
ast.parse(s)
p.write_text(s,encoding="utf-8")
