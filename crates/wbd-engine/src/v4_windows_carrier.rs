//! Windows M4 outer-only dispatch. The protected post-TLS flow, never
//! the incoming EtherType, selects the address family for this generation.
//! Neither TCP appearance nor a successful parse is authentication.
use super::{GoFlow,INVALID};
use wbd_platform::ipv4_tcp::{self,PacketPersona,Presentation,SackRange32};
use wbd_platform::ipv6_tcp;
use wbd_platform::rx_ipv4_tcp::{self,RxError,UnauthenticatedAck,UnauthenticatedData};
use wbd_platform::windows_native_io as io;

pub(super) const L2:usize=14;
// Host-side frame layout only; the wire budget retains the physical L2 cost.

/// V1's address fields stay byte-identical for IPv4. For IPv6 the only
/// valid V1 encoding is both fields zero; the full pair is in WBGH.
pub(super) fn matches_attach(flow:&GoFlow,local:[u8;4],peer:[u8;4],
    local_port:u16,peer_port:u16)->bool {
    flow.client_ip==local && flow.server_ip==peer &&
        flow.client_port==local_port && flow.server_port==peer_port
}

/// Siblings and a replacement on the same WinXDP socket may only
/// change their own client port. Never re-use a previous path's MAC
/// or filter for another address, family or listener.
pub(super) fn same_path(a:&GoFlow,b:&GoFlow)->bool {
    a.client_ip==b.client_ip && a.server_ip==b.server_ip &&
        a.client_ip6==b.client_ip6 && a.server_ip6==b.server_ip6 &&
        a.server_port==b.server_port
}

#[inline]
pub(super) fn ip_header(flow:&GoFlow)->usize {
    if flow.is_ipv6(){ipv6_tcp::IPV6_HEADER_LEN}else{ipv4_tcp::IPV4_HEADER_LEN}
}

#[inline]
pub(super) fn record_offset(flow:&GoFlow)->usize {
    L2+if flow.is_ipv6(){ipv6_tcp::BASE_OVERHEAD}else{ipv4_tcp::BASE_OVERHEAD}
}

#[inline]
pub(super) fn staging_offset(flow:&GoFlow,l3:bool)->usize {
    record_offset(flow)-if l3{L2}else{0}
}

#[inline]
pub(super) fn wire_len(host_len:usize,l3:bool)->usize {
    host_len+if l3{L2}else{0}
}

#[inline]
pub(super) fn ethernet<'a>(flow:&GoFlow,frame:&'a [u8])->Option<&'a [u8]> {
    if flow.is_ipv6(){io::ethernet_ipv6(frame)}else{io::ethernet_ipv4(frame)}
}

#[inline]
pub(super) fn ip_packet<'a>(flow:&GoFlow,frame:&'a [u8],l3:bool)->Option<&'a [u8]>{
    if !l3{return ethernet(flow,frame)}
    let version=if flow.is_ipv6(){6}else{4};
    (frame.first().copied()?>>4==version).then_some(frame)
}

// A port is only a fast mailbox/lane index. Both full addresses and
// both ports are checked again before any ciphertext reaches the opener.
#[cfg(any(test,feature="winxdp_native_trial"))]
fn tcp_offset(ip:&[u8])->Option<usize>{
    let off=match *ip.first()?>>4 {
        4 if ip.len()>=20 && ip[9]==6 && ip[0]&15>=5 =>usize::from(ip[0]&15)*4,
        6 if ip.len()>=40 && ip[6]==6 =>40,
        _=>return None,
    };
    (ip.len()>=off+20).then_some(off)
}

#[cfg(any(test,feature="winxdp_native_trial"))]
#[inline]
pub(super) fn destination_port(ip:&[u8])->Option<u16>{
    let off=tcp_offset(ip)?;
    Some(u16::from_be_bytes([ip[off+2],ip[off+3]]))
}

#[cfg(any(test,feature="winxdp_native_trial"))]
pub(super) fn candidate_frame(flow:&GoFlow,port:u16,frame:&[u8],outbound:bool)->bool{
    candidate_frame_l3(flow,port,frame,outbound,false)
}
pub(super) fn candidate_frame_l3(flow:&GoFlow,port:u16,frame:&[u8],outbound:bool,l3:bool)->bool{
    let Some(ip)=ip_packet(flow,frame,l3)else{return false};
    let Some(off)=tcp_offset(ip)else{return false};
    let src=u16::from_be_bytes([ip[off],ip[off+1]]);
    let dst=u16::from_be_bytes([ip[off+2],ip[off+3]]);
    let (client,server)=if outbound{(src,dst)}else{(dst,src)};
    if port==0||client!=port||server!=flow.server_port{return false}
    if flow.is_ipv6(){
        let t=flow.ipv6_tuple(!outbound);
        &ip[8..24]==t.src_ip && &ip[24..40]==t.dst_ip
    }else{
        let t=flow.ipv4_tuple(!outbound);
        &ip[12..16]==t.src_ip && &ip[16..20]==t.dst_ip
    }
}

// Fresh Normal batch records already occupy the exact UMEM payload
// range. Game, parity, Health and immutable repairs wrap borrowed bytes.
// Pure ACK/SACK carries neither a record nor a PN.
pub(super) enum Payload<'a>{
    InPlace(usize),
    Record(&'a [u8]),
    Ack(&'a [SackRange32]),
}

#[derive(Clone,Copy)]
pub(super) struct Tx<'a>{
    pub flow:&'a GoFlow,
    pub source_mac:[u8;6],
    pub next_hop_mac:[u8;6],
    pub mtu:usize,
    pub l3:bool,
}
impl Tx<'_>{
    #[inline]
    pub(super) fn frame<'b>(self,seq:u32,ack:u32,ip_id:u16,payload:Payload<'_>,
        out:&'b mut [u8])->Result<&'b [u8],i32>{
        let header=if self.l3{0}else{L2};
        let ip=out.get_mut(header..).ok_or(INVALID)?;
        let p=Presentation{ack32:ack,advertised_window:65535,ip_id,persona:PacketPersona::Windows11};
        let (kind,n)=if self.flow.is_ipv6(){
            let t=self.flow.ipv6_tuple(false);
            let bytes=match payload{
                Payload::InPlace(n)=>ipv6_tcp::finish_bytes_in_place(t,p,seq.into(),n,self.mtu,ip),
                Payload::Record(w)=>ipv6_tcp::build_bytes(t,p,seq.into(),w,None,self.mtu,ip),
                Payload::Ack(sacks)=>ipv6_tcp::build_presentation_ack_sack(t,seq,ack,p.persona,self.mtu,sacks,ip),
            }.map_err(|_|INVALID)?;
            (0x86ddu16,bytes.len())
        }else{
            let t=self.flow.ipv4_tuple(false);
            let bytes=match payload{
                Payload::InPlace(n)=>ipv4_tcp::finish_bytes_in_place(t,p,seq.into(),n,self.mtu,ip),
                Payload::Record(w)=>ipv4_tcp::build_bytes(t,p,seq.into(),w,None,self.mtu,ip),
                Payload::Ack(sacks)=>ipv4_tcp::build_presentation_ack_sack(t,seq,ack,ip_id,p.persona,self.mtu,sacks,ip),
            }.map_err(|_|INVALID)?;
            (0x0800u16,bytes.len())
        };
        if !self.l3{
            out[..6].copy_from_slice(&self.next_hop_mac);
            out[6..12].copy_from_slice(&self.source_mac);
            out[12..L2].copy_from_slice(&kind.to_be_bytes());
        }
        Ok(&out[..header+n])
    }
}

#[derive(Clone,Copy)]
pub(super) enum Rx<'a>{
    V4(rx_ipv4_tcp::TrustedRx<'a>),
    V6(ipv6_tcp::TrustedRx<'a>),
}
impl<'a> Rx<'a>{
    #[inline]
    pub(super) fn new(flow:&'a GoFlow,mtu:usize,persona:PacketPersona)->Self{
        if flow.is_ipv6(){
            Self::V6(ipv6_tcp::TrustedRx{tuple:flow.ipv6_tuple(true),mtu,authenticated_options:None})
        }else{
            Self::V4(rx_ipv4_tcp::TrustedRx{tuple:flow.ipv4_tuple(true),mtu,persona,authenticated_options:None})
        }
    }
    #[inline]
    pub(super) fn data<'b>(self,ip:&'b [u8])->Result<UnauthenticatedData<'b>,RxError>{
        match self{
            Self::V4(t)=>rx_ipv4_tcp::parse_data_packet_fast(ip,t),
            Self::V6(t)=>ipv6_tcp::parse_data_packet_fast(ip,t),
        }
    }
    #[inline]
    pub(super) fn ack(self,ip:&[u8],sack:bool)->Option<UnauthenticatedAck>{
        match self{
            Self::V4(t) if ip.len()>=40 && ip[0]==0x45 && ip[33]==0x10 =>
                rx_ipv4_tcp::parse_ack_packet(ip,t,sack).ok(),
            Self::V6(t) if ip.len()>=60 && ip[53]==0x10 =>
                ipv6_tcp::parse_ack_packet(ip,t,sack).ok(),
            _=>None,
        }
    }
}


#[cfg(test)]
pub(super) fn ipv6_command(port:u16,feature7:bool)->[u8;56]{
    let mut a=[0u8;56];
    a[..4].copy_from_slice(b"WBGH");
    a[5]=if feature7{4}else{3};
    a[7]=56;
    // Same low 32 bits deliberately. The two /64s are distinct.
    a[8..24].copy_from_slice(&[0x20,1,0x0d,0xb8,0,1,0,0,0,0,0,0,0,0,0,9]);
    a[24..40].copy_from_slice(&[0x20,1,0x0d,0xb8,0,2,0,0,0,0,0,0,0,0,0,9]);
    a[40..42].copy_from_slice(&port.to_be_bytes());
    a[42..44].copy_from_slice(&443u16.to_be_bytes());
    a[44..48].copy_from_slice(&500u32.to_be_bytes());
    a[48..50].copy_from_slice(&1400u16.to_be_bytes());
    a[50]=1;
    if feature7{a[52]=7}
    a
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::v4_protected_handoff::PrivateGoV4Handoff;
    #[test]
    fn win_ipv6_protected_flow_same_low_words_lane_and_ack(){
        let flow=PrivateGoV4Handoff::decode(&ipv6_command(41001,false)).unwrap().flow;
        let other=PrivateGoV4Handoff::decode(&ipv6_command(41002,false)).unwrap().flow;
        assert!(same_path(&flow,&other));
        assert!(matches_attach(&flow,[0;4],[0;4],41001,443));
        assert!(!matches_attach(&flow,[0;4],[0;4],41002,443));
        assert!(!matches_attach(&flow,[0,0,0,9],[0;4],41001,443));
        assert_eq!(record_offset(&flow),74);
        let reverse=GoFlow{client_ip6:flow.server_ip6,server_ip6:flow.client_ip6,
            client_port:flow.server_port,server_port:flow.client_port,..flow};
        let tx=Tx{flow:&flow,source_mac:[2;6],next_hop_mac:[4;6],mtu:1460,l3:false};
        let rx=Rx::new(&reverse,1460,PacketPersona::Windows11);
        let mut scratch=[0x91u8;1536];
        let frame=tx.frame(791,500,0,Payload::InPlace(1400),&mut scratch).unwrap();
        assert_eq!(frame.len(),1474);
        let mut direct=[0x91u8;1536];
        let l3=Tx{l3:true,..tx}.frame(791,500,0,Payload::InPlace(1400),&mut direct[..1460]).unwrap();
        assert_eq!(l3,&frame[L2..]);
        assert_eq!(wire_len(l3.len(),true),frame.len());
        assert_eq!(staging_offset(&flow,true),60);
        assert_eq!(ip_packet(&flow,l3,true),Some(l3));
        assert!(candidate_frame(&flow,41001,frame,true));
        assert!(candidate_frame_l3(&flow,41001,l3,true,true));
        assert!(!candidate_frame_l3(&flow,41002,l3,true,true));
        assert!(!candidate_frame_l3(&flow,41001,frame,true,true));
        assert!(!candidate_frame(&flow,41002,frame,true));
        assert!(candidate_frame(&reverse,443,frame,false));
        let ip=ethernet(&flow,frame).unwrap();
        assert_eq!(destination_port(ip),Some(443));
        let strict=ipv6_tcp::parse_data_packet(ip,ipv6_tcp::TrustedRx{
            tuple:flow.ipv6_tuple(false),mtu:1460,authenticated_options:None}).unwrap();
        assert_eq!(strict.ciphertext,&[0x91;1400]);
        assert_eq!(strict,rx.data(ip).unwrap());
        let mut bad=reverse;bad.client_ip6[5]^=1;
        assert!(!same_path(&bad,&reverse));
        assert!(!candidate_frame(&bad,443,frame,false));
        assert!(Rx::new(&bad,1460,PacketPersona::Windows11).data(ip).is_err());
        let mut repair=[0u8;1536];
        assert_eq!(tx.frame(791,500,1,Payload::Record(strict.ciphertext),
            &mut repair).unwrap(),frame);
        assert!(tx.frame(791,500,2,Payload::InPlace(1401),&mut scratch).is_err());
        scratch[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
        assert!(ethernet(&flow,&scratch).is_none());

        let sacks=[SackRange32{start:900,end:922}];
        let frame=tx.frame(791,500,0,Payload::Ack(&sacks),&mut scratch).unwrap();
        let ip=ethernet(&flow,frame).unwrap();
        assert!(rx.data(ip).is_err());
        assert!(rx.ack(ip,false).is_none());
        let ack=rx.ack(ip,true).unwrap();
        assert_eq!((ack.seq32,ack.ack32),(791,500));
        assert_eq!(ack.sacks(),&sacks);
        let n=ip.len();
        scratch[L2+56]^=1;
        assert!(rx.ack(&scratch[L2..L2+n],true).is_none());
    }
}
