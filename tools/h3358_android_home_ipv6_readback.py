"""H3358 cold signed Android homepage display readback; no su, no address injection.
Run only on an already prepared isolated AVD or user-authorized test device.
Select actual Wi-Fi/cellular/Ethernet in stock UI first, then give its real interface.
The expected address set is Android ConnectivityManager's dumpsys LinkProperties,
with independent visible kernel NIC readback. A missing actual global/ULA does not
count as qualification of that class. No connection/transport reachability claim.
"""
import argparse,ipaddress,json,re,subprocess,time,xml.etree.ElementTree as ET
from pathlib import Path

def norm(raw):
    return ipaddress.ip_address(raw.split("%",1)[0].split("/",1)[0])

def addresses(text):
    out=set()
    for raw in re.findall(r"(?<![\w:])(?:[0-9a-fA-F:]+)(?:%[\w.-]+)?/\d+",text):
        try:
            ip=norm(raw)
            if ip.version==6:out.add(ip)
        except ValueError:pass
    return out

def category(ip):
    if ip.is_link_local:return "仅链路本地"
    if ip in ipaddress.IPv6Network("fc00::/7"):return "本地唯一 ULA"
    if ip in ipaddress.IPv6Network("fec0::/10"):return "站点本地"
    if ip in ipaddress.IPv6Network("2000::/3"):return "全局"
    return "其他单播"

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--serial",required=True)
    ap.add_argument("--iface",required=True)
    ap.add_argument("--transport",choices=["Wi-Fi","蜂窝","有线"],required=True)
    ap.add_argument("--out",type=Path,required=True)
    args=ap.parse_args()
    if not re.fullmatch(r"[\w.-]{1,15}",args.iface):raise SystemExit("invalid interface")
    def adb(*xs):
        return subprocess.check_output(["adb","-s",args.serial,*xs],timeout=30).decode("utf-8","replace")
    # Same network must not be changing while the three readbacks are sampled.
    def read_lp():
        dump=adb("shell","dumpsys","connectivity")
        matches=[]
        for row in dump.splitlines():
            if not re.search(r"InterfaceName:\s*"+re.escape(args.iface)+r"(?=\s|\}|,|$)",row):continue
            m=re.search(r"LinkAddresses:\s*\[([^\]]*)\]",row)
            if not m:continue
            prefix=re.search(r"Nat64Prefix:\s*([0-9a-fA-F:]+/\d+)",row)
            translated=[ipaddress.IPv6Network("64:ff9b::/96"),ipaddress.IPv6Network("64:ff9b:1::/48")]
            if prefix:translated.append(ipaddress.IPv6Network(prefix[1],strict=False))
            actual=addresses(m[1])
            matches.append(frozenset(x for x in actual if not (x.is_unspecified or x.is_loopback or x.is_multicast or any(x in p for p in translated))))
        values=set(matches)
        if len(values)!=1:raise RuntimeError("missing/ambiguous selected LinkProperties, not a valid readback")
        return set(values.pop())
    before=read_lp()
    kernel=adb("shell","ip","-6","addr","show","dev",args.iface)
    local=addresses(kernel)
    path="/sdcard/wbd-h3358-home-ui.xml"
    try:
        adb("shell","uiautomator","dump",path)
        xml=adb("exec-out","cat",path)
    finally:
        adb("shell","rm","-f",path)
    after=read_lp()
    if before!=after:raise RuntimeError("LinkProperties changed during observation; sample once when stable")
    if not before.issubset(local):raise RuntimeError("LinkProperties/NIC not consistent, no qualified sample")
    rows=[n.attrib.get("text","") for n in ET.fromstring(xml).iter("node")]
    matches=[s for s in rows if args.transport+" · "+args.iface in s and "本机 IPv6：" in s]
    if len(matches)!=1:raise RuntimeError("stock homepage is not showing requested real network")
    ui=matches[0].split("本机 IPv6：",1)[1]
    found={}
    for raw,kind in re.findall(r"([0-9a-fA-F:]+)（([^）]*)）",ui):
        try:ip=norm(raw)
        except ValueError:continue
        if ip.version==6:found[ip]=kind
    # Compare exactly to real LinkProperties; no invented address.
    if set(found)!=before:raise RuntimeError("homepage IPv6 set differs from stable actual LinkProperties")
    for ip,label in found.items():
        if category(ip) not in label:raise RuntimeError("incorrect IPv6 scope label")
    if not before:assert "未分配" in ui
    report={"transport":args.transport,"interface":args.iface,
            "linkproperties":[str(x) for x in sorted(before)],
            "kernel_ipv6":[str(x) for x in sorted(local)],
            "homepage_labels":{str(k):v for k,v in found.items()},
            "observed_classes":sorted({category(x) for x in found}),
            "nonempty_readback":bool(before),"source":"actual selected Android Network / stable LinkProperties + visible kernel NIC + stock UI",
            "no_root":True,"no_address_injection":True,"external_reachability":"NOT_TESTED"}
    args.out.parent.mkdir(parents=True,exist_ok=True)
    args.out.write_text(json.dumps(report,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    print("H3358_HOME_IPV6_READBACK "+json.dumps(report,ensure_ascii=False,separators=(",",":")))

if __name__=="__main__":main()
