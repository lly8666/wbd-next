#!/usr/bin/env python3
"""One-source original Go/Rust Windows-Linux functional mode batch.

Reuse a single signed-driver/WSL host and compiled native artifacts.
Never derive product PASS from compile or a different mode. A failed
mode remains a FAIL with its exact original source and report.
"""
import os,sys,json,subprocess,pathlib,time,faulthandler,atexit
from m0_wl_mode_evidence import (
 archive_mode_evidence,capture_mode_evidence_baseline,
 select_source_locked_modes)
from m0_wl_perf_v2_config import read_scenario,first_delivery_ok_for_scenario
root=pathlib.Path.cwd()
out=root/"result"/"wl-public"
# Independent all-Python-thread stack before the 185s minimal mode cutoff.
# File remains open through the child test, no stdout or GitHub needed.
game_tcp300=os.environ.get("WBD_WL_GAME4_TCP300")=="1"
if os.environ.get("WBD_WL_PUBLIC_MODES","").endswith("-fec"):
 _mode_stack=(out/"gamefec-mode-stack.txt").open("w")
 faulthandler.dump_traceback_later(650 if game_tcp300 else 145,file=_mode_stack,exit=False)
 atexit.register(lambda:(faulthandler.cancel_dump_traceback_later(),_mode_stack.close()))
try:
 modes=select_source_locked_modes(
  os.environ.get("WBD_WL_PUBLIC_MODES","all"),
  performance=os.environ.get("WBD_WL_RUN_N0")=="1" or os.environ.get("WBD_WL_RUN_P200")=="1" or bool(os.environ.get("WBD_WL_V2_SCENARIO")))
except ValueError as error:
 raise SystemExit(str(error)) from error
results={}
failed=[]
for mode in modes:
 env=os.environ.copy()
 env["WBD_WL_PUBLIC_MODE"]=mode
 if env.get("WBD_WL_V2_SCENARIO"):
  # One canonical source-controlled MTU per original Windows native mode.
  # A read-only scenario argument, not a production fallback or handshake.
  v2_scene=read_scenario(env["WBD_WL_V2_SCENARIO"])
  env["WBD_WL_TUN_MTU"]=str(v2_scene["tun_mtu"])
 # Never reinterpret the preceding mode's report as this mode's result.
 (out/"report.json").unlink(missing_ok=True)
 baseline=capture_mode_evidence_baseline(out)
 print("WL_PUBLIC_REAL_MODE_START "+mode,flush=True)
 # A real Game native worker can block in Win32/WSL2 I/O or WaitForSingleObject
 # even when the outer workflow has a generous 40-minute cleanup timeout.
 # Bound EVERY full functional mode separately; capacity N0/V2 can take longer.
 slow=bool(env.get("WBD_WL_RUN_N0")=="1" or env.get("WBD_WL_RUN_P200")=="1"
           or env.get("WBD_WL_V2_SCENARIO"))
 # One genuine V2 scene can run at most 300s of offered application;
 # close its owning PID long before the Windows step-level OS/cleanup guard
 # (Game 600s / other 1020s). Previous 360/440 and 1200/970 nested
 # limits collided with setup/finally, hiding native errors at cancellation.
 # The one real 10s cold Game2/FEC first-fault reproduction is not a
 # 300s throughput matrix. Keep bounded Go TLS, real UDP/TCP and Stop room,
 # but don't spend 240s on an already-stuck minimal fixture.
 minimal_game_fec=(mode=="game2-fec" and env.get("WBD_WL_V2_SCENARIO")==
  "scenarios/plan027-b-game2-fec6-cold-minimum-1m-25ms-loss0-10s.json")
 game_stages=bool(mode=="game4-fec" and env.get("WBD_WL_V2_SCENARIO") and
  read_scenario(env["WBD_WL_V2_SCENARIO"]).get("impairment_stages"))
 # The real Direct8 fixture spends >=127s observing the production 120s
 # UDP idle wheel. H1779 got all physical replies by ~160s, but generic
 # Normal 165s killed its DNS-blackhole and original owned Stop stages.
 # Grant time ONLY to source-locked signed Normal Direct8, never other modes.
 hard8=env.get("WBD_PLAN029_DIRECT_PRESSURE")=="1"
 if hard8 and not (mode=="normal" and not slow and
    env.get("WBD_PLAN029_NATIVE_V3_TRIAL")=="1" and
    env.get("WBD_PLAN029_V3_DIRECT_SCENE")=="1"):
  raise SystemExit("H1780 Direct8 budget limited to signed Normal no-perf")
 mode_seconds=(270 if hard8 else 185 if minimal_game_fec else
  350 if game_stages else 240 if (slow and mode.startswith("game"))
  else 690 if slow else 165)
 if env.get("WBD_H2962_PACKAGED_GUI")=="1":mode_seconds=300
 if env.get("WBD_M0_OUTER_GUI_LIVE")=="1":mode_seconds=225
 if env.get("WBD_H2947_WORK_CREDIT")=="1":mode_seconds=600
 if env.get("WBD_H3058_BROWSER_UPLOAD")=="1":mode_seconds=850 if env.get("WBD_H3062_BIDIRECTIONAL")=="1" else 580
 elif env.get("WBD_WL_NATIVE_OUTER_FAMILY") and env.get("WBD_OUTER_STRESS"):
  mode_seconds=255  # 60s active + bounded drain + original TLS and owned Stop
 if env.get("WBD_H2953_REAL_MIXED")=="1":mode_seconds=1000
 if env.get("WBD_XDP_WINDOWS_ROTATION")=="1":mode_seconds=330 if mode.startswith("game") else 225
 if env.get("WBD_XDP_CANDIDATE_FAILURE")=="1":mode_seconds=420
 if env.get("WBD_H3363_WIN_MEMORY")=="1":
  assert env.get("GITHUB_ACTIONS")=="true" and (env.get("GITHUB_WORKFLOW")=="H3363 Windows Normal rotation memory" or (env.get("GITHUB_WORKFLOW") in ("H3367 Windows native allocation attribution (diagnostic only)","H3369 Windows isolated origin rotation memory") and env.get("DIAG_SOURCE")=="aabe01aac30e1ebc460825b0b039239e885c3345"))
  assert mode=="fixed" and env.get("WIN_PRODUCT_SOURCE")=="0760bf35094a950e00eaf35b4efb42c98dc2c607" and env.get("LINUX_BINARY_SRC")=="06e93cd48dcad3b988f10cdafeca62bc73331cac"
  assert env.get("WBD_XDP_WINDOWS_ROTATION")=="1"
  mode_seconds=1050
 if game_tcp300:
  # 300s actual sender window + up to 120s drain; separate preflight and Stop.
  mode_seconds=720
 # H1907: only this EXACT signed Normal original-owner 10-GiB challenge
 # gets 900s inside its separate 1060s PID supervisor and the existing
 # 24-minute Windows step watchdog. Never widen ordinary 165s Normal.
 if env.get("WBD_PLAN029_P2_LONG_RATE_SCENE")=="1":
  if not (
     mode=="normal" and env.get("GITHUB_ACTIONS")=="true" and
     env.get("WBD_PLAN029_NATIVE_V3_TRIAL")=="1" and
     env.get("WBD_PLAN029_V3_DIRECT_SCENE")=="1" and
     env.get("WBD_PLAN029_P2_MIXED_SCENE")=="1" and
     env.get("WBD_PLAN029_P2_BULK_SCENE")=="1" and
     env.get("WBD_PLAN029_P2_HIGH_RATE_SCENE")=="1" and
     env.get("WBD_PLAN029_P2_ABBA_SCENE")!="1" and
     env.get("WBD_PLAN029_DIRECT_PRESSURE")!="1" and not slow):
   raise SystemExit("H1907 long Normal 900s needs exact signed 500/700 stage")
  mode_seconds=900
  print("PLAN029_H1907_LONG_MODE_BUDGET_SOURCE_LOCKED seconds=900 mode=normal source="+
        env.get("GITHUB_SHA",""),flush=True)
 # Previous mode logs are archived already. Never observe stale prior-run
 # READY/fault lines as this new real GameFEC test's own evidence.
 if mode.endswith("-fec"):
  for name in ("client.log","server.log","windows-app.log","linux-app.log"):
   (out/name).unlink(missing_ok=True)
 if mode.endswith("-fec"):
  (out/"gamefec-stop-request.flag").unlink(missing_ok=True)
 child=subprocess.Popen([sys.executable,"tools/m0_wl_public_normal_e2e.py"],env=env,
  creationflags=0) # restore last terminating pre-a8 original Windows child launch
 timed_out=False
 started=time.monotonic()
 try:
  owner_stop_requested=False
  while True:
   remaining=mode_seconds-(time.monotonic()-started)
   if remaining<=0:raise subprocess.TimeoutExpired(child.args,mode_seconds)
   if mode.endswith("-fec") and not owner_stop_requested and remaining<=65:
    (out/"gamefec-stop-request.flag").write_text("ORIGINAL_OWNER_STOP_REQUESTED\n")
    owner_stop_requested=True
   try:
    rc=child.wait(timeout=min(remaining,5 if mode.endswith("-fec") else 20))
    break
   except subprocess.TimeoutExpired:
    if time.monotonic()-started>=mode_seconds:raise
    print("WL_PUBLIC_REAL_MODE_HEARTBEAT mode="+mode+" elapsed_seconds="+
          str(int(time.monotonic()-started))+" source="+env.get("GITHUB_SHA",""),flush=True)
 except subprocess.TimeoutExpired:
  timed_out=True
  if mode.endswith("-fec"):
   (out/"gamefec-stop-request.flag").write_text("ORIGINAL_OWNER_STOP_REQUESTED\n")
   try:child.wait(timeout=8)
   except subprocess.TimeoutExpired:pass
  # Terminate the entire test-child tree on Windows; no orphan native Go/Wsl
  # product may be reused by another mode as a fake Ready or stale evidence.
  if os.name=="nt":
   subprocess.run(["taskkill","/PID",str(child.pid),"/T","/F"],
     stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=20,check=False)
  if child.poll() is None: child.kill()
  try: child.wait(timeout=10)
  except subprocess.TimeoutExpired: pass
  rc=124
  print("WL_PUBLIC_REAL_MODE_TIMEOUT mode="+mode+" bounded_seconds="+str(mode_seconds),flush=True)
 print("WL_PUBLIC_REAL_MODE_PROCESS_EXIT mode="+mode+" rc="+str(rc)+
       " elapsed_seconds="+str(int(time.monotonic()-started)),flush=True)
 if mode.endswith("-fec") and (timed_out or rc!=0):
  # Local source-owned evidence survives a broken GitHub API / Stop. WAL
  # disk absence alone is NEVER a positive independent OS route readback.
  wal=out/"owned-wal.json.n4-owned-wal"
  side=out/"owned-wal.json.n4-owned-wal.routes"
  client=out/"client.log"
  tail=b""
  if client.is_file():
   with client.open("rb") as f:
    f.seek(max(0,client.stat().st_size-32768))
    tail=f.read(32768)
  stop_ok=(b"WBD_WINDOWS_GAME_NATIVE_DISCONNECTED" in tail and
    b"M0_PLAN027_NATIVE_STOP_RESULT stage=wal_kernel_crypto result=PASS" in tail)
  (out/"gamefec-mode-outcome.txt").write_text(
   "mode="+mode+"\nchild_rc="+str(rc)+"\ntimed_out="+str(timed_out).lower()+
   "\nwal_present="+str(wal.exists()).lower()+
   "\nroute_sidecar_present="+str(side.exists()).lower()+
   "\noriginal_stop_marker="+str(stop_ok).lower()+
   "\nnetwork_restore=UNVERIFIED_NO_INDEPENDENT_OS_READBACK\n")
 report=out/"report.json"
 result=json.loads(report.read_text()) if report.exists() and not timed_out else {
  "mode":mode,"error":("native mode deadline "+str(mode_seconds)+"s expired" if timed_out
                      else "missing genuine same-source report")}
 (out/(mode+"-report.json")).write_text(json.dumps(result,indent=2)+"\n")
 # Per-mode allowlisted redacted logs and sampled resource files survive
 # later uses of the same WSL2/Npcap/Go+Rust native runner.
 evidence=archive_mode_evidence(out,mode,os.environ["GITHUB_SHA"],result,rc,baseline=baseline)
 # A native functional first/reverse/Stop PASS does NOT qualify a
 # selected throughput scenario if actual delivery/loss/kernel TC failed.
 performance=os.environ.get("WBD_WL_RUN_N0")=="1"
 stress=os.environ.get("WBD_WL_RUN_P200")=="1"
 rust_v2=bool(os.environ.get("WBD_WL_V2_SCENARIO"))
 v2=result.get("WL_V2",{}) if rust_v2 else {}
 # Damage-aware first-delivery expectations follow the SOURCE scenario,
 # not a filename prefix. Game2/4/Fixed at real 5/15/30% tc must not be
 # mislabeled product FAIL by a lossless 99.9% gate. Loss0 stays strict.
 scene=read_scenario(os.environ["WBD_WL_V2_SCENARIO"]) if rust_v2 else None
 # Strict source-locked phase and genuine owned-kernel tc readback for
 # every staged scenario; no 99.9% lossless oracle under intentional loss.
 staged=bool(rust_v2 and scene.get("impairment_stages"))
 phases=v2.get("kernel_phases_applied",[])
 expected=scene.get("impairment_stages",[]) if staged else []
 staged_real=(staged and len(phases)==len(expected) and
  [q.get("index") for q in phases]==list(range(len(expected))) and
  all(q.get("source","").startswith("REAL_") and
      q.get("scenario_sha256")==scene["scenario_sha256"] for q in phases) and
  all(v2.get("first_delivery_fraction",{}).get(k,0)>0 for k in ("windows","linux")) and
  all((out/f"wl-v2-kernel-stage-{n:02}.json").exists() and
      (lambda x:x.get("source_scenario_sha256")==scene["scenario_sha256"] and
       x.get("stage_index")==n and x.get("requested_kernel_stage")==expected[n])(
       json.loads((out/f"wl-v2-kernel-stage-{n:02}.json").read_text()))
      for n in range(1,len(expected))))
 v2_delivery_ok=(not rust_v2 or (
  v2.get("status")=="MEASURED_BOTH_OS_KERNEL" and
  v2.get("owned_stop")=="PASS_BOTH_OWNED" and
  (staged_real if staged else
   first_delivery_ok_for_scenario(scene,v2.get("first_delivery_fraction",{})))))
 if os.environ.get("WBD_XDP_GAME_DOWNLOAD_DIAG")=="1":
  # An overloaded one-way diagnostic is not bidirectional qualification.
  v2_delivery_ok=(v2.get("scenario_sha256")==scene["scenario_sha256"] and
    v2.get("owned_stop")=="PASS_BOTH_OWNED" and
    v2.get("status") in ("MEASURED_TCP_DOWNLOAD","MEASURED_BOTH_OS_KERNEL","CAPACITY_LIMITED_GENERATOR_OFFER"))
  if os.environ.get("WBD_XDP_GAME_DOWNLOAD_BBR")=="1":
   bbr=result.get("game_download_bbr",{})
   v2_delivery_ok=v2_delivery_ok and bbr.get("ready") and bbr.get("stop")
   if os.environ.get("WBD_XDP_GAME_DOWNLOAD_TRANSPORT")=="tcp":
    v2_delivery_ok=v2_delivery_ok and bbr.get("accepted",0)>=4
 passed=rc==0 and result.get("mode_public","").startswith("PASS_ACTUAL_") and (
  not performance or str(result.get("WL_N0","")).startswith("PASS_SCOPED_")) and (
  not stress or str(result.get("WL_P200","")).startswith("PASS_SCOPED_")) and v2_delivery_ok
 results[mode]={"result":"PASS" if passed else "FAIL",
   "error":result.get("error"),"report":mode+"-report.json",
   "WL_N0":result.get("WL_N0","NOT_RUN") if performance else "NOT_RUN",
   "WL_P200":result.get("WL_P200","NOT_RUN") if stress else "NOT_RUN",
   "WL_V2":v2.get("status","NOT_RUN") if rust_v2 else "NOT_RUN",
   "WL_V2_FIRST_DELIVERY":v2.get("first_delivery_fraction","NOT_MEASURED") if rust_v2 else "NOT_RUN",
   "evidence_manifest":str(evidence.relative_to(out)).replace(chr(92),"/") }
 print("WL_PUBLIC_REAL_MODE_RESULT "+mode+" "+results[mode]["result"],flush=True)
 if not passed:failed.append(mode)
 if timed_out:
  print("WL_PUBLIC_REAL_MODE_ABORT_ON_TIMEOUT mode="+mode,flush=True)
  break
summary={"source":os.environ["GITHUB_SHA"],
 "windows_linux_real_native_modes":results,
 "result":"FAIL" if failed else "PASS","failed_modes":failed,
 "WL_N0":results[modes[0]]["WL_N0"] if len(modes)==1 else "NOT_RUN",
 "WL_P200":results[modes[0]]["WL_P200"] if len(modes)==1 else "NOT_RUN",
 "WL_V2":results[modes[0]]["WL_V2"] if len(modes)==1 else "NOT_RUN",
 "WL_N1":"NOT_RUN","WL_N5":"NOT_RUN"}
(out/"mode-batch.json").write_text(json.dumps(summary,indent=2)+"\n")
print("WL_PUBLIC_REAL_MODE_BATCH "+summary["result"]+" "+",".join(failed),flush=True)
sys.exit(1 if failed else 0)
