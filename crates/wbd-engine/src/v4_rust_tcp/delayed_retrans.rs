//! H3299 optional, owner-local delayed copies of actually accepted Middle retransmissions.
//! No rate/credit/expiry gate. Original TCP admission/receipts and actual
//! carrier sends remain caller-owned.
use std::{collections::{VecDeque,HashMap,hash_map::RandomState},hash::BuildHasher,time::{Duration,Instant}};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) enum SourceKind{
    #[default] Other,
    Original,
    Retx,
    Extra,
}
// H3302 private generated Middle retransmission identity, zero wire
// growth. Never apply to Local/authorized private raw TCP or any untrusted
// pre-authentication frame. Inner IPv4 atomic ID and TCP urgent pointer
// are zero on this product's generated Middle DATA; URG is not set.
// The private signature uses the three non-AE reserved header bits.
// Older Middle parser ignores these bits, and the unused urgent pointer;
// this does not modify a standard external/kernel TCP leg. Each physical
// source still receives an independent ordinary outer authenticated PN
// and FEC source identity. The receiver restores exact original bytes
// before forwarding the first source to its normal checked admission.
const PAIR_TAG:u8=0x0e;
const PAIR_LIMIT:usize=32_768;
const PAIR_TTL:Duration=Duration::from_secs(2);

#[inline]
fn read_word(ip:&[u8],i:usize)->u16{u16::from_be_bytes([ip[i],ip[i+1]])}
#[inline]
fn put_word(ip:&mut [u8],i:usize,value:u16){ip[i..i+2].copy_from_slice(&value.to_be_bytes());}

// Cheap ordinary fast-path test before acquiring any shared owner lock.
// A positive result is NOT validation or receipt.
#[inline]
pub(crate) fn pair_tagged(ip:&[u8])->bool{
    ip.len()>40&&ip[0]==0x45&&ip[9]==6&&(ip[32]&PAIR_TAG)==PAIR_TAG
}
fn pair_shape(ip:&[u8])->Option<u16>{
    if ip.len()>u16::MAX as usize||ip.len()<=40||ip[0]!=0x45||
       ip[1]&0xfc!=0||read_word(ip,2) as usize!=ip.len()||
       read_word(ip,6)!=0x4000||ip[8]!=64||ip[9]!=6||
       read_word(ip,20)==0||read_word(ip,22)==0||
       // ACK with payload, optional PSH/ECE/CWR, and no URG/SYN/FIN/RST.
       (ip[33]&0x37)!=0x10{return None}
    let tcp_h=usize::from(ip[32]>>4)*4;
    if !(20..=60).contains(&tcp_h)||20+tcp_h>=ip.len(){return None}
    Some((ip.len()-20-tcp_h) as u16)
}
// RFC1624 checksum update of an existing verified word. Carry folding
// and complement preserve the zero-valued checksum representation.
fn update_checksum(check:u16,old:u16,new:u16)->u16{
    let mut n=u32::from(!check)+u32::from(!old)+u32::from(new);
    while n>>16!=0{n=(n&0xffff)+(n>>16);}
    !(n as u16)
}
fn rewrite_pair(ip:&mut[u8],id_hi:u16,id_lo:u16,tag:u8){
    let old_ip_id=read_word(ip,4);
    let ip_ck=update_checksum(read_word(ip,10),old_ip_id,id_hi);
    let old_tcp_flags=read_word(ip,32);
    let new_tcp_flags=(old_tcp_flags&!((PAIR_TAG as u16)<<8))|(u16::from(tag)<<8);
    let old_urgent=read_word(ip,38);
    let tcp_ck=update_checksum(update_checksum(read_word(ip,36),old_tcp_flags,new_tcp_flags),old_urgent,id_lo);
    put_word(ip,4,id_hi);put_word(ip,10,ip_ck);
    put_word(ip,32,new_tcp_flags);put_word(ip,36,tcp_ck);put_word(ip,38,id_lo);
}

pub(crate) struct PairTx{
    next:u32,marked:u64,refused:u64,exhausted:u64,
}
impl PairTx{
    pub(crate) fn new()->Self{Self{next:1,marked:0,refused:0,exhausted:0}}
    /// Mark only a locally generated original DATA retransmission BEFORE
    /// its first ordinary seal/source planning. If false, leave original
    /// unchanged, allow its ordinary send, and do not schedule an extra.
    /// Original and delayed copy retain exactly the same marked bytes.
    pub(crate) fn mark(&mut self,ip:&mut[u8])->bool{
        if self.next==0{
            self.exhausted+=1;self.refused+=1;return false
        }
        if pair_shape(ip).is_none()||(ip[32]&PAIR_TAG)!=0||read_word(ip,4)!=0||read_word(ip,38)!=0||
            !super::ipv4::pair_checksums_valid(ip){
            self.refused+=1;return false
        }
        let id=self.next;
        self.next=id.checked_add(1).unwrap_or(0);
        rewrite_pair(ip,(id>>16) as u16,id as u16,PAIR_TAG);
        self.marked+=1;
        true
    }
    pub(crate) fn has_activity(&self)->bool{self.marked!=0||self.refused!=0}
    pub(crate) fn report(&self){self.report_for("unknown","unknown",0);}
    pub(crate) fn report_for(&self,carrier:&str,role:&str,generation:u64){
        eprintln!("H3302_PAIR_TX_STOP marked={} refused={} exhausted={} next_id={} carrier={} role={} generation={}",self.marked,self.refused,self.exhausted,self.next,carrier,role,generation);
    }
}

// A token is issued only by PairRx::decode over a validated candidate.
// Identity is unique nonzero monotone per logical owner. Exact scope,
// sequence, payload length, marked TCP checksum and a keyed hash over
// every byte (including AE/ECN, ACK and all options/payload) additionally
// make a mismatched/accidental pair identity fail OPEN, never suppress.
#[derive(Clone,Copy,Debug,Hash,Eq,PartialEq)]
pub(crate) struct PairKey{
    id:u32,tuple:[u8;12],seq:u32,payload_len:u16,tcp_checksum:u16,fingerprint:u64,
}
#[derive(Default)]
struct PairRxCounts{
    decoded:u64,invalid:u64,admitted:u64,suppressed:u64,rejected:u64,
    tracked:u64,capacity_fail_open:u64,expired:u64,recommit:u64,peak:usize,
}
pub(crate) struct PairRx{
    fingerprint:RandomState,committed:HashMap<PairKey,Instant>,
    order:VecDeque<(PairKey,Instant)>,counts:PairRxCounts,last_time:Option<Instant>,
}
impl PairRx{
    // Create once per authenticated logical owner, NOT per Game lane.
    // No table allocation until the first accepted marked DATA.
    pub(crate) fn new()->Self{
        Self{fingerprint:RandomState::new(),committed:HashMap::new(),order:VecDeque::new(),counts:PairRxCounts::default(),last_time:None}
    }
    /// Caller already selected authenticated, non-private Middle DATA,
    /// not ordinary raw/TUN. Validate before mutation. Restore original
    /// IP/TCP bytes and checksums without altering the AE bit/ECN.
    pub(crate) fn decode(&mut self,ip:&mut[u8])->Option<PairKey>{
        if !pair_tagged(ip){return None}
        let payload_len=match pair_shape(ip){
            Some(n)=>n,None=>{self.counts.invalid+=1;return None}
        };
        let id=(u32::from(read_word(ip,4))<<16)|u32::from(read_word(ip,38));
        if id==0||!super::ipv4::pair_checksums_valid(ip){
            self.counts.invalid+=1;return None
        }
        let key=PairKey{id,tuple:ip[12..24].try_into().unwrap(),
            seq:u32::from_be_bytes(ip[24..28].try_into().unwrap()),payload_len,
            tcp_checksum:read_word(ip,36),fingerprint:self.fingerprint.hash_one(&*ip)};
        rewrite_pair(ip,0,0,0);
        self.counts.decoded+=1;
        Some(key)
    }
    // Lane callbacks may capture their monotonic timestamp before locking.
    // Effective receipt time never moves backward inside the shared table.
    fn table_time(&mut self,now:Instant)->Instant{
        let now=self.last_time.map_or(now,|previous|previous.max(now));self.last_time=Some(now);now
    }
    fn expire(&mut self,now:Instant){
        while let Some(&(key,at))=self.order.front(){
            if now.saturating_duration_since(at)<PAIR_TTL{break}
            self.order.pop_front();
            if self.committed.remove(&key).is_some(){self.counts.expired+=1;}
        }
    }
    /// Suppress only a previously successful non-evictable admission.
    /// Caller must serialize decode/seen/actual attempt/commit across
    /// all concurrent lanes (tagged packet path only).
    pub(crate) fn seen(&mut self,key:PairKey,now:Instant)->bool{
        let now=self.table_time(now);self.expire(now);
        if self.committed.contains_key(&key){self.counts.suppressed+=1;true}else{false}
    }
    /// Positive original Middle admission, NOT authenticated arrival,
    /// staging offer, or attempted/uncertain mailbox handoff.
    pub(crate) fn commit(&mut self,key:PairKey,now:Instant){
        let now=self.table_time(now);self.expire(now);self.counts.admitted+=1;
        if self.committed.contains_key(&key){self.counts.recommit+=1;return}
        // Bounded fail-open. If exhausted, admit the valid packet but
        // do not pretend it is known; a future copy reaches ordinary TCP.
        if self.committed.len()>=PAIR_LIMIT{
            self.counts.capacity_fail_open+=1;return
        }
        self.committed.insert(key,now);
        self.order.push_back((key,now));
        self.counts.tracked+=1;
        self.counts.peak=self.counts.peak.max(self.committed.len());
    }
    /// A decoded, uncommitted packet failed actual admission. Nothing to
    /// retain or suppress; the other physical copy can repair it.
    pub(crate) fn reject(&mut self){self.counts.rejected+=1;}
    pub(crate) fn has_activity(&self)->bool{self.counts.decoded!=0||self.counts.invalid!=0}
    pub(crate) fn report(&self){self.report_for("unknown","unknown",0);}
    pub(crate) fn report_for(&self,carrier:&str,role:&str,generation:u64){
        let c=&self.counts;
        eprintln!("H3302_PAIR_RX_STOP decoded={} invalid={} admitted={} suppressed={} rejected={} tracked={} capacity_fail_open={} expired={} recommit={} live={} peak={} limit={} ttl_ms={} consistent={} carrier={} role={} generation={}",
            c.decoded,c.invalid,c.admitted,c.suppressed,c.rejected,c.tracked,c.capacity_fail_open,c.expired,c.recommit,self.committed.len(),c.peak,PAIR_LIMIT,PAIR_TTL.as_millis(),
            c.decoded==c.admitted+c.suppressed+c.rejected&&c.tracked==c.expired+self.committed.len() as u64&&c.admitted==c.tracked+c.capacity_fail_open+c.recommit&&self.order.len()==self.committed.len()&&c.recommit==0,carrier,role,generation);
    }
}

const DELAY:Duration=Duration::from_millis(20);
const PACKETS:usize=512;
const BYTES:usize=1024*1024;
#[derive(Default)]
struct Counts{
    original_packets:u64,original_bytes:u64,retx_packets:u64,retx_bytes:u64, retained:u64,retained_bytes:u64,scheduled:u64,scheduled_bytes:u64,
    cap_blocked:u64,cap_blocked_bytes:u64,
    dispatch:u64,dispatch_bytes:u64,
    receipt:u64,receipt_bytes:u64,copied:u64,copied_bytes:u64,
    not_copied:u64,not_copied_bytes:u64,cleared:u64,cleared_bytes:u64,
    peak:usize,peak_bytes:usize,
    min_dispatch_delay_us:Option<u64>,max_dispatch_delay_us:u64,sum_dispatch_delay_us:u64,
}
struct Copy{
    bytes:Vec<u8>,accepted:Instant,due:Instant,
}
#[derive(Default)]
struct State{
    pending:VecDeque<Copy>,pending_bytes:usize,
    counts:Counts,
}
pub(crate) struct H3299Copies{
    state:Option<State>,allow_extra:bool,
}
impl H3299Copies{
    /// Cold sender-policy choice. A missing override follows the product
    /// scope; explicit 0 observes originals without creating extra copies.
    /// Invalid values remain fail-off and unsupported owners are unchanged.
    pub(crate) fn selected(scope:bool,default_on:bool,mode:Option<&std::ffi::OsStr>)->Self{
        if !scope{return Self::new(false)}
        match mode{
            Some(v) if v==std::ffi::OsStr::new("1")=>Self::new(true),
            Some(v) if v==std::ffi::OsStr::new("0")=>Self::observe_only(),
            None=>Self::new(default_on),
            _=>Self::new(false),
        }
    }
    pub(crate) fn new(enabled:bool)->Self{
        // VecDeque::new has no backing allocation. Disabled has no state.
        Self{state:enabled.then(State::default),allow_extra:enabled}
    }
    /// Explicit control arm: count actual originals/retransmissions, but
    /// allocate no delayed payload or queue.
    pub(crate) fn observe_only()->Self{Self{state:Some(State::default()),allow_extra:false}}
    pub(crate) fn observing(&self)->bool{self.state.is_some()}
    pub(crate) fn enabled(&self)->bool{self.allow_extra}
    pub(crate) fn pending(&self)->usize{self.state.as_ref().map_or(0,|s|s.pending.len())}
    /// Actual first copy of ordinary Middle DATA, including the original
    /// retransmission attempt, once per logical source. Do not call for an Extra.
    pub(crate) fn credit_original(&mut self,bytes:usize,_now:Instant){
        let Some(s)=self.state.as_mut()else{return};
        if bytes==0{return}
        let bytes=bytes as u64;
        s.counts.original_packets=s.counts.original_packets.saturating_add(1);
        s.counts.original_bytes=s.counts.original_bytes.saturating_add(bytes);
    }
    /// Alternative to the combined record method; only statistics.
    pub(crate) fn note_retrans_copied(&mut self,bytes:usize,_now:Instant){
        let Some(s)=self.state.as_mut()else{return};
        if bytes==0{return}
        s.counts.retx_packets=s.counts.retx_packets.saturating_add(1);
        s.counts.retx_bytes=s.counts.retx_bytes.saturating_add(bytes as u64);
    }
    pub(crate) fn record_original_copied(&mut self,kind:SourceKind,bytes:usize,now:Instant){
        if !matches!(kind,SourceKind::Original|SourceKind::Retx){return}
        self.credit_original(bytes,now);
        if kind==SourceKind::Retx{self.note_retrans_copied(bytes,now);}
    }
    /// Retain plaintext only after its original retransmission was actually
    /// copied. Caller checks enabled() before allocating/cloning plaintext.
    /// Returning false drops only the proposed extra, never original work.
    pub(crate) fn enqueue_retrans(&mut self,bytes:Vec<u8>,now:Instant)->bool{
        // A logical ID was assigned to the original before first seal.
        // Never create an unmarked old-style duplicate on a failed mark.
        if !pair_tagged(&bytes){return false}
        self.enqueue_owned(bytes,now)
    }
    fn enqueue_owned(&mut self,bytes:Vec<u8>,now:Instant)->bool{
        if !self.allow_extra{return false}
        let Some(s)=self.state.as_mut()else{return false};
        let n=bytes.len();
        s.counts.retained=s.counts.retained.saturating_add(1);
        s.counts.retained_bytes=s.counts.retained_bytes.saturating_add(n as u64);
        // Allocation bound counts actual retained capacity, not just len.
        // The caller can supply a clone with larger capacity than its bytes.
        let held=bytes.capacity();
        let due=now.checked_add(DELAY);
        if n==0||s.pending.len()>=PACKETS||held>BYTES.saturating_sub(s.pending_bytes)||
            s.pending.back().is_some_and(|p|p.accepted>now)||due.is_none(){
            s.counts.cap_blocked=s.counts.cap_blocked.saturating_add(1);
            s.counts.cap_blocked_bytes=s.counts.cap_blocked_bytes.saturating_add(n as u64);
            return false
        }
        s.pending_bytes+=held;
        s.pending.push_back(Copy{bytes,accepted:now,due:due.unwrap()});
        s.counts.scheduled=s.counts.scheduled.saturating_add(1);
        s.counts.scheduled_bytes=s.counts.scheduled_bytes.saturating_add(n as u64);
        s.counts.peak=s.counts.peak.max(s.pending.len());
        s.counts.peak_bytes=s.counts.peak_bytes.max(s.pending_bytes);
        true
    }
    /// Pop each due copy exactly once. No additional source-credit or expiry gate.
    pub(crate) fn take_due(&mut self,now:Instant)->Option<Vec<u8>>{
        if !self.allow_extra{return None}
        let s=self.state.as_mut()?;
        let p=s.pending.front()?;
        if now<p.due{return None}
        let n=p.bytes.len() as u64;
        let p=s.pending.pop_front().unwrap();
        s.pending_bytes-=p.bytes.capacity();
        s.counts.dispatch=s.counts.dispatch.saturating_add(1);
        s.counts.dispatch_bytes=s.counts.dispatch_bytes.saturating_add(n);
        let us=now.saturating_duration_since(p.accepted).as_micros().min(u128::from(u64::MAX)) as u64;
        s.counts.min_dispatch_delay_us=Some(s.counts.min_dispatch_delay_us.map_or(us,|x|x.min(us)));
        s.counts.max_dispatch_delay_us=s.counts.max_dispatch_delay_us.max(us);
        s.counts.sum_dispatch_delay_us=s.counts.sum_dispatch_delay_us.saturating_add(us);
        Some(p.bytes)
    }
    /// Integrate into existing owner waits after draining every due copy.
    /// Never request an overdue immediate wake.
    pub(crate) fn next_wake(&mut self,now:Instant)->Option<Instant>{
        if !self.allow_extra{return None}
        let s=self.state.as_mut()?;
        let p=s.pending.front()?;
        (p.due>now).then_some(p.due)
    }
    /// Report one actual Extra source receipt, separately from TCP/FEC state.
    pub(crate) fn note_extra_copied(&mut self,bytes:usize,copied:bool,_now:Instant){
        if !self.allow_extra{return}
        let Some(s)=self.state.as_mut()else{return};
        let bytes=bytes as u64;
        s.counts.receipt=s.counts.receipt.saturating_add(1);
        s.counts.receipt_bytes=s.counts.receipt_bytes.saturating_add(bytes);
        if copied{
            s.counts.copied=s.counts.copied.saturating_add(1);
            s.counts.copied_bytes=s.counts.copied_bytes.saturating_add(bytes);
        }else{
            s.counts.not_copied=s.counts.not_copied.saturating_add(1);
            s.counts.not_copied_bytes=s.counts.not_copied_bytes.saturating_add(bytes);
        }
    }
    /// Owner shutdown/handoff: do not transplant pending retransmissions
    /// into another transport epoch. Retain stats for a final report.
    pub(crate) fn clear(&mut self){
        let Some(s)=self.state.as_mut()else{return};
        s.counts.cleared=s.counts.cleared.saturating_add(s.pending.len() as u64);
        let bytes=s.pending.iter().fold(0u64,|sum,p|sum.saturating_add(p.bytes.len() as u64));
        s.counts.cleared_bytes=s.counts.cleared_bytes.saturating_add(bytes);
        s.pending.clear();
        s.pending_bytes=0;
    }
    pub(crate) fn report(&self){
        let Some(s)=self.state.as_ref()else{return};
        let c=&s.counts;
        let pending_inner_bytes=s.pending.iter().fold(0u64,|sum,p|sum.saturating_add(p.bytes.len() as u64));
        eprintln!("H3299_DELAYED_RETRANS_STOP enabled={} original_copied={} original_copied_inner_bytes={} retx_copied={} retx_copied_inner_bytes={} retained={} retained_bytes={} scheduled={} scheduled_bytes={} pending={} pending_capacity_bytes={} pending_inner_bytes={} cap_blocked={} cap_blocked_bytes={} dispatched={} dispatched_inner_bytes={} receipts={} receipt_inner_bytes={} actual_copied={} actual_copied_inner_bytes={} not_copied={} not_copied_inner_bytes={} cleared={} cleared_bytes={} limit_packets={PACKETS} limit_capacity_bytes={BYTES} peak={} peak_capacity_bytes={} min_dispatch_delay_us={} max_dispatch_delay_us={} sum_dispatch_delay_us={} retained_consistent={} scheduled_consistent={} receipt_consistent={}",
            self.allow_extra,c.original_packets,c.original_bytes,c.retx_packets,c.retx_bytes,c.retained,c.retained_bytes,c.scheduled,c.scheduled_bytes,s.pending.len(),s.pending_bytes,pending_inner_bytes,
            c.cap_blocked,c.cap_blocked_bytes,c.dispatch,c.dispatch_bytes,
            c.receipt,c.receipt_bytes,c.copied,c.copied_bytes,c.not_copied,c.not_copied_bytes,c.cleared,c.cleared_bytes,
            c.peak,c.peak_bytes,c.min_dispatch_delay_us.unwrap_or(0),c.max_dispatch_delay_us,c.sum_dispatch_delay_us,
            c.retained==c.scheduled.saturating_add(c.cap_blocked)&&c.retained_bytes==c.scheduled_bytes.saturating_add(c.cap_blocked_bytes),
            c.scheduled==c.dispatch.saturating_add(c.cleared).saturating_add(s.pending.len() as u64)
                &&c.scheduled_bytes==c.dispatch_bytes.saturating_add(c.cleared_bytes).saturating_add(pending_inner_bytes),
            c.receipt<=c.dispatch&&c.receipt_bytes<=c.dispatch_bytes&&c.receipt==c.copied.saturating_add(c.not_copied)
                &&c.receipt_bytes==c.copied_bytes.saturating_add(c.not_copied_bytes));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn h3299_delayed_retrans_due_and_real_budget_no_self_recharge(){
        // Name retained for existing test filter. No budget, even zero original
        // bytes cannot suppress a copied-retransmission plan.
        let t=Instant::now();let mut c=H3299Copies::new(true);
        assert!(c.enqueue_owned(vec![1;100],t));
        assert!(c.enqueue_owned(vec![2;100],t));
        assert_eq!(c.next_wake(t),Some(t+DELAY));
        assert!(c.take_due(t+Duration::from_micros(19_999)).is_none());
        assert_eq!(c.take_due(t+DELAY).unwrap(),vec![1;100]);
        c.note_extra_copied(100,true,t+DELAY);
        // Due entries do not request an overdue wake: caller drains them.
        assert_eq!(c.next_wake(t+DELAY),None);
        assert_eq!(c.take_due(t+Duration::from_millis(21)).unwrap(),vec![2;100]);
        c.note_extra_copied(100,false,t+Duration::from_millis(21));
        assert!(c.take_due(t+Duration::from_millis(21)).is_none());
        let s=c.state.as_ref().unwrap();
        assert_eq!((s.counts.original_bytes,s.counts.dispatch_bytes,s.counts.copied_bytes,s.counts.not_copied_bytes),(0,200,100,100));
        assert_eq!((s.counts.min_dispatch_delay_us,s.counts.max_dispatch_delay_us,s.counts.sum_dispatch_delay_us),(Some(20_000),21_000,41_000));
    }
    #[test]
    fn h3299_delayed_retrans_bounded_expire_idle_and_clear(){
        // Name retained for test filter. No expiry; late work remains due.
        let t=Instant::now();let mut c=H3299Copies::new(true);
        for _ in 0..PACKETS{assert!(c.enqueue_owned(vec![0;2048],t));}
        assert_eq!(c.pending(),PACKETS);
        assert!(!c.enqueue_owned(vec![0],t));
        assert_eq!(c.state.as_ref().unwrap().pending_bytes,BYTES);
        let later=t+Duration::from_secs(2);
        assert_eq!(c.next_wake(later),None);
        assert_eq!(c.take_due(later).unwrap().len(),2048);
        assert_eq!(c.pending(),PACKETS-1);
        assert!(c.enqueue_owned(vec![0;100],later));
        c.clear();
        assert_eq!(c.pending(),0);
        assert_eq!(c.next_wake(later),None);
        assert_eq!(c.state.as_ref().unwrap().counts.cleared,PACKETS as u64);
        assert_eq!(c.state.as_ref().unwrap().counts.dispatch,1);
    }
    #[test]
    fn h3307_delayed_sender_cold_default_and_explicit_override(){
        use std::ffi::OsStr;
        for scope in [false,true]{for default_on in [false,true]{
            for mode in [None,Some("0"),Some("1"),Some("invalid"),Some("")]{
                let c=H3299Copies::selected(scope,default_on,mode.map(OsStr::new));
                let on=scope&&match mode{None=>default_on,Some("1")=>true,_=>false};
                let observing=on||scope&&mode==Some("0");
                assert_eq!(c.enabled(),on);
                assert_eq!(c.observing(),observing);
                assert_eq!(c.pending(),0);
            }
        }}
    }
    #[test]
    fn h3299_delayed_retrans_disabled_and_capacity_not_len(){
        let t=Instant::now();let mut c=H3299Copies::new(false);
        assert!(!c.enabled());c.credit_original(1000,t);
        assert!(!c.enqueue_owned(vec![0;10],t));assert!(c.take_due(t+DELAY).is_none());
        assert_eq!(c.next_wake(t),None);c.clear();assert!(c.state.is_none());
        let mut c=H3299Copies::new(true);let mut large=Vec::with_capacity(BYTES+1);
        large.push(1);assert!(!c.enqueue_owned(large,t));assert_eq!(c.pending(),0);
        assert_eq!(SourceKind::default(),SourceKind::Other);
        let mut o=H3299Copies::observe_only();assert!(o.observing());assert!(!o.enabled());
        o.record_original_copied(SourceKind::Original,1000,t);
        o.record_original_copied(SourceKind::Retx,200,t);
        o.record_original_copied(SourceKind::Extra,50,t);
        assert!(!o.enqueue_owned(vec![0;200],t));assert_eq!(o.next_wake(t),None);
        let st=o.state.as_ref().unwrap();
        assert_eq!((st.counts.original_packets,st.counts.original_bytes,st.counts.retx_packets,st.counts.retx_bytes,st.pending.len()),(2,1200,1,200,0));
    }
}

#[cfg(test)]
pub(crate) fn pair_test_packet(payload:&[u8])->Vec<u8>{
    use super::{ipv4::{self,Tuple},pktkit::vtcp::{Segment,flags,ecn::IpEcn}};
    let tuple=Tuple{src:"10.66.0.2:41000".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
    let seg=Segment{src_port:41000,dst_port:443,seq:123456,ack:456789,window:1024,
        flags:flags::ACK|flags::PSH|flags::ECE,ae:true,payload:payload.to_vec(),..Default::default()};
    ipv4::encode(tuple,seg.marshal(),IpEcn::CE,65535).unwrap()
}
#[cfg(test)]
mod pair_tests{
    use super::*;
    #[test]
    fn h3302_pair_wire_exact_length_legacy_valid_and_restored(){
        let original=pair_test_packet(&vec![23;1335]);
        assert_eq!(original.len(),1375);
        let mut marked=original.clone();
        let mut tx=PairTx::new();
        assert!(tx.mark(&mut marked));
        assert_eq!(marked.len(),original.len());
        assert!(pair_tagged(&marked));
        assert_eq!(marked[1],original[1]);
        assert_eq!(marked[32]&1,original[32]&1);
        let legacy=super::super::ipv4::Packet::parse(&marked).unwrap().unwrap();
        assert_eq!(legacy.segment.payload,vec![23;1335]);
        assert_eq!(legacy.segment.flags,original[33]);
        assert!(legacy.segment.ae);
        assert!(super::super::ipv4::pair_checksums_valid(&marked));
        let mut rx=PairRx::new();
        assert!(rx.decode(&mut marked).is_some());
        assert_eq!(marked,original);
        assert!(super::super::ipv4::pair_checksums_valid(&marked));
    }
    #[test]
    fn h3302_pair_checksum_negative_zero_edges_restore_exactly(){
        use super::super::ipv4::{self,Tuple,Packet};
        use super::super::pktkit::vtcp::ecn::IpEcn;
        use std::net::{Ipv4Addr,SocketAddrV4};
        fn fold(mut n:u32)->u16{while n>>16!=0{n=(n&0xffff)+(n>>16);}n as u16}
        let plain=pair_test_packet(&[0,0]);
        // Choose the destination word to make the original IPv4 checksum
        // exactly zero, then the payload word to make original TCP zero.
        let dest=fold(u32::from(read_word(&plain,18))+u32::from(read_word(&plain,10)));
        let p=Packet::parse(&plain).unwrap().unwrap();
        let tuple=Tuple{src:p.tuple.src,dst:SocketAddrV4::new(Ipv4Addr::new(192,0,(dest>>8) as u8,dest as u8),p.tuple.dst.port())};
        let mut seg=p.segment;
        let interim=ipv4::encode(tuple,seg.marshal(),IpEcn::CE,65535).unwrap();
        assert_eq!(read_word(&interim,10),0);
        seg.payload=read_word(&interim,36).to_be_bytes().to_vec();
        let zero=ipv4::encode(tuple,seg.marshal(),IpEcn::CE,65535).unwrap();
        assert_eq!((read_word(&zero,10),read_word(&zero,36)),(0,0));
        for id in [1,0x12345678,u32::MAX]{
            let mut tx=PairTx::new();tx.next=id;
            let mut marked=zero.clone();assert!(tx.mark(&mut marked));
            assert!(PairRx::new().decode(&mut marked).is_some());assert_eq!(marked,zero);
        }
        // Conversely, choose the ID words so the marked checksums are zero.
        let mut tx=PairTx::new();
        let lo=fold(u32::from(read_word(&plain,36))+u32::from(!((PAIR_TAG as u16)<<8)));
        tx.next=(u32::from(read_word(&plain,10))<<16)|u32::from(lo);
        let mut marked=plain.clone();assert!(tx.mark(&mut marked));
        assert_eq!((read_word(&marked,10),read_word(&marked,36)),(0,0));
        assert!(PairRx::new().decode(&mut marked).is_some());assert_eq!(marked,plain);
    }
    #[test]
    fn h3302_pair_admission_rejection_reverse_arrival_and_independent_retry(){
        let original=pair_test_packet(b"data");
        let mut tx=PairTx::new();let mut rx=PairRx::new();let now=Instant::now();
        let mut a=original.clone();assert!(tx.mark(&mut a));
        let wire=a.clone();
        let k=rx.decode(&mut a).unwrap();assert!(!rx.seen(k,now));rx.reject();
        let mut b=wire.clone();let k2=rx.decode(&mut b).unwrap();assert_eq!(k,k2);
        assert!(!rx.seen(k2,now));rx.commit(k2,now);
        // Arrival label/order is irrelevant. The second successful receipt
        // sees the same logical token; actual first rejection never committed.
        let mut late=wire;let k3=rx.decode(&mut late).unwrap();
        assert!(rx.seen(k3,now));
        let mut independent=original.clone();assert!(tx.mark(&mut independent));
        let k4=rx.decode(&mut independent).unwrap();assert_ne!(k,k4);
        assert!(!rx.seen(k4,now));rx.commit(k4,now);
        assert_eq!((rx.counts.decoded,rx.counts.admitted,rx.counts.suppressed,rx.counts.rejected),(4,2,1,1));
        assert_eq!(a,original);assert_eq!(b,original);assert_eq!(late,original);assert_eq!(independent,original);
        // The same authenticated logical owner retains ID monotonicity;
        // a new independent owner starts its own empty admission table.
        let mut new_rx=PairRx::new();let mut new_tx=PairTx::new();
        let mut fresh=original;assert!(new_tx.mark(&mut fresh));
        let fresh_key=new_rx.decode(&mut fresh).unwrap();
        assert!(!new_rx.seen(fresh_key,now));
    }
    #[test]
    fn h3302_pair_mismatch_invalid_and_id_exhaustion_fail_open(){
        let now=Instant::now();let mut tx=PairTx::new();let mut rx=PairRx::new();
        let plain=pair_test_packet(b"one");
        let mut a=plain.clone();assert!(tx.mark(&mut a));
        let mut corrupt=a.clone();*corrupt.last_mut().unwrap()^=1;
        let before=corrupt.clone();assert!(rx.decode(&mut corrupt).is_none());assert_eq!(corrupt,before);
        let k=rx.decode(&mut a).unwrap();rx.commit(k,now);
        // Independent deliberately colliding numeric identifier, but
        // different authenticated bytes cannot suppress one another.
        let mut mismatch=pair_test_packet(b"two");
        let mut collision=PairTx::new();assert!(collision.mark(&mut mismatch));
        let k2=rx.decode(&mut mismatch).unwrap();assert_ne!(k,k2);assert!(!rx.seen(k2,now));
        rx.commit(k2,now);
        tx.next=u32::MAX;let mut last=plain.clone();assert!(tx.mark(&mut last));
        assert_eq!(read_word(&last,4),u16::MAX);assert_eq!(read_word(&last,38),u16::MAX);
        let mut exhausted=plain.clone();assert!(!tx.mark(&mut exhausted));assert_eq!(exhausted,plain);
        let mut malformed=plain.clone();malformed[33]|=0x20;
        let copy=malformed.clone();assert!(!PairTx::new().mark(&mut malformed));assert_eq!(malformed,copy);
    }
    #[test]
    fn h3302_pair_table_bounded_expiry_and_fail_open(){
        let mut tx=PairTx::new();let mut rx=PairRx::new();let now=Instant::now();
        let mut one=pair_test_packet(b"one");assert!(tx.mark(&mut one));
        let key=rx.decode(&mut one).unwrap();rx.commit(key,now);
        for i in 2..=PAIR_LIMIT{
            let k=PairKey{id:i as u32,..key};
            rx.commit(k,now);
        }
        assert_eq!(rx.committed.len(),PAIR_LIMIT);
        let extra=PairKey{id:PAIR_LIMIT as u32+1,..key};
        assert!(!rx.seen(extra,now));rx.commit(extra,now);
        assert!(!rx.seen(extra,now));assert_eq!(rx.counts.capacity_fail_open,1);
        assert!(rx.seen(key,now+PAIR_TTL-Duration::from_millis(1)));
        assert!(!rx.seen(key,now+PAIR_TTL));
        assert_eq!(rx.committed.len(),0);
        assert_eq!(rx.counts.expired,PAIR_LIMIT as u64);
    }
    #[test]
    fn h3302_pair_lane_prelock_time_cannot_disorder_expiry(){
        let mut tx=PairTx::new();let mut rx=PairRx::new();let now=Instant::now();
        let mut a=pair_test_packet(b"first");assert!(tx.mark(&mut a));
        let k=rx.decode(&mut a).unwrap();
        // Lane A captured its later timestamp and entered the lock first;
        // lane B had captured an earlier time before waiting for the lock.
        let t=now+Duration::from_millis(20);
        assert!(!rx.seen(k,t));rx.commit(k,t);
        let mut b=pair_test_packet(b"second");assert!(tx.mark(&mut b));
        let k2=rx.decode(&mut b).unwrap();
        assert!(!rx.seen(k2,now));rx.commit(k2,now);
        assert_eq!(rx.order[0].1,t);assert_eq!(rx.order[1].1,t);
        assert!(!rx.seen(k2,t+PAIR_TTL));assert_eq!(rx.committed.len(),0);
    }
    #[test]
    fn h3302_pair_delayed_queue_keeps_marked_bytes_and_rejects_unmarked(){
        let now=Instant::now();let mut tx=PairTx::new();let mut q=H3299Copies::new(true);
        let mut ip=pair_test_packet(b"delay");
        assert!(!q.enqueue_retrans(ip.clone(),now));
        assert!(tx.mark(&mut ip));assert!(q.enqueue_retrans(ip.clone(),now));
        assert!(q.take_due(now+Duration::from_millis(19)).is_none());
        assert_eq!(q.take_due(now+Duration::from_millis(20)),Some(ip));
    }
}
