#!/usr/bin/env python3
"""Isolated owned TUN VNET kernel oracle. Not WBD product, benchmark or wire auth."""
import argparse, collections, ctypes, fcntl, hashlib, json, os, select, socket, struct, subprocess, sys, threading, time
from pathlib import Path

TUNSETIFF=0x400454ca; TUNSETOFFLOAD=0x400454d0; TUNGETVNETHDRSZ=0x800454d7
IFF_TUN=1; IFF_NO_PI=0x1000; IFF_VNET_HDR=0x4000
CSUM=1; TSO4=2; VNET=10; HDR=struct.Struct('<BBHHHH')
MTU=1500; MAX_IP=65535; MAX_SEGS=64
IP_A='10.231.49.1'; IP_B='10.231.49.2'
PROTOS={6:'tcp',17:'udp',1:'icmp'}
PAYLOAD_LEN=2*1024*1024+137 # odd short tail, independently generated
ZERO=bytes(VNET)
class Invalid(ValueError):pass
def require(ok,detail):
    if not ok:raise Invalid(detail)
def cmd(*words,**kw):return subprocess.run(list(words),check=True,**kw)
def u16(b,i):return struct.unpack_from('!H',b,i)[0]
def set16(b,i,n):struct.pack_into('!H',b,i,n)
def csum(b):
    if len(b)&1:b=b+b'\0'
    s=sum(struct.unpack('!%dH'%(len(b)//2),b))
    while s>>16:s=(s&65535)+(s>>16)
    return (~s)&65535
def pseudo(ip,slen,proto):return ip[12:20]+struct.pack('!BBH',0,proto,slen)
def ip_shape(ip,src,dst):
    require(20<=len(ip)<=MAX_IP and ip[0]==0x45,'ipv4 fixed header/size')
    require(u16(ip,2)==len(ip),'ip total length')
    require(u16(ip,6)&0xbfff==0,'fragment/reserved bit')
    require(ip[12:16]==socket.inet_aton(src) and ip[16:20]==socket.inet_aton(dst),'owned pair only')
    require(ip[9] in PROTOS,'unexpected protocol')
    # Only complete IP header; no accepting checksum-invalid external input.
    require(csum(ip[:20])==0,'ip header checksum')
    return ip[9]
def tcp_header(ip):
    require(len(ip)>=40,'tcp length')
    h=20+4*(ip[32]>>4)
    require(40<=h<=len(ip) and ip[32]&15==0,'tcp data offset/reserved')
    require(u16(ip,20)!=0 and u16(ip,22)!=0,'tcp ports')
    # Walk option lengths without interpreting application payload.
    p=40
    while p<h:
        k=ip[p]
        if k==0:break
        if k==1:p+=1;continue
        require(p+1<h and 2<=ip[p+1]<=h-p,'tcp option extent')
        p+=ip[p+1]
    return h
def transport_checksum(ip,proto,partial,start,off):
    p=pseudo(ip,len(ip)-20,proto)
    if partial:
        want=16 if proto==6 else 6
        require(start==20 and off==want and start+off+2<=len(ip),'partial offset')
        require(u16(ip,start+off)==((~csum(p))&65535),'partial pseudo seed')
    else:
        require(start==0 and off==0,'unexpected complete checksum offset')
        if proto==17 and u16(ip,26)==0:return # valid IPv4 UDP checksum disabled
        require(csum(p+ip[20:])==0,'invalid complete L4 checksum')
def finish_checksum(ip,proto):
    out=bytearray(ip);off=36 if proto==6 else 26
    set16(out,off,0);v=csum(pseudo(out,len(out)-20,proto)+out[20:])
    if proto==17 and v==0:v=65535
    set16(out,off,v)
    return bytes(out)
def normalize(raw,src,dst):
    require(len(raw)>=VNET+20,'short vnet')
    flags,kind,hlen,gsize,start,off=HDR.unpack_from(raw);ip=raw[VNET:]
    require(flags in (0,1,2) and kind in (0,1),'unsupported vnet flags or type')
    partial=flags==1;proto=ip_shape(ip,src,dst)
    if proto==6:h=tcp_header(ip)
    elif proto==17:
        require(len(ip)>=28 and u16(ip,24)==len(ip)-20,'udp length')
        h=28
    else:
        require(len(ip)>=28,'icmp length')
        h=28
    if kind==0:
        require(gsize==0 and len(ip)<=MTU,'non-gso size')
        # Linux may give hdr_len zero or actual transport header length.
        require(hlen in (0,h),'non-gso hdr_len')
        if proto in (6,17):
            transport_checksum(ip,proto,partial,start,off)
            seg=finish_checksum(ip,proto) if partial else ip
            require(csum(pseudo(seg,len(seg)-20,proto)+seg[20:])==0 or proto==17 and not partial and u16(seg,26)==0,'normalized L4')
            return [seg]
        require(not partial and start==off==0 and csum(ip[20:])==0,'icmp checksum')
        return [ip]
    require(proto==6 and partial and hlen==h and gsize>0 and h+gsize<=MTU,'tcpv4 gso shape')
    require(ip[33]&~(0x10|0x08|0x01)==0 and ip[33]&0x10,'gso ordinary ACK/PSH/FIN only')
    transport_checksum(ip,6,True,start,off)
    data=ip[h:];require(len(data)>gsize,'not a multi-segment gso')
    n=(len(data)+gsize-1)//gsize;require(2<=n<=MAX_SEGS,'gso segment bound')
    seq=struct.unpack_from('!I',ip,24)[0];ident=u16(ip,4)
    segs=[]
    for i,pos in enumerate(range(0,len(data),gsize)):
        q=bytearray(ip[:h]+data[pos:pos+gsize])
        set16(q,2,len(q))
        # All accepted superpackets are unfragmented. For DF atomic zero ID
        # keep zero; otherwise produce legal incremental IDs. This oracle
        # does not claim bitwise reconstruction of unobservable skb FIXEDID.
        set16(q,4,0 if ident==0 and u16(ip,6)&0x4000 else (ident+i)&65535)
        struct.pack_into('!I',q,24,(seq+pos)&0xffffffff)
        if i+1<n:q[33]&=~(0x08|0x01)
        set16(q,10,0);set16(q,10,csum(q[:20]));q=finish_checksum(q,6)
        require(len(q)<=MTU and csum(q[:20])==0 and csum(pseudo(q,len(q)-20,6)+q[20:])==0,'segment complete checksums')
        require(struct.unpack_from('!I',q,24)[0]==((seq+pos)&0xffffffff) and q[33]==(ip[33] if i+1==n else ip[33]&~9),'segment seq/flags')
        segs.append(q)
    require(b''.join(s[h:] for s in segs)==data,'segment payload exact')
    return segs

def test_normalizer():
    # Synthetic partial IPv4/TCP GSO: odd tail, seq wrap, PSH+FIN last.
    h=40;data=bytes(range(251))*3;gsize=256
    ip=bytearray(h+len(data));ip[0]=0x45;ip[8]=64;ip[9]=6
    ip[12:16]=socket.inet_aton(IP_A);ip[16:20]=socket.inet_aton(IP_B)
    set16(ip,2,len(ip));set16(ip,6,0x4000);set16(ip,20,1234);set16(ip,22,4321)
    struct.pack_into('!I',ip,24,0xffffff80);ip[32]=0x50;ip[33]=0x19
    ip[40:]=data;set16(ip,10,csum(ip[:20]));set16(ip,36,(~csum(pseudo(ip,len(ip)-20,6)))&65535)
    raw=HDR.pack(1,1,h,gsize,20,16)+ip
    segs=normalize(raw,IP_A,IP_B)
    assert len(segs)==3 and len(segs[-1])-h==241 and segs[-1][33]==0x19
    assert [s[33] for s in segs[:2]]==[0x10,0x10]
    assert struct.unpack_from('!I',segs[1],24)[0]==128
    bad=[HDR.pack(1,1,h,0,20,16)+ip,HDR.pack(1,1,h,gsize,19,16)+ip,HDR.pack(1,1,h,gsize,20,15)+ip,
         HDR.pack(1,4,h,gsize,20,16)+ip,HDR.pack(0,1,h,gsize,20,16)+ip]
    seed=bytearray(raw);seed[VNET+36]^=1;bad.append(seed)
    iph=bytearray(raw);iph[VNET+2]^=1;bad.append(iph)
    full=bytearray(ZERO+segs[0]);full[-1]^=1;bad.append(full)
    for x in bad:
        try:normalize(x,IP_A,IP_B)
        except Invalid:pass
        else:raise AssertionError('malformed accepted')
    # Partial non-GSO TCP and UDP synthetic cases; UDP odd payload.
    tcp=bytearray(segs[0]);set16(tcp,36,(~csum(pseudo(tcp,len(tcp)-20,6)))&65535)
    assert normalize(HDR.pack(1,0,40,0,20,16)+tcp,IP_A,IP_B)==[segs[0]]
    udp=bytearray(31);udp[0]=0x45;udp[8]=64;udp[9]=17;udp[12:20]=ip[12:20]
    set16(udp,2,len(udp));set16(udp,20,1234);set16(udp,22,4321);set16(udp,24,11);udp[28:]=b'odd'
    set16(udp,10,csum(udp[:20]));set16(udp,26,(~csum(pseudo(udp,11,17)))&65535)
    assert csum(pseudo(udp,11,17)+normalize(HDR.pack(1,0,28,0,20,6)+udp,IP_A,IP_B)[0][20:])==0
    print('H3238_SYNTHETIC_PASS cases=valid_gso_partial_tcp_partial_udp bad=8',flush=True)

def payload(i):return struct.pack('!I',i)+hashlib.shake_256(b'H3238'+struct.pack('!I',i)).digest(PAYLOAD_LEN-4)
def server(n,port,ready):
    listener=socket.socket();listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
    listener.bind((IP_B,port));listener.listen(n);listener.settimeout(30)
    udp=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);udp.bind((IP_B,port));udp.settimeout(30)
    seen={};errors=[];lock=threading.Lock()
    def tcp_one(s):
        try:
            with s:
                s.settimeout(25);data=bytearray()
                while True:
                    b=s.recv(131072)
                    if not b:break
                    data.extend(b)
                i=struct.unpack_from('!I',data)[0];assert 0<=i<n
                want=payload(i);assert bytes(data)==want
                dig=hashlib.sha256(data).hexdigest()
                with lock:assert i not in seen;seen[i]=[len(data),dig]
                s.sendall(dig.encode());s.shutdown(socket.SHUT_WR)
        except Exception as e:errors.append(repr(e))
    def udp_one():
        try:
            for _ in range(24):
                d,addr=udp.recvfrom(2048);assert addr[0]==IP_A;udp.sendto(d,addr)
        except Exception as e:errors.append(repr(e))
    u=threading.Thread(target=udp_one);u.start();Path(ready).touch()
    ts=[]
    for _ in range(n):
        s,_=listener.accept();t=threading.Thread(target=tcp_one,args=(s,));t.start();ts.append(t)
    for t in ts:t.join(timeout=35);assert not t.is_alive()
    u.join(timeout=35);assert not u.is_alive();assert not errors,errors;assert len(seen)==n
    listener.close();udp.close();print(json.dumps({'flows':seen,'udp':24,'eof':True}))
def client(n,port):
    got={};errors=[];lock=threading.Lock()
    def tcp_one(i):
        try:
            with socket.socket() as s:
                s.settimeout(30);s.connect((IP_B,port))
                p=payload(i);s.sendall(p);s.shutdown(socket.SHUT_WR)
                b=bytearray()
                while True:
                    x=s.recv(256)
                    if not x:break
                    b.extend(x)
                want=hashlib.sha256(p).hexdigest();assert b.decode()==want
                with lock:got[i]=[len(p),want]
        except Exception as e:errors.append(repr(e))
    ts=[threading.Thread(target=tcp_one,args=(i,)) for i in range(n)]
    for t in ts:t.start()
    udp=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);udp.settimeout(3)
    for i in range(24):
        p=hashlib.shake_256(bytes([i])).digest(37+2*i);udp.sendto(p,(IP_B,port))
        x,addr=udp.recvfrom(2048);assert x==p and addr==(IP_B,port)
    udp.close()
    for t in ts:t.join(timeout=40);assert not t.is_alive()
    assert not errors,errors;assert len(got)==n;print(json.dumps({'flows':got,'udp':24,'eof':True}))

libc=ctypes.CDLL(None,use_errno=True)
def setns(fd):
    if libc.setns(fd,0)!=0:raise OSError(ctypes.get_errno(),'setns')
def create_tun(ns,name,on):
    own=os.open('/proc/self/ns/net',os.O_RDONLY);other=os.open('/var/run/netns/'+ns,os.O_RDONLY)
    fd=-1
    try:
        setns(other);fd=os.open('/dev/net/tun',os.O_RDWR|os.O_NONBLOCK)
        fcntl.ioctl(fd,TUNSETIFF,struct.pack('16sH22x',name.encode(),IFF_TUN|IFF_NO_PI|IFF_VNET_HDR))
        size=bytearray(4);fcntl.ioctl(fd,TUNGETVNETHDRSZ,size,True);assert struct.unpack('i',size)[0]==10
        fcntl.ioctl(fd,TUNSETOFFLOAD,CSUM|TSO4 if on else 0)
        return fd
    except BaseException:
        if fd>=0:os.close(fd)
        raise
    finally:setns(own);os.close(own);os.close(other)
def write_all(fd,p):
    deadline=time.monotonic()+5
    while True:
        try:
            n=os.write(fd,p);assert n==len(p),(n,len(p));return
        except BlockingIOError:
            assert time.monotonic()<deadline,'owned tun writer timeout'
            select.select([], [fd], [], .05)
def arm(mode,out):
    nsa='h3238a'+str(os.getpid());nsb='h3238b'+str(os.getpid())
    fds=[];created=[];stop=threading.Event();errors=[];stats=[collections.Counter(),collections.Counter()]
    counts=[collections.Counter(),collections.Counter()];sizehist=[collections.Counter(),collections.Counter()]
    rejects=[collections.Counter(),collections.Counter()];examples=[];worker=None
    try:
        for ns in (nsa,nsb):cmd('ip','netns','add',ns);created.append(ns)
        for ns,ip,on in ((nsa,IP_A,mode!='off'),(nsb,IP_B,False)):
            fds.append(create_tun(ns,'wbdgso0',on))
            # This isolated oracle is IPv4-only, as the product's owned
            # Linux TUN setup. Do not let IPv6 link-local startup traffic
            # block the scoped relay or be forwarded to the other namespace.
            cmd('ip','netns','exec',ns,'sysctl','-q','-w','net.ipv6.conf.wbdgso0.disable_ipv6=1')
            cmd('ip','-n',ns,'addr','add',ip+'/24','dev','wbdgso0')
            cmd('ip','-n',ns,'link','set','dev','wbdgso0','mtu',str(MTU),'up')
            route=cmd('ip','-n',ns,'route','show',capture_output=True,text=True).stdout
            assert '10.231.49.0/24' in route and 'default' not in route
            (out/f'{mode}-{ns}-routes.txt').write_text(route)
            et=cmd('ip','netns','exec',ns,'ethtool','-k','wbdgso0',capture_output=True,text=True).stdout
            (out/f'{mode}-{ns}-features.txt').write_text(et)
        def relay():
            try:
                while not stop.is_set():
                    rr,_,_=select.select(fds,[],[],.05)
                    for fd in rr:
                        i=fds.index(fd);src,dst=(IP_A,IP_B) if i==0 else (IP_B,IP_A)
                        try:raw=os.read(fd,MAX_IP+VNET+1)
                        except BlockingIOError:continue
                        require(len(raw)>=30 and len(raw)<=MAX_IP+VNET,'oversize/short read')
                        flags,kind,hlen,gsize,start,off=HDR.unpack_from(raw)
                        # Raw oracle accepts only actual owned-kernel IPv4 pair,
                        # expected vnet kinds/flags. Never passes mutated fixtures.
                        ip=raw[VNET:]
                        if ip[0]>>4!=4:
                            stats[i]['out_of_scope_nonipv4_rejected']+=1;continue
                        require(ip[12:16]==socket.inet_aton(src) and ip[16:20]==socket.inet_aton(dst),'scope')
                        require(flags in (0,1,2) and kind in (0,1) and ip[9] in PROTOS,'raw shape')
                        stats[i]['reads']+=1;stats[i]['ip_bytes']+=len(ip)
                        stats[i][f'kind_{kind}_flags_{flags}_{PROTOS[ip[9]]}']+=1
                        if kind:
                            stats[i]['gso_reads']+=1
                            sizehist[i][gsize]+=1
                        if len(examples)<24 and (kind or flags==1):
                            key=(i,kind,flags,ip[9])
                            if not any(tuple(x['key'])==key for x in examples):
                                examples.append(dict(key=key,hlen=hlen,gsize=gsize,start=start,off=off,ip_len=len(ip),ip_total=u16(ip,2),ip_checksum_ok=csum(ip[:20])==0,
                                    partial_seed=u16(ip,start+off) if start+off+2<=len(ip) else None,
                                    expected_seed=(~csum(pseudo(ip,len(ip)-20,ip[9])))&65535 if ip[9] in (6,17) else None))
                        try:segs=normalize(raw,src,dst)
                        except Invalid as e:
                            rejects[i][str(e)]+=1
                            if mode=='normalized':raise
                            # Raw pass is only a scoped kernel ABI observation,
                            # not claimed normalized or accepted by WBD.
                            write_all(fds[1-i],raw);continue
                        stats[i]['validated_segments']+=len(segs);counts[i][len(segs)]+=1
                        if kind and len(segs[-1])<len(segs[0]):stats[i]['short_tail_gso']+=1
                        if mode=='normalized':
                            for s in segs:write_all(fds[1-i],ZERO+s)
                        else:write_all(fds[1-i],raw)
            except BaseException as e:
                errors.append(repr(e));stop.set()
                print('H3238_RELAY_ERROR '+json.dumps(dict(errors=errors,stats=[dict(s) for s in stats],rejects=[dict(s) for s in rejects],metadata=examples)),flush=True)
        worker=threading.Thread(target=relay);worker.start()
        case=[]
        for n in (1,4):
            port=19000+n;ready=out/f'{mode}-{n}-ready';ready.unlink(missing_ok=True)
            server_cmd=['ip','netns','exec',nsb,sys.executable,__file__,'--endpoint','server',str(n),str(port),str(ready)]
            p=subprocess.Popen(server_cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
            try:
                deadline=time.monotonic()+5
                while not ready.exists():
                    assert p.poll() is None and time.monotonic()<deadline;time.sleep(.02)
                c=subprocess.run(['ip','netns','exec',nsa,sys.executable,__file__,'--endpoint','client',str(n),str(port),str(ready)],capture_output=True,text=True,timeout=50)
                (out/f'{mode}-{n}-client.log').write_text(c.stdout+c.stderr)
                assert c.returncode==0,(c.stderr,errors,[dict(s) for s in stats])
                so,se=p.communicate(timeout=50)
                (out/f'{mode}-{n}-server.log').write_text(so+se)
                assert p.returncode==0,(so,se)
                cj=json.loads(c.stdout);sj=json.loads(so)
                assert cj==sj,(cj,sj)
                ping=cmd('ip','netns','exec',nsa,'ping','-n','-c','3','-W','1',IP_B,capture_output=True,text=True,timeout=8)
                assert '3 received' in ping.stdout,ping.stdout
                assert not errors,errors;case.append(dict(flows=n,receiver=sj,ping='3/3'))
            finally:
                if p.poll() is None:p.kill()
                so,se=p.communicate(timeout=5)
                sp=out/f'{mode}-{n}-server.log'
                if not sp.exists():sp.write_text(so+se)
        stop.set();worker.join(timeout=6);assert not worker.is_alive();assert not errors,errors
        row=dict(mode=mode,offload_requested=[3 if mode!='off' else 0,0],cases=case,directions=[dict(stats[i],segments_per_read=dict(counts[i]),gso_size_hist=dict(sizehist[i]),normalization_rejects=dict(rejects[i])) for i in (0,1)],metadata=examples)
        (out/f'{mode}.json').write_text(json.dumps(row,indent=2));print('H3238_ARM '+json.dumps(row),flush=True);return row
    finally:
        stop.set()
        if worker:worker.join(timeout=6)
        for fd in fds:os.close(fd)
        for ns in reversed(created):subprocess.run(['ip','netns','delete',ns],check=False)

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--endpoint',nargs=4);p.add_argument('--out',default='evidence');p.add_argument('--unit-only',action='store_true');a=p.parse_args()
    if a.endpoint:
        role,n,port,ready=a.endpoint
        if role=='server':server(int(n),int(port),ready)
        else:client(int(n),int(port))
    else:
        test_normalizer()
        if not a.unit_only:
            out=Path(a.out).resolve();out.mkdir(parents=True,exist_ok=True)
            off=arm('off',out);assert not any(d['normalization_rejects'] for d in off['directions'])
            assert sum(d.get('gso_reads',0) for d in off['directions'])==0
            raw=arm('raw-on',out)
            actual=raw['directions'][0].get('gso_reads',0)>0
            if actual and not any(d['normalization_rejects'] for d in raw['directions']):
                norm=arm('normalized',out);assert norm['directions'][0].get('gso_reads',0)>0
                assert not any(d['normalization_rejects'] for d in norm['directions'])
                status='NORMALIZED_KERNEL_BUSINESS_PASS'
            else:
                status='RAW_KERNEL_ORACLE_ONLY' if actual else 'NO_ACTUAL_GSO_OBSERVED'
            (out/'status.json').write_text(json.dumps({'status':status,'actual_gso':actual}))
            print('H3238_STATUS '+status,flush=True)
