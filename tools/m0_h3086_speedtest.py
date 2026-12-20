"""H3086 GitHub-only: public Ookla web UI on Edge, through the frozen WBD tunnel."""
import asyncio
import contextlib
import ipaddress
import json
import os
from pathlib import Path
import re
import socket
import ssl
import struct
import subprocess
import sys
import time
from urllib.parse import urlsplit

PORT = 46049
HOST_EXIT_PORT = 46053
HOME = "https://www.speedtest.net/"
PUBLIC_DOMAINS = ("speedtest.net", "cdnst.net", "ookla.com", "ooklaserver.org",
                  "speedtestcustom.com")
NAME = re.compile(r"^[a-z0-9](?:[a-z0-9.-]{0,250}[a-z0-9])?$")


def write_json(path, value):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(value, ensure_ascii=True, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def within(name, domains):
    return any(name == d or name.endswith("." + d) for d in domains)


def hostname(value):
    try:
        p = urlsplit(value if "://" in value else "//" + value)
        h = (p.hostname or "").lower().rstrip(".")
        return h if NAME.fullmatch(h) else ""
    except (TypeError, ValueError):
        return ""


async def copy(reader, writer, count=None):
    while data := await asyncio.wait_for(reader.read(65536), 65):
        writer.write(data)
        await writer.drain()
        if count:
            count(len(data))
    if writer.can_write_eof():
        writer.write_eof()


async def duplex(reader, writer, remote_reader, remote_writer, tx=None, rx=None):
    tasks = [asyncio.create_task(copy(reader, remote_writer, tx)),
             asyncio.create_task(copy(remote_reader, writer, rx))]
    try:
        await asyncio.gather(*tasks)
    finally:
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
        remote_writer.close()
        with contextlib.suppress(OSError, TimeoutError):
            await asyncio.wait_for(remote_writer.wait_closed(), 2)


def physical_socket(kind, ifindex, source):
    sock = socket.socket(socket.AF_INET, kind)
    try:
        sock.setsockopt(socket.IPPROTO_IP, getattr(socket,"IP_UNICAST_IF",31), struct.pack("!I",ifindex))
        sock.bind((source,0))
        sock.setblocking(False)
        return sock
    except Exception:
        sock.close()
        raise


def physical_dns(name, ifindex, source, servers):
    import dns.exception
    import dns.message
    import dns.query
    import dns.rdatatype
    import dns.rcode
    query = dns.message.make_query(name, dns.rdatatype.A, use_edns=0)
    for dst in servers:
        try:
            with physical_socket(socket.SOCK_DGRAM,ifindex,source) as sock:
                resp = dns.query.udp(query,dst,timeout=2.5,sock=sock,raise_on_truncation=True)
            if resp.rcode() == dns.rcode.NXDOMAIN:
                raise ValueError("name unavailable")
            ips = list(dict.fromkeys(r.address for rr in resp.answer if rr.rdtype==dns.rdatatype.A for r in rr))
            if ips:
                return ips
        except (dns.exception.DNSException,OSError):
            continue
    raise TimeoutError("the runner's physical DNS did not return a usable IPv4 answer")


async def gateway(path, policy, log, *, exit_options=None):
    budget = asyncio.Semaphore(48)
    ips_cache = {}
    if exit_options:
        ifindex, source, servers, permitted_peer = exit_options
        assert ifindex>0 and servers and ipaddress.IPv4Address(source)
    

    async def connect(reader, writer):
        name, port, sent, received, status, phase = "", 0, 0, 0, "REJECTED", "read_connect"
        def up(n):
            nonlocal sent
            sent += n
        def down(n):
            nonlocal received
            received += n
        try:
            async with budget:
                if exit_options and writer.get_extra_info("peername")[0] != permitted_peer:
                    raise ValueError("only the Linux peer can reach the test exit")
                request = (await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), 8)).split(b"\r\n", 1)[0]
                m = re.fullmatch(rb"CONNECT ([A-Za-z0-9.-]{1,253}):([0-9]{1,5}) HTTP/1\.[01]", request)
                if not m:
                    raise ValueError("TLS CONNECT only")
                name, port = m[1].decode().lower().rstrip("."), int(m[2])
                phase = "allowlisted_destination"
                allowed = set(json.loads(policy.read_text(encoding="utf-8")))
                if (not NAME.fullmatch(name) or port not in (443, 5060, 8080, 8443) or
                        not (within(name, PUBLIC_DOMAINS) or name in allowed)):
                    raise ValueError("not a listed Speedtest endpoint")
                phase = "resolve_public_ipv4"
                if exit_options:
                    cached = ips_cache.get(name)
                    if cached and time.monotonic() < cached[1]:
                        ips = cached[0]
                    else:
                        ips = await asyncio.wait_for(asyncio.to_thread(physical_dns,name,ifindex,source,servers),9)
                        ips_cache[name] = (ips,time.monotonic()+10)
                else:
                    infos = await asyncio.wait_for(asyncio.get_running_loop().getaddrinfo(
                        name, port, family=socket.AF_INET, type=socket.SOCK_STREAM), 8)
                    ips = list(dict.fromkeys(a[4][0] for a in infos))
                if not ips or not all(ipaddress.ip_address(ip).is_global for ip in ips):
                    raise ValueError("public IPv4 required")
                phase = "connect_upstream"
                if exit_options:
                    upstream = physical_socket(socket.SOCK_STREAM,ifindex,source)
                    try:
                        await asyncio.wait_for(asyncio.get_running_loop().sock_connect(upstream,(ips[0],port)),9)
                        if upstream.getsockname()[0] != source:
                            raise RuntimeError("physical exit source mismatch")
                        remote_reader, remote_writer = await asyncio.open_connection(sock=upstream)
                    except BaseException:
                        upstream.close()
                        raise
                else:
                    remote_reader, remote_writer = await asyncio.wait_for(asyncio.open_connection(ips[0], port), 9)
                status, phase = "CONNECTED", "opaque_https"
                writer.write(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                await writer.drain()
                await duplex(reader, writer, remote_reader, remote_writer, up, down)
        except (OSError, ValueError, asyncio.IncompleteReadError, asyncio.LimitOverrunError) as exc:
            phase += ":" + type(exc).__name__
            if status == "REJECTED":
                with contextlib.suppress(OSError):
                    writer.write(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                    await writer.drain()
        finally:
            writer.close()
            with log.open("a", encoding="utf-8") as f:
                f.write(json.dumps({"host":name, "port":port, "browser_to_peer_bytes":sent,
                                    "peer_to_browser_bytes":received, "status":status, "phase":phase}) + "\n")

    if exit_options:
        server = await asyncio.start_server(connect,path,HOST_EXIT_PORT,limit=16384)
    else:
        os.umask(0o077)
        server = await asyncio.start_unix_server(connect, path, limit=16384)
    print("H3086_GATEWAY_READY", flush=True)
    async with server:
        await asyncio.to_thread(sys.stdin.buffer.read, 1)


async def private_bridge(path, address, host_exit=False):
    async def connect(reader, writer):
        try:
            if host_exit:
                remote_reader, remote_writer = await asyncio.wait_for(
                    asyncio.open_connection(path,HOST_EXIT_PORT),9)
            else:
                remote_reader, remote_writer = await asyncio.open_unix_connection(path)
            await duplex(reader, writer, remote_reader, remote_writer)
        except (OSError, asyncio.IncompleteReadError):
            pass
        finally:
            writer.close()
    server = await asyncio.start_server(connect, address, PORT, limit=16384)
    print("H3086_BRIDGE_READY", flush=True)
    async with server:
        await asyncio.to_thread(sys.stdin.buffer.read, 1)


def visible(loc):
    for x in loc.all():
        if x.is_visible():
            return x
    return None


def browser(address, mode, dirpath, previous):
    from playwright.sync_api import TimeoutError as PWTimeout, sync_playwright
    allowed_file = dirpath / f"{mode}-allow.json"
    rows = {}
    status = {"status":"NOT_RUN", "requested_mode":mode, "selected":None,
              "mode_readback":None, "browser":"Edge", "transport":"HTTPS via TCP CONNECT over WBD"}
    previous = json.loads(previous)
    final_site = {}
    browser_ws = []
    fixed_server = os.environ.get("WBD_H3087_SERVER_ID","")
    if fixed_server and not fixed_server.isdigit():
        raise ValueError("public server ID must be numeric")
    if previous and (previous.get("sponsor") and previous.get("host")):
        rows[previous["host"]] = previous

    def allow_servers(resp):
        p = urlsplit(resp.url)
        if (p.scheme != "https" or not within(p.hostname or "", ("speedtest.net",)) or
                not resp.ok):
            return
        if p.path == "/api/results.php" and resp.request.method == "POST":
            try:
                reply, submitted = resp.json(), resp.request.post_data_json
                result_id = str(reply.get("resultid", reply.get("resultId", "")))
                if not result_id.isdigit():
                    return
                cfg = submitted.get("configs") or {}
                sent_mode = (submitted.get("connections") or {}).get("mode") or (cfg.get("connections") or {}).get("mode")
                latency = ((submitted.get("latency") or {}).get("tcp") or {}).get("rtt") or {}
                rec = {"result_id":result_id, "upload_mbps":float(submitted["upload"])/1000,
                       "download_mbps":float(submitted["download"])/1000,
                       "idle_ping_ms":latency.get("iqm"), "site_result_mode":sent_mode,
                       "metrics_readback":"site_result_post_kilobits_per_sec"}
                for key, aval in (("upload","upload_latency"), ("download","download_latency")):
                    data = ((submitted.get(key+"Latency") or {}).get("tcp") or {}).get("rtt") or {}
                    rec[aval] = data.get("iqm")
                def tuning(input):
                    if not isinstance(input,dict):
                        return {}
                    keys=("numInitialConnections","maxConnections","maxConnectionsPerServer",
                          "connectionScalingBandwidthThreshold","messageLengthMillis","startMessageSizeBytes",
                          "minMessageSizeBytes","maxMessageSizeBytes","bufferLengthMillis","connectionProtocol",
                          "usePipeline","durationSeconds","durationMillis")
                    return {k:input[k] for k in keys if k in input and isinstance(input[k],(int,float,bool,str))}
                rec["runtime_benchmark_config"] = {k:tuning(cfg.get(k)) for k in ("sampling","throughput","upload","download")}
                occurred=submitted.get("servers") or {}
                if isinstance(occurred,dict):
                    rec["submitted_server_ids"] = {d:[x.get("id") or x.get("serverId") or x.get("server_id")
                        for x in (occurred.get(d) or []) if isinstance(x,dict)][:16] for d in ("upload","download")}
                final_site.update(rec)
            except (AttributeError, KeyError, TypeError, ValueError):
                return
            return
        if not re.search(r"(?:servers|server-list|config-sdk)", p.path, re.I):
            return
        try:
            arr = resp.json()
            if isinstance(arr, dict):
                arr = arr.get("servers", [])
            if not isinstance(arr, list):
                return
            for r in arr[:120]:
                if not isinstance(r, dict) or not re.fullmatch(r"\d{1,10}", str(r.get("id",""))):
                    continue
                host = hostname(str(r.get("hostname") or r.get("host") or r.get("url") or ""))
                if host:
                    rows[host] = {"id":str(r["id"]), "host":host, "sponsor":str(r.get("sponsor",""))[:120],
                                  "name":str(r.get("name",""))[:120]}
            if rows:
                write_json(allowed_file, sorted(rows))
        except Exception:
            return

    try:
        with sync_playwright() as api:
            chromium = api.chromium.launch(channel="msedge", headless=True,
                proxy={"server":f"http://{address}:{PORT}"},
                args=["--disable-background-networking", "--disable-quic"])
            status["browser_version"] = chromium.version
            ctx = chromium.new_context(locale="en-US", accept_downloads=False,
                                       viewport={"width":1360,"height":1000})
            page = ctx.new_page()
            page.on("response", allow_servers)
            if os.environ.get("WBD_H3087_TRACE"):
                def collect_ws(ws):
                    sample={"server_host":hostname(ws.url),"sent_sizes":[],"sent_ms":[]}
                    if not sample["server_host"]:
                        return
                    browser_ws.append(sample)
                    def on_send(data):
                        if isinstance(data,(str,bytes)) and len(data)>=1024 and len(sample["sent_sizes"])<5000:
                            sample["sent_sizes"].append(len(data))
                            sample["sent_ms"].append(round(time.time()*1000,2))
                    ws.on("framesent",on_send)
                page.on("websocket",collect_ws)
            status["stage"] = "open_public_speedtest"
            response = page.goto(HOME+("server/"+fixed_server if fixed_server else ""), 
                                 wait_until="domcontentloaded", timeout=75000)
            status["page_status"] = response.status if response else None
            if response is None or response.status >= 400:
                raise RuntimeError("site_unavailable_or_interstitial")
            if re.search(r"Just a moment|Attention Required|Verify you are human", page.title(), re.I):
                raise RuntimeError("site_interstitial")
            for sel in ("#onetrust-reject-all-handler", ".onetrust-close-btn-handler"):
                consent = visible(page.locator(sel))
                if consent:
                    consent.click(timeout=3500)
                    break
            status["stage"] = "select_server"
            if fixed_server:
                link=page.locator("a[href$='server_id="+fixed_server+"']:visible").first
                link.wait_for(state="visible",timeout=60000)
                target=next((x for x in rows.values() if x.get("id")==fixed_server),None)
                if not target:
                    raise RuntimeError("fixed_public_node_metadata_missing")
                status["selected"] = target
            else:
                change = page.get_by_text("Change Server", exact=True).first
                try:
                    change.wait_for(state="visible", timeout=22000)
                    change.click(timeout=8000)
                    search = visible(page.locator("input[placeholder*='Search' i],input[type=search]"))
                    if search and previous.get("sponsor"):
                        search.fill(previous["sponsor"], timeout=7000)
                    # Give the website's own ordinary selector a chance to populate.
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        when = [previous] if previous.get("id") else list(rows.values())[:45]
                        for d in when:
                            if not d.get("sponsor"):
                                continue
                            loc = page.locator(f"[data-server-id='{d['id']}'],li[data-id='{d['id']}']")
                            option = visible(loc) or visible(page.get_by_text(d["sponsor"], exact=True))
                            if not option:
                                continue
                            option.click(timeout=3200)
                            status["selected"] = d
                            break
                        if status["selected"]:
                            break
                        page.wait_for_timeout(250)
                    if not status["selected"]:
                        page.keyboard.press("Escape")
                        close = visible(page.locator(".server-select .close, .js-close-server-select"))
                        if close:
                            close.click(timeout=4000)
                except PWTimeout:
                    pass
            status["offered_servers"] = len(rows)
            status["stage"] = "select_connection_mode"
            toggle = page.get_by_test_id("test-mode-toggle").first
            button = toggle.get_by_role("button",name=re.compile(r"^"+mode+r"\b",re.I)).first
            button.wait_for(state="visible", timeout=22000)
            button.click(timeout=8000)
            from playwright.sync_api import expect
            expect(button).to_have_attribute("aria-pressed", "true", timeout=7000)
            go = page.get_by_role("button",name=re.compile(
                r"^start speed test - connection type "+mode+r"(?: single-server)?$",re.I)).first
            go.get_by_text("GO",exact=True).wait_for(state="visible",timeout=24000)
            status["mode_readback"] = "pressed_connection_and_go_aria"
            status["stage"] = "public_speedtest_running"
            start = time.monotonic()
            go.click(timeout=10000)
            deadline = start + 150
            while not final_site and time.monotonic() < deadline:
                page.wait_for_timeout(300)
            if not final_site:
                raise RuntimeError("site_did_not_save_result")
            status["stage"] = "read_final_site_result"
            id_link = page.locator('a[href*="/result/"]').filter(
                has_text=re.compile("^"+final_site["result_id"]+"$")).first
            id_link.wait_for(state="visible",timeout=16000)
            if final_site["site_result_mode"] not in (None, mode):
                raise RuntimeError("site_result_connection_mode_mismatch")
            if final_site["upload_mbps"] <= 0:
                raise RuntimeError("final_upload_missing")
            status.update(status="SITE_RESULT", elapsed_s=round(time.monotonic()-start,3), **final_site)
            chromium.close()
    except PWTimeout:
        status.update(status="BROWSER_TIMEOUT", reason=status["stage"])
    except Exception as exc:
        code = re.search(r"(?:net::)?ERR_[A-Z0-9_]+", str(exc))
        desc = (code.group(0) if code else str(exc) if type(exc) is RuntimeError and
                re.fullmatch(r"[a-z_]+",str(exc)) else type(exc).__name__)
        status.update(status="PUBLIC_SITE_BLOCKED_OR_INCOMPLETE", reason=desc)
    if os.environ.get("WBD_H3087_TRACE"):
        from collections import Counter
        for stream in browser_ws:
            counts=Counter(stream.pop("sent_sizes"))
            sent=stream.pop("sent_ms")
            stream.update(sent_sizes_histogram=dict(counts.most_common(20)),data_frames=sum(counts.values()),
                          sum_data_bytes=sum(size*count for size,count in counts.items()), events_epoch_ms=sent)
        status["browser_ws_data"]=[s for s in browser_ws if s["data_frames"]>0]
        status["observed_browser_ws_total"]=len(browser_ws)
    write_json(dirpath / f"{mode}-site.json", status)
    print("H3086_SITE " + json.dumps(status,ensure_ascii=True), flush=True)


def peer_egress_probe():
    row = {"stage":"dns"}
    try:
        ip = socket.getaddrinfo("www.speedtest.net",443,socket.AF_INET,socket.SOCK_STREAM)[0][4][0]
        if not ipaddress.ip_address(ip).is_global:
            raise ValueError("public IPv4 required")
        row["stage"] = "tcp"
        with socket.create_connection((ip,443),timeout=6) as plain:
            row["stage"] = "tls"
            with ssl.create_default_context().wrap_socket(plain,server_hostname="www.speedtest.net") as conn:
                row["stage"] = "http"
                conn.sendall(b"HEAD / HTTP/1.1\r\nHost: www.speedtest.net\r\nConnection: close\r\n\r\n")
                m = re.match(rb"HTTP/\d\.\d (\d{3})",conn.recv(1024))
                row["http_status"] = int(m[1]) if m else None
    except (OSError,ValueError) as exc:
        row["reason"] = type(exc).__name__
    return row


def ready(log, process, marker):
    for _ in range(80):
        if marker in log.read_text(encoding="utf-8",errors="replace"):
            return
        if process.poll() is not None:
            break
        time.sleep(.15)
    raise RuntimeError("owned_speedtest_relay_start_failed")


def measure(out, wsl_base, server_cmd, unix, address, shape, *, client_cmd=None, taps=None):
    group = os.environ["WBD_H3086_SPEEDTEST_GROUP"]
    assert group in ("1","2","3") and os.environ["GITHUB_ACTIONS"] == "true"
    assert os.environ["WBD_OUTER_STRESS"] == "ge20" and os.environ["WBD_WL_PUBLIC_MODE"] == "fixed"
    d = out / "h3086-speedtest"
    d.mkdir(exist_ok=False)
    script = Path(__file__).resolve()
    guest_script = unix(script)
    order = ("multi","single") if group == "2" else ("single","multi")
    prior = {}
    host_exit = os.environ.get("WBD_H3086_BOUND_IF","")
    local_wsl_ipv4 = os.environ.get("WBD_OUTER_HOST4","")
    client_cmd = client_cmd or (lambda *a:list(a))
    tracing = os.environ.get("WBD_H3087_TRACE")=="1"
    if tracing:
        from m0_h3087_headtrace import witnesses
        taps = taps or [("real_linux_peer_wan",server_cmd,"wan0","ip and tcp and ((host 10.248.82.2 and port 443) or port 46053)")]
    record_platform = sys.platform
    record = {"group":group, "endpoint":"public Ookla speedtest.net",
              "peer_egress":("windows_bound_physical_socket_after_linux_peer" if host_exit else "wsl_nat"),
              "mode":"Normal Fixed6", "metric":"final site upload", "rows":[]}
    for index, mode in enumerate(order):
        allowed = d / f"{mode}-allow.json"
        write_json(allowed, [prior["host"]] if prior.get("host") else [])
        relay_log = d / f"{mode}-peer-counts.jsonl"
        relay_log.touch()
        row_status = d / f"{mode}-site.json"
        px = f"/tmp/h3086-{os.environ['GITHUB_RUN_ID']}-{group}-{index}.sock"
        gateway_log, bridge_log = d / f"{mode}-gateway.txt", d / f"{mode}-bridge.txt"
        headers = []
        try:
            with gateway_log.open("w") as gf, bridge_log.open("w") as bf:
                procs = []
                try:
                    if host_exit:
                        owngw=[sys.executable,"-u",str(script),"host-gateway",local_wsl_ipv4,str(allowed),str(relay_log),
                               host_exit,os.environ["WBD_H3086_BOUND_SOURCE"],os.environ["WBD_H3086_BOUND_DNS"],"10.248.82.2"]
                        bridge_args=["host-bridge",local_wsl_ipv4,address]
                    else:
                        owngw=[*wsl_base,"python3","-u",guest_script,"gateway",px,unix(allowed),unix(relay_log)]
                        bridge_args=["bridge",px,address]
                    gw = subprocess.Popen(owngw,stdin=subprocess.PIPE,stdout=gf,stderr=subprocess.STDOUT)
                    procs.append(gw)
                    ready(gateway_log,gw,"H3086_GATEWAY_READY")
                    br = subprocess.Popen(server_cmd("python3","-u",guest_script,*bridge_args),
                                          stdin=subprocess.PIPE,stdout=bf,stderr=subprocess.STDOUT)
                    procs.append(br)
                    ready(bridge_log,br,"H3086_BRIDGE_READY")
                    watch = witnesses(d,mode,taps,unix) if tracing else contextlib.nullcontext(headers)
                    with watch as headers, shape() as impairment:
                        if index == 0 and not host_exit:
                            try:
                                direct = subprocess.check_output([*wsl_base,"python3","-u",guest_script,"egress"],
                                                                 timeout=17,text=True)
                                write_json(d/"peer-egress.json",json.loads(direct))
                            except (subprocess.SubprocessError,ValueError):
                                write_json(d/"peer-egress.json",{"stage":"PEER_EGRESS_PROBE_TIMEOUT"})
                            probe = subprocess.run(client_cmd("curl.exe" if os.name=="nt" else "curl",
                                 "-sS","-I","-o",os.devnull,"--proxy",f"http://{address}:{PORT}",
                                 "--connect-timeout","14","--max-time","21",
                                 "--write-out","proxy=%{http_connect} http=%{http_code} ssl=%{ssl_verify_result}",
                                 HOME),text=True,capture_output=True,timeout=26,check=False)
                            receipt = re.search(r"proxy=d{3} http=d{3} ssl=d+",probe.stdout)
                            write_json(d/"proxy-head.json",{"exit":probe.returncode,
                                       "status":receipt.group(0) if receipt else "NOT_OBSERVED"})
                        try:
                            subprocess.run(client_cmd(sys.executable,"-u",str(script),"browser",address,mode,str(d),
                                            json.dumps(prior,ensure_ascii=True)),
                                           timeout=280,check=True)
                        except (subprocess.TimeoutExpired,subprocess.CalledProcessError):
                            if not row_status.exists():
                                write_json(row_status,{"status":"BROWSER_SUBPROCESS_FAILED","requested_mode":mode})
                        # Browsers close naturally at the end of the one start in this arm.
                        time.sleep(1)
                finally:
                    for p in reversed(procs):
                        if p.stdin:
                            p.stdin.close()
                        try:
                            p.wait(timeout=6)
                        except subprocess.TimeoutExpired:
                            p.terminate()
                            try:
                                p.wait(timeout=4)
                            except subprocess.TimeoutExpired:
                                p.kill()
                                p.wait(timeout=4)
                    if not host_exit:
                        subprocess.run([*wsl_base,"rm","-f","--",px],timeout=7,check=False)
        except RuntimeError:
            write_json(row_status,{"status":"TEST_RELAY_NOT_READY","requested_mode":mode})
            impairment = None
        row = json.loads(row_status.read_text(encoding="utf-8"))
        row["impairment"] = impairment
        if tracing:
            row["header_witnesses"] = headers
        peers, page_gateway, fail_phases = {}, [], {}
        for line in relay_log.read_text(encoding="utf-8").splitlines():
            c = json.loads(line)
            if c["host"] in ("www.speedtest.net","speedtest.net"):
                page_gateway.append(c)
                continue
            if c["status"] != "CONNECTED":
                key = c["phase"]
                fail_phases[key] = fail_phases.get(key,0)+1
                continue
            a = peers.setdefault(c["host"],[0,0,0,0,0])
            a[0] += c["browser_to_peer_bytes"]
            a[1] += c["peer_to_browser_bytes"]
            a[2] += 1
            a[3] += int(c["browser_to_peer_bytes"]>=65536)
            a[4] += int(c["peer_to_browser_bytes"]>=65536)
        row["test_peers"] = [{"host":h,"upload_bytes":s[0],"download_bytes":s[1],"transport_connections":s[2],
                              "upload_data_sockets_64k":s[3],"download_data_sockets_64k":s[4]}
                             for h,s in sorted(peers.items(),key=lambda x:x[1][0],reverse=True)
                             if (s[0] >= 65536 or s[1] >= 65536) and (h in json.loads(allowed.read_text(encoding="utf-8"))
                                                  or within(h,("ooklaserver.org","ooklaserver.net")))]
        row["homepage_gateway"] = page_gateway
        row["gateway_other_failures"] = fail_phases
        if index == 0 and (d/"proxy-head.json").is_file():
            row["homepage_proxy_head"] = json.loads((d/"proxy-head.json").read_text())
            row["peer_egress_before_browser"] = json.loads((d/"peer-egress.json").read_text())
        if row["status"] == "SITE_RESULT" and not (row["test_peers"] and row["test_peers"][0]["upload_data_sockets_64k"] and impairment and
                all(v["drops"] > 0 for v in impairment["observed"].values())):
            row["status"] = "UNVERIFIED_DATA_PATH"
        if row.get("selected") and row["test_peers"] and row["selected"]["host"] == row["test_peers"][0]["host"]:
            prior = row["selected"]
        record["rows"].append(row)
        write_json(d/"summary.json",record)
    a,b = record["rows"]
    record["same_primary_test_peer"] = bool(a["test_peers"] and b["test_peers"] and
        a["test_peers"][0]["host"] == b["test_peers"][0]["host"])
    record["status"] = ("COMPLETE_PAIRED" if all(r["status"]=="SITE_RESULT" for r in record["rows"])
                         and record["same_primary_test_peer"] else "PARTIAL_OR_NOT_MATCHED")
    write_json(d/"summary.json",record)
    # The original wrapper classifies transport completion; the workflow's
    # distinct typed receipt still gates actual official paired Speedtest data.
    return {**record, "status":"MEASURED"} if record["status"] == "COMPLETE_PAIRED" else record


if __name__ == "__main__":
    action, *args = sys.argv[1:]
    if action == "egress":
        print(json.dumps(peer_egress_probe()),flush=True)
    elif action == "gateway":
        asyncio.run(gateway(args[0],Path(args[1]),Path(args[2])))
    elif action == "host-gateway":
        host,policy,log,ifindex,source,servers,peer = args
        assert sys.platform == "win32" and os.environ["GITHUB_ACTIONS"] == "true"
        asyncio.run(gateway(host,Path(policy),Path(log),
                    exit_options=(int(ifindex),source,servers.split(","),peer)))
    elif action == "bridge":
        asyncio.run(private_bridge(*args))
    elif action == "host-bridge":
        asyncio.run(private_bridge(*args,host_exit=True))
    elif action == "browser":
        browser(args[0],args[1],Path(args[2]),args[3])
    else:
        raise ValueError(action)
