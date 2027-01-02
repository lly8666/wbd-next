import fcntl,os,subprocess,sys,struct,socket,threading,time,tempfile,pathlib
actor=sys.argv[1];kind=sys.argv[2];mode=sys.argv[3]
assert len(subprocess.check_output(["ip","-o","link","show"]).splitlines())==1
fd=os.open("/dev/net/tun",os.O_RDWR|os.O_NONBLOCK)
p=fcntl.ioctl(fd,0x400454ca,struct.pack("16sH22x",b"h3448tap",0x1002))
assert p[:16].split(b"\0",1)[0]==b"h3448tap"
subprocess.run(["ip","link","set","lo","up"],check=True)
subprocess.run(["ip","link","set","dev","h3448tap","mtu","1460","up"],check=True)
subprocess.run(["ip","addr","add","192.0.2.1/24","dev","h3448tap"],check=True)
with tempfile.TemporaryDirectory() as td:
    dhcp=None;s=None;child=None
    try:
        if mode=="normal":
            dhcp=subprocess.Popen(["dnsmasq","--no-daemon","--conf-file=/dev/null","--port=0","--interface=h3448tap","--bind-interfaces","--user=root","--dhcp-range=192.0.2.2,192.0.2.10,255.255.255.0,1h","--dhcp-option=3,192.0.2.1","--dhcp-leasefile="+td+"/leases"])
            s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.bind(("192.0.2.1",34348))
            def echo():
                try:
                    while True:
                        d,a=s.recvfrom(1500);s.sendto(d,a)
                except OSError:pass
            threading.Thread(target=echo,daemon=True).start();time.sleep(.3)
        env=dict(os.environ,H3448_REGISTRY_FD=str(fd),H3448_REGISTRY_MODE=mode)
        cmd=[actor,"--nocapture", "h3448_real_registry_owned_tap_pre_auth" if mode=="normal" else "h3448_real_registry_cancel_dora"] if kind=="rust" else [actor,"-test.v","-test.run","^TestH3448ActualGoSameEngine$","-test.timeout=30s"]
        child=subprocess.Popen(cmd,env=env,pass_fds=(fd,))
        os.close(fd);fd=-1
        if child.wait(timeout=45):raise SystemExit(child.returncode)
    finally:
        if fd>=0:os.close(fd)
        if child and child.poll() is None:child.kill();child.wait()
        if s:s.close()
        if dhcp:dhcp.terminate();dhcp.wait(timeout=5)
