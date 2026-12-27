//! H3299 optional, owner-local delayed copies of actually accepted Middle retransmissions.
//! Inner source byte budget, not a physical-wire-rate limiter. Callers own all
//! native source seats, original TCP admission/receipts and actual carrier sends.
use std::{collections::VecDeque,time::{Duration,Instant}};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) enum SourceKind{
    #[default] Other,
    Original,
    Retx,
    Extra,
}
const DELAY:Duration=Duration::from_millis(20);
const EXPIRE:Duration=Duration::from_millis(60);
const IDLE:Duration=Duration::from_secs(1);
const PACKETS:usize=64;
const BYTES:usize=128*1024;
// Ten credit units buy one inner source byte. An original accepted inner
// byte earns one unit. No initial grant or self-recharge.
const CREDIT_CAP:u64=32*1024*10;
#[derive(Default)]
struct Counts{
    original_packets:u64,original_bytes:u64,retx_packets:u64,retx_bytes:u64, retained:u64,retained_bytes:u64,scheduled:u64,scheduled_bytes:u64,
    cap_blocked:u64,cap_blocked_bytes:u64,expired:u64,expired_bytes:u64,
    budget_blocked:u64,dispatch:u64,dispatch_bytes:u64,
    receipt:u64,receipt_bytes:u64,copied:u64,copied_bytes:u64,
    not_copied:u64,not_copied_bytes:u64,cleared:u64,cleared_bytes:u64,
    peak:usize,peak_bytes:usize,credit_peak:u64,idle_resets:u64,
    min_dispatch_delay_us:Option<u64>,max_dispatch_delay_us:u64,sum_dispatch_delay_us:u64,
}
struct Copy{
    bytes:Vec<u8>,accepted:Instant,due:Instant,expires:Instant,
}
#[derive(Default)]
struct State{
    pending:VecDeque<Copy>,pending_bytes:usize,credit:u64,last_original:Option<Instant>,
    counts:Counts,
}
impl State{
    fn upkeep(&mut self,now:Instant){
        if self.last_original.is_some_and(|t|now.saturating_duration_since(t)>=IDLE){
            self.last_original=None;
            self.credit=0;
            self.counts.idle_resets=self.counts.idle_resets.saturating_add(1);
        }
        // Caller supplies monotonic post-accept batch clocks; due/expiry
        // are FIFO ordered, and expiration cannot bypass real TX credit.
        while self.pending.front().is_some_and(|p|now>=p.expires){
            let p=self.pending.pop_front().unwrap();
            self.pending_bytes-=p.bytes.capacity();
            self.counts.expired=self.counts.expired.saturating_add(1);
            self.counts.expired_bytes=self.counts.expired_bytes.saturating_add(p.bytes.len() as u64);
        }
    }
}
pub(crate) struct H3299Copies{
    state:Option<State>,allow_extra:bool,
}
impl H3299Copies{
    pub(crate) fn new(enabled:bool)->Self{
        // VecDeque::new has no backing allocation. Disabled has no state.
        Self{state:enabled.then(State::default),allow_extra:enabled}
    }
    /// Explicit control arm: count actual originals/retransmissions, but
    /// allocate no delayed payload or queue and give no additional credit.
    pub(crate) fn observe_only()->Self{Self{state:Some(State::default()),allow_extra:false}}
    pub(crate) fn observing(&self)->bool{self.state.is_some()}
    pub(crate) fn enabled(&self)->bool{self.allow_extra}
    pub(crate) fn pending(&self)->usize{self.state.as_ref().map_or(0,|s|s.pending.len())}
    /// Actual first copy of ordinary Middle DATA, including the original
    /// retransmission attempt, once per logical source. Do not call for an Extra.
    pub(crate) fn credit_original(&mut self,bytes:usize,now:Instant){
        let Some(s)=self.state.as_mut()else{return};
        if bytes==0{return}
        let bytes=bytes as u64;
        s.counts.original_packets=s.counts.original_packets.saturating_add(1);
        s.counts.original_bytes=s.counts.original_bytes.saturating_add(bytes);
        if self.allow_extra{
            s.upkeep(now);s.last_original=Some(now);
            s.credit=s.credit.saturating_add(bytes).min(CREDIT_CAP);
            s.counts.credit_peak=s.counts.credit_peak.max(s.credit);
        }
    }
    /// Alternative to the combined record method; no second credit.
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
        if !self.allow_extra{return false}
        let Some(s)=self.state.as_mut()else{return false};
        s.upkeep(now);
        let n=bytes.len();
        s.counts.retained=s.counts.retained.saturating_add(1);
        s.counts.retained_bytes=s.counts.retained_bytes.saturating_add(n as u64);
        // Allocation bound counts actual retained capacity, not just len.
        // The caller can supply a clone with larger capacity than its bytes.
        let held=bytes.capacity();
        let due=now.checked_add(DELAY);
        let expires=now.checked_add(EXPIRE);
        if n==0||s.pending.len()>=PACKETS||held>BYTES.saturating_sub(s.pending_bytes)||
            s.pending.back().is_some_and(|p|p.accepted>now)||due.is_none()||expires.is_none(){
            s.counts.cap_blocked=s.counts.cap_blocked.saturating_add(1);
            s.counts.cap_blocked_bytes=s.counts.cap_blocked_bytes.saturating_add(n as u64);
            return false
        }
        s.pending_bytes+=held;
        s.pending.push_back(Copy{bytes,accepted:now,due:due.unwrap(),expires:expires.unwrap()});
        s.counts.scheduled=s.counts.scheduled.saturating_add(1);
        s.counts.scheduled_bytes=s.counts.scheduled_bytes.saturating_add(n as u64);
        s.counts.peak=s.counts.peak.max(s.pending.len());
        s.counts.peak_bytes=s.counts.peak_bytes.max(s.pending_bytes);
        true
    }
    /// Call only after acquiring an original genuine source seat; no
    /// speculative FEC offer, no second TCP logical admission. Caller bounds
    /// copies per real owner turn (e.g. one or two).
    pub(crate) fn take_due(&mut self,now:Instant)->Option<Vec<u8>>{
        if !self.allow_extra{return None}
        let s=self.state.as_mut()?;
        s.upkeep(now);
        let p=s.pending.front()?;
        if now<p.due{return None}
        let n=p.bytes.len() as u64;
        let cost=n.saturating_mul(10);
        if s.credit<cost{
            s.counts.budget_blocked=s.counts.budget_blocked.saturating_add(1);
            return None
        }
        // Conservatively charge the whole extra before entering the real
        // source pipeline, even if rejected/uncertain (FEC may retain it).
        s.credit-=cost;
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
    /// Integrate into existing owner waits. Once due the ordinary source
    /// capacity/credit event is authoritative, not an overdue timer spin.
    /// Keep only expiry as a future wake for a blocked FIFO head.
    pub(crate) fn next_wake(&mut self,now:Instant)->Option<Instant>{
        if !self.allow_extra{return None}
        let s=self.state.as_mut()?;
        s.upkeep(now);
        let p=s.pending.front()?;
        Some(if p.due>now{p.due}else{p.expires})
    }
    /// Report one actual Extra source receipt, separately from TCP/FEC state.
    /// No refund and no credit recharge from any result.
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
    /// Owner shutdown/handoff: do not transplant pending retransmissions or
    /// credit into another transport epoch. Retain stats for a final report.
    pub(crate) fn clear(&mut self){
        let Some(s)=self.state.as_mut()else{return};
        s.counts.cleared=s.counts.cleared.saturating_add(s.pending.len() as u64);
        let bytes=s.pending.iter().fold(0u64,|sum,p|sum.saturating_add(p.bytes.len() as u64));
        s.counts.cleared_bytes=s.counts.cleared_bytes.saturating_add(bytes);
        s.pending.clear();
        s.pending_bytes=0;
        s.credit=0;
        s.last_original=None;
    }
    pub(crate) fn report(&self){
        let Some(s)=self.state.as_ref()else{return};
        let c=&s.counts;
        let pending_inner_bytes=s.pending.iter().fold(0u64,|sum,p|sum.saturating_add(p.bytes.len() as u64));
        eprintln!("H3299_DELAYED_RETRANS_STOP enabled={} original_copied={} original_copied_inner_bytes={} retx_copied={} retx_copied_inner_bytes={} retained={} retained_bytes={} scheduled={} scheduled_bytes={} pending={} pending_capacity_bytes={} pending_inner_bytes={} expired={} expired_bytes={} cap_blocked={} cap_blocked_bytes={} budget_blocked={} dispatched={} charged_inner_bytes={} receipts={} receipt_inner_bytes={} actual_copied={} actual_copied_inner_bytes={} not_copied={} not_copied_inner_bytes={} cleared={} cleared_bytes={} credit_tenths={} credit_peak_tenths={} idle_resets={} peak={} peak_capacity_bytes={} min_dispatch_delay_us={} max_dispatch_delay_us={} sum_dispatch_delay_us={} budget_consistent={} retained_consistent={} scheduled_consistent={} receipt_consistent={}",
            self.allow_extra,c.original_packets,c.original_bytes,c.retx_packets,c.retx_bytes,c.retained,c.retained_bytes,c.scheduled,c.scheduled_bytes,s.pending.len(),s.pending_bytes,pending_inner_bytes,
            c.expired,c.expired_bytes,c.cap_blocked,c.cap_blocked_bytes,c.budget_blocked,c.dispatch,c.dispatch_bytes,
            c.receipt,c.receipt_bytes,c.copied,c.copied_bytes,c.not_copied,c.not_copied_bytes,c.cleared,c.cleared_bytes,
            s.credit,c.credit_peak,c.idle_resets,c.peak,c.peak_bytes,c.min_dispatch_delay_us.unwrap_or(0),c.max_dispatch_delay_us,c.sum_dispatch_delay_us,
            c.dispatch_bytes<=c.original_bytes/10,
            c.retained==c.scheduled.saturating_add(c.cap_blocked)&&c.retained_bytes==c.scheduled_bytes.saturating_add(c.cap_blocked_bytes),
            c.scheduled==c.dispatch.saturating_add(c.expired).saturating_add(c.cleared).saturating_add(s.pending.len() as u64)
                &&c.scheduled_bytes==c.dispatch_bytes.saturating_add(c.expired_bytes).saturating_add(c.cleared_bytes).saturating_add(pending_inner_bytes),
            c.receipt<=c.dispatch&&c.receipt_bytes<=c.dispatch_bytes&&c.receipt==c.copied.saturating_add(c.not_copied)
                &&c.receipt_bytes==c.copied_bytes.saturating_add(c.not_copied_bytes));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn h3299_delayed_retrans_due_and_real_budget_no_self_recharge(){
        let t=Instant::now();let mut c=H3299Copies::new(true);
        c.credit_original(1000,t);
        assert!(c.enqueue_retrans(vec![1;100],t));
        assert!(c.enqueue_retrans(vec![2;100],t));
        assert_eq!(c.next_wake(t),Some(t+DELAY));
        assert!(c.take_due(t+Duration::from_micros(19_999)).is_none());
        assert_eq!(c.take_due(t+DELAY).unwrap(),vec![1;100]);
        c.note_extra_copied(100,true,t+DELAY);
        assert!(c.take_due(t+DELAY).is_none());
        assert_eq!(c.next_wake(t+DELAY),Some(t+EXPIRE));
        c.credit_original(1000,t+Duration::from_millis(21));
        assert_eq!(c.take_due(t+Duration::from_millis(21)).unwrap(),vec![2;100]);
        c.note_extra_copied(100,false,t+Duration::from_millis(21));
        assert_eq!(c.next_wake(t+Duration::from_millis(21)),None);
        let s=c.state.as_ref().unwrap();
        assert_eq!((s.credit,s.counts.original_bytes,s.counts.dispatch_bytes,s.counts.copied_bytes,s.counts.not_copied_bytes),(0,2000,200,100,100));
        assert_eq!((s.counts.min_dispatch_delay_us,s.counts.max_dispatch_delay_us,s.counts.sum_dispatch_delay_us),(Some(20_000),21_000,41_000));
        assert!(s.counts.dispatch_bytes<=s.counts.original_bytes/10);
    }
    #[test]
    fn h3299_delayed_retrans_bounded_expire_idle_and_clear(){
        let t=Instant::now();let mut c=H3299Copies::new(true);
        c.credit_original(usize::MAX,t);
        assert_eq!(c.state.as_ref().unwrap().credit,CREDIT_CAP);
        for _ in 0..PACKETS{assert!(c.enqueue_retrans(vec![0;2048],t));}
        assert_eq!(c.pending(),PACKETS);
        assert!(!c.enqueue_retrans(vec![0],t));
        assert_eq!(c.state.as_ref().unwrap().pending_bytes,BYTES);
        // No actual source capacity: call only the wait predicate. It must
        // expire rather than dispatch a copy or return a stale due instant.
        assert_eq!(c.next_wake(t+DELAY),Some(t+EXPIRE));
        assert_eq!(c.next_wake(t+EXPIRE),None);
        assert_eq!(c.pending(),0);
        assert_eq!(c.state.as_ref().unwrap().counts.expired,PACKETS as u64);
        let later=t+IDLE;
        assert!(c.enqueue_retrans(vec![0;100],later));
        assert_eq!(c.state.as_ref().unwrap().credit,0);
        assert!(c.take_due(later+DELAY).is_none());
        c.clear();
        assert_eq!(c.pending(),0);
        assert_eq!(c.next_wake(later+DELAY),None);
        assert_eq!(c.state.as_ref().unwrap().counts.cleared,1);
        assert_eq!(c.state.as_ref().unwrap().counts.dispatch,0);
    }
    #[test]
    fn h3299_delayed_retrans_disabled_and_capacity_not_len(){
        let t=Instant::now();let mut c=H3299Copies::new(false);
        assert!(!c.enabled());c.credit_original(1000,t);
        assert!(!c.enqueue_retrans(vec![0;10],t));assert!(c.take_due(t+DELAY).is_none());
        assert_eq!(c.next_wake(t),None);c.clear();assert!(c.state.is_none());
        let mut c=H3299Copies::new(true);let mut large=Vec::with_capacity(BYTES+1);
        large.push(1);assert!(!c.enqueue_retrans(large,t));assert_eq!(c.pending(),0);
        assert_eq!(SourceKind::default(),SourceKind::Other);
        let mut o=H3299Copies::observe_only();assert!(o.observing());assert!(!o.enabled());
        o.record_original_copied(SourceKind::Original,1000,t);
        o.record_original_copied(SourceKind::Retx,200,t);
        o.record_original_copied(SourceKind::Extra,50,t);
        assert!(!o.enqueue_retrans(vec![0;200],t));assert_eq!(o.next_wake(t),None);
        let st=o.state.as_ref().unwrap();
        assert_eq!((st.counts.original_packets,st.counts.original_bytes,st.counts.retx_packets,st.counts.retx_bytes,st.credit,st.pending.len()),(2,1200,1,200,0,0));
    }
}
