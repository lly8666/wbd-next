"""Source-locked pre-Root Java qualification on an owned stock Android 36 network."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import tempfile
import zipfile

from m0_android_root_business import instrumentation_fields
from m0_android_root_fixture import (
    CLIENT4, SERVER, SERVER4, SERVER6, adb, build_identity, emulator, guest, hosted, ns, run, wait_for, wire,
)
from m0_android_root_managed_dns_check import finish

HERE=Path(__file__).resolve().parent
JAVA=HERE.parent/"android/root-app/src"
PRODUCT_PACKAGE=JAVA/"org/wbdnext/rootclient"
TEST_PACKAGE="org.wbdnext.rootclient.coldcheck"
MAIN_CLASS="org.wbdnext.rootclient.m0_android_root_java_cold"
ULA=ip_network("fd42:b0d:79::/64")
STAGES=("ORDINARY_UID","REAL_SELECTED_WIFI_DHCP_AND_IPV6","IPV4_LITERAL","IPV6_LITERAL",
        "OWNED_HOSTNAME_A","OWNED_HOSTNAME_AAAA","EXPLICIT_BOOTSTRAP_DEFERS_HOSTNAME","IPV4_ONLY_REJECTS_AAAA","COMPLETE")
REASONS=("UNKNOWN_HOST","CONTRACT_MISMATCH","UNAVAILABLE","NETWORK_CHANGED","DNS_RESOLUTION_FAILED",
         "NO_COMPATIBLE_PEER","IPV4_SOURCE_UNAVAILABLE","IPV6_SOURCE_UNAVAILABLE","IPV6_CLAT_ONLY",
         "IPV6_DESTINATION_UNSUPPORTED")


def product_lock(source,product_tree):
    assert re.fullmatch(r"[a-f0-9]{40}",source)
    relative=JAVA.relative_to(HERE.parent).as_posix()
    pinned=product_tree.resolve(strict=True)
    assert run("git","-C",pinned,"rev-parse","HEAD").strip()==source
    assert run("git","ls-tree","HEAD","--",relative)==run("git","-C",pinned,"ls-tree",source,"--",relative)
    run("git","diff","--no-ext-diff","--quiet","HEAD","--",relative)
    assert not run("git","ls-files","--others","--",relative).strip()
    product=PRODUCT_PACKAGE/"PhysicalNetwork.java"
    service=PRODUCT_PACKAGE/"RootClientService.java"
    # Wire the test to the exact helper that shapes actual launch arguments.
    assert re.search(r"\bPhysicalNetwork\.nativeLocalSource\s*\(",service.read_text(encoding="utf-8"))
    return {f"{path.stem}_sha256":hashlib.sha256(path.read_bytes()).hexdigest() for path in (product,service)}


def build_probe(tmp):
    sdk=Path(os.environ["ANDROID_HOME"])
    bt=sdk/"build-tools/35.0.0"
    platform=sdk/"platforms/android-35/android.jar"
    classes,dex=(tmp/n for n in ("classes","dex"))
    classes.mkdir()
    dex.mkdir()
    manifest=tmp/"AndroidManifest.xml"
    manifest.write_text(f'''<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{TEST_PACKAGE}">
<uses-sdk android:minSdkVersion="28" android:targetSdkVersion="35"/>
<uses-permission android:name="android.permission.INTERNET"/>
<uses-permission android:name="android.permission.ACCESS_NETWORK_STATE"/>
<application android:label="Owned Java cold network test" android:allowBackup="false"/>
<instrumentation android:name="{MAIN_CLASS}" android:targetPackage="{TEST_PACKAGE}"/>
</manifest>''',encoding="ascii")
    pwd="android"
    run("javac","-encoding","UTF-8","--release","8","-cp",platform,"-sourcepath",JAVA,"-d",classes,
        PRODUCT_PACKAGE/"PhysicalNetwork.java",HERE/"m0_android_root_java_cold.java")
    assert (classes/"org/wbdnext/rootclient/PhysicalNetwork.class").is_file()
    # The ordinary fixture does not package the Root Service/native engine.
    assert not list(classes.rglob("RootClientService*.class")) and not list(classes.rglob("NativePayload*.class"))
    run(bt/"d8","--min-api","28","--lib",platform,"--output",dex,*sorted(classes.rglob("*.class")))
    raw,aligned,apk,key=(tmp/n for n in ("raw.apk","aligned.apk","cold-probe.apk","key.jks"))
    run(bt/"aapt2","link","-I",platform,"--manifest",manifest,"-o",raw)
    with zipfile.ZipFile(raw,"a",compression=zipfile.ZIP_DEFLATED) as archive:
        archive.write(dex/"classes.dex","classes.dex")
    run(bt/"zipalign","-f","4",raw,aligned)
    run("keytool","-genkeypair","-alias","fixture","-keystore",key,"-storetype","JKS","-storepass",pwd,
        "-keypass",pwd,"-dname","CN=Owned stock Java test","-keyalg","RSA","-keysize","2048",
        "-validity","2","-noprompt",timeout=30)
    run(bt/"apksigner","sign","--ks",key,"--ks-key-alias","fixture","--ks-pass","pass:"+pwd,
        "--key-pass","pass:"+pwd,"--out",apk,aligned)
    run(bt/"apksigner","verify",apk)
    return apk


@contextmanager
def owned_network(out,nonce):
    link,=json.loads(ns(SERVER,"ip","-j","link","show","dev","wan0"))
    assert link["ifname"]=="wan0"
    # Even when fake Wi-Fi gets IPv4/IPv6 default via our owned gateway, it
    # is a closed link: the gateway itself has no default and no uplink.
    for family in ("-4","-6"):
        assert not ns(SERVER,"ip",family,"route","show","default").strip()
    path=out/"authority-runner-only.log"
    lease=out/"dhcp-runner-only.leases"
    names={name:f"{name}.{nonce}.m0.test" for name in ("a","aaaa","v4scope","explicit","typeaaaa")}
    params=["--host-record="+names[k]+","+(SERVER4 if k=="a" else SERVER6) for k in names]
    with path.open("w",encoding="utf-8") as log:
        proc=subprocess.Popen(["sudo","-n","ip","netns","exec",SERVER,"dnsmasq",
            "--conf-file=/dev/null","--keep-in-foreground","--user=root","--group=root","--interface=wan0",
            "--bind-interfaces","--no-resolv","--no-hosts","--no-poll","--local=/m0.test/","--cache-size=0",
            "--local-ttl=0","--log-queries=extra","--log-dhcp","--log-facility=-","--dhcp-authoritative",*params,
            "--dhcp-range="+CLIENT4+","+CLIENT4+",255.255.255.0,10m","--dhcp-leasefile="+str(lease),
            "--dhcp-option=option:router,"+SERVER4,"--dhcp-option=option:dns-server,"+SERVER4,
            "--enable-ra","--dhcp-range=fd42:b0d:79::,ra-only,64,6m","--ra-param=wan0,2,120",
            "--dhcp-option=option6:dns-server"],
            stdout=log,stderr=subprocess.STDOUT)
        try:
            wait_for(lambda:proc.poll() is None and "DHCP, IP range" in path.read_text() and
                      "router advertisement" in path.read_text().lower(),8,"owned DHCP+SLAAC authority not ready")
            yield path,lease,names
        finally:
            finish(proc)


def wire_readback(path,lease,names,app):
    log=path.read_text(encoding="utf-8")
    allowed={ip_address(CLIENT4)}
    for addr in app.get("cold_java_v6_sources","").split(","):
        try:
            address=ip_address(addr)
        except ValueError:
            continue
        assert address in ULA and address!=ip_address(SERVER6)
        allowed.add(address)
    result={"real_owned_dhcp":any(CLIENT4 in row.split() for row in lease.read_text().splitlines())}
    observed={}
    for key in ("a","aaaa","v4scope","typeaaaa"):
        host=re.escape(names[key])
        kind="A" if key=="a" else "AAAA"
        def queries(t):
            return re.findall(rf"\bquery\[{t}\]\s+{host}\s+from\s+([0-9a-fA-F:.]+)(?:\s|$)",log)
        a,aaaa=queries("A"),queries("AAAA")
        answers=re.findall(rf"\bconfig\s+{host}\s+is\s+([0-9a-fA-F:.]+)(?:\s|$)",log)
        peer=ip_address(SERVER4 if key=="a" else SERVER6)
        hits=a if kind=="A" else aaaa
        exact=sum(ip_address(value)==peer for value in answers)
        observed[key]={"a_queries":len(a),"aaaa_queries":len(aaaa),"exact_config_answers":exact,
            "all_query_sources_owned":bool(a or aaaa) and all(ip_address(h) in allowed for h in a+aaaa),
            "nodata_answers":len(re.findall(rf"\bconfig\s+{host}\s+is\s+NODATA\b",log)),
            "a_nodata_answers":len(re.findall(rf"\bconfig\s+{host}\s+is\s+NODATA-IPv4\b",log))}
        if key=="v4scope":
            result["v4scope_owned_a_nodata"]=(bool(a) and observed[key]["a_nodata_answers"]>=len(a) and
                                              observed[key]["all_query_sources_owned"])
        elif key!="typeaaaa":
            result[key+"_selected_wifi_query_answer"]=(bool(hits) and exact>0 and
                                                       observed[key]["all_query_sources_owned"])
    result["no_java_explicit_bootstrap_query"]=not re.search(r"\bquery\[\w+\]\s+"+re.escape(names["explicit"]),log)
    result["no_reverse_literal_resolution"]=all(p.reverse_pointer not in log.lower()
                                                   for p in (ip_address(SERVER4),ip_address(SERVER6)))
    return result,observed


def exercise(opts):
    hosted()
    harness=os.environ["GITHUB_SHA"]
    source=opts.expected_source
    opts.out.mkdir(parents=True,exist_ok=False)
    assert not opts.receipt.exists()
    report={"schema":"M0_ANDROID_PRE_ROOT_COLD_JAVA_V1","source":source,"harness":harness,"android_api":36,"status":"FAIL",
             "native_cli_and_root_service":"NOT_RUN_BY_THIS_JOB","physical_handset":"NOT_RUN"}
    stage="EXACT_PRODUCT_CLASS_INPUTS"
    try:
        report["classes"]=product_lock(source,opts.product_tree)
        with tempfile.TemporaryDirectory() as td,wire("wifi"),ExitStack() as hold:
            stage="ORDINARY_PACKAGE_LOCAL_APK"
            apk=build_probe(Path(td))
            nonce=secrets.token_hex(8)
            stage="OWNED_WIFI_DHCP_SLAAC_DNS"
            path,lease,names=hold.enter_context(owned_network(opts.out,nonce))
            stage="OFFICIAL_STOCK_ANDROID_36_BOOT"
            hold.enter_context(emulator(opts.out,medium="wifi",classic_wifi=True,api=36))
            build_identity(api=36)
            assert guest("id","-u")=="2000" and guest("getenforce")=="Enforcing"
            stage="ORDINARY_EXACT_JAVA_PREFLIGHT"
            adb("install",apk,timeout=50)
            trace=adb("shell","am","instrument","-w","-r","-e","nonce",nonce,
                      TEST_PACKAGE+"/"+MAIN_CLASS,timeout=55)
            (opts.out/"java-app-runner-only.log").write_text(trace,encoding="utf-8")
            app=instrumentation_fields(trace)
            phase=app.get("cold_java_stage")
            fields=("owned_wifi_dhcp","v6_linkproperties_kernel","ordinary_uid","literal4","literal6","hostname4",
                    "hostname6","explicit_go_dns_unpinned","ipv4_only_aaaa")
            report["java"]={"stage":phase if phase in STAGES else "UNVERIFIED",
                **{field:app.get("cold_java_"+field) in ("true","PASS","REJECTED") for field in fields}}
            reason=app.get("cold_java_reason")
            if reason in REASONS:
                report["java"]["reason"]=reason
            compatibility=app.get("cold_java_ipv4_only_reason")
            if compatibility in ("NO_COMPATIBLE_PEER","DNS_RESOLUTION_FAILED"):
                report["java"]["ipv4_only_rejection_reason"]=compatibility
            diagnostic=app.get("cold_java_public_resolver_aaaa_after_failure","NOT_NEEDED")
            report["java"]["selected_wifi_ipv6_default_route"]=app.get("cold_java_actual_ipv6_default_route")=="true"
            report["java"]["typed_public_resolver_aaaa_diagnostic"]=(diagnostic if diagnostic in
                ("NOT_NEEDED","EXACT_AAAA","NO_EXACT_AAAA","AUTHORITY_RCODE","API_ERROR","TIMEOUT","SELECTED_NETWORK_LOST")
                else "UNVERIFIED")
            stage="OWNED_AUTHORITATIVE_WIRE_READBACK"
            report["dns"],report["dns_wire_counts"]=wire_readback(path,lease,names,app)
            assert guest("id","-u")=="2000" and guest("getenforce")=="Enforcing"
            report.update(adb_uid_before_and_after=2000,selinux="Enforcing",root_requested=False,
                          pre_root_helper_completed=report["java"]["literal4"] and report["java"]["literal6"])
            assert app.get("cold_java_result")=="PASS" and "INSTRUMENTATION_CODE: -1" in trace and phase=="COMPLETE"
            assert all(report["java"][field] for field in fields) and all(report["dns"].values())
        stage="COMPLETE"
        report["status"]="PASS"
    except (AssertionError,KeyError,RuntimeError,TimeoutError,OSError,ValueError,subprocess.TimeoutExpired) as exc:
        (opts.out/"cold-java-runner-only-failure.log").write_text(repr(exc),encoding="utf-8")
    finally:
        report["stage"]=stage
        opts.receipt.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("M0_ANDROID_PRE_ROOT_COLD_JAVA",report["status"],stage)
    return 0 if report["status"]=="PASS" else 1


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--expected-source",required=True)
    p.add_argument("--product-tree",type=Path,required=True)
    p.add_argument("--out",type=Path,required=True)
    p.add_argument("--receipt",type=Path,required=True)
    raise SystemExit(exercise(p.parse_args()))
