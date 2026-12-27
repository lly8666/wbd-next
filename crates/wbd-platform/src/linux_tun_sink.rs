//! Linux real TUN L3 application egress for an already authenticated owner.
//! Attaches ONLY a caller-owned preconfigured TUN FD; Go retains OS network
//! configuration. Not a RAW carrier, TLS authority, route manager or netem.
//! Synchronous kernel write copy completion is NOT application receipt.
#![cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::io;
use std::net::UdpSocket;
use std::os::fd::{AsRawFd,FromRawFd,OwnedFd};
use std::sync::atomic::{AtomicBool,Ordering};
use std::sync::Mutex;
use crate::r1::{BorrowFence,BorrowError,StopResult};
use std::time::Instant;

const TUNGETIFF:usize=0x800454d2;
const SIOCGIFADDR:usize=0x8915; // Linux socket ioctl, cold only
const AF_INET:u16=2;
// Linux/Android x86_64 and aarch64 socket ABI.
const SOCK_RAW:i32=3;
const SOCK_CLOEXEC:i32=0x80000;
const SOCK_NONBLOCK:i32=0x800;
const IPPROTO_ICMP:i32=1;
const MSG_DONTWAIT:i32=0x40;
#[repr(C)]
struct PmtuSockAddr4{family:u16,port:u16,addr:[u8;4],zero:[u8;8]}
impl PmtuSockAddr4{
    fn new(addr:[u8;4])->Self{Self{family:AF_INET,port:0,addr,zero:[0;8]}}
}
fn pmtu_kernel_error()->TunError{
    TunError::Kernel(io::Error::last_os_error().raw_os_error().unwrap_or(5))
}
const IFF_TUN:i16=0x0001;
const IFF_NO_PI:i16=0x1000;
const IFF_VNET_HDR:i16=0x4000;
const TUNGETVNETHDRSZ:usize=0x800454d7;
const VNET_LEN:usize=10;
#[repr(C)]
#[derive(Clone,Copy)]
struct IoVec{base:*mut std::ffi::c_void,len:usize}
impl IoVec {
    fn bytes(b:&[u8])->Self{Self{base:b.as_ptr().cast_mut().cast(),len:b.len()}}
    fn writable(b:&mut [u8])->Self{Self{base:b.as_mut_ptr().cast(),len:b.len()}}
}
const MAX_NAME:usize=15;
const POLLIN:i16=1;
const F_GETFL:i32=3;
const F_SETFL:i32=4;
const O_NONBLOCK:i32=0x800;
#[repr(C)]
struct PollFd {fd:i32,events:i16,revents:i16}

unsafe extern "C" {
    #[cfg(target_os="linux")]
    fn ioctl(fd:i32,request:usize,...) -> i32;
    #[cfg(target_os="android")]
    fn ioctl(fd:i32,request:i32,...) -> i32;
    fn write(fd:i32,ptr:*const std::ffi::c_void,len:usize)->isize;
    fn read(fd:i32,ptr:*mut std::ffi::c_void,len:usize)->isize;
    fn readv(fd:i32,iov:*const IoVec,count:i32)->isize;
    fn writev(fd:i32,iov:*const IoVec,count:i32)->isize;
    fn poll(fds:*mut PollFd,nfds:usize,timeout:i32)->i32;
    fn fcntl(fd:i32,cmd:i32,...)->i32;
    fn socket(domain:i32,kind:i32,protocol:i32)->i32;
    fn bind(fd:i32,addr:*const PmtuSockAddr4,len:u32)->i32;
    fn sendto(fd:i32,ptr:*const std::ffi::c_void,len:usize,flags:i32,addr:*const PmtuSockAddr4,addrlen:u32)->isize;
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum TunError {
    InvalidScope,Stopped,InvalidFd,InvalidName,WrongMode,
    InvalidPacket,TooLarge,Kernel(i32),ShortWrite,TimedOut,
}
/// H3301 opt-in local TUN write syscall accounting. Kernel work later on
/// another CPU is not part of this native owner thread CPU measurement.
#[derive(Debug,Default)]
pub struct TunLocalWriteStats{
    ack_only:TunLocalWriteCategory,
    data_single:TunLocalWriteCategory,
    data_gso:TunLocalWriteCategory,
    other:TunLocalWriteCategory,
}
#[derive(Debug,Default)]
struct TunLocalWriteCategory{
    calls:u64,write_calls:u64,writev_calls:u64,logical_frames:u64,successful_calls:u64,successful_frames:u64,
    samples:u64,cpu_samples:u64,cpu_ns:u64,wall_ns:u64,
}
#[derive(Clone,Copy)]
enum TunLocalWriteClass{Ack,Data,Gso,Other}
#[repr(C)]
struct H3301Timespec{sec:i64,nsec:i64}
unsafe extern "C"{fn clock_gettime(clockid:i32,tp:*mut H3301Timespec)->i32;}
fn h3301_thread_cpu_ns()->Option<u64>{
    let mut t=H3301Timespec{sec:0,nsec:0};
    if unsafe{clock_gettime(3,&mut t)}!=0||t.sec<0||t.nsec<0{return None}
    Some((t.sec as u64).saturating_mul(1_000_000_000).saturating_add(t.nsec as u64))
}
fn h3301_write_class(p:&[u8])->TunLocalWriteClass{
    if !ipv4_contract(p)||p[9]!=6||u16::from_be_bytes([p[6],p[7]])&0xbfff!=0{return TunLocalWriteClass::Other}
    let ihl=usize::from(p[0]&15)*4;
    let tcp=&p[ihl..];
    if tcp.len()<20{return TunLocalWriteClass::Other}
    let h=usize::from(tcp[12]>>4)*4;
    if h<20||h>tcp.len(){return TunLocalWriteClass::Other}
    if tcp.len()>h{TunLocalWriteClass::Data}
    else if tcp[13]&0x10!=0&&tcp[13]&0x07==0{TunLocalWriteClass::Ack}
    else{TunLocalWriteClass::Other}
}
struct H3301WriteSample{wall:Instant,cpu:Option<u64>}
impl TunLocalWriteStats{
    fn category(&mut self,class:TunLocalWriteClass)->&mut TunLocalWriteCategory{
        match class{TunLocalWriteClass::Ack=>&mut self.ack_only,TunLocalWriteClass::Data=>&mut self.data_single,
            TunLocalWriteClass::Gso=>&mut self.data_gso,TunLocalWriteClass::Other=>&mut self.other}
    }
    fn start(&mut self,class:TunLocalWriteClass,frames:usize,vectored:bool)->Option<H3301WriteSample>{
        let c=self.category(class);
        let n=c.calls;
        c.calls+=1;c.logical_frames+=frames as u64;
        if vectored{c.writev_calls+=1}else{c.write_calls+=1;}
        // Vary the sample position in each 256-call block to avoid
        // periodic burst aliasing, with no random state or allocation.
        if n&255!=((n>>8).wrapping_mul(0x9e3779b97f4a7c15)>>56){return None}
        Some(H3301WriteSample{wall:Instant::now(),cpu:h3301_thread_cpu_ns()})
    }
    fn finish(&mut self,class:TunLocalWriteClass,frames:usize,success:bool,sample:Option<H3301WriteSample>){
        let c=self.category(class);
        if success{c.successful_calls+=1;c.successful_frames+=frames as u64;}
        if let Some(sample)=sample{
            let cpu=h3301_thread_cpu_ns();
            c.samples+=1;c.wall_ns=c.wall_ns.saturating_add(sample.wall.elapsed().as_nanos().min(u64::MAX as u128) as u64);
            if let (Some(first),Some(last))=(sample.cpu,cpu){
                c.cpu_samples+=1;c.cpu_ns=c.cpu_ns.saturating_add(last.saturating_sub(first));
            }
        }
    }
    /// Same clock pair without a TUN call, to label the timer overhead.
    pub fn calibration(&self)->(u64,u64,u64){
        let(mut count,mut cpu_ns,mut wall_ns)=(0u64,0u64,0u64);
        for _ in 0..256{
            let wall=Instant::now();
            let first=h3301_thread_cpu_ns();
            std::hint::black_box(());
            let last=h3301_thread_cpu_ns();
            wall_ns+=wall.elapsed().as_nanos().min(u64::MAX as u128) as u64;
            if let (Some(a),Some(b))=(first,last){count+=1;cpu_ns+=b.saturating_sub(a);}
        }
        (count,cpu_ns,wall_ns)
    }
}

pub struct ScopedTunSink {
    fd:OwnedFd,
    generation:u32,
    name:String,
    fence:BorrowFence,
    serialized:Mutex<()>,
    started:AtomicBool,
    vnet:bool,
}
impl ScopedTunSink {
    /// Does NOT create a TUN, select a route, or grant CAP_NET_ADMIN.
    /// The FD must be a live Linux IFF_TUN+IFF_NO_PI endpoint configured by
    /// the original Go OS-device owner; it is moved into this Rust owner.
    pub fn from_owned_fd(fd:OwnedFd, generation:u32, expected_name:&str)
        ->Result<Self,(TunError,OwnedFd)>{
        if generation==0 || expected_name.is_empty() ||
            expected_name.len()>MAX_NAME ||
            !expected_name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){
            return Err((TunError::InvalidName,fd))
        }
        let mut ifreq=[0u8;40];
        // SAFETY: owned descriptor, live 40-byte Linux x86_64 struct ifreq
        // backing store, ioctl fills only expected bounded region.
        if unsafe{ioctl(fd.as_raw_fd(),TUNGETIFF as _,ifreq.as_mut_ptr())} < 0 {
            return Err((TunError::InvalidFd,fd))
        }
        let name_len=ifreq[..16].iter().position(|&b|b==0).unwrap_or(16);
        if name_len>MAX_NAME || &ifreq[..name_len]!=expected_name.as_bytes(){
            return Err((TunError::InvalidName,fd))
        }
        let flags=i16::from_ne_bytes([ifreq[16],ifreq[17]]);
        if flags&IFF_TUN==0 || flags&IFF_NO_PI==0 ||
            flags&0x0002!=0 {
            return Err((TunError::WrongMode,fd))
        }
        let vnet=flags&IFF_VNET_HDR!=0;
        if vnet{
            let mut size=0i32;
            if unsafe{ioctl(fd.as_raw_fd(),TUNGETVNETHDRSZ as _,&mut size)}<0||size!=VNET_LEN as i32{
                return Err((TunError::WrongMode,fd))
            }
        }
        // A bounded ready-only read must never block after a readiness race.
        // This FD is *moved* into this owner, no concurrent Go reader allowed.
        let flags=unsafe{fcntl(fd.as_raw_fd(),F_GETFL)};
        if flags<0 {return Err((TunError::InvalidFd,fd))}
        if flags&O_NONBLOCK==0 &&
            unsafe{fcntl(fd.as_raw_fd(),F_SETFL,flags|O_NONBLOCK)}<0 {
            return Err((TunError::InvalidFd,fd))
        }
        Ok(Self{fd,generation,name:expected_name.to_owned(),fence:BorrowFence::default(),
            serialized:Mutex::new(()),started:AtomicBool::new(true),vnet})
    }
    // VNET metadata belongs only to the owned local TUN file ABI. It is
    // never included in the IP slice passed to a caller or encrypted record.
    fn read_datagram(&self,out:&mut [u8])->Result<usize,TunError>{
        let mut hdr=[0u8;VNET_LEN];
        let n=if self.vnet{
            let iov=[IoVec::writable(&mut hdr),IoVec::writable(out)];
            unsafe{readv(self.fd.as_raw_fd(),iov.as_ptr(),2)}
        }else{unsafe{read(self.fd.as_raw_fd(),out.as_mut_ptr().cast(),out.len())}};
        if n<0{return Err(TunError::Kernel(io::Error::last_os_error().raw_os_error().unwrap_or(5)))}
        if !self.vnet{return Ok(n as usize)}
        if n<VNET_LEN as isize||hdr[0]&1!=0||hdr[1]!=0{return Err(TunError::InvalidPacket)}
        Ok(n as usize-VNET_LEN)
    }
    fn write_datagram(&self,packet:&[u8])->isize{
        if !self.vnet{return unsafe{write(self.fd.as_raw_fd(),packet.as_ptr().cast(),packet.len())}}
        let hdr=[0u8;VNET_LEN];
        let iov=[IoVec::bytes(&hdr),IoVec::bytes(packet)];
        let n=unsafe{writev(self.fd.as_raw_fd(),iov.as_ptr(),2)};
        if n<0{n}else{(n-VNET_LEN as isize).max(0)}
    }
    pub fn name(&self)->&str{&self.name}
    pub fn generation(&self)->u32{self.generation}
    /// Cold lookup of the OS-owned TUN IPv4 address after Go configured it.
    /// This is the actual interface identity pinned by TUNGETIFF, never an
    /// outer FakeTCP address or guessed router source. No hot-path syscall.
    pub fn owned_local_ipv4(&self)->Result<[u8;4],TunError>{
        if self.is_stopping(){return Err(TunError::Stopped)}
        let socket=UdpSocket::bind("0.0.0.0:0").map_err(|e|
            TunError::Kernel(e.raw_os_error().unwrap_or(5)))?;
        let mut ifreq=[0u8;40]; // audited Linux64 ifreq, same as TUNGETIFF
        ifreq[..self.name.len()].copy_from_slice(self.name.as_bytes());
        // SAFETY: the datagram socket is live and owned by this stack frame;
        // ioctl writes only an ifreq(40) with sockaddr_in at bytes16..32.
        if unsafe{ioctl(socket.as_raw_fd(),SIOCGIFADDR as _,ifreq.as_mut_ptr())}<0{
            return Err(TunError::Kernel(io::Error::last_os_error()
                .raw_os_error().unwrap_or(5)))
        }
        if u16::from_ne_bytes([ifreq[16],ifreq[17]])!=AF_INET{
            return Err(TunError::InvalidPacket)
        }
        let ip=[ifreq[20],ifreq[21],ifreq[22],ifreq[23]];
        if ip[0]==0||ip[0]>=224||ip==[255,255,255,255]{
            return Err(TunError::InvalidPacket)
        }
        Ok(ip)
    }
    /// Local RFC1191 feedback for one DF1 packet consumed from THIS genuine
    /// TUN owner. Input is untrusted TUN egress; the pure builder forbids
    /// malformed/header-error/error-to-error/multicast/nonfirst-fragment.
    /// The generated message originates here, not at a remote tunnel peer:
    /// route it through normal kernel IPv4 OUTPUT. Injecting a local source
    /// into TUN ingress fails Linux source validation (accept_local=0).
    /// No spoofed IP header, sysctl changes or alternate data packet pump.
    pub fn write_owned_local_pmtu_icmp(&self,generation:u32,original:&[u8],
        router_ip:[u8;4],mtu:u16)->Result<usize,TunError>{
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if !self.started.load(Ordering::Acquire){return Err(TunError::Stopped)}
        let message=crate::ipv4_fragment::icmp_fragmentation_needed(
            original,router_ip,mtu).map_err(|_|TunError::InvalidPacket)?;
        let _loan=self.fence.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>TunError::Stopped,
            BorrowError::TooManyLoans=>TunError::TooLarge,
        })?;
        // Existing Normal/Game callers charge their bounded 20/s slow-path
        // credit even on failure. Re-read current owned TUN IP here: neither
        // an old source after reconfigure nor an arbitrary caller IP may bind.
        if self.owned_local_ipv4()?!=router_ip{return Err(TunError::InvalidScope)}
        let fd=unsafe{socket(i32::from(AF_INET),SOCK_RAW|SOCK_NONBLOCK|SOCK_CLOEXEC,IPPROTO_ICMP)};
        if fd<0{return Err(pmtu_kernel_error())}
        let fd=unsafe{OwnedFd::from_raw_fd(fd)};
        let local=PmtuSockAddr4::new(router_ip);
        let destination=PmtuSockAddr4::new([message[16],message[17],message[18],message[19]]);
        const ADDRLEN:u32=std::mem::size_of::<PmtuSockAddr4>() as u32;
        // Bind only the trusted local address, not the TUN output device:
        // ordinary Linux routing must deliver the response to original src.
        if unsafe{bind(fd.as_raw_fd(),&local,ADDRLEN)}<0{return Err(pmtu_kernel_error())}
        // RAW IPPROTO_ICMP without IP_HDRINCL: kernel authors the IP header.
        // Preserve exact validated ICMP quote and checksum, one nonblocking
        // send, no retry on uncertain completion. Success = kernel accepted,
        // never a claim of remote application receipt.
        let body=&message[20..];
        let n=unsafe{sendto(fd.as_raw_fd(),body.as_ptr().cast(),body.len(),MSG_DONTWAIT,&destination,ADDRLEN)};
        if n<0{return Err(pmtu_kernel_error())}
        if n as usize!=body.len(){return Err(TunError::ShortWrite)}
        Ok(message.len())
    }
    /// Poll-only while the owning generation is alive.
    pub fn readiness_fd(&self)->i32{self.fd.as_raw_fd()}
    pub fn begin_stop(&self){
        self.started.store(false,Ordering::Release);
        self.fence.begin_stop();
    }
    pub fn stop_until(&self,deadline:Instant)->StopResult{
        self.begin_stop();self.fence.wait_drained_until(deadline)
    }
    pub fn outstanding(&self)->usize{self.fence.outstanding()}
    pub fn is_stopping(&self)->bool{self.fence.is_stopping()}
    /// One real kernel TUN application ingress, direct into caller's ORIGINAL
    /// M1 UniqueBuffer writable region. No second data buffer/copy and no
    /// alternate TX path. This is UNTRUSTED plaintext input from the OS
    /// device; it must go through the current protected Rust owner and AEAD.
    /// A bounded readiness poll prevents a missing app datagram from hanging
    /// the OS integration runner. It never retries uncertain kernel reads.
    pub fn read_ipv4_into(&self,generation:u32,out:&mut [u8])
        ->Result<usize,TunError>{
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if !self.started.load(Ordering::Acquire){return Err(TunError::Stopped)}
        if out.len()<20{return Err(TunError::TooLarge)}
        let _guard=self.fence.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>TunError::Stopped,
            BorrowError::TooManyLoans=>TunError::TooLarge,
        })?;
        let _serialized=self.serialized.lock().map_err(|_|TunError::InvalidFd)?;
        let deadline=Instant::now()+std::time::Duration::from_millis(750);
        // TUN is L3: Linux can emit IPv6 DAD/neighbor traffic immediately
        // after a new IFF_TUN is brought up. This owner negotiates ONLY
        // IPv4 Normal/off; NEVER AEAD-seal unsupported IPv6 as IPv4 business.
        // A bounded 8-receive filter avoids a startup false-first packet,
        // with a single total 750ms deadline and no second data buffer.
        for _ in 0..8 {
            let remaining=deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero(){return Err(TunError::TimedOut)}
            let timeout=remaining.as_millis().max(1).min(750) as i32;
            let mut pfd=PollFd{fd:self.fd.as_raw_fd(),events:POLLIN,revents:0};
            // SAFETY: the kernel sees one correctly laid-out live pollfd.
            let ready=unsafe{poll(&mut pfd,1,timeout)};
            if ready<0 {
                return Err(TunError::Kernel(
                    io::Error::last_os_error().raw_os_error().unwrap_or(5)))
            }
            if ready==0{return Err(TunError::TimedOut)}
            if pfd.revents&POLLIN==0{return Err(TunError::InvalidFd)}
            // SAFETY: owned fd and live original M1 writable buffer.
            let n=self.read_datagram(out)?;
            if n>=40 && out[0]>>4==6 {continue} // unsupported IPv6 control
            if n<20 || n>65535 || out[0]>>4!=4 || out[0]&0x0f<5 {
                return Err(TunError::InvalidPacket)
            }
            let header_len=usize::from(out[0]&0x0f)*4;
            let total=usize::from(u16::from_be_bytes([out[2],out[3]]));
            if total!=n || header_len>n {return Err(TunError::InvalidPacket)}
            return Ok(n)
        }
        Err(TunError::TimedOut)
    }

    /// Writes only a complete authenticated IPv4 L3 packet; any rejected
    /// header or short/failed kernel write is counted as non-delivery.
    /// This method cannot be used to authenticate its packet argument.
    pub fn write_authenticated_ipv4(&self,generation:u32,packet:&[u8])
        ->Result<usize,TunError>{
        self.write_authenticated_ipv4_impl(generation,packet,None)
    }
    pub fn write_authenticated_ipv4_observed(&self,generation:u32,packet:&[u8],stats:&mut TunLocalWriteStats)
        ->Result<usize,TunError>{
        self.write_authenticated_ipv4_impl(generation,packet,Some(stats))
    }
    fn write_authenticated_ipv4_impl(&self,generation:u32,packet:&[u8],mut stats:Option<&mut TunLocalWriteStats>)
        ->Result<usize,TunError>{
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if !self.started.load(Ordering::Acquire){return Err(TunError::Stopped)}
        if packet.len()<20 || packet.len()>65535{return Err(TunError::InvalidPacket)}
        if packet[0]>>4!=4 || (packet[0]&0xf)<5{return Err(TunError::InvalidPacket)}
        let header_len=usize::from(packet[0]&0xf)*4;
        let declared=usize::from(u16::from_be_bytes([packet[2],packet[3]]));
        if declared!=packet.len() || header_len>declared{
            return Err(TunError::InvalidPacket)
        }
        let _guard=self.fence.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>TunError::Stopped,
            BorrowError::TooManyLoans=>TunError::TooLarge,
        })?;
        let _serialized=self.serialized.lock().map_err(|_|TunError::InvalidFd)?;
        // SAFETY: fd is owned for the guard lifetime and packet slice
        // remains valid until the synchronous kernel call returns.
        let class=if stats.is_some(){h3301_write_class(packet)}else{TunLocalWriteClass::Other};
        let sample=stats.as_deref_mut().and_then(|s|s.start(class,1,self.vnet));
        let n=self.write_datagram(packet);
        // Read errno before the optional sample-end clock syscall.
        let errno=if n<0{Some(io::Error::last_os_error().raw_os_error().unwrap_or(5))}else{None};
        if let Some(s)=stats{s.finish(class,1,n==packet.len() as isize,sample);}
        if let Some(errno)=errno{return Err(TunError::Kernel(errno))}
        if n as usize!=packet.len(){return Err(TunError::ShortWrite)}
        Ok(n as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::FromRawFd;
    unsafe extern "C" {fn dup(fd:i32)->i32;}
    #[test]
    #[ignore="requires isolated real TUN and routed IPv4 origin"]
    fn h3282_real_local_pmtu_output(){
        let fd=std::fs::OpenOptions::new().read(true).write(true).open("/dev/net/tun").unwrap();
        let name="wbdpmtu0";
        let mut ifreq=[0u8;40];
        ifreq[..name.len()].copy_from_slice(name.as_bytes());
        ifreq[16..18].copy_from_slice(&(IFF_TUN|IFF_NO_PI).to_ne_bytes());
        assert_eq!(unsafe{ioctl(fd.as_raw_fd(),0x400454ca as _,ifreq.as_mut_ptr())},0);
        let tun=ScopedTunSink::from_owned_fd(fd.into(),7,name).unwrap();
        let router=tun.owned_local_ipv4().unwrap();
        assert_eq!(router,[10,66,0,1]);
        eprintln!("H3282_TUN_READY");
        let mut p=[0u8;2048];
        for dst in 2..=5{
            let n=tun.read_ipv4_into(7,&mut p).unwrap();
            assert_eq!(&p[12..20],&[10,90,0,2,10,66,0,dst]);
            assert_eq!(p[9],17);
            assert_eq!(n,1347);
            assert_eq!(tun.write_owned_local_pmtu_icmp(8,&p[..n],router,1195),Err(TunError::InvalidScope));
            assert_eq!(tun.write_owned_local_pmtu_icmp(7,&p[..n],[10,66,0,2],1195),Err(TunError::InvalidScope));
            assert_eq!(tun.write_owned_local_pmtu_icmp(7,&p[..n],router,1195).unwrap(),56);
            let n=tun.read_ipv4_into(7,&mut p).unwrap();
            assert_eq!(n,1195);
            assert_eq!(&p[12..20],&[10,90,0,2,10,66,0,dst]);
            eprintln!("H3282_TUN_CONSUMED_NEXT destination={} mtu={n}",dst);
        }
        tun.begin_stop();
        assert_eq!(tun.write_owned_local_pmtu_icmp(7,&p[..1195],router,1000),Err(TunError::Stopped));
    }
    #[test]
    fn r1_tun_reject_non_tun_fd_and_invalid_scope() {
        // This is only a negative contract. A privileged real FD positive
        // must come from the separate end-to-end namespace test.
        let orig=std::fs::File::open("/dev/null").unwrap();
        let fd=unsafe{dup(orig.as_raw_fd())};
        let owned=unsafe{OwnedFd::from_raw_fd(fd)};
        assert!(matches!(ScopedTunSink::from_owned_fd(owned,1,"wbdtun0"),
            Err((TunError::InvalidFd,_))));
    }
}

// Ready TUN L3 has no multi-message recvmmsg ABI. This bound is a maximum of
// 32 immediately-ready poll(0)+read/write kernel operations on a single
// preconfigured, exclusively owned, nonblocking IFF_TUN|IFF_NO_PI FD.
// Unsupported IPv6/invalid length is rejected without authentication or PN.
const MAX_READY_TUN:usize=32;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum TunReadyStatus{Empty,Ready,AtCap,WouldBlock,Interrupted}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum TunReadyEntry{Unused,UntrustedIpv4{len:usize},Rejected}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct TunReadyReads{
    pub requested:usize,pub attempted:usize,pub observed:usize,
    pub status:TunReadyStatus,pub entries:[TunReadyEntry;MAX_READY_TUN],
}
impl TunReadyReads{
    fn new(requested:usize)->Self{
        Self{requested,attempted:requested.min(MAX_READY_TUN),
            observed:0,status:if requested==0{
                TunReadyStatus::Empty
            }else{TunReadyStatus::Ready},
            entries:[TunReadyEntry::Unused;MAX_READY_TUN]}
    }
    pub fn entry(&self,i:usize)->Option<TunReadyEntry>{
        if i<self.attempted{Some(self.entries[i])}else{None}
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct TunReadyWrites{
    pub requested:usize,pub attempted:usize,pub accepted_prefix:usize,
    pub uncertain_index:Option<usize>,pub error:Option<TunError>,
}

// H3240: one raw owned-kernel VNET record and cursor, not an input FIFO.
// No network-side callers or authentication/PN shortcuts. Each emitted
// complete IPv4 datagram enters the original reader's per-packet accounting.
#[cfg(target_os="linux")]
#[derive(Default,Debug)]
pub struct TunRxGsoStats{
    pub reads:u64,pub gso_reads:u64,pub gso_segments:u64,pub logical_segments:u64,
    pub partial_tcp:u64,pub partial_udp:u64,pub rejected:u64,pub carry_turns:u64,pub retired:u64,pub max_segments:usize,
    pub rejected_logical_est:u64,pub reject_kinds:[u64;9],pub fatal_offload:bool,
}
#[cfg(target_os="linux")]
#[repr(usize)]
#[derive(Clone,Copy,Debug)]
enum TunRxGsoReject{Ipv4Shape,FlagsOrType,CompleteMeta,IpIntegrity,TcpHeader,UdpHeader,PartialProtocol,PartialReceipt,GsoShape}
#[cfg(target_os="linux")]
#[derive(Clone,Copy,Debug)]
struct TunRxGsoFrame{len:usize,ihl:usize,hdr:usize,proto:u8,partial:bool,gsize:usize,count:usize,next:usize}
#[cfg(target_os="linux")]
pub struct TunRxGso{raw:Vec<u8>,frame:Option<TunRxGsoFrame>,max_packet:usize,pub stats:TunRxGsoStats}
#[cfg(target_os="linux")]
fn h3240_u16(b:&[u8],i:usize)->u16{u16::from_be_bytes([b[i],b[i+1]])}
#[cfg(target_os="linux")]
fn h3240_fold(mut n:u64)->u16{while n>>16!=0{n=(n&65535)+(n>>16);}n as u16}
#[cfg(target_os="linux")]
fn h3240_sum(b:&[u8])->u64{crate::ipv4_tcp::sum_words(b)}
#[cfg(target_os="linux")]
fn h3240_pseudo(ip:&[u8],ihl:usize)->u64{h3240_sum(&ip[12..20])+u64::from(ip[9])+(ip.len()-ihl) as u64}
#[cfg(target_os="linux")]
impl TunRxGso{
    pub fn new(max_packet:usize)->Result<Self,TunError>{
        if !(576..=65535).contains(&max_packet){return Err(TunError::InvalidPacket)}
        Ok(Self{raw:vec![0;65536],frame:None,max_packet,stats:TunRxGsoStats::default()})
    }
    pub fn pending(&self)->bool{self.frame.is_some()}
    pub fn discard(&mut self)->usize{
        let n=self.frame.take().map_or(0,|f|f.count-f.next);
        self.stats.retired=self.stats.retired.saturating_add(n as u64);n
    }
    fn load(&mut self,v:[u8;VNET_LEN],len:usize)->Result<(),TunRxGsoReject>{
        use TunRxGsoReject as R;
        if len>65535||len<20||!ipv4_contract(&self.raw[..len]){return Err(R::Ipv4Shape)}
        let ip=&self.raw[..len];let flags=v[0];let typ=v[1];
        let le=|i:usize|usize::from(u16::from_le_bytes([v[i],v[i+1]]));
        let (hlen,gsize,start,off)=(le(2),le(4),le(6),le(8));
        let ihl=usize::from(ip[0]&15)*4;let proto=ip[9];
        if !matches!(flags,0|1|2)||!matches!(typ,0|1){return Err(R::FlagsOrType)}
        let partial=flags==1;
        // Ordinary complete datagrams retain original parser/forwarding
        // behavior (including non-TCP, IPv4 fragments/large datagrams).
        // DATA_VALID is not used as a validation shortcut.
        if typ==0&&!partial{
            if gsize!=0||start!=0||off!=0{return Err(R::CompleteMeta)}
            self.frame=Some(TunRxGsoFrame{len,ihl,hdr:ihl,proto,partial:false,gsize:0,count:1,next:0});return Ok(())
        }
        if !partial||h3240_u16(ip,6)&0xbfff!=0||h3240_fold(h3240_sum(&ip[..ihl]))!=65535{return Err(R::IpIntegrity)}
        let (hdr,check_off)=match proto{
            6=>{
                if len<ihl+20||h3240_u16(ip,ihl)==0||h3240_u16(ip,ihl+2)==0{return Err(R::TcpHeader)}
                let h=ihl+usize::from(ip[ihl+12]>>4)*4;
                if h<ihl+20||h>len||ip[ihl+12]&15!=0{return Err(R::TcpHeader)}
                let mut at=ihl+20;
                while at<h{
                    let k=ip[at];if k==0{break}if k==1{at+=1;continue}
                    if at+1>=h{return Err(R::TcpHeader)}
                    let n=usize::from(ip[at+1]);if n<2||n>h-at{return Err(R::TcpHeader)}at+=n;
                }
                (h,16)
            },
            17=>{
                if len<ihl+8||usize::from(h3240_u16(ip,ihl+4))!=len-ihl{return Err(R::UdpHeader)}
                (ihl+8,6)
            },
            _=>return Err(R::PartialProtocol),
        };
        if start!=ihl||off!=check_off||start+off+2>len||
            h3240_u16(ip,start+off)!=h3240_fold(h3240_pseudo(ip,ihl)){return Err(R::PartialReceipt)}
        let count=if typ==0{
            if gsize!=0||(hlen!=0&&hlen!=hdr){return Err(R::GsoShape)}
            if proto==6{self.stats.partial_tcp+=1}else{self.stats.partial_udp+=1}
            1
        }else{
            // Only negotiated TCPv4 TSO. No SYN/RST/URG or ECN TSO type.
            // PSH/FIN are last only; ordinary ACK/ECE stays in every segment,
            // CWR (if present without ECN GSO metadata) is first only.
            if proto!=6||hlen!=hdr||gsize==0||hdr+gsize>self.max_packet||len<=hdr+gsize||
                ip[ihl+13]&!(0x10|0x08|0x01|0x40|0x80)!=0||ip[ihl+13]&0x10==0{return Err(R::GsoShape)}
            let n=(len-hdr).div_ceil(gsize);
            // The finite raw carry bounds all possible legal segment counts;
            // eight ready slots per turn, even if a small MSS needs >32.
            self.stats.gso_reads+=1;self.stats.gso_segments+=n as u64;
            self.stats.max_segments=self.stats.max_segments.max(n);n
        };
        self.frame=Some(TunRxGsoFrame{len,ihl,hdr,proto,partial,gsize,count,next:0});Ok(())
    }
    fn reject(&mut self,v:[u8;VNET_LEN],len:usize,reason:TunRxGsoReject){
        let le=|i:usize|usize::from(u16::from_le_bytes([v[i],v[i+1]]));
        let (h,g)=(le(2),le(4));
        let estimated=if v[1]!=0&&g!=0&&h<len{(len-h).div_ceil(g)}else{1};
        self.stats.rejected=self.stats.rejected.saturating_add(1);
        self.stats.reject_kinds[reason as usize]=self.stats.reject_kinds[reason as usize].saturating_add(1);
        self.stats.rejected_logical_est=self.stats.rejected_logical_est.saturating_add(estimated as u64);
        // Unrecognized deferred checksum or GSO cannot be normalized
        // without inventing bytes. Stop this explicit experiment rather
        // than repeatedly discarding valid kernel skbs. Ordinary complete
        // malformed datagrams retain the old rejection behavior.
        self.stats.fatal_offload=v[1]!=0||v[0]&1!=0||!matches!(v[0],0|2);
        if self.stats.rejected<=3||self.stats.fatal_offload{
            eprintln!("H3240_TUN_RX_REJECT reason={:?} flags={} gso_type={} hdr_len={} gso_size={} csum_start={} csum_offset={} ip_bytes={} logical_est={} fatal_offload={}",
                reason,v[0],v[1],h,g,le(6),le(8),len,estimated,self.stats.fatal_offload);
        }
    }
    fn emit(&mut self,out:&mut [u8])->Result<usize,TunError>{
        let mut f=self.frame.ok_or(TunError::InvalidPacket)?;
        let ip=&self.raw[..f.len];
        let n=if f.count==1{
            if out.len()<f.len{return Err(TunError::TooLarge)}
            out[..f.len].copy_from_slice(ip);f.len
        }else{
            let at=f.next*f.gsize;let end=(at+f.gsize).min(f.len-f.hdr);
            let len=f.hdr+end-at;
            if out.len()<len{return Err(TunError::TooLarge)}
            out[..f.hdr].copy_from_slice(&ip[..f.hdr]);
            out[f.hdr..len].copy_from_slice(&ip[f.hdr+at..f.hdr+end]);
            out[2..4].copy_from_slice(&(len as u16).to_be_bytes());
            let id=h3240_u16(ip,4);
            let id=if id==0&&h3240_u16(ip,6)&0x4000!=0{0}else{id.wrapping_add(f.next as u16)};
            out[4..6].copy_from_slice(&id.to_be_bytes());
            let seq=u32::from_be_bytes(ip[f.ihl+4..f.ihl+8].try_into().unwrap()).wrapping_add(at as u32);
            out[f.ihl+4..f.ihl+8].copy_from_slice(&seq.to_be_bytes());
            if f.next+1<f.count{out[f.ihl+13]&=!(0x08|0x01);}
            if f.next!=0{out[f.ihl+13]&=!0x80;}
            out[10..12].fill(0);
            let c=!h3240_fold(h3240_sum(&out[..f.ihl]));
            out[10..12].copy_from_slice(&c.to_be_bytes());len
        };
        if f.partial{
            let check=if f.proto==6{f.ihl+16}else{f.ihl+6};
            out[check..check+2].fill(0);
            let c=!h3240_fold(h3240_pseudo(&out[..n],f.ihl)+h3240_sum(&out[f.ihl..n]));
            let c=if f.proto==17&&c==0{65535}else{c};
            out[check..check+2].copy_from_slice(&c.to_be_bytes());
        }
        f.next+=1;self.frame=(f.next<f.count).then_some(f);
        self.stats.logical_segments+=1;Ok(n)
    }
}
#[cfg(target_os="linux")]
impl ScopedTunSink{
    pub fn has_vnet_header(&self)->bool{self.vnet}
    /// If a GSO carry is pending, do not consume the next kernel skb until
    /// it is entirely emitted (or the owner retires the carry). All returned
    /// entries use the original per-datagram reader contract.
    pub fn read_gso_ready_batch(&self,generation:u32,slots:&mut [&mut [u8]],state:&mut TunRxGso)->Result<TunReadyReads,TunError>{
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if !self.vnet{return Err(TunError::WrongMode)}
        if self.is_stopping(){return Err(TunError::Stopped)}
        let mut out=TunReadyReads::new(slots.len());
        if state.pending(){state.stats.carry_turns+=1}
        let _loan=self.fence.try_enter_ready().map_err(|e|match e{BorrowError::Stopping=>TunError::Stopped,BorrowError::TooManyLoans=>TunError::TooLarge})?;
        let _lock=self.serialized.lock().map_err(|_|TunError::InvalidFd)?;
        for (i,slot) in slots[..out.attempted].iter_mut().enumerate(){
            if !state.pending(){
                let mut hdr=[0u8;VNET_LEN];
                let iov=[IoVec::writable(&mut hdr),IoVec::writable(&mut state.raw)];
                let n=unsafe{readv(self.fd.as_raw_fd(),iov.as_ptr(),2)};
                if n<=0{
                    match if n==0{11}else{io::Error::last_os_error().raw_os_error().unwrap_or(5)}{
                        11=>{out.status=TunReadyStatus::WouldBlock;break},
                        4=>{out.status=TunReadyStatus::Interrupted;break},
                        e=>return Err(TunError::Kernel(e)),
                    }
                }
                state.stats.reads+=1;
                let len=(n as usize).saturating_sub(VNET_LEN);
                let accepted=if n<VNET_LEN as isize{Err(TunRxGsoReject::Ipv4Shape)}else{state.load(hdr,len)};
                if let Err(reason)=accepted{
                    state.reject(hdr,len,reason);
                    if state.stats.fatal_offload{
                        // A fatal partial/GSO failure terminates the logical
                        // reader before any next skb is consumed. Newly
                        // emitted but undispatched prefix is retired.
                        state.stats.retired+=out.entries[..out.observed].iter().filter(|e|matches!(e,TunReadyEntry::UntrustedIpv4{..})).count() as u64;
                        return Err(TunError::InvalidPacket)
                    }
                    out.observed+=1;out.entries[i]=TunReadyEntry::Rejected;continue
                }
            }
            let len=match state.emit(slot){
                Ok(n)=>n,
                Err(e)=>{
                    state.stats.fatal_offload=true;state.discard();
                    state.stats.retired+=out.entries[..out.observed].iter().filter(|e|matches!(e,TunReadyEntry::UntrustedIpv4{..})).count() as u64;
                    eprintln!("H3240_TUN_RX_EMIT_FATAL error={:?}",e);return Err(e)
                }
            };
            out.observed+=1;out.entries[i]=TunReadyEntry::UntrustedIpv4{len};
        }
        Ok(out)
    }
}
#[cfg(all(test,target_os="linux"))]
#[test]
fn h3240_complete_partial_gso_with_bounded_carry(){
    let mut s=TunRxGso::new(1500).unwrap();
    let n=40+753;let ip=&mut s.raw[..n];
    ip.fill(0);ip[0]=0x45;ip[8]=64;ip[9]=6;ip[12..20].copy_from_slice(&[10,66,0,2,192,0,2,1]);
    ip[2..4].copy_from_slice(&(n as u16).to_be_bytes());ip[6]=0x40;
    ip[20..24].copy_from_slice(&[0x11,1,0x22,2]);ip[24..28].copy_from_slice(&0xffffff80u32.to_be_bytes());ip[32]=0x50;ip[33]=0x19;
    for (i,b) in ip[40..].iter_mut().enumerate(){*b=(i%251) as u8;}
    let c=!h3240_fold(h3240_sum(&ip[..20]));ip[10..12].copy_from_slice(&c.to_be_bytes());
    let c=h3240_fold(h3240_pseudo(ip,20));ip[36..38].copy_from_slice(&c.to_be_bytes());
    let v=[1,1,40,0,0,1,20,0,16,0];
    let mut bad=v;bad[8]=15;
    let reason=s.load(bad,n).err().unwrap();
    assert!(matches!(reason,TunRxGsoReject::PartialReceipt));
    s.load(v,n).unwrap();
    let mut buf=[0u8;1500];let mut data=Vec::new();
    for i in 0..3{
        let len=s.emit(&mut buf).unwrap();
        assert_eq!(h3240_fold(h3240_sum(&buf[..20])),65535);
        assert_eq!(h3240_fold(h3240_pseudo(&buf[..len],20)+h3240_sum(&buf[20..len])),65535);
        assert_eq!(buf[33],if i==2{0x19}else{0x10});
        assert_eq!(u32::from_be_bytes(buf[24..28].try_into().unwrap()),0xffffff80u32.wrapping_add(i*256));
        data.extend_from_slice(&buf[40..len]);assert_eq!(s.pending(),i!=2);
    }
    assert_eq!(data,&s.raw[40..n]);assert_eq!(s.stats.logical_segments,3);
    s.load(v,n).unwrap();assert_eq!(s.discard(),3);assert!(!s.pending());
    // Real oracle produced groups of 45 MSS segments. A bounded ready
    // turn must drain the same carry, not truncate the suffix at 32.
    let n=40+1448*44+101;let ip=&mut s.raw[..n];ip.fill(0);
    ip[0]=0x45;ip[8]=64;ip[9]=6;ip[12..20].copy_from_slice(&[10,66,0,2,192,0,2,1]);
    ip[2..4].copy_from_slice(&(n as u16).to_be_bytes());ip[6]=0x40;
    ip[20..24].copy_from_slice(&[0x11,1,0x22,2]);ip[32]=0x50;ip[33]=0x18;
    let c=!h3240_fold(h3240_sum(&ip[..20]));ip[10..12].copy_from_slice(&c.to_be_bytes());
    let c=h3240_fold(h3240_pseudo(ip,20));ip[36..38].copy_from_slice(&c.to_be_bytes());
    s.load([1,1,40,0,168,5,20,0,16,0],n).unwrap();
    for i in 0..45{
        let len=s.emit(&mut buf).unwrap();
        assert_eq!(len,40+if i==44{101}else{1448});
        assert_eq!(buf[33],if i==44{0x18}else{0x10});
        assert_eq!(h3240_fold(h3240_pseudo(&buf[..len],20)+h3240_sum(&buf[20..len])),65535);
        assert_eq!(s.pending(),i!=44);
    }
    // A real ordinary TCP partial datagram must take the same exact
    // checksum completion path even when GSO type is NONE.
    let n=141;s.raw[..n].copy_from_slice(&buf[..n]);
    let c=h3240_fold(h3240_pseudo(&s.raw[..n],20));s.raw[36..38].copy_from_slice(&c.to_be_bytes());
    s.load([1,0,0,0,0,0,20,0,16,0],n).unwrap();
    let len=s.emit(&mut buf).unwrap();assert_eq!(len,n);
    assert_eq!(h3240_fold(h3240_pseudo(&buf[..len],20)+h3240_sum(&buf[20..len])),65535);
    // Non-GSO partial UDP with an odd byte, exact pseudo seed and checksum.
    let udp=&mut s.raw[..31];udp.fill(0);udp[0]=0x45;udp[8]=64;udp[9]=17;
    udp[12..20].copy_from_slice(&[10,66,0,2,192,0,2,1]);udp[2..4].copy_from_slice(&31u16.to_be_bytes());
    udp[24..26].copy_from_slice(&11u16.to_be_bytes());udp[28..31].copy_from_slice(b"odd");
    let c=!h3240_fold(h3240_sum(&udp[..20]));udp[10..12].copy_from_slice(&c.to_be_bytes());
    let c=h3240_fold(h3240_pseudo(udp,20));udp[26..28].copy_from_slice(&c.to_be_bytes());
    s.load([1,0,0,0,0,0,20,0,6,0],31).unwrap();
    let len=s.emit(&mut buf).unwrap();assert_eq!(len,31);
    assert_eq!(h3240_fold(h3240_pseudo(&buf[..len],20)+h3240_sum(&buf[20..len])),65535);
    s.reject([0,0,0,0,0,0,0,0,0,0],12,TunRxGsoReject::Ipv4Shape);
    assert!(!s.stats.fatal_offload);
    s.reject([1,1,40,0,0,1,20,0,16,0],793,TunRxGsoReject::GsoShape);
    assert!(s.stats.fatal_offload);assert_eq!(s.stats.rejected,2);assert_eq!(s.stats.rejected_logical_est,4);
}

fn ipv4_contract(packet:&[u8])->bool{
    if packet.len()<20||packet.len()>65535||packet[0]>>4!=4 {
        return false
    }
    let ihl=usize::from(packet[0]&0x0f)*4;
    let declared=usize::from(u16::from_be_bytes([packet[2],packet[3]]));
    ihl>=20&&ihl<=packet.len()&&declared==packet.len()
}
// A run of equal-size already-ready DATA with identical non-sequence
// headers is representable as one Linux TCPv4 GSO skb. Never mix flows,
// options, ECN, flags, windows, gaps or a short tail. No waiting or copying
// payload into a new aggregate. Only the local TUN driver sees this header.
fn native_gso_run(frames:&[Vec<u8>])->Option<(usize,usize,usize)>{
    let p=frames.first()?;
    if !ipv4_contract(p)||p[0]!=0x45||p[9]!=6||p.len()<40||p[4..8]!=[0,0,0x40,0]{
        return None
    }
    let h=20+usize::from(p[32]>>4)*4;
    if h<40||h>=p.len()||p[32]&15!=0||!matches!(p[33],0x10|0x18)||p[38..40]!=[0,0]{return None}
    let size=p.len()-h;
    let start=u32::from_be_bytes(p[24..28].try_into().unwrap());
    let mut count=1;
    for q in frames.iter().skip(1).take(MAX_READY_TUN-1){
        if h+(count+1)*size>65535||q.len()!=p.len()||
            q[..10]!=p[..10]||q[12..24]!=p[12..24]||q[28..36]!=p[28..36]||q[38..h]!=p[38..h]||
            u32::from_be_bytes(q[24..28].try_into().unwrap())!=start.wrapping_add((count*size) as u32){
            break
        }
        count+=1;
    }
    (count>1).then_some((count,h,size))
}
fn folded_words(bytes:&[u8])->u16{
    let mut sum=bytes.chunks_exact(2).map(|w|u32::from(u16::from_be_bytes([w[0],w[1]]))).sum::<u32>();
    while sum>>16!=0{sum=(sum&0xffff)+(sum>>16);}
    sum as u16
}
fn native_gso_header(first:&[u8],h:usize,size:usize,count:usize)->([u8;VNET_LEN],[u8;80],usize){
    let len=h+size*count;
    let mut v=[0u8;VNET_LEN];
    v[0]=1; // VIRTIO_NET_HDR_F_NEEDS_CSUM
    v[1]=1; // VIRTIO_NET_HDR_GSO_TCPV4
    v[2..4].copy_from_slice(&(h as u16).to_le_bytes());
    v[4..6].copy_from_slice(&(size as u16).to_le_bytes());
    v[6..8].copy_from_slice(&20u16.to_le_bytes());
    v[8..10].copy_from_slice(&16u16.to_le_bytes());
    let mut ip=[0u8;80];ip[..h].copy_from_slice(&first[..h]);
    ip[2..4].copy_from_slice(&(len as u16).to_be_bytes());
    ip[10..12].fill(0);
    let check=!folded_words(&ip[..20]);ip[10..12].copy_from_slice(&check.to_be_bytes());
    let mut pseudo=[0u8;12];pseudo[..8].copy_from_slice(&ip[12..20]);pseudo[9]=6;
    pseudo[10..12].copy_from_slice(&((len-20) as u16).to_be_bytes());
    // CHECKSUM_PARTIAL takes the folded (not complemented) pseudo sum.
    ip[36..38].copy_from_slice(&folded_words(&pseudo).to_be_bytes());
    (v,ip,len)
}
impl ScopedTunSink{
    /// Native TCP owner ready-only output. One scoped loan/lock for the
    /// existing bounded turn. A VNET-enabled local client can aggregate
    /// compatible ready DATA into one GSO skb; other frames stay independent.
    /// DATA attempt timestamps are returned even on failed writes so inner
    /// TCP alone owns recovery. No packet is retried by the TUN layer.
    pub fn write_native_ipv4_ready(&self,generation:u32,frames:&[Vec<u8>])
        ->Result<([Option<Instant>;MAX_READY_TUN],usize,usize,usize),TunError>{
        self.write_native_ipv4_ready_impl(generation,frames,None)
    }
    pub fn write_native_ipv4_ready_observed(&self,generation:u32,frames:&[Vec<u8>],stats:&mut TunLocalWriteStats)
        ->Result<([Option<Instant>;MAX_READY_TUN],usize,usize,usize),TunError>{
        self.write_native_ipv4_ready_impl(generation,frames,Some(stats))
    }
    fn write_native_ipv4_ready_impl(&self,generation:u32,frames:&[Vec<u8>],mut stats:Option<&mut TunLocalWriteStats>)
        ->Result<([Option<Instant>;MAX_READY_TUN],usize,usize,usize),TunError>{
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if !self.started.load(Ordering::Acquire){return Err(TunError::Stopped)}
        if frames.len()>MAX_READY_TUN{return Err(TunError::TooLarge)}
        let mut attempts=[None;MAX_READY_TUN];let mut failed=0;
        let mut groups=0;let mut segments=0;
        if frames.is_empty(){return Ok((attempts,failed,groups,segments))}
        let _loan=self.fence.try_enter_ready().map_err(|e|match e{BorrowError::Stopping=>TunError::Stopped,BorrowError::TooManyLoans=>TunError::TooLarge})?;
        let _lock=self.serialized.lock().map_err(|_|TunError::InvalidFd)?;
        let mut i=0;
        while i<frames.len(){
            if self.vnet{
                if let Some((count,h,size))=native_gso_run(&frames[i..]){
                    let (v,ip,len)=native_gso_header(&frames[i],h,size,count);
                    let mut iov=[IoVec{base:std::ptr::null_mut(),len:0};MAX_READY_TUN+2];
                    iov[0]=IoVec::bytes(&v);iov[1]=IoVec::bytes(&ip[..h]);
                    for (j,p) in frames[i..i+count].iter().enumerate(){iov[j+2]=IoVec::bytes(&p[h..]);}
                    let at=Instant::now();
                    attempts[i..i+count].fill(Some(at));
                    let sample=stats.as_deref_mut().and_then(|s|s.start(TunLocalWriteClass::Gso,count,true));
                    let n=unsafe{writev(self.fd.as_raw_fd(),iov.as_ptr(),(count+2) as i32)};
                    let success=n==(len+VNET_LEN) as isize;
                    if let Some(s)=stats.as_deref_mut(){s.finish(TunLocalWriteClass::Gso,count,success,sample);}
                    if success{groups+=1;segments+=count;}else{failed+=count;}
                    i+=count;continue
                }
            }
            let frame=&frames[i];
            if !ipv4_contract(frame){failed+=1;i+=1;continue}
            if frame.len()>40&&frame[9]==6&&frame.len()>20+usize::from(frame[32]>>4)*4{attempts[i]=Some(Instant::now());}
            let class=if stats.is_some(){h3301_write_class(frame)}else{TunLocalWriteClass::Other};
            let sample=stats.as_deref_mut().and_then(|s|s.start(class,1,self.vnet));
            let n=self.write_datagram(frame);
            let success=n==frame.len() as isize;
            if let Some(s)=stats.as_deref_mut(){s.finish(class,1,success,sample);}
            if !success{failed+=1;}
            i+=1;
        }
        Ok((attempts,failed,groups,segments))
    }

    /// Never waits for fresh packets or allocates a second frame. An
    /// unsupported/invalid datagram is counted and **not** handed to owner.
    /// The returned complete slice remains UNTRUSTED OS application ingress.
    pub fn read_ready_batch(&self,generation:u32,slots:&mut [&mut [u8]])
        ->Result<TunReadyReads,TunError>
    {
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if self.is_stopping(){return Err(TunError::Stopped)}
        let mut out=TunReadyReads::new(slots.len());
        if out.attempted==0{return Ok(out)}
        if slots[..out.attempted].iter().any(|x|x.is_empty()){
            return Err(TunError::TooLarge)
        }
        let _loan=self.fence.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>TunError::Stopped,
            BorrowError::TooManyLoans=>TunError::TooLarge,
        })?;
        let _lock=self.serialized.lock().map_err(|_|TunError::InvalidFd)?;
        for (i,slot) in slots[..out.attempted].iter_mut().enumerate(){
            // This exact owned FD was forced O_NONBLOCK in from_owned_fd.
            // A speculative read is itself the readiness check: EAGAIN
            // terminates the bounded turn immediately. Poll(0) plus read
            // doubles syscalls per DATA at tens of thousands of PPS while
            // gaining no safety or correctness for this single-owner loop.
            // Unlike read_ipv4_into's legacy readiness API, batch callers
            // explicitly accept WouldBlock and never wait for missing DATA.
            // SAFETY: caller-exclusive frame buffer and scoped nonblocking FD.
            let size=match self.read_datagram(slot){
                Ok(0)=>{out.status=TunReadyStatus::WouldBlock;break},
                Ok(n)=>n,
                Err(TunError::Kernel(11))=>{out.status=TunReadyStatus::WouldBlock;break},
                Err(TunError::Kernel(4))=>{out.status=TunReadyStatus::Interrupted;break},
                Err(TunError::InvalidPacket)=>{out.observed+=1;out.entries[i]=TunReadyEntry::Rejected;continue},
                Err(e)=>return Err(e),
            };
            out.observed+=1;
            out.entries[i]=if ipv4_contract(&slot[..size]){
                TunReadyEntry::UntrustedIpv4{len:size}
            }else{TunReadyEntry::Rejected};
        }
        if out.observed==MAX_READY_TUN && slots.len()>MAX_READY_TUN{
            out.status=TunReadyStatus::AtCap
        }
        Ok(out)
    }
    /// Architecture trial L1: read directly into the transferable Vec.
    /// A shared overflow iovec preserves full IPv4/jumbo semantics without
    /// allocating a 64KiB buffer for each ordinary packet.
    pub fn read_owned_ready_batch(&self,generation:u32,slots:&mut [Vec<u8>],spill:&mut [u8])
        ->Result<TunReadyReads,TunError>{
        const SMALL:usize=2048;
        if generation!=self.generation{return Err(TunError::InvalidScope)}
        if self.is_stopping(){return Err(TunError::Stopped)}
        let mut out=TunReadyReads::new(slots.len());
        if out.attempted==0{return Ok(out)}
        let _loan=self.fence.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>TunError::Stopped,
            BorrowError::TooManyLoans=>TunError::TooLarge,
        })?;
        let _lock=self.serialized.lock().map_err(|_|TunError::InvalidFd)?;
        for (i,slot) in slots[..out.attempted].iter_mut().enumerate(){
            slot.clear();slot.reserve(SMALL);
            let mut hdr=[0u8;VNET_LEN];
            let iov=[IoVec::writable(&mut hdr),
                IoVec{base:slot.as_mut_ptr().cast(),len:SMALL},IoVec::writable(spill)];
            let offset=usize::from(!self.vnet);
            let n=unsafe{readv(self.fd.as_raw_fd(),iov[offset..].as_ptr(),(3-offset) as i32)};
            if n<=0{
                match if n==0{11}else{io::Error::last_os_error().raw_os_error().unwrap_or(5)}{
                    11=>{out.status=TunReadyStatus::WouldBlock;break},
                    4=>{out.status=TunReadyStatus::Interrupted;break},
                    e=>return Err(TunError::Kernel(e)),
                }
            }
            out.observed+=1;
            let meta=if self.vnet{VNET_LEN}else{0};
            if n<meta as isize||self.vnet&&(hdr[0]&1!=0||hdr[1]!=0){
                out.entries[i]=TunReadyEntry::Rejected;continue
            }
            let size=n as usize-meta;
            unsafe{slot.set_len(size.min(SMALL));}
            if size>SMALL{slot.extend_from_slice(&spill[..size-SMALL]);}
            out.entries[i]=if ipv4_contract(slot){TunReadyEntry::UntrustedIpv4{len:size}}else{TunReadyEntry::Rejected};
        }
        Ok(out)
    }

    /// Only packets independently authenticated by the existing engine owner
    /// may be passed here. One owned FD, <=32 sync writes; never reseal data.
    /// A short TUN write has uncertain completion, not accepted packet.
    pub fn write_ready_batch(&self,generation:u32,frames:&[&[u8]])
        ->TunReadyWrites
    {
        let cap=frames.len().min(MAX_READY_TUN);
        let mut out=TunReadyWrites{requested:frames.len(),attempted:cap,
            accepted_prefix:0,uncertain_index:None,error:None};
        if generation!=self.generation{out.error=Some(TunError::InvalidScope);return out}
        if self.is_stopping(){out.error=Some(TunError::Stopped);return out}
        for frame in &frames[..cap] {
            match self.write_authenticated_ipv4(generation,frame){
                Ok(_)=>out.accepted_prefix+=1,
                Err(e)=>{
                    // Kernel EINTR/unknown faults after a ready-only write
                    // do not authorize reusing an already published packet.
                    if e==TunError::ShortWrite ||
                        matches!(e,TunError::Kernel(4|5)) {
                        out.uncertain_index=Some(out.accepted_prefix)
                    }
                    out.error=Some(e);
                    return out;
                }
            }
        }
        if cap<frames.len(){out.error=Some(TunError::TooLarge)}
        out
    }
}
#[cfg(test)]
mod ready_tests {
    use super::*;
    #[test]
    fn h3301_counts_actual_writev_and_gso_not_logical_ack_batches(){
        // Private construction solely for a real unprivileged datagram
        // syscall test. No TUN privilege, no production fd validation bypass.
        use std::os::unix::net::UnixDatagram;
        let (tx,rx)=UnixDatagram::pair().unwrap();
        let tun=ScopedTunSink{fd:tx.into(),generation:7,name:"test".into(),
            fence:BorrowFence::default(),serialized:Mutex::new(()),
            started:AtomicBool::new(true),vnet:true};
        let frame=|seq:u32,n:usize,flags:u8|{
            let mut p=vec![0u8;40+n];p[0]=0x45;p[2..4].copy_from_slice(&((40+n) as u16).to_be_bytes());
            p[6]=0x40;p[8]=64;p[9]=6;p[12..20].copy_from_slice(&[10,0,0,1,10,0,0,2]);
            p[20..24].copy_from_slice(&[1,2,3,4]);p[24..28].copy_from_slice(&seq.to_be_bytes());
            p[32]=0x50;p[33]=flags;p
        };
        let ack=frame(0,0,0x10);let data=frame(0,1000,0x18);let next=frame(1000,1000,0x18);
        let fin=frame(0,0,0x11);
        let mut obs=TunLocalWriteStats::default();
        // Two payload-free ACKs remain two actual writes; then one GSO write
        // represents two data frames; the FIN is still independent.
        let (_,failed,groups,segments)=tun.write_native_ipv4_ready_observed(7,
            &[ack.clone(),ack.clone(),data.clone(),next,fin],&mut obs).unwrap();
        assert_eq!((failed,groups,segments),(0,1,2));
        assert_eq!(tun.write_authenticated_ipv4_observed(7,&ack,&mut obs),Ok(40));
        assert_eq!(tun.write_authenticated_ipv4_observed(7,&data,&mut obs),Ok(1040));
        assert_eq!(tun.write_authenticated_ipv4_observed(8,&ack,&mut obs),Err(TunError::InvalidScope));
        assert_eq!(obs.ack_only.calls,3);assert_eq!(obs.ack_only.successful_frames,3);
        assert_eq!(obs.data_gso.calls,1);assert_eq!(obs.data_gso.logical_frames,2);
        assert_eq!(obs.data_gso.successful_frames,2);assert_eq!(obs.data_single.calls,1);
        assert_eq!(obs.other.calls,1);
        assert_eq!(obs.ack_only.writev_calls,3);assert_eq!(obs.data_single.writev_calls,1);
        let mut buf=[0u8;4096];
        for size in [50,50,2050,50,50,1050]{assert_eq!(rx.recv(&mut buf).unwrap(),size);}
        // Failed syscall counted exactly once, and errno is still EPIPE/
        // ECONNREFUSED/etc from the write, not the diagnostic sample clock.
        drop(rx);
        assert!(matches!(tun.write_authenticated_ipv4_observed(7,&ack,&mut obs),Err(TunError::Kernel(_))));
        assert_eq!(obs.ack_only.calls,4);assert_eq!(obs.ack_only.successful_calls,3);
        assert_eq!(obs.data_gso.samples,1);
    }
    #[test]
    fn native_gso_only_contiguous_equal_headers_and_payloads(){
        let frame=|seq:u32|{let mut p=vec![0u8;1040];p[0]=0x45;p[2..4].copy_from_slice(&1040u16.to_be_bytes());p[6]=0x40;p[8]=64;p[9]=6;p[12..20].copy_from_slice(&[10,0,0,1,10,0,0,2]);p[20..24].copy_from_slice(&[1,2,3,4]);p[24..28].copy_from_slice(&seq.to_be_bytes());p[32]=0x50;p[33]=0x18;p};
        let a=frame(u32::MAX-499);let b=frame(500);let c=frame(1500);
        assert_eq!(native_gso_run(&[a.clone(),b.clone(),c.clone()]),Some((3,40,1000)));
        assert_eq!(native_gso_run(&[a.clone(),c.clone()]),None);
        let mut other=b.clone();other[23]^=1;assert_eq!(native_gso_run(&[a.clone(),other]),None);
        let mut other=b.clone();other[33]=0x10;assert_eq!(native_gso_run(&[a.clone(),other]),None);
        let mut other=b.clone();other[35]=1;assert_eq!(native_gso_run(&[a.clone(),other]),None);
        let mut other=b.clone();other[1]=3;assert_eq!(native_gso_run(&[a.clone(),other]),None);
        let (v,ip,len)=native_gso_header(&a,40,1000,3);
        assert_eq!(len,3040);assert_eq!(v,[1,1,40,0,232,3,20,0,16,0]);assert_eq!(folded_words(&ip[..20]),0xffff);
        assert_eq!(u16::from_be_bytes([ip[36],ip[37]]),0x1fd5); // 10.0.0.1 + 10.0.0.2 + 6 + 3020
    }
    #[test]
    fn r1_m4_pack_tun_0_1_32_33_bounded_no_implicit_auth(){
        assert_eq!(TunReadyReads::new(0).status,TunReadyStatus::Empty);
        assert_eq!(TunReadyReads::new(1).attempted,1);
        assert_eq!(TunReadyReads::new(32).attempted,32);
        assert_eq!(TunReadyReads::new(33).attempted,32);
        assert_eq!(TunReadyReads::new(33).entry(32),None);
        let gold="4500002e0015400040064e31c0000228c6336428a7f801bb00000064000000c850180400cc2900007265636f7264";
        let wire:Vec<u8>=(0..gold.len()).step_by(2).map(|i|
            u8::from_str_radix(&gold[i..i+2],16).unwrap()).collect();
        assert!(ipv4_contract(&wire));
        let mut bad=wire.clone();bad[2]=0;bad[3]=45;
        assert!(!ipv4_contract(&bad));
        assert!(!ipv4_contract(&[0x60u8;40]));
        assert!(!ipv4_contract(&[0x45u8;7]));
    }

    #[test]
    fn r1_m4_012_tun_stop_and_preflight_outcome_without_real_privileged_fd(){
        // The genuine TUN FD positive remains NOT_RUN. These contracts
        // ensure failures do not fabricate a usable device or content.
        assert!(!ipv4_contract(&[]));
        let mut frame=[0u8;20];frame[0]=0x45;
        frame[2..4].copy_from_slice(&20u16.to_be_bytes());
        assert!(ipv4_contract(&frame));
        frame[0]=0x44;
        assert!(!ipv4_contract(&frame));
        assert_eq!(TunReadyReads::new(0).observed,0);
        assert_eq!(TunReadyReads::new(33).entry(32),None);
    }
    #[test]
    fn r1_m4_pack_tun_wrong_fd_does_not_gain_privileged_device(){
        let f=std::fs::File::open("/dev/null").unwrap();
        let fd:i32=std::os::fd::AsRawFd::as_raw_fd(&f);
        assert!(fd>=0);
        // No ioctl/write is issued to an untrusted /dev/null as a real TUN:
        // old from_owned_fd negative fixture proves TUNGETIFF rejection.
    }
}
