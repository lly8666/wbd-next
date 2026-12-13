"""H2829 separate outer repair policy and exact RACK scan cost crossovers.
Run after the existing H2827 fixture patch; no extra product instrumentation.
"""
import ast,os,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw("if on and arm==\"C\" and dev==(\"rs0\" if direction==\"up\" else \"rc0\"):","if on and os.environ.get(\"H2829_JITTER\",\"1\")==\"1\" and dev==(\"rs0\" if direction==\"up\" else \"rc0\"):")
rw("row[\"jitter_arm\"]=\"forward20ms\" if arm==\"C\" else \"fixed\"","row[\"jitter_arm\"]=\"forward20ms\" if os.environ.get(\"H2829_JITTER\",\"1\")==\"1\" else \"fixed\"")
if os.environ['H2829_PAIR']=='outer':
    rw("                base_common=[\"--server-name\",\"wbd-h2228.example.test\",\"--route-key-hex-file\",o/\"route-key.hex\",\"--outer-repair\",repair_audit or \"on\",\"--outer-mtu\",\"1460\"]","                row[\"repair_arm\"]=\"on\" if arm==\"B\" else \"off\"\n                base_common=[\"--server-name\",\"wbd-h2228.example.test\",\"--route-key-hex-file\",o/\"route-key.hex\",\"--outer-repair\",row[\"repair_arm\"],\"--outer-mtu\",\"1460\"]")
    rw("                    assert \"WBD_DUAL_RUST_TCP_OWNER_STOP\" in log and \"V4_PUBLIC_SHARED_TUN_STOP\" in log and \"reader_joined=1\" in log","                    assert \"WBD_DUAL_RUST_TCP_OWNER_STOP\" in log and \"V4_PUBLIC_SHARED_TUN_STOP\" in log and \"reader_joined=1\" in log\n                    if role==\"client\":\n                        outer=[x for x in log.splitlines() if \"V4_PUBLIC_M2_OUTER role=client \" in x]\n                        assert outer,log[-3000:]\n                        vals={k:int(v) for k,v in re.findall(r\"(\\w+)=(\\d+)(?:\\s|$)\",outer[-1])}\n                        assert vals[\"repair_enabled\"]==int(row[\"repair_arm\"]==\"on\"),outer[-1]\n                        if row[\"repair_arm\"]==\"off\":assert vals[\"original_frozen_retransmitted\"]==0,outer[-1]\n                        row[\"client_outer_receipt\"]=vals")
else:
    assert os.environ['H2829_PAIR']=='score'
    rw("            root=pathlib.Path(os.environ[\"DUAL_PIPELINE_BASELINE_BUNDLE\"] if reuse and arm==\"B\" else os.environ[\"DUAL_PLATFORM_BUNDLE\"] if platform else (\"linux-matrix-baseline\" if arm==\"B\" else \"linux-matrix-candidate\")).resolve()","            root=pathlib.Path(os.environ[\"H2829_BASE_BUNDLE\"] if arm==\"B\" else os.environ[\"DUAL_PLATFORM_BUNDLE\"]).resolve()")
    rw("            expected=os.environ[\"BASELINE_SOURCE\"] if reuse and arm==\"B\" else (os.environ[\"CANDIDATE_SOURCE\"] if platform else (os.environ[\"BASELINE_SOURCE\"] if arm==\"B\" else os.environ.get(\"CANDIDATE_SOURCE\",os.environ[\"GITHUB_SHA\"])))","            expected=os.environ[\"BASELINE_SOURCE\"] if arm==\"B\" else os.environ[\"CANDIDATE_SOURCE\"]")
ast.parse(s)
p.write_text(s)
print('WBD_H2829_ISOLATED_PAIR')
