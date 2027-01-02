//! Owned virtual TAP Ethernet packet I/O. The caller acquires an authorized,
//! preconfigured descriptor; this module never creates/configures a network,
//! routes packets, or opens a physical packet socket. All I/O is nonblocking.
//!
//! One value owns one descriptor, with exclusive &mut read/write. The caller
//! must transfer exclusive packet-consumer ownership, including any kernel
//! descriptor duplicates/other processes: Rust cannot discover external
//! duplicates or prevent their use. No Clone, no background reader or queue.
//! No authenticated protocol semantics are inferred from ordinary TAP I/O.

use std::ffi::{c_int,c_void};
// Bionic differs from glibc for both declarations.
#[cfg(target_os="android")]
type IoctlRequest=c_int;
#[cfg(target_os="linux")]
type IoctlRequest=usize;
#[cfg(target_os="android")]
type Nfds=u32;
#[cfg(target_os="linux")]
type Nfds=usize;
use std::io;
use std::sync::{Arc,atomic::{AtomicU64,Ordering}};
use std::os::fd::{AsRawFd,OwnedFd};

const IFNAMSIZ:usize=16;
const TUNGETIFF:IoctlRequest=0x800454d2u32 as IoctlRequest;
const SIOCGIFINDEX:IoctlRequest=0x8933u32 as IoctlRequest;
const SIOCGIFMTU:IoctlRequest=0x8921u32 as IoctlRequest;
static NEXT_TAP_ID:AtomicU64=AtomicU64::new(1);
const IFF_TUN:u16=0x0001;
const IFF_TAP:u16=0x0002;
const IFF_MULTI_QUEUE:u16=0x0100;
const IFF_NO_PI:u16=0x1000;
const IFF_VNET_HDR:u16=0x4000;
const F_GETFD:c_int=1;
const F_SETFD:c_int=2;
const F_GETFL:c_int=3;
const F_SETFL:c_int=4;
const FD_CLOEXEC:c_int=1;
const O_ACCMODE:c_int=3;
const O_RDWR:c_int=2;
const O_NONBLOCK:c_int=0x800;
const EAGAIN:c_int=11;
const EINTR:c_int=4;
const ETH_HEADER:usize=14;
// Ethernet padding is optional in a software TAP and excludes FCS.
const ETH_MIN_PAYLOAD:usize=46;

#[repr(C,align(8))]
struct IfReq([u8;40]);
#[repr(C)]
struct Iovec{base:*mut c_void,len:usize}
#[repr(C)]
struct PollFd{fd:c_int,events:i16,revents:i16}
#[allow(clashing_extern_declarations)] // ABI-identical C structs; Bionic poll count is u32.
unsafe extern "C" {
    fn ioctl(fd:c_int,request:IoctlRequest,...)->c_int;
    fn fcntl(fd:c_int,cmd:c_int,...)->c_int;
    fn read(fd:c_int,buf:*mut c_void,count:usize)->isize;
    fn write(fd:c_int,buf:*const c_void,count:usize)->isize;
    fn writev(fd:c_int,iov:*const Iovec,count:c_int)->isize;
    fn poll(fds:*mut PollFd,nfds:Nfds,timeout:c_int)->c_int;
}
fn errno()->i32{io::Error::last_os_error().raw_os_error().unwrap_or(5)}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum AttachError {
    InvalidName, InvalidBudget, GetInterface(i32), NameMismatch, UnsupportedFrameMode(u16), IdentityExhausted,
    DescriptorFlags(i32), NotReadWrite, SetDescriptorFlags(i32),
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum FrameError {
    TooShort, TooLong, NotEthernetII, TaggedEthernetUnsupported,
    WrongIpVersion, BadIpLength, UnexpectedEthernetPadding, UnsupportedIpVersion,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Receive<'a>{
    Frame(EthernetFrame<'a>),
    /// At least max_frame_len + 1 bytes observed; may have been truncated.
    /// Never deliver a prefix as complete.
    OversizeOrTruncated,
    BufferTooSmall,
    Malformed(FrameError),
    WouldBlock, Interrupted, End, Failed(i32),
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Submit{
    /// This exact complete frame was accepted by the device syscall.
    /// Not peer delivery, acknowledgment or an authenticated receipt.
    Accepted,
    /// Positive partial or unexpected zero return: never submit the suffix.
    Uncertain{reported:usize,expected:usize},
    Rejected(FrameError),
    WouldBlock, Interrupted, Failed(i32),
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Ready{
    Events{readable:bool,writable:bool,error:bool,hangup:bool,invalid:bool},
    Timeout, Interrupted, Failed(i32),
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct EthernetFrame<'a>{bytes:&'a[u8]}
impl<'a> EthernetFrame<'a>{
    pub fn parse(bytes:&'a[u8],max_l3:usize)->Result<Self,FrameError>{
        if bytes.len()<ETH_HEADER{return Err(FrameError::TooShort)}
        if bytes.len()-ETH_HEADER>max_l3{return Err(FrameError::TooLong)}
        check_ethertype(u16::from_be_bytes([bytes[12],bytes[13]]))?;
        Ok(Self{bytes})
    }
    pub fn bytes(self)->&'a[u8]{self.bytes}
    pub fn destination(self)->[u8;6]{self.bytes[..6].try_into().unwrap()}
    pub fn source(self)->[u8;6]{self.bytes[6..12].try_into().unwrap()}
    pub fn ethertype(self)->u16{u16::from_be_bytes([self.bytes[12],self.bytes[13]])}
    pub fn payload(self)->&'a[u8]{&self.bytes[ETH_HEADER..]}
    /// Return complete IPv4/IPv6 L3 bytes, excluding legal minimum Ethernet
    /// padding. This is only framing/version/length validation; checksum,
    /// address, protocol, fragment, and any higher-level validation remain
    /// the consumer's responsibility. No IP jumbograms are accepted.
    pub fn ip_packet(self)->Result<Option<&'a[u8]>,FrameError>{
        let payload=self.payload();
        let n=match self.ethertype(){
            0x0800|0x86dd=>ip_length(self.ethertype(),payload)?,
            _=>return Ok(None),
        };
        if payload.len()>n && payload.len()>ETH_MIN_PAYLOAD{return Err(FrameError::UnexpectedEthernetPadding)}
        Ok(Some(&payload[..n]))
    }
}
fn check_ethertype(typ:u16)->Result<(),FrameError>{
    if typ<1536{return Err(FrameError::NotEthernetII)}
    // Explicit exclusion; do not silently strip a VLAN/B-tag or guess L3.
    if matches!(typ,0x8100|0x88a8|0x9100){return Err(FrameError::TaggedEthernetUnsupported)}
    Ok(())
}
fn ip_length(typ:u16,bytes:&[u8])->Result<usize,FrameError>{
    match typ{
        0x0800=>{
            if bytes.len()<20{return Err(FrameError::BadIpLength)}
            if bytes[0]>>4!=4{return Err(FrameError::WrongIpVersion)}
            let ihl=(bytes[0]&15) as usize*4;
            let n=u16::from_be_bytes([bytes[2],bytes[3]]) as usize;
            if ihl<20||n<ihl||n>bytes.len(){return Err(FrameError::BadIpLength)}
            Ok(n)
        },
        0x86dd=>{
            if bytes.len()<40{return Err(FrameError::BadIpLength)}
            if bytes[0]>>4!=6{return Err(FrameError::WrongIpVersion)}
            let payload=u16::from_be_bytes([bytes[4],bytes[5]]) as usize;
            // IPv6 jumbograms use payload length zero and a hop-by-hop header.
            // No IPv6 extension parsing here; reject that ambiguity.
            if payload==0 && bytes[6]==0{return Err(FrameError::BadIpLength)}
            let n=40+payload;
            if n>bytes.len(){return Err(FrameError::BadIpLength)}
            Ok(n)
        },
        _=>Err(FrameError::UnsupportedIpVersion),
    }
}
fn classify_submit(n:isize,expected:usize,error:i32)->Submit{
    if n<0{
        return match error{EAGAIN=>Submit::WouldBlock,EINTR=>Submit::Interrupted,e=>Submit::Failed(e)};
    }
    if n as usize==expected{Submit::Accepted}
    else{Submit::Uncertain{reported:n as usize,expected}}
}
fn check_mode(flags:u16)->Result<(),AttachError>{
    if flags&(IFF_TUN|IFF_TAP)!=IFF_TAP||flags&IFF_NO_PI==0||flags&(IFF_VNET_HDR|IFF_MULTI_QUEUE)!=0{
        return Err(AttachError::UnsupportedFrameMode(flags))
    }
    Ok(())
}

/// Owns exactly the descriptor transferred by the authorized caller. A
/// separate owner must not retain a competing reader. Attachment verifies
/// TUNGETIFF's name and L2 mode as reported by the real descriptor; the
/// configured L3 budget is a caller-supplied limit, not a kernel MTU claim.
/// It changes only the transferred descriptor's CLOEXEC and O_NONBLOCK flags
/// (the latter belongs to the shared open-file description).
pub struct OwnedVirtualTap{
    fd:OwnedFd,
    identity:u64,
    name:[u8;IFNAMSIZ],
    name_len:usize,
    flags:u16,
    max_l3:usize,
}
impl OwnedVirtualTap{
    /// No fallback. If the OS denies the descriptor ioctl or flags, attachment
    /// fails and closes the transferred descriptor via OwnedFd.
    pub fn attach(fd:OwnedFd,expected_name:&str,max_l3:usize)->Result<Self,AttachError>{
        let target=expected_name.as_bytes();
        if target.is_empty()||target.len()>=IFNAMSIZ||target.contains(&0){return Err(AttachError::InvalidName)}
        if !(68..=65535).contains(&max_l3){return Err(AttachError::InvalidBudget)}
        let mut req=IfReq([0;40]);
        let raw=fd.as_raw_fd();
        // SAFETY: 64-bit Linux/Android ifreq buffer is aligned, kernel-writable
        // and 40 bytes; fd remains owned. TUNGETIFF does not configure a link.
        if unsafe{ioctl(raw,TUNGETIFF,&mut req as *mut IfReq)}!=0{return Err(AttachError::GetInterface(errno()))}
        let mut name=[0;IFNAMSIZ];name.copy_from_slice(&req.0[..IFNAMSIZ]);
        let name_len=name.iter().position(|&b|b==0).ok_or(AttachError::NameMismatch)?;
        if &name[..name_len]!=target{return Err(AttachError::NameMismatch)}
        // ifr_flags is native-endian short at ifreq union offset 16.
        let flags=u16::from_ne_bytes([req.0[16],req.0[17]]);
        check_mode(flags)?;
        // SAFETY: F_GET* have no argument; F_SET* take an integer flag word.
        // No borrowed pointer or new FD is created.
        let status=unsafe{fcntl(raw,F_GETFL)};
        if status<0{return Err(AttachError::DescriptorFlags(errno()))}
        if status&O_ACCMODE!=O_RDWR{return Err(AttachError::NotReadWrite)}
        let descriptor=unsafe{fcntl(raw,F_GETFD)};
        if descriptor<0{return Err(AttachError::DescriptorFlags(errno()))}
        if descriptor&FD_CLOEXEC==0 && unsafe{fcntl(raw,F_SETFD,descriptor|FD_CLOEXEC)}<0{
            return Err(AttachError::SetDescriptorFlags(errno()))
        }
        if status&O_NONBLOCK==0 && unsafe{fcntl(raw,F_SETFL,status|O_NONBLOCK)}<0{
            return Err(AttachError::SetDescriptorFlags(errno()))
        }
        let identity=NEXT_TAP_ID.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|x|x.checked_add(1))
            .map_err(|_|AttachError::IdentityExhausted)?;
        Ok(Self{fd,identity,name,name_len,flags,max_l3})
    }
    pub fn interface_name(&self)->&str{
        // Verified equal to caller-provided UTF-8.
        std::str::from_utf8(&self.name[..self.name_len]).unwrap()
    }
    pub fn interface_flags(&self)->u16{self.flags}
    pub fn l3_budget(&self)->usize{self.max_l3}
    /// One extra byte lets us detect over-budget/truncated reads even though
    /// read on a TAP character-device does not report original packet length.
    pub fn rx_capacity(&self)->usize{ETH_HEADER+self.max_l3+1}
    pub fn receive<'b>(&mut self,buffer:&'b mut [u8])->Receive<'b>{self.receive_inner(buffer)}
    fn receive_inner<'b>(&self,buffer:&'b mut [u8])->Receive<'b>{
        let cap=self.rx_capacity();
        if buffer.len()<cap{return Receive::BufferTooSmall}
        // SAFETY: caller supplied at least cap writable bytes and fd is
        // nonblocking/current owner. At most one frame consumed by this call.
        let n=unsafe{read(self.fd.as_raw_fd(),buffer.as_mut_ptr().cast(),cap)};
        if n<0{
            return match errno(){EAGAIN=>Receive::WouldBlock,EINTR=>Receive::Interrupted,e=>Receive::Failed(e)}
        }
        if n==0{return Receive::End}
        if n as usize>=cap{return Receive::OversizeOrTruncated}
        match EthernetFrame::parse(&buffer[..n as usize],self.max_l3){
            Ok(frame)=>Receive::Frame(frame),Err(e)=>Receive::Malformed(e),
        }
    }
    pub fn submit_frame(&mut self,frame:&[u8])->Submit{self.submit_frame_inner(frame)}
    fn submit_frame_inner(&self,frame:&[u8])->Submit{
        if let Err(e)=EthernetFrame::parse(frame,self.max_l3){return Submit::Rejected(e)}
        // SAFETY: exactly one contiguous, live frame slice, synchronous write.
        let n=unsafe{write(self.fd.as_raw_fd(),frame.as_ptr().cast(),frame.len())};
        classify_submit(n,frame.len(),if n<0{errno()}else{0})
    }
    /// Exact IP packet plus preexisting Ethernet II header, using one writev
    /// for the complete frame. No concatenation, allocation or retained loan.
    pub fn submit_ip(&mut self,header:&[u8;ETH_HEADER],ip:&[u8])->Submit{self.submit_ip_inner(header,ip)}
    fn submit_ip_inner(&self,header:&[u8;ETH_HEADER],ip:&[u8])->Submit{
        if ip.len()>self.max_l3{return Submit::Rejected(FrameError::TooLong)}
        let typ=u16::from_be_bytes([header[12],header[13]]);
        if let Err(e)=check_ethertype(typ){return Submit::Rejected(e)}
        match ip_length(typ,ip){
            Ok(n) if n==ip.len()=>{},
            Ok(_)=>return Submit::Rejected(FrameError::BadIpLength),
            Err(e)=>return Submit::Rejected(e),
        }
        let vec=[Iovec{base:header.as_ptr().cast_mut().cast(),len:ETH_HEADER},
                 Iovec{base:ip.as_ptr().cast_mut().cast(),len:ip.len()}];
        let expected=ETH_HEADER+ip.len();
        // SAFETY: both borrowed slices and the stack iovec live through this
        // synchronous, one-frame writev; no pointers retained by the module.
        let n=unsafe{writev(self.fd.as_raw_fd(),vec.as_ptr(),2)};
        classify_submit(n,expected,if n<0{errno()}else{0})
    }
    /// Internal IPv4 split payload write: one complete Ethernet frame via
    /// three live iovecs. No assembly/copy, no offload, no retained borrow.
    fn submit_ipv4_parts_inner(&self,eth:&[u8;ETH_HEADER],header:&[u8],payload:&[u8])->Submit{
        if u16::from_be_bytes([eth[12],eth[13]])!=0x0800{return Submit::Rejected(FrameError::WrongIpVersion)}
        let n=match header.len().checked_add(payload.len()){Some(n)=>n,None=>return Submit::Rejected(FrameError::TooLong)};
        if n>self.max_l3{return Submit::Rejected(FrameError::TooLong)}
        if header.len()<20||header[0]>>4!=4{return Submit::Rejected(FrameError::WrongIpVersion)}
        let ihl=(header[0]&15) as usize*4;
        if ihl<20||ihl>header.len()||u16::from_be_bytes([header[2],header[3]]) as usize!=n{return Submit::Rejected(FrameError::BadIpLength)}
        let vec=[Iovec{base:eth.as_ptr().cast_mut().cast(),len:ETH_HEADER},
                 Iovec{base:header.as_ptr().cast_mut().cast(),len:header.len()},
                 Iovec{base:payload.as_ptr().cast_mut().cast(),len:payload.len()}];
        let expected=ETH_HEADER+n;
        // SAFETY: all three borrowed regions and stack iovec array live for
        // this synchronous syscall, no retention or use of concatenated copy.
        let copied=unsafe{writev(self.fd.as_raw_fd(),vec.as_ptr(),3)};
        classify_submit(copied,expected,if copied<0{errno()}else{0})
    }
    /// Bounded wait for an owning event loop. No infinite wait; this owner
    /// has no async loans or in-flight workers. One owner calls stop after its
    /// own current synchronous call and wakes independently of this module as
    /// needed. It is not a cross-thread cancellation primitive; the owning
    /// scheduler is responsible for selecting the bounded wait interval.
    /// timeout_ms permits a zero-time readiness probe.
    pub fn wait_ready(&mut self,want_read:bool,want_write:bool,timeout_ms:u16)->Ready{self.wait_inner(want_read,want_write,timeout_ms)}
    fn wait_inner(&self,want_read:bool,want_write:bool,timeout_ms:u16)->Ready{
        const IN:i16=1;const OUT:i16=4;const ERR:i16=8;const HUP:i16=16;const NVAL:i16=32;
        let mut p=PollFd{fd:self.fd.as_raw_fd(),events:(if want_read{IN}else{0})|(if want_write{OUT}else{0}),revents:0};
        // SAFETY: one initialized stack pollfd; target libc nfds_t.
        let n=unsafe{poll(&mut p,1,timeout_ms as c_int)};
        if n<0{return match errno(){EINTR=>Ready::Interrupted,e=>Ready::Failed(e)}}
        if n==0{return Ready::Timeout}
        Ready::Events{readable:p.revents&IN!=0,writable:p.revents&OUT!=0,
            error:p.revents&ERR!=0,hangup:p.revents&HUP!=0,invalid:p.revents&NVAL!=0}
    }
    /// Consumes the exclusive owner, closes its FD, and fences further I/O
    /// in safe Rust. The system link's lifecycle belongs to whoever created
    /// it; no promise that closing one duplicate tears down that link.
    pub fn stop(self){drop(self)}
}

/// Local read-only Linux/Bionic interface observation. A verified ifindex
/// here is an interface identity, never a physical socket/route or PMTU.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct LocalLinkObservation{ifindex:u32,mtu:u32}
impl LocalLinkObservation{
    pub fn ifindex(self)->u32{self.ifindex}
    pub fn mtu(self)->u32{self.mtu}
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum LinkObserveError{InvalidName,OpenSocket(i32),Ioctl(i32),Changed,InvalidIndex,InvalidMtu,WrongAuthority}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct TapLinkObservation{identity:u64,local:LocalLinkObservation,consumer_cap:usize}
impl TapLinkObservation{
    pub fn carrier_id(self)->u64{self.identity}
    pub fn local(self)->LocalLinkObservation{self.local}
    pub fn consumer_cap(self)->usize{self.consumer_cap}
    pub fn effective_local_mtu(self)->usize{self.consumer_cap.min(self.local.mtu as usize)}
}
fn query_local_name(socket:&std::net::UdpSocket,name:&[u8],cmd:IoctlRequest)->Result<c_int,LinkObserveError>{
    let mut req=IfReq([0;40]);req.0[..name.len()].copy_from_slice(name);
    // SAFETY: owned ordinary socket, initialized 64-bit Linux/Bionic
    // ifreq and read-only SIOCGIF* query. No network write or route change.
    if unsafe{ioctl(socket.as_raw_fd(),cmd,&mut req as *mut IfReq)}!=0{return Err(LinkObserveError::Ioctl(errno()))}
    Ok(c_int::from_ne_bytes(req.0[16..20].try_into().unwrap()))
}
/// Read-only observation on one actual named local interface. Caller must
/// separately establish that the selected upstream callback names this
/// interface; the returned MTU is never proof of an end-to-end route PMTU.
pub fn observe_local_link(name:&str,expected_ifindex:Option<u32>)->Result<LocalLinkObservation,LinkObserveError>{
    let name=name.as_bytes();
    if name.is_empty()||name.len()>=IFNAMSIZ||name.contains(&0){return Err(LinkObserveError::InvalidName)}
    // Ordinary unprivileged local socket only, scoped to loopback bind; no
    // connect or packet send. The ioctls perform interface readback.
    let socket=std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST,0))
        .map_err(|e|LinkObserveError::OpenSocket(e.raw_os_error().unwrap_or(5)))?;
    let before=query_local_name(&socket,name,SIOCGIFINDEX)?;
    if before<=0{return Err(LinkObserveError::InvalidIndex)}
    if expected_ifindex.is_some_and(|n|n!=before as u32){return Err(LinkObserveError::Changed)}
    let mtu=query_local_name(&socket,name,SIOCGIFMTU)?;
    let after=query_local_name(&socket,name,SIOCGIFINDEX)?;
    if before!=after{return Err(LinkObserveError::Changed)}
    if !(68..=65535).contains(&mtu){return Err(LinkObserveError::InvalidMtu)}
    Ok(LocalLinkObservation{ifindex:before as u32,mtu:mtu as u32})
}
impl OwnedVirtualTap{
    fn same_descriptor_mode(&self)->Result<(),LinkObserveError>{
        let mut req=IfReq([0;40]);
        // SAFETY: live owned TAP descriptor and initialized ABI ifreq.
        if unsafe{ioctl(self.fd.as_raw_fd(),TUNGETIFF,&mut req as *mut IfReq)}!=0{return Err(LinkObserveError::Ioctl(errno()))}
        if req.0[..IFNAMSIZ]!=self.name||u16::from_ne_bytes([req.0[16],req.0[17]])!=self.flags{return Err(LinkObserveError::Changed)}
        Ok(())
    }
    pub fn observe_link(&self)->Result<TapLinkObservation,LinkObserveError>{
        self.same_descriptor_mode()?;
        let local=observe_local_link(self.interface_name(),None)?;
        self.same_descriptor_mode()?;
        Ok(TapLinkObservation{identity:self.identity,local,consumer_cap:self.max_l3})
    }
}

/// One-time split of an already-authorized descriptor. Exactly one physical
/// OwnedFd remains inside a private Arc. No dup, exposed raw FD, cloneable
/// authority, per-packet lock or Arc clone. One RX authority and one TX
/// authority may perform concurrent syscalls on this same open description.
pub struct TapRx{shared:Arc<OwnedVirtualTap>}
pub struct TapTx{shared:Arc<OwnedVirtualTap>}
/// Narrow backing handle for a single finite cold ACK guard. No reader.
pub(crate) struct TapLateControl{shared:Arc<OwnedVirtualTap>}
impl OwnedVirtualTap{
    pub fn split(self)->(TapRx,TapTx){
        let shared=Arc::new(self);
        (TapRx{shared:Arc::clone(&shared)},TapTx{shared})
    }
}
impl TapRx{
    pub(crate) fn observe_same_link(&self,tx:&TapTx)->Result<TapLinkObservation,LinkObserveError>{
        if !Arc::ptr_eq(&self.shared,&tx.shared){return Err(LinkObserveError::WrongAuthority)}
        self.shared.observe_link()
    }
    // Crate-private only; virtual LAN exposes typed fixed control operations.
    pub(crate) fn control_frame(&mut self,frame:&[u8])->Submit{self.shared.submit_frame_inner(frame)}
    pub(crate) fn control_ip(&mut self,header:&[u8;ETH_HEADER],ip:&[u8])->Submit{self.shared.submit_ip_inner(header,ip)}
    pub fn rx_capacity(&self)->usize{self.shared.rx_capacity()}
    pub fn receive<'a>(&mut self,buffer:&'a mut [u8])->Receive<'a>{self.shared.receive_inner(buffer)}
    pub fn wait_read(&mut self,ms:u16)->Ready{self.shared.wait_inner(true,false,ms)}
    /// Both workers must finish and return their distinct authorities. A
    /// mismatched pair is returned unchanged; matching consumes both and
    /// closes the one FD. No I/O can be launched after this consuming call.
    pub fn stop_with(self,tx:TapTx)->Result<(),(Self,TapTx)>{
        // During product handoff a finite late-cold control authority may
        // also retain this FD. Its explicit revoke/fence/join must finish
        // before the last two rights can honestly report closed.
        if !Arc::ptr_eq(&self.shared,&tx.shared)||Arc::strong_count(&self.shared)!=2{return Err((self,tx))}
        drop(tx);drop(self);Ok(())
    }
}
impl TapLateControl{
    pub(crate) fn submit_ip(&mut self,header:&[u8;ETH_HEADER],ip:&[u8])->Submit{self.shared.submit_ip_inner(header,ip)}
}
impl TapTx{
    pub(crate) fn late_control(&self)->TapLateControl{TapLateControl{shared:Arc::clone(&self.shared)}}
    pub(crate) fn carrier_id(&self)->u64{self.shared.identity}
    pub(crate) fn observe_link(&self)->Result<TapLinkObservation,LinkObserveError>{self.shared.observe_link()}
    pub(crate) fn l3_budget(&self)->usize{self.shared.l3_budget()}
    pub(crate) fn submit_ipv4_parts(&mut self,eth:&[u8;ETH_HEADER],header:&[u8],payload:&[u8])->Submit{
        self.shared.submit_ipv4_parts_inner(eth,header,payload)
    }
    pub fn submit_frame(&mut self,frame:&[u8])->Submit{self.shared.submit_frame_inner(frame)}
    pub fn submit_ip(&mut self,header:&[u8;ETH_HEADER],ip:&[u8])->Submit{self.shared.submit_ip_inner(header,ip)}
    pub fn wait_write(&mut self,ms:u16)->Ready{self.shared.wait_inner(false,true,ms)}
}

#[cfg(test)]
mod tests{
    use super::*;
    fn eth(typ:u16,body:&[u8])->Vec<u8>{
        let mut v=vec![0;ETH_HEADER];v[12..14].copy_from_slice(&typ.to_be_bytes());v.extend_from_slice(body);v
    }
    #[test]
    fn mode_and_outcome_contract(){
        assert_eq!(check_mode(IFF_TAP|IFF_NO_PI),Ok(()));
        for bad in [IFF_TUN|IFF_NO_PI,IFF_TAP,IFF_TAP|IFF_NO_PI|IFF_VNET_HDR,IFF_TAP|IFF_NO_PI|IFF_MULTI_QUEUE]{
            assert_eq!(check_mode(bad),Err(AttachError::UnsupportedFrameMode(bad)));
        }
        assert_eq!(classify_submit(64,64,0),Submit::Accepted);
        assert_eq!(classify_submit(63,64,0),Submit::Uncertain{reported:63,expected:64});
        assert_eq!(classify_submit(0,64,0),Submit::Uncertain{reported:0,expected:64});
        assert_eq!(classify_submit(-1,64,EAGAIN),Submit::WouldBlock);
        assert_eq!(classify_submit(-1,64,EINTR),Submit::Interrupted);
        assert_eq!(classify_submit(-1,64,5),Submit::Failed(5));
    }
    #[test]
    fn ethernet_and_ip_boundaries(){
        let mut ip=[0u8;60];ip[0]=0x45;ip[2..4].copy_from_slice(&28u16.to_be_bytes());
        let f=eth(0x0800,&ip[..28]);
        let frame=EthernetFrame::parse(&f,1500).unwrap();
        assert_eq!(frame.ip_packet().unwrap(),Some(&ip[..28]));
        let f=eth(0x0800,&ip[..46]);
        assert_eq!(EthernetFrame::parse(&f,1500).unwrap().ip_packet().unwrap(),Some(&ip[..28]));
        let f=eth(0x0800,&ip[..47]);
        assert_eq!(EthernetFrame::parse(&f,1500).unwrap().ip_packet(),Err(FrameError::UnexpectedEthernetPadding));
        let f=eth(0x0800,&ip[..24]);
        assert_eq!(EthernetFrame::parse(&f,1500).unwrap().ip_packet(),Err(FrameError::BadIpLength));
        let f=eth(0x86dd,&[0u8;40]);
        assert_eq!(EthernetFrame::parse(&f,1500).unwrap().ip_packet(),Err(FrameError::WrongIpVersion));
        let mut v6=[0u8;48];v6[0]=0x60;v6[4..6].copy_from_slice(&8u16.to_be_bytes());v6[6]=17;
        let f=eth(0x86dd,&v6);
        assert_eq!(EthernetFrame::parse(&f,1500).unwrap().ip_packet().unwrap(),Some(&v6[..]));
        let f=eth(0x0806,&[0u8;28]);
        assert_eq!(EthernetFrame::parse(&f,1500).unwrap().ip_packet().unwrap(),None);
        assert_eq!(EthernetFrame::parse(&eth(0x8100,&[0;40]),1500),Err(FrameError::TaggedEthernetUnsupported));
        assert_eq!(EthernetFrame::parse(&eth(1499,&[0;40]),1500),Err(FrameError::NotEthernetII));
        assert_eq!(EthernetFrame::parse(&eth(0x0800,&[0;101]),100),Err(FrameError::TooLong));
        assert_eq!(EthernetFrame::parse(&[0;13],1500),Err(FrameError::TooShort));
    }
    #[test]
    fn reject_real_non_tap_fd(){
        let file=std::fs::File::open("/dev/null").unwrap();
        assert!(matches!(OwnedVirtualTap::attach(file.into(),"no-such",1500),Err(AttachError::GetInterface(_))));
    }
}
