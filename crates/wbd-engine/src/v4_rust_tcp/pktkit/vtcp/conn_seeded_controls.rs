// Included only by conn.rs's cfg(test) module. Pure in-memory Conn endpoints;
// no device, socket, driver, randomness-based loss, or modified timer fields.
use super::*;

const DOWN: usize = 0;
const UP: usize = 1;
const ONEWAY: Duration = Duration::from_millis(200);
const RX_PORT: u16 = 54393;
const TX_PORT: u16 = 5402;

#[derive(Clone, Copy, Debug)]
enum Case {
    Clear,
    HeadLoss(usize),
    HeadUntil(u128), // virtual milliseconds from offer, not a packet count
    CoverAckLoss(usize),
    Reorder,
    OriginalBeforeReceipt { partial_flight: bool },
    AckEvidence { new_sack: bool },
    FreshHead { delayed: bool, new_data: bool, feedback: bool },
}
impl Case {
    fn holds_until_rto(self) -> bool {
        matches!(self, Self::OriginalBeforeReceipt { .. } | Self::AckEvidence { .. } | Self::FreshHead { .. })
    }
}

fn middle(local: u16, remote: u16, recovery: bool) -> Conn {
    // The selected parity middle profile in flow::Leg::new, with the
    // synthetic link's 1335-byte TCP MSS (timestamp options still count).
    Conn::new(ConnConfig {
        local_port: local,
        remote_port: remote,
        mss: 1335,
        congestion: CongestionKind::Bbr1,
        nodelay: false,
        linux_parity: true,
        send_buf_max: 64 << 20,
        recv_buf_max: 64 << 20,
        enable_sack: true,
        enable_timestamps: true,
        pacing: true,
        middle_ack2_linux: true,
        middle_sack_compress: true,
        middle_sack_linux: true,
        middle_sack_no_reregister: true,
        middle_paws_disordered_ack: true,
        native_owner_turn: true,
        middle_recovery: recovery,
        native_bounded_pacing: true,
        native_pace_quantum_mss: 32,
        native_feedback_mode: 0,
        native_pace_ceiling: Some(62_500_000),
        bbr_initial_pacing_rate: Some(75_000_000),
        mtu_probing: MtuProbing::Off,
        ..ConnConfig::default()
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Evidence {
    Ordinary,
    OldNetworkCopy,
    OldAck,
    NewSackTail,
}
enum Event {
    Receipt { p: Segment, held_retry: bool },
    Wire { from: usize, p: Segment, head_round: usize, kind: Evidence },
}
fn stage(f: Frto) -> &'static str {
    match f { Frto::Off=>"Off", Frto::First{..}=>"First", Frto::Second{..}=>"Second" }
}
#[derive(Debug)]
struct AckProof {
    at_ms: u128,
    old: bool,
    new_sack_bytes: usize,
    frto_before: &'static str,
    frto_after: &'static str,
    new_loss_bytes_on_ack: u64,
    no_local_receipt_pending: bool,
    retransmit_preconditions_met: bool,
    emitted_retry: bool,
}
#[derive(Default,Debug,Clone,Copy)]
struct Trial {
    enabled: bool,
    lose_extra: bool,
    repeat_sack: bool,
    late_sack: bool,
    defer_grant: bool,
    continuous: bool,
    keep_reo: bool,
    cross_ack: bool,
}
#[derive(Default)]
struct Fresh {
    trial: Trial,
    lost_at_n: u64,
    dropped_extra: bool,
    h1: Option<u128>,
    n_seq: Option<u32>,
    n_send: Option<u128>,
    n_sack: Option<u128>,
    missed_n_acks: usize,
    next_head: Option<u128>,
    original_rto: Option<u128>,
    marks: Vec<Mark>,
}
#[derive(Debug)]
struct Mark {
    at: u128,
    via: &'static str,
    f_rto: &'static str,
    no_local_pending: bool,
    ready: bool,
    rto_deadline: Option<u128>,
    n_sacked: bool,
}
struct Lab {
    c: [Conn; 2],
    q: Vec<(Instant, Event)>,
    case: Case,
    start: Option<u32>,
    head_end: u32,
    end: u32,
    offered: Instant,
    received: Vec<u8>,
    old_ack: Option<Segment>,
    held_head: Option<(Segment, usize)>,
    held_tail: Vec<Segment>,
    first_rto: Option<Instant>,
    rto_times: Vec<u128>,
    entries: Vec<(LossState, Frto, u32, u32)>,
    head_tx: Vec<u128>,
    rx_head_round: usize,
    head_drop: usize,
    cover_drop: usize,
    cover_rounds_dropped: Vec<usize>,
    ack_only_witness: bool,
    ooo_behind_head: usize,
    rx_head_ms: Option<u128>,
    una_head_ms: Option<u128>,
    late_duplicate: usize,
    retry_receipt: Option<Instant>,
    advance_before_receipt: Option<(u128, bool)>,
    held_still_inert: bool,
    ack_evidence: Vec<AckProof>,
    fresh: Fresh,
    repair_fallback_checks: usize,
}
impl Lab {
    fn new(case: Case) -> Self {
        Self::with_recovery(case,false)
    }
    fn with_recovery(case: Case,recovery: bool) -> Self {
        freeze();
        let mut s = Self {
            c: [middle(TX_PORT, RX_PORT,recovery), middle(RX_PORT, TX_PORT,false)],
            q: Vec::new(), case, start: None, head_end: 0, end: 0, offered: test_now(),
            received: Vec::new(), old_ack: None, held_head: None, held_tail: Vec::new(),
            first_rto: None, rto_times: Vec::new(), entries:Vec::new(), head_tx: Vec::new(), rx_head_round: 0,
            head_drop: 0, cover_drop: 0, cover_rounds_dropped: Vec::new(),
            ack_only_witness: false, ooo_behind_head: 0, rx_head_ms: None, una_head_ms: None,
            late_duplicate: 0, retry_receipt: None, advance_before_receipt: None,
            held_still_inert: false, ack_evidence: Vec::new(), fresh: Fresh::default(), repair_fallback_checks:0,
        };
        let syn = s.c[UP].connect();
        s.output(UP, syn);
        s.drive(|s| s.c.iter().all(|c| c.state() == State::Established) && s.q.is_empty());
        assert!(s.c.iter().all(|c| c.ts_ok && c.sack_ok && c.cfg.native_owner_turn));
        // Take a clean same-connection RTT sample at the actual link delay.
        // No loss rule is active; retain the peer's real advancing ACK.
        let warm = vec![0xf9; s.c[DOWN].send_mss()];
        s.offer(&warm);
        s.drive(|s| s.done(warm.len()));
        assert_eq!(s.received, warm);
        assert!(s.old_ack.is_some());
        s.received.clear();
        s
    }
    fn tx_edge(&self) -> u32 { self.c[DOWN].send_buf.as_ref().unwrap().una() }
    fn rx_edge(&self) -> u32 { self.c[UP].recv_buf.as_ref().unwrap().nxt() }
    fn at_ms(&self, at: Instant) -> u128 {at.saturating_duration_since(self.offered).as_millis()}
    fn ms(&self) -> u128 {self.at_ms(test_now())}
    fn no_local_pending(&self) -> bool {
        self.c[DOWN].score.native_pending()==0 && !self.q.iter().any(|(_,e)| matches!(e,Event::Receipt { .. }))
    }
    fn head_marked(&self) -> bool {
        self.start.is_some_and(|h| self.c[DOWN].score.next_lost(self.c[DOWN].send_mss() as u32)
            .is_some_and(|(seq,len,_)| h.wrapping_sub(seq)<len))
    }
    fn head(&self, p: &Segment) -> bool {
        self.start.is_some_and(|h| h.wrapping_sub(p.seq) < p.payload.len() as u32)
    }
    fn best_ready(&self) -> bool {
        let c=&self.c[DOWN];
        let Some((seq,_,_))=c.score.next_lost(c.send_mss() as u32) else { return false };
        let now=test_now();
        // Read only; calling pace_ready would consume/refresh pacing state.
        let pace=c.pace_rate().map_or(true, |r| c.pace_credit +
            r as f64 * now.saturating_duration_since(c.pace_stamp).as_secs_f64() > 0.);
        let una=self.tx_edge();
        c.snd_wnd!=0 && (seq==una || seq_before(seq,una.wrapping_add(c.snd_wnd))) &&
            c.in_flight()<c.cc.cwnd() && c.score.native_pending()==0 &&
            c.native_credit>0 && !c.native_edt_tail.is_some_and(|t| t>now) && pace
    }
    fn put_wire(&mut self, from: usize, p: Segment, delay: Duration, head_round: usize, kind: Evidence) {
        self.q.push((test_now()+delay, Event::Wire { from, p, head_round, kind }));
    }
    fn output(&mut self, from: usize, out: Vec<Vec<u8>>) {
        for bytes in out {
            let p=parse(&bytes);
            if !p.payload.is_empty() {
                assert_eq!(from,DOWN);
                assert!(!seq_before_eq(p.seq.wrapping_add(p.payload.len() as u32),self.tx_edge()),
                    "newly generated packet came entirely below current UNA");
                let held_retry=self.head(&p) && self.first_rto.is_some() &&
                    matches!(self.case,Case::OriginalBeforeReceipt { .. }) && self.retry_receipt.is_none();
                let delay=if held_retry {Duration::from_millis(610)} else {Duration::from_micros(100)};
                let at=test_now()+delay;
                if held_retry {self.retry_receipt=Some(at);}
                self.q.push((at,Event::Receipt { p, held_retry }));
            } else {
                if from==UP && self.start.is_some() && p.has_flag(flags::ACK) &&
                    !seq_before(p.ack,self.head_end) {
                    if let Case::CoverAckLoss(groups)=self.case {
                        assert!(self.rx_head_round>0);
                        if self.rx_head_round<=groups {
                            self.cover_drop+=1;
                            if self.cover_rounds_dropped.last()!=Some(&self.rx_head_round) {
                                self.cover_rounds_dropped.push(self.rx_head_round);
                            }
                            self.ack_only_witness|=self.tx_edge()==self.start.unwrap() &&
                                !seq_before(self.rx_edge(),self.head_end);
                            continue;
                        }
                    }
                }
                if from==UP && matches!(self.case,Case::FreshHead { feedback:false,.. }) &&
                    self.fresh.n_seq.is_some_and(|n| seq_before(p.ack,self.end) &&
                        get_sack_blocks(&p.options).iter().any(|b| seq_before_eq(b.left,n) && seq_before_eq(self.end,b.right))) {
                    self.fresh.missed_n_acks+=1;
                    continue;
                }
                if from == UP && self.fresh.n_seq.is_some_and(|n|
                    get_sack_blocks(&p.options).iter().any(|b| seq_before_eq(b.left,n) && seq_after(b.right,n)))
                {
                    if self.fresh.trial.late_sack {
                        self.put_wire(from,p,ONEWAY+Duration::from_millis(1400),0,Evidence::Ordinary);
                        continue;
                    }
                    if self.fresh.trial.repeat_sack {
                        self.put_wire(from,p.clone(),ONEWAY+Duration::from_millis(10),0,Evidence::Ordinary);
                    }
                }
                self.put_wire(from,p,ONEWAY,0,Evidence::Ordinary);
            }
        }
    }
    fn offer(&mut self, bytes: &[u8]) {
        self.c[DOWN].begin_native_turn();
        let (n,p)=self.c[DOWN].write(bytes);
        assert_eq!(n,bytes.len());
        self.c[DOWN].note_native_source_dry();
        self.output(DOWN,p);
    }
    fn done(&self, bytes: usize) -> bool {
        self.received.len()==bytes && self.q.is_empty() &&
            self.c[DOWN].send_buf.as_ref().is_some_and(|b| b.pending()==0 && b.unacked()==0) &&
            self.c[DOWN].score.native_pending()==0 && self.c[DOWN].rto_deadline.is_none()
    }
    fn receipt(&mut self, p: Segment, held_retry: bool) {
        let n=p.payload.len() as u32;
        let una=self.tx_edge();
        let was_pending=self.c[DOWN].score.is_native_pending(p.seq,n);
        let stale=seq_before_eq(p.seq.wrapping_add(n),una);
        let before=self.c[DOWN].rto_deadline;
        let b=self.c[DOWN].score.native_pending();
        let now=test_now();
        self.c[DOWN].native_admit_at(p.seq,n,now,None);
        if was_pending {
            assert!(!self.c[DOWN].score.is_native_pending(p.seq,n));
            assert_eq!(self.c[DOWN].score.native_pending(),b-n);
        }
        if held_retry && stale {
            assert!(!was_pending);
            assert_eq!(self.c[DOWN].rto_deadline,before);
            assert_eq!(self.c[DOWN].score.native_pending(),b);
            assert_eq!(self.tx_edge(),una);
            self.held_still_inert=true;
        }
        if self.fresh.n_seq==Some(p.seq) && was_pending {
            assert!(self.fresh.n_send.is_none());
            self.fresh.n_send=Some(self.ms());
        }
        let mut round=0;
        if self.head(&p) {
            self.head_tx.push(self.ms());
            round=self.head_tx.len();
            if let Case::HeadUntil(end)=self.case {
                if self.ms()<end {self.head_drop+=1;return;}
            }
            if let Case::HeadLoss(n)=self.case {
                if round<=n {self.head_drop+=1;return;}
            }
            if self.case.holds_until_rto() && self.first_rto.is_none() {
                if round==1 {self.held_head=Some((p,round));}
                return;
            }
            if let Case::FreshHead {delayed,..}=self.case {
                if self.first_rto.is_some() && self.fresh.h1.is_none() {
                    // Actual normal native submit precedes either path
                    // drop or delay. No hidden local retransmission queue.
                    self.fresh.h1=Some(self.ms());
                    if delayed {
                        let extra=if self.fresh.trial.cross_ack { 500 } else { 900 };
                        self.put_wire(DOWN,p,ONEWAY+Duration::from_millis(extra),round,Evidence::Ordinary);
                    }
                    return;
                }
                if self.fresh.h1.is_some() && self.fresh.next_head.is_none() {
                    self.fresh.next_head=Some(self.ms());
                    if self.fresh.trial.lose_extra {
                        self.fresh.dropped_extra=true;
                        return;
                    }
                }
            }
            if matches!(self.case,Case::Reorder) && round==1 {
                self.put_wire(DOWN,p.clone(),ONEWAY+Duration::from_millis(45),round,Evidence::Ordinary);
                self.put_wire(DOWN,p,ONEWAY+Duration::from_millis(1700),round,Evidence::OldNetworkCopy);
                return;
            }
        } else if self.start.is_some() && self.case.holds_until_rto() && self.first_rto.is_none() {
            self.held_tail.push(p);
            return;
        }
        // For the F-RTO comparison the recovery DATA is already submitted
        // at the normal native receipt time. Hold it on the virtual path,
        // not in the local queue; a genuine peer ACK can come back first.
        let path_delay=if round!=0 && matches!(self.case,Case::AckEvidence { .. }) {
            ONEWAY+Duration::from_millis(610)
        } else {ONEWAY};
        self.put_wire(DOWN,p,path_delay,round,Evidence::Ordinary);
    }
    fn timer(&mut self, at: usize) {
        let old=self.c[at].stats.timeouts;
        let before=(self.c[at].ca,self.c[at].score.sacked_bytes());
        let c=&self.c[at];let now=test_now();
        let fallback=c.rto_deadline;
        let waves=c.recovery_counts[6];
        let only_probe=c.recovery_probe.and_then(|p|p.due).is_some_and(|t|t<=now)
            && fallback.is_some_and(|t|t>now)
            && [c.reo_deadline,c.pto_deadline,c.pace_deadline,c.native_resume].iter().all(|d|d.is_none_or(|t|t>now));
        self.c[at].begin_native_turn();
        let out=self.c[at].tick();
        if only_probe && self.c[at].recovery_counts[6]>waves {
            assert_eq!(self.c[at].rto_deadline,fallback,"an extra wave alone must not move ordinary RTO");
            self.repair_fallback_checks+=1;
        }
        if at==DOWN && self.start.is_some() && self.c[at].stats.timeouts>old {
            self.rto_times.push(self.ms());
            let c=&self.c[at];
            self.entries.push((before.0,c.frto,before.1,c.cc.cwnd().saturating_sub(c.in_flight())));
            if self.first_rto.is_none() {
                self.first_rto=Some(test_now());
                let held=self.held_head.take();
                let tails=std::mem::take(&mut self.held_tail);
                match self.case {
                    Case::OriginalBeforeReceipt { .. } => {
                        let (p,round)=held.expect("original DATA already admitted before RTO");
                        self.put_wire(DOWN,p,Duration::from_millis(15),round,Evidence::Ordinary);
                        for p in tails {
                            self.put_wire(DOWN,p,Duration::from_millis(850),0,Evidence::Ordinary);
                        }
                    }
                    Case::FreshHead { .. } => {
                        let _=held.expect("oldest original admitted before first timeout");
                        assert!(self.fresh.trial.keep_reo || !tails.is_empty());
                        for p in tails {
                            self.put_wire(DOWN,p,ONEWAY,0,Evidence::NewSackTail);
                        }
                    }
                    Case::AckEvidence { new_sack } => {
                        let _=held.expect("the first actual head was withheld");
                        assert!(!tails.is_empty());
                        if !new_sack {
                            let p=self.old_ack.clone().expect("warm ACK");
                            assert_eq!(Some(p.ack),self.start);
                            self.put_wire(UP,p,2*ONEWAY,0,Evidence::OldAck);
                        }
                        for p in tails {
                            let delay=if new_sack {ONEWAY} else {Duration::from_millis(910)};
                            let label=if new_sack {Evidence::NewSackTail} else {Evidence::Ordinary};
                            self.put_wire(DOWN,p,delay,0,label);
                        }
                    }
                    _ => {}
                }
            }
        }
        self.output(at,out);
    }
    fn input(&mut self, from: usize, p: Segment, round: usize, kind: Evidence) {
        let to=1-from;
        let n_ack=from==UP && self.fresh.n_seq.is_some_and(|n| self.fresh.n_sack.is_none() &&
            !seq_before(p.ack,self.start.unwrap()) && seq_before(p.ack,self.end) &&
            get_sack_blocks(&p.options).iter().any(|b| seq_before_eq(b.left,n) && seq_before_eq(self.end,b.right)));
        let old_tx=if self.start.is_some() {Some(self.tx_edge())} else {None};
        let old_rx=if self.start.is_some() {Some(self.rx_edge())} else {None};
        let frto=self.c[DOWN].frto;
        let sacked=self.c[DOWN].score.sacked_bytes();
        let lost=self.c[DOWN].score.rate().lost();
        let tx_nxt=self.c[DOWN].send_buf.as_ref().map(|b| b.nxt());
        // The only bytes held on the test path are existing outgoing Conn
        // frames. Every test input is a segment that Conn actually emitted.
        if to==UP && round>0 {self.rx_head_round=self.rx_head_round.max(round);}
        if to==UP && kind==Evidence::OldNetworkCopy {
            if old_rx.is_some_and(|edge| seq_before_eq(p.seq.wrapping_add(p.payload.len() as u32),edge)) {
                self.late_duplicate+=1;
            }
        }
        let retained_before=self.c[UP].recv_buf.as_ref().map_or(0, |r| r.retained_progress());
        if self.start.is_none() && from==UP && p.has_flag(flags::ACK) &&
            !p.has_flag(flags::SYN) && self.c[DOWN].state()==State::Established {
            self.old_ack=Some(p.clone());
        }
        let ack_on_same_pending_head=self.start.is_some() && from==UP &&
            self.first_rto.is_some() && old_tx==self.start && p.has_flag(flags::ACK) && p.payload.is_empty();
        if n_ack && self.fresh.trial.defer_grant {
            self.c[to].begin_native_ack_turn(&p);
        } else {
            self.c[to].begin_native_turn();
        }
        let out=if self.c[to].state()==State::Closed && p.has_flag(flags::SYN) && !p.has_flag(flags::ACK) {
            self.c[to].accept_syn(&p)
        } else { self.c[to].handle_segment(&p) };
        if n_ack && self.fresh.n_seq.is_some_and(|n| self.c[DOWN].score.sacked_at(n)) {
            self.fresh.n_sack=Some(self.ms());
            self.fresh.lost_at_n=self.c[DOWN].score.rate().lost()-lost;
        }
        if self.start.is_some() {
            let rx=self.rx_edge();
            let tx=self.tx_edge();
            if to==UP && old_rx==self.start && old_rx==Some(rx) {
                let r=self.c[UP].recv_buf.as_ref().unwrap();
                if r.m0_ooo().0>0 {
                    self.ooo_behind_head+=r.retained_progress().saturating_sub(retained_before) as usize;
                }
            }
            assert!(seq_before_eq(old_tx.unwrap(),tx) && seq_before_eq(old_rx.unwrap(),rx));
            if self.rx_head_ms.is_none() && !seq_before(rx,self.head_end) {self.rx_head_ms=Some(self.ms());}
            if self.una_head_ms.is_none() && !seq_before(tx,self.head_end) {self.una_head_ms=Some(self.ms());}
            if from==UP && self.retry_receipt.is_some_and(|due| test_now()<due) &&
               seq_before(old_tx.unwrap(),tx) && self.advance_before_receipt.is_none() {
                self.advance_before_receipt=Some((self.ms(),tx==self.end));
            }
            if ack_on_same_pending_head && matches!(self.case,Case::AckEvidence { .. }) {
                let new_sacked=(self.c[DOWN].score.sacked_bytes().saturating_sub(sacked)) as usize;
                if kind==Evidence::OldAck || new_sacked!=0 {
                    let emitted_retry=out.iter().any(|w| {
                        let s=parse(w);
                        !s.payload.is_empty() && tx_nxt.is_some_and(|n| seq_before(s.seq,n))
                    });
                    let no_local=self.c[DOWN].score.native_pending()==0 &&
                        !self.q.iter().any(|(_,e)| matches!(e,Event::Receipt { .. }));
                    self.ack_evidence.push(AckProof {
                        at_ms:self.ms(),old:kind==Evidence::OldAck,new_sack_bytes:new_sacked,
                        frto_before:stage(frto),frto_after:stage(self.c[DOWN].frto),
                        new_loss_bytes_on_ack:self.c[DOWN].score.rate().lost().saturating_sub(lost) as u64,
                        no_local_receipt_pending:no_local,
                        retransmit_preconditions_met:no_local && self.best_ready(),
                        emitted_retry,
                    });
                }
            }
        }
        self.output(to,out);
        if to==UP {
            self.received.extend(read_all(&mut self.c[UP]));
            let more=self.c[UP].take_outgoing();
            self.output(UP,more);
        }
    }
    fn step(&mut self) -> bool {
        let event=self.q.iter().enumerate().min_by_key(|(_,e)| e.0)
            .map(|(i,(t,_))| (i,*t));
        let timer=self.c.iter().enumerate().filter_map(|(i,c)| c.next_deadline().map(|t|(i,t)))
            .min_by_key(|(_,t)| *t);
        let event_first=event.is_some_and(|(_,e)| timer.map_or(true,|(_,t)| e<=t));
        let Some((i,t))=(if event_first {event} else {timer}) else {return false};
        advance(t.saturating_duration_since(test_now()));
        let track=matches!(self.case,Case::FreshHead { .. }) && self.fresh.h1.is_some();
        let before=track && self.head_marked();
        let via=if event_first { match &self.q[i].1 {
            Event::Receipt { .. }=>"receipt",Event::Wire {from:UP,..}=>"ACK",
            Event::Wire { .. }=>"DATA",
        }} else if self.c[i].reo_deadline.is_some_and(|t|t<=test_now()) {"REO"} else {"timer"};
        if event_first {
            match self.q.remove(i).1 {
                Event::Receipt { p,held_retry } => self.receipt(p,held_retry),
                Event::Wire { from,p,head_round,kind } => self.input(from,p,head_round,kind),
            }
        } else {self.timer(i);}
        if track && !before && self.head_marked() {
            let m=Mark {at:self.ms(),via,f_rto:stage(self.c[DOWN].frto),
                no_local_pending:self.no_local_pending(),ready:self.no_local_pending()&&self.best_ready(),
                rto_deadline:self.c[DOWN].rto_deadline.map(|t| self.at_ms(t)),
                n_sacked:self.fresh.n_sack.is_some()};
            eprintln!("M0_CONN_FRESH_MARK at_ms={} via={} frto={} local_pending={} ready={} rto_deadline_ms={:?} n_sacked={}",
                m.at,m.via,m.f_rto,!m.no_local_pending,m.ready,m.rto_deadline,m.n_sacked);
            self.fresh.marks.push(m);
        }
        true
    }
    fn drive(&mut self, done: impl Fn(&Self)->bool) {
        for _ in 0..8192 {
            if done(self) {return;}
            assert!(self.ms()<180_000 && self.step(),
                "unsettled {:?} pending={} rtos={:?} queue={} received={} snd={:?} rcv={:?}",
                self.case,self.c[DOWN].score.native_pending(),self.rto_times,self.q.len(),self.received.len(),
                self.c[DOWN].state(),self.c[UP].state());
        }
        panic!("deadline made no bounded progress: {:?}",self.case);
    }
    fn run(case: Case, segments: usize) -> Self {
        Self::profile(case,segments,false)
    }
    fn profile(case: Case, segments: usize, first: bool) -> Self {
        Self::recovery(case,segments,first,false)
    }
    fn recovery(case: Case, segments: usize, first: bool, recovery: bool) -> Self {
        let mut s=Self::with_recovery(case,recovery);
        s.c[DOWN].cfg.middle_head_repair=first;
        let mss=s.c[DOWN].send_mss();
        let payload: Vec<u8>=(0..segments*mss).map(|i| ((i*17+i/31)%251) as u8).collect();
        let head=s.tx_edge();
        assert_eq!(s.rx_edge(),head);
        s.start=Some(head);s.head_end=head.wrapping_add(mss as u32);
        s.end=head.wrapping_add(payload.len() as u32);
        s.offered=test_now();
        s.offer(&payload);
        s.drive(|s| s.done(payload.len()));
        assert_eq!(s.received,payload,"application bytes exact, in order, exactly once");
        assert_eq!(s.tx_edge(),s.end);assert_eq!(s.rx_edge(),s.end);
        assert!(s.c[DOWN].score.is_empty());
        assert!(s.c.iter().all(|c| c.state()==State::Established && !c.abnormal_end()));
        if recovery {
            let c=&s.c[DOWN];
            assert!(c.recovery_first_bytes>=payload.len() as u64);
            assert!(c.recovery_extra_bytes<=c.recovery_first_bytes/10);
            assert!(c.recovery_probe.is_none(),"cumulative completion must retire the alarm");
        }
        eprintln!("M0_CONN_CONTROL case={case:?} elapsed_ms={} receipt_head_ms={:?} rtos_ms={:?} rx_head_ms={:?} una_head_ms={:?} drop_data={} drop_cover={} cover_rounds={:?} ooo_bytes_at_head={} old_duplicate={} progress_before_receipt={:?} stale_receipt_inert={} ack_evidence={:?}",
            s.ms(),s.head_tx,s.rto_times,s.rx_head_ms,s.una_head_ms,s.head_drop,s.cover_drop,s.cover_rounds_dropped,
            s.ooo_behind_head,s.late_duplicate,s.advance_before_receipt,s.held_still_inert,s.ack_evidence);
        s
    }
}

#[test]
fn clean_and_reordered_data_keep_exact_stream() {
    let clean=Lab::run(Case::Clear,8);
    assert!(clean.rto_times.is_empty());
    assert_eq!(clean.head_tx.len(),1);
    let reorder=Lab::run(Case::Reorder,8);
    assert!(reorder.ooo_behind_head>0 && reorder.late_duplicate==1);
}

#[test]
fn repeated_oldest_data_loss_with_real_later_sack() {
    for n in [1,2,3,5,6] {
        let s=Lab::run(Case::HeadLoss(n),8);
        assert_eq!(s.head_drop,n);
        assert!(s.ooo_behind_head>0 && s.head_tx.len()>n);
        assert!(s.rx_head_ms.unwrap()<s.una_head_ms.unwrap());
    }
}

#[test]
fn repeat_covering_ack_loss_by_peer_delivery_round_not_packet() {
    for n in [1,2,3,5,6] {
        let s=Lab::run(Case::CoverAckLoss(n),8);
        assert_eq!(s.cover_rounds_dropped,(1..=n).collect::<Vec<_>>());
        assert!(s.ack_only_witness && s.head_drop==0);
        assert!(s.rx_head_ms.unwrap()<s.una_head_ms.unwrap());
    }
}

#[test]
fn original_ack_advances_before_native_retry_receipt() {
    for partial_flight in [false,true] {
        let s=Lab::run(Case::OriginalBeforeReceipt {partial_flight},if partial_flight {2}else{1});
        assert!(!s.rto_times.is_empty());
        assert_eq!(s.advance_before_receipt.map(|v| v.1),Some(!partial_flight));
        assert!(s.held_still_inert);
    }
}

#[test]
fn post_rto_old_dup_ack_vs_real_first_delivery_sack() {
    let old=Lab::run(Case::AckEvidence {new_sack:false},8);
    let new=Lab::run(Case::AckEvidence {new_sack:true},8);
    for (lab,old,first_delivery) in [(&old,true,false),(&new,false,true)] {
        // Require the clean contrast without assuming how F-RTO ought to
        // respond to it. Always report the actual loss/credit/phase result.
        let proof=lab.ack_evidence.iter().find(|e| e.old==old && (e.new_sack_bytes>0)==first_delivery
            && e.frto_before=="First" && e.no_local_receipt_pending)
            .expect("evidence came through real F-RTO First without a local native backlog");
        assert!(lab.head_tx.iter().any(|&ms| lab.rto_times[0]<=ms && ms<proof.at_ms));
        eprintln!("M0_CONN_FRTO_EVIDENCE old={old} at_ms={} new_sack_bytes={} callback_lost_bytes={} phase={}->{} local_pending={} preconditions_met={} emitted_retry={}",
            proof.at_ms,proof.new_sack_bytes,proof.new_loss_bytes_on_ack,proof.frto_before,
            proof.frto_after,!proof.no_local_receipt_pending,proof.retransmit_preconditions_met,proof.emitted_retry);
    }
}


fn fresh_tail_after_first_rto(delayed:bool,new_data:bool,feedback:bool) -> Lab {
    fresh_trial(delayed,new_data,feedback,Trial::default())
}
fn fresh_trial(delayed:bool,new_data:bool,feedback:bool,trial:Trial) -> Lab {
    let case=Case::FreshHead {delayed,new_data,feedback};
    let mut s=Lab::new(case);
    s.c[DOWN].cfg.middle_head_repair=trial.enabled;
    s.c[DOWN].cfg.rack_keep_reo_window=trial.keep_reo;
    s.fresh.trial=trial;
    let mss=s.c[DOWN].send_mss();
    let mut data:Vec<u8>=(0..8*mss).map(|i| ((i*17+i/19)%251) as u8).collect();
    let head=s.tx_edge();
    assert_eq!(s.rx_edge(),head);
    s.start=Some(head);
    s.head_end=head.wrapping_add(mss as u32);
    s.end=head.wrapping_add(data.len() as u32);
    s.offered=test_now();
    s.offer(&data);
    if trial.keep_reo {
        // Arrange *old* delivery so its ACK lands just after the real
        // timeout. N will be closer to the retry than the retained REO
        // window, exercising the timer rather than the ACK shortcut.
        s.drive(|s| s.c[DOWN].tlp_end.is_some() && s.no_local_pending());
        let due=s.c[DOWN].rto_deadline.unwrap()+Duration::from_millis(25);
        let delay=due.duration_since(test_now())-ONEWAY;
        for p in std::mem::take(&mut s.held_tail) {
            s.put_wire(DOWN,p,delay,0,Evidence::NewSackTail);
        }
    }
    s.drive(|s| s.fresh.h1.is_some() && s.c[DOWN].score.sacked_bytes() as usize>=7*mss &&
        s.c[DOWN].score.lost_bytes()==0 && s.no_local_pending());
    assert_eq!(s.tx_edge(),head);
    assert!(matches!(s.c[DOWN].frto,Frto::First { .. }));
    s.fresh.original_rto=s.c[DOWN].rto_deadline.map(|t|s.at_ms(t));
    if new_data {
        let n=vec![0xfd;mss];
        s.fresh.n_seq=Some(s.end);
        s.end=s.end.wrapping_add(mss as u32);
        data.extend_from_slice(&n);
        s.offer(&n);
        if trial.continuous {
            // A real backlog once the first post-timeout segment is admitted.
            // Count N itself even if the flight has grown beyond it.
            s.drive(|s| s.fresh.n_send.is_some());
            let tail=vec![0xae;32*mss];
            s.offer(&tail);
            data.extend_from_slice(&tail);
        }
    }
    s.drive(|s| s.done(data.len()));
    assert_eq!(s.received,data);
    // s.end bounds N for matching its SACK even with data queued behind
    // it. Final cumulative edges must cover the whole offered stream.
    let final_end=head.wrapping_add(data.len() as u32);
    assert_eq!(s.tx_edge(),final_end);
    assert_eq!(s.rx_edge(),final_end);
    assert!(s.c[DOWN].score.is_empty());
    if new_data {
        assert!(s.fresh.n_send.unwrap()>s.fresh.h1.unwrap());
        if feedback {assert!(s.fresh.n_sack.is_some());}
        else {assert!(s.fresh.n_sack.is_none() && s.fresh.missed_n_acks>0);}
    }
    eprintln!("M0_HEAD_REPAIR trial={trial:?} counts={:?} undos={} fresh_lost={} head_times={:?}",
        s.c[DOWN].head_repair_counts,s.c[DOWN].stats.undos,s.fresh.lost_at_n,s.head_tx);
    eprintln!("M0_CONN_FRESH case={case:?} h1_ms={:?} n_admit_ms={:?} n_sack_ms={:?} suppressed_n_acks={} real_head_retry_ms={:?} rto_original_ms={:?} rtos_ms={:?} rx_head_ms={:?} una_head_ms={:?} marks={:?}",
        s.fresh.h1,s.fresh.n_send,s.fresh.n_sack,s.fresh.missed_n_acks,s.fresh.next_head,s.fresh.original_rto,
        s.rto_times,s.rx_head_ms,s.una_head_ms,s.fresh.marks);
    s
}

#[test]
fn fresh_sack_from_real_post_rto_data_against_dropped_head() {
    fresh_tail_after_first_rto(false,true,true);
}
#[test]
fn fresh_sack_from_real_post_rto_data_against_delayed_head() {
    fresh_tail_after_first_rto(true,true,true);
}
#[test]
fn suppress_post_rto_new_data_sack_but_not_cumulative_recovery() {
    fresh_tail_after_first_rto(false,true,false);
}
#[test]
fn post_rto_old_tail_sack_without_new_data_control() {
    fresh_tail_after_first_rto(false,false,false);
}

#[test]
fn head_repair_real_later_sack_vs_no_proof() {
    let on=Trial{enabled:true,..Trial::default()};
    let b=fresh_tail_after_first_rto(false,true,true);
    let x=fresh_trial(false,true,true,on);
    assert_eq!(b.fresh.next_head,b.fresh.original_rto);
    assert!(b.fresh.marks.iter().any(|m|m.ready && m.f_rto=="First"));
    assert_eq!(x.c[DOWN].head_repair_counts,[1,1,1,1]);
    assert_eq!(x.fresh.lost_at_n,1323);
    assert!(x.fresh.next_head.unwrap().abs_diff(x.fresh.n_sack.unwrap())<=1);
    assert!(b.rx_head_ms.unwrap()>=x.rx_head_ms.unwrap()+1500);
    assert_eq!(x.rto_times.len(),1);
    for y in [fresh_trial(false,false,false,on),fresh_trial(false,true,false,on)] {
        assert_eq!(y.c[DOWN].head_repair_counts,[1,0,0,0]);
        assert_eq!(y.fresh.next_head,y.fresh.original_rto);
        assert_eq!(y.rx_head_ms,b.rx_head_ms);
    }
}

#[test]
fn head_repair_delayed_duplicate_or_ack_in_flight_is_bounded() {
    for cross_ack in [false,true] {
        let x=fresh_trial(true,true,true,Trial{enabled:true,repeat_sack:true,cross_ack,..Trial::default()});
        assert_eq!(x.c[DOWN].head_repair_counts,[1,1,1,1]);
        assert_eq!(x.head_tx.len(),3);
        assert_eq!(x.c[DOWN].stats.undos,0);
        assert_eq!(x.rto_times.len(),1);
        assert!(x.rx_head_ms.unwrap()<=3102);
    }
}

#[test]
fn head_repair_double_loss_and_late_evidence_keep_fallback() {
    for late_sack in [false,true] {
        let x=fresh_trial(false,true,true,Trial{enabled:true,lose_extra:!late_sack,late_sack,..Trial::default()});
        assert_eq!(x.fresh.dropped_extra,!late_sack);
        assert_eq!(x.c[DOWN].head_repair_counts[3],u64::from(!late_sack));
        assert_eq!(x.rto_times.len(),2);
        assert_eq!(x.rto_times[1],x.fresh.original_rto.unwrap());
        assert_eq!(x.head_tx.last().copied(),x.fresh.original_rto);
    }
}

#[test]
fn head_repair_respects_real_native_grant_and_backlog() {
    for flags in [Trial{defer_grant:true,..Trial::default()},
                  Trial{keep_reo:true,..Trial::default()},
                  Trial{continuous:true,..Trial::default()}] {
        let x=fresh_trial(false,true,true,Trial{enabled:true,..flags});
        assert_eq!(x.c[DOWN].head_repair_counts,[1,1,1,1]);
        assert!(x.fresh.next_head.unwrap()<x.fresh.original_rto.unwrap());
        if flags.keep_reo {
            assert_eq!(x.fresh.lost_at_n,0);
            assert!(x.fresh.next_head.unwrap()>x.fresh.n_sack.unwrap());
        }
        assert_eq!(x.rto_times.len(),1);
    }
}

#[test]
fn qualify_recovery_timeout_before_changing_a_deadline() {
    for case in [Case::HeadLoss(3),Case::HeadLoss(5),Case::HeadUntil(2500),
                 Case::HeadUntil(3000),Case::HeadUntil(5000),Case::CoverAckLoss(5)] {
        let s=Lab::profile(case,8,true);
        let (ca,frto,sack,free)=s.entries[0];
        eprintln!("M0_CA_ENTRY case={case:?} ca={ca:?} after={frto:?} sacked={sack} spare_cwnd={free} tx={:?} rx={:?} una={:?} counters={:?}",
            s.head_tx,s.rx_head_ms,s.una_head_ms,s.c[DOWN].head_repair_counts);
        if matches!(case,Case::CoverAckLoss(_)) {
            assert_eq!(ca,LossState::Open);
            assert!(matches!(frto,Frto::First{..}));
            assert!(s.ack_only_witness && s.rx_head_ms.unwrap()<s.rto_times[0]);
            assert_eq!(s.c[DOWN].head_repair_counts,[1,0,0,0]);
        } else {
            assert_eq!(ca,LossState::Recovery);
            assert_eq!(frto,Frto::Off);
            assert!(sack>0 && s.head_tx[1]<s.rto_times[0]);
            assert_eq!(s.c[DOWN].head_repair_counts,[0;4]);
            assert_eq!(s.entries[1].0,LossState::Loss);
        }
    }
}

fn recovery_pair(case: Case, segments:usize) -> (Lab,Lab) {
    let b=Lab::recovery(case,segments,false,false);
    let c=Lab::recovery(case,segments,false,true);
    assert_eq!(b.received,c.received);
    assert_eq!(c.c[DOWN].head_repair_counts,[0;4]);
    let cc=&c.c[DOWN];
    eprintln!("M0_RECOVERY_PAIR case={case:?} segments={segments} rx={:?}->{:?} head={:?}->{:?} rtos={:?}->{:?} counts={:?} first={} extra={} fallback_checks={}",
        b.rx_head_ms,c.rx_head_ms,b.head_tx,c.head_tx,b.rto_times,c.rto_times,cc.recovery_counts,cc.recovery_first_bytes,cc.recovery_extra_bytes,c.repair_fallback_checks);
    (b,c)
}

// A small flight cannot fund a full-MSS redundant copy under the
// integrated 10% budget. Keep exact delivery even through repeated loss.
#[test]
fn recovery_small_flight_respects_budget() {
    for case in [Case::HeadLoss(3),Case::HeadLoss(5),Case::HeadUntil(5000)] {
        let (_,c)=recovery_pair(case,8);
        assert_eq!(c.c[DOWN].recovery_extra_bytes,0);
        assert_eq!(c.c[DOWN].recovery_counts[6],0);
        assert!(c.ooo_behind_head>0);
    }
}

// A longer stream supplies the actual admission budget. Do not assert
// Mode1's obsolete exact timer sequence: the unified policy can repair
// before RTO and may consume actual new SACK delivery at the RTO.
#[test]
fn recovery_repeated_head_loss_preserves_exact_stream() {
    for n in [3,5] {
        let (b,c)=recovery_pair(Case::HeadLoss(n),128);
        assert_eq!(c.head_drop,n);
        assert!(c.ooo_behind_head>0 && c.head_tx.len()>n);
        assert!(c.rx_head_ms.unwrap()<c.una_head_ms.unwrap());
        // The loss count is fixed, while the exact timing is recorded.
        assert_eq!(b.head_drop,c.head_drop);
    }
}

#[test]
fn recovery_fixed_time_loss_uses_extra_repair_and_keeps_fallback() {
    let mut checked=0;
    let mut generated=0;
    let mut waves=0;
    for t in [2500,3000,5000] {
        let (_,c)=recovery_pair(Case::HeadUntil(t),128);
        assert!(c.rx_head_ms.unwrap()>=t+ONEWAY.as_millis());
        assert!(c.ooo_behind_head>0);
        checked+=c.repair_fallback_checks;
        generated+=c.c[DOWN].recovery_extra_bytes;
        waves+=c.c[DOWN].recovery_counts[6];
    }
    assert!(generated>0 && waves>=2,"the integrated policy must exercise repeated extra repair");
    assert!(checked>0,"at least one isolated repair alarm must preserve the ordinary RTO");
}

#[test]
fn recovery_ignores_clean_and_covering_ack_only_loss() {
    for case in [Case::Clear,Case::Reorder,Case::CoverAckLoss(5)] {
        let (b,c)=recovery_pair(case,8);
        assert_eq!(c.c[DOWN].recovery_extra_bytes,0);
        assert_eq!(c.c[DOWN].recovery_counts[6],0);
        assert_eq!(c.head_tx,b.head_tx);
        assert_eq!(c.rto_times,b.rto_times);
        assert_eq!(c.rx_head_ms,b.rx_head_ms);
        assert_eq!(c.una_head_ms,b.una_head_ms);
    }
}
