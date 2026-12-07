//! Windows DNS/TCP listener NAT. Business TCP uses the shared Rust endpoint.
//! Rewrite the already-owned packet to the kernel DNS listener and back.

use std::collections::HashMap;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum TcpNatError{
    InvalidPacket,WrongLease,WrongReverse,NoSyn,Capacity,
    PortExhausted,NoAssociation,UnsupportedFragment,MalformedTcp,
    FragmentCollision,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash)]
pub(crate) struct TcpNatKey{
    pub client:u32,pub source_port:u16,
    pub presented:u32,pub target_port:u16,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct TcpNatEntry{
    pub key:TcpNatKey,
    pub proxy_port:u16,
}
/// One generation-owned synthetic peer for DNS/TCP tickets only.
pub(crate) struct DirectTcpNat{
    lease4:u32,
    synthetic4:u32,
    listener_port:u16,
    forward:HashMap<TcpNatKey,u16>,
    reverse:HashMap<u16,TcpNatEntry>,
    next_port:u16,
}
const DNS_PORT_MIN:u16=49152;
const DNS_PORT_MAX:u16=64000; // independent bounded DNS tickets
const DNS_CAP:usize=256;
const TCP_SYN:u8=0x02;
const TCP_ACK:u8=0x10;

struct ParsedTcp{
    ihl:usize,offset:u16,more_fragments:bool,
    src:u32,dst:u32,src_port:u16,dst_port:u16,flags:u8,
}
fn be16(d:&[u8])->u16{u16::from_be_bytes([d[0],d[1]])}
fn be32(d:&[u8])->u32{u32::from_be_bytes([d[0],d[1],d[2],d[3]])}
fn parse_packet(d:&[u8])->Result<ParsedTcp,TcpNatError>{
    if d.len()<20||d.len()>65535||d[0]>>4!=4||d[9]!=6 {
        return Err(TcpNatError::InvalidPacket)
    }
    let ihl=usize::from(d[0]&15)*4;
    if ihl<20||ihl>d.len()||be16(&d[2..4]) as usize!=d.len(){
        return Err(TcpNatError::InvalidPacket)
    }
    let frag=be16(&d[6..8]);
    if frag&0x8000!=0{return Err(TcpNatError::InvalidPacket)}
    let offset=frag&0x1fff;
    let mf=frag&0x2000!=0;
    if offset!=0{return Err(TcpNatError::UnsupportedFragment)}
    if d.len()<ihl+20{return Err(TcpNatError::MalformedTcp)}
    let thl=usize::from(d[ihl+12]>>4)*4;
    if thl<20||ihl+thl>d.len() || (mf&&(d.len()-ihl)%8!=0){
        return Err(TcpNatError::MalformedTcp)
    }
    Ok(ParsedTcp{
        ihl,offset,more_fragments:mf,
        src:be32(&d[12..16]),dst:be32(&d[16..20]),
        src_port:be16(&d[ihl..ihl+2]),
        dst_port:be16(&d[ihl+2..ihl+4]),
        flags:d[ihl+13],
    })
}
fn checksum(d:&[u8])->u16{
    let mut sum=0u32;
    let mut chunks=d.chunks_exact(2);
    for c in &mut chunks{sum+=u32::from(be16(c))}
    if let Some(&last)=chunks.remainder().first(){sum+=u32::from(last)<<8}
    while sum>>16!=0{sum=(sum&0xffff)+(sum>>16)}
    !(sum as u16)
}
/// RFC1624 incremental one's-complement checksum update. Does not scan
/// TCP payload even when the application sends large DATA segments, and
/// retains the TCP checksum over an original fragmented datagram (first
/// fragment only). An invalid existing checksum is not silently accepted
/// by the Windows TCP kernel.
fn adjust_checksum(original:u16,old:&[u16;6],new:&[u16;6])->u16{
    let mut sum=u32::from(!original);
    for (&a,&b) in old.iter().zip(new){
        sum+=u32::from(!a)+u32::from(b);
        sum=(sum&0xffff)+(sum>>16);
    }
    while sum>>16!=0{sum=(sum&0xffff)+(sum>>16)}
    !(sum as u16)
}
fn words(src:u32,dst:u32,sport:u16,dport:u16)->[u16;6]{
    [(src>>16) as u16,src as u16,(dst>>16) as u16,dst as u16,
        sport,dport]
}
// A single mutation of the already-owned packet's address/ports/checksums.
fn rewrite_tcp_fields(o:&mut [u8],header:&ParsedTcp,
    src:u32,dst:u32,sport:u16,dport:u16){
    let pos=header.ihl;
    let old=words(header.src,header.dst,header.src_port,header.dst_port);
    let new=words(src,dst,sport,dport);
    let csum=be16(&o[pos+16..pos+18]);
    let corrected=adjust_checksum(csum,&old,&new);
    o[12..16].copy_from_slice(&src.to_be_bytes());
    o[16..20].copy_from_slice(&dst.to_be_bytes());
    o[pos..pos+2].copy_from_slice(&sport.to_be_bytes());
    o[pos+2..pos+4].copy_from_slice(&dport.to_be_bytes());
    o[pos+16..pos+18].copy_from_slice(&corrected.to_be_bytes());
    o[10]=0;o[11]=0;
    let ip_sum=checksum(&o[..header.ihl]);
    o[10..12].copy_from_slice(&ip_sum.to_be_bytes());
}
impl DirectTcpNat{
    pub(crate) fn new_dns(lease4:u32,synthetic4:u32,listener_port:u16)
        ->Result<Self,TcpNatError>{
        if lease4==0||synthetic4==0||lease4==synthetic4||listener_port==0{
            return Err(TcpNatError::InvalidPacket)
        }
        Ok(Self{lease4,synthetic4,listener_port,
            forward:HashMap::new(),reverse:HashMap::new(),next_port:DNS_PORT_MIN})
    }
    pub(crate) fn len(&self)->usize{self.forward.len()}
    pub(crate) fn by_nat_port(&self,p:u16)->Option<TcpNatEntry>{
        self.reverse.get(&p).copied()
    }
    // Original observed application's local address must already be
    // verified by current authenticated native Wintun owner. Only a new
    // SYN may allocate a NAT port. The same original 4-tuple is fixed.
    fn listener_entry(&mut self,p:&ParsedTcp)
        ->Result<TcpNatEntry,TcpNatError>{
        if p.src!=self.lease4{return Err(TcpNatError::WrongLease)}
        let key=TcpNatKey{client:p.src,source_port:p.src_port,
            presented:p.dst,target_port:p.dst_port};
        let port=match self.forward.get(&key){
            Some(p)=>*p,
            None=>{
                if p.flags&TCP_SYN==0||p.flags&TCP_ACK!=0{
                    return Err(TcpNatError::NoSyn)
                }
                if self.forward.len()>=DNS_CAP{
                    return Err(TcpNatError::Capacity)
                }
                let mut free=None;
                for _ in 0..=(DNS_PORT_MAX-DNS_PORT_MIN){
                    let port=self.next_port;
                    self.next_port=if port==DNS_PORT_MAX{
                        DNS_PORT_MIN
                    }else{port+1};
                    if !self.reverse.contains_key(&port){free=Some(port);break}
                }
                let Some(port)=free else{return Err(TcpNatError::PortExhausted)};
                self.forward.insert(key,port);
                self.reverse.insert(port,TcpNatEntry{key,proxy_port:port});
                port
            }
        };
        self.reverse.get(&port).copied().ok_or(TcpNatError::NoAssociation)
    }
    /// Caller already owns the one bounded FIFO packet allocation; mutate
    /// precisely those bytes. No 65KiB stack scratch and no second Vec copy.
    pub(crate) fn to_listener_in_place(&mut self,packet:&mut[u8])
        ->Result<TcpNatEntry,TcpNatError>{
        let p=parse_packet(packet)?;
        let entry=self.listener_entry(&p)?;
        rewrite_tcp_fields(packet,&p,self.synthetic4,self.lease4,
            entry.proxy_port,self.listener_port);
        Ok(entry)
    }
    fn reverse_entry(&self,p:&ParsedTcp)->Result<TcpNatEntry,TcpNatError>{
        if p.src!=self.lease4||p.src_port!=self.listener_port||
            p.dst!=self.synthetic4{return Err(TcpNatError::WrongReverse)}
        self.reverse.get(&p.dst_port).copied()
            .ok_or(TcpNatError::NoAssociation)
    }
    /// Only packets emitted by the kernel TCP listener to our one synthetic
    /// peer + issued NAT port may become client-visible replies. A matched
    /// SYN-ACK comes back as the original presented remote endpoint.
    pub(crate) fn to_app_in_place(&self,packet:&mut[u8])
        ->Result<TcpNatEntry,TcpNatError>{
        let p=parse_packet(packet)?;
        let entry=self.reverse_entry(&p)?;
        rewrite_tcp_fields(packet,&p,entry.key.presented,
            entry.key.client,entry.key.target_port,entry.key.source_port);
        Ok(entry)
    }
    /// For an ACCEPT from the kernel listener, the source tuple must be
    /// exactly the synthetic peer and allocated DNS NAT port.
    pub(crate) fn accepted(&self,peer:u32,port:u16)->Option<TcpNatEntry>{
        if peer!=self.synthetic4{return None}
        self.by_nat_port(port)
    }
    pub(crate) fn retire(&mut self,key:TcpNatKey)->bool{
        let Some(port)=self.forward.remove(&key)else{return false};
        self.reverse.remove(&port);
        true
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn ip(a:u8,b:u8,c:u8,d:u8)->u32{u32::from_be_bytes([a,b,c,d])}
    fn check_tcp_integrity(d:&[u8]){
        let p=parse_packet(d).unwrap();
        assert_eq!(checksum(&d[..p.ihl]),0,"IPv4 checksum corrupt");
        let mut pseudo=[0u8;12];
        pseudo[..4].copy_from_slice(&p.src.to_be_bytes());
        pseudo[4..8].copy_from_slice(&p.dst.to_be_bytes());
        pseudo[9]=6;
        pseudo[10..12].copy_from_slice(&((d.len()-p.ihl) as u16).to_be_bytes());
        let mut wire=Vec::from(pseudo);
        wire.extend_from_slice(&d[p.ihl..]);
        assert_eq!(checksum(&wire),0,"TCP checksum corrupt");
    }
    fn packet(src:u32,dst:u32,sport:u16,dport:u16,flags:u8,data:&[u8])->Vec<u8>{
        let n=40+data.len();let mut d=vec![0u8;n];
        d[0]=0x45;d[2..4].copy_from_slice(&(n as u16).to_be_bytes());
        d[8]=64;d[9]=6;
        d[12..16].copy_from_slice(&src.to_be_bytes());
        d[16..20].copy_from_slice(&dst.to_be_bytes());
        d[20..22].copy_from_slice(&sport.to_be_bytes());
        d[22..24].copy_from_slice(&dport.to_be_bytes());
        d[24..28].copy_from_slice(&0x01234567u32.to_be_bytes());
        d[28..32].copy_from_slice(&0x89abcdefu32.to_be_bytes());
        d[32]=0x50;d[33]=flags;d[34..36].copy_from_slice(&65535u16.to_be_bytes());
        d[40..].copy_from_slice(data);
        let mut pseudo=[0u8;12];
        pseudo[..4].copy_from_slice(&src.to_be_bytes());
        pseudo[4..8].copy_from_slice(&dst.to_be_bytes());
        pseudo[9]=6;
        pseudo[10..12].copy_from_slice(&((n-20) as u16).to_be_bytes());
        let mut all=Vec::from(pseudo);
        all.extend_from_slice(&d[20..]);
        d[36..38].copy_from_slice(&checksum(&all).to_be_bytes());
        let ipcs=checksum(&d[..20]);d[10..12].copy_from_slice(&ipcs.to_be_bytes());
        check_tcp_integrity(&d);d
    }
    #[test]
    fn dns_tcp_nat_in_place_round_trip_addresses_ports_and_checksums(){
        let lease=ip(10,66,0,2);let resolver=ip(8,8,8,8);let synthetic=ip(198,19,7,9);
        for size in [0,1,64,1389,16*1024,65535-40]{
            let mut nat=DirectTcpNat::new_dns(lease,synthetic,46000).unwrap();
            let body=vec![0x7b;size];
            let mut query=packet(lease,resolver,52000,53,TCP_SYN,&body);
            let entry=nat.to_listener_in_place(&mut query).unwrap();
            assert!((DNS_PORT_MIN..=DNS_PORT_MAX).contains(&entry.proxy_port));
            assert_eq!(entry.key.presented,resolver);
            assert_eq!(be32(&query[12..16]),synthetic);
            assert_eq!(be32(&query[16..20]),lease);
            assert_eq!(be16(&query[20..22]),entry.proxy_port);
            assert_eq!(be16(&query[22..24]),46000);
            assert_eq!(&query[40..],body.as_slice());
            check_tcp_integrity(&query);
            assert_eq!(nat.accepted(synthetic,entry.proxy_port),Some(entry));
            assert_eq!(nat.accepted(resolver,entry.proxy_port),None);
            let mut reply=packet(lease,synthetic,46000,entry.proxy_port,TCP_SYN|TCP_ACK,&body);
            assert_eq!(nat.to_app_in_place(&mut reply),Ok(entry));
            assert_eq!(be32(&reply[12..16]),resolver);
            assert_eq!(be32(&reply[16..20]),lease);
            assert_eq!(be16(&reply[20..22]),53);
            assert_eq!(be16(&reply[22..24]),52000);
            assert_eq!(&reply[40..],body.as_slice());
            check_tcp_integrity(&reply);
            assert!(nat.retire(entry.key));
            assert_eq!(nat.len(),0);
        }
    }
    #[test]
    fn dns_tcp_nat_exact_capacity_existing_ticket_and_retirement(){
        let lease=ip(10,66,0,2);let resolver=ip(8,8,8,8);let synthetic=ip(198,19,7,9);
        let mut nat=DirectTcpNat::new_dns(lease,synthetic,46000).unwrap();
        let mut first=None;
        for i in 0..DNS_CAP{
            let mut query=packet(lease,resolver,52000+i as u16,53,TCP_SYN,&[]);
            let e=nat.to_listener_in_place(&mut query).unwrap();
            if i==0{first=Some(e)}
        }
        let e=first.unwrap();
        assert_eq!(nat.len(),DNS_CAP);
        let mut extra=packet(lease,resolver,53000,53,TCP_SYN,&[]);
        let unchanged=extra.clone();
        assert_eq!(nat.to_listener_in_place(&mut extra),Err(TcpNatError::Capacity));
        assert_eq!(extra,unchanged);
        let mut existing=packet(lease,resolver,52000,53,TCP_ACK,&[]);
        assert_eq!(nat.to_listener_in_place(&mut existing),Ok(e));
        assert!(nat.retire(e.key));
        assert!(nat.to_listener_in_place(&mut extra).is_ok());
        assert_eq!(nat.len(),DNS_CAP);
    }
    #[test]
    fn dns_tcp_nat_misses_do_not_mutate_or_admit(){
        let lease=ip(10,66,0,2);let resolver=ip(8,8,8,8);let synthetic=ip(198,19,7,9);
        let mut nat=DirectTcpNat::new_dns(lease,synthetic,46000).unwrap();
        let mut data=packet(lease,resolver,52000,53,TCP_ACK,&[]);
        let before=data.clone();
        assert_eq!(nat.to_listener_in_place(&mut data),Err(TcpNatError::NoSyn));
        assert_eq!(data,before);
        assert_eq!(nat.len(),0);
        let mut query=packet(lease,resolver,52000,53,TCP_SYN,&[]);
        let e=nat.to_listener_in_place(&mut query).unwrap();
        for (dst,port,error) in [(synthetic,e.proxy_port+1,TcpNatError::NoAssociation),
                                (lease,e.proxy_port,TcpNatError::WrongReverse)]{
            let mut reply=packet(lease,dst,46000,port,TCP_SYN|TCP_ACK,&[]);
            let before=reply.clone();
            assert_eq!(nat.to_app_in_place(&mut reply),Err(error));
            assert_eq!(reply,before);
        }
        assert_eq!(nat.len(),1);
    }

}
