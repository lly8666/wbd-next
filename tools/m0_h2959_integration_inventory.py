"""Read-only, full-tree integration inventory. Never writes refs or source files."""
import collections,json,os,pathlib,subprocess,sys

def git(*args):
    return subprocess.check_output(["git",*args])

def tree(ref):
    entries={}
    for row in git("ls-tree","-r","-z",ref).split(b"\0"):
        if not row:continue
        meta,path=row.split(b"\t",1)
        entries[path.decode("utf-8","surrogateescape")]=meta.decode("ascii")
    return entries

def category(p):
    if p.startswith(("crates/","r0/","openwrt/")) or p.startswith(("Cargo","rust-toolchain")):
        return "product_dependency_review"
    if p.startswith((".github/workflows/","tools/","tests/","scenarios/")):
        return "build_test_or_historical_entry_review"
    if p.startswith(("docs/evidence/","docs/devlog/")):return "history_reference_only_review"
    if p.startswith(("docs/architecture/","docs/features/","docs/decisions/","docs/testing/")):
        return "product_contract_and_feature_review"
    return "governance_or_other_review"

def main():
    main_ref,product,fixture,expected_base=sys.argv[1:]
    actual_main=git("rev-parse","refs/remotes/origin/main").decode().strip()
    if actual_main!=main_ref:raise RuntimeError("main advanced: "+actual_main+" expected "+main_ref)
    base=git("merge-base",main_ref,fixture).decode().strip()
    assert base==expected_base,(base,expected_base)
    for ref in (main_ref,product,fixture,base):
        assert git("rev-parse",ref).decode().strip()==ref
    bt,mt,pt,ft=(tree(x) for x in (base,main_ref,product,fixture))
    keys=sorted(set(bt)|set(mt)|set(ft))
    rt_delta=[p for p in sorted(set(pt)|set(ft)) if category(p)=="product_dependency_review" and pt.get(p)!=ft.get(p)]
    assert not rt_delta,("frozen product drift",rt_delta)
    rows=[]
    for p in keys:
        b,m,c=bt.get(p),mt.get(p),ft.get(p)
        if b==m==c:continue
        if c==b:status="main_only"
        elif m==b:status="candidate_only"
        elif m==c:status="both_same"
        else:status="both_changed_review"
        rows.append({"path":p,"category":category(p),"status":status,"base":b,"main":m,"candidate":c})
    # merge-tree computes objects in the disposable checkout only; it does
    # not merge working files, create a commit, push, or update a branch.
    probe=subprocess.run(["git","merge-tree","--write-tree","--name-only","--no-messages",main_ref,fixture],capture_output=True,text=True)
    if probe.returncode not in (0,1):raise RuntimeError(probe.stderr)
    lines=probe.stdout.splitlines();assert lines and len(lines[0])==40,probe.stdout
    merged_tree=lines[0]
    conflicts=sorted(set(x for x in lines[1:] if x))
    if probe.returncode==1:assert conflicts,"conflict details unavailable"
    merged=tree(merged_tree)
    merged_product_diff=[p for p in sorted(set(pt)|set(merged)) if category(p)=="product_dependency_review" and pt.get(p)!=merged.get(p)]
    counts=collections.Counter((x["category"],x["status"]) for x in rows)
    report={"schema_version":1,"main_source":main_ref,"frozen_product_source":product,"fixture_snapshot":fixture,"merge_base":base,
      "inventory_source":os.environ["GITHUB_SHA"],"runtime_delta_product_to_fixture":rt_delta,
      "merge_tree_probe_exit":probe.returncode,"hypothetical_tree":merged_tree,"merge_conflicts":conflicts,
      "product_conflicts":[p for p in conflicts if category(p)=="product_dependency_review"],
      "hypothetical_product_delta_from_frozen":merged_product_diff,
      "counts":[{"category":k[0],"status":k[1],"count":v} for k,v in sorted(counts.items())],
      "rows":rows,"decision":"Inventory only. No paths selected for integration automatically; no ref or main writes."}
    out=pathlib.Path("result/h2959");out.mkdir(parents=True,exist_ok=True)
    (out/"inventory.json").write_text(json.dumps(report,indent=2)+"\n")
    (out/"merge-tree-summary.txt").write_text(probe.stdout)
    print("H2959_INVENTORY "+json.dumps({k:v for k,v in report.items() if k not in ("rows",)},separators=(",",":")),flush=True)
if __name__=="__main__":main()
