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
def arp_request(gm):
    return bytes([255]*6)+gm+b"\x08\x06"+struct.pack("!HHBBH",1,0x0800,6,4,1)+gm+GW+bytes(6)+GUEST
def expected_guest_arp(gm):
    return gm+MAC+b"\x08\x06"+struct.pack("!HHBBH",1,0x0800,6,4,2)+MAC+GUEST+gm+GW
def confirmation(gm,payload=b"H3441-ROOT-EXACT"):
    u=struct.pack("!HHHH",34333,34334,8+len(payload),0)+payload
    h=struct.pack("!BBHHHBBH4s4s",0x45,0,20+len(u),0,0,64,17,0,GW,GUEST)
    return MAC+gm+b"\x08\x00"+h[:10]+struct.pack("!H",sum16(h))+h[12:]+u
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
        exp_data=[];exp_ctrl=[];arp_control=[];confirmed=False;slot_incoming=[];expected_late=[];late_confirmed=False
        deadline=time.monotonic()+25
        while time.monotonic()<deadline:
            while True:
                try:line=q.get_nowait()
                except queue.Empty:break
                lines.append(line)
                if line.startswith("EXPECT_OUT "):expected.append(bytes.fromhex(line.split(" ",1)[1]))
                if line.startswith("IN_FRAME "):incoming.append(bytes.fromhex(line.split(" ",1)[1]))
                if line.startswith("IN_SLOT_FRAME "):slot_incoming.append(bytes.fromhex(line.split(" ",1)[1]))
                if line.startswith("EXPECT_CONCURRENT_DATA "):exp_data.append(bytes.fromhex(line.split(" ",1)[1]))
                if line.startswith("EXPECT_CONCURRENT_CONTROL "):exp_ctrl.append(bytes.fromhex(line.split(" ",1)[1]))
                if line.startswith("EXPECT_LATE_FIXED "):expected_late.append(bytes.fromhex(line.split(" ",1)[1]))
                if line=="ACTOR_RX_READY":
                    assert len(incoming)==7 and len(expected)==2 and len(slot_incoming)==2
                    ready=True
                if not line.startswith(("EXPECT_OUT ","IN_FRAME ","IN_SLOT_FRAME ","EXPECT_CONCURRENT_DATA ","EXPECT_CONCURRENT_CONTROL ","EXPECT_LATE_FIXED ")):print("ACTOR:",line,flush=True)
            # Ensure raw peer observed exact two complete emitted frames
            # before injecting any return frames and allowing actor Stop.
            if ready and not sent and len(actual)>=2:
                assert actual==expected,(len(actual),len(expected),[x.hex() for x in actual],[x.hex() for x in expected])
                print("ROOT_OBSERVED_EXACT_TX", [len(x) for x in actual],flush=True)
                for f in incoming+slot_incoming:assert peer.send(f)==len(f)
                request=arp_request(gm);assert peer.send(request)==len(request)
                sent=True
            if sent and not confirmed and len(exp_data)==len(exp_ctrl)==32 and len(actual)>=66 and len(arp_control)>=1:
                assert actual[:2]==expected
                assert [x for x in actual[2:] if x[47]==0x18]==exp_data
                assert [x for x in actual[2:] if x[47]==0x10]==exp_ctrl
                assert len(actual)==66 and arp_control==[expected_guest_arp(gm)]
                signal=confirmation(gm);assert peer.send(signal)==len(signal)
                confirmed=True;print("H3441_ROOT_CONTROL_DATA_EXACT 32 32 ARP 1",flush=True)
            if confirmed and not late_confirmed and len(expected_late)==6 and len(actual)>=72:
                late_frames=actual[66:]
                assert late_frames==expected_late and len(late_frames)==6
                ids=[]
                for frame in late_frames:
                    ip=frame[14:];assert len(ip)==40 and ip[33]==0x10 and ip[34:36]==bytes(2)
                    assert sum16(ip[:20])==0 and sum16(ip[12:20]+bytes([0,6])+struct.pack("!H",20)+ip[20:])==0
                    ids.append(struct.unpack("!H",ip[4:6])[0])
                assert ids==list(range(900,906))
                subprocess.run(["ip","link","set","dev",IFACE,"mtu","1400"],check=True)
                link_after=json.loads(run("ip","-j","link","show","dev",IFACE))[0]
                assert link_after["mtu"]==1400
                signal=confirmation(gm,b"H3441-LATE-EXACT");assert peer.send(signal)==len(signal)
                late_confirmed=True;print("H3441_ROOT_LATE_EXACT_SIX_WINDOW0_IPID",ids,flush=True)
            if actor.poll() is not None and not reader.is_alive() and q.empty():break
            try:f=peer.recv(4096)
            except TimeoutError:continue
            except OSError as e:
                if e.errno==100 and late_confirmed and len(actual)==72:
                    print("ROOT_PEER_ENETDOWN_AFTER_ALL_FIXTURES",flush=True)
                    break
                if actor.poll() is None:
                    print("ROOT_PEER_ERROR",repr(e),"stages",stages,"arp",arp,"outbound",len(actual),"ready",ready,"sent",sent,"lines",lines,flush=True)
                    raise
                continue
            if len(f)<42 or f[6:12]!=MAC:continue
            if f[12:14]==b"\x08\x06":
                if f[20:22]==b"\x00\x01":
                    reply=arp_reply(f,gm);assert peer.send(reply)==len(reply);arp+=1;print("ROOT_ARP_REPLY",flush=True)
                elif f[20:22]==b"\x00\x02":
                    arp_control.append(f);print("ROOT_DIRECT_ARP_CONTROL",flush=True)
                continue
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
            if line.startswith(("EXPECT_OUT ","IN_FRAME ","IN_SLOT_FRAME ","EXPECT_CONCURRENT_DATA ","EXPECT_CONCURRENT_CONTROL ","EXPECT_LATE_FIXED ")):continue
            print(line)
        assert actor.returncode==0,(actor.returncode,lines)
        assert sent and 2 in stages and 5 in stages and arp>=1,(sent,stages,arp)
        assert confirmed and late_confirmed and actual[:2]==expected and len(actual)==72 and len(arp_control)==1
        assert "ACTOR_STOP_CLOSED" in lines and "H3441_INDEPENDENT_PEER_CONFIRMED" in lines
        peer.close();peer=None
        end=time.monotonic()+3
        while time.monotonic()<end:
            ifaces=[x["ifname"] for x in json.loads(run("ip","-j","link","show"))]
            if ifaces==["lo"]:break
            time.sleep(.1)
        assert ifaces==["lo"] and json.loads(run("ip","-j","route","show"))==[]
        print(json.dumps({"verdict":"H3433_PRIVATE_REAL_TAP_EXACT_BYTES_PASS","actor_uid":65534,"actual_outgoing":len(actual),"bytes_each":[len(x) for x in actual],
            "exact_full_ethernet_match":True,"incoming_fixture_frames":len(incoming),"slot_fixture_frames":len(slot_incoming),"concurrent_data_exact":32,"concurrent_control_exact":32,"direct_arp_exact":1,"finite_late_exact":6,"dhcp_stages":stages,"gateway_arp":arp,"tap_removed":True,"isolated_netns":True}))
    finally:
        if actor is not None and actor.poll() is None:actor.kill();actor.wait()
        if peer is not None:peer.close()
        if fd>=0:os.close(fd)

def cancel_setup():
    assert [x["ifname"] for x in json.loads(run("ip","-j","link","show"))]==["lo"]
    assert json.loads(run("ip","-j","route","show"))==[]
    fd=os.open("/dev/net/tun",os.O_RDWR|os.O_CLOEXEC);actor=None;peer=None
    try:
        fcntl.ioctl(fd,0x400454ca,struct.pack("16sH22x",IFACE.encode(),0x1002))
        subprocess.run(["ip","link","set","dev",IFACE,"mtu","2000","up"],check=True)
        peer=socket.socket(socket.AF_PACKET,socket.SOCK_RAW,socket.htons(3));peer.bind((IFACE,0));peer.settimeout(.1)
        env=os.environ.copy();env["H3433_FD"]=str(fd)
        actor=subprocess.Popen(["setpriv","--reuid=65534","--regid=65534","--clear-groups","--bounding-set=-all",
            "--inh-caps=-all","--ambient-caps=-all","--no-new-privs",str(pathlib.Path(sys.argv[1]).resolve()),"--exact",
            "h3441_cancel_dora_actor","--ignored","--nocapture"],pass_fds=(fd,),env=env,stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,text=True,bufsize=1)
        os.close(fd);fd=-1
        discovers=0;deadline=time.monotonic()+5
        while actor.poll() is None and time.monotonic()<deadline:
            try:f=peer.recv(4096)
            except TimeoutError:continue
            except OSError as e:
                if e.errno==100:break
                raise
            if len(f)>285 and f[6:12]==MAC and f[23]==17 and f[34:38]==struct.pack("!HH",68,67):
                if f[42+242]==1:discovers+=1
                # Intentional absence of DHCP response until the actor's
                # own cancellation. Only our isolated link, no external traffic.
        output,_=actor.communicate(timeout=3);print(output,end="")
        assert actor.returncode==0 and "H3441_DORA_CANCELLED_UID65534_CAPS0_FD_DROPPED" in output
        assert discovers==1,discovers
        peer.close();peer=None
        deadline=time.monotonic()+2
        while time.monotonic()<deadline:
            links=[x["ifname"] for x in json.loads(run("ip","-j","link","show"))]
            if links==["lo"]:break
            time.sleep(.1)
        assert links==["lo"] and json.loads(run("ip","-j","route","show"))==[]
        print("H3441_PREAUTH_CANCEL_REAL_TAP_REMOVED_NO_DHCP_REPLY")
    finally:
        if actor is not None and actor.poll() is None:actor.kill();actor.wait()
        if peer is not None:peer.close()
        if fd>=0:os.close(fd)
if __name__=="__main__":
    main()
    cancel_setup()

