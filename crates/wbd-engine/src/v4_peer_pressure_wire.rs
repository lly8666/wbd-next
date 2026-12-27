//! Optional, negotiated peer-service hints carried ONLY in the already
//! authenticated LegacyHealth opaque suffix. No socket, timer, owner, RNG,
//! TLS feature change, ordinary Health side effect, or TCP ACK authority.
//! Caller must validate the current active AEAD/replay owner BEFORE ingest.
pub(crate) const MAX_SUFFIX: usize = 64; // excludes unchanged Health's first 10 bytes
pub(crate) const HEALTH_ONLY_OVERHEAD: usize = 22; // WBC4 8 + TLV 4 + Health 10
const MAGIC: &[u8; 8] = b"WBDPRSR1";
const VERSION: u8 = 1;
const HEADER: usize = 12; // magic, version, type, total length, reserved
const HELLO_LEN: usize = 28;
const PROOF_LEN: usize = 44;
const REPORT_LEN: usize = 64;
const REPORT_DATA_BYTES_VALID: u8 = 1;
const REPORT_DEMAND: u8 = 2;
const REPORT_FLAGS: u8 = REPORT_DATA_BYTES_VALID | REPORT_DEMAND;
const MAX_NEGOTIATION_OPPORTUNITIES: u8 = 9;
pub(crate) const UNKNOWN_AGE_MS: u16 = u16::MAX;
pub(crate) type Nonce = [u8; 16];

/// Cumulative weighted mailbox-dequeue work and parser-valid processed
/// Middle DATA work bytes are observations, including repeats, not app
/// delivery or TCP ACK. None means no owner DATA byte observation.
/// sample_ms is only the last interval: after a report-sequence gap
/// reset a rate baseline; never divide cumulative deltas by this interval.
/// Refusals are interval delta (early+hard), saturating at u16. Queue,
/// capacity and observed peak use base-normalized shared seats, not a total
/// that includes borrowed elastic reserve. Peak and age are observed lower
/// bounds, not exact intra-window maxima/FIFO age.
/// UNKNOWN_AGE_MS explicitly means unavailable. Demand is receiver-observed
/// activity/backlog only, never a remote-delivery claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PeerPressureReport {
    pub(crate) consumed_work: u64,
    pub(crate) completed_bytes: Option<u64>,
    pub(crate) demand: bool,
    pub(crate) queued: u16,
    pub(crate) capacity: u16,
    pub(crate) refused_delta: u16,
    pub(crate) observed_peak_depth: u16,
    pub(crate) sample_ms: u16,
    pub(crate) oldest_age_lower_bound_ms: u16,
}
impl PeerPressureReport {
    fn valid(self) -> bool {
        self.capacity != 0 && self.queued <= self.observed_peak_depth
            && self.observed_peak_depth <= self.capacity && (1..=10_000).contains(&self.sample_ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    Hello { nonce: Nonce },
    Echo { nonce: Nonce, echo: Nonce },
    Confirm { nonce: Nonce, echo: Nonce },
    Report { echo: Nonce, seq: u64, metrics: PeerPressureReport },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decode {
    /// Existing random padding or unknown extension. Not a protocol error.
    Opaque,
    /// Known header with malformed body. Discard only this extension;
    /// the enclosing independently valid Health must keep old semantics.
    Malformed,
    Known(Message),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Encoded {
    bytes: [u8; MAX_SUFFIX],
    len: u8,
}
impl Encoded {
    pub(crate) fn as_slice(&self) -> &[u8] { &self.bytes[..usize::from(self.len)] }

    /// If the extension cannot fit, retain the original Health and skip
    /// this extension. Caller separately budgets existing Quality TLVs.
    pub(crate) fn fits(&self, payload_budget: usize, other_tlv_bytes: usize) -> bool {
        HEALTH_ONLY_OVERHEAD.saturating_add(usize::from(self.len))
            .saturating_add(other_tlv_bytes) <= payload_budget.min(512)
    }
}

fn valid_nonce(n: Nonce) -> bool { n != [0; 16] }
fn get_nonce(b: &[u8], at: usize) -> Nonce {
    b[at..at + 16].try_into().unwrap() // after exact length validation
}
fn get64(b: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(b[at..at + 8].try_into().unwrap())
}
fn get16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}
fn put16(b: &mut [u8], at: usize, value: u16) {
    b[at..at + 2].copy_from_slice(&value.to_be_bytes())
}
fn put64(b: &mut [u8], at: usize, value: u64) {
    b[at..at + 8].copy_from_slice(&value.to_be_bytes())
}
impl Message {
    pub(crate) fn encode(self) -> Option<Encoded> {
        let mut bytes = [0; MAX_SUFFIX];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8] = VERSION;
        let (kind, len) = match self {
            Self::Hello { nonce } if valid_nonce(nonce) => {
                bytes[HEADER..28].copy_from_slice(&nonce);
                (1, HELLO_LEN)
            }
            Self::Echo { nonce, echo } | Self::Confirm { nonce, echo }
                if valid_nonce(nonce) && valid_nonce(echo) && nonce != echo =>
            {
                bytes[HEADER..28].copy_from_slice(&nonce);
                bytes[28..44].copy_from_slice(&echo);
                let kind = if matches!(self, Self::Echo { .. }) { 2 } else { 3 };
                (kind, PROOF_LEN)
            }
            Self::Report { echo, seq, metrics }
                if valid_nonce(echo) && seq != 0 && metrics.valid() =>
            {
                bytes[HEADER..28].copy_from_slice(&echo);
                put64(&mut bytes, 28, seq);
                put64(&mut bytes, 36, metrics.consumed_work);
                if let Some(completed) = metrics.completed_bytes {
                    put64(&mut bytes, 44, completed);
                    bytes[11] |= REPORT_DATA_BYTES_VALID;
                }
                if metrics.demand { bytes[11] |= REPORT_DEMAND; }
                put16(&mut bytes, 52, metrics.queued);
                put16(&mut bytes, 54, metrics.capacity);
                put16(&mut bytes, 56, metrics.refused_delta);
                put16(&mut bytes, 58, metrics.observed_peak_depth);
                put16(&mut bytes, 60, metrics.sample_ms);
                put16(&mut bytes, 62, metrics.oldest_age_lower_bound_ms);
                (4, REPORT_LEN)
            }
            _ => return None,
        };
        bytes[9] = kind;
        bytes[10] = len as u8;
        Some(Encoded { bytes, len: len as u8 })
    }
}

pub(crate) fn decode_suffix(b: &[u8]) -> Decode {
    if !b.starts_with(MAGIC) { return Decode::Opaque; }
    if b.len() < HEADER || b.len() > MAX_SUFFIX { return Decode::Malformed; }
    // An unsupported version is not authority to negotiate or reject Health.
    if b[8] != VERSION { return Decode::Opaque; }
    if usize::from(b[10]) != b.len() { return Decode::Malformed; }
    if b[9] == 4 {
        if b[11] & !REPORT_FLAGS != 0 { return Decode::Malformed; }
    } else if b[11] != 0 { return Decode::Malformed; }
    let value = match (b[9], b.len()) {
        (1, HELLO_LEN) => Message::Hello { nonce: get_nonce(b, 12) },
        (2, PROOF_LEN) => Message::Echo { nonce: get_nonce(b, 12), echo: get_nonce(b, 28) },
        (3, PROOF_LEN) => Message::Confirm { nonce: get_nonce(b, 12), echo: get_nonce(b, 28) },
        (4, REPORT_LEN) => Message::Report {
            echo: get_nonce(b, 12),
            seq: get64(b, 28),
            metrics: PeerPressureReport {
                consumed_work: get64(b, 36),
                completed_bytes: if b[11] & REPORT_DATA_BYTES_VALID != 0 {
                    Some(get64(b, 44))
                } else {
                    // Invalid/unknown must have canonical zero wire bytes.
                    if get64(b, 44) != 0 { return Decode::Malformed; }
                    None
                },
                demand: b[11] & REPORT_DEMAND != 0,
                queued: get16(b, 52), capacity: get16(b, 54),
                refused_delta: get16(b, 56), observed_peak_depth: get16(b, 58),
                sample_ms: get16(b, 60), oldest_age_lower_bound_ms: get16(b, 62),
            },
        },
        _ => return Decode::Malformed,
    };
    if value.encode().is_some() { Decode::Known(value) } else { Decode::Malformed }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Inbound {
    Ignored,
    Negotiation,
    Report { seq: u64, metrics: PeerPressureReport },
}

/// One state for one logical session, per direction report sequence.
/// Generation is a LOCAL owner identifier, NOT compared to remote IDs.
/// For Game bind this to the shared live group, not individual lane PN;
/// all active lanes call the SAME state. Caller excludes candidate/retiring
/// credentials and old generations before calling. A new group/Normal owner
/// constructs a new state with a fresh, nonzero cryptographic random nonce.
/// A Game lane rekey preserves this state if the authenticated group survives.
pub(crate) struct Negotiation {
    generation: u64,
    local: Nonce,
    peer: Option<Nonce>,
    echoed: bool,
    confirm_received: bool,
    confirm_copied: bool,
    confirm_repeat_due: bool,
    attempts: u8,
    issued: Option<Message>,
    last_report: Option<(u64, PeerPressureReport)>,
    next_report_seq: u64,
}
impl Negotiation {
    /// No RNG dependency here: caller must supply unpredictable nonce.
    /// Entropy failure disables the extension, never legacy Health.
    pub(crate) fn new(generation: u64, local: Nonce) -> Option<Self> {
        if generation == 0 || !valid_nonce(local) { return None; }
        Some(Self {
            generation, local, peer: None, echoed: false,
            confirm_received: false, confirm_copied: false,
            confirm_repeat_due: false, attempts: 0, issued: None, last_report: None, next_report_seq: 1,
        })
    }
    pub(crate) fn active(&self, generation: u64) -> bool {
        generation == self.generation && self.peer.is_some() && self.echoed
            && self.confirm_received && self.confirm_copied
    }

    /// Called ONLY when an existing authentic Health send is already due.
    /// Neither this function nor a received message schedules another packet.
    /// Caller may additionally limit to existing cold receipts + <=2 later
    /// ordinary Health opportunities. Attempts are bounded even on failure.
    pub(crate) fn next_negotiation(&mut self, generation: u64) -> Option<Message> {
        if generation != self.generation || self.attempts >= MAX_NEGOTIATION_OPPORTUNITIES
            || self.issued.is_some()
            || (self.active(generation) && !self.confirm_repeat_due) { return None; }
        self.attempts += 1;
        let message = match self.peer {
            None => Message::Hello { nonce: self.local },
            Some(peer) if !self.echoed => Message::Echo { nonce: self.local, echo: peer },
            Some(peer) => Message::Confirm { nonce: self.local, echo: peer },
        };
        self.issued = Some(message);
        Some(message)
    }

    /// Settle exactly the issued negotiation message, once. Positive means
    /// definite actual original M4 copy; failed/uncertain/inadequate budget
    /// passes false. Clear on any actual disposition so retry can proceed.
    /// If the caller forgets settlement, capability stalls fail-open.
    pub(crate) fn on_send_result(&mut self, generation: u64, message: Message, copied: bool) -> bool {
        if generation != self.generation || self.issued != Some(message) { return false; }
        self.issued = None;
        if copied {
            if let Message::Confirm { nonce, echo } = message {
                if nonce == self.local && Some(echo) == self.peer && self.echoed {
                    self.confirm_copied = true;
                    self.confirm_repeat_due = false;
                }
            }
        }
        true
    }
    pub(crate) fn on_definite_copy(&mut self, generation: u64, message: Message) -> bool {
        self.on_send_result(generation, message, true)
    }

    /// Strictly after current-lane AEAD + replay acceptance and active owner
    /// check, never raw TCP ACK, unverified padding, candidate or retired RX.
    /// Decoding an opaque/malformed extension must never fail legacy Health.
    pub(crate) fn ingest(&mut self, generation: u64, suffix: &[u8]) -> Inbound {
        if generation != self.generation { return Inbound::Ignored; }
        let Decode::Known(message) = decode_suffix(suffix) else { return Inbound::Ignored; };
        match message {
            Message::Hello { nonce } => {
                if nonce == self.local || self.peer.is_some_and(|old| old != nonce) {
                    return Inbound::Ignored;
                }
                self.peer = Some(nonce);
                // A HELLO alone is never activation or an ACK.
                Inbound::Negotiation
            }
            Message::Echo { nonce, echo } | Message::Confirm { nonce, echo } => {
                if echo != self.local || nonce == self.local
                    || (self.echoed && self.peer.is_some_and(|old| old != nonce)) {
                    return Inbound::Ignored;
                }
                // Only an exact echoed local challenge proves capability.
                self.peer = Some(nonce);
                self.echoed = true;
                if matches!(message, Message::Confirm { .. }) {
                    self.confirm_received = true;
                    // If our previous Confirm was lost, repeat only on the
                    // next existing Health opportunity; never unbounded.
                    self.confirm_repeat_due = true;
                }
                Inbound::Negotiation
            }
            Message::Report { echo, seq, metrics } => {
                if !self.active(generation) || echo != self.local
                    || self.last_report.is_some_and(|(old, prior)| seq <= old
                        || metrics.consumed_work < prior.consumed_work
                        || matches!((metrics.completed_bytes, prior.completed_bytes),
                            (Some(new),Some(old)) if new<old)) {
                    return Inbound::Ignored;
                }
                self.last_report = Some((seq, metrics));
                self.confirm_repeat_due = false; // peer demonstrably active
                Inbound::Report { seq, metrics }
            }
        }
    }

    /// Called at a caller-owned coalesced report opportunity, only once
    /// negotiated. Reserve a monotonic report sequence, never recycle it on
    /// failed driver copy. This is NOT a PN, DATA attempt, ACK or credit.
    pub(crate) fn next_report(&mut self, generation: u64, metrics: PeerPressureReport)
        -> Option<Message>
    {
        if !self.active(generation) || !metrics.valid() { return None; }
        let peer = self.peer?;
        let seq = self.next_report_seq;
        self.next_report_seq = seq.checked_add(1)?;
        Some(Message::Report { echo: peer, seq, metrics })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Nonce = [0xa1; 16];
    const B: Nonce = [0xb2; 16];
    fn metrics(work: u64) -> PeerPressureReport {
        PeerPressureReport { consumed_work: work, completed_bytes: Some(work * 1024),
            demand: true, queued: 6, capacity: 32, refused_delta: 3,
            observed_peak_depth: 16, sample_ms: 100,
            oldest_age_lower_bound_ms: UNKNOWN_AGE_MS }
    }
    fn deliver(dst: &mut Negotiation, generation: u64, message: Message) -> Inbound {
        dst.ingest(generation, message.encode().unwrap().as_slice())
    }
    fn pass(src: &mut Negotiation, dst: &mut Negotiation, generation: u64) -> Message {
        let m = src.next_negotiation(generation).unwrap();
        src.on_definite_copy(generation, m);
        assert_eq!(deliver(dst, generation, m), Inbound::Negotiation);
        m
    }
    fn established(generation: u64) -> (Negotiation, Negotiation) {
        let (mut a, mut b) = (Negotiation::new(generation, A).unwrap(), Negotiation::new(generation, B).unwrap());
        assert!(matches!(pass(&mut a, &mut b, generation), Message::Hello { .. }));
        assert!(matches!(pass(&mut b, &mut a, generation), Message::Echo { .. }));
        assert!(!a.active(generation) && !b.active(generation));
        assert!(matches!(pass(&mut a, &mut b, generation), Message::Confirm { .. }));
        assert!(!a.active(generation) && !b.active(generation));
        assert!(matches!(pass(&mut b, &mut a, generation), Message::Confirm { .. }));
        assert!(a.active(generation) && b.active(generation));
        (a,b)
    }
    #[test]
    fn exact_suffix_wire_layout_and_legacy_budget() {
        for (m, n) in [
            (Message::Hello { nonce:A }, 28),
            (Message::Echo { nonce:A, echo:B }, 44),
            (Message::Confirm { nonce:A, echo:B }, 44),
            (Message::Report { echo:B, seq:1, metrics:metrics(7) }, 64),
        ] {
            let w = m.encode().unwrap();
            assert_eq!(w.as_slice().len(), n);
            assert_eq!(decode_suffix(w.as_slice()), Decode::Known(m));
            assert!(w.fits(22+n,0));
            assert!(!w.fits(21+n,0));
            assert!(w.fits(512,68));
            // Old parser's documented Health rule: bytes[0..10]
            // fixed; extension is ignored as opaque suffix, not Quality.
            let mut old_health = vec![1,0];
            old_health.extend_from_slice(&42u64.to_be_bytes());
            old_health.extend_from_slice(w.as_slice());
            assert!((10..=74).contains(&old_health.len()));
            assert_eq!(&old_health[..10], &[1,0,0,0,0,0,0,0,0,42]);
        }
    }
    #[test]
    fn mixed_old_peer_never_activates_and_attempts_stop() {
        let mut n = Negotiation::new(10,A).unwrap();
        for _ in 0..MAX_NEGOTIATION_OPPORTUNITIES {
            let m = n.next_negotiation(10).unwrap();
            n.on_definite_copy(10,m); // old receiver ignores it
            assert_eq!(n.ingest(10,&[0x7e;64]), Inbound::Ignored);
            assert!(!n.active(10));
            assert!(n.next_report(10,metrics(1)).is_none());
        }
        assert!(n.next_negotiation(10).is_none());
        assert!(n.next_negotiation(9).is_none());
        assert_eq!(n.ingest(10,b""),Inbound::Ignored);
    }
    #[test]
    fn malformed_and_wrong_nonce_are_not_authority() {
        assert!(Negotiation::new(0,A).is_none());
        assert!(Negotiation::new(1,[0;16]).is_none());
        let mut n=Negotiation::new(1,A).unwrap();
        let w=Message::Hello{nonce:B}.encode().unwrap();
        for at in 0..w.as_slice().len() {
            assert!(!matches!(decode_suffix(&w.as_slice()[..at]),Decode::Known(_)));
        }
        let mut bad=w.as_slice().to_vec();bad[11]=1;
        assert_eq!(decode_suffix(&bad),Decode::Malformed);
        let mut future=w.as_slice().to_vec();future[8]=2;
        assert_eq!(decode_suffix(&future),Decode::Opaque);
        assert_eq!(n.ingest(1,&bad),Inbound::Ignored);
        assert_eq!(deliver(&mut n,1,Message::Confirm{nonce:B,echo:[0xcc;16]}),Inbound::Ignored);
        assert_eq!(deliver(&mut n,1,Message::Hello{nonce:A}),Inbound::Ignored);
        assert_eq!(deliver(&mut n,1,Message::Hello{nonce:B}),Inbound::Negotiation);
        assert!(!n.active(1));
        assert_eq!(deliver(&mut n,1,Message::Report{echo:A,seq:1,metrics:metrics(1)}),Inbound::Ignored);
    }
    #[test]
    fn real_confirm_copy_required_and_lost_confirm_can_retry() {
        let (mut a, mut b)=(Negotiation::new(2,A).unwrap(),Negotiation::new(2,B).unwrap());
        pass(&mut a,&mut b,2);pass(&mut b,&mut a,2);
        let confirm=a.next_negotiation(2).unwrap(); // pretend uncertain, not copied
        assert!(a.on_send_result(2,confirm,false));
        assert!(!a.on_definite_copy(2,confirm)); // late duplicate receipt
        assert!(!a.active(2));
        assert_eq!(deliver(&mut b,2,confirm),Inbound::Negotiation);
        pass(&mut b,&mut a,2);
        assert!(!a.active(2)); // even received peer confirm doesn't mint M4 copy
        pass(&mut a,&mut b,2);
        assert!(a.active(2) && b.active(2));
    }
    #[test]
    fn generations_are_local_not_a_shared_wire_id() {
        let mut a=Negotiation::new(7,A).unwrap();
        let mut b=Negotiation::new(4099,B).unwrap();
        let send=|src:&mut Negotiation, sg:u64, dst:&mut Negotiation, dg:u64| {
            let msg=src.next_negotiation(sg).unwrap();
            assert!(src.on_definite_copy(sg,msg));
            assert_eq!(deliver(dst,dg,msg),Inbound::Negotiation);
        };
        send(&mut a,7,&mut b,4099);send(&mut b,4099,&mut a,7);
        send(&mut a,7,&mut b,4099);send(&mut b,4099,&mut a,7);
        assert!(a.active(7)&&b.active(4099));
        let report=a.next_report(7,metrics(1)).unwrap();
        assert_eq!(deliver(&mut b,4099,report),Inbound::Report{seq:1,metrics:metrics(1)});
    }
    #[test]
    fn report_replay_reorder_and_same_group_lanes_share_sequence() {
        let (mut a, mut b)=established(7);
        let one=a.next_report(7,metrics(100)).unwrap();
        let two=a.next_report(7,metrics(120)).unwrap();
        assert_eq!(deliver(&mut b,7,two),Inbound::Report{seq:2,metrics:metrics(120)});
        // Same logical group, alternate physical lane or M4 duplicate.
        assert_eq!(deliver(&mut b,7,two),Inbound::Ignored);
        assert_eq!(deliver(&mut b,7,one),Inbound::Ignored);
        let rollback=Message::Report{echo:B,seq:3,metrics:metrics(119)};
        assert_eq!(deliver(&mut b,7,rollback),Inbound::Ignored);
        assert_eq!(deliver(&mut b,6,Message::Report{echo:B,seq:4,metrics:metrics(130)}),Inbound::Ignored);
        // A new group with new challenge rejects old, even if numeric seq is high.
        let mut new=Negotiation::new(8,[0x88;16]).unwrap();
        assert_eq!(deliver(&mut new,8,two),Inbound::Ignored);
        assert_eq!(deliver(&mut b,7,Message::Confirm{nonce:[0x44;16],echo:B}),Inbound::Ignored);
    }
    #[test]
    fn report_flags_and_unknown_bytes_are_canonical() {
        let mut m=metrics(9);m.completed_bytes=None;m.demand=false;
        let original=Message::Report{echo:B,seq:1,metrics:m};
        let wire=original.encode().unwrap();
        assert_eq!(wire.as_slice()[11],0);
        assert_eq!(decode_suffix(wire.as_slice()),Decode::Known(original));
        let mut forged=wire.as_slice().to_vec();forged[51]=1;
        assert_eq!(decode_suffix(&forged),Decode::Malformed);
        let mut unknown=wire.as_slice().to_vec();unknown[11]=4;
        assert_eq!(decode_suffix(&unknown),Decode::Malformed);
        let (mut a,mut b)=established(3);
        let first=a.next_report(3,metrics(8)).unwrap();
        let second=a.next_report(3,m).unwrap();
        assert!(matches!(deliver(&mut b,3,first),Inbound::Report{..}));
        assert!(matches!(deliver(&mut b,3,second),Inbound::Report{..}));
    }
    #[test]
    fn malformed_report_never_encodes() {
        let mut m=metrics(1);m.queued=33;
        assert!(Message::Report{echo:B,seq:1,metrics:m}.encode().is_none());
        assert!(Message::Report{echo:B,seq:0,metrics:metrics(1)}.encode().is_none());
    }
}
