//! Ordinary IPv4/TCP over the existing protected, authorized private LAN.
use super::ipv4::Packet;
use std::net::Ipv4Addr;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PrivatePeerTcp(Option<Ipv4Addr>);

impl PrivatePeerTcp {
    pub(crate) fn configured(lease: [u8; 4]) -> Self {
        let enabled = std::env::var_os("WBD_PRIVATE_PEER_TCP")
            .as_deref()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|mode| matches!(mode, "1" | "auto"));
        Self::new(Ipv4Addr::from(lease), enabled)
    }

    pub(super) fn new(lease: Ipv4Addr, enabled: bool) -> Self {
        Self((enabled && Self::in_lan(lease)).then_some(lease))
    }

    fn in_lan(ip: Ipv4Addr) -> bool {
        let [a, b, c, d] = ip.octets();
        a == 10 && (b == 66 || b == 67) && (b, c, d) != (66, 0, 0)
            && (b, c, d) != (67, 255, 255)
    }

    // The authenticated private-LAN passthrough has always delegated the
    // final TCP validation to the OS; fragmented TCP has no independently
    // valid transport checksum until reassembly. Admit ONLY valid IPv4
    // fragment geometry for this exact existing authorized private peer.
    // Never create a Rust TCP flow or bypass a non-private TCP proxy.
    fn fragment_endpoints(packet:&[u8])->Option<(Ipv4Addr,Ipv4Addr)>{
        if packet.len()<20||packet.len()>65535||packet[0]>>4!=4||packet[9]!=6||
            usize::from(u16::from_be_bytes([packet[2],packet[3]]))!=packet.len()||packet[8]==0{return None}
        let h=usize::from(packet[0]&15)*4;
        if !(20..=60).contains(&h)||h>=packet.len(){return None}
        let flags=u16::from_be_bytes([packet[6],packet[7]]);
        if flags&0xc000!=0||flags&0x3fff==0{return None}
        let offset=usize::from(flags&0x1fff)*8;
        let n=packet.len()-h;
        if (flags&0x2000!=0&&n%8!=0)||offset+n>65535-20{return None}
        let mut sum=packet[..h].chunks_exact(2).map(|w|u32::from(u16::from_be_bytes([w[0],w[1]]))).sum::<u32>();
        while sum>>16!=0{sum=(sum&65535)+(sum>>16)}
        if sum!=65535{return None}
        let mut at=20;
        while at<h{
            let kind=packet[at];
            if kind==0{break}
            if kind==1{at+=1;continue}
            if at+1>=h{return None}
            let len=usize::from(packet[at+1]);
            if len<2||at+len>h||(offset!=0&&kind&0x80==0){return None}
            at+=len;
        }
        Some((Ipv4Addr::new(packet[12],packet[13],packet[14],packet[15]),
              Ipv4Addr::new(packet[16],packet[17],packet[18],packet[19])))
    }
    pub(super) fn from_client_fragment(self,packet:&[u8])->bool{
        self.0.is_some_and(|own|Self::fragment_endpoints(packet)
            .is_some_and(|(src,dst)|src==own&&dst!=own&&Self::in_lan(dst)))
    }
    pub(super) fn to_client_fragment(self,packet:&[u8])->bool{
        self.0.is_some_and(|own|Self::fragment_endpoints(packet)
            .is_some_and(|(src,dst)|dst==own&&src!=own&&Self::in_lan(src)))
    }

    // Before interpreting a private Middle-pair marker, only exclude
    // anything with the already authorized raw-private address geometry.
    // This is NOT packet acceptance: a malformed/truncated TCP frame with
    // those endpoints must remain untouched for the original full parser
    // (and its checksum/fragment/authorization checks). No full payload
    // checksum or clone is needed merely to decline speculative dedup.
    // Ordinary unmarked ingress does not call this helper.
    pub(crate) fn pair_passthrough(self, packet:&[u8], server:bool)->bool{
        let Some(own)=self.0 else{return false};
        if packet.len()<20||packet[0]>>4!=4||packet[9]!=6{return false}
        let src=Ipv4Addr::new(packet[12],packet[13],packet[14],packet[15]);
        let dst=Ipv4Addr::new(packet[16],packet[17],packet[18],packet[19]);
        if server{src==own&&dst!=own&&Self::in_lan(dst)}
        else{dst==own&&src!=own&&Self::in_lan(src)}
    }
    #[cfg(test)]
    pub(crate) fn pair_test_private(lease:[u8;4])->Self{
        Self::new(lease.into(),true)
    }

    /// Exact validated source and a different address in the dedicated /15.
    /// The caller already validated the full IPv4/TCP packet.
    pub(super) fn from_client(self, packet: &Packet) -> bool {
        self.0.is_some_and(|ip| {
            *packet.tuple.src.ip() == ip
                && *packet.tuple.dst.ip() != ip
                && Self::in_lan(*packet.tuple.dst.ip())
        })
    }

    /// Only the locally installed, authorized /32 may receive peer TCP.
    pub(super) fn to_client(self, packet: &Packet) -> bool {
        self.0.is_some_and(|ip| {
            *packet.tuple.dst.ip() == ip
                && *packet.tuple.src.ip() != ip
                && Self::in_lan(*packet.tuple.src.ip())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4_rust_tcp::{
        ipv4::{self, Tuple},
        pktkit::vtcp::{ecn::IpEcn, flags, Segment},
    };

    fn syn(src: &str, dst: &str) -> Packet {
        let tuple = Tuple { src: src.parse().unwrap(), dst: dst.parse().unwrap() };
        let segment = Segment { src_port: tuple.src.port(), dst_port: tuple.dst.port(),
            seq: 18, flags: flags::SYN, ..Segment::default() };
        Packet::parse(&ipv4::encode(tuple, segment.marshal(), IpEcn::NOT_ECT, 1300).unwrap())
            .unwrap().unwrap()
    }

    #[test]
    fn h3302_pair_private_exclusion_is_cheap_and_conservative(){
        fn wire(src:&str,dst:&str)->Vec<u8>{
            let tuple=Tuple{src:src.parse().unwrap(),dst:dst.parse().unwrap()};
            let seg=Segment{src_port:tuple.src.port(),dst_port:tuple.dst.port(),seq:12,
                flags:flags::ACK,payload:vec![1,2,3],..Default::default()};
            ipv4::encode(tuple,seg.marshal(),IpEcn::NOT_ECT,1300).unwrap()
        }
        let own=[10,66,0,2];
        let p=PrivatePeerTcp::pair_test_private(own);
        let out=wire("10.66.0.2:41000","10.67.0.3:443");
        let inc=wire("10.67.0.3:443","10.66.0.2:41000");
        assert!(p.pair_passthrough(&out,true));assert!(!p.pair_passthrough(&out,false));
        assert!(p.pair_passthrough(&inc,false));assert!(!p.pair_passthrough(&inc,true));
        assert!(p.from_client(&Packet::parse(&out).unwrap().unwrap()));
        assert!(p.to_client(&Packet::parse(&inc).unwrap().unwrap()));
        assert!(!PrivatePeerTcp::default().pair_passthrough(&out,true));
        assert!(!PrivatePeerTcp::pair_test_private([192,0,2,1]).pair_passthrough(&out,true));
        for frame in [
            wire("10.66.0.2:41000","192.0.2.1:443"),
            wire("10.66.0.4:41000","10.67.0.3:443"),
            wire("10.66.0.2:41000","10.66.0.2:443"),
            wire("10.66.0.2:41000","10.67.255.255:443"),
            wire("10.66.0.2:41000","10.66.0.0:443"),
        ]{assert!(!p.pair_passthrough(&frame,true));}
        // These are address exclusions, not acceptance. Old parser must
        // reject bad checksum, short TCP header or bad IPv4 geometry.
        let mut bad=out.clone();*bad.last_mut().unwrap()^=1;
        assert!(p.pair_passthrough(&bad,true));assert!(Packet::parse(&bad).is_err());
        assert!(p.pair_passthrough(&out[..20],true));assert!(Packet::parse(&out[..20]).is_err());
        assert!(!p.pair_passthrough(&out[..19],true));
        bad=out.clone();bad[0]=0x44;
        assert!(p.pair_passthrough(&bad,true));assert!(Packet::parse(&bad).is_err());
        bad=out.clone();bad[0]=0x65;assert!(!p.pair_passthrough(&bad,true));
        bad=out.clone();bad[9]=17;assert!(!p.pair_passthrough(&bad,true));
    }

    #[test]
    fn private_peer_tcp_hands_the_exact_syn_to_the_os_only_when_enabled() {
        use crate::v4_rust_tcp::client_owner::ClientOwner;
        let mut owner = ClientOwner::new(1300, 1300);
        let local = "10.66.53.72".parse::<Ipv4Addr>().unwrap();
        let (src,dst) = ("10.67.0.42:41000".parse().unwrap(),"10.66.53.72:8080".parse().unwrap());
        let m = Segment { src_port:41000,dst_port:8080,seq:18,flags:flags::SYN,..Segment::default() };
        let wire = ipv4::encode(Tuple{src,dst},m.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        let disabled = owner.middle(&wire).unwrap();
        assert!(disabled.local.is_empty());
        assert_eq!(disabled.tunnel.len(),1);

        owner.set_private_peer(PrivatePeerTcp::new(local,true));
        let enabled = owner.middle(&wire).unwrap();
        assert_eq!(enabled.local,[wire]);
        assert!(enabled.tunnel.is_empty());

        let local_syn = syn("10.66.53.72:41002","10.67.0.42:8080");
        let local_wire = ipv4::encode(local_syn.tuple,local_syn.segment.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        assert!(owner.private_local_allowed(&local_wire));
        assert!(owner.local(&local_wire).unwrap().is_none());
        let regular = syn("10.66.53.72:41003","192.0.2.1:8080");
        let regular_wire = ipv4::encode(regular.tuple,regular.segment.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        assert!(!owner.private_local_allowed(&regular_wire));
        assert!(owner.local(&regular_wire).unwrap().is_some());
    }

    #[test]
    fn h3281_private_fragment_exact_lease_and_no_public_proxy_bypass(){
        use crate::v4_rust_tcp::client_owner::ClientOwner;
        fn fragment(src:[u8;4],dst:[u8;4],flags:u16,n:usize)->Vec<u8>{
            let mut p=vec![0u8;20+n];p[0]=0x45;p[8]=64;p[9]=6;
            p[2..4].copy_from_slice(&((20+n) as u16).to_be_bytes());
            p[4..6].copy_from_slice(&123u16.to_be_bytes());
            p[6..8].copy_from_slice(&flags.to_be_bytes());
            p[12..16].copy_from_slice(&src);p[16..20].copy_from_slice(&dst);
            let mut s=p[..20].chunks_exact(2).map(|x|u32::from(u16::from_be_bytes([x[0],x[1]]))).sum::<u32>();
            while s>>16!=0{s=(s&65535)+(s>>16)}
            p[10..12].copy_from_slice(&(!(s as u16)).to_be_bytes());p
        }
        let own=[10,66,0,2];let peer=[10,67,0,3];let wan=[192,0,2,5];
        let policy=PrivatePeerTcp::new(own.into(),true);
        let mut c=ClientOwner::new(1300,1300);c.set_private_peer(policy);
        let first=fragment(own,peer,0x2000,24);
        let tail=fragment(peer,own,3,7); // <40 bytes: no TCP header to parse.
        assert!(policy.from_client_fragment(&first));
        assert!(policy.to_client_fragment(&tail));
        assert!(c.private_local_allowed(&first));
        assert!(!c.private_local_allowed(&tail));
        assert!(!c.private_local_allowed(&fragment(own,wan,0x2000,24)));
        assert!(c.local(&first).unwrap().is_none());
        assert_eq!(c.middle(&tail).unwrap().local,[tail.clone()]);
        let mut ready=std::collections::VecDeque::from([tail.clone(),tail.clone()]);
        let (out,n,e)=c.middle_ready_run(&mut ready,32,32);
        assert_eq!((n,e),(1,0));assert_eq!(out.local,[tail.clone()]);
        assert!(c.local(&fragment(own,wan,0x2000,24)).is_err());
        assert!(c.middle(&fragment(wan,own,3,7)).is_err());
        assert!(c.middle(&fragment(peer,[10,66,0,4],3,7)).is_err());
        assert!(c.local(&fragment([10,66,0,4],peer,0x2000,24)).is_err());
        assert!(c.middle(&fragment(peer,own,0x6001,8)).is_err());
        assert!(c.middle(&fragment(peer,own,0x2001,7)).is_err());
        assert!(c.middle(&fragment(peer,own,0x1fff,8)).is_err());
        let mut bad=tail.clone();bad[10]^=1;assert!(c.middle(&bad).is_err());
        let mut disabled=ClientOwner::new(1300,1300);
        assert!(disabled.middle(&tail).is_err());assert!(disabled.local(&first).is_err());
    }

    #[test]
    fn h3302_private_peer_pair_guard_uses_exact_existing_policy(){
        let own="10.66.53.72".parse::<Ipv4Addr>().unwrap();
        let policy=PrivatePeerTcp::new(own,true);
        let a=syn("10.66.53.72:41000","10.67.0.42:8080");
        let b=syn("10.67.0.42:8080","10.66.53.72:41000");
        let unrelated=syn("10.67.0.42:8080","10.66.53.73:41000");
        let wire=|p:&Packet|ipv4::encode(p.tuple,p.segment.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        assert!(policy.pair_passthrough(&wire(&a),true));
        assert!(policy.pair_passthrough(&wire(&b),false));
        assert!(!policy.pair_passthrough(&wire(&a),false));
        assert!(!policy.pair_passthrough(&wire(&unrelated),false));
        assert!(!PrivatePeerTcp::new(own,false).pair_passthrough(&wire(&a),true));
    }
    #[test]
    fn only_explicit_private_peer_packets_to_and_from_the_leased_host() {
        let own = "10.66.53.72".parse().unwrap();
        let a_to_b = syn("10.66.53.72:41000", "10.67.0.42:8080");
        let b_to_a = syn("10.67.0.42:41000", "10.66.53.72:8080");
        let wan = syn("192.0.2.1:41000", "10.66.53.72:8080");
        let unrelated = syn("10.67.0.42:41000", "10.66.53.73:8080");
        let policy = PrivatePeerTcp::new(own, true);
        assert!(policy.from_client(&a_to_b));
        assert!(policy.to_client(&b_to_a));
        assert!(!policy.from_client(&b_to_a));
        assert!(!policy.to_client(&wan));
        assert!(!policy.to_client(&unrelated));
        assert!(!PrivatePeerTcp::new(own,false).from_client(&a_to_b));
        assert!(!PrivatePeerTcp::new(own,false).to_client(&b_to_a));
    }
}
