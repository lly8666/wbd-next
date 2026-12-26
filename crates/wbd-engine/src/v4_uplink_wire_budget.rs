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

// H3262: optional aggregate NEW TCP payload governor. It deliberately
// does not estimate line bandwidth, charge parity, or alter original FEC,
// authenticated packets, congestion control, source reads or receipts.
#[derive(Default,Debug,Clone,Copy)]
pub(crate) struct AdaptiveSample{
    pub(crate) acked:u64,pub(crate) eligible_acked:u64,pub(crate) elevated_acked:u64,
    pub(crate) demand:bool,pub(crate) max_excess_us:u64,
}
pub(crate) struct AdaptiveRelay{
    last_sample:u64,last_refill:u64,rate:Option<u64>,floor:u64,balance:i128,outstanding:usize,
    hot:u8,clear:u8,invalid:u8,entered:u64,released:u64,rotated:u64,samples:u64,
    valid_samples:u64,pressure_samples:u64,no_signal:u64,no_demand:u64,
    min_rate:u64,max_rate:u64,max_excess_us:u64,acked:u64,accepted:u64,grants:u64,gated:u64,
}
impl AdaptiveRelay{
    const PERIOD:u64=250_000_000;
    const MIN_RATE:u64=512*1024;
    pub(crate) fn new(now:u64)->Self{
        Self{last_sample:now,last_refill:now,rate:None,floor:Self::MIN_RATE,balance:0,outstanding:0,
            hot:0,clear:0,invalid:0,entered:0,released:0,rotated:0,samples:0,valid_samples:0,pressure_samples:0,no_signal:0,no_demand:0,
            min_rate:0,max_rate:0,max_excess_us:0,acked:0,accepted:0,grants:0,gated:0}
    }
    pub(crate) fn sample_due(&self,now:u64)->bool{now.saturating_sub(self.last_sample)>=Self::PERIOD}
    fn burst(rate:u64)->i128{(i128::from(rate)*4_000_000).max(2048*NS_PER_SEC)}
    fn set_rate(&mut self,rate:u64,now:u64){
        let rate=rate.max(Self::MIN_RATE);
        if self.rate.is_none(){self.balance=Self::burst(rate);self.entered+=1;self.last_refill=now;}
        else{self.balance=self.balance.min(Self::burst(rate));}
        self.rate=Some(rate);self.min_rate=if self.min_rate==0{rate}else{self.min_rate.min(rate)};self.max_rate=self.max_rate.max(rate);
    }
    fn release(&mut self){
        if self.rate.take().is_some(){self.released+=1;}
        self.balance=0;self.outstanding=0;self.hot=0;self.clear=0;self.invalid=0;
    }
    pub(crate) fn settle(&mut self,remaining:Option<usize>){
        if self.outstanding!=0{
            let consumed=self.outstanding.saturating_sub(remaining.unwrap_or(0));
            self.balance=self.balance.saturating_sub(consumed as i128*NS_PER_SEC);
            self.accepted=self.accepted.saturating_add(consumed as u64);
        }
        self.outstanding=0;
    }
    pub(crate) fn observe(&mut self,now:u64,s:AdaptiveSample){
        let span=now.saturating_sub(self.last_sample);self.last_sample=now;
        if span<Self::PERIOD{return}
        self.samples+=1;self.acked=self.acked.saturating_add(s.acked);self.max_excess_us=self.max_excess_us.max(s.max_excess_us);
        if !s.demand{self.no_demand+=1;self.release();return}
        // Long scheduling gaps and ACK-less/app-limited windows are not
        // fresh congestion evidence. Never make the gate self sustaining.
        let valid=span<=Self::PERIOD*4&&s.eligible_acked>=4096&&s.acked>=s.eligible_acked;
        if !valid{
            self.no_signal+=1;self.hot=0;self.clear=0;self.invalid=self.invalid.saturating_add(1);
            if self.invalid>=3{self.release();}
            else if let Some(rate)=self.rate{self.set_rate(rate.saturating_add(rate/10),now);}
            return
        }
        self.valid_samples+=1;self.invalid=0;
        let pressure=s.elevated_acked>=s.eligible_acked.div_ceil(2);
        if pressure{
            self.pressure_samples+=1;self.clear=0;self.hot=self.hot.saturating_add(1);
            if self.hot<3{return}
            self.hot=0;
            if let Some(rate)=self.rate{
                self.set_rate((rate-rate/10).max(self.floor),now);
            }else{
                let goodput=(u128::from(s.acked)*1_000_000_000/u128::from(span)).min(u128::from(u64::MAX)) as u64;
                let target=(goodput-goodput.saturating_mul(15)/100).max(Self::MIN_RATE);
                self.floor=(target/3).max(Self::MIN_RATE);
                self.set_rate(target,now);
            }
        }else{
            self.hot=0;self.clear=self.clear.saturating_add(1);
            if let Some(rate)=self.rate{
                if self.clear>=8{self.release();}
                else{self.set_rate(rate.saturating_add(rate/12).max(Self::MIN_RATE),now);}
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
        self.settle(remaining);self.release();self.last_sample=now;self.last_refill=now;self.rotated+=1;
    }
}
impl Drop for AdaptiveRelay{
    fn drop(&mut self){
        eprintln!("H3262_ADAPTIVE_STOP samples={} valid={} pressure={} no_signal={} no_demand={} entered={} released={} rotated={} active={} min_payload_Bps={} max_payload_Bps={} max_excess_us={} acked_bytes={} accepted_payload={} grants={} gated={} outstanding={}",
            self.samples,self.valid_samples,self.pressure_samples,self.no_signal,self.no_demand,self.entered,self.released,self.rotated,self.rate.is_some(),self.min_rate,self.max_rate,self.max_excess_us,self.acked,self.accepted,self.grants,self.gated,self.outstanding);
    }
}
#[cfg(test)]
mod h3262_tests{
    use super::*;
    fn sample(pressure:bool)->AdaptiveSample{AdaptiveSample{acked:5_000_000,eligible_acked:5_000_000,elevated_acked:if pressure{5_000_000}else{0},demand:true,max_excess_us:if pressure{45_000}else{1_000}}}
    #[test]
    fn h3262_enter_retreat_recover_exact_credit(){
        let mut g=AdaptiveRelay::new(0);
        for i in 1..=2{g.observe(i*AdaptiveRelay::PERIOD,sample(true));assert_eq!(g.grant(i*AdaptiveRelay::PERIOD),None);}
        g.observe(3*AdaptiveRelay::PERIOD,sample(true));let rate=g.rate.unwrap();assert_eq!(rate,17_000_000);
        let n=g.grant(3*AdaptiveRelay::PERIOD).unwrap();assert_eq!(n,32*1024);g.settle(Some(n-3000));assert_eq!(g.accepted,3000);
        for i in 4..=6{g.observe(i*AdaptiveRelay::PERIOD,sample(true));}
        assert!(g.rate.unwrap()<rate&&g.rate.unwrap()>=g.floor);
        for i in 7..=14{g.observe(i*AdaptiveRelay::PERIOD,sample(false));}
        assert_eq!(g.grant(14*AdaptiveRelay::PERIOD),None);assert_eq!((g.entered,g.released),(1,1));
    }
    #[test]
    fn h3262_no_ack_app_limited_idle_rotation_fail_open(){
        let mut g=AdaptiveRelay::new(0);
        for i in 1..=3{g.observe(i*AdaptiveRelay::PERIOD,sample(true));}
        for i in 4..=6{g.observe(i*AdaptiveRelay::PERIOD,AdaptiveSample{demand:true,..Default::default()});}
        assert!(g.rate.is_none());
        for i in 7..=9{g.observe(i*AdaptiveRelay::PERIOD,sample(true));}
        assert!(g.rate.is_some());g.observe(10*AdaptiveRelay::PERIOD,AdaptiveSample::default());assert!(g.rate.is_none());
        for i in 11..=13{g.observe(i*AdaptiveRelay::PERIOD,sample(true));}
        let n=g.grant(13*AdaptiveRelay::PERIOD).unwrap();g.reset(13*AdaptiveRelay::PERIOD,Some(n-123));
        assert_eq!(g.accepted,123);assert!(g.rate.is_none()&&g.outstanding==0);assert_eq!(g.rotated,1);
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
