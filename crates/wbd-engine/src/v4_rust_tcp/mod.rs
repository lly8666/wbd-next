//! M0 dual native TCP: shared endpoints and native owner integration.
#![allow(dead_code)]
mod pktkit;
mod ipv4;
mod flow;
#[cfg(any(target_os="linux",target_os="android"))]
pub(crate) mod native_attempt_fence;
#[cfg(any(target_os="linux",target_os="android",target_os="windows"))]
pub(crate) mod delayed_retrans;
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
        #[cfg(all(feature="m0_v4_probe",target_os="windows"))]
        crate::v4_rust_tcp::monitor::record(|| {
            $(let $name=$value;)*
            move || eprintln!($fmt,$($name),*)
        });
        #[cfg(all(feature="m0_v4_probe",not(target_os="windows")))]
        eprintln!($fmt,$($value),*);
    }};
}
pub(crate) use probe_record;
// H3285: an imported process environment is not permission for a product
// binary to enter the causal ACK experiment. The measurement build itself
// must explicitly include the test-only feature. Only documented experimental modes are accepted.
fn ack_probe_choice(probe_build:bool,value:Option<&std::ffi::OsStr>)->Option<&std::ffi::OsStr>{
    if !probe_build{return None}
    value.filter(|v|matches!(v.to_str(),Some("1"|"2"|"3"|"4"|"8")))
}
pub(crate) fn m0_ack_probe_mode()->Option<std::ffi::OsString>{
    if !cfg!(feature="m0_v4_probe"){return None}
    let value=std::env::var_os("WBD_M0_ACK_PROBE");
    ack_probe_choice(true,value.as_deref()).map(std::ffi::OsStr::to_os_string)
}
pub(crate) fn m0_ack_probe_enabled()->bool{m0_ack_probe_mode().is_some()}
pub(crate) fn m0_ack_probe_port()->Option<u16>{
    if !m0_ack_probe_enabled(){return None}
    std::env::var("WBD_M0_ACK_PROBE_PORT").ok().and_then(|s|s.parse().ok())
}
#[cfg(test)]
#[test]
fn h3285_ack_measurement_requires_probe_build_and_explicit_nonzero(){
    use std::ffi::OsStr;
    for v in [None,Some(OsStr::new("")),Some(OsStr::new("0")),Some(OsStr::new("2")),Some(OsStr::new("4")),Some(OsStr::new("8"))]{
        assert_eq!(ack_probe_choice(false,v),None);
    }
    assert_eq!(ack_probe_choice(true,None),None);
    assert_eq!(ack_probe_choice(true,Some(OsStr::new("0"))),None);
    assert_eq!(ack_probe_choice(true,Some(OsStr::new(""))),None);
    for v in ["off","OFF","false","False","no"," "," 2","2 ","unknown","7"]{assert_eq!(ack_probe_choice(true,Some(OsStr::new(v))),None);}
    for v in ["1","2","3","4","8"]{assert_eq!(ack_probe_choice(true,Some(OsStr::new(v))),Some(OsStr::new(v)));}
    if !cfg!(feature="m0_v4_probe"){
        // Release builder deliberately supplies an inherited probe value to
        // this single isolated test; actual product access must ignore it.
        assert!(!m0_ack_probe_enabled());assert!(m0_ack_probe_port().is_none());
    }
}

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
    pub(crate) retrans: Vec<usize>,
}

impl Segments {
    fn from_conn(conn: &mut Conn, packets: Vec<Vec<u8>>) -> Self {
        let ecn = conn.ecn_marks(&packets);
        let retrans = conn.take_retrans_marks(&packets);
        Self { packets, ecn, retrans }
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

 // Actual owner retirement only. Keeping 2x the live elements (and a
 // small floor) makes each O(n) rehash amortized over many removals;
 // the normal small/persistent-flow path never reallocates here.
 pub(super) fn shrink_retired_flow_map<K: Eq + std::hash::Hash,V,S: std::hash::BuildHasher>(
     map:&mut std::collections::HashMap<K,V,S>
 ){
     let capacity=map.capacity();
     let live=map.len();
     if (capacity>=4096&&live<=capacity/4)||(capacity>=1024&&live<=64){
         map.shrink_to(live.saturating_mul(2).max(256));
         let after=map.capacity();
         if after<capacity{eprintln!("H3370_TCP_FLOW_MAP_RECLAIM live={} capacity_before={} capacity_after={} value_bytes={}",live,capacity,after,std::mem::size_of::<V>());}
     }
 }

#[cfg(test)]
mod tests {
    use super::*;
    use super::pktkit::vtcp::{ConnConfig, Segment};

    #[test]
    fn h3367_retired_flow_map_shrinks_only_at_low_water_and_preserves_live_values(){
        let mut map=std::collections::HashMap::new();
        for i in 0..8192u32{map.insert(i,[i;256]);}
        let peak=map.capacity();
        assert!(peak>=4096);
        // An ordinary removal above low water must not rehash.
        map.remove(&0);
        let before=map.capacity();
        shrink_retired_flow_map(&mut map);
        assert_eq!(map.capacity(),before);
        for i in 1..7900u32{
            assert!(map.remove(&i).is_some());
            shrink_retired_flow_map(&mut map);
        }
        assert!(map.capacity()<peak/2);
        assert_eq!(map.len(),292);
        for i in 7900..8192u32{assert_eq!(map.get(&i),Some(&[i;256]));}
        for i in 8192..8300u32{map.insert(i,[i;256]);}
        // HashMap's reported spare capacity can change when an insert
        // reuses a deleted bucket; do not treat that as a reallocation.
        assert!(map.capacity()<peak/2);
        assert_eq!(map.len(),400);
        // An almost-empty formerly large map must not pin the last
        // multi-megabyte tier just below the ordinary large-map trigger.
        for i in 7900..8258u32{
            assert!(map.remove(&i).is_some());
            shrink_retired_flow_map(&mut map);
        }
        assert_eq!(map.len(),42);
        assert!(map.capacity()<=512);
        for i in 8258..8300u32{assert_eq!(map.get(&i),Some(&[i;256]));}
    }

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
