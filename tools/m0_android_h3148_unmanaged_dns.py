"""Owned API36 DNS forwarding acceptance: real NAT, stock gateway, explicit authority.
No field network, arbitrary Internet name or user account is used.
"""
from contextlib import ExitStack, contextmanager
import hashlib, json, os, re, tempfile, zipfile
from pathlib import Path
import m0_android_root_fixture as f
import m0_android_h3096_tether_data as t
from m0_android_h3095_tether_check import probe
from m0_android_root_managed_dns_check import ManagedZone, LOCAL_DNS, PHYSICAL_NS, EXCLUDED_PACKAGE
# Reuse the exact stock dns_tether lifecycle only; do not run the old IPv6
# cold transport or auxiliary-metadata observations.
os.environ.setdefault("WBD_ANDROID_FIXTURE_VERSION","3125")
from m0_android_h3117_stock_tether_dns import stock_dns

PRODUCT=os.environ["PRODUCT"]
VERSION=os.environ["H3148_APK_VERSION"]
POLICY=os.environ.get("H3148_POLICY","tunnel")
assert POLICY in ("tunnel","physical","cn")
APK=Path("candidate")/("WBD-Root-0."+VERSION+"-amd64.apk")
LINUX=Path("linux-peer").resolve()
PACKAGE="org.wbdnext.rootclient.h3125rxaux"
assert re.fullmatch(r"[0-9a-f]{40}",PRODUCT)

def payload(work):
    m=json.loads(Path("candidate/source.json").read_text())
    assert m["source_sha"]==PRODUCT and m["go_arch"]=="amd64"
    with zipfile.ZipFile(APK) as z:
        assert z.read("assets/native-amd64/SOURCE").decode().strip()==PRODUCT
        for name, entry in (("wbd-v4-client","wbd-v4-client-amd64"),("libwbd_engine.so","libwbd_engine-amd64.so")):
            b=z.read("assets/native-amd64/"+entry)
            assert hashlib.sha256(b).hexdigest()==m["sha256"][name]
            (work/name).write_bytes(b)

@contextmanager
def counters(down,up):
    # Counter-only rules at the actual query/response stages, no verdict.
    rows=[
      ("guest","raw","PREROUTING","in",["-i",down,"-d",LOCAL_DNS,"--dport","53"]),
      ("guest","mangle","PREROUTING","end",["-i",down,"-d",LOCAL_DNS,"--dport","53"]),
      ("guest","mangle","PREROUTING","marked",["-i",down,"-d",LOCAL_DNS,"--dport","53","-m","mark","--mark","0x4000000/0x4000000"]),
      ("guest","mangle","INPUT","local",["-i",down,"-d",LOCAL_DNS,"--dport","53"]),
      ("guest","mangle","FORWARD","forward",["-i",down,"-d",LOCAL_DNS,"--dport","53"]),
      ("guest","mangle","POSTROUTING","physical",["-o",up,"-d",LOCAL_DNS,"--dport","53"]),
      ("peer","mangle","INPUT","authority",["-d",LOCAL_DNS,"--dport","53"]),
      ("peer","mangle","OUTPUT","reply",["-s",LOCAL_DNS,"--sport","53"]),
      ("guest","raw","PREROUTING","return",["-i",up,"-s",LOCAL_DNS,"--sport","53"]),
      ("guest","mangle","FORWARD","return_forward",["-i",up,"-o",down,"-s",LOCAL_DNS,"--sport","53"]),
      ("guest","mangle","INPUT","return_local",["-i",up,"-s",LOCAL_DNS,"--sport","53"]),
    ]
    def r(where,*args):
        if where=="guest":return f.guest("iptables","-w","2",*args)
        return f.ns(PHYSICAL_NS,"iptables","-w","2",*args)
    installed=[]
    with ExitStack() as undo:
        for where,table,chain,label,selector in rows:
            for proto in ("udp","tcp"):
                name="h3148-"+label+"-"+proto
                a=["-p",proto,"-m",proto,*selector,"-m","comment","--comment",name]
                # End counters observe after WBD/vendor classification.
                r(where,"-t",table,"-A" if label in ("end","marked") else "-I",chain,*a)
                installed.append((where,table,chain,label,proto,name))
                undo.callback(r,where,"-t",table,"-D",chain,*a)
        def snap():
            out={}
            for where,table,chain,label,proto,name in installed:
                line,=[x for x in r(where,"-t",table,"-vxnL",chain).splitlines() if name in x]
                out[label+"_"+proto]=int(line.split()[0])
            return out
        yield snap

@contextmanager
def stock_collision(down):
    # Explicit compatibility model only on the disposable fixture: the
    # same reserved skb bit is already present on ordinary downstream DNS.
    # The experiment neither claims an OEM observed this bit nor changes
    # the actual resolver, packet contents, or phone security policy.
    with ExitStack() as undo:
        for proto in ("udp","tcp"):
            a=("-i",down,"-d",LOCAL_DNS,"-p",proto,"--dport","53",
               "-m","comment","--comment","h3148-owned-stock-mark",
               "-j","MARK","--set-xmark","0x4000000/0x4000000")
            f.guest("iptables","-w","2","-t","mangle","-I","PREROUTING","1",*a)
            undo.callback(f.guest,"iptables","-w","2","-t","mangle","-D","PREROUTING",*a)
        yield

def query(ns,server,domain,rr,proto,expected):
    opts=["dig","-4","@"+server,"+noall","+comments","+answer","+time=3","+tries=1",
          "+tcp" if proto=="tcp" else "+notcp",domain,rr]
    proc=f.call(["sudo","-n","ip","netns","exec",ns,*opts],check=False,timeout=8)
    output=proc.stdout+"\n"+proc.stderr
    status=re.search(r"\bstatus:\s+([A-Z]+)",output)
    lines=[l.split()[-1] for l in proc.stdout.splitlines() if l and not l.startswith(";")]
    return {"pass":proc.returncode==0 and bool(status) and status[1]=="NOERROR" and lines==([expected] if expected else []),
        "status":status[1] if status else "NO_RESPONSE","answers":lines,"return_code":proc.returncode}

def snapshot():
    return {"rules":f.guest("ip","-4","rule","show").splitlines(),
        "rpf":{x:f.guest("cat","/proc/sys/net/ipv4/conf/"+x+"/rp_filter") for x in ("all",)}}

def cases(report,phase,client,zone,read,managed=False):
    vals={}
    for server,role,domain in ((t.APPD,"gateway","h3148-"+phase+".uidpair.m0.test."),
         (f.SERVER4,"direct_advertised","h3148-"+phase+"-direct.uidpair.m0.test."),
         (LOCAL_DNS,"explicit_other","global."+zone.excluded_nonce+".m0.test.")):
        for proto in ("udp","tcp"):
            for rr in ("A","AAAA"):
                expected=(("192.0.2.41" if zone.policy=="physical" else "192.0.2.42") if rr=="A" else None) if managed else (
                    ("192.0.2.41" if rr=="A" else None) if role=="explicit_other"
                    else ("198.18.0.53" if rr=="A" else "2001:db8:79::53"))
                # Managed authority is intentionally nonrecursive and only
                # serves owned nonce domains, including gateway/explicit DNS.
                name="global."+zone.selected_nonce+".m0.test." if managed else domain
                a=read()
                res=query(client,server,name,rr,proto,expected)
                b=read()
                res["path"]={k:b[k]-a[k] for k in a}
                vals[role+"_"+proto+"_"+rr]=res
    report[phase]=vals
    print("H3148_DNS_PHASE",phase,json.dumps(vals,separators=(",",":")),flush=True)
    return all(v["pass"] for v in vals.values())

def main(report):
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted"
    assert os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
    assert f.run("git","rev-parse","HEAD").strip()==os.environ["GITHUB_SHA"]
    with tempfile.TemporaryDirectory(prefix="wbd-owned-h3148-") as td:
        work=Path(td);payload(work)
        private=work/"keys";private.mkdir(mode=0o700);t.keys(private)
        with t.managed_wire(),t.own_advertised_dns(work,dual_answers=True,advertise_v4=False) as (dhcp,auth),f.emulator(work,"wifi",True,api=36):
            assert f.build_identity(api=36)["ro.build.version.sdk"]=="36"
            assert "Success" in f.adb("install","-r",APK,timeout=65)
            f.guest("wm","dismiss-keyguard")
            with t.using_fixture_adbd() as enforcing,ExitStack() as live:
                assert enforcing=="Enforcing"
                f.guest("settings","put","global","private_dns_mode","off")
                link=f.witness_links({},dhcp,require_ipv6=True,medium="wifi")
                up=link["guest_iface"]
                left,right=work/"left",work/"right";left.mkdir();right.mkdir()
                net=t.android_network(work,left,up,"wifi")
                exc=t.android_network(work,right,up,"wifi",EXCLUDED_PACKAGE)
                uid=f.guest("stat","-c","%u","/data/user/0/"+PACKAGE)
                assert uid.isdecimal() and len({uid,net["uid"],exc["uid"]})==3
                exclusions=",".join(map(str,sorted((int(uid),int(exc["uid"])))))
                appdir="/data/user/0/"+PACKAGE+"/files"
                f.guest("mkdir","-p",appdir);f.guest("chown",uid+":"+uid,appdir)
                snapfile=appdir+"/wbd-tether-"+"76"*16+".state"
                guest="/data/local/tmp/h3148-owned"
                f.guest("mkdir","-m","700",guest);live.callback(f.guest,"rm","-rf",guest)
                for name in ("wbd-v4-client","libwbd_engine.so","route-key.hex","cert.pem","password"):
                    f.adb("push",work/name if (work/name).is_file() else private/name,guest+"/"+name,timeout=35)
                    f.guest("chmod","700" if name=="wbd-v4-client" else "600",guest+"/"+name)
                f.adb("push",Path(os.environ["RUNNER_TEMP"])/"h3096-android-wire",guest+"/testwire",timeout=30)
                f.guest("chmod","700",guest+"/testwire")
                t.install_typed_roster_probe(guest)
                f.ns(f.SERVER,"ip","-6","addr","add",t.OUTER6+"/64","dev","wan0","nodad")
                zone=ManagedZone(work,POLICY)
                zone.prepare(private,guest)
                with t.downstream_guest(guest,work) as (down,index,clients), t.physical_forward(down,up,True),stock_dns(down,net),zone.authorities(),counters(down,up) as read:
                    client,local6=t.add_client(clients,0,require_v6=False)
                    direct6=local6 and t.ping(client,t.OUTER6,required=None)
                    report["ipv6_positive_baseline"]=bool(direct6)
                    report["stage"]="BASELINE"
                    assert cases(report,"before",client,zone,read),"baseline did not qualify"
                    report["before_state"]=snapshot()
                    if os.environ.get("H3148_MARK_TEST")=="1":
                        with stock_collision(down):
                            assert cases(report,"marked_before",client,zone,read),"owned marked baseline failed without WBD"
                    t.typed_roster(guest,down,"Wi-Fi",True)
                    t.snap(snapfile,uid,down,index,False,16,2)
                    with t.carrier_reset(4),ExitStack() as conn:
                        sl=work/"server.log"
                        srv=t.start(conn,["sudo","-n","ip","netns","exec",f.SERVER,"env","LD_LIBRARY_PATH="+str(LINUX),str(LINUX/"wbd-v4-server"),
                            "--raw-interface","wan0","--local-ip",f.SERVER4,"--local-port",str(t.PORT),"--tun-name",t.SERVER_TUN,
                            "--tun-ipv4",t.TARGET+"/24","--lease-pool","10.66.0.128/25","--route-key-hex-file",str(private/"route-key.hex"),
                            "--users-file",str(private/"users.json"),"--tls-cert",str(private/"cert.pem"),"--tls-key",str(private/"key.pem"),
                            "--server-name",t.TLS_NAME,"--mode","shared"],sl)
                        t.ready(srv,sl,"V4_PUBLIC_MIXED_MULTI_SERVER_READY")
                        with t.owner(work,guest,net,zone,snapfile,44915,exclusions,False,False,fixed6=False,test_roster=True) as log:
                            report["stage"]="UNMANAGED"
                            f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in log.read_text(),12,"missing opt-out receipt")
                            report["active_state"]=snapshot()
                            if os.environ.get("H3148_EXPECT_MARK_FAILURE")!="1":
                                assert not any(x.startswith("8393:") for x in report["active_state"]["rules"]), "global marked-input rule present without sharing"
                            unmanaged=cases(report,"unmanaged",client,zone,read)
                            if os.environ.get("H3148_MARK_TEST")=="1":
                                with stock_collision(down):
                                    marked=cases(report,"marked_unmanaged",client,zone,read)
                                if os.environ.get("H3148_EXPECT_MARK_FAILURE")=="1":
                                    assert not marked,"baseline did not reproduce the suspected mark-only route"
                                    for key,x in report["marked_unmanaged"].items():
                                        if not key.startswith("explicit_other"):
                                            assert x["pass"],(key,x)
                                            continue
                                        proto=key.split("_")[2];v=x["path"]
                                        assert not x["pass"] and v["marked_"+proto]>0 and v["local_"+proto]>0 and v["forward_"+proto]==0 and v["authority_"+proto]==0,(key,x)
                                    report["marked_collision"]="REPRODUCED_UNMANAGED_LOCAL_STEER_NO_FORWARD"
                                else:
                                    assert marked,"scoped compatibility candidate did not preserve the marked ordinary downstream path"
                                    for key,x in report["marked_unmanaged"].items():
                                        if key.startswith("explicit_other"):
                                            proto=key.split("_")[2];v=x["path"]
                                            assert v["marked_"+proto]>0 and v["local_"+proto]==0 and v["forward_"+proto]>0 and v["authority_"+proto]>0,(key,x)
                                    report["marked_collision"]="FIXED_EXACT_PHYSICAL_FORWARD_AND_REPLY"
                            if direct6:assert t.ping(client,t.OUTER6)
                            # Real ordinary App DNS remains managed (IPv4 answer and
                            # AAAA empty; UDP and TCP); no downstream rule changes.
                            probe(net,"global",zone.selected_nonce,"192.0.2.41" if POLICY=="physical" else t.OK_DNS,explicit=True)
                            if POLICY=="cn":probe(net,"cn",zone.selected_nonce,"192.0.2.41",explicit=True)
                            report["phone_dns"]="PASS"
                            report["stage"]="MANAGED"
                            t.snap(snapfile,uid,down,index,True,16,2);t.scope_ready(log)
                            managed=cases(report,"managed",client,zone,read,managed=True)
                            if os.environ.get("H3148_EXPECT_MARK_FAILURE")!="1":
                                rows=[x for x in snapshot()["rules"] if x.startswith("8393:")]
                                assert len(rows)==2 and all(("iif "+down+" ") in x for x in rows),rows
                            if POLICY=="cn":
                                for proto in ("udp","tcp"):
                                    cn=query(client,LOCAL_DNS,"cn."+zone.selected_nonce+".m0.test.","A",proto,"192.0.2.41")
                                    assert cn["pass"],cn
                            if direct6:assert not t.ping(client,t.OUTER6,required=False)
                            report["stage"]="RELEASE"
                            off=len(log.read_text())
                            t.snap(snapfile,uid,down,index,False,16,2)
                            f.wait_for(lambda:"V4_PUBLIC_ANDROID_TETHER_AUTO_OFF" in log.read_text()[off:],15,"missing release")
                            released=cases(report,"released",client,zone,read)
                            if os.environ.get("H3148_EXPECT_MARK_FAILURE")!="1":
                                assert not any(x.startswith("8393:") for x in snapshot()["rules"]), "sharing DNS input rule survived release"
                                if os.environ.get("H3148_MARK_TEST")=="1":
                                    with stock_collision(down):
                                        assert cases(report,"marked_released",client,zone,read),"marked ordinary DNS failed after live release"
                            if direct6:assert t.ping(client,t.OUTER6)
                    report["stage"]="STOP"
                    stopped=cases(report,"stopped",client,zone,read)
                    if os.environ.get("H3148_MARK_TEST")=="1":
                        with stock_collision(down):
                            assert cases(report,"marked_stopped",client,zone,read),"marked downstream after Stop failed"
                    if direct6:assert t.ping(client,t.OUTER6)
                    report["stop_state"]=snapshot()
                    assert not any(re.match(r"^(836[0-9]|837[0-5]|838[2-9]|839[0-6]):",x) for x in report["stop_state"]["rules"])
                    report["checks"]={"unmanaged":unmanaged,"managed":managed,"released":released,"stopped":stopped}
                    assert all(report["checks"].values()),report["checks"]
    report.update(status="PASS",stage="COMPLETE")

if __name__=="__main__":
    report={"status":"FAIL","product":PRODUCT,"android_api":36,"physical_hardware":False,"policy":POLICY}
    try: main(report)
    except Exception as e:
        report["error"]=repr(e)[-1200:];raise
    finally:
        print("H3148_WITNESS",json.dumps(report,separators=(",",":")),flush=True)
        Path("h3148-dns-result.json").write_text(json.dumps(report,indent=2)+"\n")
