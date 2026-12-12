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
    CoverAckLoss(usize),
    Reorder,
    OriginalBeforeReceipt { partial_flight: bool },
    AckEvidence { new_sack: bool },
}
impl Case {
    fn holds_until_rto(self) -> bool {
        matches!(self, Self::OriginalBeforeReceipt { .. } | Self::AckEvidence { .. })
    }
}

fn middle(local: u16, remote: u16) -> Conn {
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
}
impl Lab {
    fn new(case: Case) -> Self {
        freeze();
        let mut s = Self {
            c: [middle(TX_PORT, RX_PORT), middle(RX_PORT, TX_PORT)],
            q: Vec::new(), case, start: None, head_end: 0, end: 0, offered: test_now(),
            received: Vec::new(), old_ack: None, held_head: None, held_tail: Vec::new(),
            first_rto: None, rto_times: Vec::new(), head_tx: Vec::new(), rx_head_round: 0,
            head_drop: 0, cover_drop: 0, cover_rounds_dropped: Vec::new(),
            ack_only_witness: false, ooo_behind_head: 0, rx_head_ms: None, una_head_ms: None,
            late_duplicate: 0, retry_receipt: None, advance_before_receipt: None,
            held_still_inert: false, ack_evidence: Vec::new(),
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
    fn ms(&self) -> u128 { test_now().saturating_duration_since(self.offered).as_millis() }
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
        let mut round=0;
        if self.head(&p) {
            self.head_tx.push(self.ms());
            round=self.head_tx.len();
            if let Case::HeadLoss(n)=self.case {
                if round<=n {self.head_drop+=1;return;}
            }
            if self.case.holds_until_rto() && self.first_rto.is_none() {
                if round==1 {self.held_head=Some((p,round));}
                return;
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
        self.c[at].begin_native_turn();
        let out=self.c[at].tick();
        if at==DOWN && self.start.is_some() && self.c[at].stats.timeouts>old {
            self.rto_times.push(self.ms());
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
        self.c[to].begin_native_turn();
        let out=if self.c[to].state()==State::Closed && p.has_flag(flags::SYN) && !p.has_flag(flags::ACK) {
            self.c[to].accept_syn(&p)
        } else { self.c[to].handle_segment(&p) };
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
        if event_first {
            match self.q.remove(i).1 {
                Event::Receipt { p,held_retry } => self.receipt(p,held_retry),
                Event::Wire { from,p,head_round,kind } => self.input(from,p,head_round,kind),
            }
        } else {self.timer(i);}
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
        let mut s=Self::new(case);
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
