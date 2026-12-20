#!/usr/bin/env python3
"""Actual HTTP/1.1 upload to Linux origin through the public Windows product.
62 sequential 130000-byte POSTs; application ACK after full body/hash.
One 8 MiB continuous POST is a control in the same connection.
Times are local monotonic; final read gap is not packet capture.
"""
import hashlib,http.client,http.server,json,os,socket,statistics,subprocess,sys,time
PORT=45902
COUNT=62
SIZE=130000
CONTINUOUS=8*1024*1024
class Origin(http.server.BaseHTTPRequestHandler):
    protocol_version="HTTP/1.1"
    def setup(self):
        super().setup()
        self.connection.settimeout(25)
        self.connection.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
    def do_POST(self):
        n=int(self.headers["Content-Length"]);remaining=n
        digest=hashlib.sha256();start=time.monotonic_ns()
        first=previous=last=None;last_gap=0;maximum_gap=0;last_n=0;reads=0
        while remaining:
            data=self.rfile.read1(min(remaining,65536))
            now=time.monotonic_ns()
            if not data:raise EOFError("short HTTP body")
            if first is None:first=now
            if previous is not None:
                last_gap=now-previous
                maximum_gap=max(maximum_gap,last_gap)
            previous=last=now;last_n=len(data);reads+=1
            digest.update(data);remaining-=len(data)
        receipt={"bytes":n,"sha256":digest.hexdigest(),"body_wait_ms":(last-start)/1e6,
          "first_to_last_ms":(last-first)/1e6,"last_read_gap_ms":last_gap/1e6,
          "max_read_gap_ms":maximum_gap/1e6,"last_read_bytes":last_n,"read_calls":reads}
        if "-h3086-owned-" in self.path:
            receipt["origin_connection_port"] = self.client_address[1]
        raw=json.dumps(receipt,separators=(",",":")).encode()
        self.send_response(200);self.send_header("Content-Type","application/json")
        self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw);self.wfile.flush()
        print("H2988_ORIGIN "+json.dumps({"path":self.path,**receipt}),flush=True)
    def log_message(self,*args):pass
def server(ip):
    with http.server.HTTPServer((ip,PORT),Origin) as h:
        h.timeout=45
        print("H2988_ORIGIN_LISTEN",flush=True)
        h.handle_request()
def run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4):
    script=root/"tools"/"m0_h2988_http_upload.py"
    def routed(action,*args):
        raw=subprocess.check_output(["wsl.exe","-d","Ubuntu","-u","root","--","python3","-u",unix(root/"tools"/"m0_w3_wsl_l4_path.py"),action,*args],text=True,timeout=30)
        return json.loads(raw) if raw.strip() else None
    log=out/"h2988-http-server.log"
    rows=[]
    continuous=None
    with log.open("w") as lf,(out/"h2988-http-blocks.jsonl").open("w") as jf:
        proc=subprocess.Popen(server_cmd("python3","-u",unix(script),"server",linux_app4),stdout=lf,stderr=subprocess.STDOUT)
        conn=None
        try:
            ready(log,"H2988_ORIGIN_LISTEN",proc,30)
            shape=routed("shape-ge0",os.environ["WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4"])
            before=routed("snapshot")
            conn=http.client.HTTPConnection(linux_app4,PORT,timeout=25,source_address=("10.66.0.2",0))
            conn.connect()
            conn.sock.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
            def post(i,n):
                body=(bytes(range(256))*((n+255)//256))[:n]
                # Different request identity, same size and payload per A/B.
                start=time.monotonic_ns()
                conn.request("POST","/upload/"+str(i),body=body,headers={"Content-Type":"application/octet-stream","Content-Length":str(n)})
                res=conn.getresponse();raw=res.read()
                elapsed=(time.monotonic_ns()-start)/1e6
                d=json.loads(raw)
                assert res.status==200 and d["bytes"]==n and d["sha256"]==hashlib.sha256(body).hexdigest(),("HTTP exact body mismatch",i,d)
                d.update(block=i,request_ms=elapsed,mbps=n*8/elapsed/1000)
                jf.write(json.dumps(d)+"\n");jf.flush()
                return d
            all_start=time.monotonic_ns()
            for i in range(COUNT):rows.append(post(i,SIZE))
            all_ms=(time.monotonic_ns()-all_start)/1e6
            continuous=post(COUNT,CONTINUOUS)
            conn.close();conn=None
            assert proc.wait(timeout=25)==0
            after=routed("snapshot")
            assert w.poll() is None and s.poll() is None
            d={"status":"MEASURED_HTTP_BODY_HASH","blocks":COUNT,"block_bytes":SIZE,
                "request_waiting_for_complete_origin_response":True,"total_elapsed_ms":all_ms,
                "aggregate_upload_mbps":COUNT*SIZE*8/all_ms/1000,
                "median_request_ms":statistics.median(x["request_ms"] for x in rows),
                "median_origin_first_to_last_ms":statistics.median(x["first_to_last_ms"] for x in rows),
                "median_last_read_gap_ms":statistics.median(x["last_read_gap_ms"] for x in rows),
                "median_last_read_bytes":statistics.median(x["last_read_bytes"] for x in rows),
                "blocks_last_read_gap_ge_80ms":sum(x["last_read_gap_ms"]>=80 for x in rows),
                "continuous":continuous,"qdisc_before":before,"qdisc_after":after,"shape":shape,
                "scope":"real WinXDP/Wintun to Linux origin, Fixed maximum, added RTT100 GE0; application read timing not inner packet capture"}
            (out/"h2988-http-upload.json").write_text(json.dumps(d,indent=2)+"\n")
            print("H2988_HTTP_UPLOAD "+json.dumps({k:v for k,v in d.items() if k not in ("qdisc_before","qdisc_after","shape")}),flush=True)
            return d
        finally:
            if conn is not None:conn.close()
            routed("clear")
            if proc.poll() is None:proc.kill();proc.wait()
if __name__=="__main__":
    assert sys.argv[1]=="server"
    server(sys.argv[2])
