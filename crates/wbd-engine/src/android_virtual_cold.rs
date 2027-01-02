//! Experimental original-Go virtual IPv4 cold ownership in the SAME engine
//! DSO as v4_embedded_go. No public raw Rust pointer, parallel TAP reader,
//! alternate TLS authority, fake raw metadata, or hot-path registry access.
use std::{collections::HashMap,os::fd::{FromRawFd,OwnedFd},
    sync::{Arc,Condvar,Mutex,OnceLock,atomic::{AtomicBool,AtomicU64,Ordering}}};
use wbd_platform::linux_virtual_tap::{OwnedVirtualTap,TapLinkObservation,Ready};
use wbd_platform::virtual_lan::{VirtualLan,ColdRx,SteadyRx,TxAuthority,VirtualCarrierBinding,
    AuthorityReceive,LanSubmit,Lease,LateAckTemplate,LateAckAuthority,LateAckError};

const OK:i32=0;
const PACKET:i32=1;
const WOULD_BLOCK:i32=2; // exact no-submit only
const TRANSFERRED:i32=3; // no outer FD close claimed by registry
const INVALID:i32=-1;
const UNKNOWN:i32=-2;
const STAGE:i32=-3;
const IO:i32=-4;
const UNCERTAIN:i32=-5; // never replay automatically
const CANCELLED:i32=-6;

#[repr(C)]
#[derive(Debug,Clone,Copy,Default)]
pub struct VirtualColdInfoV1{
    pub version:u32,pub size:u32,
    pub guest:[u8;4],pub gateway:[u8;4],pub mask:[u8;4],pub server:[u8;4],
    pub lease_seconds:u32,pub host_ifindex:u32,pub host_mtu:u32,pub consumer_cap:u32,
    pub carrier_id:u64,
}
impl VirtualColdInfoV1{
    fn new(tap:TapLinkObservation,l:Lease)->Self{
        Self{version:1,size:std::mem::size_of::<Self>() as u32,
          guest:l.address,gateway:l.gateway,mask:l.mask,server:l.server,lease_seconds:l.seconds,
          host_ifindex:tap.local().ifindex(),host_mtu:tap.local().mtu(),
          consumer_cap:tap.consumer_cap() as u32,carrier_id:tap.carrier_id()}
    }
}

struct Cold{rx:ColdRx,tx:TxAuthority,buf:Vec<u8>,tap:TapLinkObservation,quiesced:bool}
enum Phase{
    Registered{tap:OwnedVirtualTap,observation:TapLinkObservation},
    Establishing,
    Cold(Cold),
    FailedSteady(SteadyRx,TxAuthority),
    Bound(VirtualCarrierBinding),
    FailedBound(VirtualCarrierBinding),
    Transferred{entry:u64,late:Option<LateAckAuthority>},
    Closed,
}
struct Slot{phase:Mutex<Phase>,changed:Condvar,cancel:AtomicBool}
static NEXT:AtomicU64=AtomicU64::new(1);
static REG:OnceLock<Mutex<HashMap<u64,Arc<Slot>>>>=OnceLock::new();
fn table()->&'static Mutex<HashMap<u64,Arc<Slot>>>{REG.get_or_init(||Mutex::new(HashMap::new()))}
fn lookup(h:u64)->Result<Arc<Slot>,i32>{table().lock().map_err(|_|STAGE)?.get(&h).cloned().ok_or(UNKNOWN)}
fn insert(tap:OwnedVirtualTap,observation:TapLinkObservation)->Result<u64,i32>{
    let h=NEXT.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|n|n.checked_add(1)).map_err(|_|STAGE)?;
    let slot=Arc::new(Slot{phase:Mutex::new(Phase::Registered{tap,observation}),changed:Condvar::new(),cancel:AtomicBool::new(false)});
    table().lock().map_err(|_|STAGE)?.insert(h,slot);Ok(h)
}
fn remove(h:u64,s:&Arc<Slot>){
    if let Ok(mut m)=table().lock(){if m.get(&h).is_some_and(|p|Arc::ptr_eq(p,s)){m.remove(&h);}}
}
fn submitted(r:LanSubmit)->i32{match r{
    LanSubmit::Copied=>OK,LanSubmit::WouldBlock=>WOULD_BLOCK,
    LanSubmit::Interrupted|LanSubmit::Failed(_)|LanSubmit::Uncertain{..}=>UNCERTAIN,
    _=>INVALID,
}}
fn ready(r:Ready,read:bool)->i32{match r{
    Ready::Events{readable,writable,error:false,hangup:false,invalid:false}=>if if read{readable}else{writable}{PACKET}else{OK},
    Ready::Timeout|Ready::Interrupted=>OK,_=>IO,
}}
/// C caller transfers an already authorised owned fd on every call for
/// fd>=3. No dup/open of a new TAP. register does not start any DHCP read.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_android_virtual_cold_register_fd_v1(
    fd:i32,name:*const u8,n:usize,max_l3:u32,out:*mut u64)->i32{
    if fd<3{return INVALID}
    // Caller guarantees a valid, exclusively transferred fd.
    let fd=unsafe{OwnedFd::from_raw_fd(fd)};
    if name.is_null()||out.is_null()||n==0||n>15||!(576..=1500).contains(&max_l3){return INVALID}
    unsafe{out.write(0)}
    let Ok(name)=std::str::from_utf8(unsafe{std::slice::from_raw_parts(name,n)})else{return INVALID};
    let Ok(tap)=OwnedVirtualTap::attach(fd,name,max_l3 as usize)else{return IO};
    let Ok(obs)=tap.observe_link()else{return IO};
    match insert(tap,obs){Ok(h)=>{unsafe{out.write(h)};OK},Err(e)=>e}
}

/// Performs ordinary DORA/ARP once, outside the table/slot lock.
/// Registry's cancel flag is checked by the platform setup before/after
/// its existing finite poll (once merged); no FD race/duplicate reader.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_android_virtual_cold_establish_v1(
    h:u64,mac:*const u8,xid:*const u8,info:*mut VirtualColdInfoV1,info_size:usize)->i32{
    if mac.is_null()||xid.is_null()||info.is_null()||info_size!=std::mem::size_of::<VirtualColdInfoV1>(){return INVALID}
    let mac:[u8;6]=unsafe{std::slice::from_raw_parts(mac,6)}.try_into().unwrap();
    let xid:[u8;4]=unsafe{std::slice::from_raw_parts(xid,4)}.try_into().unwrap();
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let (tap,obs)={
        let Ok(mut p)=slot.phase.lock()else{return STAGE};
        if slot.cancel.load(Ordering::Acquire){return CANCELLED}
        let old=std::mem::replace(&mut *p,Phase::Establishing);
        match old{Phase::Registered{tap,observation}=>(tap,observation),_=>{*p=old;return STAGE}}
    };
    // Real H3441 cancellation checks at the existing finite setup poll.
    let result=VirtualLan::establish_with_cancel(tap,mac,xid,&slot.cancel);
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    let code=match result{
        Ok(lan)=>{
            if slot.cancel.load(Ordering::Acquire){lan.stop();*p=Phase::Closed;CANCELLED}
            else{
                let data=VirtualColdInfoV1::new(obs,lan.lease());
                let (rx,tx)=lan.split();let cap=rx.rx_capacity();
                *p=Phase::Cold(Cold{rx,tx,buf:vec![0;cap],tap:obs,quiesced:false});
                unsafe{info.write(data)};OK
            }
        }
        Err(_)=>{*p=Phase::Closed;if slot.cancel.load(Ordering::Acquire){CANCELLED}else{IO}}
    };
    slot.changed.notify_all();code
}

#[no_mangle]
pub extern "C" fn wbd_m0_android_virtual_cold_poll_read_v1(h:u64,ms:u16)->i32{
    if ms>20{return INVALID}
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Cold(c)=&mut *p else{return STAGE};
    if c.quiesced{return STAGE}
    ready(c.rx.wait_read(ms),true)
}
/// A single authorized receive attempt. No background prefetch or second
/// reader. Reject insufficient output before consuming any frame; ordinary
/// gateway ARP control uses the same sole TX authority.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_android_virtual_cold_read_v1(
    h:u64,out:*mut u8,cap:usize,n:*mut usize)->i32{
    if out.is_null()||n.is_null(){return INVALID}
    unsafe{n.write(0)}
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Cold(c)=&mut *p else{return STAGE};
    if c.quiesced{return STAGE}
    if cap<c.tap.consumer_cap(){return INVALID}
    match c.rx.receive(&mut c.buf){
        AuthorityReceive::Datagram(ip)=>{
            if ip.len()>cap{return IO}
            unsafe{std::ptr::copy_nonoverlapping(ip.as_ptr(),out,ip.len());n.write(ip.len())};PACKET
        }
        AuthorityReceive::ArpControl(a)=>submitted(c.tx.send_arp_control(a)),
        AuthorityReceive::Filtered|AuthorityReceive::Malformed|AuthorityReceive::WouldBlock|AuthorityReceive::Interrupted=>OK,
        _=>IO,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_android_virtual_cold_submit_ipv4_v1(h:u64,ip:*const u8,n:usize)->i32{
    if ip.is_null()||n<20||n>1500{return INVALID}
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Cold(c)=&mut *p else{return STAGE};
    // After actual RX quiesce, the existing cold TX is retained for the
    // original authenticated Detach's two immediate full-window ACKs.
    submitted(c.tx.send_ipv4(unsafe{std::slice::from_raw_parts(ip,n)}))
}
#[no_mangle]
pub extern "C" fn wbd_m0_android_virtual_cold_wait_write_v1(h:u64,ms:u16)->i32{
    if ms>20{return INVALID}
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Cold(c)=&mut *p else{return STAGE};
    ready(c.tx.wait_write(ms),false)
}

/// Called only after Go's sole reader ceased issuing reads and joined its
/// finite poll/receive. Registry lock rejects all subsequent cold reads.
/// Ownership not moved yet: original immediate detached ACK can still TX.
#[no_mangle]
pub extern "C" fn wbd_m0_android_virtual_cold_quiesce_rx_v1(h:u64)->i32{
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Cold(c)=&mut *p else{return STAGE};c.quiesced=true;OK
}

/// Prepare a binding internally only, after original Go quiesce/Detach.
/// Any readback error keeps the same rights solely for ordered Stop; no
/// fake fallback into a raw endpoint or resurrection of cold RX.
fn make_binding(p:&mut Phase)->Result<(),i32>{
    let old=std::mem::replace(p,Phase::Closed);
    match old{
        Phase::Cold(c) if c.quiesced=>{
            let initial=c.tap;
            match c.rx.into_steady().bind_virtual(c.tx,None){
                Ok(binding)=>{
                    let current=binding.proof().tap();
                    if current!=initial{*p=Phase::FailedBound(binding);return Err(IO)}
                    *p=Phase::Bound(binding);Ok(())
                }
                Err((rx,tx,_))=>{*p=Phase::FailedSteady(rx,tx);Err(IO)}
            }
        }
        Phase::Bound(b)=>{*p=Phase::Bound(b);Ok(())}
        other=>{*p=other;Err(STAGE)}
    }
}

/// C scope is the real Go Detach's immutable tuple/sequence fields.
/// The private engine Entry independently checks these before any finite
/// authority can be minted. No synthetic/test auth source.
#[repr(C)]
#[derive(Debug,Clone,Copy)]
pub struct VirtualLateScopeV1{
    pub src:[u8;4],pub dst:[u8;4],pub src_port:u16,pub dst_port:u16,pub seq32:u32,pub ack32:u32
}
impl From<VirtualLateScopeV1> for LateAckTemplate{
    fn from(v:VirtualLateScopeV1)->Self{Self{src:v.src,dst:v.dst,src_port:v.src_port,dst_port:v.dst_port,seq32:v.seq32,ack32:v.ack32}}
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_android_virtual_cold_consume_entry_v1(
    h:u64,entry:u64,scope:*const VirtualLateScopeV1,size:usize)->i32{
    if scope.is_null()||size!=std::mem::size_of::<VirtualLateScopeV1>(){return INVALID}
    let template=LateAckTemplate::from(unsafe{scope.read()});
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    if let Err(e)=crate::v4_embedded_go::validate_virtual_late_scope(entry,template){return e}
    if let Err(e)=make_binding(&mut *p){return e}
    let old=std::mem::replace(&mut *p,Phase::Closed);
    let Phase::Bound(mut binding)=old else{*p=old;return STAGE};
    let late=match binding.create_late_guard(template){Ok(a)=>a,Err(_)=>{*p=Phase::FailedBound(binding);return STAGE}};
    match crate::v4_embedded_go::attach_virtual_normal_binding(entry,binding){
        Ok(())=>{*p=Phase::Transferred{entry,late:Some(late)};OK}
        Err((e,b))=>{late.revoke();*p=Phase::FailedBound(b);e}
    }
}
/// Start only the same actual protected Entry that consumed this exact
/// binding. The private original loop validates authenticated inner /32,
/// shared TUN, generation and issued typed late capability before workers.
#[no_mangle]
pub extern "C" fn wbd_m0_android_virtual_cold_start_entry_v1(h:u64,entry:u64)->i32{
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Transferred{entry:owned,late:Some(_)}=&*p else{return STAGE};
    if *owned!=entry{return INVALID}
    crate::v4_embedded_go::start_virtual_normal_loop(entry)
}
/// Only the original six post-Detach window-zero pure ACK invocations may
/// submit, with actual original complete per-call IPv4 bytes/checksum/IPID.
/// No new DATA TX, raw descriptor, or reader remains in this table.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_android_virtual_cold_late_ack_v1(h:u64,packet:*const u8,n:usize)->i32{
    if packet.is_null()||n!=40{return INVALID}
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    if slot.cancel.load(Ordering::Acquire){return CANCELLED}
    let Phase::Transferred{late:Some(cap),..}=&mut *p else{return STAGE};
    match cap.submit(unsafe{std::slice::from_raw_parts(packet,n)}){
        Ok(40)=>OK,
        Ok(_)=>UNCERTAIN,
        Err(LateAckError::Submit(e))=>submitted(e),
        Err(LateAckError::Exhausted)=>STAGE,
        Err(_)=>INVALID,
    }
}
/// Go first cancels and joins its original finite guard timer. The mutex
/// fences any in-flight synchronous late write and rejects stale calls
/// after return. DATA FD belongs only to the protected M4 owner.
#[no_mangle]
pub extern "C" fn wbd_m0_android_virtual_cold_revoke_late_v1(h:u64)->i32{
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    let Phase::Transferred{late,..}=&mut *p else{return STAGE};
    if let Some(cap)=late.take(){cap.revoke()}
    OK
}

/// Stop/release registry authority; if actual M4 has consumed the binding,
/// only that original protected owner can stop its DATA FD. Before
/// transfer close only our same owned descriptor. Failed closure restores
/// the exact rights, never reports a false STOP.
#[no_mangle]
pub extern "C" fn wbd_m0_android_virtual_cold_stop_v1(h:u64)->i32{
    let slot=match lookup(h){Ok(s)=>s,Err(e)=>return e};
    slot.cancel.store(true,Ordering::Release);
    let Ok(mut p)=slot.phase.lock()else{return STAGE};
    while matches!(*p,Phase::Establishing){
        p=match slot.changed.wait(p){Ok(p)=>p,Err(_)=>return STAGE};
    }
    let old=std::mem::replace(&mut *p,Phase::Closed);
    let code=match old{
        Phase::Registered{tap,..}=>{tap.stop();OK}
        Phase::Cold(c)=>{
            let Cold{rx,tx,buf,tap,quiesced}=c;
            match rx.stop_with(tx){Ok(())=>OK,Err((rx,tx))=>{*p=Phase::Cold(Cold{rx,tx,buf,tap,quiesced});STAGE}}
        }
        Phase::FailedSteady(rx,tx)=>match rx.stop_with(tx){Ok(())=>OK,Err((rx,tx))=>{*p=Phase::FailedSteady(rx,tx);STAGE}},
        Phase::Bound(b)|Phase::FailedBound(b)=>match b.stop(){Ok(())=>OK,Err(b)=>{*p=Phase::FailedBound(b);STAGE}},
        Phase::Transferred{late,..}=>{if let Some(cap)=late{cap.revoke()}TRANSFERRED},
        Phase::Closed=>OK,
        Phase::Establishing=>unreachable!(),
    };
    if code==OK||code==TRANSFERRED{drop(p);remove(h,&slot)}
    code
}

#[cfg(test)]
#[path="android_virtual_cold_tests.rs"]
mod tests;
