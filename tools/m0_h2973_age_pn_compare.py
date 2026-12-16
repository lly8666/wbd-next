#!/usr/bin/env python3
"""Real same-runner A/B observations; independent GE damage realizations."""
import json,os,pathlib,shutil,subprocess,sys
import m0_h2968_reconcile as h
import m0_h2971_fec_horizon_replay as replay
root=pathlib.Path.cwd()
out=root/"h2973-out";out.mkdir(exist_ok=True)
bundle=root/"linux-plan029-public-bundle"
baseline="a32303d585748bb6a1c51384906c0673c2526063"
sources={"A":baseline,"B":os.environ["GITHUB_SHA"]}
order=("A","B") if os.environ["H2973_ARCH"]=="x86_64" else ("B","A")
reports={}
for arm in order:
    dest=out/arm;dest.mkdir()
    if bundle.exists():shutil.rmtree(bundle)
    bundle.mkdir()
    tar=root/("baseline" if arm=="A" else "candidate")/"diagnostic.tar"
    subprocess.run(["tar","-xf",str(tar),"-C",str(bundle)],check=True)
    subprocess.run(["sha256sum","-c","SHA256SUMS"],cwd=bundle,check=True)
    meta=json.loads((bundle/"h2968-audit-build.json").read_text())
    manifest=json.loads((bundle/"manifest.json").read_text())
    assert meta["source_sha"]==manifest["source_sha"]==sources[arm]
    assert meta["diagnostic_only"]
    if arm=="B":
        candidate=json.loads((bundle/"h2973-candidate.json").read_text())
        assert candidate["fec_age_ms"]==400 and candidate["game_expected_window_pn"]==4096
        shutil.copyfile(bundle/"h2973-candidate.json",dest/"h2973-candidate.json")
    for p in ("h2968-audit-build.json","manifest.json"):shutil.copyfile(bundle/p,dest/p)
    env=dict(os.environ,WBD_PRODUCT_SOURCE=sources[arm],DUAL_TCP_OUT=str(dest),H2972_STRONG_WEAKNET="1")
    subprocess.run([sys.executable,"-u","tools/m0_h2968_linux_path.py"],env=env,check=True)
    p=dest/"ge30"
    verdict=h.run(p)
    result=json.loads((p/"audit.json").read_text())
    horizons=[replay.direction(p/"client",p/"server"),replay.direction(p/"server",p/"client")]
    age=150 if arm=="A" else 400
    model_delta=[{"extra":next(a["new_vs_actual"] for a in d["ages"] if a["age_ms"]==age),
                  "missing":next(a["lost_vs_actual"] for a in d["ages"] if a["age_ms"]==age)}
                 for d in horizons]
    reports[arm]={"verdict":verdict,"directions":result["directions"],
                  "age_ms":age,"model_delta":model_delta,
                  "pn": [d["pn_retirement_observed"] for d in horizons]}
    (dest/"horizon.json").write_text(json.dumps(horizons,indent=2)+"\n")
    # Preserve full traces and original capture. No new acceptance gate
    # on loss magnitude, age hypothesis, PN hypothesis or CPU.
    (out/"comparison.json").write_text(json.dumps({"order":order,"arms":reports,
         "limit":"real sequential same runner, independent GE draws, diagnostic not performance; A and B parameters differ together only for Game"},indent=2)+"\n")
    print("H2973_ARM",arm,json.dumps(reports[arm]),flush=True)
    if verdict=="INCONCLUSIVE_TRACE_OR_WITNESS":
        print("H2973_EVIDENCE_LIMIT",arm,flush=True)
