//! Lab-only single Middle TCP300 bidirectional flow witness. No payload retention,
 //! admission change, timer, retry, worker, or runtime-default logging.
use std::sync::{OnceLock,atomic::{AtomicU64,Ordering}};
const PORT:u16=5402;
const VALID:u64=1<<32;
static TX:AtomicU64=AtomicU64::new(0);
static RX:AtomicU64=AtomicU64::new(0);
// One advancing ACK selected by the existing watched head; no payload retained.
static ACK:AtomicU64=AtomicU64::new(0);
#[inline]
pub(crate) fn enabled()->bool{
    if !cfg!(feature="m0_v4_probe"){return false}
    static ON:OnceLock<bool>=OnceLock::new();
    *ON.get_or_init(||std::env::var_os("WBD_M0_INNER_STALL_TRACE").as_deref()==Some(std::ffi::OsStr::new("1")))
}
pub(crate) fn wall()->u128{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()}
fn get(v:&AtomicU64)->Option<u32>{let n=v.load(Ordering::Relaxed);(n&VALID!=0).then_some(n as u32)}
fn put(v:&AtomicU64,n:u32){v.store(VALID|u64::from(n),Ordering::Relaxed)}
fn after(a:u32,b:u32)->bool{(a.wrapping_sub(b) as i32)>0}
fn covers(seq:u32,len:usize,head:u32)->bool{(head.wrapping_sub(seq) as usize)<len}
fn port(src:u16,dst:u16)->bool{src==PORT||dst==PORT}
pub(crate) fn tx_rto(src:u16,dst:u16,seq:u32,len:u32,retries:u32){
    if !enabled()||!port(src,dst){return}
    put(&TX,seq);
    eprintln!("WBD_H2872_HEAD stage=rto head={} len={} retries={} wall_ns={}",seq,len,retries,wall());
}
pub(crate) fn tx_data(src:u16,dst:u16,seq:u32)->bool{enabled()&&port(src,dst)&&get(&TX)==Some(seq)}
pub(crate) fn tx_ack(src:u16,dst:u16,ack:u32)->Option<u32>{if !enabled()||!port(src,dst){return None}get(&TX).filter(|&h|!after(h,ack))}
pub(crate) fn tx_progress(head:u32,una:u32){if enabled()&&after(una,head){TX.store(0,Ordering::Relaxed)}}
pub(crate) fn rx_watch(src:u16,dst:u16,nxt:u32,ooo:bool){
    if !enabled()||!port(src,dst){return}
    if ooo{put(&RX,nxt);eprintln!("WBD_H2872_HEAD stage=watch head={} wall_ns={}",nxt,wall());}
    else{RX.store(0,Ordering::Relaxed)}
}
pub(crate) fn rx_data(src:u16,dst:u16,seq:u32,len:usize)->Option<u32>{
    if !enabled()||!port(src,dst){return None}get(&RX).filter(|&h|covers(seq,len,h))
}
pub(crate) fn rx_ack(src:u16,dst:u16,ack:u32)->Option<u32>{
    if !enabled()||!port(src,dst){return None}get(&RX).filter(|&h|!after(h,ack))
}
pub(crate) fn rx_progress(head:u32,ack:u32){
    if enabled()&&after(ack,head){
        ACK.store((u64::from(head)<<32)|u64::from(ack),Ordering::Relaxed);
        RX.store(0,Ordering::Relaxed)
    }
}
// Only the selected advancing pure ACK is eligible for a diagnostic M4
// receipt. Existing DATA admission/accounting must not receive this ACK.
pub(crate) fn ack_m4_head(ip:&[u8])->Option<u32>{
    if !enabled(){return None}
    let watched=ACK.load(Ordering::Relaxed);
    if watched==0||ip.len()<40||ip[0]!=0x45||ip[9]!=6||ip[33]!=0x10||
        20+usize::from(ip[32]>>4)*4!=ip.len(){return None}
    let src=u16::from_be_bytes(ip[20..22].try_into().ok()?);
    let dst=u16::from_be_bytes(ip[22..24].try_into().ok()?);
    let ack=u32::from_be_bytes(ip[28..32].try_into().ok()?);
    (port(src,dst)&&ack==watched as u32).then_some((watched>>32) as u32)
}
#[derive(Clone,Copy)]
pub(crate) struct Witness{head:u32,seq:u32,ack:u32,len:usize}
pub(crate) fn ingress(ip:&[u8])->Option<Witness>{
    if !enabled()||ip.len()<40||ip[0]!=0x45||ip[9]!=6{return None}
    let src=u16::from_be_bytes(ip[20..22].try_into().ok()?);let dst=u16::from_be_bytes(ip[22..24].try_into().ok()?);
    let seq=u32::from_be_bytes(ip[24..28].try_into().ok()?);let ack=u32::from_be_bytes(ip[28..32].try_into().ok()?);
    let len=ip.len().checked_sub(20+usize::from(ip[32]>>4)*4)?;
    let head=if len>0{rx_data(src,dst,seq,len)?}else{tx_ack(src,dst,ack)?};
    Some(Witness{head,seq,ack,len})
}
impl Witness{
    pub(crate) fn record(self,admitted:bool){
        eprintln!("WBD_H2872_HEAD stage=auth_ingress head={} seq={} ack={} len={} admitted={} wall_ns={}",self.head,self.seq,self.ack,self.len,admitted,wall());
    }
}
#[cfg(test)]
#[test]
fn head_witness_wrapping_coverage(){
    assert!(covers(u32::MAX,2,0));assert!(!covers(1,1,0));assert!(after(0,u32::MAX));assert!(!after(u32::MAX,0));
}
