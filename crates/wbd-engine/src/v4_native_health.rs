//! PLAN026: one timer-free per-lane authenticated liveness policy.
//! Only the actual post-AEAD+unique-PN receive site may call
//! on_authenticated_control/on_authenticated_business. Raw TCP ACK or
//! user-space timer ticks cannot manufacture peer activity.
//! The native I/O worker owns this value, no Arc, goroutine or timer thread.
#![forbid(unsafe_code)]

const SECOND_NS:u64=1_000_000_000;

// H3354 passive authenticated outer-path telemetry. Only real driver-positive
// TX and post-AEAD RX attempts (including authenticated repeats) count.
// No timer, per-packet lock, wire kind, or state-machine authority.
const OUTER_QUALITY_MAGIC:[u8;8]=*b"WBDOQ\x01\x00\x00";
const OUTER_QUALITY_LEN:usize=52;
const OUTER_QUALITY_MAX_SAMPLES:usize=720;
const OUTER_QUALITY_HOUR_NS:u64=3600*SECOND_NS;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OuterQualityReport{
    pub(crate) sample_id:u64,
    pub(crate) tx:u64,
    pub(crate) rx:u64,
    pub(crate) uncertain:u64,
    pub(crate) echo_id:u64,
    pub(crate) echo_dwell_us:u32,
}
impl OuterQualityReport{
    fn encode(self)->[u8;OUTER_QUALITY_LEN]{
        let mut b=[0;OUTER_QUALITY_LEN];
        b[..8].copy_from_slice(&OUTER_QUALITY_MAGIC);
        for (i,v) in [self.sample_id,self.tx,self.rx,self.uncertain,self.echo_id].into_iter().enumerate(){
            let start=8+i*8;b[start..start+8].copy_from_slice(&v.to_be_bytes());
        }
        b[48..52].copy_from_slice(&self.echo_dwell_us.to_be_bytes());
        b
    }
    fn decode(b:&[u8])->Option<Self>{
        if b.len()<OUTER_QUALITY_LEN||b[..8]!=OUTER_QUALITY_MAGIC{return None}
        let read=|i:usize|u64::from_be_bytes(b[i..i+8].try_into().unwrap());
        let out=Self{sample_id:read(8),tx:read(16),rx:read(24),uncertain:read(32),echo_id:read(40),
            echo_dwell_us:u32::from_be_bytes(b[48..52].try_into().unwrap())};
        (out.sample_id!=0&&(out.echo_id!=0||out.echo_dwell_us==0)).then_some(out)
    }
}
#[derive(Clone,Copy,Debug,Default)]
struct OuterCounts{tx:u64,rx:u64,uncertain:u64}
#[derive(Clone,Copy,Debug)]
struct OuterPair{at:u64,local:OuterCounts,peer:OuterQualityReport,rtt_ns:Option<u64>}
#[derive(Default,Debug)]
struct OuterQualityState{
    next_id:u64,
    // Only low-frequency Health preparation/receipt takes this lock.
    sent:std::collections::VecDeque<(u64,u64)>,
    pairs:std::collections::VecDeque<OuterPair>,
    last:Option<OuterPair>,
    last_echo:u64,
}
// Each live history reserves its final capacity on the first real sample.
// VecDeque is a circular buffer: no allocation or growth at subsequent
// samples, and only the oldest row is overwritten at the configured bound.
fn push_outer_history<T>(q:&mut std::collections::VecDeque<T>,row:T){
    if q.capacity()==0{q.reserve_exact(OUTER_QUALITY_MAX_SAMPLES);}
    if q.len()==OUTER_QUALITY_MAX_SAMPLES{q.pop_front();}
    q.push_back(row);
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OuterQualityWindow{
    pub(crate) minutes:u64,
    pub(crate) coverage_ms:u64,
    pub(crate) partial:bool,
    pub(crate) up_loss_bp:Option<u64>,
    pub(crate) down_loss_bp:Option<u64>,
    pub(crate) up_sent:u64,
    pub(crate) down_sent:u64,
    pub(crate) rtt_samples:usize,
    pub(crate) rtt_p50_ms:Option<u64>,
    pub(crate) rtt_p95_ms:Option<u64>,
}
#[derive(Clone,Debug)]
pub(crate) struct OuterQualitySnapshot{
    pub(crate) session:u64,
    pub(crate) mono_ms:u64,
    pub(crate) age_ms:Option<u64>,
    pub(crate) peer_sample_id:Option<u64>,
    pub(crate) windows:[OuterQualityWindow;3],
}
#[derive(Debug)]
pub(crate) struct OuterQuality{
    client:bool,
    visible:std::sync::atomic::AtomicBool,
    session:u64,
    tx:std::sync::atomic::AtomicU64,
    rx:std::sync::atomic::AtomicU64,
    uncertain:std::sync::atomic::AtomicU64,
    state:std::sync::Mutex<OuterQualityState>,
}
impl OuterQuality{
    pub(crate) fn new(is_client:bool)->Self{
        use std::sync::atomic::{AtomicU64,Ordering};
        static NEXT_SESSION:AtomicU64=AtomicU64::new(1);
        Self{client:is_client,visible:std::sync::atomic::AtomicBool::new(is_client),session:NEXT_SESSION.fetch_add(1,Ordering::Relaxed),
            tx:AtomicU64::new(0),rx:AtomicU64::new(0),uncertain:AtomicU64::new(0),
            state:std::sync::Mutex::new(OuterQualityState::default())}
    }
    // Candidate Normal lane can accumulate without replacing active GUI data.
    pub(crate) fn set_visible(&self,visible:bool){
        self.visible.store(visible,std::sync::atomic::Ordering::Release);
    }
    pub(crate) fn publish(&self,now_ns:u64){
        if self.client&&self.visible.load(std::sync::atomic::Ordering::Acquire){
            let sample=self.snapshot(now_ns); if sample.age_ms.is_some(){sample.emit()}
        }
    }
    pub(crate) fn note_tx(&self,positive:u64,uncertain:u64){
        use std::sync::atomic::Ordering::Relaxed;
        if positive!=0{self.tx.fetch_add(positive,Relaxed);}
        if uncertain!=0{self.uncertain.fetch_add(uncertain,Relaxed);}
    }
    pub(crate) fn note_rx(&self,auth_attempts:u64){
        if auth_attempts!=0{self.rx.fetch_add(auth_attempts,std::sync::atomic::Ordering::Relaxed);}
    }
    fn counts(&self)->OuterCounts{
        use std::sync::atomic::Ordering::Relaxed;
        OuterCounts{tx:self.tx.load(Relaxed),rx:self.rx.load(Relaxed),
            uncertain:self.uncertain.load(Relaxed)}
    }
    // Auto's existing low-rate Quality control already carries the same
    // Health idle hint and can refresh its deadline. Piggyback the passive
    // sample on that real envelope when due rather than adding a new send.
    pub(crate) fn prepare_if_due(&self,now_ns:u64,interval_ns:u64)->Option<OuterQualityReport>{
        let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if s.sent.back().is_some_and(|&(_,at)|now_ns.saturating_sub(at)<interval_ns){return None}
        Some(self.prepare_locked(now_ns,&mut s))
    }
    pub(crate) fn prepare(&self,now_ns:u64)->OuterQualityReport{
        let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        self.prepare_locked(now_ns,&mut s)
    }
    fn prepare_locked(&self,now_ns:u64,s:&mut OuterQualityState)->OuterQualityReport{
        let c=self.counts();
        s.next_id=s.next_id.saturating_add(1);
        let sample_id=s.next_id;
        while s.sent.front().is_some_and(|&(_,at)|now_ns.saturating_sub(at)>OUTER_QUALITY_HOUR_NS){s.sent.pop_front();}
        push_outer_history(&mut s.sent,(sample_id,now_ns));
        let (echo_id,echo_dwell_us)=s.last.map_or((0,0),|p|{
            let us=now_ns.saturating_sub(p.at)/1000;
            if us>u64::from(u32::MAX){(0,0)}else{(p.peer.sample_id,us as u32)}
        });
        OuterQualityReport{sample_id,tx:c.tx,rx:c.rx,uncertain:c.uncertain,echo_id,echo_dwell_us}
    }
    pub(crate) fn on_health(&self,now_ns:u64,report:OuterQualityReport){
        let snapshot={
            let mut s=self.state.lock().unwrap_or_else(|e|e.into_inner());
            if report.sample_id==0||s.last.is_some_and(|prev|
                report.sample_id<=prev.peer.sample_id ||now_ns<prev.at
                ||report.tx<prev.peer.tx||report.rx<prev.peer.rx||report.uncertain<prev.peer.uncertain){
                return
            }
            // Echo authenticates actual delivery. Start is local preparation;
            // subtract remote residence, never compare endpoint clocks.
            // Repeated/old echoes cannot insert repeated RTT observations.
            let mut rtt_ns=None;
            if report.echo_id>s.last_echo{
                // Prepared sample IDs are consecutive inside this ring;
                // only prefixes expire. A wrap of the storage head does not
                // alter the logical ID or require a linear scan.
                let echoed=s.sent.front().and_then(|&(first,_)|report.echo_id.checked_sub(first))
                    .and_then(|index|usize::try_from(index).ok())
                    .and_then(|index|s.sent.get(index)).copied()
                    .filter(|&(id,_)|id==report.echo_id);
                if let Some((_,at))=echoed{
                    let elapsed=now_ns.saturating_sub(at);
                    let dwell=u64::from(report.echo_dwell_us)*1000;
                    if now_ns>=at&&elapsed>=dwell&&elapsed<=OUTER_QUALITY_HOUR_NS{
                        rtt_ns=Some(elapsed-dwell);
                    }
                    s.last_echo=report.echo_id;
                }
            }
            let mut p=OuterPair{at:now_ns,local:self.counts(),peer:report,rtt_ns};
            while s.pairs.front().is_some_and(|old|now_ns.saturating_sub(old.at)>OUTER_QUALITY_HOUR_NS){s.pairs.pop_front();}
            // Keep the first fast cold samples, then one representative per
            // 5s bucket. Replace IN PLACE before capacity eviction: a full
            // ring receiving more reports in this same bucket must never
            // lose its oldest distinct time sample.
            if s.pairs.len()>1&&s.pairs.back().is_some_and(|q|q.at/(5*SECOND_NS)==p.at/(5*SECOND_NS)){
                let old=s.pairs.back_mut().unwrap();
                if p.rtt_ns.is_none(){p.rtt_ns=old.rtt_ns;}
                *old=p;
            }else{push_outer_history(&mut s.pairs,p);}
            s.last=Some(p);
            if self.client&&self.visible.load(std::sync::atomic::Ordering::Acquire){Some(self.snapshot_locked(now_ns,&s))}else{None}
        };
        if let Some(snapshot)=snapshot{snapshot.emit()}
    }
    pub(crate) fn snapshot(&self,now_ns:u64)->OuterQualitySnapshot{
        let s=self.state.lock().unwrap_or_else(|e|e.into_inner());
        self.snapshot_locked(now_ns,&s)
    }
    fn snapshot_locked(&self,now_ns:u64,s:&OuterQualityState)->OuterQualitySnapshot{
        let age_ms=s.last.map(|p|now_ns.saturating_sub(p.at)/1_000_000);
        // Anchor retained statistics at the LAST peer report, not at a
        // timer without measurements. UI can label age, keeps old result.
        let end=s.last.map_or(now_ns,|p|p.at);
        let windows=[5,30,60].map(|minutes|{
            let span=minutes*60*SECOND_NS;
            let start=end.saturating_sub(span);
            let mut rows=s.pairs.iter().filter(|p|p.at>=start);
            let first=rows.next().copied();
            let mut rtts:Vec<u64>=s.pairs.iter().filter(|p|p.at>=start).filter_map(|p|p.rtt_ns).collect();
            rtts.sort_unstable();
            let percentile=|n:usize|if rtts.is_empty(){None}else{
                let i=(rtts.len()*n+99)/100-1;
                Some((rtts[i]+500_000)/1_000_000)
            };
            let (coverage,up_sent,down_sent,up_loss,down_loss)=match (first,s.last){
                (Some(a),Some(b))=>{
                    let local_tx=b.local.tx.saturating_sub(a.local.tx);
                    let peer_tx=b.peer.tx.saturating_sub(a.peer.tx);
                    let local_rx=b.local.rx.saturating_sub(a.local.rx);
                    let peer_rx=b.peer.rx.saturating_sub(a.peer.rx);
                    let local_loss=Self::loss(local_tx,peer_rx,b.local.uncertain.saturating_sub(a.local.uncertain));
                    let peer_loss=Self::loss(peer_tx,local_rx,b.peer.uncertain.saturating_sub(a.peer.uncertain));
                    if self.client{(b.at.saturating_sub(a.at),local_tx,peer_tx,local_loss,peer_loss)}
                    else{(b.at.saturating_sub(a.at),peer_tx,local_tx,peer_loss,local_loss)}
                },
                _=>(0,0,0,None,None),
            };
            OuterQualityWindow{minutes,coverage_ms:coverage/1_000_000,
                partial:coverage<span.saturating_mul(95)/100,up_loss_bp:up_loss,
                down_loss_bp:down_loss,up_sent,down_sent,rtt_samples:rtts.len(),
                rtt_p50_ms:percentile(50),rtt_p95_ms:percentile(95)}
        });
        OuterQualitySnapshot{session:self.session,mono_ms:now_ns/1_000_000,age_ms,
            peer_sample_id:s.last.map(|p|p.peer.sample_id),windows}
    }
    fn loss(tx:u64,rx:u64,uncertain:u64)->Option<u64>{
        // The two cumulative snapshots are not simultaneous. Very small
        // boundary overshoot (<=0.5% or two records), or rare uncertain
        // submissions (<=1%), must not blank an otherwise useful historical
        // estimate. Larger discrepancies are unknown, never forced to 0.
        // The display labels this an approximate outer-path measurement.
        if tx<8||uncertain>(tx/100).max(2){return None}
        if rx>tx{
            let tolerance=(tx/200).max(2).saturating_add(uncertain);
            return (rx-tx<=tolerance).then_some(0)
        }
        Some(((u128::from(tx-rx)*10_000+u128::from(tx)/2)/u128::from(tx)) as u64)
    }
}
impl OuterQualitySnapshot{
    fn emit(&self){
        fn optional(v:Option<u64>)->String{v.map_or("null".into(),|x|x.to_string())}
        let windows=self.windows.iter().map(|w|format!(
            "{{\"minutes\":{},\"coverage_ms\":{},\"partial\":{},\"up_loss_bp\":{},\"down_loss_bp\":{},\"up_sent\":{},\"down_sent\":{},\"rtt_samples\":{},\"rtt_p50_ms\":{},\"rtt_p95_ms\":{}}}",
            w.minutes,w.coverage_ms,w.partial,optional(w.up_loss_bp),optional(w.down_loss_bp),
            w.up_sent,w.down_sent,w.rtt_samples,optional(w.rtt_p50_ms),optional(w.rtt_p95_ms)
        )).collect::<Vec<_>>().join(",");
        eprintln!("WBD_CLIENT_OUTER_QUALITY_V1 {{\"session\":{},\"mono_ms\":{},\"age_ms\":{},\"peer_sample_id\":{},\"windows\":[{}]}}",
            self.session,self.mono_ms,optional(self.age_ms),optional(self.peer_sample_id),windows);
    }
}

const MIN_RETRY_NS:u64=SECOND_NS;
const MAX_CONTROL_PADDING:usize=256;
const MAX_HEALTH_SUFFIX:usize=MAX_CONTROL_PADDING+OUTER_QUALITY_LEN;
use std::sync::OnceLock;

// Per-slot authenticated activity. One existing 15s Health sequence visits
// all slots; three four-slot rounds provide a tolerant cold repair trigger.
pub(crate) struct GameLaneActivity {
    start:std::time::Instant,
    count:usize,
    last_ms:[std::sync::atomic::AtomicU64;4],
}
impl GameLaneActivity {
    pub(crate) fn new(count:usize,start:std::time::Instant)->Self{
        Self{start,count,last_ms:std::array::from_fn(|_|std::sync::atomic::AtomicU64::new(0))}
    }
    pub(crate) fn record_at(&self,slot:usize,ms:u64){
        use std::sync::atomic::Ordering::Relaxed;
        let last=&self.last_ms[slot];
        if ms.saturating_sub(last.load(Relaxed))>=500{last.store(ms,Relaxed);}
    }
    /// Cold handoff proof only: existing real per-slot authenticated RX stamp.
    pub(crate) fn last_ms_at(&self,slot:usize)->u64{
        self.last_ms[slot].load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn reset_at(&self,slot:usize,ms:u64){
        self.last_ms[slot].store(ms,std::sync::atomic::Ordering::Relaxed);
    }
    fn stale_mask_at(&self,ms:u64)->u32{
        (0..self.count).fold(0,|mask,i|{
            if ms.saturating_sub(self.last_ms[i].load(std::sync::atomic::Ordering::Relaxed))>=180_000{mask|(1<<i)}else{mask}
        })
    }
    pub(crate) fn stale_mask(&self)->u32{
        self.stale_mask_at(self.start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64)
    }
}
#[cfg(test)]
#[test]
fn game_lane_activity_isolates_stale_slot_and_resets_on_promotion(){
    let a=GameLaneActivity::new(4,std::time::Instant::now());
    for i in [0,2,3]{a.record_at(i,179_000);}
    assert_eq!(a.stale_mask_at(179_999),0);
    assert_eq!(a.stale_mask_at(180_000),2);
    a.reset_at(1,180_000);
    assert_eq!(a.stale_mask_at(180_000),0);
    let b=GameLaneActivity::new(2,std::time::Instant::now());
    b.record_at(0,180_000);
    assert_eq!(b.stale_mask_at(180_000),2);
}


fn control_random_below(n:u64)->Option<u64>{
    if n<=1{return Some(0)}
    let mut bytes=[0u8;8];
    if !wbd_codec::fill_control_entropy(&mut bytes){return None}
    Some(u64::from_le_bytes(bytes)%n)
}
// Original Go behavior oracle: draw entropy only after successful actual
// M4 control copy, never per business frame or timer wake.
fn next_health_delay(interval:u64)->u64{
    let delta=interval/10;
    if delta==0{return interval}
    interval-delta+control_random_below(delta.saturating_mul(2)+1).unwrap_or(delta)
}
// Cold-only RNG: draw only on armed/accepted Health, never per DATA frame.
// If the OS entropy provider temporarily fails, the monotonic time provides
// bounded (non-security) variability; wire AEAD/PN always use their own RNG.
fn cold_group_random(range:u64,at:u64)->u64{
    control_random_below(range).unwrap_or_else(||{
        let mut v=at^0x9e3779b97f4a7c15;
        v^=v>>30;v=v.wrapping_mul(0xbf58476d1ce4e5b9);
        v^=v>>27;v=v.wrapping_mul(0x94d049bb133111eb);
        (v^(v>>31))%range
    })
}
fn padding_max()->usize{
    static MAX:OnceLock<usize>=OnceLock::new();
    *MAX.get_or_init(||std::env::var("WBD_NATIVE_HEALTH_PADDING_MAX_BYTES")
        .ok().and_then(|s|s.parse::<usize>().ok())
        .map_or(MAX_CONTROL_PADDING,|v|v.min(MAX_CONTROL_PADDING)))
}


#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct HealthPolicy {
    interval_ns:u64,
    range_ns:Option<(u64,u64)>,
    dead_ns:u64,
    dormant_ns:Option<u64>,
}
impl HealthPolicy {
    pub(crate) const DEFAULT_INTERVAL_NS:u64=15*SECOND_NS;
    pub(crate) const DEFAULT_DEAD_NS:u64=90*SECOND_NS;

    pub(crate) fn new(interval_ns:u64,dead_ns:u64,dormant_ns:Option<u64>)->Option<Self>{
        if !(SECOND_NS..=3600*SECOND_NS).contains(&interval_ns)
            || dead_ns<interval_ns.checked_mul(3)?
            || dead_ns>86400*SECOND_NS
            || dormant_ns==Some(0) {
            return None
        }
        Some(Self{interval_ns,range_ns:None,dead_ns,dormant_ns})
    }
    pub(crate) fn with_range(min:u64,max:u64,dead:u64,dormant:Option<u64>)->Option<Self>{
        if min<SECOND_NS || min>max{return None}
        let mut policy=Self::new(max,dead,dormant)?;
        policy.range_ns=Some((min,max));
        Some(policy)
    }
    pub(crate) fn range_ns(self)->(u64,u64){
        self.range_ns.unwrap_or((self.interval_ns-self.interval_ns/10,
            self.interval_ns+self.interval_ns/10))
    }
    fn next_delay(self,initial:bool)->u64{
        if let Some((min,max))=self.range_ns{
            min+control_random_below(max-min+1).unwrap_or((max-min)/2)
        }else if initial{
            self.interval_ns
        }else{
            next_health_delay(self.interval_ns)
        }
    }
    pub(crate) fn default_connected()->Self{
        Self::new(Self::DEFAULT_INTERVAL_NS,Self::DEFAULT_DEAD_NS,None)
            .expect("valid fixed health defaults")
    }
    pub(crate) fn interval_ns(self)->u64{self.interval_ns}
    pub(crate) fn dead_ns(self)->u64{self.dead_ns}
    pub(crate) fn dormant_ns(self)->Option<u64>{self.dormant_ns}
}

/// A health send is a single AEAD kind1 control, never application progress.
/// Native owner decides if an already-ready authenticated M2/Quality control
/// can carry the same health hint; it must not emit a second control packet.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum ControlDue { None, Health, DeadPeer }

#[derive(Clone,Copy,Debug)]
pub(crate) struct HealthClock {
    policy:HealthPolicy,
    attached_at:u64,
    last_authenticated:Option<u64>,
    last_business:u64,
    next_health:u64,
    retry_not_before:u64,
    // A bounded random number of existing AEAD Health kind0 receipts,
    // armed ONLY after completed original Normal/Game cold M4. Never
    // business DATA, a new wire kind, or a periodic extra sender.
    cold_group_receipts_left:u8,
    peer_idle:Option<(u64,u64)>,
    peer_write_closed:bool,
    peer_retired:bool,
    disconnected:bool,
}
impl HealthClock {
    pub(crate) fn new(policy:HealthPolicy,at:u64)->Self{
        Self{policy,attached_at:at,last_authenticated:None,
            last_business:at,next_health:at.saturating_add(policy.next_delay(true)),
            retry_not_before:at,cold_group_receipts_left:0,
            peer_idle:None,peer_write_closed:false,
            peer_retired:false,disconnected:false}
    }
    pub(crate) fn policy(&self)->HealthPolicy{self.policy}
    pub(crate) fn on_authenticated_control(&mut self,at:u64){
        if at>=self.attached_at {
            self.last_authenticated=Some(self.last_authenticated.map_or(at,|old|old.max(at)));
        }
    }
    pub(crate) fn on_authenticated_business(&mut self,at:u64){
        self.on_authenticated_control(at);
        self.on_local_business(at);
    }
    pub(crate) fn on_local_business(&mut self,at:u64){
        if at>=self.last_business {self.last_business=at}
    }
    /// Set only from an authenticated and unique remote Health/Quality TLV.
    /// The peer's idle claim never advances local payload activity.
    pub(crate) fn on_peer_idle_hint(&mut self,at:u64,idle_ns:u64){
        self.on_authenticated_control(at);
        if at>=self.attached_at &&
            self.peer_idle.is_none_or(|(last,_)|at>=last) {
            self.peer_idle=Some((at,idle_ns));
        }
    }
    /// A peer FIN must have been verified in sequence by cold/transport.
    pub(crate) fn on_verified_peer_fin(&mut self){self.peer_write_closed=true}
    pub(crate) fn on_authenticated_peer_retire(&mut self,at:u64){
        if at>=self.attached_at{self.on_authenticated_control(at);self.peer_retired=true}
    }
    pub(crate) fn peer_retired(&self)->bool{self.peer_retired}
    /// H2225 read-only terminal diagnostics, sampled under the EXISTING
    /// authenticated Rust owner lock. None means no admitted inbound
    /// AEAD/unique-PN DATA/Health since attach; outbound TCP ACKs and
    /// untrusted carrier bytes never advance this clock.
    pub(crate) fn last_authenticated_age_ns(&self,now:u64)->Option<u64>{
        self.last_authenticated.map(|at|now.saturating_sub(at))
    }
    pub(crate) fn attached_age_ns(&self,now:u64)->u64{
        now.saturating_sub(self.attached_at)
    }
    pub(crate) fn local_business_age_ns(&self,now:u64)->u64{
        now.saturating_sub(self.last_business)
    }
    pub(crate) fn clear_on_new_incarnation(&mut self,now:u64){
        *self=Self::new(self.policy,now);
    }
    /// Accepted is a synchronous definite driver copy, not remote receipt.
    /// Failed/uncertain copies do not postpone a required heartbeat for 15s.
    // Only a completed original-Go TLS Normal or Game server whose
    // genuine native M4 workers and shared TUN have installed may arm it.
    // The existing authenticated Health kind0 record carries it: a
    // client's verified receipt proves actual remote M4 TX, independent
    // of reverse application IPv4 being available.
    pub(crate) fn arm_server_cold_commit(&mut self,at:u64){
        if self.cold_group_receipts_left==0{
            // First commit remains immediate; only the additional number varies.
            self.cold_group_receipts_left=3+cold_group_random(3,at) as u8;
            self.next_health=at;
            self.retry_not_before=at;
        }
    }
    /// An overlapping client B has installed its original authenticated
    /// M4 RAW RX socket and worker. Re-send only the SAME authenticated
    /// Health KIND (fresh AEAD PN per accepted copy), four to seven copies
    /// within 3.5s. A 30% lossy underlay must not turn one dropped kind0
    /// into a silent 5s server B proof timeout after client B promotes.
    /// This never extends or changes the steady 15s Health period.
    pub(crate) fn cold_receipts_pending(&self)->bool{self.cold_group_receipts_left!=0}
    pub(crate) fn arm_client_cold_ready(&mut self,at:u64){
        if self.cold_group_receipts_left==0{
            self.cold_group_receipts_left=4+cold_group_random(4,at) as u8;
            self.next_health=at;
            self.retry_not_before=at;
        }
    }
    pub(crate) fn on_health_send_result(&mut self,at:u64,accepted:bool){
        if accepted {
            if self.cold_group_receipts_left>0{
                self.cold_group_receipts_left-=1;
            }
            self.next_health=if self.cold_group_receipts_left>0{
                at.saturating_add(225_000_000+cold_group_random(350_000_001,at))
            }else{
                at.saturating_add(self.policy.next_delay(false))
            };
            self.retry_not_before=at;
        }else{
            self.retry_not_before=at.saturating_add(MIN_RETRY_NS);
        }
    }
    /// A successfully sent Quality/Receipt carrying the *same* idle hint
    /// satisfies Health; an ordinary Receipt without hint does not.
    pub(crate) fn on_merged_control_sent(&mut self,at:u64,contains_health:bool){
        if contains_health {self.on_health_send_result(at,true)}
    }
    /// Cold reauthentication *intent*, not a dead flag or permission to
    /// withdraw A. Under 30% true one-way loss, five isolated 15s Health
    /// frames can all be lost (0.3^5); initiating B after 2/3 of the
    /// real authenticated dead budget leaves the final third for true
    /// original-Go TLS and native M4, while A continues real user traffic.
    /// An unauthenticated kernel ACK cannot refresh or trigger this clock.
    pub(crate) fn preterminal_cold_reauth_due(&self,now:u64)->bool{
        let from=self.last_authenticated.unwrap_or(self.attached_at);
        !self.disconnected&&!self.peer_retired&&!self.unhealthy(now)&&
            now.saturating_sub(from)>=self.policy.dead_ns.saturating_mul(2)/3
    }
    pub(crate) fn unhealthy(&self,now:u64)->bool{
        let from=self.last_authenticated.unwrap_or(self.attached_at);
        !self.disconnected && (self.peer_retired ||
            (now>=from && now.saturating_sub(from)>=self.policy.dead_ns))
    }
    /// Sending Health must not become a 0ms busy loop if the peer has
    /// stopped reporting. Dead-peer policy is independent and is only
    /// acted on by the owner's explicit timeout/lifecycle transition.
    pub(crate) fn tx_due(&self,now:u64)->bool{
        !self.disconnected&&now>=self.next_health&&now>=self.retry_not_before
    }
    pub(crate) fn next_tx_deadline(&self)->Option<u64>{
        (!self.disconnected).then_some(self.next_health.max(self.retry_not_before))
    }
    pub(crate) fn local_idle_ns(&self,now:u64)->u64{
        now.saturating_sub(self.last_business)
    }
    pub(crate) fn control_due(&self,now:u64)->ControlDue{
        if self.disconnected{return ControlDue::None}
        if self.unhealthy(now){return ControlDue::DeadPeer}
        if now>=self.next_health && now>=self.retry_not_before {
            ControlDue::Health
        }else{ControlDue::None}
    }
    pub(crate) fn next_deadline(&self)->Option<u64>{
        if self.disconnected{return None}
        let from=self.last_authenticated.unwrap_or(self.attached_at);
        Some(from.saturating_add(self.policy.dead_ns)
            .min(self.next_health.max(self.retry_not_before)))
    }
    /// Server-side DORMANT requires client's FIN commitment AND
    /// actual local payload idle; missing keepalives alone cannot do it.
    pub(crate) fn server_can_dormant(&self,now:u64)->bool{
        self.policy.dormant_ns.is_some_and(|idle|
            self.peer_write_closed && now>=self.last_business &&
            now-self.last_business>=idle)
    }
    /// Client may request orderly dormancy only with recent authenticated
    /// remote idle evidence. The server must still wait for the real FIN.
    pub(crate) fn client_can_offer_fin(&self,now:u64)->bool{
        let Some(idle)=self.policy.dormant_ns else{return false};
        if now<self.last_business || now-self.last_business<idle{return false}
        let Some((at,peer_idle))=self.peer_idle else{return false};
        now>=at && now-at<=self.policy.interval_ns.saturating_mul(2)
            && peer_idle>=idle
    }
    pub(crate) fn stopped(&mut self){self.disconnected=true}
}

/// An RX worker emits at most one atomic evidence batch for each real
/// recvmmsg turn. TX retains the only mutable HealthClock. No per-packet
/// mutex, duplicate controller, Go callback or independent timer.
#[derive(Default,Debug)]
pub(crate) struct AuthenticatedActivity {
    authenticated_ns:std::sync::atomic::AtomicU64,
    business_ns:std::sync::atomic::AtomicU64,
    hint_at_ns:std::sync::atomic::AtomicU64,
    hint_idle_ns:std::sync::atomic::AtomicU64,
    peer_retire_at:std::sync::atomic::AtomicU64,
    #[cfg(target_os="windows")]
    mapped_win_game_health_rx:std::sync::atomic::AtomicU64,
    #[cfg(target_os="windows")]
    mapped_win_game_health_log_at:std::sync::atomic::AtomicU64,
}
impl AuthenticatedActivity {
    // Only Windows Game's replay-unique authenticated kind0 parser calls
    // this; ordinary DATA/ACK activity never changes these counters.
    #[cfg(target_os="windows")]
    pub(crate) fn record_windows_game_health(&self,at:u64){
        use std::sync::atomic::Ordering;
        let count=self.mapped_win_game_health_rx.fetch_add(1,Ordering::Relaxed).saturating_add(1);
        let stamp=at.saturating_add(1);
        let last=self.mapped_win_game_health_log_at.load(Ordering::Relaxed);
        if (last==0||stamp.saturating_sub(last)>=SECOND_NS)&&
            self.mapped_win_game_health_log_at.compare_exchange(last,stamp,Ordering::Relaxed,Ordering::Relaxed).is_ok(){
            eprintln!("H3285_HEALTH_RX carrier=game mono_ms={} kind=health received={} quality_received=0 retire_received=0 source=authenticated_unique_kind0",
                at/1_000_000,count);
        }
    }
    #[cfg(target_os="windows")]
    pub(crate) fn windows_game_health_received(&self)->u64{
        self.mapped_win_game_health_rx.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub(crate) fn record_batch(&self,authenticated_ns:u64,business_ns:u64,
        hint:Option<(u64,u64)>){
        use std::sync::atomic::Ordering;
        if authenticated_ns>0{
            self.authenticated_ns.fetch_max(authenticated_ns,Ordering::Release);
        }
        if business_ns>0{
            self.business_ns.fetch_max(business_ns,Ordering::Release);
        }
        if let Some((at,idle))=hint{
            if at>0{
                // One RX thread per authenticated lane. Data first, stamp
                // second; TX will not consume partially published hints.
                self.hint_idle_ns.store(idle,Ordering::Relaxed);
                self.hint_at_ns.store(at,Ordering::Release);
            }
        }
    }
    pub(crate) fn record_peer_retire(&self,at:u64){
        if at>0{self.peer_retire_at.fetch_max(at,std::sync::atomic::Ordering::Release);}
    }
    // This is ONLY set after native M4 replay/AEAD open of kind0 and
    // strict canonical Health parsing, not raw TCP ACK, TLS local READY,
    // unsigned health hints, or ordinary user IP delivery.
    pub(crate) fn has_verified_peer_health(&self)->bool{
        self.hint_at_ns.load(std::sync::atomic::Ordering::Acquire)>0
    }
    pub(crate) fn absorb(&self,clock:&mut HealthClock){
        use std::sync::atomic::Ordering;
        let a=self.authenticated_ns.load(Ordering::Acquire);
        if a!=0{clock.on_authenticated_control(a)}
        let b=self.business_ns.load(Ordering::Acquire);
        if b!=0{clock.on_local_business(b)}
        let at=self.hint_at_ns.load(Ordering::Acquire);
        if at!=0{
            let idle=self.hint_idle_ns.load(Ordering::Relaxed);
            clock.on_peer_idle_hint(at,idle);
        }
        let retire=self.peer_retire_at.load(Ordering::Acquire);
        if retire!=0{clock.on_authenticated_peer_retire(retire)}
    }
}

#[cfg(test)]
mod activity_tests {
    use super::*;
    #[test]
    fn preterminal_client_cold_auth_arms_before_dead_without_spoofing_health(){
        let p=HealthPolicy::default_connected();
        let mut h=HealthClock::new(p,10_000_000_000);
        // Same original 15s / 90s native Health policy and hard 90s dead.
        assert_eq!(p.dead_ns(),90_000_000_000);
        assert!(!h.preterminal_cold_reauth_due(69_999_999_999));
        assert!(h.preterminal_cold_reauth_due(70_000_000_000));
        assert!(!h.unhealthy(70_000_000_000));
        // A genuine unique original M4 AEAD-opened kind0 refreshes the
        // clock. Raw ACK or local packet sends never call this method.
        h.on_authenticated_control(75_000_000_000);
        assert!(!h.preterminal_cold_reauth_due(120_000_000_000));
        assert!(h.preterminal_cold_reauth_due(135_000_000_000));
        assert!(!h.preterminal_cold_reauth_due(165_000_000_000));
        assert!(h.unhealthy(165_000_000_000));
    }
    #[test]
    fn genuine_rx_batch_only_and_idle_hint_never_imply_business(){
        let source=AuthenticatedActivity::default();
        let mut clock=HealthClock::new(HealthPolicy::default_connected(),0);
        source.record_batch(10_000_000_000,0,Some((10_000_000_000,72_000_000_000)));
        source.absorb(&mut clock);
        assert!(!clock.unhealthy(90_000_000_000));
        assert_eq!(clock.local_idle_ns(90_000_000_000),90_000_000_000);
        source.record_batch(20_000_000_000,21_000_000_000,None);
        source.absorb(&mut clock);
        assert_eq!(clock.local_idle_ns(22_000_000_000),1_000_000_000);
        source.record_batch(0,0,None);
        source.absorb(&mut clock);
        assert!(!clock.unhealthy(90_000_000_000));
    }
}


/** PLAN027: 32-byte v3 Quality START/CLOSE inside existing encrypted kind1.
 * Caller MUST bind verified lane/epoch/direction and capability. This
 * decoded wire never proves delivery, liveness or Auto quality on its own.
 */
pub(crate) const LOW_RATE_SIGNAL_LEN:usize=32;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum QualitySignalKind { Start, Close }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct QualityWindowSignal {
    pub(crate) kind:QualitySignalKind,
    pub(crate) id:u64,
    pub(crate) first:u64,
    pub(crate) last:u64,
    pub(crate) first_sent:u16,
    pub(crate) complete:bool,
    pub(crate) capacity_limited:bool,
}
impl QualityWindowSignal {
    fn valid(self)->Result<(),wbd_codec::CodecError>{
        use wbd_codec::CodecError;
        let span=self.last.checked_sub(self.first)
            .and_then(|v|v.checked_add(1))
            .filter(|&v|v<=wbd_recovery::quality_window::MAX_WINDOW_PNS)
            .ok_or(CodecError::InvalidLength)?;
        if u64::from(self.first_sent)>span
            ||(self.complete&&self.capacity_limited)
            ||(self.kind==QualitySignalKind::Start
                &&(self.first_sent!=0||self.complete||self.capacity_limited)){
            return Err(CodecError::InvalidLength)
        }
        Ok(())
    }
    pub(crate) fn encode(self)->Result<[u8;LOW_RATE_SIGNAL_LEN],wbd_codec::CodecError>{
        self.valid()?;
        let mut b=[0u8;LOW_RATE_SIGNAL_LEN];
        b[0]=3;
        b[1]=match self.kind{QualitySignalKind::Start=>1,QualitySignalKind::Close=>2};
        b[2]=u8::from(self.complete)|u8::from(self.capacity_limited)<<1;
        b[4..12].copy_from_slice(&self.id.to_be_bytes());
        b[12..20].copy_from_slice(&self.first.to_be_bytes());
        b[20..28].copy_from_slice(&self.last.to_be_bytes());
        b[28..30].copy_from_slice(&self.first_sent.to_be_bytes());
        Ok(b)
    }
    pub(crate) fn decode(b:&[u8])->Result<Self,wbd_codec::CodecError>{
        use wbd_codec::CodecError;
        if b.len()!=LOW_RATE_SIGNAL_LEN||b[0]!=3||b[2]&!3!=0
            ||b[3]!=0||b[30]!=0||b[31]!=0{
            return Err(CodecError::InvalidLength)
        }
        let kind=match b[1]{
            1=>QualitySignalKind::Start,
            2=>QualitySignalKind::Close,
            _=>return Err(CodecError::InvalidLength),
        };
        let read=|i:usize|{
            let mut a=[0u8;8];a.copy_from_slice(&b[i..i+8]);u64::from_be_bytes(a)
        };
        let out=Self{
            kind,id:read(4),first:read(12),last:read(20),
            first_sent:u16::from_be_bytes([b[28],b[29]]),
            complete:b[2]&1!=0,capacity_limited:b[2]&2!=0,
        };
        out.valid()?;
        Ok(out)
    }
}


/// Apply an already-AEAD-opened, replay-checked PLAN027 boundary to the
/// receiver's four bounded windows. The native owner supplies the verified
/// lane/epoch/direction; raw carrier ACKs must never call this function.
/// Recent authenticated source bits seed reordered START; an evicted prefix
/// remains incomplete.
pub(crate) fn apply_authenticated_quality_signal(
    windows:&mut wbd_recovery::quality_window::ReceiveWindows,
    lane:wbd_types::LaneKey,epoch:[u8;16],
    direction:wbd_recovery::WireDirection,
    signal:QualityWindowSignal,now:wbd_types::MonoNs,
)->Result<(),wbd_recovery::quality_window::QualityError>{
    use wbd_recovery::quality_window::WindowKey;
    use wbd_types::RecordPn;
    let key=WindowKey{lane,epoch,direction,id:signal.id,
        first:RecordPn(signal.first),last:RecordPn(signal.last)};
    match signal.kind{
        QualitySignalKind::Start=>windows.arm(key,now,true),
        QualitySignalKind::Close=>windows.close_announced(key,now,
            signal.first_sent,signal.complete,signal.capacity_limited),
    }
}

/// Only after the existing original M3 AEAD + unique PN gate.
/// WBC4 kind1; no additional keys, replay bitmap or application ACK.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct AuthenticatedControl {
    pub(crate) outer_quality:Option<OuterQualityReport>,
    pub(crate) receipt:Option<wbd_codec::Receipt>,
    pub(crate) peer_retire:bool,
    pub(crate) peer_idle_ns:Option<u64>,
    pub(crate) quality:bool,
    /// Parsed only from an already-authenticated kind1 control envelope.
    /// A wire body alone never becomes an Auto sample or liveness authority.
    pub(crate) low_rate_quality:Option<wbd_recovery::LowRateQualityWire>,
    pub(crate) low_rate_signal:Option<QualityWindowSignal>,
}
pub(crate) fn parse_authenticated_control(wire:&[u8])
    ->Result<AuthenticatedControl,wbd_codec::CodecError>{
    use wbd_codec::{ControlTlv,CodecError};
    let items=wbd_codec::decode_control(wire,512)?;
    if items.is_empty(){return Err(CodecError::InvalidLength)}
    let mut out=AuthenticatedControl{outer_quality:None,receipt:None,peer_retire:false,peer_idle_ns:None,quality:false,low_rate_quality:None,low_rate_signal:None};
    for item in items{
        match item{
            ControlTlv::Receipt(r)=>{
                if out.receipt.replace(r).is_some(){return Err(CodecError::DuplicateReceipt)}
            },
            ControlTlv::LegacyHealth(bytes)=>{
                if !(10..=10+MAX_HEALTH_SUFFIX).contains(&bytes.len())||
                    bytes[0]!=1||bytes[1]!=0||
                    out.peer_idle_ns.is_some(){return Err(CodecError::InvalidLength)}
                let mut ns=[0u8;8];ns.copy_from_slice(&bytes[2..10]);
                out.peer_idle_ns=Some(u64::from_be_bytes(ns));
                // Ordinary historical random padding (including an unknown future
                // extension) is harmless; it never changes Health admission.
                out.outer_quality=OuterQualityReport::decode(&bytes[10..]);
                // Telemetry consumes a separate authenticated prefix, not
                // any of the independently randomized padding allowance.
                if bytes.len()-10-OUTER_QUALITY_LEN*usize::from(out.outer_quality.is_some())>MAX_CONTROL_PADDING{
                    return Err(CodecError::InvalidLength)
                }
            },
            ControlTlv::LegacyQuality(bytes)=>{
                // Opaque legacy quality is NOT a verified loss/Auto sample.
                if out.quality||bytes.is_empty()||bytes.len()>64{
                    return Err(CodecError::InvalidLength)
                }
                // Legacy opaque quality stays diagnostic-only. The v2
                // fixed-size body may be decoded only AFTER M3 authenticated
                // this control, never on raw carrier ACK or unverified wire.
                if bytes[0]==2 {
                    let report=wbd_recovery::LowRateQualityWire::decode(&bytes)
                        .map_err(|_|CodecError::InvalidLength)?;
                    out.low_rate_quality=Some(report);
                }else if bytes[0]==3 {
                    out.low_rate_signal=Some(QualityWindowSignal::decode(&bytes)?);
                }else if bytes[0]==4 {
                    if bytes.as_slice()!=[4,1,0,0]{return Err(CodecError::InvalidLength)}
                    out.peer_retire=true;
                }
                out.quality=true;
            },
        }
    }
    Ok(out)
}
pub(crate) fn encode_authenticated_health(idle_ns:u64,
    receipt:Option<&wbd_codec::Receipt>,quality:Option<&[u8]>,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    encode_authenticated_health_budgeted(idle_ns,receipt,quality,512,0)
}
// One existing authenticated WBC4 Health TLV; no additional wire kind.
// Optional opaque suffix is inside the same Health TLV, bounded by the
// actual per-lane record payload MTU, plus independently randomized 0..256B.
pub(crate) fn encode_authenticated_health_budgeted(idle_ns:u64,
    receipt:Option<&wbd_codec::Receipt>,quality:Option<&[u8]>,
    payload_budget:usize,max_padding:usize,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    encode_authenticated_health_outer_quality_budgeted(idle_ns,receipt,quality,payload_budget,max_padding,None)
}
fn encode_authenticated_health_outer_quality_budgeted(idle_ns:u64,
    receipt:Option<&wbd_codec::Receipt>,quality:Option<&[u8]>,
    payload_budget:usize,max_padding:usize,outer_quality:Option<&OuterQualityReport>,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    let budget=payload_budget.min(512);
    let mut tlvs=Vec::with_capacity(3);
    if let Some(r)=receipt{tlvs.push(wbd_codec::ControlTlv::Receipt(r.clone()))}
    let mut bytes=Vec::with_capacity(10+MAX_HEALTH_SUFFIX);
    bytes.extend_from_slice(&[1,0]);bytes.extend_from_slice(&idle_ns.to_be_bytes());
    let health_index=tlvs.len();
    tlvs.push(wbd_codec::ControlTlv::LegacyHealth(bytes.clone()));
    if let Some(q)=quality{
        if q.is_empty()||q.len()>64{return Err(wbd_codec::CodecError::InvalidLength)}
        tlvs.push(wbd_codec::ControlTlv::LegacyQuality(q.to_vec()));
    }
    let mut initial=wbd_codec::encode_control(&tlvs,budget)?;
    if let Some(report)=outer_quality{
        if budget.saturating_sub(initial.len())>=OUTER_QUALITY_LEN{
            bytes.extend_from_slice(&report.encode());
            tlvs[health_index]=wbd_codec::ControlTlv::LegacyHealth(bytes.clone());
            initial=wbd_codec::encode_control(&tlvs,budget)?;
        }
    }
    let remaining=budget.saturating_sub(initial.len());
    let maximum=remaining.min(max_padding).min(MAX_CONTROL_PADDING);
    if let Some(count)=control_random_below(maximum as u64+1){
        if count>0 {
            let mut suffix=vec![0u8;count as usize];
            if wbd_codec::fill_control_entropy(&mut suffix){
                bytes.extend_from_slice(&suffix);
                tlvs[health_index]=wbd_codec::ControlTlv::LegacyHealth(bytes);
                return wbd_codec::encode_control(&tlvs,budget)
            }
        }
    }
    Ok(initial)
}
/// Send a PLAN027 quality summary with the SAME encrypted Health idle hint.
/// Caller chooses the low-rate schedule and passes genuine matched counts.
pub(crate) fn encode_authenticated_low_rate_quality_live(idle_ns:u64,
    report:&wbd_recovery::LowRateQualityWire,payload_budget:usize,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    let body=report.encode().map_err(|_|wbd_codec::CodecError::InvalidLength)?;
    encode_authenticated_health_live(idle_ns,None,Some(&body),payload_budget)
}

/// Only an actual Rust authenticated Health-dead owner may seal this
/// exact retirement marker. The peer needs unique M3 AEAD/PN and its own
/// generation before this message can request old owner Stop.
pub(crate) fn encode_authenticated_retire_live(idle_ns:u64,payload_budget:usize)
    ->Result<Vec<u8>,wbd_codec::CodecError>{
    encode_authenticated_health_live(idle_ns,None,Some(&[4,1,0,0]),payload_budget)
}

/// Boundary signals share the existing encrypted Health/Quality envelope.
pub(crate) fn encode_authenticated_low_rate_signal_live(idle_ns:u64,
    signal:QualityWindowSignal,payload_budget:usize,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    let body=signal.encode()?;
    encode_authenticated_health_live(idle_ns,None,Some(&body),payload_budget)
}

pub(crate) fn encode_authenticated_health_live(idle_ns:u64,
    receipt:Option<&wbd_codec::Receipt>,quality:Option<&[u8]>,
    payload_budget:usize,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    encode_authenticated_health_budgeted(
        idle_ns,receipt,quality,payload_budget,padding_max())
}

/// Existing kind/idle/Quality semantics; telemetry uses only the bounded
/// Health suffix. Under a genuinely short MTU omit telemetry, not Health.
pub(crate) fn encode_authenticated_health_with_outer_quality_live(idle_ns:u64,
    receipt:Option<&wbd_codec::Receipt>,quality:Option<&[u8]>,
    payload_budget:usize,outer_quality:Option<&OuterQualityReport>,
)->Result<Vec<u8>,wbd_codec::CodecError>{
    encode_authenticated_health_outer_quality_budgeted(idle_ns,receipt,quality,
        payload_budget,padding_max(),outer_quality)
}

#[cfg(test)]
mod outer_quality_tests{
    use super::*;
    fn report(id:u64,tx:u64,rx:u64,uncertain:u64,echo:u64,dwell:u32)->OuterQualityReport{
        OuterQualityReport{sample_id:id,tx,rx,uncertain,echo_id:echo,echo_dwell_us:dwell}
    }
    #[test]
    fn h3354_legacy_and_new_health_suffix_preserve_idle_quality_and_budget(){
        let r=report(5,200,180,0,3,40);
        let b=encode_authenticated_health_outer_quality_budgeted(99,None,None,512,64,Some(&r)).unwrap();
        let c=parse_authenticated_control(&b).unwrap();
        assert_eq!(c.peer_idle_ns,Some(99));assert_eq!(c.outer_quality,Some(r));assert!(!c.quality);
        let b=encode_authenticated_health_outer_quality_budgeted(99,None,Some(&[4,1,0,0]),512,64,Some(&r)).unwrap();
        let c=parse_authenticated_control(&b).unwrap();
        assert!(c.peer_retire);assert_eq!(c.outer_quality,Some(r));
        let b=encode_authenticated_health_outer_quality_budgeted(99,None,None,30,0,Some(&r)).unwrap();
        let c=parse_authenticated_control(&b).unwrap();
        assert_eq!(c.peer_idle_ns,Some(99));assert_eq!(c.outer_quality,None);
        assert_eq!(parse_authenticated_control(&encode_authenticated_health(99,None,None).unwrap()).unwrap().outer_quality,None);
        let mut unknown=r.encode();unknown[5]=2;
        assert_eq!(OuterQualityReport::decode(&unknown),None);
    }
    #[test]
    fn h3355_health_padding_independent_of_telemetry_and_bounded_by_mtu(){
        use wbd_codec::{ControlTlv,CodecError};
        let r=report(5,200,180,0,3,40);
        // Explicit exact boundaries do not depend on the random draw.
        for sample in [None,Some(r)]{
            let make=|padding:usize|{
                let mut body=vec![1,0];body.extend_from_slice(&99u64.to_be_bytes());
                if let Some(r)=sample{body.extend_from_slice(&r.encode());}
                body.resize(body.len()+padding,0xA5);
                wbd_codec::encode_control(&[ControlTlv::LegacyHealth(body)],512).unwrap()
            };
            let decoded=parse_authenticated_control(&make(256)).unwrap();
            assert_eq!(decoded.peer_idle_ns,Some(99));
            assert_eq!(decoded.outer_quality,sample);
            assert_eq!(parse_authenticated_control(&make(257)),Err(CodecError::InvalidLength));
            let base=encode_authenticated_health_outer_quality_budgeted(99,None,Some(&[4,1,0,0]),512,0,sample.as_ref()).unwrap();
            for budget in [30,80,128,512]{
                for _ in 0..16{
                    let frame=encode_authenticated_health_outer_quality_budgeted(99,None,Some(&[4,1,0,0]),budget,256,sample.as_ref()).unwrap();
                    assert!(frame.len()<=budget && frame.len()<=base.len()+256);
                    let c=parse_authenticated_control(&frame).unwrap();
                    assert_eq!(c.peer_idle_ns,Some(99));assert!(c.peer_retire);
                    assert_eq!(c.outer_quality,if budget>=base.len(){sample}else{None});
                }
            }
        }
    }
    #[test]
    fn h3355_circular_histories_keep_order_over_three_days_and_u32_boundary(){
        let q=OuterQuality::new(false);
        let base=u64::from(u32::MAX)-100;
        q.note_tx(base,0);q.note_rx(base);
        {
            let mut s=q.state.lock().unwrap();
            s.next_id=u64::from(u32::MAX)-4;
        }
        let step=5*SECOND_NS;
        let count=3*24*60*60/5;
        let mut echo=0;
        let mut capacities=None;
        for i in 1..=count{
            let now=i*step;
            q.note_tx(10_000,0);q.note_rx(9_500);
            let sent=q.prepare(now);
            q.on_health(now,report(u64::from(u32::MAX)-4+i,base+i*10_000,base+i*9_000,0,echo,if echo==0{0}else{4_600_000}));
            echo=sent.sample_id;
            if i==1||i%(24*60*60/5)==0{
                let s=q.state.lock().unwrap();
                let cap=(s.sent.capacity(),s.pairs.capacity());
                assert!(cap.0>=OUTER_QUALITY_MAX_SAMPLES&&cap.1>=OUTER_QUALITY_MAX_SAMPLES);
                if let Some(expected)=capacities{assert_eq!(cap,expected)}else{capacities=Some(cap)}
                if i>1{
                    assert_eq!(s.sent.len(),OUTER_QUALITY_MAX_SAMPLES);
                    assert_eq!(s.pairs.len(),OUTER_QUALITY_MAX_SAMPLES);
                    assert!(s.sent.iter().zip(s.sent.iter().skip(1)).all(|(a,b)|a.0+1==b.0&&a.1<b.1));
                    assert!(s.pairs.iter().zip(s.pairs.iter().skip(1)).all(|(a,b)|a.at<b.at&&a.peer.sample_id<b.peer.sample_id));
                }
            }
        }
        let end=count*step;
        let oldest=q.state.lock().unwrap().pairs.front().unwrap().peer.sample_id;
        // Coalescing into an already full ring's final bucket does not
        // consume an oldest slot or discard its retained RTT witness.
        q.on_health(end+SECOND_NS,report(u64::from(u32::MAX)-3+count,base+count*10_000,base+count*9_000,0,echo,1_000_000));
        {let s=q.state.lock().unwrap();
            assert_eq!(s.pairs.len(),OUTER_QUALITY_MAX_SAMPLES);
            assert_eq!(s.pairs.front().unwrap().peer.sample_id,oldest);
        }
        let snapshot=q.snapshot(end+2*SECOND_NS);
        assert_eq!(snapshot.age_ms,Some(1000));
        for w in snapshot.windows{
            assert!(!w.partial);
            assert_eq!((w.up_loss_bp,w.down_loss_bp),(Some(500),Some(1000)));
            assert_eq!(w.rtt_p50_ms,Some(400));
            assert!(w.up_sent>=((w.minutes*60/5)-2)*10_000);
        }
        // An old, reordered post-wrap report is not a new peer observation.
        q.on_health(end+3*SECOND_NS,report(u64::from(u32::MAX),0,0,0,0,0));
        assert_eq!(q.snapshot(end+3*SECOND_NS).age_ms,Some(2000));
    }
    #[test]
    fn h3354_loss_window_direction_and_immediate_partial(){
        let q=OuterQuality::new(false);
        q.note_tx(100,0);q.note_rx(100);
        q.on_health(SECOND_NS,report(1,100,100,0,0,0));
        let a=q.snapshot(SECOND_NS);
        assert_eq!(a.windows[0].up_loss_bp,None);
        q.note_tx(100,0);q.note_rx(95);
        q.on_health(2*SECOND_NS,report(3,200,90+100,0,0,0));
        let a=q.snapshot(2*SECOND_NS);
        assert_eq!((a.windows[0].up_loss_bp,a.windows[0].down_loss_bp),(Some(500),Some(1000)));
        assert!(a.windows.iter().all(|w|w.partial));
        assert_eq!(a.windows[0].coverage_ms,1000);
        q.on_health(3*SECOND_NS,report(2,199,199,0,0,0)); // reordered
        assert_eq!(q.snapshot(3*SECOND_NS).age_ms,Some(1000));
        q.note_tx(7,10);q.note_rx(8);
        q.on_health(4*SECOND_NS,report(4,208,198,0,0,0));
        assert_eq!(q.snapshot(4*SECOND_NS).windows[0].down_loss_bp,None);
        assert_eq!(OuterQuality::loss(8,8,0),Some(0));
        assert_eq!(OuterQuality::loss(7,0,0),None);
        assert_eq!(OuterQuality::loss(100,101,0),Some(0));
        assert_eq!(OuterQuality::loss(100,110,0),None);
        assert_eq!(OuterQuality::loss(100,100,10),None);
    }
    #[test]
    fn h3354_echo_uses_only_local_clock_and_remote_residence_not_repeated(){
        let q=OuterQuality::new(false);
        let sent=q.prepare(SECOND_NS);
        q.on_health(2*SECOND_NS,report(1,20,20,0,sent.sample_id,600_000));
        let r=q.snapshot(2*SECOND_NS);
        assert_eq!(r.windows[0].rtt_p50_ms,Some(400));
        let echo=q.prepare(3*SECOND_NS);
        assert_eq!(echo.echo_id,1);assert_eq!(echo.echo_dwell_us,1_000_000);
        q.on_health(3*SECOND_NS,report(2,30,30,0,sent.sample_id,600_000));
        assert_eq!(q.snapshot(3*SECOND_NS).windows[0].rtt_samples,1);
        q.on_health(4*SECOND_NS,report(3,40,40,0,echo.sample_id,2_000_000));
        assert_eq!(q.snapshot(4*SECOND_NS).windows[0].rtt_samples,1);
        let new=OuterQuality::new(false);
        assert_eq!(new.snapshot(4*SECOND_NS).age_ms,None);
        assert_eq!(new.prepare(4*SECOND_NS).echo_id,0);
    }
    #[test]
    fn h3354_existing_auto_controls_piggyback_only_when_due(){
        let q=OuterQuality::new(false);
        let period=15*SECOND_NS;
        assert!(q.prepare_if_due(SECOND_NS,period).is_some());
        for i in 2..16{assert!(q.prepare_if_due(i*SECOND_NS,period).is_none());}
        assert!(q.prepare_if_due(16*SECOND_NS,period).is_some());
        assert!(q.prepare_if_due(17*SECOND_NS,period).is_none());
    }
    #[test]
    fn h3354_rolling_window_bounded_and_old_snapshot_retained(){
        let q=OuterQuality::new(false);
        for i in 1..=4000{
            q.note_tx(10,0);q.note_rx(10);
            q.prepare(i*SECOND_NS);
            q.on_health(i*SECOND_NS,report(i,i*10,i*10,0,0,0));
        }
        let s=q.state.lock().unwrap();
        assert_eq!(s.pairs.len(),720);assert_eq!(s.sent.len(),720);drop(s);
        let r=q.snapshot(4100*SECOND_NS);
        assert_eq!(r.age_ms,Some(100_000));
        assert!((295_000..=300_000).contains(&r.windows[0].coverage_ms));
        assert_eq!(r.windows[0].up_loss_bp,Some(0));
        assert!(!r.windows[2].partial);
    }
}

#[cfg(test)]
mod wire_tests{
    use super::*;
    use wbd_codec::{ControlTlv,CodecError,Receipt,ReceiptPage};
    #[test]
    fn health_only_and_merged_receipt_quality_share_canonical_wbc4(){
        let idle=72_000_000_000u64;
        let only=encode_authenticated_health(idle,None,None).unwrap();
        let parsed=parse_authenticated_control(&only).unwrap();
        assert_eq!(parsed.peer_idle_ns,Some(idle));
        assert_eq!(parsed.receipt,None);
        let r=Receipt{largest_data_pn:8,ack_delay_us:0,report_seq:5,
            pages:vec![ReceiptPage{base_pn:0,bitmap:[0;32]}]};
        let merged=encode_authenticated_health(idle,Some(&r),Some(&[1,2])).unwrap();
        let parsed=parse_authenticated_control(&merged).unwrap();
        assert_eq!(parsed.receipt,Some(r));
        assert_eq!(parsed.peer_idle_ns,Some(idle));
        assert!(parsed.quality);
    }
    #[test]
    fn native_control_optional_padding_is_bounded_and_preserves_authenticated_idle(){
        let idle=41_000_000_000u64;
        for _ in 0..32{
            let frame=encode_authenticated_health_budgeted(idle,None,None,50,64).unwrap();
            assert!(frame.len()<=50);
            assert_eq!(parse_authenticated_control(&frame).unwrap().peer_idle_ns,Some(idle));
        }
        assert_eq!(encode_authenticated_health_budgeted(idle,None,None,512,0).unwrap(),
                   encode_authenticated_health(idle,None,None).unwrap());
        let mut bad=vec![1,0];bad.extend_from_slice(&idle.to_be_bytes());
        bad.extend_from_slice(&[0;MAX_CONTROL_PADDING+1]);
        let invalid=wbd_codec::encode_control(&[ControlTlv::LegacyHealth(bad)],512).unwrap();
        assert_eq!(parse_authenticated_control(&invalid),Err(CodecError::InvalidLength));
    }
    #[test]
    fn retire_requires_explicit_exact_authenticated_control_variant(){
        let body=encode_authenticated_retire_live(1234,128).unwrap();
        let decoded=parse_authenticated_control(&body).unwrap();
        assert!(decoded.peer_retire);
        assert_eq!(decoded.peer_idle_ns,Some(1234));
        assert!(decoded.low_rate_signal.is_none());
        assert!(decoded.low_rate_quality.is_none());
        let bad=wbd_codec::encode_control(&[ControlTlv::LegacyQuality(vec![4,1,0,1])],128).unwrap();
        assert_eq!(parse_authenticated_control(&bad),Err(CodecError::InvalidLength));
        assert!(!parse_authenticated_control(&encode_authenticated_health(7,None,None).unwrap()).unwrap().peer_retire);
    }
    #[test]
    fn bad_health_repeated_hint_and_oversize_quality_do_not_become_evidence(){
        let small=wbd_codec::encode_control(&[ControlTlv::LegacyHealth(vec![1])],512).unwrap();
        assert_eq!(parse_authenticated_control(&small),Err(CodecError::InvalidLength));
        let bytes=vec![1,0,0,0,0,0,0,0,0,0];
        let duplicate=wbd_codec::encode_control(&[
            ControlTlv::LegacyHealth(bytes.clone()),ControlTlv::LegacyHealth(bytes)],512).unwrap();
        assert_eq!(parse_authenticated_control(&duplicate),Err(CodecError::InvalidLength));
        assert_eq!(encode_authenticated_health(0,None,Some(&[])),Err(CodecError::InvalidLength));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_server_commit_random_count_spacing_and_failed_copy(){
        let mut counts=std::collections::BTreeSet::new();
        let mut gaps=std::collections::BTreeSet::new();
        for _ in 0..128 {
            let at=10_001_000;
            let mut h=HealthClock::new(HealthPolicy::default_connected(),at);
            h.arm_server_cold_commit(at);
            let count=h.cold_group_receipts_left;
            assert!((3..=5).contains(&count));
            counts.insert(count);
            assert!(h.tx_due(at));
            h.on_health_send_result(at,false);
            assert!(!h.tx_due(at+MIN_RETRY_NS-1));
            let mut now=at+MIN_RETRY_NS;
            for index in 0..count {
                assert_eq!(h.control_due(now),ControlDue::Health);
                h.on_health_send_result(now,true);
                if index+1<count {
                    let next=h.next_tx_deadline().unwrap();
                    let gap=next-now;
                    assert!((225_000_000..=575_000_000).contains(&gap));
                    gaps.insert(gap);
                    assert!(!h.tx_due(next-1));
                    now=next;
                }
            }
            assert_eq!(h.cold_group_receipts_left,0);
            assert!(!h.tx_due(now+SECOND_NS));
            assert_eq!(h.local_idle_ns(now),now-at);
        }
        assert!(counts.len()>1,"server cold packet count not randomized");
        assert!(gaps.len()>1,"server cold interpacket delay not randomized");
    }
    #[test]
    fn cold_client_receiver_proof_randomized_bounded_and_no_fake_business(){
        let mut counts=std::collections::BTreeSet::new();
        let mut gaps=std::collections::BTreeSet::new();
        for _ in 0..128 {
            let at=5_000_000_000;
            let mut h=HealthClock::new(HealthPolicy::default_connected(),at);
            h.arm_client_cold_ready(at);
            let count=h.cold_group_receipts_left;
            assert!((4..=7).contains(&count));
            counts.insert(count);
            assert_eq!(h.control_due(at),ControlDue::Health);
            h.on_health_send_result(at,false);
            assert_eq!(h.control_due(at+MIN_RETRY_NS),ControlDue::Health);
            let mut now=at+MIN_RETRY_NS;
            for index in 0..count {
                assert_eq!(h.control_due(now),ControlDue::Health);
                h.on_health_send_result(now,true);
                if index+1<count{
                    let next=h.next_tx_deadline().unwrap();
                    let gap=next-now;
                    assert!((225_000_000..=575_000_000).contains(&gap));
                    gaps.insert(gap);
                    assert!(!h.tx_due(next-1));
                    now=next;
                }
            }
            assert!(now-(at+MIN_RETRY_NS)<=3_450_000_000);
            assert_eq!(h.cold_group_receipts_left,0);
            assert!(!h.tx_due(now+SECOND_NS));
            assert!(h.next_tx_deadline().is_some_and(|due|
                due>=now+13_500_000_000 && due<=now+16_500_000_000));
            assert_eq!(h.local_idle_ns(now),now-at);
            assert_eq!(h.policy().interval_ns(),15*SECOND_NS);
        }
        assert!(counts.len()>1,"client cold packet count not randomized");
        assert!(gaps.len()>1,"client cold interpacket delay not randomized");
    }
    #[test]
    fn only_canonical_game_health_hint_is_cold_peer_proof(){
        let activity=AuthenticatedActivity::default();
        assert!(!activity.has_verified_peer_health());
        activity.record_batch(100,0,None);
        assert!(!activity.has_verified_peer_health());
        activity.record_batch(101,0,Some((101,0)));
        assert!(activity.has_verified_peer_health());
    }

    #[test]
    fn h2225_authenticated_inbound_age_distinguishes_upload_from_verified_retire(){
        let s=SECOND_NS;
        let mut h=HealthClock::new(HealthPolicy::default_connected(),10*s);
        assert_eq!(h.last_authenticated_age_ns(21*s),None);
        assert_eq!(h.attached_age_ns(21*s),11*s);
        h.on_authenticated_control(20*s);
        h.on_local_business(99*s); // local outgoing upload cannot refresh peer
        assert_eq!(h.last_authenticated_age_ns(110*s),Some(90*s));
        assert_eq!(h.local_business_age_ns(110*s),11*s);
        assert!(h.unhealthy(110*s));
        assert!(!h.peer_retired());
        // A replay-unique explicit retired peer is a DIFFERENT cause,
        // even when the last valid inbound DATA was just received.
        h.clear_on_new_incarnation(112*s);
        h.on_authenticated_control(113*s);
        h.on_authenticated_peer_retire(114*s);
        assert!(h.peer_retired());
        assert_eq!(h.last_authenticated_age_ns(114*s),Some(0));
        assert!(h.unhealthy(114*s));
        assert_eq!(h.attached_age_ns(114*s),2*s);
    }

    const S:u64=SECOND_NS;
    fn default()->HealthClock{HealthClock::new(HealthPolicy::default_connected(),0)}
    #[test]
    fn explicit_retire_does_not_shortcut_policy_without_a_verified_event(){
        let mut clock=HealthClock::new(HealthPolicy::default_connected(),0);
        let signal=AuthenticatedActivity::default();
        clock.on_authenticated_control(20*SECOND_NS);
        assert!(!clock.unhealthy(21*SECOND_NS));
        signal.record_peer_retire(21*SECOND_NS);
        signal.absorb(&mut clock);
        assert!(clock.peer_retired());
        assert!(clock.unhealthy(21*SECOND_NS));
        clock.clear_on_new_incarnation(22*SECOND_NS);
        assert!(!clock.unhealthy(23*SECOND_NS));
        let mut later=HealthClock::new(HealthPolicy::default_connected(),30*SECOND_NS);
        signal.absorb(&mut later);
        assert!(!later.unhealthy(31*SECOND_NS));
    }
    #[test]
    fn original_15s_90s_and_three_intervals_are_enforced(){
        assert!(HealthPolicy::new(15*S,90*S,None).is_some());
        assert!(HealthPolicy::new(30*S,89*S,None).is_none());
        assert!(HealthPolicy::new(0,90*S,None).is_none());
        assert!(HealthPolicy::new(15*S,90*S,Some(0)).is_none());
        assert_eq!(default().next_deadline(),Some(15*S));
    }
    #[test]
    fn authenticated_health_keeps_idle_tunnel_alive_without_business(){
        let mut c=default();
        for _ in 1..=12 {
            let now=c.next_tx_deadline().unwrap();
            assert_eq!(c.control_due(now),ControlDue::Health);
            c.on_health_send_result(now,true);
            let next=c.next_tx_deadline().unwrap();
            assert!((now+13*S+S/2..=now+16*S+S/2).contains(&next));
            c.on_authenticated_control(now);
            assert!(!c.unhealthy(now));
        }
        assert_eq!(c.last_business,0);
        assert!(!c.server_can_dormant(180*S));
    }
    #[test]
    fn frequent_receipt_without_idle_hint_never_retimes_health_or_sends_random_padding(){
        let mut clock=default();
        for ms in 1..15_000u64{
            // A real M2 bitmap can be much more frequent than old Quality.
            // No Health TLV => no 15s deadline refresh, no secret RNG.
            clock.on_merged_control_sent(ms*1_000_000,false);
            assert_eq!(clock.next_tx_deadline(),Some(15*S));
        }
        assert_eq!(clock.control_due(15*S),ControlDue::Health);
        clock.on_merged_control_sent(15*S,true);
        let next=clock.next_tx_deadline().unwrap();
        assert!((28*S+S/2..=31*S+S/2).contains(&next));
        assert_eq!(clock.last_business,0);
    }
    #[test]
    fn failure_retries_at_one_second_without_claiming_keepalive_success(){
        let mut c=default();
        assert_eq!(c.control_due(15*S),ControlDue::Health);
        c.on_health_send_result(15*S,false);
        assert_eq!(c.control_due(15*S+1),ControlDue::None);
        assert_eq!(c.next_deadline(),Some(16*S));
        assert_eq!(c.control_due(16*S),ControlDue::Health);
        c.on_merged_control_sent(16*S,false);
        assert_eq!(c.control_due(16*S),ControlDue::Health);
        c.on_merged_control_sent(16*S,true);
        let next=c.next_deadline().unwrap();
        assert!((29*S+S/2..=32*S+S/2).contains(&next));
    }
    #[test]
    fn missing_authenticated_records_becomes_dead_not_dormant(){
        let mut c=HealthClock::new(HealthPolicy::new(15*S,90*S,Some(60*S)).unwrap(),0);
        assert_eq!(c.control_due(89*S),ControlDue::Health);
        assert_eq!(c.control_due(90*S),ControlDue::DeadPeer);
        assert!(!c.server_can_dormant(180*S));
        c.on_authenticated_control(90*S);
        assert!(!c.unhealthy(120*S));
        assert!(!c.server_can_dormant(120*S));
    }
    #[test]
    fn idle_hint_is_not_business_and_server_requires_verified_fin(){
        let policy=HealthPolicy::new(15*S,90*S,Some(60*S)).unwrap();
        let mut client=HealthClock::new(policy,0);
        let mut server=HealthClock::new(policy,0);
        client.on_peer_idle_hint(60*S,60*S);
        assert!(client.client_can_offer_fin(60*S));
        assert!(!server.server_can_dormant(70*S));
        server.on_authenticated_control(70*S);
        assert!(!server.server_can_dormant(70*S));
        server.on_verified_peer_fin();
        assert!(server.server_can_dormant(70*S));
        client.on_local_business(71*S);
        assert!(!client.client_can_offer_fin(72*S));
        assert!(!client.client_can_offer_fin(100*S));
    }
    #[test]
    fn stale_health_and_replaced_incarnation_are_not_alive_or_fin(){
        let policy=HealthPolicy::new(15*S,90*S,Some(60*S)).unwrap();
        let mut c=HealthClock::new(policy,0);
        c.on_peer_idle_hint(60*S,60*S);
        assert!(!c.client_can_offer_fin(91*S));
        c.on_verified_peer_fin();
        c.clear_on_new_incarnation(100*S);
        assert!(!c.server_can_dormant(200*S));
        assert!(!c.client_can_offer_fin(200*S));
        c.stopped();
        assert_eq!(c.next_deadline(),None);
        assert_eq!(c.control_due(300*S),ControlDue::None);
    }

    #[test]
    fn r1_plan027_authenticated_quality_start_close_canonical_and_fail_closed(){
        let start=QualityWindowSignal{
            kind:QualitySignalKind::Start,id:12,first:100,last:1123,
            first_sent:0,complete:false,capacity_limited:false,
        };
        let close=QualityWindowSignal{
            kind:QualitySignalKind::Close,first_sent:1024,complete:true,..start
        };
        for event in [start,close]{
            let body=event.encode().unwrap();
            assert_eq!(QualityWindowSignal::decode(&body),Ok(event));
            let wire=encode_authenticated_low_rate_signal_live(
                900_000_000,event,512).unwrap();
            let parsed=parse_authenticated_control(&wire).unwrap();
            assert_eq!(parsed.low_rate_signal,Some(event));
            assert_eq!(parsed.low_rate_quality,None);
            assert_eq!(parsed.receipt,None);
            assert_eq!(parsed.peer_idle_ns,Some(900_000_000));
        }
        assert!(encode_authenticated_low_rate_signal_live(0,start,8).is_err());
        assert!(QualityWindowSignal{first_sent:1,..start}.encode().is_err());
        assert!(QualityWindowSignal{last:1124,..close}.encode().is_err());
        assert!(QualityWindowSignal{capacity_limited:true,..close}.encode().is_err());
        let mut bad=start.encode().unwrap();bad[3]=1;
        let wire=encode_authenticated_health(0,None,Some(&bad)).unwrap();
        assert!(parse_authenticated_control(&wire).is_err());
        bad=start.encode().unwrap();bad[1]=7;
        let wire=encode_authenticated_health(0,None,Some(&bad)).unwrap();
        assert!(parse_authenticated_control(&wire).is_err());
        bad=start.encode().unwrap();bad[28]=1;
        let wire=encode_authenticated_health(0,None,Some(&bad)).unwrap();
        assert!(parse_authenticated_control(&wire).is_err());
        let body=start.encode().unwrap();
        let wire=encode_authenticated_health(0,None,Some(&body[..31])).unwrap();
        assert!(parse_authenticated_control(&wire).is_err());
        let mut report=wbd_recovery::LowRateQualityWire{
            id:12,first:100,last:1123,first_sent:1,
            received_unique:1,possibly_repaired:0,
            mature:true,complete:true,capacity_limited:false,
        }.encode().unwrap().to_vec();
        report.pop();
        let wire=encode_authenticated_health(0,None,Some(&report)).unwrap();
        assert!(parse_authenticated_control(&wire).is_err());
    }

    #[test]
    fn r1_plan027_authenticated_signal_to_mature_wire_without_receipt(){
        use wbd_recovery::quality_window::{ReceiveWindows,SendHistory,
            ClosedWindow,WindowKey,QualityError};
        use wbd_recovery::WireDirection;
        use wbd_types::{TunnelKey,LaneKey,MonoNs,RecordPn};
        let lane=LaneKey{tunnel:TunnelKey{slot:7,generation:8},
            slot:2,generation:9};
        let epoch=[3;16];
        let direction=WireDirection::ClientToServer;
        let key=WindowKey{lane,epoch,direction,id:42,
            first:RecordPn(100),last:RecordPn(109)};
        let start=QualityWindowSignal{kind:QualitySignalKind::Start,
            id:42,first:100,last:109,first_sent:0,complete:false,
            capacity_limited:false};
        let close=QualityWindowSignal{kind:QualitySignalKind::Close,
            first_sent:2,complete:true,..start};
        let mut rx=ReceiveWindows::new(lane,epoch,direction);
        let parsed=parse_authenticated_control(
            &encode_authenticated_low_rate_signal_live(0,start,512).unwrap()
        ).unwrap();
        assert_eq!(parsed.receipt,None);
        apply_authenticated_quality_signal(&mut rx,lane,epoch,direction,
            parsed.low_rate_signal.unwrap(),MonoNs(0)).unwrap();
        assert!(rx.on_unique_data(RecordPn(100),false));
        let parsed=parse_authenticated_control(
            &encode_authenticated_low_rate_signal_live(0,close,512).unwrap()
        ).unwrap();
        apply_authenticated_quality_signal(&mut rx,lane,epoch,direction,
            parsed.low_rate_signal.unwrap(),MonoNs(1_000_000_000)).unwrap();
        assert_eq!(rx.report_wire(key,MonoNs(3_999_999_999)),
            Err(QualityError::NotMature));
        let wire=rx.report_wire(key,MonoNs(4_000_000_000)).unwrap();
        let encoded=encode_authenticated_low_rate_quality_live(0,&wire,512).unwrap();
        let summary=parse_authenticated_control(&encoded).unwrap();
        let mut tx=SendHistory::new(lane,epoch,direction);
        tx.close(ClosedWindow{key,first_sent:2,
            closed_at:MonoNs(1_000_000_000),
            complete:true,capacity_limited:false}).unwrap();
        assert_eq!(tx.assess_wire(summary.low_rate_quality.unwrap(),
            MonoNs(4_000_000_000)).unwrap().lower,1);
    }

    #[test]
    fn r1_plan027_low_rate_quality_health_v2_authenticated_wire_roundtrip(){
        use wbd_recovery::LowRateQualityWire;
        let report=LowRateQualityWire{id:5,first:90,last:99,
            first_sent:10,received_unique:8,possibly_repaired:1,
            mature:true,complete:true,capacity_limited:false};
        let wire=encode_authenticated_low_rate_quality_live(500_000_000,&report,512).unwrap();
        let checked=parse_authenticated_control(&wire).unwrap();
        assert_eq!(checked.low_rate_quality,Some(report));
        assert!(checked.quality);
        assert_eq!(checked.peer_idle_ns,Some(500_000_000));
        assert!(encode_authenticated_low_rate_quality_live(0,&report,8).is_err());
        let mut invalid=report.encode().unwrap();invalid[32]=1;
        let tamper=encode_authenticated_health(0,None,Some(&invalid)).unwrap();
        assert!(parse_authenticated_control(&tamper).is_err());
    }

}

#[cfg(test)]
mod m0_plan028_client_ready_cold_tests{
    use super::*;
    #[test]
    fn replacement_client_one_existing_health_without_extra_periodic_probe(){
        let mut clock=HealthClock::new(HealthPolicy::default_connected(),100_000_000);
        assert!(!clock.tx_due(100_000_000),"first generation unchanged");
        clock.arm_client_cold_ready(200_000_000);
        assert!(clock.tx_due(200_000_000),"B sends native authenticated kind0");
        clock.on_health_send_result(201_000_000,true);
        assert!(!clock.tx_due(202_000_000),"only one cold readiness receipt");
        assert!(clock.next_tx_deadline().unwrap()>202_000_000);
    }
}


#[cfg(test)]
#[test]
fn explicit_keepalive_range_bounds_initial_and_committed_sends(){
    let s = SECOND_NS;
    let policy = HealthPolicy::with_range(3*s,7*s,30*s,None).unwrap();
    for _ in 0..64{
        let mut clock = HealthClock::new(policy,10*s);
        assert!((13*s..=17*s).contains(&clock.next_health));
        let due = clock.next_health;
        clock.on_health_send_result(due,false);
        assert_eq!(clock.next_health,due);
        clock.on_health_send_result(due+s,true);
        assert!((due+4*s..=due+8*s).contains(&clock.next_health));
    }
    let exact=HealthPolicy::with_range(3*s,3*s,9*s,None).unwrap();
    assert_eq!(HealthClock::new(exact,10*s).next_health,13*s);
    assert!(HealthPolicy::with_range(7*s,3*s,30*s,None).is_none());
    assert!(HealthPolicy::with_range(3*s,7*s,20*s,None).is_none());
    assert_eq!(HealthClock::new(HealthPolicy::default_connected(),10*s).next_health,25*s);
}
