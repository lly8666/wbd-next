//! Linux x86_64/aarch64 IPv4/TCP raw TX and packet-level native M4 RX for an already authenticated V4 owner.
//! Sends original immutable M1 FrozenRecord via normal ipv4_tcp::build.
//! No TLS keys/cold auth/Go readiness in this driver. Owned Linux raw fd
//! needs CAP_NET_RAW and exact interface bound by kernel SO_BINDTODEVICE.
//! STOP fences synchronously borrowed record until kernel copy completes.
//! Kernel acceptance is NOT remote peer ACK or application delivery.
#![cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::ffi::{c_int,c_void,CString};
use std::io;
use std::net::{IpAddr,Ipv4Addr,Ipv6Addr};
use std::os::fd::{FromRawFd,AsRawFd,OwnedFd};
use std::sync::{Arc,Mutex,OnceLock,Weak,atomic::{AtomicBool,AtomicU64,Ordering}};
use std::os::unix::fs::MetadataExt;
use std::collections::BTreeMap;
use std::time::{Instant,Duration};
use crate::r1::{BorrowFence,BorrowError,StopResult};
use crate::{TxBatchOutcome,TxError};
use crate::linux_batch::{self,KernelSendReport,KernelSendSignal};
use crate::linux_rx_batch::{self,RxEntry,RxStatus};
use crate::linux_packet_preflight::{interface_index,observe_interface_mtu};
use crate::linux_mtu_scope::{ScopedRouteBudget,BudgetError};
use crate::ipv4_tcp::{self,Ipv4Tuple,Presentation,PacketPersona};
use crate::ipv6_tcp::{self,Ipv6Tuple};
use crate::rx_ipv4_tcp::{parse_data_packet_fast,parse_ack_packet,TrustedRx,RxError};
use wbd_types::buffer_contract::FrozenRecordHandle;

// Local sampled driver cost, independent of receipt semantics. Scope
// only measures actual existing work; default off avoids extra clocks.
mod driver_probe{
    use super::{Instant,OnceLock,RawTimespec,clock_gettime};
    use std::cell::{Cell,RefCell};
    #[derive(Clone,Copy)]
    pub(super) enum Stage{RouteLock,Header,EndpointLock,Precheck,Copy,CqReap,Kick,Publish,RawSubmit}
    const N:usize=9;
    const NAMES:[&str;N]=["route_lock","header_checksum","endpoint_lock","frame_precheck","umem_copy_descriptor","cq_reap","kick_syscall","publish_release","raw_submit"];
    #[derive(Clone,Copy,Default)]struct Stat{calls:u64,inputs:u64,outputs:u64,samples:u64,cpu:u64,wall:u64,max_wall:u64}
    thread_local!{static TOTAL:RefCell<[Stat;N]>=RefCell::new([Stat::default();N]);static LAST:Cell<Option<Instant>>=Cell::new(None);}
    fn enabled()->bool{static ENABLED:OnceLock<bool>=OnceLock::new();*ENABLED.get_or_init(||cfg!(target_os="linux")&&std::env::var_os("WBD_H3182_DRIVER_PROFILE").as_deref()==Some(std::ffi::OsStr::new("1")))}
    pub(super) fn cpu_ns()->u64{let mut ts=RawTimespec{sec:0,nsec:0};if unsafe{clock_gettime(3,&mut ts)}!=0{return 0} (ts.sec.max(0) as u64).saturating_mul(1_000_000_000).saturating_add(ts.nsec.max(0) as u64)}
    pub(super) struct Scope{idx:Option<usize>,start:Option<(Instant,u64)>,outputs:usize}
    impl Scope{
        pub(super) fn new(stage:Stage,inputs:usize)->Self{
            if !enabled(){return Self{idx:None,start:None,outputs:0}}
            let idx=stage as usize;
            let sample=TOTAL.with(|t|{let mut t=t.borrow_mut();let s=&mut t[idx];s.calls+=1;s.inputs+=inputs as u64;let n=s.calls-1;n&31==((n>>5).wrapping_mul(13)&31)});
            Self{idx:Some(idx),start:sample.then(||(Instant::now(),cpu_ns())),outputs:0}
        }
        pub(super) fn finish(mut self,outputs:usize){self.outputs=outputs;}
    }
    impl Drop for Scope{
        fn drop(&mut self){let Some(idx)=self.idx else{return};let cost=self.start.take().map(|(at,cpu)|(at.elapsed().as_nanos().min(u128::from(u64::MAX))as u64,cpu_ns().saturating_sub(cpu)));
            TOTAL.with(|t|{let mut t=t.borrow_mut();let s=&mut t[idx];s.outputs+=self.outputs as u64;if let Some((wall,cpu))=cost{s.samples+=1;s.wall+=wall;s.cpu+=cpu;s.max_wall=s.max_wall.max(wall);}});
        }
    }
    pub(super) fn report(role:&str,generation:u32,phase:&str,thread_cpu:u64){
        if !enabled(){return}
        if phase=="live"{let now=Instant::now();if !LAST.with(|l|{if l.get().is_none_or(|at|now.duration_since(at)>=std::time::Duration::from_secs(1)){l.set(Some(now));true}else{false}}){return}}
        let clock=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        TOTAL.with(|t|for (name,s) in NAMES.iter().zip(t.borrow().iter()){if s.calls!=0{eprintln!("H3182_DRIVER_STAGE role={} generation={} phase={} clock_ns={} thread_cpu_ns={} stage={} calls={} inputs={} outputs={} samples={} wall_ns={} cpu_ns={} max_wall_ns={}",role,generation,phase,clock,thread_cpu,name,s.calls,s.inputs,s.outputs,s.samples,s.wall,s.cpu,s.max_wall);}});
    }
}
pub fn report_driver_profile(role:&str,generation:u32,phase:&str,thread_cpu:u64){driver_probe::report(role,generation,phase,thread_cpu);}

const AF_INET:c_int=2;
const AF_INET6:c_int=10;
const AF_PACKET:c_int=17;
const SOCK_DGRAM:c_int=2;
const ETH_P_IP:u16=0x0800;
const ETH_P_IPV6:u16=0x86dd;
const SOCK_RAW:c_int=3;
const SOCK_NONBLOCK:c_int=0x800;
const SOCK_CLOEXEC:c_int=0x80000;
const IPPROTO_RAW:c_int=255;
const IPPROTO_TCP:c_int=6;
const POLLIN:i16=1;
const POLLOUT:i16=4;
const POLLERR:i16=8;
const POLLHUP:i16=16;
const POLLNVAL:i16=32;
#[repr(C)]
struct PollFd{fd:c_int,events:i16,revents:i16}
const IPPROTO_IP:c_int=0;
const IPPROTO_IPV6:c_int=41;
const IP_HDRINCL:c_int=3;
const IPV6_HDRINCL:c_int=36;
const SOL_SOCKET:c_int=1;
const SO_BINDTODEVICE:c_int=25;
const SO_ATTACH_FILTER:c_int=26;
const SO_RCVBUF:c_int=8;
const SO_SNDBUF:c_int=7;
const SO_PRIORITY:c_int=12;
const SIOCOUTQ:u64=0x5411;
const SO_TXTIME:c_int=61;
#[repr(C)]
struct RawTxtime{clockid:c_int,flags:u32}
#[repr(C)]
struct RawTimespec{sec:i64,nsec:i64}
// Linux doubles a SO_RCVBUF request for bookkeeping; 4 MiB requested
// yields up to 8 MiB effective per owned raw RX socket, capped by rmem_max.
// A 4 MiB request is ~20x the observed 212,992-byte guest default. This is
// NOT a global sysctl change, and it never changes qdisc fq600 or FEC pools.
const RAW_RX_RCVBUF_REQUEST_BYTES:c_int=4*1024*1024;
const RAW_RX_RCVBUF_EFFECTIVE_CEILING_BYTES:c_int=8*1024*1024;
// Linux classic BPF instruction ABI. Kernel copies this short program at setsockopt.
#[repr(C)]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct SockFilter{code:u16,jt:u8,jf:u8,k:u32}
#[repr(C)]
struct SockFprog{len:u16,filter:*const SockFilter}
const MSG_DONTWAIT:c_int=0x40;
#[repr(C)]
struct SockAddrIn {
    family:u16, port:u16, ip_be:u32, zero:[u8;8],
}
#[repr(C)]
struct SockAddrIn6{
    family:u16,port:u16,flowinfo:u32,ip:[u8;16],scope:u32,
}
impl SockAddrIn6{
    fn raw(ip:Ipv6Addr,index:u32)->Self{
        Self{family:AF_INET6 as u16,port:0,flowinfo:0,ip:ip.octets(),
            scope:if ip.is_unicast_link_local(){index}else{0}}
    }
}
// Linux sockaddr_ll (20B), bound to the exact underlay device and IPv4 ethertype.
// AF_PACKET/SOCK_DGRAM presents L3 directly, with no Ethernet header copy.
#[repr(C)]
struct SockAddrLl {
    family:u16,protocol:u16,ifindex:c_int,hatype:u16,
    pkttype:u8,halen:u8,address:[u8;8],
}
unsafe extern "C" {
    fn socket(domain:c_int,typ:c_int,proto:c_int)->c_int;
    fn clock_gettime(clock:c_int,value:*mut RawTimespec)->c_int;
    fn bind(fd:c_int,addr:*const c_void,len:u32)->c_int;
    fn setsockopt(fd:c_int,level:c_int,opt:c_int,value:*const c_void,len:u32)->c_int;
    fn getsockopt(fd:c_int,level:c_int,opt:c_int,value:*mut c_void,len:*mut u32)->c_int;
    fn poll(fds:*mut PollFd,nfds:usize,timeout:c_int)->c_int;
    #[cfg(target_os="linux")]
    fn ioctl(fd:c_int,request:u64,result:*mut c_int)->c_int;
    // Bionic defines the ioctl request as int, unlike glibc's unsigned long.
    #[cfg(target_os="android")]
    fn ioctl(fd:c_int,request:c_int,...)->c_int;
    #[cfg(not(target_os="android"))]
    fn recvfrom(fd:c_int,bytes:*mut c_void,len:usize,flags:c_int,
        src:*mut c_void,addr_len:*mut u32)->isize;
    fn sendto(fd:c_int,bytes:*const c_void,len:usize,flags:c_int,
        dst:*const c_void,dst_len:u32)->isize;
}
fn errno()->i32{io::Error::last_os_error().raw_os_error().unwrap_or(5)}
/// Bound just this owned Linux raw receive queue. Never SO_RCVBUFFORCE,
/// never adjust the host/guest sysctl, never call once per packet.
/// Return actual Linux effective doubled/clamped allocation, not request.
fn tune_raw_rx_buffer(fd:c_int)->Result<c_int,RawTxError>{
    let wanted=RAW_RX_RCVBUF_REQUEST_BYTES;
    // SAFETY: kernel synchronously copies a bounded 32-bit value.
    let rc=unsafe{setsockopt(fd,SOL_SOCKET,SO_RCVBUF,
        (&wanted as *const c_int).cast(),std::mem::size_of::<c_int>() as u32)};
    if rc!=0{return Err(RawTxError::Kernel(errno()))}
    let mut effective:c_int=0;
    let mut size=std::mem::size_of::<c_int>() as u32;
    // SAFETY: kernel writes one aligned c_int and its actual size.
    let rc=unsafe{getsockopt(fd,SOL_SOCKET,SO_RCVBUF,
        (&mut effective as *mut c_int).cast(),&mut size)};
    if rc!=0{return Err(RawTxError::Kernel(errno()))}
    if size!=std::mem::size_of::<c_int>() as u32 ||
        effective<=0 || effective>RAW_RX_RCVBUF_EFFECTIVE_CEILING_BYTES {
        return Err(RawTxError::InvalidInterface)
    }
    Ok(effective)
}
/// Read-only kernel socket state. POLLOUT is NOT proof a nonblocking
/// sendmmsg was accepted; SIOCOUTQ is optional for native RAW sockets.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct RawTxSocketReadback{
    pub sndbuf_effective_bytes:i32,
    pub poll_writable:bool,
    pub poll_error:bool,
    pub outq_bytes:Option<i32>,
}
fn read_tx_socket_state(fd:c_int)->Result<RawTxSocketReadback,RawTxError>{
    let mut effective:c_int=0;
    let mut n=std::mem::size_of::<c_int>() as u32;
    let got=unsafe{getsockopt(fd,SOL_SOCKET,SO_SNDBUF,
        (&mut effective as *mut c_int).cast(),&mut n)};
    if got!=0{return Err(RawTxError::Kernel(errno()))}
    if n!=4||effective<=0{return Err(RawTxError::InvalidInterface)}
    let mut pfd=PollFd{fd,events:POLLOUT,revents:0};
    let polled=unsafe{poll(&mut pfd,1,0)};
    if polled<0{return Err(RawTxError::Kernel(errno()))}
    let mut outq:c_int=0;
    let outq_bytes=if unsafe{ioctl(fd,SIOCOUTQ as _,&mut outq as *mut i32)}==0&&outq>=0{
        Some(outq)
    }else{None};
    Ok(RawTxSocketReadback{
        sndbuf_effective_bytes:effective,
        poll_writable:polled>0&&pfd.revents&POLLOUT!=0,
        poll_error:polled>0&&pfd.revents&POLLERR!=0,
        outq_bytes,
    })
}
/// Restricted original-owner cold developer A/B, kernel-capped SO_SNDBUF.
/// No sysctl, no SO_SNDBUFFORCE, no live retry or FEC buffer inflation.
fn set_cold_tx_send_buffer(fd:c_int,requested:c_int)
    ->Result<RawTxSocketReadback,RawTxError>
{
    if !(65536..=1_048_576).contains(&requested){
        return Err(RawTxError::InvalidInterface)
    }
    let rc=unsafe{setsockopt(fd,SOL_SOCKET,SO_SNDBUF,
        (&requested as *const c_int).cast(),4)};
    if rc!=0{return Err(RawTxError::Kernel(errno()))}
    let state=read_tx_socket_state(fd)?;
    if state.sndbuf_effective_bytes>2_097_152{
        return Err(RawTxError::InvalidInterface)
    }
    Ok(state)
}
// Exceptional per-owner SO_SNDBUF change; the threshold is enforced by the
// original TX worker after real sendmmsg Backpressure. No global sysctl.
fn grow_tx_socket_after_confirmed_eagain(fd:c_int)
    ->Result<(RawTxSocketReadback,RawTxSocketReadback),RawTxError>
{
    let before=read_tx_socket_state(fd)?;
    if before.sndbuf_effective_bytes>=1_048_576{return Ok((before,before))}
    let after=set_cold_tx_send_buffer(fd,1_048_576)?;
    Ok((before,after))
}
/// A tuple has to be checked before indexing a Rust slice or consulting
/// kernel link/route state. Malformed or unauthenticated tuples are not an
/// interface/MTU event and must never cause a panic or packet transmission.
fn checked_destination(tuple:Ipv4Tuple<'_>)->Result<Ipv4Addr,RawTxError>{
    if tuple.src_ip.len()!=4||tuple.dst_ip.len()!=4||
       tuple.src_port==0||tuple.dst_port==0 {
        return Err(RawTxError::InvalidPacket)
    }
    Ok(Ipv4Addr::new(tuple.dst_ip[0],tuple.dst_ip[1],
        tuple.dst_ip[2],tuple.dst_ip[3]))
}

#[derive(Debug,Clone,Copy,Eq,PartialEq)]
pub enum RawTxError {
    InvalidScope,Stopped,InvalidInterface,Kernel(i32),InvalidPacket,
    BoundedMtu,PacketExceedsBudget,NoCapacity,RouteStale,RouteUnavailable,ShortSend,UnsupportedOptions,
}
unsafe extern "C"{
    fn mmap(addr:*mut c_void,len:usize,prot:c_int,flags:c_int,fd:c_int,offset:i64)->*mut c_void;
    fn munmap(addr:*mut c_void,len:usize)->c_int;
}
// L4: kernel-selected zero-copy/COPY AF_XDP TX-only, using the same Linux UAPI as
// the independently qualified libxdp probe. No RX XDP program, no extra
// runtime dependency or thread. The existing native M4 owner submits only
// ready frozen records. One physical XSK ring per interface/namespace;
// each authenticated owner supplies its own Ethernet egress binding.
const XSK_SOL:c_int=283;
const XSK_COUNT:usize=256;
const XSK_FRAME:usize=2048;
#[repr(C)]
#[derive(Clone,Copy,Default)]
struct XskOffset{producer:u64,consumer:u64,desc:u64,flags:u64}
#[repr(C)]
#[derive(Default)]
struct XskOffsets{rx:XskOffset,tx:XskOffset,fill:XskOffset,cq:XskOffset}
#[repr(C)]
struct XskReg{addr:u64,len:u64,chunk:u32,headroom:u32,flags:u32,metadata:u32}
#[repr(C)]
struct XskAddr{family:u16,flags:u16,ifindex:u32,queue:u32,shared:u32}
#[repr(C)]
struct XskDesc{addr:u64,len:u32,options:u32}
struct XskMapping{base:std::ptr::NonNull<u8>,len:usize}
impl XskMapping{
    fn map(fd:c_int,len:usize,flags:c_int,off:i64)->Result<Self,RawTxError>{
        let p=unsafe{mmap(std::ptr::null_mut(),len,3,flags,fd,off)};
        if p as isize == -1{return Err(RawTxError::Kernel(errno()))}
        Ok(Self{base:std::ptr::NonNull::new(p.cast()).ok_or(RawTxError::InvalidInterface)?,len})
    }
    fn atomic(&self,off:u64)->&std::sync::atomic::AtomicU32{
        unsafe{&*self.base.as_ptr().add(off as usize).cast()}
    }
    fn ptr(&self,off:usize)->*mut u8{unsafe{self.base.as_ptr().add(off)}}
}
impl Drop for XskMapping{fn drop(&mut self){unsafe{munmap(self.base.as_ptr().cast(),self.len);}}}
// Cold server ranks compete for *existing* physical TX/CQ credit before
// the record is sealed. Keep only recent ready demand and real CQ ownership,
// never packet contents or a second FIFO. Order: normal, low, high.
const XSK_QOS_WEIGHTS:[usize;3]=[2,1,4];
const XSK_NO_RANK:u8=u8::MAX;
const XSK_QOS_READY_AGE:Duration=Duration::from_millis(2);
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct XskQosOwner{ticket:u64,rank:u8}
#[derive(Clone,Copy)]
struct XskQosDemand{owner:XskQosOwner,at:Instant,wanted:usize}
struct XskQos{
    mixed:Arc<AtomicBool>,registered:[usize;3],next_ticket:u64,
    ready:[Option<XskQosDemand>;3],waiting:[Option<(XskQosOwner,Instant)>;3],
    occupied:[usize;3],tags:Vec<u8>,accepted:[u64;3],
    contended_ready_decisions:u64,eligible:[u64;3],selected:[u64;3],granted_slots:[u64;3],
    limited:[u64;3],max_wait_ns:[u64;3],
}
impl XskQos{
    fn new(count:usize)->Self{
        Self{mixed:Arc::new(AtomicBool::new(false)),registered:[0;3],next_ticket:0,
            ready:[None;3],waiting:[None;3],occupied:[0;3],tags:vec![XSK_NO_RANK;count],
            accepted:[0;3],contended_ready_decisions:0,eligible:[0;3],selected:[0;3],granted_slots:[0;3],
            limited:[0;3],max_wait_ns:[0;3]}
    }
    fn update_mixed(&self){
        self.mixed.store(self.registered.iter().filter(|&&n|n!=0).count()>1,Ordering::Release);
    }
    fn register(&mut self,rank:u8)->XskQosOwner{
        self.next_ticket+=1;
        self.registered[rank as usize]+=1;
        self.update_mixed();
        XskQosOwner{ticket:self.next_ticket,rank}
    }
    fn unregister(&mut self,owner:XskQosOwner){
        self.clear_ready(owner);
        self.registered[owner.rank as usize]-=1;
        self.update_mixed();
    }
    fn clear_ready(&mut self,owner:XskQosOwner){
        let i=owner.rank as usize;
        // An idle sibling must not revoke another owner's real request.
        if self.ready[i].is_some_and(|d|d.owner==owner){self.ready[i]=None;}
        if self.waiting[i].is_some_and(|(o,_)|o==owner){self.waiting[i]=None;}
    }
    fn offered_credit(&mut self,owner:XskQosOwner,now:Instant,wanted:usize,physical:usize,capacity:usize)->usize{
        if wanted==0||!self.mixed.load(Ordering::Relaxed){return physical}
        let i=owner.rank as usize;
        self.ready[i]=Some(XskQosDemand{owner,at:now,wanted});
        let mut mask=0u8;
        let mut demand=0usize;
        let mut weights=0usize;
        for (j,item) in self.ready.iter().enumerate(){
            if let Some(d)=item.filter(|d|now.saturating_duration_since(d.at)<=XSK_QOS_READY_AGE){
                mask|=1<<j;demand+=d.wanted;weights+=XSK_QOS_WEIGHTS[j];
            }
        }
        // Only real ready contenders and a scarce *physical* quantum
        // enable the policy. One active rank can borrow the entire ring.
        let contended=mask.count_ones()>1&&demand>physical;
        let grant=if contended{
            self.contended_ready_decisions+=1;
            for (j,n) in self.eligible.iter_mut().enumerate(){
                if mask&(1<<j)!=0{*n+=1;}
            }
            let quota=(capacity*XSK_QOS_WEIGHTS[i]/weights).max(1);
            let n=physical.min(quota.saturating_sub(self.occupied[i]));
            self.selected[i]+=u64::from(n!=0);
            self.granted_slots[i]+=n.min(wanted) as u64;
            self.limited[i]+=u64::from(n<wanted.min(physical));
            n
        }else{physical};
        if grant!=0{
            if let Some((_,start))=self.waiting[i].filter(|(o,_)|*o==owner){
                let ns=now.saturating_duration_since(start).as_nanos().min(u64::MAX as u128) as u64;
                self.max_wait_ns[i]=self.max_wait_ns[i].max(ns);
                self.waiting[i]=None;
            }
        }else if contended&&physical!=0&&self.waiting[i].is_none(){
            self.waiting[i]=Some((owner,now));
        }
        grant
    }
    fn tag_slot(&mut self,idx:usize,owner:Option<XskQosOwner>){
        if let Some(o)=owner{
            let i=o.rank as usize;
            self.tags[idx]=o.rank;
            self.occupied[i]+=1;
            self.accepted[i]+=1;
        }
    }
    fn completed_slot(&mut self,idx:usize){
        let tag=std::mem::replace(&mut self.tags[idx],XSK_NO_RANK);
        if tag!=XSK_NO_RANK{self.occupied[tag as usize]-=1;}
    }
    fn stop_receipt(&self){
        if self.next_ticket==0{return}
        let ([en,el,eh],[sn,sl,sh],[gn,gl,gh],[an,al,ah],[ln,ll,lh],[wn,wl,wh])=
            (self.eligible,self.selected,self.granted_slots,self.accepted,self.limited,self.max_wait_ns);
        let line=format!("WBD_M0_L4_QOS_STOP contended_ready_decisions={} eligible_normal={en} eligible_low={el} eligible_high={eh} selected_normal={sn} selected_low={sl} selected_high={sh} granted_slots_normal={gn} granted_slots_low={gl} granted_slots_high={gh} accepted_normal={an} accepted_low={al} accepted_high={ah} limited_normal={ln} limited_low={ll} limited_high={lh} max_wait_ns_normal={wn} max_wait_ns_low={wl} max_wait_ns_high={wh}\n",self.contended_ready_decisions);
        let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
    }
}
#[cfg(test)]
#[test]
fn l4_qos_only_shares_actually_scarce_credit_and_releases_on_cq(){
    let mut q=XskQos::new(16);
    let high=q.register(2);
    let low=q.register(1);
    let now=Instant::now();
    assert!(q.mixed.load(Ordering::Acquire));

    // Registered and idle does not reserve a frame; sufficiently small
    // ready offers don't enter contention either.
    assert_eq!(q.offered_credit(high,now,1,16,16),16);
    assert_eq!(q.offered_credit(low,now,1,16,16),16);
    assert_eq!(q.contended_ready_decisions,0);

    assert_eq!(q.offered_credit(high,now,16,16,16),12);
    assert_eq!(q.offered_credit(low,now,16,16,16),3);
    assert_eq!(q.granted_slots,[0,3,12]);
    for slot in 0..3{q.tag_slot(slot,Some(low));}
    assert_eq!(q.offered_credit(low,now,16,13,16),0);
    q.completed_slot(0);
    assert_eq!(q.offered_credit(low,now+Duration::from_micros(75),16,14,16),1);
    assert_eq!(q.max_wait_ns[1],75_000);
    assert_eq!(q.occupied,[0,2,0]);
    assert_eq!(q.accepted,[0,3,0]);
    assert_eq!(q.offered_credit(low,now+XSK_QOS_READY_AGE+Duration::from_micros(1),16,14,16),14);
    q.unregister(high);
    assert!(!q.mixed.load(Ordering::Acquire));
    assert_eq!(q.offered_credit(low,now,16,14,16),14);
}
#[cfg(test)]
#[test]
fn l4_qos_same_rank_fast_path_and_only_its_owner_can_clear_demand(){
    let mut q=XskQos::new(16);
    let a=q.register(0);
    let b=q.register(0);
    let now=Instant::now();
    assert_eq!(q.offered_credit(a,now,32,16,16),16);
    assert_eq!(q.offered_credit(b,now,32,16,16),16);
    assert_eq!(q.contended_ready_decisions,0);
    let low=q.register(1);
    assert_eq!(q.offered_credit(a,now,32,16,16),16);
    q.clear_ready(b);
    assert_eq!(q.offered_credit(low,now,32,16,16),5);
    q.clear_ready(a);
    assert_eq!(q.offered_credit(low,now,32,16,16),16);
}
// The explicit 64-record caller still obeys actual physical seats/UMEM.
// A newly contended mixed-rank ring reverts to the original maximum; the
// real accepted prefix (not a guessed all-copy) is returned to the caller.
fn xsk_ready_prefix(limit:usize,seats:usize,free:usize,mixed:bool)->usize{
    limit.min(seats).min(free).min(if mixed{MAX_READY_RAW}else{limit})
}
#[cfg(test)]
#[test]
fn h3190_explicit_wide_prefix_and_original_limit(){
    assert_eq!(xsk_ready_prefix(32,256,256,false),32);
    assert_eq!(xsk_ready_prefix(64,256,256,false),64);
    assert_eq!(xsk_ready_prefix(64,47,63,false),47);
    assert_eq!(xsk_ready_prefix(64,63,33,false),33);
    assert_eq!(xsk_ready_prefix(64,63,63,true),32);
    assert_eq!(xsk_ready_prefix(64,0,63,false),0);
}
// Physical-ring counters (one real shared ring mutex, no per-packet log or
// second observation authority). All queue values are diagnostic snapshots;
// only the existing CQ reap and producer release remain ownership proofs.
#[derive(Clone,Copy)]
enum KickSite{OwnerCredit,PreSubmit,Publish,Stop}
const KICK_SITES:[&str;4]=["owner_credit","pre_submit","publish","stop"];
#[derive(Clone,Copy,Default)]
struct KickStats{
    checks:u64,syscalls:u64,ok:u64,errno:[u64;5],last_fatal:i32,
    requested:u64,published:u64,pending:u64,credit:u64,cq_ready:u64,
    pending_max:usize,credit_min:usize,reaped_after:u64,
    samples:u64,cpu_ns:u64,wall_ns:u64,max_wall_ns:u64,
    wall_hist:[u64;32],cpu_hist:[u64;32],publish_hist:[u64;10],
}
impl KickStats{
    fn note_check(&mut self,requested:usize,published:usize,pending:usize,credit:usize,cq:usize){
        if self.checks==0{self.credit_min=credit}else{self.credit_min=self.credit_min.min(credit)}
        self.checks+=1;self.requested+=requested as u64;self.published+=published as u64;
        self.pending+=pending as u64;self.credit+=credit as u64;self.cq_ready+=cq as u64;
        self.pending_max=self.pending_max.max(pending);
        if requested!=0||published!=0{
            let bin=match published{0|1=>0,2..=4=>1,5..=8=>2,9..=16=>3,17..=24=>4,25..=31=>5,32=>6,33..=48=>7,49..=64=>8,_=>9};
            self.publish_hist[bin]+=1;
        }
    }
    fn note_syscall(&mut self)->bool{
        let n=self.syscalls;self.syscalls+=1;n&31==((n>>5).wrapping_mul(13)&31)
    }
    fn note_outcome(&mut self,error:Option<i32>,sample:Option<(u64,u64)>){
        if let Some(e)=error{
            let i=match e{4=>0,11=>1,16=>2,105=>3,_=>4};self.errno[i]+=1;
            if i==4{self.last_fatal=e}
        }else{self.ok+=1;}
        if let Some((wall,cpu))=sample{
            self.samples+=1;self.wall_ns+=wall;self.cpu_ns+=cpu;self.max_wall_ns=self.max_wall_ns.max(wall);
            let bin=|v:u64|((63-v.max(1).leading_zeros())as usize).min(31);
            self.wall_hist[bin(wall)]+=1;self.cpu_hist[bin(cpu)]+=1;
        }
    }
}
struct KickAudit{ifindex:u32,stats:[KickStats;4]}
impl KickAudit{
    fn new(ifindex:u32)->Option<Box<Self>>{
        (cfg!(target_os="linux")&&std::env::var_os("WBD_H3196_KICK_PROFILE").as_deref()==Some(std::ffi::OsStr::new("1")))
            .then(||Box::new(Self{ifindex,stats:[KickStats::default();4]}))
    }
    fn report(&self,published:u64,completed:u64,kicks:u64,pending:usize){
        for (name,s) in KICK_SITES.iter().zip(self.stats.iter()){
            eprintln!("H3196_KICK_SITE ifindex={} site={} checks={} syscalls={} ok={} errno4={} errno11={} errno16={} errno105={} errno_other={} last_fatal={} requested={} published={} pending_sum={} pending_max={} credit_sum={} credit_min={} cq_ready_sum={} reaped_after_site={} samples={} cpu_ns={} wall_ns={} max_wall_ns={} wall_hist_log2={:?} cpu_hist_log2={:?} publish_hist_0_1_4_8_16_24_31_32_48_64_plus={:?} ring_published={} ring_completed={} ring_kicks={} ring_pending={}",
                self.ifindex,name,s.checks,s.syscalls,s.ok,s.errno[0],s.errno[1],s.errno[2],s.errno[3],s.errno[4],s.last_fatal,
                s.requested,s.published,s.pending,s.pending_max,s.credit,s.credit_min,s.cq_ready,s.reaped_after,s.samples,s.cpu_ns,s.wall_ns,s.max_wall_ns,s.wall_hist,s.cpu_hist,s.publish_hist,published,completed,kicks,pending);
        }
    }
}
#[cfg(test)]
#[test]
fn h3196_kick_audit_preserves_checks_syscalls_errno_and_hist_population(){
    let mut a=KickStats::default();
    a.note_check(32,32,42,90,5);a.note_check(64,0,42,0,0);
    assert!(a.note_syscall());a.note_outcome(Some(11),Some((128,64)));
    assert!(!a.note_syscall());a.note_outcome(Some(4),None);
    assert!(!a.note_syscall());a.note_outcome(Some(16),None);
    assert!(!a.note_syscall());a.note_outcome(Some(105),None);
    assert!(!a.note_syscall());a.note_outcome(Some(19),None);
    assert!(!a.note_syscall());a.note_outcome(None,None);
    assert_eq!((a.checks,a.syscalls,a.ok,a.last_fatal),(2,6,1,19));
    assert_eq!(a.errno,[1,1,1,1,1]);
    assert_eq!((a.published,a.credit_min,a.pending_max,a.samples),(32,0,42,1));
    assert_eq!(a.wall_hist[7],1);assert_eq!(a.cpu_hist[6],1);assert_eq!(a.publish_hist[6],1);
}
// An execution worker belongs to the actual shared physical ring. It owns
// no fd, crypto, PN, route, or records independently: each dispatched job
// calls the existing scoped driver and returns its actual result. The
// original ring mutex and per-scope BorrowFence remain the sole publishers.
//
// The single permit is held through result consumption, not just execution.
// Busy returns the original unstarted job. Failed/poisoned returns a failed
// ticket, never an apparently safe synchronous fallback.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum XskM4Error{Panicked,Disconnected,SelfWait,Failed}
impl std::fmt::Display for XskM4Error{
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"XSK M4 worker {:?}",self)}
}
impl std::error::Error for XskM4Error{}
struct XskM4State{
    busy:AtomicBool,failed:AtomicBool,jobs:AtomicU64,cpu_ns:AtomicU64,
}
type XskM4Job=Box<dyn FnOnce(&XskM4State)+Send+'static>;
pub struct XskM4Worker{
    state:Arc<XskM4State>,
    sender:Option<std::sync::mpsc::SyncSender<XskM4Job>>,
    join:Option<std::thread::JoinHandle<()>>,
    thread_id:std::thread::ThreadId,
}
pub struct XskM4Ticket<R>{
    worker:Option<Arc<XskM4Worker>>,
    receiver:Option<std::sync::mpsc::Receiver<Result<R,XskM4Error>>>,
    immediate:Option<XskM4Error>,
    asynchronous:bool,
}
impl XskM4Worker{
    fn start(init:impl FnOnce()->bool+Send+'static)->Option<Arc<Self>>{
        let (sender,rx)=std::sync::mpsc::sync_channel::<XskM4Job>(1);
        let (ready_tx,ready_rx)=std::sync::mpsc::sync_channel(1);
        let state=Arc::new(XskM4State{busy:AtomicBool::new(false),failed:AtomicBool::new(false),
            jobs:AtomicU64::new(0),cpu_ns:AtomicU64::new(0)});
        // The thread owns State and receiver, NEVER the worker/sender Arc.
        // Last owner can shut it down even when the originating scope retires.
        let child=Arc::clone(&state);
        let join=std::thread::Builder::new().name("wbd-xsk-m4".into()).spawn(move||{
            let initialized=std::panic::catch_unwind(std::panic::AssertUnwindSafe(init)).unwrap_or(false);
            if ready_tx.send(initialized).is_err()||!initialized{return}
            let origin=driver_probe::cpu_ns();
            while let Ok(job)=rx.recv(){
                // Also catch unexpected execution wrapper failures. The
                // abandoned result channel is a failure, never a copy proof.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(||job(&child))).is_err(){
                    child.failed.store(true,Ordering::Release);
                }
                let jobs=child.jobs.fetch_add(1,Ordering::Relaxed)+1;
                if jobs&31==1{child.cpu_ns.store(driver_probe::cpu_ns().saturating_sub(origin),Ordering::Relaxed);}
                if child.failed.load(Ordering::Acquire){break}
            }
            let cpu=driver_probe::cpu_ns().saturating_sub(origin);
            child.cpu_ns.store(cpu,Ordering::Release);
            eprintln!("H3197_M4_WORKER jobs={} cpu_ns={} failed={}",child.jobs.load(Ordering::Relaxed),cpu,child.failed.load(Ordering::Acquire));
        }).ok()?;
        if !matches!(ready_rx.recv(),Ok(true)){let _=join.join();return None}
        let thread_id=join.thread().id();
        Some(Arc::new(Self{state,sender:Some(sender),join:Some(join),thread_id}))
    }
    pub fn is_failed(&self)->bool{self.state.failed.load(Ordering::Acquire)}
    // Actual worker thread CPU, sampled every 32 completed jobs (and on exit).
    pub fn counters(&self)->(u64,u64){
        (self.state.jobs.load(Ordering::Relaxed),self.state.cpu_ns.load(Ordering::Acquire))
    }
    pub fn try_dispatch<F,R>(self:&Arc<Self>,job:F)->Result<XskM4Ticket<R>,F>
    where F:FnOnce()->R+Send+'static,R:Send+'static{
        if self.is_failed(){return Ok(XskM4Ticket::failed(XskM4Error::Failed))}
        if self.state.busy.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).is_err(){
            return if self.is_failed(){Ok(XskM4Ticket::failed(XskM4Error::Failed))}else{Err(job)}
        }
        if self.is_failed(){
            self.state.busy.store(false,Ordering::Release);
            return Ok(XskM4Ticket::failed(XskM4Error::Failed))
        }
        let (send,receiver)=std::sync::mpsc::sync_channel(1);
        let task:XskM4Job=Box::new(move |state|{
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).map_err(|_|{
                state.failed.store(true,Ordering::Release);XskM4Error::Panicked
            });
            if send.send(result).is_err(){
                // Only abnormal self-wait/abandonment can close this
                // receiver while work is in flight. Finish before releasing.
                state.failed.store(true,Ordering::Release);
                state.busy.store(false,Ordering::Release);
            }
        });
        if self.sender.as_ref().unwrap().try_send(task).is_err(){
            self.state.failed.store(true,Ordering::Release);
            self.state.busy.store(false,Ordering::Release);
            return Ok(XskM4Ticket::failed(XskM4Error::Disconnected))
        }
        Ok(XskM4Ticket{worker:Some(Arc::clone(self)),receiver:Some(receiver),immediate:None,asynchronous:true})
    }
}
impl Drop for XskM4Worker{
    fn drop(&mut self){
        self.sender.take();
        if let Some(join)=self.join.take(){
            // A task's final owning scope may be released on this worker.
            // Never self-join; receiver exits when this last sender closes.
            if std::thread::current().id()!=self.thread_id{let _=join.join();}
        }
    }
}
// Keep the shared execution permit until the consumed result has actually
// been handed to the waiter or destroyed by an abandoned ticket. A
// panicking result destructor also fails closed before permit release.
struct XskM4Permit(Option<Arc<XskM4Worker>>);
impl Drop for XskM4Permit{
    fn drop(&mut self){
        if let Some(worker)=self.0.take(){
            if std::thread::panicking(){worker.state.failed.store(true,Ordering::Release);}
            worker.state.busy.store(false,Ordering::Release);
        }
    }
}
impl<R> XskM4Ticket<R>{
    fn failed(error:XskM4Error)->Self{Self{worker:None,receiver:None,immediate:Some(error),asynchronous:false}}
    pub fn is_async(&self)->bool{self.asynchronous}
    fn receive(&mut self)->(XskM4Permit,Result<R,XskM4Error>){
        if let Some(error)=self.immediate.take(){return (XskM4Permit(None),Err(error))}
        let Some(worker)=self.worker.take()else{return (XskM4Permit(None),Err(XskM4Error::Disconnected))};
        let Some(receiver)=self.receiver.take()else{
            worker.state.failed.store(true,Ordering::Release);
            return (XskM4Permit(Some(worker)),Err(XskM4Error::Disconnected))
        };
        if std::thread::current().id()==worker.thread_id{
            // Waiting for our own callback would deadlock. Fail closed;
            // closing its receiver lets the running job release only after
            // it actually returns. No new job is authorized.
            worker.state.failed.store(true,Ordering::Release);
            drop(receiver);
            return (XskM4Permit(None),Err(XskM4Error::SelfWait))
        }
        let result=receiver.recv().unwrap_or(Err(XskM4Error::Disconnected));
        if result.is_err(){worker.state.failed.store(true,Ordering::Release);}
        (XskM4Permit(Some(worker)),result)
    }
    pub fn wait(mut self)->Result<R,XskM4Error>{
        let (_permit,result)=self.receive();result
    }
}
impl<R> Drop for XskM4Ticket<R>{
    fn drop(&mut self){
        if self.worker.is_some(){
            let (_permit,result)=self.receive();
            drop(result); // owned buffers released before the permit guard
        }
    }
}
fn xsk_m4_worker_requested(value:Option<&std::ffi::OsStr>)->bool{
    cfg!(target_os="linux")&&value==Some(std::ffi::OsStr::new("1"))
}
#[cfg(test)]
mod h3197_m4_worker_tests{
    use super::*;
    #[test]
    fn h3197_gate_startup_and_init_failure(){
        assert!(!xsk_m4_worker_requested(None));assert!(!xsk_m4_worker_requested(Some(std::ffi::OsStr::new("0"))));
        assert_eq!(xsk_m4_worker_requested(Some(std::ffi::OsStr::new("1"))),cfg!(target_os="linux"));
        assert!(XskM4Worker::start(||false).is_none());
        let caller=std::thread::current().id();
        let worker=XskM4Worker::start(move||std::thread::current().id()!=caller).unwrap();
        let ticket=worker.try_dispatch(move||std::thread::current().id()!=caller).ok().unwrap();
        assert!(ticket.is_async());assert_eq!(ticket.wait(),Ok(true));assert!(!worker.is_failed());
    }
    #[test]
    fn h3197_busy_returns_original_job_and_drop_drains(){
        let worker=XskM4Worker::start(||true).unwrap();
        let (go,rx)=std::sync::mpsc::sync_channel(1);
        let done=Arc::new(AtomicBool::new(false));let witness=Arc::clone(&done);
        let ticket=worker.try_dispatch(move||{rx.recv().unwrap();witness.store(true,Ordering::Release);7usize}).ok().unwrap();
        let returned=worker.try_dispatch(||11usize).err().expect("busy original");
        assert_eq!(returned(),11);
        let release=std::thread::spawn(move||{go.send(()).unwrap();});
        drop(ticket);release.join().unwrap();
        assert!(done.load(Ordering::Acquire));
        assert_eq!(worker.try_dispatch(||9usize).ok().unwrap().wait(),Ok(9));
        assert!(!worker.is_failed());
    }
    #[test]
    fn h3197_abandoned_result_destructor_finishes_before_permit_reuse(){
        struct OwnedResult{entered:std::sync::mpsc::SyncSender<()>,leave:std::sync::mpsc::Receiver<()>}
        impl Drop for OwnedResult{
            fn drop(&mut self){self.entered.send(()).unwrap();self.leave.recv().unwrap();}
        }
        let worker=XskM4Worker::start(||true).unwrap();
        let (entered,rx)=std::sync::mpsc::sync_channel(1);
        let (leave,wait)=std::sync::mpsc::sync_channel(1);
        let ticket=worker.try_dispatch(move||OwnedResult{entered,leave:wait}).ok().unwrap();
        let disposer=std::thread::spawn(move||drop(ticket));
        rx.recv_timeout(Duration::from_secs(2)).expect("destructor entered");
        let returned=worker.try_dispatch(||13usize).err().expect("permit retained through result destructor");
        assert_eq!(returned(),13);
        leave.send(()).unwrap();disposer.join().unwrap();
        assert_eq!(worker.try_dispatch(||17usize).ok().unwrap().wait(),Ok(17));
    }
    #[test]
    fn h3197_plain_result_is_preserved_panic_fail_closed(){
        let worker=XskM4Worker::start(||true).unwrap();
        assert_eq!(worker.try_dispatch(||Err::<usize,_>("actual driver err")).ok().unwrap().wait(),Ok(Err("actual driver err")));
        let panic_ticket=worker.try_dispatch(||->usize{panic!("expected injected panic")}).ok().unwrap();
        assert_eq!(panic_ticket.wait(),Err(XskM4Error::Panicked));
        assert!(worker.is_failed());
        let rejected=worker.try_dispatch(||->usize{panic!("must not execute")}).ok().unwrap();
        assert!(!rejected.is_async());assert_eq!(rejected.wait(),Err(XskM4Error::Failed));
    }
    #[test]
    fn h3197_self_wait_fails_closed_without_self_join(){
        let worker=XskM4Worker::start(||true).unwrap();
        let (tx,rx)=std::sync::mpsc::sync_channel::<XskM4Ticket<()>>(1);
        let (done_tx,done_rx)=std::sync::mpsc::sync_channel(1);
        let ticket=worker.try_dispatch(move||{
            let ticket=rx.recv().unwrap();
            assert_eq!(ticket.wait(),Err(XskM4Error::SelfWait));
            done_tx.send(()).unwrap();
        }).ok().unwrap();
        tx.send(ticket).unwrap_or_else(|_|panic!("ticket handoff"));
        // The ticket now owns the final worker Arc. Its destructor runs on
        // this very worker and must not join itself.
        drop(worker);
        done_rx.recv_timeout(Duration::from_secs(2)).expect("no self-wait deadlock");
    }
}
struct XskTx{
    // Close the socket before unmapping registered UMEM.
    fd:OwnedFd, tx:XskMapping,cq:XskMapping,umem:XskMapping,
    to:XskOffset,co:XskOffset,producer:u32,cq_consumer:u32,count:usize,
    free:Vec<u64>,zerocopy:bool,
    published:u64,completed:u64,full:u64,kicks:u64,qos:XskQos,kick_audit:Option<Box<KickAudit>>,
    m4_worker:Option<Arc<XskM4Worker>>,m4_worker_unavailable:bool,
}
unsafe impl Send for XskTx{}
impl XskTx{
    fn open(ifindex:u32)->Result<Self,RawTxError>{
        fn opt<T>(fd:c_int,n:c_int,v:&T)->Result<(),RawTxError>{
            if unsafe{setsockopt(fd,XSK_SOL,n,(v as *const T).cast(),std::mem::size_of::<T>() as u32)}!=0{
                Err(RawTxError::Kernel(errno()))
            }else{Ok(())}
        }
        let raw=unsafe{socket(44,SOCK_RAW|SOCK_NONBLOCK|SOCK_CLOEXEC,0)};
        if raw<0{return Err(RawTxError::Kernel(errno()))}
        let fd=unsafe{OwnedFd::from_raw_fd(raw)};
        // Real reduced kernel ring for scoped pressure qualification, not a
        // synthetic completion delay or software credit counter.
        let count=match std::env::var("WBD_M0_ARCH_XSK_SLOTS"){
            Ok(s)=>s.parse::<usize>().ok().filter(|&n|matches!(n,16|256)).ok_or(RawTxError::UnsupportedOptions)?,
            Err(_)=>XSK_COUNT,
        };
        let umem=XskMapping::map(-1,count*XSK_FRAME,0x22,0)?;
        let reg=XskReg{addr:umem.base.as_ptr() as u64,len:umem.len as u64,chunk:XSK_FRAME as u32,headroom:0,flags:0,metadata:0};
        opt(raw,4,&reg)?;
        let n=count as u32;
        opt(raw,5,&n)?;opt(raw,6,&n)?;opt(raw,3,&n)?;
        let mut offsets=XskOffsets::default();let mut len=std::mem::size_of::<XskOffsets>() as u32;
        if unsafe{getsockopt(raw,XSK_SOL,1,(&mut offsets as *mut XskOffsets).cast(),&mut len)}!=0{
            return Err(RawTxError::Kernel(errno()))
        }
        if len!=std::mem::size_of::<XskOffsets>() as u32{return Err(RawTxError::UnsupportedOptions)}
        let tx=XskMapping::map(raw,offsets.tx.desc as usize+count*std::mem::size_of::<XskDesc>(),1,0x80000000)?;
        let cq=XskMapping::map(raw,offsets.cq.desc as usize+count*8,1,0x180000000)?;
        // XDP_USE_NEED_WAKEUP only: the kernel tries zero-copy, then COPY
        // on unsupported NIC/queue/UMEM combinations. No second owner or retry.
        let addr=XskAddr{family:44,flags:8,ifindex,queue:0,shared:0};
        if unsafe{bind(raw,(&addr as *const XskAddr).cast(),std::mem::size_of::<XskAddr>() as u32)}!=0{
            return Err(RawTxError::Kernel(errno()))
        }
        let mut actual=0u32;let mut size=4u32;
        if unsafe{getsockopt(raw,XSK_SOL,8,(&mut actual as *mut u32).cast(),&mut size)}!=0{return Err(RawTxError::Kernel(errno()))}
        let zerocopy=actual&1!=0; // XDP_OPTIONS_ZEROCOPY, actual kernel result
        eprintln!("WBD_M0_L4_RING_OPEN slots={} ifindex={} actual_zerocopy={}",count,ifindex,u8::from(zerocopy));
        Ok(Self{fd,tx,cq,umem,to:offsets.tx,co:offsets.cq,producer:0,cq_consumer:0,count,
            free:(0..count).rev().map(|i|(i*XSK_FRAME) as u64).collect(),zerocopy,published:0,completed:0,full:0,kicks:0,qos:XskQos::new(count),kick_audit:KickAudit::new(ifindex),m4_worker:None,m4_worker_unavailable:false})
    }
    fn reap(&mut self){
        let p=self.cq.atomic(self.co.producer).load(Ordering::Acquire);
        if self.cq_consumer==p{return}
        let n=p.wrapping_sub(self.cq_consumer) as usize;
        let stage=driver_probe::Scope::new(driver_probe::Stage::CqReap,n);
        while self.cq_consumer!=p{
            let off=self.co.desc as usize+(self.cq_consumer as usize&(self.count-1))*8;
            let a=unsafe{self.cq.ptr(off).cast::<u64>().read()};
            self.qos.completed_slot(a as usize/XSK_FRAME);
            self.free.push(a);self.cq_consumer=self.cq_consumer.wrapping_add(1);self.completed+=1;
        }
        self.cq.atomic(self.co.consumer).store(self.cq_consumer,Ordering::Release);
        stage.finish(n);
    }
    fn pending(&self)->usize{self.count-self.free.len()}
    fn seats(&self)->usize{self.count-self.producer.wrapping_sub(self.tx.atomic(self.to.consumer).load(Ordering::Acquire)) as usize}
    // POLLOUT is a TX-ring hint, never a CQ ownership receipt. Only the
    // acquired CQ producer and actual consumer establish reusable credit.
    fn owner_credit(&mut self)->Result<(usize,Option<i32>),RawTxError>{
        self.reap();
        if self.free.is_empty()||self.seats()==0{
            self.kick(KickSite::OwnerCredit,0,0).map_err(RawTxError::Kernel)?;
            self.reap_after(KickSite::OwnerCredit);
        }
        let seats=self.seats();
        Ok((seats.min(self.free.len()),(seats==0).then_some(self.fd.as_raw_fd())))
    }
    fn reap_after(&mut self,site:KickSite){
        let before=self.completed;self.reap();
        if let Some(a)=self.kick_audit.as_mut(){a.stats[site as usize].reaped_after+=self.completed-before;}
    }
    fn kick(&mut self,site:KickSite,requested:usize,published:usize)->Result<(),i32>{
        // One authoritative NEED_WAKEUP check, unchanged. Additional credit
        // snapshots exist only when cold opt-in is enabled.
        let need=self.tx.atomic(self.to.flags).load(Ordering::Acquire)&1!=0;
        if self.kick_audit.is_some(){
            let pending=self.pending();let credit=self.seats().min(self.free.len());
            let cq=self.cq.atomic(self.co.producer).load(Ordering::Acquire).wrapping_sub(self.cq_consumer) as usize;
            self.kick_audit.as_mut().unwrap().stats[site as usize].note_check(requested,published,pending,credit,cq);
        }
        if !need{return Ok(())}
        self.kicks+=1;
        let stage=driver_probe::Scope::new(driver_probe::Stage::Kick,1);
        let sampled=self.kick_audit.as_mut().is_some_and(|a|a.stats[site as usize].note_syscall());
        let start=sampled.then(||(Instant::now(),driver_probe::cpu_ns()));
        let rc=unsafe{sendto(self.fd.as_raw_fd(),std::ptr::null(),0,MSG_DONTWAIT,std::ptr::null(),0)};
        // Capture errno adjacent to syscall before any clock/probe/TLS.
        let error=(rc<0).then(errno);
        let cost=start.map(|(at,cpu)|(at.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,driver_probe::cpu_ns().saturating_sub(cpu)));
        if let Some(a)=self.kick_audit.as_mut(){a.stats[site as usize].note_outcome(error,cost);}
        stage.finish(usize::from(rc>=0));
        if let Some(e)=error{if !matches!(e,4|11|16|105){return Err(e)}}
        Ok(())
    }
    fn submit<H:FrozenRecordHandle>(&mut self,headers:&[[u8;80]],sizes:&[usize],records:&[H],eth:&[u8;14],owner:Option<XskQosOwner>,ready_limit:usize)->KernelSendReport{
        let limit=records.len().min(ready_limit);
        self.reap();
        if self.pending()!=0 && self.free.len()<limit{
            if let Err(e)=self.kick(KickSite::PreSubmit,limit,0){return raw_batch_failure(0,RawTxError::Kernel(e))}
            self.reap_after(KickSite::PreSubmit);
        }
        let seats=self.seats();
        let n=xsk_ready_prefix(limit,seats,self.free.len(),limit>MAX_READY_RAW&&self.qos.mixed.load(Ordering::Acquire));
        let stage=driver_probe::Scope::new(driver_probe::Stage::Precheck,n);
        for i in 0..n{
            let payload=wbd_types::buffer_contract::driver_read(&records[i]);
            if 14+sizes[i]+payload.wire.len()>XSK_FRAME{return raw_batch_failure(0,RawTxError::PacketExceedsBudget)}
        }
        stage.finish(n);
        let stage=driver_probe::Scope::new(driver_probe::Stage::Copy,n);
        for i in 0..n{
            let payload=wbd_types::buffer_contract::driver_read(&records[i]);
            self.stage_frame(eth,&headers[i][..sizes[i]],payload.wire,owner);
        }
        stage.finish(n);
        self.publish(n,limit)
    }
    fn stage_frame(&mut self,eth:&[u8;14],header:&[u8],payload:&[u8],owner:Option<XskQosOwner>){
        let a=self.free.pop().unwrap();
        self.qos.tag_slot(a as usize/XSK_FRAME,owner);
        let len=14+header.len()+payload.len();
        let p=self.umem.ptr(a as usize);
        let d=self.tx.ptr(self.to.desc as usize+(self.producer as usize&(self.count-1))*std::mem::size_of::<XskDesc>());
        unsafe{
            std::ptr::copy_nonoverlapping(eth.as_ptr(),p,14);
            std::ptr::copy_nonoverlapping(header.as_ptr(),p.add(14),header.len());
            std::ptr::copy_nonoverlapping(payload.as_ptr(),p.add(14+header.len()),payload.len());
            d.cast::<XskDesc>().write(XskDesc{addr:a,len:len as u32,options:0});
        }
        self.producer=self.producer.wrapping_add(1);
    }
    fn submit_packet(&mut self,eth:&[u8;14],packet:&[u8],owner:Option<XskQosOwner>)->Result<usize,RawTxError>{
        if 14+packet.len()>XSK_FRAME{return Err(RawTxError::PacketExceedsBudget)}
        if self.owner_credit()?.0==0{return Err(RawTxError::Kernel(11))}
        self.stage_frame(eth,packet,&[],owner);
        let report=self.publish(1,1);
        // Publication transfers the immutable copy even if the kick reports
        // an error. Never present a published frame as eligible for replay.
        if report.outcome.accepted_prefix==1{Ok(packet.len())}else{Err(RawTxError::Kernel(11))}
    }
    fn publish(&mut self,n:usize,limit:usize)->KernelSendReport{
        // Ownership transfers at release publication, like WinXDP TX.
        // Never replay a published descriptor or borrow caller memory.
        let stage=driver_probe::Scope::new(driver_probe::Stage::Publish,n);
        self.tx.atomic(self.to.producer).store(self.producer,Ordering::Release);
        self.published+=n as u64;stage.finish(n);
        if let Err(e)=self.kick(KickSite::Publish,limit,n){
            return KernelSendReport{outcome:TxBatchOutcome{accepted_prefix:n,uncertain_index:None,error:Some(TxError::IoFailed)},signal:KernelSendSignal::OtherErrno(e)}
        }
        self.reap_after(KickSite::Publish);
        if n==limit{return KernelSendReport{outcome:TxBatchOutcome::copied_all(n),signal:KernelSendSignal::None}}
        self.full+=1;
        KernelSendReport{outcome:TxBatchOutcome{accepted_prefix:n,uncertain_index:None,error:Some(TxError::WouldBlock)},signal:KernelSendSignal::Backpressure}
    }
    fn drain_until(&mut self,deadline:Instant)->StopResult{
        loop{
            self.reap_after(KickSite::Stop);
            let pending=self.pending();
            if pending==0{return StopResult::Drained}
            let left=deadline.saturating_duration_since(Instant::now());
            if left.is_zero()||self.kick(KickSite::Stop,0,0).is_err(){return StopResult::Pending{outstanding:pending}}
            std::thread::sleep(left.min(Duration::from_millis(1)));
        }
    }
}
impl Drop for XskTx{
    fn drop(&mut self){
        self.reap();
        self.qos.stop_receipt();
        if let Some(a)=self.kick_audit.as_ref(){a.report(self.published,self.completed,self.kicks,self.pending());}
        // Go and Rust share the process log fd. Emit the complete short
        // Stop record in one write, not one formatting write per field.
        let line=format!("WBD_M0_ARCH_L4_STOP published={} completed={} full={} kicks={} pending={}\n",self.published,self.completed,self.full,self.kicks,self.pending());
        let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
    }
}
// All current native owners in a process share the kernel TX queue, not
// another software packet queue. Weak registry ownership follows the
// existing generation/Stop lifetimes, including independent Game leases.
type XskRing=Arc<Mutex<XskTx>>;
static XSK_RINGS:OnceLock<Mutex<BTreeMap<(u64,u32),Weak<Mutex<XskTx>>>>>=OnceLock::new();
fn shared_xsk_ring(ifindex:u32)->Result<XskRing,RawTxError>{
    let netns=std::fs::metadata("/proc/thread-self/ns/net")
        .map_err(|_|RawTxError::InvalidInterface)?.ino();
    let mut rings=XSK_RINGS.get_or_init(||Mutex::new(BTreeMap::new())).lock().unwrap();
    let key=(netns,ifindex);
    if let Some(ring)=rings.get(&key).and_then(Weak::upgrade){return Ok(ring)}
    let ring=Arc::new(Mutex::new(XskTx::open(ifindex)?));
    rings.insert(key,Arc::downgrade(&ring));
    Ok(ring)
}
fn parse_ethernet_mac(s:&str)->Result<[u8;6],RawTxError>{
    let mut out=[0u8;6];let mut parts=s.trim().split(':');
    for byte in &mut out{
        *byte=u8::from_str_radix(parts.next().ok_or(RawTxError::InvalidInterface)?,16)
            .map_err(|_|RawTxError::InvalidInterface)?;
    }
    if parts.next().is_some(){return Err(RawTxError::InvalidInterface)}
    Ok(out)
}
fn ethernet_header(ifname:&str,next_hop:&str,ethertype:u16)->Result<[u8;14],RawTxError>{
    let dst=parse_ethernet_mac(next_hop)?;
    let src=parse_ethernet_mac(&std::fs::read_to_string(format!("/sys/class/net/{}/address",ifname))
        .map_err(|_|RawTxError::InvalidInterface)?)?;
    let mut eth=[0u8;14];eth[..6].copy_from_slice(&dst);eth[6..12].copy_from_slice(&src);
    eth[12..].copy_from_slice(&ethertype.to_be_bytes());Ok(eth)
}
fn word_after<'a>(words:&[&'a str],key:&str)->Option<&'a str>{
    words.windows(2).find(|pair|pair[0]==key).map(|pair|pair[1])
}
// Use the kernel's actual source-specific route and its existing neighbor
// entry, not a process-global peer, a guessed gateway or new ARP generator.
// iproute2 is already the native Linux product's cold OS route tool.
fn routed_ethernet_header(ifname:&str,source:IpAddr,peer:IpAddr)->Result<[u8;14],RawTxError>{
    fn ip(args:&[&str])->Result<String,RawTxError>{
        let result=std::process::Command::new("ip").args(args).output()
            .map_err(|_|RawTxError::RouteUnavailable)?;
        if !result.status.success(){return Err(RawTxError::RouteUnavailable)}
        String::from_utf8(result.stdout).map_err(|_|RawTxError::RouteUnavailable)
    }
    let (family,ethertype)=match (source,peer){
        (IpAddr::V4(_),IpAddr::V4(_))=>("-4",ETH_P_IP),
        (IpAddr::V6(_),IpAddr::V6(_))=>("-6",ETH_P_IPV6),
        _=>return Err(RawTxError::InvalidScope),
    };
    let src=source.to_string();let dst=peer.to_string();
    let route=ip(&[family,"-o","route","get",&dst,"from",&src,"oif",ifname])?;
    let fields:Vec<_>=route.split_whitespace().collect();
    if word_after(&fields,"dev")!=Some(ifname){return Err(RawTxError::RouteUnavailable)}
    let hop=word_after(&fields,"via").unwrap_or(&dst);
    let neighbor=ip(&[family,"-o","neigh","show","to",hop,"dev",ifname])?;
    let fields:Vec<_>=neighbor.split_whitespace().collect();
    // AF_XDP bypasses ordinary kernel IP TX neighbor discovery. Request
    // resolution from the kernel when the next hop disappears; no static
    // MAC, extra timer, or alternate DATA carrier. Netlink reports progress.
    if let Some(mac)=word_after(&fields,"lladdr").filter(|_|!fields.contains(&"FAILED")&&!fields.contains(&"INCOMPLETE")){
        return ethernet_header(ifname,mac,ethertype)
    }
    if !fields.contains(&"INCOMPLETE"){
        let _=ip(&[family,"neigh","replace",hop,"dev",ifname,"nud","none","use"]);
    }
    Err(RawTxError::RouteUnavailable)
}
struct RoutedXskBinding{
    ifname:String,source:IpAddr,events:Arc<crate::linux_route_events::RouteEvents>,
    revision:u64,valid:bool,
}
struct XskEndpoint{
    ring:XskRing,eth:[u8;14],peer:IpAddr,routed:RoutedXskBinding,qos:Option<XskQosOwner>,
}
impl XskEndpoint{
    fn routed(ifname:&str,ifindex:u32,source:IpAddr,peer:IpAddr)->Result<Self,RawTxError>{
        let events=crate::linux_route_events::subscribe();
        let revision=if peer.is_ipv6(){events.ethernet_revision_ipv6()}else{events.ethernet_revision()};
        let eth=routed_ethernet_header(ifname,source,peer)?;
        let ring=shared_xsk_ring(ifindex)?;
        let (count,zerocopy)={let r=ring.lock().unwrap();(r.count,r.zerocopy)};
        eprintln!("WBD_M0_ARCH_L4 active=1 tx_only=1 actual_zerocopy={} slots={} ifindex={} peer={} routed=1",u8::from(zerocopy),count,ifindex,peer);
        Ok(Self{ring,eth,peer,routed:RoutedXskBinding{ifname:ifname.into(),source,events,revision,valid:true},qos:None})
    }
    fn refresh(&mut self,dest:IpAddr)->Result<(),RawTxError>{
        if dest!=self.peer{return Err(RawTxError::InvalidScope)}
        let route=&mut self.routed;
        let revision=if dest.is_ipv6(){route.events.ethernet_revision_ipv6()}else{route.events.ethernet_revision()};
        if revision!=route.revision{
            route.revision=revision;
            let next=routed_ethernet_header(&route.ifname,route.source,self.peer);
            route.valid=next.is_ok();
            if let Ok(eth)=next{self.eth=eth;}
        }
        if !route.valid{return Err(RawTxError::RouteUnavailable)}
        Ok(())
    }
    fn submit<H:FrozenRecordHandle>(&mut self,headers:&[[u8;80]],sizes:&[usize],records:&[H],dest:IpAddr,ready_limit:usize)->KernelSendReport{
        let stage=driver_probe::Scope::new(driver_probe::Stage::EndpointLock,records.len());
        if let Err(e)=self.refresh(dest){return raw_batch_failure(0,e)}
        let mut ring=self.ring.lock().unwrap();stage.finish(records.len());
        ring.submit(headers,sizes,records,&self.eth,self.qos,ready_limit)
    }
    fn submit_packet(&mut self,dest:IpAddr,packet:&[u8])->Result<usize,RawTxError>{
        self.refresh(dest)?;
        self.ring.lock().unwrap().submit_packet(&self.eth,packet,self.qos)
    }
    fn owner_credit(&self)->Result<(usize,Option<i32>),RawTxError>{self.ring.lock().unwrap().owner_credit()}
    fn configure_priority(&mut self,rank:u8){
        if self.qos.is_some_and(|o|o.rank==rank){return}
        let mut ring=self.ring.lock().unwrap();
        if let Some(old)=self.qos.take(){ring.qos.unregister(old);}
        self.qos=Some(ring.qos.register(rank));
    }
    fn qos_ready_credit(&self,wanted:usize)->Result<(usize,Option<i32>),RawTxError>{
        let mut ring=self.ring.lock().unwrap();
        let (physical,fd)=ring.owner_credit()?;
        let count=ring.count;
        let grant=self.qos.map_or(physical,|o|ring.qos.offered_credit(o,Instant::now(),wanted.min(MAX_READY_RAW),physical,count));
        // The fd describes an actual full kernel ring. A class cap is
        // not a pollable kernel event; existing owner deadlines recheck it.
        Ok((grant,fd))
    }
    fn readiness_fd(&self)->i32{self.ring.lock().unwrap().fd.as_raw_fd()}
    fn drain_until(&self,deadline:Instant)->StopResult{
        // Hold the physical publisher lock only for cold Stop. The pending
        // prefix is finite; no unrelated future owner can extend this drain.
        self.ring.lock().unwrap().drain_until(deadline)
    }
}
impl Drop for XskEndpoint{
    fn drop(&mut self){
        if let Some(o)=self.qos{
            self.ring.lock().unwrap().qos.unregister(o);
        }
    }
}
#[cfg(test)]
#[test]
fn l4_owner_ethernet_route_tokens_and_mac(){
    assert_eq!(word_after(&["10.0.0.2","via","10.0.0.1","dev","eth0"],"via"),Some("10.0.0.1"));
    assert_eq!(parse_ethernet_mac("02:00:00:00:00:01"),Ok([2,0,0,0,0,1]));
    assert!(parse_ethernet_mac("02:00:00:00:00").is_err());
}
/// Optional per-logical-session L3 TX ledger. An accepted copy is not
/// evidence of remote delivery. A short/uncertain copy is charged separately
/// at its full planned L3 length, never silently classed as accepted.
#[derive(Default)]
pub struct ScopedWireLedger{
    accepted_packets:AtomicU64,accepted_bytes:AtomicU64,
    uncertain_packets:AtomicU64,uncertain_bytes:AtomicU64,
}
impl ScopedWireLedger{
    pub fn enabled()->Option<Arc<Self>>{
        (std::env::var_os("WBD_H3227_WIRE_OBSERVE").as_deref()==Some(std::ffi::OsStr::new("1"))).then(||Arc::new(Self::default()))
    }
    fn accepted(&self,n:usize){self.accepted_packets.fetch_add(1,Ordering::Relaxed);self.accepted_bytes.fetch_add(n as u64,Ordering::Relaxed);}
    fn uncertain(&self,n:usize){self.uncertain_packets.fetch_add(1,Ordering::Relaxed);self.uncertain_bytes.fetch_add(n as u64,Ordering::Relaxed);}
    fn batch(&self,limit:usize,out:&TxBatchOutcome,mut len:impl FnMut(usize)->usize){
        let prefix=out.accepted_prefix.min(limit);
        let bytes=(0..prefix).map(&mut len).sum::<usize>();
        self.accepted_packets.fetch_add(prefix as u64,Ordering::Relaxed);
        self.accepted_bytes.fetch_add(bytes as u64,Ordering::Relaxed);
        if let Some(i)=out.uncertain_index{if i>=prefix&&i<limit{self.uncertain(len(i));}}
    }
    pub fn snapshot(&self)->[u64;4]{
        [self.accepted_packets.load(Ordering::Relaxed),self.accepted_bytes.load(Ordering::Relaxed),
        self.uncertain_packets.load(Ordering::Relaxed),self.uncertain_bytes.load(Ordering::Relaxed)]
    }
    pub fn report(&self,carrier:&str,generation:u32){
        let [packets,bytes,uncertain_packets,uncertain_bytes]=self.snapshot();
        eprintln!("H3227_WIRE_STOP carrier={} generation={} accepted_packets={} accepted_l3_bytes={} uncertain_packets={} uncertain_l3_bytes={}",carrier,generation,packets,bytes,uncertain_packets,uncertain_bytes);
    }
}
#[cfg(test)]
#[test]
fn h3227_wire_prefix_uncertain_and_shared_session(){
    let ledger=Arc::new(ScopedWireLedger::default());
    let next=ledger.clone();
    let isolated=Arc::new(ScopedWireLedger::default());
    isolated.accepted(999);
    ledger.batch(4,&TxBatchOutcome{accepted_prefix:2,uncertain_index:Some(2),error:Some(TxError::IoFailed)},|i|100+i);
    next.accepted(60);
    next.batch(2,&TxBatchOutcome::copied_all(2),|i|200+i);
    assert_eq!(ledger.snapshot(),[5,662,1,102]);
    next.batch(4,&TxBatchOutcome{accepted_prefix:0,uncertain_index:None,error:Some(TxError::IoFailed)},|_|panic!("not copied"));
    assert_eq!(ledger.snapshot(),[5,662,1,102]);
    assert_eq!(isolated.snapshot(),[1,999,0,0]);
}

// Diagnostic only: exceptional native RAW faults (no hot-path timing).
#[derive(Default)]
struct H3285AndroidRawFaultDiag {
    last:Option<Instant>,
    first_kernel:bool,
    first_preflight:bool,
    first_poison:bool,
}
impl H3285AndroidRawFaultDiag {
    fn should_report(&mut self,now:Instant,kernel:bool,poison:bool)->bool{
        let first=if kernel{!std::mem::replace(&mut self.first_kernel,true)}
                  else{!std::mem::replace(&mut self.first_preflight,true)};
        let first_poison=poison&&!std::mem::replace(&mut self.first_poison,true);
        if first||first_poison||self.last.is_none_or(|at|now.saturating_duration_since(at)>=Duration::from_secs(1)){
            self.last=Some(now);true
        }else{false}
    }
}
#[cfg(test)]
#[test]
fn h3285_android_raw_diag_first_kernel_preflight_poison_and_rate_limit(){
    let mut s=H3285AndroidRawFaultDiag::default();let n=Instant::now();
    assert!(s.should_report(n,true,false));
    assert!(!s.should_report(n,true,false));
    assert!(s.should_report(n,false,false));
    assert!(s.should_report(n,true,true));
    assert!(!s.should_report(n,false,true));
    assert!(!s.should_report(n+Duration::from_millis(999),true,true));
    assert!(s.should_report(n+Duration::from_secs(1),false,true));
}
// H3285: a genuine local RAW write-memory stall, not congestion or
// a received ACK. Require real zero-copy EAGAIN events, identical high
// kernel outq and non-writability over a bounded sampling interval.
const H3285_RAW_STALL_SAMPLE:Duration=Duration::from_millis(100);
const H3285_RAW_STALL_AGE:Duration=Duration::from_secs(2);
const H3285_RAW_STALL_MIN_SAMPLES:u32=5;
#[derive(Default)]
struct H3285RawStall {
    sampled_at:Option<Instant>,
    stagnant_since:Option<Instant>,
    readback:Option<RawTxSocketReadback>,
    samples:u32,
}
fn h3285_raw_stall_queue(s:RawTxSocketReadback)->bool{
    s.sndbuf_effective_bytes>0&&!s.poll_writable&&!s.poll_error&&
        s.outq_bytes.is_some_and(|q|i64::from(q)*10>=i64::from(s.sndbuf_effective_bytes)*9)
}
impl H3285RawStall{
    fn observe(&mut self,now:Instant,readback:Option<RawTxSocketReadback>)->bool{
        self.sampled_at=Some(now);
        let Some(s)=readback.filter(|s|h3285_raw_stall_queue(*s)) else{
            self.stagnant_since=None;self.readback=None;self.samples=0;return false
        };
        if self.readback==Some(s){self.samples=self.samples.saturating_add(1);}
        else{self.readback=Some(s);self.stagnant_since=Some(now);self.samples=1;}
        self.samples>=H3285_RAW_STALL_MIN_SAMPLES&&self.stagnant_since
            .is_some_and(|at|now.saturating_duration_since(at)>=H3285_RAW_STALL_AGE)
    }
}
#[cfg(test)]
#[test]
fn h3285_raw_stall_requires_real_observations_same_high_queue_and_time(){
    let start=Instant::now();
    let full=RawTxSocketReadback{sndbuf_effective_bytes:229376,poll_writable:false,poll_error:false,outq_bytes:Some(230528)};
    let mut s=H3285RawStall::default();
    for i in 0..20{assert!(!s.observe(start+Duration::from_millis(i*100),Some(full)))}
    assert!(s.observe(start+Duration::from_secs(2),Some(full)));
    let changed=RawTxSocketReadback{outq_bytes:Some(230016),..full};
    assert!(!s.observe(start+Duration::from_millis(2100),Some(changed)));
    assert!(!s.observe(start+Duration::from_millis(2200),Some(RawTxSocketReadback{outq_bytes:None,..full})));
    assert!(!s.observe(start+Duration::from_millis(2300),Some(RawTxSocketReadback{poll_writable:true,..full})));
    assert!(!s.observe(start+Duration::from_millis(2400),Some(RawTxSocketReadback{poll_error:true,..full})));
    assert!(!s.observe(start+Duration::from_millis(2500),Some(RawTxSocketReadback{outq_bytes:Some(1024),..full})));
    assert!(!s.observe(start+Duration::from_secs(5),Some(full)));
    assert!(!s.observe(start+Duration::from_secs(7),Some(full))); // only two actual failure samples
    s=H3285RawStall::default(); // actual accepted write resets epoch
    assert!(!s.observe(start+Duration::from_secs(8),Some(full)));
}

// H3305: a bounded RAW *opportunity*, not an exact socket descriptor/CQ
// reservation. BQL/TSQ-inspired feedback uses only real kernel copy results;
// RAW has no authoritative per-record completion counter. No buffer growth,
// new queue, worker, extra syscall on the healthy path, or PN reuse.
const H3305_RAW_RECHECK:Duration=Duration::from_millis(1);
const H3305_MAX_SLOTS:u8=32;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct H3305RawCreditState{limit:u8,blocked:bool,full:u8}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum H3305RawCreditEvent{None,Zero,Partial,Grow,Progress}
impl H3305RawCreditState{
    fn healthy()->Self{Self{limit:H3305_MAX_SLOTS,blocked:false,full:0}}
    fn encode(self)->u64{u64::from(self.limit)|(u64::from(self.blocked)<<8)|(u64::from(self.full)<<16)}
    fn decode(value:u64)->Option<Self>{
        let limit=(value&255) as u8;
        if limit==0{return None}
        Some(Self{limit,blocked:value&(1<<8)!=0,full:((value>>16)&255) as u8})
    }
    fn result(&mut self,attempted:usize,copied:usize,zero_eagain:bool,positive_partial:bool,full_copy:bool)->H3305RawCreditEvent{
        if attempted==0||copied>attempted{return H3305RawCreditEvent::None}
        if zero_eagain&&copied==0{
            self.blocked=true;self.full=0;
            self.limit=(self.limit/2).clamp(1,4);
            return H3305RawCreditEvent::Zero
        }
        if positive_partial&&copied>0&&copied<attempted{
            // A positive prefix is proof only of those copies; errno of
            // the suffix is unknown. Lower the next bounded opportunity,
            // preserve mandatory same-scope route observation elsewhere.
            self.limit=(copied.min(usize::from(self.limit)) as u8).max(1);
            self.blocked=false;self.full=0;
            return H3305RawCreditEvent::Partial
        }
        if full_copy&&copied==attempted{
            if self.blocked{
                self.blocked=false;self.full=0;
                return H3305RawCreditEvent::Progress
            }
            // Ramp only on successful *full offered opportunities*.
            // Small unrelated control packets cannot enlarge a bulk quota.
            if self.limit<H3305_MAX_SLOTS&&attempted>=usize::from(self.limit){
                self.full=self.full.saturating_add(1);
                if self.full>=3{
                    self.limit=self.limit.saturating_mul(2).min(H3305_MAX_SLOTS);
                    self.full=0;return H3305RawCreditEvent::Grow
                }
            }
        }
        H3305RawCreditEvent::None
    }
    fn writable(&mut self)->bool{
        let was=self.blocked;
        if was{self.blocked=false;self.full=0;}
        was
    }
}
#[derive(Clone,Copy,Debug)]
pub struct H3305RawCredit{
    pub slots:usize,
    /// In the blocked case, an actual FD to wait for POLLOUT. A throttled
    /// re-check omits the level-triggered FD to avoid spin until recheck_at.
    pub readiness_fd:Option<i32>,
    pub recheck_at:Option<Instant>,
    /// Actual POLLERR, not writable capacity. One existing pending/due
    /// record may probe the real M4 error path; never read fresh TUN.
    pub error_probe:bool,
}
#[derive(Clone,Copy,Debug)]
pub struct H3305RawCreditStats{
    pub attempted:u64,pub copied:u64,pub partial:u64,pub zero_eagain:u64,
    pub limited:u64,pub blocked:u64,pub min_grant:u64,pub readiness_checks:u64,
    pub writable_reopens:u64,pub grows:u64,pub error_probes:u64,pub end_limit:u64,pub blocked_now:bool,
}
#[derive(Default)]
struct H3305RawPollTimes{last:Option<Instant>,error_probe:Option<Instant>}
struct H3305RawCreditInner{
    // Zero is disabled. The owner explicitly enables this only for an
    // eligible RAW FD. All writes are serialized by the original TX lock;
    // ordinary ready-budget observation is just a relaxed atomic read.
    state:AtomicU64,
    poll_at:Mutex<H3305RawPollTimes>,
    attempted:AtomicU64,copied:AtomicU64,partial:AtomicU64,zero_eagain:AtomicU64,
    limited:AtomicU64,blocked:AtomicU64,min_grant:AtomicU64,readiness_checks:AtomicU64,
    writable_reopens:AtomicU64,grows:AtomicU64,error_probes:AtomicU64,
}
impl Default for H3305RawCreditInner{
    fn default()->Self{
        Self{state:AtomicU64::new(0),poll_at:Mutex::new(H3305RawPollTimes::default()),attempted:AtomicU64::new(0),
            copied:AtomicU64::new(0),partial:AtomicU64::new(0),zero_eagain:AtomicU64::new(0),
            limited:AtomicU64::new(0),blocked:AtomicU64::new(0),min_grant:AtomicU64::new(32),
            readiness_checks:AtomicU64::new(0),writable_reopens:AtomicU64::new(0),grows:AtomicU64::new(0),error_probes:AtomicU64::new(0)}
    }
}
impl H3305RawCreditInner{
    fn state(&self)->Option<H3305RawCreditState>{H3305RawCreditState::decode(self.state.load(Ordering::Relaxed))}
    fn store(&self,s:H3305RawCreditState){self.state.store(s.encode(),Ordering::Relaxed);}
    fn result(&self,attempted:usize,copied:usize,zero:bool,partial:bool,full:bool){
        let Some(mut s)=self.state()else{return};
        if attempted==0||copied>attempted{return}
        self.attempted.fetch_add(attempted as u64,Ordering::Relaxed);
        self.copied.fetch_add(copied as u64,Ordering::Relaxed);
        let old=s;
        match s.result(attempted,copied,zero,partial,full){
            H3305RawCreditEvent::Zero=>{self.zero_eagain.fetch_add(1,Ordering::Relaxed);},
            H3305RawCreditEvent::Partial=>{self.partial.fetch_add(1,Ordering::Relaxed);},
            H3305RawCreditEvent::Grow=>{self.grows.fetch_add(1,Ordering::Relaxed);},
            H3305RawCreditEvent::Progress=>{self.writable_reopens.fetch_add(1,Ordering::Relaxed);},
            H3305RawCreditEvent::None=>{},
        }
        if s!=old{self.store(s);}
    }
    fn batch_result(&self,attempted:usize,result:&KernelSendReport){
        if attempted==0||matches!(result.signal,KernelSendSignal::PreflightRejected|KernelSendSignal::Stopping){return}
        let copied=result.outcome.accepted_prefix;
        let definite=result.outcome.uncertain_index.is_none();
        self.result(attempted,copied,
            definite&&copied==0&&result.signal==KernelSendSignal::Backpressure,
            definite&&copied>0&&copied<attempted&&matches!(result.signal,
                KernelSendSignal::PartialErrnoUnavailable|KernelSendSignal::Backpressure),
            definite&&copied==attempted&&result.signal==KernelSendSignal::None&&result.outcome.error.is_none());
    }
    fn offer(&self,slots:usize,readiness_fd:Option<i32>,recheck_at:Option<Instant>)->H3305RawCredit{
        if slots<usize::from(H3305_MAX_SLOTS){
            self.limited.fetch_add(1,Ordering::Relaxed);
            self.min_grant.fetch_min(slots as u64,Ordering::Relaxed);
        }
        if slots==0{self.blocked.fetch_add(1,Ordering::Relaxed);}
        H3305RawCredit{slots,readiness_fd,recheck_at,error_probe:false}
    }
    fn error_probe(&self,now:Instant,times:&mut H3305RawPollTimes)->H3305RawCredit{
        if let Some(at)=times.error_probe{
            let next=at+H3285_RAW_STALL_SAMPLE;
            if now<next{return self.offer(0,None,Some(next));}
        }
        times.error_probe=Some(now);
        self.error_probes.fetch_add(1,Ordering::Relaxed);
        let mut probe=self.offer(1,None,Some(now+H3285_RAW_STALL_SAMPLE));probe.error_probe=true;probe
    }
    fn stats(&self)->Option<H3305RawCreditStats>{
        let s=self.state()?;
        Some(H3305RawCreditStats{attempted:self.attempted.load(Ordering::Relaxed),
            copied:self.copied.load(Ordering::Relaxed),partial:self.partial.load(Ordering::Relaxed),
            zero_eagain:self.zero_eagain.load(Ordering::Relaxed),limited:self.limited.load(Ordering::Relaxed),
            blocked:self.blocked.load(Ordering::Relaxed),min_grant:self.min_grant.load(Ordering::Relaxed),
            readiness_checks:self.readiness_checks.load(Ordering::Relaxed),writable_reopens:self.writable_reopens.load(Ordering::Relaxed),
            grows:self.grows.load(Ordering::Relaxed),error_probes:self.error_probes.load(Ordering::Relaxed),end_limit:u64::from(s.limit),blocked_now:s.blocked})
    }
}

#[cfg(test)]
#[test]
fn h3305_raw_credit_healthy_and_real_stall_recovery_ramp(){
    let mut s=H3305RawCreditState::healthy();
    assert_eq!(H3305RawCreditState::decode(0),None);
    assert_eq!(H3305RawCreditState::decode(s.encode()),Some(s));
    for _ in 0..8{assert_eq!(s.result(32,32,false,false,true),H3305RawCreditEvent::None);}
    assert_eq!(s.limit,32);assert!(!s.blocked);
    assert_eq!(s.result(32,0,true,false,false),H3305RawCreditEvent::Zero);
    assert!(s.blocked);assert_eq!(s.limit,4);
    assert_eq!(s.result(1,0,false,false,false),H3305RawCreditEvent::None);
    assert!(s.blocked);assert!(s.writable());assert!(!s.blocked);
    for _ in 0..8{s.result(1,1,false,false,true);}
    assert_eq!(s.limit,4); // isolated controls cannot grow this offer
    for limit in [4,8,16]{
        assert_eq!(s.limit,limit);
        for _ in 0..3{s.result(usize::from(limit),usize::from(limit),false,false,true);}
    }
    assert_eq!(s.limit,32);
}
#[cfg(test)]
#[test]
fn h3305_raw_credit_report_classifies_only_definite_capacity_events(){
    use KernelSendSignal as S;
    let inner=H3305RawCreditInner::default();
    let report=|n,uncertain,signal|KernelSendReport{
        outcome:TxBatchOutcome{accepted_prefix:n,uncertain_index:uncertain,error:Some(TxError::IoFailed)},signal};
    inner.batch_result(32,&report(6,None,S::PartialErrnoUnavailable));
    assert!(inner.stats().is_none()); // disabled instrument
    inner.store(H3305RawCreditState::healthy());
    inner.batch_result(32,&report(6,None,S::PartialErrnoUnavailable));
    let s=inner.state().unwrap();assert_eq!(s.limit,6);assert!(!s.blocked);
    for signal in [S::MtuExceeded,S::RouteUnavailable,S::DeviceUnavailable,S::Interrupted,S::OtherErrno(105)]{
        inner.batch_result(6,&report(0,Some(0),signal));assert_eq!(inner.state(),Some(s));
    }
    inner.batch_result(6,&report(0,Some(0),S::Backpressure));assert_eq!(inner.state(),Some(s));
    let before=inner.stats().unwrap().attempted;
    inner.batch_result(6,&report(0,None,S::PreflightRejected));assert_eq!(inner.stats().unwrap().attempted,before);
    inner.batch_result(6,&report(0,None,S::Backpressure));
    assert!(inner.state().unwrap().blocked);
    assert_eq!(inner.stats().unwrap().copied,6);
    assert_eq!(inner.stats().unwrap().partial,1);
    assert_eq!(inner.stats().unwrap().zero_eagain,1);
}
#[cfg(test)]
#[test]
fn h3305_raw_credit_offer_stats_and_minimum_no_fabricated_copy(){
    let inner=H3305RawCreditInner::default();
    inner.store(H3305RawCreditState::healthy());
    let _=inner.offer(32,None,None);let _=inner.offer(8,None,None);
    let _=inner.offer(0,Some(3),None);
    let stats=inner.stats().unwrap();
    assert_eq!((stats.attempted,stats.copied,stats.limited,stats.blocked,stats.min_grant),(0,0,2,1,0));
    assert_eq!(stats.end_limit,32);
}
#[cfg(test)]
#[test]
fn h3305_raw_credit_prior_real_eagain_still_qualifies_h3285_samples(){
    let inner=H3305RawCreditInner::default();
    inner.store(H3305RawCreditState::healthy());
    inner.result(32,0,true,false,false); // one actual EAGAIN starts episode
    let start=Instant::now();
    let full=RawTxSocketReadback{sndbuf_effective_bytes:229376,poll_writable:false,poll_error:false,outq_bytes:Some(230528)};
    let mut stall=H3285RawStall::default();
    for i in 0..20{
        // Read-only observations from the same blocked FD; do not invent
        // another successful or failed M4 send while waiting for readiness.
        assert!(!stall.observe(start+Duration::from_millis(i*100),Some(full)));
        assert!(inner.state().unwrap().blocked);
    }
    assert!(stall.observe(start+Duration::from_secs(2),Some(full)));
    assert_eq!(inner.stats().unwrap().zero_eagain,1);
    assert_eq!(inner.stats().unwrap().copied,0);
}
#[cfg(test)]
#[test]
fn h3305_raw_credit_real_kernel_eagain_and_pollout(){
    use std::os::unix::net::UnixDatagram;
    let (tx,rx)=UnixDatagram::pair().unwrap();
    tx.set_nonblocking(true).unwrap();rx.set_nonblocking(true).unwrap();
    let frame=[0u8;512];
    let mut sends=0u32;
    for _ in 0..65536{
        match tx.send(&frame){
            Ok(n)=>{assert_eq!(n,frame.len());sends+=1;},
            Err(e)=>{assert_eq!(e.raw_os_error(),Some(11));break;}
        }
    }
    assert!(sends>0&&sends<65536);
    let mut s=H3305RawCreditState::healthy();
    s.result(1,0,true,false,false);assert!(s.blocked);
    let mut p=PollFd{fd:tx.as_raw_fd(),events:POLLOUT,revents:0};
    let n=unsafe{poll(&mut p,1,0)};assert!(n>=0);
    // Kernel readiness is a hint, not a guarantee of another message.
    // Do not require its immediate post-EAGAIN bit to be false on every OS.
    let mut got=[0u8;512];let mut drained=0;
    loop{match rx.recv(&mut got){Ok(n)=>{assert_eq!(n,frame.len());drained+=1;},Err(e)=>{assert_eq!(e.raw_os_error(),Some(11));break;}}}
    assert_eq!(drained,sends);
    p.revents=0;let n=unsafe{poll(&mut p,1,100)};assert!(n>0&&p.revents&POLLOUT!=0);
    assert!(s.writable());assert_eq!(s.limit,4);assert!(!s.blocked);
}
#[cfg(test)]
#[test]
fn h3305_raw_credit_error_probe_is_bounded_not_writable(){
    let inner=H3305RawCreditInner::default();
    inner.store(H3305RawCreditState::healthy());
    inner.result(32,0,true,false,false);
    let mut times=H3305RawPollTimes::default();let now=Instant::now();
    let probe=inner.error_probe(now,&mut times);
    assert_eq!(probe.slots,1);assert!(probe.error_probe);
    assert!(inner.state().unwrap().blocked);
    let wait=inner.error_probe(now+Duration::from_millis(99),&mut times);
    assert_eq!(wait.slots,0);assert!(!wait.error_probe);assert_eq!(wait.readiness_fd,None);
    assert!(inner.error_probe(now+Duration::from_millis(100),&mut times).error_probe);
    assert_eq!(inner.stats().unwrap().error_probes,2);assert_eq!(inner.stats().unwrap().copied,0);
    assert!(inner.state().unwrap().blocked);
}
pub struct ScopedRawIpv4Tx {
    fd:Option<OwnedFd>,
    ifindex:u32,
    ifname:String,
    generation:u32,
    mtu:usize,
    budget:ScopedRouteBudget,
    stopped:AtomicBool,
    borrow:BorrowFence,
    serialize:Mutex<()>,
    txtime_submitted:AtomicBool,
    game_fault_reported:AtomicBool,
    h3257_android_off_reobserve:bool,
    h3285_android_raw_fault:Mutex<H3285AndroidRawFaultDiag>,
    h3285_raw_stall:Mutex<H3285RawStall>,
    h3285_raw_stall_active:AtomicBool,
    h3285_raw_stall_ready:AtomicBool,
    h3285_raw_recovery_copy_pending:AtomicBool,
    h3285_raw_txtime_configured:AtomicBool,
    h3305_raw_credit:H3305RawCreditInner,
    xsk_tx:Option<Mutex<XskEndpoint>>,
    raw_ipv6_route:Option<(Ipv6Addr,Ipv6Addr)>,
    wire_ledger:OnceLock<Arc<ScopedWireLedger>>,
}
impl ScopedRawIpv4Tx {
    /// Open only after authenticated Go V4 Detach/Commit in the SAME
    /// network namespace. Interface name+ifindex/actual MTU must match.
    /// No unprivileged UDP fallback on ENOPERM/CAP_NET_RAW failure.
    pub fn open(ifname:&str,expected_ifindex:u32,generation:u32)
        ->Result<Self,RawTxError>{
        Self::open_selected(ifname,expected_ifindex,generation,None,None)
    }
    // Ordinary Android devices need not support AF_XDP. Use the same
    // IPPROTO_RAW/IPV6_HDRINCL family as the owned original Go cold FD.
    #[cfg(any(target_os="android",test))]
    pub fn open_android_raw_ipv6(ifname:&str,ifindex:u32,generation:u32,src:Ipv6Addr,dst:Ipv6Addr)
        ->Result<Self,RawTxError>{
        let usable=|ip:Ipv6Addr|!ip.is_unspecified()&&!ip.is_multicast()&&ip.to_ipv4_mapped().is_none();
        if !usable(src)||!usable(dst)||src==dst{return Err(RawTxError::InvalidScope)}
        Self::open_selected(ifname,ifindex,generation,None,Some((src,dst)))
    }
    fn open_selected(ifname:&str,expected_ifindex:u32,generation:u32,
        route:Option<(IpAddr,IpAddr)>,raw_ipv6_route:Option<(Ipv6Addr,Ipv6Addr)>)
        ->Result<Self,RawTxError>{
        if generation==0 || ifname.is_empty() || ifname.len()>15 ||
            !ifname.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){
            return Err(RawTxError::InvalidInterface)
        }
        let actual=interface_index(ifname).map_err(|_|RawTxError::InvalidInterface)?;
        if actual==0 || actual!=expected_ifindex {
            return Err(RawTxError::InvalidInterface)
        }
        let observed=observe_interface_mtu(ifname,actual)
            .map_err(|_|RawTxError::InvalidInterface)?;
        let (fd,xsk_tx)=if let Some((source,peer))=route{
            (None,Some(Mutex::new(XskEndpoint::routed(ifname,actual,source,peer)?)))
        }else{
        // SAFETY: Linux raw fd ownership is transferred into OwnedFd once.
        let (family,level,header_option)=if raw_ipv6_route.is_some(){(AF_INET6,IPPROTO_IPV6,IPV6_HDRINCL)}
            else{(AF_INET,IPPROTO_IP,IP_HDRINCL)};
        let descriptor=unsafe{socket(family,SOCK_RAW|SOCK_NONBLOCK|SOCK_CLOEXEC,
            IPPROTO_RAW)};
        if descriptor<0{return Err(RawTxError::Kernel(errno()))}
        let fd=unsafe{OwnedFd::from_raw_fd(descriptor)};
        let name=CString::new(ifname).map_err(|_|RawTxError::InvalidInterface)?;
        // SAFETY: kernel copies live NUL-terminated validated name.
        let rc=unsafe{setsockopt(fd.as_raw_fd(),SOL_SOCKET,SO_BINDTODEVICE,
            name.as_ptr().cast(),name.as_bytes_with_nul().len() as u32)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        let on:c_int=1;
        // SAFETY: live aligned c_int and fd, explicit userspace IP header.
        let rc=unsafe{setsockopt(fd.as_raw_fd(),level,header_option,
            (&on as *const c_int).cast(),std::mem::size_of::<c_int>() as u32)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        if let Some((source,_))=raw_ipv6_route{
            let addr=SockAddrIn6::raw(source,actual);
            let rc=unsafe{bind(fd.as_raw_fd(),(&addr as *const SockAddrIn6).cast(),
                std::mem::size_of::<SockAddrIn6>() as u32)};
            if rc!=0{return Err(RawTxError::Kernel(errno()))}
        }
        (Some(fd),None)
        };
        let budget=if raw_ipv6_route.is_some()||route.is_some_and(|(_,peer)|peer.is_ipv6()){
            ScopedRouteBudget::open_ipv6(ifname,actual,generation,observed.kernel_mtu)
        }else{ScopedRouteBudget::open(ifname,actual,generation,observed.kernel_mtu)}
            .map_err(|_|RawTxError::InvalidInterface)?;
        Ok(Self{
            fd,ifindex:actual,ifname:ifname.to_owned(),generation,
            mtu:observed.kernel_mtu as usize,budget,stopped:AtomicBool::new(false),
            borrow:BorrowFence::default(),serialize:Mutex::new(()),txtime_submitted:AtomicBool::new(false),game_fault_reported:AtomicBool::new(false),xsk_tx,raw_ipv6_route,wire_ledger:OnceLock::new(),
            h3285_android_raw_fault:Mutex::new(H3285AndroidRawFaultDiag::default()),
            h3285_raw_stall:Mutex::new(H3285RawStall::default()),
            h3285_raw_stall_active:AtomicBool::new(false),
            h3285_raw_stall_ready:AtomicBool::new(false),
            h3285_raw_recovery_copy_pending:AtomicBool::new(false),
            h3285_raw_txtime_configured:AtomicBool::new(false),
            h3305_raw_credit:H3305RawCreditInner::default(),
            h3257_android_off_reobserve:cfg!(target_os="android")&&route.is_none()&&raw_ipv6_route.is_none()&&std::env::var_os("WBD_H3257_OFF_PARTIAL_REOBSERVE").map_or(true,|v|v==std::ffi::OsStr::new("1"))
        })
    }
    // Called only after exceptional preflight/send result. Ordinary packets
    // do not touch the diagnostic mutex or read a new clock. A permanent
    // poison is reported once immediately, even after a pressure sample.
    fn h3285_android_raw_report(&self,kernel:bool,stage:&str,port:u16,
        reason:std::fmt::Arguments<'_>,submitted:usize,copied:usize,
        uncertain:Option<usize>,action:&str){
        if !cfg!(target_os="android")||self.xsk_tx.is_some(){return}
        let permanently_invalid=self.budget.is_invalid();
        let Ok(mut diag)=self.h3285_android_raw_fault.lock() else{return};
        if !diag.should_report(Instant::now(),kernel,permanently_invalid){return}
        eprintln!("H3285_ANDROID_RAW_TX_FAULT generation={} port={} ifindex={} family={} kernel={} stage={} reason={} submitted={} copied={} uncertain={:?} action={} permanent_invalid={}",
            self.generation,port,self.ifindex,if self.raw_ipv6_route.is_some(){6}else{4},kernel,stage,reason,submitted,copied,uncertain,action,permanently_invalid);
    }
    fn h3285_raw_recovery_eligible(&self)->bool{
        self.fd.is_some()&&!self.h3285_raw_txtime_configured.load(Ordering::Relaxed)
            &&!self.txtime_submitted.load(Ordering::Relaxed)
    }
    // Existing serialize guard spans the actual send/copy receipt. Successful
    // healthy batches do not sample clocks or lock the local stall state.
    fn h3285_raw_actual_result(&self,port:u16,copied:usize,zero_eagain:bool,authenticated_record:bool){
        if !self.h3285_raw_recovery_eligible(){return}
        if copied>0{
            if self.h3285_raw_stall_active.load(Ordering::Relaxed){
                if let Ok(mut state)=self.h3285_raw_stall.lock(){*state=H3285RawStall::default();}
                self.h3285_raw_stall_active.store(false,Ordering::Relaxed);
                self.h3285_raw_stall_ready.store(false,Ordering::Release);
            }
            if authenticated_record&&self.h3285_raw_recovery_copy_pending.load(Ordering::Relaxed){
                self.h3285_raw_recovery_copy_pending.store(false,Ordering::Relaxed);
                eprintln!("H3285_RAW_STALL_RECOVERY_COPY generation={} port={} fd={} copied={}",self.generation,port,self.raw_fd(),copied);
            }
            return
        }
        if !zero_eagain{return}
        let now=Instant::now();
        let Ok(mut state)=self.h3285_raw_stall.lock()else{return};
        self.h3285_raw_stall_active.store(true,Ordering::Relaxed);
        if state.sampled_at.is_some_and(|at|now.saturating_duration_since(at)<H3285_RAW_STALL_SAMPLE){return}
        self.h3285_raw_observe_sample(port,now,&mut state,self.diagnostic_tx_socket().ok());
    }
    // Both a real EAGAIN and a subsequent active blocked-FD observation
    // use exactly the same unchanged H3285 queue/age/sample predicate.
    fn h3285_raw_observe_sample(&self,port:u16,now:Instant,state:&mut H3285RawStall,readback:Option<RawTxSocketReadback>){
        let was_ready=self.h3285_raw_stall_ready.load(Ordering::Relaxed);
        let ready=state.observe(now,readback);
        self.h3285_raw_stall_ready.store(ready,Ordering::Release);
        if ready&&!was_ready{
            eprintln!("H3285_RAW_STALL_DETECTED generation={} port={} fd={} samples={} age_ms={} socket={:?}",self.generation,port,self.raw_fd(),state.samples,state.stagnant_since.map_or(0,|at|now.saturating_duration_since(at).as_millis()),state.readback);
        }
    }

    /// Cold exact owner opt-in only; no environment lookup in the platform.
    /// A replacement RAW FD or new owner independently enables its own state.
    pub fn h3305_enable_raw_credit(&self)->bool{
        if !self.h3285_raw_recovery_eligible()||self.is_stopping()||self.budget.is_invalid(){return false}
        // Ordinary owner turns may re-announce the same FD. Only the cold
        // transition from disabled needs a locked atomic compare/exchange.
        if self.h3305_raw_credit_enabled(){return true}
        let _=self.h3305_raw_credit.state.compare_exchange(0,H3305RawCreditState::healthy().encode(),
            Ordering::Relaxed,Ordering::Relaxed);
        self.h3305_raw_credit_enabled()
    }
    pub fn h3305_raw_credit_enabled(&self)->bool{
        self.h3305_raw_credit.state().is_some()&&self.h3285_raw_recovery_eligible()
    }
    pub fn h3305_raw_credit_stats(&self)->Option<H3305RawCreditStats>{self.h3305_raw_credit.stats()}
    /// Native owner turn, before source sealing. Only the actual synchronous
    /// driver report or a real POLLOUT observation can release a blocked
    /// software opportunity. This is not a kernel capacity reservation.
    pub fn h3305_raw_credit(&self,now:Instant,port:u16)->Result<Option<H3305RawCredit>,RawTxError>{
        if !self.h3305_raw_credit_enabled(){return Ok(None)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let inner=&self.h3305_raw_credit;
        let Some(s)=inner.state()else{return Ok(None)};
        if !s.blocked{return Ok(Some(inner.offer(usize::from(s.limit),None,None)))}
        // Pressure-only existing TX serialization: a concurrent genuine
        // positive copy must not be overwritten by a stale blocked sample.
        let _serial=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let Some(mut s)=inner.state()else{return Ok(None)};
        if !s.blocked{return Ok(Some(inner.offer(usize::from(s.limit),None,None)))}
        let mut checked=inner.poll_at.lock().map_err(|_|RawTxError::InvalidInterface)?;
        if let Some(at)=checked.error_probe{
            let next=at+H3285_RAW_STALL_SAMPLE;
            if now<next{return Ok(Some(inner.offer(0,None,Some(next))))}
        }
        if let Some(at)=checked.last{
            let next=at+H3305_RAW_RECHECK;
            if now<next{return Ok(Some(inner.offer(0,None,Some(next))))}
        }
        checked.last=Some(now);
        inner.readiness_checks.fetch_add(1,Ordering::Relaxed);
        let mut observed=None;
        // No fabricated EAGAIN. This observation is only allowed while an
        // earlier actual authenticated RAW 0-copy EAGAIN marked H3285 active.
        // Keep its original 100ms readback interval and same-high >=2s/5
        // predicate even though new application sources no longer hammer it.
        if self.h3285_raw_stall_active.load(Ordering::Relaxed){
            let mut stall=self.h3285_raw_stall.lock().map_err(|_|RawTxError::InvalidInterface)?;
            if stall.sampled_at.map_or(true,|at|now.saturating_duration_since(at)>=H3285_RAW_STALL_SAMPLE){
                let readback=self.diagnostic_tx_socket().ok();
                self.h3285_raw_observe_sample(port,now,&mut stall,readback);
                observed=readback.map(|r|(r.poll_writable,r.poll_error));
            }
        }
        let (writable,poll_error)=if let Some(pair)=observed{pair}else{
            let mut p=PollFd{fd:self.raw_fd(),events:POLLOUT,revents:0};
            let n=unsafe{poll(&mut p,1,0)};
            if n<0{
                let e=errno();
                // Interrupted readiness observation is not a carrier fault
                // or writable credit. Keep the existing blocked opportunity.
                if e==4{return Ok(Some(inner.offer(0,None,Some(now+H3305_RAW_RECHECK))))}
                return Err(RawTxError::Kernel(e))
            }
            if n>0&&p.revents&(POLLHUP|POLLNVAL)!=0{return Err(RawTxError::InvalidInterface)}
            (n>0&&p.revents&POLLOUT!=0,n>0&&p.revents&POLLERR!=0)
        };
        if poll_error{
            // POLLERR is not writable credit or a send errno. Permit at
            // most one actual M4 fault probe of already-admitted/due work
            // per 100ms, no fresh TUN, to preserve the typed errno path.
            // Until its real result the state remains blocked.
            return Ok(Some(inner.error_probe(now,&mut checked)))
        }
        if writable{
            if s.writable(){
                inner.store(s);inner.writable_reopens.fetch_add(1,Ordering::Relaxed);
            }
            return Ok(Some(inner.offer(usize::from(s.limit),None,None)))
        }
        Ok(Some(inner.offer(0,Some(self.raw_fd()),Some(now+H3305_RAW_RECHECK))))
    }
    fn h3305_raw_batch_result(&self,attempted:usize,result:&KernelSendReport){
        if self.h3305_raw_credit_enabled(){self.h3305_raw_credit.batch_result(attempted,result);}
    }
    fn h3305_raw_single_result(&self,copied:bool,zero_eagain:bool){
        if self.h3305_raw_credit_enabled(){
            // Real single-record EAGAIN still blocks, but isolated single
            // copies only prove progress, never grow a bulk quota.
            self.h3305_raw_credit.result(1,usize::from(copied),zero_eagain,false,false);
            if copied{self.h3305_raw_cosmetic_progress();}
        }
    }
    fn h3305_raw_cosmetic_progress(&self){
        if !self.h3305_raw_credit_enabled(){return}
        let inner=&self.h3305_raw_credit;
        if let Some(mut s)=inner.state(){
            if s.writable(){inner.store(s);inner.writable_reopens.fetch_add(1,Ordering::Relaxed);}
        }
    }
    /// Cold Game authenticated scope selection only. A permanently
    /// invalid RAW FD cannot be reinstalled by a later port-only command;
    /// this does not relax the existing L4 path policy.
    pub fn h3286_raw_scope_reusable(&self)->bool{
        !self.is_stopping()&&(self.uses_l4()||!self.budget.is_invalid())
    }
    pub fn h3285_raw_stall_ready(&self)->bool{
        self.h3285_raw_recovery_eligible()&&self.h3285_raw_stall_ready.load(Ordering::Acquire)&&!self.is_stopping()&&!self.budget.is_invalid()
    }
    // Owner verifies authenticated route/MTU and a genuine empty fresh FD
    // before using this final readback. Preparing a replacement never
    // mutates or reopens a poisoned path. Only the owner retires the old FD.
    pub fn h3285_raw_stall_confirm(&self)->Option<RawTxSocketReadback>{
        if !self.h3285_raw_stall_ready(){return None}
        let _serial=self.serialize.lock().ok()?;
        if !self.h3285_raw_stall_ready(){return None}
        let mut state=self.h3285_raw_stall.lock().ok()?;
        let latest=self.diagnostic_tx_socket().ok();
        if latest.is_some()&&latest==state.readback&&latest.is_some_and(h3285_raw_stall_queue){latest}
        else{let _=state.observe(Instant::now(),latest);self.h3285_raw_stall_ready.store(false,Ordering::Release);None}
    }
    // Same cold owner, exact original peer and actual kernel PMTU; the
    // caller independently verifies the authenticated record/MSS budget.
    pub fn h3285_raw_replacement_route(&self,destination:IpAddr,route_mtu:u32)->bool{
        if !self.h3285_raw_recovery_eligible()||self.is_stopping(){return false}
        let got=match destination{
            IpAddr::V4(ip) if self.raw_ipv6_route.is_none()=>self.budget.send_budget(ip),
            IpAddr::V6(ip) if self.raw_ipv6_route.is_some_and(|(_,peer)|peer==ip)=>self.budget.send_budget_ipv6(ip),
            _=>return false,
        };
        got.is_ok_and(|mtu|mtu==route_mtu as usize)
    }
    pub fn h3285_raw_mark_replacement(&self){
        if self.h3285_raw_recovery_eligible(){self.h3285_raw_recovery_copy_pending.store(true,Ordering::Relaxed);}
    }
    /// Actual per-owner L4 egress; no process-level MAC/peer configuration.
    pub fn open_l4(ifname:&str,ifindex:u32,generation:u32,source:Ipv4Addr,peer:Ipv4Addr)
        ->Result<Self,RawTxError>{
        Self::open_selected(ifname,ifindex,generation,Some((source.into(),peer.into())),None)
    }
    pub fn open_l4_ipv6(ifname:&str,ifindex:u32,generation:u32,source:Ipv6Addr,peer:Ipv6Addr)->Result<Self,RawTxError>{
        Self::open_selected(ifname,ifindex,generation,Some((source.into(),peer.into())),None)
    }
    pub fn with_wire_ledger(self,ledger:Option<Arc<ScopedWireLedger>>)->Self{if let Some(l)=ledger{self.bind_wire_ledger(l).expect("new scope");}self}
    pub fn bind_wire_ledger(&self,ledger:Arc<ScopedWireLedger>)->Result<(),RawTxError>{
        if let Some(old)=self.wire_ledger.get(){return if Arc::ptr_eq(old,&ledger){Ok(())}else{Err(RawTxError::InvalidScope)}}
        self.wire_ledger.set(ledger).map_err(|_|RawTxError::InvalidScope)
    }
    pub fn wire_ledger(&self)->Option<Arc<ScopedWireLedger>>{self.wire_ledger.get().cloned()}
    fn note_wire_batch<H:FrozenRecordHandle>(&self,records:&[H],sizes:&[usize],limit:usize,out:&TxBatchOutcome){
        if let Some(l)=self.wire_ledger.get(){
            l.batch(limit,out,|i|sizes[i]+wbd_types::buffer_contract::driver_read(&records[i]).wire.len());
        }
    }
    fn note_wire_one(&self,planned:usize,actual:usize){
        if let Some(l)=self.wire_ledger.get(){if planned==actual{l.accepted(planned)}else{l.uncertain(planned)}}
    }
    fn raw_fd(&self)->i32{self.fd.as_ref().expect("RAW probe owner").as_raw_fd()}
    pub fn uses_l4(&self)->bool{self.xsk_tx.is_some()}
    pub fn xsk_m4_worker(&self)->Option<Arc<XskM4Worker>>{self.xsk_m4_worker_with_init(||true)}
    /// Lazily create exactly one execution worker on the real shared ring.
    /// Init executes once on the new thread (e.g. caller's verified CPU pin).
    /// No worker is created for RAW, disabled, stopping or failed init.
    /// Existing poisoned workers remain visible and return failed tickets.
    pub fn xsk_m4_worker_with_init(&self,init:impl FnOnce()->bool+Send+'static)->Option<Arc<XskM4Worker>>{
        static ENABLED:OnceLock<bool>=OnceLock::new();
        if !*ENABLED.get_or_init(||xsk_m4_worker_requested(std::env::var_os("WBD_H3197_M4_WORKER").as_deref()))||self.is_stopping(){return None}
        let endpoint=self.xsk_tx.as_ref()?.lock().ok()?;
        let mut ring=endpoint.ring.lock().ok()?;
        if let Some(worker)=ring.m4_worker.as_ref(){return Some(Arc::clone(worker))}
        if ring.m4_worker_unavailable{return None}
        let Some(worker)=XskM4Worker::start(init)else{ring.m4_worker_unavailable=true;return None};
        ring.m4_worker=Some(Arc::clone(&worker));Some(worker)
    }
    pub fn uses_raw_ipv4(&self)->bool{self.fd.is_some()&&self.raw_ipv6_route.is_none()}
    pub fn ipv6_route_matches(&self,source:Ipv6Addr,peer:Ipv6Addr)->bool{
        self.raw_ipv6_route==Some((source,peer))||self.l4_route_matches_ipv6(source,peer)
    }
    /// Install this already authenticated server owner's immutable egress
    /// rank. With L4 its actual shared ring owns class credit; RAW uses skb
    /// priority for the interface's existing qdisc (not on-wire bits).
    pub fn configure_client_priority(&self,priority:u8)->Result<(),RawTxError>{
        let value:c_int=match priority{0=>0,1=>1,2=>6,_=>return Err(RawTxError::UnsupportedOptions)};
        if let Some(xsk)=&self.xsk_tx{
            xsk.lock().unwrap().configure_priority(priority);
        }else{
            let rc=unsafe{setsockopt(self.raw_fd(),SOL_SOCKET,SO_PRIORITY,
                (&value as *const c_int).cast(),std::mem::size_of::<c_int>() as u32)};
            if rc!=0{return Err(RawTxError::Kernel(errno()))}
        }
        let lane=if self.uses_l4(){"l4"}else{"raw"};
        let line=format!("WBD_M0_QOS_CARRIER carrier={lane} generation={} priority={priority}\n",self.generation);
        let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
        Ok(())
    }
    /// Clone at cold worker start, then poll the cheap mixed-rank flag.
    pub fn xsk_qos_contended_flag(&self)->Option<Arc<AtomicBool>>{
        let xsk=self.xsk_tx.as_ref()?.lock().ok()?;
        xsk.qos?;
        let mixed=Arc::clone(&xsk.ring.lock().unwrap().qos.mixed);
        Some(mixed)
    }
    /// Announce actual ready output before sealing. The returned credit
    /// bounds this source turn, not a capacity reservation or PN receipt.
    pub fn xsk_qos_ready_credit(&self)->Result<(usize,Option<i32>),RawTxError>{
        self.xsk_qos_ready_credit_for(MAX_READY_RAW)
    }
    pub fn xsk_qos_ready_credit_for(&self,wanted:usize)->Result<(usize,Option<i32>),RawTxError>{
        self.xsk_tx.as_ref().ok_or(RawTxError::UnsupportedOptions)?
            .lock().map_err(|_|RawTxError::InvalidInterface)?.qos_ready_credit(wanted)
    }
    /// Release this owner's ready declaration when its source turn drains.
    pub fn xsk_qos_clear_ready(&self){
        if let Some(xsk)=&self.xsk_tx{
            let xsk=xsk.lock().unwrap();
            if let Some(o)=xsk.qos{xsk.ring.lock().unwrap().qos.clear_ready(o);}
        }
    }
    pub fn l4_route_matches(&self,source:Ipv4Addr,peer:Ipv4Addr)->bool{
        self.xsk_tx.as_ref().is_some_and(|endpoint|{
            let endpoint=endpoint.lock().unwrap();
            endpoint.peer==IpAddr::V4(peer)&&endpoint.routed.source==IpAddr::V4(source)
        })
    }
    pub fn l4_route_matches_ipv6(&self,source:Ipv6Addr,peer:Ipv6Addr)->bool{
        self.xsk_tx.as_ref().is_some_and(|endpoint|{
            let endpoint=endpoint.lock().unwrap();
            endpoint.peer==IpAddr::V6(peer)&&endpoint.routed.source==IpAddr::V6(source)
        })
    }
    /// Cold explicit EDT candidate on the original owned RAW socket.
    pub fn configure_txtime(&self)->Result<(),RawTxError>{
        if self.uses_l4(){return Err(RawTxError::UnsupportedOptions)}
        let opt=RawTxtime{clockid:1,flags:0};
        let rc=unsafe{setsockopt(self.raw_fd(),SOL_SOCKET,SO_TXTIME,(&opt as *const RawTxtime).cast(),8)};
        if rc==0{self.h3285_raw_txtime_configured.store(true,Ordering::Relaxed);Ok(())}else{Err(RawTxError::Kernel(errno()))}
    }
    pub fn txtime_clock()->(Instant,u64){
        let at=Instant::now();let mut t=RawTimespec{sec:0,nsec:0};
        assert_eq!(unsafe{clock_gettime(1,&mut t)},0);
        (at,t.sec as u64*1_000_000_000+t.nsec as u64)
    }
    /// Actual XSK TX descriptor and reclaimed UMEM intersection for the
    /// unique client sender. Optional fd is a ring-full readiness hint;
    /// absent fd with zero credit means CQ-only pressure, not RAW writable.
    pub fn xsk_owner_credit(&self)->Result<(usize,Option<i32>),RawTxError>{
        self.xsk_tx.as_ref().ok_or(RawTxError::UnsupportedOptions)?.lock().map_err(|_|RawTxError::InvalidInterface)?.owner_credit()
    }
    // Readiness after real M4 backpressure, not a fabricated packet credit.
    // Observation only: no reap, kick, reservation, route repair or QoS
    // credit mutation. Free UMEM excludes not-yet-reaped CQ entries, so
    // this is a conservative instantaneous physical-credit witness.
    pub fn xsk_observe_ready_credit(&self)->Option<(i32,Option<u8>,usize,usize)>{
        let endpoint=self.xsk_tx.as_ref()?.lock().ok()?;
        let ring=endpoint.ring.lock().ok()?;
        Some((ring.fd.as_raw_fd(),endpoint.qos.map(|o|o.rank),ring.seats(),ring.free.len()))
    }
    pub fn tx_readiness_fd(&self)->i32{self.xsk_tx.as_ref().map_or_else(||self.raw_fd(),|x|x.lock().unwrap().readiness_fd())}
    pub fn tx_is_writable(&self)->Result<bool,RawTxError>{
        if let Some(xsk)=&self.xsk_tx{return Ok(xsk.lock().unwrap().owner_credit()?.0>0)}
        let mut p=PollFd{fd:self.raw_fd(),events:POLLOUT,revents:0};
        let n=unsafe{poll(&mut p,1,0)};
        if n<0{return Err(RawTxError::Kernel(errno()))}
        Ok(n>0&&p.revents&POLLOUT!=0)
    }
    /// No packet payload, owner or socket mutation.
    pub fn diagnostic_tx_socket(&self)->Result<RawTxSocketReadback,RawTxError>{
        read_tx_socket_state(self.fd.as_ref().ok_or(RawTxError::UnsupportedOptions)?.as_raw_fd())
    }
    /// Only called by the original owner before its raw TX is published.
    pub fn configure_cold_tx_sndbuf(&mut self,requested:i32)
        ->Result<RawTxSocketReadback,RawTxError>
    {
        set_cold_tx_send_buffer(self.fd.as_ref().ok_or(RawTxError::UnsupportedOptions)?.as_raw_fd(),requested)
    }
    /// Called once by the exact original M4 TX worker on repeated actual
    /// EAGAIN only; never touches other sockets and never retransmits PN.
    pub fn adapt_confirmed_raw_tx_backpressure(&self)
        ->Result<(RawTxSocketReadback,RawTxSocketReadback),RawTxError>
    {
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let _guard=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        grow_tx_socket_after_confirmed_eagain(self.fd.as_ref().ok_or(RawTxError::UnsupportedOptions)?.as_raw_fd())
    }
    pub fn generation(&self)->u32{self.generation}
    pub fn is_stopping(&self)->bool{self.stopped.load(Ordering::Acquire)}
    pub fn begin_stop(&self){
        self.stopped.store(true,Ordering::Release);
        self.borrow.begin_stop();
    }
    pub fn stop_until(&self,deadline:Instant)->StopResult{
        self.begin_stop();
        let loans=self.borrow.wait_drained_until(deadline);
        if loans!=StopResult::Drained{return loans}
        if let Some(xsk)=&self.xsk_tx{
            let drained=xsk.lock().unwrap().drain_until(deadline);
            if drained!=StopResult::Drained{return drained}
        }
        if !self.txtime_submitted.load(Ordering::Acquire){return loans}
        // Actual native evidence: closing an fd does not cancel an SKB
        // accepted with future eligibility. Cold Stop/route retirement only.
        loop{
            let mut bytes:c_int=0;
            let rc=unsafe{ioctl(self.raw_fd(),SIOCOUTQ as _,&mut bytes as *mut i32)};
            if rc==0&&bytes==0{return StopResult::Drained}
            let left=deadline.saturating_duration_since(Instant::now());
            if rc!=0||left.is_zero(){return StopResult::Pending{outstanding:1}}
            std::thread::sleep(left.min(Duration::from_millis(1)));
        }
    }
    pub fn outstanding(&self)->usize{self.borrow.outstanding()}
    /// A SYN/route tuple MUST be supplied by the credential-checked Go
    /// owner; raw packet shape and TCP presentation are not identity.
    /// Original PN/record and bytewise TCP sequence are immutable.
    pub fn send_one<H:FrozenRecordHandle>(&self,
        generation:u32,record:&H,tuple:Ipv4Tuple<'_>,presentation:Presentation,
    )->Result<usize,RawTxError>{
        self.send_one_scoped(generation,record,tuple,presentation,false)
    }
    pub fn send_game_one<H:FrozenRecordHandle>(&self,generation:u32,record:&H,
        tuple:Ipv4Tuple<'_>,presentation:Presentation)->Result<usize,RawTxError>{
        self.send_one_scoped(generation,record,tuple,presentation,true)
    }
    fn send_one_scoped<H:FrozenRecordHandle>(&self,generation:u32,record:&H,
        tuple:Ipv4Tuple<'_>,presentation:Presentation,game:bool)->Result<usize,RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let _guard=self.borrow.try_enter_ready().map_err(|e|match e {
            BorrowError::Stopping=>RawTxError::Stopped,
            BorrowError::TooManyLoans=>RawTxError::NoCapacity,
        })?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let dest_ip=checked_destination(tuple)?;
        let bounded=self.budget.send_budget(dest_ip)
            .map_err(|e|match e {
                BudgetError::Unavailable=>RawTxError::RouteUnavailable,
                BudgetError::ChangedOrInvalid|BudgetError::Deferred=>RawTxError::RouteStale,
            })?;
        let mut scratch=[0u8;2048];
        let packet=ipv4_tcp::build(tuple,presentation,record,None,
            bounded.min(scratch.len()),&mut scratch)
            .map_err(|e|match e {
                ipv4_tcp::PacketError::MtuExceeded{..}=>RawTxError::PacketExceedsBudget,
                _=>RawTxError::InvalidPacket,
            })?;
        if packet.len()<41 || packet[9]!=6 ||
            packet[12..16]!=tuple.src_ip[..] ||
            packet[16..20]!=tuple.dst_ip[..]{
            return Err(RawTxError::InvalidPacket)
        }
        if let Some(xsk)=&self.xsk_tx{let result=xsk.lock().unwrap().submit_packet(dest_ip.into(),packet);if let Ok(n)=result{self.note_wire_one(packet.len(),n);}return result}
        let dest=[tuple.dst_ip[0],tuple.dst_ip[1],tuple.dst_ip[2],tuple.dst_ip[3]];
        let addr=SockAddrIn{
            family:AF_INET as u16,port:0,
            ip_be:u32::from_ne_bytes(dest),zero:[0;8],
        };
        // SAFETY: immutable caller record lives through synchronous kernel
        // copy; local packet and sockaddr live until sendto completes.
        let n=unsafe{sendto(self.raw_fd(),packet.as_ptr().cast(),packet.len(),
            MSG_DONTWAIT,(&addr as *const SockAddrIn).cast(),
            std::mem::size_of::<SockAddrIn>() as u32)};
        if n<0 {
            let e=errno();
            if e==4{if let Some(l)=self.wire_ledger.get(){l.uncertain(packet.len());}}
            if matches!(e,90|19|100|101|113){
                let recover=game&&matches!(e,100|101|113);
                if game&&!self.game_fault_reported.swap(true,Ordering::Relaxed){
                    eprintln!("WBD_GAME_RAW_FIRST_KERNEL_FAULT generation={} port={} kind=send_one errno={} reobserve={}",generation,tuple.src_port,e,recover);
                }
                if recover{self.budget.require_same_scope_reobservation()}else{self.budget.invalidate()}
            }
            if !game{self.h3305_raw_single_result(false,e==11);}
            self.h3285_raw_actual_result(tuple.src_port,0,e==11,true);
            self.h3285_android_raw_report(true,"send-one",tuple.src_port,format_args!("errno={}",e),1,0,(e==4).then_some(0),if game&&matches!(e,100|101|113){"reobserve"}else if matches!(e,90|19|100|101|113){"invalidate"}else{"none"});
            return Err(RawTxError::Kernel(e))
        }
        self.note_wire_one(packet.len(),n as usize);
        if n as usize!=packet.len(){if !game{self.h3305_raw_single_result(false,false);}self.h3285_raw_actual_result(tuple.src_port,0,false,true);self.budget.invalidate();self.h3285_android_raw_report(true,"send-one",tuple.src_port,format_args!("short={}/{}",n,packet.len()),1,0,Some(0),"invalidate");return Err(RawTxError::ShortSend)}
        if !game{self.h3305_raw_single_result(true,false);}
        self.h3285_raw_actual_result(tuple.src_port,1,false,true);
        Ok(n as usize)
    }
}

/// Real kernel IPv4/TCP receive, strict owner-scoped tuple & checked
/// TCP checksum BEFORE the original Rust M1 AEAD/PN admission. Kernel
/// writes L3 directly into caller's M1 UniqueBuffer, then payload is
/// compacted within the SAME slab (no ciphertext heap-copy or new owner).
/// This driver never authenticates, publishes LINK, or grants V4 authority.
// Raw IPPROTO_TCP sockets see every local TCP flow on their bound interface.
// Filter by a tuple obtained only from the authenticated Go connection, before
// the kernel copies unrelated lane packets to userspace. AEAD remains mandatory.
fn exact_tcp_rx_filter(tuple:Ipv4Tuple<'_>)->Result<[SockFilter;13],RawTxError>{
    checked_destination(tuple)?;
    let src=u32::from_be_bytes(tuple.src_ip.try_into().map_err(|_|RawTxError::InvalidPacket)?);
    let dst=u32::from_be_bytes(tuple.dst_ip.try_into().map_err(|_|RawTxError::InvalidPacket)?);
    // BPF interpreter converts network-order packet fields to host-order A.
    // LDX MSH computes dynamic IPv4 IHL (IP options, no assumed 20B offset).
    let load=|code,k|SockFilter{code,jt:0,jf:0,k};
    let eq=|k,jf|SockFilter{code:0x15,jt:0,jf,k}; // JMP JEQ K
    Ok([
        load(0x30,9),eq(6,10),       // IPv4 protocol TCP (also enforced by socket)
        load(0x20,12),eq(src,8),   // exact source IP
        load(0x20,16),eq(dst,6),   // exact destination IP
        load(0xb1,0),             // LDX B MSH [0] IPv4 IHL in bytes
        load(0x48,0),eq(u32::from(tuple.src_port),3), // LD H IND [X]
        load(0x48,2),eq(u32::from(tuple.dst_port),1),
        load(0x06,u32::MAX),       // accept all bytes, not packet identity
        load(0x06,0),              // reject unmatched packets in kernel
    ])
}
fn exact_tcp6_rx_filter(tuple:Ipv6Tuple<'_>)->Result<[SockFilter;24],RawTxError>{
    ipv6_tcp::check_tuple(tuple).map_err(|_|RawTxError::InvalidPacket)?;
    let load=|code,k|SockFilter{code,jt:0,jf:0,k};
    let mut f=[load(0x06,0);24];
    let mut i=0;
    // ETH_P_IPV6 AF_PACKET delivers the complete fixed IPv6 header.
    // Match next header, all 256 address bits and both ports before copy.
    let mut check=|code,offset,value|{
        f[i]=load(code,offset);i+=1;
        f[i]=SockFilter{code:0x15,jt:0,jf:(23-i-1) as u8,k:value};i+=1;
    };
    check(0x30,6,6);
    for (base,ip) in [(8,tuple.src_ip),(24,tuple.dst_ip)]{
        for j in 0..4{check(0x20,base+4*j,u32::from_be_bytes(ip[(4*j) as usize..(4*j+4) as usize].try_into().unwrap()));}
    }
    check(0x28,40,u32::from(tuple.src_port));
    check(0x28,42,u32::from(tuple.dst_port));
    f[22]=load(0x06,u32::MAX);
    Ok(f)
}
pub struct ScopedRawIpv4Rx {
    fd:OwnedFd,
    ifindex:u32,
    ifname:String,
    generation:u32,
    mtu:usize,
    budget:ScopedRouteBudget,
    stopped:AtomicBool,
    borrow:BorrowFence,
    serialize:Mutex<()>,
}
#[derive(Clone,Copy)]
enum GameReceiveTuple<'a> {
    V4(Ipv4Tuple<'a>,PacketPersona),
    V6(Ipv6Tuple<'a>),
}

impl ScopedRawIpv4Rx {
    /// Original Go FakeTCP receives on AF_PACKET even if Linux netfilter
    /// drops TCP/443 in PREROUTING/INPUT to suppress the kernel TCP stack.
    /// A post-Detach IPPROTO_TCP raw socket is *after* those firewall hooks:
    /// it can silently starve native Rust M4 while pcap sees every frame.
    ///
    /// Receive from the SAME trusted underlay with AF_PACKET/SOCK_DGRAM:
    /// the kernel provides the complete L3 IPv4 bytes directly to the
    /// existing 32-slot recvmmsg, checksum/tuple parser and M3 AEAD owner.
    /// Only this authenticated exact-tuple product path changes; the legacy
    /// explicit open() developer API remains untouched.
    /// BPF+ifindex+ETH_P_IP are fail-closed, never promiscuous.
    pub fn open_exact_tuple(ifname:&str,expected_ifindex:u32,generation:u32,
        tuple:Ipv4Tuple<'_>)->Result<Self,RawTxError>{
        let instructions=exact_tcp_rx_filter(tuple)?;
        Self::open_packet_tuple(ifname,expected_ifindex,generation,ETH_P_IP,&instructions)
    }
    pub fn open_exact_ipv6_tuple(ifname:&str,expected_ifindex:u32,generation:u32,tuple:Ipv6Tuple<'_>)->Result<Self,RawTxError>{
        let instructions=exact_tcp6_rx_filter(tuple)?;
        Self::open_packet_tuple(ifname,expected_ifindex,generation,ETH_P_IPV6,&instructions)
    }
    fn open_packet_tuple(ifname:&str,expected_ifindex:u32,generation:u32,ethertype:u16,instructions:&[SockFilter])->Result<Self,RawTxError>{
        if generation==0||ifname.is_empty()||ifname.len()>15||
            !ifname.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){
            return Err(RawTxError::InvalidInterface)
        }
        let actual=interface_index(ifname).map_err(|_|RawTxError::InvalidInterface)?;
        if actual==0||actual!=expected_ifindex{return Err(RawTxError::InvalidInterface)}
        let linux_ifindex=c_int::try_from(actual).map_err(|_|RawTxError::InvalidInterface)?;
        let observed=observe_interface_mtu(ifname,actual)
            .map_err(|_|RawTxError::InvalidInterface)?;
        // AF_PACKET protocol and sockaddr_ll.protocol are in network order.
        // SOCK_DGRAM strips only the link header (not IPv4/TCP or checksum).
        let proto=ethertype.to_be();
        let descriptor=unsafe{socket(AF_PACKET,
            SOCK_DGRAM|SOCK_NONBLOCK|SOCK_CLOEXEC,c_int::from(proto))};
        if descriptor<0{return Err(RawTxError::Kernel(errno()))}
        let fd=unsafe{OwnedFd::from_raw_fd(descriptor)};
        let name=CString::new(ifname).map_err(|_|RawTxError::InvalidInterface)?;
        let rc=unsafe{setsockopt(fd.as_raw_fd(),SOL_SOCKET,SO_BINDTODEVICE,
            name.as_ptr().cast(),name.as_bytes_with_nul().len() as u32)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        #[cfg(target_os="android")]
        {
            use crate::linux_rx_batch::packet_aux::{SOL_PACKET,PACKET_AUXDATA};
            let enabled=1i32;
            // SAFETY: kernel copies this integer synchronously. Unsupported
            // drivers retain strict checksums without any device allowlist.
            let _=unsafe{setsockopt(fd.as_raw_fd(),SOL_PACKET,PACKET_AUXDATA,
                (&enabled as *const i32).cast(),4)};
        }
        let scope=SockAddrLl{
            family:AF_PACKET as u16,protocol:proto,ifindex:linux_ifindex,
            hatype:0,pkttype:0,halen:0,address:[0;8],
        };
        let rc=unsafe{bind(fd.as_raw_fd(),(&scope as *const SockAddrLl).cast(),
            std::mem::size_of::<SockAddrLl>() as u32)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        let prog=SockFprog{len:instructions.len() as u16,
            filter:instructions.as_ptr()};
        // Classic socket BPF sees IPv4 at byte zero on SOCK_DGRAM packet
        // sockets, so the original exact 5-tuple offsets remain unchanged.
        // No unfiltered fallback on SO_ATTACH_FILTER failure.
        let rc=unsafe{setsockopt(fd.as_raw_fd(),SOL_SOCKET,SO_ATTACH_FILTER,
            (&prog as *const SockFprog).cast(),std::mem::size_of::<SockFprog>() as u32)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        let effective=tune_raw_rx_buffer(fd.as_raw_fd())?;
        eprintln!("WBD_LINUX_RAW_RX_RCVBUF requested_bytes={} effective_bytes={} kernel_capped={} scope=OWNED_PACKET_RX_SOCKET_L3",
            RAW_RX_RCVBUF_REQUEST_BYTES,effective,
            effective<RAW_RX_RCVBUF_EFFECTIVE_CEILING_BYTES);
        let budget=if ethertype==ETH_P_IPV6{ScopedRouteBudget::open_ipv6(ifname,actual,generation,observed.kernel_mtu)}
            else{ScopedRouteBudget::open(ifname,actual,generation,observed.kernel_mtu)}
            .map_err(|_|RawTxError::InvalidInterface)?;
        Ok(Self{fd,ifindex:actual,ifname:ifname.to_owned(),generation,
            mtu:observed.kernel_mtu as usize,budget,stopped:AtomicBool::new(false),
            borrow:BorrowFence::default(),serialize:Mutex::new(())})
    }
    pub fn open(ifname:&str,expected_ifindex:u32,generation:u32)
        ->Result<Self,RawTxError>{
        if generation==0 || ifname.is_empty()||ifname.len()>15 ||
            !ifname.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){
            return Err(RawTxError::InvalidInterface)
        }
        let ifindex=interface_index(ifname).map_err(|_|RawTxError::InvalidInterface)?;
        if ifindex==0 || ifindex!=expected_ifindex {
            return Err(RawTxError::InvalidInterface)
        }
        let observed=observe_interface_mtu(ifname,ifindex)
            .map_err(|_|RawTxError::InvalidInterface)?;
        // SAFETY: owned nonblocking IPPROTO_TCP socket, never promiscuous,
        // bound to exact validated interface before any kernel receive.
        let fd=unsafe{socket(AF_INET,SOCK_RAW|SOCK_NONBLOCK|SOCK_CLOEXEC,IPPROTO_TCP)};
        if fd<0{return Err(RawTxError::Kernel(errno()))}
        let fd=unsafe{OwnedFd::from_raw_fd(fd)};
        let name=CString::new(ifname).map_err(|_|RawTxError::InvalidInterface)?;
        let rc=unsafe{setsockopt(fd.as_raw_fd(),SOL_SOCKET,SO_BINDTODEVICE,
            name.as_ptr().cast(),name.as_bytes_with_nul().len() as u32)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        // This is a receive-side Linux raw IPPROTO_TCP queue, not the
        // already verified egress TUN fq600. Keep scoped error cleanup:
        // owned fd automatically closes on all tuning/readback failures.
        let actual_rx_bytes=tune_raw_rx_buffer(fd.as_raw_fd())?;
        eprintln!("WBD_LINUX_RAW_RX_RCVBUF requested_bytes={} effective_bytes={} kernel_capped={} scope=OWNED_RAW_RX_SOCKET",
            RAW_RX_RCVBUF_REQUEST_BYTES,actual_rx_bytes,
            actual_rx_bytes<RAW_RX_RCVBUF_EFFECTIVE_CEILING_BYTES);
        let budget=ScopedRouteBudget::open(ifname,ifindex,generation,observed.kernel_mtu)
            .map_err(|_|RawTxError::InvalidInterface)?;
        Ok(Self{fd,ifindex,ifname:ifname.to_owned(),generation,
            mtu:observed.kernel_mtu as usize,budget,stopped:AtomicBool::new(false),
            borrow:BorrowFence::default(),serialize:Mutex::new(())})
    }
    /// One experiment-end read of the actual AF_PACKET socket counters.
    /// Linux PACKET_STATISTICS resets these counters on read. Never call
    /// during a normal data turn; unsupported legacy sockets return error.
    pub fn diagnostic_packet_rx_counts(&self)->Result<(u32,u32),RawTxError>{
        const SOL_PACKET:c_int=263;
        const PACKET_STATISTICS:c_int=6;
        let mut counts=[0u32;2];
        let mut len=std::mem::size_of_val(&counts) as u32;
        let rc=unsafe{getsockopt(self.fd.as_raw_fd(),SOL_PACKET,PACKET_STATISTICS,counts.as_mut_ptr().cast(),&mut len)};
        if rc!=0{return Err(RawTxError::Kernel(errno()))}
        if len!=std::mem::size_of_val(&counts) as u32{return Err(RawTxError::Kernel(22))}
        Ok((counts[0],counts[1]))
    }
    pub fn generation(&self)->u32{self.generation}
    /// Readiness-only descriptor. Original Rust owner joins its workers before dropping the driver.
    pub fn readiness_fd(&self)->i32{self.fd.as_raw_fd()}
    pub fn is_stopping(&self)->bool{self.stopped.load(Ordering::Acquire)}
    pub fn begin_stop(&self){
        self.stopped.store(true,Ordering::Release);
        self.borrow.begin_stop();
    }
    pub fn outstanding(&self)->usize{self.borrow.outstanding()}
    pub fn stop_until(&self,deadline:Instant)->StopResult{
        self.begin_stop();self.borrow.wait_drained_until(deadline)
    }
    pub fn recv_one_into(&self,generation:u32,buffer:&mut [u8],
        tuple:Ipv4Tuple<'_>,persona:PacketPersona)
        ->Result<(usize,u32),RawTxError>{
        self.recv_one_with_ack_into(generation,buffer,tuple,persona)
            .map(|(len,seq,_)|(len,seq))
    }
    /// Exact tuple/checksum DATA only. The raw TCP ACK is an UNTRUSTED
    /// presentation hint until original game AEAD opens this record.
    /// No extra recv/poll, allocation or copy vs the ordinary reader.
    pub fn recv_one_with_ack_into(&self,generation:u32,buffer:&mut [u8],
        tuple:Ipv4Tuple<'_>,persona:PacketPersona)
        ->Result<(usize,u32,u32),RawTxError>{
        self.recv_one_with_ack_control_into(generation,buffer,tuple,persona,false)
            .map(|(len,seq,ack,_,_)|(len,seq,ack))
    }
    /// Game's original RX may also surface checksum/tuple-checked pure ACK
    /// as len=0 (never AEAD DATA). Normal already uses identical optional
    /// carrier hints; only the outer repair shadow may consume this event.
    pub fn recv_one_with_ack_control_into(&self,generation:u32,buffer:&mut [u8],
        tuple:Ipv4Tuple<'_>,persona:PacketPersona,allow_pure_ack:bool)
        ->Result<(usize,u32,u32,[crate::ipv4_tcp::SackRange32;4],usize),RawTxError>{
        self.recv_one_control(generation,buffer,GameReceiveTuple::V4(tuple,persona),allow_pure_ack)
    }
    pub fn recv_one_ipv6_with_ack_control_into(&self,generation:u32,buffer:&mut [u8],
        tuple:Ipv6Tuple<'_>,allow_pure_ack:bool)
        ->Result<(usize,u32,u32,[ipv4_tcp::SackRange32;4],usize),RawTxError>{
        self.recv_one_control(generation,buffer,GameReceiveTuple::V6(tuple),allow_pure_ack)
    }
    fn recv_one_control(&self,generation:u32,buffer:&mut [u8],
        scope:GameReceiveTuple<'_>,allow_pure_ack:bool)
        ->Result<(usize,u32,u32,[ipv4_tcp::SackRange32;4],usize),RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        if buffer.len()<64{return Err(RawTxError::InvalidPacket)}
        let _loan=self.borrow.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>RawTxError::Stopped,
            BorrowError::TooManyLoans=>RawTxError::BoundedMtu,
        })?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let mtu=self.budget.receive_budget()
            .map_err(|e|match e{
                BudgetError::Unavailable=>RawTxError::RouteUnavailable,
                BudgetError::ChangedOrInvalid|BudgetError::Deferred=>RawTxError::RouteStale,
            })?;
        let deadline=Instant::now()+Duration::from_millis(750);
        // Bounded irrelevant Linux RST/ACK traffic can share this interface.
        // DATA still passes the tuple/shape gate and reaches the original
        // authenticated owner as untrusted ciphertext.
        for _ in 0..32{
            let time=deadline.saturating_duration_since(Instant::now());
            if time.is_zero(){return Err(RawTxError::Kernel(110))}
            let mut pfd=PollFd{fd:self.fd.as_raw_fd(),events:POLLIN,revents:0};
            let rc=unsafe{poll(&mut pfd,1,time.as_millis().max(1).min(750) as c_int)};
            if rc<0{return Err(RawTxError::Kernel(errno()))}
            if rc==0{return Err(RawTxError::Kernel(110))}
            if pfd.revents&POLLIN==0{return Err(RawTxError::InvalidPacket)}
            // SAFETY: original caller M1 slab stays exclusively borrowed
            // while the synchronous receive copies packet bytes.
            #[cfg(target_os="android")]
            let cap=buffer.len().min(mtu);
            #[cfg(target_os="android")]
            let n=linux_rx_batch::packet_aux::receive_one(self.fd.as_raw_fd(),&mut buffer[..cap]);
            #[cfg(not(target_os="android"))]
            let n=unsafe{recvfrom(self.fd.as_raw_fd(),buffer.as_mut_ptr().cast(),
                buffer.len().min(mtu),MSG_DONTWAIT,
                std::ptr::null_mut(),std::ptr::null_mut())};
            if n<0{
                let e=errno();if e==11||e==4{continue}
                return Err(RawTxError::Kernel(e))
            }
            let n=n as usize;
            #[cfg(target_os="android")]
            if n>cap{continue}
            let parsed=match scope{
                GameReceiveTuple::V4(tuple,persona)=>{
                    let trusted=TrustedRx{tuple,persona,mtu:self.mtu,authenticated_options:None};
                    if n<40{continue}
                    if allow_pure_ack && buffer[0]==0x45 && buffer[33]==0x10{
                        if let Ok(ack)=parse_ack_packet(&buffer[..n],trusted,true){
                            let mut slots=[ipv4_tcp::SackRange32{start:0,end:0};4];
                            let count=ack.sacks().len();
                            slots[..count].copy_from_slice(ack.sacks());
                            return Ok((0,0,ack.ack32,slots,count))
                        }
                        continue
                    }
                    parse_data_packet_fast(&buffer[..n],trusted)
                }
                GameReceiveTuple::V6(tuple)=>{
                    if n<ipv6_tcp::BASE_OVERHEAD{continue}
                    let trusted=ipv6_tcp::TrustedRx{tuple,mtu:self.mtu,authenticated_options:None};
                    if allow_pure_ack && buffer[53]==0x10{
                        if let Ok(ack)=ipv6_tcp::parse_ack_packet(&buffer[..n],trusted,true){
                            let mut slots=[ipv4_tcp::SackRange32{start:0,end:0};4];
                            let count=ack.sacks().len();
                            slots[..count].copy_from_slice(ack.sacks());
                            return Ok((0,0,ack.ack32,slots,count))
                        }
                        continue
                    }
                    ipv6_tcp::parse_data_packet_fast(&buffer[..n],trusted)
                }
            };
            let parsed=match parsed{
                Ok(p)=>p,
                Err(RxError::WrongTuple|RxError::WrongProtocol|
                    RxError::InvalidDataFlags|RxError::EmptyData|
                    RxError::WrongPersona|RxError::FragmentedOrUnexpectedFlags|
                    RxError::WrongVersionOrIhl)=>continue,
                Err(_)=>return Err(RawTxError::InvalidPacket),
            };
            let start=n-parsed.ciphertext.len();
            let len=parsed.ciphertext.len();
            let seq=parsed.seq32;
            let ack=parsed.presentation_ack32;
            if len==0 {return Err(RawTxError::InvalidPacket)}
            buffer.copy_within(start..n,0);
            return Ok((len,seq,ack,[crate::ipv4_tcp::SackRange32{
                start:0,end:0
            };4],0))
        }
        Err(RawTxError::Kernel(110))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_exact_tuple_kernel_bpf_matches_authenticated_four_tuple(){
        let src=[10,2,0,4];let dst=[10,3,0,5];
        let f=exact_tcp_rx_filter(Ipv4Tuple{
            src_ip:&src,dst_ip:&dst,src_port:45001,dst_port:443
        }).unwrap();
        assert_eq!(f.len(),13);
        assert_eq!(f[0].code,0x30);assert_eq!(f[0].k,9);
        assert_eq!(f[3].k,u32::from_be_bytes(src));
        assert_eq!(f[5].k,u32::from_be_bytes(dst));
        assert_eq!(f[6].code,0xb1); // IPv4 options-safe IHL
        assert_eq!(f[8].k,45001);assert_eq!(f[10].k,443);
        for i in [1usize,3,5,8,10]{
            assert_eq!(i+1+f[i].jf as usize,12); // all rejects fail closed
        }
        assert_eq!(f[11].k,u32::MAX);assert_eq!(f[12].k,0);
        assert!(matches!(exact_tcp_rx_filter(Ipv4Tuple{
            src_ip:&src,dst_ip:&dst,src_port:0,dst_port:443
        }),Err(RawTxError::InvalidPacket)));
    }
    #[test]
    fn r1_raw_bad_interface_fails_before_socket() {
        assert!(matches!(ScopedRawIpv4Tx::open("../lo",1,1),
            Err(RawTxError::InvalidInterface)));
        assert!(matches!(ScopedRawIpv4Tx::open("lo",0,1),
            Err(RawTxError::InvalidInterface)));
        assert!(matches!(ScopedRawIpv4Tx::open("lo",1,0),
            Err(RawTxError::InvalidInterface)));
    }
}

// Ready-only scoped raw driver: at most 32 kernel send attempts/receive slots,
// with no Vec, heap frame copies or new authenticated Rust/Go authority.
const MAX_READY_RAW:usize=32;
#[derive(Debug,Clone,Copy,Eq,PartialEq)]
pub enum RawReadyStatus {
    Empty, Ready, AtCap, WouldBlock, Interrupted, IoUncertain,
}
#[derive(Debug,Clone,Copy,Eq,PartialEq)]
pub enum RawReadyEntry{
    Unused,
    /// Caller still owns this original buffer. Parser output is not AEAD.
    Unauthenticated {cipher_len:usize,seq32:u32,ack32:u32},
    /// TCP-only, tuple/TTL/checksum/MTU checked; never AEAD-authenticated.
    /// Only eligible as an optional scoped outer cache-retirement hint.
    PureAck {ack32:u32},
    PureAckSack {ack32:u32,sacks:[ipv4_tcp::SackRange32;4],count:u8},
    Rejected,
    Truncated {wire_len:usize,capacity:usize},
}
#[derive(Debug,Clone,Copy,Eq,PartialEq)]
pub struct RawReadyBatch{
    pub requested:usize,
    pub attempted:usize,
    pub observed:usize,
    pub status:RawReadyStatus,
    pub entries:[RawReadyEntry;MAX_READY_RAW],
}
impl RawReadyBatch{
    fn new(requested:usize)->Self{
        Self{requested,attempted:requested.min(MAX_READY_RAW),observed:0,
            status:if requested==0{RawReadyStatus::Empty}else{RawReadyStatus::Ready},
            entries:[RawReadyEntry::Unused;MAX_READY_RAW]}
    }
    pub fn entry(&self,i:usize)->Option<RawReadyEntry>{
        if i<self.attempted{Some(self.entries[i])}else{None}
    }
}
fn raw_batch_failure(n:usize,err:RawTxError)->KernelSendReport{
    let (uncertain,error,signal)=match err{
        RawTxError::Stopped=>(None,TxError::Stopping,KernelSendSignal::Stopping),
        RawTxError::BoundedMtu=>(None,TxError::IoFailed,KernelSendSignal::MtuExceeded),
        RawTxError::PacketExceedsBudget|RawTxError::NoCapacity=>
            (None,TxError::IoFailed,KernelSendSignal::PreflightRejected),
        RawTxError::InvalidInterface=>(None,TxError::IoFailed,KernelSendSignal::DeviceUnavailable),
        RawTxError::RouteUnavailable|RawTxError::RouteStale=>
            (None,TxError::IoFailed,KernelSendSignal::RouteUnavailable),
        RawTxError::ShortSend=>(Some(n),TxError::IoUncertain,KernelSendSignal::AmbiguousCompletion),
        RawTxError::Kernel(4)=>(Some(n),TxError::IoUncertain,KernelSendSignal::Interrupted),
        RawTxError::Kernel(11)=>(None,TxError::WouldBlock,KernelSendSignal::Backpressure),
        RawTxError::Kernel(90)=>(None,TxError::IoFailed,KernelSendSignal::MtuExceeded),
        RawTxError::Kernel(19)=>(None,TxError::IoFailed,KernelSendSignal::DeviceUnavailable),
        RawTxError::Kernel(100|101|113)=>(None,TxError::IoFailed,KernelSendSignal::RouteUnavailable),
        RawTxError::Kernel(e)=>(Some(n),TxError::IoUncertain,KernelSendSignal::OtherErrno(e)),
        _=>(None,TxError::IoFailed,KernelSendSignal::PreflightRejected),
    };
    KernelSendReport{outcome:TxBatchOutcome{
        accepted_prefix:n,uncertain_index:uncertain,error:Some(error)},signal}
}
impl ScopedRawIpv4Tx{
    /// A bounded ready-only *sequence* of synchronous sendto calls, **not**
    /// hardware multishot sendmmsg. Reports the precise kernel-copied prefix,
    /// one conservatively uncertain item when necessary and untouched tail.
    /// No record is re-sealed or re-numbered; caller chooses retry policy.
    pub fn send_ready_batch<H:FrozenRecordHandle>(
        &self,generation:u32,frames:&[H],tuple:Ipv4Tuple<'_>,
        presentation:Presentation,
    )->KernelSendReport{
        let limit=frames.len().min(MAX_READY_RAW);
        // Even empty callbacks cannot claim success on a retired owner.
        if generation!=self.generation {
            return raw_batch_failure(0,RawTxError::InvalidScope)
        }
        if self.is_stopping() {
            return raw_batch_failure(0,RawTxError::Stopped)
        }
        if limit==0{return KernelSendReport{
            outcome:TxBatchOutcome::copied_all(0),signal:KernelSendSignal::None}}
        for (i,record) in frames[..limit].iter().enumerate(){
            if let Err(e)=self.send_one(generation,record,tuple,presentation){
                return raw_batch_failure(i,e)
            }
        }
        if limit==frames.len(){
            KernelSendReport{outcome:TxBatchOutcome::copied_all(limit),
                signal:KernelSendSignal::None}
        }else{
            KernelSendReport{outcome:TxBatchOutcome{
                accepted_prefix:limit,uncertain_index:None,
                error:Some(TxError::WouldBlock)},signal:KernelSendSignal::None}
        }
    }
}
impl ScopedRawIpv4Rx{
    /// One strictly nonblocking drain (poll timeout 0, recv MSG_DONTWAIT |
    /// MSG_TRUNC), at most 32 caller-supplied independent mutable packet
    /// slots. Kernel copies L3 directly into original caller buffer; only
    /// valid DATA ciphertext is compacted **in place** within that slice.
    /// Unrelated packets, invalid checksums and truncation never promote a
    /// trusted record. Does not read sysfs per received packet.
    pub fn receive_ready_batch(&self,generation:u32,buffers:&mut [&mut [u8]],
        tuple:Ipv4Tuple<'_>,persona:PacketPersona
    )->Result<RawReadyBatch,RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let mut outcome=RawReadyBatch::new(buffers.len());
        if outcome.attempted==0{return Ok(outcome)}
        if buffers[..outcome.attempted].iter().any(|b|b.len()<40){
            return Err(RawTxError::InvalidPacket)
        }
        let _guard=self.borrow.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>RawTxError::Stopped,
            BorrowError::TooManyLoans=>RawTxError::BoundedMtu,
        })?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let mtu=self.budget.receive_budget().map_err(|e|match e{
            BudgetError::Unavailable=>RawTxError::RouteUnavailable,
            BudgetError::ChangedOrInvalid|BudgetError::Deferred=>RawTxError::RouteStale,
        })?;
        for i in 0..outcome.attempted{
            let mut pfd=PollFd{fd:self.fd.as_raw_fd(),events:POLLIN,revents:0};
            // SAFETY: one live pollfd, timeout zero, owned FD.
            let ready=unsafe{poll(&mut pfd,1,0)};
            if ready<0 {
                let e=errno();
                if e==4{outcome.status=RawReadyStatus::Interrupted;break}
                return Err(RawTxError::Kernel(e))
            }
            if ready==0{
                outcome.status=RawReadyStatus::WouldBlock;break
            }
            if pfd.revents&POLLIN==0{return Err(RawTxError::InvalidPacket)}
            let slot=&mut buffers[i];
            let cap=slot.len().min(mtu);
            // SAFETY: original caller mutable byte slice stays borrowed,
            // bounded copy and MSG_TRUNC original-wire length for rejection.
            #[cfg(target_os="android")]
            let n=linux_rx_batch::packet_aux::receive_one(self.fd.as_raw_fd(),&mut slot[..cap]);
            #[cfg(not(target_os="android"))]
            let n=unsafe{recvfrom(self.fd.as_raw_fd(),slot.as_mut_ptr().cast(),
                cap,MSG_DONTWAIT|0x20,std::ptr::null_mut(),std::ptr::null_mut())};
            if n<0{
                let e=errno();
                if e==11{outcome.status=RawReadyStatus::WouldBlock;break}
                if e==4{outcome.status=RawReadyStatus::Interrupted;break}
                return Err(RawTxError::Kernel(e))
            }
            let n=n as usize;
            outcome.observed+=1;
            if n>cap{
                outcome.entries[i]=RawReadyEntry::Truncated{wire_len:n,capacity:cap};
                continue
            }
            if n<40{outcome.entries[i]=RawReadyEntry::Rejected;continue}
            let trusted=TrustedRx{
                tuple,persona,mtu,authenticated_options:None};
            let parsed=match parse_data_packet_fast(&slot[..n],trusted){
                Ok(v)=>v,
                Err(_)=>{
                    // The protected handshake has not negotiated SACK.
                    // Reject option-bearing pure ACKs, never reinterpret as DATA.
                    outcome.entries[i]=if n>=40 && slot[0]==0x45 && slot[33]==0x10 {
                    parse_ack_packet(&slot[..n],trusted,false)
                        .map(|ack|RawReadyEntry::PureAck{ack32:ack.ack32})
                        .unwrap_or(RawReadyEntry::Rejected)
                }else{RawReadyEntry::Rejected};
                    continue
                }
            };
            let begin=n-parsed.ciphertext.len();
            let size=parsed.ciphertext.len();
            let seq=parsed.seq32;
            let ack32=parsed.presentation_ack32; // copy before mutating same slab
            slot.copy_within(begin..n,0);
            outcome.entries[i]=RawReadyEntry::Unauthenticated{
                cipher_len:size,seq32:seq,ack32};
        }
        if outcome.observed==MAX_READY_RAW && buffers.len()>MAX_READY_RAW{
            outcome.status=RawReadyStatus::AtCap;
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod ready_batch_tests{
    use super::*;
    #[test]
    fn r1_m4_pack_raw_0_1_32_33_prefix_uncertain_suffix_and_kernel_error_gate(){
        let list=[
            (RawTxError::Kernel(11),KernelSendSignal::Backpressure,None,TxError::WouldBlock),
            (RawTxError::Kernel(4),KernelSendSignal::Interrupted,Some(2),TxError::IoUncertain),
            (RawTxError::Kernel(90),KernelSendSignal::MtuExceeded,None,TxError::IoFailed),
            (RawTxError::Kernel(19),KernelSendSignal::DeviceUnavailable,None,TxError::IoFailed),
            (RawTxError::Kernel(101),KernelSendSignal::RouteUnavailable,None,TxError::IoFailed),
            (RawTxError::PacketExceedsBudget,KernelSendSignal::PreflightRejected,None,TxError::IoFailed),
            (RawTxError::NoCapacity,KernelSendSignal::PreflightRejected,None,TxError::IoFailed),
            (RawTxError::RouteUnavailable,KernelSendSignal::RouteUnavailable,None,TxError::IoFailed),
            (RawTxError::RouteStale,KernelSendSignal::RouteUnavailable,None,TxError::IoFailed),
            (RawTxError::ShortSend,KernelSendSignal::AmbiguousCompletion,Some(2),TxError::IoUncertain),
            (RawTxError::Stopped,KernelSendSignal::Stopping,None,TxError::Stopping),
        ];
        for (err,signal,uncertain,error) in list{
            let got=raw_batch_failure(2,err);
            assert_eq!(got.outcome.accepted_prefix,2);
            assert_eq!(got.outcome.uncertain_index,uncertain);
            assert_eq!(got.outcome.error,Some(error));
            assert_eq!(got.signal,signal);
        }
        assert_eq!(RawReadyBatch::new(0).status,RawReadyStatus::Empty);
        assert_eq!(RawReadyBatch::new(1).attempted,1);
        assert_eq!(RawReadyBatch::new(32).attempted,32);
        assert_eq!(RawReadyBatch::new(33).attempted,32);
        assert_eq!(RawReadyBatch::new(33).entry(32),None);
    }
    #[test]
    fn m0_plan028_raw_tx_sndbuf_cold_readback_invalid_request_is_noop(){
        use std::net::UdpSocket;
        let sock=UdpSocket::bind("127.0.0.1:0").unwrap();
        let before=read_tx_socket_state(sock.as_raw_fd()).unwrap();
        assert!(before.sndbuf_effective_bytes>0);
        assert!(before.poll_writable);
        assert_eq!(set_cold_tx_send_buffer(sock.as_raw_fd(),65535),
            Err(RawTxError::InvalidInterface));
        assert_eq!(set_cold_tx_send_buffer(sock.as_raw_fd(),1_048_577),
            Err(RawTxError::InvalidInterface));
        assert_eq!(read_tx_socket_state(sock.as_raw_fd()).unwrap()
            .sndbuf_effective_bytes,before.sndbuf_effective_bytes);
        let adjusted=set_cold_tx_send_buffer(sock.as_raw_fd(),1_048_576)
            .unwrap();
        assert!(adjusted.sndbuf_effective_bytes>0);
        assert!(adjusted.sndbuf_effective_bytes<=2_097_152);
        assert_eq!(read_tx_socket_state(sock.as_raw_fd()).unwrap()
            .sndbuf_effective_bytes,adjusted.sndbuf_effective_bytes);
    }
    #[test]
    fn m0_plan028_bounded_socket_adjustment_after_real_tx_backpressure(){
        use std::net::UdpSocket;
        let sock=UdpSocket::bind("127.0.0.1:0").unwrap();
        let (before,after)=grow_tx_socket_after_confirmed_eagain(sock.as_raw_fd()).unwrap();
        assert!(before.sndbuf_effective_bytes>0);
        assert!(after.sndbuf_effective_bytes>=before.sndbuf_effective_bytes);
        assert!(after.sndbuf_effective_bytes<=2_097_152);
        let (next,unchanged)=grow_tx_socket_after_confirmed_eagain(sock.as_raw_fd()).unwrap();
        assert_eq!(next.sndbuf_effective_bytes,after.sndbuf_effective_bytes);
        assert_eq!(unchanged.sndbuf_effective_bytes,after.sndbuf_effective_bytes);
    }
    #[test]
    fn linux_raw_rx_receive_buffer_is_bounded_and_kernel_readback_actual(){
        // Use unprivileged ephemeral UDP socket only to test the Linux
        // SOL_SOCKET buffer syscall ABI; never open a live raw interface.
        use std::net::UdpSocket;
        let s=UdpSocket::bind("127.0.0.1:0").unwrap();
        let actual=tune_raw_rx_buffer(s.as_raw_fd()).unwrap();
        assert!(actual>0);
        assert!(actual<=RAW_RX_RCVBUF_EFFECTIVE_CEILING_BYTES);
        // Both kernel reads must reflect the same effective byte count.
        let mut readback:c_int=0;
        let mut n=std::mem::size_of::<c_int>() as u32;
        let rc=unsafe{getsockopt(s.as_raw_fd(),SOL_SOCKET,SO_RCVBUF,
            (&mut readback as *mut c_int).cast(),&mut n)};
        assert_eq!(rc,0);
        assert_eq!(n,4);
        assert_eq!(readback,actual);
        assert_eq!(RAW_RX_RCVBUF_REQUEST_BYTES,4*1024*1024);
    }
    #[test]
    fn linux_raw_rx_buffer_does_not_scale_with_fec_or_flow_count(){
        assert_eq!(RAW_RX_RCVBUF_EFFECTIVE_CEILING_BYTES,2*RAW_RX_RCVBUF_REQUEST_BYTES);
        // Runtime has one bounded fixed request per OS-owned raw RX
        // socket. There is no global rmem sysctl, FEC pool or queue growth.
    }
    #[test]
    fn r1_m4_pack_raw_nonprivileged_no_interface_capture(){
        // Raw bearer requires explicit interface and CAP_NET_RAW; no
        // physical-interface/ambient test captures or Go admission occur.
        assert!(matches!(ScopedRawIpv4Rx::open("../eth0",1,1),
            Err(RawTxError::InvalidInterface)));
        assert!(matches!(ScopedRawIpv4Tx::open("lo",0,1),
            Err(RawTxError::InvalidInterface)));
    }
}

#[cfg(test)]
mod raw_tuple_tests{
    use super::*;
    #[test]
    fn r1_m4_pack_raw_malformed_ipv4_tuple_fails_before_mtu_or_fd(){
        let t=Ipv4Tuple{src_ip:&[127,0,0,1],dst_ip:&[127,0,0,1],
            src_port:1,dst_port:2};
        assert_eq!(checked_destination(t),Ok(Ipv4Addr::LOCALHOST));
        for dst in [&[127u8,0,0][..],&[127,0,0,1,1][..],&[][..]]{
            assert_eq!(checked_destination(Ipv4Tuple{dst_ip:dst,..t}),
                Err(RawTxError::InvalidPacket));
        }
        assert_eq!(checked_destination(Ipv4Tuple{src_port:0,..t}),
            Err(RawTxError::InvalidPacket));
        assert_eq!(checked_destination(Ipv4Tuple{src_ip:&[127,0,0],..t}),
            Err(RawTxError::InvalidPacket));
    }
}


/// The original owner must hand a live, explicitly scoped raw FD to this
/// driver after authenticated Go->Rust provenance installation. This uses
// Only an actual positive partial result lacks errno. For Fixed/Auto use
// the existing same-scope fresh observation; definitive route/device/MTU
// errors, other errno and ambiguous completion retain the prior rule.
// Android raw Normal Off only: positive partial means known copied prefix,
// errno unavailable for suffix. Reobserve a fresh route/MTU snapshot before
// the next fresh batch; never replay a prior sealed suffix or revive a
// permanently invalid scope. Definitive errno and legacy path policy stay.
fn h3257_android_off_partial(requested:bool,game:bool,fec:bool,signal:KernelSendSignal)->bool{
    requested&&!game&&!fec&&signal==KernelSendSignal::PartialErrnoUnavailable
}
#[cfg(test)]
#[test]
fn h3257_partial_only_off_and_never_definitive(){
    use KernelSendSignal as S;
    assert!(h3257_android_off_partial(true,false,false,S::PartialErrnoUnavailable));
    for (requested,game,fec) in [(false,false,false),(true,true,false),(true,false,true)]{assert!(!h3257_android_off_partial(requested,game,fec,S::PartialErrnoUnavailable));}
    for s in [S::RouteUnavailable,S::DeviceUnavailable,S::MtuExceeded,S::OtherErrno(105),S::AmbiguousCompletion,S::Backpressure,S::Interrupted,S::Stopping,S::None]{assert!(!h3257_android_off_partial(true,false,false,s));}
}
fn raw_batch_same_scope_reobserve(game:bool,fec:bool,signal:KernelSendSignal)->bool{
    (game&&matches!(signal,KernelSendSignal::RouteUnavailable|KernelSendSignal::PartialErrnoUnavailable))
        ||(fec&&signal==KernelSendSignal::PartialErrnoUnavailable)
}
#[cfg(test)]
#[test]
fn m0_fec_partial_same_scope_never_revives_definitive_fault(){
    use KernelSendSignal as S;
    assert!(raw_batch_same_scope_reobserve(false,true,S::PartialErrnoUnavailable));
    assert!(!raw_batch_same_scope_reobserve(false,false,S::PartialErrnoUnavailable));
    for signal in [S::RouteUnavailable,S::MtuExceeded,S::DeviceUnavailable,S::OtherErrno(105),
                   S::AmbiguousCompletion,S::Backpressure,S::Interrupted,S::Stopping]{
        assert!(!raw_batch_same_scope_reobserve(false,true,signal));
    }
    assert!(raw_batch_same_scope_reobserve(true,false,S::RouteUnavailable));
    assert!(raw_batch_same_scope_reobserve(true,false,S::PartialErrnoUnavailable));
}

/// ONE actual Linux sendmmsg syscall, not 32 sendto loops. No ciphertext
/// copy: each message has header iovec + exactly the original frozen record
/// slice. STOP holds the single batch guard across all header preparations
/// and the synchronous kernel syscall. A positive return is NOT peer ACK.
impl ScopedRawIpv4Tx {
    pub fn send_kernel_multimsg<H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,
        presentations:&[Presentation],
    )->KernelSendReport {
        self.send_kernel_multimsg_at(generation,records,tuple,presentations,None)
    }
    pub fn send_kernel_multimsg_at<H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,
        presentations:&[Presentation],txtimes:Option<&[u64]>,
    )->KernelSendReport {
        self.send_kernel_multimsg_scoped::<MAX_READY_RAW,H>(generation,records,tuple,presentations,txtimes,false,false)
    }
    /// Original authenticated Fixed/Auto owner only. A positive partial
    /// kernel result loses errno; retain the same fd but require a fresh
    /// trusted scope observation before any later fresh submission.
    pub fn send_fec_multimsg_at<H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,
        presentations:&[Presentation],txtimes:Option<&[u64]>,
    )->KernelSendReport {
        self.send_kernel_multimsg_scoped::<MAX_READY_RAW,H>(generation,records,tuple,presentations,txtimes,false,true)
    }
    pub fn send_game_multimsg<H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,presentations:&[Presentation],
    )->KernelSendReport{
        self.send_kernel_multimsg_scoped::<MAX_READY_RAW,H>(generation,records,tuple,presentations,None,true,false)
    }
    /// Explicit ready-only experimental IPv4 L4 call; no fallback to RAW or other modes.
    pub fn send_kernel_multimsg_wide_at<H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,presentations:&[Presentation],
    )->KernelSendReport{
        if self.xsk_tx.is_none()||!cfg!(target_os="linux")||records.len()>64{
            return raw_batch_failure(0,RawTxError::UnsupportedOptions)
        }
        self.send_kernel_multimsg_scoped::<64,H>(generation,records,tuple,presentations,None,false,false)
    }
    /// Same original Fixed FEC M4 semantics, one larger already-ready L4
    /// record prefix; no new retry, no separate publication or route scope.
    pub fn send_fec_multimsg_wide_at<H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,presentations:&[Presentation],
    )->KernelSendReport{
        if self.xsk_tx.is_none()||!cfg!(target_os="linux")||records.len()>64{
            return raw_batch_failure(0,RawTxError::UnsupportedOptions)
        }
        self.send_kernel_multimsg_scoped::<64,H>(generation,records,tuple,presentations,None,false,true)
    }
    fn send_kernel_multimsg_scoped<const N:usize,H:FrozenRecordHandle>(
        &self,generation:u32,records:&[H],tuple:Ipv4Tuple<'_>,
        presentations:&[Presentation],txtimes:Option<&[u64]>,game:bool,fec:bool,
    )->KernelSendReport {
        if generation!=self.generation {
            return raw_batch_failure(0,RawTxError::InvalidScope)
        }
        if self.is_stopping() {
            return raw_batch_failure(0,RawTxError::Stopped)
        }
        let limit=records.len().min(N);
        if presentations.len()<limit {
            return raw_batch_failure(0,RawTxError::InvalidPacket)
        }
        let stage=driver_probe::Scope::new(driver_probe::Stage::RouteLock,limit);
        let _loan=match self.borrow.try_enter_ready(){
            Ok(g)=>g,
            Err(BorrowError::Stopping)=>return raw_batch_failure(0,RawTxError::Stopped),
            Err(BorrowError::TooManyLoans)=>return raw_batch_failure(0,RawTxError::NoCapacity)
        };
        let _lock=match self.serialize.lock(){
            Ok(g)=>g,
            Err(_)=>return raw_batch_failure(0,RawTxError::InvalidInterface)
        };
        if limit==0{
            return KernelSendReport{outcome:TxBatchOutcome::copied_all(0),
                signal:KernelSendSignal::None}
        }
        let dest=match checked_destination(tuple){
            Ok(d)=>d,
            Err(e)=>return raw_batch_failure(0,e)
        };
        let mtu=match self.budget.send_budget(dest){
            Ok(m)=>m,
            Err(err)=>{
                self.h3285_android_raw_report(false,"batch-budget",tuple.src_port,format_args!("{:?}",err),limit,0,None,"none");
                return raw_batch_failure(0,if err==BudgetError::Unavailable{RawTxError::RouteUnavailable}else{RawTxError::RouteStale})
            }
        };
        stage.finish(limit);
        let stage=driver_probe::Scope::new(driver_probe::Stage::Header,limit);
        let mut headers=[[0u8;80];N];
        let mut sizes=[0usize;N];
        // Validate ALL submitted frames before first possible kernel send.
        // The 33rd unsent record is not read, touched or resealed.
        for i in 0..limit{
            sizes[i]=match ipv4_tcp::build_scatter_header(
                tuple,presentations[i],&records[i],None,mtu,&mut headers[i]){
                Ok(n)=>n,
                Err(err)=>{
                    self.h3285_android_raw_report(false,"batch-header",tuple.src_port,format_args!("{:?}",err),limit,0,None,"none");
                    return raw_batch_failure(0,if matches!(err,ipv4_tcp::PacketError::MtuExceeded{..}){RawTxError::PacketExceedsBudget}else{RawTxError::InvalidPacket})
                }
            };
        }
        stage.finish(limit);
        let result=if let Some(xsk)=&self.xsk_tx{
            if txtimes.is_some(){return raw_batch_failure(0,RawTxError::UnsupportedOptions)}
            xsk.lock().unwrap().submit(&headers,&sizes,records,dest.into(),N)
        }else{
            let stage=driver_probe::Scope::new(driver_probe::Stage::RawSubmit,limit);
            let raw_headers:&[[u8;80];MAX_READY_RAW]=match headers.as_slice().try_into(){Ok(v)=>v,Err(_)=>return raw_batch_failure(0,RawTxError::UnsupportedOptions)};
            let raw_sizes:&[usize;MAX_READY_RAW]=match sizes.as_slice().try_into(){Ok(v)=>v,Err(_)=>return raw_batch_failure(0,RawTxError::UnsupportedOptions)};
            let out=linux_batch::submit_scatter_fd(self.raw_fd(),std::net::SocketAddrV4::new(dest,0),
                raw_headers,raw_sizes,records,txtimes);
            stage.finish(out.outcome.accepted_prefix);out
        };
        self.note_wire_batch(records,&sizes,limit,&result.outcome);
        if self.xsk_tx.is_none()&&txtimes.is_none(){
            if !game{self.h3305_raw_batch_result(limit,&result);}
            self.h3285_raw_actual_result(tuple.src_port,result.outcome.accepted_prefix,
                result.signal==KernelSendSignal::Backpressure&&result.outcome.accepted_prefix==0&&result.outcome.uncertain_index.is_none(),true);
        }
        if txtimes.is_some()&&result.outcome.accepted_prefix>0{self.txtime_submitted.store(true,Ordering::Release);}
        self.finish_scoped_batch(generation,tuple,limit,game,fec,&result);
        result
    }
    fn finish_scoped_batch(&self,generation:u32,tuple:Ipv4Tuple<'_>,limit:usize,game:bool,fec:bool,result:&KernelSendReport){
        if result.signal.invalidates_path(){
            // A definite copied prefix earns exactly its existing credit.
            // No suffix replay: only a later fresh submission may reobserve.
            let recover=(self.uses_l4()&&result.signal==KernelSendSignal::RouteUnavailable)||raw_batch_same_scope_reobserve(game,fec,result.signal)||h3257_android_off_partial(self.h3257_android_off_reobserve,game,fec,result.signal);
            if game&&!self.game_fault_reported.swap(true,Ordering::Relaxed){
                eprintln!("WBD_GAME_RAW_FIRST_KERNEL_FAULT generation={} port={} kind=batch signal={:?} submitted={} copied={} uncertain={:?} reobserve={}",generation,tuple.src_port,result.signal,limit,result.outcome.accepted_prefix,result.outcome.uncertain_index,recover);
            }
            if recover{self.budget.require_same_scope_reobservation()}else{self.budget.invalidate()}
            self.h3285_android_raw_report(true,"batch-syscall",tuple.src_port,format_args!("{:?}",result.signal),limit,result.outcome.accepted_prefix,result.outcome.uncertain_index,if recover{"reobserve"}else{"invalidate"});
        }else if result.signal!=KernelSendSignal::None{
            self.h3285_android_raw_report(true,"batch-syscall",tuple.src_port,format_args!("{:?}",result.signal),limit,result.outcome.accepted_prefix,result.outcome.uncertain_index,"none");
        }
    }

}
/// One already-due Game lane. The original RAW/XSK scope remains the
/// provenance owner, including its own tuple, MTU, borrow and Stop fence.
pub struct GameRingLane<'a,H:FrozenRecordHandle>{
    pub raw:&'a ScopedRawIpv4Tx,
    pub generation:u32,
    pub records:&'a [H],
    pub tuple:Ipv4Tuple<'a>,
    pub presentations:&'a [Presentation],
}
pub struct GameRingGroupReport{
    pub submit_at:Instant,
    pub lanes:[Option<KernelSendReport>;4],
}
fn game_group_shape(counts:[usize;4])->Option<usize>{
    let n=counts.iter().filter(|&&n|n>0).count();
    let total=counts.into_iter().try_fold(0usize,|a,b|a.checked_add(b))?;
    (n>=2&&total<=MAX_READY_RAW).then_some(total)
}
fn game_group_lane_report(n:usize,signal:KernelSendSignal)->KernelSendReport{
    // Publication is irreversible even if the common kick failed.
    // Every staged lane transferred its entire immutable prefix.
    KernelSendReport{outcome:if signal==KernelSendSignal::None{TxBatchOutcome::copied_all(n)}
        else{TxBatchOutcome{accepted_prefix:n,uncertain_index:None,error:Some(TxError::IoFailed)}},signal}
}
/// None means no publication and no frame ownership transfer; callers
/// must run the original per-lane path, including its real failure handling.
/// All potentially failing validation/lock/credit checks precede staging.
pub fn send_game_same_ring_group<H:FrozenRecordHandle>(
    lanes:&[Option<GameRingLane<'_,H>>;4],
)->Option<GameRingGroupReport>{
    if !cfg!(target_os="linux"){return None}
    let counts=std::array::from_fn(|i|lanes[i].as_ref().map_or(0,|l|l.records.len()));
    let total=game_group_shape(counts)?;
    // No blocking acquisition of multiple scopes. In any contention case,
    // release all accumulated guards and let each original call arbitrate.
    let mut loans=std::array::from_fn::<_,4,_>(|_|None);
    let mut serial=std::array::from_fn::<_,4,_>(|_|None);
    let mut endpoints:[Option<std::sync::MutexGuard<'_,XskEndpoint>>;4]=std::array::from_fn(|_|None);
    let mut headers=[[0u8;80];MAX_READY_RAW];let mut sizes=[0usize;MAX_READY_RAW];
    let mut at=0;let mut first:Option<usize>=None;
    for (i,slot) in lanes.iter().enumerate(){
        let Some(l)=slot else{continue};
        if l.records.is_empty()||l.presentations.len()<l.records.len()||
            l.generation!=l.raw.generation||l.raw.is_stopping(){return None}
        if lanes[..i].iter().flatten().any(|old|std::ptr::eq(old.raw,l.raw)){return None}
        loans[i]=Some(l.raw.borrow.try_enter_ready().ok()?);
        serial[i]=Some(l.raw.serialize.try_lock().ok()?);
        let dest=checked_destination(l.tuple).ok()?;
        let mtu=l.raw.budget.send_budget(dest).ok()?;
        for (j,record) in l.records.iter().enumerate(){
            sizes[at]=ipv4_tcp::build_scatter_header(l.tuple,l.presentations[j],record,None,mtu,&mut headers[at]).ok()?;
            let payload=wbd_types::buffer_contract::driver_read(record);
            if 14+sizes[at]+payload.wire.len()>XSK_FRAME{return None}
            at+=1;
        }
        let mut ep=l.raw.xsk_tx.as_ref()?.try_lock().ok()?;
        ep.refresh(dest.into()).ok()?;
        if let Some(f)=first{
            let prev:&XskEndpoint=endpoints[f].as_deref()?;
            if !Arc::ptr_eq(&prev.ring,&ep.ring)||prev.qos.map(|o|o.rank)!=ep.qos.map(|o|o.rank){return None}
        }else{first=Some(i);}
        endpoints[i]=Some(ep);
    }
    let first=first?;
    let ep:&XskEndpoint=endpoints[first].as_deref()?;
    let mut ring=ep.ring.try_lock().ok()?;
    if ring.qos.mixed.load(Ordering::Acquire)||ring.seats()<total||ring.free.len()<total{return None}
    // Recheck Stop and route revision after preflight. Original borrow
    // guards establish ownership until the copied-prefix report is handled.
    for (i,l) in lanes.iter().enumerate(){
        if let Some(l)=l{
            let ep:&XskEndpoint=endpoints[i].as_deref()?;
            if l.raw.is_stopping()||ep.routed.events.ethernet_revision()!=ep.routed.revision{return None}
        }
    }
    // No allocation, route lookup or fallible check from here to publication.
    let submit_at=Instant::now();
    let stage=driver_probe::Scope::new(driver_probe::Stage::Copy,total);
    at=0;
    for (i,l) in lanes.iter().enumerate(){
        if let Some(l)=l{
            let ep=endpoints[i].as_ref().unwrap();
            for record in l.records{
                let payload=wbd_types::buffer_contract::driver_read(record);
                ring.stage_frame(&ep.eth,&headers[at][..sizes[at]],payload.wire,ep.qos);
                at+=1;
            }
        }
    }
    stage.finish(total);
    let report=ring.publish(total,total);
    drop(ring);
    drop(endpoints);
    let mut offset=0;
    let reports=std::array::from_fn(|i|lanes[i].as_ref().map(|l|{
        let out=game_group_lane_report(l.records.len(),report.signal);
        l.raw.note_wire_batch(l.records,&sizes[offset..],l.records.len(),&out.outcome);
        offset+=l.records.len();
        l.raw.finish_scoped_batch(l.generation,l.tuple,l.records.len(),true,false,&out);
        out
    }));
    Some(GameRingGroupReport{submit_at,lanes:reports})
}
#[cfg(test)]
#[test]
fn h3201_group_shape_and_irreversible_lane_reports(){
    assert_eq!(game_group_shape([0,1,0,0]),None);
    assert_eq!(game_group_shape([1,0,31,0]),Some(32));
    assert_eq!(game_group_shape([1,0,32,0]),None);
    assert_eq!(game_group_shape([usize::MAX,1,0,0]),None);
    for signal in [KernelSendSignal::None,KernelSendSignal::OtherErrno(5)]{
        let r=game_group_lane_report(3,signal);
        assert_eq!(r.outcome.accepted_prefix,3);
        assert!(r.outcome.uncertain_index.is_none());
        assert_eq!(r.outcome.error.is_some(),signal!=KernelSendSignal::None);
    }
}

/// Optional presentation-only ACK/SACK for true authenticated future
/// ciphertext ranges. Does not allocate a PN or mark any business delivered.
/// The same scoped raw FD/borrow fence, route/MTU and Stop guard owns TX.
impl ScopedRawIpv4Tx {
    pub fn send_presentation_ack_sack(&self,generation:u32,
        tuple:Ipv4Tuple<'_>,seq32:u32,ack32:u32,
        sacks:&[ipv4_tcp::SackRange32],
    )->Result<usize,RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let _loan=self.borrow.try_enter_ready().map_err(|e|match e{
            BorrowError::Stopping=>RawTxError::Stopped,
            BorrowError::TooManyLoans=>RawTxError::NoCapacity
        })?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let dest=checked_destination(tuple)?;
        let mtu=self.budget.send_budget(dest).map_err(|e|match e{
            BudgetError::Unavailable=>RawTxError::RouteUnavailable,
            _=>RawTxError::RouteStale,
        })?;
        let mut wire=[0u8;80];
        let packet=ipv4_tcp::build_presentation_ack_sack(
            tuple,seq32,ack32,43,PacketPersona::Legacy,mtu,sacks,&mut wire
        ).map_err(|_|RawTxError::PacketExceedsBudget)?;
        if let Some(xsk)=&self.xsk_tx{let result=xsk.lock().unwrap().submit_packet(dest.into(),packet);if let Ok(n)=result{self.note_wire_one(packet.len(),n);}return result}
        let addr=SockAddrIn{family:AF_INET as u16,port:0,
            ip_be:u32::from_ne_bytes(tuple.dst_ip.try_into()
                .map_err(|_|RawTxError::InvalidPacket)?),zero:[0;8]};
        let n=unsafe{sendto(self.raw_fd(),packet.as_ptr().cast(),packet.len(),
            MSG_DONTWAIT,(&addr as *const SockAddrIn).cast(),
            std::mem::size_of::<SockAddrIn>() as u32)};
        if n<0{let e=errno();if e==4{if let Some(l)=self.wire_ledger.get(){l.uncertain(packet.len());}}return Err(RawTxError::Kernel(e))}
        self.note_wire_one(packet.len(),n as usize);
        if n as usize!=packet.len(){return Err(RawTxError::ShortSend)}
        // A real cosmetic copy also demonstrates that this RAW FD can
        // still enqueue; failed cosmetics never create a stall episode.
        self.h3305_raw_cosmetic_progress();
        self.h3285_raw_actual_result(tuple.src_port,1,false,false);
        Ok(n as usize)
    }
}

/// Kernel native raw recvmmsg into original owner-borrowed M1 packet slots.
/// A completed raw packet is NEVER authenticated just by kernel acceptance:
/// strict trusted tuple/checksum precedes engine AEAD/PN checks. The owner
/// holds a BorrowFence across syscall AND parser, so STOP cannot free or
/// rotate borrowed memory until both operations have exited.
impl ScopedRawIpv4Rx {
    pub fn receive_kernel_multimsg(&self,generation:u32,
        buffers:&mut [&mut [u8]],tuple:Ipv4Tuple<'_>,persona:PacketPersona
    )->Result<RawReadyBatch,RawTxError>{
        self.receive_kernel_multimsg_with_sack(generation,buffers,tuple,persona,false)
    }
    /// Genuine protected FakeTCP cold SACK capability, not a packet-header
    /// guess. Unnegotiated optional blocks never reach the outer hint index.
    pub fn receive_kernel_multimsg_with_sack(&self,generation:u32,
        buffers:&mut [&mut [u8]],tuple:Ipv4Tuple<'_>,persona:PacketPersona,
        sack_negotiated:bool,
    )->Result<RawReadyBatch,RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let mut out=RawReadyBatch::new(buffers.len());
        if out.attempted==0{return Ok(out)}
        if buffers[..out.attempted].iter().any(|b|b.len()<40){
            return Err(RawTxError::InvalidPacket)
        }
        checked_destination(tuple)?;
        let _loan=self.borrow.try_enter_ready().map_err(|e|match e {
            BorrowError::Stopping=>RawTxError::Stopped,
            BorrowError::TooManyLoans=>RawTxError::NoCapacity
        })?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let mtu=self.budget.receive_budget().map_err(|e|match e{
            BudgetError::Unavailable=>RawTxError::RouteUnavailable,
            BudgetError::ChangedOrInvalid|BudgetError::Deferred=>RawTxError::RouteStale,
        })?;
        let native=linux_rx_batch::receive_fd(
            self.fd.as_raw_fd(),buffers,&self.borrow);
        out.observed=native.received;
        out.status=match native.status{
            RxStatus::Empty=>RawReadyStatus::Empty,
            RxStatus::Ready=>RawReadyStatus::Ready,
            RxStatus::AtCap=>RawReadyStatus::AtCap,
            RxStatus::WouldBlock=>RawReadyStatus::WouldBlock,
            RxStatus::Interrupted=>RawReadyStatus::Interrupted,
            RxStatus::Stopping=>return Err(RawTxError::Stopped),
            RxStatus::InvalidBuffers=>return Err(RawTxError::InvalidPacket),
            RxStatus::IoUncertain=>RawReadyStatus::IoUncertain,
        };
        for i in 0..native.received{
            out.entries[i]=match native.entry(i){
                Some(RxEntry::Truncated{wire_len,capacity})=>
                    RawReadyEntry::Truncated{wire_len,capacity},
                Some(RxEntry::Complete{len})=>{
                    let slot=&mut buffers[i];
                    let parsed=if len<=mtu{
                        parse_data_packet_fast(&slot[..len],TrustedRx{
                            tuple,persona,mtu,authenticated_options:None
                        })
                    }else{out.entries[i]=RawReadyEntry::Rejected;continue};
                    match parsed{
                        Ok(p)=>{
                            let begin=len-p.ciphertext.len();
                            let n=p.ciphertext.len();let seq32=p.seq32;
                            let ack32=p.presentation_ack32;
                            slot.copy_within(begin..len,0);
                            RawReadyEntry::Unauthenticated{
                                cipher_len:n,seq32,ack32}
                        },
                        Err(reason)=>{
                            // Pure carrier ACK is a scoped optional cache hint,
                            // NOT an authenticated business or quality receipt.
                            if len>=40 && slot[0]==0x45 && slot[33]==0x10 {
                              if let Ok(ack)=parse_ack_packet(&slot[..len],TrustedRx{
                                tuple,persona,mtu,authenticated_options:None
                            },sack_negotiated){
                                if ack.sacks().is_empty(){
                                    out.entries[i]=RawReadyEntry::PureAck{ack32:ack.ack32};
                                }else{
                                    let mut sacks=[ipv4_tcp::SackRange32{start:0,end:0};4];
                                    let count=ack.sacks().len() as u8;
                                    sacks[..usize::from(count)].copy_from_slice(ack.sacks());
                                    out.entries[i]=RawReadyEntry::PureAckSack{
                                        ack32:ack.ack32,sacks,count};
                                }
                                continue
                              }
                            }
                            // TEST DIAGNOSTIC ONLY: bounded numeric/header-only
                            // evidence to distinguish W168 exact tuple/persona
                            // failures. Does not admit, authenticate, decrypt,
                            // copy, or touch accepted packet ownership.
                            static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
                            static COUNT:std::sync::atomic::AtomicUsize=
                                std::sync::atomic::AtomicUsize::new(0);
                            if *ENABLED.get_or_init(||std::env::var("WBD_WL_RX_TUPLE_DIAG")
                                .ok().as_deref()==Some("1")) &&
                                COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)<12 {
                                let ihl=usize::from(slot[0]&0x0f)*4;
                                let observed=if len>=ihl+4 && ihl>=20 {
                                    format!("ip={:?}->{:?} ports={}->{} flags={:#x} ihl={} len={}",
                                        &slot[12..16],&slot[16..20],
                                        u16::from_be_bytes([slot[ihl],slot[ihl+1]]),
                                        u16::from_be_bytes([slot[ihl+2],slot[ihl+3]]),
                                        slot.get(ihl+13).copied().unwrap_or(0),ihl,len)
                                }else{format!("malformed_header ihl={} len={}",ihl,len)};
                                eprintln!("WBD_WL_RX_TUPLE_REJECT reason={reason:?} expected={tuple:?} observed={observed}");
                            }
                            RawReadyEntry::Rejected
                        },
                    }
                }
                _=>RawReadyEntry::Unused,
            };
        }
        Ok(out)
    }
}
#[cfg(test)]
mod leased_multimsg_contract_tests{
    use super::*;
    #[test]
    fn r1_m4_013_privilege_is_not_inferred_from_new_raw_signatures(){
        assert!(matches!(ScopedRawIpv4Tx::open("lo",0,12),
            Err(RawTxError::InvalidInterface)));
        assert!(matches!(ScopedRawIpv4Rx::open("lo",0,12),
            Err(RawTxError::InvalidInterface)));
        // Entry indexes prove the 33rd buffer cannot be observed by the
        // 32-slot syscall contract before a separate caller drain.
        assert_eq!(RawReadyBatch::new(0).attempted,0);
        assert_eq!(RawReadyBatch::new(33).attempted,32);
        assert_eq!(RawReadyBatch::new(33).entry(32),None);
    }
}

// Native IPv6 uses the same L4 ring and exact ownership fence as IPv4.
// No alternate socket DATA path and no packet-time address resolution.
impl ScopedRawIpv4Tx {
    pub fn send_kernel_multimsg_ipv6<H:FrozenRecordHandle>(&self,generation:u32,records:&[H],
        tuple:Ipv6Tuple<'_>,presentations:&[Presentation])->KernelSendReport{
        if generation!=self.generation{return raw_batch_failure(0,RawTxError::InvalidScope)}
        if self.is_stopping(){return raw_batch_failure(0,RawTxError::Stopped)}
        let limit=records.len().min(MAX_READY_RAW);
        if presentations.len()<limit{return raw_batch_failure(0,RawTxError::InvalidPacket)}
        let _loan=match self.borrow.try_enter_ready(){Ok(g)=>g,Err(BorrowError::Stopping)=>return raw_batch_failure(0,RawTxError::Stopped),Err(BorrowError::TooManyLoans)=>return raw_batch_failure(0,RawTxError::NoCapacity)};
        let _lock=match self.serialize.lock(){Ok(g)=>g,Err(_)=>return raw_batch_failure(0,RawTxError::InvalidInterface)};
        if limit==0{return KernelSendReport{outcome:TxBatchOutcome::copied_all(0),signal:KernelSendSignal::None}}
        let dest=Ipv6Addr::from(*tuple.dst_ip);
        if !self.ipv6_route_matches(Ipv6Addr::from(*tuple.src_ip),dest){return raw_batch_failure(0,RawTxError::InvalidScope)}
        let mtu=match self.budget.send_budget_ipv6(dest){Ok(m)=>m,Err(err)=>{
            self.h3285_android_raw_report(false,"batch-budget",tuple.src_port,format_args!("{:?}",err),limit,0,None,"none");
            return raw_batch_failure(0,if err==BudgetError::Unavailable{RawTxError::RouteUnavailable}else{RawTxError::RouteStale})
        }};
        let mut headers=[[0u8;80];MAX_READY_RAW];let mut sizes=[0usize;MAX_READY_RAW];
        for i in 0..limit{
            sizes[i]=match ipv6_tcp::build_scatter_header(tuple,presentations[i],&records[i],None,mtu,&mut headers[i]){
                Ok(n)=>n,Err(err)=>{
                    self.h3285_android_raw_report(false,"batch-header",tuple.src_port,format_args!("{:?}",err),limit,0,None,"none");
                    return raw_batch_failure(0,if matches!(err,ipv6_tcp::PacketError::MtuExceeded{..}){RawTxError::PacketExceedsBudget}else{RawTxError::InvalidPacket})
                },
            };
        }
        let result=if let Some(xsk)=&self.xsk_tx{
            xsk.lock().unwrap().submit(&headers,&sizes,records,dest.into(),MAX_READY_RAW)
        }else{
            let target=std::net::SocketAddrV6::new(dest,0,0,SockAddrIn6::raw(dest,self.ifindex).scope);
            linux_batch::submit_scatter_fd(self.raw_fd(),target,&headers,&sizes,records,None)
        };
        self.note_wire_batch(records,&sizes,limit,&result.outcome);
        if self.xsk_tx.is_none(){
            self.h3305_raw_batch_result(limit,&result);
            self.h3285_raw_actual_result(tuple.src_port,result.outcome.accepted_prefix,
                result.signal==KernelSendSignal::Backpressure&&result.outcome.accepted_prefix==0&&result.outcome.uncertain_index.is_none(),true);
        }
        if result.signal.invalidates_path(){
            let recover=result.signal==KernelSendSignal::RouteUnavailable;
            if recover{self.budget.require_same_scope_reobservation()}else{self.budget.invalidate()}
            self.h3285_android_raw_report(true,"batch-syscall",tuple.src_port,format_args!("{:?}",result.signal),limit,result.outcome.accepted_prefix,result.outcome.uncertain_index,if recover{"reobserve"}else{"invalidate"});
        }else if result.signal!=KernelSendSignal::None{
            self.h3285_android_raw_report(true,"batch-syscall",tuple.src_port,format_args!("{:?}",result.signal),limit,result.outcome.accepted_prefix,result.outcome.uncertain_index,"none");
        }
        result
    }
    pub fn send_presentation_ack_sack_ipv6(&self,generation:u32,tuple:Ipv6Tuple<'_>,seq32:u32,ack32:u32,
        sacks:&[ipv4_tcp::SackRange32])->Result<usize,RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        let _loan=self.borrow.try_enter_ready().map_err(|e|match e{BorrowError::Stopping=>RawTxError::Stopped,BorrowError::TooManyLoans=>RawTxError::NoCapacity})?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let dest=Ipv6Addr::from(*tuple.dst_ip);
        if !self.ipv6_route_matches(Ipv6Addr::from(*tuple.src_ip),dest){return Err(RawTxError::InvalidScope)}
        let mtu=self.budget.send_budget_ipv6(dest).map_err(|e|match e{BudgetError::Unavailable=>RawTxError::RouteUnavailable,_=>RawTxError::RouteStale})?;
        let mut wire=[0u8;ipv6_tcp::MAX_HEADER_LEN];
        let packet=ipv6_tcp::build_presentation_ack_sack(tuple,seq32,ack32,PacketPersona::Legacy,mtu,sacks,&mut wire).map_err(|_|RawTxError::PacketExceedsBudget)?;
        if let Some(xsk)=&self.xsk_tx{
            let result=xsk.lock().unwrap().submit_packet(dest.into(),packet);
            if let Ok(n)=result{self.note_wire_one(packet.len(),n);}
            return result
        }
        let target=SockAddrIn6::raw(dest,self.ifindex);
        let n=unsafe{sendto(self.raw_fd(),packet.as_ptr().cast(),packet.len(),MSG_DONTWAIT,
            (&target as *const SockAddrIn6).cast(),std::mem::size_of::<SockAddrIn6>() as u32)};
        if n<0{
            let e=errno();
            if e==4{if let Some(l)=self.wire_ledger.get(){l.uncertain(packet.len());}}
            if matches!(e,100|101|113){self.budget.require_same_scope_reobservation()}
            else if matches!(e,90|19){self.budget.invalidate()}
            self.h3285_android_raw_report(true,"ack-ipv6",tuple.src_port,format_args!("errno={}",e),1,0,(e==4).then_some(0),if matches!(e,100|101|113){"reobserve"}else if matches!(e,90|19){"invalidate"}else{"none"});
            return Err(RawTxError::Kernel(e))
        }
        self.note_wire_one(packet.len(),n as usize);
        if n as usize!=packet.len(){self.budget.invalidate();self.h3285_android_raw_report(true,"ack-ipv6",tuple.src_port,format_args!("short={}/{}",n,packet.len()),1,0,Some(0),"invalidate");return Err(RawTxError::ShortSend)}
        self.h3305_raw_cosmetic_progress();
        self.h3285_raw_actual_result(tuple.src_port,1,false,false);
        Ok(n as usize)
    }
}
impl ScopedRawIpv4Rx {
    pub fn receive_kernel_multimsg_ipv6(&self,generation:u32,buffers:&mut [&mut [u8]],tuple:Ipv6Tuple<'_>,sack_negotiated:bool)->Result<RawReadyBatch,RawTxError>{
        if generation!=self.generation{return Err(RawTxError::InvalidScope)}
        if self.is_stopping(){return Err(RawTxError::Stopped)}
        ipv6_tcp::check_tuple(tuple).map_err(|_|RawTxError::InvalidPacket)?;
        let mut out=RawReadyBatch::new(buffers.len());
        if out.attempted==0{return Ok(out)}
        if buffers[..out.attempted].iter().any(|b|b.len()<ipv6_tcp::BASE_OVERHEAD){return Err(RawTxError::InvalidPacket)}
        let _loan=self.borrow.try_enter_ready().map_err(|e|match e{BorrowError::Stopping=>RawTxError::Stopped,BorrowError::TooManyLoans=>RawTxError::NoCapacity})?;
        let _lock=self.serialize.lock().map_err(|_|RawTxError::InvalidInterface)?;
        let mtu=self.budget.receive_budget().map_err(|e|match e{BudgetError::Unavailable=>RawTxError::RouteUnavailable,_=>RawTxError::RouteStale})?;
        let native=linux_rx_batch::receive_fd(self.fd.as_raw_fd(),buffers,&self.borrow);
        out.observed=native.received;
        out.status=match native.status{
            RxStatus::Empty=>RawReadyStatus::Empty,RxStatus::Ready=>RawReadyStatus::Ready,RxStatus::AtCap=>RawReadyStatus::AtCap,
            RxStatus::WouldBlock=>RawReadyStatus::WouldBlock,RxStatus::Interrupted=>RawReadyStatus::Interrupted,
            RxStatus::Stopping=>return Err(RawTxError::Stopped),RxStatus::InvalidBuffers=>return Err(RawTxError::InvalidPacket),RxStatus::IoUncertain=>RawReadyStatus::IoUncertain,
        };
        let trusted=ipv6_tcp::TrustedRx{tuple,mtu,authenticated_options:None};
        for i in 0..native.received{
            out.entries[i]=match native.entry(i){
                Some(RxEntry::Truncated{wire_len,capacity})=>RawReadyEntry::Truncated{wire_len,capacity},
                Some(RxEntry::Complete{len})=>{
                    let slot=&mut buffers[i];
                    if let Ok(p)=ipv6_tcp::parse_data_packet_fast(&slot[..len],trusted){
                        let n=p.ciphertext.len();let seq32=p.seq32;let ack32=p.presentation_ack32;
                        slot.copy_within(len-n..len,0);RawReadyEntry::Unauthenticated{cipher_len:n,seq32,ack32}
                    }else if len>=60&&slot[53]==0x10{
                        match ipv6_tcp::parse_ack_packet(&slot[..len],trusted,sack_negotiated){
                            Ok(ack) if ack.sacks().is_empty()=>RawReadyEntry::PureAck{ack32:ack.ack32},
                            Ok(ack)=>{let mut sacks=[ipv4_tcp::SackRange32{start:0,end:0};4];let count=ack.sacks().len() as u8;sacks[..usize::from(count)].copy_from_slice(ack.sacks());RawReadyEntry::PureAckSack{ack32:ack.ack32,sacks,count}},
                            Err(_)=>RawReadyEntry::Rejected,
                        }
                    }else{RawReadyEntry::Rejected}
                },_=>RawReadyEntry::Unused,
            };
        }
        Ok(out)
    }
}
#[cfg(test)]
#[test]
fn ipv6_exact_filter_checks_each_address_word_and_both_ports(){
    let src=Ipv6Addr::new(0x2001,0xdb8,1,2,3,4,5,6).octets();let dst=Ipv6Addr::new(0x2001,0xdb8,7,8,9,10,11,12).octets();
    let f=exact_tcp6_rx_filter(Ipv6Tuple{src_ip:&src,dst_ip:&dst,src_port:1234,dst_port:443}).unwrap();
    assert_eq!(f[0].k,6);assert_eq!(f[1].k,6);
    for i in (1..22).step_by(2){assert_eq!(i+1+usize::from(f[i].jf),23);}
    assert_eq!(f[18].k,40);assert_eq!(f[19].k,1234);assert_eq!(f[20].k,42);assert_eq!(f[21].k,443);assert_eq!(f[22].k,u32::MAX);assert_eq!(f[23].k,0);
}

#[cfg(test)]
#[test]
#[ignore = "requires isolated H3227 synthetic veth peer; workflow runs in dedicated netns"]
fn h3227_actual_veth_l3_ledger(){
    use wbd_types::{BufferKey,LaneKey,TunnelKey,RecordPn,SeqOffset};
    use wbd_types::buffer_contract::{BufferOrigin,FrozenMetadata};
    #[derive(Clone)]
    struct TestRecord(Vec<u8>);
    impl FrozenRecordHandle for TestRecord{
        fn origin(&self)->BufferOrigin{BufferOrigin{owner_arena:1,key:BufferKey{slot:1,generation:1}}}
        fn metadata(&self)->FrozenMetadata{FrozenMetadata{lane:LaneKey{tunnel:TunnelKey{slot:1,generation:1},slot:1,generation:1},seq:SeqOffset(7),pn:RecordPn(8),carrier_snapshot:1}}
        fn bytes(&self)->&[u8]{&self.0}
    }
    assert_eq!(std::env::var("WBD_H3227_TEST").as_deref(),Ok("1"));
    let dev="h3227tx0";let index=interface_index(dev).unwrap();
    let ledger=Arc::new(ScopedWireLedger::default());
    let local=[192,0,2,1];let peer=[192,0,2,2];
    let tuple=|port|Ipv4Tuple{src_ip:&local,dst_ip:&peer,src_port:port,dst_port:443};
    let p=Presentation{ack32:24,advertised_window:4096,ip_id:23,persona:PacketPersona::Legacy};
    let records=[TestRecord(vec![0x42;100]),TestRecord(vec![0x43;700])];
    let raw=ScopedRawIpv4Tx::open(dev,index,1).unwrap().with_wire_ledger(Some(ledger.clone()));
    assert_eq!(raw.send_one(1,&records[0],tuple(40801),p),Ok(140));
    assert_eq!(raw.send_kernel_multimsg(1,&records,tuple(40801),&[p,p]).outcome.accepted_prefix,2);
    assert_eq!(raw.send_presentation_ack_sack(1,tuple(40801),7,24,&[]),Ok(40));
    let a=ScopedRawIpv4Tx::open_l4(dev,index,1,local.into(),peer.into()).unwrap().with_wire_ledger(Some(ledger.clone()));
    let b=ScopedRawIpv4Tx::open_l4(dev,index,2,local.into(),peer.into()).unwrap().with_wire_ledger(Some(ledger.clone()));
    assert_eq!(a.send_one(1,&records[0],tuple(40802),p),Ok(140));
    assert_eq!(a.send_kernel_multimsg(1,&records,tuple(40802),&[p,p]).outcome.accepted_prefix,2);
    assert_eq!(a.send_presentation_ack_sack(1,tuple(40802),7,24,&[]),Ok(40));
    let group_presentations=[p];
    let lanes=[Some(GameRingLane{raw:&a,generation:1,records:&records[..1],tuple:tuple(40803),presentations:&group_presentations}),
       Some(GameRingLane{raw:&b,generation:2,records:&records[1..],tuple:tuple(40804),presentations:&group_presentations}),None,None];
    let group=send_game_same_ring_group(&lanes).expect("real grouped publish");
    assert_eq!(group.lanes[0].as_ref().unwrap().outcome.accepted_prefix,1);
    assert_eq!(group.lanes[1].as_ref().unwrap().outcome.accepted_prefix,1);
    let local6:Ipv6Addr="2001:db8:3227::1".parse().unwrap();let peer6:Ipv6Addr="2001:db8:3227::2".parse().unwrap();
    let local6_bytes=local6.octets();let peer6_bytes=peer6.octets();
    let t6=Ipv6Tuple{src_ip:&local6_bytes,dst_ip:&peer6_bytes,src_port:40805,dst_port:443};
    let six=ScopedRawIpv4Tx::open_l4_ipv6(dev,index,3,local6,peer6).unwrap().with_wire_ledger(Some(ledger.clone()));
    assert_eq!(six.send_kernel_multimsg_ipv6(3,&records,t6,&[p,p]).outcome.accepted_prefix,2);
    assert_eq!(six.send_presentation_ack_sack_ipv6(3,t6,7,24,&[]),Ok(60));
    let raw6=ScopedRawIpv4Tx::open_android_raw_ipv6(dev,index,4,local6,peer6).unwrap().with_wire_ledger(Some(ledger.clone()));
    assert_eq!(raw6.send_kernel_multimsg_ipv6(4,&records,t6,&[p,p]).outcome.accepted_prefix,2);
    assert_eq!(raw6.send_presentation_ack_sack_ipv6(4,t6,7,24,&[]),Ok(60));
    for scope in [&raw,&a,&b,&six,&raw6]{scope.begin_stop();assert!(scope.stop_until(Instant::now()+Duration::from_secs(2))==StopResult::Drained);}
    // 4+4+2+3+3 frames, exact L3 lengths; no uncertain witness.
    assert_eq!(ledger.snapshot(),[16,4960,0,0]);
    ledger.report("veth-fixture",1);
}
