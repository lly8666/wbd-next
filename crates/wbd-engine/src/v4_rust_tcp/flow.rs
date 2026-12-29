//! Shared dual-leg business TCP endpoints. The native owner supplies
//! authenticated tunnel packets, TUN packets, socket readiness and deadlines.
//! No autonomous polling loop, second transport, or Go hot-path callback.
use std::{io, io::{Read, Write}, net::{Shutdown, SocketAddr, TcpStream}, time::Instant};
use super::{Segments, transfer, ipv4::{self, Packet, Tuple}};
use super::pktkit::vtcp::{Conn, ConnConfig, CongestionKind, MtuProbing};

// Selected paired Normal profile: local CUBIC, middle BBR1 for measured
// Linux comparison, ACK2, SACK compression, actual native send grants.
const TURN_BYTES: usize = 64 * 1024;
type Packets = Vec<Vec<u8>>;
fn h3299_marker_choice(middle:bool,eligible_platform:bool,value:Option<&std::ffi::OsStr>)->bool{
    middle&&eligible_platform&&matches!(value.and_then(|v|v.to_str()),Some("0"|"1"))
}
#[cfg(test)]
#[test]
fn h3299_middle_marker_cold_explicit_only(){
    use std::ffi::OsStr;
    for v in [None,Some(OsStr::new("")),Some(OsStr::new("off")),Some(OsStr::new("2")),Some(OsStr::new(" 1"))]{assert!(!h3299_marker_choice(true,true,v));}
    for v in [Some(OsStr::new("0")),Some(OsStr::new("1"))]{assert!(h3299_marker_choice(true,true,v));assert!(!h3299_marker_choice(false,true,v));assert!(!h3299_marker_choice(true,false,v));}
}

// Only a cold Windows client owner that actually started H3303 requests
// extra DATA retry provenance. Neither a platform default nor a process
// environment value alone selects marking for an excluded owner.
fn h3303_marker_choice(windows:bool,middle:bool,owner_observing:bool)->bool{
    windows&&middle&&owner_observing
}
#[test]
fn h3303_retry_mark_choice_requires_windows_middle_and_selected_owner(){
    assert!(h3303_marker_choice(true,true,true));
    assert!(!h3303_marker_choice(true,true,false)); // excluded owner
    assert!(!h3303_marker_choice(true,false,true)); // Local leg
    assert!(!h3303_marker_choice(false,true,true)); // non-Windows
}

struct Endpoint {
    tuple: Tuple,
    mtu: u16,
    conn: Conn,
    // Exact indices in the caller's current output vector, drained before
    // it crosses a flow/owner boundary. Empty/disabled makes no allocation.
    retrans: Vec<usize>,
}
impl Endpoint {
    fn new(tuple: Tuple, mtu: u16, cc: CongestionKind, middle: bool) -> io::Result<Self> {
        Self::with_syn_mss(tuple,mtu,cc,middle,None,false)
    }
    fn with_syn_mss(tuple:Tuple,mtu:u16,cc:CongestionKind,middle:bool,syn_advertised_mss:Option<u16>,owner_uplink_marks:bool)->io::Result<Self>{
        // IPv4/TCP options are subtracted from the MSS by pktkit itself.
        let mss = mtu.checked_sub(40).filter(|&v| v >= 64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "inner TCP MTU"))?;
        // Selected research-branch default. Explicit 0 is a laboratory
        // comparison choice, never a runtime fallback or peer negotiation.
        let parity = std::env::var_os("WBD_M0_LINUX_PARITY").as_deref() != Some(std::ffi::OsStr::new("0"));
        // H2586/H2587 frozen selected profile. The old explicit experiment
        // variables remain overrides for historical source comparisons only.
        let selected = |name:&str,default:bool| std::env::var_os(name)
            .map_or(default,|v|v==std::ffi::OsStr::new("1"));
        let max_buf = if parity || middle && std::env::var_os("WBD_M0_TCP_EXPERIMENT").as_deref() == Some(std::ffi::OsStr::new("cap64")) {64 << 20} else {16 << 20};
        let cc = if middle { match std::env::var_os("WBD_M0_MIDDLE_CC").as_deref().and_then(|s|s.to_str()) {
            Some("cubic") => CongestionKind::Cubic,
            Some("bbr1") => CongestionKind::Bbr1,
            Some("bbr3") => CongestionKind::Bbr,
            _ if parity => CongestionKind::Bbr1,
            _ => cc,
        }} else {cc};
        let ack_probe=crate::v4_rust_tcp::m0_ack_probe_mode();
        let quantum_mss=if middle&&parity&&std::env::var_os("WBD_M0_NATIVE_PACE_QUANTUM8").as_deref()==Some(std::ffi::OsStr::new("1")){8}else{32};
        if quantum_mss==8{eprintln!("WBD_M0_TCP_PACE_QUANTUM mss=8");}
        let retrans_experiment=cfg!(any(target_os="linux",target_os="android",target_os="windows"))&&middle&&h3299_marker_choice(middle,true,std::env::var_os("WBD_H3299_DELAYED_MIDDLE_RETRANS").as_deref());
        // The aggregate Windows uplink controller needs the same exact DATA retry
        // provenance, independently of the delayed-copy experiment. No H3299 log
        // or extra transmission is enabled by this mark-only observation.
        let uplink_retry_marks=h3303_marker_choice(cfg!(target_os="windows"),middle,owner_uplink_marks);
        let conn = Conn::new(ConnConfig {
            local_addr: Some(SocketAddr::V4(tuple.src)),
            remote_addr: Some(SocketAddr::V4(tuple.dst)),
            local_port: tuple.src.port(),
            remote_port: tuple.dst.port(),
            mss,
            syn_advertised_mss,
            congestion: cc,
            nodelay: middle || !parity,
            linux_parity: parity,
            send_buf_max: max_buf,
            recv_buf_max: max_buf,
            // Temporary causal experiment: both variants use the same instrumented build.
            middle_ack_three: !parity && middle && ack_probe.as_deref() != Some(std::ffi::OsStr::new("2")),
            middle_ack_ratio:if parity&&middle{
                match ack_probe.as_deref().and_then(|v|v.to_str()){
                    Some("4")=>4,Some("8")=>8,_=>0,
                }
            }else{0},
            middle_ack2_linux: middle && parity && selected("WBD_M0_ACK2_LINUX",true),
            // Explicit lab OFF must override parity for middle only.
            // Unset retains the selected branch defaults; local unchanged.
            middle_sack_compress: if middle {
                match std::env::var_os("WBD_M0_SACK_COMPRESS").as_deref().and_then(|s|s.to_str()) {
                    Some("0")=>false, Some("1")=>true, _=>parity,
                }
            } else { parity },
            middle_sack_rotate: middle && std::env::var_os("WBD_M0_SACK_ROTATE").as_deref()==Some(std::ffi::OsStr::new("1")),
            middle_sack_sample: middle && cfg!(feature="m0_v4_probe") && std::env::var_os("WBD_M0_SACK_SAMPLE").as_deref()==Some(std::ffi::OsStr::new("1")),
            middle_sack_linux: middle && selected("WBD_M0_SACK_LINUX",parity),
            middle_sack_no_reregister: middle && selected("WBD_M0_SACK_NO_REREGISTER",parity),
            middle_paws_disordered_ack: middle && parity && selected("WBD_M0_PAWS_DISORDERED_ACK",true),
            native_owner_turn: parity,
            // One product Middle BBR1 recovery policy, independent of
            // carrier, FEC, direction and platform. Historical OFF/numbered
            // selectors and head-only experiments use frozen source binaries.
            middle_recovery: middle && parity && matches!(cc,CongestionKind::Bbr1),
            middle_retrans_marks:retrans_experiment||uplink_retry_marks,
            middle_retrans_log:retrans_experiment,
            rack_keep_reo_window:middle&&parity&&std::env::var_os("WBD_M0_RACK_KEEP_WINDOW").as_deref()==Some(std::ffi::OsStr::new("1")),
            native_pace_quantum_mss:quantum_mss,
            native_feedback_mode:if middle&&parity&&matches!(cc,CongestionKind::Bbr1|CongestionKind::Bbr){
                match std::env::var_os("WBD_M0_NATIVE_FEEDBACK").as_deref().and_then(|s|s.to_str()){
                    Some("service")=>2,
                    _=>0,
                }
            }else{0},
            // Selected paired research default; explicit 0 retains the old admission.
            relay_pending_limit:if parity&&std::env::var_os("WBD_M0_RELAY_PENDING_CREDIT").as_deref()!=Some(std::ffi::OsStr::new("0")){Some(2*TURN_BYTES)}else{None},
            // H2644: existing per-flow Middle pacing in both directions, not an outer wire limit.
            native_pace_ceiling:if middle&&parity{
                match std::env::var_os("WBD_M0_NATIVE_PACE_MBPS").as_deref().and_then(|s|s.to_str()){
                    Some("500")=>Some(62_500_000),
                    Some("400")=>Some(50_000_000),
                    Some("160")=>Some(20_000_000),
                    Some("80")=>Some(10_000_000),
                    Some("0")=>None,
                    _ if std::env::var_os("WBD_M0_NATIVE_PACE80").as_deref()==Some(std::ffi::OsStr::new("1"))=>Some(10_000_000),
                    None=>Some(62_500_000),
                    _=>None,
                }
            }else{None},
            gentle_bbr1_startup:middle&&parity&&std::env::var_os("WBD_M0_BBR1_STARTUP15").as_deref()==Some(std::ffi::OsStr::new("1")),
            bbr_initial_pacing_rate:if middle&&((matches!(cc,CongestionKind::Bbr1)&&selected("WBD_M0_BBR1_INITIAL_600M",parity))||(matches!(cc,CongestionKind::Bbr)&&std::env::var_os("WBD_M0_BBR3_INITIAL_600M").as_deref()==Some(std::ffi::OsStr::new("1")))){Some(75_000_000)}else{None},
            native_bounded_pacing: parity || std::env::var_os("WBD_M0_BOUNDED_PACE").as_deref() == Some(std::ffi::OsStr::new("1")),
            mtu_probing: MtuProbing::Off,
            ..ConnConfig::default()
        });
        Ok(Self { tuple, mtu, conn, retrans:Vec::new() })
    }
    fn append(&mut self, segments: Segments, out: &mut Packets) -> io::Result<()> {
        if segments.retrans.is_empty(){
            for (tcp, ecn) in segments.packets.into_iter().zip(segments.ecn) {
                out.push(ipv4::encode(self.tuple, tcp, ecn, self.mtu)?);
            }
        }else{
            let base=out.len();
            let mut marks=segments.retrans.into_iter().peekable();
            for (i,(tcp,ecn)) in segments.packets.into_iter().zip(segments.ecn).enumerate(){
                out.push(ipv4::encode(self.tuple,tcp,ecn,self.mtu)?);
                if marks.peek()==Some(&i){self.retrans.push(base+i);marks.next();}
            }
            debug_assert!(marks.next().is_none());
        }
        Ok(())
    }
    fn emit(&mut self, packets: Vec<Vec<u8>>, out: &mut Packets) -> io::Result<()> {
        let segments=Segments::from_conn(&mut self.conn,packets);
        self.append(segments,out)
    }
    fn open(&mut self, out: &mut Packets) -> io::Result<()> {
        let p = self.conn.connect();
        self.emit(p, out)
    }
    fn accept(&mut self, p: &Packet, out: &mut Packets) -> io::Result<()> {
        let response = self.conn.accept_syn_ecn(&p.segment, p.ecn);
        self.emit(response, out)
    }
    fn receive(&mut self, p: &Packet, out: &mut Packets) -> io::Result<()> {
        if p.tuple != self.tuple.reverse() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "TCP flow tuple mismatch"));
        }
        let response = self.conn.handle_segment_ecn(&p.segment, p.ecn);
        self.emit(response, out)
    }
    fn close(&mut self, out: &mut Packets) -> io::Result<()> {
        let packets = self.conn.close();
        self.emit(packets, out)
    }
    fn abort(&mut self, out: &mut Packets) -> io::Result<()> {
        let packets = self.conn.abort();
        self.emit(packets, out)
    }
    fn tick(&mut self, now: Instant, out: &mut Packets) -> io::Result<()> {
        if self.conn.next_deadline().is_some_and(|d| d <= now) {
            let packets = self.conn.tick();
            self.emit(packets, out)?;
        }
        Ok(())
    }
    fn deadline(&self) -> Option<Instant> { self.conn.next_deadline() }
}

#[cfg(test)]
#[test]
fn h3299_endpoint_retry_index_offset_and_drain(){
    use super::pktkit::vtcp::{Segment,ecn::IpEcn};
    let tuple=Tuple{src:"10.66.0.2:40001".parse().unwrap(),dst:"127.0.0.1:80".parse().unwrap()};
    let mut endpoint=Endpoint::new(tuple,1280,CongestionKind::Cubic,false).unwrap();
    let seg=Segment{src_port:40001,dst_port:80,seq:15,flags:super::pktkit::vtcp::segment::flags::ACK,payload:vec![1,2],..Default::default()}.marshal();
    let mut out=vec![vec![9]];
    endpoint.append(Segments{packets:vec![seg.clone(),seg.clone(),seg],ecn:vec![IpEcn::NOT_ECT;3],retrans:vec![1]},&mut out).unwrap();
    assert_eq!(out.len(),4);
    assert_eq!(std::mem::take(&mut endpoint.retrans),vec![2]);
    assert!(endpoint.retrans.is_empty());
}

#[derive(Default)]
pub(crate) struct ClientOutput {
    pub(crate) local: Packets,
    pub(crate) tunnel: Packets,
    pub(crate) retrans: Vec<usize>,
}

// H3230 telemetry only: one optional per-flow record, updated at the
// actual relay transfer boundary, sampled at existing owner service turns.
#[derive(Default)]
struct UplinkObservation {
    relay_delta:u64, acked_previous:u64,
    backlog_since:Option<Instant>, credit_since:Option<Instant>,
    backlog_peak_ms:u64, credit_peak_ms:u64,
}
#[derive(Debug,Default)]
pub(super) struct UplinkSample {
    pub acked_delta:u64,pub relay_delta:u64,pub local_backlog:usize,
    pub middle_pending:usize,pub middle_inflight:u32,pub middle_unacked:u32,pub middle_sacked:u32,pub middle_snd_wnd:u32,
    pub middle_srtt_us:Option<u64>,pub rack_min_rtt_us:Option<u64>,
    pub middle_rate_app_limited:Option<bool>,pub local_rcv_wnd_zero:bool,
    pub backlog_longest_ms:u64,pub credit_blocked_longest_ms:u64,
}
impl UplinkObservation {
    fn age(now:Instant,start:Instant)->u64{
        now.saturating_duration_since(start).as_millis().min(u128::from(u64::MAX)) as u64
    }
    fn track(now:Instant,blocked:bool,start:&mut Option<Instant>,peak:&mut u64){
        if let Some(s)=*start{*peak=(*peak).max(Self::age(now,s));}
        if blocked{if start.is_none(){*start=Some(now);}}else{*start=None;}
    }
    fn observe_backlog(&mut self,now:Instant,backlog:bool,credit_blocked:bool){
        Self::track(now,backlog,&mut self.backlog_since,&mut self.backlog_peak_ms);
        Self::track(now,credit_blocked,&mut self.credit_since,&mut self.credit_peak_ms);
    }
    fn sample(&mut self,now:Instant,acked:u64)->(u64,u64,u64,u64){
        let ack_delta=acked.saturating_sub(self.acked_previous);
        self.acked_previous=acked;
        let relay=std::mem::take(&mut self.relay_delta);
        let backlog=self.backlog_peak_ms.max(self.backlog_since.map_or(0,|s|Self::age(now,s)));
        let credit=self.credit_peak_ms.max(self.credit_since.map_or(0,|s|Self::age(now,s)));
        self.backlog_peak_ms=0;self.credit_peak_ms=0;
        (ack_delta,relay,backlog,credit)
    }
}

/// One application 4-tuple, with distinct TCP sequence spaces for the
/// local OS peer and middle peer. The original destination remains the
/// middle IPv4 destination, protected by the existing session AEAD.
pub(crate) struct ClientFlow {
    local: Endpoint,
    middle: Endpoint,
    local_fin_forwarded: bool,
    middle_fin_forwarded: bool,
    drive_due: Option<Instant>,
    uplink_observe:Option<UplinkObservation>,
    h3239_observe:Option<[u64;4]>,
}
impl ClientFlow {
    #[cfg(test)]
    pub(crate) fn open(syn:&Packet,local_mtu:u16,middle_mtu:u16)->io::Result<(Self,ClientOutput)>{
        Self::open_with_local_mss_alignment(syn,local_mtu,middle_mtu,false)
    }
    pub(crate) fn open_with_local_mss_alignment(syn:&Packet,local_mtu:u16,middle_mtu:u16,
        align_plain_syn:bool)->io::Result<(Self,ClientOutput)>
    {
        Self::open_with_owner_retry_marks(syn,local_mtu,middle_mtu,align_plain_syn,false)
    }
    pub(super) fn open_with_owner_retry_marks(syn:&Packet,local_mtu:u16,middle_mtu:u16,
        align_plain_syn:bool,owner_uplink_marks:bool)->io::Result<(Self,ClientOutput)>
    {
        if !syn.initial_syn() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "TCP open requires SYN"));
        }
        // The middle normally offers the 12-byte padded timestamp.
        // Only a local peer that did NOT offer timestamps lacks that
        // deduction already. Change its advertised payload, not either MTU.
        let cap=if align_plain_syn&&super::pktkit::vtcp::options::get_timestamp(&syn.segment.options).is_none() {
            middle_mtu.checked_sub(40+12)
                .filter(|mss|*mss>=super::pktkit::vtcp::options::MIN_MSS)
        } else {None};
        let mut flow = Self {
            local: Endpoint::with_syn_mss(syn.tuple.reverse(),local_mtu,CongestionKind::Cubic,false,cap,false)?,
            middle: Endpoint::with_syn_mss(syn.tuple,middle_mtu,CongestionKind::Bbr,true,None,owner_uplink_marks)?,
            local_fin_forwarded: false,
            middle_fin_forwarded: false,
            drive_due:None,uplink_observe:None,h3239_observe:(std::env::var_os("WBD_H3239_RELAY_OBSERVE").as_deref()==Some(std::ffi::OsStr::new("1"))).then_some([0;4]),
        };
        let mut out = ClientOutput::default();
        flow.local.accept(syn, &mut out.local)?;
        flow.middle.open(&mut out.tunnel)?;
        out.retrans.append(&mut flow.middle.retrans);
        Ok((flow, out))
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn set_first_data_grant(&mut self,enabled:bool){self.middle.conn.set_first_data_grant(enabled);}
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn h3307_set_pair_observe(&mut self,enabled:bool){
        self.middle.conn.h3307_set_middle_pair_observe(enabled);
    }
    pub(crate) fn probe(&self, id:u64, wall_ns:u128) {
        self.local.conn.m0_probe("client-local",id,wall_ns);
        self.middle.conn.m0_probe("client-middle",id,wall_ns);
    }
    #[cfg(target_os="windows")]
    pub(super) fn h3274_snapshot(&self)->(u64,bool){
        let m=self.middle.conn.info();let mss=m.snd_mss.max(1) as usize;
        let bulk=m.state==super::pktkit::vtcp::State::Established&&
            (self.local.conn.readable()>=mss*4||m.send_queued>=mss*4||
            (m.in_flight as usize>=mss*8&&m.delivery_rate.is_some()&&!m.delivery_rate_app_limited));
        (m.bytes_acked,bulk)
    }
    pub(super) fn enable_uplink_observe(&mut self){self.uplink_observe=Some(UplinkObservation::default());}
    pub(super) fn uplink_sample(&mut self,now:Instant)->Option<UplinkSample>{
        let obs=self.uplink_observe.as_mut()?;
        let middle=self.middle.conn.info();let local=self.local.conn.info();
        let (acked_delta,relay_delta,backlog_longest_ms,credit_blocked_longest_ms)=obs.sample(now,middle.bytes_acked);
        let micros=|d:std::time::Duration|d.as_micros().min(u128::from(u64::MAX)) as u64;
        Some(UplinkSample{acked_delta,relay_delta,local_backlog:local.recv_queued,
            middle_pending:middle.send_queued,middle_inflight:middle.in_flight,middle_unacked:middle.unacked,middle_sacked:middle.sacked,middle_snd_wnd:middle.snd_wnd,
            middle_srtt_us:middle.srtt.map(micros),rack_min_rtt_us:middle.min_rtt.map(micros),
            middle_rate_app_limited:middle.delivery_rate.map(|_|middle.delivery_rate_app_limited),
            local_rcv_wnd_zero:local.rcv_wnd==0,backlog_longest_ms,credit_blocked_longest_ms})
    }
    pub(crate) fn tuple(&self) -> Tuple { self.middle.tuple }
    fn begin_turn(&mut self){self.local.conn.begin_native_turn();self.middle.conn.begin_native_turn();}
    pub(crate) fn middle_edt_rate(&self,seq:u32,len:u32)->Option<(u64,Option<Instant>)>{
        self.middle.conn.native_edt_rate(seq,len)
    }
    pub(crate) fn admit(&mut self,local:bool,seq:u32,len:u32,now:Instant)->bool{
        self.admit_at(local,seq,len,now,None)
    }
    pub(crate) fn admit_at(&mut self,local:bool,seq:u32,len:u32,now:Instant,edt:Option<Instant>)->bool{
        if local{self.local.conn.native_admit(seq,len,now)}else{self.middle.conn.native_admit_at(seq,len,now,edt)}
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn admit_middle_copy(&mut self,seq:u32,len:u32,now:Instant,copied:bool)->bool{self.middle.conn.native_admit_copy(seq,len,now,copied)}
    pub(crate) fn on_local(&mut self, p: &Packet) -> io::Result<ClientOutput> {
        self.on_local_limited(p,&mut None)
    }
    pub(crate) fn on_local_limited(&mut self,p:&Packet,credit:&mut Option<usize>)->io::Result<ClientOutput>{
        self.begin_turn();let mut out = ClientOutput::default();
        self.local.receive(p, &mut out.local)?;
        self.drive(&mut out,credit)?;
        Ok(out)
    }
    pub(crate) fn on_middle(&mut self, p: &Packet) -> io::Result<ClientOutput> {
        self.on_middle_limited(p,&mut None)
    }
    pub(crate) fn on_middle_limited(&mut self,p:&Packet,credit:&mut Option<usize>)->io::Result<ClientOutput>{
        let mut out = ClientOutput::default();
        self.receive_middle_ready(p,&mut out)?;
        self.finish_middle_ready_limited(&mut out,credit)?;
        Ok(out)
    }
    pub(super) fn local_relay_ready_room(&self)->Option<(u32,usize)>{
        if self.local_fin_forwarded||self.middle_fin_forwarded||
            self.middle.conn.state()!=super::pktkit::vtcp::State::Established||
            self.middle.conn.readable()!=0{return None}
        let (nxt,room)=self.local.conn.local_relay_ready_room()?;
        let room=room.min(self.middle.conn.relay_send_available()).min(TURN_BYTES);
        (room!=0).then_some((nxt,room))
    }
    pub(super) fn receive_local_ready(&mut self,p:&Packet,out:&mut ClientOutput,nxt:u32,bytes:usize)->io::Result<bool>{
        self.begin_turn();
        self.local.receive(p,&mut out.local)?;
        Ok(self.local.conn.local_relay_received(nxt,bytes)&&self.local.conn.local_relay_reverse_idle()&&
            self.middle.conn.state()==super::pktkit::vtcp::State::Established&&self.middle.conn.readable()==0&&
            self.middle.conn.relay_send_available()>=bytes)
    }
    pub(super) fn finish_local_ready_limited(&mut self,out:&mut ClientOutput,credit:&mut Option<usize>)->io::Result<()>{
        self.drive(out,credit)
    }
    // Receive each TCP segment normally, including immediate ACK/SACK.
    // Only the relay read is moved to the end of the already-ready run.
    pub(crate) fn receive_middle_ready(&mut self,p:&Packet,out:&mut ClientOutput)->io::Result<()>{
        self.begin_turn();
        let result=self.middle.receive(p,&mut out.tunnel);
        out.retrans.append(&mut self.middle.retrans);
        result
    }
    pub(crate) fn finish_middle_ready(&mut self,out:&mut ClientOutput)->io::Result<()>{
        self.finish_middle_ready_limited(out,&mut None)
    }
    pub(crate) fn finish_middle_ready_limited(&mut self,out:&mut ClientOutput,credit:&mut Option<usize>)->io::Result<()>{
        self.drive(out,credit)
    }
    pub(crate) fn tick(&mut self, now: Instant) -> io::Result<ClientOutput> {
        self.tick_limited(now,&mut None)
    }
    pub(crate) fn tick_limited(&mut self,now:Instant,credit:&mut Option<usize>)->io::Result<ClientOutput>{
        self.begin_turn();let mut out = ClientOutput::default();
        self.local.tick(now, &mut out.local)?;
        let result=self.middle.tick(now, &mut out.tunnel);
        out.retrans.append(&mut self.middle.retrans);
        result?;
        self.drive(&mut out,credit)?;
        Ok(out)
    }
    pub(crate) fn reclaim_busy(&self)->bool{
        self.drive_due.is_some()||self.local.conn.reclaim_busy()||self.middle.conn.reclaim_busy()
    }
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.local.deadline().into_iter().chain(self.middle.deadline()).chain(self.drive_due).min()
    }
    pub(crate) fn finished(&self) -> bool {
        self.local.conn.is_closed() && self.middle.conn.is_closed()
    }
    fn drive(&mut self, out: &mut ClientOutput,credit:&mut Option<usize>) -> io::Result<()> {
        let result=self.drive_inner(out,credit);
        out.retrans.append(&mut self.middle.retrans);
        result
    }
    fn drive_inner(&mut self, out: &mut ClientOutput,credit:&mut Option<usize>) -> io::Result<()> {
        self.drive_due=None;
        if let Some(obs)=self.h3239_observe.as_mut(){obs[0]+=1;}
        let bounded=self.local.conn.native_turn_enabled();
        if self.local.conn.abnormal_end() || self.middle.conn.abnormal_end() {
            self.local.abort(&mut out.local)?;
            self.middle.abort(&mut out.tunnel)?;
            return Ok(());
        }
        for up in [true, false] {
            let (from, to, from_out, to_out, fin_forwarded) = if up {
                (&mut self.local, &mut self.middle, &mut out.local,
                 &mut out.tunnel, &mut self.local_fin_forwarded)
            } else {
                (&mut self.middle, &mut self.local, &mut out.tunnel,
                 &mut out.local, &mut self.middle_fin_forwarded)
            };
            // The receive ring itself is the relay buffer. No bytes
            // leave it until the peer leg accepts them. A ring wraps at
            // most once; the destination capacity is re-read each time.
            let mut budget=if bounded{TURN_BYTES}else{usize::MAX};
            if up{if let Some(n)=credit.as_ref(){budget=budget.min(*n);}}
            while budget!=0&&from.conn.readable() != 0 && to.conn.relay_send_available() != 0 {
                let (n, a, b) = transfer(&mut from.conn, &mut to.conn, TURN_BYTES.min(budget));
                if up{if let Some(obs)=self.h3239_observe.as_mut(){obs[1]+=1;obs[2]+=u64::from(n!=0);obs[3]=obs[3].saturating_add(n as u64);}}
                from.append(a, from_out)?;
                to.append(b, to_out)?;
                if n == 0 { break }
                budget-=n;
                if up{
                    if let Some(left)=credit.as_mut(){*left=left.saturating_sub(n);}
                    if let Some(obs)=self.uplink_observe.as_mut(){obs.relay_delta=obs.relay_delta.saturating_add(n as u64);}
                }
            }
            if up{if let Some(obs)=self.uplink_observe.as_mut(){
                let backlog=from.conn.readable()!=0;
                obs.observe_backlog(Instant::now(),backlog,backlog&&credit.as_ref()==Some(&0)&&to.conn.relay_send_available()!=0);
            }}
            if from.conn.readable()==0 { to.conn.note_native_source_dry(); }
            if budget==0&&from.conn.readable()!=0&&to.conn.relay_send_available()!=0{
                let due=if up&&credit.as_ref()==Some(&0){Instant::now()+std::time::Duration::from_millis(2)}else{Instant::now()};
                if bounded||up&&credit.is_some(){self.drive_due=Some(self.drive_due.map_or(due,|d:Instant|d.min(due)));}
            }
            if !*fin_forwarded && from.conn.fin_received() &&
                from.conn.readable() == 0 && to.conn.is_established() {
                to.close(to_out)?;
                *fin_forwarded = true;
            }
        }
        Ok(())
    }
}

impl Drop for ClientFlow{
    fn drop(&mut self){
        if let Some(obs)=self.h3239_observe{eprintln!("H3239_RELAY_FLOW_STOP drives={} up_transfer_attempts={} up_transfer_success={} up_relay_bytes={}",obs[0],obs[1],obs[2],obs[3]);}
    }
}

/// Native origin connection; the platform event owner supplies readiness.
/// TCP windows remain coupled to actual accepted stream bytes, not an
/// additional relay queue or a successful socket-read intention.
pub(crate) struct ServerFlow {
    middle: Endpoint,
    stream: TcpStream,
    connected: bool,
    origin_eof: bool,
    origin_write_closed: bool,
    ack_drain:bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Interest {
    pub(crate) read: bool,
    pub(crate) write: bool,
}
impl ServerFlow {
    /// Only called for an authenticated, lease-admitted SYN and allowed
    /// original destination. Linux opens the nonblocking origin socket
    /// while the middle handshake proceeds; no thread or blocking Dial.
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(crate) fn open(syn: &Packet, mtu: u16) -> io::Result<(Self, Packets)> {
        if !syn.initial_syn() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "TCP open requires SYN"));
        }
        let (stream, connected) = super::linux_socket::connect_origin(syn.tuple.dst)?;
        Self::with_socket(syn, mtu, stream, connected)
    }
    fn with_socket(syn: &Packet, mtu: u16, stream: TcpStream, connected: bool)
        -> io::Result<(Self, Packets)>
    {
        Self::with_socket_kind(syn,mtu,stream,connected,true)
    }
    // Direct and server egress share the same endpoint/socket byte relay.
    // Direct uses the app-facing CUBIC profile, never Middle BBR.
    #[cfg(target_os="windows")]
    pub(super) fn with_connected_direct(syn:&Packet,mtu:u16,stream:TcpStream)->io::Result<(Self,Packets)>{
        Self::with_socket_kind(syn,mtu,stream,true,false)
    }
    #[cfg(target_os="windows")]
    pub(super) fn direct_io_credit(&self)->(usize,usize){
        (self.middle.conn.readable(),self.middle.conn.relay_send_available())
    }
    fn with_socket_kind(syn:&Packet,mtu:u16,stream:TcpStream,connected:bool,middle_leg:bool)
        ->io::Result<(Self,Packets)>
    {
        let mut middle = Endpoint::new(syn.tuple.reverse(), mtu,
            if middle_leg{CongestionKind::Bbr}else{CongestionKind::Cubic}, middle_leg)?;
        let mut out = Vec::new();
        middle.accept(syn, &mut out)?;
        let ack_drain=middle_leg&&middle.conn.native_turn_enabled()&&std::env::var_os("WBD_M0_SERVER_ACK_DRAIN").as_deref()==Some(std::ffi::OsStr::new("1"));
        Ok((Self { middle, stream, connected, origin_eof: false, origin_write_closed: false,ack_drain }, out))
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn set_first_data_grant(&mut self,enabled:bool){self.middle.conn.set_first_data_grant(enabled);}
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn h3307_set_pair_observe(&mut self,enabled:bool){
        self.middle.conn.h3307_set_middle_pair_observe(enabled);
    }
    pub(crate) fn probe(&self, id:u64, wall_ns:u128) {
        self.middle.conn.m0_probe("server-middle",id,wall_ns);
        eprintln!("WBD_M0_TCP_ORIGIN wall_ns={} id={} connected={} interest={:?} eof={} write_closed={} ack_drain={}",
            wall_ns,id,self.connected,self.interest(),self.origin_eof,self.origin_write_closed,self.ack_drain);
    }
    pub(crate) fn tuple(&self) -> Tuple { self.middle.tuple.reverse() }
    pub(crate) fn socket(&self) -> &TcpStream { &self.stream }
    pub(crate) fn interest(&self) -> Interest {
        if self.middle.conn.is_closed() { return Interest { read: false, write: false } }
        if !self.connected { return Interest { read: false, write: true } }
        Interest {
            read: !self.origin_eof && self.middle.conn.relay_send_available() != 0,
            write: !self.origin_write_closed && self.middle.conn.readable() != 0,
        }
    }
    pub(crate) fn middle_edt_rate(&self,seq:u32,len:u32)->Option<(u64,Option<Instant>)>{
        self.middle.conn.native_edt_rate(seq,len)
    }
    pub(crate) fn admit(&mut self,seq:u32,len:u32,now:Instant)->bool{self.admit_at(seq,len,now,None)}
    pub(crate) fn admit_at(&mut self,seq:u32,len:u32,now:Instant,edt:Option<Instant>)->bool{self.middle.conn.native_admit_at(seq,len,now,edt)}
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn admit_middle_copy(&mut self,seq:u32,len:u32,now:Instant,copied:bool)->bool{self.middle.conn.native_admit_copy(seq,len,now,copied)}
    pub(crate) fn take_retrans(&mut self)->Vec<usize>{std::mem::take(&mut self.middle.retrans)}
    pub(crate) fn on_packet(&mut self, p: &Packet) -> io::Result<Packets> {
        self.middle.retrans.clear();
        if self.ack_drain{self.middle.conn.begin_native_ack_turn(&p.segment);}else{self.middle.conn.begin_native_turn();}
        let mut out = Vec::new();
        self.middle.receive(p, &mut out)?;
        self.finish_write(&mut out)?;
        Ok(out)
    }
    pub(crate) fn reclaim_busy(&self)->bool{
        self.middle.conn.reclaim_busy()||(!self.middle.conn.is_closed()&&
            (!self.connected||self.origin_eof||self.origin_write_closed))
    }
    pub(crate) fn next_deadline(&self) -> Option<Instant> { self.middle.deadline() }
    pub(crate) fn finished(&self) -> bool { self.middle.conn.is_closed() }
    // Only established, ordinary server traffic. Handshake/FIN/socket
    // lifecycle and all non-ACK work remain on the manager's original path.
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(crate) fn parallel_ack_eligible(&self)->bool{
        self.connected&&!self.origin_eof&&!self.origin_write_closed&&!self.middle.conn.is_closed()
            &&self.middle.conn.state()==super::pktkit::vtcp::State::Established
    }

    #[cfg(target_os="windows")]
    pub(super) fn direct_abnormal_end(&self)->bool{self.middle.conn.abnormal_end()}
    #[cfg(target_os="windows")]
    pub(super) fn direct_socket_error(&mut self)->io::Result<Packets>{
        let mut out=Vec::new();
        self.middle.abort(&mut out)?;
        Ok(out)
    }
    pub(crate) fn tick(&mut self, now: Instant) -> io::Result<Packets> {
        self.middle.retrans.clear();
        self.middle.conn.begin_native_turn();let mut out = Vec::new();
        self.middle.tick(now, &mut out)?;
        self.finish_write(&mut out)?;
        Ok(out)
    }
    fn finish_write(&mut self, out: &mut Packets) -> io::Result<()> {
        if self.middle.conn.abnormal_end() {
            // Origin must observe a transport error, not a synthesized FIN.
            // The native owner drops this exact socket on removal.
            return Ok(())
        }
        if self.connected && !self.origin_write_closed && self.middle.conn.fin_received() &&
            self.middle.conn.readable() == 0 {
            match self.stream.shutdown(Shutdown::Write) {
                Ok(()) => self.origin_write_closed = true,
                Err(e) => { eprintln!("WBD_M0_TCP_ORIGIN_ERROR tuple={:?} op=shutdown_write error={:?}",self.tuple(),e); self.middle.abort(out)?; },
            }
        }
        Ok(())
    }
    pub(crate) fn on_socket_ready(
        &mut self, readable: bool, writable: bool, error_ready: bool, scratch: &mut [u8],
    ) -> io::Result<Packets> {
        self.middle.retrans.clear();
        self.middle.conn.begin_native_turn();let mut out = Vec::new();
        if self.middle.conn.is_closed() { return Ok(out) }
        // Linux epoll reports EPOLLERR independently of its interest mask.
        // Ordinary connected read/write readiness needs no extra SO_ERROR
        // syscall; the actual I/O still reports its own errors.
        if !self.connected || error_ready {
            if let Some(e)=self.stream.take_error()? {
                eprintln!("WBD_M0_TCP_ORIGIN_ERROR tuple={:?} op=socket_error error={:?}",self.tuple(),e);
                self.middle.abort(&mut out)?;
                return Ok(out)
            }
        }
        if !self.connected {
            if !writable { return Ok(out) }
            if let Err(e)=self.stream.peer_addr() {
                eprintln!("WBD_M0_TCP_ORIGIN_ERROR tuple={:?} op=connect_peer error={:?}",self.tuple(),e);
                self.middle.abort(&mut out)?;
                return Ok(out)
            }
            self.connected = true;
        }
        if writable && !self.origin_write_closed {
            let mut budget = TURN_BYTES;
            while budget != 0 && self.middle.conn.readable() != 0 {
                let stream = &mut self.stream;
                match self.middle.conn.read_to(budget, |bytes| stream.write(bytes)) {
                    Ok(0) => { eprintln!("WBD_M0_TCP_ORIGIN_ERROR tuple={:?} op=write_zero",self.tuple()); self.middle.abort(&mut out)?; return Ok(out) }
                    Ok(n) => budget -= n,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => { eprintln!("WBD_M0_TCP_ORIGIN_ERROR tuple={:?} op=write error={:?}",self.tuple(),e); self.middle.abort(&mut out)?; return Ok(out) }
                }
            }
            let packets = self.middle.conn.take_outgoing();
            self.middle.emit(packets, &mut out)?;
        }
        self.finish_write(&mut out)?;
        if readable && !self.origin_eof && !self.middle.conn.is_closed() {
            let mut budget = TURN_BYTES;
            while budget != 0 {
                let n = self.middle.conn.relay_send_available().min(budget).min(scratch.len());
                if n == 0 { break }
                match self.stream.read(&mut scratch[..n]) {
                    Ok(0) => {
                        self.origin_eof = true;
                        self.middle.conn.note_native_source_dry();
                        self.middle.close(&mut out)?;
                        break
                    }
                    Ok(n) => {
                        let (accepted, packets) = self.middle.conn.write(&scratch[..n]);
                        assert_eq!(accepted, n);
                        self.middle.emit(packets, &mut out)?;
                        budget -= n;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => { self.middle.conn.note_native_source_dry(); break; }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => { eprintln!("WBD_M0_TCP_ORIGIN_ERROR tuple={:?} op=read error={:?}",self.tuple(),e); self.middle.abort(&mut out)?; break }
                }
            }
        }
        Ok(out)
    }
}

#[cfg(all(test,target_os="linux"))]
mod tests {
    use super::*;
    use super::super::pktkit::vtcp::flags;
    use std::{net::TcpListener,time::Duration};
    fn parse(p: &[u8]) -> Packet { Packet::parse(p).unwrap().unwrap() }
    // Emulated wire is the actual test send attempt, before delivery.
    enum Leg { App, Local, Up, Down }
    fn enqueue(q:&mut std::collections::VecDeque<(Leg,Vec<u8>)>,out:ClientOutput){
        q.extend(out.local.into_iter().map(|p|(Leg::Local,p)));
        q.extend(out.tunnel.into_iter().map(|p|(Leg::Up,p)));
    }
    fn pump(app:&mut Endpoint,client:&mut ClientFlow,server:&mut ServerFlow,
        mut q:std::collections::VecDeque<(Leg,Vec<u8>)>){
        for _ in 0..64{
            while let Some((leg,wire))=q.pop_front(){
                let p=parse(&wire);
                let n=p.segment.payload.len() as u32;
                let now=Instant::now();
                match leg{
                    Leg::App=>{
                        if n!=0{app.conn.native_admit(p.segment.seq,n,now);}
                        enqueue(&mut q,client.on_local(&p).unwrap());
                    },
                    Leg::Local=>{
                        if n!=0{client.admit(true,p.segment.seq,n,now);}
                        let mut out=Vec::new();app.receive(&p,&mut out).unwrap();
                        q.extend(out.into_iter().map(|p|(Leg::App,p)));
                    },
                    Leg::Up=>{
                        if n!=0{client.admit(false,p.segment.seq,n,now);}
                        q.extend(server.on_packet(&p).unwrap().into_iter().map(|p|(Leg::Down,p)));
                    },
                    Leg::Down=>{
                        if n!=0{server.admit(p.segment.seq,n,now);}
                        enqueue(&mut q,client.on_middle(&p).unwrap());
                    },
                }
            }
            let now=Instant::now();
            if client.next_deadline().is_some_and(|d|d<=now){
                enqueue(&mut q,client.tick(now).unwrap());
            }
            if server.next_deadline().is_some_and(|d|d<=now){
                q.extend(server.tick(now).unwrap().into_iter().map(|p|(Leg::Down,p)));
            }
            if app.deadline().is_some_and(|d|d<=now){
                let mut out=Vec::new();app.conn.begin_native_turn();app.tick(now,&mut out).unwrap();
                q.extend(out.into_iter().map(|p|(Leg::App,p)));
            }
            if q.is_empty(){return}
        }
        panic!("test wire did not quiesce");
    }
    #[test]
    fn h3067_plain_local_syn_is_aligned_without_changing_middle_or_timestamp_peers(){
        use super::super::pktkit::vtcp::options::peer_mss;
        let tuple=Tuple{src:"10.66.0.2:40736".parse().unwrap(),dst:"10.66.0.1:46039".parse().unwrap()};
        let mut app=Endpoint::new(tuple,1375,CongestionKind::Cubic,false).unwrap();
        let mut syn=Vec::new(); app.open(&mut syn).unwrap();
        let timestamps=parse(&syn[0]);
        let advertised=|wire:&[u8]|peer_mss(&parse(wire).segment.options,false);
        let (_,ts)=ClientFlow::open_with_local_mss_alignment(&timestamps,1375,1375,true).unwrap();
        assert_eq!(advertised(&ts.local[0]),1335);
        let mut plain=timestamps;
        plain.segment.options.retain(|o|o.kind!=super::super::pktkit::vtcp::kind::Timestamp);
        let (_,base)=ClientFlow::open_with_local_mss_alignment(&plain,1375,1375,false).unwrap();
        let (_,b)=ClientFlow::open_with_local_mss_alignment(&plain,1375,1375,true).unwrap();
        assert_eq!(advertised(&base.local[0]),1335);
        assert_eq!(advertised(&b.local[0]),1323);
        assert_eq!(advertised(&b.tunnel[0]),1335);
    }
    #[test]
    fn dual_leg_wire_and_real_nonblocking_origin_bidirectional() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(dst) = listener.local_addr().unwrap() else { panic!() };
        let tuple = Tuple { src:"10.66.0.2:40201".parse().unwrap(), dst };
        let mut app = Endpoint::new(tuple, 1280, CongestionKind::Cubic, false).unwrap();
        let mut syn = Vec::new();
        app.open(&mut syn).unwrap();
        let (mut client, out) = ClientFlow::open(&parse(&syn[0]), 1280, 1100).unwrap();
        let (mut server, reverse_syn) = ServerFlow::open(&parse(&out.tunnel[0]), 1100).unwrap();
        let (mut origin, _) = listener.accept().unwrap();
        origin.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut scratch = [0; 65536];
        let ready=server.on_socket_ready(false, true, true, &mut scratch).unwrap();
        let mut q=std::collections::VecDeque::new();
        q.extend(out.local.into_iter().map(|p|(Leg::Local,p)));
        q.extend(reverse_syn.into_iter().chain(ready).map(|p|(Leg::Down,p)));
        pump(&mut app,&mut client,&mut server,q);

        let request = b"real origin request / first payload";
        app.conn.begin_native_turn();
        let (n, data) = app.conn.write(request);
        assert_eq!(n, request.len());
        let mut wire = Vec::new();
        app.emit(data, &mut wire).unwrap();
        pump(&mut app,&mut client,&mut server,wire.into_iter().map(|p|(Leg::App,p)).collect());
        assert!(server.interest().write);
        let response = server.on_socket_ready(false, true, false, &mut scratch).unwrap();
        pump(&mut app,&mut client,&mut server,response.into_iter().map(|p|(Leg::Down,p)).collect());
        let mut got = vec![0; request.len()];
        origin.read_exact(&mut got).unwrap();
        assert_eq!(got, request);

        let reply = b"actual kernel origin response";
        origin.write_all(reply).unwrap();
        origin.shutdown(Shutdown::Write).unwrap();
        let response = server.on_socket_ready(true, false, false, &mut scratch).unwrap();
        pump(&mut app,&mut client,&mut server,response.into_iter().map(|p|(Leg::Down,p)).collect());
        let mut got = vec![0; reply.len()];
        assert_eq!(app.conn.read(&mut got), reply.len());
        assert_eq!(got, reply);
        // The app sees the origin's genuine half-close; the upstream leg
        // remains writable until the app itself closes.
        assert!(app.conn.fin_received());
        assert!(!app.conn.abnormal_end());
        app.conn.begin_native_turn();
        let close = app.conn.close();
        assert!(close.iter().any(|p| super::super::pktkit::vtcp::Segment::parse(p)
            .unwrap().has_flag(flags::FIN)));
    }
}

#[cfg(test)]
mod h3230_tests{
    use super::*;
    #[test]
    fn h3230_flow_delta_and_contiguous_blocked_age(){
        let t=Instant::now();let mut o=UplinkObservation::default();
        o.observe_backlog(t,true,true);o.relay_delta=17;
        assert_eq!(o.sample(t+std::time::Duration::from_millis(100),10),(10,17,100,100));
        o.observe_backlog(t+std::time::Duration::from_millis(210),true,false);o.relay_delta=3;
        assert_eq!(o.sample(t+std::time::Duration::from_millis(240),12),(2,3,240,210));
        o.observe_backlog(t+std::time::Duration::from_millis(300),false,false);
        assert_eq!(o.sample(t+std::time::Duration::from_millis(400),12),(0,0,300,0));
        assert_eq!(o.sample(t+std::time::Duration::from_millis(500),12),(0,0,0,0));
    }
}
