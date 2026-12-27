//! H3304 experimental sender-side peer service feedback controller.
//! Pure owner-local logic: no network, thread, clock read, allocation, global
//! lock, TCP window mutation or token ledger. The adapter authenticates and
//! negotiates the report, validates carrier scope, and chooses one shared
//! new-DATA relay ledger (manual first; fresh peer pressure; legacy fallback).
//! Never add this cap to a second independent limiter.
const NS:u64=1_000_000_000;
const MIN_RATE:u64=1024*1024;
const HISTORY:usize=8;
const HISTORY_TTL:u64=6*NS;
const COOLDOWN:u64=20*NS;
const DEFAULT_RTT:u64=400_000_000;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct PeerServiceScope{
    pub(crate) logical_epoch:[u8;16],
    pub(crate) generation:u32,
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct PeerServiceReport{
    /// Local logical owner binding, already authenticated/negotiated. The
    /// sender's generation is local, not a comparison with the peer's ID.
    pub(crate) scope:PeerServiceScope,
    pub(crate) seq:u64,
    /// Cumulative receiver dequeued weighted work (not an ACK or bytes).
    pub(crate) consumed_work:u64,
    /// Cumulative post-admission owner DATA work bytes, including duplicate
    /// and retransmitted DATA. Not unique/application stream progress.
    pub(crate) completed_bytes:Option<u64>,
    pub(crate) queued:u16,
    pub(crate) capacity:u16,
    /// Actual early + hard refusal count for this receiver sample, saturated.
    pub(crate) refused_delta:u16,
    pub(crate) observed_peak_depth:u16,
    pub(crate) sample_ms:u16,
    pub(crate) oldest_age_lower_bound_ms:Option<u16>,
    pub(crate) demand:bool,
}
#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct LocalServiceSample{
    pub(crate) actual_first_bytes:u64,
    pub(crate) generated_retx_bytes:u64,
    /// Accepted fresh relay payload while this controller's selected rate
    /// is active; cumulative within logical owner. Not prospective grants.
    pub(crate) credit_used_bytes:u64,
    pub(crate) demand:bool,
    pub(crate) rtt_ns:Option<u64>,
}
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub(crate) struct PeerServiceDecision{
    /// bytes/sec, never zero. None leaves the existing single relay ledger
    /// unrestricted by peer service (manual/H3303 policy chosen by adapter).
    pub(crate) rate:Option<u64>,
    pub(crate) fresh:bool,
    pub(crate) service_valid:bool,
    pub(crate) active:bool,
    pub(crate) pressure_active:bool,
}
#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct PeerServiceStats{
    pub(crate) accepted:u64,pub(crate) wrong_scope:u64,pub(crate) stale_or_duplicate:u64,
    pub(crate) invalid:u64,pub(crate) gaps:u64,pub(crate) rebases:u64,
    pub(crate) pressure_reports:u64,pub(crate) healthy_reports:u64,pub(crate) work_reports:u64,
    pub(crate) triggers:u64,pub(crate) reductions:u64,pub(crate) recoveries:u64,
    pub(crate) improved:u64,pub(crate) no_response:u64,pub(crate) unused_releases:u64,
    pub(crate) stale_releases:u64,pub(crate) releases:u64,pub(crate) min_cap:u64,
    pub(crate) last_peer_rate:u64,pub(crate) last_local_rate:u64,
    pub(crate) last_pressure_score:u32,pub(crate) last_initial_rate:u64,
}
#[derive(Clone,Copy)]
struct Rates{values:[(u64,u64);HISTORY],next:usize}
impl Rates{
    fn new()->Self{Self{values:[(0,0);HISTORY],next:0}}
    fn clear(&mut self){*self=Self::new()}
    fn note(&mut self,now:u64,rate:u64){
        if rate<MIN_RATE{return}
        self.values[self.next]=(now,rate);self.next=(self.next+1)%HISTORY;
    }
    fn mature(&self,now:u64)->Option<u64>{
        let (mut n,mut max,mut second)=(0,0,0);
        for &(at,r) in &self.values{
            if r<MIN_RATE||now.saturating_sub(at)>=HISTORY_TTL{continue}
            n+=1;
            if r>=max{second=max;max=r}else{second=second.max(r)}
        }
        (n>=3).then_some(second)
    }
}
#[derive(Clone,Copy)]
struct Trial{previous:Option<u64>,before_score:u32,until:u64,explored:bool}
pub(crate) struct PeerServiceController{
    scope:PeerServiceScope,last_seq:Option<u64>,last_rx_ns:Option<u64>,
    last_peer:Option<(u64,Option<u64>)>,last_service_ns:Option<u64>,service_valid:bool,
    local:Option<(u64,LocalServiceSample)>,rtt_ns:u64,
    peer_rates:Rates,local_rates:Rates,
    pressure_ns:u64,healthy_ns:u64,unused_ns:u64,pressure_active:bool,
    score_sum:u64,score_count:u32,settle_until:u64,
    cap:Option<u64>,initial_rate:u64,trial:Option<Trial>,next_change:u64,
    stats:PeerServiceStats,
}
impl PeerServiceController{
    pub(crate) fn new(scope:PeerServiceScope,now:u64)->Self{
        Self{scope,last_seq:None,last_rx_ns:None,last_peer:None,last_service_ns:None,service_valid:false,local:None,rtt_ns:DEFAULT_RTT,
            peer_rates:Rates::new(),local_rates:Rates::new(),pressure_ns:0,healthy_ns:0,unused_ns:0,
            pressure_active:false,score_sum:0,score_count:0,settle_until:now,
            cap:None,initial_rate:0,trial:None,next_change:now,stats:PeerServiceStats::default()}
    }
    pub(crate) fn stats(&self)->PeerServiceStats{self.stats}
    /// Explicit authenticated logical-owner/generation transition. Never infer
    /// an authorized successor from an incoming mismatched report.
    pub(crate) fn reset_scope(&mut self,scope:PeerServiceScope,now:u64){
        let mut stats=self.stats;
        stats.rebases=stats.rebases.saturating_add(1);
        if self.cap.is_some(){stats.releases=stats.releases.saturating_add(1);}
        *self=Self::new(scope,now);self.stats=stats;
    }
    fn period(&self)->u64{self.rtt_ns.saturating_mul(2).max(NS)}
    fn assessment(&self)->u64{self.rtt_ns.saturating_mul(2).saturating_add(NS/2).max(NS)}
    fn stale_after(&self)->u64{self.rtt_ns.saturating_mul(3).saturating_add(NS/2).max(1_500_000_000)}
    fn reset_pressure(&mut self){
        self.pressure_ns=0;self.healthy_ns=0;self.score_sum=0;self.score_count=0;
        self.pressure_active=false;
    }
    fn release(&mut self,now:u64,cooldown:bool){
        if self.cap.take().is_some(){self.stats.releases=self.stats.releases.saturating_add(1);}
        self.trial=None;self.initial_rate=0;self.unused_ns=0;self.reset_pressure();
        self.next_change=if cooldown{now.saturating_add(COOLDOWN)}else{now};
    }
    fn expire(&mut self,now:u64){
        if self.last_rx_ns.is_some_and(|t|now.saturating_sub(t)>=self.stale_after()){
            if self.cap.is_some(){self.stats.stale_releases=self.stats.stale_releases.saturating_add(1);}
            // Keep last_seq even after expiration. A delayed/replayed old
            // report must never renew the lease or restore a retired cap.
            self.release(now,false);self.last_rx_ns=None;self.last_peer=None;self.last_service_ns=None;self.service_valid=false;self.local=None;
            self.peer_rates.clear();self.local_rates.clear();
        }else if self.cap.is_some()&&self.last_service_ns.map_or(true,|t|now.saturating_sub(t)>=self.stale_after()){
            // Repeated losses/sequence gaps must not keep a stale cap alive
            // merely by providing fresh queue-only reports.
            self.stats.stale_releases=self.stats.stale_releases.saturating_add(1);
            self.release(now,false);self.service_valid=false;self.last_service_ns=None;
            self.peer_rates.clear();self.local_rates.clear();
        }
    }
    pub(crate) fn decision(&mut self,now:u64)->PeerServiceDecision{
        self.expire(now);
        PeerServiceDecision{rate:self.cap,fresh:self.last_rx_ns.is_some(),service_valid:self.service_valid,active:self.cap.is_some(),pressure_active:self.pressure_active}
    }
    fn rate(bytes:u64,elapsed:u64)->u64{
        u64::try_from(u128::from(bytes)*u128::from(NS)/u128::from(elapsed.max(1))).unwrap_or(u64::MAX)
    }
    fn bp(n:u64,d:u64)->u32{
        u32::try_from(u128::from(n)*10_000/u128::from(d.max(1))).unwrap_or(u32::MAX)
    }
    fn ratio(n:u64,p:u64)->u64{u64::try_from(u128::from(n)*u128::from(p)/100).unwrap_or(u64::MAX)}
    fn valid(r:&PeerServiceReport)->bool{
        (50..=2000).contains(&r.sample_ms)&&r.capacity>0&&r.queued<=r.observed_peak_depth&&r.observed_peak_depth<=r.capacity
    }
    fn evidence(r:&PeerServiceReport)->(bool,bool,u32){
        let refused_rate=Self::rate(u64::from(r.refused_delta),u64::from(r.sample_ms)*1_000_000);
        let fill_bp=Self::bp(u64::from(r.queued),u64::from(r.capacity)).min(10_000);
        let peak_bp=Self::bp(u64::from(r.observed_peak_depth),u64::from(r.capacity)).min(10_000);
        let age=r.oldest_age_lower_bound_ms.unwrap_or(0);
        // No refused fraction on wire v1 (weighted work is NOT packet count).
        // A repeatedly high absolute refusal rate or sustained occupancy
        // requires real demand as independent evidence.
        let high=r.demand&&((r.refused_delta>=2&&refused_rate>=32)||fill_bp>=7500||
            (peak_bp>=9000&&age>=8));
        let clear=r.refused_delta==0&&fill_bp<=2500&&peak_bp<=5000&&age<=4;
        let score=u32::try_from(refused_rate.min(10_000)).unwrap_or(10_000).saturating_add(fill_bp/4);
        (high,clear,score)
    }
    fn average_score(&self)->Option<u32>{
        (self.score_count>=3).then(||u32::try_from(self.score_sum/u64::from(self.score_count)).unwrap_or(u32::MAX))
    }
    fn set_cap(&mut self,now:u64,rate:u64){
        let rate=rate.max(1);
        self.cap=Some(rate);
        self.stats.min_cap=if self.stats.min_cap==0{rate}else{self.stats.min_cap.min(rate)};
        self.reset_pressure();
        // Observe after old first flights have had at least one RTT to drain.
        self.settle_until=now.saturating_add(self.rtt_ns);
    }
    fn start_trial(&mut self,now:u64,rate:u64,before:u32,previous:Option<u64>,explored:bool){
        self.set_cap(now,rate);
        self.trial=Some(Trial{previous,before_score:before,until:now.saturating_add(self.assessment()),explored});
    }
    /// Call on a new verified report, at the control/owner turn rather than
    /// on each data packet. Old, duplicated, malformed and cross-generation
    /// reports cannot update observations or renew freshness. Local counters
    /// are sampled at that owner turn and never derive credit from the peer.
    pub(crate) fn observe(&mut self,now:u64,r:PeerServiceReport,l:LocalServiceSample)->PeerServiceDecision{
        self.expire(now);
        if r.scope!=self.scope{
            self.stats.wrong_scope=self.stats.wrong_scope.saturating_add(1);
            return self.decision(now)
        }
        if self.last_seq.is_some_and(|s|r.seq<=s){
            self.stats.stale_or_duplicate=self.stats.stale_or_duplicate.saturating_add(1);
            return self.decision(now)
        }
        if !Self::valid(&r){
            self.stats.invalid=self.stats.invalid.saturating_add(1);
            return self.decision(now)
        }
        if self.last_rx_ns.is_some_and(|at|now<at){
            self.stats.invalid=self.stats.invalid.saturating_add(1);
            return self.decision(now)
        }
        let gap=self.last_seq.is_some_and(|s|r.seq!=s.saturating_add(1));
        if gap{
            self.stats.gaps=self.stats.gaps.saturating_add(1);
            // Counters are cumulative but sample_ms is only the newest
            // interval. Never divide a multi-report cumulative delta by
            // that one interval. Rebaseline both rate ledgers and streaks.
            self.reset_pressure();
        }
        self.last_seq=Some(r.seq);self.last_rx_ns=Some(now);
        self.stats.accepted=self.stats.accepted.saturating_add(1);
        if let Some(rtt)=l.rtt_ns.filter(|r|*r>=20_000_000&&*r<=2*NS){self.rtt_ns=rtt;}
        let peer_previous=self.last_peer.replace((r.consumed_work,r.completed_bytes));
        let local_previous=self.local.replace((now,l));
        self.service_valid=false;
        let (Some((old_work,old_completed)),Some((previous_ns,old)))=(peer_previous,local_previous)else{return self.decision(now)};
        if l.actual_first_bytes<old.actual_first_bytes||l.generated_retx_bytes<old.generated_retx_bytes||
            l.credit_used_bytes<old.credit_used_bytes||r.consumed_work<old_work||
            matches!((old_completed,r.completed_bytes),(Some(a),Some(b)) if b<a){
            self.stats.rebases=self.stats.rebases.saturating_add(1);
            self.release(now,false);self.peer_rates.clear();self.local_rates.clear();
            return self.decision(now)
        }
        if old_completed.is_some()!=r.completed_bytes.is_some(){
            self.stats.rebases=self.stats.rebases.saturating_add(1);
            self.release(now,false);self.peer_rates.clear();
            return self.decision(now)
        }
        if gap{return self.decision(now)}
        let Some((old_bytes,new_bytes))=old_completed.zip(r.completed_bytes)else{
            self.release(now,false);self.peer_rates.clear();return self.decision(now)
        };
        self.service_valid=true;self.last_service_ns=Some(now);
        let elapsed=u64::from(r.sample_ms)*1_000_000;
        let local_elapsed=now.saturating_sub(previous_ns).max(elapsed);
        let local_first=Self::rate(l.actual_first_bytes-old.actual_first_bytes,local_elapsed);
        let local_used=Self::rate(l.credit_used_bytes-old.credit_used_bytes,local_elapsed);
        self.stats.last_local_rate=local_first;
        let (high,clear,score)=Self::evidence(&r);
        self.stats.last_pressure_score=score;
        self.stats.work_reports=self.stats.work_reports.saturating_add(1);
        let peer_rate=Self::rate(new_bytes-old_bytes,elapsed);
        self.stats.last_peer_rate=peer_rate;
        let demand=l.demand||local_first>=MIN_RATE;
        let meaningful=peer_rate>=MIN_RATE&&r.consumed_work>old_work&&demand&&
            (self.cap.is_some()||local_first>=MIN_RATE);
        self.stats.pressure_reports=self.stats.pressure_reports.saturating_add(u64::from(high));
        self.stats.healthy_reports=self.stats.healthy_reports.saturating_add(u64::from(clear));
        if self.cap.is_none()&&local_first>=MIN_RATE{self.local_rates.note(now,local_first);}
        if self.cap.is_none()&&high&&meaningful{self.peer_rates.note(now,peer_rate);}
        if now>=self.settle_until{
            self.pressure_ns=if high&&meaningful{self.pressure_ns.saturating_add(elapsed)}else{0};
            self.healthy_ns=if clear{self.healthy_ns.saturating_add(elapsed)}else{0};
            if meaningful{
                // Bounded running mean over the current adjustment phase;
                // no packet clocks, receiver sequence scans or queues.
                if self.score_count>=16{self.score_sum/=2;self.score_count/=2;}
                self.score_sum=self.score_sum.saturating_add(u64::from(score));
                self.score_count=self.score_count.saturating_add(1);
            }
        }
        self.pressure_active=self.pressure_ns>=self.period();
        let Some(cap)=self.cap else{
            if now<self.next_change||!self.pressure_active{return self.decision(now)}
            let (Some(peer),Some(local),Some(before))=(self.peer_rates.mature(now),self.local_rates.mature(now),self.average_score())else{return self.decision(now)};
            self.initial_rate=local;self.stats.last_initial_rate=local;
            // Peer rate is actual DATA work, which includes duplicates. A
            // conservative safety margin plus bounded feedback is preferable
            // to treating its low valley as an exact instantaneous capacity.
            let initial=Self::ratio(peer,90).min(Self::ratio(local,90)).max(Self::ratio(local,50));
            self.stats.triggers=self.stats.triggers.saturating_add(1);
            self.start_trial(now,initial,before,None,false);
            return self.decision(now)
        };
        let underfill=local_first<cap/2&&local_used<cap/2;
        self.unused_ns=if underfill{self.unused_ns.saturating_add(elapsed)}else{0};
        // At a trial's assessment deadline, a full observation period of
        // genuine underfill is already conclusive: the trial was not used,
        // not evidence of a rate-insensitive path. Outside a trial retain
        // the longer two-period release rule. No unnecessary 20s cooldown
        // when an application simply stopped producing fresh traffic.
        let unused_trial=self.trial.is_some_and(|t|now>=t.until)&&self.unused_ns>=self.period();
        if unused_trial||self.unused_ns>=self.period().saturating_mul(2){
            self.stats.unused_releases=self.stats.unused_releases.saturating_add(1);
            self.release(now,false);return self.decision(now)
        }
        if let Some(t)=self.trial{
            if now<t.until{return self.decision(now)}
            self.trial=None;
            let response=self.average_score().is_some_and(|after|
                self.healthy_ns>=self.period()||after.saturating_mul(100)<=t.before_score.saturating_mul(85)||
                    after.saturating_add(250)<=t.before_score);
            if !response{
                // At most one exploratory follow-up for a truly saturated
                // first trial. A non-responsive path may be limited by
                // another session, another direction, or external loss.
                if t.previous.is_none()&&!t.explored&&self.pressure_active&&
                    local_first>=Self::ratio(cap,75)&&local_used>=Self::ratio(cap,75){
                    let next=Self::ratio(cap,92).max(Self::ratio(self.initial_rate,40));
                    if next<cap{
                        self.stats.reductions=self.stats.reductions.saturating_add(1);
                        self.start_trial(now,next,t.before_score,None,true);
                        return self.decision(now)
                    }
                }
                self.stats.no_response=self.stats.no_response.saturating_add(1);
                if let Some(previous)=t.previous{
                    self.set_cap(now,previous);self.next_change=now.saturating_add(COOLDOWN);
                }else{self.release(now,true);}
                return self.decision(now)
            }
            self.stats.improved=self.stats.improved.saturating_add(1);
            self.next_change=now;
        }
        if now<self.next_change{return self.decision(now)}
        if self.healthy_ns>=self.period().saturating_mul(2){
            let next=Self::ratio(cap,105);
            self.stats.recoveries=self.stats.recoveries.saturating_add(1);
            if next>=Self::ratio(self.initial_rate,95){self.release(now,false);}
            else{self.set_cap(now,next);self.next_change=now.saturating_add(self.assessment());}
            return self.decision(now)
        }
        if self.pressure_active{
            if let Some(before)=self.average_score(){
                let next=Self::ratio(cap,92).max(Self::ratio(self.initial_rate,40));
                if next<cap{
                    self.stats.reductions=self.stats.reductions.saturating_add(1);
                    self.start_trial(now,next,before,Some(cap),false);
                }else{self.next_change=now.saturating_add(COOLDOWN);}
            }
        }
        self.decision(now)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    const T:u64=250_000_000;
    fn scope(n:u8,generation:u32)->PeerServiceScope{PeerServiceScope{logical_epoch:[n;16],generation}}
    struct Scenario{
        controller:PeerServiceController,now:u64,seq:u64,work:u64,peer:u64,
        first:u64,used:u64,retx:u64,
    }
    impl Scenario{
        fn new(s:PeerServiceScope)->Self{Self{controller:PeerServiceController::new(s,0),now:0,seq:0,work:0,peer:0,first:0,used:0,retx:0}}
        fn report(&self,pressure:bool)->PeerServiceReport{
            PeerServiceReport{scope:self.controller.scope,seq:self.seq,consumed_work:self.work,completed_bytes:Some(self.peer),
                queued:if pressure{900}else{20},capacity:1024,refused_delta:if pressure{50}else{0},
                observed_peak_depth:if pressure{1000}else{100},sample_ms:250,
                oldest_age_lower_bound_ms:Some(if pressure{20}else{0}),demand:true}
        }
        fn local(&self)->LocalServiceSample{
            LocalServiceSample{actual_first_bytes:self.first,generated_retx_bytes:self.retx,credit_used_bytes:self.used,
                demand:true,rtt_ns:Some(400_000_000)}
        }
        fn step(&mut self,pressure:bool,local_rate:u64,peer_rate:u64)->PeerServiceDecision{
            self.now+=T;self.seq+=1;
            self.work+=peer_rate/4096+1;self.peer+=peer_rate/4;
            self.first+=local_rate/4;self.retx+=local_rate/80;
            if self.controller.cap.is_some(){self.used+=local_rate/4;}
            let r=self.report(pressure);let l=self.local();self.controller.observe(self.now,r,l)
        }
        fn trigger(&mut self)->u64{
            for _ in 0..5{self.step(true,30_000_000,20_000_000);}
            self.controller.cap.expect("mature pressure")
        }
    }
    #[test]
    fn h3304_healthy_underfilled_peer_never_becomes_capacity(){
        let mut s=Scenario::new(scope(1,1));
        for _ in 0..30{
            let d=s.step(false,30_000_000,2_000_000);
            assert_eq!(d.rate,None);assert!(!d.active);
        }
        assert_eq!(s.controller.stats.triggers,0);
        assert_eq!(s.controller.peer_rates.mature(s.now),None);
        // Pressure without independently observed fresh local production is
        // not a basis for a new global cap, even if the owner remains busy.
        for _ in 0..40{assert_eq!(s.step(true,0,20_000_000).rate,None)}
        assert_eq!(s.controller.stats.triggers,0);
    }
    #[test]
    fn h3304_mature_pressure_rate_not_queue_bdp_or_isolated_peak(){
        let mut s=Scenario::new(scope(2,1));
        assert_eq!(s.step(true,30_000_000,20_000_000).rate,None);
        assert_eq!(s.step(false,30_000_000,20_000_000).rate,None);
        for _ in 0..3{assert_eq!(s.step(true,30_000_000,20_000_000).rate,None);}
        let d=s.step(true,30_000_000,50_000_000);
        // Three recurring 20MB/s samples and one isolated fast sample.
        assert_eq!(d.rate,Some(18_000_000));
        assert_eq!(s.controller.stats.last_initial_rate,30_000_000);
        assert_eq!(d.active,true);assert_eq!(d.fresh,true);
    }
    #[test]
    fn h3304_unresponsive_saturated_one_explore_then_fallback(){
        let mut s=Scenario::new(scope(3,1));
        let initial=s.trigger();assert_eq!(initial,18_000_000);
        for _ in 0..6{s.step(true,initial,20_000_000);}
        let next=16_560_000;
        assert_eq!(s.controller.cap,Some(next));
        assert_eq!(s.controller.stats.reductions,1);
        assert!(s.controller.trial.unwrap().explored);
        for _ in 0..6{s.step(true,next,20_000_000);}
        assert_eq!(s.controller.cap,None);
        assert_eq!(s.controller.stats.no_response,1);
        assert_eq!(s.controller.stats.improved,0);
        for _ in 0..40{assert_eq!(s.step(true,30_000_000,20_000_000).rate,None);}
        assert_eq!(s.controller.stats.triggers,1);
    }
    #[test]
    fn h3304_proven_response_and_gradual_healthy_recovery(){
        let mut s=Scenario::new(scope(4,1));
        let initial=s.trigger();assert_eq!(initial,18_000_000);
        for _ in 0..6{s.step(false,initial,18_000_000);}
        assert_eq!(s.controller.stats.improved,1);
        assert_eq!(s.controller.cap,Some(initial));
        // Need the sustained healthy period, not just a single empty queue.
        for _ in 0..40{
            let cap=s.controller.cap.unwrap_or(30_000_000);
            s.step(false,cap,cap);
            if s.controller.stats.recoveries>0{break}
        }
        assert_eq!(s.controller.cap,Some(18_900_000));
        for _ in 0..3{s.step(false,18_900_000,18_900_000);}
        assert_eq!(s.controller.stats.recoveries,1);
        for _ in 0..180{
            let cap=s.controller.cap.unwrap_or(30_000_000);
            s.step(false,cap,cap);
            if s.controller.cap.is_none(){break}
        }
        assert!(s.controller.cap.is_none());
        assert!(s.controller.stats.recoveries>1);
    }
    #[test]
    fn h3304_actual_unused_credit_releases_without_retriggering(){
        let mut s=Scenario::new(scope(5,1));s.trigger();
        for _ in 0..9{s.step(true,0,20_000_000);}
        assert!(s.controller.cap.is_none());
        assert_eq!(s.controller.stats.unused_releases,1);
        assert_eq!(s.controller.stats.no_response,0);
        for _ in 0..12{assert_eq!(s.step(true,0,20_000_000).rate,None);}
        assert_eq!(s.controller.stats.triggers,1);
    }
    #[test]
    fn h3304_sequence_gaps_rebaseline_and_stale_cap_expires(){
        let mut s=Scenario::new(scope(6,1));s.trigger();
        let rate=s.controller.stats.last_peer_rate;
        s.seq+=2;s.peer+=100_000_000;s.work+=200_000;
        let d=s.step(true,18_000_000,20_000_000);
        assert_eq!(d.rate,Some(18_000_000));assert!(!d.service_valid);
        assert_eq!(s.controller.stats.last_peer_rate,rate);
        let d=s.step(true,18_000_000,20_000_000);
        assert_eq!(d.rate,Some(18_000_000));assert!(d.service_valid);
        assert_eq!(s.controller.stats.last_peer_rate,20_000_000);
        // Repeated missing reports provide valid sequence progress, but no
        // continuous rate observations. They cannot hold a cap indefinitely.
        for _ in 0..12{s.seq+=1;s.step(true,18_000_000,20_000_000);}
        assert_eq!(s.controller.cap,None);
        assert_eq!(s.controller.stats.stale_releases,1);
    }
    #[test]
    fn h3304_old_duplicate_wrong_scope_never_renew_freshness(){
        let mut s=Scenario::new(scope(7,1));s.trigger();
        let report=s.report(true);let l=s.local();
        let accepted=s.controller.stats.accepted;
        let d=s.controller.observe(s.now+T,report,l);
        assert!(d.active);assert_eq!(s.controller.stats.accepted,accepted);
        let mut wrong=report;wrong.seq+=1;wrong.scope=scope(7,2);
        s.controller.observe(s.now+2*T,wrong,l);
        assert_eq!(s.controller.stats.wrong_scope,1);
        assert!(!s.controller.decision(s.now+2*NS).fresh);
        assert_eq!(s.controller.cap,None);
        assert_eq!(s.controller.stats.stale_releases,1);
        let duplicate=s.controller.observe(s.now+3*NS,report,l);
        assert!(!duplicate.fresh);assert_eq!(s.controller.stats.stale_or_duplicate,2);
        s.controller.reset_scope(scope(8,1),s.now+3*NS);
        let d=s.controller.observe(s.now+3*NS,report,l);
        assert!(!d.fresh);assert_eq!(s.controller.stats.wrong_scope,2);
    }
    #[test]
    fn h3304_counter_rollback_missing_work_and_scope_reset_release(){
        let mut s=Scenario::new(scope(9,1));s.trigger();
        let mut r=s.report(true);r.seq+=1;r.completed_bytes=Some(1);
        let l=s.local();assert_eq!(s.controller.observe(s.now+T,r,l).rate,None);
        assert_eq!(s.controller.stats.rebases,1);
        let mut s=Scenario::new(scope(9,2));s.trigger();
        let mut r=s.report(true);r.seq+=1;r.completed_bytes=None;
        let l=s.local();let d=s.controller.observe(s.now+T,r,l);
        assert_eq!(d.rate,None);assert!(d.fresh);assert!(!d.service_valid);
        s.controller.reset_scope(scope(10,1),s.now+2*T);
        assert_eq!(s.controller.decision(s.now+2*T).rate,None);
        assert!(!s.controller.decision(s.now+2*T).fresh);
    }
    #[test]
    fn h3304_independent_duplex_owners_and_game_duplicates_one_effect(){
        let mut up=Scenario::new(scope(1,10));
        let mut down=Scenario::new(scope(2,11));
        for _ in 0..5{
            let d=up.step(true,30_000_000,20_000_000);
            let report=up.report(true);let l=up.local();
            let n=up.controller.stats.accepted;
            // Game two lanes carried the same authenticated report. One
            // logical report means precisely one controller observation.
            assert_eq!(up.controller.observe(up.now,report,l),d);
            assert_eq!(up.controller.stats.accepted,n);
            assert_eq!(down.step(false,30_000_000,20_000_000).rate,None);
        }
        assert_eq!(up.controller.cap,Some(18_000_000));
        assert_eq!(up.controller.stats.triggers,1);
        assert_eq!(down.controller.stats.triggers,0);
        assert_eq!(up.controller.stats.stale_or_duplicate,5);
    }
}
