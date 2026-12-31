"""H3359 real recovery qualification; invoked only by isolated existing E2E harness."""
import re,time,json,pathlib,subprocess
def events(path):
    text=path.read_text(errors="replace") if path.exists() else ""
    return [(m.group(1),dict(re.findall(r"(\w+)=([^\s]+)",m.group(2)))) for m in re.finditer(r"WBD_RECONNECT_(RETRY|READY|EXHAUSTED)\b([^\r\n]*)",text)]
def await_event(log,proc,pred,timeout=420):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        rows=events(log)
        if pred(rows):return rows
        if proc.poll() is not None:raise RuntimeError("native exited prematurely "+str(proc.returncode)+" "+repr(rows))
        time.sleep(.1)
    raise RuntimeError("reconnect receipt timeout "+repr(events(log)))
def retry_numbers(rows):
    return [int(d["attempt"]) for k,d in rows if k=="RETRY"]
def before_win(out,wsl,server_proc):
    pid=out/"linux-server.pid"
    end=time.monotonic()+15
    while not pid.exists() or not pid.read_text().strip().isdigit():
        if server_proc.poll() is not None or time.monotonic()>end:raise RuntimeError("peer PID missing")
        time.sleep(.1)
    p=pid.read_text().strip()
    end=time.monotonic()+35
    while True:
        srv=(out/"server.log").read_text(errors="replace")
        if any(x in srv for x in ("V4_PUBLIC_GAME_MULTI_SERVER_READY role=server","V4_PUBLIC_MIXED_MULTI_SERVER_READY role=server","V4_PUBLIC_MULTI_SERVER_READY role=server")):break
        if server_proc.poll() is not None or time.monotonic()>end:raise RuntimeError("real server listener not ready before suspension: "+srv[-2000:])
        time.sleep(.1)
    (out/"h3359-server-ready-before-suspend.log").write_text("\n".join(l for l in srv.splitlines() if "SERVER_READY" in l)+"\n")
    wsl("kill","-STOP",p)
    # /proc readback makes sure an actual original server stopped processing.
    state=wsl("cat","/proc/"+p+"/status")
    if not re.search(r"(?m)^State:\s+T\b",state):
        wsl("kill","-CONT",p)
        raise RuntimeError("peer suspension not proven: "+state[:400])
    return p
def cold_win(out,wsl,client,server_pid,limit):
    log=out/"client.log"
    try:
        if limit:
            rows=await_event(log,client,lambda rs:any(k=="EXHAUSTED" for k,_ in rs))
            client.wait(timeout=30)
            assert retry_numbers(rows)==list(range(1,limit+1)),rows
            exhausted=[d for k,d in rows if k=="EXHAUSTED"]
            assert len(exhausted)==1 and int(exhausted[0]["attempts"])==limit,rows
            assert not any(k=="READY" for k,_ in rows),rows
            result={"limit":limit,"retries":retry_numbers(rows),"exhausted":exhausted,"native_exit":client.returncode,"peer_pid":server_pid,"real_transport_unavailable":True}
            (out/"h3359-reconnect.json").write_text(json.dumps(result,indent=2)+"\n")
            print("H3359_RECONNECT_ACTUAL "+json.dumps(result),flush=True)
            return False
        rows=await_event(log,client,lambda rs:len(retry_numbers(rs))>=3)
        assert retry_numbers(rows)[:3]==[1,2,3] and not any(k=="EXHAUSTED" for k,_ in rows),rows
        (out/"h3359-reconnect-pre-ready.json").write_text(json.dumps(rows,indent=2)+"\n")
        return True
    finally:
        wsl("kill","-CONT",server_pid)
        state=wsl("cat","/proc/"+server_pid+"/status")
        if re.search(r"(?m)^State:\s+T\b",state):raise RuntimeError("real server did not resume")
        (out/"h3359-server-resumed.json").write_text(json.dumps({"pid":server_pid,"live":True,"not_suspended":True})+"\n")
def qualify_ready(out,proc):
    rows=await_event(out/"client.log",proc,lambda rs:any(k=="READY" for k,_ in rs))
    assert len(retry_numbers(rows))>=3 and not any(k=="EXHAUSTED" for k,_ in rows),rows
    result={"limit":0,"native_pid":proc.pid,"events":rows,"actual_app_duplex":True}
    (out/"h3359-reconnect.json").write_text(json.dumps(result,indent=2)+"\n")
    print("H3359_RECONNECT_ACTUAL "+json.dumps(result),flush=True)
