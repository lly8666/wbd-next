#!/usr/bin/env python3
"""Root-owned isolated TAP peer only, no host route or public packets."""
import fcntl,json,os,pathlib,queue,socket,struct,subprocess,sys,threading,time
IFACE="h3433tap";GUEST=bytes([192,0,2,2]);GW=bytes([192,0,2,1]);MAC=bytes([2,0x34,0x33,0,0,2])
def run(*a):return subprocess.check_output(a,text=True)
def sum16(b):
    if len(b)%2:b+=b"\0"
    s=sum(struct.unpack("!"+"H"*(len(b)//2),b))
    while s>>16:s=(s&65535)+(s>>16)
    return (~s)&65535
def ip_udp(src,dst,payload):
    u=struct.pack("!HHHH",67,68,8+len(payload),0)+payload
    h=struct.pack("!BBHHHBBH4s4s",0x45,0,20+len(u),0,0,64,17,0,src,dst)
    return h[:10]+struct.pack("!H",sum16(h))+h[12:]+u
def dhcp_reply(f,gm):
    d=f[42:];assert len(d)>=244 and d[0]==1 and d[28:34]==MAC
    assert d[236:240]==bytes([99,130,83,99]) and d[240:242]==bytes([53,1])
    kind={1:2,3:5}[d[242]]
    b=bytearray(300);b[0:3]=bytes([2,1,6]);b[4:8]=d[4:8];b[16:20]=GUEST;b[20:24]=GW;b[28:34]=MAC
    b[236:240]=bytes([99,130,83,99])
    opts=bytes([53,1,kind,54,4])+GW+bytes([1,4,255,255,255,0,3,4])+GW+bytes([51,4])+struct.pack("!I",3600)+bytes([255])
    b[240:240+len(opts)]=opts
    return MAC+gm+b"\x08\x00"+ip_udp(GW,bytes([255,255,255,255]),bytes(b)),kind
def arp_reply(f,gm):
    assert f[20:22]==b"\x00\x01" and f[28:32]==GUEST and f[38:42]==GW
    return MAC+gm+b"\x08\x06"+struct.pack("!HHBBH",1,0x0800,6,4,2)+gm+GW+MAC+GUEST
def main():
    assert os.geteuid()==0
    assert [x["ifname"] for x in json.loads(run("ip","-j","link","show"))]==["lo"]
    assert json.loads(run("ip","-j","route","show"))==[]
    fd=os.open("/dev/net/tun",os.O_RDWR|os.O_CLOEXEC);actor=None;peer=None
    try:
        ret=fcntl.ioctl(fd,0x400454ca,struct.pack("16sH22x",IFACE.encode(),0x1002))
        assert ret[:16].split(b"\0",1)[0]==IFACE.encode()
        subprocess.run(["ip","link","set","dev",IFACE,"mtu","2000","up"],check=True)
        link=json.loads(run("ip","-j","link","show","dev",IFACE))[0]
        gm=bytes.fromhex(link["address"].replace(":",""))
        peer=socket.socket(socket.AF_PACKET,socket.SOCK_RAW,socket.htons(3));peer.bind((IFACE,0));peer.settimeout(.1)
        env=os.environ.copy();env["H3433_FD"]=str(fd)
        actor=subprocess.Popen(["setpriv","--reuid=65534","--regid=65534","--clear-groups","--bounding-set=-all",
            "--inh-caps=-all","--ambient-caps=-all","--no-new-privs",str(pathlib.Path(sys.argv[1]).resolve()),"--exact",
            "h3433_virtual_scatter_actor","--ignored","--nocapture"],pass_fds=(fd,),env=env,stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,text=True,bufsize=1)
        os.close(fd);fd=-1
        q=queue.Queue()
        def pump():
            for line in actor.stdout:q.put(line.rstrip("\n"))
        reader=threading.Thread(target=pump,daemon=True);reader.start()
        lines=[];expected=[];incoming=[];actual=[];stages=[];arp=0;sent=False;ready=False
        deadline=time.monotonic()+25
        while time.monotonic()<deadline:
            while True:
                try:line=q.get_nowait()
                except queue.Empty:break
                lines.append(line)
                if line.startswith("EXPECT_OUT "):expected.append(bytes.fromhex(line.split(" ",1)[1]))
                if line.startswith("IN_FRAME "):incoming.append(bytes.fromhex(line.split(" ",1)[1]))
                if line=="ACTOR_RX_READY":
                    assert len(incoming)==6 and len(expected)==2
                    ready=True
                if not line.startswith(("EXPECT_OUT ","IN_FRAME ")):print("ACTOR:",line,flush=True)
            # Ensure raw peer observed exact two complete emitted frames
            # before injecting any return frames and allowing actor Stop.
            if ready and not sent and len(actual)>=2:
                assert actual==expected,(len(actual),len(expected),[x.hex() for x in actual],[x.hex() for x in expected])
                print("ROOT_OBSERVED_EXACT_TX", [len(x) for x in actual],flush=True)
                for f in incoming:assert peer.send(f)==len(f)
                sent=True
            if actor.poll() is not None and not reader.is_alive() and q.empty():break
            try:f=peer.recv(4096)
            except TimeoutError:continue
            except OSError as e:
                if e.errno==100 and sent and len(actual)==2:
                    print("ROOT_PEER_ENETDOWN_AFTER_ALL_FIXTURES",flush=True)
                    break
                if actor.poll() is None:
                    print("ROOT_PEER_ERROR",repr(e),"stages",stages,"arp",arp,"outbound",len(actual),"ready",ready,"sent",sent,"lines",lines,flush=True)
                    raise
                continue
            if len(f)<42 or f[6:12]!=MAC:continue
            if f[12:14]==b"\x08\x06":
                reply=arp_reply(f,gm);assert peer.send(reply)==len(reply);arp+=1;print("ROOT_ARP_REPLY",flush=True);continue
            if f[12:14]!=b"\x08\x00":continue
            if f[23]==17 and f[34:38]==struct.pack("!HH",68,67):
                reply,kind=dhcp_reply(f,gm);assert peer.send(reply)==len(reply);stages.append(kind);print("ROOT_DHCP_REPLY",kind,flush=True)
            elif f[23]==6:
                # Only our owned guest->fixture L2; no traffic passed to any
                # host destination. Compare full Ethernet bytes, not parsing.
                actual.append(f);print("ROOT_CAPTURED_TX",len(f),flush=True)
        actor.wait(timeout=5);reader.join(timeout=2)
        while not q.empty():lines.append(q.get_nowait())
        for line in lines:
            if line.startswith(("EXPECT_OUT ","IN_FRAME ")):continue
            print(line)
        assert actor.returncode==0,(actor.returncode,lines)
        assert sent and 2 in stages and 5 in stages and arp>=1,(sent,stages,arp)
        assert actual==expected,[(x.hex(),y.hex()) for x,y in zip(actual,expected)]
        assert len(actual)==2 and "ACTOR_STOP_CLOSED" in lines
        peer.close();peer=None
        end=time.monotonic()+3
        while time.monotonic()<end:
            ifaces=[x["ifname"] for x in json.loads(run("ip","-j","link","show"))]
            if ifaces==["lo"]:break
            time.sleep(.1)
        assert ifaces==["lo"] and json.loads(run("ip","-j","route","show"))==[]
        print(json.dumps({"verdict":"H3433_PRIVATE_REAL_TAP_EXACT_BYTES_PASS","actor_uid":65534,"actual_outgoing":len(actual),"bytes_each":[len(x) for x in actual],
            "exact_full_ethernet_match":True,"incoming_fixture_frames":len(incoming),"dhcp_stages":stages,"gateway_arp":arp,"tap_removed":True,"isolated_netns":True}))
    finally:
        if actor is not None and actor.poll() is None:actor.kill();actor.wait()
        if peer is not None:peer.close()
        if fd>=0:os.close(fd)
if __name__=="__main__":main()
