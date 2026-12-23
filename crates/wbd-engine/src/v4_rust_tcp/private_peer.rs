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

    fn new(lease: Ipv4Addr, enabled: bool) -> Self {
        Self((enabled && Self::in_lan(lease)).then_some(lease))
    }

    fn in_lan(ip: Ipv4Addr) -> bool {
        let [a, b, c, d] = ip.octets();
        a == 10 && (b == 66 || b == 67) && (b, c, d) != (66, 0, 0)
            && (b, c, d) != (67, 255, 255)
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
        assert!(owner.local(&local_wire).unwrap().is_none());
        let regular = syn("10.66.53.72:41003","192.0.2.1:8080");
        let regular_wire = ipv4::encode(regular.tuple,regular.segment.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        assert!(owner.local(&regular_wire).unwrap().is_some());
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
