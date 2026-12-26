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

// H3263: optional aggregate new TCP payload controller; no line-rate
// estimate, raw source gate, FEC, auth, retransmit or ACK policy changes.
// Samples are quarter-second owner turns, not timers or diagnostic logs.
#[derive(Default,Debug,Clone,Copy)]
pub(crate) struct AdaptiveSample{
    pub(crate) acked:u64,pub(crate) eligible_acked:u64,pub(crate) elevated_acked:u64,
    pub(crate) queued_acked:u64,pub(crate) queued_elevated:u64,
    pub(crate) demand:bool,pub(crate) max_excess_us:u64,
}
pub(crate) struct AdaptiveRelay{
    last_sample:u64,last_refill:u64,rate:Option<u64>,balance:i128,outstanding:usize,
    history:[(u64,u64);4],hist_next:usize,hist_len:usize,
    hot:u8,clear:u8,invalid:u8,entered:u64,released:u64,rotated:u64,samples:u64,
    valid_samples:u64,pressure_samples:u64,no_signal:u64,no_demand:u64,
    min_rate:u64,max_rate:u64,max_excess_us:u64,acked:u64,accepted:u64,grants:u64,gated:u64,
    fallback_samples:u64,retreats:u64,probes:u64,events:Vec<(u8,u64,u64,u64,u64)>,
}
impl AdaptiveRelay{
    const PERIOD:u64=250_000_000;
    // Progress floor is independent of the first estimate. It is not a
    // target line rate and cannot suppress already committed traffic.
    const MIN_RATE:u64=512*1024;
    pub(crate) fn new(now:u64)->Self{
        Self{last_sample:now,last_refill:now,rate:None,balance:0,outstanding:0,
            history:[(0,0);4],hist_next:0,hist_len:0,hot:0,clear:0,invalid:0,
            entered:0,released:0,rotated:0,samples:0,valid_samples:0,pressure_samples:0,no_signal:0,no_demand:0,
            min_rate:0,max_rate:0,max_excess_us:0,acked:0,accepted:0,grants:0,gated:0,
            fallback_samples:0,retreats:0,probes:0,events:Vec::with_capacity(8)}
    }
    pub(crate) fn sample_due(&self,now:u64)->bool{now.saturating_sub(self.last_sample)>=Self::PERIOD}
    fn burst(rate:u64)->i128{(i128::from(rate)*4_000_000).max(2048*NS_PER_SEC)}
    fn event(&mut self,kind:u8,rate:u64,trend:u64,excess:u64){
        // First and last transitions from this owner only; no synchronous
        // logging at any packet, sample or adjustment boundary.
        let e=(kind,self.samples,rate,trend,excess);
        if self.events.len()<8{self.events.push(e);}else{self.events[7]=e;}
    }
    fn set_rate(&mut self,rate:u64,now:u64,kind:u8,trend:u64,excess:u64){
        let rate=rate.max(Self::MIN_RATE);
        if self.rate.is_none(){self.balance=Self::burst(rate);self.entered+=1;self.last_refill=now;}
        else{self.balance=self.balance.min(Self::burst(rate));}
        if self.rate!=Some(rate){self.event(kind,rate,trend,excess);}
        self.rate=Some(rate);self.min_rate=if self.min_rate==0{rate}else{self.min_rate.min(rate)};self.max_rate=self.max_rate.max(rate);
    }
    fn clear_history(&mut self){self.history=[(0,0);4];self.hist_next=0;self.hist_len=0;}
    fn release(&mut self,kind:u8){
        if self.rate.take().is_some(){self.released+=1;self.event(kind,0,0,0);}
        self.balance=0;self.outstanding=0;self.hot=0;self.clear=0;self.invalid=0;self.clear_history();
    }
    pub(crate) fn settle(&mut self,remaining:Option<usize>){
        if self.outstanding!=0{
            let consumed=self.outstanding.saturating_sub(remaining.unwrap_or(0));
            self.balance=self.balance.saturating_sub(consumed as i128*NS_PER_SEC);
            self.accepted=self.accepted.saturating_add(consumed as u64);
        }
        self.outstanding=0;
    }
    fn trend(&self)->u64{
        let (bytes,span)=self.history.iter().fold((0u128,0u128),|(b,t),(x,y)|(b+u128::from(*x),t+u128::from(*y)));
        if self.hist_len<4||span<1_000_000_000{return 0}
        (bytes*1_000_000_000/span).min(u128::from(u64::MAX)) as u64
    }
    pub(crate) fn observe(&mut self,now:u64,s:AdaptiveSample){
        let span=now.saturating_sub(self.last_sample);self.last_sample=now;
        if span<Self::PERIOD{return}
        self.samples+=1;self.acked=self.acked.saturating_add(s.acked);self.max_excess_us=self.max_excess_us.max(s.max_excess_us);
        if !s.demand{self.no_demand+=1;self.release(4);return}
        let timely=span<=Self::PERIOD*4;
        if timely{
            self.history[self.hist_next]=(s.acked,span);self.hist_next=(self.hist_next+1)%4;self.hist_len=(self.hist_len+1).min(4);
        }else{self.clear_history();}
        let trend=self.trend();
        // Require non-app-limited evidence to enter. While active, a gate
        // can itself make the Middle app-limited despite real Local backlog.
        // In that case only actual queued+inflight positive ACK/RTT evidence
        // counts, not the last app-limited bit alone.
        let strict=timely&&s.eligible_acked>=4096&&s.acked>=s.eligible_acked;
        let queued=timely&&self.rate.is_some()&&!strict&&s.queued_acked>=4096&&s.acked>=s.queued_acked;
        if !strict&&!queued{
            self.no_signal+=1;self.hot=0;self.clear=0;self.invalid=self.invalid.saturating_add(1);
            // Demand plus missing signal is not a healthy path. Hold the
            // cap briefly; then a small probe, ultimately fail open to
            // avoid self-lock if feedback really disappears.
            if self.invalid>=8{self.release(5);}
            else if self.invalid>=3&&self.invalid%2==1{
                if let Some(rate)=self.rate{self.probes+=1;self.set_rate(rate.saturating_add(rate/20),now,3,trend,s.max_excess_us);}
            }
            return
        }
        self.valid_samples+=1;self.invalid=0;self.fallback_samples+=u64::from(queued);
        let (eligible,elevated)=if strict{(s.eligible_acked,s.elevated_acked)}else{(s.queued_acked,s.queued_elevated)};
        let pressure=elevated>=eligible.div_ceil(2);
        if pressure{
            self.pressure_samples+=1;self.clear=0;self.hot=self.hot.saturating_add(1);
            if let Some(rate)=self.rate{
                if self.hot<2{return}
                self.hot=0;
                let strong=s.max_excess_us>=50_000;
                let factor=if strong{80}else{90};
                let reduce=|v:u64,f:u64|((u128::from(v)*u128::from(f))/100).min(u128::from(u64::MAX)) as u64;
                let mut next=reduce(rate,factor);
                // Bound using the actual 1-second confirmed trend as
                // well, not a single burst or fixed gross wire budget.
                if trend!=0{next=next.min(reduce(trend,if strong{85}else{95}));}
                self.retreats+=1;self.set_rate(next,now,2,trend,s.max_excess_us);
            }else if self.hot>=3&&trend!=0{
                self.hot=0;
                let target=(u128::from(trend)*72/100).min(u128::from(u64::MAX)) as u64;
                self.set_rate(target,now,1,trend,s.max_excess_us);
            }
        }else{
            self.hot=0;self.clear=self.clear.saturating_add(1);
            if let Some(rate)=self.rate{
                // Probe once per four clear samples, not all at once.
                // Release only after sustained clear evidence plus real
                // spare headroom; a binding cap continues slow probing.
                if self.clear>=16&&trend!=0&&rate>=trend.saturating_add(trend/8){self.release(6);}
                else if self.clear%4==0{self.probes+=1;self.set_rate(rate.saturating_add(rate/16),now,3,trend,s.max_excess_us);}
            }
        }
    }
    pub(crate) fn grant(&mut self,now:u64)->Option<usize>{
        let rate=self.rate?;
        let elapsed=now.saturating_sub(self.last_refill);self.last_refill=self.last_refill.max(now);
        self.balance=self.balance.saturating_add(i128::from(elapsed)*i128::from(rate)).min(Self::burst(rate));
        let n=usize::try_from((self.balance/NS_PER_SEC).max(0)).unwrap_or(usize::MAX).min(32*1024);
        let n=if n<1300{0}else{n};self.outstanding=n;
        self.grants+=u64::from(n!=0);self.gated+=u64::from(n==0);Some(n)
    }
    pub(crate) fn reset(&mut self,now:u64,remaining:Option<usize>){
        self.settle(remaining);self.release(7);self.last_sample=now;self.last_refill=now;self.rotated+=1;
    }
}
impl Drop for AdaptiveRelay{
    fn drop(&mut self){
        eprintln!("H3263_ADAPTIVE_STOP samples={} valid={} pressure={} no_signal={} no_demand={} entered={} released={} rotated={} active={} min_payload_Bps={} max_payload_Bps={} max_excess_us={} acked_bytes={} accepted_payload={} grants={} gated={} outstanding={}",
            self.samples,self.valid_samples,self.pressure_samples,self.no_signal,self.no_demand,self.entered,self.released,self.rotated,self.rate.is_some(),self.min_rate,self.max_rate,self.max_excess_us,self.acked,self.accepted,self.grants,self.gated,self.outstanding);
        eprintln!("H3263_ADAPTIVE_EVENTS kinds=enter1,retreat2,probe3,idle4,no_signal5,clear6,rotation7 fallback_samples={} retreats={} probes={} events_kind_sample_rateBps_trendBps_excessUs={:?}",self.fallback_samples,self.retreats,self.probes,self.events);
    }
}
#[cfg(test)]
mod h3263_tests{
    use super::*;
    fn sample(acked:u64,pressure:bool)->AdaptiveSample{AdaptiveSample{acked,eligible_acked:acked,elevated_acked:if pressure{acked}else{0},queued_acked:acked,queued_elevated:if pressure{acked}else{0},demand:true,max_excess_us:if pressure{60_000}else{1_000}}}
    #[test]
    fn h3263_multi_rtt_trend_retreat_and_exact_credit(){
        let mut g=AdaptiveRelay::new(0);
        for i in 1..=3{g.observe(i*AdaptiveRelay::PERIOD,sample(1_000_000,true));assert_eq!(g.grant(i*AdaptiveRelay::PERIOD),None);}
        // Fourth window bursts, but target uses whole 1-second trend.
        g.observe(4*AdaptiveRelay::PERIOD,sample(5_000_000,true));assert_eq!(g.rate,Some(5_760_000));
        let n=g.grant(4*AdaptiveRelay::PERIOD).unwrap();g.settle(Some(n-3000));assert_eq!(g.accepted,3000);
        for i in 5..=6{g.observe(i*AdaptiveRelay::PERIOD,sample(1_000_000,true));}
        assert!(g.rate.unwrap()<=4_608_000&&g.rate.unwrap()>=AdaptiveRelay::MIN_RATE);
        assert_eq!(g.retreats,1);
    }
    #[test]
    fn h3263_healthy_app_limited_probe_idle_rotation(){
        let mut g=AdaptiveRelay::new(0);
        for i in 1..=5{g.observe(i*AdaptiveRelay::PERIOD,sample(1_000_000,false));assert!(g.rate.is_none());}
        for i in 6..=9{g.observe(i*AdaptiveRelay::PERIOD,sample(1_000_000,true));}
        assert!(g.rate.is_some());
        let mut fallback=sample(1_000_000,true);fallback.eligible_acked=0;fallback.elevated_acked=0;
        g.observe(10*AdaptiveRelay::PERIOD,fallback);assert_eq!(g.fallback_samples,1);
        for i in 11..=17{g.observe(i*AdaptiveRelay::PERIOD,AdaptiveSample{demand:true,..Default::default()});assert!(g.rate.is_some());}
        g.observe(18*AdaptiveRelay::PERIOD,AdaptiveSample{demand:true,..Default::default()});assert!(g.rate.is_none());
        for i in 19..=22{g.observe(i*AdaptiveRelay::PERIOD,sample(1_000_000,true));}
        assert!(g.rate.is_some());g.observe(23*AdaptiveRelay::PERIOD,AdaptiveSample::default());assert!(g.rate.is_none());
        for i in 24..=27{g.observe(i*AdaptiveRelay::PERIOD,sample(1_000_000,true));}
        let n=g.grant(27*AdaptiveRelay::PERIOD).unwrap();g.reset(27*AdaptiveRelay::PERIOD,Some(n-123));
        assert_eq!(g.accepted,123);assert!(g.rate.is_none()&&g.outstanding==0);assert_eq!(g.rotated,1);
    }
    #[test]
    fn h3263_clear_probe_then_release_with_headroom(){
        let mut g=AdaptiveRelay::new(0);
        for i in 1..=4{g.observe(i*AdaptiveRelay::PERIOD,sample(2_000_000,true));}
        let start=g.rate.unwrap();
        for i in 5..=8{g.observe(i*AdaptiveRelay::PERIOD,sample(500_000,false));}
        assert!(g.rate.unwrap()>start&&g.entered==1);
        for i in 9..=20{g.observe(i*AdaptiveRelay::PERIOD,sample(500_000,false));}
        assert!(g.rate.is_none()&&g.released==1);
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::ffi::OsStr;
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
