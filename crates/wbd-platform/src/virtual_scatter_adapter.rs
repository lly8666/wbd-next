//! Unreferenced virtual LAN byte adapter using the original frozen record
//! builder and unauthenticated parsers unchanged. No cold authority,
//! new wire rules, AF_PACKET metadata, authentication or product integration.
use crate::{ipv4_tcp::{self,Ipv4Tuple,Presentation,PacketError,SackRange32},
    rx_ipv4_tcp::{self,TrustedRx},linux_raw_carrier::RawReadyEntry,
    virtual_lan::{TxAuthority,SteadyRx,LanSubmit,AuthorityReceive,ArpReply}};
use wbd_types::buffer_contract::{driver_read,FrozenRecordHandle};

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
