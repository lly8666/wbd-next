"""Same private HTTP origin for headless browser block uploads and ordinary TCP control."""
import hashlib, http.client, http.server, json, os, pathlib, statistics, subprocess, sys, time
from m0_h2988_http_upload import Origin
PORT=46039
BLOCK=130000
BULK=4*1024*1024
PAGE=b"""<!doctype html><meta charset=utf-8><title>Private upload benchmark</title><main>Private runner fixture</main>"""
JS="""async ({requests,size,parallel,prefix,direction,milliseconds}) => {
  const body=new Uint8Array(size); for (let i=0;i<size;i++) body[i]=i&255;
  const rows=[]; let next=0; const begin=performance.now();
  async function worker() {
    while(next<requests && (!milliseconds || performance.now()-begin < milliseconds)) {
      const slot=next++, start=performance.now();
      if (direction==='up') {
        const r=await fetch('/upload/'+prefix+'-'+slot, {method:'POST',cache:'no-store',
          headers:{'Content-Type':'application/octet-stream'},body,signal:AbortSignal.timeout(45000)});
        if(!r.ok) throw new Error('status '+r.status);
        rows.push({slot, request_ms:performance.now()-start, ...await r.json()});
      } else {
        const r=await fetch('/download/'+prefix+'-'+slot+'?size='+size,{cache:'no-store',signal:AbortSignal.timeout(45000)});
        if(!r.ok) throw new Error('status '+r.status);
        const reader=r.body.getReader();
        let n=0, first=-1, previous=-1, gap=0, max=0, lastBytes=0;
        while(true) {
          const {value,done}=await reader.read();
          if(done)break;
          const at=performance.now();
          if(first<0)first=at;
          gap=previous<0?0:at-previous;
          max=Math.max(gap,max); previous=at;
          for(let i=0;i<value.length;i++) if(value[i]!==((n+i)&255)) throw new Error('download body mismatch');
          n+=value.length; lastBytes=value.length;
        }
        if(n!==size)throw new Error('short download '+n);
        rows.push({slot, request_ms:performance.now()-start, bytes:n, sha256:r.headers.get('X-Body-Sha256'),
          body_wait_ms:previous-first,first_to_last_ms:previous-first,
          last_read_gap_ms:gap,max_read_gap_ms:max,last_read_bytes:lastBytes});
      }
    }
  }
  await Promise.all(Array.from({length:parallel},worker));
  return {rows,elapsed_ms:performance.now()-begin};
}"""

# A separate adaptive benchmark, not a substitute for the matched short
# request series. Throughput and exact body integrity include all jobs that
# were started in the fixed scheduling window, including bounded drain.
ADAPTIVE_POST_JS="""async ({prefix,workers,windowMs}) => {
  const sizes=[256*1024,1024*1024,4*1024*1024];
  const bodies=sizes.map(size=>{
    const bytes=new Uint8Array(size);
    for(let pos=0;pos<size;pos++)bytes[pos]=pos&255;
    return bytes;
  });
  const rows=[];
  const begin=performance.now(); let next=0;
  async function worker() {
    let block=0;
    while(performance.now()-begin<windowMs) {
      const id=next++, start=performance.now(), size=sizes[block];
      const response=await fetch('/upload/'+prefix+'-'+id,{
        method:'POST',cache:'no-store',headers:{'Content-Type':'application/octet-stream'},
        body:bodies[block],signal:AbortSignal.timeout(45000)});
      if(!response.ok)throw new Error('status '+response.status);
      const receipt=await response.json();
      const elapsed=performance.now()-start;
      rows.push({slot:id,requested:size,request_ms:elapsed,...receipt});
      if(elapsed<=1500)block=Math.min(2,block+1);
      else if(elapsed>=5500)block=Math.max(0,block-1);
    }
  }
  await Promise.all(Array.from({length:workers},worker));
  return {rows,elapsed_ms:performance.now()-begin};
}"""

def summarize_adaptive(receipt):
    rows=receipt["rows"]; seconds=receipt["elapsed_ms"]/1000
    assert len(rows)>=4 and seconds>=30 and {r["slot"] for r in rows}==set(range(len(rows)))
    expected={size:hashlib.sha256(bytes(range(256))*(size//256)).hexdigest()
              for size in (256*1024,1024*1024,4*1024*1024)}
    assert all(r["bytes"]==r["requested"] and r["sha256"]==expected[r["requested"]] for r in rows)
    delivered=sum(r["bytes"] for r in rows)
    return {"bytes":delivered,"elapsed_ms":receipt["elapsed_ms"],"requests":len(rows),
            "upload_mbps":delivered*8/1e6/seconds,"hashes":"PASS",
            "request_size_histogram":{size:sum(r["requested"]==size for r in rows) for size in expected},
            "max_origin_read_gap_ms":max(r["max_read_gap_ms"] for r in rows),"rows":rows}

class PageOrigin(Origin):
    def do_GET(self):
        if self.path.startswith("/download/"):
            name,_,size=self.path.partition("?size=")
            if not size.isdecimal() or not 1<=int(size)<=BULK:
                self.send_error(400); return
            n=int(size)
            body=(bytes(range(256))*((n+255)//256))[:n]
            digest=hashlib.sha256(body).hexdigest()
            self.send_response(200)
            self.send_header("Content-Type","application/octet-stream")
            self.send_header("Cache-Control","no-store")
            self.send_header("X-Body-Sha256",digest)
            self.send_header("Content-Length",str(n))
            self.end_headers()
            self.wfile.write(body); self.wfile.flush()
            print("H3062_ORIGIN_DOWNLOAD "+json.dumps({"path":name,"bytes":n,"sha256":digest,"connection_port":self.client_address[1]}),flush=True)
            return
        if self.path!="/":
            self.send_error(404); return
        self.send_response(200)
        self.send_header("Content-Security-Policy","default-src 'none'; connect-src 'self'; base-uri 'none'; form-action 'none'")
        self.send_header("Content-Type","text/html; charset=utf-8")
        self.send_header("Content-Length",str(len(PAGE)))
        self.end_headers(); self.wfile.write(PAGE); self.wfile.flush()
        print("H3062_ORIGIN_PAGE",flush=True)
    def do_POST(self):
        if not self.path.startswith("/upload/") or not 0<int(self.headers.get("Content-Length",0))<=BULK:
            self.send_error(400); return
        print("H3058_ORIGIN_REQUEST "+json.dumps({"path":self.path,"start_wall_ns":time.time_ns(),
             "connection_port":self.client_address[1]}),flush=True)
        super().do_POST()
        print("H3058_ORIGIN_DONE "+json.dumps({"path":self.path,"end_wall_ns":time.time_ns(),
             "connection_port":self.client_address[1]}),flush=True)

def summarize(rows,elapsed_ms,n,expected):
    assert len(rows)==expected
    content=(bytes(range(256))*((n+255)//256))[:n]
    assert all(r["bytes"]==n and r["sha256"]==hashlib.sha256(content).hexdigest() for r in rows)
    return {"bytes":n*expected,"requests":expected,"elapsed_ms":elapsed_ms,"upload_mbps":n*expected*8/elapsed_ms/1000,
            "median_request_ms":statistics.median(r["request_ms"] for r in rows),
            "median_origin_final_read_gap_ms":statistics.median(r["last_read_gap_ms"] for r in rows),
            "max_origin_read_gap_ms":max(r["max_read_gap_ms"] for r in rows),"hashes":"PASS","rows":rows}

def client(ip, source, arm, browser_kind, direction='up', sustained='0'):
    from playwright.sync_api import TimeoutError as PlaywrightTimeout, sync_playwright
    url=f"http://{ip}:{PORT}/"
    with sync_playwright() as api:
        # No external traffic is part of this test. Route filtering is scoped to the one private origin.
        browser=api.chromium.launch(headless=True,channel="msedge" if browser_kind=="edge" else None,
            args=["--disable-background-networking","--no-proxy-server"])
        for warmup_attempt in (1,2):
            context=browser.new_context(service_workers="block")
            context.route("**/*",lambda r: r.continue_() if r.request.url.startswith(url) else r.abort())
            page=context.new_page()
            try:
                response=page.goto(url,timeout=18000,wait_until="domcontentloaded")
                break
            except PlaywrightTimeout:
                context.close()
                if warmup_attempt==2: raise
        assert response and response.status==200 and page.title()=="Private upload benchmark"
        data={"browser":browser.version,"user_agent":page.evaluate("navigator.userAgent"),"business_direction":direction,"warmup_attempts":warmup_attempt}
        if sustained in ("h3086-1", "h3086-4"):
            count = int(sustained[-1])
            receipt=page.evaluate(JS,{"requests":20000,"size":BLOCK,"parallel":count,
                                  "prefix":arm+"-h3086-owned","direction":"up","milliseconds":30000})
            assert receipt["elapsed_ms"]>=30000
            sample=summarize(receipt["rows"], receipt["elapsed_ms"], BLOCK, len(receipt["rows"]))
            sample.update(profile="ge20", workers=count, browser_version=browser.version)
            assert sample["requests"]>=count
            print(json.dumps(sample),flush=True)
            context.close()
            browser.close()
            return
        if os.environ.get("WBD_H3069_GET_SEEDED")=="1":
            assert direction=="down"
            size=int(os.environ["WBD_H3069_GET_SIZE"])
            assert size in (256*1024,1024*1024,BULK)
            receipt=page.evaluate(JS,{"requests":15000,"size":size,"parallel":4,"prefix":arm+"-seeded-"+str(size),
                "direction":"down","milliseconds":15000})
            n=len(receipt["rows"])
            assert n>=4 and {r["slot"] for r in receipt["rows"]}==set(range(n))
            data["explicit_get_size"]=size
            data["fixed4"]=summarize(receipt["rows"],receipt["elapsed_ms"],size,n)
            browser.close()
            print(json.dumps(data),flush=True)
            return
        scenarios=(("serial",12,BLOCK,1),("parallel4",16,BLOCK,4),("browser_bulk",1,BULK,1))
        if arm in ("B","C"):
            scenarios=tuple(reversed(scenarios))
        for name,count,size,parallel in scenarios:
            receipt=page.evaluate(JS,{"requests":count,"size":size,"parallel":parallel,"prefix":arm+"-"+direction+"-"+name,"direction":direction})
            assert {r["slot"] for r in receipt["rows"]}==set(range(count))
            data[name]=summarize(receipt["rows"],receipt["elapsed_ms"],size,count)
        if sustained=="1":
            size=256*1024
            receipt=page.evaluate(JS,{"requests":15000,"size":size,"parallel":4,"prefix":arm+"-"+direction+"-sustained4",
                                      "direction":direction,"milliseconds":30000})
            count=len(receipt["rows"])
            assert count>=4 and {r["slot"] for r in receipt["rows"]}==set(range(count))
            data["sustained4"]=summarize(receipt["rows"],receipt["elapsed_ms"],size,count)
        if direction=="up" and arm in ("C","D") and os.environ.get("WBD_H3068_ADAPTIVE_UPLOAD")=="1":
            data["adaptive4"]=summarize_adaptive(page.evaluate(ADAPTIVE_POST_JS,
                {"prefix":arm+"-adaptive","workers":4,"windowMs":30000}))
        browser.close()
    conn=http.client.HTTPConnection(ip,PORT,timeout=45,source_address=(source,0))
    try:
        conn.connect()
        body=bytes(range(256))*(BULK//256)
        start=time.monotonic_ns()
        if direction=="up":
            conn.request("POST","/upload/"+arm+"-python-bulk",body=body,headers={"Content-Type":"application/octet-stream"})
        else:
            conn.request("GET","/download/"+arm+"-python-bulk?size="+str(BULK))
        res=conn.getresponse()
        response=res.read(); assert res.status==200
        if direction=="down":
            assert response==body
            d={"bytes":len(response),"sha256":hashlib.sha256(response).hexdigest(),"last_read_gap_ms":0,"max_read_gap_ms":0}
        else:
            d=json.loads(response)
        ms=(time.monotonic_ns()-start)/1e6
        d["request_ms"]=ms
        data["python_bulk"]=summarize([d],ms,len(body),1)
    finally:
        conn.close()
    print(json.dumps(data),flush=True)

LINUX_SAMPLE = """
import json,os,pathlib,sys
hz=os.sysconf("SC_CLK_TCK")
def read(pid):
    proc=pathlib.Path("/proc")/pid
    fields=(proc/"stat").read_text().rsplit(")",1)[1].split()
    status=(proc/"status").read_text().splitlines()
    return {"cpu_s":(int(fields[11])+int(fields[12]))/hz,
        "peak_rss_kib":int(next(x for x in status if x.startswith("VmHWM:")).split()[1])}
cpu=[int(x) for x in pathlib.Path("/proc/stat").read_text().splitlines()[0].split()[1:9]]
print(json.dumps({"processes":[read(pid) for pid in sys.argv[1:]],
    "total_s":sum(cpu)/hz,"busy_s":(sum(cpu)-cpu[3]-cpu[4])/hz}))
"""

def linux_resource_sample(*pids, command=()):
    return json.loads(subprocess.check_output([*command,"python3","-c",LINUX_SAMPLE,*map(str,pids)],
          text=True,timeout=10))

def windows_resource_sample(client_pid):
    import ctypes
    from ctypes import wintypes
    k=ctypes.WinDLL("kernel32",use_last_error=True)
    k.OpenProcess.argtypes=(wintypes.DWORD,wintypes.BOOL,wintypes.DWORD)
    k.OpenProcess.restype=wintypes.HANDLE
    k.CloseHandle.argtypes=(wintypes.HANDLE,)
    k.GetProcessTimes.argtypes=(wintypes.HANDLE,)+(ctypes.POINTER(wintypes.FILETIME),)*4
    k.GetSystemTimes.argtypes=(ctypes.POINTER(wintypes.FILETIME),)*3
    class ProcessMemoryCounters(ctypes.Structure):
        _fields_=[("cb",wintypes.DWORD),("faults",wintypes.DWORD)]+[(name,ctypes.c_size_t)
          for name in ("peak_ws","ws","quota_peak_paged","quota_paged","quota_peak_nonpaged",
            "quota_nonpaged","pagefile","peak_pagefile")]
    k.K32GetProcessMemoryInfo.argtypes=(wintypes.HANDLE,ctypes.POINTER(ProcessMemoryCounters),wintypes.DWORD)
    h=k.OpenProcess(0x1000,False,client_pid)
    if not h: raise ctypes.WinError(ctypes.get_last_error())
    ft=wintypes.FILETIME
    cv=lambda t: (t.dwLowDateTime + (t.dwHighDateTime << 32))/10_000_000
    try:
        created,exited,kernel,user=[ft() for _ in range(4)]
        if not k.GetProcessTimes(h,*map(ctypes.byref,(created,exited,kernel,user))):
            raise ctypes.WinError(ctypes.get_last_error())
        counters=ProcessMemoryCounters()
        counters.cb=ctypes.sizeof(counters)
        if not k.K32GetProcessMemoryInfo(h,ctypes.byref(counters),counters.cb):
            raise ctypes.WinError(ctypes.get_last_error())
        idle,host_kernel,host_user=[ft() for _ in range(3)]
        if not k.GetSystemTimes(*map(ctypes.byref,(idle,host_kernel,host_user))):
            raise ctypes.WinError(ctypes.get_last_error())
        total=cv(host_kernel)+cv(host_user)
        return {"processes":[{"cpu_s":cv(kernel)+cv(user),"peak_rss_kib":counters.peak_ws//1024}],
                "total_s":total,"busy_s":total-cv(idle)}
    finally:
        k.CloseHandle(h)

def resource_delta(before,after,data):
    delivered=sum(v["bytes"] for v in data.values() if isinstance(v,dict) and v.get("hashes")=="PASS")
    gib=delivered/2**30
    assert gib>0
    totals={}
    for plane,v in after.items():
        prev=before[plane]
        cpus={}
        for name,p in v["processes"].items():
            delta=p["cpu_s"]-prev["processes"][name]["cpu_s"]
            assert delta>=0,(plane,name,delta)
            cpus[name]={"cpu_s":delta,"cpu_s_gib":delta/gib,"lifetime_peak_rss_kib":p["peak_rss_kib"]}
        span=v["total_s"]-prev["total_s"]
        busy=v["busy_s"]-prev["busy_s"]
        assert span>0 and busy>=0,(plane,span,busy)
        totals[plane]={"product_processes":cpus,"all_processes_busy_s":busy,"all_processes_busy_pct":100*busy/span}
    return {"delivered_application_bytes":delivered,"samples":totals}

def measure(out, server_cmd, client_cmd, unix, source, host, shape, browser, sample_resources=None):
    assert os.environ.get("WBD_H3058_BROWSER_UPLOAD")=="1" and os.environ["GITHUB_ACTIONS"]=="true"
    if os.environ.get("WBD_H3087_CONTROL")=="1":
        assert browser=="edge" and os.environ.get("WBD_H3085_BROWSER_UPLOAD")=="1"
        from m0_h3087_direction_control import measure as controlled_direction
        taps=[("server_outer",server_cmd,"wan0","ip and tcp and host 10.248.82.2 and port 443"),
              ("server_origin_loopback",server_cmd,"lo","ip and tcp and port 46069")]
        return controlled_direction(out,server_cmd,client_cmd,unix,source,host,shape,taps=taps)
    if os.environ.get("WBD_H3086_SPEEDTEST_GROUP"):
        assert browser=="edge" and os.environ.get("WBD_H3085_BROWSER_UPLOAD")=="1"
        from m0_h3086_speedtest import measure as public_speedtest
        return public_speedtest(out, ["wsl.exe","-d","Ubuntu","-u","root","--"], server_cmd, unix, host, shape)
    if os.environ.get("WBD_H3086_OWNED_GROUP"):
        return measure_owned_h3086(out, server_cmd, client_cmd, unix, source, host, shape, browser)
    script=pathlib.Path(__file__).resolve()
    log=out/"h3058-browser-origin.log"
    rows=[]
    with log.open("w") as f:
        p=subprocess.Popen(server_cmd("python3","-u",unix(script),"origin",host),stdout=f,stderr=subprocess.STDOUT)
        try:
            for _ in range(200):
                if p.poll() is not None: raise RuntimeError(log.read_text(errors="replace")[-800:])
                if "H3058_ORIGIN" in log.read_text(errors="replace"): break
                time.sleep(.05)
            else: raise TimeoutError("private browser origin ready")
            # Same tunnel/runner, actual routing and same private web origin; change only the router qdisc.
            previous=os.environ["WBD_OUTER_STRESS"]
            try:
                bilateral=os.environ.get("WBD_H3062_BIDIRECTIONAL")=="1"
                seeded=os.environ.get("WBD_H3069_GET_SEEDED")=="1"
                cases=[(p,a,0) for p,a in (("clean","A"),("delay400","B"),("ge20","C"),("ge20","D"))]
                if seeded:
                    sizes=(256*1024,1024*1024,BULK)
                    cases=[(profile,arm,size) for profile,arm,seq in (
                        ("delay400","B",sizes),("ge20","C",sizes[::-1]),("ge20","D",sizes)) for size in seq]
                for profile,arm,size in cases:
                    if seeded:
                        os.environ["WBD_H3069_GET_SIZE"]=str(size)
                        os.environ["WBD_H3069_NETEM_SEED"]="306901" if arm=="C" else "306902"
                    directions=("down",) if seeded else ((("up","down") if arm in ("A","C") else ("down","up")) if bilateral else ("up",))
                    for direction in directions:
                        def resources_at_boundary():
                            if sample_resources is None:return None
                            try:return sample_resources()
                            except (OSError,subprocess.SubprocessError) as exc:
                                print("H3064_BROWSER_RESOURCES_UNAVAILABLE "+json.dumps({"profile":profile,
                                      "dir":direction,"error_class":type(exc).__name__}),flush=True)
                                return None
                        os.environ["WBD_OUTER_STRESS"]=profile
                        with shape() as loss:
                            resource_before=resources_at_boundary()
                            wall_start=time.time_ns()
                            data=json.loads(subprocess.check_output(client_cmd(sys.executable,"-u",str(script),"client",host,source,arm,browser,
                                                 direction,"1" if bilateral and profile=="ge20" else "0"),text=True,timeout=200))
                            wall_done=time.time_ns()
                            resource_after=resources_at_boundary()
                        data.update(profile=profile,arm=arm,host_start_ns=wall_start,host_done_ns=wall_done,impairment=loss)
                        if resource_before is not None and resource_after is not None:
                            data["runner_resources"]=resource_delta(resource_before,resource_after,data)
                            print("H3064_BROWSER_RESOURCES "+json.dumps({"profile":profile,"dir":direction,**data["runner_resources"]}),flush=True)
                        rows.append(data)
                        (out/"h3058-browser-upload.json").write_text(json.dumps(rows,indent=2)+"\n")
                        if seeded:
                            print("H3069_GET_FIXED "+json.dumps({"profile":profile,"draw":arm,"size":size,
                                "seed":loss.get("direction_seed"),"mbps":data["fixed4"]["upload_mbps"],
                                "max_gap_ms":data["fixed4"]["max_origin_read_gap_ms"],"requests":data["fixed4"]["requests"],
                                "product_resource":data.get("runner_resources")}),flush=True)
                        else:
                            print("H3058_BROWSER_UPLOAD "+json.dumps({"profile":profile,"dir":direction,**{k:v["upload_mbps"] for k,v in data.items() if isinstance(v,dict) and "upload_mbps" in v}}),flush=True)
            finally:
                os.environ["WBD_OUTER_STRESS"]=previous
        finally:
            if p.poll() is None: p.terminate()
            p.wait(timeout=10)
    return {"status":"MEASURED","samples":rows}

def measure_owned_h3086(out, server_cmd, client_cmd, unix, source, host, shape, browser):
    group = os.environ["WBD_H3086_OWNED_GROUP"]
    assert group in ("1","2","3") and browser=="edge"
    assert os.environ["WBD_OUTER_STRESS"]=="ge20" and os.environ["WBD_WL_PUBLIC_MODE"]=="fixed"
    script=pathlib.Path(__file__).resolve()
    log=out/"h3086-owned-origin.log"
    rows=[]
    with log.open("w",encoding="utf-8") as f:
        p=subprocess.Popen(server_cmd("python3","-u",unix(script),"origin",host),stdout=f,stderr=subprocess.STDOUT)
        try:
            for _ in range(100):
                if "H3058_ORIGIN" in log.read_text(encoding="utf-8",errors="replace"):
                    break
                if p.poll() is not None:
                    raise RuntimeError("owned HTTPS-independent test origin exited")
                time.sleep(.1)
            else:
                raise TimeoutError("owned test origin not ready")
            order=(4,1) if group=="2" else (1,4)
            for n in order:
                tag=f"G{group}W{n}"
                with shape() as loss:
                    raw=subprocess.check_output(client_cmd(sys.executable,"-u",str(script),"client",host,source,
                                                   tag,browser,"up",f"h3086-{n}"),text=True,timeout=130)
                    sample=json.loads(raw)
                ports={r["origin_connection_port"] for r in sample["rows"]}
                assert len(sample["rows"])==sample["requests"] and all(1<=p<=65535 for p in ports)
                assert len(ports)>=2 if n==4 else len(ports)==1, (n,len(ports))
                assert loss["restored"] and all(x["drops"]>0 for x in loss["observed"].values())
                sample.update(impairment=loss,transport_connections=len(ports),tag=tag)
                rows.append(sample)
                (out/"h3086-owned-web-upload.json").write_text(json.dumps(rows,indent=2)+"\n",encoding="utf-8")
                print("H3086_OWNED_WEB_UPLOAD "+json.dumps({k:sample[k] for k in
                  ("tag","workers","transport_connections","requests","bytes","upload_mbps","max_origin_read_gap_ms","hashes")}),flush=True)
        finally:
            p.terminate()
            p.wait(timeout=10)
    return {"status":"MEASURED","scope":"owned HTTP Edge test, not public Ookla","samples":rows}


if __name__=="__main__":
    if sys.argv[1]=="origin":
        with http.server.ThreadingHTTPServer((sys.argv[2],PORT),PageOrigin) as s:
            print("H3058_ORIGIN",flush=True); s.serve_forever()
    else:
        assert sys.argv[1]=="client"
        client(*sys.argv[2:])
