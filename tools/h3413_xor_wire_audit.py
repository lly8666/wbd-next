#!/usr/bin/env python3
"""H3413: actual isolated-router capture of cold TLS and steady WBD records.

Only aggregate output. Captured bytes, test secrets, and record digests remain
ephemeral. Structural protocol audit, not a TLS equivalence or DPI assertion.
"""
from collections import Counter, defaultdict
from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import secrets
import signal
import struct
import subprocess
import sys
import tempfile
import time

import h3412_xor_real_perf as p
from m0_outer_business import exchange
from m0_outer_wire import syn_mss
from m0_plan028_tls_wire_audit import audit_streams

h=p.h
SOURCE="9aec5f7ddf6bfac02e4e54e5a82affeb94490b58"
O=Path(os.environ.get("H3413_OUT","h3413-evidence")).resolve()
ROOT=Path("linux-plan029-public-bundle").resolve()
CLIENT,SERVER="10.248.81.2","10.248.82.2"
ORIGIN="198.18.77.2"
OUTER=1460
MODES=("normal","fec-fixed","fec-auto")
CIPHERS={"A":"chacha20-poly1305","B":"xor-obfs"}


def save(path, value):
    path.write_text(json.dumps(value,indent=2)+"\n")


def checksum(data):
    if len(data)&1:
        data+=b"\0"
    n=sum(struct.unpack("!%dH"%(len(data)//2),data))
    while n>>16:
        n=(n&65535)+(n>>16)
    return n==65535


def decode(raw):
    assert len(raw)>=24,"missing raw pcap"
    endian={b"\xd4\xc3\xb2\xa1":"<",b"\xa1\xb2\xc3\xd4":">"}[raw[:4]]
    assert struct.unpack_from(endian+"I",raw,20)[0]==1,"expected Ethernet"
    pos=24;out=[]
    while pos<len(raw):
        sec,usec,cap,whole=struct.unpack_from(endian+"IIII",raw,pos)
        pos+=16
        assert cap==whole and pos+cap<=len(raw),"truncated capture"
        eth=raw[pos:pos+cap];pos+=cap
        if eth[12:14]!=b"\x08\x00":
            continue
        ip=eth[14:]
        assert len(ip)>=20 and ip[0]>>4==4
        ihl=(ip[0]&15)*4; total=int.from_bytes(ip[2:4],"big")
        assert 20<=ihl<=total<=len(ip)
        if ip[9]!=6:
            continue
        src=".".join(str(x) for x in ip[12:16])
        dst=".".join(str(x) for x in ip[16:20])
        if (src,dst) not in ((CLIENT,SERVER),(SERVER,CLIENT)):
            continue
        frag=int.from_bytes(ip[6:8],"big")
        # Capture rare fragmented frames without inventing a TCP header.
        if frag&0x3fff:
            out.append(dict(side="client" if src==CLIENT else "server",fragment=True,
                            total=total,ip_header=ihl,ttl=ip[8],df=bool(frag&0x4000),
                            ip_checksum_ok=checksum(ip[:ihl])))
            continue
        tcp=ip[ihl:total];assert len(tcp)>=20
        sp,dp,seq,ack=struct.unpack_from("!HHII",tcp)
        if 443 not in (sp,dp):
            continue
        assert (src==CLIENT and dp==443) or (src==SERVER and sp==443)
        th=(tcp[12]>>4)*4
        assert 20<=th<=len(tcp)
        pseudo=ip[12:20]+b"\0\x06"+struct.pack("!H",len(tcp))
        out.append(dict(side="client" if src==CLIENT else "server",fragment=False,
                        sec=sec,usec=usec,src=src,dst=dst,sp=sp,dp=dp,seq=seq,ack=ack,
                        flags=tcp[13],win=int.from_bytes(tcp[14:16],"big"),ip_header=ihl,tcp_header=th,
                        opts=tcp[20:th],payload=tcp[th:],total=total,ttl=ip[8],df=bool(frag&0x4000),
                        ip_checksum_ok=checksum(ip[:ihl]),tcp_checksum_ok=checksum(pseudo+tcp)))
    return out


def cold_audit(packets):
    assert packets and not any(r["fragment"] for r in packets)
    streams=[(r["sec"],r["usec"],r["src"],r["dst"],r["sp"],r["dp"],r["seq"],r["payload"])
             for r in packets if r["payload"]]
    summary=audit_streams(streams,SERVER,4)
    mss={side:sorted({syn_mss(r["opts"]) for r in packets if r["side"]==side and r["flags"]&2})
         for side in ("client","server")}
    assert mss=={"client":[1420],"server":[1420]},mss
    summary.update(observed_mss=mss,packet_count=len(packets),max_ip_bytes=max(r["total"] for r in packets))
    assert summary["max_ip_bytes"]<=OUTER
    return summary


def entropy(counts):
    n=sum(counts.values())
    return round(-sum((v/n)*math.log2(v/n) for v in counts.values()),6) if n else None


def flag_name(flag):
    names=[name for bit,name in ((1,"FIN"),(2,"SYN"),(4,"RST"),(8,"PSH"),(16,"ACK"),
                                (32,"URG"),(64,"ECE"),(128,"CWR")) if flag&bit]
    return "|".join(names) or "none"


def top(counts,n=16):
    return [[k,v] for k,v in counts.most_common(n)]


def steady_audit(packets):
    result={}
    for side in ("client","server"):
        rows=[r for r in packets if r["side"]==side]
        assert rows,side
        totals=Counter(r["total"] for r in rows)
        good=[r for r in rows if not r["fragment"]]
        data=[r for r in good if r["payload"]]
        fragments=len(rows)-len(good)
        per_record=Counter(); types=Counter(); invalid=Counter()
        body_counts=Counter(); long_body_counts=Counter()
        bytes_total=0;records_total=0;exact_one=0;composed=0
        exact_duplicates=0;conflicts=0;all_zero=0;plain_test_run=0
        seen={}
        for r in data:
            payload=r["payload"];offset=0;nrecord=0;tmp=[]
            digest=hashlib.blake2s(payload).digest()
            key=(r["sp"],r["dp"],r["seq"])
            if key in seen:
                if seen[key]==digest:
                    exact_duplicates+=1
                else:
                    conflicts+=1
            else:
                seen[key]=digest
            while offset<len(payload):
                if offset+5>len(payload):
                    invalid["short_record_header"]+=1;break
                header=payload[offset:offset+5]
                types[(header[0],int.from_bytes(header[1:3],"big"))]+=1
                if header[0]!=23 or header[1:3]!=b"\x03\x03":
                    invalid["not_application_data_header"]+=1;break
                declared=int.from_bytes(header[3:5],"big")
                if declared==0 or offset+5+declared>len(payload):
                    invalid["declared_length_overrun"]+=1;break
                body=payload[offset+5:offset+5+declared]
                tmp.append((declared+5,body))
                offset+=5+declared;nrecord+=1
            if offset!=len(payload):
                continue
            composed+=1
            if nrecord==1:
                exact_one+=1
            for length,body in tmp:
                per_record[length]+=1;records_total+=1;bytes_total+=len(body)
                body_counts.update(body)
                if len(body)>=512:
                    long_body_counts.update(body)
                all_zero+=int(bool(body) and not any(body))
                # Fixture's voice workload contains 72 literal repeated v
                # bytes; only count accidental literal exposure, keep no bytes.
                plain_test_run+=int(b"v"*32 in body)
        result[side]={
          "packets":len(rows),"data_packets":len(data),"empty_tcp_payload_packets":len(good)-len(data),
          "fragment_packets":fragments,"over_mtu_packets":sum(r["total"]>OUTER for r in rows),
          "min_outer_ip_bytes":min(totals),"max_outer_ip_bytes":max(totals),
          "distinct_outer_ip_lengths":len(totals),"top_outer_ip_lengths":top(totals),
          "ip_header_bytes_histogram":dict(Counter(r["ip_header"] for r in rows)),
          "tcp_header_bytes_histogram":dict(Counter(r["tcp_header"] for r in good)),
          "tcp_flags":dict(Counter(flag_name(r["flags"]) for r in good)),
          "tcp_data_flags":dict(Counter(flag_name(r["flags"]) for r in data)),
          "unexpected_syn_fin_rst_packets":sum(bool(r["flags"]&7) for r in good),
          "ttl_histogram":dict(Counter(r["ttl"] for r in rows)),
          "df_packets":sum(r["df"] for r in rows),
          "ipv4_checksum_mismatch":sum(not r["ip_checksum_ok"] for r in rows),
          "tcp_checksum_mismatch":sum(not r["tcp_checksum_ok"] for r in good),
          "whole_record_segments":composed,"single_whole_record_segments":exact_one,
          "record_count":records_total,"unparsed_data_segments":len(data)-composed,
          "record_parse_error_counts":dict(invalid),
          "record_header_types":{f"type={t} legacy_version=0x{v:04x}":n for (t,v),n in types.items()},
          "min_record_bytes":min(per_record) if per_record else None,
          "max_record_bytes":max(per_record) if per_record else None,
          "top_record_lengths":top(per_record),
          "same_seq_same_payload_segments":exact_duplicates,
          "same_seq_different_payload_segments":conflicts,
          "body_byte_count":bytes_total,"aggregate_body_byte_entropy_bits":entropy(body_counts),
          "aggregate_long_body_byte_entropy_bits":entropy(long_body_counts),
          "all_zero_bodies":all_zero,"fixture_literal_voice_run_observed_bodies":plain_test_run,
          "scope":"TCP payload record framing and aggregate byte statistics only; not encryption strength or traffic classifier."
        }
    return result


def capture(out,label,action,auditor):
    # Raw PCAP bytes never leave the job or enter any named artifact.
    log=out/(label+"-capture.log")
    with tempfile.TemporaryFile() as raw,log.open("w") as f:
        proc=subprocess.Popen(p.nsargs(h.R,"tcpdump","-n","-p","-U","--immediate-mode","-i","rc0",
          "-B","4096","-s","0","-w","-",f"host {CLIENT} and host {SERVER}"),
          stdout=raw,stderr=f)
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError(log.read_text()[-500:])
                if "listening on" in log.read_text():
                    break
                time.sleep(.05)
            else:
                raise TimeoutError("capture start")
            value=action()
            time.sleep(.35)
        finally:
            if proc.poll() is None:
                proc.send_signal(signal.SIGINT)
            try:
                proc.wait(8)
            except subprocess.TimeoutExpired:
                proc.kill();proc.wait()
        assert proc.returncode==0,log.read_text()
        raw.seek(0)
        packets=decode(raw.read())
        summary=auditor(packets)
        capture_text=log.read_text()
        dropped=re.search(r"(\d+) packets dropped by kernel",capture_text)
        assert dropped is not None,capture_text
        return value,{"capture_dropped_by_kernel":int(dropped.group(1)),
                      "capture_packet_count":len(packets),"raw_capture_retained":False,
                      "audit":summary}


def iperf(out,proto,direction,port):
    server=client=None
    try:
        server=h.spawn(h.T,out/f"{proto}-{direction}-server.json","iperf3","-s","-1","-J",
                       "-B",ORIGIN,"-p",port)
        h.until(server,lambda:f":{port} " in h.ns(h.T,"ss","-ltn"))
        argv=["iperf3","-c",ORIGIN,"-p",port,"-t","4","-J","-b","20M"]
        if proto=="udp":
            argv+=["-u","-l","1200"]
        if direction=="down":
            argv+=["-R"]
        client=h.spawn(h.C,out/f"{proto}-{direction}-client.json",*argv)
        assert client.wait(30)==0,p.log(client)[-500:]
        assert server.wait(15)==0,p.log(server)[-500:]
        return p.iperf_receipts(json.loads(p.log(client)),json.loads(p.log(server)),direction,proto=="udp")
    finally:
        for child in (client,server):
            if child and child.poll() is None:
                child.terminate()
                try:
                    child.wait(5)
                except subprocess.TimeoutExpired:
                    child.kill();child.wait()


def low_rate(out):
    voice=client=None
    script=Path(p.__file__).resolve()
    try:
        voice=h.spawn(h.T,out/"voice-server.log",sys.executable,script,"voice-server",ORIGIN,"46100")
        h.until(voice,lambda:"VOICE_READY" in p.log(voice))
        client=h.spawn(h.C,out/"voice-client.json",sys.executable,script,"voice-client",ORIGIN,"46100","16")
        assert client.wait(25)==0,p.log(client)[-500:]
        return json.loads(p.log(client).splitlines()[-1])
    finally:
        for child in (client,voice):
            if child and child.poll() is None:
                child.terminate()
                try:
                    child.wait(5)
                except subprocess.TimeoutExpired:
                    child.kill();child.wait()


def run_case(mode,arm):
    out=O/f"{mode}-{arm}"
    out.mkdir()
    h.O=out
    client=server=None
    row=dict(product_source=SOURCE,harness_source=os.environ["GITHUB_SHA"],mode=mode,
             cipher=CIPHERS[arm],status="INCOMPLETE")
    try:
        p.make_topology()
        h.ns(h.T,"tc","qdisc","replace","dev","app0","root","fq")
        with tempfile.TemporaryDirectory(prefix="h3413-keys-") as tmp:
            k=Path(tmp);password=secrets.token_hex(16)
            for name,value in (("password",password),("users.json",json.dumps({"bench":password})),
                             ("route-key.hex",secrets.token_hex(32))):
                f=k/name;f.write_text(value+"\n");f.chmod(0o600)
            site="h3413-packet-audit.example.test"
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
             "-keyout",str(k/"key.pem"),"-out",str(k/"cert.pem"),"-subj","/CN="+site,
             "-addext","subjectAltName=DNS:"+site)
            (k/"key.pem").chmod(0o600)
            common=["--raw-interface","wan0","--server-name",site,"--route-key-hex-file",k/"route-key.hex",
                    "--mode",mode,"--outer-mtu",str(OUTER)]
            if mode=="fec-fixed":
                common+=["--fec-profile","6"]
            env=["env","LD_LIBRARY_PATH="+str(ROOT)]
            server=h.spawn(h.S,out/"server.log",*env,ROOT/"wbd-v4-server",*common,
                "--local-ip",SERVER,"--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24",
                "--lease-pool","10.66.0.128/25","--users-file",k/"users.json",
                "--tls-cert",k/"cert.pem","--tls-key",k/"key.pem")
            h.until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server" in p.log(server))
            def cold():
                nonlocal client
                client=h.spawn(h.C,out/"client.log",*env,ROOT/"wbd-v4-client",*common,
                 "--local-ip",CLIENT,"--local-port","44100","--peer-ip",SERVER,"--peer-port","443",
                 "--tun-name","wbdc0","--username","bench","--password-file",k/"password","--auto-ip",
                 "--installation-id-file",k/"install","--tls-ca-pem",k/"cert.pem","--tls-verify-server",
                 "--record-cipher",CIPHERS[arm])
                h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in p.log(client))
                h.until(server,lambda:"V4_PUBLIC_MULTI_SESSION_READY role=server" in p.log(server))
                return {r:p.cipher_receipts(q,r,arm) for r,q in (("client",client),("server",server))}
            row["cipher_receipts"],row["cold_tls"]=capture(out,"cold",cold,cold_audit)
            tun=json.loads(h.ns(h.C,"ip","-j","-4","addr","show","dev","wbdc0"))[0]
            lease=next(q["local"] for q in tun["addr_info"] if q["family"]=="inet")
            h.ns(h.C,"ip","route","replace",ORIGIN+"/32","dev","wbdc0")
            assert "dev wbdc0" in h.ns(h.C,"ip","route","get",ORIGIN)
            def active():
                app=exchange(out,lambda *a:p.nsargs(h.T,*a),lambda *a:p.nsargs(h.C,*a),
                         str,lease,ORIGIN,"198.18.77.1",tun["mtu"])
                receipts={}
                for port,(proto,direction) in enumerate((("tcp","down"),("tcp","up"),("udp","down"),("udp","up")),5201):
                    receipts[f"{proto}-{direction}"]=iperf(out,proto,direction,str(port))
                return {"exact_app":app,"bulk":receipts}
            row["active_business"],row["steady_active"]=capture(out,"steady-active",active,steady_audit)
            time.sleep(.5)
            row["low_rate_business"],row["steady_low_rate"]=capture(out,"steady-low-rate",lambda:low_rate(out),steady_audit)
            weak_dir=out/"weak"
            weak_dir.mkdir()
            row["weak_netem"]={"one_way_delay_ms":100,"random_loss_pct_each_direction":2,
                               "seeds":p.apply_path(100,2),"qdisc_before":p.qdiscs()}
            def weak():
                receipts={}
                for port,(proto,direction) in enumerate((("tcp","down"),("tcp","up"),("udp","down"),("udp","up")),5211):
                    receipts[f"{proto}-{direction}"]=iperf(weak_dir,proto,direction,str(port))
                return receipts
            try:
                row["weak_business"],row["steady_weak"]=capture(out,"steady-weak",weak,steady_audit)
                row["weak_netem"]["qdisc_after"]=p.qdiscs()
            finally:
                p.clear_path()
            time.sleep(.5)
            row["owned_stop"]={"client":p.stop_product(client,"client",h.C,"wbdc0"),
                                "server":p.stop_product(server,"server",h.S,"wbds0")}
            row["fec_receipts"]={r:[line for line in p.log(q).splitlines() if any(
              marker in line for marker in ("V4_PUBLIC_FEC2_READBACK role=client","V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server",
                                             "V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY"))][-12:]
              for r,q in (("client",client),("server",server))}
            if mode!="normal":
                expected=mode.split("-",1)[1]
                client_re=rf"V4_PUBLIC_FEC2_READBACK role=client mode={expected} requested=[0-9]+ applied=[1-9][0-9]* profile=[0-9]+ pending=false"
                profile_re="6" if mode=="fec-fixed" else "[0-9]+"
                server_re=rf"V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode={expected} profile={profile_re} cipher={p.SOURCES[arm]} authenticated_TLS=1 original_Rust_M4=1"
                row["fec_applied"]={"client":bool(re.search(client_re,p.log(client))),
                                     "server":bool(re.search(server_re,p.log(server)))}
                assert all(row["fec_applied"].values()),row["fec_receipts"]
            anomalies=[]
            for phase in ("cold_tls","steady_active","steady_low_rate","steady_weak"):
                phase_row=row[phase]
                if phase_row["capture_dropped_by_kernel"]:
                    anomalies.append(f"{phase}:capture_dropped")
                if phase=="cold_tls":
                    continue
                for side,q in phase_row["audit"].items():
                    for field in ("fragment_packets","over_mtu_packets","unparsed_data_segments",
                                  "same_seq_different_payload_segments","all_zero_bodies","unexpected_syn_fin_rst_packets",
                                  "fixture_literal_voice_run_observed_bodies"):
                        if q[field]:
                            anomalies.append(f"{phase}:{side}:{field}={q[field]}")
                    if q["data_packets"]==0:
                        anomalies.append(f"{phase}:{side}:no_data")
            row["structural_anomalies"]=anomalies
            row["status"]="COMPLETE" if not anomalies else "OBSERVED_ANOMALIES"
    except Exception as e:
        row["error"]=repr(e)
        print("H3413_CASE_ERROR",mode,arm,repr(e),flush=True)
    finally:
        for q in (client,server):
            if q and q.poll() is None:
                try:h.stop(q)
                except Exception as e:print("H3413_STOP_ERROR",repr(e),flush=True)
        for n in reversed(h.N):
            subprocess.run(["ip","netns","del",n],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        save(out/"result.json",row)
        print("H3413_CASE "+json.dumps(row),flush=True)
    return row


def main():
    assert os.environ["GITHUB_ACTIONS"]=="true" and os.geteuid()==0
    O.mkdir(parents=True,exist_ok=True)
    manifest=json.loads((ROOT/"manifest.json").read_text())
    assert manifest["source_sha"]==SOURCE and manifest["architecture"]==platform.machine()
    assert manifest["production_release"] is True and manifest["test_probe_exports"] is False
    for name,digest in manifest["sha256"].items():
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==digest,name
    rows=[run_case(mode,arm) for mode in MODES for arm in ("A","B")]
    report={"product_source":SOURCE,"harness_source":os.environ["GITHUB_SHA"],
            "architecture":platform.machine(),"run":os.environ["GITHUB_RUN_ID"],
            "complete":sum(r["status"]=="COMPLETE" for r in rows),
            "observed_anomalies":sum(r["status"]=="OBSERVED_ANOMALIES" for r in rows),
            "cases":rows,"raw_capture_retained":False,
            "scope":"Actual kernel router IPv4 TCP443 cold TLS first flight and authenticated steady record framing. No outside network, no traffic-classifier qualification."}
    save(O/"summary.json",report)
    print("H3413_COMPLETE "+json.dumps({k:v for k,v in report.items() if k!="cases"}),flush=True)
    assert all(r["status"] in ("COMPLETE","OBSERVED_ANOMALIES") for r in rows),[r.get("error") for r in rows]


if __name__=="__main__":
    main()
