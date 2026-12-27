//! TCP connection state machine.
//!
//! This is a synchronous, callback-style port of the Go upstream's `Conn`.
//! Rather than asynchronous timers and condvars, the connection exposes a
//! [`tick`](Conn::tick) method that the caller invokes when
//! [`next_deadline`](Conn::next_deadline) comes due, to drive
//! retransmission, persist, keepalive, and TIME-WAIT timeouts. All outgoing
//! segments are returned from methods as `Vec<Vec<u8>>` — the caller is
//! responsible for wrapping each in IP+L2 and pushing it on the wire.
//!
//! The state machine follows RFC 9293 §3.10 (the rolled-up RFC 793 +
//! errata). Window scaling, SACK, and timestamps are all negotiated during
//! the handshake; congestion control plugs in via the [`CongestionController`]
//! trait.

use crate::v4_rust_tcp::pktkit::time::Instant;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use super::autotune::{self, Budget, RcvSpace};
use super::bbr::Bbr;
use super::bbr1::Bbr1;
use super::congestion::{Ack, CongestionController, HighSpeed, Lost, NewReno, initial_window};
use super::cubic::Cubic;
use super::cwv::{self, PipeAck};
use super::ecn::{Ecn, EcnMode, IpEcn};
use super::fastopen::{self, FastOpen, Gate};
use super::info::{self, Chrono, Chronos, Counters, SlowStartExit, TcpInfo};
use super::options::{
    self, SackBlock, TcpOption, get_sack_blocks, get_timestamp, get_wscale, has_sack_perm,
    mss_option, sack_option, sack_perm_option, timestamp_option, wscale_option,
};
use super::plpmtud::{self, MtuProbing, Probe, Search};
use super::rate::RateSample;
use super::recvbuf::RecvBuf;
use super::rto::{DEFAULT_RTO, MAX_RTO, RtoState};
use super::scoreboard::{DUP_THRESH, Delivery, Scoreboard, dsack_block, dsack_valid};
use super::segment::{Segment, flags};
use super::sendbuf::SendBuf;
use super::seqspace::{
    seq_after, seq_after_eq, seq_before, seq_before_eq, seq_in_range, seq_in_range_inclusive,
};

// --- Tunables -------------------------------------------------------------

/// The most free send buffer a blocked writer waits for (see
/// `Conn::writable`).
#[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
const WRITE_WAKE_MAX: usize = 256 << 10;

/// Default MSS: the largest segment we accept, and send when the peer
/// allows it.
pub const DEFAULT_MSS: u16 = 1460;
/// Default advertised window when no SACK / Window Scale negotiated.
pub const DEFAULT_WINDOW_SIZE: u16 = 65535;
/// Default initial send buffer, 1 MiB: enough for a link of short round
/// trip without auto-tuning having to grow it.
pub const DEFAULT_SEND_BUF: usize = 1 << 20;
/// Default initial receive buffer, 1 MiB.
pub const DEFAULT_RECV_BUF: usize = 1 << 20;
/// Default most auto-tuning grows the send buffer to, 16 MiB: a window of
/// over 500 Mbit/s at a 250 ms round trip.
pub const DEFAULT_SEND_BUF_MAX: usize = 16 << 20;
/// Default most auto-tuning grows the receive buffer to, 16 MiB.
pub const DEFAULT_RECV_BUF_MAX: usize = 16 << 20;

/// Maximum retransmission attempts before declaring the connection dead.
pub const MAX_RETRIES: u32 = 8;
/// Established DATA/FIN retries, independent of estimator parity. A shorter
/// limit than ten would make the negotiated ordinary backoff phase unreachable.
const REGULAR_RETRIES: u32 = 15;
/// Zero-window probes a [released](Conn::release) connection sends before
/// giving up, answered or not (Linux's `tcp_orphan_retries`, 8 by default).
/// A connection with an application behind it probes a peer that keeps
/// answering for as long as it takes (RFC 9293 §3.8.6.1); one that nobody
/// will ever write to or read from again would otherwise be kept alive for
/// good by a peer that never opens its window. With the probe interval
/// doubling from the RTO up to [`MAX_RTO`], that is a few minutes.
pub const ORPHAN_RETRIES: u32 = 8;
/// Default TIME-WAIT length. RFC 9293 asks for 2*MSL (4 minutes); this is
/// Linux's 60 s, long enough for a delayed segment of the old connection to
/// die out before a new one can take its 4-tuple. A new connection that
/// needs the 4-tuple sooner can have it (see [`Conn::accepts_new_syn`]).
pub const TIME_WAIT_DURATION: Duration = Duration::from_secs(60);
/// The least a sender waits before acting on SACKs the receiver has
/// reneged on: Linux's, in `tcp_check_sack_reneging`.
const RENEGE_DELAY: Duration = Duration::from_millis(10);
/// What a loss probe allows for the delayed ACK of a lone segment (RFC
/// 8985 §7.2's TLP.max_ack_delay): Linux's, `TCP_RTO_MIN`, which covers
/// the 200 ms some receivers delay by.
const TLP_MAX_ACK_DELAY: Duration = Duration::from_millis(200);
/// Slack on a loss probe of more than one segment, as Linux's
/// `TCP_TIMEOUT_MIN`: at short round trips two SRTTs are within the jitter
/// of the ACK path and the timer's own wake-up, and a probe would go out
/// before ACKs already on their way.
const TLP_MIN_SLACK: Duration = Duration::from_millis(2);
/// How long an ACK may be delayed: Linux's `TCP_DELACK_MIN`, which is also
/// where its adaptive delay sits for anything but a slow trickle. RFC 9293
/// §3.8.6.3 allows up to 500 ms, and RFC 5681 §4.2 asks for less.
pub const DELAYED_ACK: Duration = Duration::from_millis(40);
/// Most segments ACKed at once in quick-ACK mode (Linux's
/// `TCP_MAX_QUICKACKS`).
const MAX_QUICKACKS: u32 = 16;
/// Minimum spacing of challenge ACKs and out-of-window duplicate ACKs on one
/// connection (RFC 5961 §7); Linux's `tcp_invalid_ratelimit` default.
const OOW_ACK_INTERVAL: Duration = Duration::from_millis(500);

/// The least idle time after which a connection gives its buffer growth
/// back: past a short pause, a request/response exchange would otherwise
/// regrow its buffers for every response.
const IDLE_SHED_MIN: Duration = Duration::from_secs(1);
/// How long TS.Recent stays valid without being updated (RFC 7323 §5.5).
/// A peer's timestamp clock may tick as fast as once per millisecond, so
/// after about 24.8 days an idle connection's TS.Recent can no longer be
/// compared with the peer's TSvals: they may have wrapped past it.
const PAWS_IDLE: Duration = Duration::from_secs(24 * 24 * 60 * 60);

pub const DEFAULT_KEEPALIVE_IDLE: Duration = Duration::from_secs(300);
pub const DEFAULT_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
pub const DEFAULT_KEEPALIVE_COUNT: u32 = 3;
/// Linux's `tcp_fin_timeout` default.
pub const DEFAULT_FIN_WAIT2_TIMEOUT: Duration = Duration::from_secs(60);

/// The smallest IPv4 path MTU a Fragmentation Needed message can bring the
/// connection down to: Linux's `ip_rt_min_pmtu`, room for 512 bytes of
/// data. RFC 1191 §3 only forbids going below 68, but no real path is that
/// narrow, and anyone able to send an ICMP message could otherwise have
/// the connection spend 40 bytes of headers on every few bytes of data.
pub const IPV4_MIN_PATH_MTU: u32 = 552;
/// IPv6's minimum link MTU (RFC 8200 §5), below which a Packet Too Big
/// never takes the path MTU (RFC 8201 §4).
pub const IPV6_MIN_PATH_MTU: u32 = 1280;
/// RFC 1191 §7's plateau table: where to go from a Fragmentation Needed
/// message that reports no next-hop MTU, as a router older than RFC 1191
/// sends.
const MTU_PLATEAUS: [u32; 10] = [32000, 17914, 8166, 4352, 2002, 1492, 1006, 508, 296, 68];

// --- TCP state -------------------------------------------------------------

/// TCP state per RFC 9293 §3.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No connection: not yet opened, or finished.
    Closed,
    /// Waiting for a SYN.
    Listen,
    /// SYN sent ([`Conn::connect`]), waiting for the SYN-ACK.
    SynSent,
    /// SYN received and SYN-ACK sent, waiting for the final ACK.
    SynReceived,
    /// Open: data flows both ways.
    Established,
    /// We closed; our FIN is not yet acknowledged.
    FinWait1,
    /// We closed and our FIN is acknowledged; waiting for the peer's.
    FinWait2,
    /// The peer closed; we may still send until we close.
    CloseWait,
    /// Both sides closed at once; waiting for our FIN's ACK.
    Closing,
    /// The peer closed first, then we did; waiting for our FIN's ACK.
    LastAck,
    /// Both FINs exchanged; waiting out stray segments before the 4-tuple
    /// can be reused ([`ConnConfig::time_wait`]).
    TimeWait,
}

impl State {
    /// True in the states past the handshake (RFC 9293's synchronized
    /// states): ESTABLISHED and every closing state.
    pub fn is_synchronized(self) -> bool {
        matches!(
            self,
            State::Established
                | State::FinWait1
                | State::FinWait2
                | State::CloseWait
                | State::Closing
                | State::LastAck
                | State::TimeWait
        )
    }
}

/// Where loss recovery stands (Linux's `icsk_ca_state`, less its CWR and
/// Disorder, which nothing here needs apart).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LossState {
    /// Nothing deemed lost.
    Open,
    /// Fast recovery (RFC 6675 §5): losses found by RACK, or by duplicate
    /// ACKs without SACK, are being repaired.
    Recovery,
    /// Recovery after a retransmission timeout (RFC 5681 §3.1).
    Loss,
}

/// F-RTO (RFC 5682): after a timeout, whether the next ACKs show it was
/// spurious, before resending everything the timeout marked lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frto {
    Off,
    /// Step 2: waiting for the ACK of the segment the timeout resent,
    /// which ended at `head_end`.
    First {
        head_end: u32,
    },
    /// Step 3: new data went out instead of retransmissions; waiting for
    /// the next ACK. `rp` is RecoveryPoint, SND.NXT at step 2.
    Second {
        rp: u32,
    },
}

/// Unbacked head-only opportunities inside the original backed-off interval.
/// The clock starts on the matching owner attempt, never on generation.
#[derive(Clone, Copy, Debug)]
struct RecoveryProbe {
    seq: u32,
    len: u32,
    issued: Instant,
    due: Option<Instant>,
    remaining: u8,
}

/// A loss response, kept so it can be undone if it turns out spurious
/// (Linux's `undo_marker` and what goes with it).
#[derive(Debug, Default)]
struct Undo {
    /// SND.UNA when the episode began; `None` when nothing is to undo.
    marker: Option<u32>,
    /// RFC 4015 step (0): pipe_prev = max(FlightSize, ssthresh), what
    /// ssthresh goes back to.
    pipe_prev: u32,
    /// Whether the episode includes a timeout, and SRTT (plus two ticks of
    /// the clock) and RTTVAR before it, for RFC 4015 step (11).
    timeout: bool,
    srtt_prev: Duration,
    rttvar_prev: Duration,
    /// TSval of the episode's first retransmission: RFC 3522's
    /// RetransmitTS.
    retrans_ts: Option<u32>,
    /// The first ACK of that retransmission, which ends here, has not come
    /// yet: the one Eifel looks at. `None` once it has.
    eifel_end: Option<u32>,
    /// What the episode retransmitted and no D-SACK has reported yet (RFC
    /// 3708); `None` once there is too much to follow.
    retrans: Option<Vec<(u32, u32)>>,
}

/// Retransmitted ranges followed per episode for D-SACK undo.
const MAX_UNDO_RANGES: usize = 256;
/// The clock granularity RFC 4015 step (0) pads SRTT_prev with: the
/// timestamp clock's millisecond.
const CLOCK_TICK: Duration = Duration::from_millis(1);

/// What an ACK said, for loss recovery.
#[derive(Debug, Clone, Copy)]
struct AckEvent {
    ack: u32,
    /// It advanced SND.UNA, by `acked` bytes.
    advanced: bool,
    acked: u32,
    /// What the scoreboard counted newly delivered.
    d: Delivery,
    dsack: Option<SackBlock>,
    /// A duplicate ACK (RFC 5681 §2).
    dup: bool,
    /// Bytes outstanding before it.
    flight: u32,
    /// Its TSecr, if any.
    ecr: Option<u32>,
    /// The round trip it measured, if any.
    rtt: Option<Duration>,
    /// Its delivery rate sample, if it delivered anything.
    rs: Option<RateSample>,
    /// Its ECN feedback reports CE marks.
    ce: bool,
}

/// Choice of congestion controller.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CongestionKind {
    /// CUBIC (RFC 9438), with HyStart++ (RFC 9406) in its first slow
    /// start: Linux's default, and this one's. After a loss it regrows
    /// the window along a cubic curve of the time since, which fills a
    /// long, fast path far sooner than a segment per round trip does,
    /// and is no slower than NewReno where NewReno does well.
    #[default]
    Cubic,
    /// NewReno (RFC 5681, with RFC 6582's partial-ACK handling).
    NewReno,
    /// HighSpeed TCP (RFC 3649).
    HighSpeed,
    /// BBR (draft-ietf-ccwg-bbr, "BBRv3"): paces at a model of the path's
    /// bottleneck bandwidth, with about a bandwidth-delay product in flight,
    /// instead of growing the window until a queue overflows. It keeps the
    /// bottleneck's queue short, and holds its rate through random loss
    /// below 2% that would cut a loss-based controller's to a fraction:
    /// the choice for long, lossy paths. It always paces, whatever
    /// [`ConnConfig::pacing`] says. Not the default, as it is not on
    /// Linux: at a shallow bottleneck queue it can take more than its share
    /// from CUBIC flows, which read its losses as congestion where it does
    /// not.
    Bbr,
    /// Experimental BBRv1-style controller; not the BBRv3 model.
    Bbr1,
}

/// A controller of `kind` for segments of `mss` bytes, told whether
/// sending is paced.
fn make_cc(
    kind: CongestionKind,
    mss: u32,
    paced: bool,
    now: Instant,
    linux_parity: bool,
    gentle_bbr1_startup:bool,
    bbr_initial_pacing_rate:Option<u64>,
    recovery_probe_bw:bool,
) -> Box<dyn CongestionController> {
    let mut cc: Box<dyn CongestionController> = match kind {
        CongestionKind::Cubic => Box::new(Cubic::new(mss).with_linux_parity(linux_parity)),
        CongestionKind::NewReno => Box::new(NewReno::new(mss)),
        CongestionKind::HighSpeed => Box::new(HighSpeed::new(mss)),
        CongestionKind::Bbr => Box::new(Bbr::new(mss, now).with_initial_pacing_rate(bbr_initial_pacing_rate)),
        CongestionKind::Bbr1 => Box::new(Bbr1::new(mss, now).with_gentle_startup(gentle_bbr1_startup).with_initial_pacing_rate(bbr_initial_pacing_rate).with_recovery_probe_bw(recovery_probe_bw)),
    };
    cc.set_paced(paced || cc.model_based());
    cc
}

/// Connection configuration.
///
/// Build one from `ConnConfig::default()` with the chainable setters:
/// `ConnConfig::default().local_port(40000).remote_port(80)`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ConnConfig {
    /// Our address. The engine never writes IP headers; the addresses key
    /// the initial sequence number, and give the address family the path
    /// MTU floor depends on. `None` by default.
    pub local_addr: std::option::Option<SocketAddr>,
    /// The peer's address, as for `local_addr`. `None` by default.
    pub remote_addr: std::option::Option<SocketAddr>,
    /// Our TCP port.
    pub local_port: u16,
    /// The peer's TCP port.
    pub remote_port: u16,
    /// The largest segment we accept, advertised in our SYN, and the cap
    /// on what we send. 1460 by default.
    pub mss: u16,
    /// Optional local-only SYN advertisement; not a send or route MTU change.
    pub syn_advertised_mss: Option<u16>,
    /// Do not offer window scaling (RFC 7323), which is offered by default.
    pub no_window_scaling: bool,
    /// Offer timestamps (RFC 7323); used only if the peer offers them too.
    /// On by default, as on Linux: they give an RTT sample with every ACK,
    /// which a retransmission cannot make ambiguous, and PAWS against old
    /// duplicates once sequence numbers wrap. They cost 12 bytes of every
    /// segment.
    pub enable_timestamps: bool,
    /// Offer SACK (RFC 2018); used only if the peer offers it too. On by
    /// default: without it a receiver can only report the first hole in the
    /// stream, a sender repairs one hole per round trip, and neither RACK
    /// nor the tail loss probe (RFC 8985), which need it, can run.
    pub enable_sack: bool,
    /// The congestion controller. CUBIC by default.
    pub congestion: CongestionKind,
    /// Pace sending (as Linux's `fq` does, or its internal pacing): spread
    /// each round trip's data over the round trip at about the rate cwnd
    /// allows (twice cwnd/SRTT in slow start, 1.2 times after), a
    /// millisecond's worth at a time, rather than send what each ACK lets
    /// go at once. Bursts that overflow a shallow bottleneck queue go away,
    /// slow start's included. The timer it runs on is part of
    /// [`Conn::next_deadline`]. BBR paces whatever this says. On by
    /// default.
    pub pacing: bool,
    /// Start again from the initial window after sending nothing for an
    /// RTO (RFC 5681 §4.1): the window halves for every RTO of the spell,
    /// down to the initial window, as on Linux with
    /// `tcp_slow_start_after_idle` (on by default there too). What the
    /// path carried before a pause is no measure of what it will take
    /// after, and a full window sent at once may overflow a queue others
    /// have filled meanwhile. Off, the window is kept for up to five
    /// minutes of disuse, as RFC 7661 allows. On by default.
    pub slow_start_after_idle: bool,
    /// Probe an idle connection with keepalives. Off by default.
    pub keepalive: bool,
    /// Idle time before the first keepalive probe. 300 s by default.
    pub keepalive_idle: Duration,
    /// Time between unanswered keepalive probes. 15 s by default.
    pub keepalive_interval: Duration,
    /// Unanswered keepalive probes before the connection is reset. 3 by
    /// default.
    pub keepalive_count: u32,
    /// Initial send buffer size in bytes: written data queued or not yet
    /// acknowledged. [Auto-tuning](Self::autotune) grows it up to
    /// `send_buf_max`. 1 MiB by default.
    pub send_buf_size: usize,
    /// Initial receive buffer size in bytes, which bounds the advertised
    /// window. [Auto-tuning](Self::autotune) grows it up to
    /// `recv_buf_max`. 1 MiB by default.
    pub recv_buf_size: usize,
    /// The most auto-tuning grows the send buffer to. At or below
    /// `send_buf_size`, the send buffer keeps that size. 16 MiB by default.
    pub send_buf_max: usize,
    /// The most auto-tuning grows the receive buffer to, which also sets
    /// the window scale offered in the handshake (RFC 7323): the window
    /// can only grow as far as that lets it be advertised. At or below
    /// `recv_buf_size`, the receive buffer keeps that size. 16 MiB by
    /// default.
    pub recv_buf_max: usize,
    /// Grow the buffers as the path needs, as Linux does. The receive
    /// buffer follows what the application reads per round trip (dynamic
    /// right-sizing), to twice that and more, so the window never holds a
    /// sender back that the application keeps up with; the send buffer
    /// follows the congestion window, to twice it, so the application can
    /// keep a growing window full. Without it, a connection moves at most
    /// one buffer per round trip: 1 MiB at 250 ms is 33 Mbit/s.
    ///
    /// Buffers only grow while data flows, and go back to their initial
    /// sizes when the connection closes, or once it has sat idle, nothing
    /// buffered either way, for an RTO (at least a second); a receive
    /// window already advertised stays open until the peer has used it.
    /// What all connections grow by together is bounded process-wide
    /// (256 MiB); past that they stay as they are. On by default.
    pub autotune: bool,
    /// How long FIN-WAIT-2 may go without hearing from the peer before the
    /// connection is reset, once it has been [released](Conn::release).
    /// RFC 9293 §3.10.7.4 allows a timeout here; a peer that never sends
    /// its FIN would otherwise hold an abandoned connection forever. Like
    /// Linux's `tcp_fin_timeout`, it spares a mere half-close
    /// ([`Conn::close`]): the application is still reading, and the peer
    /// may send for as long as it likes. Measured from the release or the
    /// last segment received, whichever is later. `None` waits forever.
    /// 60 s by default.
    pub fin_wait2_timeout: Option<Duration>,
    /// How long TIME-WAIT lasts. 60 s by default, as on Linux; RFC 9293
    /// asks for 2*MSL (4 minutes).
    pub time_wait: Duration,
    /// Turn off the Nagle algorithm (RFC 9293 §3.7.4), as `TCP_NODELAY`
    /// does: a write shorter than a segment goes out at once even with data
    /// in flight, instead of waiting for it to be acknowledged. For
    /// request/response traffic that writes a message in pieces, or that
    /// cannot wait out a delayed ACK. Off by default;
    /// [`Conn::set_nodelay`] changes it on an open connection.
    pub nodelay: bool,
    /// Paired WBD middle endpoint: cumulative ACK after three full segments
    /// in steady in-order traffic. OS-facing endpoints retain two.
    pub(crate) middle_ack_three: bool,
    /// Explicit paired Middle steady in-order ACK ratio (0 preserves original).
    pub(crate) middle_ack_ratio: u32,
    pub(crate) middle_ack2_linux: bool,
    /// Experimental SACK compression on paired middle TCP only.
    pub(crate) middle_sack_compress: bool,
    pub(crate) middle_sack_rotate: bool,
    pub(crate) middle_sack_sample: bool,
    pub(crate) middle_sack_linux: bool,
    pub(crate) middle_sack_no_reregister: bool,
    pub(crate) middle_paws_disordered_ack: bool,
    /// Native owner diagnostic: bounded packet pacing burst, no accumulated late catch-up.
    pub(crate) native_bounded_pacing: bool,
    /// Native paired Middle TCP experiment: existing quantum cap in MSS.
    pub(crate) native_pace_quantum_mss: u32,
    /// Lab-only comparison: 0 baseline, 2 actual native service epoch.
    pub(crate) native_feedback_mode: u8,
    /// Lab-only ceiling on the existing TCP pacing rate (payload bytes/s).
    pub(crate) native_pace_ceiling: Option<u64>,
    /// Lab-only relay admission bound on fresh, not yet generated data.
    /// Never limits the already outstanding TCP window or retransmits.
    pub(crate) relay_pending_limit: Option<usize>,
    pub(crate) gentle_bbr1_startup:bool,
    pub(crate) bbr_initial_pacing_rate:Option<u64>,
    /// Product owner reserves no more than one native batch per flow event.
    pub(crate) native_owner_turn: bool,
    /// One integrated Middle BBR1 recovery policy; OFF is the original TCP control.
    pub(crate) middle_recovery: bool,
    /// H3299 local-only precise Middle DATA retry marks, enabled at cold construction.
    pub(crate) middle_retrans_marks: bool,
    pub(crate) middle_retrans_log: bool,
    /// Lab comparison: keep the RFC 8985 reordering window instead of its zero shortcut.
    pub(crate) rack_keep_reo_window: bool,
    /// Opt-in M0 behavior-alignment profile; not a claim of Linux equivalence.
    pub(crate) linux_parity: bool,
    /// Explicit Congestion Notification (RFC 3168, and RFC 9768's
    /// AccECN): whether to ask for it in the handshake, and accept it. By
    /// default a peer's request is accepted, and none made, as on Linux.
    /// The engine writes no IP headers: `vclient` and `slirp` set the
    /// codepoints it asks for, and pass on the marks that arrive.
    pub ecn: EcnMode,
    /// Packetization Layer Path MTU Discovery (RFC 4821): whether the
    /// connection finds the path MTU from what gets delivered, where ICMP
    /// messages do not tell it (see [`MtuProbing`]). By default, once
    /// full-sized segments keep timing out, as on Linux.
    pub mtu_probing: MtuProbing,
    /// TCP Fast Open (RFC 7413), for a connection opened with
    /// [`Conn::accept_syn`], as Linux's `TCP_FASTOPEN` does on a listener:
    /// a SYN asking for a cookie is given one, and the data of a SYN that
    /// brings a valid cookie back is taken at once, readable before the
    /// handshake completes, and the application may answer it straight
    /// away. A request and its response then take one round trip, not two.
    ///
    /// The cookie is a MAC of the peer's address, which proves the SYN
    /// comes from it, so `local_addr` and `remote_addr` must be set. At
    /// most 64 connections with such data wait for their handshake at a
    /// time (RFC 7413 §5.1); past that, a SYN's data waits for the
    /// handshake, as it does without Fast Open.
    ///
    /// Off by default, as on Linux, because the application has to be
    /// ready for what RFC 7413 §6 warns of: a SYN may be duplicated on the
    /// way, and its data delivered twice, to two connections. Only
    /// requests safe to repeat belong in a SYN. `vclient` sends them
    /// (see its `ClientConfig::tcp`).
    ///
    /// On `wasm32-unknown-unknown`, which has no entropy source, the key
    /// the cookies are made with can be guessed (as can ISNs and SYN
    /// cookies): a peer may then forge a cookie for an address it does
    /// not own, and have its SYN's data taken and answered, which makes
    /// the server an amplifier for spoofed traffic towards that address.
    /// Leave it off there when peers may be hostile.
    pub fast_open: bool,
}

setters! {
    ConnConfig {
        some local_addr: SocketAddr;
        some remote_addr: SocketAddr;
        set local_port: u16;
        set remote_port: u16;
        set mss: u16;
        set no_window_scaling: bool;
        set enable_timestamps: bool;
        set enable_sack: bool;
        set congestion: CongestionKind;
        set pacing: bool;
        set slow_start_after_idle: bool;
        set keepalive: bool;
        set keepalive_idle: Duration;
        set keepalive_interval: Duration;
        set keepalive_count: u32;
        set send_buf_size: usize;
        set recv_buf_size: usize;
        set send_buf_max: usize;
        set recv_buf_max: usize;
        set autotune: bool;
        set fin_wait2_timeout: Option<Duration>;
        set time_wait: Duration;
        set nodelay: bool;
        set ecn: EcnMode;
        set mtu_probing: MtuProbing;
        set fast_open: bool;
    }
}

impl Default for ConnConfig {
    fn default() -> Self {
        Self {
            local_addr: None,
            remote_addr: None,
            local_port: 0,
            remote_port: 0,
            mss: DEFAULT_MSS,
            syn_advertised_mss: None,
            no_window_scaling: false,
            enable_timestamps: true,
            enable_sack: true,
            congestion: CongestionKind::default(),
            pacing: true,
            slow_start_after_idle: true,
            keepalive: false,
            keepalive_idle: DEFAULT_KEEPALIVE_IDLE,
            keepalive_interval: DEFAULT_KEEPALIVE_INTERVAL,
            keepalive_count: DEFAULT_KEEPALIVE_COUNT,
            send_buf_size: DEFAULT_SEND_BUF,
            recv_buf_size: DEFAULT_RECV_BUF,
            send_buf_max: DEFAULT_SEND_BUF_MAX,
            recv_buf_max: DEFAULT_RECV_BUF_MAX,
            autotune: true,
            fin_wait2_timeout: Some(DEFAULT_FIN_WAIT2_TIMEOUT),
            time_wait: TIME_WAIT_DURATION,
            nodelay: false,
            middle_ack_three: false,
            middle_ack_ratio: 0,
            middle_ack2_linux: false,
            middle_sack_compress: false,
            middle_sack_rotate: false,
            middle_sack_sample: false,
            middle_sack_linux: false,
            middle_sack_no_reregister: false,
            middle_paws_disordered_ack: false,
            native_bounded_pacing: false,
            native_pace_quantum_mss: 32,
            native_feedback_mode: 0,
            native_pace_ceiling: None,
            relay_pending_limit: None,
            gentle_bbr1_startup:false,
            bbr_initial_pacing_rate:None,
            native_owner_turn: false,
            middle_recovery: false,
            middle_retrans_marks: false,
            middle_retrans_log: false,
            rack_keep_reo_window: false,
            linux_parity: false,
            ecn: EcnMode::default(),
            mtu_probing: MtuProbing::default(),
            fast_open: false,
        }
    }
}

impl ConnConfig {
    /// The most the send buffer grows to.
    fn send_max(&self) -> usize {
        if self.autotune {
            self.send_buf_max.max(self.send_buf_size)
        } else {
            self.send_buf_size
        }
    }

    /// The most the receive buffer grows to.
    fn recv_max(&self) -> usize {
        if self.autotune {
            self.recv_buf_max.max(self.recv_buf_size)
        } else {
            self.recv_buf_size
        }
    }

    /// The window scale to offer: enough to advertise the largest receive
    /// buffer (RFC 7323 §2.3), so it can grow after the handshake has fixed
    /// the shift. But no coarser than half the initial buffer: the window
    /// is advertised in whole units, rounded up, so the buffer takes up to
    /// a unit more than its size, and a small one would take several times
    /// its size.
    fn rcv_wscale(&self) -> u8 {
        if self.no_window_scaling {
            return 0;
        }
        let max = self.recv_max();
        let mut shift = 0u8;
        while shift < 14 && max >> shift > 65535 {
            shift += 1;
        }
        while shift > 0 && 1usize << shift > self.recv_buf_size / 2 {
            shift -= 1;
        }
        shift
    }
}

// Direction-specific sustained BDP witness; lifetime maxima survive an
// actual idle reset so the Stop receipt describes the pressure run.
#[derive(Default)]
struct H3300Maturity{
    epochs:u64,primary:u64,secondary:u64,peak:u32,low_epochs:u8,
    max_epochs:u64,max_primary:u64,max_secondary:u64,max_mature_peak:u32,
}
impl H3300Maturity{
    fn idle(&mut self){
        self.epochs=0;self.primary=0;self.secondary=0;self.peak=0;self.low_epochs=0;
    }
    fn observe(&mut self,primary:u64,secondary:u64,active:bool,bdp:u32,uncapped:bool){
        self.primary=self.primary.saturating_add(primary);
        self.secondary=self.secondary.saturating_add(secondary);
        self.max_primary=self.max_primary.max(self.primary);
        self.max_secondary=self.max_secondary.max(self.secondary);
        if active{
            self.epochs=self.epochs.saturating_add(1);
            self.max_epochs=self.max_epochs.max(self.epochs);
            // Freeze the sustained reference while a cap is in force.
            // A cap-limited low sample cannot redefine the target.
            if uncapped{self.peak=self.peak.max(bdp);}
        }
        if self.mature(){self.max_mature_peak=self.max_mature_peak.max(self.peak);}
    }
    fn mature(&self)->bool{
        self.epochs>=6&&self.primary.max(self.secondary)>=8*1024*1024
    }
    fn cap(&mut self,old:Option<u32>,active:bool,high:bool,bdp:u32,mss:u32,max:u32)->Option<u32>{
        if high{self.low_epochs=0;}else if old.is_some(){self.low_epochs=self.low_epochs.saturating_add(1);}else{self.low_epochs=0;}
        if !self.mature(){return old}
        if high&&active{
            // First cap uses the peak accepted/generated/delivered BDP
            // across the >=6 active epochs, NOT this one startup sample.
            // Preserve at least two thirds of that reference while active.
            let floor=mss.saturating_mul(128).max(((u64::from(self.peak)*2)/3) as u32).min(max);
            let start=self.peak.max(floor).min(max);
            Some(old.map_or(start,|old|{
                let lower=old.saturating_sub(old/16).max(floor).min(max);
                let upper=old.saturating_sub(old/32).max(floor).min(max);
                bdp.max(floor).min(max).clamp(lower,upper)
            }))
        }else if !high{
            old.and_then(|old|{
                let next=old.saturating_add((old/8).max(mss.saturating_mul(16)));
                let recovered=self.low_epochs>=3&&u64::from(next)*4>=u64::from(self.peak)*5;
                (next<max&&!recovered).then_some(next)
            })
        }else{old}
    }
}

/// A virtual TCP connection.
///
/// `Conn` is single-threaded; if you need to share it across threads, wrap it
/// in your own `Mutex`. All methods that produce outgoing wire bytes return
/// them as `Vec<Vec<u8>>` so the caller can decide how to actually transmit.
pub struct Conn {
    cfg: ConnConfig,

    state: State,
    closed: bool,

    // Send / receive buffers and sequence space.
    send_buf: std::option::Option<SendBuf>,
    recv_buf: std::option::Option<RecvBuf>,
    snd_wnd: u32, // remote advertised window (already scaled)
    /// MAX.SND.WND (RFC 5961 §5): the largest window the peer has offered,
    /// which bounds how far below SND.UNA a genuine ACK can be.
    max_snd_wnd: u32,
    mss: u16,
    /// The most the peer takes, and we send, whatever the path: the peer's
    /// MSS capped by ours (Linux's `mss_clamp`).
    mss_clamp: u16,
    /// The most the path lets us send with, from Packet Too Big messages
    /// (see [`Conn::set_path_mtu`]): caps `mss` from then on, the
    /// handshake's included.
    path_mss: u16,
    /// PLPMTUD's search (RFC 4821), which caps `mss` too while it runs.
    plpmtud: Search,
    /// Its probe in flight.
    mtu_probe: Option<Probe>,
    /// A timeout lowered the MSS for a suspected black hole, and its
    /// retransmission at the new size is on its way: if that is ACKed
    /// before another timeout, the losses were the segments' size, not
    /// congestion (see `undo_black_hole`).
    black_hole_undo: bool,
    cc: Box<dyn CongestionController>,

    // RTO management.
    rto: RtoState,
    rto_deadline: std::option::Option<Instant>,
    retries: u32,
    /// What is in flight, SACKed and deemed lost, segment by segment.
    score: Scoreboard,
    /// Where loss recovery stands.
    ca: LossState,
    /// RecoveryPoint (RFC 6675), RFC 6582's `recover`: SND.NXT when the
    /// current, or last, recovery episode began. Whatever was sent before
    /// it and is deemed lost is resent before new data, as the window
    /// allows, so a lost flight is repaired in a few round trips, not a
    /// hole per round trip.
    recover: u32,
    /// Our SYN or SYN-ACK timed out and was resent. The data transfer then
    /// starts from the loss window (RFC 5681 §3.1), not the initial window.
    syn_lost: bool,
    /// When we last answered an invalid segment (a challenge ACK or an
    /// out-of-window duplicate), for the RFC 5961 §7 throttle.
    last_oow_ack: std::option::Option<Instant>,
    /// Duplicate ACKs since the last new one, from a peer without SACK.
    dup_acks: u32,
    /// The segments those duplicates say left the network, in bytes
    /// (Linux's Reno `sacked_out`).
    reno_sacked: u32,
    /// What the current, or last, loss response would take undoing.
    undo: Undo,
    /// Where F-RTO stands.
    frto: Frto,
    recovery_probe: Option<RecoveryProbe>,
    // First data timeout: Open / Recovery / Loss; armed, attempted, due, sent.
    recovery_counts: [u64; 7],
    // Waves, generated neighbouring retries, generated repair bytes.
    recovery_region_counts: [u64; 3],
    recovery_sparse_counts: [u64; 3],
    recovery_pressure_counts: [u64; 3],
    recovery_early_head: Option<u32>,
    // H3172 trial: exact H2931 thresholds only; no change to BBR gain or ordinary RTO.
    recovery_h2931: bool,
    recovery_early_armed: u64,
    // Mode5: new admitted DATA earns 10% extra-repair credit. Ordinary TCP
    // retransmission is not charged to this incremental budget.
    recovery_first_bytes: u64,
    recovery_extra_bytes: u64,
    recovery_sack_progress: Option<Instant>,
    recovery_last_attempt: Option<(u32, Instant)>,
    recovery_progress_counts: [u64; 2],
    /// RFC 4015 step (11) is due on the first RTT sample from data sent
    /// after a spurious timeout: SRTT_prev, RTTVAR_prev, and SND.NXT when
    /// the timeout fired.
    rto_adapt: Option<(Duration, Duration, u32)>,
    /// PRR (RFC 6937): bytes delivered and sent since fast recovery began,
    /// and the flight it began with.
    prr_delivered: u64,
    prr_out: u64,
    recover_fs: u32,
    /// RACK's reordering timer (RFC 8985 §5.4): when what was sent before
    /// the last delivered segment, and is not yet deemed lost, will be.
    reo_deadline: std::option::Option<Instant>,
    /// The tail loss probe timeout (RFC 8985 §7.2).
    pto_deadline: std::option::Option<Instant>,
    /// TLP.end_seq: SND.NXT when the probe in flight went out.
    tlp_end: Option<u32>,
    /// TLP.is_retrans: that probe resent the last segment.
    tlp_retrans: bool,
    /// Congestion window validation (RFC 7661): what the path has carried
    /// lately, and since when cwnd has been more than twice that (the
    /// non-validated phase).
    pipe_ack: PipeAck,
    nvp_since: Option<Instant>,
    /// When data last went out, for the restart after idle (Linux's
    /// `lsndtime`).
    last_data_sent: Option<Instant>,
    snd_small_end: Option<u32>,
    /// An RTT sample came in since the last probe (RFC 8985 §7.3), so
    /// probes cannot keep SRTT from following a longer path.
    rtt_sampled: bool,
    /// cwnd held back data that was ready to go since the last ACK (for
    /// BBR's C.is_cwnd_limited).
    cwnd_blocked: bool,
    /// Whether cwnd was in use over the current window of data, as Linux's
    /// tcp_cwnd_validate keeps it: cwnd held data back, or the most the
    /// window had in flight (`max_flight`), until SND.UNA passes
    /// `cwnd_usage_seq`, SND.NXT when the window began. What the
    /// controllers' growth goes by (RFC 7661): with pacing, what is in
    /// flight when an ACK comes is short of cwnd even for a sender that
    /// fills it, as the rest of the round's data waits on the pacer.
    is_cwnd_limited: bool,
    max_flight: u32,
    cwnd_usage_seq: u32,

    // Pacing: a token bucket filled at the pacing rate, holding up to two
    // send quanta (see `pace_quantum`).
    /// Bytes that may go now; negative once a segment overdrew it.
    pace_credit: f64,
    /// When the credit was last brought up to date.
    pace_stamp: Instant,
    /// When enough credit will have built up to send again, while data is
    /// held back by pacing alone.
    pace_deadline: std::option::Option<Instant>,
    native_resume: Option<Instant>,
    // Latest accepted planned departure, not the connection event clock.
    native_edt_tail: Option<Instant>,
    native_credit: usize,
    native_waiting: bool,
    // Latest actual upstream empty observation, not an inference from SendBuf.
    native_source_dry: bool,
    native_ack_grant_deferred:u64,
    /// The smoothed round trip pacing goes by: SRTT's average (1/8) of
    /// the send-to-ACK times of the newest segment each ACK delivers,
    /// taken to the nanosecond as Linux takes its SRTT to the microsecond.
    /// The RTO's SRTT will not do: its samples between timed segments come
    /// from timestamp echoes, rounded up to the millisecond, and a path
    /// shorter than that would be paced at a fraction of what it carries.
    pace_srtt: Option<Duration>,
    /// How late the pacing timer was when data it held back was last
    /// looked at again (see `pace_ready`).
    pace_late: Duration,

    // Delayed ACK (RFC 9293 §3.8.6.3, RFC 5681 §4.2).
    /// When the ACK held back for data received goes out on its own,
    /// unless something we send first carries it.
    delack_deadline: std::option::Option<Instant>,
    ack_timeout: Duration,
    // H3175 experiment: only the existing compression deadline ceiling.
    sack_delay_cap:Duration,
    sack_ack_base: Option<u32>,
    sack_ack_immediate: u8,
    sack_ack_pending: u8,
    sack_tail_due: bool,
    sack_ack_deferred: u64,
    // Probe-only cumulative observations: saved-equivalent pending ACKs,
    // new-block flush, old-block promotion flush, timer flush, max pending.
    #[cfg(feature="m0_v4_probe")]
    m0_sack_merge: [u64;7],
    #[cfg(feature="m0_v4_probe")]
    m0_paws: [u64;15],
    #[cfg(feature="m0_v4_probe")]
    m0_sack_samples: Vec<(u32,u32,Instant,u32)>,
    #[cfg(feature="m0_v4_probe")]
    m0_sack_sample_skipped: u64,
    /// Segments still to be ACKed at once, not delayed (Linux's quick-ACK
    /// mode): at the start of the connection, after an idle spell, and
    /// after a duplicate, when the sender's window is small and waiting on
    /// every ACK.
    quick_acks: u32,
    /// Our data answers the peer's within a delayed ACK's time (Linux's
    /// ping-pong mode): the ACK rides on the answer, so quick ACKs would
    /// only add segments. Ends when a delayed ACK has to go out alone.
    pingpong: bool,
    /// The largest segment the peer has sent, up to our MSS (Linux's
    /// `rcv_mss`): how "full-sized" is measured.
    rcv_mss: u32,
    /// When data last came in.
    last_data_recv: std::option::Option<Instant>,
    /// A segment shorter than `rcv_mss` is among those not yet ACKed: a
    /// sender with Nagle on holds its next one back until this ACK.
    ack_pushed: bool,
    ack_pushed2: bool,
    ack_last_small_mss: u32,
    ack_last_wnd: u32,
    #[cfg(feature="m0_v4_probe")]
    m0_ack2: [u64;8],
    // Diagnostic cause counts: immediate, quick, cumulative, timer, drained, window.
    m0_ack_causes: [u64; 6],

    // Buffer auto-tuning.
    /// Where buffer growth is drawn from, process-wide.
    budget: &'static Budget,
    /// A share of it this connection's growth is also held to, where its
    /// owner keeps one (a slirp namespace), so that one peer cannot take
    /// all of it.
    budget_share: Option<Arc<Budget>>,
    /// What this connection's buffers have grown by, drawn from `budget`.
    grown: usize,
    /// The receive buffer's share of `grown`. Its limit may stand higher
    /// after an idle spell gave the growth back: a window already
    /// advertised is not taken back, and the limit settles as it is used.
    rcv_grown: usize,
    /// The application's last write did not fit the send buffer (Linux's
    /// `SOCK_NOSPACE`): only then can a larger one help.
    snd_nospace: bool,
    /// Dynamic right-sizing of the receive buffer.
    rcv_space: RcvSpace,

    // Window scaling (RFC 7323).
    snd_wnd_shift: u8,
    rcv_wnd_shift: u8,
    wscale_ok: bool,

    // Timestamps.
    ts_enabled: bool,
    ts_ok: bool,
    ts_recent: u32,
    /// When TS.Recent was last set, for the PAWS idle rule (RFC 7323 §5.5).
    ts_recent_stamp: Instant,
    /// TSval is milliseconds since `ts_base` plus `ts_offset`: monotonic,
    /// since a wall clock stepped back by NTP would have the peer's PAWS
    /// drop everything we send, and offset so TSvals do not reveal the
    /// host's clock (RFC 7323 §7.1). The clock is the process's and the
    /// offset is per pair of addresses, not per connection, as on Linux:
    /// a new connection to a host then carries TSvals past the last one's,
    /// which is what lets its SYN take over a 4-tuple in TIME-WAIT (RFC
    /// 6191), and a per-connection offset would have refused half of them.
    ts_base: Instant,
    ts_offset: u32,
    /// Last.ACK.sent (RFC 7323 §4.3): the ACK field we last sent.
    last_ack_sent: Option<u32>,

    // SACK.
    sack_enabled: bool,
    sack_ok: bool,
    /// Data received twice, for the first SACK block of the next ACK: a
    /// D-SACK (RFC 2883), which tells the sender its retransmission was
    /// not needed, or that the network duplicated a segment.
    dsack_out: Option<SackBlock>,

    // SND.WL1 / SND.WL2: SEQ and ACK of the segment that last set snd_wnd.
    snd_wl: Option<(u32, u32)>,

    // Right edge of the receive window as last advertised (RCV.NXT +
    // RCV.WND), once an ACK has carried one.
    rcv_adv: Option<u32>,
    // Experimental receiver-side Middle pressure; sampled by the native owner only.
    h3300_rx_cap: Option<u32>,
    h3300_rx_sample: Option<(Instant,u64,u64,u64,u64)>,
    h3300_rx_high_seen: bool,
    h3300_rx_idle_since: Option<Instant>,
    h3300_tx_cap: Option<u32>,
    h3300_tx_idle_since: Option<Instant>,
    h3300_rx_mature:H3300Maturity,
    h3300_tx_mature:H3300Maturity,
    h3300_rx_caps: [u32;3],
    h3300_tx_caps: [u32;3],
    h3300_epochs: u64,
    h3300_high_epochs:u64,
    h3300_last_rtt_us:u64,

    /// Text that came in the peer's SYN, held until ESTABLISHED (RFC 9293
    /// §3.10.7.2-3): before the handshake completes, the SYN may come from
    /// a spoofed source.
    syn_data: Vec<u8>,
    /// Where the data our SYN carried ended, once SND.NXT went back for it
    /// to follow the handshake: below this, data at SND.NXT has been sent
    /// before, and is a retransmission to ECN (RFC 3168 §6.1.5).
    syn_data_end: Option<u32>,
    /// The peer's initial sequence number, which a retransmission of its
    /// SYN repeats. RCV.NXT alone does not give it once Fast Open data has
    /// moved it past the SYN.
    irs: u32,

    // Deferred FIN.
    fin_pending: bool,
    pending_fin_seq: u32,

    // Our own FIN. close() only queues it: it goes out once every byte
    // written before it has been sent, since the FIN takes the sequence
    // number right after the last data byte.
    fin_queued: bool,
    fin_sent: bool,
    /// When the owner let go of the connection (see [`Conn::release`]).
    released: Option<Instant>,

    // Persist (zero-window probing).
    persist_deadline: std::option::Option<Instant>,
    persist_backoff: Duration,
    /// Zero-window probes sent since the peer was last heard from, which
    /// is what tells a receiver that is only slow to read from a dead one
    /// (Linux's `icsk_probes_out`).
    probes_out: u32,
    /// Zero-window probes sent since the release, answered or not.
    orphan_probes: u32,

    // TIME-WAIT.
    time_wait_deadline: std::option::Option<Instant>,

    // Keepalive.
    keepalive_deadline: std::option::Option<Instant>,
    keepalive_sent: u32,
    last_recv: Instant,

    // Lifecycle flags.
    established_signaled: bool,
    fin_recvd_signaled: bool,
    graceful_close: bool,

    // Output queue drained by callers via [`take_outgoing`] / returned from methods.
    outgoing: Vec<Vec<u8>>,
    /// The IP-ECN codepoint each of `outgoing` is to be sent with, and
    /// those of the segments last drained (see `ecn_marks`).
    outgoing_ecn: Vec<IpEcn>,
    last_marks: Vec<IpEcn>,
    outgoing_retrans: Vec<usize>,
    last_retrans: Vec<usize>,

    /// TCP Fast Open (RFC 7413).
    tfo: FastOpen,

    // ECN (RFC 3168, RFC 9768).
    ecn: Ecn,
    /// The codepoint the segment being processed arrived with.
    rx_ecn: IpEcn,
    /// A reduction for ECN feedback is under way (Linux's CWR state), until
    /// data past this, SND.NXT when it began, is acknowledged: one per
    /// window of data, as for losses (RFC 3168 §6.1.2).
    cwr_high: Option<u32>,

    /// The time, read once at the start of each call into the connection
    /// (see [`clock`](Self::clock)) rather than by every step of it that
    /// needs it: a segment's processing would otherwise read the clock
    /// half a dozen times, which on some hosts costs as much as the rest
    /// of it together.
    now: Instant,

    /// What [`info`](Self::info) reports: counters, what the sender has
    /// been limited by, and how the first slow start ended (and cwnd then).
    stats: Counters,
    chrono: Chronos,
    ss_exit: Option<(SlowStartExit, u32)>,
}

impl std::fmt::Debug for Conn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Conn")
            .field("state", &self.state)
            .field("local_port", &self.cfg.local_port)
            .field("remote_port", &self.cfg.remote_port)
            .field("snd_una", &self.send_buf.as_ref().map(|s| s.una()))
            .field("snd_nxt", &self.send_buf.as_ref().map(|s| s.nxt()))
            .field("rcv_nxt", &self.recv_buf.as_ref().map(|r| r.nxt()))
            .finish()
    }
}

impl Conn {
    /// A connection in CLOSED, configured by `cfg`. Open it with
    /// [`connect`](Self::connect) or [`accept_syn`](Self::accept_syn).
    pub fn new(cfg: ConnConfig) -> Self {
        let now = wall_clock();
        let rcv_shift = cfg.rcv_wscale();
        let mss = cfg.mss.max(1);
        let cc = make_cc(cfg.congestion, mss as u32, cfg.pacing, now, cfg.linux_parity,cfg.gentle_bbr1_startup,cfg.bbr_initial_pacing_rate,cfg.middle_recovery);
        let ts_offset = super::secret::keyed_hash((
            "tsval",
            cfg.local_addr.map(|a| a.ip()),
            cfg.remote_addr.map(|a| a.ip()),
        )) as u32;

        Self {
            cfg: cfg.clone(),
            state: State::Closed,
            closed: false,
            send_buf: None,
            recv_buf: None,
            snd_wnd: DEFAULT_WINDOW_SIZE as u32,
            max_snd_wnd: 0,
            mss,
            mss_clamp: mss,
            path_mss: u16::MAX,
            plpmtud: {
                let v6 = cfg
                    .remote_addr
                    .or(cfg.local_addr)
                    .is_some_and(|a| a.is_ipv6());
                let (overhead, floor) = if v6 {
                    (60, IPV6_MIN_PATH_MTU)
                } else {
                    (40, IPV4_MIN_PATH_MTU)
                };
                Search::new(cfg.mtu_probing, overhead, floor, now)
            },
            mtu_probe: None,
            black_hole_undo: false,
            cc,
            rto: RtoState::new(now).with_linux_parity(cfg.linux_parity),
            rto_deadline: None,
            retries: 0,
            score: Scoreboard::new(0, now),
            ca: LossState::Open,
            recover: 0,
            syn_lost: false,
            last_oow_ack: None,
            dup_acks: 0,
            reno_sacked: 0,
            undo: Undo::default(),
            frto: Frto::Off,
            recovery_probe: None,
            recovery_counts: [0; 7],
            recovery_region_counts: [0; 3],
            recovery_sparse_counts: [0; 3],
            recovery_pressure_counts: [0; 3],
            recovery_early_head: None,
            recovery_h2931: cfg.middle_recovery && std::env::var_os("WBD_H3172_H2931").as_deref()==Some(std::ffi::OsStr::new("1")),
            recovery_early_armed: 0,
            recovery_first_bytes: 0,
            recovery_extra_bytes: 0,
            recovery_sack_progress: None,
            recovery_last_attempt: None,
            recovery_progress_counts: [0; 2],
            rto_adapt: None,
            prr_delivered: 0,
            prr_out: 0,
            recover_fs: 1,
            reo_deadline: None,
            pto_deadline: None,
            tlp_end: None,
            tlp_retrans: false,
            pipe_ack: PipeAck::new(now),
            nvp_since: None,
            last_data_sent: None,
            snd_small_end: None,
            rtt_sampled: false,
            cwnd_blocked: false,
            is_cwnd_limited: false,
            max_flight: 0,
            cwnd_usage_seq: 0,
            pace_credit: 0.0,
            pace_stamp: now,
            pace_deadline: None,
            native_resume: None,
            native_edt_tail: None,
            native_credit: usize::MAX,
            native_waiting:false,
            native_source_dry:true,
            native_ack_grant_deferred:0,
            pace_srtt: None,
            pace_late: Duration::ZERO,
            delack_deadline: None,
            ack_timeout: DELAYED_ACK,
            sack_delay_cap:Duration::from_millis(if cfg.middle_sack_compress&&cfg.middle_sack_linux&&cfg.linux_parity&&std::env::var_os("WBD_H3175_SACK2MS").as_deref()==Some(std::ffi::OsStr::new("1")){2}else{1}),
            sack_ack_base: None,
            sack_ack_immediate: 0,
            sack_ack_pending: 0,
            sack_tail_due: false,
            sack_ack_deferred: 0,
            #[cfg(feature="m0_v4_probe")]
            m0_sack_merge: [0;7],
            #[cfg(feature="m0_v4_probe")]
            m0_paws: [0;15],
            #[cfg(feature="m0_v4_probe")]
            m0_sack_samples: Vec::new(),
            #[cfg(feature="m0_v4_probe")]
            m0_sack_sample_skipped: 0,
            quick_acks: 0,
            pingpong: false,
            // Until the peer shows larger, RFC 9293's default send MSS,
            // as Linux's tcp_initialize_rcv_mss assumes.
            rcv_mss: u32::from(mss.min(536)),
            last_data_recv: None,
            ack_pushed: false,
            ack_pushed2: false,
            ack_last_small_mss: 0,
            ack_last_wnd: 0,
            #[cfg(feature="m0_v4_probe")]
            m0_ack2: [0;8],
            m0_ack_causes: [0; 6],
            budget: &autotune::GLOBAL,
            budget_share: None,
            grown: 0,
            rcv_grown: 0,
            snd_nospace: false,
            // What the peer's initial window brings in the first round trip.
            rcv_space: RcvSpace::new(10 * mss as usize),
            snd_wnd_shift: 0,
            rcv_wnd_shift: rcv_shift,
            wscale_ok: false,
            ts_enabled: cfg.enable_timestamps,
            ts_ok: false,
            ts_recent: 0,
            ts_recent_stamp: now,
            ts_base: super::secret::epoch(),
            ts_offset,
            last_ack_sent: None,
            sack_enabled: cfg.enable_sack,
            sack_ok: false,
            dsack_out: None,
            snd_wl: None,
            rcv_adv: None,
            h3300_rx_cap: None,
            h3300_rx_sample: None,
            h3300_rx_high_seen: false,
            h3300_rx_idle_since: None,
            h3300_tx_cap:None,
            h3300_tx_idle_since:None,
            h3300_rx_mature:H3300Maturity::default(),
            h3300_tx_mature:H3300Maturity::default(),
            h3300_rx_caps:[0;3],
            h3300_tx_caps:[0;3],
            h3300_epochs:0,
            h3300_high_epochs:0,
            h3300_last_rtt_us:0,
            syn_data: Vec::new(),
            syn_data_end: None,
            irs: 0,
            fin_pending: false,
            pending_fin_seq: 0,
            fin_queued: false,
            fin_sent: false,
            released: None,
            persist_deadline: None,
            persist_backoff: Duration::ZERO,
            probes_out: 0,
            orphan_probes: 0,
            time_wait_deadline: None,
            keepalive_deadline: None,
            keepalive_sent: 0,
            last_recv: now,
            established_signaled: false,
            fin_recvd_signaled: false,
            graceful_close: false,
            outgoing: Vec::new(),
            outgoing_ecn: Vec::new(),
            last_marks: Vec::new(),
            outgoing_retrans: Vec::new(),
            last_retrans: Vec::new(),
            tfo: FastOpen::default(),
            ecn: Ecn::default(),
            rx_ecn: IpEcn::NOT_ECT,
            cwr_high: None,
            now,
            stats: Counters::default(),
            chrono: Chronos::new(now),
            ss_exit: None,
        }
    }

    /// Read the clock for this call into the connection: every public
    /// method that may send, receive or arm a timer starts with it, and
    /// everything it does from there takes the time from `self.now`.
    #[inline]
    fn clock(&mut self) -> Instant {
        self.now = wall_clock();
        self.now
    }

    /// Owner grants a ready turn, not an extra congestion window. Data stays
    /// in SendBuf when the turn ends; other flows and ingress can run first.
    pub(crate) fn begin_native_turn(&mut self) {
        if self.cfg.native_owner_turn { self.native_credit=32usize.saturating_sub(self.score.native_pending_count()); }
    }
    pub(crate) fn native_turn_enabled(&self)->bool{self.cfg.native_owner_turn}
    /// Existing producer observed an empty receive ring, WouldBlock or EOF.
    pub(crate) fn note_native_source_dry(&mut self) {
        if self.cfg.native_owner_turn && !self.native_source_dry {
            self.native_source_dry = true;
            self.check_app_limited();
        }
    }
    /// Pure ACKs while the send direction is open can advance state
    /// before the next existing native send grant, including when the
    /// peer already half-closed (CloseWait). The same grant gates both
    /// new DATA and paced fast retransmits; control/close input is unchanged.
    pub(crate) fn begin_native_ack_turn(&mut self,seg:&Segment){
        self.begin_native_turn();
        if self.cfg.native_owner_turn && matches!(self.state,State::Established|State::CloseWait)
            && seg.payload.is_empty() && seg.has_flag(flags::ACK)
            && seg.flags&(flags::SYN|flags::FIN|flags::RST|flags::URG)==0
            && self.native_credit!=0
        {self.native_credit=0;self.native_ack_grant_deferred+=1;}
    }

    // --- Accessors ---------------------------------------------------------

    /// The current state.
    #[inline]
    pub fn state(&self) -> State {
        self.state
    }

    /// True once the connection has ended: closed, reset, aborted or timed
    /// out. A connection not yet opened is not closed.
    #[inline]
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The blocking API wakes readers/writers on any teardown, including RST.
    /// Relays must distinguish that wakeup from an actual orderly EOF.
    pub(crate) fn abnormal_end(&self) -> bool {
        self.closed && !self.graceful_close
    }

    /// True once the connection has reached ESTABLISHED at least once.
    #[inline]
    pub fn is_established(&self) -> bool {
        self.established_signaled
    }

    /// True once we have observed the remote's FIN.
    #[inline]
    pub fn fin_received(&self) -> bool {
        self.fin_recvd_signaled
    }

    /// Bytes received and not yet read.
    #[inline]
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn readable(&self) -> usize {
        self.recv_buf.as_ref().map_or(0, |rb| rb.readable())
    }

    // H3239: the native owner may consume an already-selected Local DATA
    // prefix only within the original promised and physically free window.
    // This is observation, never a new advertised edge or receive credit.
    pub(crate) fn local_relay_ready_room(&self)->Option<(u32,usize)>{
        if self.closed||self.state!=State::Established||self.fin_pending||self.released.is_some()||!self.local_relay_reverse_idle(){return None}
        let rb=self.recv_buf.as_ref()?;
        if rb.readable()!=0||rb.ooo_span()!=0{return None}
        let nxt=rb.nxt();
        let promised=self.rcv_adv.filter(|&a|seq_after(a,nxt))?.wrapping_sub(nxt);
        let room=promised.min(rb.window()) as usize;
        (room!=0).then_some((nxt,room))
    }
    pub(crate) fn local_relay_reverse_idle(&self)->bool{
        !self.closed&&self.state==State::Established&&
            self.send_buf.as_ref().is_some_and(|s|s.pending()==0&&s.unacked()==0)&&
            self.score.native_pending_count()==0
    }
    pub(crate) fn local_relay_received(&self,nxt:u32,bytes:usize)->bool{
        !self.closed&&self.state==State::Established&&!self.fin_pending&&
            self.recv_buf.as_ref().is_some_and(|rb|rb.nxt()==nxt&&rb.ooo_span()==0&&rb.readable()==bytes)
    }

    /// H3284 cold observation on the existing owner thread only. No
    /// mutation, buffer release, timer change or keepalive suppression.
    pub(crate) fn reclaim_busy(&self)->bool{
        let buffered=self.send_buf.as_ref().is_some_and(|s|s.pending()!=0||s.unacked()!=0)||
            self.recv_buf.as_ref().is_some_and(|r|r.readable()!=0||r.has_ooo())||
            self.score.native_pending_count()!=0||self.fin_pending;
        if buffered{return true}
        if self.closed||self.state==State::TimeWait{return false}
        self.state!=State::Established||self.fin_queued||self.released.is_some()||
            self.rto_deadline.is_some()||self.reo_deadline.is_some()||self.pto_deadline.is_some()||
            self.native_resume.is_some()||self.persist_deadline.is_some()||self.delack_deadline.is_some()||
            self.recovery_probe.is_some_and(|p|p.due.is_some())
    }

    /// Exact write capacity for a single-owner stream relay.
    pub(crate) fn send_available(&self) -> usize {
        let early = self.state == State::SynReceived && self.tfo.accepted;
        if self.closed || !(matches!(self.state, State::Established | State::CloseWait) || early) {
            return 0;
        }
        self.send_buf.as_ref().map_or(0, |sb| sb.available())
    }

    /// Capacity for the adjacent stream producer. Outstanding bytes
    /// stay governed by cwnd/rwnd and the existing send-buffer budget.
    /// When unsent bytes fill this allowance, the source stops reading;
    /// ordinary ACK, pacing, and native grant events reopen capacity.
    pub(crate) fn relay_send_available(&self)->usize{
        let available=self.send_available();
        match self.cfg.relay_pending_limit{
            None=>available,
            Some(limit)=>available.min(limit.saturating_sub(
                self.send_buf.as_ref().map_or(0,|s|s.pending()))),
        }
    }

    /// Whether a writer waiting for room in the send buffer is worth
    /// waking: once a third of it is free, as Linux's
    /// sk_stream_is_writeable has it (free space at least half of what is
    /// queued), or 256 KiB of a large one. Waking it for every segment's
    /// worth an ACK frees would have it take the connection's lock once
    /// per ACK, and fight the thread delivering those ACKs for it (see
    /// `waiters`). Not a third of a large one: a buffer auto-tuning has
    /// grown to its limit is what keeps a long path's window full, and
    /// refilled only a third at a time it would keep a sixth of it empty
    /// on average.
    #[inline]
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn writable(&self) -> bool {
        self.send_buf
            .as_ref()
            .is_none_or(|sb| sb.available() >= (sb.capacity() / 3).min(WRITE_WAKE_MAX))
    }

    /// A snapshot of the connection's state and counters, for diagnosis:
    /// the window and what limits it, round-trip estimates, losses and
    /// how they were repaired, rates, buffers, and where the sender's time
    /// went. See [`TcpInfo`].
    pub fn info(&self) -> TcpInfo {
        let mss = u32::from(self.mss).max(1);
        let cwnd = self.cc.cwnd();
        let ssthresh = self.cc.ssthresh();
        let measured = !self.rto.srtt().is_zero();
        let sb = self.send_buf.as_ref();
        let rb = self.recv_buf.as_ref();
        let ca_state = match self.ca {
            LossState::Loss => info::CaState::Loss,
            LossState::Recovery => info::CaState::Recovery,
            LossState::Open if self.cwr_high.is_some() => info::CaState::Cwr,
            LossState::Open if self.score.sacked_bytes() > 0 || self.dup_acks > 0 => {
                info::CaState::Disorder
            }
            LossState::Open => info::CaState::Open,
        };
        let (rcv_rtt, rcv_space) = self.rcv_space.snapshot();
        let (busy_time, rwnd_limited, sndbuf_limited) = self.chrono.totals(wall_clock());
        let hystart = self.cc.hystart();
        let st = &self.stats;
        TcpInfo {
            state: self.state,
            ca_state,
            congestion: self.cc.name(),
            cwnd,
            cwnd_segs: cwnd / mss,
            ssthresh: (ssthresh != u32::MAX).then_some(ssthresh),
            snd_mss: mss,
            rcv_mss: self.rcv_mss,
            path_mtu: self.path_mtu(),
            wscale: self
                .wscale_ok
                .then_some((self.snd_wnd_shift, self.rcv_wnd_shift)),
            sack: self.sack_ok,
            timestamps: self.ts_ok,
            syn_data: self.tfo.data_acked || self.tfo.accepted,
            srtt: measured.then(|| self.rto.srtt()),
            rttvar: measured.then(|| self.rto.rttvar()),
            min_rtt: self.score.min_rtt().or(st.min_rtt_before),
            rto: self.rto.rto(),
            backoff: self.rto.backoff_level(),
            consecutive_timeouts: self.retries,
            rcv_rtt,
            rcv_space,
            bytes_sent: st.bytes_sent,
            bytes_retrans: st.bytes_retrans,
            bytes_acked: st.bytes_acked,
            bytes_received: st.bytes_received,
            segs_out: st.segs_out,
            segs_in: st.segs_in,
            data_segs_out: st.data_segs_out,
            data_segs_in: st.data_segs_in,
            total_retrans: st.total_retrans,
            timeouts: st.timeouts,
            recoveries: st.recoveries,
            lost: self.score.lost_bytes(),
            sacked: self.score.sacked_bytes(),
            in_flight: self.in_flight(),
            reord_seen: self.score.reordered(),
            dsack_dups: st.dsack_dups,
            undos: st.undos,
            pacing_rate: self.pace_rate(),
            delivery_rate: st.delivery_rate.map(|(r, _)| r),
            delivery_rate_app_limited: st.delivery_rate.is_some_and(|(_, a)| a),
            delivered: st.delivered_before + self.score.rate().delivered(),
            delivered_ce: st.delivered_ce_before + self.score.rate().delivered_ce(),
            send_buf: sb.map_or(self.cfg.send_buf_size, |s| s.capacity()),
            recv_buf: rb.map_or(self.cfg.recv_buf_size, |r| r.limit()),
            autotune_grown: self.grown,
            send_queued: sb.map_or(0, |s| s.pending()),
            unacked: sb.map_or(0, |s| s.unacked() as u32),
            recv_queued: rb.map_or(0, |r| r.readable()),
            snd_wnd: self.snd_wnd,
            // Unscaled, the header cannot say more than 64 KiB, whatever
            // the buffer would take.
            rcv_wnd: if self.wscale_ok {
                self.rcv_wnd_bytes()
            } else {
                self.rcv_wnd_bytes().min(65535)
            },
            hystart: hystart.map(|(p, _)| p),
            slow_start_exit: self.ss_exit.map(|(r, _)| r),
            slow_start_exit_cwnd: self.ss_exit.map(|(_, c)| c),
            hystart_css_entries: hystart.map_or(0, |(_, n)| n),
            ecn: self.ecn.negotiated(),
            ce_received: st.ce_received,
            ecn_reductions: st.ecn_reductions,
            busy_time,
            rwnd_limited,
            sndbuf_limited,
        }
    }

    /// Low-frequency snapshot from the existing owner, not an independent timer.
    pub(crate) fn m0_probe(&self,leg:&'static str,id:u64,wall_ns:u128) {
        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
        if self.cfg.native_owner_turn && matches!(leg,"client-middle"|"server-middle") {
            if let Some(rb)=self.recv_buf.as_ref(){crate::v4_rust_tcp::head_trace::rx_watch(self.cfg.remote_port,self.cfg.local_port,rb.nxt(),rb.has_ooo());}
        }
        if self.cfg.middle_recovery {
            crate::v4_rust_tcp::probe_record!("WBD_M0_RECOVERY_PROBE leg={} id={} open={} recovery={} loss={} armed={} attempts={} due={} sent={}",
                v0=leg,v1=id,v2=self.recovery_counts[0],v3=self.recovery_counts[1],v4=self.recovery_counts[2],
                v5=self.recovery_counts[3],v6=self.recovery_counts[4],v7=self.recovery_counts[5],v8=self.recovery_counts[6]);
        }
        if self.cfg.middle_recovery {
            crate::v4_rust_tcp::probe_record!("WBD_M0_RECOVERY_REGION leg={} id={} waves={} neighbours={} bytes={} early={}",
                v0=leg,v1=id,v2=self.recovery_region_counts[0],v3=self.recovery_region_counts[1],v4=self.recovery_region_counts[2],v5=self.recovery_early_armed);
        }
        if self.cfg.middle_recovery {
            crate::v4_rust_tcp::probe_record!("WBD_M0_RECOVERY_SPARSE leg={} id={} waves={} segments={} bytes={}",
                v0=leg,v1=id,v2=self.recovery_sparse_counts[0],v3=self.recovery_sparse_counts[1],v4=self.recovery_sparse_counts[2]);
        }
        if self.cfg.middle_recovery {
            crate::v4_rust_tcp::probe_record!("WBD_M0_RECOVERY_PRESSURE leg={} id={} tightened={} waves={} head_bytes={}",
                v0=leg,v1=id,v2=self.recovery_pressure_counts[0],v3=self.recovery_pressure_counts[1],v4=self.recovery_pressure_counts[2]);
        }
        if self.cfg.middle_recovery {
            crate::v4_rust_tcp::probe_record!("WBD_M0_RECOVERY_PROGRESS leg={} id={} first={} extra={} deferred={} converted={} h2931={}",
                v0=leg,v1=id,v2=self.recovery_first_bytes,v3=self.recovery_extra_bytes,v4=self.recovery_progress_counts[0],v5=self.recovery_progress_counts[1],v6=self.recovery_h2931);
        }
        let now=wall_clock();
        let delay=|d:Option<Instant>|d.map(|t|if t>=now{t.duration_since(now).as_micros() as i64}else{-(now.duration_since(t).as_micros() as i64)});
        crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_INFO wall_ns={} leg={} id={} ack3={} ack_ratio={} sack_compress={} sack_rotate={} sack_sample={} sack_linux={} sack_no_reregister={} sack_deferred={} bounded_pacing={} linux_parity={} nodelay={} send_max={} recv_max={} pace_quantum_mss={} rack_keep_reo_window={} native_ack_grant_deferred={} native_pace_ceiling_bytes_s={} relay_pending_limit={} relay_pending_bytes={} relay_available={} native_feedback_mode={} native_reserved_bytes={} info={:?}",v0=wall_ns,v1=leg,v2=id,v3=self.cfg.middle_ack_three,v4=self.middle_ack_ratio(),v5=self.cfg.middle_sack_compress,v6=self.cfg.middle_sack_rotate,v7=self.cfg.middle_sack_sample,v8=self.cfg.middle_sack_linux,v9=self.cfg.middle_sack_no_reregister,v10=self.sack_ack_deferred,v11=self.cfg.native_bounded_pacing,v12=self.cfg.linux_parity,v13=self.cfg.nodelay,v14=self.cfg.send_max(),v15=self.cfg.recv_max(),v16=self.cfg.native_pace_quantum_mss,v17=self.cfg.rack_keep_reo_window,v18=self.native_ack_grant_deferred,v19=self.cfg.native_pace_ceiling.unwrap_or(0),v20=self.cfg.relay_pending_limit.unwrap_or(0),v21=self.send_buf.as_ref().map_or(0,|s|s.pending()),v22=self.relay_send_available(),v23=self.cfg.native_feedback_mode,v24=self.score.native_pending(),v25=self.info());
        crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_DETAIL wall_ns={} leg={} id={} send_available={} recv_ooo={:?} ack_causes={:?} quick_acks={} pace_credit={} pace_late_us={} pace_due_us={:?} reo_due_us={:?} pto_due_us={:?} rto_due_us={:?} delack_due_us={:?} persist_due_us={:?} rate_epoch_preserved={} native_source_dry={}",v0=wall_ns,v1=leg,v2=id,v3=self.send_available(),v4=self.recv_buf.as_ref().map(|r|r.m0_ooo()),v5=self.m0_ack_causes,v6=self.quick_acks,v7=self.pace_credit,v8=self.pace_late.as_micros(),v9=delay(self.pace_deadline),v10=delay(self.reo_deadline),v11=delay(self.pto_deadline),v12=delay(self.rto_deadline),v13=delay(self.delack_deadline),v14=delay(self.persist_deadline),v15=self.score.rate().epoch_preserved(),v16=self.native_source_dry);
        #[cfg(feature="m0_v4_probe")]
        if self.cfg.middle_sack_sample { crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=live leg={} id={} pending={} skipped={} pruned_bytes={}",v0=leg,v1=id,v2=self.m0_sack_samples.len(),v3=self.m0_sack_sample_skipped,v4=self.recv_buf.as_ref().map_or(0,|r|r.m0_pruned())); }
        #[cfg(feature="m0_v4_probe")]
        crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_MERGE wall_ns={} leg={} id={} linux={} deferred={} saved_equivalent={} flush_new={} flush_promote={} flush_timer={} max_pending={} pending={} no_reregister={} suppressed={} tail_timer={} tail_due={} ack_ratio={} limit=44 delay_cap_us={} expected_blocks={}",v0=wall_ns,v1=leg,v2=id,v3=self.cfg.middle_sack_linux,v4=self.sack_ack_deferred,v5=self.m0_sack_merge[0],v6=self.m0_sack_merge[1],v7=self.m0_sack_merge[2],v8=self.m0_sack_merge[3],v9=self.m0_sack_merge[4],v10=self.sack_ack_pending,v11=self.cfg.middle_sack_no_reregister,v12=self.m0_sack_merge[5],v13=self.m0_sack_merge[6],v14=self.sack_tail_due,v15=self.middle_ack_ratio(),v16=self.sack_delay_cap.as_micros(),v17=if self.cfg.middle_sack_no_reregister&&!self.cfg.middle_sack_rotate {if self.ts_ok {3}else{4}}else{2});
        #[cfg(feature="m0_v4_probe")]
        crate::v4_rust_tcp::probe_record!("WBD_M0_PAWS wall_ns={} leg={} id={} pure_seen={} pure_rejected={} other_rejected={} pure_valid_ack={} pure_with_sack={} pure_new_sack_record={} pure_cumulative_advance={} pure_new_sack_or_cumulative={} max_old_ms={} exception_enabled={} eligible={} admitted={} admitted_delivery_events={} admitted_delivery_bytes={} admitted_delivery_packets={} eligible_rejected_new_record={}",v0=wall_ns,v1=leg,v2=id,v3=self.m0_paws[0],v4=self.m0_paws[1],v5=self.m0_paws[2],v6=self.m0_paws[3],v7=self.m0_paws[4],v8=self.m0_paws[5],v9=self.m0_paws[6],v10=self.m0_paws[7],v11=self.m0_paws[8],v12=self.cfg.middle_paws_disordered_ack,v13=self.m0_paws[9],v14=self.m0_paws[10],v15=self.m0_paws[11],v16=self.m0_paws[12],v17=self.m0_paws[13],v18=self.m0_paws[14]);
        #[cfg(feature="m0_v4_probe")]
        {
            let r=self.score.rate().m0_samples();
            crate::v4_rust_tcp::probe_record!("WBD_M0_RATE_SAMPLE wall_ns={} leg={} id={} calls={} no_sample={} zero_interval={} short_interval={} app_limited={} send_dominant={} ack_dominant={} equal_interval={} valid={} valid_nonapp={} max_rate_Bps={} sum_interval_ns={} delivered_bytes={} lost_bytes={}",v0=wall_ns,v1=leg,v2=id,v3=r[0],v4=r[1],v5=r[2],v6=r[3],v7=r[4],v8=r[5],v9=r[6],v10=r[7],v11=r[8],v12=r[9],v13=r[10],v14=r[11],v15=self.score.rate().delivered(),v16=self.score.rate().lost());
        }
        #[cfg(feature="m0_v4_probe")]
        crate::v4_rust_tcp::probe_record!("WBD_M0_ACK2 wall_ns={} leg={} id={} enabled={} quick_consumed={} near_deadline_ack={} timer_arms={} max_ato_us={} pure_ack={} data={} psh_data={} piggyback_ack={} rcv_mss={} ato_us={} quick={} pushed={} pushed2={} last_wnd={}",v0=wall_ns,v1=leg,v2=id,v3=self.cfg.middle_ack2_linux,v4=self.m0_ack2[0],v5=self.m0_ack2[1],v6=self.m0_ack2[2],v7=self.m0_ack2[3],v8=self.m0_ack2[4],v9=self.m0_ack2[5],v10=self.m0_ack2[6],v11=self.m0_ack2[7],v12=self.rcv_mss,v13=self.ack_timeout.as_micros(),v14=self.quick_acks,v15=self.ack_pushed,v16=self.ack_pushed2,v17=self.ack_last_wnd);
        if let Some(bbr)=self.cc.as_bbr(){bbr.m0_probe(leg,id,wall_ns);}
        if let Some(bbr)=self.cc.as_bbr1(){bbr.probe(leg,id,wall_ns);}
    }

    /// The first slow start may have just ended, for `reason`, with cwnd
    /// at `cwnd`: note it for [`info`](Self::info).
    #[inline]
    fn note_ss_exit(&mut self, reason: SlowStartExit, cwnd: u32) {
        if self.ss_exit.is_none() && self.cc.ssthresh() != u32::MAX {
            self.ss_exit = Some((reason, cwnd));
        }
    }

    /// The configuration the connection was made with.
    #[cfg(test)]
    pub(crate) fn config(&self) -> &ConnConfig {
        &self.cfg
    }

    /// [`ConnConfig::local_addr`].
    #[inline]
    pub fn local_addr(&self) -> std::option::Option<SocketAddr> {
        self.cfg.local_addr
    }
    /// [`ConnConfig::remote_addr`].
    #[inline]
    pub fn remote_addr(&self) -> std::option::Option<SocketAddr> {
        self.cfg.remote_addr
    }

    /// The MSS the connection sends with: the peer's, capped by our own
    /// ([`ConnConfig::mss`]) and by the path MTU, as ICMP reported it or
    /// PLPMTUD found it ([`ConnConfig::mtu_probing`]). Options in a segment
    /// come out of it, so a segment's payload may be a little less.
    #[inline]
    pub fn mss(&self) -> u16 {
        self.mss
    }

    /// The path MTU the connection sends for: [`mss`](Self::mss) plus the
    /// IP and TCP headers. The address family comes from
    /// [`ConnConfig::remote_addr`] (or `local_addr`); without either it is
    /// taken as IPv4.
    pub fn path_mtu(&self) -> u32 {
        self.mss as u32 + self.header_overhead()
    }

    /// Lower the path MTU to `mtu` bytes: from then on no segment, with its
    /// IP and TCP headers and options, is larger. What was in flight at the
    /// old size is sent again at the new one, the way Linux's
    /// `tcp_simple_retransmit` does: most of it went no further than the
    /// router that could not forward it. That is not congestion, so the
    /// window and the RTO stay as they are. Returns the segments to send.
    ///
    /// The path MTU only ever goes down (RFC 1191 §6.3, RFC 8201 §4): an
    /// `mtu` at or above [`path_mtu`](Self::path_mtu) changes nothing. Nor
    /// does it go below the family's floor: 1280 for IPv6, the minimum link
    /// MTU (RFC 8201 §4), and 552 for IPv4 (Linux's `ip_rt_min_pmtu`). An IPv4 `mtu`
    /// below 68, such as the 0 that a router predating RFC 1191 reports, is
    /// no MTU at all; the next plateau below the current path MTU (RFC 1191
    /// §7) is taken instead.
    ///
    /// For a Packet Too Big that came in off the network, use
    /// [`on_icmp_too_big`](Self::on_icmp_too_big), which checks it first.
    pub fn set_path_mtu(&mut self, mtu: u32) -> Vec<Vec<u8>> {
        self.clock();
        let ipv6 = self.is_ipv6();
        let current = self.path_mtu();
        let mut mtu = mtu;
        if !ipv6 && mtu < 68 {
            mtu = MTU_PLATEAUS
                .iter()
                .copied()
                .find(|&p| p < current)
                .unwrap_or(0);
        }
        let floor = if ipv6 {
            IPV6_MIN_PATH_MTU
        } else {
            IPV4_MIN_PATH_MTU
        };
        let mtu = mtu.max(floor);
        let mss = (mtu - self.header_overhead()).min(u16::MAX as u32) as u16;
        if mss >= self.path_mss {
            return self.take_outgoing();
        }
        self.path_mss = mss;
        self.plpmtud.clamp(mtu);
        // A probe larger than the path is a failure, told outright.
        let probe = self.mtu_probe.take_if(|p| p.mtu > mtu);
        let before = self.mss;
        self.sync_mss();
        if self.mss < before {
            self.resend_after_mtu_drop();
        } else if let Some(p) = probe {
            self.resend_probe(p);
        }
        self.take_outgoing()
    }

    /// Take an ICMP Packet Too Big (ICMPv6 type 2) or Fragmentation Needed
    /// (ICMPv4 type 3 code 4) reporting a next-hop MTU of `mtu`, about the
    /// segment whose SEQ it quotes as `seq`, and act on it as
    /// [`set_path_mtu`](Self::set_path_mtu) does. Returns the segments to
    /// send.
    ///
    /// The caller must have matched the quoted IP and TCP headers to this
    /// connection's addresses and ports. What is checked here is RFC 5927
    /// §4.1's defence against a forged message: `seq` has to start a
    /// segment we sent and have not had acknowledged, SND.UNA <= SEQ <
    /// SND.NXT. (Linux's `tcp_v4_err` lets SND.NXT itself through too, but
    /// nothing we sent starts there: a segment that did would have moved
    /// SND.NXT past it.) Anything else is ignored.
    pub fn on_icmp_too_big(&mut self, mtu: u32, seq: u32) -> Vec<Vec<u8>> {
        if self.closed || matches!(self.state, State::Closed | State::Listen | State::TimeWait) {
            return Vec::new();
        }
        let Some(sb) = self.send_buf.as_ref() else {
            return Vec::new();
        };
        if !seq_in_range(seq, sb.una(), sb.nxt()) {
            return Vec::new();
        }
        self.set_path_mtu(mtu)
    }

    /// What is in flight was sent at an MSS the path cannot carry: mark
    /// lost what is larger than the new one and resend it, cut to the new
    /// size, from SND.UNA on as cwnd allows, as Linux's
    /// `tcp_simple_retransmit` does. Segments that fit the path got
    /// through, or will, and so did what the peer SACKed: those stay.
    /// Unlike a timeout, no congestion is inferred, so ssthresh and the
    /// RTO are left alone, and cwnd too outside fast recovery.
    fn resend_after_mtu_drop(&mut self) {
        if !self.state.is_synchronized() {
            return;
        }
        let Some(sb) = self.send_buf.as_ref() else {
            return;
        };
        // A FIN alone is never too big. A zero window is the persist
        // timer's to probe, with segments already cut to the new size.
        if sb.data_at(sb.una(), 1).is_empty() || self.snd_wnd == 0 {
            return;
        }
        self.mtu_probe = None;
        self.score.mark_longer_lost(self.send_mss() as u32);
        if self.score.lost_bytes() == 0 {
            return;
        }
        self.enter_simple_loss();
        self.reo_deadline = None;
        self.flush_send_queue();
    }

    /// Recover from losses to a segment's size, not to congestion, as
    /// Linux's `tcp_simple_retransmit` does: what the scoreboard marks lost
    /// is resent, as cwnd allows, without cutting it. Unlike a timeout, no
    /// congestion is inferred, so ssthresh and the RTO are left alone, and
    /// cwnd too outside fast recovery.
    fn enter_simple_loss(&mut self) {
        let nxt = self.send_buf.as_ref().unwrap().nxt();
        // Fast recovery gives way, as Linux's CA_Loss replaces CA_Recovery:
        // the loss it was recovering from has cut the window already;
        // ending it just brings cwnd down to that.
        // So does a reduction for ECN. BBR sets cwnd by its model.
        let reducing = self.cwr_high.take().is_some();
        if (self.ca == LossState::Recovery || reducing) && !self.cc.model_based() {
            self.cc.set_cwnd(self.cc.ssthresh());
        }
        self.ca = LossState::Loss;
        self.recover = nxt;
        // Nothing to undo, nor a timeout for F-RTO to judge.
        self.undo.marker = None;
        self.frto = Frto::Off;
        self.reno_sacked = 0;
        self.dup_acks = 0;
        self.tlp_end = None;
        self.pto_deadline = None;
    }

    /// An MTU probe was too big for the path, as ICMP says: resend just it,
    /// cut to the MSS.
    fn resend_probe(&mut self, p: Probe) {
        if !self.state.is_synchronized() || self.send_buf.is_none() {
            return;
        }
        self.plpmtud.on_failure(p.mtu, self.now);
        if self.score.mark_range_lost(p.start, p.end) {
            self.enter_simple_loss();
            self.flush_send_queue();
        }
    }

    /// Losses were found (RACK, or duplicate ACKs) with nothing deemed lost
    /// before: start fast recovery, unless all that is lost is an MTU probe
    /// (RFC 4821 §7.6.2): then the path would not take its size, which is
    /// no sign of congestion, and it alone is resent at the MSS, as Linux's
    /// `tcp_mtup_probe_failed` has it.
    fn on_losses_found(&mut self) {
        if let Some(p) = self.mtu_probe.filter(|p| !self.score.lost_outside(p.start, p.end))
        {
            self.mtu_probe = None;
            self.plpmtud.on_failure(p.mtu, self.now);
            self.enter_simple_loss();
            return;
        }
        self.enter_recovery();
    }

    /// Set `mss` from what caps it: the peer, the path as ICMP reported it,
    /// and PLPMTUD's search (Linux's `tcp_sync_mss`).
    fn sync_mss(&mut self) {
        let mut mss = self.mss_clamp.min(self.path_mss);
        if let Some(cap) = self.plpmtud.cap() {
            let found = cap
                .saturating_sub(self.header_overhead())
                .max(u32::from(options::MIN_MSS));
            mss = mss.min(found.min(u32::from(u16::MAX)) as u16);
        }
        if mss != self.mss {
            self.mss = mss;
            self.cc.set_mss(u32::from(mss));
        }
    }

    /// The MTU probe to send now, if one is due and there is room for it
    /// (Linux's `tcp_mtu_probe`), as its payload and MTU: `room` is what an
    /// ordinary segment would carry beside `opts`, `pending` the data
    /// waiting, and `cc_room` and `rcv_room` what cwnd and the peer's
    /// window let go. A probe needs enough data behind it for the segments
    /// that follow to show its loss by their SACKs or duplicate ACKs, not
    /// only a timeout; and a window large enough (11 segments, as Linux
    /// asks) that one segment lost to its size costs little.
    fn probe_due(
        &mut self,
        opts: &[TcpOption],
        room: usize,
        pending: usize,
        cc_room: u32,
        rcv_room: u32,
    ) -> Option<(usize, u32)> {
        if self.mtu_probe.is_some()
            || self.ca != LossState::Open
            || self.cwr_high.is_some()
            || !matches!(self.state, State::Established | State::CloseWait)
            || self.cc.cwnd() < 11 * u32::from(self.mss)
        {
            return None;
        }
        let mtu = self.plpmtud.next_probe(self.now)?;
        let payload = (mtu as usize)
            .checked_sub(self.header_overhead() as usize + options::options_len(opts))?;
        let need = payload + (DUP_THRESH as usize + 1) * usize::from(self.mss);
        if payload <= room
            || pending < need
            || (rcv_room as usize) < need
            || (cc_room as usize) < payload
        {
            return None;
        }
        Some((payload, mtu))
    }

    /// Drain any queued outgoing segments.
    pub fn take_outgoing(&mut self) -> Vec<Vec<u8>> {
        self.last_marks = std::mem::take(&mut self.outgoing_ecn);
        self.last_retrans = std::mem::take(&mut self.outgoing_retrans);
        std::mem::take(&mut self.outgoing)
    }

    /// The IP-ECN codepoint for each of `segs`, which this connection has
    /// just returned (from any call, and before the next): what the IP
    /// layer sets in each one's header. Not-ECT for all if they are not
    /// what it returned.
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn ecn_marks(&self, segs: &[Vec<u8>]) -> Vec<IpEcn> {
        if self.last_marks.len() == segs.len() {
            self.last_marks.clone()
        } else {
            vec![IpEcn::NOT_ECT; segs.len()]
        }
    }

    /// Exact sparse indices from the immediately preceding drain. No sequence
    /// inference or allocation for ordinary first-send/control-only batches.
    pub(crate) fn take_retrans_marks(&mut self,segs:&[Vec<u8>])->Vec<usize>{
        let marks=std::mem::take(&mut self.last_retrans);
        debug_assert!(marks.iter().all(|&i|i<self.last_marks.len()));
        if self.last_marks.len()==segs.len(){marks}else{Vec::new()}
    }

    // --- Active / passive open --------------------------------------------

    fn new_iss(&self) -> u32 {
        let c = &self.cfg;
        super::secret::isn(
            c.local_addr.map(|a| a.ip()),
            c.local_port,
            c.remote_addr.map(|a| a.ip()),
            c.remote_port,
        )
    }

    /// Initiate active open (send the initial SYN). Returns the SYN segment.
    pub fn connect(&mut self) -> Vec<Vec<u8>> {
        self.clock();
        if self.state != State::Closed {
            return Vec::new();
        }
        let iss = self.new_iss();
        self.send_buf = Some(SendBuf::new(self.cfg.send_buf_size, iss));
        self.score = Scoreboard::new(iss, self.now);
        self.recv_buf = Some(RecvBuf::new(0, self.cfg.recv_buf_size));
        self.state = State::SynSent;

        let opts = self.build_syn_options();
        let win = self.syn_window();
        let (ecn, ae) = self.ecn.syn_flags(self.cfg.ecn);
        let syn = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: iss,
            ack: 0,
            flags: flags::SYN | ecn,
            ae,
            window: win,
            options: opts,
            ..Default::default()
        };
        self.queue_seg(syn);
        self.send_buf.as_mut().unwrap().advance_sent(1); // SYN consumes 1 seq
        self.rto.start_timing(iss, self.now);
        self.start_rto();
        self.take_outgoing()
    }

    /// Active open with TCP Fast Open (RFC 7413): take `data`, as much as
    /// the send buffer holds, and send the SYN. With the server's `cookie`,
    /// the SYN carries what of the data fits beside its options in a
    /// segment of `mss` (the server's, as last seen, or the default for
    /// the family), and the server may take it at once; what does not fit,
    /// or what the server does not take, goes once the handshake is done.
    /// Without a cookie, the SYN asks for one ([`fast_open_cookie`](Self::fast_open_cookie)
    /// has it once the SYN-ACK is in) and all the data waits for the
    /// handshake. Returns what was taken of `data`, and the SYN.
    #[cfg_attr(not(feature = "vclient"), allow(dead_code))]
    pub(crate) fn connect_fast_open(
        &mut self,
        cookie: Option<&[u8]>,
        mss: Option<u16>,
        data: &[u8],
    ) -> (usize, Vec<Vec<u8>>) {
        self.clock();
        if self.state != State::Closed {
            return (0, Vec::new());
        }
        let iss = self.new_iss();
        let mut sb = SendBuf::new(self.cfg.send_buf_size, iss);
        // The buffer counts the SYN's sequence number as a byte of its own,
        // so the data after it lines up with the sequence space; the
        // SYN-ACK frees it, as it would any byte it acknowledges.
        sb.write(&[0]);
        let n = sb.write(data);
        sb.advance_sent(1);
        self.send_buf = Some(sb);
        self.score = Scoreboard::new(iss, self.now);
        self.recv_buf = Some(RecvBuf::new(0, self.cfg.recv_buf_size));
        self.state = State::SynSent;
        self.tfo.offered = true;
        self.tfo.request = Some(cookie.map_or_else(Vec::new, <[u8]>::to_vec));

        let opts = self.build_syn_options();
        let payload = match cookie {
            Some(_) => {
                let default = if self.is_ipv6() { 1220 } else { 536 };
                let mss = mss
                    .unwrap_or(default)
                    .min(self.cfg.mss.max(1))
                    .min(self.path_mss);
                let room = usize::from(mss).saturating_sub(options::options_len(&opts));
                self.send_buf.as_ref().unwrap().peek_unsent(room).to_vec()
            }
            None => Vec::new(),
        };
        let (ecn, ae) = self.ecn.syn_flags(self.cfg.ecn);
        let syn = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: iss,
            ack: 0,
            flags: flags::SYN | ecn,
            ae,
            window: self.syn_window(),
            options: opts,
            payload,
            ..Default::default()
        };
        self.tfo.syn_data = syn.payload.len() as u32;
        self.send_buf
            .as_mut()
            .unwrap()
            .advance_sent(syn.payload.len());
        self.queue_seg(syn);
        self.rto.start_timing(iss, self.now);
        self.start_rto();
        (n, self.take_outgoing())
    }

    /// The Fast Open cookie the server's SYN-ACK brought, after
    /// [`connect_fast_open`](Self::connect_fast_open): the one to send
    /// next time.
    #[cfg_attr(
        any(not(feature = "vclient"), target_family = "wasm"),
        allow(dead_code)
    )]
    pub(crate) fn fast_open_cookie(&self) -> Option<&[u8]> {
        self.tfo.cookie.as_deref()
    }

    /// Whether the SYN of [`connect_fast_open`](Self::connect_fast_open)
    /// carried data that went unanswered: the server, or something on the
    /// way to it, may drop SYNs with data (RFC 7413 §4.1.3.1), and a client
    /// had better not send it one again for a while.
    #[cfg_attr(
        any(not(feature = "vclient"), target_family = "wasm"),
        allow(dead_code)
    )]
    pub(crate) fn fast_open_syn_lost(&self) -> bool {
        self.tfo.syn_data_lost
    }

    /// Whether the server's SYN-ACK acknowledged all the data of our SYN.
    #[cfg(test)]
    pub(crate) fn fast_open_data_acked(&self) -> bool {
        self.tfo.data_acked
    }

    /// Server side: whether this connection took data from its SYN (see
    /// [`ConnConfig::fast_open`]), so it may be read, and written to,
    /// before the handshake completes.
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn fast_open_accepted(&self) -> bool {
        self.tfo.accepted
    }

    /// Server side, before [`accept_syn`](Self::accept_syn): issue and take
    /// Fast Open cookies in `scope` (see [`fastopen`]).
    #[cfg_attr(any(not(feature = "slirp"), target_family = "wasm"), allow(dead_code))]
    pub(crate) fn set_fast_open_scope(&mut self, scope: u64) {
        self.tfo.scope = scope;
    }

    /// Server side, before [`accept_syn`](Self::accept_syn): count this
    /// connection, if it takes Fast Open data, at `gate` rather than the
    /// process's, and take none at all if `refuse_data` (the driver has no
    /// room for it before the handshake completes).
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn set_fast_open_gate(
        &mut self,
        gate: Option<std::sync::Arc<Gate>>,
        refuse_data: bool,
    ) {
        self.tfo.gate = gate;
        self.tfo.refuse_data = refuse_data;
    }

    /// Process an incoming SYN, transition to SYN-RECEIVED, emit SYN-ACK.
    pub fn accept_syn(&mut self, syn: &Segment) -> Vec<Vec<u8>> {
        self.accept_syn_ecn(syn, IpEcn::NOT_ECT)
    }

    /// [`accept_syn`](Self::accept_syn) for a SYN that arrived with IP-ECN
    /// codepoint `ecn`, which an AccECN SYN-ACK reports.
    pub(crate) fn accept_syn_ecn(&mut self, syn: &Segment, ecn: IpEcn) -> Vec<Vec<u8>> {
        self.clock();
        self.rx_ecn = ecn;
        self.stats.segs_in += 1;
        let iss = self.new_iss();
        self.open_passive(syn, iss)
    }

    /// Rebuild the SYN-RECEIVED state a SYN cookie stood in for, from `ack`,
    /// the segment that [`SynCookies::validate_ack`](super::SynCookies::validate_ack)
    /// accepted with `mss`, without completing the handshake: for a listener
    /// that cannot take the connection yet, its accept queue being full.
    /// `ack` itself is not processed, as Linux drops it on overflow.
    ///
    /// From then on the connection is as if the SYN had been kept: its
    /// SYN-ACK is retransmitted on the RTO, and the next segment from the
    /// peer that [`handle_segment`](Self::handle_segment) is given
    /// completes the handshake. Only the first segment after the handshake
    /// carries a valid cookie, so without this the peer's later segments
    /// would find no connection and be reset. It negotiates what a cookie
    /// can carry: the MSS, and no window scaling, SACK or timestamps.
    /// Nothing is sent now; the SYN-ACK went out, statelessly, already.
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn accept_cookie_syn_received(&mut self, ack: &Segment, our_iss: u32, mss: u16) {
        self.clock();
        let syn = Segment {
            src_port: ack.src_port,
            dst_port: ack.dst_port,
            seq: ack.seq.wrapping_sub(1),
            flags: flags::SYN,
            window: ack.window,
            options: vec![mss_option(mss.max(options::MIN_MSS))],
            ..Default::default()
        };
        let _ = self.open_passive(&syn, our_iss);
    }

    fn open_passive(&mut self, syn: &Segment, iss: u32) -> Vec<Vec<u8>> {
        if self.state != State::Closed && self.state != State::Listen {
            return Vec::new();
        }
        self.negotiate_options(&syn.options);
        self.ecn.on_syn(self.cfg.ecn, syn, self.rx_ecn);
        let fast_open = self.fast_open_syn(syn);

        self.send_buf = Some(SendBuf::new(self.cfg.send_buf_size, iss));
        self.score = Scoreboard::new(iss, self.now);
        self.irs = syn.seq;
        self.recv_buf = Some(RecvBuf::new(
            syn.seq.wrapping_add(1),
            self.cfg.recv_buf_size,
        ));
        self.state = State::SynReceived;
        if fast_open == Some(true) {
            // The data is the application's now, and the SYN-ACK
            // acknowledges it. What the application answers may go before
            // the handshake completes, within the SYN's window (never
            // scaled, RFC 7323 §2.2): the buffer counts the SYN-ACK's
            // sequence number as a byte, so the answer lines up after it,
            // and the scoreboard starts past it.
            self.recv_buf
                .as_mut()
                .unwrap()
                .insert(syn.seq.wrapping_add(1), &syn.payload);
            self.send_buf.as_mut().unwrap().write(&[0]);
            self.score = Scoreboard::new(iss.wrapping_add(1), self.now);
            self.set_snd_wnd(u32::from(syn.window));
        }

        let opts = self.build_syn_options();
        let win = self.syn_window();
        let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
        let (ecn, ae) = self.ecn.synack_flags();
        let synack = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: iss,
            ack: rcv_nxt,
            flags: flags::SYN | flags::ACK | ecn,
            ae,
            window: win,
            options: opts,
            ..Default::default()
        };
        self.queue_seg(synack);
        self.send_buf.as_mut().unwrap().advance_sent(1);
        self.rto.start_timing(iss, self.now);

        // Data in a SYN whose Fast Open cookie did not let it in is not
        // kept either (RFC 7413 §4.2.2): the client sends it again after
        // the handshake.
        if fast_open.is_none() {
            self.syn_data = syn.payload.clone();
        }

        self.start_rto();
        self.take_outgoing()
    }

    /// The Fast Open option of a SYN we are answering, if we take Fast
    /// Open: `None` without one, else whether its data is taken. A request
    /// for a cookie, or a cookie no longer valid, is answered with a fresh
    /// one in the SYN-ACK. Data comes in with a valid cookie while this
    /// connection's gate has room for one more pending handshake.
    fn fast_open_syn(&mut self, syn: &Segment) -> Option<bool> {
        if !self.cfg.fast_open {
            return None;
        }
        let offer = fastopen::offer(&syn.options)?;
        let (Some(local), Some(remote)) = (self.cfg.local_addr, self.cfg.remote_addr) else {
            return None;
        };
        let (server, client) = (local.ip(), remote.ip());
        let scope = self.tfo.scope;
        if !matches!(offer, fastopen::Offer::Cookie(c) if fastopen::valid(scope, server, client, c))
        {
            self.tfo.reply = Some(fastopen::cookie(scope, server, client));
            return Some(false);
        }
        if syn.payload.is_empty() || self.tfo.refuse_data {
            return Some(false);
        }
        let gate = self.tfo.gate.clone().unwrap_or_else(Gate::global);
        self.tfo.slot = Some(gate.take()?);
        self.tfo.accepted = true;
        Some(true)
    }

    /// Skip SYN-RECEIVED and jump straight to ESTABLISHED via a validated
    /// SYN cookie. The handshake is already complete (the SYN-ACK was sent
    /// statelessly by the cookie engine); `ack` is the segment that
    /// completed it, which [`SynCookies::validate_ack`](super::SynCookies::validate_ack)
    /// accepted with `mss`. Its payload, if any, is taken as data, and its
    /// window as the peer's (unscaled: a cookie cannot carry window scaling).
    #[cfg_attr(not(any(feature = "vclient", feature = "slirp")), allow(dead_code))]
    pub(crate) fn accept_cookie(&mut self, ack: &Segment, our_iss: u32, mss: u16) -> Vec<Vec<u8>> {
        self.clock();
        self.stats.segs_in += 1;
        let remote_seq = ack.seq;
        let initial_data = &ack.payload[..];
        if self.state != State::Closed && self.state != State::Listen {
            return Vec::new();
        }
        self.set_mss(mss.max(options::MIN_MSS));
        self.send_buf = Some(SendBuf::new(
            self.cfg.send_buf_size,
            our_iss.wrapping_add(1),
        ));
        self.score = Scoreboard::new(our_iss.wrapping_add(1), self.now);
        self.recv_buf = Some(RecvBuf::new(remote_seq, self.cfg.recv_buf_size));
        // Seeds MAX.SND.WND too: at zero, every reordered older ACK would be
        // dropped until the next window update.
        self.set_snd_wnd(ack.window as u32);
        self.snd_wl = Some((ack.seq, ack.ack));
        self.state = State::Established;
        self.signal_established();

        if self.cfg.keepalive {
            self.start_keepalive();
        }

        if !initial_data.is_empty() {
            self.recv_buf
                .as_mut()
                .unwrap()
                .insert(remote_seq, initial_data);
        }

        self.queue_ack();
        self.take_outgoing()
    }

    // --- Options handling --------------------------------------------------

    /// Options for our SYN, or for our SYN-ACK once the peer's SYN is in.
    /// A SYN-ACK answers only what the SYN offered (RFC 7323 §2.2, §3.2;
    /// RFC 2018 §2), and echoes the SYN's TSval.
    fn build_syn_options(&self) -> Vec<TcpOption> {
        let synack = self.state != State::SynSent;
        let mut opts = Vec::with_capacity(4);
        // What we can receive, not the MSS we send with.
        opts.push(mss_option(self.cfg.syn_advertised_mss.unwrap_or(self.cfg.mss).min(self.cfg.mss).max(1)));
        // A SYN offers wscale unless configured not to; shift=0 still
        // means "I support it" (RFC 7323 §2.2).
        if !self.cfg.no_window_scaling && (!synack || self.wscale_ok) {
            opts.push(wscale_option(self.rcv_wnd_shift));
        }
        if self.sack_enabled && (!synack || self.sack_ok) {
            opts.push(sack_perm_option());
        }
        if !synack && self.ts_enabled {
            opts.push(timestamp_option(self.ts_now(), 0));
        } else if synack && self.ts_ok {
            opts.push(timestamp_option(self.ts_now(), self.ts_recent));
        }
        if let Some(c) = self.tfo.request.as_deref().filter(|_| !synack) {
            opts.push(fastopen::option(c));
        } else if let Some(c) = self.tfo.reply.filter(|_| synack) {
            opts.push(fastopen::option(&c));
        }
        opts
    }

    /// Send with at most `mss`, and size the congestion controller, which
    /// counts in segments, to match: a SYN's MSS applies only after `new`
    /// made one.
    fn set_mss(&mut self, mss: u16) {
        self.mss_clamp = mss.min(self.cfg.mss.max(1));
        let max = u32::from(self.mss_clamp.min(self.path_mss)) + self.header_overhead();
        self.plpmtud.set_max(max);
        self.sync_mss();
        self.cc = make_cc(
            self.cfg.congestion,
            self.mss as u32,
            self.cfg.pacing,
            self.now,
            self.cfg.linux_parity,
            self.cfg.gentle_bbr1_startup,
            self.cfg.bbr_initial_pacing_rate,
            self.cfg.middle_recovery,
        );
    }

    fn is_ipv6(&self) -> bool {
        self.cfg
            .remote_addr
            .or(self.cfg.local_addr)
            .is_some_and(|a| a.is_ipv6())
    }

    /// IP and TCP headers, options aside: what separates the MSS from the
    /// MTU (RFC 9293 §3.7.1).
    fn header_overhead(&self) -> u32 {
        if self.is_ipv6() { 40 + 20 } else { 20 + 20 }
    }

    fn negotiate_options(&mut self, remote_opts: &[TcpOption]) {
        let ipv6 = self.is_ipv6();
        self.set_mss(options::peer_mss(remote_opts, ipv6));
        // Scaling is in force only if both ends offered it (RFC 7323
        // §2.2): a SYN-ACK answers only a SYN that did, and a SYN's offer
        // is declined by leaving it out of the SYN-ACK.
        if let Some(ws) = (!self.cfg.no_window_scaling).then(|| get_wscale(remote_opts)).flatten()
        {
            self.snd_wnd_shift = ws.min(14);
            self.wscale_ok = true;
        }
        if self.sack_enabled && has_sack_perm(remote_opts) {
            self.sack_ok = true;
        }
        if let Some((ts_val, _)) = self.ts_enabled.then(|| get_timestamp(remote_opts)).flatten()
        {
            self.ts_recent = ts_val;
            self.ts_recent_stamp = self.now;
            self.ts_ok = true;
        }
    }

    /// The options a segment sent now carries: timestamps and SACK blocks.
    fn segment_options(&self) -> Vec<TcpOption> {
        let mut opts = Vec::with_capacity(2);
        if self.ts_ok {
            opts.push(timestamp_option(self.ts_now(), self.ts_recent));
        }
        if let Some(rb) = self.recv_buf.as_ref().filter(|rb| self.sack_ok && (rb.has_ooo() || self.dsack_out.is_some()))
        {
            // Four blocks fit in the option space alone, three beside a
            // timestamp (RFC 2018 §3).
            let max = if self.ts_ok { 3 } else { 4 };
            let mut blocks = Vec::with_capacity(max);
            // A D-SACK goes first, followed by the range holding it, if
            // any (RFC 2883 §4).
            if let Some(d) = self.dsack_out {
                blocks.push(d);
                if let Some(around) = rb.sack_block_around(d.left, d.right) {
                    blocks.push(around);
                }
            }
            if self.cfg.middle_sack_rotate {
                rb.append_sack_rotating(&mut blocks,max,self.dsack_out.is_some());
            } else {
                for b in if self.cfg.middle_sack_linux {rb.sack_recent_blocks(max)} else {rb.sack_blocks_up_to(max)} {
                    if blocks.len() == max { break; }
                    if !blocks[self.dsack_out.is_some() as usize..].contains(&b) { blocks.push(b); }
                }
            }
            if !blocks.is_empty() {
                opts.push(sack_option(&blocks));
            }
        }
        opts
    }

    fn add_options(&self, seg: &mut Segment) {
        seg.options.extend(self.segment_options());
    }

    /// Payload that fits a segment beside `opts`. The MSS counts data only
    /// and the sender must make room for its own options within it (RFC
    /// 6691 §2, RFC 9293 §3.7.1), like Linux's `tcp_current_mss`: a full
    /// segment with timestamps and SACK blocks would otherwise exceed the
    /// MTU the peer derived its MSS from.
    fn payload_room(&self, opts: &[TcpOption]) -> usize {
        (self.mss as usize)
            .saturating_sub(options::options_len(opts))
            .max(1)
    }

    /// [`payload_room`](Self::payload_room) for a segment sent now.
    fn send_mss(&self) -> usize {
        self.payload_room(&self.segment_options())
    }

    fn ts_now(&self) -> u32 {
        (self.now.saturating_duration_since(self.ts_base).as_millis() as u32)
            .wrapping_add(self.ts_offset)
    }

    /// PAWS validation at time `now`: drop segments with timestamps older
    /// than ts_recent.
    fn update_timestamp(&mut self, seg: &Segment, now: Instant) -> bool {
        if !self.ts_ok {
            return true;
        }
        let Some((ts_val, _)) = get_timestamp(&seg.options) else {
            return true;
        };
        // RFC 7323 §5.5: after 24 days without an update TS.Recent is
        // invalid, since the peer's clock may have wrapped past it; PAWS
        // would otherwise reject every segment of a long-idle connection
        // for good. Skip the test and take the new TSval as usual.
        let stale = now.saturating_duration_since(self.ts_recent_stamp) > PAWS_IDLE;
        if !stale && (ts_val.wrapping_sub(self.ts_recent) as i32) < 0 {
            return false;
        }
        // RFC 7323 §4.3: only a segment at or before Last.ACK.sent, so an
        // out-of-order one cannot put a TSval from beyond a hole in the
        // echo; the hole's repair is what the peer should time.
        if self
            .last_ack_sent
            .is_none_or(|last| seq_before_eq(seg.seq, last))
        {
            self.ts_recent = ts_val;
            self.ts_recent_stamp = now;
        }
        true
    }

    // --- Outgoing helpers -------------------------------------------------

    fn sws_thresh(&self) -> u32 {
        let size = self
            .recv_buf
            .as_ref()
            .map_or(self.cfg.recv_buf_size, |rb| rb.limit());
        let half = size / 2;
        (self.mss as usize).min(half.max(1)) as u32
    }

    /// One sample per owner epoch, only called on eligible Middle conns.
    /// Rate reflects unique accepted receive bytes, not offered bytes/retries.
    /// Limit future window growth, never revoke bytes already granted.
    fn h3300_rx_feedback_rtt(&self)->Duration {
        let rtt=self.rto.srtt();
        if rtt.is_zero(){Duration::from_millis(200)}else{rtt.clamp(Duration::from_millis(20),Duration::from_secs(2))}
    }
    #[inline]
    fn h3300_new_data_room(&self)->u32{
        self.h3300_tx_cap.map_or(u32::MAX,|cap|cap.saturating_sub(self.in_flight()))
    }
    fn h3300_cap_sample(history:&mut [u32;3],cap:Option<u32>){
        if let Some(v)=cap{
            if history[0]==0{history[0]=v;history[1]=v;}
            history[1]=history[1].min(v);
            history[2]=v;
        }
    }
    pub(crate) fn h3300_rx_pressure_sample(&mut self,now:Instant,high:bool)->bool {
        // ConnStats.bytes_received counts only slices that arrived in-order.
        // It omits OFO insertion and the bytes later released by merge_ooo.
        // Under FEC reordering that undercounts a receiving flow by an order
        // of magnitude. Use the exact existing autotune witness: consumed +
        // contiguous + disjoint retained OFO payload, not duplicate offers.
        // Pruning is not negative supply; require a new high-water mark
        // rather than counting the same bytes again after a renege.
        let retained=self.recv_buf.as_ref().map_or(0,|rb|rb.retained_progress());
        let received=retained.max(self.h3300_rx_sample.map_or(0,|(_,prev,_,_,_)|prev));
        let data_segs=self.stats.data_segs_in as u64;
        // Exclude logical retransmission bytes from original-data supply.
        // score.rate().delivered() is real ACK/SACK delivery, not an offer.
        let first=self.stats.bytes_sent.saturating_sub(self.stats.bytes_retrans);
        let delivered=self.score.rate().delivered();
        self.h3300_rx_high_seen|=high;
        let Some((prev_at,prev_bytes,prev_data_segs,prev_first,prev_delivered))=self.h3300_rx_sample else {
            self.h3300_rx_sample=Some((now,received,data_segs,first,delivered));return false;
        };
        let span=now.saturating_duration_since(prev_at);
        let rtt=self.h3300_rx_feedback_rtt();
        if span<rtt.max(Duration::from_millis(100)){return self.h3300_rx_cap.is_some()||self.h3300_tx_cap.is_some()}
        let high=std::mem::take(&mut self.h3300_rx_high_seen);
        self.h3300_rx_sample=Some((now,received,data_segs,first,delivered));
        self.h3300_epochs+=1;
        self.h3300_high_epochs+=u64::from(high);
        self.h3300_last_rtt_us=rtt.as_micros() as u64;
        let delta=received.saturating_sub(prev_bytes);
        let first_delta=first.saturating_sub(prev_first);
        let delivered_delta=delivered.saturating_sub(prev_delivered);
        if delta==0&&data_segs==prev_data_segs&&self.recv_buf.as_ref().is_some_and(|r|!r.has_ooo()&&r.readable()==0) {
            let idle=*self.h3300_rx_idle_since.get_or_insert(prev_at);
            if now.saturating_duration_since(idle)>=Duration::from_secs(2){self.h3300_rx_cap=None;self.h3300_rx_mature.idle();}
        }else{self.h3300_rx_idle_since=None;}
        // No clearing the TX cap just because a loss hole has stopped
        // delivery: both pending and unacknowledged must really be empty.
        let tx_quiet=first_delta==0&&delivered_delta==0&&self.send_buf.as_ref()
            .is_some_and(|s|s.pending()==0&&s.unacked()==0);
        if tx_quiet{
            let idle=*self.h3300_tx_idle_since.get_or_insert(prev_at);
            if now.saturating_duration_since(idle)>=Duration::from_secs(2){self.h3300_tx_cap=None;self.h3300_tx_mature.idle();}
        }else{self.h3300_tx_idle_since=None;}
        if self.state!=State::Established{return self.h3300_rx_cap.is_some()||self.h3300_tx_cap.is_some()}
        let mss=u32::from(self.mss).max(1);
        let bdp=|bytes:u64|(u128::from(bytes)*rtt.as_nanos()/span.as_nanos()).min(u128::from(u32::MAX)) as u32;
        let active_rx=delta>=u64::from(mss)*64;
        let supply=first_delta.max(delivered_delta);
        let active_tx=supply>=u64::from(mss)*64;
        self.h3300_rx_mature.observe(delta,0,active_rx,bdp(delta),self.h3300_rx_cap.is_none());
        self.h3300_tx_mature.observe(first_delta,delivered_delta,active_tx,bdp(supply),self.h3300_tx_cap.is_none());
        self.h3300_rx_cap=self.h3300_rx_mature.cap(self.h3300_rx_cap,active_rx,high,bdp(delta),
            mss,self.cfg.recv_max().min(u32::MAX as usize) as u32);
        // New DATA flight only. Keep generated originals and peer unique
        // ACK/SACK delivery as separate byte counters; use the larger for
        // BDP so one compressed or delayed ACK epoch does not define it.
        self.h3300_tx_cap=self.h3300_tx_mature.cap(self.h3300_tx_cap,active_tx,high,bdp(supply),
            mss,self.cfg.send_max().min(u32::MAX as usize) as u32);
        Self::h3300_cap_sample(&mut self.h3300_rx_caps,self.h3300_rx_cap);
        Self::h3300_cap_sample(&mut self.h3300_tx_caps,self.h3300_tx_cap);
        self.h3300_rx_cap.is_some()||self.h3300_tx_cap.is_some()
    }

    /// Receive window to advertise, in bytes.
    fn rcv_wnd_bytes(&self) -> u32 {
        let Some(rb) = self.recv_buf.as_ref() else {
            return self.cfg.recv_buf_size as u32;
        };
        let real_avail=rb.window();
        let avail=if let Some(cap)=self.h3300_rx_cap {
            let already_granted=self.rcv_adv.filter(|&adv|seq_after(adv,rb.nxt()))
                .map_or(0,|adv|adv.wrapping_sub(rb.nxt()));
            real_avail.min(cap.max(already_granted))
        }else{real_avail};
        let thresh = self.sws_thresh();
        // Receiver SWS avoidance (RFC 9293 §3.8.6.2.2): move the right edge
        // only in steps of at least `thresh`, and not back: a shrinking
        // window strands data the peer was already allowed to send. Scaled,
        // the edge can still come back by less than a unit (see
        // `rcv_window`).
        let Some(adv) = self.rcv_adv else {
            return if avail < thresh { 0 } else { avail };
        };
        let nxt = rb.nxt();
        if seq_after_eq(nxt.wrapping_add(avail), adv.wrapping_add(thresh)) {
            avail
        } else if seq_after(adv, nxt) {
            adv.wrapping_sub(nxt).min(avail)
        } else {
            0
        }
    }

    fn rcv_window(&self) -> u16 {
        let mut w = self.rcv_wnd_bytes() as usize;
        if self.wscale_ok {
            // Rounded up, not down: down, a window smaller than a unit
            // would read as closed, and a peer with just a FIN or a few
            // bytes left to send would wait on a window that is open. Up
            // overshoots the buffer by less than a unit, which the buffer
            // takes (RecvBuf::set_adv_edge). The edge is rounded from the
            // buffer's end each time, not from the last edge, so it never
            // passes that end by more, however often it is sent.
            //
            // So an edge already past the end, by less than a unit, comes
            // back by less than a unit when RCV.NXT has moved by other than
            // whole units, as RFC 7323 §2.4 and its Appendix F expect: the
            // units count from RCV.NXT, and no whole number of them from
            // there reaches the old edge without going past it. What the
            // peer sends up to that edge is still taken (`rcv_space`, and
            // the buffer's), as §2.4 requires. Going past it instead, as
            // Linux does unless `tcp_shrink_window` is set, would move the
            // edge on by what each segment falls short of a unit: against
            // an application that has stopped reading, a sender whose
            // segments are not whole units would never see the window
            // close, and the buffer would grow without bound.
            w = w.div_ceil(1 << self.rcv_wnd_shift);
        }
        w.min(65535) as u16
    }

    /// Window for a SYN or SYN-ACK, which is never scaled (RFC 7323 §2.2).
    fn syn_window(&self) -> u16 {
        self.rcv_wnd_bytes().min(65535) as u16
    }

    fn queue_seg(&mut self, mut seg: Segment) {
        let has_payload = !seg.payload.is_empty();
        self.prepare_seg(&mut seg, has_payload);
        self.outgoing.push(seg.marshal());
    }

    fn prepare_seg(&mut self, seg: &mut Segment, has_payload: bool) {
        let mut new_data =
            has_payload && self.send_buf.as_ref().is_some_and(|s| s.nxt() == seg.seq);
        if let Some(end) = self.syn_data_end.filter(|_| new_data) {
            if seq_before(seg.seq, end) {
                new_data = false;
            } else {
                self.syn_data_end = None;
            }
        }
        let ip = self.ecn.mark_payload(seg, new_data, has_payload);
        self.outgoing_ecn.push(ip);
        if seg.has_flag(flags::ACK) && self.recv_buf.is_some() {
            // Whatever we send acknowledges everything received so far.
            self.delack_deadline = None;
            #[cfg(feature="m0_v4_probe")]
            { self.m0_sack_merge[0]+=u64::from(self.sack_ack_pending); }
            self.sack_ack_pending = 0;
            self.sack_tail_due = false;
            self.ack_pushed = false;
            if self.cfg.middle_ack2_linux {
                self.ack_pushed2=false;
                // Linux tcp_event_ack_sent: quick credit is consumed on
                // the actual ACK (including piggyback/preflush/timer).
                if self.quick_acks>0 {
                    self.quick_acks-=1;
                    #[cfg(feature="m0_v4_probe")]
                    {self.m0_ack2[0]+=1;}
                }
                let shift=if seg.has_flag(flags::SYN)||!self.wscale_ok{0}else{self.rcv_wnd_shift};
                self.ack_last_wnd=u32::from(seg.window)<<shift;
            }
            self.last_ack_sent = Some(seg.ack);
            // Advance the cursor only for an actual assembled segment,
            // never for segment_options() previews used in MSS calculation.
            if self.cfg.middle_sack_rotate && self.sack_ok {
                let rb=self.recv_buf.as_mut().unwrap();
                if rb.has_ooo() {
                    rb.commit_sack_rotation(&get_sack_blocks(&seg.options),if self.ts_ok{3}else{4},self.dsack_out);
                }
            }
            #[cfg(feature="m0_v4_probe")]
            if !self.m0_sack_samples.is_empty() {
                let blocks=get_sack_blocks(&seg.options);
                let skip=(self.dsack_out.is_some()&&!blocks.is_empty()) as usize;
                let now=self.now;
                self.m0_sack_samples.retain(|&(seq,len,at,ts)|{
                    let end=seq.wrapping_add(len);
                    let covered=seq_before_eq(end,seg.ack)||blocks[skip..].iter().any(|b|seq_before_eq(b.left,seq)&&seq_after_eq(b.right,end));
                    if covered { crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=covered seq={} len={} tsval={} at={:?} delay_us={} ack={} sacks={:?} src={} dst={}",v0=seq,v1=len,v2=ts,v3=now,v4=now.saturating_duration_since(at).as_micros(),v5=seg.ack,v6=blocks.clone(),v7=seg.src_port,v8=seg.dst_port); }
                    !covered
                });
            }
            // Reported once (RFC 2883 §4).
            self.dsack_out = None;
            let shift = if seg.has_flag(flags::SYN) || !self.wscale_ok {
                0
            } else {
                self.rcv_wnd_shift
            };
            let edge = seg.ack.wrapping_add((seg.window as u32) << shift);
            if self.rcv_adv.is_none_or(|adv| seq_after(edge, adv)) {
                self.rcv_adv = Some(edge);
            }
            if let Some(rb) = self.recv_buf.as_mut() {
                rb.set_adv_edge(edge);
            }
        }
        #[cfg(feature="m0_v4_probe")]
        if self.cfg.middle_ack2_linux {
            if seg.has_flag(flags::ACK)&&!has_payload&&!seg.has_flag(flags::SYN)&&!seg.has_flag(flags::FIN)&&!seg.has_flag(flags::RST){self.m0_ack2[4]+=1;}
            if has_payload {self.m0_ack2[5]+=1;self.m0_ack2[6]+=seg.has_flag(flags::PSH) as u64;}
            if seg.has_flag(flags::ACK)&&has_payload{self.m0_ack2[7]+=1;}
        }
        self.stats.segs_out += 1;
    }

    /// Answer an out-of-window segment with the duplicate ACK RFC 9293
    /// owes it, throttled like a [challenge ACK](Self::queue_challenge_ack)
    /// unless it occupies sequence space: data or a FIN is not part of an
    /// ACK loop, and the peer's retransmission may be waiting on exactly
    /// this ACK. That exemption is Linux's `tcp_oow_rate_limited`, and it
    /// never covers a SYN or RST, which are not part of the data flow.
    fn queue_oow_ack(&mut self, seg: &Segment) {
        let in_flow = seg.seg_len() > 0 && !seg.has_flag(flags::SYN) && !seg.has_flag(flags::RST);
        if in_flow {
            self.last_oow_ack = Some(self.now);
            self.queue_ack();
        } else {
            self.queue_challenge_ack();
        }
    }

    /// Send a challenge ACK (RFC 5961 §§3-5), throttled as §7 asks: at most
    /// one per 500 ms per connection, whatever the segment carried, like
    /// Linux's `tcp_invalid_ratelimit`. Otherwise a blind attacker gets an
    /// ACK for every guess (with a payload attached, if that bought an
    /// exemption), and two ends that disagree about the sequence space can
    /// ACK each other forever.
    fn queue_challenge_ack(&mut self) {
        let now = self.now;
        if self
            .last_oow_ack
            .is_some_and(|t| now.duration_since(t) < OOW_ACK_INTERVAL)
        {
            return;
        }
        self.last_oow_ack = Some(now);
        self.queue_ack();
    }

    fn queue_ack(&mut self) {
        let snd_nxt = self.send_buf.as_ref().map(|s| s.nxt()).unwrap_or(0);
        let rcv_nxt = self.recv_buf.as_ref().map(|r| r.nxt()).unwrap_or(0);
        let mut seg = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: snd_nxt,
            ack: rcv_nxt,
            flags: flags::ACK,
            window: self.rcv_window(),
            ..Default::default()
        };
        self.add_options(&mut seg);
        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
        if self.cfg.native_owner_turn {
            if let Some(head)=crate::v4_rust_tcp::head_trace::rx_ack(seg.src_port,seg.dst_port,seg.ack){
                eprintln!("WBD_H2872_HEAD stage=ack_emit head={} ack={} ts={:?} sacks={:?} wall_ns={}",head,seg.ack,get_timestamp(&seg.options),get_sack_blocks(&seg.options),crate::v4_rust_tcp::head_trace::wall());
                crate::v4_rust_tcp::head_trace::rx_progress(head,seg.ack);
            }
        }
        #[cfg(feature="m0_v4_probe")]
        if self.cfg.native_owner_turn&&crate::v4_rust_tcp::m0_trace_enabled(){
            crate::v4_rust_tcp::probe_record!("WBD_M0_RETRANS_TRACE event=ack_emit seq={} ack={} src={} dst={} at={:?} timestamps={:?} sacks={:?} window={}",v0=seg.seq,v1=seg.ack,v2=seg.src_port,v3=seg.dst_port,v4=self.now,v5=get_timestamp(&seg.options),v6=get_sack_blocks(&seg.options),v7=seg.window);
        }
        self.queue_seg(seg);
    }

    fn queue_fin(&mut self) {
        let snd_nxt = self.send_buf.as_ref().map(|s| s.nxt()).unwrap_or(0);
        let rcv_nxt = self.recv_buf.as_ref().map(|r| r.nxt()).unwrap_or(0);
        let mut seg = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: snd_nxt,
            ack: rcv_nxt,
            flags: flags::FIN | flags::ACK,
            window: self.rcv_window(),
            ..Default::default()
        };
        self.add_options(&mut seg);
        self.queue_seg(seg);
        if let Some(s) = self.send_buf.as_mut() {
            s.advance_sent(1); // FIN consumes 1 seq
        }
        let tsval = self.ts_now();
        self.score.on_send(snd_nxt, 1, true, self.now, tsval);
        self.note_sent(1);
        self.fin_queued = false;
        self.fin_sent = true;
        if self.rto_deadline.is_none() {
            self.start_rto();
        }
    }

    /// True once the peer has acknowledged our FIN (and so all data before it).
    fn fin_acked(&self) -> bool {
        self.fin_sent && self.send_buf.as_ref().is_some_and(|s| s.unacked() == 0)
    }

    // --- HandleSegment dispatcher (RFC 9293 §3.10.7) ----------------------

    /// Process an inbound segment. Returns any outgoing segments to transmit.
    pub fn handle_segment(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        self.handle_segment_ecn(seg, IpEcn::NOT_ECT)
    }

    /// [`handle_segment`](Self::handle_segment) for a segment that arrived
    /// with IP-ECN codepoint `ecn`.
    pub(crate) fn handle_segment_ecn(&mut self, seg: &Segment, ecn: IpEcn) -> Vec<Vec<u8>> {
        self.clock();
        self.rx_ecn = ecn;
        self.stats.segs_in += 1;
        if ecn == IpEcn::CE {
            self.stats.ce_received += 1;
        }
        match self.state {
            State::Closed => self.handle_closed(seg),
            State::Listen => Vec::new(), // pure passive open uses accept_syn
            State::SynSent => self.handle_syn_sent(seg),
            State::SynReceived
            | State::Established
            | State::FinWait1
            | State::FinWait2
            | State::CloseWait
            | State::Closing
            | State::LastAck
            | State::TimeWait => self.handle_synchronized(seg),
        }
    }

    /// The peer is still there. Only for a segment that passed the
    /// sequence, PAWS and ACK checks: anyone can send one that fails them,
    /// and counting those would let a blind attacker (or a stray duplicate)
    /// hold off the keepalive, FIN-WAIT-2 and zero-window give-up timers of
    /// a peer that is long gone.
    fn note_alive(&mut self) {
        self.last_recv = self.now;
        self.keepalive_sent = 0;
        self.probes_out = 0;
    }

    /// The handshake is complete. Whatever a lost SYN or SYN-ACK left in
    /// the loss-recovery state belongs to the handshake, not to the data
    /// that follows.
    fn handshake_done(&mut self) {
        if self.syn_lost {
            // RFC 5681 §3.1 (and RFC 6928 §2): after a lost SYN or SYN-ACK
            // the initial window MUST be one segment, with ssthresh left
            // alone. The client's controller was only just rebuilt for the
            // peer's MSS, so this has to come after that. RFC 6298 §5.7:
            // the RTO, never sampled (Karn), starts data transfer at 3 s.
            self.cc.on_handshake_loss();
            self.rto.reset_after_syn_loss();
        }
        self.ca = LossState::Open;
        self.dup_acks = 0;
        self.reno_sacked = 0;
        if let Some(sb) = self.send_buf.as_ref() {
            // A Fast Open server may have sent data already, which stays.
            if self.score.is_empty() {
                self.score = Scoreboard::new(sb.una(), self.now);
            }
            self.score.set_rack(self.sack_ok);
            self.score.set_track_losses(self.cc.model_based());
        }
        // No longer a pending Fast Open connection.
        self.tfo.slot = None;
    }

    fn handle_closed(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        if seg.has_flag(flags::RST) {
            return Vec::new();
        }
        let rst = if seg.has_flag(flags::ACK) {
            Segment {
                src_port: self.cfg.local_port,
                dst_port: self.cfg.remote_port,
                seq: seg.ack,
                flags: flags::RST,
                ..Default::default()
            }
        } else {
            Segment {
                src_port: self.cfg.local_port,
                dst_port: self.cfg.remote_port,
                seq: 0,
                ack: seg.seq.wrapping_add(seg.seg_len()),
                flags: flags::RST | flags::ACK,
                ..Default::default()
            }
        };
        self.queue_seg(rst);
        self.take_outgoing()
    }

    /// RCV.NXT and the RCV.WND segments are checked against: what we
    /// advertised, or more if a read has freed room since.
    fn rcv_space(&self) -> Option<(u32, u32)> {
        let rb = self.recv_buf.as_ref()?;
        let rcv_nxt = rb.nxt();
        let advertised = self
            .rcv_adv
            .filter(|&adv| seq_after(adv, rcv_nxt))
            .map_or(0, |adv| adv.wrapping_sub(rcv_nxt));
        Some((rcv_nxt, advertised.max(rb.window())))
    }

    fn segment_acceptable(&self, seg: &Segment) -> bool {
        let Some((rcv_nxt, rcv_wnd)) = self.rcv_space() else {
            return true;
        };
        let seg_len = seg.seg_len();
        if seg_len == 0 {
            // RFC 9293 wants SEG.SEQ < RCV.NXT+RCV.WND, but a peer that has
            // filled our window sends its ACKs at exactly the right edge. If
            // part of that data was lost, rejecting them would also discard
            // the ACK field until the retransmission lands (Linux accepts
            // them too).
            return seq_in_range_inclusive(seg.seq, rcv_nxt, rcv_nxt.wrapping_add(rcv_wnd));
        }
        if rcv_wnd == 0 {
            // No data fits, but RFC 9293 §3.10.7.4 still wants valid ACKs
            // taken from a segment at RCV.NXT, as Linux's tcp_sequence does:
            // a peer probing our closed window, or sending into it, may be
            // acknowledging our data too, and rejecting the whole segment
            // would stall our side until the window reopens. The payload is
            // dropped later (the buffer takes none of it) and ACKed. A bare
            // FIN there takes no buffer space and is accepted outright, or a
            // peer could not close to a reader that has stopped reading.
            return seg.seq == rcv_nxt;
        }
        let seg_end = seg.seq.wrapping_add(seg_len.wrapping_sub(1));
        seq_in_range(seg.seq, rcv_nxt, rcv_nxt.wrapping_add(rcv_wnd))
            || seq_in_range(seg_end, rcv_nxt, rcv_nxt.wrapping_add(rcv_wnd))
    }

    /// An otherwise unacceptable segment whose ACK field still counts. RFC
    /// 9293 §3.10.7.4: with RCV.WND zero "no segments will be acceptable,
    /// but special allowance should be made to accept valid ACKs". A peer
    /// that sent one octet past our closed window, a window probe or its
    /// FIN, puts every later segment at RCV.NXT+1. Ignoring their ACK
    /// fields would stall our own sending until that octet gets in, which
    /// it cannot while our application is not reading. Only one past: a
    /// blind attacker gains a single SEQ value, and the ACK itself still
    /// has to pass RFC 5961's check in process_ack. RSTs and SYNs keep
    /// their own rules.
    fn acks_past_closed_window(&self, seg: &Segment) -> bool {
        if !matches!(
            self.state,
            State::Established | State::FinWait1 | State::FinWait2
        ) || seg.flags & (flags::ACK | flags::SYN | flags::RST) != flags::ACK
        {
            return false;
        }
        self.rcv_space()
            .is_some_and(|(rcv_nxt, wnd)| wnd == 0 && seg.seq == rcv_nxt.wrapping_add(1))
    }

    /// Take the ACK field of a segment [one past our closed
    /// window](Self::acks_past_closed_window), and answer for the octet
    /// that did not fit, so the peer sees the window is still shut.
    fn handle_ack_past_closed_window(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        let Some(old_ack)=self.check_paws(seg) else {
            return self.take_outgoing();
        };
        if self.process_ack(seg,old_ack) {
            self.note_alive();
            if self.state == State::FinWait1 && self.fin_acked() {
                self.state = State::FinWait2;
            }
        }
        self.queue_oow_ack(seg);
        self.take_outgoing()
    }

    /// Validate RST per RFC 9293 §3.10.7.4 + RFC 5961.
    /// Returns (accept, challenge_ack).
    fn validate_rst(&self, seg: &Segment) -> (bool, bool) {
        match self.state {
            State::SynSent => {
                let snd_nxt = self.send_buf.as_ref().map(|s| s.nxt()).unwrap_or(0);
                if seg.has_flag(flags::ACK) && seg.ack == snd_nxt {
                    (true, false)
                } else {
                    (false, false)
                }
            }
            _ => {
                let Some(rb) = self.recv_buf.as_ref() else {
                    return (true, false);
                };
                let rcv_nxt = rb.nxt();
                if seg.seq == rcv_nxt {
                    return (true, false);
                }
                // RFC 5961 §3.2 checks against the window we advertised,
                // not whatever the buffer could take now, which may be more.
                let edge = self
                    .rcv_adv
                    .filter(|&adv| seq_after(adv, rcv_nxt))
                    .unwrap_or_else(|| rcv_nxt.wrapping_add(rb.window()));
                if seq_in_range(seg.seq, rcv_nxt, edge) {
                    (false, true)
                } else {
                    (false, false)
                }
            }
        }
    }

    fn resend_syn_ack(&mut self) {
        let opts = self.build_syn_options();
        let win = self.syn_window();
        let una = self.send_buf.as_ref().unwrap().una();
        let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
        let (ecn, ae) = self.ecn.synack_flags();
        let synack = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: una,
            ack: rcv_nxt,
            flags: flags::SYN | flags::ACK | ecn,
            ae,
            window: win,
            options: opts,
            ..Default::default()
        };
        self.queue_seg(synack);
    }

    fn handle_synchronized(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
        if self.cfg.native_owner_turn {
            if let Some(head)=crate::v4_rust_tcp::head_trace::rx_data(seg.src_port,seg.dst_port,seg.seq,seg.payload.len()){
                eprintln!("WBD_H2872_HEAD stage=owner_input head={} seq={} len={} ts={:?} wall_ns={}",head,seg.seq,seg.payload.len(),get_timestamp(&seg.options),crate::v4_rust_tcp::head_trace::wall());
            }
        }
        // A retransmitted SYN means our SYN-ACK was lost. The RFC's answer,
        // an ACK for an unacceptable segment, is useless to a peer in
        // SYN-SENT, which then has to outlast our RTO; resend the SYN-ACK
        // now, as Linux does. Only a SYN restating the IRS is the peer's
        // again: any SEQ before RCV.NXT, half the sequence space, would let
        // a blind attacker turn off ECT (see `Ecn::on_syn_again`) and draw
        // SYN-ACKs at will.
        if self.state == State::SynReceived
            && seg.flags & (flags::SYN | flags::ACK | flags::RST) == flags::SYN
            && seg.seq == self.irs
        {
            self.ecn.on_syn_again(seg);
            self.resend_syn_ack();
            return self.take_outgoing();
        }

        if self.cfg.native_owner_turn&&self.state==State::Established&&seg.flags&(flags::SYN|flags::FIN|flags::RST|flags::URG)==0&&seg.has_flag(flags::ACK) {
            if self.rcv_space().is_some_and(|(nxt,wnd)|seg.seq==nxt&&seg.payload.len()<=wnd as usize){
                return self.handle_data_state(seg);
            }
        }
        let simopen_synack = self.is_simopen_synack(seg);

        // 1) Sequence number check. The SYN-ACK completing a simultaneous
        // open repeats the peer's SYN, before RCV.NXT.
        if !self.segment_acceptable(seg) && !simopen_synack {
            #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
            if self.cfg.native_owner_turn {
                if let Some(head)=crate::v4_rust_tcp::head_trace::rx_data(seg.src_port,seg.dst_port,seg.seq,seg.payload.len()){
                    eprintln!("WBD_H2872_HEAD stage=seq_reject head={} seq={} len={} wall_ns={}",head,seg.seq,seg.payload.len(),crate::v4_rust_tcp::head_trace::wall());
                }
            }
            #[cfg(feature="m0_v4_probe")]
            if self.cfg.middle_sack_sample&&!seg.payload.is_empty()
                &&crate::v4_rust_tcp::m0_sack_sample_seq(seg.seq){
                if let Some(rb)=self.recv_buf.as_ref(){
                    let len=seg.payload.len() as u32;
                    crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=seq_reject seq={} len={} src={} dst={} at={:?} rcv_nxt={} retained={} edge={}",v0=seg.seq,v1=len,v2=seg.src_port,v3=seg.dst_port,v4=self.now,v5=rb.nxt(),v6=rb.m0_retained(seg.seq,len),v7=rb.m0_right_edge());
                }
            }
            if self.acks_past_closed_window(seg) {
                return self.handle_ack_past_closed_window(seg);
            }
            if !seg.has_flag(flags::RST) {
                // Data that was all here already: the sender resent it
                // needlessly, or the network duplicated it. Say so with a
                // D-SACK (RFC 2883), and ACK at once, as Linux's
                // tcp_send_dupack does.
                if let Some(rb) = self.recv_buf.as_ref().filter(|_| self.sack_ok && !seg.payload.is_empty())
                {
                    let end = seg.seq.wrapping_add(seg.payload.len() as u32);
                    if seq_before_eq(end, rb.nxt()) {
                        self.dsack_out = Some(SackBlock {
                            left: seg.seq,
                            right: end,
                        });
                        self.enter_quickack();
                    }
                }
                if self.state == State::TimeWait && seg.has_flag(flags::FIN) {
                    // The peer lost our last ACK: always answer.
                    self.restart_time_wait();
                    self.queue_ack();
                } else {
                    self.queue_oow_ack(seg);
                }
            }
            return self.take_outgoing();
        }

        // 2) RST.
        if seg.has_flag(flags::RST) {
            // Both FINs have completed. A late ACK can reach a peer whose
            // LAST-ACK state is gone and elicit RST. Do not turn that completed
            // leg into an abnormal EOF or retire its tuple early: the relay's
            // other leg may still be draining accepted bytes.
            if self.state == State::TimeWait {
                return self.take_outgoing();
            }
            let (accept, challenge) = self.validate_rst(seg);
            if challenge {
                self.queue_challenge_ack();
                return self.take_outgoing();
            }
            if !accept {
                return self.take_outgoing();
            }
            if self.cfg.native_owner_turn&&crate::v4_rust_tcp::m0_ack_probe_enabled(){crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_ACCEPT state={:?} local={:?} remote={:?} seq={} ack={} native_pending={}",v0=self.state,v1=self.cfg.local_addr,v2=self.cfg.remote_addr,v3=seg.seq,v4=seg.ack,v5=self.score.native_pending());}
            self.tear_down(State::Closed);
            return self.take_outgoing();
        }

        // 4) Any other SYN → challenge ACK (RFC 5961 §4). In SYN-RECEIVED
        // too: a SYN-ACK there that does not restate the IRS is not the
        // peer's, and taking it would complete the handshake on a sequence
        // space a blind attacker's SYN chose.
        if seg.has_flag(flags::SYN) && !simopen_synack {
            self.queue_challenge_ack();
            return self.take_outgoing();
        }

        // 5) ACK required.
        if !seg.has_flag(flags::ACK) {
            return self.take_outgoing();
        }

        match self.state {
            State::SynReceived => self.handle_syn_received(seg),
            State::Established => self.handle_data_state(seg),
            State::FinWait1 => self.handle_data_state(seg),
            State::FinWait2 => self.handle_data_state(seg),
            State::CloseWait => self.handle_close_wait(seg),
            State::Closing => self.handle_closing(seg),
            State::LastAck => self.handle_last_ack(seg),
            State::TimeWait => {
                // Only a retransmitted FIN calls for an answer (RFC 9293
                // §3.10.7.4); ACKing anything else can ping-pong forever.
                if seg.has_flag(flags::FIN) {
                    self.restart_time_wait();
                    self.queue_ack();
                }
                self.take_outgoing()
            }
            _ => self.take_outgoing(),
        }
    }

    /// The peer's SYN-ACK completing a simultaneous open: it repeats the
    /// SYN we took in SYN-SENT, so its SEQ is our IRS (RFC 9293
    /// §3.10.7.3), and acknowledges ours. Only the SEQ ties it to that
    /// SYN: an off-path attacker who knows our port can send a bare SYN
    /// before the real SYN-ACK, and without this check the real SYN-ACK,
    /// whatever its SEQ, would complete the handshake on the attacker's.
    fn is_simopen_synack(&self, seg: &Segment) -> bool {
        self.state == State::SynReceived
            && seg.flags & (flags::SYN | flags::ACK | flags::RST) == flags::SYN | flags::ACK
            && self.send_buf.as_ref().is_some_and(|s| s.nxt() == seg.ack)
            && self
                .recv_buf
                .as_ref()
                .is_some_and(|r| seg.seq.wrapping_add(1) == r.nxt())
    }

    fn handle_syn_sent(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        if seg.has_flag(flags::ACK) {
            let una = self.send_buf.as_ref().unwrap().una();
            let nxt = self.send_buf.as_ref().unwrap().nxt();
            if seq_before_eq(seg.ack, una) || seq_after(seg.ack, nxt) {
                if !seg.has_flag(flags::RST) {
                    let rst = Segment {
                        src_port: self.cfg.local_port,
                        dst_port: self.cfg.remote_port,
                        seq: seg.ack,
                        flags: flags::RST,
                        ..Default::default()
                    };
                    self.queue_seg(rst);
                }
                return self.take_outgoing();
            }
        }

        if seg.has_flag(flags::RST) {
            if seg.has_flag(flags::ACK) {
                self.tear_down(State::Closed);
            }
            return self.take_outgoing();
        }

        if !seg.has_flag(flags::SYN) {
            return self.take_outgoing();
        }

        // SYN is set. Negotiate.
        self.note_alive();
        self.negotiate_options(&seg.options);

        if seg.has_flag(flags::ACK) {
            // Normal SYN-ACK.
            self.ecn
                .on_synack(self.cfg.ecn, seg, self.rx_ecn, seg.seq.wrapping_add(1));
            if let Some(fastopen::Offer::Cookie(c)) = self.tfo.offered.then(|| fastopen::offer(&seg.options)).flatten()
            {
                self.tfo.cookie = Some(c.to_vec());
            }
            let sb = self.send_buf.as_mut().unwrap();
            sb.acknowledge(seg.ack);
            if self.tfo.syn_data > 0 {
                // What of the SYN's data the server did not take goes
                // again once the handshake is done (RFC 7413 §4.2.2).
                self.tfo.data_acked = sb.unacked() == 0;
                if !self.tfo.data_acked {
                    self.syn_data_end = Some(sb.nxt());
                }
                sb.rewind_to(sb.una());
            }
            self.retries = 0;
            self.stop_rto();
            self.irs = seg.seq;
            self.recv_buf = Some(RecvBuf::new(
                seg.seq.wrapping_add(1),
                self.cfg.recv_buf_size,
            ));
            // RFC 7323 §2.2: the window in a SYN or SYN-ACK is never
            // scaled. Scaling it made the first real ACK look like a window
            // change, so it could not count as a duplicate.
            self.set_snd_wnd(seg.window as u32);
            self.rtt_sampled |= self.rto.ack_received(seg.ack, self.now);
            self.state = State::Established;
            self.handshake_done();

            if !seg.payload.is_empty() {
                self.recv_buf
                    .as_mut()
                    .unwrap()
                    .insert(seg.seq.wrapping_add(1), &seg.payload);
            }
            self.queue_ack();
            self.flush_send_queue();
            if self.cfg.keepalive {
                self.start_keepalive();
            }
            self.signal_established();
            return self.take_outgoing();
        }

        // Simultaneous open: bare SYN without ACK. Data our SYN carried
        // goes after the handshake.
        if self.tfo.syn_data > 0 {
            self.tfo.syn_data = 0;
            let sb = self.send_buf.as_mut().unwrap();
            self.syn_data_end = Some(sb.nxt());
            sb.rewind_to(sb.una().wrapping_add(1));
        }
        self.irs = seg.seq;
        self.recv_buf = Some(RecvBuf::new(
            seg.seq.wrapping_add(1),
            self.cfg.recv_buf_size,
        ));
        // A SYN's window is never scaled (RFC 7323 §2.2).
        self.set_snd_wnd(seg.window as u32);
        self.state = State::SynReceived;
        self.retries = 0;
        self.stop_rto();
        self.syn_data = seg.payload.clone();

        let opts = self.build_syn_options();
        let win = self.syn_window();
        let una = self.send_buf.as_ref().unwrap().una();
        let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
        let synack = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: una,
            ack: rcv_nxt,
            flags: flags::SYN | flags::ACK,
            window: win,
            options: opts,
            ..Default::default()
        };
        self.queue_seg(synack);
        self.start_rto();
        self.take_outgoing()
    }

    fn handle_syn_received(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        let sb = self.send_buf.as_ref().unwrap();
        let (una, snd_nxt) = (sb.una(), sb.nxt());
        // A Fast Open server may have sent data after its SYN-ACK, which
        // the ACK may cover in part or not at all.
        let valid = if self.tfo.accepted {
            seq_after(seg.ack, una) && seq_before_eq(seg.ack, snd_nxt)
        } else {
            seg.ack == snd_nxt
        };
        if !valid {
            let rst = Segment {
                src_port: self.cfg.local_port,
                dst_port: self.cfg.remote_port,
                seq: seg.ack,
                flags: flags::RST,
                ..Default::default()
            };
            self.queue_seg(rst);
            return self.take_outgoing();
        }
        // The SYN-ACK; any data after it is process_ack's, below.
        self.send_buf
            .as_mut()
            .unwrap()
            .acknowledge(una.wrapping_add(1));
        self.ecn.on_handshake_ack(seg, una.wrapping_add(1));
        // The SYN-ACK's round trip, unless it was resent (Karn).
        self.rtt_sampled |= self.rto.ack_received(seg.ack, self.now);
        self.retries = 0;
        if self.send_buf.as_ref().unwrap().unacked() == 0 {
            self.stop_rto();
        } else {
            self.start_rto();
        }
        self.set_snd_wnd((seg.window as u32) << self.snd_wnd_shift);
        self.state = State::Established;
        self.handshake_done();
        if !self.syn_data.is_empty() {
            // Nothing else has been taken in yet, so RCV.NXT is still just
            // past the SYN, where this text belongs.
            let data = std::mem::take(&mut self.syn_data);
            let rb = self.recv_buf.as_mut().unwrap();
            let nxt = rb.nxt();
            rb.insert(nxt, &data);
            self.queue_ack();
        }
        if self.cfg.keepalive {
            self.start_keepalive();
        }
        self.signal_established();
        if self.fin_queued {
            self.state = State::FinWait1;
            self.flush_send_queue();
        }
        self.handle_data_state(seg)
    }

    /// Linux disordered ACK fast path plus new SACK evidence from old
    /// authenticated Middle feedback. Only pure ACK at RCV.NXT, within
    /// the existing RTO replay bound; no old window or cumulative advance.
    /// Called only after normal timestamp validation rejected.
    fn paws_disordered_ack_eligible(&self, seg:&Segment)->bool {
        if !seg.payload.is_empty() || seg.flags!=flags::ACK {return false;}
        let (Some(rb),Some(sb),Some((wl1,_)),Some((ts,_)))=
            (self.recv_buf.as_ref(),self.send_buf.as_ref(),self.snd_wl,get_timestamp(&seg.options))
            else{return false;};
        if seg.seq!=rb.nxt(){return false;}
        let una=sb.una();
        let age=self.ts_recent.wrapping_sub(ts) as i32;
        // Keep the existing RTO replay bound for old feedback.
        if age<=0 || (age as u128)>self.rto.rto().as_millis()*6/5{return false;}
        let wnd=(seg.window as u32)<<self.snd_wnd_shift;
        if seg.ack==una && !seq_after(seg.seq,wl1)
            && !(seg.seq==wl1 && (wnd>self.snd_wnd || wnd==0)){
            return true;
        }
        // Authenticated Middle TCP reorders independently emitted ACKs.
        // An older cumulative ACK or an obsolete window advertisement
        // can still carry first delivery evidence for outstanding DATA.
        // Use only new ordinary SACK records; never advance UNA or accept
        // the old window/TS.Recent, data, FIN or a different receive seq.
        if !self.cfg.middle_paws_disordered_ack || !self.sack_ok
            || seq_after(seg.ack,una)
            || seq_before(seg.ack,una.wrapping_sub(self.max_snd_wnd.min(1<<30))){
            return false;
        }
        let blocks=get_sack_blocks(&seg.options);
        let rest=&blocks[dsack_block(&blocks,seg.ack).is_some() as usize..];
        self.score.m0_sack_new_record(rest,seg.ack)
    }

    /// Authenticated Middle DATA may arrive after a newer retransmission
    /// filled an earlier hole and advanced TS.Recent. Do not turn that
    /// genuine first delivery into a loss merely because its timestamp
    /// predates the hole repair. Reuse the receive-window and old-feedback
    /// age semantics; the short age ceiling keeps PAWS's sequence-wrap
    /// distinction (at the current 500M Middle ceiling, a wrap takes >68s).
    /// The ordinary receive buffer still owns trimming/dedup/retention.
    fn paws_disordered_data_eligible(&self,seg:&Segment)->bool {
        if !self.cfg.middle_paws_disordered_ack || self.state!=State::Established
            || seg.payload.is_empty() || !seg.has_flag(flags::ACK)
            || seg.flags & !(flags::ACK|flags::PSH)!=0 {return false;}
        let (Some((nxt,wnd)),Some(sb),Some((ts,_)))=
            (self.rcv_space(),self.send_buf.as_ref(),get_timestamp(&seg.options))
            else{return false;};
        let len=seg.payload.len() as u32;
        if len>wnd || seg.seq.wrapping_sub(nxt)>wnd-len{return false;}
        // Keep cumulative ACK semantics unchanged on the old-timestamp
        // exception; advancing feedback takes the normal timestamp path.
        if seq_after(seg.ack,sb.una()){return false;}
        let age=self.ts_recent.wrapping_sub(ts) as i32;
        age>0 && (age as u128)<=(self.rto.rto().as_millis()*6/5).min(1000)
    }

    /// PAWS and TS.Recent for the echo. None rejects; Some(true) is an
    /// old Middle ACK or DATA exception. Do not update the send window.
    fn check_paws(&mut self, seg: &Segment) -> Option<bool> {
        #[cfg(feature="m0_v4_probe")]
        let pure=seg.payload.is_empty()&&seg.flags==flags::ACK;
        #[cfg(feature="m0_v4_probe")]
        if pure { self.m0_paws[0]+=1; }
        if self.update_timestamp(seg, self.now) {
            return Some(false);
        }
        if self.paws_disordered_data_eligible(seg){
            return Some(true);
        }
        let eligible=(self.cfg.middle_paws_disordered_ack || cfg!(feature="m0_v4_probe"))
            && self.paws_disordered_ack_eligible(seg);
        #[cfg(feature="m0_v4_probe")]
        { self.m0_paws[9]+=eligible as u64; }
        if self.cfg.middle_paws_disordered_ack && eligible {
            #[cfg(feature="m0_v4_probe")]
            {self.m0_paws[10]+=1;}
            // update_timestamp returned before changing TS.Recent.
            return Some(true);
        }
        #[cfg(feature="m0_v4_probe")]
        {
            if pure {
                self.m0_paws[1]+=1;
                if let Some((ts,_))=get_timestamp(&seg.options) {
                    self.m0_paws[8]=self.m0_paws[8].max(u64::from(self.ts_recent.wrapping_sub(ts)));
                }
                if let Some(sb)=self.send_buf.as_ref() {
                    let una=sb.una();
                    let nxt=sb.nxt();
                    let oldest=una.wrapping_sub(self.max_snd_wnd.min(1<<30));
                    if !seq_after(seg.ack,nxt)&&!seq_before(seg.ack,oldest) {
                        self.m0_paws[3]+=1;
                        let blocks=get_sack_blocks(&seg.options);
                        let cumulative=seq_after(seg.ack,una);
                        let new_sack=if self.sack_ok&&!blocks.is_empty(){
                            self.m0_paws[4]+=1;
                            let rest=&blocks[dsack_block(&blocks,seg.ack).is_some() as usize..];
                            self.score.m0_sack_new_record(rest,seg.ack)
                        }else{false};
                        self.m0_paws[5]+=new_sack as u64;
                        self.m0_paws[14]+=(eligible&&new_sack) as u64;
                        self.m0_paws[6]+=cumulative as u64;
                        self.m0_paws[7]+=(new_sack||cumulative) as u64;
                    }
                }
            }else{
                self.m0_paws[2]+=1;
                // Existing experiment-only sample: distinguish a DATA
                // first delivery rejected before insertion from duplicate
                // or already retained bytes, and record TS.Recent's age.
                if self.cfg.middle_sack_sample&&!seg.payload.is_empty()
                    &&crate::v4_rust_tcp::m0_sack_sample_seq(seg.seq){
                    let rb=self.recv_buf.as_ref().unwrap();
                    let len=seg.payload.len() as u32;
                    crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=paws_reject seq={} len={} src={} dst={} at={:?} tsval={:?} recent={} recent_stamp={:?} rcv_nxt={} last_ack_sent={:?} retained={} ack={} flags={}",v0=seg.seq,v1=len,v2=seg.src_port,v3=seg.dst_port,v4=self.now,v5=get_timestamp(&seg.options),v6=self.ts_recent,v7=self.ts_recent_stamp,v8=rb.nxt(),v9=self.last_ack_sent,v10=rb.m0_retained(seg.seq,len),v11=seg.ack,v12=seg.flags);
                }
            }
        }
        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
        if self.cfg.native_owner_turn {
            let h=crate::v4_rust_tcp::head_trace::rx_data(seg.src_port,seg.dst_port,seg.seq,seg.payload.len())
                .or_else(||crate::v4_rust_tcp::head_trace::tx_ack(seg.src_port,seg.dst_port,seg.ack));
            if let Some(head)=h{eprintln!("WBD_H2872_HEAD stage=paws_reject head={} seq={} ack={} len={} ts={:?} recent={} wall_ns={}",head,seg.seq,seg.ack,seg.payload.len(),get_timestamp(&seg.options),self.ts_recent,crate::v4_rust_tcp::head_trace::wall());}
        }
        // RFC 7323 §5.3 answers with an ACK, but through the invalid-
        // segment throttle as Linux does: replayed old segments must not
        // each draw one.
        self.queue_oow_ack(seg);
        None
    }

    fn handle_data_state(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        // Some ACK is owed; `ack_now` if it must not be delayed.
        let mut need_ack = false;
        let mut ack_now = false;
        let mut sack_only = false;
        let mut preflush_sent = false;

        let Some(old_ack)=self.check_paws(seg) else {
            return self.take_outgoing();
        };

        if seg.has_flag(flags::ACK) && !self.process_ack(seg,old_ack) {
            return self.take_outgoing();
        }
        self.note_alive();
        #[cfg(feature="m0_v4_probe")]
        if self.cfg.native_owner_turn&&!seg.payload.is_empty()&&crate::v4_rust_tcp::m0_trace_seq(seg.seq){
            crate::v4_rust_tcp::probe_record!("WBD_M0_RETRANS_TRACE event=peer_receive seq={} len={} src={} dst={} at={:?} timestamps={:?} rcv_nxt={}",v0=seg.seq,v1=seg.payload.len(),v2=seg.src_port,v3=seg.dst_port,v4=self.now,v5=get_timestamp(&seg.options),v6=self.recv_buf.as_ref().map(|r|r.nxt()).unwrap_or(0));
        }

        if self.cfg.autotune && self.cfg.linux_parity && self.ts_ok {
            // Measure before adding this segment to the readable queue,
            // as Linux's receive path does. Repeated echoes and queued
            // application data must not inflate the receive RTT clock.
            if let Some((_, ecr)) = get_timestamp(&seg.options) {
                let ms = self.ts_now().wrapping_sub(ecr);
                if ecr != 0 && ms < 1 << 20 {
                    self.rcv_space.measure_ts_linux(ecr, Duration::from_millis(u64::from(ms)),
                        seg.payload.len() >= self.rcv_mss as usize,
                        self.recv_buf.as_ref().unwrap().readable());
                }
            }
        }

        if !seg.payload.is_empty() {
            // Released: nobody will ever read this, and ACKing it would tell
            // the peer it was delivered. Linux resets instead
            // (TCPABORTONDATA); it also stops a peer that keeps talking from
            // holding the connection open past the FIN-WAIT-2 timeout.
            let end = seg.seq.wrapping_add(seg.payload.len() as u32);
            if self.released.is_some() && seq_after(end, self.recv_buf.as_ref().unwrap().nxt()) {
                return self.abort();
            }
            let rb = self.recv_buf.as_ref().unwrap();
            let (nxt, had_holes) = (rb.nxt(), rb.has_ooo());
            // A pending ACK owes at most one newly touched OFO range per
            // compressed receive event; the existing tail flag owes one
            // more. Use all actual ordinary SACK slots before displacing
            // owed reports. With timestamps there are three, otherwise
            // four. Immediate/DSACK/FIN and optional rotation retain the
            // prior two-block scheduling path. No new ACK deadline.
            let wire_debt = self.cfg.middle_sack_no_reregister
                && !self.cfg.middle_sack_rotate && self.dsack_out.is_none()
                && !seg.has_flag(flags::FIN);
            let slots = if wire_debt { if self.ts_ok {3} else {4} } else {2};
            let debt = usize::from(self.sack_ack_pending)+usize::from(self.sack_tail_due);
            let must_preserve = if wire_debt { debt>=slots } else {self.sack_ack_pending>0};
            let flush = if self.cfg.middle_sack_linux && self.cfg.middle_sack_compress
                && self.sack_ok && must_preserve && seq_after(seg.seq,nxt) {
                rb.sack_promotion_flush(seg.seq,end,slots)
            } else { None };
            let ofo=self.process_data(seg,flush.is_none());
            #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
            if self.cfg.native_owner_turn{
                if let Some(head)=crate::v4_rust_tcp::head_trace::rx_data(seg.src_port,seg.dst_port,seg.seq,seg.payload.len()){
                    let rb=self.recv_buf.as_ref().unwrap();
                    eprintln!("WBD_H2872_HEAD stage=insert head={} seq={} len={} before={} after={} ofo={} wall_ns={}",head,seg.seq,seg.payload.len(),nxt,rb.nxt(),ofo,crate::v4_rust_tcp::head_trace::wall());
                }
            }
            let dup = self.recv_buf.as_mut().unwrap().take_dup();
            if self.sack_ok && dup.is_some() {
                self.dsack_out = dup;
            }
            if let Some(new_block)=flush.filter(|_|ofo) {
                if self.recv_buf.as_ref().unwrap().sack_block_around(seg.seq,seg.seq.wrapping_add(1)).is_some(){
                    #[cfg(feature="m0_v4_probe")]
                    { self.m0_sack_merge[if new_block{1}else{2}]+=1; }
                    // This ACK is the one required to discharge the batch,
                    // not an ACK saved by compression (Linux MIB semantics).
                    self.sack_ack_pending-=1;
                    self.queue_ack();
                    preflush_sent=true;
                }
                self.recv_buf.as_mut().unwrap().note_recent(seg.seq);
            }
            let rb = self.recv_buf.as_ref().unwrap();
            // RFC 5681 §4.2: at once for a segment out of order, or one
            // that fills all or part of a hole, so the sender learns of
            // the loss, or of its repair, without delay. At once too for
            // one the window did not take all of, or that left less than a
            // segment of it: the sender, stopped by the window, must see
            // how far it has closed (and would only learn of the delay
            // what it cannot use). A duplicate means our ACK was lost, or
            // the sender timed out: Linux goes into quick-ACK mode.
            let duplicate = seq_before_eq(end, nxt);
            ack_now = duplicate
                || seg.seq != nxt
                || had_holes
                || rb.has_ooo()
                || seq_before(rb.nxt(), end)
                || self.rcv_wnd_bytes() < self.rcv_mss.max(seg.payload.len() as u32);
            // Only newly accepted bytes above an unchanged cumulative ACK.
            // Hole filling, partial acceptance, duplicate/DSACK and window
            // exhaustion keep their existing immediate path.
            sack_only = self.cfg.middle_sack_compress && self.sack_ok
                && seq_after(seg.seq, nxt) && rb.nxt() == nxt && rb.has_ooo()
                && rb.sack_block_around(seg.seq, end).is_some()
                && dup.is_none() && self.dsack_out.is_none()
                && self.rcv_wnd_bytes() >= self.rcv_mss.max(seg.payload.len() as u32);
            if duplicate {
                self.enter_quickack();
            } else if !self.cfg.middle_ack2_linux || rb.nxt()!=nxt {
                self.note_data(seg);
            }
            need_ack = true;
        }

        if seg.has_flag(flags::FIN) {
            sack_only = false;
            let fin_seq = seg.seq.wrapping_add(seg.data_len());
            let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
            if fin_seq == rcv_nxt {
                self.recv_buf.as_mut().unwrap().bump_nxt(1);
                self.process_fin_transition();
            } else {
                self.fin_pending = true;
                self.pending_fin_seq = fin_seq;
            }
            // Nothing will follow to share an ACK with.
            need_ack = true;
            ack_now = true;
        } else if self.state == State::FinWait1 && self.fin_acked() {
            self.state = State::FinWait2;
        }
        // ECN feedback that must not wait (see `Ecn::on_receive`).
        if self.ecn.take_ack_now() {
            need_ack = true;
            ack_now = true;
            sack_only = false;
        }

        // The early ACK discharged this receive event's scheduled ACK.
        // Keep a tail deadline for the newly promoted block, without
        // registering another compressed ACK credit for the same event.
        // FIN, ECN, DSACK, partial/window and quick ACK paths stay immediate.
        if need_ack && sack_only && preflush_sent && self.cfg.middle_sack_no_reregister
            && !(self.quick_acks>0 && !self.pingpong) {
            let delay=self.sack_ack_delay();
            if !delay.is_zero() {
                let due=self.now+delay;
                self.delack_deadline=Some(self.delack_deadline.map_or(due,|d|d.min(due)));
                self.sack_tail_due=true;
                #[cfg(feature="m0_v4_probe")]
                { self.m0_sack_merge[5]+=1; }
                need_ack=false;
            }
        }
        if need_ack && !(sack_only && self.defer_sack_ack()) {
            self.ack_data(ack_now);
        }
        self.take_outgoing()
    }

    // Independently implement Linux's SACK compression policy (first three
    // duplicate ACKs, 1ms ceiling, at most 44 pending). Reuse the existing
    // ACK deadline and ACK serialization; never hold DATA for a batch.
    fn defer_sack_ack(&mut self) -> bool {
        let nxt = self.recv_buf.as_ref().unwrap().nxt();
        if self.sack_ack_base != Some(nxt) {
            self.sack_ack_base = Some(nxt);
            self.sack_ack_immediate = 0;
        }
        if self.sack_ack_immediate < 3 {
            self.sack_ack_immediate += 1;
            return false;
        }
        if (self.quick_acks > 0 && !self.pingpong) || self.sack_ack_pending >= 44 {
            return false;
        }
        let delay=self.sack_ack_delay();
        if delay.is_zero() {
            return false;
        }
        let due = self.now + delay;
        self.delack_deadline = Some(self.delack_deadline.map_or(due, |d| d.min(due)));
        self.sack_ack_pending += 1;
        #[cfg(feature="m0_v4_probe")]
        { self.m0_sack_merge[4]=self.m0_sack_merge[4].max(u64::from(self.sack_ack_pending)); }
        self.sack_ack_deferred += 1;
        true
    }

    fn sack_ack_delay(&self)->Duration {
        // Prefer the receiver RTT estimate; at 400ms the 1ms cap dominates.
        let (rx_rtt, _) = self.rcv_space.snapshot();
        let srtt = self.rto.srtt();
        let rtt = if self.cfg.linux_parity {
            rx_rtt.map_or(srtt, |r| if srtt.is_zero() { r } else { r.min(srtt) })
        } else { rx_rtt.unwrap_or(srtt) };
        if self.cfg.linux_parity { rtt * 33 / 100 } else { rtt / 20 }
            .min(self.sack_delay_cap)
    }

    /// New data of `len` bytes came in (Linux's `tcp_event_data_recv`
    /// and `tcp_measure_rcv_mss`).
    fn note_data(&mut self, seg:&Segment) {
        let len=seg.payload.len();
        let now = self.now;
        if self.cfg.middle_ack2_linux {
            // tcp_measure_rcv_mss: on a stable smaller full segment,
            // relearn the receive MSS; two short pushed frames set PUSHED2.
            // Rust receives discrete payload records, not skb/GRO truesize.
            let previous=self.ack_last_small_mss;
            self.ack_last_small_mss=0;
            let size=len as u32;
            if size>=self.rcv_mss {
                self.rcv_mss=size.min(u32::from(self.cfg.mss.max(1)));
                if seg.has_flag(flags::PSH){self.ack_pushed=true;}
            } else {
                if size>=536 || (size>=48&&!seg.has_flag(flags::PSH)) {
                    self.ack_last_small_mss=size;
                    if previous==size {self.rcv_mss=size;}
                }
                if previous!=size || self.ack_last_small_mss==0 {
                    self.ack_pushed2|=self.ack_pushed;
                    self.ack_pushed=true;
                }
            }
            // Linux tcp_event_data_recv: first in-order data initializes ATO;
            // OFO does not perturb the delayed-ACK interarrival clock.
            match self.last_data_recv {
                None=>{self.incr_quickack();self.ack_timeout=DELAYED_ACK;}
                Some(prev)=>{
                    let gap=now.saturating_duration_since(prev);
                    if gap<=DELAYED_ACK/2 {
                        self.ack_timeout=self.ack_timeout/2+DELAYED_ACK/2;
                    }else if gap<self.ack_timeout {
                        self.ack_timeout=(self.ack_timeout/2+gap).min(self.rto.rto());
                    }else if gap>self.rto.rto(){self.incr_quickack();}
                }
            }
            self.last_data_recv=Some(now);
            return;
        }
        // The first data, or data after longer than an RTO without any:
        // the sender is (again) in slow start from a small window, and each
        // delayed ACK would hold it up.
        if self
            .last_data_recv
            .is_none_or(|t| now.saturating_duration_since(t) > self.rto.rto())
        {
            self.incr_quickack();
        }
        if self.cfg.linux_parity {
            self.ack_timeout = match self.last_data_recv {
                None => DELAYED_ACK,
                Some(prev) => {
                    let gap = now.saturating_duration_since(prev);
                    if gap <= DELAYED_ACK / 2 {
                        (self.ack_timeout / 2 + DELAYED_ACK / 2).max(DELAYED_ACK)
                    } else if gap < self.ack_timeout {
                        (self.ack_timeout / 2 + gap).min(self.rto.rto()).max(DELAYED_ACK)
                    } else { self.ack_timeout }
                }
            };
        }
        self.last_data_recv = Some(now);
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        if len > self.rcv_mss {
            self.rcv_mss = len.min(u32::from(self.cfg.mss.max(1)));
        }
        if len < self.rcv_mss {
            self.ack_pushed = true;
        }
    }

    /// Quick-ACK the next segments: as many as half the window holds, as
    /// Linux's `tcp_incr_quickack` does, at least two and at most
    /// [`MAX_QUICKACKS`].
    fn incr_quickack(&mut self) {
        let raw=(if self.cfg.middle_ack2_linux {self.ack_last_wnd} else {self.rcv_wnd_bytes()}) / (2*self.rcv_mss.max(1));
        let n=if self.cfg.middle_ack2_linux {if raw==0{2}else{raw.min(MAX_QUICKACKS)}}else{raw.clamp(2,MAX_QUICKACKS)};
        self.quick_acks = self.quick_acks.max(n);
    }

    /// Linux's `tcp_enter_quickack_mode`: quick-ACK the next segments even
    /// in ping-pong mode, which this leaves.
    fn enter_quickack(&mut self) {
        self.incr_quickack();
        self.pingpong = false;
        if self.cfg.middle_ack2_linux {self.ack_timeout=DELAYED_ACK;}
    }

    /// ACK the data just received, now or delayed (RFC 9293 §3.8.6.3,
    /// RFC 1122 §4.2.3.2, RFC 5681 §4.2): at once when `now`, in quick-ACK
    /// mode, or once more than a full-sized segment is unacknowledged, so
    /// at least every second full-sized segment is ACKed; otherwise after
    /// at most [`DELAYED_ACK`], unless data we send carries it first.
    /// Halving the ACKs halves what the sender spends on them, and lets a
    /// request's ACK ride on its answer.
    fn middle_ack_ratio(&self)->u32{
        if self.cfg.middle_ack_ratio!=0{self.cfg.middle_ack_ratio}else if self.cfg.middle_ack_three{3}else{2}
    }

    fn ack_data(&mut self, now: bool) {
        let rb = self.recv_buf.as_ref().unwrap();
        let unacked = self
            .last_ack_sent
            .map_or(u32::MAX, |last| rb.nxt().wrapping_sub(last));
        let quick = self.quick_acks > 0 && !self.pingpong;
        let threshold = self.rcv_mss * (self.middle_ack_ratio()-1);
        if self.cfg.middle_ack2_linux {
            // __tcp_ack_snd_check: default lowat=1, selected window at
            // least last advertised window, or immediate protocol/quick ACK.
            let cumul=unacked>self.rcv_mss && (rb.readable()==0 || self.rcv_wnd_bytes()>=self.ack_last_wnd);
            if now || quick || cumul {
                self.m0_ack_causes[if now{0}else if quick{1}else{2}]+=1;
                self.queue_ack();
                return;
            }
            // tcp_send_delayed_ack: RTT bound, pushed/pingpong max, earliest
            // existing deadline, and immediate ACK in its final quarter.
            let mut ato=self.ack_timeout;
            if ato>DELAYED_ACK {
                let mut max_ato=if self.pingpong||self.ack_pushed{Duration::from_millis(200)}else{Duration::from_millis(500)};
                let rtt=self.rto.srtt();
                if !rtt.is_zero(){max_ato=max_ato.min(rtt.max(DELAYED_ACK));}
                ato=ato.min(max_ato);
            }
            ato=ato.min(Duration::from_millis(200));
            if self.delack_deadline.is_some_and(|d|d<=self.now+ato/4) {
                #[cfg(feature="m0_v4_probe")]
                {self.m0_ack2[1]+=1;}
                self.queue_ack();
            }else{
                let due=self.now+ato;
                self.delack_deadline=Some(self.delack_deadline.map_or(due,|d|d.min(due)));
                #[cfg(feature="m0_v4_probe")]
                {self.m0_ack2[2]+=1;self.m0_ack2[3]=self.m0_ack2[3].max(ato.as_micros() as u64);}
            }
            return;
        }
        if now || quick || unacked > threshold {
            self.m0_ack_causes[if now {0} else if quick {1} else {2}] += 1;
            if quick {
                self.quick_acks -= 1;
            }
            self.queue_ack();
        } else if self.delack_deadline.is_none() {
            let delay = if self.cfg.linux_parity {
                // Larger negotiated-in-lab receive ratio must not extend
                // sparse/tail delivery feedback beyond the original 40ms.
                self.ack_timeout.min(if self.cfg.middle_ack_ratio!=0{DELAYED_ACK}else{Duration::from_millis(200)})
            } else { DELAYED_ACK };
            self.delack_deadline = Some(self.now + delay);
        }
    }

    fn process_fin_transition(&mut self) {
        match self.state {
            State::Established => {
                self.state = State::CloseWait;
                self.signal_fin_recvd();
            }
            State::FinWait1 => {
                if self.fin_acked() {
                    self.state = State::TimeWait;
                    self.stop_rto();
                    self.start_time_wait();
                } else {
                    self.state = State::Closing;
                }
                self.signal_fin_recvd();
            }
            State::FinWait2 => {
                self.state = State::TimeWait;
                self.stop_rto();
                self.start_time_wait();
                self.signal_fin_recvd();
            }
            _ => {}
        }
    }

    // Here, in CLOSING and in LAST-ACK the peer's FIN is in, but its ACKs
    // still carry timestamps: without PAWS and TS.Recent, every echo we
    // send would be stale and the peer's RTT samples would keep growing.
    fn handle_close_wait(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        let Some(old_ack)=self.check_paws(seg) else {
            return self.take_outgoing();
        };
        if seg.has_flag(flags::ACK) && self.process_ack(seg,old_ack) {
            self.note_alive();
        }
        self.take_outgoing()
    }

    fn handle_closing(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        let Some(old_ack)=self.check_paws(seg) else {
            return self.take_outgoing();
        };
        // Data and the FIN may still be in flight (or not yet sent), so ACKs
        // here need the full treatment, not just a check for the FIN's.
        if seg.has_flag(flags::ACK) && self.process_ack(seg,old_ack) {
            self.note_alive();
        }
        if self.fin_acked() {
            self.state = State::TimeWait;
            self.stop_rto();
            self.start_time_wait();
        }
        // No ACK of our own: the peer's FIN is already in, and a
        // retransmission of it fails the sequence check, which ACKs it.
        // Answering every ACK would ping-pong with a peer doing the same.
        self.take_outgoing()
    }

    fn handle_last_ack(&mut self, seg: &Segment) -> Vec<Vec<u8>> {
        let Some(old_ack)=self.check_paws(seg) else {
            return self.take_outgoing();
        };
        if seg.has_flag(flags::ACK) && self.process_ack(seg,old_ack) {
            self.note_alive();
        }
        if self.fin_acked() {
            self.graceful_close = true;
            self.tear_down(State::Closed);
        }
        self.take_outgoing()
    }

    fn process_data(&mut self, seg: &Segment, promote:bool) -> bool {
        #[cfg(feature="m0_v4_probe")]
        let sample = if self.cfg.middle_sack_sample {
            let rb=self.recv_buf.as_ref().unwrap();
            let len=seg.payload.len() as u32;
            let choose=crate::v4_rust_tcp::m0_sack_sample_seq(seg.seq);
            Some((rb.m0_pruned(),choose.then(||(rb.m0_retained(seg.seq,len),rb.m0_right_edge()))))
        } else { None };
        let (n,ofo) = self
            .recv_buf
            .as_mut()
            .unwrap()
            .insert_sack(seg.seq, &seg.payload,promote);
        #[cfg(feature="m0_v4_probe")]
        if let Some((pruned,chosen))=sample {
            let rb=self.recv_buf.as_ref().unwrap();
            let now=self.now;
            if rb.m0_pruned()!=pruned {
                self.m0_sack_samples.retain(|&(seq,len,at,ts)|{
                    let retained=rb.m0_retained(seq,len);
                    if retained!=len { crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=evicted seq={} len={} tsval={} at={:?} retained={} age_us={}",v0=seq,v1=len,v2=ts,v3=now,v4=retained,v5=now.saturating_duration_since(at).as_micros()); }
                    retained==len
                });
            }
            if let Some((before,edge))=chosen {
                let seq=seg.seq;let len=seg.payload.len() as u32;
                if before!=len {
                    let retained=rb.m0_retained(seq,len);
                    let ts=get_timestamp(&seg.options).map_or(0,|(t,_)|t);
                    let trim=if seq_after(seq.wrapping_add(len),edge){seq.wrapping_add(len).wrapping_sub(edge).min(len)}else{0};
                    let track=retained==len && self.m0_sack_samples.len()<8;
                    crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=insert seq={} len={} tsval={} at={:?} before={} retained={} right_trim={} pruned_bytes={} tracked={} src={} dst={}",v0=seq,v1=len,v2=ts,v3=now,v4=before,v5=retained,v6=trim,v7=rb.m0_pruned()-pruned,v8=track,v9=seg.src_port,v10=seg.dst_port);
                    if track { self.m0_sack_samples.push((seq,len,now,ts)); }
                    else if retained==len { self.m0_sack_sample_skipped+=1; }
                }
            }
        }
        if !seg.payload.is_empty() {
            self.stats.data_segs_in += 1;
            self.stats.bytes_received += n as u64;
        }
        if n > 0 && self.cfg.autotune && !(self.cfg.linux_parity && self.ts_ok) {
            self.rcv_rtt_measure(seg);
        }

        let mut fin_ready = false;
        if self.fin_pending && self.pending_fin_seq == self.recv_buf.as_ref().unwrap().nxt() {
            self.recv_buf.as_mut().unwrap().bump_nxt(1);
            self.fin_pending = false;
            fin_ready = true;
        }
        if n > 0 {
            // Caller can poll [`read`]; no condvar in the synchronous model.
        }
        if fin_ready {
            self.process_fin_transition();
        }
        ofo
    }

    /// Time the round trip from the receiving end, for dynamic right-sizing:
    /// a connection that only receives has nothing of its own to time. With
    /// timestamps, a full-sized segment echoes the TSval of the ACK that
    /// let it be sent; without, the time to fill a window will do.
    fn rcv_rtt_measure(&mut self, seg: &Segment) {
        if self.ts_ok {
            // A short segment may have been held back by the application,
            // not the window, and its echo be older than the round trip.
            if let Some((_, ecr)) = (seg.payload.len() >= options::MIN_MSS as usize).then(|| get_timestamp(&seg.options)).flatten().filter(|&(_, ecr)| ecr != 0)
            {
                let ms = self.ts_now().wrapping_sub(ecr);
                // A wild echo reads as a huge (or negative) delay.
                if ms < 1 << 20 {
                    self.rcv_space
                        .measure_ts(Duration::from_millis(u64::from(ms)));
                }
            }
            return;
        }
        let nxt = self.recv_buf.as_ref().unwrap().nxt();
        let edge = self
            .rcv_adv
            .filter(|&adv| seq_after(adv, nxt))
            .unwrap_or(nxt);
        self.rcv_space.measure_window(nxt, edge, self.now);
    }

    /// Dynamic right-sizing, after a read: grow the receive buffer to what
    /// the application now reads per round trip calls for.
    fn rcv_space_adjust(&mut self) {
        let srtt = Some(self.rto.srtt()).filter(|d| !d.is_zero());
        let mss = self.cfg.mss.max(1) as usize;
        let want = if self.cfg.linux_parity {
            let rb = self.recv_buf.as_ref().unwrap();
            self.rcv_space.adjust_linux(self.now, rb.readable(), rb.ooo_span(), rb.retained_progress())
        } else { self.rcv_space.adjust(self.now, srtt, mss) };
        if let Some(want) = want { self.grow_recv(want); }
    }

    /// Grow the receive buffer towards `want` bytes, as far as the
    /// configured maximum, the advertisable window and the budget allow.
    fn grow_recv(&mut self, want: usize) {
        // Past what the negotiated window scale can advertise, a larger
        // buffer would never be filled.
        let advertisable = if self.wscale_ok {
            65535usize << self.rcv_wnd_shift
        } else {
            65535
        };
        let want = want.min(self.cfg.recv_max()).min(advertisable);
        let Some(cur) = self.recv_buf.as_ref().map(|rb| rb.limit()) else {
            return;
        };
        // Zero is no limit at all.
        if cur == 0 || want <= cur {
            return;
        }
        // Charged from the initial size up: after an idle spell, some of
        // the limit may be a window advertised before and no longer paid
        // for.
        let funded = self.cfg.recv_buf_size + self.rcv_grown;
        let got = self.reserve_growth(want - funded);
        self.rcv_grown += got;
        self.grown += got;
        let rb = self.recv_buf.as_mut().unwrap();
        rb.set_limit(cur.max(funded + got));
    }

    /// Take up to `want` bytes of growth from the budget, and from the
    /// share the connection is held to, if any.
    fn reserve_growth(&self, want: usize) -> usize {
        let Some(share) = self.budget_share.as_deref() else {
            return self.budget.reserve(want);
        };
        let allowed = share.reserve(want);
        let got = self.budget.reserve(allowed);
        share.release(allowed - got);
        got
    }

    /// Give `n` bytes of growth back.
    fn release_budget(&self, n: usize) {
        self.budget.release(n);
        if let Some(share) = self.budget_share.as_deref() {
            share.release(n);
        }
    }

    /// Hold the connection's buffer growth to `share` besides the budget
    /// every connection draws on. Set before any growth.
    #[cfg_attr(any(not(feature = "slirp"), target_family = "wasm"), allow(dead_code))]
    pub(crate) fn set_budget_share(&mut self, share: Arc<Budget>) {
        debug_assert_eq!(self.grown, 0);
        self.budget_share = Some(share);
    }

    #[cfg(test)]
    pub(crate) fn budget_share(&self) -> Option<&Arc<Budget>> {
        self.budget_share.as_ref()
    }

    /// Bring a receive limit left above what is paid for (after an idle
    /// spell gave its growth back) down as far as the window already
    /// advertised allows: that stays open, so the edge stands still until
    /// the peer has filled it, and the window reopens no wider than paid.
    fn settle_recv_limit(&mut self) {
        let funded = self.cfg.recv_buf_size + self.rcv_grown;
        let adv = self.rcv_adv;
        let Some(rb) = self.recv_buf.as_mut() else {
            return;
        };
        if rb.limit() <= funded {
            return;
        }
        let nxt = rb.nxt();
        let promised = adv
            .filter(|&a| seq_after(a, nxt))
            .map_or(0, |a| a.wrapping_sub(nxt) as usize);
        rb.set_limit(rb.limit().min(funded.max(promised + rb.readable())));
    }

    /// When an idle connection gives back what its buffers grew by: once
    /// nothing is buffered either way and no data has moved for an RTO (at
    /// least a second), as long as the window restart after idle takes to
    /// judge the path unknown again. Growth held by connections left open
    /// and idle would otherwise be lost to the rest for as long as they
    /// live, and a peer could open enough of them to take it all.
    fn idle_shed_deadline(&self) -> Option<Instant> {
        if self.grown == 0 || self.closed || !self.state.is_synchronized() {
            return None;
        }
        let sb = self.send_buf.as_ref()?;
        let rb = self.recv_buf.as_ref()?;
        if sb.pending() > 0 || sb.unacked() > 0 || rb.readable() > 0 || rb.has_ooo() {
            return None;
        }
        let last = match (self.last_data_sent, self.last_data_recv) {
            (Some(a), Some(b)) => a.max(b),
            (a, b) => a.or(b)?,
        };
        last.checked_add(self.rto.rto().max(IDLE_SHED_MIN))
    }

    /// Give back an idle connection's buffer growth (see
    /// [`idle_shed_deadline`](Self::idle_shed_deadline)). The send buffer
    /// is empty and goes straight back to its initial size; the receive
    /// buffer's limit settles as the window already advertised allows.
    /// Both grow again as the path calls for, the receiver's measure of
    /// what a round trip carries starting afresh.
    fn shed_idle_growth(&mut self) {
        if let Some(sb) = self.send_buf.as_mut() {
            sb.set_capacity(self.cfg.send_buf_size);
        }
        let grown = std::mem::take(&mut self.grown);
        self.release_budget(grown);
        self.rcv_grown = 0;
        self.settle_recv_limit();
        let arrived = self.recv_buf.as_ref().map_or(0, |rb| rb.retained_progress());
        self.rcv_space
            .restart(10 * self.cfg.mss.max(1) as usize, self.now, arrived);
    }

    /// Send-buffer auto-tuning after an ACK (Linux's `tcp_sndbuf_expand`):
    /// grow it to twice the congestion window, but only while it is what
    /// holds the sender back: the application found it full, and everything
    /// in it has been sent with room to spare in both windows. Against a
    /// peer that does not read, or a full cwnd, a larger buffer would only
    /// hold more data waiting. Less than a segment left unsent is the tail
    /// that sender SWS avoidance holds back, not a window's doing; nor is
    /// what waits on the pacer, which will go within the round trip.
    fn sndbuf_expand(&mut self) {
        if !self.cfg.autotune || !self.snd_nospace {
            return;
        }
        let cwnd = self.cc.cwnd();
        let sb = self.send_buf.as_ref().unwrap();
        if (sb.pending() >= self.mss as usize && self.pace_deadline.is_none())
            || sb.unacked() as u32 >= self.snd_wnd
            || self.in_flight() >= cwnd
        {
            return;
        }
        let want = if self.cfg.linux_parity && self.cc.as_bbr1().is_some() {
            autotune::sndbuf_target_with_factor(cwnd, self.mss as u32, 3)
        } else { autotune::sndbuf_target(cwnd, self.mss as u32) }.min(self.cfg.send_max());
        let cur = sb.capacity();
        if want <= cur {
            return;
        }
        let got = self.reserve_growth(want - cur);
        self.send_buf.as_mut().unwrap().set_capacity(cur + got);
        self.grown += got;
    }

    /// Put the buffers back to their initial sizes and return what they
    /// grew by to the budget.
    fn release_growth(&mut self) {
        if let Some(sb) = self.send_buf.as_mut() {
            sb.set_capacity(self.cfg.send_buf_size);
        }
        if let Some(rb) = self.recv_buf.as_mut() {
            rb.set_limit(self.cfg.recv_buf_size);
        }
        self.rcv_grown = 0;
        let grown = std::mem::take(&mut self.grown);
        self.release_budget(grown);
    }

    /// Apply the segment's window, per RFC 9293 §3.10.7.4: only from a
    /// segment no older than the one that last set it, so a reordered old
    /// segment cannot roll the window back. Returns true if it changed.
    fn update_send_window(&mut self, seg: &Segment) -> bool {
        if self.snd_wl.is_some_and(|(wl1, wl2)| seq_before(seg.seq, wl1) || (seg.seq == wl1 && seq_before(seg.ack, wl2)))
        {
            return false;
        }
        self.snd_wl = Some((seg.seq, seg.ack));
        let wnd = (seg.window as u32) << self.snd_wnd_shift;
        let changed = wnd != self.snd_wnd;
        self.set_snd_wnd(wnd);
        changed
    }

    fn set_snd_wnd(&mut self, wnd: u32) {
        let wnd_phase_changed = (self.snd_wnd == 0) != (wnd == 0) && self.state.is_synchronized();
        self.snd_wnd = wnd;
        self.max_snd_wnd = self.max_snd_wnd.max(wnd);
        if wnd_phase_changed {
            // Probe and ordinary backoff are independent. Keep existing
            // ordinary no-ACK count unless a cumulative ACK resets it below.
            // Rearm only an existing real RTO: a native pending head still
            // waits for its actual owner receipt.
            let old = self.rto.rto();
            if wnd == 0 { self.rto.clear_regular_backoff(); }
            else { self.rto.regular_timeout(self.retries); }
            if old != self.rto.rto() && self.rto_deadline.is_some() { self.start_rto(); }
        }
    }

    /// Process the ACK field. Returns false if the segment must be dropped
    /// without looking at its data or FIN.
    fn process_ack(&mut self, seg: &Segment, old_ack:bool) -> bool {
        let ack = seg.ack;
        let opts = &seg.options;
        let una = self.send_buf.as_ref().unwrap().una();
        let snd_nxt = self.send_buf.as_ref().unwrap().nxt();
        // RFC 9293 §3.10.7.4 drops a segment acknowledging what was never
        // sent, and RFC 5961 §5.2 one acknowledging further back than any
        // window the peer offered: neither can come from the peer, and a
        // blind attacker who guessed only the SEQ would get its payload in.
        let oldest = una.wrapping_sub(self.max_snd_wnd.min(1 << 30));
        if seq_after(ack, snd_nxt) || seq_before(ack, oldest) {
            self.queue_challenge_ack();
            return false;
        }
        // The segment is the peer's: past the sequence check, PAWS (which
        // every caller runs first) and this one. Only now do its CE mark
        // and CWR count. A blind attacker who guessed only a SEQ in the
        // window could otherwise have the connection report congestion
        // that never was, or stop reporting congestion that was. Before
        // the ACK is taken, so that what it lets go carries the echo.
        self.ecn.on_receive(seg, self.rx_ecn);
        // Linux parity: an ACK is network feedback, not an application
        // write or retransmission timer observing an idle producer. Do not
        // extend the app-limited bubble on every ACK before relay refill.
        if !self.cfg.linux_parity { self.check_app_limited(); }
        // The window comes first: the flush below must see this segment's.
        let wnd_changed = !old_ack && self.update_send_window(seg);
        let now = self.now;
        let ecr = self.ts_echo(seg);
        let flight = if self.cfg.linux_parity&&self.cc.as_bbr1().is_some(){self.score.admitted_pipe()}else{self.send_buf.as_ref().unwrap().unacked() as u32};
        let advanced = seq_after(ack, una);
        #[cfg(feature="m0_v4_probe")]
        if self.cfg.native_owner_turn&&crate::v4_rust_tcp::m0_trace_enabled(){
            crate::v4_rust_tcp::probe_record!("WBD_M0_RETRANS_TRACE event=ack_input seq={} ack={} src={} dst={} at={:?} timestamps={:?} sacks={:?} window={} una={} flight={}",v0=seg.seq,v1=ack,v2=seg.src_port,v3=seg.dst_port,v4=now,v5=get_timestamp(opts),v6=get_sack_blocks(opts),v7=seg.window,v8=una,v9=flight);
        }

        // The scoreboard: what this ACK says reached the receiver.
        self.score.begin_ack();
        let mut acked = 0;
        let mut d = Delivery::default();
        if advanced {
            acked = self.send_buf.as_mut().unwrap().acknowledge(ack);
            d = self.score.ack(ack, now, ecr);
        }
        let mut dsack = None;
        let mut sack_seen = false;
        if self.sack_ok {
            let blocks = get_sack_blocks(opts);
            if !blocks.is_empty() {
                sack_seen = true;
                // A D-SACK block that cannot be valid is left out
                // altogether, as Linux skips it: neither a D-SACK nor
                // SACK information.
                let shaped = dsack_block(&blocks, ack);
                dsack = shaped.filter(|&b| dsack_valid(b, snd_nxt));
                let rest = &blocks[shaped.is_some() as usize..];
                self.score.set_mss(u32::from(self.mss));
                d.merge(self.score.sack(rest, now, ecr));
            }
        }
        #[cfg(feature="m0_v4_probe")]
        if old_ack && seg.payload.is_empty() {
            self.m0_paws[11]+=(d.delivered>0) as u64;
            self.m0_paws[12]+=u64::from(d.delivered);
            self.m0_paws[13]+=u64::from(d.packets);
        }
        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
        if self.cfg.native_owner_turn {
            if let Some(head)=crate::v4_rust_tcp::head_trace::tx_ack(seg.src_port,seg.dst_port,ack){
                let after=self.send_buf.as_ref().unwrap().una();
                eprintln!("WBD_H2872_HEAD stage=ack_input head={} ack={} before={} after={} delivered={} ts={:?} wall_ns={}",head,ack,una,after,d.delivered,get_timestamp(opts),crate::v4_rust_tcp::head_trace::wall());
                crate::v4_rust_tcp::head_trace::tx_progress(head,after);
            }
        }
        // ECN feedback, before the rate sample, which counts what it
        // reports marked.
        let progress = advanced || d.delivered > 0;
        let delivered_now = d.delivered.max(acked);
        let ce_bytes = self
            .ecn
            .on_ack(seg, progress, delivered_now, self.mss as u32);
        if let Some(b) = ce_bytes {
            self.score.on_ce(u64::from(b));
        }
        // An MTU probe delivered, as sent: the path carries its size.
        if let Some(p) = self.mtu_probe.filter(|p| seq_after_eq(ack, p.end) || self.score.sacked_at(p.start))
        {
            self.mtu_probe = None;
            self.plpmtud.on_success(p.mtu, now);
            self.sync_mss();
        }
        let rs = self.score.rate_sample();
        self.stats.bytes_acked += u64::from(acked);
        if dsack.is_some() {
            self.stats.dsack_dups += 1;
        }
        if let Some(r) = rs.filter(|r| r.delivery_rate > 0) {
            self.stats.delivery_rate = Some((r.delivery_rate, r.is_app_limited));
        }
        if let Some(r) = self.score.ack_rtt() {
            self.pace_srtt = Some(self.pace_srtt.map_or(r, |s| (s * 7 + r) / 8));
        }

        // RFC 5681 §2: only an ACK of SND.UNA with data outstanding, no
        // payload or FIN, and the same window is a duplicate. A window
        // update is not a loss signal, and its window must be used. With
        // SACK, RFC 6675 §2 counts one that reports data not SACKed before
        // whatever its window: that is a segment arriving above a hole,
        // even at a receiver whose window moves as its application reads.
        //
        // Nor is an ACK of a zero window: it is what a probe draws, and
        // the receiver taking nothing says nothing about loss.
        let bare = seg.payload.is_empty() && !seg.has_flag(flags::FIN);
        let dup = !advanced
            && ack == una
            && una != snd_nxt
            && (!wnd_changed || d.delivered > 0)
            && self.snd_wnd > 0
            && bare;

        let mut rtt = None;
        if advanced {
            self.retries = 0;
            self.rto.clear_regular_backoff();
            self.recovery_probe = None;
            self.recovery_early_head = None;
            self.recovery_sack_progress = None;
            self.recovery_last_attempt = None;
            rtt = self.sample_rtt(seg, flight);
        }
        // A duplicate of the loss probe itself, SACK-less: both copies
        // arrived (RFC 8985 §7.4.2, case 2).
        let probe_dup = !advanced && !sack_seen && !wnd_changed && bare;
        self.tlp_on_ack(ack, dsack, probe_dup);
        self.recover_on_ack(AckEvent {
            ack,
            advanced,
            acked,
            d,
            dsack,
            dup,
            flight,
            ecr,
            rtt,
            rs,
            ce: ce_bytes.is_some(),
        });

        if self.snd_wnd > 0 && self.persist_deadline.is_some() && (advanced || wnd_changed) {
            self.stop_persist();
        }
        if advanced {
            if self.send_buf.as_ref().unwrap().unacked() == 0 || self.score.head_native_pending() {
                self.stop_rto();
            } else if self.score.head_sacked() {
                // The receiver would have acknowledged the first segment
                // had it kept it: it has dropped what it SACKed (reneged,
                // RFC 2018 §8). The RTO forgets the SACKs; let it fire a
                // moment from now, as Linux's tcp_check_sack_reneging does,
                // rather than a whole RTO, so a transient renege does not
                // draw a burst of retransmissions.
                let delay = (self.rto.srtt() / 2).max(RENEGE_DELAY);
                self.rto_deadline = Some(self.now + delay);
            } else {
                self.start_rto();
            }
        }

        self.flush_send_queue();
        // ACKs which deliver a SACKed tail but leave SND.UNA stuck can
        // keep ordinary recovery busy for seconds without a new RTO.
        if self.cfg.middle_recovery && !advanced && d.delivered>0 {
            self.recovery_sack_progress=Some(self.now);
            self.arm_early_region();
            self.tighten_pressure_probe();
        }
        if advanced {
            // RFC 8985 §7.2: on an ACK of new data, too.
            self.schedule_loss_probe();
            // After the flush, as Linux's tcp_check_space: only once what
            // the buffer held has gone out does it show whether it ran dry.
            self.sndbuf_expand();
        }
        true
    }

    /// TSecr of `seg`, if timestamps are on and it echoes one.
    fn ts_echo(&self, seg: &Segment) -> Option<u32> {
        if !self.ts_ok {
            return None;
        }
        get_timestamp(&seg.options)
            .map(|(_, ecr)| ecr)
            .filter(|&e| e != 0)
    }

    /// Loss detection, spurious-retransmission detection and the recovery
    /// state machine, for an ACK.
    fn recover_on_ack(&mut self, ev: AckEvent) {
        let AckEvent {
            ack,
            advanced,
            acked,
            d,
            dsack,
            dup,
            flight,
            ecr,
            rtt,
            rs,
            ce,
        } = ev;
        let mss = self.mss as u32;
        let model = self.cc.model_based();
        let lost_before = self.score.rate().lost();
        // RFC 6937's DeliveredData.
        let mut delivered = d.delivered;
        // Without SACK, each duplicate stands for a segment that left the
        // network, as Linux's Reno emulation counts it: the pipe shrinks by
        // a segment, which is Limited Transmit (RFC 3042) before recovery,
        // and what PRR counts as delivered during it.
        if !self.sack_ok {
            delivered = if dup {
                mss
            } else {
                acked.saturating_sub(self.reno_sacked).max(acked.min(mss))
            };
            if dup {
                self.dup_acks += 1;
                // After a timeout, duplicates count only once new data has
                // gone out past what it marked lost (F-RTO's, Linux's
                // tcp_process_loss): they report that new data arriving.
                let nxt = self.send_buf.as_ref().unwrap().nxt();
                if self.ca != LossState::Loss || seq_after(nxt, self.recover) {
                    let unacked = self.send_buf.as_ref().unwrap().unacked() as u32;
                    let holes = self.score.lost_bytes().max(mss);
                    self.reno_sacked = (self.reno_sacked + mss).min(unacked.saturating_sub(holes));
                }
            } else if advanced {
                self.dup_acks = 0;
                // The duplicates stood for segments this ACK covers, less
                // the one it was waiting for.
                self.reno_sacked = self.reno_sacked.saturating_sub(acked.saturating_sub(mss));
            }
        }

        // Was the response to a loss needless? A D-SACK for everything the
        // episode resent (RFC 3708), or the echo of a timestamp older than
        // its first retransmission (RFC 3522) says so; F-RTO (RFC 5682)
        // looks at the ACKs after a timeout.
        let was = self.ca;
        let mut undone = false;
        if self.undo.marker.is_some() {
            if dsack.is_some_and(|b| self.dsack_covers_retransmissions(b))
            {
                undone = self.undo_recovery(acked);
            }
            // Only the ACK of the retransmission itself tells: one that
            // advances SND.UNA short of it may echo an older segment, such
            // as one resent in an earlier episode and still outstanding.
            if !undone && advanced && self.undo.eifel_end.is_some_and(|end| seq_after_eq(ack, end))
            {
                let delayed = self.ca != LossState::Open
                    && matches!((ecr, self.undo.retrans_ts),
                        (Some(e), Some(ts)) if (e.wrapping_sub(ts) as i32) < 0);
                // A segment only delayed says nothing of the rest of the
                // flight. In fast recovery, as Linux's
                // tcp_try_undo_partial, undoing waits until no
                // retransmission is in flight and nothing is deemed lost:
                // the losses found alongside may well be real, and
                // declaring them in flight would leave them for the RTO.
                // Later ACKs are judged the same way.
                let wait = self.ca == LossState::Recovery
                    && (self.score.lost_bytes() > 0 || self.score.retrans_in_flight());
                if !(delayed && wait) {
                    self.undo.eifel_end = None;
                }
                if delayed && !wait {
                    undone = self.undo_recovery(acked);
                }
            }
        }
        let frto_was = self.frto;
        if !undone && self.ca == LossState::Loss && self.frto != Frto::Off {
            undone = self.frto_on_ack(ev);
        }
        if advanced && std::mem::take(&mut self.black_hole_undo) {
            self.undo_black_hole(acked);
        }

        let mut exiting = undone && was != LossState::Open;
        if advanced && self.ca != LossState::Open && self.recovered(ack) {
            // RFC 6675 §5: done once RecoveryPoint is acknowledged; without
            // SACK, only past it (RFC 6582 §3.2 step 1 and §4.1: segments
            // resent needlessly draw duplicates right at it).
            if model {
                self.cc.on_recovery_exit();
            } else if self.ca == LossState::Recovery {
                self.cc.set_cwnd(self.cc.ssthresh());
            }
            self.ca = LossState::Open;
            self.reno_sacked = 0;
            exiting = true;
        } else if advanced && self.ca == LossState::Recovery && !self.sack_ok {
            // A partial ACK (RFC 6582 §3.2 step 5): the segment it stops at
            // was lost too.
            self.score.mark_head_lost();
        }
        // A reduction for ECN is over once data sent after it began is
        // acknowledged: past its start, not up to it, as Linux has it, so
        // the CWR it sent has reached the receiver.
        if advanced && self.cwr_high.is_some_and(|h| seq_after(ack, h)) {
            self.cwr_high = None;
            if !model && self.ca == LossState::Open {
                self.cc.set_cwnd(self.cc.ssthresh());
            }
        }
        // ECN feedback: congestion, a round trip before any loss would
        // show it (RFC 3168 §6.1.2). Answered before growth, as Linux's
        // tcp_fastretrans_alert comes before tcp_cong_control.
        if ce {
            self.enter_cwr();
        }

        // Growth, outside fast recovery: in slow start after a timeout too.
        // Not on the ACK that undid a response: RFC 4015 step (9) has just
        // set cwnd for it. Nor during a reduction for ECN, which PRR runs.
        if advanced
            && self.ca != LossState::Recovery
            && !undone
            && !model
            && self.cwr_high.is_none()
        {
            let bytes = if self.sack_ok { d.delivered } else { acked };
            let use_ = self.cwnd_use(flight);
            let a = self.ack_info(bytes, use_, rtt, ack, rs, delivered, 0);
            self.cc.on_ack_packets(&a,d.packets);
            self.note_ss_exit(SlowStartExit::Delay, self.cc.cwnd());
        }
        // RFC 7661: what the path carried, sampled outside loss recovery
        // only, and forgotten once one is over (§4.2, §4.4.1).
        if exiting {
            self.pipe_ack.reset();
            self.nvp_since = None;
        } else if advanced && self.ca == LossState::Open {
            self.pipe_ack.on_ack(self.now, ack, self.rto.srtt());
            self.validate_cwnd();
        }
        // F-RTO step 2b sends up to two new segments (RFC 5682 §2.1).
        if frto_was != self.frto && matches!(self.frto, Frto::Second { .. }) && !model {
            let cap = self.in_flight().saturating_add(2 * mss);
            self.cc.set_cwnd(self.cc.cwnd().min(cap));
        }

        if self.sack_ok {
            self.rack_detect(dsack.is_some(), exiting);
        } else if dup && self.dup_acks == DUP_THRESH && self.ca == LossState::Open {
            // RFC 5681 §3.2: the third duplicate ACK.
            self.score.mark_head_lost();
        }
        if self.ca == LossState::Open && self.score.lost_bytes() > 0 {
            self.on_losses_found();
        }
        if self.ca == LossState::Recovery || (self.ca == LossState::Open && self.cwr_high.is_some())
        {
            self.prr_update(delivered);
        }
        // A model-based controller takes every ACK, once the losses it
        // revealed are known (as Linux runs BBR after tcp_fastretrans_alert).
        if model {
            self.feed_losses();
            let newly_lost = (self.score.rate().lost() - lost_before) as u32;
            if advanced || delivered > 0 || newly_lost > 0 {
                let bytes = if self.sack_ok { d.delivered } else { acked };
                let rs=if self.cfg.linux_parity {rs.map(|mut r|{r.lost=r.lost.saturating_add(u64::from(newly_lost));r})}else{rs};
                let mut a = self.ack_info(bytes, flight, rtt, ack, rs, delivered, newly_lost);
                a.ce = ce;
                self.cc.on_ack(&a);
                if self.cc.take_app_limited() {
                    self.score.mark_app_limited();
                }
            }
        }
    }

    /// What the controller is told of an ACK that delivered `bytes`
    /// (DeliveredData `delivered`, `newly_lost` marked lost on it).
    #[allow(clippy::too_many_arguments)]
    fn ack_info(
        &mut self,
        bytes: u32,
        flight: u32,
        rtt: Option<Duration>,
        ack: u32,
        rs: Option<RateSample>,
        delivered: u32,
        newly_lost: u32,
    ) -> Ack {
        Ack {
            now: self.now,
            bytes_acked: bytes,
            flight,
            rtt,
            ack,
            snd_nxt: self.send_buf.as_ref().unwrap().nxt(),
            rs,
            newly_acked: delivered,
            newly_lost,
            inflight: self.in_flight(),
            delivered: self.score.rate().delivered(),
            newest_rtt: self.score.ack_rtt(),
            cwnd_limited: std::mem::take(&mut self.cwnd_blocked),
            sack: self.sack_ok,
            ecn: self.ecn.active(),
            ce: false,
            delivered_ce: self.score.rate().delivered_ce(),
        }
    }

    /// Tell a model-based controller of each segment marked lost since
    /// last asked, with C.lost as it stood when that one was marked.
    fn feed_losses(&mut self) {
        let losses = self.score.take_losses();
        if losses.is_empty() {
            return;
        }
        let (total, delivered) = (self.score.rate().lost(), self.score.rate().delivered());
        let mut after: u64 = losses.iter().map(|&(_, len)| u64::from(len)).sum();
        for (tx, len) in losses {
            let total_lost = total - after + u64::from(len);
            after -= u64::from(len);
            self.cc.on_lost(&Lost {
                tx,
                len,
                total_lost,
                delivered,
            });
        }
    }

    /// Mark the connection application-limited if it has run out of data
    /// with room in the window and nothing to repair (draft-ietf-ccwg-bbr
    /// §4.1.2.4): delivery rate samples until what is in flight is
    /// delivered then show the application's pace, not the path's.
    fn check_app_limited(&mut self) {
        let Some(sb) = self.send_buf.as_ref() else {
            return;
        };
        if !self.state.is_synchronized() {
            return;
        }
        if sb.pending() < self.mss as usize
            && self.score.native_pending()==0
            && self.in_flight() < self.cc.cwnd()
            && self.score.lost_bytes() == 0
        {
            self.score.mark_app_limited();
        }
    }

    /// A loss response begins: keep what undoing it would restore (RFC
    /// 4015 step (0)). `timeout` if a retransmission timeout, not fast
    /// recovery.
    fn begin_undo(&mut self, timeout: bool) {
        self.cc.save_undo();
        let sb = self.send_buf.as_ref().unwrap();
        self.undo = Undo {
            marker: Some(sb.una()),
            pipe_prev: (sb.unacked() as u32).max(self.cc.ssthresh()),
            timeout,
            srtt_prev: self.rto.srtt() + 2 * CLOCK_TICK,
            rttvar_prev: self.rto.rttvar(),
            retrans_ts: None,
            eifel_end: None,
            retrans: Some(Vec::new()),
        };
    }

    /// Note a retransmission of `[seq, seq+len)` carrying `tsval`, for the
    /// episode's undo.
    fn note_retransmission(&mut self, seq: u32, len: u32, tsval: u32) {
        if self.ca == LossState::Open || self.undo.marker.is_none() {
            return;
        }
        let end = seq.wrapping_add(len);
        if self.undo.retrans_ts.is_none() {
            self.undo.retrans_ts = Some(tsval);
            self.undo.eifel_end = Some(end);
        }
        let Some(r) = self.undo.retrans.as_mut() else {
            return;
        };
        if let Some(last) = r.last_mut().filter(|last| last.1 == seq)
        {
            last.1 = end;
        } else if r.len() < MAX_UNDO_RANGES {
            r.push((seq, end));
        } else {
            self.undo.retrans = None;
        }
    }

    /// Take a D-SACK against what the episode retransmitted: true once
    /// every retransmission has been reported received twice, so none was
    /// needed (RFC 3708 §3). A D-SACK of data not retransmitted in the
    /// episode, which the network duplicated, counts for nothing.
    fn dsack_covers_retransmissions(&mut self, b: SackBlock) -> bool {
        let Some(marker) = self.undo.marker else {
            return false;
        };
        let Some(r) = self.undo.retrans.as_mut() else {
            return false;
        };
        if r.is_empty() || !seq_after(b.right, marker) {
            return false;
        }
        let before = r.len();
        let mut changed = false;
        let mut out = Vec::with_capacity(before + 1);
        for &(l, e) in r.iter() {
            if !seq_before(b.left, e) || !seq_after(b.right, l) {
                out.push((l, e));
                continue;
            }
            changed = true;
            if seq_before(l, b.left) {
                out.push((l, b.left));
            }
            if seq_after(e, b.right) {
                out.push((b.right, e));
            }
        }
        *r = out;
        changed && r.is_empty()
    }

    /// The loss response was spurious: put the window back, per RFC 4015
    /// steps (8) and (9), and return to the open state. `acked` is what the
    /// ACK acknowledged. Returns true.
    ///
    /// After a timeout, what it marked lost is unmarked, so new data goes
    /// out rather than go-back-N's needless retransmissions, and RACK marks
    /// anything really lost again (Linux's tcp_try_undo_loss). Fast
    /// recovery's losses stay marked (tcp_try_undo_recovery and
    /// tcp_try_undo_dsack): each was found on its own evidence, which one
    /// needless retransmission does not refute, and any left start a new
    /// episode, as Linux's do.
    fn undo_recovery(&mut self, acked: u32) -> bool {
        self.stats.undos += 1;
        if self.ca == LossState::Loss {
            self.score.unmark_lost();
        }
        let mss = self.mss as u32;
        // cwnd = FlightSize + min(bytes_acked, IW): no burst, and slow
        // start back to where ssthresh was.
        let cwnd = self.cc.cwnd().max(
            self.in_flight()
                .saturating_add(acked.min(initial_window(mss))),
        );
        let ssthresh = self.cc.ssthresh().max(self.undo.pipe_prev);
        self.cc.undo(cwnd, ssthresh);
        if self.undo.timeout {
            self.rto_adapt = Some((self.undo.srtt_prev, self.undo.rttvar_prev, self.recover));
        }
        self.undo.marker = None;
        self.ca = LossState::Open;
        self.frto = Frto::Off;
        self.reno_sacked = 0;
        self.retries = 0;
        self.rto.clear_regular_backoff();
        true
    }

    /// F-RTO's steps 2 and 3 (RFC 5682 §2.1, and §3.1 with SACK) for an
    /// ACK after a timeout. Returns true if it found the timeout spurious
    /// and undid it.
    fn frto_on_ack(&mut self, ev: AckEvent) -> bool {
        let mss = self.mss as u32;
        match self.frto {
            Frto::Off => false,
            Frto::First { head_end } => {
                if ev.advanced {
                    let sb = self.send_buf.as_ref().unwrap();
                    let rp = sb.nxt();
                    let room = self.snd_wnd > sb.unacked() as u32;
                    // 2a: the ACK covers RecoveryPoint, so it says nothing
                    // of data sent before the timeout; or it does not cover
                    // all of what the timeout resent. 2b needs new data to
                    // send, and room for it.
                    self.frto = if seq_after_eq(ev.ack, rp)
                        || seq_before(ev.ack, head_end)
                        || sb.pending() == 0
                        || !room
                    {
                        Frto::Off
                    } else {
                        Frto::Second { rp }
                    };
                } else if ev.dup && !self.sack_ok {
                    // 2a, without SACK: a duplicate.
                    self.frto = Frto::Off;
                }
                false
            }
            Frto::Second { rp } => {
                if !ev.advanced && !ev.dup {
                    return false;
                }
                // 3b: data sent before the timeout, and not resent, got
                // through after all. With SACK that has to lie below
                // RecoveryPoint, and nothing past it be acknowledged (3a).
                let spurious = if self.sack_ok {
                    let beyond =
                        seq_after(ev.ack, rp) || ev.d.max_end.is_some_and(|e| seq_after(e, rp));
                    !beyond && ev.d.orig_min_end.is_some_and(|e| seq_before_eq(e, rp))
                } else {
                    ev.advanced
                };
                if spurious {
                    return self.undo_recovery(ev.acked);
                }
                // 3a: the loss was real. Two round trips have passed since
                // the timeout, which a conventional sender would have
                // spent growing cwnd to three segments. The go-back-N
                // repair starts now, so `recover` covers the new data too:
                // duplicates its needless resends draw must not start fast
                // recovery once that new data is acknowledged (RFC 6582
                // §3.2 step 1).
                self.frto = Frto::Off;
                if !self.cc.model_based() {
                    self.cc.set_cwnd(self.cc.cwnd().min(3 * mss));
                }
                self.recover = self.send_buf.as_ref().unwrap().nxt();
                false
            }
        }
    }

    /// PRR (RFC 6937): after an ACK in fast recovery reporting `delivered`
    /// bytes, set cwnd so that what may be sent now keeps the flight on
    /// its way down to ssthresh in proportion to what is delivered, rather
    /// than falling silent for half a round trip and then bursting, as
    /// cwnd = ssthresh would; and once losses have taken the flight below
    /// ssthresh, lets it grow back no faster than slow start (PRR-SSRB).
    fn prr_update(&mut self, delivered: u32) {
        // BBR sets cwnd in recovery from its model.
        if self.cc.model_based() {
            return;
        }
        self.prr_delivered += u64::from(delivered);
        let pipe = self.in_flight();
        let mut sndcnt = prr_sndcnt(
            self.prr_delivered,
            self.prr_out,
            self.recover_fs,
            self.cc.ssthresh(),
            pipe,
            delivered,
            self.mss as u32,
        );
        // The fast retransmit goes at once, whatever the pipe (RFC 5681
        // §3.2 step 2, and Linux's PRR).
        if self.prr_out == 0 {
            sndcnt = sndcnt.max(self.mss as u32);
        }
        self.cc.set_cwnd(pipe.saturating_add(sndcnt));
    }

    /// Count `len` bytes sent, for PRR and pacing.
    #[inline]
    fn note_sent(&mut self, len: u32) {
        if self.cfg.native_owner_turn {self.native_credit=self.native_credit.saturating_sub(1);}
        if self.ca == LossState::Recovery || self.cwr_high.is_some() {
            self.prr_out += u64::from(len);
        }
        if self.pacing_on() {
            self.pace_credit -= f64::from(len);
        }
    }

    /// Whether an ACK up to `ack` ends the current recovery episode.
    fn recovered(&self, ack: u32) -> bool {
        if self.sack_ok {
            seq_after_eq(ack, self.recover)
        } else {
            seq_after(ack, self.recover)
        }
    }

    /// RACK (RFC 8985 §6.2 steps 4 and 5) after an ACK, or when the
    /// reordering timer fires: mark what is overdue lost, and time the rest.
    fn rack_detect(&mut self, dsack: bool, exiting: bool) {
        let recovering = self.ca != LossState::Open;
        let reo = self
            .score
            .reo_wnd(dsack, recovering, exiting, self.rto.srtt(),self.cfg.rack_keep_reo_window);
        let (_, wait) = self.score.detect_loss(self.now, reo);
        self.reo_deadline = wait.map(|w| self.now + w);
    }

    /// Enter fast recovery (RFC 6675 §5, RFC 5681 §3.2): something is
    /// deemed lost.
    fn enter_recovery(&mut self) {
        let sb = self.send_buf.as_ref().unwrap();
        let (flight, nxt) = (sb.unacked() as u32, sb.nxt());
        // A loss while the window is coming down for ECN is part of the
        // same congestion: the reduction goes on, not a second one on top
        // (Linux's tcp_enter_recovery in CWR). Nor would undoing the loss
        // response bring back what ECN took.
        let reducing = self.cwr_high.take().is_some() && !self.cc.model_based();
        self.begin_undo(false);
        if reducing {
            self.undo.pipe_prev = self.cc.ssthresh();
        } else {
            let flight_used = self.loss_flight(flight);
            let cwnd = self.cc.cwnd();
            self.cc.on_loss(flight_used);
            self.note_ss_exit(SlowStartExit::Loss, cwnd);
            // RFC 6937 §3's RecoverFS: the flight the reduction is spread
            // over.
            self.recover_fs = flight.max(1);
            self.prr_delivered = 0;
            self.prr_out = 0;
        }
        self.recover = nxt;
        self.ca = LossState::Recovery;
        self.stats.recoveries += 1;
        self.ecn.queue_cwr();
        // RFC 8985 §7.1: a probe of the flight this recovery repairs is
        // moot.
        self.tlp_end = None;
        self.pto_deadline = None;
    }

    /// ECN feedback reported congestion: reduce the window (RFC 3168
    /// §6.1.2), once per window of data and not during loss recovery,
    /// which has reduced it already. Nothing is resent, and nothing is to
    /// undo: a mark is never spurious. PRR brings the window down over the
    /// round trip, as in fast recovery (Linux's CWR state).
    ///
    /// By less than for a loss, in congestion avoidance: RFC 8511's
    /// Alternative Backoff with ECN (see `on_ecn`), which FreeBSD offers
    /// and Linux does not. Only an AQM marks, and it marks while the queue
    /// is still short: a cut by β from there leaves the link idle, for
    /// seconds on a long fat path, as a cut at a shallow buffer's overflow
    /// does. Against a queue marking at a fifth of the BDP it was worth a
    /// quarter more goodput, at the same queueing delay.
    ///
    /// A model-based controller answers from the ACK itself.
    fn enter_cwr(&mut self) {
        if self.ca != LossState::Open || self.cwr_high.is_some() {
            return;
        }
        let sb = self.send_buf.as_ref().unwrap();
        let (flight, nxt) = (sb.unacked() as u32, sb.nxt());
        self.cwr_high = Some(nxt);
        self.ecn.queue_cwr();
        if self.cc.model_based() {
            return;
        }
        self.stats.ecn_reductions += 1;
        let used = self.loss_flight(flight);
        let cwnd = self.cc.cwnd();
        self.cc.on_ecn(used);
        self.note_ss_exit(SlowStartExit::Ecn, cwnd);
        self.recover_fs = flight.max(1);
        self.prr_delivered = 0;
        self.prr_out = 0;
        self.undo.marker = None;
    }

    /// Note whether cwnd is validated (RFC 7661 §4.3): the non-validated
    /// phase begins when pipeACK falls below half of cwnd, and its time
    /// counts from then.
    fn validate_cwnd(&mut self) {
        let p = self.pipe_ack.value(self.now, self.rto.srtt());
        if cwv::non_validated(p, self.cc.cwnd()) {
            self.nvp_since.get_or_insert(self.now);
        } else {
            self.nvp_since = None;
        }
    }

    /// The flight a loss response is to be based on, for a loss found with
    /// `flight` bytes outstanding. In the non-validated phase cwnd is not
    /// what was in use: RFC 7661 §4.4.1 bases the response on
    /// max(pipeACK, LossFlightSize), and cwnd is brought down to that
    /// first, so the controller's cut starts from what the path carried.
    /// RFC 7661 also takes what was retransmitted off at the end of
    /// recovery; PRR has by then brought the flight down in step with what
    /// was delivered, which already leaves the losses out.
    fn loss_flight(&mut self, flight: u32) -> u32 {
        if self.cfg.linux_parity || self.nvp_since.is_none() || self.cc.model_based() {
            return flight;
        }
        let used = self
            .pipe_ack
            .value(self.now, self.rto.srtt())
            .unwrap_or(0)
            .max(flight);
        if self.cc.cwnd() > used {
            self.cc.set_cwnd(used);
        }
        self.nvp_since = None;
        used
    }

    /// Before new data goes out: a window unused for a while is cut back.
    /// After an idle spell of more than an RTO, halved per RTO down to the
    /// initial window, as Linux's `tcp_cwnd_restart` does (RFC 5681 §4.1,
    /// RFC 2861's decay); ssthresh keeps three quarters of it, so slow
    /// start regains what the pause took. Without that, or short of it,
    /// after RFC 7661's non-validated period: halved once per period
    /// (§4.4.3).
    fn restart_idle_window(&mut self) {
        // BBR restarts from idle by its own model (draft §5.4).
        if self.ca != LossState::Open || self.cc.model_based() {
            return;
        }
        let mss = self.mss as u32;
        let iw = initial_window(mss);
        let idle_from = self.last_data_sent.filter(|_| {
            self.cfg.slow_start_after_idle && self.send_buf.as_ref().unwrap().unacked() == 0
        });
        let rto = self.rto.rto();
        if let Some(t) = idle_from.filter(|&t| self.now.saturating_duration_since(t) > rto)
        {
            let cwnd = self.cc.cwnd();
            let restart = iw.min(cwnd);
            let ssthresh = self.cc.ssthresh().max(cwnd / 2 + cwnd / 4);
            let mut left = self.now.saturating_duration_since(t);
            let mut w = cwnd;
            while left > rto && w > restart {
                left -= rto;
                w >>= 1;
            }
            self.cc.restart(w.max(restart), ssthresh);
            self.pipe_ack.reset();
            self.nvp_since = None;
            // Once per spell.
            self.last_data_sent = Some(self.now);
            return;
        }
        self.validate_cwnd();
        let Some(mut since) = self.nvp_since else {
            return;
        };
        while self.now.saturating_duration_since(since) >= cwv::NVP {
            let cwnd = self.cc.cwnd();
            let ssthresh = self.cc.ssthresh().max(cwnd / 2 + cwnd / 4);
            self.cc.restart((cwnd / 2).max(iw).min(cwnd), ssthresh);
            since += cwv::NVP;
        }
        self.nvp_since = Some(since);
    }

    /// In fast recovery.
    #[cfg(test)]
    fn in_recovery(&self) -> bool {
        self.ca == LossState::Recovery
    }

    /// Take the RTT samples an ACK that advanced SND.UNA offers: the timed
    /// segment's (RFC 6298, Karn's algorithm), measured to the nanosecond,
    /// and failing that the timestamp echo, which with timestamps every
    /// such ACK carries (RFC 7323 §4.2) and which a retransmission cannot
    /// make ambiguous, since it carries a TSval of its own. `flight` is
    /// what was outstanding before the ACK. Returns the sample, if any.
    fn sample_rtt(&mut self, seg: &Segment, flight: u32) -> Option<Duration> {
        let timed = self.rto.timed_rtt(seg.ack, self.now);
        let rtt = timed.or_else(|| self.ts_echo_rtt(seg))?;
        // RFC 7323 Appendix G: a window of timestamps gives about one
        // sample per two segments, the ACKs of a delayed-ACK receiver.
        let per_window = if self.ts_ok && !self.cfg.linux_parity {
            flight.div_ceil(2 * self.mss as u32).max(1)
        } else {
            1
        };
        match self.rto_adapt {
            // RFC 4015 step (11): the first sample of data sent after a
            // spurious timeout makes the timer no less conservative than
            // it was before it.
            Some((srtt, rttvar, recover)) if seq_after(seg.ack, recover) => {
                self.rto.after_spurious_timeout(srtt, rttvar, rtt);
                self.rto_adapt = None;
            }
            _ if self.cfg.linux_parity => {
                let nxt = self.send_buf.as_ref().unwrap().nxt();
                self.rto.sample_linux(rtt, Some((seg.ack,nxt)));
            }
            _ => self.rto.sample_of(rtt, per_window),
        }
        self.score.rtt_sample(rtt, self.now);
        self.rtt_sampled = true;
        Some(rtt)
    }

    /// The round trip the timestamp echoed in `seg` has made, if it has
    /// one: at least its age in whole milliseconds, and less than one more.
    /// Rounded up, not down: a sample never reads shorter than the path.
    fn ts_echo_rtt(&self, seg: &Segment) -> Option<Duration> {
        let ecr = self.ts_echo(seg)?;
        // A wild echo reads as a huge (or negative) age.
        let age = self.ts_now().wrapping_sub(ecr);
        if age >= 1 << 20 {
            return None;
        }
        // The TSval was taken in the millisecond `age` before this one:
        // what has passed of this one belongs to the round trip too.
        let since = self.now.saturating_duration_since(self.ts_base);
        let into_ms = (since.as_nanos() % 1_000_000) as u64;
        Some(Duration::from_millis(u64::from(age)) + Duration::from_nanos(into_ms))
    }

    /// Bytes in flight: RFC 6675's pipe, less what a peer without SACK has
    /// reported leaving the network with duplicate ACKs.
    fn in_flight(&self) -> u32 {
        self.score.pipe().saturating_sub(self.reno_sacked)
    }

    /// Arm the loss probe timeout (RFC 8985 §7.2), or disarm it where a
    /// probe has no place: without SACK, during recovery, once anything is
    /// SACKed (the reordering timer's business), or with nothing out.
    fn schedule_loss_probe(&mut self) {
        self.pto_deadline = None;
        let Some(sb) = self.send_buf.as_ref() else {
            return;
        };
        if !self.sack_ok
            || self.ca != LossState::Open
            || self.score.sacked_segs() > 0
            || self.score.native_pending() != 0
            || sb.unacked() == 0
            || !self.state.is_synchronized()
        {
            return;
        }
        let srtt = self.rto.srtt();
        let pto = if srtt.is_zero() {
            DEFAULT_RTO
        } else if sb.unacked() <= self.mss as usize {
            // A lone segment's ACK may be delayed.
            srtt * 2 + TLP_MAX_ACK_DELAY
        } else {
            srtt * 2 + TLP_MIN_SLACK
        };
        let mut at = self.native_edt_tail.map_or(self.now,|t|t.max(self.now)) + pto;
        if let Some(rto) = self.rto_deadline.filter(|&rto| rto < at)
        {
            at = rto;
        }
        self.pto_deadline = Some(at);
    }

    /// The loss probe timeout expired (RFC 8985 §7.3): send one segment,
    /// new data if there is any, else the last one again, to draw the ACK
    /// that lets RACK see a tail loss, rather than wait for the RTO.
    fn on_loss_probe(&mut self) {
        self.pto_deadline = None;
        if self.score.native_pending()!=0{return;}
        let Some(sb) = self.send_buf.as_ref() else {
            return;
        };
        let (unacked, pending, una) = (sb.unacked() as u32, sb.pending(), sb.una());
        if unacked == 0 {
            return;
        }
        if self.tlp_end.is_none()
            && self.rtt_sampled
            && self.ca == LossState::Open
            && self.score.sacked_segs() == 0
            && self.snd_wnd > 0
            && self.state.is_synchronized()
        {
            let opts = self.segment_options();
            let room = self.payload_room(&opts);
            let rcv_room = self.snd_wnd.saturating_sub(unacked) as usize;
            let n = room.min(pending).min(rcv_room);
            if n > 0 {
                self.send_new(n, opts);
                self.tlp_retrans = false;
            } else if let Some((seq, len, fin)) = self.score.last(room as u32) {
                self.resend(seq, len, fin);
                self.tlp_retrans = true;
            }
            self.tlp_end = Some(self.send_buf.as_ref().unwrap().nxt());
            self.rtt_sampled = false;
        }
        // The RTO, not another probe, is the last resort.
        if seq_before(una, self.send_buf.as_ref().unwrap().nxt()) {
            self.start_rto();
        }
    }

    /// TLP recovery detection (RFC 8985 §7.4.2) for an ACK up to `ack`,
    /// carrying `dsack` if any; `probe_dup` if it is a duplicate without
    /// SACK blocks.
    fn tlp_on_ack(&mut self, ack: u32, dsack: Option<SackBlock>, probe_dup: bool) {
        let Some(end) = self.tlp_end else {
            return;
        };
        if seq_before(ack, end) {
            return;
        }
        if !self.tlp_retrans {
            self.tlp_end = None;
        } else if dsack.is_some_and(|b| seq_before(b.left, end) && seq_after_eq(b.right, end)) {
            // Case 1: the original and the probe both arrived.
            self.tlp_end = None;
        } else if seq_after(ack, end) {
            // The probe repaired a loss: respond to it as to any other.
            self.tlp_end = None;
            if self.ca == LossState::Open && !self.cc.model_based() && self.cwr_high.is_none() {
                let flight = self.send_buf.as_ref().unwrap().unacked() as u32;
                let flight = self.loss_flight(flight);
                self.cc.on_loss(flight);
                self.cc.set_cwnd(self.cc.ssthresh());
                self.undo.marker = None;
            }
        } else if probe_dup {
            // Case 2, from a receiver without D-SACK.
            self.tlp_end = None;
        }
    }

    /// The reordering timer expired (RFC 8985 §6.2 step 5): what it waited
    /// on is lost unless an ACK came first.
    fn on_reorder_timeout(&mut self) {
        self.reo_deadline = None;
        if !self.sack_ok || !self.state.is_synchronized() || self.send_buf.is_none() {
            return;
        }
        self.rack_detect(false, false);
        if self.ca == LossState::Open && self.score.lost_bytes() > 0 {
            self.on_losses_found();
        }
        if self.cc.model_based() {
            self.feed_losses();
        }
        if self.ca == LossState::Recovery {
            self.prr_update(0);
        }
        self.flush_send_queue();
        // A REO timer can be the first actual loss decision after a new
        // SACK. Do not wait for another ACK to start the early alarm.
        if self.cfg.middle_recovery && self.recovery_sack_progress.is_some_and(|at|
            self.now.saturating_duration_since(at)<=self.rto.srtt().max(CLOCK_TICK)) {
            self.arm_early_region();
        }
    }

    /// Send `[seq, seq+len)` again, or the FIN at `seq` if `fin`.
    fn resend(&mut self, seq: u32, len: u32, fin: bool) {
        let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
        let sb = self.send_buf.as_ref().unwrap();
        let una = sb.una();
        let payload_len=if fin{0}else{sb.data_at(seq,len as usize).len()};
        if !fin&&payload_len==0{return;}
        let len=if fin{1}else{payload_len as u32};
        // Resending the probe settles it: lost, and to its size unless
        // something sent before it was lost too, which says congestion.
        if let Some(p) = self.mtu_probe.as_mut() {
            if seq_before(seq, p.start) {
                p.others_lost = true;
            } else if seq_before(seq, p.end) {
                let p = *p;
                self.mtu_probe = None;
                if !p.others_lost {
                    self.plpmtud.on_failure(p.mtu, self.now);
                }
            }
        }
        let mut seg = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq,
            ack: rcv_nxt,
            flags: if fin {
                flags::FIN | flags::ACK
            } else {
                flags::ACK | if !self.cfg.middle_ack2_linux || (seq.wrapping_add(len)==sb.nxt()&&sb.pending()==0){flags::PSH}else{0}
            },
            window: self.rcv_window(),
            ..Default::default()
        };
        self.add_options(&mut seg);
        self.prepare_seg(&mut seg,!fin);
        let payload=if fin{&[][..]}else{self.send_buf.as_ref().unwrap().data_at(seq,payload_len)};
        // The sole DATA retry generation point. A zero window makes even
        // an RTO resend a probe; never mark probe/control or first-send DATA.
        if self.cfg.middle_retrans_marks && !fin && self.snd_wnd!=0 {
            self.outgoing_retrans.push(self.outgoing.len());
        }
        self.outgoing.push(seg.marshal_payload(payload));
        let tsval = self.ts_now();
        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
        if !fin&&self.cfg.native_owner_turn&&crate::v4_rust_tcp::head_trace::tx_data(self.cfg.local_port,self.cfg.remote_port,seq){
            eprintln!("WBD_H2872_HEAD stage=generate head={} seq={} len={} ts={:?} wall_ns={}",seq,seq,len,get_timestamp(&seg.options),crate::v4_rust_tcp::head_trace::wall());
        }
        #[cfg(feature="m0_v4_probe")]
        if !fin&&self.cfg.native_owner_turn&&crate::v4_rust_tcp::m0_trace_seq(seq){
            crate::v4_rust_tcp::probe_record!("WBD_M0_RETRANS_TRACE event=generate seq={} len={} src={} dst={} at={:?} book_at={:?} tsval={}",v0=seq,v1=len,v2=self.cfg.local_port,v3=self.cfg.remote_port,v4=Instant::now(),v5=self.now,v6=tsval);
        }
        #[cfg(feature="m0_v4_probe")]
        if !fin&&self.cfg.native_owner_turn&&crate::v4_rust_tcp::m0_sack_sample_enabled()
            &&crate::v4_rust_tcp::m0_sack_sample_seq(seq){
            crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=resend seq={} len={} src={} dst={} at={:?} tsval={}",v0=seq,v1=len,v2=self.cfg.local_port,v3=self.cfg.remote_port,v4=self.now,v5=tsval);
        }
        self.score.on_retransmit(seq, len, self.now, tsval);
        self.note_sent(len);
        self.stats.total_retrans += 1;
        if !fin {
            self.stats.data_segs_out += 1;
            self.stats.bytes_sent += u64::from(len);
            self.stats.bytes_retrans += u64::from(len);
        }
        self.note_retransmission(seq, len, tsval);
        self.last_data_sent = Some(self.now);
        // Karn's algorithm: no timing of a segment that went twice.
        self.rto.invalidate_timing();
        // Linux re-arms the RTO for the first segment only: re-arming it
        // for every retransmission would put off the timeout of a lost one
        // for as long as recovery goes on.
        if seq == una || self.rto_deadline.is_none() {
            self.start_rto();
        }
    }

    /// Resend what the scoreboard deems lost, lowest first, while the pipe
    /// has room (RFC 6675 §5 NextSeg rule 1, RFC 8985's retransmissions).
    fn retransmit_lost(&mut self) {
        // A zero window is the persist timer's and the RTO's to probe.
        // F-RTO holds retransmissions back until it knows the timeout was
        // not spurious (RFC 5682 §2.1 step 2b).
        if self.snd_wnd == 0
            || !self.state.is_synchronized()
            || self.frto != Frto::Off
            || self.score.lost_bytes() == 0
        {
            return;
        }
        loop {
            if self.in_flight() >= self.cc.cwnd() {
                self.cwnd_blocked = true;
                break;
            }
            let room = self.send_mss() as u32;
            let Some((seq, len, fin)) = self.score.next_lost(room) else {
                break;
            };
            // Nothing past the right edge but the first segment (Linux's
            // tcp_retransmit_skb): the receiver would drop it.
            let una = self.send_buf.as_ref().unwrap().una();
            if seq != una && !seq_before(seq, una.wrapping_add(self.snd_wnd)) {
                break;
            }
            if !self.pace_ready() {
                self.pace_wait();
                break;
            }
            self.resend(seq, len, fin);
        }
    }

    /// Send `n` bytes of new data as one segment carrying `opts`.
    fn send_new(&mut self, n: usize, opts: Vec<TcpOption>) {
        let len = self.send_buf.as_ref().unwrap().peek_unsent(n).len();
        if len == 0 {
            return;
        }
        let snd_nxt = self.send_buf.as_ref().unwrap().nxt();
        let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
        let mut seg = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq: snd_nxt,
            ack: rcv_nxt,
            flags: flags::ACK | if !self.cfg.middle_ack2_linux || self.send_buf.as_ref().unwrap().pending()==len {flags::PSH}else{0},
            window: self.rcv_window(),
            options: opts,
            ..Default::default()
        };
        self.prepare_seg(&mut seg, true);
        let wire = seg.marshal_payload(self.send_buf.as_ref().unwrap().peek_unsent(len));
        self.outgoing.push(wire);
        self.send_buf.as_mut().unwrap().advance_sent(len);
        let tsval = self.ts_now();
        #[cfg(feature="m0_v4_probe")]
        if self.cfg.middle_sack_sample&&crate::v4_rust_tcp::m0_sack_sample_seq(snd_nxt){
            crate::v4_rust_tcp::probe_record!("WBD_M0_SACK_SAMPLE event=send_new seq={} len={} src={} dst={} at={:?} tsval={}",v0=snd_nxt,v1=len,v2=self.cfg.local_port,v3=self.cfg.remote_port,v4=self.now,v5=tsval);
        }
        if self.cfg.native_owner_turn {self.score.reserve_native(snd_nxt,len as u32,self.now,tsval);}
        else {self.score.on_send(snd_nxt,len as u32,false,self.now,tsval);}
        self.note_sent(len as u32);
        self.stats.data_segs_out += 1;
        self.stats.bytes_sent += len as u64;
        self.last_data_sent = Some(self.now);
        // Answering the peer's data within a delayed ACK's time (Linux's
        // tcp_event_data_sent).
        if self
            .last_data_recv
            .is_some_and(|t| self.now.saturating_duration_since(t) < DELAYED_ACK)
        {
            self.pingpong = true;
        }
        if !self.cfg.native_owner_turn {
            self.rto.start_timing(snd_nxt,self.now);
            if self.rto_deadline.is_none(){self.start_rto();}
        }
    }

    pub(crate) fn native_edt_rate(&self,seq:u32,len:u32)->Option<(u64,Option<Instant>)>{
        if !self.cfg.native_owner_turn||!self.score.is_native_pending(seq,len){return None}
        self.pace_rate().map(|rate|(rate,self.native_edt_tail))
    }

    pub(crate) fn native_admit(&mut self,seq:u32,len:u32,now:Instant)->bool{
        self.native_admit_at(seq,len,now,None)
    }
    pub(crate) fn native_admit_at(&mut self,seq:u32,len:u32,now:Instant,edt:Option<Instant>)->bool{
        let send_at=edt.map_or(now,|t|t.max(now));
        if self.recovery_probe.is_some_and(|p|p.due.is_none() && (seq,len)==(p.seq,p.len) && send_at>=p.issued) {
                // This is the old retry, not new-data admission. Refresh
                // the owner alarm without changing the real RTO or RTT.
                let interval = self.recovery_wave_interval();
                self.recovery_probe.as_mut().unwrap().due = Some(send_at + interval);
                self.recovery_last_attempt=Some((seq,send_at));
                self.recovery_counts[4] += 1;
                return true;
        }
        if !self.cfg.native_owner_turn||!self.score.admit_native(seq,len,send_at){return false}
        if self.cfg.middle_recovery { self.recovery_first_bytes+=u64::from(len); }
        self.now=self.now.max(now);
        if let Some(t)=edt.filter(|&t|t>now){
            self.native_edt_tail=Some(self.native_edt_tail.map_or(t,|old|old.max(t)));
        }
        let timer_at=edt.map_or(self.now,|t|t.max(self.now));
        self.last_data_sent=Some(self.native_edt_tail.map_or(timer_at,|t|t.max(timer_at)));
        self.rto.start_timing(seq,timer_at);
        let first=self.rto_deadline.is_none();
        if first{self.start_rto();}
        let resume=(self.native_waiting&&self.score.native_pending_count()<32)||
            (self.fin_queued&&self.score.native_pending()==0&&self.send_buf.as_ref().is_some_and(|s|s.pending()==0));
        if resume{self.native_waiting=false;self.native_resume=Some(self.native_edt_tail.map_or(self.now,|t|t.max(self.now)));}
        let last=self.score.native_pending()==0;
        if last{
            // A local pending interval is not an independent pacing grant.
            // Keep unspent credit/debt, but anchor its next accrual at the
            // actual end of this native submission, not at generation.
            if self.cfg.native_feedback_mode==2 {self.pace_stamp=self.pace_stamp.max(now);}
            if self.native_source_dry { self.check_app_limited(); }
            self.schedule_loss_probe();
        }
        first||resume||last
    }

    fn flush_send_queue(&mut self) {
        self.native_resume=None;self.native_waiting=false;
        // Anything held back by pacing is looked at again now.
        self.pace_late = self
            .pace_deadline
            .take()
            .map_or(Duration::ZERO, |d| self.now.saturating_duration_since(d));
        let pending = self.send_buf.as_ref().unwrap().pending();
        if self.cc.model_based() && (pending > 0 || self.score.lost_bytes() > 0) {
            let idle = self.in_flight() == 0 && self.score.rate().is_app_limited();
            self.cc.on_transmit(self.now, idle);
        } else if let Some(t) = self.last_data_sent.filter(|_| pending > 0 && self.send_buf.as_ref().unwrap().unacked() == 0)
        {
            self.cc.on_tx_start(self.now, t);
        }
        // Lost data before new data: the receiver can deliver nothing past
        // the first hole until it is filled.
        self.retransmit_lost();
        if pending > 0 {
            self.restart_idle_window();
        }
        let mut sent_new = false;
        loop {
            let pending = self.send_buf.as_ref().unwrap().pending();
            if pending == 0 {
                break;
            }
            let cc_room = self.cc.cwnd().saturating_sub(self.in_flight());
            let unacked = self.send_buf.as_ref().unwrap().unacked() as u32;
            let rcv_room = self.snd_wnd.saturating_sub(unacked);
            let opts = self.segment_options();
            let room = self.payload_room(&opts);
            if (cc_room as usize) < pending.min(room) {
                self.cwnd_blocked = true;
            }
            if cc_room == 0 || rcv_room == 0 {
                break;
            }
            // H3300-C2 local owner pressure: cap NEW DATA flight only.
            // Loss repair above and TLP/RTO/FIN/ACK paths stay unchanged.
            // Count pending native DATA in original pipe, do not introduce
            // another pacing timer or a cwnd/BBR state mutation.
            let policy_room=self.h3300_new_data_room();
            if (policy_room as usize)<pending.min(room){break}
            let avail = cc_room.min(rcv_room).min(policy_room) as usize;
            if let Some((n, mtu)) = self.probe_due(&opts, room, pending, cc_room.min(policy_room), rcv_room) {
                if !self.pace_ready() {
                    self.pace_wait();
                    break;
                }
                let start = self.send_buf.as_ref().unwrap().nxt();
                self.send_new(n, opts);
                self.mtu_probe = Some(Probe {
                    start,
                    end: start.wrapping_add(n as u32),
                    mtu,
                    others_lost: false,
                });
                sent_new = true;
                continue;
            }
            let n = avail.min(room).min(pending);

            // Sender SWS avoidance (RFC 9293 §3.8.6.2.1): avoid tiny
            // segments. Once closing, nothing more will be written to
            // coalesce with, so send what there is. A full segment is what
            // fits beside this segment's options; against a peer whose
            // window never reaches one, half the largest window it has
            // offered is as good, or every send would wait for all data in
            // flight to be ACKed.
            //
            // Without Nagle a short segment still goes out if it is all
            // there is to send, as Linux's TCP_NODELAY has it: only the
            // application is holding it back, and more may be long coming.
            // One the window cuts short still waits, or a peer reading
            // slowly would be sent a trickle of tiny segments.
            let half_wnd = self.max_snd_wnd / 2;
            let big_enough = n >= room
                || (half_wnd > 0 && n >= half_wnd as usize)
                || (self.cfg.nodelay && n == pending);
            // Nagle waits on data in flight, not on the SYN-ACK a Fast Open
            // server answers before the handshake completes.
            let syn = usize::from(self.state == State::SynReceived);
            let in_flight = self.send_buf.as_ref().unwrap().unacked() > syn;
            let hold = if self.cfg.linux_parity && !self.cfg.nodelay && n == pending {
                !big_enough && in_flight && self.snd_small_end.is_some_and(|end| {
                    let sb = self.send_buf.as_ref().unwrap();
                    seq_after(end,sb.una()) && !seq_after(end,sb.nxt())
                })
            } else { !big_enough && in_flight };
            if hold && !self.fin_queued { break; }
            if !self.pace_ready() {
                self.pace_wait();
                break;
            }
            self.send_new(n, opts);
            if self.cfg.linux_parity && n < room {
                self.snd_small_end = Some(self.send_buf.as_ref().unwrap().nxt());
            }
            sent_new = true;
        }

        if self.fin_queued
            && self.score.native_pending()==0
            && self.send_buf.as_ref().unwrap().pending() == 0
            && matches!(
                self.state,
                State::FinWait1 | State::Closing | State::LastAck
            )
        {
            // The FIN takes a sequence number, so it needs a byte of window
            // like data does. Past the right edge, every later segment from
            // us would carry an out-of-window SEQ and have its ACK ignored.
            let unacked = self.send_buf.as_ref().unwrap().unacked() as u32;
            if let Some(t)=self.native_edt_tail.filter(|&t|t>self.now){
                self.pace_deadline=Some(t);
            }else if self.snd_wnd > unacked {
                self.queue_fin();
                sent_new = true;
            } else if unacked == 0 && self.persist_deadline.is_none() {
                self.start_persist();
            }
        }

        // Zero-window probing.
        if self
            .send_buf
            .as_ref()
            .map(|s| s.pending() > 0)
            .unwrap_or(false)
            && self.snd_wnd == 0
            && self.persist_deadline.is_none()
        {
            self.start_persist();
        }
        if sent_new {
            // RFC 8985 §7.2: after new data goes out.
            self.schedule_loss_probe();
        }
        self.cwnd_validate();
        self.update_chrono();
    }

    /// Note what the sender is limited by now, for [`info`](Self::info)'s
    /// times, as Linux's tcp_chrono does: after each chance to send.
    fn update_chrono(&mut self) {
        let sb = self.send_buf.as_ref().unwrap();
        let (pending, unacked) = (sb.pending(), sb.unacked() as u32);
        let c = if pending == 0 && unacked == 0 {
            Chrono::Idle
        } else if pending > 0
            && (self.snd_wnd.saturating_sub(unacked) as usize) < pending.min(self.mss as usize)
        {
            Chrono::RwndLimited
        } else if pending == 0 && self.snd_nospace {
            Chrono::SndbufLimited
        } else {
            Chrono::Busy
        };
        self.chrono.set(c, self.now);
    }

    /// Note, after sending what may be sent, whether cwnd held anything
    /// back (Linux's tcp_cwnd_validate; see `is_cwnd_limited`).
    fn cwnd_validate(&mut self) {
        let sb = self.send_buf.as_ref().unwrap();
        let (una, nxt, unacked) = (sb.una(), sb.nxt(), sb.unacked() as u32);
        let waiting = sb.pending() > 0 || self.score.lost_bytes() > 0;
        let limited = waiting && self.in_flight().saturating_add(self.mss as u32) > self.cc.cwnd();
        if !seq_before(una, self.cwnd_usage_seq)
            || limited
            || (!self.is_cwnd_limited && unacked > self.max_flight)
        {
            self.is_cwnd_limited = limited;
            self.max_flight = unacked;
            self.cwnd_usage_seq = nxt;
        }
    }

    /// The flight a controller is to judge cwnd's use by, for an ACK that
    /// found `flight` outstanding: cwnd itself if it held data back this
    /// window, else the most the window had out.
    fn cwnd_use(&self, flight: u32) -> u32 {
        if self.is_cwnd_limited {
            flight.max(self.cc.cwnd())
        } else {
            flight.max(self.max_flight)
        }
    }

    // --- Pacing ---------------------------------------------------------------

    /// Whether sending is paced: as configured, and always for a
    /// controller that sets a pacing rate of its own (BBR).
    fn pacing_on(&self) -> bool {
        self.cfg.pacing || self.cc.model_based()
    }

    /// The pacing rate in bytes per second, if pacing: the controller's,
    /// or else Linux's (`tcp_update_pacing_rate`): cwnd (or what is
    /// outstanding, if more) per SRTT, doubled while cwnd is under half
    /// of ssthresh so slow start can still double it each round trip, and
    /// 1.2 times after, a little ahead of the ACK clock. None before a
    /// round trip has been measured: there is nothing to pace by. See
    /// `pace_srtt` for the round trip.
    fn pace_rate(&self) -> Option<u64> {
        if !self.pacing_on() {
            return None;
        }
        if let Some(r) = self.cc.pacing_rate() {
            return Some(r.max(1).min(self.cfg.native_pace_ceiling.unwrap_or(u64::MAX)));
        }
        let srtt = if self.cfg.linux_parity { self.rto.srtt() } else { self.pace_srtt.unwrap_or_else(|| self.rto.srtt()) };
        if srtt.is_zero() {
            return None;
        }
        let unacked = self.send_buf.as_ref().map_or(0, |s| s.unacked() as u32);
        let cwnd = self.cc.cwnd().max(unacked);
        let gain = if self.cc.cwnd() < self.cc.ssthresh() / 2 {
            2.0
        } else {
            1.2
        };
        Some(((f64::from(cwnd) * gain / srtt.as_secs_f64()) as u64).max(1).min(self.cfg.native_pace_ceiling.unwrap_or(u64::MAX)))
    }

    /// What pacing sends at a time: a millisecond's worth at `rate`, and at
    /// least two segments, as Linux's TSO autosizing (`sk_pacing_shift`)
    /// has it. Not capped at 64 KB as it is there: the timer that releases
    /// the next quantum fires no sooner than a millisecond later (see the
    /// drivers' alarm), and a smaller quantum would cap the rate.
    fn pace_quantum(&self, rate: u64) -> f64 {
        let quantum = (rate as f64 / 1000.0).max(2.0 * f64::from(self.mss));
        if self.cfg.native_bounded_pacing { quantum.min(f64::from(self.cfg.native_pace_quantum_mss) * f64::from(self.mss)) } else { quantum }
    }

    /// Whether pacing lets a segment go now. The credit grows at the
    /// pacing rate to two quanta, and more by what the pacing timer was
    /// late (up to a round trip): data held back that long would have been
    /// sent had the timer been on time, and a host whose timers slip by a
    /// few milliseconds would otherwise pace a slow flow at a fraction of
    /// its rate. A sender idle for a while may burst two quanta, no more.
    fn pace_ready(&mut self) -> bool {
        // Only this flow waits for its previously accepted short train.
        // Credit accrues at the original rate; no second rate decision.
        if self.native_edt_tail.is_some_and(|t|t>self.now){return false}
        if self.cfg.native_owner_turn && self.native_credit==0 {
            if self.score.native_pending_count()!=0{self.native_waiting=true;}else{self.native_resume=Some(self.now);}
            return false;
        }
        let Some(rate) = self.pace_rate() else {
            return true;
        };
        let late = self
            .pace_late
            .min(self.pace_srtt.unwrap_or_else(|| self.rto.srtt()));
        let cap = 2.0 * self.pace_quantum(rate) + if self.cfg.native_bounded_pacing {0.0} else {rate as f64 * late.as_secs_f64()};
        let dt = self.now.saturating_duration_since(self.pace_stamp);
        self.pace_stamp = self.now;
        self.pace_credit = (self.pace_credit + rate as f64 * dt.as_secs_f64()).min(cap);
        self.pace_credit > 0.0
    }

    /// Pacing holds data back: send again once a quantum has built up.
    fn pace_wait(&mut self) {
        if let Some(t)=self.native_edt_tail.filter(|&t|t>self.now){self.pace_deadline=Some(t);return}
        if self.cfg.native_owner_turn && self.native_credit==0{return;}
        let Some(rate) = self.pace_rate() else {
            return;
        };
        let need = (self.pace_quantum(rate) - self.pace_credit).max(0.0);
        self.pace_deadline = Some(self.now + Duration::from_secs_f64(need / rate as f64));
    }

    // --- Timers (synchronous, deadline-based) -----------------------------

    fn start_rto(&mut self) {
        let at=if self.native_edt_tail.is_some_and(|t|t>self.now){
            self.score.head_send_at().map_or(self.now,|t|t.max(self.now))
        }else{self.now};
        self.rto_deadline = Some(at + self.rto.rto());
    }

    fn stop_rto(&mut self) {
        self.rto_deadline = None;
    }

    fn start_persist(&mut self) {
        if self.persist_backoff == Duration::ZERO {
            self.persist_backoff = self.rto.rto();
        }
        self.persist_deadline = Some(self.now + self.persist_backoff);
    }

    fn stop_persist(&mut self) {
        self.persist_deadline = None;
        self.persist_backoff = Duration::ZERO;
    }

    fn start_time_wait(&mut self) {
        self.stop_keepalive();
        self.stop_persist();
        self.release_buffers();
        self.time_wait_deadline = Some(self.now + self.cfg.time_wait);
    }

    fn restart_time_wait(&mut self) {
        if self.time_wait_deadline.is_some() {
            self.time_wait_deadline = Some(self.now + self.cfg.time_wait);
        }
    }

    /// Whether `seg`, arriving at this connection, is a new connection's SYN
    /// that may take over its 4-tuple. True only in TIME-WAIT, for a bare SYN
    /// numbered beyond anything the old connection used (RFC 9293 §3.10.7.4
    /// and RFC 6191; Linux's `tcp_timewait_state_process`): nothing of the
    /// old connection can then be mistaken for the new one's. When both
    /// connections use timestamps, the SYN's TSval decides instead, as RFC
    /// 6191 §2 asks: one older than TS.Recent is an old duplicate (PAWS)
    /// whatever its sequence number, and a newer one is safe even with a
    /// lower ISN. The caller drops this `Conn` and handles the SYN as for a
    /// fresh connection.
    pub fn accepts_new_syn(&self, seg: &Segment) -> bool {
        if self.state != State::TimeWait
            || !seg.has_flag(flags::SYN)
            || seg.has_flag(flags::ACK)
            || seg.has_flag(flags::RST)
        {
            return false;
        }
        let Some(rb) = self.recv_buf.as_ref() else {
            return false;
        };
        let seq_newer = seq_after(seg.seq, rb.nxt());
        // ts_ok: the old connection used timestamps, and the new one will
        // too if its SYN offers them (we have them enabled).
        let ts_val = get_timestamp(&seg.options)
            .filter(|_| self.ts_ok)
            .map(|(v, _)| v);
        match ts_val {
            Some(v) => match (v.wrapping_sub(self.ts_recent) as i32).signum() {
                1 => true,
                0 => seq_newer,
                _ => false,
            },
            None => seq_newer,
        }
    }

    fn start_keepalive(&mut self) {
        self.stop_keepalive();
        self.keepalive_deadline = Some(self.now + self.cfg.keepalive_idle);
    }

    fn stop_keepalive(&mut self) {
        self.keepalive_deadline = None;
    }

    /// When the earliest pending timer comes due: the next time
    /// [`tick`](Self::tick) has something to do. `None` if no timer is
    /// running. It moves with every call that sends or takes in a segment
    /// (sending data arms the retransmission timer, taking in data may arm
    /// the delayed ACK), so a driver reads it again after each.
    ///
    /// A deadline already past is due now.
    pub fn next_deadline(&self) -> Option<Instant> {
        // Exactly the timers tick() acts on, under the same conditions: a
        // deadline it would leave in place would have its driver spin.
        let live = !self.closed && self.state != State::Closed;
        let mut next = self.time_wait_deadline;
        let mut consider = |d: Option<Instant>| {
            if let Some(d) = d {
                next = Some(next.map_or(d, |n| n.min(d)));
            }
        };
        if live {
            consider(self.recovery_probe.and_then(|p| p.due));
            consider(self.reo_deadline);
            consider(self.pto_deadline);
            consider(self.pace_deadline);
            consider(self.native_resume);
            consider(self.rto_deadline);
            consider(self.persist_deadline);
            consider(self.keepalive_deadline);
            consider(self.delack_deadline);
            consider(self.idle_shed_deadline());
        }
        consider(self.fin_wait2_deadline());
        next
    }

    /// When a released connection in FIN-WAIT-2 is reset for the peer's
    /// silence (see [`ConnConfig::fin_wait2_timeout`]).
    fn fin_wait2_deadline(&self) -> Option<Instant> {
        if self.state != State::FinWait2 {
            return None;
        }
        let released = self.released?;
        let t = self.cfg.fin_wait2_timeout?;
        released.max(self.last_recv).checked_add(t)
    }

    /// Drive any expired timers, and return the segments they produce.
    ///
    /// Call it once [`next_deadline`](Self::next_deadline) has passed. It
    /// is harmless to call it early or more often: a timer runs only once
    /// due. Each fires late by however late it is called, which is what a
    /// fixed polling interval costs: a retransmission or a delayed ACK
    /// waits for the next poll.
    pub fn tick(&mut self) -> Vec<Vec<u8>> {
        let now = self.clock();

        let live = !self.closed && self.state != State::Closed;
        // Before timers that may send (draft-ietf-ccwg-bbr §4.1.2.4).
        if live
            && (!self.cfg.native_owner_turn || self.native_source_dry)
            && [
                self.recovery_probe.and_then(|p| p.due),
                self.reo_deadline,
                self.pto_deadline,
                self.rto_deadline,
                self.pace_deadline,
                self.native_resume,
            ]
            .iter()
            .any(|d| d.is_some_and(|d| now >= d))
        {
            self.check_app_limited();
        }
        // RACK's reordering timer and the loss probe, ahead of the RTO:
        // what they send restarts it, and then it has nothing to do.
        if self.reo_deadline.is_some_and(|d| now >= d)
            && live
        {
            self.on_reorder_timeout();
        }
        if self.pto_deadline.is_some_and(|d| now >= d)
            && live
        {
            self.on_loss_probe();
        }
        // Pacing released what it held back (the flush takes the deadline,
        // and how late it is).
        if self.pace_deadline.is_some_and(|d| now >= d) || self.native_resume.is_some_and(|d|now>=d)
        {
            if live && self.state.is_synchronized() && self.send_buf.is_some() {
                self.flush_send_queue();
            } else {
                self.pace_deadline = None;self.native_resume=None;
            }
        }
        if live && self.recovery_probe.and_then(|p| p.due).is_some_and(|t| now >= t) {
            self.on_recovery_probe();
        }
        // RTO.
        if self.rto_deadline.is_some_and(|d| now >= d)
            && !self.closed
            && self.state != State::Closed
        {
            self.on_rto_timeout();
        }
        // Persist.
        if self.persist_deadline.is_some_and(|d| now >= d)
            && !self.closed
            && self.state != State::Closed
        {
            self.on_persist_timeout();
        }
        // TIME-WAIT.
        if self.time_wait_deadline.is_some_and(|d| now >= d)
        {
            self.time_wait_deadline = None;
            self.state = State::Closed;
            self.closed = true;
            self.graceful_close = true;
            self.release_buffers();
        }
        // FIN-WAIT-2: the peer has gone quiet without closing, and nothing
        // on our side is waiting for what it might still send. Quiet since
        // the release, that is: before it, a half-closed application was
        // still reading, and the peer was free to take its time.
        if self.fin_wait2_deadline().is_some_and(|d| now >= d) {
            let rst = self.abort();
            let base=self.outgoing.len();
            self.outgoing.extend(rst);
            let marks = std::mem::take(&mut self.last_marks);
            self.outgoing_ecn.extend(marks);
            self.outgoing_retrans.extend(std::mem::take(&mut self.last_retrans).into_iter().map(|i|base+i));
        }
        // Keepalive.
        if self.keepalive_deadline.is_some_and(|d| now >= d)
            && !self.closed
            && self.state != State::Closed
        {
            self.on_keepalive();
        }
        if self.idle_shed_deadline().is_some_and(|d| now >= d) {
            self.shed_idle_growth();
        }
        // Delayed ACK, last: anything the timers above sent carried it.
        if self.delack_deadline.is_some_and(|d| now >= d)
            && !self.closed
            && self.state != State::Closed
        {
            self.delack_deadline = None;
            // The answer the ACK was waiting to ride on did not come in
            // time: not a request/response exchange after all (Linux's
            // tcp_delack_timer_handler).
            if self.cfg.linux_parity && self.sack_ack_pending == 0 && !self.sack_tail_due {
                self.ack_timeout = if self.pingpong { DELAYED_ACK }
                    else { (self.ack_timeout * 2).min(self.rto.rto()).max(DELAYED_ACK) };
            }
            self.pingpong = false;
            self.m0_ack_causes[3] += 1;
            #[cfg(feature="m0_v4_probe")]
            if self.sack_tail_due { self.m0_sack_merge[6]+=1; }
            if self.sack_ack_pending>0 {
                #[cfg(feature="m0_v4_probe")]
                { self.m0_sack_merge[3]+=1; }
                self.sack_ack_pending-=1;
            }
            self.queue_ack();
        }

        self.take_outgoing()
    }

    // Observe a persistent DATA hole before the next RTO. One alarm
    // per unchanged head, anchored to the first qualifying ACK, not
    // re-registered by every subsequent SACK or ordinary retransmit.
    fn arm_early_region(&mut self) {
        if !self.cfg.middle_recovery || self.recovery_probe.is_some()
            || self.ca==LossState::Open || self.frto!=Frto::Off
            || !self.state.is_synchronized() || !self.score.recovery_head_evidence()
            || self.score.sacked_bytes()<(if self.recovery_h2931 {self.mss.saturating_mul(32) as u32}else{u32::from(self.mss)*8}) {return}
        let Some((seq,len,false))=self.score.head(self.send_mss() as u32) else{return};
        if self.recovery_early_head==Some(seq) || self.snd_wnd<len || !self.recovery_budget_allows(len) {return}
        let delay=self.recovery_head_delay();
        let due=self.now+delay;
        if !self.rto_deadline.is_some_and(|d|d>due){return}
        self.recovery_early_head=Some(seq);
        self.recovery_probe=Some(RecoveryProbe{seq,len,issued:self.now,due:Some(due),remaining:8});
        self.recovery_early_armed+=1;
        self.recovery_counts[3]+=1;
    }

    // A large delivered tail is blocked behind the first hole. Spend the
    // extra-repair budget on latency of that hole, not on every loss.
    // Early duplicates are intentional; subsequent waves still wait for
    // the existing native owner attempt and base interval.
    fn recovery_head_delay(&self)->Duration {
        let rtt=self.rto.srtt();
        let divisor=if self.recovery_h2931 {
            // Preserve historical u16 saturation, not the nominal 256 MSS value.
            if self.score.sacked_bytes()>=self.mss.saturating_mul(256) as u32 {4}else{2}
        } else if self.score.sacked_bytes()>=u32::from(self.mss)*64 {16}else{8};
        (rtt/divisor).max(CLOCK_TICK)
    }

    // When SACKed data alone occupies most of the advertised window,
    // the missing head is the system-wide throughput bottleneck. Give
    // its existing timer a shorter retry cadence, not extra new-data
    // credit. The original RTO and per-head wave count stay unchanged.
    fn recovery_window_pressure(&self)->bool {
        self.cfg.middle_recovery && self.ca==LossState::Recovery
            && self.frto==Frto::Off && self.snd_wnd!=0
            && self.score.sacked_bytes()>=(if self.recovery_h2931 {self.mss.saturating_mul(256) as u32}else{u32::from(self.mss)*64})
            && u64::from(self.score.sacked_bytes())*4>=u64::from(self.snd_wnd)*3
    }
    fn recovery_wave_interval(&self)->Duration {
        if self.recovery_window_pressure(){(self.rto.srtt()/(if self.recovery_h2931{4}else{16})).max(CLOCK_TICK)}
        else{((self.rto.srtt()+(self.rto.rttvar()*4).max(super::rto::MIN_RTO))/2).max(CLOCK_TICK)}
    }
    // Newly delivered SACK data can cross the pressure threshold after
    // an owner attempt already scheduled a normal wave. Only shorten
    // that existing alarm, anchored to the matched attempt, never rearm
    // an exhausted head or slide the deadline on each ACK.
    fn tighten_pressure_probe(&mut self){
        if !self.recovery_window_pressure(){return}
        let Some((seq,at))=self.recovery_last_attempt else{return};
        let target=(at+self.recovery_wave_interval()).max(self.now);
        if let Some(p)=self.recovery_probe.as_mut().filter(|p|p.seq==seq&&at>=p.issued){
            if let Some(due)=p.due.as_mut(){
                if target<*due{*due=target;self.recovery_pressure_counts[0]+=1;}
            }
        }
    }

    fn recovery_budget_allows(&self,len:u32)->bool {
        self.recovery_extra_bytes.saturating_add(u64::from(len))<=self.recovery_first_bytes/10
    }

    fn recovery_extra_resend(&mut self,seq:u32,len:u32)->bool {
        if !self.recovery_budget_allows(len) {return false}
        let before=self.stats.bytes_retrans;
        self.resend(seq,len,false);
        let generated=self.stats.bytes_retrans-before;
        self.recovery_extra_bytes+=generated;
        generated!=0
    }

    // A real new SACK without cumulative advancement is forward progress,
    // not a dead path. Give a recent actual owner attempt its feedback
    // turn, or spend incremental credit on the known oldest hole instead
    // of immediately entering BBR timeout loss. Consume the witness: no
    // fresh delivery means the ordinary estimator RTO remains authoritative.
    fn recovery_progress_rto(&mut self)->bool {
        if !self.cfg.middle_recovery || !self.state.is_synchronized()
            || self.ca==LossState::Open || self.frto!=Frto::Off || !self.sack_ok
            || !self.score.recovery_head_evidence() || self.score.sacked_bytes()==0 {return false}
        let base=self.rto.srtt()+(self.rto.rttvar()*4).max(super::rto::MIN_RTO);
        if !self.recovery_sack_progress.is_some_and(|at|self.now.saturating_duration_since(at)<=base){return false}
        let Some((seq,len,false))=self.score.head(self.send_mss() as u32) else{return false};
        if self.snd_wnd<len {return false}
        if let Some((_,at))=self.recovery_last_attempt.filter(|(s,_)|*s==seq) {
            let feedback=at+self.rto.srtt().max(CLOCK_TICK);
            if feedback>self.now {
                self.rto_deadline=Some(feedback);
                if let Some(p)=self.recovery_probe.as_mut().filter(|p|p.seq==seq) {
                    if let Some(due)=p.due.as_mut(){*due=(*due).max(feedback);}
                }
                self.recovery_sack_progress=None;
                self.recovery_progress_counts[0]+=1;
                return true
            }
        }
        if self.native_credit==0 || !self.recovery_extra_resend(seq,len){return false}
        self.recovery_region_wave(len);
        self.recovery_sack_progress=None;
        self.recovery_early_head=Some(seq);
        self.recovery_probe=Some(RecoveryProbe{seq,len,issued:self.now,due:None,remaining:8});
        self.recovery_counts[3]+=1;
        self.recovery_progress_counts[1]+=1;
        // The actual owner callback anchors the next repair wave. If no
        // more SACK progress arrives, this real RTO is not suppressed.
        self.rto_deadline=Some(self.now+base);
        true
    }

    // A region wave is retransmission-only. The existing native owner
    // grant is the shared scheduling limit. Charge the ordinary send
    // accounting/pacing debt, but do not let collapsed cwnd or pacing
    // veto these few already-lost bytes. No new-data window inflation.
    fn recovery_region_wave(&mut self, head_len:u32) {
        let age=self.rto.srtt()+(self.rto.rttvar()*4).max(super::rto::MIN_RTO);
        let room=self.send_mss() as u32;
        let wide=self.score.sacked_bytes()>=room.saturating_mul(if self.recovery_h2931{256}else{64});
        let (span,limit)=if self.recovery_h2931 {if wide{(128,15)}else{(32,7)}}else if wide{(128,31)}else{(32,15)};
        let sparse=self.ca==LossState::Loss && self.retries>0 && self.score.sacked_bytes()>0;
        // True RTO may leave a single head in flight and hundreds of KB
        // of proven LOST beyond a long SACK run. Use the existing loss
        // index to fill this wave, rather than repeatedly hitting only
        // the head. Pre-RTO regional behaviour is unchanged.
        let neighbours=if sparse {
            self.score.recovery_sparse_lost(room,self.snd_wnd,self.native_credit.min(if self.recovery_h2931{15}else{limit}))
        } else {
            self.score.recovery_neighbours(room,self.snd_wnd,self.now,age,self.native_credit.min(limit),span)
        };
        if sparse{self.recovery_sparse_counts[0]+=1;}
        self.recovery_region_counts[0]+=1;
        self.recovery_region_counts[2]+=u64::from(head_len);
        for (seq,len,_) in neighbours.into_iter().flatten(){
            if !self.recovery_extra_resend(seq,len){break}
            self.recovery_region_counts[1]+=1;
            self.recovery_region_counts[2]+=u64::from(len);
            if sparse{self.recovery_sparse_counts[1]+=1;self.recovery_sparse_counts[2]+=u64::from(len);}
        }
        // One D-SACK cannot prove every redundant copy unnecessary.
        self.undo.retrans=None;
    }

    fn on_recovery_probe(&mut self) {
        let Some(p) = self.recovery_probe.take() else { return };
        self.recovery_counts[5] += 1;
        let fallback=self.rto_deadline;
        let early=self.recovery_early_head==Some(p.seq);
        if (!early && (self.ca!=LossState::Loss || self.retries==0)) ||
            (early && (self.ca==LossState::Open || !self.score.recovery_head_evidence())) || self.frto!=Frto::Off ||
            !self.state.is_synchronized() || self.snd_wnd<p.len ||
            self.score.head(self.send_mss() as u32)!=Some((p.seq,p.len,false)) ||
            self.score.head_sacked() || self.score.head_native_pending() ||
            self.score.sacked_bytes()==0 || !fallback.is_some_and(|d|d>self.now) {return}
        let interval=self.recovery_wave_interval();
        // Another regular repair may have advanced the head's send
        // time; wait from that actual bookkeeping point. Temporary
        // owner credit exhaustion delays, rather than cancels, a wave.
        if let Some(t)=self.score.head_send_at().filter(|&t|!early && t>p.issued){
            self.recovery_probe=Some(RecoveryProbe{issued:t,due:Some((t+interval).max(self.now+CLOCK_TICK)),..p});return
        }
        if self.native_credit==0 {
            self.recovery_probe=Some(RecoveryProbe{due:Some(self.now+interval.min(Duration::from_millis(20))),..p});return
        }
        let pressure=self.recovery_window_pressure();
        if !self.recovery_extra_resend(p.seq,p.len){return}
        if pressure{self.recovery_pressure_counts[1]+=1;self.recovery_pressure_counts[2]+=u64::from(p.len);}
        self.recovery_region_wave(p.len);
        self.rto_deadline=fallback;
        self.recovery_counts[6]+=1;
        if p.remaining>1 {
            self.recovery_probe=Some(RecoveryProbe{issued:self.now,due:None,remaining:p.remaining-1,..p});
        }
    }

    fn on_rto_timeout(&mut self) {
        if self.recovery_progress_rto(){return}
        self.recovery_sack_progress=None;
        let prior = self.ca;
        self.recovery_probe = None;
        if self.score.head_native_pending(){self.stop_rto();return;}
        // The retransmission at a lowered MSS did not get through either.
        self.black_hole_undo = false;
        let zero_window =
            self.snd_wnd == 0 && !matches!(self.state, State::SynSent | State::SynReceived);
        if zero_window {
            // The receiver closed its window under data in flight, so our
            // retransmits are really zero-window probes and its duplicate
            // ACKs never count as progress. Keep going while it answers, as
            // Linux does; give up only once as many probes in a row as
            // retransmissions otherwise go unanswered. Not by the time since
            // it last answered: with the backoff at MAX_RTO, a timer
            // serviced a little late (a coarse tick) puts more than MAX_RTO
            // between an answer and the next timeout of a peer that
            // answered every probe at once.
            if self.probes_exhausted() {
                self.tear_down(State::Closed);
                return;
            }
        } else {
            self.retries += 1;
            let retry_limit = match self.state {
                State::SynSent if self.cfg.linux_parity => 6,
                State::SynReceived if self.cfg.linux_parity => 5,
                State::SynSent | State::SynReceived => MAX_RETRIES,
                _ => REGULAR_RETRIES,
            };
            if self.retries > retry_limit {
                self.tear_down(State::Closed);
                return;
            }
        }
        self.stats.timeouts += 1;
        // H3286: ten ordinary DATA/FIN timeout intervals at the measured
        // base, then double the NEXT interval from the tenth timeout up to
        // 120s. SYN/SYN-ACK and zero-window probes retain their original
        // independent backoff and limits. Congestion recovery is unchanged.
        if zero_window || matches!(self.state, State::SynSent | State::SynReceived) {
            self.rto.backoff();
        } else {
            self.rto.regular_timeout(self.retries);
        }
        self.rto.invalidate_timing();
        let synchronized = self.state.is_synchronized();
        let mut frto = false;
        self.reo_deadline = None;
        self.pto_deadline = None;
        self.tlp_end = None;
        if synchronized {
            // Only the first timeout of a segment sets ssthresh (RFC 5681
            // §3.1); `retries` counts timeouts without an ACK in between. A
            // zero window does not count them, but its timeouts after the
            // first are probes, not new losses.
            // Nor one during a reduction for ECN, which has set it for this
            // window already (Linux's tcp_enter_loss).
            let repeated = self.retries > 1
                || (zero_window && self.ca == LossState::Loss)
                || (self.cwr_high.take().is_some() && !self.cc.model_based());
            self.cwr_high = None;
            self.ecn.queue_cwr();
            let sb = self.send_buf.as_ref().unwrap();
            let (flight, nxt) = (sb.unacked() as u32, sb.nxt());
            // A new episode keeps what undoing it would take; a timeout in
            // fast recovery, or a repeated one, keeps the episode's.
            let fresh = self.ca == LossState::Open;
            if fresh && !self.score.is_empty() {
                self.begin_undo(true);
            } else {
                self.undo.timeout = true;
            }
            // F-RTO (RFC 5682): not after other recovery is underway (it
            // would read ACKs for that recovery's retransmissions as
            // progress), but again on a timeout repeated while it runs.
            // A real timeout plus SACKed tail is the regional candidate's
            // trigger. Recover the known loss cluster without waiting for
            // F-RTO to classify it as spurious; ordinary modes unchanged.
            let region=self.cfg.middle_recovery && !zero_window && self.sack_ok
                && self.score.sacked_bytes()>0 && !self.score.head_sacked();
            frto = !region && !zero_window && (fresh || self.frto != Frto::Off);
            self.frto = Frto::Off;
            let cwnd = self.cc.cwnd();
            self.cc.on_retransmit_timeout(flight, repeated);
            self.note_ss_exit(SlowStartExit::Timeout, cwnd);
            // RFC 7661 §4.4: a timeout ends the non-validated phase.
            self.pipe_ack.reset();
            self.nvp_since = None;
            // A SYN or SYN-ACK alone is not a loss the data's repair has to
            // track.
            if !self.score.is_empty() {
                // A receiver that still holds the first segment SACKed would
                // have acknowledged it: it has dropped what it SACKed, and
                // RFC 2018 §8 has the sender stop relying on any of it.
                // Otherwise SACKs stay, as Linux keeps them: what the
                // receiver holds need not go again.
                if self.score.head_sacked() {
                    self.score.clear_sacks();
                }
                if self.sack_ok {
                    let reo = self.score.reo_wnd(false, true, false, self.rto.srtt(),self.cfg.rack_keep_reo_window);
                    self.score.mark_lost_on_rto(self.now, reo);
                } else {
                    self.score.mark_all_lost();
                }
                self.ca = LossState::Loss;
                self.recover = nxt;
            }
            // BBR: what is in flight and one segment (draft §5.6.4.4).
            if self.cc.model_based() {
                self.feed_losses();
                let cwnd = self.in_flight().saturating_add(self.mss as u32);
                self.cc.set_cwnd(cwnd);
            }
        } else {
            // With only the SYN or SYN-ACK out there is no flight to halve:
            // ssthresh would drop to its 2-segment floor and hold the whole
            // connection in congestion avoidance from the start. RFC 5681
            // §3.1 asks only for the loss window once data begins.
            self.syn_lost = true;
        }
        self.dup_acks = 0;
        self.reno_sacked = 0;

        match self.state {
            State::SynSent => {
                // A SYN with data unanswered goes again without it, nor its
                // cookie: something on the way may drop SYNs that carry
                // data (RFC 7413 §4.1.3.1). SND.NXT stays past the data, as
                // on Linux: the server may have taken it from the first SYN
                // and lost only its SYN-ACK, whose ACK then covers it. If
                // the SYN-ACK does not, the data follows the handshake.
                if self.tfo.syn_data > 0 {
                    self.tfo.syn_data_lost = true;
                    self.tfo.request = None;
                }
                let opts = self.build_syn_options();
                let win = self.syn_window();
                let una = self.send_buf.as_ref().unwrap().una();
                let (ecn, ae) = self.ecn.syn_flags(self.cfg.ecn);
                let syn = Segment {
                    src_port: self.cfg.local_port,
                    dst_port: self.cfg.remote_port,
                    seq: una,
                    flags: flags::SYN | ecn,
                    ae,
                    window: win,
                    options: opts,
                    ..Default::default()
                };
                self.queue_seg(syn);
            }
            State::SynReceived => self.resend_syn_ack(),
            State::Established
            | State::CloseWait
            | State::FinWait1
            | State::Closing
            | State::LastAck => {
                // A timeout for a black hole's doing is no spurious one
                // for F-RTO to find: the loss is real, the size's.
                let black_hole = !zero_window
                    && self.retries >= plpmtud::BLACK_HOLE_RTOS
                    && self.check_black_hole();
                // RFC 6298 §5.4: the first unacknowledged segment, whatever
                // the window; the rest follows as ACKs open cwnd.
                let room = self.send_mss() as u32;
                if let Some((seq, len, fin)) = self.score.head(room) {
                    #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
                    if self.cfg.native_owner_turn&&!fin&&!zero_window{
                        crate::v4_rust_tcp::head_trace::tx_rto(self.cfg.local_port,self.cfg.remote_port,seq,len,self.retries);
                    }
                    self.resend(seq, len, fin);
                    if self.cfg.middle_recovery && !fin && !zero_window {
                        self.recovery_counts[match prior {
                            LossState::Open => 0, LossState::Recovery => 1, LossState::Loss => 2,
                        }] += 1;
                        if !frto && !black_hole && self.sack_ok && self.score.sacked_bytes() > 0
                            && self.cfg.native_owner_turn && self.cfg.linux_parity && self.cc.as_bbr1().is_some()
                        {
                            if self.snd_wnd>=len {
                                self.recovery_early_head=Some(seq);
                                self.recovery_region_wave(len);
                            }
                            self.recovery_probe = Some(RecoveryProbe { seq, len, issued: self.now, due: None, remaining: 8 });
                            self.recovery_counts[3] += 1;
                        }
                    }
                    if frto && !black_hole && self.ca == LossState::Loss {
                        self.frto = Frto::First {
                            head_end: seq.wrapping_add(len),
                        };
                    }
                }
            }
            _ => {}
        }
        self.start_rto();
    }

    /// Timeouts keep coming for the first segment (RFC 4821 §5): the path
    /// may have a black hole that drops it for its size and sends no ICMP
    /// message to say so. Lower the MSS to PLPMTUD's base, or to half the
    /// segment if that is smaller already, for its retransmission, and let
    /// probing find what the path carries from there.
    /// Returns whether it did.
    fn check_black_hole(&mut self) -> bool {
        let Some((_, len, false)) = self.score.head(u32::MAX) else {
            return false;
        };
        // As it goes again: cut to the MSS, with the options it carries
        // now. A segment small enough, however often it times out, is not
        // the path's MTU's doing.
        let opts = options::options_len(&self.segment_options()) as u32;
        let size = (len + opts).min(u32::from(self.mss)) + self.header_overhead();
        if let Some(low) = self.plpmtud.black_hole_target(size) {
            self.plpmtud.on_black_hole(low, self.now);
            self.mtu_probe = None;
            self.sync_mss();
            // Whatever else went out at the old size is as lost, not only
            // what the timeout marked, as Linux's tcp_simple_retransmit
            // has it: left to RACK, each would take a timeout of its own,
            // nothing sent after it getting through to show its loss.
            self.score
                .mark_longer_lost(u32::from(self.mss).saturating_sub(opts));
            self.black_hole_undo = true;
            return true;
        }
        false
    }

    /// The first retransmission after a black hole was suspected got
    /// through at the smaller size: the timeouts that found it were the
    /// segments' size, not congestion. Their window cut is undone, as RFC
    /// 4015 undoes a spurious timeout's (ssthresh back, and cwnd to what
    /// is in flight and an initial window at most), but unlike a spurious
    /// timeout the losses were real: what went out at the old size is
    /// still resent. Without this, a black hole at the start of a transfer
    /// would leave it in congestion avoidance from a few segments, which
    /// on a long path takes CUBIC tens of seconds to grow out of.
    fn undo_black_hole(&mut self, acked: u32) {
        if self.undo.marker.take().is_none() || self.cc.model_based() {
            return;
        }
        let iw = initial_window(u32::from(self.mss));
        let cwnd = self
            .cc
            .cwnd()
            .max(self.in_flight().saturating_add(acked.min(iw)));
        let ssthresh = self.cc.ssthresh().max(self.undo.pipe_prev);
        self.cc.undo(cwnd, ssthresh);
        if self.undo.timeout {
            self.rto_adapt = Some((self.undo.srtt_prev, self.undo.rttvar_prev, self.recover));
        }
    }

    /// Count a zero-window probe about to be sent; true if the connection
    /// should give up instead. Unanswered probes are limited like
    /// retransmissions; once released, answered ones are limited too (see
    /// [`ORPHAN_RETRIES`]).
    fn probes_exhausted(&mut self) -> bool {
        let retry_limit = if self.cfg.linux_parity { 15 } else { MAX_RETRIES };
        if self.probes_out >= retry_limit
            || (self.released.is_some() && self.orphan_probes >= ORPHAN_RETRIES)
        {
            return true;
        }
        self.probes_out += 1;
        if self.released.is_some() {
            self.orphan_probes += 1;
        }
        false
    }

    fn on_persist_timeout(&mut self) {
        if self.snd_wnd > 0 {
            self.stop_persist();
            self.flush_send_queue();
            return;
        }
        if self.send_buf.as_ref().is_none_or(|s| s.pending() == 0) {
            // Nothing new to probe with; bytes already in flight are the
            // RTO's to resend. A FIN waiting on the window is the probe
            // instead: a receiver takes a bare FIN at RCV.NXT even into a
            // zero window.
            self.stop_persist();
            if self.fin_queued && self.send_buf.as_ref().is_some_and(|s| s.unacked() == 0) {
                self.queue_fin();
            }
            return;
        }
        // Linux's tcp_probe_timer: as many unanswered probes as the RTO
        // allows unanswered retransmissions. An answer, even one that still
        // shuts the window, resets the count, so a peer that is merely not
        // reading is probed for as long as it takes.
        if self.probes_exhausted() {
            self.tear_down(State::Closed);
            return;
        }
        // Bytes in flight from before the window closed are probed with
        // one of them, from SND.UNA (RFC 9293 §3.8.6.1); the RTO repairs
        // them as well.
        //
        // Otherwise the probe carries no data: SEQ = SND.UNA-1, which the
        // peer answers with an ACK showing its window, as Linux does
        // (tcp_xmit_probe_skb). RFC 9293 would send the next new byte, but
        // that lies past the peer's right edge. Counted as sent, it moves
        // the SEQ of every later segment out of a window that stays shut,
        // and the peer ignores their ACK fields. Held back, it leaves
        // SND.NXT behind a peer that took it but whose ACK was lost, and
        // our segments look stale to that peer.
        let sb = self.send_buf.as_ref().unwrap();
        let first = sb.data_at(sb.una(), 1);
        let (seq, payload) = if first.is_empty() {
            (sb.una().wrapping_sub(1), Vec::new())
        } else {
            (sb.una(), first.to_vec())
        };
        let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
        let mut seg = Segment {
            src_port: self.cfg.local_port,
            dst_port: self.cfg.remote_port,
            seq,
            ack: rcv_nxt,
            flags: flags::ACK,
            window: self.rcv_window(),
            payload,
            ..Default::default()
        };
        self.add_options(&mut seg);
        self.queue_seg(seg);
        self.persist_backoff = self.persist_backoff.saturating_mul(2);
        if self.persist_backoff > MAX_RTO {
            self.persist_backoff = MAX_RTO;
        }
        self.persist_deadline = Some(self.now + self.persist_backoff);
    }

    fn on_keepalive(&mut self) {
        // Like Linux, through the close handshake as well: a half-closed
        // application in FIN-WAIT-2 would otherwise wait forever on a peer
        // that vanished. TIME-WAIT has nobody left to probe for.
        if !self.state.is_synchronized() || self.state == State::TimeWait {
            self.stop_keepalive();
            return;
        }
        // With anything in flight or held back by the window, the RTO or
        // persist timer is already watching the peer, and a probe at
        // SND.NXT-1 may fall inside its window and draw no answer (Linux's
        // tcp_keepalive_timer holds off too). Released in FIN-WAIT-2, the
        // FIN-WAIT-2 timeout is in charge: answered probes would keep a
        // peer that never closes around for good.
        let busy = self
            .send_buf
            .as_ref()
            .is_some_and(|s| s.unacked() > 0 || s.pending() > 0);
        let orphaned = self.state == State::FinWait2
            && self.released.is_some()
            && self.cfg.fin_wait2_timeout.is_some();
        if busy || orphaned {
            self.start_keepalive();
            return;
        }
        if self.now.saturating_duration_since(self.last_recv) >= self.cfg.keepalive_idle {
            if self.keepalive_sent >= self.cfg.keepalive_count {
                self.tear_down(State::Closed);
                return;
            }
            let snd_nxt = self.send_buf.as_ref().unwrap().nxt().wrapping_sub(1);
            let rcv_nxt = self.recv_buf.as_ref().unwrap().nxt();
            let mut seg = Segment {
                src_port: self.cfg.local_port,
                dst_port: self.cfg.remote_port,
                seq: snd_nxt,
                ack: rcv_nxt,
                flags: flags::ACK,
                window: self.rcv_window(),
                ..Default::default()
            };
            self.add_options(&mut seg);
            self.queue_seg(seg);
            self.keepalive_sent += 1;
        }
        if self.keepalive_sent > 0 {
            self.keepalive_deadline = Some(self.now + self.cfg.keepalive_interval);
        } else {
            // Heard from the peer since the timer was set: the idle time
            // runs from then, not from now, or a probe could come up to
            // twice the idle time after it went quiet.
            self.keepalive_deadline = Some(self.last_recv + self.cfg.keepalive_idle);
        }
    }

    // --- Application I/O --------------------------------------------------

    /// Non-blocking read: copies up to `buf.len()` bytes from the receive
    /// queue into `buf`. Returns the number of bytes read, or `Ok(0)` when
    /// no data is currently available. Use [`Conn::fin_received`] / [`Conn::is_closed`]
    /// to distinguish "would block" from EOF.
    ///
    /// A read that opens the receive window well past what was advertised
    /// queues a window update, sent with the next [`Conn::tick`] or
    /// [`Conn::take_outgoing`]; without it a peer facing a closed window
    /// would wait on its persist timer.
    pub fn read(&mut self, buf: &mut [u8]) -> usize {
        self.clock();
        let Some(rb) = self.recv_buf.as_mut() else {
            return 0;
        };
        let n = rb.read(buf);
        self.after_read(n);
        n
    }

    /// A nonblocking next-layer write may accept fewer bytes or WouldBlock.
    /// Only accepted bytes leave the receive ring; window advancement is
    /// identical to ordinary read(). No intermediary stream queue.
    pub(crate) fn read_to(
        &mut self, limit: usize,
        consume: impl FnOnce(&[u8]) -> std::io::Result<usize>,
    ) -> std::io::Result<usize> {
        self.clock();
        let Some(rb) = self.recv_buf.as_mut() else { return Ok(0) };
        let bytes = rb.front();
        let offered = bytes.len().min(limit);
        if offered == 0 { return Ok(0) }
        let n = consume(&bytes[..offered])?;
        assert!(n <= offered);
        rb.consume(n);
        self.after_read(n);
        Ok(n)
    }

    fn after_read(&mut self, n: usize) {
        if n > 0 {
            self.settle_recv_limit();
        }
        if n > 0
            && self.cfg.autotune
            && matches!(
                self.state,
                State::Established | State::FinWait1 | State::FinWait2
            )
        {
            self.rcv_space.on_read(n);
            self.rcv_space_adjust();
        }
        let rb = self.recv_buf.as_ref().unwrap();
        let nxt = rb.nxt();
        let remaining = self
            .rcv_adv
            .filter(|&adv| seq_after(adv, nxt))
            .map_or(0, |adv| adv.wrapping_sub(nxt));
        // The same tests as Linux's tcp_cleanup_rbuf: worth a segment
        // once the window at least doubles; and a delayed ACK for a short
        // segment is not worth holding once the application has read
        // everything, outside a request/response exchange: that short
        // segment may have been the sender's last before Nagle holds the
        // next one back for this very ACK.
        let open = self.rcv_wnd_bytes();
        let drained = self.delack_deadline.is_some()
            && if self.cfg.middle_ack2_linux {
                let unacked=self.last_ack_sent.map_or(0,|a|nxt.wrapping_sub(a));
                unacked>self.rcv_mss || ((self.ack_pushed2||(self.ack_pushed&&!self.pingpong))&&rb.readable()==0)
            }else{self.ack_pushed&&!self.pingpong&&rb.readable()==0};
        if n > 0
            && (drained || (open > remaining && open >= remaining.saturating_mul(2)))
            && matches!(
                self.state,
                State::Established | State::FinWait1 | State::FinWait2
            )
        {
            self.m0_ack_causes[if drained {4} else {5}] += 1;
            self.queue_ack();
        }
    }

    /// Non-blocking write: appends as much data as the send buffer can take
    /// (possibly less than `buf.len()`), schedules any sends the window allows,
    /// and returns the byte count accepted alongside any new outgoing segments.
    pub fn write(&mut self, buf: &[u8]) -> (usize, Vec<Vec<u8>>) {
        self.clock();
        if self.closed {
            return (0, Vec::new());
        }
        // A Fast Open server answers what the SYN brought before the
        // handshake completes.
        let early = self.state == State::SynReceived && self.tfo.accepted;
        if self.state != State::Established && self.state != State::CloseWait && !early {
            return (0, Vec::new());
        }
        // A successful relay refill proves supply, even if the previous
        // native grant consumed all pending bytes. Only an observed dry
        // producer can start a new app-limited bubble on the native path.
        if !self.cfg.native_owner_turn || self.native_source_dry { self.check_app_limited(); }
        let n = self.send_buf.as_mut().unwrap().write(buf);
        // The owner reads exactly send_available() bytes, so a successful
        // write filling the last byte also means the upstream is backpressured.
        // Keep the existing ACK-time autotuning and global growth budget.
        self.snd_nospace = n < buf.len() || self.send_buf.as_ref().unwrap().available() == 0;
        if n > 0 {
            self.native_source_dry = false;
            self.flush_send_queue();
        }
        (n, self.take_outgoing())
    }

    /// Whether the Nagle algorithm is off (see [`ConnConfig::nodelay`]).
    #[inline]
    pub fn nodelay(&self) -> bool {
        self.cfg.nodelay
    }

    /// Turn the Nagle algorithm off (`true`) or back on, as `TCP_NODELAY`
    /// does on a socket. Turning it off sends at once whatever it was
    /// holding back, as Linux does; those segments are returned.
    pub fn set_nodelay(&mut self, nodelay: bool) -> Vec<Vec<u8>> {
        self.clock();
        self.cfg.nodelay = nodelay;
        if nodelay
            && !self.closed
            && self.state.is_synchronized()
            && self.send_buf.as_ref().is_some_and(|s| s.pending() > 0)
        {
            self.flush_send_queue();
        }
        self.take_outgoing()
    }

    /// Initiate graceful close (FIN). Returns any segments produced.
    pub fn close(&mut self) -> Vec<Vec<u8>> {
        self.clock();
        if self.closed {
            return Vec::new();
        }
        // The FIN is only queued: flush_send_queue sends it after whatever
        // data is still waiting on the window or on SWS avoidance.
        match self.state {
            State::Established => {
                self.state = State::FinWait1;
                self.fin_queued = true;
                self.flush_send_queue();
            }
            State::CloseWait => {
                self.state = State::LastAck;
                self.fin_queued = true;
                self.flush_send_queue();
            }
            State::SynSent => {
                self.tear_down(State::Closed);
            }
            State::SynReceived => {
                // RFC 9293 §3.10.4: a FIN now would move SND.NXT past what
                // the handshake's ACK acknowledges; send it once established.
                self.fin_queued = true;
            }
            State::FinWait1
            | State::FinWait2
            | State::Closing
            | State::LastAck
            | State::TimeWait => {
                // Already closing.
            }
            _ => {
                self.tear_down(State::Closed);
            }
        }
        self.take_outgoing()
    }

    /// The application is done with the connection: it will neither write
    /// nor read any more. Sends our FIN if [`close`](Self::close) has not
    /// already, and returns any segments produced.
    ///
    /// The connection itself carries on until the close handshake
    /// finishes, so keep driving it ([`handle_segment`](Self::handle_segment),
    /// [`tick`](Self::tick)) until [`is_closed`](Self::is_closed). What
    /// changes is that nobody is left to hear from the peer, so a peer that
    /// ACKs our FIN but never sends its own has the connection reset after
    /// [`ConnConfig::fin_wait2_timeout`], as Linux does for an orphaned
    /// socket. A half-close with `close` alone never times out that way.
    ///
    /// Call it where a socket API would drop or fully close its socket:
    /// when the last handle goes away, or on an explicit full close.
    ///
    /// If data the application never read is still buffered, the connection
    /// is reset instead of closed (RFC 2525 §2.17, as Linux's `tcp_close`):
    /// a FIN would tell the peer everything it sent was consumed. Not in
    /// TIME-WAIT, though: both sides have closed and ACKed, so a reset has
    /// nothing left to abort and would only cut TIME-WAIT short (Linux's
    /// socket is in CLOSE by then, where `tcp_close` sends nothing).
    pub fn release(&mut self) -> Vec<Vec<u8>> {
        let now = self.clock();
        self.released.get_or_insert(now);
        if matches!(self.state, State::TimeWait | State::Closed) {
            // Unread data kept for the application goes with it.
            self.release_buffers();
        } else if self.recv_buf.as_ref().is_some_and(|rb| rb.readable() > 0) {
            return self.abort();
        }
        self.close()
    }

    /// Immediate teardown: mark the connection closed and return a RST for
    /// the peer, where RFC 9293 §3.10.5 has one sent: from SYN-RECEIVED,
    /// ESTABLISHED, FIN-WAIT-1, FIN-WAIT-2 and CLOSE-WAIT. Not from
    /// SYN-SENT, where the peer has acknowledged nothing and so holds
    /// nothing to reset, nor from CLOSING, LAST-ACK or TIME-WAIT, where
    /// both ends have closed and a reset would only cut the peer's own
    /// closing short (Linux's `tcp_need_reset` is the same list). Nothing
    /// is sent from LISTEN or CLOSED either.
    pub fn abort(&mut self) -> Vec<Vec<u8>> {
        self.clock();
        if self.state == State::Closed {
            return Vec::new();
        }
        let was_established = matches!(
            self.state,
            State::SynReceived
                | State::Established
                | State::FinWait1
                | State::FinWait2
                | State::CloseWait
        );
        let snd_nxt = self.send_buf.as_ref().map(|s| s.nxt()).unwrap_or(0);
        self.tear_down(State::Closed);
        if was_established {
            let rst = Segment {
                src_port: self.cfg.local_port,
                dst_port: self.cfg.remote_port,
                seq: snd_nxt,
                flags: flags::RST,
                ..Default::default()
            };
            self.queue_seg(rst);
        }
        self.take_outgoing()
    }

    fn tear_down(&mut self, new_state: State) {
        self.chrono.set(Chrono::Idle, self.now);
        self.state = new_state;
        self.closed = new_state == State::Closed;
        self.stop_rto();
        self.reo_deadline = None;
        self.pto_deadline = None;
        self.native_resume=None;self.native_waiting=false;
        self.delack_deadline = None;
        self.stop_keepalive();
        self.stop_persist();
        self.time_wait_deadline = None;
        self.tfo.slot = None;
        if self.closed {
            self.signal_established();
            self.signal_fin_recvd();
            self.release_buffers();
        }
    }

    /// Give back the buffers' memory once nothing more will be sent or
    /// received (TIME-WAIT, CLOSED). Sized for the peak of the transfer,
    /// they would otherwise stay allocated through TIME-WAIT, or for as
    /// long as the owner keeps a closed connection around. Data the
    /// application has yet to read stays until it is read, unless it was
    /// [released](Self::release) and nobody will.
    fn release_buffers(&mut self) {
        self.release_growth();
        if let Some(sb) = self.send_buf.as_mut() {
            sb.release_memory();
            // Nothing will be resent: the scoreboard goes too.
            let reordered = self.score.reordered();
            self.stats.delivered_before += self.score.rate().delivered();
            self.stats.delivered_ce_before += self.score.rate().delivered_ce();
            self.stats.min_rtt_before = self.score.min_rtt().or(self.stats.min_rtt_before);
            self.score = Scoreboard::new(sb.una(), self.now);
            self.score.inherit_reordered(reordered);
        }
        let keep_unread = self.released.is_none();
        if let Some(rb) = self.recv_buf.as_mut() {
            rb.release_memory(keep_unread);
        }
    }

    fn signal_established(&mut self) {
        self.established_signaled = true;
    }
    fn signal_fin_recvd(&mut self) {
        self.fin_recvd_signaled = true;
    }
}

/// RFC 6937 §3's sndcnt, PRR-SSRB: how much fast recovery may send on an
/// ACK that reported `delivered` bytes, `prr_delivered` and `prr_out`
/// having been delivered and sent since it began with a flight of
/// `recover_fs`, now that `pipe` bytes are in flight and the target is
/// `ssthresh`.
fn prr_sndcnt(
    prr_delivered: u64,
    prr_out: u64,
    recover_fs: u32,
    ssthresh: u32,
    pipe: u32,
    delivered: u32,
    mss: u32,
) -> u32 {
    let sndcnt = if pipe > ssthresh {
        // Proportional Rate Reduction.
        let target = (prr_delivered * u64::from(ssthresh)).div_ceil(u64::from(recover_fs.max(1)));
        target.saturating_sub(prr_out)
    } else {
        // Slow Start Reduction Bound.
        let banked = prr_delivered.saturating_sub(prr_out);
        let limit = banked.max(u64::from(delivered)) + u64::from(mss);
        u64::from(ssthresh - pipe).min(limit)
    };
    sndcnt.min(u64::from(u32::MAX)) as u32
}

/// The time now. Tests move it on at will: RACK and TLP go by the time
/// between events, which tests cannot wait out for real.
#[inline]
fn wall_clock() -> Instant {
    #[cfg(test)]
    return tests::clock();
    #[cfg(not(test))]
    Instant::now()
}

impl Drop for Conn {
    fn drop(&mut self) {
        if self.h3300_rx_sample.is_some(){
            eprintln!("H3300_C3_CAP_STOP src={} dst={} epochs={} high_epochs={} last_rtt_us={} rx_first_min_last={:?} tx_first_min_last={:?} active_rx={} active_tx={} rx_active_epochs={} rx_unique_bytes={} rx_mature_peak_bdp={} tx_active_epochs={} tx_first_bytes={} tx_delivered_bytes={} tx_mature_peak_bdp={} rx_max_active_epochs={} rx_max_unique_bytes={} rx_max_mature_peak={} tx_max_active_epochs={} tx_max_first_bytes={} tx_max_delivered_bytes={} tx_max_mature_peak={}",
                self.cfg.local_port,self.cfg.remote_port,self.h3300_epochs,self.h3300_high_epochs,self.h3300_last_rtt_us,self.h3300_rx_caps,self.h3300_tx_caps,self.h3300_rx_cap.is_some(),self.h3300_tx_cap.is_some(),
                self.h3300_rx_mature.epochs,self.h3300_rx_mature.primary,if self.h3300_rx_mature.mature(){self.h3300_rx_mature.peak}else{0},self.h3300_tx_mature.epochs,self.h3300_tx_mature.primary,self.h3300_tx_mature.secondary,if self.h3300_tx_mature.mature(){self.h3300_tx_mature.peak}else{0},
                self.h3300_rx_mature.max_epochs,self.h3300_rx_mature.max_primary,self.h3300_rx_mature.max_mature_peak,self.h3300_tx_mature.max_epochs,self.h3300_tx_mature.max_primary,self.h3300_tx_mature.max_secondary,self.h3300_tx_mature.max_mature_peak);
        }
        if self.cfg.middle_retrans_log {
            eprintln!("H3299_MIDDLE_TCP_STOP src={} dst={} state={:?} bytes_sent={} bytes_retrans={} total_retrans={} timeouts={} recoveries={} dsack_dups={} undos={} region_waves={}",
                self.cfg.local_port,self.cfg.remote_port,self.state,self.stats.bytes_sent,self.stats.bytes_retrans,self.stats.total_retrans,self.stats.timeouts,self.stats.recoveries,self.stats.dsack_dups,self.stats.undos,self.recovery_region_counts[0]);
        }
        self.release_budget(self.grown);
    }
}

// --- Helpers ---------------------------------------------------------------

// Silence a noisy lint on `seq_in_range` not currently exercised; the helper
// is part of the public seqspace surface and intentionally re-exported.
#[allow(dead_code)]
fn _options_export_is_used(_o: &TcpOption) {
    let _ = options::kind::End;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4_rust_tcp::pktkit::vtcp::bbr;
    use crate::v4_rust_tcp::pktkit::vtcp::options::get_mss;
    use crate::v4_rust_tcp::pktkit::vtcp::rto::DEFAULT_RTO;

    mod seeded_controls { include!("conn_seeded_controls.rs"); }

    thread_local! {
        static SKEW: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
        /// Set by [`freeze`]: the clock no longer follows the real one.
        static FROZEN: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    }

    /// How far this thread's connections' clock is ahead of the real one.
    fn skew() -> Duration {
        SKEW.with(|s| s.get())
    }

    /// The clock this thread's connections read: the real one moved on by
    /// [`advance`], or, once [`freeze`] has been called, a clock that moves
    /// only by [`advance`].
    pub(super) fn clock() -> Instant {
        FROZEN.with(|f| f.get()).unwrap_or_else(Instant::now) + skew()
    }

    /// Stop this thread's clock where it is: from here on only [`advance`]
    /// moves it. A simulation that asserts on rates or on how far a search
    /// got in so much simulated time must not also see the real time its
    /// own computation takes, which a loaded CI runner stretches.
    fn freeze() {
        FROZEN.with(|f| {
            if f.get().is_none() {
                f.set(Some(Instant::now()));
            }
        });
    }

    /// Move this thread's connections' clock on by `d`.
    fn advance(d: Duration) {
        SKEW.with(|s| s.set(s.get() + d));
    }

    /// The time as this thread's connections see it.
    fn test_now() -> Instant {
        clock()
    }

    fn cfg(local: u16, remote: u16) -> ConnConfig {
        ConnConfig {
            local_port: local,
            remote_port: remote,
            mss: 1460,
            send_buf_size: 4096,
            recv_buf_size: 4096,
            // These tests count the window in bytes, unscaled.
            autotune: false,
            // And segments in whole MSS, which timestamps take 12 bytes
            // of; the tests of timestamps turn them on.
            enable_timestamps: false,
            // And expect what the window allows to go out at once; the
            // tests of pacing turn it on.
            pacing: false,
            ..Default::default()
        }
    }

    // Feed actual contiguous retained data, then consume it, without
    // allocating a full multi-MiB fixture or forging ConnStats counters.
    fn h3300_test_receive_and_drain(c:&mut Conn,mut n:usize){
        let data=[0x5au8;16*1024];
        while n!=0{
            let rb=c.recv_buf.as_mut().unwrap();
            let len=n.min(data.len()).min(rb.window() as usize);
            assert!(len>0);
            assert_eq!(rb.insert(rb.nxt(),&data[..len]),len);
            rb.consume(len);
            n-=len;
        }
    }

    #[test]
    fn h3300_pressure_future_edge_only_and_short_flow_excluded() {
        let (_,mut c)=established(31000);
        c.cfg.autotune=true;
        c.cfg.recv_buf_max=64*1024*1024;
        let now=Instant::now();
        let epoch=c.h3300_rx_feedback_rtt().max(Duration::from_millis(100));
        c.h3300_rx_pressure_sample(now,true);
        for i in 1..=5{
            h3300_test_receive_and_drain(&mut c,2*1024*1024);
            assert!(!c.h3300_rx_pressure_sample(now+epoch*i,true),"no premature cap");
        }
        h3300_test_receive_and_drain(&mut c,2*1024*1024);
        // Sticky pressure within the sixth epoch survives a lower final poll.
        assert!(!c.h3300_rx_pressure_sample(now+epoch*5+epoch/2,true));
        assert!(c.h3300_rx_pressure_sample(now+epoch*6,false));
        let original=c.h3300_rx_cap.take();
        // Send the real current window advertisement before verifying
        // that a subsequent tiny policy ceiling cannot revoke its edge.
        c.queue_ack();
        let before=c.rcv_wnd_bytes();
        c.h3300_rx_cap=Some(1);
        assert_eq!(c.rcv_wnd_bytes(),before,"old advertised edge remains granted");
        c.h3300_rx_cap=original;
        let old=c.h3300_rx_cap.unwrap();
        c.h3300_rx_pressure_sample(now+epoch*6+epoch/2,false);
        assert_eq!(c.h3300_rx_cap,Some(old),"no increase inside RTT");
        c.h3300_rx_pressure_sample(now+epoch*7,false);
        assert!(c.h3300_rx_cap.is_none_or(|cap|cap>old));
    }
    #[test]
    fn h3300_pressure_cap_changes_at_most_once_per_rtt_and_bounded_reduction() {
        let (_,mut c)=established(31001);
        c.cfg.autotune=true;
        c.cfg.recv_buf_max=64*1024*1024;
        let now=Instant::now();
        let epoch=c.h3300_rx_feedback_rtt().max(Duration::from_millis(100));
        h3300_test_receive_and_drain(&mut c,1024*1024);
        c.h3300_rx_pressure_sample(now,true);
        let old=16*1024*1024;
        c.h3300_rx_cap=Some(old);
        c.h3300_rx_mature.epochs=6;
        c.h3300_rx_mature.primary=16*1024*1024;
        c.h3300_rx_mature.peak=old;
        let incoming=usize::from(c.mss)*64;
        h3300_test_receive_and_drain(&mut c,incoming);
        c.h3300_rx_pressure_sample(now+epoch/2,true);
        assert_eq!(c.h3300_rx_cap,Some(old));
        c.h3300_rx_pressure_sample(now+epoch,false);
        assert_eq!(c.h3300_rx_cap,Some(old-old/16));
        c.h3300_rx_pressure_sample(now+epoch+epoch/2,false);
        assert_eq!(c.h3300_rx_cap,Some(old-old/16));
    }

    #[test]
    fn h3300_c4_receiver_bdp_counts_retained_ofo_once() {
        let (_,mut c)=established(31009);
        let now=Instant::now();
        let epoch=c.h3300_rx_feedback_rtt().max(Duration::from_millis(100));
        c.h3300_rx_pressure_sample(now,false);
        let seq=c.recv_buf.as_ref().unwrap().nxt();
        let initial=c.recv_buf.as_ref().unwrap().retained_progress();
        // The test peer advertises a small window initially, so leave room
        // for the 100-byte hole and keep the entire OFO source in-window.
        assert!(c.recv_buf.as_ref().unwrap().window()>=1124);
        // Out-of-order retention returns zero in-order bytes, but is
        // real receive service and contributes to the pressure BDP.
        assert_eq!(c.recv_buf.as_mut().unwrap().insert(seq.wrapping_add(100),&vec![7;1024]),0);
        assert_eq!(c.stats.bytes_received,0);
        let retained=c.recv_buf.as_ref().unwrap().retained_progress();
        assert_eq!(retained,initial+1024);
        c.h3300_rx_pressure_sample(now+epoch,false);
        assert_eq!(c.h3300_rx_mature.primary,1024);
        // A duplicate must not grow the estimate.
        assert_eq!(c.recv_buf.as_mut().unwrap().insert(seq.wrapping_add(100),&vec![7;1024]),0);
        c.h3300_rx_pressure_sample(now+epoch*2,false);
        assert_eq!(c.h3300_rx_mature.primary,1024);
        // Filling the head releases the OFO range; only the missing 100
        // bytes are new. Already retained 1024 cannot be counted twice.
        assert_eq!(c.recv_buf.as_mut().unwrap().insert(seq,&vec![8;100]),100);
        assert_eq!(c.recv_buf.as_ref().unwrap().retained_progress(),initial+1124);
        c.h3300_rx_pressure_sample(now+epoch*3,false);
        assert_eq!(c.h3300_rx_mature.primary,1124);
    }

    #[test]
    fn h3300_c3_mature_peak_not_startup_low_sample_and_recover_idle() {
        let mut m=H3300Maturity::default();
        let mib=1024*1024u32;
        for i in 0..6{
            let bdp=if i==0{4*mib}else{mib};
            m.observe(u64::from(bdp),0,true,bdp,true);
            let cap=m.cap(None,true,true,bdp,1000,64*mib);
            assert_eq!(cap,if i<5{None}else{Some(4*mib)});
        }
        let mut cap=Some(4*mib);
        for _ in 0..30{
            // Even if pressure persists, do not let a cap-limited sample
            // redefine the peak or push past the mature reference floor.
            m.observe(u64::from(mib/8),0,true,mib/8,false);
            cap=m.cap(cap,true,true,mib/8,1000,64*mib);
        }
        assert_eq!(cap,Some((u64::from(4*mib)*2/3) as u32));
        assert_eq!(m.peak,4*mib);
        for _ in 0..20{cap=m.cap(cap,true,false,mib,1000,64*mib);}
        assert_eq!(cap,None);
        assert_eq!(m.max_mature_peak,4*mib);
        m.idle();
        assert!(!m.mature());assert_eq!(m.peak,0);assert_eq!(m.primary,0);assert_eq!(m.max_mature_peak,4*mib);
    }
    #[test]
    fn h3300_c3_floor_never_exceeds_config_max(){
        let mut m=H3300Maturity::default();
        for _ in 0..6{m.observe(4*1024*1024,0,true,4*1024*1024,true);}
        assert_eq!(m.cap(None,true,true,1,1460,4096),Some(4096));
        assert_eq!(m.cap(Some(4096),true,true,1,1460,4096),Some(4096));
    }

    #[test]
    fn h3300_c2_new_flight_cap_preserves_retransmission() {
        let (mut c,_)=established(31002);
        c.h3300_tx_cap=Some(u32::from(c.mss));
        let (_,out)=c.write(&[7;3000]);
        assert_eq!(out.len(),1);
        let first=parse(&out[0]);
        assert_eq!(first.payload.len(),c.mss as usize);
        assert!(c.send_buf.as_ref().unwrap().pending()>0);
        assert!(c.score.mark_head_lost());
        c.retransmit_lost();
        let retry=c.take_outgoing();
        assert_eq!(retry.len(),1);
        let retry=parse(&retry[0]);
        assert_eq!(retry.seq,first.seq);
        assert_eq!(retry.payload,first.payload);
    }
    #[test]
    fn h3300_c2_pipe_counts_native_pending_but_not_sacked_or_lost() {
        let (mut c,_)=established(31004);
        let seq=c.send_buf.as_ref().unwrap().una();
        let now=c.now;
        let mss=u32::from(c.mss);
        c.score=Scoreboard::new(seq,now);
        c.score.on_send(seq,mss,false,now,0);
        c.score.reserve_native(seq.wrapping_add(mss),mss,now,0);
        c.score.on_send(seq.wrapping_add(2*mss),mss,false,now,0);
        c.h3300_tx_cap=Some(3*mss);
        assert_eq!(c.h3300_new_data_room(),0);
        c.score.begin_ack();
        c.score.sack(&[SackBlock{left:seq.wrapping_add(2*mss),right:seq.wrapping_add(3*mss)}],now,None);
        assert_eq!(c.h3300_new_data_room(),mss);
        assert!(c.score.mark_head_lost());
        assert_eq!(c.score.native_pending(),mss);
        assert_eq!(c.h3300_new_data_room(),2*mss);
        c.h3300_tx_cap=None;
        assert_eq!(c.h3300_new_data_room(),u32::MAX);
    }
    #[test]
    fn h3300_c2_original_windows_and_ack_progress_still_apply() {
        let (mut c,mut peer)=established(31005);
        let mss=u32::from(c.mss);
        c.h3300_tx_cap=Some(mss);
        let (_,first)=c.write(&[8;3000]);
        assert_eq!(first.len(),1);
        let acks=deliver(&mut peer,&first);
        let mut next=deliver(&mut c,&acks);
        if next.is_empty(){next=deliver(&mut c,&delack_expired(&mut peer));}
        assert_eq!(next.len(),1,"ACK resumes flight without a new timer");
        c.h3300_tx_cap=None;
        let acks=deliver(&mut peer,&next);
        let mut last=deliver(&mut c,&acks);
        if last.is_empty(){last=deliver(&mut c,&delack_expired(&mut peer));}
        assert!(!last.is_empty(),"normal ACK resumes after cap removed");
        let (mut c,_)=established(31006);
        c.h3300_tx_cap=Some(u32::MAX);
        c.snd_wnd=mss;
        let (_,out)=c.write(&[1;3000]);
        assert_eq!(out.len(),1,"peer receive window still authoritative");
        let (mut c,_)=established(31007);
        c.h3300_tx_cap=Some(u32::MAX);
        c.cc.set_cwnd(mss);
        let (_,out)=c.write(&[1;3000]);
        assert_eq!(out.len(),1,"CC cwnd still authoritative");
    }
    #[test]
    fn h3300_c2_cap_preserves_fin_rto_and_tlp() {
        let (mut client,mut server)=established(31008);
        client.h3300_tx_cap=Some(7);
        let (_,lost_data)=client.write(b"payload");
        let lost_fin=client.close();
        assert_eq!(lost_data.len()+lost_fin.len(),2,"FIN is not new DATA");
        let retx=fire_rto(&mut client);
        assert_eq!(retx.len(),1);
        assert_eq!(parse(&retx[0]).payload,b"payload");
        let acks=deliver(&mut server,&retx);
        deliver(&mut client,&acks);
        let retx=fire_rto(&mut client);
        assert_eq!(retx.len(),1);
        assert!(parse(&retx[0]).has_flag(flags::FIN));
        let acks=deliver(&mut server,&retx);
        assert!(server.fin_received());
        deliver(&mut client,&acks);
        assert_eq!(client.state(),State::FinWait2);
        let rtt=Duration::from_millis(100);
        let (mut client,_)=rtt_pair(big,31009,rtt);
        let (_,segs)=client.write(&[2;30_000]);
        assert_eq!(segs.len(),10);
        let next=parse(&segs[9]).seq+1000;
        client.h3300_tx_cap=Some(1000);
        assert_eq!(client.h3300_new_data_room(),0);
        advance(client.pto_deadline.unwrap().saturating_duration_since(test_now()));
        let probe=tick_due(&mut client);
        assert_eq!(seqs(&probe),vec![next],"TLP retains its original probe rule");
        assert!(client.rto_deadline.is_some());
    }

    #[test]
    fn h3300_c3_duplex_caps_independently_qualify_bulk() {
        let (_,mut c)=established(31003);
        c.cfg.autotune=true;
        c.cfg.send_buf_max=64*1024*1024;
        let now=Instant::now();
        let epoch=c.h3300_rx_feedback_rtt().max(Duration::from_millis(100));
        c.h3300_rx_pressure_sample(now,true);
        h3300_test_receive_and_drain(&mut c,256*1024);
        c.stats.bytes_retrans=300;
        c.stats.bytes_sent=300;
        for i in 1..=6{
            c.stats.bytes_sent+=2*1024*1024;
            assert_eq!(c.h3300_rx_pressure_sample(now+epoch*i,true),i==6);
            assert!(c.h3300_rx_cap.is_none(),"short receive direction not capped");
        }
        assert_eq!(c.h3300_tx_mature.primary,12*1024*1024);
        assert_eq!(c.h3300_tx_mature.secondary,0,"generated originals are not peer receipts");
        let old=c.h3300_tx_cap.unwrap();
        c.stats.bytes_sent+=u64::from(c.mss)*64;
        c.h3300_rx_pressure_sample(now+epoch*6+epoch/2,true);
        assert_eq!(c.h3300_tx_cap,Some(old));
        c.h3300_rx_pressure_sample(now+epoch*7,false);
        let next=c.h3300_tx_cap.unwrap();
        assert!(next>=old-old/16&&next<=old);
        assert!(c.h3300_rx_cap.is_none());
        // Existing send/receive buffers are genuinely empty in this
        // synthetic counter-only sample: a real idle period clears maturity.
        c.h3300_rx_pressure_sample(now+epoch*7+Duration::from_secs(3),true);
        assert!(c.h3300_tx_cap.is_none());
        assert_eq!(c.h3300_tx_mature.epochs,0);
        assert!(c.h3300_tx_mature.max_epochs>=6);
    }

    fn parse(bytes: &[u8]) -> Segment {
        Segment::parse(bytes).expect("parse seg")
    }

    fn drive_handshake(client: &mut Conn, server: &mut Conn) {
        // Client sends SYN.
        let pkts = client.connect();
        assert_eq!(pkts.len(), 1);
        let syn = parse(&pkts[0]);
        assert!(syn.has_flag(flags::SYN));
        assert!(!syn.has_flag(flags::ACK));

        // Server accepts SYN, replies SYN-ACK.
        let pkts = server.accept_syn(&syn);
        assert_eq!(pkts.len(), 1);
        let synack = parse(&pkts[0]);
        assert!(synack.has_flag(flags::SYN) && synack.has_flag(flags::ACK));

        // Client sees SYN-ACK, replies ACK.
        let pkts = client.handle_segment(&synack);
        assert_eq!(client.state(), State::Established);
        let ack = parse(&pkts[0]);
        assert!(ack.has_flag(flags::ACK));
        assert!(!ack.has_flag(flags::SYN));

        // Server processes the ACK, becomes ESTABLISHED.
        let _ = server.handle_segment(&ack);
        assert_eq!(server.state(), State::Established);
    }

    #[test]
    fn h3299_middle_retry_rto_marks_once_and_no_control_or_probe(){
        let (mut c,mut peer)=established(41076);
        c.cfg.middle_retrans_marks=true;
        let (_,first)=c.write(b"only once in generation accounting");
        assert_eq!(first.len(),1);
        assert!(c.take_retrans_marks(&first).is_empty());
        let before=c.stats.total_retrans;
        let before_bytes=c.stats.bytes_retrans;
        let retry=fire_rto(&mut c);
        assert_eq!(retry.len(),1);
        assert_eq!(parse(&first[0]).seq,parse(&retry[0]).seq);
        assert_eq!(c.take_retrans_marks(&retry),vec![0]);
        assert!(c.take_retrans_marks(&retry).is_empty());
        assert_eq!(c.stats.total_retrans,before+1);
        assert_eq!(c.stats.bytes_retrans,before_bytes+parse(&retry[0]).payload.len() as u64);
        let acks=deliver(&mut peer,&retry);
        deliver(&mut c,&acks);
        let mut acks=delack_expired(&mut peer);
        deliver(&mut c,&acks);
        acks.clear();
        let fin=c.close();
        assert!(c.take_retrans_marks(&fin).is_empty());
        let retry=fire_rto(&mut c);
        assert!(retry.iter().all(|p|parse(p).has_flag(flags::FIN)));
        assert!(c.take_retrans_marks(&retry).is_empty());

        let (mut c,_)=established(41077);
        c.cfg.middle_retrans_marks=true;
        let (_,first)=c.write(b"window probe");
        assert!(c.take_retrans_marks(&first).is_empty());
        c.snd_wnd=0;
        let retry=fire_rto(&mut c);
        assert!(!retry.is_empty());
        assert!(c.take_retrans_marks(&retry).is_empty());
    }

    #[test]
    fn h3299_middle_retry_rack_timer_marks_before_rto(){
        let rtt=Duration::from_millis(100);
        let (mut c,mut peer)=rtt_pair(big,41080,rtt);
        c.cfg.middle_retrans_marks=true;
        let (_,first)=c.write(&[8;10_000]);
        assert!(c.take_retrans_marks(&first).is_empty());
        advance(rtt/2);
        let dups=deliver(&mut peer,&first[1..3]);
        advance(rtt/2);
        assert!(deliver(&mut c,&dups).is_empty());
        let due=c.reo_deadline.expect("reordering timer");
        advance(due.saturating_duration_since(test_now())+Duration::from_millis(1));
        let before=c.stats.total_retrans;
        let out=c.tick();
        let marks=c.take_retrans_marks(&out);
        assert!(!marks.is_empty());
        assert_eq!(parse(&out[marks[0]]).seq,parse(&first[0]).seq);
        assert_eq!(marks.len() as u64,u64::from(c.stats.total_retrans-before));
        assert_eq!(c.retries,0);
        assert!(c.take_retrans_marks(&out).is_empty());
    }

    #[test]
    fn h3299_middle_retry_fast_and_sack_marks_exact_indices(){
        for sack in [false,true]{
            let conf=|local,remote|{
                let mut x=cfg(local,remote);
                x.mss=1000;x.send_buf_size=1<<16;x.recv_buf_size=1<<16;x.enable_sack=sack;
                x.middle_retrans_marks=true;x
            };
            let mut c=Conn::new(conf(41078+u16::from(sack),80));
            let mut peer=Conn::new(conf(80,41078+u16::from(sack)));
            drive_handshake(&mut c,&mut peer);
            let (_,first)=c.write(&[7;10_000]);
            assert_eq!(first.len(),10);
            assert!(c.take_retrans_marks(&first).is_empty());
            let lost=[parse(&first[1]).seq,parse(&first[4]).seq];
            let arrived:Vec<_>=first.iter().enumerate().filter(|(i,_)|*i!=1&&*i!=4).map(|(_,p)|p.clone()).collect();
            let acks=deliver(&mut peer,&arrived);
            let mut marked=Vec::new();
            let mut count=0;
            for ack in acks{
                let pre=c.stats.total_retrans;
                let out=c.handle_segment(&parse(&ack));
                let marks=c.take_retrans_marks(&out);
                assert_eq!(marks.len() as u64,u64::from(c.stats.total_retrans-pre));
                for i in marks {marked.push(parse(&out[i]).seq);count+=1;}
                assert!(c.take_retrans_marks(&out).is_empty());
            }
            assert!(marked.contains(&lost[0]));
            if sack{assert!(marked.contains(&lost[1]));}
            assert_eq!(u64::from(c.stats.total_retrans),count);
        }
    }

    #[test]
    fn h3239_local_relay_room_zero_window_and_ooo_recovery(){
        let mut client=Conn::new(cfg(40000,80));let mut server=Conn::new(cfg(80,40000));
        drive_handshake(&mut client,&mut server);
        let (nxt,room)=server.local_relay_ready_room().unwrap();assert_eq!(room,4096);
        let payload=vec![0x5a;4096];let (n,wire)=client.write(&payload);assert_eq!(n,payload.len());assert!(wire.len()>=2);
        let second=parse(&wire[1]);assert_ne!(second.seq,nxt);
        let ack=server.handle_segment(&second);
        assert!(server.local_relay_ready_room().is_none());
        for p in ack{let a=parse(&p);if a.has_flag(flags::ACK){assert_eq!(a.ack,nxt);}}
        let mut replies=Vec::new();
        for (i,p) in wire.iter().enumerate(){if i!=1{replies.extend(server.handle_segment(&parse(p)));}}
        // Initial congestion window can send only two MSS; drive real ACKs
        // to release the remaining queued application bytes.
        for _ in 0..8{
            if server.readable()==4096{break}
            advance(Duration::from_millis(200));replies.extend(server.tick());
            let mut more=Vec::new();
            for p in replies.drain(..){more.extend(client.handle_segment(&parse(&p)));}
            for p in more{replies.extend(server.handle_segment(&parse(&p)));}
        }
        assert_eq!(server.readable(),4096);assert_eq!(server.rcv_wnd_bytes(),0);
        assert!(server.local_relay_ready_room().is_none());
        let mut copied=vec![0u8;4096];assert_eq!(server.read(&mut copied),4096);assert_eq!(copied,payload);
        let (end,room)=server.local_relay_ready_room().unwrap();
        assert_eq!(end,nxt.wrapping_add(4096));assert!(room>0);
    }
    #[test]
    fn three_way_handshake() {
        let mut client = Conn::new(cfg(40000, 80));
        let mut server = Conn::new(cfg(80, 40000));
        drive_handshake(&mut client, &mut server);
        assert!(client.is_established());
        assert!(server.is_established());
    }

    #[test]
    fn data_transfer() {
        let mut client = Conn::new(cfg(40001, 80));
        let mut server = Conn::new(cfg(80, 40001));
        drive_handshake(&mut client, &mut server);

        let payload = b"hello, world!";
        let (n, pkts) = client.write(payload);
        assert_eq!(n, payload.len());
        assert_eq!(pkts.len(), 1);
        let seg = parse(&pkts[0]);
        assert_eq!(seg.payload, payload);

        // Server consumes, ACKs back.
        let ack_pkts = server.handle_segment(&seg);
        assert!(!ack_pkts.is_empty());
        let mut buf = [0u8; 64];
        let n = server.read(&mut buf);
        assert_eq!(&buf[..n], payload);

        // Client sees the ACK, send-buffer drains.
        let ack = parse(&ack_pkts[0]);
        let _ = client.handle_segment(&ack);
    }

    /// The counters behind `info` add up across the two ends.
    #[test]
    fn info_counts_a_transfer() {
        freeze();
        let conf = |l, r| cfg(l, r).send_buf_size(1 << 16).recv_buf_size(1 << 16);
        let mut client = Conn::new(conf(40003, 80));
        let mut server = Conn::new(conf(80, 40003));
        drive_handshake(&mut client, &mut server);
        let data = vec![7u8; 50_000];
        let (n, mut out) = client.write(&data);
        assert_eq!(n, data.len());
        let mut got = 0;
        for _ in 0..100 {
            advance(Duration::from_millis(10));
            let mut acks = deliver(&mut server, &out);
            got += read_all(&mut server).len();
            acks.extend(server.take_outgoing());
            acks.extend(delack_expired(&mut server));
            advance(Duration::from_millis(10));
            out = deliver(&mut client, &acks);
            if out.is_empty() && client.info().unacked == 0 {
                break;
            }
        }
        assert_eq!(got, data.len());
        let (c, s) = (client.info(), server.info());
        assert_eq!(c.state, State::Established);
        assert_eq!(c.congestion, "cubic");
        assert_eq!((c.bytes_sent, c.bytes_acked), (50_000, 50_000));
        assert_eq!(s.bytes_received, 50_000);
        assert_eq!(c.data_segs_out, s.data_segs_in);
        assert_eq!(c.data_segs_out, 50_000u64.div_ceil(1460));
        assert_eq!((c.segs_out, c.segs_in), (s.segs_in, s.segs_out));
        assert_eq!((c.total_retrans, c.timeouts, c.undos), (0, 0, 0));
        assert_eq!(c.delivered, 50_000);
        assert_eq!(c.ca_state, info::CaState::Open);
        assert_eq!(c.hystart, Some(info::HyStartPhase::SlowStart));
        assert_eq!((c.ssthresh, c.slow_start_exit), (None, None));
        assert_eq!(c.cwnd_segs, c.cwnd / 1460);
        assert!(c.srtt.is_some() && c.rttvar.is_some() && c.min_rtt.is_some());
        assert!(c.delivery_rate.is_some());
        assert_eq!((c.unacked, c.send_queued, s.recv_queued), (0, 0, 0));
        assert_eq!(c.pacing_rate, None, "pacing is off");
        assert_eq!(c.ecn, EcnMode::Off);
        // What the handshake agreed on, as each end saw it.
        assert!(c.sack && s.sack);
        assert!(!c.timestamps && !s.timestamps, "cfg turns them off");
        assert!(!c.syn_data && !s.syn_data);
        let (ws, wr) = c.wscale.expect("both ends offer window scaling");
        assert_eq!(s.wscale, Some((wr, ws)));

        // Without window scaling, what is advertised is what the header
        // holds.
        let unscaled = |l, r| conf(l, r).no_window_scaling(true).recv_buf_size(1 << 20);
        let mut a = Conn::new(unscaled(40011, 80));
        let mut b = Conn::new(unscaled(80, 40011));
        drive_handshake(&mut a, &mut b);
        let (ia, ib) = (a.info(), b.info());
        assert_eq!((ia.wscale, ib.wscale), (None, None));
        assert_eq!((ia.rcv_wnd, ib.snd_wnd), (65535, 65535));
        assert!(
            c.busy_time >= Duration::from_millis(20),
            "{:?}",
            c.busy_time
        );
        assert_eq!(c.rwnd_limited, Duration::ZERO);
    }

    /// The minimum RTT outlives the scoreboard, which goes at TIME-WAIT:
    /// `info` read after the close, when a transfer is summed up, still
    /// has it, as Linux's `tcpi_min_rtt` does.
    #[test]
    fn info_keeps_min_rtt_through_time_wait() {
        freeze();
        let (mut client, mut server) = established(40007);
        let (_, out) = client.write(&[1; 1000]);
        advance(Duration::from_millis(10));
        let mut acks = deliver(&mut server, &out);
        acks.extend(delack_expired(&mut server));
        deliver(&mut client, &acks);
        let before = client.info().min_rtt;
        assert!(before.is_some());
        read_all(&mut server);
        let fin = client.close();
        let mut back = deliver(&mut server, &fin);
        back.extend(server.close());
        deliver(&mut client, &back);
        assert_eq!(client.state(), State::TimeWait);
        assert_eq!(client.info().min_rtt, before);
    }

    /// A writer blocked on a full send buffer is worth waking once a
    /// third of it is free, not for every byte an ACK frees.
    #[test]
    fn writable_once_a_third_of_the_send_buffer_is_free() {
        let (mut client, mut server) = established(40006);
        let (n, out) = client.write(&[1; 4096]);
        assert_eq!(n, 4096);
        assert!(!client.writable(), "full");
        // The first segment's ACK frees 1460 bytes, over a third of 4096.
        let mut ack = deliver(&mut server, &out[..1]);
        ack.extend(delack_expired(&mut server));
        assert!(!ack.is_empty());
        deliver(&mut client, &ack);
        assert!(client.writable());
    }

    /// Time with data waiting on a closed receive window counts as
    /// receive-window-limited, and as busy.
    #[test]
    fn info_times_a_receive_window_stall() {
        freeze();
        let (mut client, mut server) = established(40004);
        let (_, out) = client.write(&[1; 4096]);
        let acks = deliver(&mut server, &out);
        deliver(&mut client, &acks);
        client.write(&[2; 1000]);
        advance(Duration::from_millis(100));
        let i = client.info();
        assert_eq!(i.unacked, i.snd_wnd);
        assert_eq!(i.send_queued, 1000);
        assert!(
            i.rwnd_limited >= Duration::from_millis(100),
            "{:?}",
            i.rwnd_limited
        );
        assert!(i.busy_time >= i.rwnd_limited);
        assert_eq!(i.sndbuf_limited, Duration::ZERO);
    }

    #[test]
    fn graceful_close() {
        let mut client = Conn::new(cfg(40002, 80));
        let mut server = Conn::new(cfg(80, 40002));
        drive_handshake(&mut client, &mut server);

        // Client closes — FIN-WAIT-1.
        let pkts = client.close();
        assert_eq!(client.state(), State::FinWait1);
        assert_eq!(pkts.len(), 1);
        let fin = parse(&pkts[0]);
        assert!(fin.has_flag(flags::FIN));

        // Server sees FIN — CLOSE-WAIT.
        let ack_pkts = server.handle_segment(&fin);
        assert_eq!(server.state(), State::CloseWait);
        assert!(server.fin_received());
        let ack = parse(&ack_pkts[0]);

        // Client sees ACK of FIN — FIN-WAIT-2.
        let _ = client.handle_segment(&ack);
        assert_eq!(client.state(), State::FinWait2);

        // Server closes — LAST-ACK, sends FIN.
        let pkts = server.close();
        assert_eq!(server.state(), State::LastAck);
        let fin2 = parse(&pkts[0]);
        assert!(fin2.has_flag(flags::FIN));

        // Client acks server's FIN — enters TIME-WAIT.
        let pkts = client.handle_segment(&fin2);
        assert_eq!(client.state(), State::TimeWait);
        let ack2 = parse(&pkts[0]);

        // Server sees the ack — CLOSED.
        let _ = server.handle_segment(&ack2);
        assert_eq!(server.state(), State::Closed);
        assert!(server.is_closed());
    }

    #[test]
    fn late_ack_reset_after_peer_close_preserves_time_wait_and_unread_bytes() {
        let (mut client, mut server) = established(40479);
        let fin = client.close();
        let acks = deliver(&mut server, &fin);
        deliver(&mut client, &acks);
        let (_, mut response) = server.write(b"still draining to the other relay leg");
        response.extend(server.close());
        let final_acks = deliver(&mut client, &response);
        assert_eq!(client.state(), State::TimeWait);
        let deadline = client.time_wait_deadline;
        deliver(&mut server, &final_acks);
        assert_eq!(server.state(), State::Closed);
        let final_ack = final_acks.iter().find(|p| {
            let s = parse(p);
            s.has_flag(flags::ACK) && s.ack == client.recv_buf.as_ref().unwrap().nxt()
        }).expect("final ACK");
        let resets = deliver(&mut server, &[final_ack.clone()]);
        assert_eq!(resets.len(), 1);
        assert!(parse(&resets[0]).has_flag(flags::RST));
        assert!(deliver(&mut client, &resets).is_empty());
        assert_eq!(client.state(), State::TimeWait);
        assert_eq!(client.time_wait_deadline, deadline);
        assert!(!client.abnormal_end());
        assert_eq!(read_all(&mut client), b"still draining to the other relay leg");
    }

    #[test]
    fn abort_emits_rst() {
        let mut client = Conn::new(cfg(40003, 80));
        let mut server = Conn::new(cfg(80, 40003));
        drive_handshake(&mut client, &mut server);
        let pkts = client.abort();
        assert_eq!(client.state(), State::Closed);
        assert_eq!(pkts.len(), 1);
        let rst = parse(&pkts[0]);
        assert!(rst.has_flag(flags::RST));
    }

    /// Aborted once both ends have closed (a vclient torn down with
    /// connections in TIME-WAIT, say), nothing goes out: RFC 9293 §3.10.5
    /// sends a reset only from the states where the peer may still be
    /// waiting on us.
    #[test]
    fn abort_after_both_fins_sends_nothing() {
        let (mut client, mut server) = established(40008);
        let fin = client.close();
        let mut back = deliver(&mut server, &fin);
        back.extend(server.close());
        let last_ack = deliver(&mut client, &back);
        assert_eq!(client.state(), State::TimeWait);
        assert!(client.abort().is_empty(), "RST from TIME-WAIT");
        assert_eq!(client.state(), State::Closed);
        // LAST-ACK, its FIN not yet acknowledged.
        assert_eq!(server.state(), State::LastAck);
        assert!(server.abort().is_empty(), "RST from LAST-ACK");
        drop(last_ack);

        // Simultaneous close: CLOSING.
        let (mut a, mut b) = established(40009);
        let fa = a.close();
        let fb = b.close();
        deliver(&mut a, &fb);
        assert_eq!(a.state(), State::Closing);
        assert!(a.abort().is_empty(), "RST from CLOSING");
        drop(fa);

        // Still owed something, the peer gets its reset.
        let (mut c, _s) = established(40010);
        c.close();
        assert_eq!(c.state(), State::FinWait1);
        assert_eq!(c.abort().len(), 1);
    }

    #[test]
    fn closed_replies_with_rst() {
        let mut c = Conn::new(cfg(80, 40004));
        let seg = Segment {
            src_port: 40004,
            dst_port: 80,
            seq: 1000,
            ack: 0,
            flags: flags::SYN,
            window: 65535,
            ..Default::default()
        };
        let pkts = c.handle_segment(&seg);
        assert_eq!(pkts.len(), 1);
        let rst = parse(&pkts[0]);
        assert!(rst.has_flag(flags::RST));
    }

    fn established(port: u16) -> (Conn, Conn) {
        let mut client = Conn::new(cfg(port, 80));
        let mut server = Conn::new(cfg(80, port));
        drive_handshake(&mut client, &mut server);
        (client, server)
    }

    #[test]
    fn early_region_anchor_is_not_rearmed_by_later_sack(){
        let (mut c,_)=established(40492);
        c.cfg.middle_recovery=true;
        c.recovery_first_bytes=10*u64::from(c.mss);
        c.ca=LossState::Recovery;
        let now=c.now;
        let una=c.send_buf.as_ref().unwrap().una();
        let mss=c.mss as u32;
        c.snd_wnd=64*mss;
        c.score=Scoreboard::new(una,now);
        for i in 0..40 {c.score.on_send(una.wrapping_add(i*mss),mss,false,now,0);}
        c.score.begin_ack();
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(8*mss)}],now,None);
        c.rto_deadline=Some(now+Duration::from_secs(10));
        assert!(c.score.mark_head_lost());
        c.arm_early_region();
        assert!(c.recovery_probe.is_none(),"seven MSS of delivered tail is below threshold");
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(9*mss)}],now,None);
        c.arm_early_region();
        let first=c.recovery_probe.unwrap();
        assert_eq!(first.seq,una);
        assert_eq!(c.recovery_early_armed,1);
        c.now=now+Duration::from_millis(10);
        c.arm_early_region();
        assert_eq!(c.recovery_probe.unwrap().due,first.due);
        c.recovery_probe=None;
        c.arm_early_region();
        assert!(c.recovery_probe.is_none(),"same exhausted head must not rearm on ACK");
        assert_eq!(c.recovery_early_armed,1);
    }

    #[test]
    fn h3172_historical_recovery_exact_threshold_and_cadence(){
        let (mut c,_)=established(40497);
        c.cfg.middle_recovery=true;c.recovery_h2931=true;c.ca=LossState::Recovery;
        let now=c.now;let una=c.send_buf.as_ref().unwrap().una();let mss=c.mss as u32;
        c.recovery_first_bytes=100*u64::from(mss);c.snd_wnd=64*mss;
        c.score=Scoreboard::new(una,now);
        for i in 0..100 {c.score.on_send(una.wrapping_add(i*mss),mss,false,now,0);}
        c.score.begin_ack();
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(32*mss)}],now,None);
        c.rto_deadline=Some(now+Duration::from_secs(10));
        assert!(c.score.mark_head_lost());
        c.arm_early_region();assert!(c.recovery_probe.is_none());
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(33*mss)}],now,None);
        c.arm_early_region();assert!(c.recovery_probe.is_some());
        assert_eq!(c.recovery_head_delay(),(c.rto.srtt()/2).max(CLOCK_TICK));
        let old_wide=c.mss.saturating_mul(256) as u32;
        assert_eq!(old_wide,65535);
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(64*mss)}],now,None);
        assert!(c.score.sacked_bytes()>=old_wide);
        assert!(c.recovery_window_pressure());
        assert_eq!(c.recovery_head_delay(),(c.rto.srtt()/4).max(CLOCK_TICK));
        assert_eq!(c.recovery_wave_interval(),(c.rto.srtt()/4).max(CLOCK_TICK));
        c.recovery_h2931=false;
        assert!(!c.recovery_window_pressure());
        assert_eq!(c.recovery_head_delay(),(c.rto.srtt()/8).max(CLOCK_TICK));
    }

    #[test]
    fn urgent_recovery_delay_tracks_blocked_tail(){
        let (mut c,_)=established(40494);
        let now=c.now;
        let una=c.send_buf.as_ref().unwrap().una();
        let mss=c.mss as u32;
        c.score=Scoreboard::new(una,now);
        for i in 0..300 {c.score.on_send(una.wrapping_add(i*mss),mss,false,now,0);}
        c.score.begin_ack();
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(64*mss)}],now,None);
        let rtt=c.rto.srtt();
        c.cfg.middle_recovery=true;
        assert_eq!(c.recovery_head_delay(),(rtt/8).max(CLOCK_TICK));
        c.ca=LossState::Recovery;
        c.snd_wnd=80*mss;
        assert_eq!(c.score.sacked_bytes(),63*mss);
        assert!(!c.recovery_window_pressure(),"63 MSS below wide threshold despite window occupancy");
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(65*mss)}],now,None);
        assert_eq!(c.recovery_head_delay(),(rtt/16).max(CLOCK_TICK));
        assert_eq!(c.score.sacked_bytes(),64*mss);
        assert!(c.recovery_window_pressure(),"64 MSS and 80% window occupancy");
        c.rto_deadline=Some(now+Duration::from_secs(10));
        c.recovery_first_bytes=100*u64::from(mss);
        c.arm_early_region();
        assert!(c.recovery_probe.is_none(),"SACK alone is not loss evidence");
    }

    #[test]
    fn window_pressure_shortens_only_live_attempt_alarm(){
        let (mut c,_)=established(40495);
        let now=c.now;let una=c.send_buf.as_ref().unwrap().una();let mss=c.mss as u32;
        c.cfg.middle_recovery=true;
        c.ca=LossState::Recovery;c.snd_wnd=400*mss;
        c.score=Scoreboard::new(una,now);
        for i in 0..300{c.score.on_send(una.wrapping_add(i*mss),mss,false,now,0);}
        c.score.begin_ack();c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(300*mss)}],now,None);
        assert!(!c.recovery_window_pressure());
        let normal=c.recovery_wave_interval();
        c.recovery_probe=Some(RecoveryProbe{seq:una,len:mss,issued:now,due:None,remaining:4});
        c.rto_deadline=Some(now+normal*3);
        let fallback=c.rto_deadline;
        assert!(c.native_admit_at(una,mss,now,None));
        assert_eq!(c.recovery_last_attempt,Some((una,now)));
        assert_eq!(c.recovery_probe.unwrap().due,Some(now+normal));
        c.snd_wnd=320*mss;assert!(c.recovery_window_pressure());
        let fast=(c.rto.srtt()/16).max(CLOCK_TICK);assert_eq!(c.recovery_wave_interval(),fast);
        c.tighten_pressure_probe();assert_eq!(c.recovery_probe.unwrap().due,Some(now+fast));
        assert_eq!(c.recovery_probe.unwrap().remaining,4);assert_eq!(c.rto_deadline,fallback);
        c.tighten_pressure_probe();assert_eq!(c.recovery_pressure_counts[0],1);
        c.recovery_probe=None;c.tighten_pressure_probe();assert!(c.recovery_probe.is_none());
        c.ca=LossState::Loss;assert_eq!(c.recovery_wave_interval(),normal);
    }

    #[test]
    fn progress_rto_consumes_witness_and_preserves_feedback_turn(){
        let (mut c,_)=established(40493);
        c.cfg.middle_recovery=true;
        c.ca=LossState::Recovery;
        c.sack_ok=true;
        let now=c.now;
        let una=c.send_buf.as_ref().unwrap().una();
        let mss=c.mss as u32;
        c.snd_wnd=64*mss;
        c.score=Scoreboard::new(una,now);
        for i in 0..4 {c.score.on_send(una.wrapping_add(i*mss),mss,false,now,0);}
        c.score.begin_ack();
        c.score.sack(&[SackBlock{left:una.wrapping_add(mss),right:una.wrapping_add(4*mss)}],now,None);
        assert!(c.score.mark_head_lost());
        c.recovery_last_attempt=Some((una,now));
        assert!(!c.recovery_progress_rto());
        c.recovery_sack_progress=Some(now);
        assert!(c.recovery_progress_rto());
        assert_eq!(c.rto_deadline,Some(now+c.rto.srtt().max(CLOCK_TICK)));
        assert_eq!(c.recovery_progress_counts,[1,0]);
        assert!(!c.recovery_progress_rto(),"a consumed witness cannot postpone the next timeout");
        assert!(!c.recovery_budget_allows(1));
        c.recovery_first_bytes=10*u64::from(mss);
        assert!(c.recovery_budget_allows(mss));
        assert!(!c.recovery_budget_allows(mss+1));
        c.recovery_extra_bytes=u64::from(mss);
        assert!(!c.recovery_budget_allows(1));
    }

    /// Feed `pkts` to `to`, returning everything it sends in reply.
    fn deliver(to: &mut Conn, pkts: &[Vec<u8>]) -> Vec<Vec<u8>> {
        pkts.iter()
            .flat_map(|p| to.handle_segment(&parse(p)))
            .collect()
    }

    /// Let a pending delayed ACK go out, as its timer would within the
    /// round trip on a path of 40 ms or more.
    fn delack_expired(c: &mut Conn) -> Vec<Vec<u8>> {
        if c.delack_deadline.is_none() {
            return Vec::new();
        }
        c.delack_deadline = Some(test_now());
        c.tick()
    }

    /// Let the RTO run out: time moves on by as much.
    fn fire_rto(c: &mut Conn) -> Vec<Vec<u8>> {
        assert!(c.rto_deadline.is_some(), "RTO not armed");
        advance(c.rto.rto());
        c.rto_deadline = Some(test_now());
        // Not a loss probe, nor RACK's timer, which would have gone first.
        c.pto_deadline = None;
        c.reo_deadline = None;
        c.tick()
    }

    // Drive the actual deadline/tick path, without the deliberate timer
    // override in fire_rto(). Isolate ordinary RTO from early RACK/TLP.
    fn h3286_due(c: &mut Conn) -> Vec<Vec<u8>> {
        c.pto_deadline = None;
        c.reo_deadline = None;
        let due = c.rto_deadline.expect("actual RTO armed");
        let now = test_now();
        let wait = due.saturating_duration_since(now);
        assert!(wait > Duration::ZERO);
        let count = c.stats.timeouts;
        advance(wait - Duration::from_micros(1));
        c.tick();
        assert_eq!(c.stats.timeouts,count,"early timeout");
        advance(Duration::from_micros(1));
        c.tick()
    }

    #[test]
    fn h3286_regular_data_rto_ten_base_then_double_and_finite_limit() {
        for parity in [false,true] {
            for reverse in [false,true] {
                for high in [false,true] {
                    let conf = |l,r| {let mut x=cfg(l,r);x.linux_parity=parity;x};
                    let (client,server)=rtt_pair(conf,41001,Duration::from_millis(100));
                    let mut c=if reverse {server}else{client};
                    if high {
                        // Controlled valid estimator sample; drive the same
                        // real Conn deadline path at a base large enough to hit cap.
                        c.rto=RtoState::new(test_now()).with_linux_parity(parity);
                        c.rto.sample(Duration::from_secs(10));
                    }
                    let (_,data)=c.write(&[7;100]);
                    assert_eq!(data.len(),1);
                    let seq=parse(&data[0]).seq;
                    let base=c.rto.rto();
                    let cap=Duration::from_secs(120);
                    assert_eq!(c.rto_deadline,Some(test_now()+base));
                    let mut prev=base;
                    let mut level=0;
                    for n in 1..=REGULAR_RETRIES {
                        // Initial through tenth scheduled interval is base,
                        // including wait before the tenth physical timeout.
                        assert_eq!(c.rto_deadline,Some(test_now()+prev));
                        let out=h3286_due(&mut c);
                        assert!(out.iter().any(|p|parse(p).seq==seq),"attempt {n}");
                        assert!(!c.is_closed());
                        let next=base.saturating_mul(1u32 << n.saturating_sub(9)).min(cap);
                        if next>prev {level+=1;}
                        assert_eq!(c.rto.rto(),next);
                        assert_eq!(c.rto_deadline,Some(test_now()+next));
                        assert_eq!(c.info().backoff,level);
                        assert_eq!(c.info().consecutive_timeouts,n);
                        let count=c.stats.timeouts;
                        assert!(c.tick().is_empty(),"not due twice at same clock");
                        assert_eq!(c.stats.timeouts,count);
                        prev=next;
                    }
                    if high {assert_eq!(prev,cap);}
                    h3286_due(&mut c);
                    assert!(c.is_closed());
                    assert_eq!(c.next_deadline(),None);
                    assert!(c.tick().is_empty());
                }
            }
        }
    }

    #[test]
    fn h3286_fresh_ack_updates_base_after_loss_and_abort_disarms() {
        let (mut c,mut peer)=rtt_pair(cfg,41002,Duration::from_millis(100));
        let (_,data)=c.write(&[4;100]);
        assert_eq!(data.len(),1);
        let old=c.rto.rto();
        for _ in 0..10 {h3286_due(&mut c);}
        assert_eq!(c.rto.rto(),old*2);
        let resent=h3286_due(&mut c);
        assert_eq!(c.rto.rto(),old*4);
        let mut acks=deliver(&mut peer,&resent);
        acks.extend(delack_expired(&mut peer));
        deliver(&mut c,&acks);
        assert_eq!(c.send_buf.as_ref().unwrap().unacked(),0);
        assert_eq!(c.info().consecutive_timeouts,0);
        assert_eq!(c.info().backoff,0);
        assert_eq!(c.rto.rto(),old,"Karn excludes retransmitted sample and ACK clears phase");
        let (_,fresh)=c.write(&[5;100]);
        assert!(!fresh.is_empty());
        advance(Duration::from_millis(160));
        let mut acks=deliver(&mut peer,&fresh);
        acks.extend(delack_expired(&mut peer));
        deliver(&mut c,&acks);
        let updated=c.rto.rto();
        assert_ne!(updated,old,"new valid RTT updates estimator");
        c.write(&[6;100]);
        h3286_due(&mut c);
        assert_eq!(c.rto_deadline,Some(test_now()+updated));
        c.abort();
        assert!(c.is_closed());
        assert_eq!(c.next_deadline(),None);
        advance(updated*3);
        assert!(c.tick().is_empty());
    }

    #[test]
    fn h3286_fin_rto_ten_base_then_double_and_syn_backoff_is_unchanged() {
        freeze();
        let mut c=Conn::new(cfg(41003,80));
        c.connect();
        let base=c.rto.rto();
        h3286_due(&mut c);
        assert_eq!(c.rto.rto(),base*2);
        h3286_due(&mut c);
        assert_eq!(c.rto.rto(),base*4);
        assert_eq!(c.info().backoff,2);
        let (mut c,_)=established(41004);
        let fin=c.close();
        assert_eq!(fin.len(),1);
        assert!(parse(&fin[0]).has_flag(flags::FIN));
        let base=c.rto.rto();
        for n in 1u32..=12 {
            let out=h3286_due(&mut c);
            assert!(out.iter().any(|p|parse(p).has_flag(flags::FIN)));
            let next=base*(1u32<<n.saturating_sub(9));
            assert_eq!(c.rto_deadline,Some(test_now()+next));
            assert_eq!(c.rto.rto(),next);
        }
    }

    #[test]
    fn h3286_zero_window_backoff_is_unchanged_but_does_not_leak_to_data() {
        let (mut c,peer)=rtt_pair(cfg,41005,Duration::from_millis(100));
        c.write(&[7;100]);
        let una=c.send_buf.as_ref().unwrap().una();
        c.handle_segment(&bare_ack(&c,&peer,una,0));
        let base=c.rto.rto();
        h3286_due(&mut c);
        assert_eq!(c.rto.rto(),base*2);
        h3286_due(&mut c);
        assert_eq!(c.rto.rto(),base*4);
        assert_eq!(c.info().backoff,2);
        assert_eq!(c.info().consecutive_timeouts,0);
        c.handle_segment(&bare_ack(&c,&peer,una,4096));
        assert_eq!(c.rto.rto(),base);
        assert_eq!(c.info().backoff,0);
        assert_eq!(c.rto_deadline,Some(test_now()+base));
        h3286_due(&mut c);
        assert_eq!(c.rto.rto(),base);
    }

    fn read_all(c: &mut Conn) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = [0u8; 1024];
        loop {
            let n = c.read(&mut buf);
            if n == 0 {
                return out;
            }
            out.extend_from_slice(&buf[..n]);
        }
    }

    // A write held back by sender SWS avoidance must go out before the FIN,
    // not be overtaken by it.
    #[test]
    fn close_sends_held_back_data_before_fin() {
        let (mut client, mut server) = established(40010);
        let (_, first) = client.write(&[1u8; 100]);
        assert_eq!(first.len(), 1);
        let (n, held) = client.write(b"close-frame");
        assert_eq!(n, 11);
        assert!(held.is_empty(), "small write should wait for the ACK");

        let pkts = client.close();
        assert_eq!(client.state(), State::FinWait1);
        assert_eq!(pkts.len(), 2);
        let data = parse(&pkts[0]);
        let fin = parse(&pkts[1]);
        assert_eq!(data.payload, b"close-frame");
        assert!(!data.has_flag(flags::FIN));
        assert!(fin.has_flag(flags::FIN));
        assert_eq!(fin.seq, data.seq.wrapping_add(11));

        let mut all = first;
        all.extend(pkts);
        let acks = deliver(&mut server, &all);
        assert!(server.fin_received());
        let got = read_all(&mut server);
        assert_eq!(got.len(), 111);
        assert_eq!(&got[100..], b"close-frame");

        deliver(&mut client, &acks);
        assert_eq!(client.state(), State::FinWait2);
    }

    // Data waiting on the peer's window: the FIN has to wait too, and ACKs of
    // the data alone must not be taken for an ACK of the FIN.
    #[test]
    fn close_waits_for_window_limited_data() {
        let (mut client, mut server) = established(40011);
        client.snd_wnd = 50;
        let (n, pkts) = client.write(&[7u8; 100]);
        assert_eq!(n, 100);
        assert_eq!(pkts.len(), 1);
        assert_eq!(parse(&pkts[0]).payload.len(), 50);

        assert!(
            client.close().is_empty(),
            "FIN must not overtake queued data"
        );
        assert_eq!(client.state(), State::FinWait1);

        let acks = deliver(&mut server, &pkts);
        let rest = deliver(&mut client, &acks);
        assert_eq!(client.state(), State::FinWait1);
        assert_eq!(rest.len(), 2);
        assert_eq!(parse(&rest[0]).payload.len(), 50);
        assert!(parse(&rest[1]).has_flag(flags::FIN));

        let acks = deliver(&mut server, &rest);
        assert_eq!(read_all(&mut server), vec![7u8; 100]);
        assert!(server.fin_received());
        deliver(&mut client, &acks);
        assert_eq!(client.state(), State::FinWait2);
    }

    // The passive closer (CLOSE-WAIT → LAST-ACK) has the same ordering
    // constraint, and a second close() must not abandon the connection.
    #[test]
    fn last_ack_sends_held_back_data_before_fin() {
        let (mut client, mut server) = established(40012);
        let fin = client.close();
        let acks = deliver(&mut server, &fin);
        deliver(&mut client, &acks);
        assert_eq!(server.state(), State::CloseWait);

        let (_, first) = server.write(&[3u8; 100]);
        let (_, held) = server.write(b"tail");
        assert!(held.is_empty());
        let pkts = server.close();
        assert_eq!(server.state(), State::LastAck);
        assert!(server.close().is_empty());
        assert_eq!(server.state(), State::LastAck);
        assert_eq!(pkts.len(), 2);
        assert_eq!(parse(&pkts[0]).payload, b"tail");
        assert!(parse(&pkts[1]).has_flag(flags::FIN));

        let mut all = first;
        all.extend(pkts);
        let acks = deliver(&mut client, &all);
        assert_eq!(client.state(), State::TimeWait);
        let got = read_all(&mut client);
        assert_eq!(got.len(), 104);
        assert_eq!(&got[100..], b"tail");

        deliver(&mut server, &acks);
        assert!(server.is_closed());
    }

    // After a timeout the oldest unacknowledged data is resent; a FIN at
    // SND.UNA would tell the peer the stream ends before that data.
    #[test]
    fn rto_retransmits_data_before_fin() {
        let (mut client, mut server) = established(40013);
        let (_, lost_data) = client.write(b"payload");
        let lost_fin = client.close();
        assert_eq!(lost_data.len() + lost_fin.len(), 2);

        let re = fire_rto(&mut client);
        assert_eq!(re.len(), 1);
        let seg = parse(&re[0]);
        assert_eq!(seg.payload, b"payload");
        assert!(!seg.has_flag(flags::FIN));

        let acks = deliver(&mut server, &re);
        assert!(!server.fin_received());
        deliver(&mut client, &acks);
        assert_eq!(client.state(), State::FinWait1);

        let re = fire_rto(&mut client);
        assert_eq!(re.len(), 1);
        let fin = parse(&re[0]);
        assert!(fin.has_flag(flags::FIN));
        assert_eq!(fin.seq, seg.seq.wrapping_add(7));

        let acks = deliver(&mut server, &re);
        assert!(server.fin_received());
        assert_eq!(read_all(&mut server), b"payload");
        deliver(&mut client, &acks);
        assert_eq!(client.state(), State::FinWait2);
    }

    // close() in SYN-RECEIVED: sending the FIN at once would move SND.NXT
    // past what the handshake ACK acknowledges, and the ACK would draw a RST.
    #[test]
    fn close_in_syn_received_sends_fin_after_handshake() {
        let mut client = Conn::new(cfg(40014, 80));
        let mut server = Conn::new(cfg(80, 40014));
        let syn = client.connect();
        let synack = server.accept_syn(&parse(&syn[0]));
        assert!(server.close().is_empty());

        let ack = deliver(&mut client, &synack);
        let out = deliver(&mut server, &ack);
        assert_eq!(server.state(), State::FinWait1);
        assert_eq!(out.len(), 1);
        let fin = parse(&out[0]);
        assert!(fin.has_flag(flags::FIN));
        assert!(!fin.has_flag(flags::RST));

        let acks = deliver(&mut client, &out);
        assert_eq!(client.state(), State::CloseWait);
        deliver(&mut server, &acks);
        assert_eq!(server.state(), State::FinWait2);
    }

    // Both sides close with data still held back: the FINs cross, so each
    // side passes through CLOSING, and must still deliver its tail.
    #[test]
    fn simultaneous_close_with_held_back_data() {
        let (mut a, mut b) = established(40015);
        let (_, a1) = a.write(&[1u8; 100]);
        let (_, b1) = b.write(&[2u8; 100]);
        a.write(b"a-tail");
        b.write(b"b-tail");
        let mut a_out = a1;
        a_out.extend(a.close());
        let mut b_out = b1;
        b_out.extend(b.close());

        // The FINs and the tails cross in flight.
        let from_b = deliver(&mut b, &a_out);
        let from_a = deliver(&mut a, &b_out);
        deliver(&mut a, &from_b);
        deliver(&mut b, &from_a);

        for c in [&a, &b] {
            assert!(
                matches!(c.state(), State::TimeWait | State::Closed),
                "{:?}",
                c.state()
            );
        }
        let got_a = read_all(&mut a);
        let got_b = read_all(&mut b);
        assert_eq!(&got_a[100..], b"b-tail");
        assert_eq!(&got_b[100..], b"a-tail");
    }

    // The reply to a window probe is lost. The next probe draws another,
    // which shows the window open, and the data and FIN go out.
    #[test]
    fn lost_reply_to_a_window_probe_is_recovered() {
        let (mut client, mut server) = established(40016);
        client.snd_wnd = 0;
        let (_, none) = client.write(b"x");
        assert!(none.is_empty());
        assert!(client.close().is_empty());

        let probe = fire_persist(&mut client);
        assert_eq!(probe.len(), 1);
        let _lost_ack = deliver(&mut server, &probe);

        // Time passes: the probes are further apart than the throttle on
        // the replies they draw.
        server.last_oow_ack = None;
        let re = fire_persist(&mut client);
        let ack = deliver(&mut server, &re);
        let out = deliver(&mut client, &ack);
        assert_eq!(parse(&out[0]).payload, b"x");
        assert!(parse(out.last().unwrap()).has_flag(flags::FIN));
        deliver(&mut server, &out);
        assert!(server.fin_received());
        assert_eq!(read_all(&mut server), b"x");
    }

    // Draining a full receive buffer must advertise the reopened window
    // rather than leave the sender to its persist timer.
    #[test]
    fn read_reopening_window_sends_update() {
        let (mut client, mut server) = established(40017);
        let (n, mut pkts) = client.write(&[9u8; 4096]);
        assert_eq!(n, 4096);
        let mut last_window = None;
        while !pkts.is_empty() {
            let acks = deliver(&mut server, &pkts);
            last_window = acks.last().map(|a| parse(a).window);
            pkts = deliver(&mut client, &acks);
        }
        assert_eq!(last_window, Some(0));

        let (n, blocked) = client.write(b"more");
        assert_eq!(n, 4);
        assert!(blocked.is_empty());

        let mut buf = [0u8; 4096];
        assert_eq!(server.read(&mut buf), 4096);
        let update = server.take_outgoing();
        assert_eq!(update.len(), 1);
        assert!(parse(&update[0]).window > 0);

        // The update ACKs nothing new, but it is no duplicate ACK: the
        // sender must use the window it brings.
        let sent = deliver(&mut client, &update);
        assert_eq!(parse(&sent[0]).payload, b"more");
    }

    // The peer filled our whole window and its first segment was lost: its
    // pure ACKs now carry SEQ at the right edge. Their ACK field still counts.
    #[test]
    fn ack_at_right_edge_of_window_is_processed() {
        let small = |local, remote| {
            let mut c = cfg(local, remote);
            c.mss = 1024;
            c.recv_buf_size = 2048;
            c
        };
        let mut client = Conn::new(small(40018, 80));
        let mut server = Conn::new(small(80, 40018));
        drive_handshake(&mut client, &mut server);

        let (n, fill) = client.write(&[5u8; 2048]);
        assert_eq!((n, fill.len()), (2048, 2));
        deliver(&mut server, &fill[1..]); // the first segment is lost

        let (_, pong) = server.write(b"pong");
        let edge_ack = client.handle_segment(&parse(&pong[0]));
        let seg = parse(edge_ack.last().unwrap());
        assert_eq!(seg.payload.len(), 0);
        assert_eq!(
            seg.seq
                .wrapping_sub(server.recv_buf.as_ref().unwrap().nxt()),
            2048,
            "the ACK should sit exactly at the server's right edge"
        );

        deliver(&mut server, &edge_ack);
        assert_eq!(server.send_buf.as_ref().unwrap().unacked(), 0);
    }

    // A segment arriving ahead of a loss must not pull the advertised right
    // edge back: the sender is entitled to fill the window it was given.
    #[test]
    fn out_of_order_data_keeps_right_edge() {
        let (mut client, mut server) = established(40019);
        let (_, pkts) = client.write(&[4u8; 2920]);
        assert_eq!(pkts.len(), 2);
        let first_ack = parse(&deliver(&mut server, &pkts[1..])[0]);
        let rcv_nxt = server.recv_buf.as_ref().unwrap().nxt();
        assert_eq!(first_ack.ack, rcv_nxt);
        assert_eq!(first_ack.window, 4096, "edge moved back by the OOO bytes");

        let acks = deliver(&mut server, &pkts[..1]);
        let ack = parse(acks.last().unwrap());
        assert_eq!(
            ack.ack.wrapping_add(ack.window as u32),
            rcv_nxt.wrapping_add(4096)
        );
        assert_eq!(read_all(&mut server), vec![4u8; 2920]);
    }

    // Once the window is nearly full, SWS avoidance holds the right edge
    // where it is rather than advertising a zero window that retracts it.
    #[test]
    fn sws_avoidance_does_not_retract_edge() {
        let (mut client, mut server) = established(40020);
        let (_, pkts) = client.write(&[1u8; 2920]);
        let acks = deliver(&mut server, &pkts);
        // 1176 bytes free is below the 1460-byte SWS threshold, but the
        // edge advertised at connection start still stands.
        assert_eq!(parse(acks.last().unwrap()).window, 1176);

        // Reading 100 bytes would move the edge by less than the threshold:
        // no update is worth sending, and ACKs keep showing the same edge.
        let mut buf = [0u8; 4096];
        assert_eq!(server.read(&mut buf[..100]), 100);
        assert!(server.take_outgoing().is_empty());
        server.queue_ack();
        assert_eq!(parse(&server.take_outgoing()[0]).window, 1176);

        // Reading the rest opens it enough to be worth a window update.
        assert_eq!(server.read(&mut buf), 2820);
        let update = server.take_outgoing();
        assert_eq!(parse(&update[0]).window, 4096);
    }

    #[test]
    fn duplicate_syn_resends_syn_ack() {
        let mut client = Conn::new(cfg(40022, 80));
        let mut server = Conn::new(cfg(80, 40022));
        let syn = client.connect();
        let _lost_synack = server.accept_syn(&parse(&syn[0]));

        let again = deliver(&mut server, &fire_rto(&mut client));
        assert_eq!(again.len(), 1);
        let synack = parse(&again[0]);
        assert_eq!(synack.flags, flags::SYN | flags::ACK);
        let ack = deliver(&mut client, &again);
        assert_eq!(client.state(), State::Established);
        deliver(&mut server, &ack);
        assert_eq!(server.state(), State::Established);
    }

    // A receiver that stops reading closes its window under our data. While
    // it keeps answering, that is flow control, not a dead peer.
    #[test]
    fn zero_window_under_data_in_flight_is_not_a_timeout() {
        let (mut client, server) = established(40023);
        client.write(b"data the peer cannot take");
        let una = client.send_buf.as_ref().unwrap().una();
        let zero_window_ack = Segment {
            src_port: 80,
            dst_port: 40023,
            seq: server.send_buf.as_ref().unwrap().nxt(),
            ack: una,
            flags: flags::ACK,
            window: 0,
            ..Default::default()
        };
        for _ in 0..MAX_RETRIES * 2 {
            client.handle_segment(&zero_window_ack);
            let probe = fire_rto(&mut client);
            assert_eq!(parse(&probe[0]).seq, una);
            assert!(!client.is_closed());
        }

        // A peer that stops answering is gone after all: the last probe
        // above is the first of MAX_RETRIES unanswered ones.
        for _ in 1..MAX_RETRIES {
            fire_rto(&mut client);
        }
        assert!(!client.is_closed());
        fire_rto(&mut client);
        assert!(client.is_closed());
    }

    /// The same, with the backoff at MAX_RTO and the timer serviced late
    /// (a coarse tick): the peer answers every probe within a millisecond,
    /// yet the gap from its last answer to the next timeout exceeds
    /// MAX_RTO. That is no sign of a dead peer.
    #[test]
    fn zero_window_probes_survive_a_late_timer() {
        freeze();
        advance(MAX_RTO + Duration::from_millis(49));
        let (mut client, server) = established(40028);
        client.write(b"data the peer cannot take");
        let una = client.send_buf.as_ref().unwrap().una();
        let zero_window_ack = Segment {
            src_port: 80,
            dst_port: 40028,
            seq: server.send_buf.as_ref().unwrap().nxt(),
            ack: una,
            flags: flags::ACK,
            window: 0,
            ..Default::default()
        };
        for round in 0..MAX_RETRIES * 4 {
            client.handle_segment(&zero_window_ack);
            let rto = client.rto.rto();
            client.last_recv = test_now() - (rto + Duration::from_millis(49));
            fire_rto(&mut client);
            assert!(
                !client.is_closed(),
                "torn down at round {round}, rto {rto:?}"
            );
        }
    }

    // The FIN needs a byte of window. Sent past the right edge, it would
    // put every later segment's SEQ out of the peer's window.
    #[test]
    fn fin_waits_for_window_room() {
        let (mut client, mut server) = established(40024);
        client.snd_wnd = 100;
        let (_, data) = client.write(&[8u8; 100]);
        assert_eq!(data.len(), 1);
        assert!(client.close().is_empty());

        let acks = deliver(&mut server, &data);
        let fin = deliver(&mut client, &acks);
        assert!(parse(&fin[0]).has_flag(flags::FIN));
    }

    // A reader that has stopped reading still lets the peer close: the FIN
    // goes out as the persist probe and is taken into a zero window.
    #[test]
    fn fin_into_zero_window() {
        let (mut client, mut server) = established(40025);
        let (_, mut pkts) = client.write(&[6u8; 4096]);
        while !pkts.is_empty() {
            let acks = deliver(&mut server, &pkts);
            pkts = deliver(&mut client, &acks);
        }
        assert_eq!(client.snd_wnd, 0);
        assert!(client.close().is_empty());

        client.persist_deadline = Some(test_now());
        let fin = client.tick();
        assert!(parse(&fin[0]).has_flag(flags::FIN));
        let ack = deliver(&mut server, &fin);
        assert!(server.fin_received());
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);
        assert_eq!(read_all(&mut server).len(), 4096);
    }

    // TCP_NODELAY: a short write goes out with data still in flight, but
    // one the window cuts short does not.
    #[test]
    fn nodelay_sends_short_writes_at_once() {
        let (mut client, _server) = established(40400);
        let (_, first) = client.write(&[1; 10]);
        assert_eq!(first.len(), 1);
        let (_, held) = client.write(&[2; 10]);
        assert!(held.is_empty(), "Nagle holds the second write back");
        // Turning Nagle off sends what it was holding.
        let pushed = client.set_nodelay(true);
        assert_eq!(pushed.len(), 1);
        assert_eq!(parse(&pushed[0]).payload, [2; 10]);
        let (_, third) = client.write(&[3; 10]);
        assert_eq!(third.len(), 1, "sent without waiting for an ACK");
        assert_eq!(parse(&third[0]).payload, [3; 10]);

        // From the config, too.
        let mut client = Conn::new(cfg(40401, 80).nodelay(true));
        let mut server = Conn::new(cfg(80, 40401));
        drive_handshake(&mut client, &mut server);
        assert!(client.nodelay());
        assert_eq!(client.write(&[1; 10]).1.len(), 1);
        assert_eq!(client.write(&[2; 10]).1.len(), 1);

        // A segment the peer's window cuts short still waits for room.
        client.set_snd_wnd(20 + 1050);
        client.max_snd_wnd = 4000;
        assert_eq!(client.write(&[4; 1000]).1.len(), 1);
        let (n, trickle) = client.write(&[5; 100]);
        assert_eq!(n, 100);
        assert!(trickle.is_empty(), "sent a runt into a closing window");
    }

    // RFC 9293 §3.8.6.2.1: with data in flight, a segment is still worth
    // sending once it is at least half the largest window the peer has
    // offered, even if short of the MSS; a peer that never offers a full
    // segment's worth would otherwise get one segment per round trip.
    #[test]
    fn sender_sws_sends_half_the_max_window() {
        let (mut client, _server) = established(40027);
        client.set_snd_wnd(1000);
        client.max_snd_wnd = 1000;
        let (_, first) = client.write(&[1; 400]);
        assert_eq!(seqs(&first).len(), 1);
        let (_, second) = client.write(&[2; 1000]);
        assert_eq!(second.len(), 1, "600 bytes fit, over half the max window");
        assert_eq!(parse(&second[0]).payload.len(), 600);
        // Less than half is still held back.
        client.snd_wnd = 1400;
        let (_, third) = client.write(&[3; 10]);
        assert!(third.is_empty());
    }

    // A segment at RCV.NXT carrying data into our zero window still has
    // its ACK processed (RFC 9293 §3.10.7.4); only the payload is dropped.
    #[test]
    fn zero_window_still_takes_the_ack_of_a_data_segment() {
        let (mut client, mut server) = established(40026);
        let (_, mut pkts) = client.write(&[6u8; 4096]);
        while !pkts.is_empty() {
            let acks = deliver(&mut server, &pkts);
            pkts = deliver(&mut client, &acks);
        }
        assert_eq!(server.rcv_wnd_bytes(), 0);
        let (_, reply) = server.write(b"reply");
        let reply_end = server.send_buf.as_ref().unwrap().nxt();
        assert_eq!(parse(&reply[0]).seq.wrapping_add(5), reply_end);

        // The client's next data acknowledges the reply, but lands in a
        // closed window.
        let rcv_nxt = server.recv_buf.as_ref().unwrap().nxt();
        let seg = data_with_ack(&server, &client, reply_end, b"more", false);
        let out = server.handle_segment(&seg);
        assert_eq!(
            server.send_buf.as_ref().unwrap().una(),
            reply_end,
            "ACK ignored"
        );
        let ack = parse(&out[0]);
        assert_eq!(ack.ack, rcv_nxt, "the payload must not be taken");
        assert_eq!(ack.window, 0);
        assert_eq!(read_all(&mut server), vec![6u8; 4096]);
    }

    // Pure ACKs get no reply in CLOSING or TIME-WAIT, or two ends answering
    // each other's ACKs would never stop.
    #[test]
    fn closing_and_time_wait_do_not_answer_pure_acks() {
        let (mut a, mut b) = established(40026);
        let a_fin = a.close();
        let b_fin = b.close();
        let b_ack = deliver(&mut b, &a_fin);
        assert_eq!(b.state(), State::Closing);
        let a_ack = deliver(&mut a, &b_fin);
        assert_eq!(a.state(), State::Closing);

        let bare_ack = |c: &Conn| Segment {
            src_port: c.cfg.remote_port,
            dst_port: c.cfg.local_port,
            seq: c.recv_buf.as_ref().unwrap().nxt(),
            ack: c.send_buf.as_ref().unwrap().una(),
            flags: flags::ACK,
            window: 4096,
            ..Default::default()
        };
        assert!(a.handle_segment(&bare_ack(&a)).is_empty());

        deliver(&mut a, &b_ack);
        deliver(&mut b, &a_ack);
        assert_eq!(a.state(), State::TimeWait);
        assert!(a.handle_segment(&bare_ack(&a)).is_empty());
        // A retransmitted FIN is still answered.
        assert_eq!(deliver(&mut a, &b_fin).len(), 1);
    }

    #[test]
    fn syn_ack_window_is_not_scaled() {
        let mut client = Conn::new(ConnConfig {
            recv_buf_size: 1 << 20,
            ..cfg(40021, 80)
        });
        let mut server = Conn::new(ConnConfig {
            recv_buf_size: 1 << 20,
            ..cfg(80, 40021)
        });
        let syn = parse(&client.connect()[0]);
        assert_eq!(syn.window, 65535);
        let synack = parse(&server.accept_syn(&syn)[0]);
        assert!(server.wscale_ok);
        assert_eq!(synack.window, 65535);
        // Nor does the receiving end scale it.
        client.handle_segment(&synack);
        assert_eq!(client.snd_wnd, 65535);
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    impl Conn {
        /// Timeouts in a row without an answer, whether retransmissions or
        /// zero-window probes: how close the connection is to giving up.
        fn unanswered(&self) -> u32 {
            self.retries.max(self.probes_out)
        }
    }

    struct Side {
        conn: Conn,
        to_send: Vec<u8>,
        written: usize,
        received: Vec<u8>,
        close_called: bool,
    }

    /// Both ends stream data over a link that drops, duplicates and reorders
    /// segments, then close. Every byte must arrive, in order, before EOF,
    /// and both ends must finish the close handshake.
    fn lossy_run(seed: u64) {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (ts, sack) = (rng.below(2) == 0, rng.below(2) == 0);
        // Drawn apart, so each seed keeps the run it had before.
        let mut cc_rng = Rng(splitmix(seed ^ 0xCC) | 1);
        let mut small = |port| {
            let mut c = cfg(port, 80);
            c.congestion = CONTROLLERS[cc_rng.below(4) as usize];
            c.pacing = cc_rng.below(2) == 0;
            c.enable_timestamps = ts;
            c.enable_sack = sack;
            c.mss = 536;
            c.no_window_scaling = !ts;
            c.send_buf_size = 2048;
            c.recv_buf_size = 2048;
            c
        };
        let mut a = Conn::new(small(40100));
        let b = Conn::new({
            let mut c = small(80);
            c.remote_port = 40100;
            c
        });
        let syn = a.connect();

        let mut sides = [a, b].map(|conn| {
            let len = rng.below(20_000) as usize;
            Side {
                conn,
                to_send: (0..len).map(|_| rng.next() as u8).collect(),
                written: 0,
                received: Vec::new(),
                close_called: false,
            }
        });
        // links[i] carries segments sent by side i.
        // The handshake runs over the lossy link too.
        let mut links: [Vec<Vec<u8>>; 2] = [syn, Vec::new()];

        let done = |s: &[Side; 2]| {
            s.iter().all(|x| {
                x.close_called
                    && x.conn.fin_received()
                    && matches!(x.conn.state(), State::TimeWait | State::Closed)
            })
        };

        for step in 0..200_000 {
            if done(&sides) {
                break;
            }
            let i = rng.below(2) as usize;
            match rng.below(10) {
                // App writes a random chunk, then closes once all is written.
                0..=1 => {
                    let s = &mut sides[i];
                    if s.written < s.to_send.len() {
                        let end = (s.written + 1 + rng.below(1500) as usize).min(s.to_send.len());
                        let (n, out) = s.conn.write(&s.to_send[s.written..end]);
                        s.written += n;
                        links[i].extend(out);
                    } else if !s.close_called
                        && !matches!(s.conn.state(), State::Closed | State::SynSent)
                        && rng.below(4) == 0
                    {
                        s.close_called = true;
                        links[i].extend(s.conn.close());
                    }
                }
                // App reads a random amount.
                2..=3 => {
                    let s = &mut sides[i];
                    let mut buf = vec![0u8; 1 + rng.below(1500) as usize];
                    let n = s.conn.read(&mut buf);
                    s.received.extend_from_slice(&buf[..n]);
                    links[i].extend(s.conn.take_outgoing());
                }
                // Network delivers, drops, duplicates or reorders.
                4..=8 => {
                    if links[i].is_empty() {
                        continue;
                    }
                    let k = if rng.below(5) == 0 {
                        rng.below(links[i].len() as u64) as usize
                    } else {
                        0
                    };
                    let pkt = links[i].remove(k);
                    let fate = rng.below(20);
                    // Enough losses in a row make an end give up after
                    // MAX_RETRIES, which is correct but would make the run's
                    // outcome luck. The link stops losing while either end
                    // is halfway there, so giving up is the engine's fault.
                    let struggling = sides.iter().any(|s| s.conn.unanswered() >= MAX_RETRIES / 2);
                    if fate < 2 && !struggling {
                        continue;
                    }
                    if fate == 2 {
                        links[i].insert(0, pkt.clone());
                    }
                    let seg = parse(&pkt);
                    let peer = &mut sides[1 - i].conn;
                    // Side 1 plays the listener until the first SYN arrives.
                    let out = if peer.state() == State::Closed
                        && !peer.is_closed()
                        && seg.flags & (flags::SYN | flags::ACK) == flags::SYN
                    {
                        peer.accept_syn(&seg)
                    } else {
                        peer.handle_segment(&seg)
                    };
                    links[1 - i].extend(out);
                }
                // Time passes: fire whatever timer is armed.
                _ => {
                    if !links[0].is_empty() || !links[1].is_empty() {
                        continue;
                    }
                    // The clock does not really move, so neither would the
                    // challenge-ACK throttle's; a timer firing stands for
                    // more time than its interval, on both ends.
                    for s in sides.iter_mut() {
                        s.conn.last_oow_ack = None;
                    }
                    advance(Duration::from_micros(rng.below(20_000)));
                    let c = &mut sides[i].conn;
                    let now = test_now();
                    if c.rto_deadline.is_some() {
                        c.rto_deadline = Some(now);
                    }
                    if c.persist_deadline.is_some() {
                        c.persist_deadline = Some(now);
                    }
                    if c.reo_deadline.is_some() {
                        c.reo_deadline = Some(now);
                    }
                    if c.pto_deadline.is_some() {
                        c.pto_deadline = Some(now);
                    }
                    if c.delack_deadline.is_some() {
                        c.delack_deadline = Some(now);
                    }
                    if c.pace_deadline.is_some() {
                        c.pace_deadline = Some(now);
                    }
                    links[i].extend(c.tick());
                }
            }
            assert!(
                !sides[0].conn.is_closed() || sides[0].conn.fin_received(),
                "seed {seed} step {step}: side 0 torn down early"
            );
        }

        for s in &mut sides {
            s.received.extend(read_all(&mut s.conn));
        }
        assert!(
            done(&sides),
            "seed {seed}: did not finish: {:?} / {:?}",
            sides[0].conn,
            sides[1].conn
        );
        assert!(
            sides[1].received == sides[0].to_send,
            "seed {seed}: a→b stream corrupted"
        );
        assert!(
            sides[0].received == sides[1].to_send,
            "seed {seed}: b→a stream corrupted"
        );
    }

    /// Lose segments 1 and 4 of a ten-segment window. Fast retransmit
    /// repairs the first hole; the ACK for it is partial (it stops at the
    /// second hole), and RFC 6582 §3.2 has the sender retransmit the next
    /// hole on that ACK rather than wait for the RTO.
    fn partial_ack_run(sack: bool) {
        let conf = |local, remote| {
            let mut c = cfg(local, remote);
            c.mss = 1000;
            c.send_buf_size = 1 << 16;
            c.recv_buf_size = 1 << 16;
            c.enable_sack = sack;
            c
        };
        let mut client = Conn::new(conf(40200, 80));
        let mut server = Conn::new(conf(80, 40200));
        drive_handshake(&mut client, &mut server);
        let data: Vec<u8> = (0..10_000u32).map(|i| i as u8).collect();
        let (n, segs) = client.write(&data);
        assert_eq!(
            (n, segs.len()),
            (10_000, 10),
            "initial window is ten segments"
        );
        let lost: Vec<u32> = [1, 4].iter().map(|&i| parse(&segs[i]).seq).collect();

        let arrived: Vec<Vec<u8>> = segs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 1 && *i != 4)
            .map(|(_, s)| s.clone())
            .collect();
        let acks = deliver(&mut server, &arrived);
        let resent = deliver(&mut client, &acks);
        let resent_seqs: Vec<u32> = resent.iter().map(|p| parse(p).seq).collect();
        assert!(
            resent_seqs.contains(&lost[0]),
            "fast retransmit of the first hole"
        );
        if sack {
            // The SACKs in the duplicate ACKs already show the second hole
            // lost, so it goes out in the same round trip (RFC 6675), with
            // no partial ACK needed.
            assert!(
                resent_seqs.contains(&lost[1]),
                "SACK recovery resends both holes at once, sent {resent_seqs:?}"
            );
            let acks = deliver(&mut server, &resent);
            assert_eq!(parse(acks.last().unwrap()).ack, lost[0] + 9000);
            assert_eq!(read_all(&mut server), data);
            // The first of those ACKs is partial, stopping at the second
            // hole. That hole is below HighRxt, already resent this episode:
            // sending it again would be a spurious retransmission.
            assert!(
                acks.iter().any(|a| parse(a).ack == lost[1]),
                "a partial ACK up to the second hole"
            );
            let out = deliver(&mut client, &acks);
            assert!(
                !seqs(&out).contains(&lost[1]),
                "second hole retransmitted twice, sent {:?}",
                seqs(&out)
            );
            return;
        }

        let partial = deliver(&mut server, &resent);
        let seg = parse(partial.last().unwrap());
        assert_eq!(seg.ack, lost[1], "a partial ACK, up to the second hole");
        let out = deliver(&mut client, &partial);
        let out_seqs: Vec<u32> = out.iter().map(|p| parse(p).seq).collect();
        assert!(
            out_seqs.contains(&lost[1]),
            "sack={sack}: the partial ACK must retransmit the second hole, sent {out_seqs:?}"
        );

        deliver(&mut server, &out);
        assert_eq!(read_all(&mut server), data);
    }

    /// Segments 1 and 4 lost, and every ACK for the rest too, so only the
    /// RTO notices. After that one timeout, the ACKs the retransmissions
    /// draw must carry the repair through both holes (RFC 6582 §3.2 applies
    /// after a timeout too), not leave each hole to another, backed-off,
    /// timeout.
    #[test]
    fn one_rto_repairs_every_hole() {
        let conf = |local, remote| {
            let mut c = cfg(local, remote);
            c.mss = 1000;
            c.send_buf_size = 1 << 16;
            c.recv_buf_size = 1 << 16;
            c
        };
        let mut client = Conn::new(conf(40210, 80));
        let mut server = Conn::new(conf(80, 40210));
        drive_handshake(&mut client, &mut server);
        let data: Vec<u8> = (0..10_000u32).map(|i| (i * 7) as u8).collect();
        let (_, segs) = client.write(&data);
        let arrived: Vec<Vec<u8>> = segs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 1 && *i != 4)
            .map(|(_, s)| s.clone())
            .collect();
        let _lost_acks = deliver(&mut server, &arrived);

        let mut to_server = fire_rto(&mut client);
        for _ in 0..10 {
            if to_server.is_empty() {
                break;
            }
            let acks = deliver(&mut server, &to_server);
            to_server = deliver(&mut client, &acks);
        }
        let got = read_all(&mut server);
        assert_eq!(got.len(), data.len(), "stalled waiting for another RTO");
        assert_eq!(got, data);
    }

    /// A lost SYN is repaired by the RTO, but that timeout says nothing
    /// about the data that follows: the first data loss must still be
    /// repaired by fast retransmit, not left to another timeout.
    #[test]
    fn lost_syn_does_not_disable_fast_retransmit() {
        let mut client = Conn::new(big(40230, 80));
        let mut server = Conn::new(big(80, 40230));
        let _lost = client.connect();
        let syn = fire_rto(&mut client);
        let synack = server.accept_syn(&parse(&syn[0]));
        let ack = deliver(&mut client, &synack);
        deliver(&mut server, &ack);
        assert_eq!(server.state(), State::Established);
        assert_eq!(
            client.ca,
            LossState::Open,
            "timeout recovery outlived the SYN"
        );
        // After the lost SYN data starts from one segment. Stand in for the
        // round trips of slow start that would grow it, without the new
        // ACKs that would also clear any stale loss state.
        client.cc = make_cc(
            client.cfg.congestion,
            client.mss as u32,
            client.cfg.pacing,
            client.now,
            client.cfg.linux_parity,
            client.cfg.gentle_bbr1_startup,
            client.cfg.bbr_initial_pacing_rate,
            client.cfg.middle_recovery,
        );

        let (_, segs) = client.write(&[4; 10_000]);
        assert_eq!(segs.len(), 10);
        let dups = deliver(&mut server, &segs[1..]);
        let out = deliver(&mut client, &dups);
        assert!(client.in_recovery(), "no fast retransmit");
        assert!(seqs(&out).contains(&parse(&segs[0]).seq));
    }

    /// Rounds of: the sender fills its window, the receiver ACKs it all.
    fn stream_rounds(tx: &mut Conn, rx: &mut Conn, rounds: usize) {
        let (_, mut out) = tx.write(&vec![9; 1 << 20]);
        for _ in 0..rounds {
            let acks = deliver(rx, &out);
            read_all(rx);
            out = deliver(tx, &acks);
            out.extend(tx.take_outgoing());
        }
    }

    /// A lost SYN-ACK: the server's RTO fired with only the SYN-ACK out.
    /// That must not cut ssthresh to its two-segment floor, which would
    /// hold the connection in congestion avoidance for good; the data
    /// transfer starts from one segment (RFC 5681 §3.1) and slow-starts.
    #[test]
    fn lost_syn_ack_starts_from_the_loss_window_in_slow_start() {
        let conf = |l, r| big(l, r).send_buf_size(1 << 20).recv_buf_size(1 << 20);
        let mut client = Conn::new(conf(40232, 80));
        let mut server = Conn::new(conf(80, 40232));
        let syn = client.connect();
        let _lost = server.accept_syn(&parse(&syn[0]));
        let synack = fire_rto(&mut server);
        let ack = deliver(&mut client, &synack);
        deliver(&mut server, &ack);
        assert_eq!(server.state(), State::Established);
        let mss = server.mss as u32;
        assert_eq!(server.cc.cwnd(), mss, "loss window");
        assert_eq!(server.rto.rto(), Duration::from_secs(3));
        stream_rounds(&mut server, &mut client, 4);
        assert!(
            server.cc.cwnd() >= 16 * mss,
            "not in slow start: cwnd {}",
            server.cc.cwnd() / mss
        );
    }

    /// The client's controller is rebuilt when the SYN-ACK brings the
    /// peer's MSS; a SYN lost before it still means the loss window.
    #[test]
    fn lost_syn_starts_the_client_from_the_loss_window() {
        let mut client = Conn::new(big(40233, 80));
        let mut server = Conn::new(big(80, 40233));
        let _lost = client.connect();
        let syn = fire_rto(&mut client);
        let synack = server.accept_syn(&parse(&syn[0]));
        deliver(&mut client, &synack);
        assert_eq!(client.state(), State::Established);
        assert_eq!(client.cc.cwnd(), client.mss as u32);
        let (_, segs) = client.write(&[1; 5000]);
        assert_eq!(segs.len(), 1, "one segment, not the initial window");
    }

    /// A blackout loses a whole flight of a few hundred segments. After
    /// the RTO all of it counts as lost (RFC 5681 §3.1), and slow start
    /// resends it at a doubling rate: a logarithmic number of round trips,
    /// not one per segment.
    fn blackout_run(sack: bool, port: u16) {
        let conf = |l, r| {
            big(l, r)
                .send_buf_size(1 << 22)
                .recv_buf_size(1 << 20)
                .enable_sack(sack)
        };
        let mut client = Conn::new(conf(port, 80));
        let mut server = Conn::new(conf(80, port));
        drive_handshake(&mut client, &mut server);
        let data: Vec<u8> = (0..1u32 << 22).map(|i| ((i * 13) >> 5) as u8).collect();
        let (n, mut out) = client.write(&data);
        assert_eq!(n, data.len());
        let mut received = Vec::new();
        while out.len() < 300 {
            let acks = deliver(&mut server, &out);
            received.extend(read_all(&mut server));
            out = deliver(&mut client, &acks);
        }
        let lost = out.len();
        let recover = client.send_buf.as_ref().unwrap().nxt();

        let mut out = fire_rto(&mut client);
        let mut rtts = 0;
        while seq_before(client.send_buf.as_ref().unwrap().una(), recover) {
            rtts += 1;
            assert!(
                rtts <= 20,
                "sack={sack}: {lost} lost segments, {rtts} round trips"
            );
            let mut acks = deliver(&mut server, &out);
            acks.extend(delack_expired(&mut server));
            received.extend(read_all(&mut server));
            out = deliver(&mut client, &acks);
        }
        assert!(
            rtts <= 2 * (lost as f64).log2().ceil() as usize,
            "sack={sack}: {rtts} round trips for {lost} segments"
        );
        received.extend(read_all(&mut server));
        assert_eq!(received[..], data[..received.len()]);
    }

    #[test]
    fn blackout_recovers_in_log_round_trips() {
        blackout_run(false, 40235);
        blackout_run(true, 40236);
    }

    fn big(local: u16, remote: u16) -> ConnConfig {
        let mut c = cfg(local, remote);
        c.mss = 1000;
        c.send_buf_size = 1 << 16;
        c.recv_buf_size = 1 << 16;
        c
    }

    /// One round trip of data, so the sender has seen a scaled window. The
    /// SYN-ACK's is unscaled and rounds differently, which would make the
    /// first ACK after it a window update rather than a duplicate.
    fn warm_up(client: &mut Conn, server: &mut Conn) {
        let (_, data) = client.write(&[0; 100]);
        let mut acks = deliver(server, &data);
        read_all(server);
        acks.extend(server.take_outgoing());
        deliver(client, &acks);
    }

    /// A connected pair whose round trips take `rtt`, timed by both ends:
    /// the handshake's, and a round trip of data as [`warm_up`] sends.
    fn rtt_pair(conf: impl Fn(u16, u16) -> ConnConfig, port: u16, rtt: Duration) -> (Conn, Conn) {
        // The round trips here are simulated, often sub-millisecond: real
        // time passing between steps on a busy machine must not add to them.
        freeze();
        let mut client = Conn::new(conf(port, 80));
        let mut server = Conn::new(conf(80, port));
        let syn = client.connect();
        advance(rtt / 2);
        let synack = server.accept_syn(&parse(&syn[0]));
        advance(rtt / 2);
        let ack = deliver(&mut client, &synack);
        advance(rtt / 2);
        deliver(&mut server, &ack);
        let (_, data) = client.write(&[0; 100]);
        advance(rtt / 2);
        let mut acks = deliver(&mut server, &data);
        read_all(&mut server);
        acks.extend(server.take_outgoing());
        advance(rtt / 2);
        deliver(&mut client, &acks);
        (client, server)
    }

    fn seqs(pkts: &[Vec<u8>]) -> Vec<u32> {
        pkts.iter().map(|p| parse(p).seq).collect()
    }

    /// The first segment is lost and the duplicate ACKs for the rest are
    /// held up until after the RTO has fired. They report the same loss the
    /// timeout already handled, so they must not start fast recovery on top
    /// of it (RFC 6582 §3.2 step 1, §4.1): that would cut ssthresh a second
    /// time and inflate cwnd from one segment to half the old flight.
    #[test]
    fn duplicate_acks_below_rto_recover_do_not_fast_retransmit() {
        let mut client = Conn::new(big(40225, 80));
        let mut server = Conn::new(big(80, 40225));
        drive_handshake(&mut client, &mut server);
        warm_up(&mut client, &mut server);
        let (_, segs) = client.write(&[3; 10_000]);
        assert_eq!(segs.len(), 10);
        let late_dups = deliver(&mut server, &segs[1..]);
        assert!(late_dups.len() >= 3);

        let rexmit = fire_rto(&mut client);
        assert_eq!(seqs(&rexmit), vec![parse(&segs[0]).seq]);
        let cwnd = client.cc.cwnd();
        let out = deliver(&mut client, &late_dups);
        assert!(!client.in_recovery(), "fast recovery during RTO recovery");
        assert_eq!(client.cc.cwnd(), cwnd);
        assert!(
            !seqs(&out).contains(&parse(&segs[0]).seq),
            "resent again, sent {:?}",
            seqs(&out)
        );
    }

    /// Segments 0 and 5 lost, and the duplicate ACKs held up until the RTO
    /// has resent segment 0. They report nothing that left the network
    /// since the timeout, so with cwnd at one segment they send nothing,
    /// and leave cwnd alone. The partial ACK for segment 0 then resends
    /// segment 5, skipping the SACKed segments around it, and only once. A
    /// HighRxt left over from an earlier recovery must not hide the hole.
    #[test]
    fn duplicate_acks_during_rto_recovery_resend_sacked_holes() {
        let mut client = Conn::new(big(40228, 80));
        let mut server = Conn::new(big(80, 40228));
        drive_handshake(&mut client, &mut server);
        warm_up(&mut client, &mut server);
        let (_, segs) = client.write(&[3; 10_000]);
        assert_eq!(segs.len(), 10);
        let arrived: Vec<Vec<u8>> = segs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 0 && *i != 5)
            .map(|(_, s)| s.clone())
            .collect();
        let late_dups = deliver(&mut server, &arrived);

        let rexmit = fire_rto(&mut client);
        assert_eq!(seqs(&rexmit), vec![parse(&segs[0]).seq]);
        let cwnd = client.cc.cwnd();
        let out = deliver(&mut client, &late_dups);
        assert!(out.is_empty(), "past cwnd, sent {:?}", seqs(&out));
        assert!(!client.in_recovery());
        assert_eq!(client.cc.cwnd(), cwnd);

        // The partial ACK the first retransmission draws stops at segment
        // 5: the go-back-N resend goes straight to it.
        let partial = deliver(&mut server, &rexmit);
        assert_eq!(parse(partial.last().unwrap()).ack, parse(&segs[5]).seq);
        let out = deliver(&mut client, &partial);
        assert_eq!(
            seqs(&out),
            vec![parse(&segs[5]).seq],
            "the SACKed-around hole, once"
        );
        let acks = deliver(&mut server, &out);
        assert_eq!(read_all(&mut server).len(), 10_000);
        assert!(deliver(&mut client, &acks).is_empty(), "hole resent twice");
        assert_eq!(client.ca, LossState::Open);
    }

    /// With SACK, an ACK reporting newly SACKed data is a duplicate even
    /// if its window moved (RFC 6675 §2): here the receiver's application
    /// reads as the segments behind the hole arrive, so every one of the
    /// ACKs they draw carries a different window.
    #[test]
    fn sack_duplicates_count_despite_window_changes() {
        let mut client = Conn::new(big(40240, 80));
        let mut server = Conn::new(big(80, 40240));
        drive_handshake(&mut client, &mut server);
        warm_up(&mut client, &mut server);
        let (_, segs) = client.write(&[8; 10_000]);
        assert_eq!(segs.len(), 10);
        let mut dups = deliver(&mut server, &segs[1..]);
        for (i, d) in dups.iter_mut().enumerate() {
            let mut seg = parse(d);
            assert!(!get_sack_blocks(&seg.options).is_empty());
            seg.window = seg.window.wrapping_sub(i as u16 + 1);
            *d = seg.marshal();
        }
        let out = deliver(&mut client, &dups);
        assert!(client.in_recovery(), "no fast retransmit");
        assert!(seqs(&out).contains(&parse(&segs[0]).seq));
    }

    /// RFC 6675 §5: one ACK that SACKs more than two segments' worth above
    /// the first unacknowledged byte shows it lost (IsLost), and starts
    /// recovery without waiting for two more duplicates that may never
    /// come.
    #[test]
    fn sack_recovery_starts_once_the_scoreboard_shows_loss() {
        let mut client = Conn::new(big(40241, 80));
        let mut server = Conn::new(big(80, 40241));
        drive_handshake(&mut client, &mut server);
        warm_up(&mut client, &mut server);
        let (_, segs) = client.write(&[8; 10_000]);
        assert_eq!(segs.len(), 10);
        // Segments 1-3 arrive, but only the last ACK does: it SACKs all
        // three.
        let dups = deliver(&mut server, &segs[1..4]);
        let out = deliver(&mut client, &dups[dups.len() - 1..]);
        assert!(client.in_recovery(), "no recovery on IsLost");
        assert_eq!(seqs(&out)[0], parse(&segs[0]).seq);

        // Two segments SACKed are not yet enough: RACK gives the first a
        // quarter of the round trip to turn up (RFC 8985 §6.2 step 4).
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40242, rtt);
        let (_, segs) = client.write(&[8; 10_000]);
        advance(rtt / 2);
        let dups = deliver(&mut server, &segs[1..3]);
        advance(rtt / 2);
        deliver(&mut client, &dups[dups.len() - 1..]);
        assert!(!client.in_recovery());
        assert!(client.reo_deadline.is_some(), "reordering timer");
    }

    // --- RACK-TLP (RFC 8985) ---------------------------------------------

    /// Let whatever timer is due by now run (RACK's, the loss probe's,
    /// the RTO's), without moving it forward.
    fn tick_due(c: &mut Conn) -> Vec<Vec<u8>> {
        c.tick()
    }

    /// Segment 0 of ten lost, 1 and 2 SACKed a round trip later: fewer
    /// than DupThresh and no reordering seen, so RACK gives segment 0 a
    /// quarter of the minimum RTT on top of the round trip, and then
    /// retransmits it without waiting for the RTO or a third duplicate.
    #[test]
    fn rack_marks_a_loss_once_the_reordering_window_passes() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40700, rtt);
        let (_, segs) = client.write(&[8; 10_000]);
        advance(rtt / 2);
        let dups = deliver(&mut server, &segs[1..3]);
        advance(rtt / 2);
        assert!(deliver(&mut client, &dups).is_empty());
        let due = client.reo_deadline.expect("reordering timer");
        // Due a quarter RTT after the round trip of segment 0, which went
        // out together with segments 1 and 2.
        let wait = due.saturating_duration_since(test_now());
        assert!(
            wait > Duration::from_millis(20) && wait <= Duration::from_millis(26),
            "{wait:?}"
        );
        advance(Duration::from_millis(10));
        assert!(tick_due(&mut client).is_empty(), "not yet");
        advance(Duration::from_millis(20));
        let out = tick_due(&mut client);
        assert_eq!(
            seqs(&out)[..1],
            [parse(&segs[0]).seq],
            "RACK retransmission"
        );
        assert!(client.in_recovery());
        assert_eq!(client.retries, 0, "no RTO");
    }

    /// The same, but segment 0 was only reordered: it arrives within the
    /// window, so nothing is resent, no recovery starts, and RACK learns
    /// the path reorders.
    #[test]
    fn reordering_within_the_window_is_not_loss() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40701, rtt);
        let (_, segs) = client.write(&[8; 10_000]);
        advance(rtt / 2);
        let mut acks = deliver(&mut server, &segs[1..3]);
        advance(Duration::from_millis(10));
        acks.extend(deliver(&mut server, &segs[..1]));
        acks.extend(deliver(&mut server, &segs[3..]));
        acks.extend(delack_expired(&mut server));
        advance(rtt / 2);
        let out = deliver(&mut client, &acks);
        let resent: Vec<u32> = seqs(&out)
            .into_iter()
            .filter(|&s| seq_before(s, parse(&segs[9]).seq + 1000))
            .collect();
        assert!(resent.is_empty(), "resent {resent:?}");
        assert!(!client.in_recovery());
        assert!(client.score.reordering_seen());
        assert_eq!(client.reo_deadline, None);
        advance(rtt);
        assert!(
            tick_due(&mut client)
                .iter()
                .all(|p| parse(p).payload.is_empty())
        );
    }

    /// Three SACKed segments show the loss at once while no reordering has
    /// been seen (RFC 8985 §6.2 step 4's DupThresh).
    #[test]
    fn three_sacked_segments_mark_the_loss_at_once() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40702, rtt);
        let (_, segs) = client.write(&[8; 10_000]);
        advance(rtt / 2);
        let dups = deliver(&mut server, &segs[1..4]);
        advance(rtt / 2);
        let out = deliver(&mut client, &dups);
        assert!(client.in_recovery());
        assert_eq!(seqs(&out)[0], parse(&segs[0]).seq);
    }

    /// The last two segments of a flight are lost. No ACK will ever show
    /// it, and before RACK-TLP only the RTO found it. The loss probe goes
    /// out two SRTTs after the last ACK instead, resending the last
    /// segment; its SACK has RACK find the one before it lost, and fast
    /// recovery repairs it: no timeout.
    #[test]
    fn tail_loss_probe_recovers_without_an_rto() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40703, rtt);
        let data: Vec<u8> = (0..10_000u32).map(|i| (i * 3) as u8).collect();
        let (_, segs) = client.write(&data);
        advance(rtt / 2);
        let mut acks = deliver(&mut server, &segs[..8]);
        acks.extend(delack_expired(&mut server));
        advance(rtt / 2);
        deliver(&mut client, &acks);
        let pto = client.pto_deadline.expect("loss probe armed");
        let rto = client.rto_deadline.unwrap();
        assert!(pto < rto, "the probe comes before the RTO");
        let wait = pto.saturating_duration_since(test_now());
        assert!(wait >= 2 * client.rto.srtt(), "{wait:?}");

        advance(wait);
        let probe = tick_due(&mut client);
        assert_eq!(seqs(&probe), vec![parse(&segs[9]).seq], "the last segment");
        assert_eq!(
            client.tlp_end,
            Some(client.send_buf.as_ref().unwrap().nxt())
        );
        advance(rtt / 2);
        let acks = deliver(&mut server, &probe);
        // A little over the round trip: RACK takes no sample from a
        // retransmission delivered sooner than the minimum RTT, and what
        // the real clock adds between calls would decide which it is.
        advance(rtt / 2 + Duration::from_millis(1));
        let mut out = deliver(&mut client, &acks);
        if out.is_empty() {
            // One SACKed segment: RACK waits out its reordering window.
            advance(
                client
                    .reo_deadline
                    .unwrap()
                    .saturating_duration_since(test_now()),
            );
            out = tick_due(&mut client);
        }
        assert_eq!(seqs(&out), vec![parse(&segs[8]).seq]);
        advance(rtt / 2);
        let acks = deliver(&mut server, &out);
        advance(rtt / 2);
        deliver(&mut client, &acks);
        assert_eq!(read_all(&mut server), data);
        assert_eq!(client.retries, 0, "no RTO");
        assert_eq!(client.send_buf.as_ref().unwrap().unacked(), 0);
    }

    /// A probe for a flight of one segment also allows for a delayed ACK
    /// (RFC 8985 §7.2); and none is scheduled without SACK.
    #[test]
    fn loss_probe_timing() {
        let rtt = Duration::from_millis(50);
        let (mut client, _server) = rtt_pair(big, 40704, rtt);
        client.write(&[1; 500]);
        let wait = client
            .pto_deadline
            .unwrap()
            .saturating_duration_since(test_now());
        let srtt = client.rto.srtt();
        let want = (2 * srtt + TLP_MAX_ACK_DELAY).min(client.rto.rto());
        assert!(
            wait.abs_diff(want) < Duration::from_millis(1),
            "{wait:?} vs {want:?}"
        );

        let (mut client, _server) = rtt_pair(|l, r| big(l, r).enable_sack(false), 40705, rtt);
        client.write(&[1; 500]);
        assert_eq!(client.pto_deadline, None);
    }

    /// A loss probe of new data counts as a probe too: only one at a time,
    /// and the RTO is the last resort after it.
    #[test]
    fn loss_probe_sends_new_data_first() {
        let rtt = Duration::from_millis(100);
        let (mut client, _server) = rtt_pair(big, 40706, rtt);
        let (_, segs) = client.write(&[2; 30_000]);
        assert_eq!(segs.len(), 10, "cwnd holds back the rest");
        let next = parse(&segs[9]).seq + 1000;
        advance(
            client
                .pto_deadline
                .unwrap()
                .saturating_duration_since(test_now()),
        );
        let probe = tick_due(&mut client);
        assert_eq!(seqs(&probe), vec![next]);
        assert_eq!(client.pto_deadline, None);
        assert!(client.rto_deadline.is_some());
        // No second probe while the first is out.
        client.pto_deadline = Some(test_now());
        assert!(tick_due(&mut client).is_empty());
    }

    /// The receiver SACKed segment 1, then acknowledged only segment 0:
    /// it has dropped segment 1 (reneged). The RTO, which forgets SACKs,
    /// fires a moment later rather than a whole RTO later, and resends it.
    #[test]
    fn reneged_sacks_are_acted_on_soon() {
        let rtt = Duration::from_millis(100);
        let (mut client, server) = rtt_pair(big, 40720, rtt);
        let (_, segs) = client.write(&[4; 5000]);
        let seq = |i: usize| parse(&segs[i]).seq;
        let mut sack = bare_ack(&client, &server, seq(0), 0xFFFF);
        sack.options = vec![sack_option(&[SackBlock {
            left: seq(1),
            right: seq(2),
        }])];
        advance(rtt);
        client.handle_segment(&sack);
        client.handle_segment(&bare_ack(&client, &server, seq(1), 64));
        let wait = client
            .rto_deadline
            .unwrap()
            .saturating_duration_since(test_now());
        assert!(
            wait <= client.rto.srtt() / 2 + Duration::from_millis(1),
            "{wait:?}"
        );
        advance(wait);
        client.pto_deadline = None;
        let out = client.tick();
        assert_eq!(seqs(&out), vec![seq(1)]);
        assert_eq!(client.score.sacked_segs(), 0, "SACKs forgotten");
    }

    // --- Spurious retransmissions (RFC 3708, 3522, 5682, 4015) ------------

    /// Eifel looks at the ACK of the retransmission, not at the first one
    /// advancing SND.UNA: one short of it may acknowledge a segment resent
    /// in an earlier episode, and echo that segment's older timestamp.
    #[test]
    fn eifel_waits_for_the_ack_of_the_retransmission() {
        let (mut client, _server, segs, late_and_rexmit) = spurious_fast_retransmit(true, 40735);
        // Stand in for a first retransmission ending past what this ACK
        // covers.
        let end = parse(&segs[9]).seq;
        client.undo.eifel_end = Some(end);
        advance(Duration::from_millis(50));
        deliver(&mut client, &late_and_rexmit[..1]);
        assert!(client.in_recovery(), "undone on the wrong ACK");
        assert_eq!(client.undo.eifel_end, Some(end), "still waiting");
    }

    /// Segment 0 is only delayed, past three later ones: RACK has fast
    /// recovery resend it and halve ssthresh. `ts` turns timestamps on.
    /// Returns the pair, the flight, and what the server sent back for the
    /// late original.
    fn spurious_fast_retransmit(ts: bool, port: u16) -> (Conn, Conn, Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(|l, r| big(l, r).enable_timestamps(ts), port, rtt);
        let (_, segs) = client.write(&[6; 10_000]);
        advance(rtt / 2);
        let dups = deliver(&mut server, &segs[1..4]);
        advance(rtt / 2);
        let rexmit = deliver(&mut client, &dups);
        assert!(client.in_recovery());
        assert_eq!(seqs(&rexmit)[0], parse(&segs[0]).seq);
        assert!(client.cc.ssthresh() < u32::MAX);
        advance(Duration::from_millis(5));
        let late = deliver(&mut server, &segs[..1]);
        (client, server, segs, [late, rexmit].concat())
    }

    /// A burst loses segments 1 to 20, and segment 0 is only delayed. The
    /// late original's ACK shows its own retransmission needless, but not
    /// the others: retransmissions are in flight and more is deemed lost,
    /// so fast recovery goes on and repairs the burst, rather than undo
    /// and leave what it had not resent yet for the RTO.
    #[test]
    fn eifel_does_not_undo_real_losses() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) =
            rtt_pair(|l, r| big(l, r).enable_timestamps(true), 40736, rtt);
        client.cc.set_cwnd(60_000);
        let (_, segs) = client.write(&[5; 40_000]);
        let (s0, s1) = (parse(&segs[0]).seq, parse(&segs[1]).seq);
        let idx = |s: u32| s.wrapping_sub(s0) / s1.wrapping_sub(s0);
        advance(rtt / 2);
        let mut acks = Vec::new();
        for seg in &segs[21..25] {
            acks.extend(deliver(&mut server, std::slice::from_ref(seg)));
        }
        advance(rtt / 2);
        let mut rexmits = Vec::new();
        for a in &acks {
            rexmits.extend(deliver(&mut client, std::slice::from_ref(a)));
        }
        assert!(client.in_recovery());
        assert!(
            client.score.lost_bytes() > 0,
            "more to resend than cwnd let go"
        );
        advance(Duration::from_millis(5));
        let late = deliver(&mut server, &segs[..1]);
        let out = deliver(&mut client, &late);
        assert!(client.in_recovery(), "undone with losses unrepaired");
        assert_eq!(client.info().undos, 0);
        // The rest arrives: the originals from 25 on, and the resends.
        let mut to_server: Vec<Vec<u8>> = segs[25..].to_vec();
        to_server.extend(rexmits);
        to_server.extend(out);
        let t0 = test_now();
        let rto_in = client.rto_deadline.unwrap().saturating_duration_since(t0);
        let mut resent_20 = None;
        for _ in 0..40 {
            advance(Duration::from_millis(10));
            let mut acks = deliver(&mut server, &to_server);
            read_all(&mut server);
            acks.extend(server.take_outgoing());
            acks.extend(delack_expired(&mut server));
            advance(Duration::from_millis(10));
            let mut out = deliver(&mut client, &acks);
            out.extend(client.tick());
            if resent_20.is_none() && seqs(&out).into_iter().any(|s| idx(s) == 20) {
                resent_20 = Some(test_now() - t0);
            }
            to_server = out;
        }
        assert!(
            resent_20.is_some_and(|t| t < rto_in),
            "segment 20 resent after {resent_20:?}, the RTO due in {rto_in:?}"
        );
    }

    /// Without timestamps, the D-SACK the needless retransmission draws
    /// shows every retransmission of the episode arrived twice (RFC 3708),
    /// and the window is put back (RFC 4015).
    #[test]
    fn dsack_undoes_a_spurious_fast_retransmit() {
        let (mut client, mut server, _, late_and_rexmit) = spurious_fast_retransmit(false, 40730);
        let (late, rexmit) = late_and_rexmit.split_at(1);
        advance(Duration::from_millis(50));
        deliver(&mut client, late);
        assert!(client.cc.ssthresh() < u32::MAX, "no undo without evidence");
        let dsack = deliver(&mut server, &rexmit[..1]);
        let blocks = get_sack_blocks(&parse(&dsack[0]).options);
        assert!(!blocks.is_empty(), "a D-SACK");
        advance(Duration::from_millis(50));
        deliver(&mut client, &dsack);
        assert_eq!(client.ca, LossState::Open);
        assert_eq!(client.cc.ssthresh(), u32::MAX, "ssthresh put back");
        assert!(client.score.reo_wnd_mult() > 1, "RACK's window widened");
        let i = client.info();
        assert_eq!((i.recoveries, i.undos, i.dsack_dups), (1, 1, 1));
        assert_eq!(i.total_retrans, 1);
        assert_eq!(i.bytes_retrans, u64::from(client.mss));
        assert_eq!(i.slow_start_exit, Some(info::SlowStartExit::Loss));
        assert_eq!(i.ca_state, info::CaState::Open);
    }

    /// A D-SACK shows the fast retransmission needless, but not a loss
    /// found beside it: that stays marked, and is resent.
    #[test]
    fn dsack_undo_keeps_other_losses() {
        let (mut client, mut server, segs, late_and_rexmit) =
            spurious_fast_retransmit(false, 40737);
        let (late, rexmit) = late_and_rexmit.split_at(1);
        advance(Duration::from_millis(50));
        deliver(&mut client, late);
        let lost = parse(&segs[6]).seq;
        client.score.mark_range_lost(lost, parse(&segs[7]).seq);
        let dsack = deliver(&mut server, &rexmit[..1]);
        advance(Duration::from_millis(50));
        let out = deliver(&mut client, &dsack);
        assert_eq!(client.info().undos, 1);
        assert!(seqs(&out).contains(&lost), "the other loss was dropped");
    }

    /// A D-SACK block reaching past SND.NXT, or reversed, reports nothing
    /// the receiver could have had twice: one spanning everything would
    /// show every retransmission needless and undo a real loss response.
    #[test]
    fn an_impossible_dsack_undoes_nothing() {
        let (mut client, server, segs, late_and_rexmit) = spurious_fast_retransmit(false, 40738);
        advance(Duration::from_millis(50));
        deliver(&mut client, &late_and_rexmit[..1]);
        assert!(client.in_recovery());
        let una = client.send_buf.as_ref().unwrap().una();
        let nxt = client.send_buf.as_ref().unwrap().nxt();
        let first = parse(&segs[0]).seq;
        for block in [
            SackBlock {
                left: first,
                right: nxt.wrapping_add(1000),
            },
            SackBlock {
                left: una,
                right: first,
            },
        ] {
            let mut forged = bare_ack(&client, &server, una, 0xFFFF);
            forged.options = vec![sack_option(&[block])];
            client.handle_segment(&forged);
            assert!(client.in_recovery(), "undone by {block:?}");
            assert_eq!(client.info().undos, 0);
        }
    }

    /// With timestamps, the ACK of the late original echoes its TSval,
    /// older than the retransmission's: Eifel (RFC 3522) knows at once.
    #[test]
    fn eifel_undoes_a_spurious_fast_retransmit() {
        let (mut client, _server, _, late_and_rexmit) = spurious_fast_retransmit(true, 40731);
        advance(Duration::from_millis(50));
        deliver(&mut client, &late_and_rexmit[..1]);
        assert_eq!(client.ca, LossState::Open);
        assert_eq!(client.cc.ssthresh(), u32::MAX);
    }

    /// A delay spike longer than the RTO: the timeout resends segment 0,
    /// but the originals all arrive after all. F-RTO (RFC 5682) sends new
    /// data instead of resending the rest, the next ACK acknowledges an
    /// original it never resent, and the timeout is undone: ssthresh is
    /// back, and none of the flight goes twice.
    #[test]
    fn frto_undoes_a_spurious_timeout() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40732, rtt);
        let (_, segs) = client.write(&[7; 30_000]);
        assert_eq!(segs.len(), 10);
        let last = parse(&segs[9]).seq;
        let rexmit = fire_rto(&mut client);
        assert_eq!(seqs(&rexmit), vec![parse(&segs[0]).seq]);
        assert_eq!(
            client.frto,
            Frto::First {
                head_end: parse(&segs[1]).seq
            }
        );
        let mut acks = deliver(&mut server, &segs);
        acks.extend(delack_expired(&mut server));
        let mut sent = Vec::new();
        for a in &acks {
            advance(Duration::from_millis(1));
            sent.extend(client.handle_segment(&parse(a)));
        }
        assert_eq!(client.ca, LossState::Open, "timeout undone");
        assert_eq!(client.frto, Frto::Off);
        assert_eq!(client.cc.ssthresh(), u32::MAX);
        let resent: Vec<u32> = seqs(&sent)
            .into_iter()
            .filter(|&s| seq_before_eq(s, last))
            .collect();
        assert!(resent.is_empty(), "resent {resent:?}");
        assert!(!sent.is_empty(), "new data flows");
        assert!(client.rto_adapt.is_some() || client.rto.srtt() >= rtt);
    }

    /// Without SACK and timestamps, F-RTO still tells a spurious timeout
    /// (§2.1): the second ACK after it advances the window.
    #[test]
    fn frto_without_sack() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(|l, r| big(l, r).enable_sack(false), 40733, rtt);
        let (_, segs) = client.write(&[7; 30_000]);
        fire_rto(&mut client);
        let mut acks = deliver(&mut server, &segs);
        acks.extend(delack_expired(&mut server));
        for a in &acks {
            client.handle_segment(&parse(a));
        }
        assert_eq!(client.ca, LossState::Open);
        assert_eq!(client.cc.ssthresh(), u32::MAX);
    }

    /// A tail loss probe that was not needed: the original last segment
    /// arrived, and so does the probe, drawing a D-SACK. That ends the
    /// probe's episode without the congestion response a repaired loss
    /// gets (RFC 8985 §7.4.2).
    #[test]
    fn dsack_of_a_needless_probe_keeps_the_window() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(big, 40734, rtt);
        let (_, segs) = client.write(&[1; 10_000]);
        let mut acks = deliver(&mut server, &segs);
        acks.extend(delack_expired(&mut server));
        // The ACKs are slow: the probe fires first.
        advance(
            client
                .pto_deadline
                .unwrap()
                .saturating_duration_since(test_now()),
        );
        let probe = client.tick();
        assert_eq!(seqs(&probe), vec![parse(&segs[9]).seq]);
        let dsack = deliver(&mut server, &probe);
        let cwnd = client.cc.cwnd();
        deliver(&mut client, &acks);
        deliver(&mut client, &dsack);
        assert_eq!(client.tlp_end, None);
        assert_eq!(client.cc.ssthresh(), u32::MAX, "no loss response");
        assert!(client.cc.cwnd() >= cwnd);
    }

    // --- PRR (RFC 6937) ---------------------------------------------------

    /// RFC 6937 §3.1's examples, a segment a unit: 20 in flight, ssthresh
    /// 10. One loss: the reduction is spread over the round trip, a
    /// segment every other ACK, and the flight ends at ssthresh. Fifteen
    /// losses, which take the pipe below ssthresh: PRR-SSRB sends two
    /// segments per ACK, slow start's pace, rather than all at once.
    #[test]
    fn prr_send_quantities_follow_rfc_6937() {
        let (fs, ssthresh) = (20, 10);
        let (mut delivered, mut out) = (0u64, 0u64);
        let mut sent = Vec::new();
        let mut pipe = 19u32;
        for _ in 3..=19 {
            delivered += 1;
            pipe -= 1;
            let n = prr_sndcnt(delivered, out, fs, ssthresh, pipe, 1, 1).max(u32::from(out == 0));
            out += u64::from(n);
            pipe += n;
            sent.push(n);
        }
        assert_eq!(sent[..15], [1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1]);
        assert_eq!(pipe, ssthresh, "ends at ssthresh");

        // The burst: ACKs 17, 18 and 19 each find the pipe below ssthresh.
        let (mut delivered, mut out) = (0u64, 0u64);
        let mut pipe = 5u32;
        let mut sent = Vec::new();
        for _ in 17..=19 {
            delivered += 1;
            pipe -= 1;
            let n = prr_sndcnt(delivered, out, fs, ssthresh, pipe, 1, 1);
            out += u64::from(n);
            pipe += n;
            sent.push(n);
        }
        assert_eq!(sent, [2, 2, 2]);
    }

    /// A loss in a window of twenty segments: fast recovery sends a
    /// segment for about every other ACK, never a burst, and leaves the
    /// window at ssthresh, where cwnd = ssthresh would have gone quiet for
    /// half the round trip and then sent the rest at once, and RFC 5681's
    /// inflation would have gone on past it.
    #[test]
    fn prr_spreads_the_reduction_over_the_round_trip() {
        let rtt = Duration::from_millis(100);
        let conf = |l, r| big(l, r).send_buf_size(1 << 20).recv_buf_size(1 << 20);
        let (mut client, mut server) = rtt_pair(conf, 40710, rtt);
        client.cc.set_cwnd(20_000);
        let (_, segs) = client.write(&[3; 100_000]);
        assert_eq!(segs.len(), 20);
        advance(rtt / 2);
        let acks = deliver(&mut server, &segs[1..]);
        advance(rtt / 2);
        let mut per_ack = Vec::new();
        let mut started = false;
        for a in &acks {
            let out = client.handle_segment(&parse(a));
            started |= client.in_recovery();
            if started {
                per_ack.push(out.len());
            }
        }
        assert!(client.in_recovery());
        assert!(per_ack.iter().all(|&n| n <= 2), "{per_ack:?}");
        let half = per_ack.len() / 2;
        assert!(per_ack[1..half].iter().sum::<usize>() >= 3, "{per_ack:?}");
        let ssthresh = client.cc.ssthresh();
        assert!(
            client.in_flight().abs_diff(ssthresh) <= 1000,
            "pipe {} vs ssthresh {ssthresh}",
            client.in_flight()
        );
    }

    /// The MSS counts payload only; options come out of it (RFC 6691 §2,
    /// RFC 9293 §3.7.1). A full-sized segment that also carries timestamps
    /// and SACK blocks would otherwise exceed the path MTU.
    #[test]
    fn segments_with_options_fit_the_mss() {
        let conf = |l, r| big(l, r).enable_timestamps(true);
        let mut client = Conn::new(conf(40226, 80));
        let mut server = Conn::new(conf(80, 40226));
        drive_handshake(&mut client, &mut server);
        assert!(server.ts_ok && server.sack_ok);
        let mss = server.mss as usize;
        let fits = |pkts: &[Vec<u8>]| {
            for p in pkts {
                assert!(
                    p.len() <= 20 + mss,
                    "{} bytes of TCP for MSS {mss}",
                    p.len()
                );
            }
        };

        // Timestamps only: a full segment carries MSS - 12 bytes of data.
        let (_, out) = server.write(&[1; 3000]);
        fits(&out);
        assert_eq!(parse(&out[0]).payload.len(), mss - 12);
        let acks = deliver(&mut client, &out);
        deliver(&mut server, &acks);

        // With a hole in what the server has received, its data segments
        // carry SACK blocks too, and a retransmission must fit as well.
        let (_, segs) = client.write(&[2; 4000]);
        deliver(&mut server, &segs[1..2]);
        deliver(&mut server, &segs[3..]);
        let (_, out) = server.write(&[3; 3000]);
        assert!(!get_sack_blocks(&parse(&out[0]).options).is_empty());
        fits(&out);
        fits(&fire_rto(&mut server));
    }

    /// With the window full and more to send, the first two duplicates
    /// each release one new segment (RFC 3042), and once in recovery the
    /// inflated window keeps new data flowing (RFC 5681 §3.2 step 4).
    #[test]
    fn duplicate_acks_keep_new_data_flowing() {
        let mut client = Conn::new(big(40230, 80));
        let mut server = Conn::new(big(80, 40230));
        drive_handshake(&mut client, &mut server);
        warm_up(&mut client, &mut server);
        let (n, segs) = client.write(&[9; 30_000]);
        assert_eq!((n, segs.len()), (30_000, 10), "cwnd holds back the rest");
        let first_unsent = parse(&segs[9]).seq + 1000;

        let dups = deliver(&mut server, &segs[1..2]);
        let out = deliver(&mut client, &dups);
        assert_eq!(
            seqs(&out),
            vec![first_unsent],
            "limited transmit, first dup"
        );
        let dups = deliver(&mut server, &segs[2..3]);
        let out = deliver(&mut client, &dups);
        assert_eq!(
            seqs(&out),
            vec![first_unsent + 1000],
            "limited transmit, second dup"
        );

        let dups = deliver(&mut server, &segs[3..]);
        let out = deliver(&mut client, &dups);
        let lost = parse(&segs[0]).seq;
        assert_eq!(
            out.first().map(|p| parse(p).seq),
            Some(lost),
            "fast retransmit"
        );
        assert!(
            seqs(&out).iter().any(|&s| s >= first_unsent + 2000),
            "new data once inflation passes the flight, sent {:?}",
            seqs(&out)
        );
    }

    /// Without timestamps, an ACK carries four SACK blocks, not three.
    #[test]
    fn four_sack_blocks_without_timestamps() {
        let mut client = Conn::new(big(40240, 80));
        let mut server = Conn::new(big(80, 40240));
        drive_handshake(&mut client, &mut server);
        assert!(server.sack_ok && !server.ts_ok);
        let (_, segs) = client.write(&[1; 9000]);
        // Every other segment arrives: four separate out-of-order ranges.
        let odd: Vec<Vec<u8>> = segs.iter().skip(1).step_by(2).cloned().collect();
        let acks = deliver(&mut server, &odd);
        let last = parse(acks.last().unwrap());
        let blocks = get_sack_blocks(&last.options);
        assert_eq!(blocks.len(), 4, "{blocks:?}");
        assert_eq!(blocks[0].left, parse(&segs[7]).seq, "newest first");
    }

    /// A segment received twice draws a D-SACK (RFC 2883): an old one
    /// alone, one held out of order followed by its range; reported once.
    #[test]
    fn duplicates_are_reported_with_dsack() {
        let mut client = Conn::new(big(40245, 80));
        let mut server = Conn::new(big(80, 40245));
        drive_handshake(&mut client, &mut server);
        let (_, segs) = client.write(&[1; 5000]);
        let seq = |i: usize| parse(&segs[i]).seq;
        let blocks = |pkts: &[Vec<u8>]| get_sack_blocks(&parse(pkts.last().unwrap()).options);
        let sb = |l, r| SackBlock { left: l, right: r };

        deliver(&mut server, &segs[..1]);
        let acks = deliver(&mut server, &segs[..1]);
        assert_eq!(blocks(&acks), vec![sb(seq(0), seq(1))], "below RCV.NXT");

        deliver(&mut server, &segs[2..4]);
        let acks = deliver(&mut server, &segs[3..4]);
        assert_eq!(
            blocks(&acks),
            vec![sb(seq(3), seq(4)), sb(seq(2), seq(4))],
            "inside an out-of-order range"
        );
        let acks = deliver(&mut server, &segs[4..5]);
        assert_eq!(blocks(&acks), vec![sb(seq(2), seq(4) + 1000)], "once");

        // Without SACK, no D-SACK either.
        let mut client = Conn::new(big(40246, 80).enable_sack(false));
        let mut server = Conn::new(big(80, 40246).enable_sack(false));
        drive_handshake(&mut client, &mut server);
        let (_, segs) = client.write(&[1; 100]);
        deliver(&mut server, &segs);
        let acks = deliver(&mut server, &segs);
        assert!(get_sack_blocks(&parse(&acks[0]).options).is_empty());
    }

    /// A data segment from `server` to `client` carrying `ack`.
    fn data_with_ack(client: &Conn, server: &Conn, ack: u32, payload: &[u8], fin: bool) -> Segment {
        Segment {
            src_port: server.cfg.local_port,
            dst_port: client.cfg.local_port,
            seq: client.recv_buf.as_ref().unwrap().nxt(),
            ack,
            flags: flags::ACK | if fin { flags::FIN } else { 0 },
            window: 4096,
            payload: payload.to_vec(),
            ..Default::default()
        }
    }

    // RFC 9293 §3.10.7.4: an ACK for something not yet sent gets an ACK
    // back and the segment is dropped, data and FIN included. Accepting the
    // payload would let a blind attacker who guessed only the SEQ inject it.
    #[test]
    fn ack_of_unsent_data_drops_the_segment() {
        let (mut client, server) = established(40250);
        let nxt = client.send_buf.as_ref().unwrap().nxt();
        let seg = data_with_ack(&client, &server, nxt.wrapping_add(1000), b"evil", true);
        let out = client.handle_segment(&seg);
        assert_eq!(out.len(), 1);
        assert_eq!(parse(&out[0]).ack, seg.seq, "the ACK must not cover it");
        assert!(read_all(&mut client).is_empty());
        assert!(!client.fin_received());
        assert_eq!(client.state(), State::Established);
    }

    // RFC 5961 §5.2: an ACK more than MAX.SND.WND below SND.UNA cannot come
    // from the peer; drop the segment and send a challenge ACK.
    #[test]
    fn ack_far_below_snd_una_drops_the_segment() {
        let (mut client, server) = established(40251);
        let una = client.send_buf.as_ref().unwrap().una();
        let seg = data_with_ack(&client, &server, una.wrapping_sub(100_000), b"evil", false);
        let out = client.handle_segment(&seg);
        assert_eq!(out.len(), 1);
        assert!(read_all(&mut client).is_empty());

        // An old ACK within the window is fine: the data is taken.
        let seg = data_with_ack(&client, &server, una.wrapping_sub(1000), b"good", false);
        client.handle_segment(&seg);
        assert_eq!(read_all(&mut client), b"good");
    }

    fn fire_persist(c: &mut Conn) -> Vec<Vec<u8>> {
        assert!(c.persist_deadline.is_some(), "persist not armed");
        c.persist_deadline = Some(test_now());
        c.tick()
    }

    /// A pure ACK from `server` to `client` for `ack`, offering `window`.
    fn bare_ack(client: &Conn, server: &Conn, ack: u32, window: u16) -> Segment {
        Segment {
            window,
            ..data_with_ack(client, server, ack, b"", false)
        }
    }

    // A window probe carries no data, at SND.UNA-1 (Linux's
    // tcp_xmit_probe_skb): a byte of new data would lie past a window the
    // receiver never opened, and SND.NXT does not move.
    #[test]
    fn persist_probes_take_no_sequence_space() {
        let (mut client, server) = established(40270);
        client.snd_wnd = 0;
        client.write(b"abcdef");
        let una = client.send_buf.as_ref().unwrap().una();
        for _ in 0..3 {
            let probe = fire_persist(&mut client);
            assert_eq!(probe.len(), 1);
            let seg = parse(&probe[0]);
            assert_eq!((seg.seq, seg.seg_len()), (una.wrapping_sub(1), 0));
            // The receiver still has no room.
            client.handle_segment(&bare_ack(&client, &server, una, 0));
        }
        assert_eq!(client.send_buf.as_ref().unwrap().nxt(), una);
        assert!(client.rto_deadline.is_none(), "nothing sent to time out");
    }

    // The zero-window ACK a probe draws matches SND.UNA and the last window,
    // but it is flow control, not a loss signal: no Early Retransmit.
    #[test]
    fn zero_window_probe_reply_is_not_a_duplicate_ack() {
        let (mut client, server) = established(40271);
        client.snd_wnd = 0;
        client.write(b"abcdef");
        let una = client.send_buf.as_ref().unwrap().una();
        let cwnd = client.cc.cwnd();
        fire_persist(&mut client);
        for _ in 0..3 {
            let out = client.handle_segment(&bare_ack(&client, &server, una, 0));
            assert!(out.is_empty(), "retransmitted on a zero-window ACK");
        }
        assert!(!client.in_recovery());
        assert_eq!(client.cc.cwnd(), cwnd);
    }

    /// B fills A's receive window and A's application stops reading, and
    /// B's persist timer probes it. A's own data to B must still be
    /// acknowledged: B's ACKs have to stay inside A's closed window.
    #[test]
    fn window_probe_does_not_blind_the_zero_window_peer() {
        let (mut a, mut b) = established(40272);
        let (_, mut pkts) = b.write(&[7u8; 4096]);
        while !pkts.is_empty() {
            let acks = deliver(&mut a, &pkts);
            pkts = deliver(&mut b, &acks);
        }
        assert_eq!(a.rcv_wnd_bytes(), 0);
        assert_eq!(b.snd_wnd, 0);
        b.write(&[8u8; 100]);
        let probe = fire_persist(&mut b);
        let replies = deliver(&mut a, &probe);
        assert_eq!(parse(&replies[0]).ack, a.recv_buf.as_ref().unwrap().nxt());
        assert_eq!(parse(&replies[0]).window, 0);
        deliver(&mut b, &replies);

        let (_, data) = a.write(b"request");
        let una = a.send_buf.as_ref().unwrap().una();
        let acks = deliver(&mut b, &data);
        assert_eq!(parse(&acks[0]).ack, una.wrapping_add(7));
        deliver(&mut a, &acks);
        assert_eq!(
            a.send_buf.as_ref().unwrap().una(),
            una.wrapping_add(7),
            "A ignored B's ACK"
        );
    }

    /// With nothing in flight only the persist timer watches a zero-window
    /// peer. It keeps probing for as long as the peer answers, and gives up
    /// once as many probes as the RTO would retransmit go unanswered.
    #[test]
    fn persist_gives_up_only_on_a_silent_peer() {
        let (mut client, server) = established(40276);
        client.snd_wnd = 0;
        client.write(b"abcdef");
        let una = client.send_buf.as_ref().unwrap().una();
        for _ in 0..MAX_RETRIES * 3 {
            assert_eq!(fire_persist(&mut client).len(), 1);
            client.handle_segment(&bare_ack(&client, &server, una, 0));
        }
        for _ in 0..MAX_RETRIES {
            assert_eq!(fire_persist(&mut client).len(), 1);
        }
        assert!(!client.is_closed());
        fire_persist(&mut client);
        assert!(client.is_closed());
    }

    /// Released, nobody will write or read again: a peer that answers
    /// every probe but never opens its window must not keep the
    /// connection forever (Linux's tcp_orphan_retries), on either timer.
    #[test]
    fn released_connection_gives_up_on_a_zero_window() {
        // Persist timer: nothing in flight.
        let (mut client, server) = established(40277);
        client.snd_wnd = 0;
        client.write(b"abcdef");
        let una = client.send_buf.as_ref().unwrap().una();
        client.release();
        for _ in 0..ORPHAN_RETRIES {
            assert!(!client.is_closed());
            assert_eq!(fire_persist(&mut client).len(), 1);
            client.handle_segment(&bare_ack(&client, &server, una, 0));
        }
        fire_persist(&mut client);
        assert!(client.is_closed(), "orphan probed a zero window forever");

        // Retransmission timer: data in flight when the window closed.
        let (mut client, server) = established(40278);
        client.write(b"data the peer cannot take");
        let una = client.send_buf.as_ref().unwrap().una();
        let zero_window_ack = Segment {
            src_port: 80,
            dst_port: 40278,
            seq: server.send_buf.as_ref().unwrap().nxt(),
            ack: una,
            flags: flags::ACK,
            window: 0,
            ..Default::default()
        };
        client.handle_segment(&zero_window_ack);
        client.release();
        for _ in 0..ORPHAN_RETRIES {
            assert!(!client.is_closed());
            fire_rto(&mut client);
            client.handle_segment(&zero_window_ack);
        }
        fire_rto(&mut client);
        assert!(client.is_closed(), "orphan probed a zero window forever");
    }

    /// RFC 9293 §3.10.7.4: with a zero receive window no segment is
    /// acceptable, "but special allowance should be made to accept valid
    /// ACKs". A peer that sent a probe byte or a FIN past our closed window
    /// sends its later ACKs one past RCV.NXT; their ACK fields count, the
    /// rest does not.
    #[test]
    fn ack_one_past_a_closed_window_is_processed() {
        let (mut client, mut server) = established(40274);
        let (_, mut pkts) = client.write(&[6u8; 4096]);
        while !pkts.is_empty() {
            let acks = deliver(&mut server, &pkts);
            pkts = deliver(&mut client, &acks);
        }
        assert_eq!(server.rcv_wnd_bytes(), 0);
        let (_, reply) = server.write(b"reply");
        assert_eq!(reply.len(), 1);
        let reply_end = server.send_buf.as_ref().unwrap().nxt();
        let rcv_nxt = server.recv_buf.as_ref().unwrap().nxt();

        // Two past the edge is still out of bounds.
        let mut seg = data_with_ack(&server, &client, reply_end, b"x", false);
        seg.seq = rcv_nxt.wrapping_add(2);
        server.handle_segment(&seg);
        assert_ne!(server.send_buf.as_ref().unwrap().una(), reply_end);

        seg.seq = rcv_nxt.wrapping_add(1);
        let out = server.handle_segment(&seg);
        assert_eq!(
            server.send_buf.as_ref().unwrap().una(),
            reply_end,
            "ACK ignored"
        );
        let ack = parse(&out[0]);
        assert_eq!(
            (ack.ack, ack.window),
            (rcv_nxt, 0),
            "the byte must not be taken"
        );

        // Nor does a FIN there count.
        let fin = Segment {
            seq: rcv_nxt.wrapping_add(1),
            ..data_with_ack(&server, &client, reply_end, b"", true)
        };
        server.handle_segment(&fin);
        assert!(!server.fin_received() && !server.fin_pending);
        assert_eq!(read_all(&mut server), vec![6u8; 4096]);
    }

    // A sender that never fills its window has not shown the network can
    // take more, so its cwnd must not grow (RFC 7661).
    #[test]
    fn application_limited_sender_keeps_cwnd() {
        let (mut client, mut server) = established(40280);
        let cwnd = client.cc.cwnd();
        let mut out = Vec::new();
        for _ in 0..200 {
            let (_, data) = client.write(&[1; 100]);
            out.extend(data);
            let acks = deliver(&mut server, &out);
            read_all(&mut server);
            out = deliver(&mut client, &acks);
        }
        assert_eq!(client.cc.cwnd(), cwnd);
    }

    /// A pair that has exchanged a segment of data, the client's window
    /// set to 64 segments.
    fn idle_pair(port: u16, ss_after_idle: bool) -> (Conn, Conn) {
        let conf = |l, r| big(l, r).slow_start_after_idle(ss_after_idle);
        let mut client = Conn::new(conf(port, 80));
        let mut server = Conn::new(conf(80, port));
        drive_handshake(&mut client, &mut server);
        let (_, data) = client.write(&[1; 1000]);
        let mut acks = deliver(&mut server, &data);
        acks.extend(delack_expired(&mut server));
        deliver(&mut client, &acks);
        assert_eq!(client.in_flight(), 0);
        client.cc.set_cwnd(64_000);
        (client, server)
    }

    /// Sending again after an idle spell of more than an RTO starts from
    /// a window halved per RTO of it, down to the initial window, as Linux
    /// does; ssthresh is left where it was (or at three quarters of the
    /// old window, if lower), so slow start regains it.
    #[test]
    fn idle_restart_decays_cwnd() {
        let (mut client, _server) = idle_pair(40281, true);
        let rto = client.rto.rto();
        advance(rto * 2 + Duration::from_millis(1));
        client.write(&[2; 100]);
        assert_eq!(client.cc.cwnd(), 16_000, "halved twice");
        assert_eq!(client.cc.ssthresh(), u32::MAX);

        let (mut client, _server) = idle_pair(40282, true);
        client.cc.undo(64_000, 40_000);
        advance(rto * 10);
        client.write(&[2; 100]);
        assert_eq!(client.cc.cwnd(), 10_000, "down to the initial window");
        assert_eq!(client.cc.ssthresh(), 48_000);

        // Less than an RTO is no idle spell.
        let (mut client, _server) = idle_pair(40283, true);
        advance(rto / 2);
        client.write(&[2; 100]);
        assert_eq!(client.cc.cwnd(), 64_000);
    }

    /// Without the restart the window is kept through a pause (RFC 7661),
    /// until the non-validated period ends: then it is halved (§4.4.3).
    #[test]
    fn non_validated_window_kept_for_the_period() {
        let (mut client, _server) = idle_pair(40284, false);
        let rto = client.rto.rto();
        advance(rto * 10);
        client.write(&[2; 100]);
        assert_eq!(client.cc.cwnd(), 64_000, "kept");

        let (mut client, _server) = idle_pair(40285, false);
        let srtt = Duration::from_millis(10);
        let t = test_now();
        client.pipe_ack.reset();
        client.pipe_ack.on_ack(t, 0, srtt);
        client.pipe_ack.on_ack(t + srtt, 2_000, srtt);
        client.now = t + srtt;
        client.validate_cwnd();
        assert!(client.nvp_since.is_some(), "non-validated");
        advance(Duration::from_secs(60));
        client.write(&[2; 100]);
        assert_eq!(client.cc.cwnd(), 64_000, "within the period");
        advance(cwv::NVP);
        client.write(&[2; 100]);
        assert_eq!(client.cc.cwnd(), 32_000, "halved at its end");
        assert_eq!(client.cc.ssthresh(), u32::MAX);
    }

    /// With the window kept through an idle spell, CUBIC takes up its
    /// curve where it left it: the spell is not time on the curve, or the
    /// first round back would find W_cubic far above the window.
    #[test]
    fn cubic_curve_skips_idle_time() {
        let rtt = Duration::from_millis(20);
        // A round trip, the sender kept cwnd-limited if `more`.
        let round = |client: &mut Conn, server: &mut Conn, out: &mut Vec<Vec<u8>>, more| {
            if more {
                // Topped up to twice cwnd, in whole segments: a runt at the
                // end would wait for Nagle.
                let sb = client.send_buf.as_ref().unwrap();
                let held = sb.pending() + sb.unacked();
                let n = (2 * client.cc.cwnd() as usize).saturating_sub(held) / 1000 * 1000;
                let (_, segs) = client.write(&vec![0; n]);
                out.extend(segs);
            }
            advance(rtt / 2);
            let mut acks = deliver(server, out);
            read_all(server);
            acks.extend(server.take_outgoing());
            acks.extend(delack_expired(server));
            advance(rtt / 2);
            *out = deliver(client, &acks);
        };
        let run = |port, gap: Duration| {
            let conf = |l, r| {
                let mut c = big(l, r)
                    .slow_start_after_idle(false)
                    .autotune(false)
                    .congestion(CongestionKind::Cubic);
                c.send_buf_size = 16 << 20;
                c.recv_buf_size = 16 << 20;
                c
            };
            let (mut client, mut server) = rtt_pair(conf, port, rtt);
            client.cc.set_cwnd(400_000);
            client.cc.on_loss(400_000);
            client.cc.set_cwnd(client.cc.ssthresh());
            let mut out = Vec::new();
            for _ in 0..10 {
                round(&mut client, &mut server, &mut out, true);
            }
            // Run dry: everything sent is acknowledged.
            let mut n = 0;
            while !out.is_empty() || client.send_buf.as_ref().unwrap().unacked() > 0 {
                round(&mut client, &mut server, &mut out, false);
                n += 1;
                assert!(n < 10, "never ran dry");
            }
            advance(gap);
            for _ in 0..5 {
                round(&mut client, &mut server, &mut out, true);
            }
            client.cc.cwnd()
        };
        let busy = run(40287, Duration::ZERO);
        let idle = run(40288, Duration::from_secs(5));
        assert!(idle.abs_diff(busy) <= busy / 50, "{idle} vs {busy}");
    }

    /// A loss in the non-validated phase is answered from what was in
    /// use, max(pipeACK, flight), not from the window kept (RFC 7661
    /// §4.4.1).
    #[test]
    fn loss_in_non_validated_phase_uses_pipe_ack() {
        let (mut client, _server) = idle_pair(40286, false);
        let srtt = Duration::from_millis(10);
        let t = test_now();
        client.pipe_ack.reset();
        client.pipe_ack.on_ack(t, 0, srtt);
        client.pipe_ack.on_ack(t + srtt, 8_000, srtt);
        client.now = t + srtt;
        client.validate_cwnd();
        assert_eq!(client.loss_flight(3_000), 8_000);
        assert_eq!(client.cc.cwnd(), 8_000);
        assert!(client.nvp_since.is_none(), "the loss ends the phase");
        // Validated, the flight is what counts, and cwnd is left alone.
        client.cc.set_cwnd(64_000);
        assert_eq!(client.loss_flight(3_000), 3_000);
        assert_eq!(client.cc.cwnd(), 64_000);
    }

    fn syn_with(opts: Vec<TcpOption>) -> Segment {
        Segment {
            src_port: 40290,
            dst_port: 80,
            seq: 1000,
            flags: flags::SYN,
            window: 65535,
            options: opts,
            ..Default::default()
        }
    }

    fn v6_cfg() -> ConnConfig {
        let mut c = cfg(80, 40290);
        c.local_addr = Some("[fd00::1]:80".parse().unwrap());
        c.remote_addr = Some("[fd00::2]:40290".parse().unwrap());
        c
    }

    // RFC 9293 §3.7.1: a SYN without an MSS option means 536 over IPv4, and
    // 1220 over IPv6 (RFC 8200 §5); a tiny MSS is raised to MIN_MSS.
    #[test]
    fn peer_mss_defaults_and_floor() {
        let mut c = Conn::new(cfg(80, 40290));
        c.accept_syn(&syn_with(vec![]));
        assert_eq!(c.mss, 536);
        let mut c = Conn::new(v6_cfg());
        c.accept_syn(&syn_with(vec![]));
        assert_eq!(c.mss, 1220);
        let mut c = Conn::new(cfg(80, 40290));
        let synack = parse(&c.accept_syn(&syn_with(vec![mss_option(1)]))[0]);
        assert_eq!(c.mss, options::MIN_MSS);
        // Our SYN-ACK still offers what we can receive.
        assert_eq!(get_mss(&synack.options), 1460);
    }

    /// The ACK completing a cookie handshake whose SYN had sequence 1000 and
    /// whose cookie was 5000.
    fn cookie_ack() -> Segment {
        Segment {
            src_port: 40290,
            dst_port: 80,
            seq: 1001,
            ack: 5001,
            flags: flags::ACK,
            window: 29200,
            ..Default::default()
        }
    }

    /// A released connection answers new data with a reset, and releasing
    /// with unread data resets rather than closes (RFC 2525 §2.17).
    #[test]
    fn released_connections_reset_on_data() {
        let (mut client, mut server) = established(40380);
        let fin = client.release();
        assert!(parse(&fin[0]).has_flag(flags::FIN));
        deliver(&mut server, &fin);
        let (_, data) = server.write(b"too late");
        let out = deliver(&mut client, &data);
        assert!(out.iter().any(|p| parse(p).has_flag(flags::RST)));
        assert!(client.is_closed());

        let (mut client, mut server) = established(40381);
        let (_, data) = server.write(b"unread");
        deliver(&mut client, &data);
        let out = client.release();
        assert!(
            parse(&out[0]).has_flag(flags::RST),
            "unread data: reset, not FIN"
        );
        assert!(client.is_closed());

        // A plain half-close keeps receiving.
        let (mut client, mut server) = established(40382);
        let fin = client.close();
        deliver(&mut server, &fin);
        let (_, data) = server.write(b"still wanted");
        deliver(&mut client, &data);
        assert_eq!(read_all(&mut client), b"still wanted");
    }

    /// Unread data at release resets only a connection that is still
    /// running. In TIME-WAIT both FINs are in and ACKed: there is nothing
    /// left to abort, and TIME-WAIT must carry on, as Linux's tcp_close
    /// does for a socket already in CLOSE.
    #[test]
    fn release_in_time_wait_with_unread_data_sends_nothing() {
        let (mut client, mut server) = established(40383);
        let fin = client.close();
        let acks = deliver(&mut server, &fin);
        deliver(&mut client, &acks);
        let (_, data) = server.write(b"never read");
        let mut out = data;
        out.extend(server.close());
        deliver(&mut client, &out);
        assert_eq!(client.state(), State::TimeWait);

        assert!(client.release().is_empty(), "reset from TIME-WAIT");
        assert_eq!(client.state(), State::TimeWait);
        assert!(client.time_wait_deadline.is_some());
        // Nobody will read it now.
        assert_eq!(client.recv_buf.as_ref().unwrap().allocated(), 0);
    }

    fn allocated(c: &Conn) -> (usize, usize) {
        (
            c.send_buf.as_ref().unwrap().allocated(),
            c.recv_buf.as_ref().unwrap().allocated(),
        )
    }

    /// TIME-WAIT and CLOSED send and receive nothing more, so they give
    /// back the buffers' memory, which an idle connection keeps as long as
    /// it stays under the shrink threshold. Unread data stays for the
    /// application to read.
    #[test]
    fn time_wait_and_closed_free_the_buffers() {
        let conf = |l, r| big(l, r).send_buf_size(1 << 20).recv_buf_size(1 << 20);
        let mut client = Conn::new(conf(40384, 80));
        let mut server = Conn::new(conf(80, 40384));
        drive_handshake(&mut client, &mut server);
        let chunk = vec![5u8; 30_000];
        let send = |tx: &mut Conn, rx: &mut Conn| {
            let (_, mut pkts) = tx.write(&chunk);
            while !pkts.is_empty() {
                let acks = deliver(rx, &pkts);
                pkts = deliver(tx, &acks);
                pkts.extend(tx.take_outgoing());
            }
        };
        send(&mut client, &mut server);
        send(&mut server, &mut client);
        assert_eq!(read_all(&mut server).len(), chunk.len());
        assert!(allocated(&client).0 > 0 && allocated(&server).0 > 0);
        assert!(allocated(&client).1 > 0 && allocated(&server).1 > 0);

        let fin = client.close();
        let acks = deliver(&mut server, &fin);
        deliver(&mut client, &acks);
        let fin = server.close();
        let acks = deliver(&mut client, &fin);
        assert_eq!(client.state(), State::TimeWait);
        deliver(&mut server, &acks);
        assert!(server.is_closed());

        assert_eq!(allocated(&server), (0, 0));
        // The client never read what the server sent.
        assert_eq!(allocated(&client).0, 0);
        assert_eq!(client.recv_buf.as_ref().unwrap().readable(), chunk.len());
        assert_eq!(read_all(&mut client).len(), chunk.len());

        // And an abort gives back the rest.
        let (mut client, mut server) = established(40385);
        let (_, data) = client.write(&[1; 1000]);
        deliver(&mut server, &data);
        client.abort();
        assert_eq!(allocated(&client), (0, 0));
    }

    /// A SYN numbered beyond the old connection may take over a 4-tuple in
    /// TIME-WAIT (RFC 6191); anything else may not.
    #[test]
    fn time_wait_gives_way_only_to_a_newer_syn() {
        let (mut client, mut server) = established(40370);
        assert_eq!(client.cfg.time_wait, TIME_WAIT_DURATION);
        let fin = client.close();
        let out = deliver(&mut server, &fin);
        deliver(&mut client, &out);
        let fin = server.close();
        deliver(&mut client, &fin);
        assert_eq!(client.state(), State::TimeWait);

        let rcv_nxt = client.recv_buf.as_ref().unwrap().nxt();
        let syn = |seq: u32, flags: u8| Segment {
            src_port: 80,
            dst_port: 40370,
            seq,
            flags,
            window: 4096,
            ..Default::default()
        };
        assert!(client.accepts_new_syn(&syn(rcv_nxt.wrapping_add(1000), flags::SYN)));
        assert!(!client.accepts_new_syn(&syn(rcv_nxt.wrapping_sub(1), flags::SYN)));
        assert!(!client.accepts_new_syn(&syn(rcv_nxt, flags::SYN)));
        assert!(!client.accepts_new_syn(&syn(rcv_nxt.wrapping_add(1000), flags::SYN | flags::ACK)));
        assert!(!server.accepts_new_syn(&syn(rcv_nxt.wrapping_add(1000), flags::SYN)));
    }

    /// RFC 5961 §7: invalid segments without data draw at most one ACK per
    /// OOW_ACK_INTERVAL, so a blind attacker gets no oracle per guess.
    #[test]
    fn challenge_acks_are_throttled() {
        let (mut client, server) = established(40360);
        let nxt = client.recv_buf.as_ref().unwrap().nxt();
        let (sport, dport) = (server.cfg.local_port, client.cfg.local_port);
        let rst = move |seq: u32| Segment {
            src_port: sport,
            dst_port: dport,
            seq,
            flags: flags::RST,
            ..Default::default()
        };
        // In the window but not exact: challenge ACK, once.
        assert_eq!(client.handle_segment(&rst(nxt.wrapping_add(10))).len(), 1);
        assert!(client.handle_segment(&rst(nxt.wrapping_add(20))).is_empty());
        assert_eq!(client.state(), State::Established);
        client.last_oow_ack = client.last_oow_ack.map(|t| t - OOW_ACK_INTERVAL);
        assert_eq!(client.handle_segment(&rst(nxt.wrapping_add(30))).len(), 1);

        // A data segment outside the window is always answered: the peer
        // may be retransmitting because it lost our ACK.
        let old = Segment {
            src_port: server.cfg.local_port,
            dst_port: client.cfg.local_port,
            seq: nxt.wrapping_sub(100),
            ack: client.send_buf.as_ref().unwrap().nxt(),
            flags: flags::ACK,
            window: 4096,
            payload: vec![1; 50],
            ..Default::default()
        };
        assert_eq!(client.handle_segment(&old).len(), 1);
        assert_eq!(client.handle_segment(&old).len(), 1);
    }

    /// A payload does not exempt a segment from the challenge-ACK throttle
    /// (RFC 5961 §7): a RST or SYN is never part of the data flow, and a
    /// blind attacker can attach bytes to each guess for free. Linux sends
    /// every challenge ACK through the per-socket limit.
    #[test]
    fn challenge_acks_are_throttled_for_segments_with_payload() {
        let (mut client, server) = established(40361);
        let nxt = client.recv_buf.as_ref().unwrap().nxt();
        let (sport, dport) = (server.cfg.local_port, client.cfg.local_port);
        let rst = move |seq: u32| Segment {
            src_port: sport,
            dst_port: dport,
            seq,
            flags: flags::RST,
            payload: vec![0; 20],
            ..Default::default()
        };
        assert_eq!(client.handle_segment(&rst(nxt.wrapping_add(10))).len(), 1);
        assert!(client.handle_segment(&rst(nxt.wrapping_add(20))).is_empty());
        assert_eq!(client.state(), State::Established);

        // An in-window segment whose ACK is further back than any window
        // the peer offered (RFC 5961 §5.2) draws a challenge ACK too.
        client.last_oow_ack = None;
        let una = client.send_buf.as_ref().unwrap().una();
        let seg = data_with_ack(&client, &server, una.wrapping_sub(100_000), b"evil", false);
        assert_eq!(client.handle_segment(&seg).len(), 1);
        assert!(client.handle_segment(&seg).is_empty());
    }

    /// A cookie connection takes the completing ACK's window, and its data.
    #[test]
    fn cookie_connection_takes_the_ack_window() {
        let mut c = Conn::new(cfg(80, 40290));
        let mut ack = cookie_ack();
        ack.payload = b"hi".to_vec();
        c.accept_cookie(&ack, 5000, 1460);
        assert_eq!(c.snd_wnd, 29200);
        assert_eq!(read_all(&mut c), b"hi");
    }

    // The congestion controller counts in segments of the negotiated MSS,
    // however the connection was opened.
    #[test]
    fn congestion_controller_uses_negotiated_mss() {
        let initial_cwnd = 10 * 536;
        let mut c = Conn::new(cfg(80, 40290));
        c.accept_syn(&syn_with(vec![mss_option(536)]));
        assert_eq!(c.cc.cwnd(), initial_cwnd, "passive open");

        let mut c = Conn::new(cfg(80, 40290));
        c.accept_cookie(&cookie_ack(), 5000, 536);
        assert_eq!(c.cc.cwnd(), initial_cwnd, "SYN cookie");

        let mut c = Conn::new(cfg(80, 40290));
        c.connect();
        c.handle_segment(&syn_with(vec![mss_option(536)]));
        assert_eq!(c.state(), State::SynReceived);
        assert_eq!(c.cc.cwnd(), initial_cwnd, "simultaneous open");
    }

    // Keepalive and persist are independent timers: a keepalive that
    // finds the peer active must not cancel zero-window probing.
    #[test]
    fn keepalive_keeps_persist_armed() {
        let mut c = cfg(40300, 80);
        c.keepalive = true;
        let mut client = Conn::new(c);
        let mut server = Conn::new(cfg(80, 40300));
        drive_handshake(&mut client, &mut server);
        client.snd_wnd = 0;
        client.write(b"blocked");
        assert!(client.persist_deadline.is_some());
        client.keepalive_deadline = Some(test_now());
        client.tick();
        assert!(client.persist_deadline.is_some(), "persist cancelled");
    }

    fn keepalive_pair(port: u16) -> (Conn, Conn) {
        // These tests backdate last_recv by the idle interval (plus one
        // second). Seed that history before constructing either endpoint;
        // Windows Instant may otherwise predate the runner clock origin.
        freeze();
        advance(DEFAULT_KEEPALIVE_IDLE + Duration::from_secs(1));
        let mut client = Conn::new(cfg(port, 80).keepalive(true));
        let mut server = Conn::new(cfg(80, port));
        drive_handshake(&mut client, &mut server);
        (client, server)
    }

    /// Expire the keepalive timer with the peer idle for longer than the
    /// keepalive idle time.
    fn fire_keepalive(c: &mut Conn) -> Vec<Vec<u8>> {
        assert!(c.keepalive_deadline.is_some(), "keepalive not armed");
        c.last_recv = test_now() - c.cfg.keepalive_idle - Duration::from_secs(1);
        c.keepalive_deadline = Some(test_now());
        c.tick()
    }

    // Linux keeps probing through the close handshake: a half-closed
    // application waiting in FIN-WAIT-2 for a peer that has vanished would
    // otherwise wait forever. While our FIN is still in flight the RTO is
    // watching the peer instead, but the timer must survive to take over.
    #[test]
    fn keepalive_runs_in_fin_wait_states() {
        let (mut client, mut server) = keepalive_pair(40301);
        let fin = client.close();
        assert_eq!(client.state(), State::FinWait1);
        assert!(
            fire_keepalive(&mut client).is_empty(),
            "probe beside the FIN"
        );
        let rearmed = client.keepalive_deadline.is_some_and(|d| d > test_now());
        assert!(rearmed, "stopped in FIN-WAIT-1");

        let ack = deliver(&mut server, &fin);
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);
        let probe = fire_keepalive(&mut client);
        assert_eq!(probe.len(), 1, "no probe in FIN-WAIT-2");
        let seg = parse(&probe[0]);
        assert_eq!(
            seg.seq,
            client.send_buf.as_ref().unwrap().nxt().wrapping_sub(1)
        );
        assert!(seg.payload.is_empty() && seg.flags == flags::ACK);
        // The peer answers it, since it is below RCV.NXT.
        assert_eq!(deliver(&mut server, &probe).len(), 1);
    }

    // Idle time counts from the last segment heard, not from whenever the
    // timer last fired: otherwise a probe could come up to twice the idle
    // time after the peer went quiet.
    #[test]
    fn keepalive_idle_counts_from_last_segment() {
        let (mut client, _server) = keepalive_pair(40303);
        let idle = client.cfg.keepalive_idle;
        client.last_recv = test_now() - idle / 2;
        client.keepalive_deadline = Some(test_now());
        assert!(client.tick().is_empty());
        let due = client.keepalive_deadline.unwrap();
        assert!(
            due <= client.last_recv + idle,
            "re-armed {:?} late",
            due - (client.last_recv + idle)
        );
    }

    // Only a segment that passes validation says the peer is alive: an
    // out-of-window one, or one acknowledging data never sent, can come
    // from anyone, and must not hold off the keepalive (or the FIN-WAIT-2
    // and zero-window timeouts that read the same clock).
    #[test]
    fn invalid_segments_do_not_refresh_liveness() {
        let (mut client, server) = keepalive_pair(40304);
        let stale = test_now() - client.cfg.keepalive_idle;
        client.last_recv = stale;
        client.keepalive_sent = 2;
        let snd_nxt = client.send_buf.as_ref().unwrap().nxt();
        let rcv_nxt = client.recv_buf.as_ref().unwrap().nxt();
        let mut oow = bare_ack(&client, &server, snd_nxt, 1000);
        oow.seq = rcv_nxt.wrapping_add(1 << 30);
        client.handle_segment(&oow);
        let bad_ack = bare_ack(&client, &server, snd_nxt.wrapping_add(1000), 1000);
        client.handle_segment(&bad_ack);
        assert_eq!(client.last_recv, stale, "refreshed by an invalid segment");
        assert_eq!(client.keepalive_sent, 2);

        client.handle_segment(&bare_ack(&client, &server, snd_nxt, 1000));
        assert!(client.last_recv > stale, "a valid ACK is a sign of life");
        assert_eq!(client.keepalive_sent, 0);
    }

    // Once released, FIN-WAIT-2 has its own timeout: answered probes would
    // keep a peer that never closes around forever.
    #[test]
    fn released_fin_wait_2_leaves_it_to_the_timeout() {
        let (mut client, mut server) = keepalive_pair(40302);
        let fin = client.release();
        let ack = deliver(&mut server, &fin);
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);
        client.released = Some(test_now());
        assert!(fire_keepalive(&mut client).is_empty());
    }

    fn ts_pair(port: u16) -> (Conn, Conn) {
        // Timestamps tick in milliseconds of this thread's clock; the tests
        // count them exactly, so only they may move it.
        freeze();
        let conf = |l, r| {
            let mut c = cfg(l, r);
            c.enable_timestamps = true;
            c
        };
        let mut client = Conn::new(conf(port, 80));
        let mut server = Conn::new(conf(80, port));
        drive_handshake(&mut client, &mut server);
        (client, server)
    }

    // RFC 6191 §2: when the old connection used timestamps and the new SYN
    // carries one, the timestamp decides, not the sequence number: an
    // older TSval is an old duplicate (PAWS), a newer one is a new
    // connection even if its ISN happens to be lower.
    #[test]
    fn time_wait_reuse_goes_by_timestamps() {
        let (mut client, mut server) = ts_pair(40315);
        let fin = client.close();
        let out = deliver(&mut server, &fin);
        deliver(&mut client, &out);
        deliver(&mut client, &server.close());
        assert_eq!(client.state(), State::TimeWait);

        let rcv_nxt = client.recv_buf.as_ref().unwrap().nxt();
        let recent = client.ts_recent;
        let syn = |seq: u32, ts: Option<u32>| Segment {
            src_port: 80,
            dst_port: 40315,
            seq,
            flags: flags::SYN,
            window: 4096,
            options: ts.map(|v| timestamp_option(v, 0)).into_iter().collect(),
            ..Default::default()
        };
        let (newer_seq, older_seq) = (rcv_nxt.wrapping_add(1000), rcv_nxt.wrapping_sub(1000));
        let (newer_ts, older_ts) = (recent.wrapping_add(10), recent.wrapping_sub(10));
        assert!(
            !client.accepts_new_syn(&syn(newer_seq, Some(older_ts))),
            "PAWS"
        );
        assert!(client.accepts_new_syn(&syn(older_seq, Some(newer_ts))));
        assert!(client.accepts_new_syn(&syn(newer_seq, Some(newer_ts))));
        // An equal TSval falls back to the sequence number.
        assert!(client.accepts_new_syn(&syn(newer_seq, Some(recent))));
        assert!(!client.accepts_new_syn(&syn(older_seq, Some(recent))));
        // No timestamp on the SYN: the sequence number alone.
        assert!(client.accepts_new_syn(&syn(newer_seq, None)));
        assert!(!client.accepts_new_syn(&syn(older_seq, None)));
    }

    // RFC 7323 §3.2: the SYN-ACK echoes the SYN's TSval.
    #[test]
    fn syn_ack_echoes_syn_tsval() {
        let mut conf = cfg(80, 40310);
        conf.enable_timestamps = true;
        let mut server = Conn::new(conf);
        let syn = syn_with(vec![timestamp_option(123_456, 0)]);
        let synack = parse(&server.accept_syn(&syn)[0]);
        assert_eq!(get_timestamp(&synack.options).map(|t| t.1), Some(123_456));
    }

    // RFC 7323 §2.2, §3.2 and RFC 2018 §2: a SYN-ACK carries window scale,
    // SACK-permitted and timestamps only in answer to a SYN that did.
    #[test]
    fn syn_ack_answers_only_offered_options() {
        let mut conf = cfg(80, 40311);
        conf.enable_timestamps = true;
        let mut server = Conn::new(conf);
        let synack = parse(&server.accept_syn(&syn_with(vec![mss_option(1460)]))[0]);
        let kinds: Vec<u8> = synack.options.iter().map(|o| o.kind).collect();
        assert_eq!(kinds, vec![options::kind::Mss], "{kinds:?}");

        let mut conf = cfg(80, 40311);
        conf.enable_timestamps = true;
        let mut server = Conn::new(conf);
        let offered = vec![
            mss_option(1460),
            wscale_option(7),
            sack_perm_option(),
            timestamp_option(1, 0),
        ];
        let synack = parse(&server.accept_syn(&syn_with(offered))[0]);
        let o = &synack.options;
        assert!(get_wscale(o).is_some() && has_sack_perm(o) && get_timestamp(o).is_some());
    }

    // RFC 7323 §4.3: TS.Recent follows only segments at or below the last
    // ACK sent. An out-of-order one would have us echo a TSval from ahead
    // of the hole, and its RTT sample would miss the repair.
    #[test]
    fn paws_skipped_after_24_days_idle() {
        let (mut client, server) = ts_pair(40313);
        let una = client.send_buf.as_ref().unwrap().una();
        let mut seg = data_with_ack(&client, &server, una, b"", false);
        // Older than TS.Recent: the peer's clock wrapped while we sat idle.
        let old = client.ts_recent.wrapping_sub(1 << 30);
        seg.options = vec![timestamp_option(old, 0)];
        let now = test_now();
        assert!(!client.update_timestamp(&seg, now), "PAWS while fresh");
        assert!(!client.update_timestamp(&seg, now + Duration::from_secs(23 * 86400)));
        let later = now + Duration::from_secs(25 * 86400);
        assert!(
            client.update_timestamp(&seg, later),
            "rejected after 25 days idle"
        );
        assert_eq!(client.ts_recent, old, "the new TSval is adopted");
        // And TS.Recent is fresh again: older ones are rejected once more.
        seg.options = vec![timestamp_option(old.wrapping_sub(1), 0)];
        assert!(!client.update_timestamp(&seg, later));
    }

    #[test]
    fn out_of_order_segment_does_not_update_ts_recent() {
        let (mut client, server) = ts_pair(40312);
        let before = client.ts_recent;
        let mut seg = data_with_ack(
            &client,
            &server,
            client.send_buf.as_ref().unwrap().una(),
            b"x",
            false,
        );
        seg.seq = seg.seq.wrapping_add(100);
        seg.options = vec![timestamp_option(before.wrapping_add(1000), 0)];
        client.handle_segment(&seg);
        assert_eq!(client.ts_recent, before);

        seg.seq = seg.seq.wrapping_sub(100);
        client.handle_segment(&seg);
        assert_eq!(client.ts_recent, before.wrapping_add(1000));
    }

    // Timestamps keep working after the peer's FIN: a server answering a
    // half-closed client from CLOSE-WAIT must echo the TSvals of the ACKs
    // it gets, or the client's RTT samples (RFC 7323 §4) grow with every
    // one, and old segments must still meet PAWS.
    #[test]
    fn close_wait_tracks_timestamps() {
        let (mut client, mut server) = ts_pair(40316);
        let fin = client.close();
        let acks = deliver(&mut server, &fin);
        deliver(&mut client, &acks);
        assert_eq!(server.state(), State::CloseWait);

        let una = server.send_buf.as_ref().unwrap().una();
        let recent = server.ts_recent;
        let mut ack = bare_ack(&server, &client, una, 4096);
        ack.options = vec![timestamp_option(recent.wrapping_add(1000), 0)];
        server.handle_segment(&ack);
        assert_eq!(server.ts_recent, recent.wrapping_add(1000));

        // An old one is dropped, and draws only the throttled ACK.
        ack.options = vec![timestamp_option(recent, 0)];
        assert_eq!(server.handle_segment(&ack).len(), 1);
        assert_eq!(server.ts_recent, recent.wrapping_add(1000));
    }

    // The duplicate ACK a PAWS rejection draws goes through the same
    // throttle as other invalid segments (Linux's TCPACKSKIPPEDPAWS):
    // otherwise replayed old segments get an ACK each.
    #[cfg(feature="m0_v4_probe")]
    #[test]
    fn paws_probe_observes_rejected_useful_sack_without_accepting_it() {
        let (mut client,server)=ts_pair(40316);
        let (_,segs)=client.write(&[4;5000]);
        assert!(segs.len()>=2);
        let first=parse(&segs[0]);
        let second=parse(&segs[1]);
        let before=client.score.sacked_bytes();
        let recent=client.ts_recent;
        let mut ack=bare_ack(&client,&server,first.seq,4096);
        let b=SackBlock{left:second.seq,right:second.seq.wrapping_add(second.payload.len() as u32)};
        ack.options=vec![timestamp_option(recent.wrapping_sub(5),0),sack_option(&[b])];
        client.handle_segment(&ack);
        assert_eq!(client.score.sacked_bytes(),before);
        assert_eq!(client.m0_paws[1],1);
        assert_eq!(client.m0_paws[5],1);
        assert_eq!(client.m0_paws[8],5);
        ack.options=vec![timestamp_option(recent.wrapping_add(1),0),sack_option(&[b])];
        client.handle_segment(&ack);
        assert_eq!(client.score.sacked_bytes()-before,second.payload.len() as u32);
        assert_eq!(client.m0_paws[1],1);
    }

    #[test]
    fn paws_disordered_ack_exception_recovers_sack_without_window_or_ts_update() {
        let (mut client,server)=ts_pair(40317);
        client.cfg.middle_paws_disordered_ack=true;
        let (_,segs)=client.write(&[4;5000]);
        assert!(segs.len()>=2);
        let second=parse(&segs[1]);
        let una=client.send_buf.as_ref().unwrap().una();
        let recent=client.ts_recent;
        let stamp=client.ts_recent_stamp;
        let mut ack=bare_ack(&client,&server,una,2048);
        client.snd_wl=Some((ack.seq,una));
        client.snd_wnd=4096u32<<client.snd_wnd_shift;
        let wnd=client.snd_wnd;
        let wl=client.snd_wl;
        let b=SackBlock{left:second.seq,right:second.seq.wrapping_add(second.payload.len() as u32)};
        ack.options=vec![timestamp_option(recent.wrapping_sub(5),0),sack_option(&[b])];
        assert!(client.paws_disordered_ack_eligible(&ack));
        let before=client.score.sacked_bytes();
        client.handle_segment(&ack);
        assert_eq!(client.score.sacked_bytes()-before,second.payload.len() as u32);
        assert_eq!(client.ts_recent,recent);
        assert_eq!(client.ts_recent_stamp,stamp);
        assert_eq!(client.snd_wnd,wnd);
        assert_eq!(client.snd_wl,wl);
        assert_eq!(client.send_buf.as_ref().unwrap().una(),una);
        #[cfg(feature="m0_v4_probe")]
        {
            assert_eq!(client.m0_paws[9],1);
            assert_eq!(client.m0_paws[10],1);
            assert_eq!(client.m0_paws[11],1);
            assert_eq!(client.m0_paws[12],second.payload.len() as u64);
        }
        // The same old SACK cannot deliver a second time.
        client.handle_segment(&ack);
        assert_eq!(client.score.sacked_bytes()-before,second.payload.len() as u32);
        #[cfg(feature="m0_v4_probe")]
        assert_eq!(client.m0_paws[12],second.payload.len() as u64);
    }

    #[test]
    fn paws_old_middle_sack_preserves_window_and_cumulative_state() {
        let (mut client,server)=ts_pair(40319);
        client.cfg.middle_paws_disordered_ack=true;
        let (_,segs)=client.write(&[4;5000]);
        assert!(segs.len()>=2);
        let second=parse(&segs[1]);
        let una=client.send_buf.as_ref().unwrap().una();
        let recent=client.ts_recent;
        let stamp=client.ts_recent_stamp;
        let mut ack=bare_ack(&client,&server,una.wrapping_sub(1),4097);
        client.snd_wl=Some((ack.seq,una));
        client.snd_wnd=4096u32<<client.snd_wnd_shift;
        let wnd=client.snd_wnd;
        let wl=client.snd_wl;
        let block=SackBlock{left:second.seq,right:second.seq.wrapping_add(second.payload.len() as u32)};
        ack.options=vec![timestamp_option(recent.wrapping_sub(5),0),sack_option(&[block])];
        assert!(client.paws_disordered_ack_eligible(&ack));
        let before=client.score.sacked_bytes();
        client.handle_segment(&ack);
        assert_eq!(client.score.sacked_bytes()-before,second.payload.len() as u32);
        assert_eq!(client.send_buf.as_ref().unwrap().una(),una);
        assert_eq!(client.snd_wnd,wnd);
        assert_eq!(client.snd_wl,wl);
        assert_eq!(client.ts_recent,recent);
        assert_eq!(client.ts_recent_stamp,stamp);
        assert!(!client.paws_disordered_ack_eligible(&ack));
        let mut future=ack.clone();future.ack=una.wrapping_add(1);
        assert!(!client.paws_disordered_ack_eligible(&future));
    }

    #[test]
    fn middle_old_data_after_newer_hole_fill_is_retained_without_ts_or_window_change() {
        freeze();
        // The default test fixture has only 4096 bytes of send/receive
        // space. Give this three-segment scenario real room at handshake.
        let conf=|l,r|{
            let mut c=cfg(l,r);
            c.enable_timestamps=true;
            c.send_buf_size=16384;
            c.recv_buf_size=16384;
            c
        };
        let mut client=Conn::new(conf(40320,80));
        let mut server=Conn::new(conf(80,40320));
        drive_handshake(&mut client,&mut server);
        server.cfg.middle_paws_disordered_ack=true;
        let (written,wire)=client.write(&[0x5a;5000]);
        assert_eq!(written,5000);
        assert!(wire.len()>=3);
        let mut first=parse(&wire[0]);
        let mut second=parse(&wire[1]);
        let mut third=parse(&wire[2]);
        let recent=server.ts_recent.wrapping_add(30);
        first.options=vec![timestamp_option(recent,0)];
        second.options=vec![timestamp_option(recent.wrapping_sub(20),0)];
        third.options=vec![timestamp_option(recent.wrapping_sub(10),0)];
        server.handle_segment(&first);
        assert_eq!(server.ts_recent,recent);
        let stamp=server.ts_recent_stamp;
        let wnd=server.snd_wnd;
        let wl=server.snd_wl;
        let una=server.send_buf.as_ref().unwrap().una();
        let before=server.readable();
        // First delivery beyond the next gap, then the gap itself.
        assert!(server.paws_disordered_data_eligible(&third));
        server.handle_segment(&third);
        assert_eq!(server.readable(),before);
        assert!(server.paws_disordered_data_eligible(&second));
        server.handle_segment(&second);
        let expected=before+second.payload.len()+third.payload.len();
        assert_eq!(server.readable(),expected);
        assert_eq!(server.ts_recent,recent);
        assert_eq!(server.ts_recent_stamp,stamp);
        assert_eq!(server.snd_wnd,wnd);
        assert_eq!(server.snd_wl,wl);
        assert_eq!(server.send_buf.as_ref().unwrap().una(),una);
        server.handle_segment(&third);
        assert_eq!(server.readable(),expected);
        let mut data=vec![0;expected];
        assert_eq!(server.read(&mut data),expected);
        assert!(data.iter().all(|&b|b==0x5a));
    }

    #[test]
    fn middle_old_data_retains_local_paws_and_sequence_age_bounds() {
        let (mut client,mut server)=ts_pair(40321);
        let (_,wire)=client.write(&[7;4000]);
        let mut seg=parse(&wire[0]);
        let recent=server.ts_recent;
        seg.options=vec![timestamp_option(recent.wrapping_sub(20),0)];
        assert!(!server.paws_disordered_data_eligible(&seg));
        server.handle_segment(&seg);
        assert_eq!(server.readable(),0);
        server.cfg.middle_paws_disordered_ack=true;
        assert!(server.paws_disordered_data_eligible(&seg));
        let mut x=seg.clone();
        x.options=vec![timestamp_option(recent.wrapping_sub(1001),0)];
        assert!(!server.paws_disordered_data_eligible(&x));
        let mut x=seg.clone();
        x.seq=server.rcv_space().unwrap().0.wrapping_sub(1);
        assert!(!server.paws_disordered_data_eligible(&x));
        let mut x=seg.clone();
        let (nxt,wnd)=server.rcv_space().unwrap();
        x.seq=nxt.wrapping_add(wnd);
        assert!(!server.paws_disordered_data_eligible(&x));
        let mut x=seg.clone();x.flags|=flags::FIN;
        assert!(!server.paws_disordered_data_eligible(&x));
        let mut x=seg.clone();x.ack=server.send_buf.as_ref().unwrap().una().wrapping_add(1);
        assert!(!server.paws_disordered_data_eligible(&x));
    }

    #[test]
    fn paws_disordered_ack_exception_rejects_wrong_seq_ack_window_age_and_data() {
        let (mut client,server)=ts_pair(40318);
        client.cfg.middle_paws_disordered_ack=true;
        let una=client.send_buf.as_ref().unwrap().una();
        let recent=client.ts_recent;
        let mut ack=bare_ack(&client,&server,una,4096);
        client.snd_wl=Some((ack.seq,una));
        client.snd_wnd=4096u32<<client.snd_wnd_shift;
        ack.options=vec![timestamp_option(recent.wrapping_sub(5),0)];
        assert!(client.paws_disordered_ack_eligible(&ack));
        let mut x=ack.clone(); x.seq=x.seq.wrapping_add(1);
        assert!(!client.paws_disordered_ack_eligible(&x));
        let mut x=ack.clone(); x.ack=x.ack.wrapping_add(1);
        assert!(!client.paws_disordered_ack_eligible(&x));
        let mut x=ack.clone(); x.window=4097;
        assert!(!client.paws_disordered_ack_eligible(&x));
        let mut x=ack.clone(); x.window=0;
        assert!(!client.paws_disordered_ack_eligible(&x));
        let mut x=ack.clone(); x.payload=vec![1];
        assert!(!client.paws_disordered_ack_eligible(&x));
        let mut x=ack.clone(); x.flags|=flags::FIN;
        assert!(!client.paws_disordered_ack_eligible(&x));
        let too_old=(client.rto.rto().as_millis()*6/5+1) as u32;
        let mut x=ack.clone(); x.options=vec![timestamp_option(recent.wrapping_sub(too_old),0)];
        assert!(!client.paws_disordered_ack_eligible(&x));
        assert!(client.check_paws(&x).is_none());
        assert_eq!(client.ts_recent,recent);
        client.snd_wl=Some((ack.seq.wrapping_sub(1),una));
        assert!(!client.paws_disordered_ack_eligible(&ack));
    }

    #[test]
    fn paws_rejections_are_throttled() {
        let (mut client, server) = ts_pair(40314);
        let una = client.send_buf.as_ref().unwrap().una();
        let mut seg = bare_ack(&client, &server, una, 4096);
        seg.options = vec![timestamp_option(client.ts_recent.wrapping_sub(1000), 0)];
        assert_eq!(client.handle_segment(&seg).len(), 1);
        assert!(client.handle_segment(&seg).is_empty(), "unthrottled");
    }

    // Once negotiated, every segment but a RST carries a timestamp (RFC
    // 7323 §3.2), zero-window probes included.
    #[test]
    fn persist_probe_carries_timestamp() {
        let (mut client, _server) = ts_pair(40313);
        client.snd_wnd = 0;
        client.write(b"abc");
        let probe = parse(&fire_persist(&mut client)[0]);
        assert!(get_timestamp(&probe.options).is_some());
    }

    // Our FIN is ACKed but the peer never sends its own: without a
    // FIN-WAIT-2 timeout the connection would never go away.
    #[test]
    fn fin_wait_2_times_out_once_the_peer_goes_quiet() {
        freeze();
        advance(DEFAULT_FIN_WAIT2_TIMEOUT);
        let (mut client, mut server) = established(40320);
        let fin = client.release();
        let ack = deliver(&mut server, &fin);
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);

        // Not yet at half the timeout. (Data from the peer would reset it at
        // once: see released_connections_reset_on_data.)
        let half = client.cfg.fin_wait2_timeout.unwrap() / 2;
        client.last_recv = test_now() - half;
        client.released = Some(client.last_recv);
        assert!(client.tick().is_empty());

        client.last_recv = test_now() - client.cfg.fin_wait2_timeout.unwrap();
        client.released = Some(client.last_recv);
        let rst = client.tick();
        assert!(client.is_closed());
        assert!(parse(&rst[0]).has_flag(flags::RST));
    }

    // A half-close (shutdown(SHUT_WR)) leaves the application reading, so
    // however long the peer takes, the timeout is not for it: Linux applies
    // tcp_fin_timeout to orphaned sockets only.
    #[test]
    fn fin_wait_2_timeout_spares_a_half_close() {
        freeze();
        advance(DEFAULT_FIN_WAIT2_TIMEOUT);
        let (mut client, mut server) = established(40322);
        let fin = client.close();
        let ack = deliver(&mut server, &fin);
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);
        client.last_recv = test_now() - client.cfg.fin_wait2_timeout.unwrap();
        assert!(client.tick().is_empty());
        assert_eq!(client.state(), State::FinWait2);

        // Once the application lets go, the timeout applies, but it counts
        // from the release, as Linux's tcp_fin_timeout counts from close():
        // the peer's quiet spell before then was allowed.
        assert!(client.release().is_empty(), "the FIN is already out");
        assert!(client.tick().is_empty(), "reset at release");
        assert_eq!(client.state(), State::FinWait2);
        client.released = client
            .released
            .map(|_| test_now() - client.cfg.fin_wait2_timeout.unwrap());
        assert!(parse(&client.tick()[0]).has_flag(flags::RST));
        assert!(client.is_closed());
    }

    // A peer still sending ACKs is not gone: the timeout counts from the
    // later of the release and the last segment received.
    #[test]
    fn fin_wait_2_timeout_counts_from_the_last_segment() {
        freeze();
        advance(DEFAULT_FIN_WAIT2_TIMEOUT);
        let (mut client, mut server) = established(40323);
        let fin = client.release();
        let ack = deliver(&mut server, &fin);
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);
        let timeout = client.cfg.fin_wait2_timeout.unwrap();
        client.released = Some(test_now() - timeout);
        client.last_recv = test_now() - timeout / 2;
        assert!(client.tick().is_empty());
        client.last_recv = test_now() - timeout;
        assert!(parse(&client.tick()[0]).has_flag(flags::RST));
    }

    #[test]
    fn fin_wait_2_timeout_can_be_disabled() {
        // Windows Instant cannot represent time before the clock origin.
        // Advance the existing deterministic test clock, never backdate it.
        freeze();
        let mut client = Conn::new(cfg(40321, 80).fin_wait2_timeout(None));
        let mut server = Conn::new(cfg(80, 40321));
        drive_handshake(&mut client, &mut server);
        let fin = client.release();
        let ack = deliver(&mut server, &fin);
        deliver(&mut client, &ack);
        assert_eq!(client.state(), State::FinWait2);
        assert!(client.fin_wait2_deadline().is_none());
        advance(Duration::from_secs(3600));
        client.tick();
        assert_eq!(client.state(), State::FinWait2);
        assert!(client.fin_wait2_deadline().is_none());
    }

    // RFC 9293 §3.10.7.2-3: text in a SYN is queued until the connection is
    // established; until the handshake's ACK arrives it may be from a
    // spoofed source.
    #[test]
    fn syn_payload_waits_for_establishment() {
        let mut client = Conn::new(cfg(40330, 80));
        let mut server = Conn::new(cfg(80, 40330));
        let mut syn = parse(&client.connect()[0]);
        syn.payload = b"early".to_vec();
        let synack = server.accept_syn(&syn);
        assert_eq!(read_all(&mut server), b"");
        let ack = deliver(&mut client, &synack);
        deliver(&mut server, &ack);
        assert_eq!(server.state(), State::Established);
        assert_eq!(read_all(&mut server), b"early");
    }

    #[test]
    fn simultaneous_open_syn_payload_waits_for_establishment() {
        let mut a = Conn::new(cfg(40331, 80));
        let mut b = Conn::new(cfg(80, 40331));
        let a_syn = a.connect();
        let mut b_syn = parse(&b.connect()[0]);
        b_syn.payload = b"early".to_vec();
        let a_synack = a.handle_segment(&b_syn);
        assert_eq!(a.state(), State::SynReceived);
        assert_eq!(read_all(&mut a), b"");
        let b_synack = deliver(&mut b, &a_syn);
        deliver(&mut a, &b_synack);
        deliver(&mut b, &a_synack);
        assert_eq!(a.state(), State::Established);
        assert_eq!(read_all(&mut a), b"early");
    }

    // RFC 5961 §4: a blind SYN during a connect puts us in SYN-RECEIVED on
    // the attacker's sequence space, but the real SYN-ACK, whose SEQ is not
    // that IRS, must not complete the handshake there: it draws a challenge
    // ACK instead, and the attacker's data never gets in.
    #[test]
    fn blind_syn_during_connect_does_not_set_the_irs() {
        const EVIL: u32 = 0x4141_0000;
        let mut client = Conn::new(cfg(40332, 80));
        let mut server = Conn::new(cfg(80, 40332));
        let syn = client.connect();
        let evil = Segment {
            src_port: 80,
            dst_port: 40332,
            seq: EVIL,
            flags: flags::SYN,
            window: 4096,
            ..Default::default()
        };
        client.handle_segment(&evil);
        assert_eq!(client.state(), State::SynReceived);

        let synack = server.accept_syn(&parse(&syn[0]));
        let out = deliver(&mut client, &synack);
        assert_ne!(client.state(), State::Established);
        let challenge = parse(&out[0]);
        assert_eq!(challenge.flags, flags::ACK);

        let iss = client.send_buf.as_ref().unwrap().una();
        // Blind, the attacker cannot know SND.NXT; this ACK, a little
        // behind it, would do once the handshake were done.
        client.handle_segment(&Segment {
            seq: EVIL.wrapping_add(1),
            ack: iss,
            flags: flags::ACK | flags::PSH,
            payload: b"EVIL".to_vec(),
            ..evil.clone()
        });
        assert_eq!(read_all(&mut client), b"");

        // A SYN-ACK restating the IRS is the one a simultaneous open
        // expects, and still completes it.
        client.handle_segment(&Segment {
            seq: EVIL,
            ack: iss.wrapping_add(1),
            flags: flags::SYN | flags::ACK,
            ..evil
        });
        assert_eq!(client.state(), State::Established);
    }

    // A connection accepted from a SYN cookie still takes a reordered
    // segment whose ACK is a little behind SND.UNA.
    #[test]
    fn cookie_connection_accepts_slightly_old_ack() {
        let mut c = Conn::new(cfg(80, 40350));
        c.accept_cookie(&cookie_ack(), 5000, 1460);
        let una = c.send_buf.as_ref().unwrap().una();
        let seg = Segment {
            src_port: 40350,
            dst_port: 80,
            seq: 1001,
            ack: una.wrapping_sub(10),
            flags: flags::ACK,
            window: 4096,
            payload: b"hi".to_vec(),
            ..Default::default()
        };
        c.handle_segment(&seg);
        assert_eq!(read_all(&mut c), b"hi");
    }

    fn v6_pair(port: u16) -> (Conn, Conn) {
        let cfg = |local: u16, remote: u16| {
            let mut c = big(local, remote);
            c.mss = 1440;
            c.send_buf_size = 1 << 20;
            c.recv_buf_size = 1 << 20;
            let ip = |port: u16| if port == 80 { "fd00::1" } else { "fd00::2" };
            c.local_addr = Some(format!("[{}]:{local}", ip(local)).parse().unwrap());
            c.remote_addr = Some(format!("[{}]:{remote}", ip(remote)).parse().unwrap());
            c
        };
        let mut client = Conn::new(cfg(port, 80));
        let mut server = Conn::new(cfg(80, port));
        drive_handshake(&mut client, &mut server);
        (client, server)
    }

    /// Wire bytes of a segment as sent over IPv6.
    fn v6_len(p: &[u8]) -> u32 {
        40 + p.len() as u32
    }

    // Only what is larger than the path now carries goes again, as Linux's
    // tcp_simple_retransmit has it: a segment that fits got through, or
    // will. With nothing too large in flight, nothing does.
    #[test]
    fn packet_too_big_resends_only_what_does_not_fit() {
        let (mut client, _server) = v6_pair(40406);
        client.set_nodelay(true);
        let (_, flight) = client.write(&[7; 5000]);
        let last = parse(flight.last().unwrap());
        assert!(v6_len(flight.last().unwrap()) < 1400);
        let resent = client.on_icmp_too_big(1400, parse(&flight[0]).seq);
        assert_eq!(client.mss(), 1340);
        let resent = seqs(&resent);
        assert!(!resent.is_empty());
        assert!(!resent.contains(&last.seq), "a segment that fits resent");
        assert_eq!(client.score.lost_bytes(), 0);

        let (mut client, _server) = v6_pair(40407);
        client.set_nodelay(true);
        let (_, flight) = client.write(&[7; 1000]);
        assert!(v6_len(&flight[0]) < 1400);
        let resent = client.on_icmp_too_big(1400, parse(&flight[0]).seq);
        assert_eq!(client.mss(), 1340);
        assert!(resent.is_empty(), "resent what fits");
        assert_eq!(client.ca, LossState::Open);
    }

    // RFC 8201: a Packet Too Big lowers the MSS to what fits the reported
    // MTU, and what was in flight at the old size goes again, cut to fit,
    // without costing the window.
    #[test]
    fn packet_too_big_resends_the_flight_at_the_new_size() {
        let (mut client, mut server) = v6_pair(40402);
        assert_eq!((client.mss(), client.path_mtu()), (1440, 1500));
        let (_, flight) = client.write(&[7; 5000]);
        assert!(flight.iter().all(|p| v6_len(p) == 1500));
        let cwnd = client.cc.cwnd();
        let rto = client.rto_deadline;

        let first = parse(&flight[0]);
        // A forged message quoting a SEQ we never sent is ignored.
        assert!(
            client
                .on_icmp_too_big(1400, first.seq.wrapping_sub(1))
                .is_empty()
        );
        // So is one quoting SND.NXT, where nothing we sent starts.
        let nxt = client.send_buf.as_ref().unwrap().nxt();
        assert!(client.on_icmp_too_big(1400, nxt).is_empty());
        assert_eq!(client.mss(), 1440);
        let resent = client.on_icmp_too_big(1400, first.seq);
        assert_eq!((client.mss(), client.path_mtu()), (1340, 1400));
        assert_eq!(client.cc.cwnd(), cwnd, "cwnd cut for a MTU drop");
        assert!(!resent.is_empty());
        assert!(resent.iter().all(|p| v6_len(p) <= 1400), "still too big");
        assert_eq!(parse(&resent[0]).seq, first.seq, "not from SND.UNA");
        assert_eq!(client.rto_deadline.is_some(), rto.is_some());

        // Over a 1400-byte path everything arrives.
        let mut to_server = resent;
        let mut got = Vec::new();
        for _ in 0..50 {
            let fits: Vec<_> = to_server.drain(..).filter(|p| v6_len(p) <= 1400).collect();
            let acks = deliver(&mut server, &fits);
            got.extend(read_all(&mut server));
            let mut acks = acks;
            acks.extend(server.take_outgoing());
            to_server = deliver(&mut client, &acks);
            if got.len() == 5000 {
                break;
            }
        }
        assert_eq!(got, [7; 5000]);
    }

    // The path MTU goes only down, and not below the family's floor; an
    // IPv4 message without an MTU steps down RFC 1191's plateaus.
    #[test]
    fn path_mtu_floors_and_plateaus() {
        let (mut v6, _) = v6_pair(40403);
        v6.set_path_mtu(1000);
        assert_eq!(v6.path_mtu(), 1280, "below IPv6's minimum MTU");
        v6.set_path_mtu(1400);
        assert_eq!(v6.path_mtu(), 1280, "went back up");

        let (mut v4, _) = established(40404);
        assert_eq!(v4.path_mtu(), 1500);
        v4.set_path_mtu(0);
        assert_eq!(v4.path_mtu(), 1492);
        v4.set_path_mtu(0);
        assert_eq!(v4.path_mtu(), 1006);
        v4.set_path_mtu(0);
        assert_eq!(v4.path_mtu(), IPV4_MIN_PATH_MTU);
        v4.set_path_mtu(100);
        assert_eq!(v4.path_mtu(), IPV4_MIN_PATH_MTU);

        // Learned before the handshake, it caps what the peer's MSS allows.
        let mut client = Conn::new(cfg(40405, 80));
        let mut server = Conn::new(cfg(80, 40405));
        let syn = client.connect();
        client.set_path_mtu(1200);
        let synack = server.accept_syn(&parse(&syn[0]));
        client.handle_segment(&parse(&synack[0]));
        assert_eq!(client.mss(), 1160);
    }

    // A cookie connection put back in SYN-RECEIVED resends the cookie's
    // SYN-ACK, and a later segment of the peer's completes it.
    #[test]
    fn cookie_connection_can_wait_in_syn_received() {
        let mut c = Conn::new(cfg(80, 40290));
        c.accept_cookie_syn_received(&cookie_ack(), 5000, 1400);
        assert_eq!(c.state(), State::SynReceived);
        assert!(c.take_outgoing().is_empty(), "sent before the RTO");
        let synack = parse(&fire_rto(&mut c)[0]);
        assert_eq!(synack.flags, flags::SYN | flags::ACK);
        assert_eq!((synack.seq, synack.ack), (5000, 1001));
        let seg = Segment {
            seq: 1003,
            payload: b"cd".to_vec(),
            ..cookie_ack()
        };
        c.handle_segment(&seg);
        assert_eq!(c.state(), State::Established);
        assert_eq!(c.mss, 1400);
        c.handle_segment(&Segment {
            payload: b"ab".to_vec(),
            ..cookie_ack()
        });
        assert_eq!(read_all(&mut c), b"abcd");
    }

    // RFC 6528: a new connection on the same 4-tuple starts just past the
    // last one in sequence space, and only the clock moved in between.
    #[test]
    fn isn_follows_rfc6528_clock() {
        let iss = |_| {
            let mut c = Conn::new(cfg(40260, 80));
            c.connect();
            c.send_buf.as_ref().unwrap().una()
        };
        let (first, second) = (iss(0), iss(1));
        assert!(second.wrapping_sub(first) < 1 << 20, "{first} {second}");
    }

    /// Every 4th segment of a large flight lost, and every ACK for the
    /// rest, so the RTO fires. Go-back-N then resends segments the
    /// receiver already holds, and their duplicate ACKs arrive once the
    /// cumulative ACK has reached `recover`. Returns whether fast recovery
    /// started after the timeout, and how many retransmissions were of
    /// data the receiver already had.
    fn post_rto_run(sack: bool, port: u16) -> (bool, usize) {
        let conf = |l, r| {
            big(l, r)
                .send_buf_size(1 << 20)
                .recv_buf_size(1 << 20)
                .enable_sack(sack)
        };
        let mut client = Conn::new(conf(port, 80));
        let mut server = Conn::new(conf(80, port));
        drive_handshake(&mut client, &mut server);
        let (_, mut out) = client.write(&vec![1u8; 1 << 20]);
        for _ in 0..3 {
            let acks = deliver(&mut server, &out);
            read_all(&mut server);
            out = deliver(&mut client, &acks);
        }
        assert!(out.len() >= 40);
        let arrived: Vec<Vec<u8>> = out
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 != 0)
            .map(|(_, p)| p.clone())
            .collect();
        let _lost_acks = deliver(&mut server, &arrived);
        let recover = client.send_buf.as_ref().unwrap().nxt();
        let mut out = fire_rto(&mut client);
        let (mut fast_recovery, mut spurious) = (false, 0);
        for _ in 0..40 {
            let mut acks = Vec::new();
            for p in &out {
                let s = parse(p);
                let rcv_nxt = server.recv_buf.as_ref().unwrap().nxt();
                let end = s.seq.wrapping_add(s.payload.len() as u32);
                if !s.payload.is_empty() && seq_before_eq(end, rcv_nxt) {
                    spurious += 1;
                }
                acks.extend(server.handle_segment(&s));
            }
            read_all(&mut server);
            acks.extend(server.take_outgoing());
            out = Vec::new();
            for a in &acks {
                out.extend(client.handle_segment(&parse(a)));
                fast_recovery |= client.in_recovery();
            }
            let una = client.send_buf.as_ref().unwrap().una();
            if seq_after(una, recover.wrapping_add(200_000)) {
                break;
            }
        }
        (fast_recovery, spurious)
    }

    #[test]
    fn go_back_n_duplicates_do_not_start_fast_recovery() {
        for (sack, port) in [(false, 40290), (true, 40291)] {
            let (fast_recovery, spurious) = post_rto_run(sack, port);
            assert!(
                !fast_recovery,
                "sack {sack}: fast recovery after the RTO, {spurious} needless resends"
            );
        }
    }

    #[test]
    fn partial_ack_retransmits_next_hole() {
        partial_ack_run(false);
    }

    #[test]
    fn sack_recovery_resends_every_lost_hole_in_one_round_trip() {
        partial_ack_run(true);
    }

    // VTCP_SEED=n replays one failing seed; VTCP_FUZZ_SEEDS=n widens the
    // sweep (worth running in release mode).
    #[test]
    fn lossy_link_delivers_everything_before_close() {
        let env = |k| {
            std::env::var(k)
                .ok()
                .map(|v: String| v.parse::<u64>().unwrap())
        };
        let seeds = match env("VTCP_SEED") {
            Some(s) => s..s + 1,
            None => 0..env("VTCP_FUZZ_SEEDS").unwrap_or(500),
        };
        for seed in seeds {
            lossy_run(seed);
        }
    }

    const CONTROLLERS: [CongestionKind; 4] = [
        CongestionKind::Cubic,
        CongestionKind::NewReno,
        CongestionKind::HighSpeed,
        CongestionKind::Bbr,
    ];

    /// What a [`stress_run`] varies per seed.
    #[derive(Debug)]
    struct StressCfg {
        buf: usize,
        mss: u16,
        ts: [bool; 2],
        sack: [bool; 2],
        wscale: [bool; 2],
        loss_pct: u64,
        blackout: bool,
        autotune: [bool; 2],
        congestion: [CongestionKind; 2],
        ss_after_idle: [bool; 2],
        pacing: [bool; 2],
        ecn: [EcnMode; 2],
        /// What the link does to ECN: see [`ecn_hop`].
        ecn_path: u64,
        /// Each end's PLPMTUD.
        mtu_probing: [MtuProbing; 2],
        /// Each direction's black hole, zero for none: packets larger than
        /// this vanish without an ICMP message. Only where the sender
        /// searches for the path MTU: without, a black hole is the end of
        /// the connection.
        black_hole: [u32; 2],
        /// TCP Fast Open, on both ends: 0 off; the client's SYN asks for a
        /// cookie (1), brings a valid one and data (2), or a stale one (3).
        fast_open: u64,
    }

    impl StressCfg {
        fn new(seed: u64) -> Self {
            let mut r = Rng(splitmix(seed ^ 0xABCDEF) | 1);
            let pair = |r: &mut Rng| [r.below(2) == 0, r.below(2) == 0];
            let (ts, sack, wscale) = (pair(&mut r), pair(&mut r), pair(&mut r));
            // In this order, so each seed keeps what it drew before
            // `autotune` was added.
            let buf = [4096, 65536, 1 << 18, 1 << 20][r.below(4) as usize];
            let mss = [536, 1000, 1460][r.below(3) as usize];
            let loss_pct = [0, 2, 10, 30][r.below(4) as usize];
            let blackout = r.below(2) == 0;
            Self {
                buf,
                mss,
                ts,
                sack,
                wscale,
                loss_pct,
                blackout,
                autotune: pair(&mut r),
                congestion: [
                    CONTROLLERS[r.below(4) as usize],
                    CONTROLLERS[r.below(4) as usize],
                ],
                ss_after_idle: pair(&mut r),
                pacing: pair(&mut r),
                // Drawn apart, so each seed keeps the run it had before.
                ecn: {
                    let mut e = Rng(splitmix(seed ^ 0xEC) | 1);
                    let modes = [
                        EcnMode::Off,
                        EcnMode::Passive,
                        EcnMode::Classic,
                        EcnMode::Accurate,
                    ];
                    [modes[e.below(4) as usize], modes[e.below(4) as usize]]
                },
                ecn_path: Rng(splitmix(seed ^ 0xECE) | 1).below(6),
                mtu_probing: [MtuProbing::Off; 2],
                black_hole: [0; 2],
                fast_open: Rng(splitmix(seed ^ 0xF0) | 1).below(8).saturating_sub(4),
            }
            .with_black_holes(seed)
        }

        fn with_black_holes(mut self, seed: u64) -> Self {
            let mut m = Rng(splitmix(seed ^ 0x3D1) | 1);
            let modes = [MtuProbing::Off, MtuProbing::OnBlackHole, MtuProbing::Always];
            for i in 0..2 {
                self.mtu_probing[i] = modes[m.below(3) as usize];
                // Between the smallest MTU a black hole can take the
                // connection to and the largest segment it sends.
                let widest = u64::from(self.mss) + 40;
                let floor = u64::from(IPV4_MIN_PATH_MTU);
                if self.mtu_probing[i] != MtuProbing::Off && m.below(3) == 0 {
                    self.black_hole[i] = (floor + m.below(widest - floor + 1)) as u32;
                }
            }
            self
        }
    }

    /// A packet crossing a link that, by `path`: leaves ECN be (0); marks
    /// ECN-capable packets CE, now and then (1) or half the time (2);
    /// clears every IP mark (3); clears the TCP ECN flags, as a middlebox
    /// may (4); or sets codepoints at random, Not-ECT ones included (5).
    /// None of it may cost a byte: ECN only ever changes how fast data is
    /// sent.
    fn ecn_hop(path: u64, rng: &mut Rng, pkt: Vec<u8>, ecn: IpEcn) -> (Vec<u8>, IpEcn) {
        let ect = matches!(ecn, IpEcn::ECT0 | IpEcn::ECT1);
        match path {
            1 if ect && rng.below(10) == 0 => (pkt, IpEcn::CE),
            2 if ect && rng.below(2) == 0 => (pkt, IpEcn::CE),
            3 => (pkt, IpEcn::NOT_ECT),
            4 => {
                let mut seg = parse(&pkt);
                seg.ae = false;
                seg.flags &= !(flags::ECE | flags::CWR);
                (seg.marshal(), ecn)
            }
            5 => (pkt, IpEcn(rng.below(4) as u8)),
            _ => (pkt, ecn),
        }
    }

    fn splitmix(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Loss-recovery bookkeeping that must hold after every event.
    fn check_invariants(c: &Conn, ctx: &dyn Fn() -> String) {
        let Some(sb) = c.send_buf.as_ref() else {
            return;
        };
        if !c.state.is_synchronized() {
            return;
        }
        let (una, nxt) = (sb.una(), sb.nxt());
        assert!(seq_before_eq(una, nxt), "{}: SND.UNA past SND.NXT", ctx());
        if !c.closed && c.state != State::TimeWait {
            c.score.check();
            assert_eq!(c.score.end_seq(), nxt, "{}: scoreboard end", ctx());
            assert!(
                c.score.is_empty() || c.score.head(u32::MAX).unwrap().0 == una,
                "{}: scoreboard start",
                ctx()
            );
            assert!(
                c.in_flight() as usize <= sb.unacked(),
                "{}: in_flight {} > unacked {}",
                ctx(),
                c.in_flight(),
                sb.unacked()
            );
            assert!(
                c.ca != LossState::Open || c.score.lost_bytes() == 0,
                "{}: losses left unrepaired",
                ctx()
            );
            if c.ca != LossState::Open {
                assert!(
                    seq_before_eq(c.recover, nxt),
                    "{}: recover past SND.NXT",
                    ctx()
                );
            }
            // Something always stands ready to act on what is out.
            assert!(
                sb.unacked() == 0 || c.rto_deadline.is_some() || c.persist_deadline.is_some(),
                "{}: data out and no timer",
                ctx()
            );
        }
        if let Some(rb) = c.recv_buf.as_ref().filter(|_| !c.closed)
        {
            // Whatever came in is ACKed, or its delayed ACK is on the way:
            // nothing waits on an ACK that will never be sent.
            assert!(
                c.last_ack_sent == Some(rb.nxt()) || c.delack_deadline.is_some(),
                "{}: data received and no ACK owed",
                ctx()
            );
        }
        if let Some(rb) = c.recv_buf.as_ref() {
            // The receive limit may stand above what is paid for, after an
            // idle spell, but never below.
            let snd = sb.capacity() - c.cfg.send_buf_size;
            assert_eq!(
                snd + c.rcv_grown,
                c.grown,
                "{}: growth not accounted",
                ctx()
            );
            assert!(
                rb.limit() >= c.cfg.recv_buf_size + c.rcv_grown,
                "{}: receive growth not accounted",
                ctx()
            );
            assert!(
                sb.capacity() <= c.cfg.send_max(),
                "{}: send buffer past max",
                ctx()
            );
            assert!(
                rb.limit() <= c.cfg.recv_max(),
                "{}: recv buffer past max",
                ctx()
            );
        }
    }

    /// A harsher [`lossy_run`]: buffers up to a megabyte (so window
    /// scaling), each side choosing SACK, timestamps and window scaling on
    /// its own, loss rates up to 30%, blackouts that drop everything for a
    /// while, and timers that fire while segments are still in flight.
    /// Every byte must arrive, in order, and both ends must close.
    fn stress_run(seed: u64) {
        let sc = StressCfg::new(seed);
        let mut rng = Rng(splitmix(seed) | 1);
        let mk = |local, remote, i: usize| {
            // Fast Open's cookie goes by the addresses.
            let c = if sc.fast_open > 0 {
                tfo_cfg(local, remote)
            } else {
                cfg(local, remote)
            };
            c.enable_timestamps(sc.ts[i])
                .enable_sack(sc.sack[i])
                .mss(sc.mss)
                .no_window_scaling(!sc.wscale[i])
                .send_buf_size(sc.buf)
                .recv_buf_size(sc.buf)
                .autotune(sc.autotune[i])
                .congestion(sc.congestion[i])
                .slow_start_after_idle(sc.ss_after_idle[i])
                .pacing(sc.pacing[i])
                .send_buf_max(sc.buf * 4)
                .recv_buf_max(sc.buf * 4)
                .ecn(sc.ecn[i])
                .mtu_probing(sc.mtu_probing[i])
        };
        let mut ecn_rng = Rng(splitmix(seed ^ 0xEC0) | 1);
        let a = Conn::new(mk(40300, 80, 0));
        let b = Conn::new(mk(80, 40300, 1));
        let max_len = (sc.buf as u64 * 2).min(400_000);
        let mut sides = [a, b].map(|conn| {
            let len = rng.below(max_len) as usize;
            Side {
                conn,
                to_send: (0..len).map(|_| rng.next() as u8).collect(),
                written: 0,
                received: Vec::new(),
                close_called: false,
            }
        });
        let syn = match sc.fast_open {
            0 => sides[0].conn.connect(),
            k => {
                let valid = fastopen::cookie(0, [10, 0, 0, 1].into(), [10, 0, 0, 2].into());
                let cookie = [None, Some(&valid[..]), Some(&[0xAA; 8][..])][k as usize - 1];
                let s = &mut sides[0];
                let (n, syn) = s.conn.connect_fast_open(cookie, None, &s.to_send);
                s.written = n;
                syn
            }
        };
        let syn = marked(&sides[0].conn, syn);
        // Segments with their IP-ECN codepoints.
        let mut links: [Vec<(Vec<u8>, IpEcn)>; 2] = [syn, Vec::new()];
        let done = |s: &[Side; 2]| {
            s.iter().all(|x| {
                x.close_called
                    && x.conn.fin_received()
                    && matches!(x.conn.state(), State::TimeWait | State::Closed)
            })
        };
        let mut blackout = [0u32; 2];
        // Each direction's path MTU, which now and then narrows: what no
        // longer fits is dropped, and its sender told (always: a lost
        // Packet Too Big is a black hole no TCP gets out of).
        let mut path_mtu = [u32::MAX; 2];
        let mut step = 0;
        while !done(&sides) {
            step += 1;
            assert!(
                step < 3_000_000,
                "seed {seed} {sc:?}: stuck: {:?} / {:?} (written {}/{} {}/{}, received {} {})",
                sides[0].conn,
                sides[1].conn,
                sides[0].written,
                sides[0].to_send.len(),
                sides[1].written,
                sides[1].to_send.len(),
                sides[0].received.len(),
                sides[1].received.len(),
            );
            let ctx = || format!("seed {seed} step {step}");
            let i = rng.below(2) as usize;
            match rng.below(12) {
                0..=1 => {
                    let s = &mut sides[i];
                    if s.written < s.to_send.len() {
                        let end = (s.written + 1 + rng.below(20_000) as usize).min(s.to_send.len());
                        let (n, out) = s.conn.write(&s.to_send[s.written..end]);
                        s.written += n;
                        links[i].extend(marked(&s.conn, out));
                    } else if !s.close_called
                        && !matches!(s.conn.state(), State::Closed | State::SynSent)
                        && rng.below(4) == 0
                    {
                        s.close_called = true;
                        links[i].extend(sent_by(&mut s.conn, Conn::close));
                    }
                }
                2..=3 => {
                    let s = &mut sides[i];
                    let mut buf = vec![0u8; 1 + rng.below(30_000) as usize];
                    let n = s.conn.read(&mut buf);
                    s.received.extend_from_slice(&buf[..n]);
                    links[i].extend(sent_by(&mut s.conn, Conn::take_outgoing));
                }
                4..=10 => {
                    if links[i].is_empty() {
                        continue;
                    }
                    let k = if rng.below(8) == 0 {
                        rng.below(links[i].len().min(20) as u64) as usize
                    } else {
                        0
                    };
                    let (pkt, ecn) = links[i].remove(k);
                    if rng.below(20_000) == 0 {
                        let now = path_mtu[i].min(sc.mss as u32 + 40);
                        path_mtu[i] = IPV4_MIN_PATH_MTU + rng.below(now as u64) as u32 / 2;
                    }
                    if 20 + pkt.len() as u32 > path_mtu[i] {
                        let seg = parse(&pkt);
                        let c = &mut sides[i].conn;
                        links[i].extend(sent_by(c, |c| c.on_icmp_too_big(path_mtu[i], seg.seq)));
                        check_invariants(c, &ctx);
                        continue;
                    }
                    // Whether either end struggles or not: it is PLPMTUD's
                    // to get out of.
                    if sc.black_hole[i] > 0 && 20 + pkt.len() as u32 > sc.black_hole[i] {
                        continue;
                    }
                    // As in lossy_run, the link stops losing while either end
                    // is halfway to giving up, so giving up is the engine's
                    // fault, not the dice's.
                    let struggling = sides.iter().any(|s| s.conn.unanswered() >= MAX_RETRIES / 2);
                    if sc.blackout && !struggling && blackout[i] == 0 && rng.below(3000) == 0 {
                        blackout[i] = 1 + rng.below(200) as u32;
                    }
                    if blackout[i] > 0 {
                        blackout[i] -= 1;
                        if !struggling {
                            continue;
                        }
                    }
                    let fate = rng.below(100);
                    if fate < sc.loss_pct && !struggling {
                        continue;
                    }
                    if fate == 99 {
                        links[i].insert(0, (pkt.clone(), ecn));
                    }
                    let (pkt, ecn) = ecn_hop(sc.ecn_path, &mut ecn_rng, pkt, ecn);
                    let seg = parse(&pkt);
                    let peer = &mut sides[1 - i].conn;
                    let out = if peer.state() == State::Closed
                        && !peer.is_closed()
                        && seg.flags & (flags::SYN | flags::ACK) == flags::SYN
                    {
                        peer.accept_syn_ecn(&seg, ecn)
                    } else {
                        peer.handle_segment_ecn(&seg, ecn)
                    };
                    check_invariants(peer, &ctx);
                    links[1 - i].extend(marked(peer, out));
                }
                _ => {
                    // Time passes: usually once the links are quiet, but
                    // now and then with segments still in flight, which is
                    // how a timer beats an ACK on a real network.
                    let calm = sides.iter().all(|s| s.conn.unanswered() < 2);
                    let busy = !links[0].is_empty() || !links[1].is_empty();
                    if busy && (rng.below(8) != 0 || !calm) {
                        continue;
                    }
                    // The clock does not really move, so neither would the
                    // challenge-ACK throttle's; a timer firing stands for
                    // more time than its interval, on both ends.
                    for s in sides.iter_mut() {
                        s.conn.last_oow_ack = None;
                    }
                    advance(Duration::from_micros(rng.below(20_000)));
                    let c = &mut sides[i].conn;
                    let now = test_now();
                    for d in [
                        &mut c.rto_deadline,
                        &mut c.persist_deadline,
                        &mut c.reo_deadline,
                        &mut c.pto_deadline,
                        &mut c.delack_deadline,
                        &mut c.pace_deadline,
                    ] {
                        if d.is_some() {
                            *d = Some(now);
                        }
                    }
                    links[i].extend(sent_by(c, Conn::tick));
                    check_invariants(c, &ctx);
                }
            }
        }
        for s in &mut sides {
            s.received.extend(read_all(&mut s.conn));
        }
        assert!(
            sides[1].received == sides[0].to_send,
            "seed {seed} {sc:?}: a to b stream corrupted"
        );
        assert!(
            sides[0].received == sides[1].to_send,
            "seed {seed} {sc:?}: b to a stream corrupted"
        );
    }

    // VTCP_SEED=n replays one seed, VTCP_FUZZ_SEEDS=n widens the sweep, as
    // for lossy_link_delivers_everything_before_close; each seed here costs
    // far more, so the default sweep is smaller.
    #[test]
    fn stressed_link_delivers_everything_before_close() {
        let env = |k| {
            std::env::var(k)
                .ok()
                .map(|v: String| v.parse::<u64>().unwrap())
        };
        let seeds = match env("VTCP_SEED") {
            Some(s) => s..s + 1,
            None => 0..env("VTCP_FUZZ_SEEDS").unwrap_or(200),
        };
        for seed in seeds {
            stress_run(seed);
        }
    }

    // --- Buffer auto-tuning ------------------------------------------------

    /// A budget of its own, so that a test neither starves nor is starved
    /// by the others running at the same time.
    fn own_budget(cap: usize) -> &'static Budget {
        Box::leak(Box::new(Budget::new(cap)))
    }

    fn tuned(local: u16, remote: u16) -> ConnConfig {
        big(local, remote)
            .autotune(true)
            .send_buf_max(1 << 20)
            .recv_buf_max(1 << 20)
    }

    fn tuned_pair(port: u16, conf: impl Fn(u16, u16) -> ConnConfig, budget: usize) -> (Conn, Conn) {
        let mut client = Conn::new(conf(port, 80));
        let mut server = Conn::new(conf(80, port));
        let budget = own_budget(budget);
        client.budget = budget;
        server.budget = budget;
        drive_handshake(&mut client, &mut server);
        // The handshake timed a round trip of next to nothing, which would
        // pace the receiver's measurements; these tests stand for their
        // round trips with RcvSpace::backdate instead.
        server.rto = RtoState::new(test_now());
        (client, server)
    }

    /// Stream from `tx` to `rx` for `rounds` round trips, `tx` writing
    /// `chunk` bytes each time and `rx` reading everything as if a round
    /// trip had passed. Returns `rx`'s last ACKs.
    fn tuned_rounds(tx: &mut Conn, rx: &mut Conn, chunk: usize, rounds: usize) -> Vec<Vec<u8>> {
        let chunk = vec![7u8; chunk];
        let (_, mut out) = tx.write(&chunk);
        let mut acks = Vec::new();
        for _ in 0..rounds {
            acks = deliver(rx, &out);
            rx.rcv_space.backdate(Duration::from_secs(1));
            read_all(rx);
            acks.extend(rx.take_outgoing());
            out = deliver(tx, &acks);
            out.extend(tx.write(&chunk).1);
        }
        acks
    }

    /// The receive buffer grows to what the application reads per round
    /// trip calls for, and the window advertised follows it past the
    /// initial size, but not past the maximum.
    #[test]
    fn receive_buffer_grows_with_what_is_read() {
        let (mut client, mut server) = tuned_pair(40500, tuned, usize::MAX);
        let acks = tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        let limit = server.recv_buf.as_ref().unwrap().limit();
        assert!(limit > 1 << 16, "not grown: {limit}");
        assert_eq!(limit, 1 << 20, "not grown to the maximum");
        let wnd = (parse(acks.last().unwrap()).window as usize) << server.rcv_wnd_shift;
        assert!(
            wnd > 1 << 16,
            "window not advertised past the initial size: {wnd}"
        );
        assert_eq!(
            server.grown,
            limit - (1 << 16) + (server.send_buf.as_ref().unwrap().capacity() - (1 << 16))
        );

        // Without auto-tuning, it stays put.
        let fixed = |l, r| tuned(l, r).autotune(false);
        let (mut client, mut server) = tuned_pair(40501, fixed, usize::MAX);
        tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        assert_eq!(server.recv_buf.as_ref().unwrap().limit(), 1 << 16);
        assert_eq!(client.send_buf.as_ref().unwrap().capacity(), 1 << 16);
        assert_eq!((client.grown, server.grown), (0, 0));
    }

    /// An application that reads no faster than before gets no more.
    #[test]
    fn receive_buffer_stays_for_a_slow_reader() {
        let (mut client, mut server) = tuned_pair(40502, tuned, usize::MAX);
        tuned_rounds(&mut client, &mut server, 5000, 12);
        assert_eq!(server.recv_buf.as_ref().unwrap().limit(), 1 << 16);
    }

    /// The window scale is chosen for the largest buffer auto-tuning may
    /// reach, since it cannot change after the handshake, but no coarser
    /// than half the initial buffer.
    #[test]
    fn window_scale_is_chosen_from_the_maximum() {
        let wscale = |c: ConnConfig| {
            let syn = parse(&Conn::new(c).connect()[0]);
            get_wscale(&syn.options).unwrap()
        };
        let c = ConnConfig::default().local_port(40503).remote_port(80);
        // 16 MiB >> 8 is 65536, one past the largest window.
        assert_eq!(wscale(c.clone()), 9);
        assert_eq!(wscale(c.clone().recv_buf_max(1 << 20)), 5);
        assert_eq!(wscale(c.clone().autotune(false)), 5);
        // A maximum below the initial size is no maximum.
        assert_eq!(wscale(c.clone().recv_buf_max(1000)), 5);
        assert_eq!(wscale(c.clone().recv_buf_size(600)), 8);
        assert_eq!(wscale(c.clone().recv_buf_size(0)), 0);
        assert_eq!(wscale(c.recv_buf_max(1 << 30)), 14);
    }

    /// With a scale larger than the buffer calls for, a window smaller than
    /// a unit is rounded up, not advertised as closed, and what the peer
    /// sends into the rounded-up part is taken.
    #[test]
    fn scaled_window_smaller_than_a_unit_stays_open() {
        let conf = |l, r| cfg(l, r).autotune(true).recv_buf_max(16 << 20);
        let (mut client, mut server) = tuned_pair(40504, conf, usize::MAX);
        assert_eq!(server.rcv_wnd_shift, 9);
        let (_, mut pkts) = client.write(&[1; 3996]);
        let mut last_ack = None;
        while !pkts.is_empty() {
            let acks = deliver(&mut server, &pkts);
            last_ack = acks.last().cloned().or(last_ack);
            pkts = deliver(&mut client, &acks);
        }
        assert_eq!(
            parse(&last_ack.unwrap()).window,
            1,
            "100 bytes left, advertised as one unit"
        );
        let (_, pkts) = client.write(&[2; 500]);
        assert!(!pkts.is_empty());
        deliver(&mut server, &pkts);
        assert_eq!(server.recv_buf.as_ref().unwrap().readable(), 4496);
    }

    /// An application that stops reading closes the window, whatever the
    /// sender's segment size: the edge may come back by less than a unit as
    /// it closes (RFC 7323 §2.4), but not move on past the buffer, and
    /// whatever the peer sent up to the furthest edge advertised is taken.
    #[test]
    fn a_scaled_window_closes_on_a_stalled_reader() {
        let conf = |l, r| cfg(l, r).autotune(true).recv_buf_max(16 << 20);
        let (mut client, mut server) = tuned_pair(40509, conf, usize::MAX);
        let unit = 1u32 << server.rcv_wnd_shift;
        assert!(unit > 1);
        let limit = server.recv_buf.as_ref().unwrap().limit() as u32;
        let (_, mut pkts) = client.write(&[1; 20_000]);
        let (mut furthest, mut retracted) = (0u32, false);
        for _ in 0..1000 {
            if pkts.is_empty() {
                advance(Duration::from_secs(1));
                pkts = client.tick();
                if pkts.is_empty() {
                    break;
                }
            }
            let acks = deliver(&mut server, &pkts);
            for a in &acks {
                let a = parse(a);
                let edge = a.ack.wrapping_add(u32::from(a.window) * unit);
                if seq_after(edge, furthest) || furthest == 0 {
                    furthest = edge;
                } else if seq_before(edge, furthest) {
                    retracted = true;
                    assert!(
                        furthest.wrapping_sub(edge) < unit,
                        "shrunk by a unit or more"
                    );
                }
            }
            pkts = deliver(&mut client, &acks);
        }
        let held = server.recv_buf.as_ref().unwrap().readable() as u32;
        assert!(held < limit + unit, "{held} held for a buffer of {limit}");
        assert_eq!(client.snd_wnd, 0, "the window never closed");
        let sb = client.send_buf.as_ref().unwrap();
        assert_eq!(sb.una(), sb.nxt(), "data sent within the window dropped");
        assert!(retracted, "no edge came back: nothing tested");
    }

    /// The send buffer grows with cwnd while the application keeps it full,
    /// and not for one that writes little.
    #[test]
    fn send_buffer_grows_with_the_congestion_window() {
        let (mut client, mut server) = tuned_pair(40505, tuned, usize::MAX);
        tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        let cap = client.send_buf.as_ref().unwrap().capacity();
        assert!(cap > 1 << 16, "not grown: {cap}");
        assert!(cap <= 1 << 20);
        let cwnd = client.cc.cwnd() as usize;
        assert!(cap <= 2 * cwnd, "grown past twice cwnd: {cap} for {cwnd}");

        let (mut client, mut server) = tuned_pair(40506, tuned, usize::MAX);
        tuned_rounds(&mut client, &mut server, 1000, 30);
        assert_eq!(client.send_buf.as_ref().unwrap().capacity(), 1 << 16);
    }

    #[test]
    fn send_buffer_grows_when_owner_writes_exact_available() {
        let (mut tx, mut rx) = tuned_pair(40524, tuned, usize::MAX);
        let mut out = Vec::new();
        let initial = tx.send_buf.as_ref().unwrap().capacity();
        let chunk = vec![7u8; 1 << 20];
        for _ in 0..20 {
            // Model ServerFlow: never read more than the destination can accept.
            let room = tx.send_available();
            if room != 0 {
                let (n, packets) = tx.write(&chunk[..room]);
                assert_eq!(n, room);
                out.extend(packets);
            }
            let mut acks = deliver(&mut rx, &out);
            rx.rcv_space.backdate(Duration::from_secs(1));
            read_all(&mut rx);
            acks.extend(rx.take_outgoing());
            out = deliver(&mut tx, &acks);
        }
        assert!(tx.send_buf.as_ref().unwrap().capacity() > initial);
    }

    /// Growth stops where the budget runs out, without failing anything,
    /// and is given back when the connection frees its buffers or goes
    /// away.
    #[test]
    fn budget_bounds_growth_and_is_given_back() {
        let (mut client, mut server) = tuned_pair(40507, tuned, 100_000);
        let budget = client.budget;
        let acks = tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        assert_eq!(budget.used(), 100_000);
        assert_eq!(client.grown + server.grown, 100_000);
        let total = |c: &Conn| {
            c.send_buf.as_ref().unwrap().capacity() + c.recv_buf.as_ref().unwrap().limit()
        };
        assert_eq!(total(&client) + total(&server), 4 * (1 << 16) + 100_000);
        // Still moving data.
        assert!(!acks.is_empty());
        assert!(read_all(&mut server).is_empty());

        // Closed: back to the initial sizes, and the budget freed.
        assert!(server.grown > 0);
        server.abort();
        assert_eq!(total(&server), 2 * (1 << 16));
        assert_eq!(server.grown, 0);
        assert_eq!(budget.used(), client.grown);

        // Dropped without closing.
        let (mut client, mut server) = tuned_pair(40508, tuned, 100_000);
        let budget = client.budget;
        tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        assert!(server.grown > 0);
        drop(server);
        assert_eq!(budget.used(), client.grown);
    }

    /// A share of the budget bounds the growth of the connections held to
    /// it, however much the budget itself has left, and is given back
    /// with it.
    #[test]
    fn budget_share_bounds_growth() {
        let (mut client, mut server) = tuned_pair(40511, tuned, usize::MAX);
        let budget = client.budget;
        let share = Arc::new(Budget::new(100_000));
        client.set_budget_share(share.clone());
        server.set_budget_share(share.clone());
        tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        assert_eq!(client.grown + server.grown, 100_000);
        assert_eq!((budget.used(), share.used()), (100_000, 100_000));
        drop((client, server));
        assert_eq!((budget.used(), share.used()), (0, 0));

        // The budget running out first leaves the share untouched.
        let (mut client, mut server) = tuned_pair(40512, tuned, 50_000);
        let budget = client.budget;
        client.set_budget_share(share.clone());
        server.set_budget_share(share.clone());
        tuned_rounds(&mut client, &mut server, 1 << 18, 12);
        assert_eq!((budget.used(), share.used()), (50_000, 50_000));
    }

    /// Stream `rounds` round trips from `tx` to `rx` as [`tuned_rounds`]
    /// does, then let everything be delivered and acknowledged. Returns
    /// each right edge `rx` advertised, in order.
    fn tuned_run(tx: &mut Conn, rx: &mut Conn, rounds: usize) -> Vec<u32> {
        let chunk = vec![7u8; 1 << 18];
        let (_, mut out) = tx.write(&chunk);
        let mut edges = Vec::new();
        for i in 0..rounds + 20 {
            advance(Duration::from_millis(5));
            let mut acks = deliver(rx, &out);
            rx.rcv_space.backdate(Duration::from_secs(1));
            read_all(rx);
            acks.extend(rx.take_outgoing());
            acks.extend(delack_expired(rx));
            for a in &acks {
                let s = parse(a);
                edges.push(s.ack.wrapping_add(u32::from(s.window) << rx.rcv_wnd_shift));
            }
            advance(Duration::from_millis(5));
            out = deliver(tx, &acks);
            if i < rounds {
                out.extend(tx.write(&chunk).1);
            } else if out.is_empty() && tx.send_buf.as_ref().unwrap().unacked() == 0 {
                return edges;
            }
        }
        panic!("never drained");
    }

    /// A connection left idle gives its buffer growth back, so that
    /// connections held open and silent cannot keep the budget from the
    /// rest. The window already advertised stays open: the receive limit
    /// comes down behind it as it is used, and grows again as reading
    /// calls for.
    #[test]
    fn idle_connection_gives_growth_back() {
        freeze();
        let (mut client, mut server) = tuned_pair(40509, tuned, 1 << 20);
        let budget = client.budget;
        tuned_run(&mut client, &mut server, 12);
        assert!(client.grown > 0 && server.grown > 0);
        // Another connection finds the budget taken.
        let (mut c2, mut s2) = tuned_pair(40510, tuned, usize::MAX);
        (c2.budget, s2.budget) = (budget, budget);
        let held = budget.used();
        assert!(held > 1 << 19, "{held}");

        // A short pause keeps it.
        advance(Duration::from_millis(500));
        client.tick();
        server.tick();
        assert_eq!(budget.used(), held);
        // Idle for longer, it goes back.
        let rto = client.rto.rto().max(server.rto.rto());
        advance(rto.max(IDLE_SHED_MIN));
        let _ = client.tick();
        let _ = server.tick();
        assert_eq!((client.grown, server.grown, budget.used()), (0, 0, 0));
        assert_eq!(client.send_buf.as_ref().unwrap().capacity(), 1 << 16);
        let rb = server.recv_buf.as_ref().unwrap();
        let promised = server.rcv_adv.unwrap().wrapping_sub(rb.nxt()) as usize;
        assert!(rb.limit() >= promised, "window taken back");
        // Nothing more to do: a driver does not spin on it.
        assert!(server.next_deadline().is_none_or(|d| d > test_now()));
        assert!(client.next_deadline().is_none_or(|d| d > test_now()));

        // The other connection can grow now.
        tuned_run(&mut c2, &mut s2, 12);
        assert!(c2.grown > 0 && s2.grown > 0);
        drop((c2, s2));

        // Data moves again: the edge never goes back by a unit of the
        // window scale or more (less is the rounding of a scaled window,
        // not the limit's doing), the limit settles to what is paid for,
        // and growth resumes.
        let unit = 1u32 << server.rcv_wnd_shift;
        let mut max = server.rcv_adv.unwrap();
        for e in tuned_run(&mut client, &mut server, 12) {
            assert!(
                seq_after(e.wrapping_add(unit), max),
                "edge went back from {max} to {e}"
            );
            if seq_after(e, max) {
                max = e;
            }
        }
        assert!(server.grown > 0, "no growth after the idle spell");
        let rb = server.recv_buf.as_ref().unwrap();
        assert_eq!(rb.limit(), (1 << 16) + server.rcv_grown);
    }

    /// next_deadline is the earliest timer tick() would act on, and
    /// nothing once none is running.
    #[test]
    fn next_deadline_is_the_earliest_timer() {
        let (mut client, mut server) = established(40600);
        assert_eq!(client.next_deadline(), None);
        let (_, data) = client.write(&[7; 100]);
        let rto = client.rto_deadline.expect("RTO armed");
        assert_eq!(client.next_deadline(), Some(rto));
        client.keepalive_deadline = Some(rto + Duration::from_secs(1));
        assert_eq!(client.next_deadline(), Some(rto));
        client.reo_deadline = Some(rto - Duration::from_millis(1));
        assert_eq!(client.next_deadline(), client.reo_deadline);
        client.reo_deadline = None;
        let acks = deliver(&mut server, &data);
        deliver(&mut client, &acks);
        assert_eq!(client.next_deadline(), client.keepalive_deadline);
        client.keepalive_deadline = None;
        assert_eq!(client.next_deadline(), None);
        // A closed connection's leftovers are not due: tick() ignores them.
        client.rto_deadline = Some(test_now());
        client.closed = true;
        assert_eq!(client.next_deadline(), None);
    }

    /// With timestamps, an ACK advancing SND.UNA is an RTT sample even
    /// when no segment is being timed (RFC 7323 §4.2); without, only the
    /// timed segment's ACK is (RFC 6298).
    #[test]
    fn timestamps_give_a_sample_per_ack() {
        for ts in [true, false] {
            let (mut client, mut server) = if ts {
                ts_pair(40610)
            } else {
                established(40611)
            };
            let (_, data) = client.write(&[1; 100]);
            client.rto = RtoState::new(test_now());
            let acks = deliver(&mut server, &data);
            deliver(&mut client, &acks);
            assert_eq!(client.rto.rto() < DEFAULT_RTO, ts, "timestamps {ts}");
        }
    }

    /// The echo's round trip counts what has passed of the current
    /// millisecond, so it is never shorter than the path, nor zero.
    #[test]
    fn timestamp_echo_rtt_rounds_up() {
        let (client, _) = ts_pair(40612);
        let seg = |ecr| Segment {
            options: vec![timestamp_option(1, ecr)],
            ..Default::default()
        };
        let now = client.ts_now();
        let rtt = client.ts_echo_rtt(&seg(now.wrapping_sub(30))).unwrap();
        assert!(rtt >= Duration::from_millis(30) && rtt < Duration::from_millis(32));
        assert_eq!(client.ts_echo_rtt(&seg(0)), None);
        // From the future, or older than the connection could be.
        assert_eq!(client.ts_echo_rtt(&seg(now.wrapping_add(5))), None);
    }

    // --- Delayed ACK --------------------------------------------------------

    /// A pair past the quick-ACK start of the connection, with `n`
    /// full-sized segments from the client ready to deliver.
    fn delack_pair(port: u16, n: usize) -> (Conn, Conn, Vec<Vec<u8>>) {
        let mut client = Conn::new(big(port, 80));
        let mut server = Conn::new(big(80, port));
        drive_handshake(&mut client, &mut server);
        // Warm up: the first data is quick-ACKed, and sets rcv_mss.
        let (_, first) = client.write(&[0; 1000]);
        deliver(&mut client, &deliver(&mut server, &first));
        read_all(&mut server);
        server.quick_acks = 0;
        let (_, segs) = client.write(&vec![1; 1000 * n]);
        assert_eq!(segs.len(), n);
        (client, server, segs)
    }

    fn acks_in(pkts: &[Vec<u8>]) -> Vec<u32> {
        pkts.iter().map(|p| parse(p).ack).collect()
    }

    /// At least every second full-sized segment is ACKed; the odd one out
    /// waits for the delayed-ACK timer, no longer than DELAYED_ACK.
    #[test]
    fn delayed_ack_every_second_full_segment() {
        let (_client, mut server, segs) = delack_pair(40620, 5);
        let mut acks = Vec::new();
        for (i, s) in segs.iter().enumerate() {
            let out = deliver(&mut server, std::slice::from_ref(s));
            assert_eq!(out.len(), i % 2, "segment {i}");
            acks.extend(out);
        }
        let end = |s: &Vec<u8>| {
            let s = parse(s);
            s.seq.wrapping_add(s.payload.len() as u32)
        };
        assert_eq!(acks_in(&acks), [end(&segs[1]), end(&segs[3])]);
        // The fifth is owed an ACK, on a timer.
        let due = server.delack_deadline.expect("delayed ACK pending");
        assert!(due <= test_now() + DELAYED_ACK);
        assert_eq!(server.next_deadline(), Some(due));
        assert!(server.tick().is_empty(), "not yet due");
        let late = delack_expired(&mut server);
        assert_eq!(acks_in(&late), [end(&segs[4])]);
        assert_eq!(server.delack_deadline, None);
    }

    #[test]
    fn linux_ack2_two_full_frames_and_tail() {
        let (_client,mut server,segs)=delack_pair(40730,5);
        server.cfg.middle_ack2_linux=true;
        for (i,seg) in segs.iter().enumerate(){
            // Isolate the two-frame predicate with a selected window
            // large enough to satisfy the Linux window condition.
            server.ack_last_wnd=0;
            let out=deliver(&mut server,std::slice::from_ref(seg));
            assert_eq!(out.len(),i%2,"segment {i}");
        }
        assert!(server.delack_deadline.is_some());
        assert_eq!(delack_expired(&mut server).len(),1);
    }

    #[test]
    fn linux_ack2_quick_consumed_on_actual_ack_and_earliest_timer() {
        let (_client,mut server,_)=delack_pair(40731,3);
        server.cfg.middle_ack2_linux=true;
        server.quick_acks=2;
        server.queue_ack();
        assert_eq!(server.quick_acks,1);
        server.take_outgoing();
        server.quick_acks=0;
        server.delack_deadline=Some(server.now+Duration::from_millis(1));
        server.ack_data(false);
        assert_eq!(server.take_outgoing().len(),1);
        assert!(server.delack_deadline.is_none());
    }

    #[test]
    fn middle_four_eight_full_segments_keep_tail_and_gap_ack() {
        for (port,ratio) in [(40710,4usize),(40711,8usize)]{
            let (_client,mut server,segs)=delack_pair(port,ratio+1);
            server.cfg.middle_ack_ratio=ratio as u32;
            for i in 0..ratio{
                let out=deliver(&mut server,&segs[i..i+1]);
                assert_eq!(out.len(),usize::from(i==ratio-1));
                if i==ratio-1{
                    let p=parse(&segs[i]);assert_eq!(parse(&out[0]).ack,p.seq.wrapping_add(p.payload.len() as u32));
                }
            }
            assert!(deliver(&mut server,&segs[ratio..]).is_empty());
            assert!(server.delack_deadline.unwrap()<=test_now()+DELAYED_ACK);
            assert_eq!(delack_expired(&mut server).len(),1);
            let (_client,mut server,segs)=delack_pair(port+2,3);
            server.cfg.middle_ack_ratio=ratio as u32;
            let gap=deliver(&mut server,&segs[1..2]);
            assert_eq!(gap.len(),1);
            assert_eq!(parse(&gap[0]).ack,parse(&segs[0]).seq);
            let fill=deliver(&mut server,&segs[..1]);
            assert_eq!(fill.len(),1);
            assert_eq!(parse(&fill[0]).ack,parse(&segs[2]).seq);
        }
    }

    #[test]
    fn middle_three_full_segments_keeps_timer_and_gap_ack() {
        let (_client, mut server, segs) = delack_pair(40690, 5);
        server.cfg.middle_ack_three = true;
        assert!(deliver(&mut server, &segs[..1]).is_empty());
        let due = server.delack_deadline.unwrap();
        assert!(deliver(&mut server, &segs[1..2]).is_empty());
        assert_eq!(server.delack_deadline, Some(due));
        let third = deliver(&mut server, &segs[2..3]);
        assert_eq!(third.len(), 1);
        assert_eq!(parse(&third[0]).ack, parse(&segs[3]).seq);
        assert!(deliver(&mut server, &segs[3..]).is_empty());
        assert_eq!(delack_expired(&mut server).len(), 1);
        let (_client, mut server, segs) = delack_pair(40691, 3);
        server.cfg.middle_ack_three = true;
        let gap = deliver(&mut server, &segs[1..2]);
        assert_eq!(gap.len(), 1);
        assert_eq!(parse(&gap[0]).ack, parse(&segs[0]).seq);
        let fill = deliver(&mut server, &segs[..1]);
        assert_eq!(fill.len(), 1);
        assert_eq!(parse(&fill[0]).ack, parse(&segs[2]).seq);
    }

    /// Out of order: ACKed at once, and so is the segment filling the hole
    /// (RFC 5681 §4.2).
    #[test]
    fn out_of_order_and_hole_filling_segments_are_acked_at_once() {
        let (_client, mut server, segs) = delack_pair(40621, 3);
        let dup = deliver(&mut server, &segs[1..2]);
        assert_eq!(dup.len(), 1, "out of order");
        assert_eq!(acks_in(&dup), [parse(&segs[0]).seq]);
        let filled = deliver(&mut server, &segs[0..1]);
        assert_eq!(filled.len(), 1, "hole filled");
        assert_eq!(acks_in(&filled), [parse(&segs[2]).seq]);
        // A duplicate is answered at once too.
        assert_eq!(deliver(&mut server, &segs[0..1]).len(), 1, "duplicate");
    }

    #[test]
    fn h3175_two_ms_sack_ceiling_preserves_gap_and_hole_feedback(){
        let (_client,mut server,segs)=delack_pair(40715,8);
        server.cfg.middle_sack_compress=true;
        server.cfg.middle_sack_linux=true;
        server.rcv_space.measure_ts(Duration::from_millis(400));
        server.sack_delay_cap=Duration::from_millis(2);
        assert_eq!(server.sack_ack_delay(),Duration::from_millis(2));
        for i in 1..4{assert_eq!(deliver(&mut server,&segs[i..i+1]).len(),1);}
        assert!(deliver(&mut server,&segs[4..5]).is_empty());
        let due=server.delack_deadline.unwrap();
        assert_eq!(due,server.now+Duration::from_millis(2));
        assert!(deliver(&mut server,&segs[5..6]).is_empty());
        assert_eq!(server.delack_deadline,Some(due));
        let ack=delack_expired(&mut server);
        assert_eq!(ack.len(),1);
        assert_eq!(get_sack_blocks(&parse(&ack[0]).options)[0].right,parse(&segs[6]).seq);
        assert!(deliver(&mut server,&segs[6..7]).is_empty());
        let fill=deliver(&mut server,&segs[0..1]);
        assert_eq!(fill.len(),1);assert_eq!(parse(&fill[0]).ack,parse(&segs[7]).seq);
        assert_eq!(server.delack_deadline,None);
        assert_eq!(deliver(&mut server,&segs[0..1]).len(),1);
    }

    #[test]
    fn middle_sack_compression_keeps_three_gap_acks_and_flushes_latest_range() {
        let (_client, mut server, segs) = delack_pair(40692, 8);
        server.cfg.middle_sack_compress = true;
        // Fix a measurable receive RTT for the synthetic test clock.
        server.rcv_space.measure_ts(Duration::from_millis(400));
        for i in 1..4 {
            let ack = deliver(&mut server, &segs[i..i+1]);
            assert_eq!(ack.len(), 1);
            assert_eq!(parse(&ack[0]).ack, parse(&segs[0]).seq);
        }
        assert!(deliver(&mut server, &segs[4..5]).is_empty());
        let due = server.delack_deadline.unwrap();
        assert!(due <= test_now() + Duration::from_millis(1));
        assert!(deliver(&mut server, &segs[5..6]).is_empty());
        assert_eq!(server.delack_deadline, Some(due));
        let ack = delack_expired(&mut server);
        assert_eq!(ack.len(), 1);
        let blocks = get_sack_blocks(&parse(&ack[0]).options);
        assert_eq!(blocks[0].left, parse(&segs[1]).seq);
        assert_eq!(blocks[0].right, parse(&segs[6]).seq);
        assert!(deliver(&mut server, &segs[6..7]).is_empty());
        let fill = deliver(&mut server, &segs[0..1]);
        assert_eq!(fill.len(), 1);
        assert_eq!(parse(&fill[0]).ack, parse(&segs[7]).seq);
        assert_eq!(server.delack_deadline, None);
        assert_eq!(server.sack_ack_pending, 0);
        assert_eq!(deliver(&mut server, &segs[0..1]).len(), 1);
    }

    #[test]
    fn linux_sack_flushes_before_third_new_block(){
        let (_client,mut server,segs)=delack_pair(40710,8);
        server.cfg.middle_sack_compress=true;
        server.cfg.middle_sack_linux=true;
        server.rcv_space.measure_ts(Duration::from_millis(400));
        for i in 1..4 { assert_eq!(deliver(&mut server,&segs[i..i+1]).len(),1); }
        assert!(deliver(&mut server,&segs[5..6]).is_empty());
        assert_eq!(server.sack_ack_pending,1);
        let flush=deliver(&mut server,&segs[7..8]);
        assert_eq!(flush.len(),1);
        let blocks=get_sack_blocks(&parse(&flush[0]).options);
        assert_eq!(blocks[0].left,parse(&segs[5]).seq);
        assert_eq!(blocks[1].left,parse(&segs[1]).seq);
        assert!(!blocks.iter().any(|b|b.left==parse(&segs[7]).seq));
        assert_eq!(server.sack_ack_pending,1);
        let next=delack_expired(&mut server);
        assert_eq!(next.len(),1);
        assert_eq!(get_sack_blocks(&parse(&next[0]).options)[0].left,parse(&segs[7]).seq);
    }

    #[test]
    fn linux_sack_flushes_before_old_block_promotion(){
        let (_client,mut server,segs)=delack_pair(40711,8);
        server.cfg.middle_sack_compress=true;
        server.cfg.middle_sack_linux=true;
        server.rcv_space.measure_ts(Duration::from_millis(400));
        for i in [1,4,6] { assert_eq!(deliver(&mut server,&segs[i..i+1]).len(),1); }
        assert!(deliver(&mut server,&segs[7..8]).is_empty());
        let flush=deliver(&mut server,&segs[2..3]);
        assert_eq!(flush.len(),1);
        let blocks=get_sack_blocks(&parse(&flush[0]).options);
        assert_eq!(blocks[0].left,parse(&segs[6]).seq);
        assert_eq!(blocks[1].left,parse(&segs[4]).seq);
        assert_eq!(blocks[2].left,parse(&segs[1]).seq);
        assert_eq!(blocks[2].right,parse(&segs[3]).seq);
        let next=delack_expired(&mut server);
        assert_eq!(get_sack_blocks(&parse(&next[0]).options)[0].left,parse(&segs[1]).seq);
    }

    #[test]
    fn linux_sack_no_reregister_preserves_odd_even_tail_coverage(){
        for n in [63usize,64,65] {
            let (_client,mut server,segs)=delack_pair(40720+n as u16,8);
            server.cfg.middle_sack_compress=true;
            server.cfg.middle_sack_linux=true;
            server.cfg.middle_sack_no_reregister=true;
            server.rcv_space.measure_ts(Duration::from_millis(400));
            let mut pkt=parse(&segs[0]);
            let base=pkt.seq;
            pkt.payload=vec![1;16];
            let mut acks=Vec::new();
            for i in 0..n {
                pkt.seq=base.wrapping_add(32*(i as u32+1));
                acks.extend(server.handle_segment(&pkt));
                if server.sack_tail_due && server.sack_ack_pending==0 {
                    assert!(server.delack_deadline.is_some());
                }
            }
            acks.extend(delack_expired(&mut server));
            assert_eq!(server.sack_ack_pending,0);
            assert!(!server.sack_tail_due);
            assert!(acks.len()<=n/2+4,"n={n} ACKs={}",acks.len());
            let blocks:Vec<_>=acks.iter().flat_map(|p|get_sack_blocks(&parse(p).options)).collect();
            for i in 0..n {
                let left=base.wrapping_add(32*(i as u32+1));
                assert!(blocks.iter().any(|b|seq_before_eq(b.left,left)&&seq_after_eq(b.right,left.wrapping_add(16))),"n={n} missing {i}");
            }
        }
    }

    #[test]
    fn linux_sack_no_reregister_uses_existing_tail_timer(){
        for timestamps in [true,false] {
            let (_client,mut server,segs)=delack_pair(40713+u16::from(timestamps),8);
            server.cfg.middle_sack_compress=true;
            server.cfg.middle_sack_linux=true;
            server.cfg.middle_sack_no_reregister=true;
            server.rcv_space.measure_ts(Duration::from_millis(400));
            // Test both negotiated option capacities on the ACK side.
            server.ts_ok=timestamps;
            let slots=if timestamps {3usize} else {4usize};
            let mut pkt=parse(&segs[0]);
            let base=pkt.seq;
            pkt.payload=vec![1;16];
            let mut acks=Vec::new();
            let mut due=None;
            for i in 0..3+slots+1 {
                pkt.seq=base.wrapping_add(32*(i as u32+1));
                let out=server.handle_segment(&pkt);
                if i<3 { assert_eq!(out.len(),1); }
                else if i<3+slots {
                    assert!(out.is_empty(),"premature flush i={i} slots={slots}");
                    if due.is_none(){due=server.delack_deadline;}
                    assert_eq!(server.delack_deadline,due);
                } else {
                    assert_eq!(out.len(),1);
                    let blocks=get_sack_blocks(&parse(&out[0]).options);
                    assert_eq!(blocks.len(),slots);
                    for j in 3..3+slots {
                        let left=base.wrapping_add(32*(j as u32+1));
                        assert!(blocks.iter().any(|b|b.left==left&&b.right==left.wrapping_add(16)));
                    }
                    assert_eq!(server.sack_ack_pending,0);
                    assert!(server.sack_tail_due);
                }
                acks.extend(out);
            }
            assert!(server.delack_deadline.unwrap()<=test_now()+Duration::from_millis(1));
            let next=delack_expired(&mut server);
            assert_eq!(next.len(),1);
            assert_eq!(get_sack_blocks(&parse(&next[0]).options)[0].left,pkt.seq);
            assert!(!server.sack_tail_due);
            assert!(server.delack_deadline.is_none());
        }
    }

    #[test]
    fn native_pure_ack_turn_advances_ack_before_existing_send_grant(){
        let mut sender=Conn::new(big(40694,80));
        let mut receiver=Conn::new(big(80,40694));
        drive_handshake(&mut sender,&mut receiver);
        sender.cfg.native_owner_turn=true;
        sender.begin_native_turn();
        let (n,packets)=sender.write(&[7;20000]);
        assert_eq!(n,20000);
        assert!(!packets.is_empty());
        for wire in &packets{
            let p=parse(wire);
            if !p.payload.is_empty(){sender.native_admit(p.seq,p.payload.len() as u32,test_now());}
        }
        assert!(sender.send_buf.as_ref().unwrap().pending()>0);
        let ack=deliver(&mut receiver,&packets[..1]);
        assert!(!ack.is_empty());
        let before=sender.stats.bytes_acked;
        for wire in &ack{
            let p=parse(wire);
            sender.begin_native_ack_turn(&p);
            assert!(sender.handle_segment(&p).iter().all(|x|parse(x).payload.is_empty()));
        }
        assert!(sender.stats.bytes_acked>before);
        assert!(sender.native_resume.is_some());
        sender.begin_native_turn();
        assert!(sender.tick().iter().any(|x|!parse(x).payload.is_empty()));
    }

    #[test]
    fn native_half_closed_sender_ack_turn_defers_and_resumes_existing_grant(){
        let mut sender=Conn::new(big(40695,80));
        let mut receiver=Conn::new(big(80,40695));
        drive_handshake(&mut sender,&mut receiver);
        let fin=receiver.close();
        let ack=deliver(&mut sender,&fin);
        let _=deliver(&mut receiver,&ack);
        assert_eq!(sender.state(),State::CloseWait);
        assert_eq!(receiver.state(),State::FinWait2);
        sender.cfg.native_owner_turn=true;
        sender.begin_native_turn();
        let (n,packets)=sender.write(&[7;20000]);
        assert_eq!(n,20000);
        assert!(!packets.is_empty());
        for wire in &packets{
            let p=parse(wire);
            if !p.payload.is_empty(){sender.native_admit(p.seq,p.payload.len() as u32,test_now());}
        }
        assert!(sender.send_buf.as_ref().unwrap().pending()>0);
        let mut ack=deliver(&mut receiver,&packets[..1]);
        if ack.is_empty(){ack=delack_expired(&mut receiver);}
        assert!(!ack.is_empty());
        let before=sender.stats.bytes_acked;
        for wire in &ack{
            let p=parse(wire);
            sender.begin_native_ack_turn(&p);
            assert!(sender.handle_segment(&p).iter().all(|x|parse(x).payload.is_empty()));
        }
        assert!(sender.native_ack_grant_deferred>0);
        assert!(sender.stats.bytes_acked>before);
        assert!(sender.native_resume.is_some());
        sender.begin_native_turn();
        assert!(sender.tick().iter().any(|x|!parse(x).payload.is_empty()));
    }

    #[test]
    fn relay_pending_admission_tracks_unsent_not_outstanding_bytes(){
        let mut sender=Conn::new(big(40697,80));
        let mut receiver=Conn::new(big(80,40697));
        drive_handshake(&mut sender,&mut receiver);
        sender.cfg.relay_pending_limit=Some(4096);
        sender.snd_wnd=0;
        assert_eq!(sender.relay_send_available(),4096);
        let (n,_)=sender.write(&[7;4096]);
        assert_eq!(n,4096);
        assert_eq!(sender.relay_send_available(),0);
        assert!(sender.send_available()>0);
        assert_eq!(sender.send_buf.as_ref().unwrap().pending(),4096);
        sender.snd_wnd=65535;
        sender.flush_send_queue();
        // Four whole MSS segments leave a 96-byte Nagle-held tail.
        // The adjacent producer must recover exactly the newly consumed
        // pending capacity, even while those bytes are outstanding.
        assert_eq!(sender.send_buf.as_ref().unwrap().pending(),96);
        assert_eq!(sender.send_buf.as_ref().unwrap().unacked(),4000);
        assert_eq!(sender.relay_send_available(),4000);
        let packets=sender.take_outgoing();
        let mut acks=deliver(&mut receiver,&packets);
        acks.extend(delack_expired(&mut receiver));
        assert_eq!(receiver.readable(),4000);
        let tail=deliver(&mut sender,&acks);
        assert_eq!(sender.send_buf.as_ref().unwrap().pending(),0);
        assert_eq!(sender.send_buf.as_ref().unwrap().unacked(),96);
        assert_eq!(sender.relay_send_available(),4096);
        assert_eq!(tail.iter().map(|p|parse(p).payload.len()).sum::<usize>(),96);
        let _=deliver(&mut receiver,&tail);
        assert_eq!(read_all(&mut receiver),vec![7;4096]);
        sender.cfg.relay_pending_limit=None;
        assert_eq!(sender.relay_send_available(),sender.send_available());
    }

    #[test]
    fn native_pacing_ceiling_uses_existing_credit_and_deadline(){
        let mut cfg=big(40696,80);
        cfg.congestion=CongestionKind::Bbr1;
        cfg.pacing=true;
        cfg.native_bounded_pacing=true;
        let mut conn=Conn::new(cfg);
        let original=conn.pace_rate().unwrap();
        assert!(original>2);
        let ceiling=original/2;
        conn.cfg.native_pace_ceiling=Some(ceiling);
        assert_eq!(conn.pace_rate(),Some(ceiling));
        conn.pace_credit=1_000_000_000.0;
        assert!(conn.pace_ready());
        assert!(conn.pace_credit<=2.0*conn.pace_quantum(ceiling));
        conn.pace_credit=0.0;
        conn.pace_wait();
        assert!(conn.pace_deadline.unwrap()>conn.now);
        conn.cfg.native_pace_ceiling=None;
        assert_eq!(conn.pace_rate(),Some(original));
    }

    #[test]
    fn native_feedback_service_epoch_preserves_existing_credit_and_rate() {
        let mut cfg=big(40691,80);
        cfg.congestion=CongestionKind::Bbr1;
        let mut c=Conn::new(cfg);
        let mut r=Conn::new(big(80,40691));
        drive_handshake(&mut c,&mut r);
        c.cfg.native_owner_turn=true;
        c.cfg.native_feedback_mode=2;
        c.begin_native_turn();
        let (_, packets)=c.write(&[7;500]);
        let p=parse(&packets[0]);
        assert_eq!(c.score.native_pending(),500);
        let credit=c.pace_credit;
        let rate=c.pace_rate();
        let old_stamp=c.pace_stamp;
        advance(Duration::from_millis(2));
        let now=test_now();
        assert!(now>old_stamp);
        assert!(c.native_admit(p.seq,p.payload.len() as u32,now));
        assert_eq!(c.pace_stamp,now);
        assert_eq!(c.pace_credit,credit);
        assert_eq!(c.pace_rate(),rate);
    }

    #[test]
    fn native_edt_admission_keeps_real_clock_and_pacing_credit() {
        let mut cfg=big(40692,80);
        cfg.congestion=CongestionKind::Bbr1;
        let mut c=Conn::new(cfg);
        let mut peer=Conn::new(big(80,40692));
        drive_handshake(&mut c,&mut peer);
        c.cfg.native_owner_turn=true;
        c.cfg.native_feedback_mode=2;
        c.begin_native_turn();
        let (_,packets)=c.write(&[7;500]);
        let p=parse(&packets[0]);
        let now=test_now();
        let edt=now+Duration::from_micros(700);
        let credit=c.pace_credit;
        assert!(c.native_edt_rate(p.seq,p.payload.len() as u32).is_some());
        assert!(c.native_admit_at(p.seq,p.payload.len() as u32,now,Some(edt)));
        assert_eq!(c.now,now);
        assert_eq!(c.score.head_send_at(),Some(edt));
        assert_eq!(c.pace_stamp,now);
        assert_eq!(c.pace_credit,credit);
        assert_eq!(c.rto_deadline,Some(edt+c.rto.rto()));
        assert!(!c.pace_ready());
        c.pace_wait();
        assert_eq!(c.pace_deadline,Some(edt));
        assert!(c.native_edt_rate(p.seq,p.payload.len() as u32).is_none());
    }

    #[test]
    fn native_pacing_does_not_turn_late_timer_into_large_burst() {
        let mut cfg = big(40693, 80);
        cfg.congestion = CongestionKind::Bbr1;
        cfg.pacing = true;
        cfg.native_bounded_pacing = true;
        let mut conn = Conn::new(cfg);
        assert!(conn.pace_rate().is_some());
        let mss = f64::from(conn.mss);
        assert_eq!(conn.pace_quantum(1_000_000_000), 32.0*mss);
        conn.pace_late=Duration::from_millis(400);
        conn.pace_credit=1_000_000_000.0;
        assert!(conn.pace_ready());
        assert!(conn.pace_credit<=64.0*mss);
        conn.cfg.native_pace_quantum_mss=8;
        assert_eq!(conn.pace_quantum(1_000_000_000),8.0*mss);
        conn.pace_credit=1_000_000_000.0;
        assert!(conn.pace_ready());
        assert!(conn.pace_credit<=16.0*mss);
        conn.cfg.native_bounded_pacing = false;
        assert!(conn.pace_quantum(1_000_000_000)>32.0*mss);
    }

    /// The first segments of a connection are each ACKed at once, so
    /// slow start from the initial window is not held up by the timer.
    #[test]
    fn quick_acks_at_the_start() {
        freeze();
        advance(Duration::from_secs(2));
        let mut client = Conn::new(big(40622, 80));
        let mut server = Conn::new(big(80, 40622));
        drive_handshake(&mut client, &mut server);
        let (_, segs) = client.write(&[1; 10_000]);
        assert_eq!(segs.len(), 10);
        let acks = deliver(&mut server, &segs);
        assert_eq!(acks.len(), 10);
        deliver(&mut client, &acks);
        // An idle spell longer than the RTO brings them back.
        server.quick_acks = 0;
        server.last_data_recv = Some(test_now() - Duration::from_secs(2));
        let (_, segs) = client.write(&[2; 1000]);
        assert_eq!(deliver(&mut server, &segs).len(), 1);
    }

    /// Our own data carries the ACK: nothing is left pending, and no bare
    /// ACK follows.
    #[test]
    fn data_sent_carries_the_delayed_ack() {
        let (_client, mut server, segs) = delack_pair(40623, 1);
        assert!(deliver(&mut server, &segs).is_empty());
        assert!(server.delack_deadline.is_some());
        let (_, reply) = server.write(b"answer");
        assert_eq!(reply.len(), 1);
        assert_eq!(parse(&reply[0]).ack, parse(&segs[0]).seq.wrapping_add(1000));
        assert_eq!(server.delack_deadline, None);
        assert!(delack_expired(&mut server).is_empty());
        // Answered within the delay: a request/response exchange, whose
        // ACKs ride on the answers.
        assert!(server.pingpong);
    }

    /// A short segment's delayed ACK goes out once the application has
    /// read everything: the sender's Nagle may be holding its next write
    /// back for it.
    #[test]
    fn reading_everything_acks_a_short_segment() {
        let (mut client, mut server, _) = delack_pair(40624, 0);
        let (_, segs) = client.write(&[3; 100]);
        assert!(deliver(&mut server, &segs).is_empty());
        let (_, held) = client.write(&[4; 100]);
        assert!(held.is_empty(), "Nagle holds the second write");
        let mut buf = [0; 50];
        assert_eq!(server.read(&mut buf), 50);
        assert!(server.take_outgoing().is_empty(), "not all read yet");
        assert_eq!(server.read(&mut buf), 50);
        let ack = server.take_outgoing();
        assert_eq!(ack.len(), 1);
        assert_eq!(deliver(&mut client, &ack).len(), 1, "Nagle let go");
    }

    /// The last segment the window has room for is ACKed at once: the
    /// sender can send nothing more until it hears how the window stands.
    #[test]
    fn filling_the_window_is_acked_at_once() {
        let small = |l, r| big(l, r).recv_buf_size(3000);
        let mut client = Conn::new(small(40625, 80));
        let mut server = Conn::new(small(80, 40625));
        drive_handshake(&mut client, &mut server);
        server.quick_acks = 0;
        server.last_data_recv = Some(test_now());
        let (_, segs) = client.write(&[5; 3000]);
        let acks = deliver(&mut server, &segs);
        assert_eq!(parse(acks.last().unwrap()).window, 0);
        assert_eq!(server.delack_deadline, None);
    }

    /// Timestamps are offered by default, and used when the peer offers
    /// them too; one that does not gets none.
    #[test]
    fn timestamps_are_on_by_default() {
        assert!(ConnConfig::default().enable_timestamps);
        let conf = |l, r| ConnConfig::default().local_port(l).remote_port(r);
        let mut client = Conn::new(conf(40630, 80));
        let mut server = Conn::new(conf(80, 40630));
        drive_handshake(&mut client, &mut server);
        assert!(client.ts_ok && server.ts_ok);
        let (_, data) = client.write(b"x");
        assert!(get_timestamp(&parse(&data[0]).options).is_some());

        let mut client = Conn::new(conf(40631, 80));
        let mut server = Conn::new(conf(80, 40631).enable_timestamps(false));
        drive_handshake(&mut client, &mut server);
        assert!(!client.ts_ok && !server.ts_ok);
        let (_, data) = client.write(b"x");
        assert!(parse(&data[0]).options.is_empty());
    }

    /// HyStart++ sees the queue build against a peer without timestamps
    /// too: the RTO then times one segment per round trip, but each ACK
    /// still carries the round trip of the newest segment it delivered.
    #[test]
    fn hystart_runs_against_a_peer_without_timestamps() {
        let conf = |l, r| {
            let mut c = big(l, r).enable_timestamps(false).autotune(false);
            c.send_buf_size = 16 << 20;
            c.recv_buf_size = 16 << 20;
            c
        };
        let (mut client, mut server) = rtt_pair(conf, 40632, Duration::from_millis(50));
        assert!(!client.ts_ok);
        let mut out = Vec::new();
        for r in 0..8 {
            // The queue starts to fill in the sixth round.
            let rtt = Duration::from_millis(if r < 5 { 50 } else { 80 });
            let (_, segs) = client.write(&vec![0; 1 << 20]);
            out.extend(segs);
            advance(rtt / 2);
            let mut acks = deliver(&mut server, &out);
            read_all(&mut server);
            acks.extend(server.take_outgoing());
            acks.extend(delack_expired(&mut server));
            advance(rtt / 2);
            out = deliver(&mut client, &acks);
        }
        assert_eq!(
            client.cc.hystart(),
            Some((info::HyStartPhase::Conservative, 1)),
            "HyStart++ missed the rise"
        );
        assert_eq!(client.cc.ssthresh(), u32::MAX);
    }

    /// A later connection between the same two hosts sends TSvals past an
    /// earlier one's, whatever the ports, so its SYN passes RFC 6191's test
    /// against the old one in TIME-WAIT.
    #[test]
    fn tsvals_run_on_across_connections() {
        let addr = |port| SocketAddr::from(([10, 0, 0, 1], port));
        let conf = |port| {
            ConnConfig::default()
                .local_addr(addr(port))
                .remote_addr(SocketAddr::from(([10, 0, 0, 2], 80)))
        };
        let old = Conn::new(conf(1000));
        std::thread::sleep(Duration::from_millis(2));
        for port in 1000..1016 {
            let new = Conn::new(conf(port));
            let ahead = new.ts_now().wrapping_sub(old.ts_now());
            assert!(
                ahead < 1 << 31,
                "port {port}: behind by {}",
                ahead.wrapping_neg()
            );
        }
    }

    // --- Pacing ---------------------------------------------------------------

    fn paced(local: u16, remote: u16) -> ConnConfig {
        big(local, remote).pacing(true)
    }

    /// Paced, a write the window would let out at once goes out a quantum
    /// at a time: first the burst allowance, then a quantum per timer.
    #[test]
    fn pacing_spaces_out_what_the_window_allows() {
        let rtt = Duration::from_millis(100);
        let (mut client, _server) = rtt_pair(paced, 40700, rtt);
        client.cc.set_cwnd(400 * 1000);
        let rate = client
            .pace_rate()
            .expect("pacing once a round trip is known");
        // 400 kB over 100 ms, twice over in slow start (cwnd under half of
        // ssthresh), 1.2 times after.
        assert!((7_700_000..=8_100_000).contains(&rate), "{rate}");
        client.cc.on_loss(800 * 1000);
        let rate = client.pace_rate().unwrap();
        assert!((4_600_000..=4_900_000).contains(&rate), "{rate}");
        let quantum = client.pace_quantum(rate);
        assert_eq!(quantum as u64, rate / 1000, "a millisecond's worth");

        // Idle long enough to have banked the whole allowance, two quanta,
        // but not for the window to decay.
        advance(Duration::from_millis(20));
        let (_, burst) = client.write(&vec![1; 60_000]);
        let sent: usize = burst.iter().map(|p| parse(p).payload.len()).sum();
        assert!(
            sent as f64 <= 2.0 * quantum + 1000.0 && sent as f64 >= 2.0 * quantum - 1000.0,
            "burst of {sent} for a quantum of {quantum}"
        );
        let due = client
            .pace_deadline
            .expect("the rest waits for the pacing timer");
        assert_eq!(client.next_deadline(), Some(due), "the earliest timer");
        assert!(client.tick().is_empty(), "not before it is due");

        // From here on a quantum per timer, spaced by a quantum's time.
        let mut last = test_now();
        for _ in 0..5 {
            let due = client.pace_deadline.expect("still pacing");
            let wait = due.saturating_duration_since(last);
            assert!(
                wait >= Duration::from_micros(900) && wait <= Duration::from_micros(1100),
                "{wait:?}"
            );
            advance(due.saturating_duration_since(test_now()));
            last = test_now();
            let out = client.tick();
            let sent: usize = out.iter().map(|p| parse(p).payload.len()).sum();
            assert!(
                (sent as f64 - quantum).abs() <= 1000.0,
                "{sent} sent for a quantum of {quantum}"
            );
        }
    }

    /// At a low rate the quantum is two segments, not a millisecond's
    /// worth of a fraction of one.
    #[test]
    fn pacing_quantum_is_at_least_two_segments() {
        let rtt = Duration::from_millis(400);
        let (mut client, _server) = rtt_pair(paced, 40701, rtt);
        let rate = client.pace_rate().unwrap();
        assert!(rate < 1_000_000);
        assert_eq!(client.pace_quantum(rate), 2000.0);
        advance(Duration::from_secs(1));
        let (_, burst) = client.write(&vec![1; 20_000]);
        assert_eq!(burst.len(), 4, "two quanta of two segments");
        let due = client.pace_deadline.unwrap();
        advance(due.saturating_duration_since(test_now()));
        // A quantum, and a segment more if the real clock moved meanwhile:
        // one that finds credit left goes, overdrawing it.
        let n = client.tick().len();
        assert!((2..=3).contains(&n), "then a quantum: {n}");
    }

    /// Before any round trip is known there is nothing to pace by; off,
    /// nothing is paced; and a paced sender keeps its slow start whole: a
    /// full window goes out over the round trip, not a burst.
    #[test]
    fn pacing_waits_for_a_round_trip_and_can_be_off() {
        let mut c = Conn::new(paced(40702, 80));
        assert_eq!(c.pace_rate(), None);
        let rtt = Duration::from_millis(50);
        let (mut client, _server) = rtt_pair(big, 40703, rtt);
        assert!(!client.cfg.pacing);
        assert_eq!(client.pace_rate(), None);
        let (_, all) = client.write(&vec![1; 10_000]);
        assert_eq!(all.len(), 10, "the whole initial window at once");
        assert_eq!(client.pace_deadline, None);
        c.abort();
    }

    /// A round trip far under the timestamp clock's millisecond: pacing
    /// goes by the send-to-ACK time, not by an SRTT of echoes rounded up
    /// to the millisecond, which would pace at a fraction of the path.
    #[test]
    fn pacing_goes_by_a_precise_round_trip() {
        let conf = |l, r| paced(l, r).enable_timestamps(true);
        let rtt = Duration::from_micros(200);
        let (mut client, mut server) = rtt_pair(conf, 40720, rtt);
        for _ in 0..20 {
            let (_, data) = client.write(&[1; 3000]);
            advance(rtt / 2);
            let acks = deliver(&mut server, &data);
            read_all(&mut server);
            let mut acks = acks;
            acks.extend(delack_expired(&mut server));
            advance(rtt / 2);
            deliver(&mut client, &acks);
        }
        let precise = client.pace_srtt.unwrap();
        assert!(precise < Duration::from_millis(1), "{precise:?}");
        // Whatever the RTO's SRTT has made of it.
        for _ in 0..50 {
            client.rto.sample_of(Duration::from_millis(5), 1);
        }
        let rate = client.pace_rate().unwrap() as f64;
        let want = f64::from(client.cc.cwnd()) / precise.as_secs_f64();
        assert!(rate >= 1.2 * want * 0.99, "{rate} for {want}");
    }

    /// The pacing timer serviced late: what it held back that long goes
    /// at once, rather than the rate losing what the timer lost.
    #[test]
    fn a_late_pacing_timer_is_made_up_for() {
        let rtt = Duration::from_millis(100);
        let (mut client, _server) = rtt_pair(paced, 40721, rtt);
        client.cc.set_cwnd(400 * 1000);
        client.cc.on_loss(800 * 1000);
        advance(Duration::from_millis(20));
        client.write(&vec![1; 60_000]);
        let rate = client.pace_rate().unwrap() as f64;
        let quantum = client.pace_quantum(rate as u64);
        let due = client.pace_deadline.unwrap();
        // Five milliseconds late.
        advance(due.saturating_duration_since(test_now()) + Duration::from_millis(5));
        let sent: usize = client.tick().iter().map(|p| parse(p).payload.len()).sum();
        let owed = quantum + rate * 0.005;
        assert!(
            (sent as f64 - owed).abs() <= 1500.0,
            "{sent} sent, {owed} owed"
        );
    }

    /// Paced, what is in flight when an ACK comes is short of cwnd even
    /// for a sender that keeps it full: the rest waits on the pacer. The
    /// controller is told cwnd was in use, so it grows.
    #[test]
    fn a_paced_sender_counts_as_using_its_window() {
        let rtt = Duration::from_millis(100);
        let (mut client, mut server) = rtt_pair(paced, 40722, rtt);
        let (_, data) = client.write(&vec![1; 60_000]);
        assert!(data.len() < 10, "paced");
        advance(rtt);
        let mut out = data;
        while let Some(due) = client.pace_deadline {
            advance(due.saturating_duration_since(test_now()));
            out.extend(client.tick());
        }
        assert!(client.is_cwnd_limited, "cwnd held data back");
        let flight = client.send_buf.as_ref().unwrap().unacked() as u32;
        assert_eq!(client.cwnd_use(flight / 2), client.cc.cwnd());
        let cwnd = client.cc.cwnd();
        let acks = deliver(&mut server, &out[..2]);
        deliver(&mut client, &acks);
        assert!(client.cc.cwnd() > cwnd, "slow start grew");
    }

    /// A path through a bottleneck of `rate` bytes per second with a
    /// drop-tail queue of `queue` bytes and `delay` each way, from `a`
    /// (which always has data to send) to `b` (which reads all it gets).
    /// Time is the test clock, moved from event to event.
    struct Path {
        a: Conn,
        b: Conn,
        rate: f64,
        queue: f64,
        delay: Duration,
        /// Random loss before the bottleneck, in parts per million.
        loss_ppm: u64,
        rng: Rng,
        busy_until: Instant,
        /// Packets in flight each way, with their IP-ECN codepoints.
        fwd: std::collections::VecDeque<(Instant, Vec<u8>, IpEcn)>,
        rev: std::collections::VecDeque<(Instant, Vec<u8>, IpEcn)>,
        received: u64,
        drops: u64,
        /// Packets lost at random.
        lost: u64,
        /// Queueing delay each packet met at the bottleneck.
        queue_delays: Vec<Duration>,
        /// A step AQM: ECN-capable packets that find more than this many
        /// bytes queued ahead are marked CE; zero marks none.
        mark_bytes: f64,
        /// Packets marked CE.
        marked: u64,
        /// Data segments sent again, and how far data has been sent.
        retransmitted: u64,
        sent_end: Option<u32>,
        /// A black hole: packets larger than this many bytes (with an IPv4
        /// header) vanish, and nobody says so; zero lets all through.
        black_hole: u32,
        /// Packets it swallowed.
        swallowed: u64,
    }

    /// `pkts`, which `c` has just returned, with their codepoints.
    fn marked(c: &Conn, pkts: Vec<Vec<u8>>) -> Vec<(Vec<u8>, IpEcn)> {
        let marks = c.ecn_marks(&pkts);
        pkts.into_iter().zip(marks).collect()
    }

    impl Path {
        fn new(conf: ConnConfig, rate: f64, queue: f64, delay: Duration, port: u16) -> Path {
            // Simulated time only: its rates and deadlines must not depend
            // on how fast this machine runs the simulation.
            freeze();
            let mut a = Conn::new(conf.clone().local_port(port).remote_port(80));
            let b = Conn::new(conf.local_port(80).remote_port(port).recv_buf_max(64 << 20));
            let syn = a.connect();
            let now = test_now();
            let mut p = Path {
                a,
                b,
                rate,
                queue,
                delay,
                loss_ppm: 0,
                rng: Rng(0x5EED | 1),
                busy_until: now,
                fwd: Default::default(),
                rev: Default::default(),
                received: 0,
                drops: 0,
                lost: 0,
                queue_delays: Vec::new(),
                mark_bytes: 0.0,
                marked: 0,
                retransmitted: 0,
                sent_end: None,
                black_hole: 0,
                swallowed: 0,
            };
            p.send(syn);
            p
        }

        /// Send what `a` has just returned.
        fn send(&mut self, pkts: Vec<Vec<u8>>) {
            let now = test_now();
            for (pkt, mut ecn) in marked(&self.a, pkts) {
                let seg = parse(&pkt);
                if !seg.payload.is_empty() {
                    let end = seg.seq.wrapping_add(seg.data_len());
                    match self.sent_end {
                        Some(e) if seq_before(seg.seq, e) => self.retransmitted += 1,
                        _ => self.sent_end = Some(end),
                    }
                }
                if self.loss_ppm > 0 && self.rng.below(1_000_000) < self.loss_ppm {
                    self.lost += 1;
                    continue;
                }
                if self.black_hole > 0 && 20 + pkt.len() as u32 > self.black_hole {
                    self.swallowed += 1;
                    continue;
                }
                let start = self.busy_until.max(now);
                let wait = start.saturating_duration_since(now);
                let backlog = wait.as_secs_f64() * self.rate;
                if backlog > self.queue {
                    self.drops += 1;
                    continue;
                }
                if self.mark_bytes > 0.0
                    && backlog > self.mark_bytes
                    && matches!(ecn, IpEcn::ECT0 | IpEcn::ECT1)
                {
                    ecn = IpEcn::CE;
                    self.marked += 1;
                }
                self.queue_delays.push(wait);
                let done = start + Duration::from_secs_f64(pkt.len() as f64 / self.rate);
                self.busy_until = done;
                self.fwd.push_back((done + self.delay, pkt, ecn));
            }
        }

        /// Run until `until` has passed on the test clock.
        fn run_for(&mut self, d: Duration) {
            let end = test_now() + d;
            let chunk = vec![7u8; 1 << 16];
            loop {
                let (_, out) = self.a.write(&chunk);
                self.send(out);
                let next = [
                    self.fwd.front().map(|x| x.0),
                    self.rev.front().map(|x| x.0),
                    self.a.next_deadline(),
                    self.b.next_deadline(),
                ]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(end)
                .min(end);
                let now = test_now();
                if next > now {
                    advance(next - now);
                }
                let now = test_now();
                if now >= end {
                    return;
                }
                while self.fwd.front().is_some_and(|x| x.0 <= now) {
                    let (_, pkt, ecn) = self.fwd.pop_front().unwrap();
                    let seg = parse(&pkt);
                    let out = if self.b.state() == State::Closed && !self.b.is_closed() {
                        self.b.accept_syn_ecn(&seg, ecn)
                    } else {
                        self.b.handle_segment_ecn(&seg, ecn)
                    };
                    let mut out = marked(&self.b, out);
                    let got = read_all(&mut self.b);
                    self.received += got.len() as u64;
                    let more = self.b.take_outgoing();
                    out.extend(marked(&self.b, more));
                    for (p, e) in out {
                        self.rev.push_back((now + self.delay, p, e));
                    }
                }
                while self.rev.front().is_some_and(|x| x.0 <= now) {
                    let (_, pkt, ecn) = self.rev.pop_front().unwrap();
                    let out = self.a.handle_segment_ecn(&parse(&pkt), ecn);
                    self.send(out);
                }
                let out = self.a.tick();
                self.send(out);
                let out = self.b.tick();
                for (p, e) in marked(&self.b, out) {
                    self.rev.push_back((now + self.delay, p, e));
                }
            }
        }

        /// Goodput over `d`, in bytes per second.
        fn goodput(&mut self, d: Duration) -> f64 {
            let before = self.received;
            self.run_for(d);
            (self.received - before) as f64 / d.as_secs_f64()
        }
    }

    /// A bulk transfer over 10 Mbit/s with 40 ms of round trip.
    fn bulk(conf: ConnConfig, queue_bdps: f64, port: u16) -> Path {
        let rate = 1_250_000.0;
        let rtt = Duration::from_millis(40);
        let queue = queue_bdps * rate * rtt.as_secs_f64();
        let conf = conf.mss(1460).send_buf_size(1 << 20).recv_buf_size(1 << 20);
        Path::new(conf, rate, queue.max(3000.0), rtt / 2, port)
    }

    /// BBR finds the bottleneck's rate and round trip and fills the link
    /// with little queue: its estimate within 10% of the rate, the link
    /// nearly full, and packets queueing for a fraction of the round trip.
    #[test]
    fn bbr_converges_on_the_bottleneck_rate() {
        let conf = ConnConfig::default().congestion(CongestionKind::Bbr);
        let mut p = bulk(conf, 2.0, 40710);
        p.run_for(Duration::from_secs(3));
        p.queue_delays.clear();
        let goodput = p.goodput(Duration::from_secs(10));
        let bbr = p.a.cc.as_bbr().unwrap();
        let bw = bbr.max_bw() as f64;
        assert!((bw / p.rate - 1.0).abs() < 0.1, "bw estimate {bw}");
        let min_rtt = bbr.min_rtt().unwrap();
        assert!(
            min_rtt >= Duration::from_millis(40) && min_rtt < Duration::from_millis(45),
            "{min_rtt:?}"
        );
        assert!(goodput > 0.9 * p.rate, "goodput {goodput}");
        let mut q = p.queue_delays.clone();
        q.sort();
        let median = q[q.len() / 2];
        assert!(
            median < Duration::from_millis(20),
            "median queueing {median:?}"
        );
        assert_eq!(p.drops, 0, "a queue of two BDPs never overflows");
        assert!(
            matches!(
                bbr.state(),
                bbr::State::ProbeBwDown
                    | bbr::State::ProbeBwCruise
                    | bbr::State::ProbeBwRefill
                    | bbr::State::ProbeBwUp
                    | bbr::State::ProbeRtt
            ),
            "{:?}",
            bbr.state()
        );
    }

    /// Random loss well below BBR's 2% threshold per round trip leaves
    /// its model alone: at 0.5% over 50 Mbit/s and 40 ms (170 segments in
    /// flight, fewer than one lost per round on average) it still nearly
    /// fills the link, where a loss-based controller cuts its window on
    /// every loss.
    #[test]
    fn bbr_holds_its_rate_through_random_loss() {
        let run = |conf: ConnConfig, port| {
            let mut p = bulk(conf, 1.0, port);
            p.rate *= 5.0;
            p.queue *= 5.0;
            p.loss_ppm = 5_000;
            p.run_for(Duration::from_secs(3));
            let goodput = p.goodput(Duration::from_secs(10));
            (goodput, p.rate)
        };
        let (bbr, rate) = run(ConnConfig::default().congestion(CongestionKind::Bbr), 40711);
        // BBRv3 randomizes where its probing cycles start, so the share
        // varies run to run: 0.69 to 0.88 of the rate over 40 runs. The
        // point is BBR against CUBIC, which gets about a tenth of it.
        assert!(bbr > 0.6 * rate, "BBR goodput {bbr}");
        let (cubic, _) = run(ConnConfig::default(), 40712);
        assert!(cubic < 0.5 * bbr, "CUBIC {cubic}, BBR {bbr}");
    }

    /// Into a queue of a tenth of the BDP, CUBIC's slow start overflows it
    /// with every burst unless paced. Paced, it loses fewer packets and
    /// moves at least as much.
    #[test]
    fn pacing_spares_a_shallow_queue() {
        let run = |pacing, port| {
            let mut p = bulk(ConnConfig::default().pacing(pacing), 0.1, port);
            let goodput = p.goodput(Duration::from_secs(8));
            (goodput, p.drops)
        };
        let (paced_goodput, paced_drops) = run(true, 40713);
        let (bursty_goodput, bursty_drops) = run(false, 40714);
        assert!(
            paced_drops < bursty_drops,
            "drops paced {paced_drops}, not {bursty_drops}"
        );
        assert!(
            paced_goodput >= 0.95 * bursty_goodput,
            "goodput paced {paced_goodput}, not {bursty_goodput}"
        );
    }

    /// A sender that runs out of data with room in the window marks its
    /// delivery rate samples application-limited, until what it sent then
    /// is delivered; a bulk sender does not.
    #[test]
    fn running_dry_marks_samples_application_limited() {
        let mut c = Conn::new(big(40716, 80));
        let mut s = Conn::new(big(80, 40716));
        drive_handshake(&mut c, &mut s);
        let (_, data) = c.write(&[1; 1000]);
        assert!(c.score.rate().is_app_limited(), "ran dry with room");
        advance(Duration::from_millis(10));
        let acks = deliver(&mut s, &data);
        c.score.begin_ack();
        let ack = parse(&acks[0]).ack;
        c.send_buf.as_mut().unwrap().acknowledge(ack);
        c.score.ack(ack, test_now(), None);
        let rs = c.score.rate_sample().unwrap();
        assert!(rs.is_app_limited);
        assert_eq!(rs.delivered, 1000);
        assert!(!c.score.rate().is_app_limited(), "the bubble is delivered");

        // More than the window can take: the first flight still went out
        // of an application-limited connection, but once it is delivered
        // the window, not the application, holds the sender back.
        let (_, data) = c.write(&vec![1; 200_000]);
        assert!(!data.is_empty());
        assert!(c.score.rate().is_app_limited());
        advance(Duration::from_millis(10));
        let acks = deliver(&mut s, &data);
        read_all(&mut s);
        deliver(&mut c, &acks);
        assert!(!c.score.rate().is_app_limited());
    }

    #[test]
    fn linux_parity_ack_does_not_extend_application_limited_bubble() {
        let mut c = Conn::new(big(40717, 80));
        let mut s = Conn::new(big(80, 40717));
        drive_handshake(&mut c, &mut s);
        c.cfg.linux_parity = true;
        let (_, data) = c.write(&[1; 1000]);
        assert!(c.score.rate().is_app_limited(), "actual write observes idle producer");
        advance(Duration::from_millis(10));
        let mut acks = deliver(&mut s, &data);
        if acks.is_empty() { acks = delack_expired(&mut s); }
        assert!(!acks.is_empty());
        deliver(&mut c, &acks);
        assert_eq!(c.send_buf.as_ref().unwrap().unacked(), 0);
        assert!(!c.score.rate().is_app_limited(), "ACK must not renew the delivered bubble");
        deliver(&mut c, &acks);
        assert!(!c.score.rate().is_app_limited(), "duplicate ACK is not a new idle observation");
        c.write(&[2; 1000]);
        assert!(c.score.rate().is_app_limited(), "real subsequent write still marks idle");
    }

    #[test]
    fn native_refill_is_not_dry_until_the_producer_observes_it() {
        let mut c = Conn::new(big(40718, 80));
        let mut s = Conn::new(big(80, 40718));
        drive_handshake(&mut c, &mut s);
        c.cfg.linux_parity = true;
        c.cfg.native_owner_turn = true;
        c.begin_native_turn();
        let (_, data) = c.write(&[1; 500]);
        assert!(!data.is_empty());
        assert!(c.score.rate().is_app_limited());
        for wire in &data {
            let p = parse(wire);
            if !p.payload.is_empty() { c.native_admit(p.seq,p.payload.len() as u32,test_now()); }
        }
        advance(Duration::from_millis(10));
        let mut acks = deliver(&mut s, &data);
        if acks.is_empty() { acks = delack_expired(&mut s); }
        assert!(!acks.is_empty());
        deliver(&mut c, &acks);
        assert_eq!(c.send_buf.as_ref().unwrap().unacked(),0);
        assert!(!c.score.rate().is_app_limited());
        c.begin_native_turn();
        let (_, data) = c.write(&[2; 500]);
        assert!(!data.is_empty());
        assert!(!c.score.rate().is_app_limited(), "ready refill is not source starvation");
        c.note_native_source_dry();
        assert!(!c.score.rate().is_app_limited(), "native reservations not yet drained");
        for wire in &data {
            let p = parse(wire);
            if !p.payload.is_empty() { c.native_admit(p.seq,p.payload.len() as u32,test_now()); }
        }
        assert!(c.score.rate().is_app_limited(), "observed source dry after native admission");
        assert!(c.native_source_dry);
    }

    // --- PLPMTUD -------------------------------------------------------------

    /// A bulk transfer over a path whose MTU is 1400 with nobody to say so:
    /// larger packets vanish without an ICMP message. PLPMTUD finds the
    /// black hole from the timeouts, drops to the base MSS, and probes back
    /// up to within a few bytes of the path's MTU, where the transfer runs
    /// at nearly the link's rate. Starting from the base, `Always` never
    /// falls in.
    #[test]
    fn a_black_hole_is_found_and_the_mss_converges_below_it() {
        for (mode, port) in [
            (MtuProbing::OnBlackHole, 40720),
            (MtuProbing::Always, 40721),
        ] {
            let mut p = bulk(ConnConfig::default().mtu_probing(mode), 2.0, port);
            p.black_hole = 1400;
            p.run_for(Duration::from_secs(10));
            let mtu = p.a.path_mtu();
            assert!(mtu <= 1400 && mtu > 1400 - 16, "{mode:?}: MTU {mtu}");
            let goodput = p.goodput(Duration::from_secs(5));
            assert!(goodput > 0.85 * p.rate, "{mode:?}: goodput {goodput}");
            if mode == MtuProbing::Always {
                assert!(p.swallowed < 20, "{} swallowed", p.swallowed);
            }
            // The probes lost to their size cost no window.
            assert!(!p.a.is_closed());
        }
    }

    /// The timeouts that found the black hole were no congestion: once the
    /// retransmission at the smaller size gets through, their window cut
    /// is undone, and slow start goes on where it was.
    #[test]
    fn a_black_hole_costs_no_window() {
        let mut p = bulk(ConnConfig::default(), 2.0, 40728);
        p.black_hole = 1400;
        for _ in 0..100 {
            if p.received > 0 {
                break;
            }
            p.run_for(Duration::from_millis(50));
        }
        assert!(p.received > 0, "never got through");
        assert!(p.a.retries == 0 && p.a.mss() <= 1360, "{:?}", p.a);
        assert_eq!(p.a.cc.ssthresh(), u32::MAX, "slow start cut short");
    }

    /// Without PLPMTUD the same path is the end of the connection: every
    /// full-sized segment is lost, and so is every retransmission of it.
    #[test]
    fn without_probing_a_black_hole_stalls() {
        let mut p = bulk(
            ConnConfig::default().mtu_probing(MtuProbing::Off),
            2.0,
            40722,
        );
        p.black_hole = 1400;
        p.run_for(Duration::from_secs(10));
        assert_eq!(p.received, 0);
        assert_eq!(p.a.path_mtu(), 1500);
    }

    /// With ICMP getting through as it should, PLPMTUD stays out of the
    /// way: a clean path sees no probes and no change of MSS, and repeated
    /// timeouts of small segments are not taken for a black hole.
    #[test]
    fn a_clean_path_is_left_alone() {
        let mut p = bulk(ConnConfig::default(), 2.0, 40723);
        p.run_for(Duration::from_secs(3));
        assert_eq!(p.a.path_mtu(), 1500);
        assert!(p.a.plpmtud.cap().is_none());

        let (mut c, _s) = established(40724);
        c.write(&[1; 100]);
        fire_rto(&mut c);
        fire_rto(&mut c);
        fire_rto(&mut c);
        assert_eq!(c.mss(), 1460, "small segments timing out");
    }

    fn probing(local: u16, remote: u16) -> ConnConfig {
        cfg(local, remote)
            .mtu_probing(MtuProbing::Always)
            .send_buf_size(1 << 20)
            .recv_buf_size(1 << 20)
    }

    /// A connection probing from the base MSS, with a window wide enough
    /// for a probe, and the segments of its first write.
    fn probing_pair(port: u16) -> (Conn, Conn, Vec<Segment>, Segment) {
        let mut c = Conn::new(probing(port, 80));
        let mut s = Conn::new(probing(80, port));
        drive_handshake(&mut c, &mut s);
        assert_eq!(c.mss(), 1024);
        c.cc.set_cwnd(40 * 1024);
        let (_, out) = c.write(&vec![5; 100_000]);
        let out: Vec<Segment> = out.iter().map(|p| parse(p)).collect();
        let probe = out
            .iter()
            .find(|p| p.payload.len() > 1024)
            .expect("no probe")
            .clone();
        (c, s, out, probe)
    }

    /// A probe lost to its size, while what follows it arrives, is resent
    /// alone, at the MSS, and the window stays as it was.
    #[test]
    fn a_probe_lost_to_its_size_keeps_the_window() {
        let (mut c, mut s, out, probe) = probing_pair(40725);
        let end = probe.seq.wrapping_add(probe.payload.len() as u32);
        let acks: Vec<_> = out
            .iter()
            .filter(|p| p.seq != probe.seq)
            .flat_map(|p| s.handle_segment(p))
            .collect();
        let cwnd = c.cc.cwnd();
        let resent: Vec<Segment> = deliver(&mut c, &acks).iter().map(|p| parse(p)).collect();
        let again: Vec<_> = resent
            .iter()
            .filter(|p| seq_in_range(p.seq, probe.seq, end))
            .collect();
        assert!(!again.is_empty(), "probe not resent");
        assert!(again.iter().all(|p| p.payload.len() <= 1024), "too big");
        assert!(c.cc.cwnd() >= cwnd, "window cut for a probe");
        assert!(c.mtu_probe.is_none());
        assert_eq!(c.mss(), 1024);
        // Nothing else went again.
        assert!(resent.iter().all(|p| !seq_before(p.seq, probe.seq)));
        // Once it is in, the next probe tries a smaller size.
        let acks: Vec<_> = again.iter().flat_map(|p| s.handle_segment(p)).collect();
        deliver(&mut c, &acks);
        assert!(!c.in_recovery());
    }

    /// A probe delivered raises the MSS to its size.
    #[test]
    fn a_probe_delivered_raises_the_mss() {
        let (mut c, mut s, out, probe) = probing_pair(40727);
        let acks: Vec<_> = out.iter().flat_map(|p| s.handle_segment(p)).collect();
        deliver(&mut c, &acks);
        assert_eq!(u32::from(c.mss()), probe.payload.len() as u32);
        assert_eq!(c.path_mtu(), 40 + probe.payload.len() as u32);
    }

    /// A Packet Too Big for a probe settles it at once: the search takes
    /// the reported MTU as its ceiling, and the probe goes again at the MSS.
    #[test]
    fn packet_too_big_for_a_probe() {
        let (mut c, _s, _out, probe) = probing_pair(40726);
        let resent = c.on_icmp_too_big(1100, probe.seq);
        assert!(c.mtu_probe.is_none());
        assert_eq!(c.plpmtud.range().1, 1100);
        let again = parse(&resent[0]);
        assert_eq!(again.seq, probe.seq);
        assert!(again.payload.len() <= 1024);
        assert_eq!(c.mss(), 1024);
    }

    // --- TCP Fast Open -------------------------------------------------------

    /// A client at 10.0.0.2 and a server at 10.0.0.1 taking Fast Open.
    fn tfo_cfg(local: u16, remote: u16) -> ConnConfig {
        let ip = |port: u16| {
            if port == 80 {
                [10, 0, 0, 1]
            } else {
                [10, 0, 0, 2]
            }
        };
        cfg(local, remote)
            .local_addr((ip(local), local).into())
            .remote_addr((ip(remote), remote).into())
            .send_buf_size(1 << 16)
            .recv_buf_size(1 << 16)
            .fast_open(true)
    }

    /// A cookie from the server, as a first connection gets it.
    fn tfo_cookie(port: u16) -> Vec<u8> {
        let mut c = Conn::new(tfo_cfg(port, 80));
        let mut s = Conn::new(tfo_cfg(80, port));
        let (n, syn) = c.connect_fast_open(None, None, b"");
        assert_eq!(n, 0);
        let syn = parse(&syn[0]);
        assert_eq!(
            fastopen::offer(&syn.options),
            Some(fastopen::Offer::Request)
        );
        assert!(syn.payload.is_empty());
        let synack = s.accept_syn(&syn);
        assert!(!s.fast_open_accepted());
        let ack = deliver(&mut c, &synack);
        assert_eq!(c.state(), State::Established);
        deliver(&mut s, &ack);
        assert_eq!(s.state(), State::Established);
        c.fast_open_cookie().expect("no cookie").to_vec()
    }

    // RFC 7413: with a cookie, the request rides in the SYN and the server
    // reads it, and answers, before the handshake completes: the answer is
    // in one round trip.
    #[test]
    fn fast_open_answers_in_one_round_trip() {
        let cookie = tfo_cookie(40800);
        assert_eq!(cookie.len(), fastopen::COOKIE_LEN);
        let mut c = Conn::new(tfo_cfg(40801, 80));
        let mut s = Conn::new(tfo_cfg(80, 40801));
        let (n, syn) = c.connect_fast_open(Some(&cookie), None, b"GET /");
        assert_eq!(n, 5);
        let syn = parse(&syn[0]);
        assert_eq!(syn.payload, b"GET /");
        let synack = s.accept_syn(&syn);
        assert!(s.fast_open_accepted());
        assert_eq!(s.state(), State::SynReceived);
        assert_eq!(read_all(&mut s), b"GET /");
        let synack_seg = parse(&synack[0]);
        assert_eq!(
            synack_seg.ack,
            syn.seq.wrapping_add(6),
            "data not acknowledged"
        );
        assert!(fastopen::offer(&synack_seg.options).is_none());
        // The answer goes at once.
        let (n, answer) = s.write(b"200 OK");
        assert_eq!(n, 6);
        assert_eq!(answer.len(), 1);

        // The client takes the SYN-ACK, then the answer.
        let ack = deliver(&mut c, &synack);
        assert_eq!(c.state(), State::Established);
        assert!(c.fast_open_data_acked());
        let ack2 = deliver(&mut c, &answer);
        assert_eq!(read_all(&mut c), b"200 OK");
        // The ACK of the SYN-ACK alone completes the handshake, with the
        // answer still out; the next acknowledges it.
        deliver(&mut s, &ack);
        assert_eq!(s.state(), State::Established);
        assert!(s.rto_deadline.is_some(), "answer out with no timer");
        deliver(&mut s, &ack2);
        assert_eq!(s.send_buf.as_ref().unwrap().unacked(), 0);
        // Both ways on from there.
        let (_, more) = c.write(b"more");
        deliver(&mut s, &more);
        assert_eq!(read_all(&mut s), b"more");
    }

    // A cookie the server does not know gets the data dropped and a fresh
    // cookie back; the client sends the data again after the handshake.
    #[test]
    fn a_bad_cookie_falls_back_to_the_handshake() {
        let mut c = Conn::new(tfo_cfg(40802, 80));
        let mut s = Conn::new(tfo_cfg(80, 40802));
        let (_, syn) = c.connect_fast_open(Some(&[1, 2, 3, 4, 5, 6, 7, 8]), None, b"hello");
        let synack = deliver_syn(&mut s, &syn);
        assert!(!s.fast_open_accepted());
        assert!(read_all(&mut s).is_empty());
        let synack_seg = parse(&synack[0]);
        assert_eq!(synack_seg.ack, parse(&syn[0]).seq.wrapping_add(1));
        let fresh = match fastopen::offer(&synack_seg.options) {
            Some(fastopen::Offer::Cookie(c)) => c.to_vec(),
            o => panic!("{o:?}"),
        };
        let out = deliver(&mut c, &synack);
        assert!(!c.fast_open_data_acked());
        assert_eq!(c.fast_open_cookie(), Some(&fresh[..]));
        let data = out.iter().map(|p| parse(p)).find(|p| !p.payload.is_empty());
        assert_eq!(data.expect("data not resent").payload, b"hello");
        deliver(&mut s, &out);
        assert_eq!(s.state(), State::Established);
        assert_eq!(read_all(&mut s), b"hello");
    }

    /// Data the SYN carried and the server did not take goes again after
    /// the handshake as a retransmission: with classic ECN, Not-ECT (RFC
    /// 3168 §6.1.5). What follows it is new.
    #[test]
    fn syn_data_resent_is_not_ect() {
        let mut c = Conn::new(tfo_cfg(41167, 80).ecn(EcnMode::Classic));
        let mut s = Conn::new(tfo_cfg(80, 41167));
        let (_, syn) = c.connect_fast_open(Some(&[1, 2, 3, 4, 5, 6, 7, 8]), None, b"hello");
        let synack = deliver_syn(&mut s, &syn);
        assert!(!s.fast_open_accepted());
        let out = deliver(&mut c, &synack);
        let out = marked(&c, out);
        assert_eq!(c.ecn.fb, Feedback::Classic);
        let (data, ip) = out
            .iter()
            .map(|(p, e)| (parse(p), *e))
            .find(|(p, _)| !p.payload.is_empty())
            .expect("data not resent");
        assert_eq!(data.payload, b"hello");
        assert_eq!(ip, IpEcn::NOT_ECT, "a retransmission sent ECN-capable");
        let pkts: Vec<Vec<u8>> = out.into_iter().map(|(p, _)| p).collect();
        let mut acks = deliver(&mut s, &pkts);
        acks.extend(delack_expired(&mut s));
        deliver(&mut c, &acks);
        let (_, more) = c.write(b"more");
        let more = marked(&c, more);
        assert_eq!(more[0].1, IpEcn::ECT0);
    }

    fn deliver_syn(s: &mut Conn, syn: &[Vec<u8>]) -> Vec<Vec<u8>> {
        s.accept_syn(&parse(&syn[0]))
    }

    // A SYN with data that goes unanswered is sent again without it, and
    // without the cookie; the data follows the handshake.
    #[test]
    fn a_lost_syn_with_data_goes_again_without_it() {
        let cookie = tfo_cookie(40803);
        let mut c = Conn::new(tfo_cfg(40804, 80));
        let mut s = Conn::new(tfo_cfg(80, 40804));
        let (_, _lost) = c.connect_fast_open(Some(&cookie), None, b"hello");
        let again = fire_rto(&mut c);
        let syn = parse(&again[0]);
        assert!(syn.payload.is_empty());
        assert!(fastopen::offer(&syn.options).is_none());
        assert!(c.fast_open_syn_lost());
        let synack = deliver_syn(&mut s, &again);
        let out = deliver(&mut c, &synack);
        deliver(&mut s, &out);
        assert_eq!(read_all(&mut s), b"hello");
    }

    // Without Fast Open, a server leaves the option be, and SYN data
    // waits for the handshake as RFC 9293 has it.
    #[test]
    fn fast_open_is_opt_in() {
        let cookie = tfo_cookie(40805);
        let mut c = Conn::new(tfo_cfg(40806, 80));
        let mut s = Conn::new(tfo_cfg(80, 40806).fast_open(false));
        let (_, syn) = c.connect_fast_open(Some(&cookie), None, b"hello");
        let synack = deliver_syn(&mut s, &syn);
        assert!(fastopen::offer(&parse(&synack[0]).options).is_none());
        assert!(read_all(&mut s).is_empty());
        assert!(s.write(b"no").0 == 0, "wrote before the handshake");
        let out = deliver(&mut c, &synack);
        deliver(&mut s, &out);
        assert_eq!(read_all(&mut s), b"hello");
    }

    // RFC 7413 §5.1: past the gate's capacity a SYN's data waits for the
    // handshake; a place is given back once a handshake completes.
    #[test]
    fn pending_fast_open_connections_are_capped() {
        let cookie = tfo_cookie(40807);
        let gate = Gate::new(1);
        let open = |port: u16| {
            let mut c = Conn::new(tfo_cfg(port, 80));
            let mut s = Conn::new(tfo_cfg(80, port));
            s.set_fast_open_gate(Some(gate.clone()), false);
            let (_, syn) = c.connect_fast_open(Some(&cookie), None, b"x");
            let synack = deliver_syn(&mut s, &syn);
            (c, s, synack)
        };
        let (mut c1, mut s1, synack1) = open(40808);
        assert!(s1.fast_open_accepted());
        let (_, s2, _) = open(40809);
        assert!(!s2.fast_open_accepted(), "past the cap");
        assert_eq!(gate.pending(), 1);
        let ack = deliver(&mut c1, &synack1);
        deliver(&mut s1, &ack);
        assert_eq!(gate.pending(), 0);
        let (_, s3, _) = open(40810);
        assert!(s3.fast_open_accepted());
        drop(s3);
        assert_eq!(gate.pending(), 0, "a dropped connection keeps its place");
        // A driver with no room refuses the data.
        let mut c = Conn::new(tfo_cfg(40811, 80));
        let mut s = Conn::new(tfo_cfg(80, 40811));
        s.set_fast_open_gate(None, true);
        let (_, syn) = c.connect_fast_open(Some(&cookie), None, b"x");
        deliver_syn(&mut s, &syn);
        assert!(!s.fast_open_accepted());
    }

    // --- ECN -----------------------------------------------------------------

    use super::super::ecn::Feedback;

    /// Deliver `pkts` with their codepoints, as `path` leaves them, and
    /// return the replies with theirs.
    fn deliver_marked(
        to: &mut Conn,
        pkts: &[(Vec<u8>, IpEcn)],
        path: impl Fn(usize, IpEcn) -> IpEcn,
    ) -> Vec<(Vec<u8>, IpEcn)> {
        let mut out = Vec::new();
        for (i, (p, e)) in pkts.iter().enumerate() {
            let r = to.handle_segment_ecn(&parse(p), path(i, *e));
            out.extend(marked(to, r));
        }
        out
    }

    /// What `f` has `c` send, with the codepoints.
    fn sent_by(c: &mut Conn, f: impl FnOnce(&mut Conn) -> Vec<Vec<u8>>) -> Vec<(Vec<u8>, IpEcn)> {
        let out = f(c);
        marked(c, out)
    }

    fn as_is(_: usize, e: IpEcn) -> IpEcn {
        e
    }

    /// A handshake carrying codepoints, each segment through `path`.
    fn ecn_pair_via(
        cm: EcnMode,
        sm: EcnMode,
        port: u16,
        path: impl Fn(&mut Segment, &mut IpEcn),
    ) -> (Conn, Conn) {
        let mut c = Conn::new(big(port, 80).ecn(cm));
        let mut s = Conn::new(big(80, port).ecn(sm));
        let hop = |pkts: Vec<(Vec<u8>, IpEcn)>| {
            pkts.into_iter()
                .map(|(p, mut e)| {
                    let mut seg = parse(&p);
                    path(&mut seg, &mut e);
                    (seg, e)
                })
                .collect::<Vec<_>>()
        };
        let syn = c.connect();
        let syn = marked(&c, syn);
        assert_eq!(syn[0].1, IpEcn::NOT_ECT, "a SYN is never ECN-capable");
        let syn = hop(syn);
        let synack = s.accept_syn_ecn(&syn[0].0, syn[0].1);
        let synack = marked(&s, synack);
        assert_eq!(synack[0].1, IpEcn::NOT_ECT);
        let synack = hop(synack);
        let ack = c.handle_segment_ecn(&synack[0].0, synack[0].1);
        for (seg, e) in hop(marked(&c, ack)) {
            s.handle_segment_ecn(&seg, e);
        }
        assert_eq!(
            (c.state(), s.state()),
            (State::Established, State::Established)
        );
        (c, s)
    }

    fn ecn_pair(cm: EcnMode, sm: EcnMode, port: u16) -> (Conn, Conn) {
        ecn_pair_via(cm, sm, port, |_, _| {})
    }

    /// A segment an off-path attacker could send, knowing the ports and
    /// guessing a SEQ in `victim`'s window but not an acceptable ACK.
    fn blind_segment(victim: &Conn, from: u16, to: u16, ecn_flags: u8) -> Segment {
        Segment {
            src_port: from,
            dst_port: to,
            seq: victim.recv_buf.as_ref().unwrap().nxt().wrapping_add(100),
            ack: victim
                .send_buf
                .as_ref()
                .unwrap()
                .nxt()
                .wrapping_add(1 << 30),
            flags: flags::ACK | ecn_flags,
            window: 1000,
            ..Default::default()
        }
    }

    /// A CE mark on a segment whose ACK fails RFC 5961's check is not
    /// counted: an AccECN receiver would report congestion that never was,
    /// and the sender cut its window for it.
    #[test]
    fn a_blind_ce_mark_is_not_counted_accecn() {
        let (mut c, mut s) = ecn_pair(EcnMode::Accurate, EcnMode::Accurate, 41160);
        let (_, data) = c.write(&[1; 20_000]);
        s.handle_segment_ecn(&blind_segment(&s, 41160, 80, 0), IpEcn::CE);
        assert_eq!(s.ecn.received_ce(), 0, "counted a forged mark");
        let acks = deliver_marked(&mut s, &marked(&c, data), as_is);
        deliver_marked(&mut c, &acks, as_is);
        assert_eq!(c.stats.ecn_reductions, 0);
    }

    /// Classic ECN: a blind CE mark does not start the echo, a blind CWR
    /// does not stop it, and neither does a mark or CWR on a pure ACK,
    /// which the sender never sends ECN-capable (Linux's tcp_ecn_check_ce
    /// and tcp_ecn_accept_cwr look at data only).
    #[test]
    fn classic_ecn_takes_ce_and_cwr_from_the_peer_s_data_only() {
        let (mut c, mut s) = ecn_pair(EcnMode::Classic, EcnMode::Passive, 41161);
        s.handle_segment_ecn(&blind_segment(&s, 41161, 80, 0), IpEcn::CE);
        assert!(!s.ecn.echoing(), "a forged mark echoed");
        let ack = bare_ack(&s, &c, s.send_buf.as_ref().unwrap().nxt(), 1000);
        s.handle_segment_ecn(&ack, IpEcn::CE);
        assert!(!s.ecn.echoing(), "a pure ACK's mark echoed");

        let (_, data) = c.write(&[1; 5000]);
        let first = |i, e| if i == 0 { IpEcn::CE } else { e };
        deliver_marked(&mut s, &marked(&c, data), first);
        assert!(s.ecn.echoing());
        s.handle_segment_ecn(&blind_segment(&s, 41161, 80, flags::CWR), IpEcn::NOT_ECT);
        assert!(s.ecn.echoing(), "a forged CWR stopped the echo");
        let mut cwr = bare_ack(&s, &c, s.send_buf.as_ref().unwrap().nxt(), 1000);
        cwr.flags |= flags::CWR;
        s.handle_segment_ecn(&cwr, IpEcn::NOT_ECT);
        assert!(s.ecn.echoing(), "a pure ACK's CWR stopped the echo");
    }

    /// Who asks for which ECN, and what each end ends up with: RFC 3168's
    /// and RFC 9768's negotiation between each pair of settings.
    #[test]
    fn ecn_negotiation_matrix() {
        use EcnMode::*;
        let modes = [Off, Passive, Classic, Accurate];
        for (i, &cm) in modes.iter().enumerate() {
            for (j, &sm) in modes.iter().enumerate() {
                let want = match (cm, sm) {
                    (Off | Passive, _) | (_, Off) => Feedback::Off,
                    (Accurate, Accurate) => Feedback::Accurate,
                    _ => Feedback::Classic,
                };
                let (c, s) = ecn_pair(cm, sm, 41000 + (i * 4 + j) as u16);
                assert_eq!((c.ecn.fb, s.ecn.fb), (want, want), "{cm:?} to {sm:?}");
                let on = want != Feedback::Off;
                assert_eq!((c.ecn.ect, s.ecn.ect), (on, on), "{cm:?} to {sm:?}");
                assert_eq!((c.ecn.active(), s.ecn.active()), (on, on));
            }
        }
    }

    /// Classic ECN end to end: a CE mark has every ACK echo ECE until the
    /// sender's CWR gets through; the sender cuts its window once for all
    /// of them, sends CWR once, resends nothing, and leaves loss recovery
    /// alone. Only new data is ECN-capable.
    #[test]
    fn classic_ecn_echo_reduces_once_without_retransmitting() {
        let (mut c, mut s) = ecn_pair(EcnMode::Classic, EcnMode::Passive, 41100);
        let (_, data) = c.write(&[1; 60_000]);
        let data = marked(&c, data);
        assert_eq!(data.len(), 10, "the initial window");
        assert!(
            data.iter().all(|(_, e)| *e == IpEcn::ECT0),
            "new data is ECT"
        );
        let mut acks = deliver_marked(&mut s, &data, |i, e| if i == 0 { IpEcn::CE } else { e });
        acks.extend(sent_by(&mut s, delack_expired));
        assert!(!acks.is_empty());
        for (a, e) in &acks {
            assert!(parse(a).has_flag(flags::ECE), "not echoed");
            assert_eq!(*e, IpEcn::NOT_ECT, "a pure ACK is not ECT");
        }
        let end = parse(&data[9].0).seq.wrapping_add(1000);

        let mut sent = Vec::new();
        let mut ssthresh = None;
        for a in &acks {
            sent.extend(deliver_marked(&mut c, std::slice::from_ref(a), as_is));
            let st = c.cc.ssthresh();
            assert!(st <= 7_000, "not cut by β: {st}");
            assert_eq!(*ssthresh.get_or_insert(st), st, "cut twice");
            assert_eq!(c.ca, LossState::Open, "no loss recovery");
            assert_eq!(c.score.lost_bytes(), 0);
        }
        assert!(c.cwr_high.is_some());
        assert!(!sent.is_empty(), "PRR sends on");
        for (p, e) in &sent {
            let seg = parse(p);
            assert!(seq_after_eq(seg.seq, end), "resent {}", seg.seq);
            assert_eq!(*e, IpEcn::ECT0);
        }
        let cwr: Vec<_> = sent
            .iter()
            .map(|(p, _)| parse(p).has_flag(flags::CWR))
            .collect();
        assert!(
            cwr[0] && !cwr[1..].contains(&true),
            "CWR once, first: {cwr:?}"
        );

        // The CWR stops the echo; its ACKs end the reduction.
        let mut acks = deliver_marked(&mut s, &sent, as_is);
        acks.extend(sent_by(&mut s, delack_expired));
        assert!(acks.iter().all(|(a, _)| !parse(a).has_flag(flags::ECE)));
        assert!(!s.ecn.echoing());
        let out = deliver_marked(&mut c, &acks, as_is);
        assert!(c.cwr_high.is_none(), "reduction not over");
        assert_eq!(c.cc.ssthresh(), ssthresh.unwrap());

        // A mark in the next window is a new signal: cut again.
        assert!(!out.is_empty());
        let acks = deliver_marked(&mut s, &out, |_, _| IpEcn::CE);
        deliver_marked(&mut c, &acks, as_is);
        assert!(c.cc.ssthresh() < ssthresh.unwrap(), "no second cut");
    }

    /// A retransmission is not ECN-capable under classic ECN (RFC 3168
    /// §6.1.5), nor a window probe; under AccECN, as on Linux, it is.
    #[test]
    fn retransmissions_are_ect_only_with_accecn() {
        for (mode, port, want) in [
            (EcnMode::Classic, 41101, IpEcn::NOT_ECT),
            (EcnMode::Accurate, 41102, IpEcn::ECT0),
        ] {
            let (mut c, _s) = ecn_pair(mode, mode, port);
            let (_, data) = c.write(&[1; 3000]);
            assert!(marked(&c, data).iter().all(|(_, e)| *e == IpEcn::ECT0));
            let re = fire_rto(&mut c);
            let re = marked(&c, re);
            assert!(!parse(&re[0].0).payload.is_empty());
            assert_eq!(re[0].1, want, "{mode:?}");
        }
    }

    /// AccECN end to end: the ACE field counts every mark, across its
    /// wrap, the sender's count follows the receiver's, and all the marks
    /// of a window make one reduction. Pure ACKs are ECN-capable too.
    #[test]
    fn accecn_counts_every_mark() {
        let (mut c, mut s) = ecn_pair(EcnMode::Accurate, EcnMode::Accurate, 41110);
        let mut total = 0;
        let mut ssthresh = None;
        let mut carry = Vec::new();
        for round in 0..6 {
            let (_, data) = c.write(&[1; 20_000]);
            let mut out = std::mem::take(&mut carry);
            out.extend(marked(&c, data));
            out.extend(sent_by(&mut c, Conn::take_outgoing));
            // Marks on every segment of the first rounds.
            let mark = |_, e| if round < 3 { IpEcn::CE } else { e };
            total += if round < 3 { out.len() } else { 0 };
            let mut acks = deliver_marked(&mut s, &out, mark);
            read_all(&mut s);
            acks.extend(sent_by(&mut s, Conn::take_outgoing));
            acks.extend(sent_by(&mut s, delack_expired));
            assert!(acks.iter().all(|(_, e)| *e == IpEcn::ECT0), "ACKs are ECT");
            carry = deliver_marked(&mut c, &acks, as_is);
            if round == 0 {
                ssthresh = Some(c.cc.ssthresh());
                assert!(ssthresh < Some(u32::MAX), "no reduction");
            }
        }
        assert_eq!(s.ecn.received_ce() as usize, total);
        assert_eq!(c.ecn.sent_ce() as usize, total);
        assert!(total > 8, "the counter never wrapped");
        assert_eq!(c.score.lost_bytes(), 0);
        assert!(
            c.cc.ssthresh() < ssthresh.unwrap(),
            "later windows' marks cut again"
        );
    }

    /// RFC 3168 §6.1.1.1: an ECN SYN may be dropped by the path, so a
    /// retransmitted SYN no longer asks; AccECN asks once more first (RFC
    /// 9768 §3.1.4).
    #[test]
    fn syn_retransmissions_stop_asking_for_ecn() {
        let ecn = |s: &Segment| (s.ae, s.flags & (flags::ECE | flags::CWR));
        let mut c = Conn::new(big(41120, 80).ecn(EcnMode::Classic));
        let syn = parse(&c.connect()[0]);
        assert_eq!(ecn(&syn), (false, flags::ECE | flags::CWR));
        let re = parse(&fire_rto(&mut c)[0]);
        assert_eq!(ecn(&re), (false, 0));

        let mut c = Conn::new(big(41121, 80).ecn(EcnMode::Accurate));
        let all = (true, flags::ECE | flags::CWR);
        assert_eq!(ecn(&parse(&c.connect()[0])), all);
        assert_eq!(ecn(&parse(&fire_rto(&mut c)[0])), all);
        assert_eq!(ecn(&parse(&fire_rto(&mut c)[0])), (false, 0));
        // A server answering only that gives no ECN.
        let mut s = Conn::new(big(80, 41121).ecn(EcnMode::Accurate));
        let synack = s.accept_syn(&parse(&fire_rto(&mut c)[0]));
        assert_eq!(s.ecn.fb, Feedback::Off);
        deliver(&mut c, &synack);
        assert_eq!(c.ecn.fb, Feedback::Off);
    }

    /// In SYN-RECEIVED only the peer's SYN again, restating the IRS, has
    /// the SYN-ACK resent and, if it no longer asks for AccECN, ECT turned
    /// off: a blind attacker's SYN, anywhere before RCV.NXT, does neither.
    #[test]
    fn only_the_peer_s_syn_again_is_taken_in_syn_received() {
        let mut c = Conn::new(big(41162, 80).ecn(EcnMode::Accurate));
        let mut s = Conn::new(big(80, 41162).ecn(EcnMode::Accurate));
        let syn = parse(&c.connect()[0]);
        s.accept_syn(&syn);
        assert!(s.ecn.ect);
        let blind = Segment {
            seq: syn.seq.wrapping_sub(1 << 30),
            ..syn.clone()
        };
        let mut fallback = blind.clone();
        fallback.ae = false;
        fallback.flags = flags::SYN;
        let out = s.handle_segment(&fallback);
        assert!(
            out.iter().all(|p| !parse(p).has_flag(flags::SYN)),
            "a blind SYN drew a SYN-ACK"
        );
        assert!(s.ecn.ect, "a blind SYN turned ECT off");
        fallback.seq = syn.seq;
        let out = s.handle_segment(&fallback);
        assert!(parse(&out[0]).has_flag(flags::SYN | flags::ACK));
        assert!(!s.ecn.ect);
    }

    /// With Fast Open, RCV.NXT is past the SYN's data: its retransmission,
    /// the same SYN, still has the SYN-ACK resent.
    #[test]
    fn a_fast_open_syn_again_is_answered() {
        let cookie = tfo_cookie(41163);
        let mut c = Conn::new(tfo_cfg(41164, 80));
        let mut s = Conn::new(tfo_cfg(80, 41164));
        let (_, syn) = c.connect_fast_open(Some(&cookie), None, b"GET /");
        let synack = deliver_syn(&mut s, &syn);
        assert!(s.fast_open_accepted());
        let out = s.handle_segment(&parse(&syn[0]));
        let head = |p: &Vec<u8>| {
            let p = parse(p);
            (p.seq, p.ack, p.flags)
        };
        assert_eq!(out.len(), 1);
        assert_eq!(head(&out[0]), head(&synack[0]), "SYN-ACK not resent");
    }

    /// A Fast Open server's answer goes before the handshake completes.
    /// The client's ACK of the SYN-ACK alone is lost; the next, of the
    /// answer, carries the CE count, not the handshake code a pure ACK of
    /// the SYN-ACK would (RFC 9768 Table 4): read as one, it would turn ECT
    /// off, or have the count taken for a mangled path's.
    #[test]
    fn fast_open_accecn_takes_a_later_ack_as_a_count() {
        let cookie = tfo_cookie(41165);
        let mut c = Conn::new(tfo_cfg(41166, 80).ecn(EcnMode::Accurate));
        let mut s = Conn::new(tfo_cfg(80, 41166).ecn(EcnMode::Accurate));
        let (_, syn) = c.connect_fast_open(Some(&cookie), None, b"GET /");
        let synack = s.accept_syn(&parse(&syn[0]));
        assert!(s.fast_open_accepted());
        assert_eq!(s.ecn.fb, Feedback::Accurate);
        let (_, answer) = s.write(b"200 OK");
        let _lost = c.handle_segment_ecn(&parse(&synack[0]), IpEcn::NOT_ECT);
        let mut ack = c.handle_segment_ecn(&parse(&answer[0]), IpEcn::CE);
        ack.extend(c.take_outgoing());
        ack.extend(delack_expired(&mut c));
        let a = parse(&ack[0]);
        assert_ne!(a.ack, parse(&synack[0]).seq.wrapping_add(1));
        s.handle_segment(&a);
        assert_eq!(s.state(), State::Established);
        assert!(s.ecn.ect, "the count read as a handshake code");
        assert_eq!(s.ecn.sent_ce(), 1);
    }

    /// What a path that meddles with ECN leaves of it (RFC 9768 §3.1.5,
    /// §3.2.2.1, §3.2.2.3): a middlebox clearing the TCP flags leaves no
    /// ECN, or none trusted; one rewriting the IP field of the SYN leaves
    /// the client sending Not-ECT; one bleaching IP marks leaves nothing
    /// to answer, but no harm.
    #[test]
    fn ecn_through_meddling_paths() {
        use EcnMode::Accurate;
        let clear = |s: &mut Segment| {
            s.ae = false;
            s.flags &= !(flags::ECE | flags::CWR);
        };
        // Flags cleared both ways: no ECN at all.
        let (c, s) = ecn_pair_via(Accurate, Accurate, 41130, |s, _| clear(s));
        assert_eq!((c.ecn.fb, s.ecn.fb), (Feedback::Off, Feedback::Off));
        // Only on the SYN-ACK: the client sees no ECN; the server, AccECN
        // but a zeroed ACE on the ACK completing the handshake, which it
        // takes as the middlebox's, and so neither sends ECT nor answers.
        let (c, s) = ecn_pair_via(Accurate, Accurate, 41131, |s, _| {
            if s.has_flag(flags::SYN) && s.has_flag(flags::ACK) {
                clear(s)
            }
        });
        assert_eq!(c.ecn.fb, Feedback::Off);
        assert_eq!(s.ecn.fb, Feedback::Accurate);
        assert!(!s.ecn.ect && !s.ecn.respond);
        // Only on the ACK of the SYN-ACK: the same for the server; the
        // client goes on with AccECN.
        let (c, s) = ecn_pair_via(Accurate, Accurate, 41132, |s, _| {
            if !s.has_flag(flags::SYN) {
                clear(s)
            }
        });
        assert!(c.ecn.ect && !s.ecn.ect && !s.ecn.respond);
        // The SYN arrives ECT(0) though sent Not-ECT: the SYN-ACK says so,
        // and the client, still in AccECN, sends Not-ECT from then on.
        let (mut c, _) = ecn_pair_via(Accurate, Accurate, 41133, |s, e| {
            if s.has_flag(flags::SYN) && !s.has_flag(flags::ACK) {
                *e = IpEcn::ECT0;
            }
        });
        assert_eq!(c.ecn.fb, Feedback::Accurate);
        let (_, data) = c.write(&[1; 1000]);
        assert_eq!(marked(&c, data)[0].1, IpEcn::NOT_ECT);

        // Classic ECN over a path that clears every IP mark: nothing to
        // answer, and nothing goes amiss.
        let (mut c, mut s) = ecn_pair(EcnMode::Classic, EcnMode::Classic, 41134);
        let mut carry = Vec::new();
        for round in 0..20 {
            let mut out = std::mem::take(&mut carry);
            if round < 5 {
                let (_, data) = c.write(&[1; 20_000]);
                out.extend(marked(&c, data));
            }
            out.extend(sent_by(&mut c, Conn::take_outgoing));
            let mut acks = deliver_marked(&mut s, &out, |_, _| IpEcn::NOT_ECT);
            read_all(&mut s);
            acks.extend(sent_by(&mut s, delack_expired));
            carry = deliver_marked(&mut c, &acks, |_, _| IpEcn::NOT_ECT);
        }
        assert_eq!(c.cc.ssthresh(), u32::MAX);
        assert_eq!(c.send_buf.as_ref().unwrap().unacked(), 0);
    }

    /// Over a deep queue that marks past a fifth of the BDP, ECN keeps
    /// CUBIC's queue short with no loss at all, where without it CUBIC
    /// fills the queue until it overflows.
    #[test]
    fn ecn_keeps_a_marking_queue_short_without_loss() {
        let run = |mode, port| {
            let conf = ConnConfig::default().ecn(mode);
            let mut p = bulk(conf, 2.0, port);
            p.mark_bytes = 0.2 * p.rate * 0.04;
            p.run_for(Duration::from_secs(3));
            p.queue_delays.clear();
            let goodput = p.goodput(Duration::from_secs(10));
            let mut q = p.queue_delays.clone();
            q.sort();
            (p, goodput, q[q.len() / 2])
        };
        for (mode, port) in [(EcnMode::Classic, 41140), (EcnMode::Accurate, 41141)] {
            let (p, goodput, median) = run(mode, port);
            assert!(p.marked > 0, "{mode:?}: never marked");
            assert_eq!((p.drops, p.retransmitted), (0, 0), "{mode:?}");
            assert!(goodput > 0.85 * p.rate, "{mode:?}: goodput {goodput}");
            assert!(median < Duration::from_millis(10), "{mode:?}: {median:?}");
        }
        let (p, _, median) = run(EcnMode::Off, 41142);
        assert_eq!(p.marked, 0);
        assert!(
            p.drops > 0 || median > Duration::from_millis(20),
            "without ECN: {} drops, {median:?}",
            p.drops
        );
    }

    /// BBR over the same marking queue, with AccECN: it keeps the link
    /// full, the queue short and nothing lost, and its ecn_alpha follows
    /// the marks.
    #[test]
    fn bbr_heeds_ecn_marks() {
        let conf = ConnConfig::default()
            .congestion(CongestionKind::Bbr)
            .ecn(EcnMode::Accurate);
        let mut p = bulk(conf, 2.0, 41150);
        p.mark_bytes = 0.2 * p.rate * 0.04;
        p.run_for(Duration::from_secs(3));
        p.queue_delays.clear();
        let goodput = p.goodput(Duration::from_secs(10));
        assert!(goodput > 0.85 * p.rate, "goodput {goodput}");
        assert_eq!(p.drops, 0);
        let mut q = p.queue_delays.clone();
        q.sort();
        assert!(
            q[q.len() / 2] < Duration::from_millis(10),
            "{:?}",
            q[q.len() / 2]
        );
        assert!(p.a.ecn.sent_ce() > 0, "never marked");
    }
}
