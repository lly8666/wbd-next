#!/usr/bin/env python3
"""Fresh private network namespace only; owns and passes one actual TAP FD."""
import fcntl, os, pathlib, struct, subprocess, sys, tempfile, time
actor=pathlib.Path(sys.argv[1]).resolve()
reports=pathlib.Path(sys.argv[2]).resolve()
gate=sys.argv[3]; weak=sys.argv[4]
name="h3437tap"
label=f"gate{gate}-weak{weak}"
def run(*args): subprocess.run(args,check=True)
# Refuse to use a pre-existing host network; unshare --net creates fresh lo.
links=subprocess.check_output(["ip","-o","link","show"],text=True).splitlines()
assert len(links)==1 and ": lo:" in links[0],links
run("ip","link","set","lo","up")
fd=os.open("/dev/net/tun",os.O_RDWR|os.O_NONBLOCK)
lease_dir=tempfile.TemporaryDirectory(prefix="h3437-dhcp-")
dhcp=None; cap=None; child=None
try:
    req=struct.pack("16sH22x",name.encode(),0x0002|0x1000)
    actual=fcntl.ioctl(fd,0x400454ca,req)
    assert actual[:16].split(b"\0",1)[0].decode()==name
    run("ip","link","set","dev",name,"mtu","1460","up")
    run("ip","addr","add","192.0.2.1/24","dev",name)
    # Only suppress this isolated fixture kernel's unrelated no-listener RST.
    # No host rules, real route changes, app permissions or external network.
    run("iptables","-A","OUTPUT","-o",name,"-p","tcp","--sport","443","--tcp-flags","RST","RST","-j","DROP")
    with open(reports/f"{label}-link.txt","w") as f:
        subprocess.run(["ip","-d","addr","show"],stdout=f,check=True)
    dhlog=open(reports/f"{label}-dhcp.txt","w")
    dhcp=subprocess.Popen(["dnsmasq","--no-daemon","--conf-file=/dev/null","--port=0",
        "--interface="+name,"--bind-interfaces","--dhcp-authoritative","--user=root",
        "--dhcp-range=192.0.2.2,192.0.2.10,255.255.255.0,1h",
        "--dhcp-option=3,192.0.2.1","--dhcp-leasefile="+lease_dir.name+"/leases","--log-dhcp"],stdout=dhlog,stderr=subprocess.STDOUT)
    caplog=open(reports/f"{label}-tcpdump.txt","w")
    cap=subprocess.Popen(["tcpdump","-Z","root","-U","-i",name,"-w",str(reports/f"{label}.pcap")],stdout=caplog,stderr=subprocess.STDOUT)
    time.sleep(.5)
    assert dhcp.poll() is None and cap.poll() is None,"DHCP/capture startup failed"
    env=dict(os.environ,H3437_FD=str(fd),H3437_TAP=name,H3437_GATE=gate,H3437_WEAK=weak)
    child=subprocess.Popen([str(actor),"-test.v","-test.run","^TestH3437ActualTapCold$","-test.timeout=45s"],env=env,pass_fds=(fd,))
    os.close(fd);fd=-1  # only native actor retains the descriptor
    status=child.wait(timeout=55)
    if status: raise SystemExit(status)
finally:
    if fd>=0:os.close(fd)
    if child is not None and child.poll() is None:child.kill();child.wait()
    if cap is not None:cap.terminate();cap.wait(timeout=5)
    if dhcp is not None:dhcp.terminate();dhcp.wait(timeout=5)
    lease_dir.cleanup()
