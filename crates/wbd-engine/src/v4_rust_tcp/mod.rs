//! M0 dual native TCP: shared endpoints and native owner integration.
#![allow(dead_code)]
mod pktkit;
mod ipv4;
mod flow;
#[cfg(any(target_os="linux",target_os="android"))]
pub(crate) mod native_attempt_fence;
#[cfg(all(target_os="linux",feature="m0_v4_probe"))]
pub(crate) mod head_trace;
pub(crate) mod client_owner;
pub(crate) mod private_peer;
#[cfg(target_os="windows")]
pub(crate) mod monitor;
#[cfg(target_os="windows")]
pub(crate) mod windows_direct_owner;
// Snapshot expressions are evaluated immediately; only their owned values
// survive the turn. Linux retains the historical research sink.
macro_rules! probe_record {
    ($fmt:literal, $($name:ident=$value:expr),* $(,)?) => {{
        #[cfg(target_os="windows")]
        crate::v4_rust_tcp::monitor::record(|| {
            $(let $name=$value;)*
            move || eprintln!($fmt,$($name),*)
        });
        #[cfg(not(target_os="windows"))]
        eprintln!($fmt,$($value),*);
    }};
}
pub(crate) use probe_record;
#[cfg(any(target_os="linux",target_os="android"))]
mod linux_socket;
#[cfg(any(target_os="linux",target_os="android"))]
pub(crate) mod linux_owner;
pub(crate) use flow::ClientOutput;

use pktkit::vtcp::Conn;
use pktkit::vtcp::ecn::IpEcn;

// Temporary M0 research probe: stable sequence selection across the two hosts.
#[cfg(feature="m0_v4_probe")]
pub(crate) fn m0_sack_sample_enabled()->bool{
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ENABLED.get_or_init(||std::env::var_os("WBD_M0_SACK_SAMPLE").as_deref()==Some(std::ffi::OsStr::new("1")))
}
#[cfg(feature="m0_v4_probe")]
pub(crate) fn m0_sack_sample_seq(seq:u32)->bool{
    seq.wrapping_mul(0x9e3779b9).rotate_left(13)&2047==0
}
#[cfg(feature="m0_v4_probe")]
pub(crate) fn m0_trace_enabled()->bool{
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ENABLED.get_or_init(||std::env::var_os("WBD_M0_TRACE_RETRANS").as_deref()==Some(std::ffi::OsStr::new("1")))
}
#[cfg(feature="m0_v4_probe")]
pub(crate) fn m0_trace_seq(seq:u32)->bool{
    seq.wrapping_mul(0x9e3779b9).rotate_left(13)&127==0 && m0_trace_enabled()
}

pub(crate) struct Segments {
    pub(crate) packets: Vec<Vec<u8>>,
    pub(crate) ecn: Vec<IpEcn>,
}

impl Segments {
    fn from_conn(conn: &Conn, packets: Vec<Vec<u8>>) -> Self {
        let ecn = conn.ecn_marks(&packets);
        Self { packets, ecn }
    }
}

/// Transfer only bytes the destination TCP send buffer actually accepts.
/// The caller delivers both outputs; the receiving ring is consumed directly.
/// No extra per-flow relay queue, thread or tunnel retransmission layer.
pub(crate) fn transfer(
    from: &mut Conn,
    to: &mut Conn,
    limit: usize,
) -> (usize, Segments, Segments) {
    let limit = limit.min(to.relay_send_available());
    let mut to_packets = Vec::new();
    let n = from.read_to(limit, |bytes| {
        let (n, packets) = to.write(bytes);
        to_packets = packets;
        Ok(n)
    }).expect("TCP buffer write is infallible");
    let from_packets = from.take_outgoing();
    (n, Segments::from_conn(from, from_packets), Segments::from_conn(to, to_packets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::pktkit::vtcp::{ConnConfig, Segment};

    fn endpoint(local: u16, remote: u16) -> Conn {
        Conn::new(ConnConfig {
            local_port: local,
            remote_port: remote,
            pacing: false,
            nodelay: true,
            autotune: false,
            ..ConnConfig::default()
        })
    }

    fn linked() -> (Conn, Conn) {
        let mut a = endpoint(40000, 80);
        let mut b = endpoint(80, 40000);
        let syn = a.connect();
        let synack = b.accept_syn(&Segment::parse(&syn[0]).unwrap());
        let ack = a.handle_segment(&Segment::parse(&synack[0]).unwrap());
        for p in ack {
            b.handle_segment(&Segment::parse(&p).unwrap());
        }
        assert!(a.is_established() && b.is_established());
        (a, b)
    }

    #[test]
    fn relay_keeps_unaccepted_bytes_then_delivers_exact_payload() {
        let (mut source, mut ingress) = linked();
        let payload = [0x59; 128];
        let (n, packets) = source.write(&payload);
        assert_eq!(n, payload.len());
        for p in packets {
            ingress.handle_segment(&Segment::parse(&p).unwrap());
        }
        assert_eq!(ingress.readable(), payload.len());
        let mut blocked = endpoint(40001, 80);
        assert_eq!(transfer(&mut ingress, &mut blocked, 128).0, 0);
        assert_eq!(ingress.readable(), payload.len());
        let (mut egress, mut sink) = linked();
        let (n, up, down) = transfer(&mut ingress, &mut egress, 128);
        assert_eq!(n, payload.len());
        assert_eq!(up.packets.len(), up.ecn.len());
        assert_eq!(down.packets.len(), down.ecn.len());
        assert_eq!(ingress.readable(), 0);
        for p in down.packets {
            sink.handle_segment(&Segment::parse(&p).unwrap());
        }
        let mut got = [0; 128];
        assert_eq!(sink.read(&mut got), payload.len());
        assert_eq!(got, payload);
    }
}
