//! Optional H3220 aggregate actual-copy source budget (outer IPv4/IPv6 bytes).
//! This is NOT a physical link rate guarantee; kernel/driver credit remains
//! authoritative. Only gates new source admission; existing repair,
//! authenticated feedback/health and retransmits remain independently due.
//! All actually-copied outer bytes are charged, including those bypassing
//! source admission. No speculative debit/credit for an uncopied descriptor.
const NS_PER_SEC:i128=1_000_000_000;
// Conservative one frame floor for the current <=1500-byte outer IP budget.
pub(crate) const MAX_LINK:usize=2048;
const MAX_BURST:u64=128*1024;
const BURST_NS:i128=2_000_000;
pub(crate) fn relay_configured_rate()->Option<u32>{
    parse_rate(std::env::var_os("WBD_H3225_UPLINK_WIRE_MBIT").as_deref())
}
pub(crate) fn linux_relay_configured_rate()->Option<u32>{
    parse_rate(std::env::var_os("WBD_H3227_UPLINK_WIRE_MBIT").as_deref())
}
pub(crate) const WIRE_BUDGET_ENV:&str="WBD_H3220_UPLINK_WIRE_MBIT";

fn parse_rate(value:Option<&std::ffi::OsStr>)->Option<u32>{
    let s=value?.to_str()?;
    if s.is_empty()||!s.bytes().all(|c|c.is_ascii_digit()){return None}
    let rate=s.parse::<u32>().ok()?;
    (1..=1000).contains(&rate).then_some(rate)
}
/// Cold-only explicit switch. Absent/invalid (including 0) means OFF.
pub(crate) fn configured_rate()->Option<u32>{
    parse_rate(std::env::var_os(WIRE_BUDGET_ENV).as_deref())
}
#[derive(Debug)]
pub(crate) struct WireSourceBudget{
    rate_mbit:u32,rate_bytes_sec:i128,burst_bytes:u64,
    // Signed numerator in units of bytes * NS_PER_SEC. Debt may be large:
    // never discard it merely because the burst's positive cap was reached.
    balance_fp:i128,
    start_ns:u64,last_ns:u64,last_total:u64,
    charged_bytes:u64,paused:u64,rebases:u64,
}
impl WireSourceBudget{
    pub(crate) fn new(rate_mbit:u32,now_ns:u64,total:u64)->Self{
        assert!((1..=1000).contains(&rate_mbit));
        let rate_bytes_sec=i128::from(rate_mbit)*125_000;
        let burst_bytes=((rate_bytes_sec*BURST_NS/NS_PER_SEC) as u64)
            .clamp(MAX_LINK as u64,MAX_BURST);
        Self{rate_mbit,rate_bytes_sec,burst_bytes,
            balance_fp:i128::from(burst_bytes)*NS_PER_SEC,
            start_ns:now_ns,last_ns:now_ns,last_total:total,charged_bytes:0,paused:0,rebases:0}
    }
    pub(crate) fn from_env(now_ns:u64,total:u64)->Option<Self>{
        configured_rate().map(|rate|Self::new(rate,now_ns,total))
    }
    fn burst_fp(&self)->i128{i128::from(self.burst_bytes)*NS_PER_SEC}
    fn refill(&mut self,now_ns:u64){
        // An observation older than the last one cannot mint extra credit,
        // nor move the monotonic watermark backward.
        let elapsed=now_ns.saturating_sub(self.last_ns);
        self.last_ns=self.last_ns.max(now_ns);
        let refill=i128::from(elapsed).saturating_mul(self.rate_bytes_sec);
        self.balance_fp=self.balance_fp.saturating_add(refill).min(self.burst_fp());
    }
    pub(crate) fn refresh(&mut self,now_ns:u64,total:u64){
        self.refill(now_ns);
        // The caller can rebase an explicitly replaced counter even if its
        // new value is higher. A numerical rollback is automatically treated
        // as a generation reset, never a huge unsigned copy credit or debt.
        if total<self.last_total{
            self.last_total=total;self.rebases=self.rebases.saturating_add(1);return
        }
        let copied=total-self.last_total;self.last_total=total;
        self.charged_bytes=self.charged_bytes.saturating_add(copied);
        self.balance_fp=self.balance_fp.saturating_sub(i128::from(copied).saturating_mul(NS_PER_SEC));
    }
    /// Explicit counter identity transition. Refill by real elapsed time,
    /// retain existing debt and positive burst cap; do not count old bytes.
    pub(crate) fn rebase(&mut self,now_ns:u64,total:u64){
        self.refill(now_ns);self.last_total=total;self.rebases=self.rebases.saturating_add(1);
    }
    fn estimate_fp(frame_est:usize)->i128{((if frame_est==0{MAX_LINK}else{frame_est}) as i128).saturating_mul(NS_PER_SEC)}
    /// Admission estimate only, not a withdrawal: charge actual copied
    /// bytes with refresh() afterwards. Reuse caller's original maximum.
    /// Refresh at the original owner turn and after its completed copy;
    /// a returned cap=0 must NOT suppress existing due repair/control.
    pub(crate) fn source_cap(&mut self,max:usize,frame_est:usize)->usize{
        if max==0{return 0}
        let est=Self::estimate_fp(frame_est);
        let cap=if self.balance_fp<=0{0}
        else if est>self.burst_fp(){
            // Unusually large indivisible source only when fully refilled;
            // otherwise it could be perpetually unrepresentable by the cap.
            usize::from(self.balance_fp>=self.burst_fp())
        }else{
            usize::try_from(self.balance_fp/est).unwrap_or(usize::MAX).min(max)
        };
        if cap==0{self.paused=self.paused.saturating_add(1);}
        cap
    }
    /// Time until one estimated source can be admitted. Cap this wait at
    /// the caller's existing earliest timer/feedback/repair/wake deadline.
    /// Never wait for a full batch, never busy-spin on a gated ready source.
    pub(crate) fn wait_ms(&self,frame_est:usize)->u32{
        let need=Self::estimate_fp(frame_est).min(self.burst_fp());
        let deficit=need.saturating_sub(self.balance_fp).max(0);
        let per_ms=self.rate_bytes_sec*1_000_000;
        let ms=deficit/per_ms+i128::from(deficit%per_ms!=0);
        u32::try_from(ms).unwrap_or(u32::MAX)
    }
    pub(crate) fn rate_mbit(&self)->u32{self.rate_mbit}
    pub(crate) fn burst_bytes(&self)->u64{self.burst_bytes}
    pub(crate) fn charged_bytes(&self)->u64{self.charged_bytes}
    pub(crate) fn paused(&self)->u64{self.paused}
    pub(crate) fn debt_bytes(&self)->u64{
        let debt=self.balance_fp.saturating_neg().max(0);
        u64::try_from(debt/NS_PER_SEC+i128::from(debt%NS_PER_SEC!=0)).unwrap_or(u64::MAX)
    }
    pub(crate) fn elapsed_ns(&self)->u64{self.last_ns.saturating_sub(self.start_ns)}
    pub(crate) fn rebases(&self)->u64{self.rebases}
    pub(crate) fn stop_log(&self,role:&str,mode:&str){
        eprintln!("H3220_UPLINK_WIRE_BUDGET_STOP role={} mode={} rate_mbit={} burst_bytes={} charged_bytes={} paused={} debt_bytes={} elapsed_ns={} rebases={}",
            role,mode,self.rate_mbit(),self.burst_bytes(),self.charged_bytes(),self.paused(),self.debt_bytes(),self.elapsed_ns(),self.rebases());
    }
}

/// Separate conservative prospective business-payload ledger. Actual outer
/// copied bytes remain in WireSourceBudget; this is not double settlement.
/// Only accepted receive-ring -> Middle relay bytes consume this credit.
pub(crate) struct RelayForecast {
    rate_bytes_sec:i128, balance_fp:i128, burst_fp:i128,
    last_ns:u64, outstanding:usize, used:u64, pub(crate) grants:u64,
    pub(crate) gated:u64,
}
impl RelayForecast{
    pub(crate) fn new(rate_mbit:u32,fixed:bool,now:u64)->Self{
        // Conservative Fixed source envelope, not an exact parity count.
        // Off leaves room for record headers, retransmissions and controls.
        let gross=i128::from(rate_mbit)*125_000;
        let rate_bytes_sec=if fixed{gross/3}else{gross*4/5};
        let burst_fp=(rate_bytes_sec*4_000_000).max(2048*NS_PER_SEC);
        Self{rate_bytes_sec,balance_fp:burst_fp,burst_fp,last_ns:now,outstanding:0,used:0,grants:0,gated:0}
    }
    pub(crate) fn settle(&mut self,remaining:usize){
        let n=self.outstanding.saturating_sub(remaining);
        self.balance_fp=self.balance_fp.saturating_sub((n as i128)*NS_PER_SEC);
        self.used=self.used.saturating_add(n as u64);self.outstanding=0;
    }
    pub(crate) fn grant(&mut self,now:u64,wire_debt:u64)->usize{
        let elapsed=now.saturating_sub(self.last_ns);self.last_ns=self.last_ns.max(now);
        self.balance_fp=self.balance_fp.saturating_add(i128::from(elapsed)*self.rate_bytes_sec).min(self.burst_fp);
        // Accommodate bounded already-committed parity/repair debt, not
        // uncontrolled new application data. Do NOT gate due traffic.
        let n=if wire_debt>32*1024{0}else{
            usize::try_from((self.balance_fp/NS_PER_SEC).max(0)).unwrap_or(usize::MAX).min(32*1024)
        };
        let n=if n<1300{0}else{n};
        self.outstanding=n;self.grants+=u64::from(n!=0);self.gated+=u64::from(n==0);n
    }
    pub(crate) fn used(&self)->u64{self.used}
}
impl Drop for RelayForecast{
    fn drop(&mut self){
        eprintln!("H3225_UPLINK_RELAY_STOP accepted_payload={} grants={} gated={} outstanding_grant={}",self.used,self.grants,self.gated,self.outstanding);
    }
}

/// H3303 Windows-client aggregate new-data relay, not a physical link cap.
/// Explicit 0 observes without restricting new DATA; 1 enables all carriers.
/// Unset selects only the actual-qualified cold carrier policy; malformed
/// explicit values retain the old path. Historical manual gates keep priority.
pub(crate) fn h3303_mode(default_enabled:bool)->Option<bool>{
    h3303_choice(std::env::var_os("WBD_H3303_WIN_UPLINK_ADAPTIVE").as_deref(),default_enabled)
}
fn h3303_choice(value:Option<&std::ffi::OsStr>,default_enabled:bool)->Option<bool>{
    match value{
        None=>default_enabled.then_some(true),
        Some(v)=>match v.to_str(){Some("0")=>Some(false),Some("1")=>Some(true),_=>None},
    }
}
/// FEC Game2 passed repeat actual UP qualification; Game Off and Game4
/// showed unacceptable throughput/quality tradeoffs and stay opt-in.
pub(crate) fn h3303_default_game(lanes:usize,fec_enabled:bool)->bool{lanes==2&&fec_enabled}

/// Cumulative counters of actual positively copied logical Middle IPv4 DATA.
/// A Game record is counted on its first positive logical receipt only, not
/// once per physical lane. Retx excludes delayed Extra. Outer wire bytes are
/// optional observation only (0 if the carrier lacks an exact byte ledger).
#[derive(Clone,Copy,Default,Debug)]
pub(crate) struct AdaptiveSample{
    pub(crate) first_bytes:u64,
    pub(crate) retx_bytes:u64,
    /// Logical Middle DATA produced by the state machine, no delayed Extra.
    /// Quality-first uses these only for recovery ratio, never rate/credit.
    pub(crate) generated_first_bytes:u64,
    pub(crate) generated_retx_bytes:u64,
    pub(crate) wire_bytes:u64,
    pub(crate) pressure_events:u64,
    /// Actual repair symbols per 16 source symbols, 0 for Off.
    pub(crate) fec_strength:u8,
    /// Actual currently eligible Game replicas; Normal is always zero.
    pub(crate) game_redundant_lanes:u8,
}
const H3303_EPOCH:u64=1_000_000_000;
const H3303_FEEDBACK:u64=3*H3303_EPOCH;
const H3303_QUALITY_FEEDBACK:u64=5*H3303_EPOCH;
const H3303_QUALITY_RECOVER:u64=8*H3303_EPOCH;
const H3303_COOLDOWN:u64=20*H3303_EPOCH;
const H3303_MIN_RATE:u64=1024*1024;
const H3303_HISTORY_TTL:u64=30*H3303_EPOCH;
const H3303_HISTORY_LEN:usize=8;
const H3303_BURST_NS:i128=4_000_000;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum RelayAuthority{Fallback,Peer,External}
#[derive(Clone,Copy,Debug)]
struct RelayTrial{before_bp:u32,previous:Option<u64>,until:u64,explorations:u8}
pub(crate) struct AdaptiveRelay{
    enabled:bool,quality_first:bool, sample:Option<AdaptiveSample>, sample_ns:u64,
    quality_samples:[(u64,u64);3],quality_next:usize,quality_count:usize,
    quality_bp:u32,last_active_quality_bp:u32,quality_active_windows:u64,quality_high_windows:u64,quality_good_windows:u64,
    quality_good_run:u64,max_consecutive_good:u64,
    rate:Option<u64>, initial_rate:u64,last_initial_rate:u64, prior_first_rate:u64,
    balance_fp:i128, last_ns:u64,outstanding:usize,
    authority:RelayAuthority,peer_used:u64,peer_grants:u64,peer_gated:u64,
    peer_switches:u64,peer_releases:u64,peer_rate_updates:u64,peer_min_cap:u64,
    history:[(u64,u64);H3303_HISTORY_LEN],history_next:usize,history_idle:u8,
    mature_rate:u64,trigger_mature_rate:u64,low_valley_protected:u64,
    until:u64, trial:Option<RelayTrial>, high:u8,low:u8,idle:u8,active:u8,
    used:u64,sampled_used:u64, windows:u64, high_windows:u64, pressure_windows:u64,
    triggers:u64,reductions:u64,improved:u64,unresponsive:u64,recoveries:u64,
    releases:u64,rebases:u64,unused_releases:u64, grants:u64,gated:u64,
    max_bp:u32,last_bp:u32,min_cap:u64,max_first_rate:u64,
}
impl AdaptiveRelay{
    pub(crate) fn new(enabled:bool,now_ns:u64)->Self{
        let quality=std::env::var_os("WBD_H3303_WIN_UPLINK_QUALITY").as_deref()==Some(std::ffi::OsStr::new("1"));
        Self::new_with_quality(enabled,quality,now_ns)
    }
    fn new_with_quality(enabled:bool,quality:bool,now_ns:u64)->Self{
        Self{enabled,quality_first:enabled&&quality,sample:None,sample_ns:now_ns,
            quality_samples:[(0,0);3],quality_next:0,quality_count:0,
            quality_bp:0,last_active_quality_bp:0,quality_active_windows:0,quality_high_windows:0,quality_good_windows:0,
            quality_good_run:0,max_consecutive_good:0,rate:None,initial_rate:0,last_initial_rate:0,prior_first_rate:0,
            balance_fp:0,last_ns:now_ns,outstanding:0,
            authority:RelayAuthority::Fallback,peer_used:0,peer_grants:0,peer_gated:0,
            peer_switches:0,peer_releases:0,peer_rate_updates:0,peer_min_cap:0,
            history:[(0,0);H3303_HISTORY_LEN],history_next:0,history_idle:0,mature_rate:0,trigger_mature_rate:0,low_valley_protected:0,
            until:0,trial:None,high:0,low:0,idle:0,active:0,
            used:0,sampled_used:0,windows:0,high_windows:0,pressure_windows:0,triggers:0,reductions:0,
            improved:0,unresponsive:0,recoveries:0,releases:0,rebases:0,unused_releases:0,grants:0,gated:0,
            max_bp:0,last_bp:0,min_cap:0,max_first_rate:0}
    }
    pub(crate) fn due(&self,now:u64)->bool{
        self.sample.is_none()||now.saturating_sub(self.sample_ns)>=H3303_EPOCH
    }
    fn burst_fp(rate:u64)->i128{
        (i128::from(rate)*H3303_BURST_NS).max(2048*NS_PER_SEC)
    }
    fn refill(&mut self,now:u64){
        let Some(rate)=self.rate else{return};
        let elapsed=now.saturating_sub(self.last_ns);
        self.last_ns=self.last_ns.max(now);
        self.balance_fp=self.balance_fp.saturating_add(i128::from(elapsed)*i128::from(rate))
            .min(Self::burst_fp(rate));
    }
    // The sole physical token bucket; a rate change never mints a second
    // grant. Refill at the prior rate before clamping to the new burst.
    fn configure_rate(&mut self,rate:u64,now:u64){
        self.refill(now);
        let rate=rate.max(1);
        let burst=Self::burst_fp(rate);
        if self.rate.is_none(){self.balance_fp=burst;self.last_ns=now}
        else{self.balance_fp=self.balance_fp.min(burst);}
        self.rate=Some(rate);
    }
    fn set_cap(&mut self,rate:u64,now:u64){
        self.configure_rate(rate,now);
        let rate=rate.max(1);self.min_cap=if self.min_cap==0{rate}else{self.min_cap.min(rate)};
    }
    fn release(&mut self,now:u64,cooldown:bool){
        if self.rate.take().is_some(){self.releases=self.releases.saturating_add(1)}
        self.trial=None;self.balance_fp=0;self.initial_rate=0;
        self.high=0;self.low=0;self.idle=0;self.active=0;
        self.until=if cooldown{now.saturating_add(H3303_COOLDOWN)}else{now};
    }
    fn clear_quality(&mut self){
        self.quality_samples.fill((0,0));self.quality_next=0;self.quality_count=0;self.quality_bp=0;self.quality_good_run=0;
    }
    fn quality_sample(&mut self,first:u64,retx:u64,bad_threshold:u32)->Option<(u32,bool)>{
        self.quality_samples[self.quality_next]=(first,retx);
        self.quality_next=(self.quality_next+1)%self.quality_samples.len();
        self.quality_count=(self.quality_count+1).min(self.quality_samples.len());
        if self.quality_count<self.quality_samples.len(){return None}
        let (mut sent,mut retry)=(0u64,0u64);let mut bad=0;
        for &(f,r) in &self.quality_samples{
            sent=sent.saturating_add(f);retry=retry.saturating_add(r);
            bad+=usize::from(Self::percent(r,f)>=bad_threshold);
        }
        // One isolated burst can dominate overlapping rolling windows. Require
        // two actual bad component epochs as well as the weighted threshold.
        Some((Self::percent(retry,sent),bad>=2))
    }
    fn clear_history(&mut self){
        self.clear_quality();
        self.history.fill((0,0));self.history_next=0;self.history_idle=0;self.mature_rate=0;
    }
    fn record_rate(&mut self,now:u64,rate:u64){
        self.history[self.history_next]=(now,rate);
        self.history_next=(self.history_next+1)%H3303_HISTORY_LEN;
    }
    /// The second-highest recent *unrestricted* rate is robust to a single
    /// burst after a stall, without redefining a temporary recovery valley as
    /// path capacity. Require three meaningful samples, ignore stale history.
    fn mature_reference(&self,now:u64)->Option<u64>{
        let mut count=0;let mut highest=0;let mut second=0;
        for &(at,rate) in &self.history{
            if rate<H3303_MIN_RATE||now.saturating_sub(at)>=H3303_HISTORY_TTL{continue}
            count+=1;
            if rate>=highest{second=highest;highest=rate;}
            else{second=second.max(rate);}
        }
        (count>=3).then_some(second)
    }
    fn rebaseline(&mut self,now:u64,s:AdaptiveSample){
        self.sample=Some(s);self.sample_ns=now;self.sampled_used=self.used;
        self.prior_first_rate=0;
    }
    // No flow scans, queues, ACK modifications, per-packet timers, or synthetic
    // link debt. The same already-existing owner relay credit is settled on
    // actual accepted application bytes only. An unrestricted grant is None.
    pub(crate) fn settle(&mut self,remaining:Option<usize>){
        if let Some(remaining)=remaining{
            let n=self.outstanding.saturating_sub(remaining);
            self.balance_fp=self.balance_fp.saturating_sub(i128::from(n as u64)*NS_PER_SEC);
            // Settle against the authority that issued this grant, before
            // any switch. Never credit manual/legacy or peer bytes twice.
            if self.authority==RelayAuthority::Peer{self.peer_used=self.peer_used.saturating_add(n as u64);}
            else if self.authority==RelayAuthority::Fallback{self.used=self.used.saturating_add(n as u64);}
        }
        self.outstanding=0;
    }
    pub(crate) fn peer_used(&self)->u64{self.peer_used}
    pub(crate) fn peer_selected(&self)->bool{self.authority==RelayAuthority::Peer}
    /// Select the sole new-DATA relay authority before the next grant.
    /// Adapter passes a positive peer rate only from a fresh, active,
    /// authenticated current-owner decision. A brief report gap may have
    /// service_valid=false while its existing peer cap remains active; the
    /// controller's expiry, reset, or None withdraws it. Explicit manual,
    /// wire-budget or sentinel ownership always supersedes both policies.
    ///
    /// Caller can settle() first to sample exact peer_used in the peer
    /// controller, then pass None here: outstanding has already cleared.
    /// Otherwise pass the previous grant's actual remaining credit here.
    pub(crate) fn select_authority(&mut self,now:u64,remaining:Option<usize>,peer_rate:Option<u64>,external_preempted:bool){
        self.settle(remaining);
        let peer_rate=peer_rate.filter(|&r|r>0);
        let target=if external_preempted{RelayAuthority::External}
            else if peer_rate.is_some(){RelayAuthority::Peer}else{RelayAuthority::Fallback};
        if target==self.authority{
            if target==RelayAuthority::Peer{
                let rate=peer_rate.unwrap();
                if self.rate!=Some(rate){
                    self.configure_rate(rate,now);
                    self.peer_rate_updates=self.peer_rate_updates.saturating_add(1);
                    self.peer_min_cap=if self.peer_min_cap==0{rate}else{self.peer_min_cap.min(rate)};
                }
            }
            return
        }
        if self.rate.is_some(){
            if self.authority==RelayAuthority::Peer{self.peer_releases=self.peer_releases.saturating_add(1);}
            else if self.authority==RelayAuthority::Fallback{self.releases=self.releases.saturating_add(1);}
        }
        // No stale H3303/C4 flight/low-rate history or trial state may train
        // the fallback while peer service is in charge (or a manual gate is
        // selected). Re-enter fallback unrestricted with a new sample.
        self.trial=None;self.initial_rate=0;self.high=0;self.low=0;self.idle=0;self.active=0;
        self.until=now;self.sample=None;self.sample_ns=now;self.sampled_used=self.used;self.prior_first_rate=0;
        self.clear_history();
        if target==RelayAuthority::Peer{
            let rate=peer_rate.unwrap();
            // When replacing an already active fallback cap, preserve its
            // settled balance, limited by the peer burst: not two buckets.
            self.configure_rate(rate,now);
            self.peer_switches=self.peer_switches.saturating_add(1);
            self.peer_min_cap=if self.peer_min_cap==0{rate}else{self.peer_min_cap.min(rate)};
        }else{
            self.rate=None;self.balance_fp=0;self.last_ns=now;
        }
        self.authority=target;
    }
    pub(crate) fn grant(&mut self,now:u64)->Option<usize>{
        self.rate?;
        self.refill(now);
        let n=usize::try_from((self.balance_fp/NS_PER_SEC).max(0)).unwrap_or(usize::MAX).min(32*1024);
        let n=if n<1300{0}else{n};
        self.outstanding=n;
        if self.authority==RelayAuthority::Peer{
            self.peer_grants=self.peer_grants.saturating_add(u64::from(n!=0));
            self.peer_gated=self.peer_gated.saturating_add(u64::from(n==0));
        }else{
            self.grants=self.grants.saturating_add(u64::from(n!=0));
            self.gated=self.gated.saturating_add(u64::from(n==0));
        }
        Some(n)
    }
    /// Absolute next authorization deadline for an exhausted active credit.
    /// Predict only the refill of actual accepted bytes; never wait on this
    /// for ACK/repair/control, and never request a busy spin.
    pub(crate) fn next_credit_due_ns(&self,now:u64,remaining:Option<usize>)->Option<u64>{
        let rate=self.rate?;
        let remaining=remaining?;
        if remaining>=1300{return None}
        let debit=i128::from(self.outstanding.saturating_sub(remaining) as u64)*NS_PER_SEC;
        let refill=i128::from(now.saturating_sub(self.last_ns))*i128::from(rate);
        let balance=self.balance_fp.saturating_sub(debit).saturating_add(refill).min(Self::burst_fp(rate));
        let deficit=(1300*NS_PER_SEC).saturating_sub(balance).max(0);
        let per_ns=i128::from(rate);
        let ns=deficit/per_ns+i128::from(deficit%per_ns!=0);
        Some(now.saturating_add(u64::try_from(ns).unwrap_or(u64::MAX).clamp(1_000_000,4_000_000)))
    }
    /// The final partial epoch contributes exact counters to Stop evidence,
    /// without driving the feedback state machine or manufacturing a sample.
    pub(crate) fn finish(&mut self,s:AdaptiveSample){self.sample=Some(s);}
    fn bps(bytes:u64,elapsed:u64)->u64{
        u64::try_from(u128::from(bytes)*1_000_000_000/u128::from(elapsed.max(1))).unwrap_or(u64::MAX)
    }
    fn percent(n:u64,d:u64)->u32{
        u32::try_from(u128::from(n)*10_000/u128::from(d.max(1))).unwrap_or(u32::MAX)
    }
    fn replicated_off(s:AdaptiveSample)->bool{s.fec_strength==0&&s.game_redundant_lanes>=2}
    fn thresholds(fec:u8,replicated_off:bool)->(u32,u32,bool){
        // Fixed high grade should repair almost all independent losses;
        // Off/weak FEC must show real local pressure as independent evidence.
        if fec>=16{(500,250,false)}
        else if fec>=8{(900,450,true)}
        // Game Off already replicates each logical source over several real
        // lanes. A large residual logical retry is therefore useful evidence
        // even when local TX credit never reports pressure. Keep all Normal
        // Off and single-lane/weak-FEC conditions unchanged.
        else if replicated_off{(1200,600,false)}
        else{(2000,1000,true)}
    }
    pub(crate) fn observe(&mut self,now:u64,s:AdaptiveSample){
        if !self.due(now){return}
        if self.authority!=RelayAuthority::Fallback{
            // Preserve the actual counters for STOP, without allowing the
            // dormant fallback's ratio, history, or recovery trial to learn
            // from another authority's constrained workload.
            self.rebaseline(now,s);return
        }
        let Some(old)=self.sample else{self.rebaseline(now,s);return};
        let elapsed=now.saturating_sub(self.sample_ns);
        if elapsed>3*H3303_EPOCH||s.fec_strength!=old.fec_strength||Self::replicated_off(s)!=Self::replicated_off(old)||s.first_bytes<old.first_bytes||
            s.retx_bytes<old.retx_bytes||s.wire_bytes<old.wire_bytes||s.pressure_events<old.pressure_events||
            (self.quality_first&&s.fec_strength>=16&&(s.generated_first_bytes<old.generated_first_bytes||s.generated_retx_bytes<old.generated_retx_bytes)){
            self.rebases=self.rebases.saturating_add(1);self.release(now,false);self.clear_history();self.rebaseline(now,s);return
        }
        let first=s.first_bytes-old.first_bytes;let retx=s.retx_bytes-old.retx_bytes;
        let rate=Self::bps(first,elapsed);
        let raw_bp=Self::percent(retx,first);
        let pressure=s.pressure_events-old.pressure_events>=8;
        let used=Self::bps(self.used.saturating_sub(self.sampled_used),elapsed);
        self.sample=Some(s);self.sample_ns=now;self.sampled_used=self.used;
        self.windows=self.windows.saturating_add(1);
        self.pressure_windows=self.pressure_windows.saturating_add(u64::from(pressure));
        self.max_first_rate=self.max_first_rate.max(rate);
        if rate>=H3303_MIN_RATE{self.max_bp=self.max_bp.max(raw_bp);self.last_bp=raw_bp;}
        let active=rate>=H3303_MIN_RATE;
        let quality=self.quality_first&&s.fec_strength>=16;
        // Initial 2% activation is conservative; a proven active cap may
        // continue probing toward 1%, with 0.8–1% as the dead band.
        let (bad,good,need_pressure)=if quality{(if self.rate.is_some(){100}else{200},80,false)}else{Self::thresholds(s.fec_strength,Self::replicated_off(s))};
        let (bp,qualified,corroborated)=if quality{
            let generated_first=s.generated_first_bytes-old.generated_first_bytes;
            let generated_retx=s.generated_retx_bytes-old.generated_retx_bytes;
            if !active||Self::bps(generated_first,elapsed)<H3303_MIN_RATE{self.clear_quality();(0,false,false)}
            else{match self.quality_sample(generated_first,generated_retx,bad){Some((v,c))=>{self.quality_bp=v;(v,true,c)},None=>(0,false,false)}}
        }else{(raw_bp,true,true)};
        let high=active&&qualified&&corroborated&&bp>=bad&&(!need_pressure||pressure);
        if quality&&qualified{
            self.last_active_quality_bp=bp;
            self.quality_active_windows=self.quality_active_windows.saturating_add(1);
            self.quality_high_windows=self.quality_high_windows.saturating_add(u64::from(high));
            let good_window=active&&bp<=good;
            self.quality_good_windows=self.quality_good_windows.saturating_add(u64::from(good_window));
            self.quality_good_run=if good_window{self.quality_good_run.saturating_add(1)}else{0};
            self.max_consecutive_good=self.max_consecutive_good.max(self.quality_good_run);
        }
        let feedback=if quality{H3303_QUALITY_FEEDBACK}else{H3303_FEEDBACK};
        let floor_percent=if quality{40}else{55};
        self.high_windows=self.high_windows.saturating_add(u64::from(high));
        self.high=if high{self.high.saturating_add(1)}else{0};
        self.active=if active{self.active.saturating_add(1)}else{0};
        self.low=if active&&qualified&&bp<=good{self.low.saturating_add(1)}else{0};
        let prior=self.prior_first_rate;
        self.prior_first_rate=rate;
        // Only an unrestricted business epoch contributes to the mature envelope.
        // A normal cap release keeps recent history; true idle or a profile/counter
        // transition clears it. Never reinforce a low cap with its own low samples.
        let true_idle=Self::bps(first.saturating_add(retx),elapsed)<64*1024&&used<64*1024&&s.pressure_events==old.pressure_events;
        self.history_idle=if true_idle{self.history_idle.saturating_add(1)}else{0};
        if self.history_idle>=2{self.clear_history();}
        if self.rate.is_none()&&active{self.record_rate(now,rate);}
        let mature=self.mature_reference(now);
        self.mature_rate=mature.unwrap_or(0);
        // Observe-only mode performs no token math and never limits traffic.
        if !self.enabled{return}
        let Some(cap)=self.rate else{
            // Avoid basing a long-lived cap on a still-ramping startup sample.
            let stable_rate=prior>=rate/2&&rate>=prior/2;
            if now>=self.until&&self.high>=2&&self.active>=2&&stable_rate{
                let Some(mature)=mature else{return};
                self.trigger_mature_rate=mature;
                let measured=prior.max(rate);
                let reference=mature.saturating_mul(80)/100;
                self.initial_rate=measured.max(reference);self.last_initial_rate=self.initial_rate;
                self.low_valley_protected=self.low_valley_protected.saturating_add(u64::from(reference>measured));
                let fraction=if s.fec_strength>=16&&bp>=1000{75}else{85};
                let cap=self.initial_rate.saturating_mul(fraction)/100;
                self.set_cap(cap,now);
                self.triggers=self.triggers.saturating_add(1);
                self.trial=Some(RelayTrial{before_bp:bp,previous:None,until:now.saturating_add(feedback),explorations:0});
                self.high=0;self.low=0;
            }
            return
        };
        // Do not retain a stale active bucket for a truly idle/underfilled
        // owner. A full but blocked owner still has real accepted relay use.
        let idle=rate<cap/2&&used<cap/2;
        self.idle=if idle{self.idle.saturating_add(1)}else{0};
        if self.idle>=2{
            self.unused_releases=self.unused_releases.saturating_add(1);
            self.release(now,false);return
        }
        if let Some(t)=self.trial{
            // The path may be hundreds of milliseconds RTT. Let old flight
            // and recovery settle before attributing a change to a new cap.
            if now<t.until{return}
            self.trial=None;
            let response=active&&qualified&&(bp<=good||bp<=t.before_bp.saturating_sub(t.before_bp/4)||
                bp.saturating_add(if quality{50}else{200})<=t.before_bp);
            if !response{
                // A saturated high-grade FEC path has a nonlinear capacity
                // knee: 85% of baseline may still exceed its useful capacity.
                // Allow one additional initial probe (quality severe: two), requiring
                // actual new-relay use and actual first DATA to fill >=75%
                // of the cap, continued high retries, and the original
                // pre-probe baseline. Never do this for Off/weak FEC.
                let exploration_limit=if quality{if t.before_bp>=1000{2}else{0}}else{1};
                if t.previous.is_none()&&t.explorations<exploration_limit&&s.fec_strength>=16&&high&&
                    rate>=cap.saturating_mul(75)/100&&used>=cap.saturating_mul(75)/100{
                    let next=(cap.saturating_mul(85)/100).max(self.initial_rate.saturating_mul(floor_percent)/100);
                    if next<cap{
                        self.set_cap(next,now);self.reductions=self.reductions.saturating_add(1);
                        self.trial=Some(RelayTrial{before_bp:t.before_bp,previous:None,
                            until:now.saturating_add(feedback),explorations:t.explorations+1});
                        self.high=0;self.low=0;
                        return
                    }
                }
                // Rate-insensitive independent loss: don't repeatedly crush
                // traffic. Retain only a previously demonstrated useful cap.
                self.unresponsive=self.unresponsive.saturating_add(1);
                if let Some(previous)=t.previous{
                    self.set_cap(previous,now);self.until=now.saturating_add(H3303_COOLDOWN);
                    self.high=0;
                }else{self.release(now,true);}
                return
            }
            self.improved=self.improved.saturating_add(1);
            // Quality-first recovery cannot raise the new cap before a full
            // eight-second stable interval; further proven reductions may
            // proceed immediately after their five-second assessment.
            self.until=if quality&&bp<=good{now.saturating_add(H3303_QUALITY_RECOVER-H3303_QUALITY_FEEDBACK)}else{now};
        }
        if now<self.until{return}
        if self.low>=(if quality{4}else{2}){
            let next=cap.saturating_mul(if quality{105}else{110})/100;
            self.recoveries=self.recoveries.saturating_add(1);
            if next>=self.initial_rate{self.release(now,false);}
            else{self.set_cap(next,now);self.until=now.saturating_add(if quality{H3303_QUALITY_RECOVER}else{H3303_FEEDBACK});self.low=0;}
            return
        }
        if self.high>=2{
            // Each further reduction must demonstrate a benefit; the floor
            // is relative to this owner's mature throughput, never fixed Mbps.
            let next=(cap.saturating_mul(85)/100).max(self.initial_rate.saturating_mul(floor_percent)/100);
            if next<cap{
                self.set_cap(next,now);self.reductions=self.reductions.saturating_add(1);
                self.trial=Some(RelayTrial{before_bp:bp,previous:Some(cap),until:now.saturating_add(feedback),explorations:0});
                self.high=0;self.low=0;
            }else{self.until=now.saturating_add(H3303_COOLDOWN);}
        }
    }
    pub(crate) fn report(&self,carrier:&str,generation:u64){
        let s=self.sample.unwrap_or_default();
        eprintln!("H3303_WIN_UPLINK_ADAPTIVE_STOP carrier={} generation={} enabled={} quality_first={} quality_retry_bp={} last_active_quality_bp={} quality_active_windows={} quality_high_windows={} quality_good_windows={} max_consecutive_good={} windows={} high_windows={} pressure_windows={} first_bytes={} retx_bytes={} generated_first_bytes={} generated_retx_bytes={} wire_bytes={} pressure_events={} fec_strength={} game_redundant_lanes={} max_retry_bp={} last_retry_bp={} max_first_rate={} initial_rate={} mature_rate={} trigger_mature_rate={} low_valley_protected={} min_cap={} end_cap={} triggers={} reductions={} improved={} unresponsive={} recoveries={} releases={} unused_releases={} rebases={} accepted_payload={} grants={} gated={} peer_selected={} peer_accepted_payload={} peer_grants={} peer_gated={} peer_switches={} peer_releases={} peer_rate_updates={} peer_min_cap={} peer_end_cap={} external_preempted={}",
            carrier,generation,self.enabled,self.quality_first,self.quality_bp,self.last_active_quality_bp,self.quality_active_windows,self.quality_high_windows,self.quality_good_windows,self.max_consecutive_good,self.windows,self.high_windows,self.pressure_windows,s.first_bytes,s.retx_bytes,s.generated_first_bytes,s.generated_retx_bytes,s.wire_bytes,s.pressure_events,s.fec_strength,s.game_redundant_lanes,self.max_bp,self.last_bp,self.max_first_rate,self.last_initial_rate,self.mature_rate,self.trigger_mature_rate,self.low_valley_protected,self.min_cap,if self.authority==RelayAuthority::Fallback{self.rate.unwrap_or(0)}else{0},self.triggers,self.reductions,self.improved,self.unresponsive,self.recoveries,self.releases,self.unused_releases,self.rebases,self.used,self.grants,self.gated,self.peer_selected(),self.peer_used,self.peer_grants,self.peer_gated,self.peer_switches,self.peer_releases,self.peer_rate_updates,self.peer_min_cap,if self.peer_selected(){self.rate.unwrap_or(0)}else{0},self.authority==RelayAuthority::External);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::ffi::OsStr;

    fn h3303_sample(first:u64,retx:u64,fec:u8,pressure:u64)->AdaptiveSample{
        AdaptiveSample{first_bytes:first,retx_bytes:retx,generated_first_bytes:first,generated_retx_bytes:retx,wire_bytes:0,pressure_events:pressure,fec_strength:fec,game_redundant_lanes:0}
    }
    #[test]
    fn h3303_choice_explicit_observe_or_enable(){
        assert_eq!(h3303_choice(None,false),None);
        assert_eq!(h3303_choice(None,true),Some(true));
        for selected in [false,true]{
            for s in ["","false"," 1","2"]{assert_eq!(h3303_choice(Some(OsStr::new(s)),selected),None)}
            assert_eq!(h3303_choice(Some(OsStr::new("0")),selected),Some(false));
            assert_eq!(h3303_choice(Some(OsStr::new("1")),selected),Some(true));
        }
        assert!(h3303_default_game(2,true));
        for (lanes,fec) in [(2,false),(4,false),(4,true),(1,true)]{assert!(!h3303_default_game(lanes,fec));}
    }
    #[test]
    fn h3303_healthy_and_observe_only_never_limit(){
        for enabled in [false,true]{
            let mut q=AdaptiveRelay::new_with_quality(enabled,false,0);
            for n in 0..8{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*200_000,20,0));assert_eq!(q.grant(n*H3303_EPOCH),None)}
        }
        let mut q=AdaptiveRelay::new_with_quality(false,false,0);
        for n in 0..8{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*3_000_000,20,n));assert_eq!(q.grant(n*H3303_EPOCH),None)}
        assert!(q.high_windows>0);assert_eq!(q.triggers,0);
    }
    #[test]
    fn h3303_off_requires_independent_pressure(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..7{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*6_000_000,0,0));assert_eq!(q.grant(n*H3303_EPOCH),None)}
        for n in 7..9{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*6_000_000,0,n*10));}
        assert_eq!(q.triggers,1);
    }
    fn h3303_game_off_sample(first:u64,retry:u64,lanes:u8)->AdaptiveSample{
        AdaptiveSample{game_redundant_lanes:lanes,..h3303_sample(first,retry,0,0)}
    }
    #[test]
    fn h3303_game_off_replicas_trigger_without_local_pressure(){
        for lanes in [0,1,2,4]{
            let mut q=AdaptiveRelay::new_with_quality(true,false,0);
            for n in 0..4{q.observe(n*H3303_EPOCH,h3303_game_off_sample(n*20_000_000,n*3_000_000,lanes));}
            assert_eq!(q.rate,if lanes>=2{Some(17_000_000)}else{None});
            assert_eq!(q.triggers,u64::from(lanes>=2));
            assert_eq!(q.pressure_windows,0);
        }
    }
    #[test]
    fn h3303_game_off_nonresponse_releases_and_lane_threshold_rebases(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_game_off_sample(n*20_000_000,n*3_000_000,2));}
        assert_eq!(q.rate,Some(17_000_000));
        for n in 4..7{
            // Increasing active lane count above two must not reset the
            // trial. Even if all credit was used, Game Off is allowed no
            // additional strong-FEC nonlinear exploratory cut.
            q.used+=17_000_000;
            q.observe(n*H3303_EPOCH,h3303_game_off_sample(60_000_000+(n-3)*17_000_000,
                9_000_000+(n-3)*2_550_000,4));
        }
        assert_eq!(q.rebases,0);
        assert_eq!(q.unresponsive,1);
        assert_eq!(q.reductions,0);
        assert_eq!(q.grant(6*H3303_EPOCH),None);
        assert_eq!(q.until,26*H3303_EPOCH);
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_game_off_sample(n*20_000_000,n*3_000_000,3));}
        q.observe(4*H3303_EPOCH,h3303_game_off_sample(77_000_000,11_550_000,2));
        assert_eq!(q.rebases,0);
        assert_eq!(q.rate,Some(17_000_000));
        q.observe(5*H3303_EPOCH,h3303_game_off_sample(94_000_000,14_100_000,1));
        assert_eq!(q.rebases,1);assert_eq!(q.grant(5*H3303_EPOCH),None);
        assert_eq!(q.mature_reference(5*H3303_EPOCH),None);
        for n in 6..10{q.observe(n*H3303_EPOCH,h3303_game_off_sample(94_000_000+(n-5)*20_000_000,14_100_000+(n-5)*3_000_000,1));}
        assert_eq!(q.rate,None);
    }
    #[test]
    fn h3303_unresponsive_trial_releases_with_cooldown(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*1_600_000,20,0));}
        assert_eq!(q.rate,Some(17_000_000));
        let g=q.grant(3*H3303_EPOCH).unwrap();assert!(g>0);
        q.settle(Some(g-1000));assert_eq!(q.used,1000);
        for n in 4..7{
            q.observe(n*H3303_EPOCH,h3303_sample(60_000_000+(n-3)*17_000_000,4_800_000+(n-3)*1_360_000,20,0));
        }
        assert_eq!(q.unresponsive,1);assert_eq!(q.grant(6*H3303_EPOCH),None);
        assert_eq!(q.until,26*H3303_EPOCH);
        for n in 7..15{
            q.observe(n*H3303_EPOCH,h3303_sample(60_000_000+(n-3)*17_000_000,4_800_000+(n-3)*1_360_000,20,0));
            assert_eq!(q.grant(n*H3303_EPOCH),None);
        }
    }
    #[test]
    fn h3303_response_and_healthy_recovery(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*1_600_000,20,0));}
        for n in 4..7{q.observe(n*H3303_EPOCH,h3303_sample(60_000_000+(n-3)*17_000_000,4_800_000+(n-3)*170_000,20,0));}
        assert_eq!(q.improved,1);assert_eq!(q.rate,Some(18_700_000));
        for n in 7..10{q.observe(n*H3303_EPOCH,h3303_sample(60_000_000+(n-3)*17_000_000,4_800_000+(n-3)*170_000,20,0));}
        assert_eq!(q.grant(9*H3303_EPOCH),None);
        assert_eq!(q.recoveries,2);
    }
    #[test]
    fn h3303_severe_nonlinear_one_bounded_probe(){
        for responds in [true,false]{
            let mut q=AdaptiveRelay::new_with_quality(true,false,0);
            for n in 0..4{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*3_000_000,20,0));}
            assert_eq!(q.rate,Some(15_000_000));
            for n in 4..7{
                q.used+=15_000_000;
                q.observe(n*H3303_EPOCH,h3303_sample(60_000_000+(n-3)*15_000_000,
                    9_000_000+(n-3)*2_250_000,20,0));
            }
            assert_eq!(q.rate,Some(12_750_000));
            assert_eq!(q.reductions,1);
            assert!(q.trial.unwrap().explorations==1);
            for n in 7..10{
                q.used+=12_750_000;
                let r=if responds{127_500}else{1_912_500};
                q.observe(n*H3303_EPOCH,h3303_sample(105_000_000+(n-6)*12_750_000,
                    15_750_000+(n-6)*r,20,0));
            }
            assert_eq!(q.reductions,1);
            if responds{assert_eq!(q.improved,1);assert!(q.rate.is_some());}
            else{assert_eq!(q.unresponsive,1);assert_eq!(q.grant(9*H3303_EPOCH),None);}
        }
    }
    #[test]
    fn h3303_startup_jump_does_not_freeze_immature_rate(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for (n,first,retx) in [(0,0,0),(1,2_000_000,300_000),(2,22_000_000,3_300_000)]{
            q.observe(n*H3303_EPOCH,h3303_sample(first,retx,20,0));
        }
        assert_eq!(q.grant(2*H3303_EPOCH),None);
        q.observe(3*H3303_EPOCH,h3303_sample(42_000_000,6_300_000,20,0));
        assert_eq!(q.rate,Some(15_000_000));
    }
    #[test]
    fn h3303_mature_low_valley_and_retrigger_keep_unrestricted_reference(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        let mut first=0;let mut retx=0;
        q.observe(0,h3303_sample(first,retx,20,0));
        // An isolated 46 MB/s burst is not the mature capacity. The two
        // high-retry epochs happen inside a 6 MB/s recovery valley.
        for (i,(rate,retry)) in [
            (20_000_000,200_000),(24_000_000,240_000),(46_000_000,460_000),
            (23_000_000,230_000),(6_000_000,900_000),(6_000_000,900_000)
        ].into_iter().enumerate(){
            first+=rate;retx+=retry;
            q.observe((i as u64+1)*H3303_EPOCH,h3303_sample(first,retx,20,0));
        }
        assert_eq!(q.mature_rate,24_000_000);
        assert_eq!(q.initial_rate,19_200_000);
        assert_eq!(q.rate,Some(14_400_000));
        assert_eq!(q.low_valley_protected,1);
        // Two *limited* low-receipt windows with continuing retx are not
        // true idle. Release an underused cap but retain mature samples.
        for n in 7..9{
            first+=6_000_000;retx+=900_000;
            q.observe(n*H3303_EPOCH,h3303_sample(first,retx,20,0));
        }
        assert_eq!(q.rate,None);assert_eq!(q.unused_releases,1);
        assert_eq!(q.mature_reference(8*H3303_EPOCH),Some(24_000_000));
        for n in 9..11{
            first+=6_000_000;retx+=900_000;
            q.observe(n*H3303_EPOCH,h3303_sample(first,retx,20,0));
        }
        assert_eq!(q.rate,Some(14_400_000));
        assert_eq!(q.low_valley_protected,2);
        assert_eq!(q.triggers,2);
    }
    #[test]
    fn h3303_mature_history_expires_and_true_idle_relearns(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        let mut first=0;let mut retx=0;
        q.observe(0,h3303_sample(first,retx,20,0));
        for n in 1..4{
            first+=40_000_000;retx+=100_000;
            q.observe(n*H3303_EPOCH,h3303_sample(first,retx,20,0));
        }
        assert_eq!(q.mature_reference(3*H3303_EPOCH),Some(40_000_000));
        assert_eq!(q.mature_reference(33*H3303_EPOCH),None);
        for n in 4..6{q.observe(n*H3303_EPOCH,h3303_sample(first,retx,20,0));}
        assert_eq!(q.mature_reference(5*H3303_EPOCH),None);
        for n in 6..9{
            first+=6_000_000;retx+=900_000;
            q.observe(n*H3303_EPOCH,h3303_sample(first,retx,20,0));
        }
        assert_eq!(q.initial_rate,6_000_000);
        assert_eq!(q.rate,Some(4_500_000));
        // Same time sequence, actual profile change, starts a new reference.
        q.observe(9*H3303_EPOCH,h3303_sample(first,retx,8,0));
        assert_eq!(q.mature_reference(9*H3303_EPOCH),None);
        assert_eq!(q.rate,None);
    }
    fn quality_step(q:&mut AdaptiveRelay, totals:&mut (u64,u64), n:u64, rate:u64, bp:u64,fec:u8){
        totals.0+=rate;totals.1+=rate*bp/10_000;
        if q.rate.is_some(){q.used+=rate;}
        q.observe(n*H3303_EPOCH,h3303_sample(totals.0,totals.1,fec,0));
    }
    #[test]
    fn h3303_quality_bytes_weighted_and_isolated_burst_not_triggered(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        let mut t=(0,0);
        quality_step(&mut q,&mut t,0,0,0,20);
        quality_step(&mut q,&mut t,1,2_000_000,500,20);
        quality_step(&mut q,&mut t,2,20_000_000,100,20);
        quality_step(&mut q,&mut t,3,20_000_000,100,20);
        assert_eq!(q.last_active_quality_bp,119);
        for n in 4..10{
            // Even a large isolated retry burst dominates overlapping sums
            // for several seconds, but is only one bad component epoch.
            quality_step(&mut q,&mut t,n,20_000_000,if n==5{2000}else{50},20);
            assert_eq!(q.grant(n*H3303_EPOCH),None);
        }
        assert_eq!(q.triggers,0);
    }
    #[test]
    fn h3303_quality_proven_reductions_and_slow_recovery(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        let mut t=(0,0);
        quality_step(&mut q,&mut t,0,0,0,20);
        for n in 1..5{quality_step(&mut q,&mut t,n,20_000_000,800,20);}
        assert_eq!(q.rate,Some(17_000_000));
        for n in 5..10{quality_step(&mut q,&mut t,n,17_000_000,400,20);}
        assert_eq!(q.rate,Some(14_450_000));assert_eq!(q.improved,1);
        for n in 10..15{quality_step(&mut q,&mut t,n,14_450_000,140,20);}
        assert_eq!(q.rate,Some(12_282_500));assert_eq!(q.improved,2);
        for n in 15..20{quality_step(&mut q,&mut t,n,12_282_500,50,20);}
        assert_eq!(q.rate,Some(12_282_500));assert_eq!(q.improved,3);
        assert_eq!(q.recoveries,0);assert_eq!(q.last_active_quality_bp,49);
        for n in 20..23{quality_step(&mut q,&mut t,n,12_282_500,50,20);}
        assert_eq!(q.rate,Some(12_896_625));assert_eq!(q.recoveries,1);
        assert!(q.max_consecutive_good>=4);
        for n in 23..30{quality_step(&mut q,&mut t,n,12_896_625,50,20);}
        assert_eq!(q.recoveries,1);
        quality_step(&mut q,&mut t,30,12_896_625,50,20);
        assert_eq!(q.recoveries,2);
        let good=q.quality_good_windows;let last=q.last_active_quality_bp;
        quality_step(&mut q,&mut t,31,0,0,20);
        quality_step(&mut q,&mut t,32,0,0,20);
        assert_eq!(q.quality_good_windows,good);assert_eq!(q.last_active_quality_bp,last);
        assert_eq!(q.rate,None);
    }
    #[test]
    fn h3303_quality_no_response_max_three_trials_then_release(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        let mut t=(0,0);
        quality_step(&mut q,&mut t,0,0,0,20);
        for n in 1..5{quality_step(&mut q,&mut t,n,20_000_000,1500,20);}
        assert_eq!(q.rate,Some(15_000_000));
        for n in 5..10{quality_step(&mut q,&mut t,n,15_000_000,1500,20);}
        assert_eq!(q.rate,Some(12_750_000));assert_eq!(q.trial.unwrap().explorations,1);
        for n in 10..15{quality_step(&mut q,&mut t,n,12_750_000,1500,20);}
        assert_eq!(q.rate,Some(10_837_500));assert_eq!(q.trial.unwrap().explorations,2);
        for n in 15..20{quality_step(&mut q,&mut t,n,10_837_500,1500,20);}
        assert_eq!(q.rate,None);assert_eq!(q.unresponsive,1);assert_eq!(q.improved,0);
        assert_eq!(q.reductions,2);assert_eq!(q.until,39*H3303_EPOCH);
        for n in 20..39{quality_step(&mut q,&mut t,n,20_000_000,1500,20);assert_eq!(q.rate,None);}
    }
    #[test]
    fn h3303_quality_floor_relative_only_with_proven_improvement(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        let mut t=(0,0);
        quality_step(&mut q,&mut t,0,0,0,20);
        for n in 1..5{quality_step(&mut q,&mut t,n,20_000_000,2400,20);}
        let mut n=5;
        for bp in [1700,1200,850,600,420,300]{
            let rate=q.rate.unwrap();
            for _ in 0..5{quality_step(&mut q,&mut t,n,rate,bp,20);n+=1;}
        }
        assert_eq!(q.rate,Some(8_000_000));assert_eq!(q.min_cap,8_000_000);
        assert_eq!(q.improved,5);assert_eq!(q.reductions,4);
    }
    #[test]
    fn h3303_quality_uses_generated_ratio_but_actual_rate_maturity(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        let mut old=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..5{
            // Actual carrier sees only 0.5% retries, although the logical
            // sender attempted 8%. Rate must remain based on actual 20 MB/s,
            // rather than 30 MB/s generated; C3 should remain dormant.
            let s=AdaptiveSample{generated_first_bytes:n*30_000_000,generated_retx_bytes:n*2_400_000,
                ..h3303_sample(n*20_000_000,n*100_000,20,0)};
            q.observe(n*H3303_EPOCH,s);old.observe(n*H3303_EPOCH,s);
        }
        assert_eq!(q.last_active_quality_bp,800);assert_eq!(old.last_bp,50);
        assert_eq!(q.initial_rate,20_000_000);assert_eq!(q.rate,Some(17_000_000));
        assert_eq!(old.rate,None);
        let reset=AdaptiveSample{generated_first_bytes:1,generated_retx_bytes:0,
            ..h3303_sample(100_000_000,500_000,20,0)};
        q.observe(5*H3303_EPOCH,reset);old.observe(5*H3303_EPOCH,reset);
        assert_eq!(q.rebases,1);assert_eq!(q.rate,None);assert_eq!(old.rebases,0);
    }
    #[test]
    fn h3303_quality_non_strong_identical_and_profile_reset(){
        for (fec,lanes) in [(0,0),(0,2),(8,2)]{
            let mut a=AdaptiveRelay::new_with_quality(true,false,0);
            let mut b=AdaptiveRelay::new_with_quality(true,true,0);
            for n in 0..11{
                let s=AdaptiveSample{game_redundant_lanes:lanes,..h3303_sample(n*20_000_000,n*3_000_000,fec,n*10)};
                a.observe(n*H3303_EPOCH,s);b.observe(n*H3303_EPOCH,s);
                assert_eq!(a.rate,b.rate);assert_eq!(a.triggers,b.triggers);assert_eq!(a.reductions,b.reductions);
            }
            assert_eq!(b.quality_good_windows,0);assert_eq!(b.last_active_quality_bp,0);
        }
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        let mut t=(0,0);
        quality_step(&mut q,&mut t,0,0,0,20);
        for n in 1..5{quality_step(&mut q,&mut t,n,20_000_000,800,20);}
        assert!(q.rate.is_some());assert_eq!(q.quality_count,3);
        quality_step(&mut q,&mut t,5,17_000_000,800,8);
        assert_eq!(q.rate,None);assert_eq!(q.quality_count,0);assert_eq!(q.rebases,1);
        assert_ne!(q.last_active_quality_bp,0);
    }
    #[test]
    fn h3303_credit_deadline_only_active_exhausted(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        assert_eq!(q.next_credit_due_ns(0,Some(0)),None);
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*3_000_000,20,0));}
        let now=3*H3303_EPOCH;
        let g=q.grant(now).unwrap();
        assert!(g>=1300);
        assert_eq!(q.next_credit_due_ns(now,Some(g)),None);
        assert_eq!(q.next_credit_due_ns(now,None),None);
        let due=q.next_credit_due_ns(now,Some(0)).unwrap();
        assert!((now+1_000_000..=now+4_000_000).contains(&due));
        q.settle(Some(0));assert_eq!(q.used,g as u64);
        assert!(q.grant(due).is_some());
    }
    #[test]
    fn h3303_idle_profile_change_and_counter_reset_release(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*3_000_000,20,0));}
        assert!(q.grant(3*H3303_EPOCH).is_some());q.settle(Some(32768));
        q.observe(4*H3303_EPOCH,h3303_sample(60_000_000,9_000_000,20,0));
        q.observe(5*H3303_EPOCH,h3303_sample(60_000_000,9_000_000,20,0));
        assert_eq!(q.grant(5*H3303_EPOCH),None);assert_eq!(q.unused_releases,1);
        assert_eq!(q.mature_reference(5*H3303_EPOCH),None);
        q.observe(6*H3303_EPOCH,h3303_sample(10,20,0,0));
        assert_eq!(q.rebases,1);
        assert_eq!(q.mature_reference(6*H3303_EPOCH),None);
    }

    #[test]
    fn h3304_single_ledger_peer_replaces_fallback_and_settles_once(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        // Existing C3 fallback actually active after three mature windows.
        for n in 0..4{q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*3_000_000,20,0));}
        assert_eq!(q.rate,Some(15_000_000));
        let now=3*H3303_EPOCH;
        let g=q.grant(now).unwrap();assert!(g>=1300);
        q.settle(Some(g-1000));
        assert_eq!(q.used,1000);assert_eq!(q.peer_used(),0);
        let balance=q.balance_fp;
        // No second debit and no new fallback/peer burst on the same turn.
        q.select_authority(now,None,Some(20_000_000),false);
        assert!(q.peer_selected());assert_eq!(q.rate,Some(20_000_000));
        assert_eq!(q.balance_fp,balance.min(AdaptiveRelay::burst_fp(20_000_000)));
        assert_eq!(q.used,1000);assert_eq!(q.peer_used(),0);
        let pg=q.grant(now).unwrap();assert!(pg>=1300);
        q.settle(Some(pg-1500));
        q.select_authority(now,None,Some(20_000_000),false);
        assert_eq!(q.peer_used(),1500);assert_eq!(q.used,1000);
        assert_eq!(q.peer_switches,1);assert_eq!(q.peer_grants,1);assert_eq!(q.grants,1);
    }
    #[test]
    fn h3304_peer_rate_update_never_mints_second_burst(){
        let mut q=AdaptiveRelay::new_with_quality(true,false,0);
        q.select_authority(0,None,Some(1_000_000),false);
        assert_eq!(q.grant(0),Some(4000));
        q.select_authority(0,Some(0),Some(2_000_000),false);
        assert_eq!(q.peer_used(),4000);assert_eq!(q.peer_rate_updates,1);
        assert_eq!(q.grant(0),Some(0));
        assert!(q.next_credit_due_ns(0,Some(0)).is_some());
        q.select_authority(2_000_000,Some(0),Some(1_000_000),false);
        assert_eq!(q.peer_rate_updates,2);assert_eq!(q.grant(2_000_000),Some(4000));
        q.settle(Some(4000));assert_eq!(q.peer_used(),4000);
        assert_eq!(q.used,0);
    }
    #[test]
    fn h3304_expiry_rekey_rebaselines_fallback_without_peer_contamination(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        q.select_authority(0,None,Some(10_000_000),false);
        let g=q.grant(0).unwrap();
        q.settle(Some(g-2000));
        for n in 0..8{
            q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*4_000_000,20,0));
        }
        assert_eq!(q.triggers,0);assert_eq!(q.quality_active_windows,0);
        assert_eq!(q.mature_reference(7*H3303_EPOCH),None);
        let now=8*H3303_EPOCH;
        // Peer expiry or rekey invalidation is the same authoritative None.
        q.select_authority(now,None,None,false);
        assert!(!q.peer_selected());assert_eq!(q.grant(now),None);
        assert_eq!(q.peer_used(),2000);assert_eq!(q.used,0);
        assert_eq!(q.peer_releases,1);assert!(q.due(now));
        for n in 8..12{
            q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*4_000_000,20,0));
            assert_eq!(q.grant(n*H3303_EPOCH),None);
        }
        q.observe(12*H3303_EPOCH,h3303_sample(240_000_000,48_000_000,20,0));
        assert_eq!(q.rate,Some(15_000_000));assert_eq!(q.triggers,1);
        // A new authenticated logical scope can select a new peer cap
        // after prior authorization was explicitly invalidated, keeping
        // cumulative actual peer use for the same owner's next baseline.
        q.select_authority(13*H3303_EPOCH,None,Some(11_000_000),false);
        assert!(q.peer_selected());assert_eq!(q.peer_used(),2000);assert_eq!(q.peer_switches,2);
    }
    #[test]
    fn h3304_manual_preempts_both_peer_and_fallback_without_charging_manual(){
        let mut q=AdaptiveRelay::new_with_quality(true,true,0);
        q.select_authority(0,None,Some(5_000_000),false);
        let g=q.grant(0).unwrap();assert!(g>=1300);
        q.select_authority(0,Some(g-1000),Some(6_000_000),true);
        assert!(!q.peer_selected());assert_eq!(q.grant(0),None);
        assert_eq!(q.peer_used(),1000);assert_eq!(q.used,0);
        for n in 0..8{
            q.select_authority(n*H3303_EPOCH,Some(0),Some(6_000_000),true);
            q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*4_000_000,20,0));
            assert_eq!(q.grant(n*H3303_EPOCH),None);
        }
        assert_eq!(q.triggers,0);assert_eq!(q.used,0);assert_eq!(q.peer_used(),1000);
        q.select_authority(8*H3303_EPOCH,None,None,false);
        assert_eq!(q.grant(8*H3303_EPOCH),None);assert!(q.due(8*H3303_EPOCH));
        q.select_authority(8*H3303_EPOCH,None,Some(7_000_000),false);
        assert!(q.peer_selected());assert_eq!(q.peer_switches,2);assert_eq!(q.peer_used(),1000);
    }
    #[test]
    fn h3304_peer_selected_with_observe_only_fallback_never_turns_on_c4(){
        let mut q=AdaptiveRelay::new_with_quality(false,true,0);
        q.select_authority(0,None,Some(5_000_000),false);
        let g=q.grant(0).unwrap();q.settle(Some(g-500));
        q.select_authority(0,None,None,false);
        for n in 0..12{
            q.observe(n*H3303_EPOCH,h3303_sample(n*20_000_000,n*4_000_000,20,0));
            assert_eq!(q.grant(n*H3303_EPOCH),None);
        }
        assert_eq!(q.used,0);assert_eq!(q.peer_used(),500);assert_eq!(q.triggers,0);
    }
    #[test]
    fn relay_forecast_gate_and_exact_payload_settle(){
        let mut q=RelayForecast::new(45,true,0);
        let first=q.grant(0,0);assert_eq!(first,7500);
        q.settle(first-3000);assert_eq!(q.used(),3000);
        assert_eq!(q.grant(0,40_000),0);q.settle(0);
        assert_eq!(q.grant(0,0),4500);q.settle(4500);
        assert_eq!(q.grant(2_000_000,0),7500);q.settle(7500);
        assert_eq!(q.used(),3000);
    }
    #[test]
    fn disabled_default_and_exact_rate_range(){
        assert_eq!(parse_rate(None),None);
        for bad in ["","0","1001","-1","+1","1.5"," 20","20 ","999999999999"]{
            assert_eq!(parse_rate(Some(OsStr::new(bad))),None,"{}",bad);
        }
        for (s,v) in [("1",1),("50",50),("1000",1000)]{
            assert_eq!(parse_rate(Some(OsStr::new(s))),Some(v));
        }
        assert_eq!(WireSourceBudget::new(1,0,0).burst_bytes(),MAX_LINK as u64);
        assert_eq!(WireSourceBudget::new(50,0,0).burst_bytes(),12_500);
        assert_eq!(WireSourceBudget::new(1000,0,0).burst_bytes(),MAX_BURST);
    }
    #[test]
    fn copied_debt_repair_and_refill(){
        let mut q=WireSourceBudget::new(8,0,99); // 1000 B/ms
        assert_eq!(q.source_cap(32,1024),2);assert_eq!(q.charged_bytes(),0);
        q.refresh(0,99+4048); // copied sources + bypassed repair/control
        assert_eq!(q.charged_bytes(),4048);assert_eq!(q.debt_bytes(),2000);
        assert_eq!(q.source_cap(32,1024),0);assert_eq!(q.wait_ms(1024),4);
        assert_eq!(q.paused(),1);q.refresh(2_500_000,4147);
        assert_eq!(q.debt_bytes(),0);assert_eq!(q.source_cap(32,1024),0);
        q.refresh(3_024_000,4147);assert_eq!(q.source_cap(32,1024),1);
        assert_eq!(q.wait_ms(1024),0);
    }
    #[test]
    fn generation_rebase_and_time_rollback_do_not_erase_debt(){
        let mut q=WireSourceBudget::new(8,10,100);
        q.refresh(10,5100);assert_eq!(q.debt_bytes(),2952);
        q.refresh(9,0);assert_eq!(q.debt_bytes(),2952);
        q.rebase(10,20_000);assert_eq!(q.debt_bytes(),2952);
        assert_eq!(q.charged_bytes(),5000);assert_eq!(q.rebases(),2);
        q.refresh(1_000_010,20_001);assert_eq!(q.debt_bytes(),1953);
        q.refresh(1_000_009,20_001);assert_eq!(q.debt_bytes(),1953);
        assert_eq!(q.elapsed_ns(),1_000_000);
    }
    #[test]
    fn cap_burst_indivisible_source_and_extreme_inputs(){
        let mut q=WireSourceBudget::new(1,0,0);
        q.refresh(u64::MAX,0);assert_eq!(q.source_cap(32,1),32);
        assert_eq!(q.source_cap(3,usize::MAX),1);
        q.refresh(u64::MAX,u64::MAX);assert_eq!(q.source_cap(32,1),0);
        assert_eq!(q.wait_ms(1),u32::MAX);
        assert_eq!(q.charged_bytes(),u64::MAX);assert!(q.debt_bytes()>0);
    }
}
