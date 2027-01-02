//! Unreferenced virtual LAN byte adapter using the original frozen record
//! builder and unauthenticated parsers unchanged. No cold authority,
//! new wire rules, AF_PACKET metadata, authentication or product integration.
use crate::{ipv4_tcp::{self,Ipv4Tuple,Presentation,PacketError,SackRange32},
    rx_ipv4_tcp::{self,TrustedRx},linux_raw_carrier::RawReadyEntry,
    virtual_lan::{TxAuthority,SteadyRx,LanSubmit,AuthorityReceive,ArpReply}};
use wbd_types::buffer_contract::{driver_read,FrozenRecordHandle};
use crate::{TxBatchOutcome,TxError,linux_batch::{KernelSendReport,KernelSendSignal}};

pub struct FrozenItem<'a,H:FrozenRecordHandle>{pub tuple:Ipv4Tuple<'a>,pub presentation:Presentation,
    pub record:&'a H,pub authenticated_options:Option<&'a[u8]>,pub mtu:usize}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum SubmitError{Envelope(PacketError),Lan(LanSubmit)}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct AdapterBatch{pub accepted_prefix:usize,pub uncertain_index:Option<usize>,pub error:Option<SubmitError>}
fn finish(index:usize,e:SubmitError)->AdapterBatch{
    let uncertain=matches!(e,SubmitError::Lan(LanSubmit::Interrupted|LanSubmit::Failed(_)|LanSubmit::Uncertain{..}));
    AdapterBatch{accepted_prefix:index,uncertain_index:if uncertain{Some(index)}else{None},error:Some(e)}
}
/// Exact original scatter builder; same tuple, presentation, record metadata,
/// negotiated options, and effective L3 MTU. L2 is the actual guest link.
/// The original frozen wire slice is passed directly as third iovec; caller
/// owns its lifetime, no record clone or payload allocation.
pub fn send_frozen<H:FrozenRecordHandle>(tx:&mut TxAuthority,item:&FrozenItem<'_,H>,scratch:&mut [u8])->Result<(),SubmitError>{
    let mtu=item.mtu.min(tx.l3_budget());
    let n=ipv4_tcp::build_scatter_header(item.tuple,item.presentation,item.record,item.authenticated_options,mtu,scratch)
        .map_err(SubmitError::Envelope)?;
    let frozen=driver_read(item.record);
    match tx.send_ipv4_parts(&scratch[..n],frozen.wire){
        LanSubmit::Copied=>Ok(()),e=>Err(SubmitError::Lan(e)),
    }
}
/// At most the actual accepted prefix; one conservative uncertain item;
/// later items untouched. Reuses one caller-owned header scratch per item.
pub fn send_frozen_batch<H:FrozenRecordHandle>(tx:&mut TxAuthority,items:&[FrozenItem<'_,H>],scratch:&mut [u8])->AdapterBatch{
    for (i,item) in items.iter().enumerate(){if let Err(e)=send_frozen(tx,item,scratch){return finish(i,e)}}
    AdapterBatch{accepted_prefix:items.len(),uncertain_index:None,error:None}
}
#[derive(Debug,PartialEq,Eq)]
pub enum AdapterReceive<'a>{
    Ready{entry:RawReadyEntry,ciphertext:Option<&'a[u8]>},
    Filtered,ArpControl(ArpReply),WouldBlock,Interrupted,End,Failed(i32),BufferTooSmall,Malformed,LeaseExpired,
}
fn classify<'a>(packet:&'a[u8],trusted:TrustedRx<'_>,sack_negotiated:bool)->AdapterReceive<'a>{
    if let Ok(d)=rx_ipv4_tcp::parse_data_packet_fast(packet,trusted){
        return AdapterReceive::Ready{entry:RawReadyEntry::Unauthenticated{cipher_len:d.ciphertext.len(),seq32:d.seq32,ack32:d.presentation_ack32},ciphertext:Some(d.ciphertext)}
    }
    let entry=match rx_ipv4_tcp::parse_ack_packet(packet,trusted,sack_negotiated){
        Ok(ack) if ack.sacks().is_empty()=>RawReadyEntry::PureAck{ack32:ack.ack32},
        Ok(ack)=>{
            let mut sacks=[SackRange32{start:0,end:0};4];let count=ack.sacks().len() as u8;
            sacks[..usize::from(count)].copy_from_slice(ack.sacks());
            RawReadyEntry::PureAckSack{ack32:ack.ack32,sacks,count}
        }
        Err(_)=>RawReadyEntry::Rejected,
    };
    AdapterReceive::Ready{entry,ciphertext:None}
}
/// Only consume one real virtual LAN frame through the unique steady read
/// authority. The upstream carrier verified actual TAP/lease/L2 and L3
/// boundary; existing original parsers retain tuple/options/checksum/MTU
/// semantics. Ciphertext cursor borrows the caller buffer (not an M1 slot
/// prefix); future M4 integration must preserve the existing slot owner.
pub fn receive_ready<'a>(rx:&mut SteadyRx,buffer:&'a mut [u8],trusted:TrustedRx<'_>,sack_negotiated:bool)->AdapterReceive<'a>{
    match rx.receive(buffer){
        AuthorityReceive::Datagram(ip)=>classify(ip,trusted,sack_negotiated),
        AuthorityReceive::Filtered=>AdapterReceive::Filtered,AuthorityReceive::ArpControl(a)=>AdapterReceive::ArpControl(a),
        AuthorityReceive::WouldBlock=>AdapterReceive::WouldBlock,AuthorityReceive::Interrupted=>AdapterReceive::Interrupted,
        AuthorityReceive::End=>AdapterReceive::End,AuthorityReceive::Failed(e)=>AdapterReceive::Failed(e),
        AuthorityReceive::BufferTooSmall=>AdapterReceive::BufferTooSmall,AuthorityReceive::Malformed=>AdapterReceive::Malformed,
        AuthorityReceive::LeaseExpired=>AdapterReceive::LeaseExpired,
    }
}
/// Adapter's writev results mapped to the existing M4 receipt grammar,
/// without claiming sendmmsg/kernel-credit behavior.
pub fn kernel_report(report:AdapterBatch)->KernelSendReport{
    let (error,signal)=match report.error{
        None=>(None,KernelSendSignal::None),
        Some(SubmitError::Envelope(PacketError::MtuExceeded{..}))=>(Some(TxError::IoFailed),KernelSendSignal::MtuExceeded),
        Some(SubmitError::Envelope(_))=>(Some(TxError::IoFailed),KernelSendSignal::PreflightRejected),
        Some(SubmitError::Lan(LanSubmit::WouldBlock))=>(Some(TxError::WouldBlock),KernelSendSignal::Backpressure),
        Some(SubmitError::Lan(LanSubmit::Interrupted))=>(Some(TxError::IoUncertain),KernelSendSignal::Interrupted),
        Some(SubmitError::Lan(LanSubmit::Uncertain{..}))=>(Some(TxError::IoUncertain),KernelSendSignal::AmbiguousCompletion),
        Some(SubmitError::Lan(LanSubmit::Failed(e)))=>(Some(TxError::IoUncertain),match e{
            90=>KernelSendSignal::MtuExceeded,19|100=>KernelSendSignal::DeviceUnavailable,
            101|113=>KernelSendSignal::RouteUnavailable,_=>KernelSendSignal::OtherErrno(e)}),
        Some(SubmitError::Lan(LanSubmit::LeaseExpired))=>(Some(TxError::Stopping),KernelSendSignal::Stopping),
        Some(SubmitError::Lan(LanSubmit::UnsupportedDestination))=>(Some(TxError::IoFailed),KernelSendSignal::RouteUnavailable),
        Some(SubmitError::Lan(_))=>(Some(TxError::IoFailed),KernelSendSignal::PreflightRejected),
    };
    KernelSendReport{outcome:TxBatchOutcome{accepted_prefix:report.accepted_prefix,uncertain_index:report.uncertain_index,error},signal}
}
/// Same original M4 ready-record/presentation vectors, no extra metadata or
/// frame allocation. Bound 32 actual sequential complete-frame writev calls.
pub fn send_original_ready<H:FrozenRecordHandle>(tx:&mut TxAuthority,records:&[H],tuple:Ipv4Tuple<'_>,
    presentations:&[Presentation],options:Option<&[u8]>,mtu:usize,scratch:&mut [u8])->KernelSendReport{
    if records.len()!=presentations.len()||records.len()>32{
        return kernel_report(finish(0,SubmitError::Lan(LanSubmit::NotGuestIpv4)))
    }
    for (i,(record,presentation)) in records.iter().zip(presentations).enumerate(){
        let item=FrozenItem{tuple,presentation:*presentation,record,authenticated_options:options,mtu};
        if let Err(e)=send_frozen(tx,&item,scratch){return kernel_report(finish(i,e))}
    }
    kernel_report(AdapterBatch{accepted_prefix:records.len(),uncertain_index:None,error:None})
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum VirtualRxStatus{Empty,AtCap,WouldBlock,Interrupted,End,Failed(i32),LeaseExpired,InvalidBuffers}
/// The same classification entries, but genuine virtual observations only.
/// Observed counts occupied original M1 slots, not all Ethernet frames.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct VirtualReadyBatch{
    pub requested:usize,pub attempted:usize,pub observed:usize,
    pub read_attempts:usize,pub frames_consumed:usize,pub filtered:usize,pub control_copied:usize,pub control_failed:usize,
    pub last_control_error:Option<LanSubmit>,
    pub status:VirtualRxStatus,pub entries:[RawReadyEntry;32],
}
impl VirtualReadyBatch{
    fn new(n:usize)->Self{Self{requested:n,attempted:n.min(32),observed:0,read_attempts:0,frames_consumed:0,filtered:0,
        control_copied:0,control_failed:0,last_control_error:None,status:VirtualRxStatus::Empty,entries:[RawReadyEntry::Unused;32]}}
    pub fn entry(&self,i:usize)->Option<RawReadyEntry>{if i<self.observed{Some(self.entries[i])}else{None}}
}
/// Fill original caller-owned M1-style slots, placing original cursor in
/// their same expected prefix exactly once (like current physical raw).
/// Max 32 actual destructive read attempts; filtered L2 and ARP consume no
/// retained M1 slot, ordinary parse reject/oversize consumes one. Actual tap
/// cannot supply original length of truncated read; mark Rejected rather
/// than inventing a physical/raw wire length.
pub fn receive_original_slots(rx:&mut SteadyRx,slots:&mut [&mut [u8]],trusted:TrustedRx<'_>,sack_negotiated:bool)->VirtualReadyBatch{
    let mut out=VirtualReadyBatch::new(slots.len());
    if out.attempted==0{return out}
    if slots[..out.attempted].iter().any(|s|s.len()<rx.rx_capacity()){
        out.status=VirtualRxStatus::InvalidBuffers;return out
    }
    for _ in 0..out.attempted{
        out.read_attempts+=1;
        let slot=&mut slots[out.observed];
        let base=slot.as_ptr() as usize;let cap=slot.len();
        match receive_ready(rx,slot,trusted,sack_negotiated){
            AdapterReceive::Ready{entry,ciphertext}=>{
                out.frames_consumed+=1;
                if let Some(c)=ciphertext{
                    // Cursor was borrowed from this caller-owned slot.
                    let off=match (c.as_ptr() as usize).checked_sub(base){Some(n)=>n,None=>{out.status=VirtualRxStatus::InvalidBuffers;return out}};
                    let end=match off.checked_add(c.len()){Some(n) if n<=cap=>n,_=>{out.status=VirtualRxStatus::InvalidBuffers;return out}};
                    slot.copy_within(off..end,0);
                }
                out.entries[out.observed]=entry;out.observed+=1;
            }
            AdapterReceive::Filtered=>{out.frames_consumed+=1;out.filtered+=1;}
            AdapterReceive::ArpControl(reply)=>{
                out.frames_consumed+=1;
                match rx.submit_arp_control(reply){
                    LanSubmit::Copied=>out.control_copied+=1,e=>{out.control_failed+=1;out.last_control_error=Some(e);},
                }
            }
            AdapterReceive::Malformed=>{out.frames_consumed+=1;out.entries[out.observed]=RawReadyEntry::Rejected;out.observed+=1;}
            AdapterReceive::WouldBlock=>{out.status=VirtualRxStatus::WouldBlock;return out}
            AdapterReceive::Interrupted=>{out.status=VirtualRxStatus::Interrupted;return out}
            AdapterReceive::End=>{out.status=VirtualRxStatus::End;return out}
            AdapterReceive::Failed(e)=>{out.status=VirtualRxStatus::Failed(e);return out}
            AdapterReceive::LeaseExpired=>{out.status=VirtualRxStatus::LeaseExpired;return out}
            AdapterReceive::BufferTooSmall=>{out.status=VirtualRxStatus::InvalidBuffers;return out}
        }
    }
    out.status=VirtualRxStatus::AtCap;out
}

#[cfg(test)]
mod tests{
    use super::*;
    use wbd_types::{BufferKey,LaneKey,RecordPn,SeqOffset,TunnelKey};
    use wbd_types::buffer_contract::{BufferOrigin,FrozenMetadata};
    #[derive(Clone)]
    struct Frozen{wire:Vec<u8>,seq:u64}
    impl FrozenRecordHandle for Frozen{
        fn origin(&self)->BufferOrigin{BufferOrigin{owner_arena:1,key:BufferKey{slot:2,generation:1}}}
        fn metadata(&self)->FrozenMetadata{FrozenMetadata{lane:LaneKey{tunnel:TunnelKey{slot:3,generation:1},slot:4,generation:1},seq:SeqOffset(self.seq),pn:RecordPn(99),carrier_snapshot:1}}
        fn bytes(&self)->&[u8]{&self.wire}
    }
    fn tuple()->Ipv4Tuple<'static>{Ipv4Tuple{src_ip:&[192,0,2,1],dst_ip:&[192,0,2,2],src_port:5001,dst_port:5002}}
    #[test]fn existing_scatter_and_contiguous_same_bytes_and_borrow(){
        use ipv4_tcp::PacketPersona::*;
        let timestamp=[1,1,8,10,0,0,0,1,0,0,0,2];
        for &size in &[7,64,511,512,1399]{
            for persona in [Legacy,Windows11]{for opts in [None,Some(&timestamp[..])]{
                let rec=Frozen{wire:(0..size).map(|i|i as u8).collect(),seq:0xffff_fffe};
                let p=Presentation{ack32:17,advertised_window:2048,ip_id:23,persona};
                let mut full=[0u8;1500];let mut head=[0u8;80];
                let a=ipv4_tcp::build(tuple(),p,&rec,opts,1500,&mut full).unwrap();
                let n=ipv4_tcp::build_scatter_header(tuple(),p,&rec,opts,1500,&mut head).unwrap();
                assert_eq!(&a[..n],&head[..n]);assert_eq!(&a[n..],rec.bytes());
                let t=TrustedRx{tuple:tuple(),persona,mtu:1500,authenticated_options:opts};
                let c=classify(a,t,false);
                assert_eq!(c,AdapterReceive::Ready{entry:RawReadyEntry::Unauthenticated{cipher_len:size,seq32:0xffff_fffe,ack32:17},ciphertext:Some(&a[n..])});
                let AdapterReceive::Ready{ciphertext:Some(cursor),..}=c else{unreachable!()};
                assert_eq!(cursor.as_ptr(),a[n..].as_ptr());assert_eq!(rec.metadata().pn,RecordPn(99));
            }}
        }
    }
    #[test]fn virtual_kernel_report_exact_typed_prefix(){
        let r=kernel_report(AdapterBatch{accepted_prefix:3,uncertain_index:None,error:None});
        assert_eq!(r.outcome,TxBatchOutcome::copied_all(3));assert_eq!(r.signal,KernelSendSignal::None);
        let r=kernel_report(finish(2,SubmitError::Lan(LanSubmit::WouldBlock)));
        assert_eq!(r.outcome.accepted_prefix,2);assert_eq!(r.outcome.uncertain_index,None);assert_eq!(r.signal,KernelSendSignal::Backpressure);
        let e=SubmitError::Lan(LanSubmit::Uncertain{reported:5,expected:70});
        let r=kernel_report(finish(2,e));assert_eq!(r.outcome.uncertain_index,Some(2));assert_eq!(r.signal,KernelSendSignal::AmbiguousCompletion);
        let r=kernel_report(finish(2,SubmitError::Envelope(PacketError::MtuExceeded{required:100,mtu:80})));
        assert_eq!(r.outcome.uncertain_index,None);assert_eq!(r.signal,KernelSendSignal::MtuExceeded);
    }
    #[test]fn ack_sack_gate_and_batch_outcomes(){
        let t=TrustedRx{tuple:tuple(),persona:ipv4_tcp::PacketPersona::Legacy,mtu:1500,authenticated_options:None};
        let mut b=[0u8;80];let a=ipv4_tcp::build_presentation_ack(tuple(),2,3,4,t.persona,1500,&mut b).unwrap();
        assert_eq!(classify(a,t,false),AdapterReceive::Ready{entry:RawReadyEntry::PureAck{ack32:3},ciphertext:None});
        let s=SackRange32{start:8,end:12};let a=ipv4_tcp::build_presentation_ack_sack(tuple(),2,3,4,t.persona,1500,&[s],&mut b).unwrap();
        assert_eq!(classify(a,t,false),AdapterReceive::Ready{entry:RawReadyEntry::Rejected,ciphertext:None});
        let mut sacks=[SackRange32{start:0,end:0};4];sacks[0]=s;
        assert_eq!(classify(a,t,true),AdapterReceive::Ready{entry:RawReadyEntry::PureAckSack{ack32:3,sacks,count:1},ciphertext:None});
        for (e,u) in [(SubmitError::Lan(LanSubmit::WouldBlock),None),(SubmitError::Lan(LanSubmit::Interrupted),Some(2)),
            (SubmitError::Lan(LanSubmit::Failed(5)),Some(2)),(SubmitError::Lan(LanSubmit::Uncertain{reported:7,expected:74}),Some(2)),
            (SubmitError::Envelope(PacketError::MtuExceeded{required:100,mtu:80}),None)]{
            assert_eq!(finish(2,e),AdapterBatch{accepted_prefix:2,uncertain_index:u,error:Some(e)});
        }
    }
}
