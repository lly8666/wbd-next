//! H3310 Native WinDivert L3 carrier. A cold Go handshake lends two separate
//! native owners to the original RX/TX workers. The cold endpoint must keep
//! both alive until Stop/join. No WinDivert calls from Go during that loan.
use std::{ffi::{c_char,c_void,CString},net::IpAddr,ptr::NonNull,slice};
use crate::TxError;
use crate::windows_native_io::{wait_ready,WaitResult};

const RX_BATCH:usize=32;
const TX_BATCH:usize=16;
const CHUNK:usize=4096;
const MAX_PORTS:usize=16;

#[repr(C)]
#[derive(Clone,Copy)]
struct Frame{data:*const u8,len:usize}
extern "C"{
    fn wbd_divert_open(index:u32,family:i32,local:*const u8,peer:*const u8,peer_port:u16,
        ports:*const u16,count:usize,filter:*const c_char,handles:*mut *mut c_void)->i32;
    fn wbd_divert_rx_change_port(raw:*mut c_void,port:u16,add:i32)->i32;
    fn wbd_divert_rx_borrow(raw:*mut c_void,out:*mut Frame,max:usize)->i32;
    fn wbd_divert_rx_release(raw:*mut c_void)->i32;
    fn wbd_divert_rx_events(raw:*mut c_void,out:*mut usize,cap:usize)->i32;
    fn wbd_divert_rx_cold_read(raw:*mut c_void,dst:*mut u8,cap:usize)->i32;
    fn wbd_divert_tx_credit(raw:*mut c_void,wanted:usize)->i32;
    fn wbd_divert_tx_reserve(raw:*mut c_void,count:usize,frames:*mut *mut u8)->i32;
    fn wbd_divert_tx_submit(raw:*mut c_void,lengths:*const usize,count:usize)->i32;
    fn wbd_divert_tx_prepare(raw:*mut c_void,lengths:*const usize,count:usize,frames:*mut *mut u8)->i32;
    fn wbd_divert_tx_submit_packed(raw:*mut c_void,lengths:*const usize,count:usize)->i32;
    fn wbd_divert_tx_send_one(raw:*mut c_void,bytes:*const u8,len:usize)->i32;
    fn wbd_divert_tx_failed(raw:*mut c_void)->i32;
    fn wbd_divert_tx_cold_write(raw:*mut c_void,bytes:*const u8,len:usize)->i32;
    fn wbd_divert_rx_close(raw:*mut c_void);
    fn wbd_divert_tx_close(raw:*mut c_void);
}
fn scope_bytes(index:u32,local:IpAddr,peer:IpAddr,peer_port:u16,ports:&[u16])
    ->Result<(i32,[u8;16],[u8;16]),TxError>
{
    if index==0||peer_port==0||ports.is_empty()||ports.len()>MAX_PORTS||
        ports.iter().enumerate().any(|(i,p)|*p==0||ports[..i].contains(p))||
        local.is_unspecified()||peer.is_unspecified()||local==peer||
        local.is_loopback()||peer.is_loopback()||local.is_multicast()||peer.is_multicast()
    {return Err(TxError::IoFailed)}
    let mut a=[0u8;16];let mut b=[0u8;16];
    let family=match (local,peer){
        (IpAddr::V4(x),IpAddr::V4(y))=>{a[..4].copy_from_slice(&x.octets());b[..4].copy_from_slice(&y.octets());4},
        (IpAddr::V6(x),IpAddr::V6(y))=>{
            if x.to_ipv4_mapped().is_some()||y.to_ipv4_mapped().is_some(){return Err(TxError::IoFailed)}
            a=x.octets();b=y.octets();6
        },
        _=>return Err(TxError::IoFailed),
    };
    Ok((family,a,b))
}
// Keep the original expanded IPv6 spelling as well as the same single-lane
// filter. For Game, OR only the immutable destination-port membership;
// the peer, source port, family, inbound and interface clauses still apply
// to every lane. Built only in cold open and directly unit tested.
fn filter_addr(ip:IpAddr)->String{
    match ip{
        IpAddr::V4(v)=>v.to_string(),
        IpAddr::V6(v)=>{let [a,b,c,d,e,f,g,h]=v.segments();format!("{a:x}:{b:x}:{c:x}:{d:x}:{e:x}:{f:x}:{g:x}:{h:x}")},
    }
}
fn exact_filter(index:u32,local:IpAddr,peer:IpAddr,peer_port:u16,ports:&[u16])->String{
    let ip=if local.is_ipv4(){"ip"}else{"ipv6"};
    let mut filter=format!("inbound and !loopback and ifIdx == {index} and {ip} and tcp and {ip}.SrcAddr == {} and {ip}.DstAddr == {} and tcp.SrcPort == {peer_port} and ",filter_addr(peer),filter_addr(local));
    if ports.len()>1{filter.push('(');}
    for (i,port) in ports.iter().enumerate(){
        if i!=0{filter.push_str(" or ");}
        filter.push_str(&format!("tcp.DstPort == {port}"));
    }
    if ports.len()>1{filter.push(')');}
    filter
}
pub fn cold_open(index:u32,local:IpAddr,peer:IpAddr,peer_port:u16,ports:&[u16])->Result<(usize,usize),TxError>{
    let (family,a,b)=scope_bytes(index,local,peer,peer_port,ports)?;
    let filter=CString::new(exact_filter(index,local,peer,peer_port,ports)).map_err(|_|TxError::IoFailed)?;
    let mut handles=[std::ptr::null_mut();2];
    if unsafe{wbd_divert_open(index,family,a.as_ptr(),b.as_ptr(),peer_port,ports.as_ptr(),ports.len(),filter.as_ptr(),handles.as_mut_ptr())}==0{
        return Err(TxError::IoFailed)
    }
    Ok((handles[0] as usize,handles[1] as usize))
}
/// Unsupported for immutable shared WinDivert port membership. Keep the
/// cold ABI, but callers must retire and reopen the whole generation.
pub unsafe fn cold_change_port(raw:usize,port:u16,add:bool)->Result<(),TxError>{
    if unsafe{wbd_divert_rx_change_port(raw as *mut c_void,port,add as i32)}==0{Err(TxError::IoFailed)}else{Ok(())}
}
/// Cold read, before workers obtain the loan; 0 means bounded idle.
pub unsafe fn cold_read(raw:usize,dst:*mut u8,cap:usize)->i32{
    unsafe{wbd_divert_rx_cold_read(raw as *mut c_void,dst,cap)}
}
/// Cold write, before workers obtain the loan; 1 means complete kernel copy.
pub unsafe fn cold_write(raw:usize,bytes:*const u8,len:usize)->i32{
    unsafe{wbd_divert_tx_cold_write(raw as *mut c_void,bytes,len)}
}
/// Exclusively owned cold endpoint only, after both workers join.
pub unsafe fn close_after_join(rx:usize,tx:usize){
    unsafe{wbd_divert_rx_close(rx as *mut c_void);wbd_divert_tx_close(tx as *mut c_void)}
}

pub struct DivertRx{owner:NonNull<c_void>,failed:bool}
unsafe impl Send for DivertRx{}
impl DivertRx{
    /// Cold endpoint retains the native allocation through worker join.
    pub unsafe fn from_cold(raw:usize)->Result<Self,TxError>{
        Ok(Self{owner:NonNull::new(raw as *mut c_void).ok_or(TxError::IoFailed)?,failed:false})
    }
    pub fn try_ready(&mut self)->Result<Option<DivertRxBatch<'_>>,TxError>{
        if self.failed{return Err(TxError::IoFailed)}
        let mut frames=[Frame{data:std::ptr::null(),len:0};RX_BATCH];
        let count=unsafe{wbd_divert_rx_borrow(self.owner.as_ptr(),frames.as_mut_ptr(),RX_BATCH)};
        if count<0{self.failed=true;return Err(TxError::IoFailed)}
        if count==0{return Ok(None)}
        Ok(Some(DivertRxBatch{owner:self,frames,count:count as usize}))
    }
    pub fn arm_events(&mut self,out:&mut[usize])->Result<usize,TxError>{
        if self.failed{return Err(TxError::IoFailed)}
        let count=unsafe{wbd_divert_rx_events(self.owner.as_ptr(),out.as_mut_ptr(),out.len())};
        if count<=0{self.failed=true;Err(TxError::IoFailed)}else{Ok(count as usize)}
    }
    /// Manual-reset event remains signaled until its batch is consumed and
    /// the same native OVERLAPPED operation is re-armed. No index bookkeeping.
    pub fn note_event(&mut self,_index:usize){}
    pub fn next_turn(&mut self,stop:usize,early:usize,wait_ms:u32)->Result<DivertRxTurn<'_>,TxError>{
        if self.failed{return Err(TxError::IoFailed)}
        let mut frames=[Frame{data:std::ptr::null(),len:0};RX_BATCH];
        let mut count=unsafe{wbd_divert_rx_borrow(self.owner.as_ptr(),frames.as_mut_ptr(),RX_BATCH)};
        if count<0{self.failed=true;return Err(TxError::IoFailed)}
        if count==0{
            let mut handles=[stop,0,early];
            if self.arm_events(&mut handles[1..2])?!=1{return Err(TxError::IoFailed)}
            match wait_ready(&handles,wait_ms){
                Ok(WaitResult::Ready(0))=>return Ok(DivertRxTurn::Stop),
                Ok(WaitResult::Timeout)=>return Ok(DivertRxTurn::Idle),
                Ok(WaitResult::Ready(_))=>{},
                Err(_)=>return Err(TxError::IoFailed),
            }
            count=unsafe{wbd_divert_rx_borrow(self.owner.as_ptr(),frames.as_mut_ptr(),RX_BATCH)};
        }
        if count<0{self.failed=true;return Err(TxError::IoFailed)}
        if count==0{return Ok(DivertRxTurn::Idle)}
        Ok(DivertRxTurn::Ready(DivertRxBatch{owner:self,frames,count:count as usize}))
    }
}
pub enum DivertRxTurn<'a>{Ready(DivertRxBatch<'a>),Stop,Idle}
/// Native packed receive bytes stay in the completed shared buffer until
/// this exclusive loan drops. Frames are raw IPv4/IPv6 slices, never Ethernet.
pub struct DivertRxBatch<'a>{owner:&'a mut DivertRx,frames:[Frame;RX_BATCH],count:usize}
impl DivertRxBatch<'_>{
    pub fn len(&self)->usize{self.count}
    pub fn is_empty(&self)->bool{self.count==0}
    #[inline] pub fn frame(&self,i:usize)->&[u8]{
        let f=self.frames[..self.count][i];
        unsafe{slice::from_raw_parts(f.data,f.len)}
    }
}
impl Drop for DivertRxBatch<'_>{
    fn drop(&mut self){
        if unsafe{wbd_divert_rx_release(self.owner.owner.as_ptr())}==0{self.owner.failed=true;}
    }
}
/// Unlike XDP, WinDivert SendEx supplies no reliable per-packet successful
/// prefix on failure. An attempted non-complete send poisons the generation.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum DivertSendOutcome{CopiedAll(usize),UncertainAll(usize),NotAttempted}
fn send_outcome(rc:i32,count:usize)->DivertSendOutcome{
    match rc{
        1=>DivertSendOutcome::CopiedAll(count),
        0=>DivertSendOutcome::NotAttempted,
        _=>DivertSendOutcome::UncertainAll(count),
    }
}
pub struct DivertTx{owner:NonNull<c_void>,failed:bool}
unsafe impl Send for DivertTx{}
impl DivertTx{
    /// Cold endpoint retains ownership; one TX worker may exclusively borrow.
    pub unsafe fn from_cold(raw:usize)->Result<Self,TxError>{
        Ok(Self{owner:NonNull::new(raw as *mut c_void).ok_or(TxError::IoFailed)?,failed:false})
    }
    pub fn failed(&self)->bool{
        self.failed||unsafe{wbd_divert_tx_failed(self.owner.as_ptr())}!=0
    }
    /// Local empty staging seats, NOT network capacity or remote receipt.
    pub fn credit(&mut self,wanted:usize)->Result<usize,TxError>{
        if self.failed{return Err(TxError::IoFailed)}
        let n=unsafe{wbd_divert_tx_credit(self.owner.as_ptr(),wanted)};
        if n<0{self.failed=true;Err(TxError::IoFailed)}else{Ok(n as usize)}
    }
    pub fn reserve(&mut self,count:usize)->Result<DivertBatch<'_>,TxError>{
        if count>TX_BATCH{return Err(TxError::WouldBlock)}
        if self.failed{return Err(TxError::IoFailed)}
        let mut frames=[std::ptr::null_mut();TX_BATCH];
        if unsafe{wbd_divert_tx_reserve(self.owner.as_ptr(),count,frames.as_mut_ptr())}==0{
            self.failed=true;return Err(TxError::IoFailed)
        }
        Ok(DivertBatch{tx:self,frames,count,prepared:None,touched:false})
    }
    pub fn send_batch(&mut self,packets:&[&[u8]])->DivertSendOutcome{
        if packets.len()>TX_BATCH||packets.iter().any(|p|p.is_empty()||p.len()>CHUNK){return DivertSendOutcome::NotAttempted}
        if self.failed{return DivertSendOutcome::NotAttempted}
        if packets.len()==1{
            let packet=packets[0];
            let result=send_outcome(unsafe{wbd_divert_tx_send_one(self.owner.as_ptr(),packet.as_ptr(),packet.len())},1);
            if matches!(result,DivertSendOutcome::UncertainAll(_)){self.failed=true;}
            return result
        }
        let mut lengths=[0usize;TX_BATCH];
        for (i,p) in packets.iter().enumerate(){lengths[i]=p.len();}
        let lengths=&lengths[..packets.len()];
        let Ok(mut batch)=self.reserve(packets.len()) else{return DivertSendOutcome::NotAttempted};
        if batch.prepare_lengths(lengths).is_err(){return DivertSendOutcome::NotAttempted}
        for (i,p) in packets.iter().enumerate(){batch.frame(i).copy_from_slice(p);}
        batch.submit(lengths)
    }
}
/// Unpublished staging seats. The optional exact-length preparation writes
/// directly into the SendEx packed buffer; ordinary callers retain fixed
/// slots. Dropping either loan has no kernel side effect.
pub struct DivertBatch<'a>{tx:&'a mut DivertTx,frames:[*mut u8;TX_BATCH],count:usize,prepared:Option<[usize;TX_BATCH]>,touched:bool}
impl DivertBatch<'_>{
    /// Must be called before first mutable frame access. Each frame then has
    /// precisely its declared capacity and submit must use the same lengths.
    pub fn prepare_lengths(&mut self,lengths:&[usize])->Result<(),TxError>{
        if self.touched||self.prepared.is_some()||lengths.len()>self.count||
            lengths.iter().any(|&n|n==0||n>CHUNK){return Err(TxError::IoFailed)}
        let mut sizes=[0usize;TX_BATCH];
        sizes[..lengths.len()].copy_from_slice(lengths);
        if unsafe{wbd_divert_tx_prepare(self.tx.owner.as_ptr(),lengths.as_ptr(),lengths.len(),self.frames.as_mut_ptr())}==0{
            return Err(TxError::IoFailed)
        }
        self.count=lengths.len();self.prepared=Some(sizes);Ok(())
    }
    #[inline] pub fn frame(&mut self,i:usize)->&mut[u8]{
        self.touched=true;
        let slot=self.frames[..self.count][i];
        let size=self.prepared.as_ref().map_or(CHUNK,|sizes|sizes[i]);
        unsafe{slice::from_raw_parts_mut(slot,size)}
    }
    pub fn submit(self,lengths:&[usize])->DivertSendOutcome{
        if lengths.len()>self.count||lengths.iter().any(|&n|n==0||n>CHUNK){return DivertSendOutcome::NotAttempted}
        let rc=match self.prepared.as_ref(){
            Some(sizes)=>{
                if lengths!=&sizes[..self.count]{return DivertSendOutcome::NotAttempted}
                unsafe{wbd_divert_tx_submit_packed(self.tx.owner.as_ptr(),lengths.as_ptr(),lengths.len())}
            },
            None=>unsafe{wbd_divert_tx_submit(self.tx.owner.as_ptr(),lengths.as_ptr(),lengths.len())},
        };
        let outcome=send_outcome(rc,lengths.len());
        if matches!(outcome,DivertSendOutcome::UncertainAll(_)){self.tx.failed=true;}
        outcome
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn h3310_divert_scope_is_exact(){
        let a:IpAddr="192.0.2.1".parse().unwrap();
        let b:IpAddr="192.0.2.2".parse().unwrap();
        let c:IpAddr="2001:db8::1".parse().unwrap();
        assert!(scope_bytes(7,a,b,443,&[41523,41524]).is_ok());
        assert!(scope_bytes(7,a,c,443,&[41523]).is_err());
        assert!(scope_bytes(7,a,b,443,&[41523,41523]).is_err());
        assert!(scope_bytes(7,a,b,443,&[0]).is_err());
        assert!(scope_bytes(7,a,b,0,&[1]).is_err());
        assert!(scope_bytes(0,a,b,443,&[1]).is_err());
    }
    #[test] fn h3310_divert_shared_exact_filter(){
        let a:IpAddr="192.0.2.1".parse().unwrap();
        let b:IpAddr="198.51.100.2".parse().unwrap();
        let base="inbound and !loopback and ifIdx == 7 and ip and tcp and ip.SrcAddr == 198.51.100.2 and ip.DstAddr == 192.0.2.1 and tcp.SrcPort == 443 and ";
        assert_eq!(exact_filter(7,a,b,443,&[41523]),format!("{base}tcp.DstPort == 41523"));
        assert_eq!(exact_filter(7,a,b,443,&[41523,41524]),format!("{base}(tcp.DstPort == 41523 or tcp.DstPort == 41524)"));
        assert_eq!(exact_filter(7,a,b,443,&[41523,41524,41525,41526]),format!("{base}(tcp.DstPort == 41523 or tcp.DstPort == 41524 or tcp.DstPort == 41525 or tcp.DstPort == 41526)"));
        let a:IpAddr="2001:db8::1".parse().unwrap();
        let b:IpAddr="2001:db8:1::2".parse().unwrap();
        assert_eq!(exact_filter(11,a,b,8443,&[50500]),
            "inbound and !loopback and ifIdx == 11 and ipv6 and tcp and ipv6.SrcAddr == 2001:db8:1:0:0:0:0:2 and ipv6.DstAddr == 2001:db8:0:0:0:0:0:1 and tcp.SrcPort == 8443 and tcp.DstPort == 50500");
        assert_eq!(exact_filter(11,a,b,8443,&[50500,50501]),
            "inbound and !loopback and ifIdx == 11 and ipv6 and tcp and ipv6.SrcAddr == 2001:db8:1:0:0:0:0:2 and ipv6.DstAddr == 2001:db8:0:0:0:0:0:1 and tcp.SrcPort == 8443 and (tcp.DstPort == 50500 or tcp.DstPort == 50501)");
    }
    #[test] fn h3310_divert_no_invented_prefix(){
        assert_eq!(send_outcome(1,16),DivertSendOutcome::CopiedAll(16));
        assert_eq!(send_outcome(0,16),DivertSendOutcome::NotAttempted);
        assert_eq!(send_outcome(-1,16),DivertSendOutcome::UncertainAll(16));
    }
}
