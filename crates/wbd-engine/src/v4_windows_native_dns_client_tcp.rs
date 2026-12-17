//! PLAN029 genuine original Windows app TCP/53: one already-owned kernel
//! Direct TCP listener supplies the stream. DNS QNAME is determined only
//! after bounded TCP length-prefix framing. The one original Rust TX owner
//! polls one client and one nonblocking single-endpoint upstream per quantum;
//! NO per-query thread, Go packet pump, extra Wintun reader, or fallback.
use std::io::{Read,Write,ErrorKind};
use std::net::{Ipv4Addr,TcpStream,Shutdown};
use crate::v4_client_split::DnsEgress;
use crate::v4_client_split_wire::dns_tcp_ingress::{
    TcpClientDnsAssembler,TcpClientDnsQuestion,
};
use crate::v4_client_dns_answer::{extract_a,DnsAnswerStatus};
use crate::v4_client_dns_wire::synthesize_cn_nodata;
use crate::v4_windows_native_dns_tcp::{TcpDnsFallback,TcpDnsPoll};
use crate::v4_windows_native_dns_direct::plain_dns;

const CLIENT_TCP_DNS_LIMIT:usize=2048-42;
const CLIENT_TCP_DNS_DEADLINE_MS:u64=5_000;
#[derive(Clone,Copy)]
pub(crate) struct NativeTcpDnsEndpoints{
    pub physical:Ipv4Addr,
    pub physical_ifindex:u32,
    pub lease:Ipv4Addr,
    pub wintun_ifindex:u32,
    pub direct:Ipv4Addr,
    pub tunnel:Ipv4Addr,
}
impl NativeTcpDnsEndpoints{
    pub fn valid(self)->bool{
        self.physical_ifindex!=0&&self.wintun_ifindex!=0&&
        self.physical!=self.lease&&!self.lease.is_unspecified()&&
        !self.direct.is_unspecified()&&!self.tunnel.is_unspecified()
    }
}
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub(crate) struct ClientDnsTcpTick{
    pub finished:bool,
    // Exact source port from an owned Wintun-bound tunnel DNS TCP socket,
    // installed by the TX owner before its subsequent Wintun drain quantum.
    pub new_tunnel_port:Option<u16>,
}
enum Phase{
    Reading(TcpClientDnsAssembler),
    Upstream{ticket:TcpClientDnsQuestion,tcp:TcpDnsFallback},
    Sending{bytes:Vec<u8>,sent:usize},
    Closed,
}
pub(crate) struct ClientDnsTcp{
    client:TcpStream,
    phase:Phase,
    deadline_ms:u64,
}
fn checked_client_reply(q:&TcpClientDnsQuestion,raw:&[u8])->Option<Vec<u8>>{
    let resolved=extract_a(raw,q.original_id,&q.qname,q.qtype).ok()?;
    if resolved.status==DnsAnswerStatus::Truncated{return None}
    Some(raw.to_vec())
}
fn tcp_frame(wire:&[u8])->Option<Vec<u8>>{
    if !(12..=CLIENT_TCP_DNS_LIMIT).contains(&wire.len()){return None}
    let mut v=Vec::with_capacity(wire.len()+2);
    v.extend_from_slice(&(wire.len() as u16).to_be_bytes());
    v.extend_from_slice(wire);
    Some(v)
}
impl ClientDnsTcp{
    pub fn new(client:TcpStream,now_ms:u64)->Result<Self,()>{
        client.set_nonblocking(true).map_err(|_|())?;
        Ok(Self{client,phase:Phase::Reading(TcpClientDnsAssembler::new()),
            deadline_ms:now_ms.saturating_add(CLIENT_TCP_DNS_DEADLINE_MS)})
    }
    fn response(&mut self,wire:Vec<u8>)->Result<(),()>{
        self.phase=Phase::Sending{bytes:tcp_frame(&wire).ok_or(())?,sent:0};
        Ok(())
    }
    /// At most one nonblocking kernel read/write or one upstream poll in
    /// each owner round-robin quantum. A timeout fails just this stream;
    /// never block an existing Direct TCP relay or ordinary Tunnel DATA.
    pub fn step<F>(&mut self,now_ms:u64,ep:NativeTcpDnsEndpoints,
        route:&F,tunnel_slot_free:bool)
        ->Result<ClientDnsTcpTick,()>
        where F:Fn(&str)->Option<DnsEgress>
    {
        if !ep.valid(){return Err(())}
        let mut result=ClientDnsTcpTick::default();
        if now_ms>=self.deadline_ms{
            let pending=std::mem::replace(&mut self.phase,Phase::Closed);
            match pending{
                Phase::Upstream{ticket,..}=>{
                    let wire=plain_dns(ticket.original_id,&ticket.qname,
                        ticket.qtype,2).ok_or(())?;
                    self.response(wire)?;
                },
                Phase::Sending{..}|Phase::Reading(..)|Phase::Closed=>{
                    return Err(())
                },
            }
        }
        let current=std::mem::replace(&mut self.phase,Phase::Closed);
        match current{
            Phase::Reading(mut parse)=>{
                let mut buf=[0u8;CLIENT_TCP_DNS_LIMIT+2];
                let finished=match self.client.read(&mut buf){
                    Ok(0)=>return Err(()),
                    Ok(n)=>parse.ingest(&buf[..n]).map_err(|_|())?,
                    Err(e) if matches!(e.kind(),ErrorKind::WouldBlock|ErrorKind::Interrupted)=>{
                        self.phase=Phase::Reading(parse);return Ok(result)
                    },
                    Err(_)=>return Err(()),
                };
                let Some(q)=finished else{
                    self.phase=Phase::Reading(parse);return Ok(result)
                };
                let Some(lane)=route(&q.qname)else{return Err(())};
                if q.qtype==28{
                    self.response(synthesize_cn_nodata(q.original_id,
                        &q.qname,q.qtype,false).map_err(|_|())?)?;
                    return Ok(result)
                }
                if lane==DnsEgress::Tunnel&&!tunnel_slot_free{
                    self.response(plain_dns(q.original_id,&q.qname,
                        q.qtype,2).ok_or(())?)?;
                    return Ok(result)
                }
                let (source,ifindex,target)=if lane==DnsEgress::Tunnel{
                    (ep.lease,ep.wintun_ifindex,ep.tunnel)
                }else{
                    // No wildcard IPv4 bind on an IPv6-only underlay.
                    if ep.physical.is_unspecified(){return Err(())}
                    (ep.physical,ep.physical_ifindex,ep.direct)
                };
                match TcpDnsFallback::start(source,ifindex,target,&q.wire){
                    Ok(tcp)=>{
                        if lane==DnsEgress::Tunnel{
                            let p=tcp.source_port().ok_or(())?;
                            result.new_tunnel_port=Some(p);
                        }
                        self.phase=Phase::Upstream{ticket:q,tcp};
                    },
                    Err(())=>{
                        self.response(plain_dns(q.original_id,&q.qname,
                            q.qtype,2).ok_or(())?)?;
                    },
                };
            },
            Phase::Upstream{ticket,mut tcp}=>{
                match tcp.poll(){
                    TcpDnsPoll::Pending=>{
                        self.phase=Phase::Upstream{ticket,tcp}
                    },
                    TcpDnsPoll::Failed=>{
                        self.response(plain_dns(ticket.original_id,&ticket.qname,
                            ticket.qtype,2).ok_or(())?)?;
                    },
                    TcpDnsPoll::Answer(reply)=>{
                        let wire=checked_client_reply(&ticket,&reply)
                            .or_else(||plain_dns(ticket.original_id,&ticket.qname,ticket.qtype,2))
                            .ok_or(())?;
                        self.response(wire)?;
                    },
                }
            },
            Phase::Sending{bytes,mut sent}=>{
                match self.client.write(&bytes[sent..]){
                    Ok(0)=>return Err(()),
                    Ok(n)=>sent+=n,
                    Err(e) if matches!(e.kind(),ErrorKind::WouldBlock|ErrorKind::Interrupted)=>{},
                    Err(_)=>return Err(()),
                }
                if sent==bytes.len(){
                    let _=self.client.shutdown(Shutdown::Write);
                    self.phase=Phase::Closed;
                    result.finished=true;
                }else{
                    self.phase=Phase::Sending{bytes,sent};
                }
            },
            Phase::Closed=>result.finished=true,
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn plan029_app_dns_tcp_framing_cap_and_two_pinned_upstream_sources(){
        assert!(tcp_frame(&[0u8;12]).is_some());
        assert!(tcp_frame(&vec![0u8;CLIENT_TCP_DNS_LIMIT+1]).is_none());
        assert!(!NativeTcpDnsEndpoints{physical:Ipv4Addr::new(10,1,2,3),
            physical_ifindex:14,lease:Ipv4Addr::new(10,66,0,2),
            wintun_ifindex:0,direct:Ipv4Addr::new(223,5,5,5),
            tunnel:Ipv4Addr::new(1,1,1,1)}.valid());
    }
    #[test]
    fn plan029_dns_tcp_same_ip_two_directions_are_distinct_by_bound_interface(){
        assert!(NativeTcpDnsEndpoints{
            physical:Ipv4Addr::new(10,1,0,7),physical_ifindex:19,
            lease:Ipv4Addr::new(10,66,0,2),wintun_ifindex:25,
            direct:Ipv4Addr::new(1,1,1,1),
            tunnel:Ipv4Addr::new(1,1,1,1)}.valid());
    }
    #[test]
    fn plan029b_ordinary_cn_tcp53_keeps_validated_real_a_and_ttl(){
        let question=TcpClientDnsQuestion{wire:vec![],
            original_id:0x6601,qname:"cn.example".into(),qtype:1};
        let mut raw=vec![0u8;12];
        raw[..2].copy_from_slice(&0x6601u16.to_be_bytes());
        raw[2..4].copy_from_slice(&0x8180u16.to_be_bytes());
        raw[4..6].copy_from_slice(&1u16.to_be_bytes());
        raw[6..8].copy_from_slice(&1u16.to_be_bytes());
        raw.extend_from_slice(&[2,b'c',b'n',7,b'e',b'x',b'a',b'm',
                                b'p',b'l',b'e',0,0,1,0,1]);
        raw.extend_from_slice(&[0xc0,0x0c,0,1,0,1,0,0,0,2,0,4,
                                198,51,100,23]);
        let reply=checked_client_reply(&question,&raw).expect("real CN A preserved on original TCP53");
        assert_eq!(reply,raw,"no FakeIP, CNAME/TTL/flags unchanged");
        // An upstream answer for a different original transaction may not
        // be admitted as a local A merely because qname matches.
        raw[1]=0x02;
        assert!(checked_client_reply(&question,&raw).is_none());
    }
}
