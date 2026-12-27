//! H3304 receiver-side sampled service evidence.
//!
//! A mailbox's accepted/served counters describe logical work, not FEC
//! appearances, raw driver completion, TCP ACK progress, or origin-delivered
//! bytes. No new clock, lock, allocator, background worker or packet mutation
//! is used here. The active logical TX owner supplies all time and scope.

pub(crate) const MIN_SAMPLE_NS:u64=100_000_000;
pub(crate) const MAX_SAMPLE_NS:u64=250_000_000;

#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub(crate) struct MiddlePressureSnapshot{
    pub admitted:u64,
    pub served:u64,
    pub refused:u64,
    pub early_refused:u64,
    /// Accepted Middle still resident in the mailbox. Middle cannot be evicted.
    pub depth:usize,
    /// Occupied shared base slots, excluding the original Elastic-only extra.
    pub base_depth:usize,
    pub base_capacity:usize,
    /// Original current Middle dynamic limit, retaining other-class margins.
    pub middle_limit:usize,
    /// Existing cumulative ServiceTurn work; not bytes.
    pub service_work:u64,
}
impl MiddlePressureSnapshot{
    pub(crate) fn hard_refused(self)->Option<u64>{self.refused.checked_sub(self.early_refused)}
    pub(crate) fn valid(self)->bool{
        self.base_capacity!=0&&self.middle_limit!=0&&self.middle_limit<=self.base_capacity&&
            self.depth<=self.base_depth&&self.base_depth<=self.base_capacity&&
            self.admitted.checked_sub(self.served)==u64::try_from(self.depth).ok()&&
            self.admitted.checked_add(self.refused).is_some()&&
            self.hard_refused().is_some()&&self.service_work>=self.served
    }
}

/// Optional original TCP-owner counters, AFTER parser acceptance and actual
/// dequeue/processing. DATA bytes include genuine/repeated TCP payloads;
/// they are NOT unique sequence bytes or successful origin socket writes.
/// Never fabricate these fields from FEC candidates or direct TUN receipts.
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub(crate) struct MiddleWorkSnapshot{
    pub packets:u64,
    pub data_packets:u64,
    pub data_bytes:u64,
}
impl MiddleWorkSnapshot{
    fn valid(self)->bool{
        self.data_packets<=self.packets&&self.data_bytes>=self.data_packets&&
            (self.data_packets!=0||self.data_bytes==0)
    }
    fn checked_delta(self,old:Self)->Option<Self>{
        let d=Self{
            packets:self.packets.checked_sub(old.packets)?,
            data_packets:self.data_packets.checked_sub(old.data_packets)?,
            data_bytes:self.data_bytes.checked_sub(old.data_bytes)?,
        };
        (self.valid()&&old.valid()&&d.valid()).then_some(d)
    }
}
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub(crate) struct MiddlePressureDelta{
    pub admitted:u64,
    pub served:u64,
    pub refused:u64,
    pub early_refused:u64,
    pub service_work:u64,
}
impl MiddlePressureDelta{
    pub(crate) fn offered(self)->Option<u64>{self.admitted.checked_add(self.refused)}
    pub(crate) fn hard_refused(self)->Option<u64>{self.refused.checked_sub(self.early_refused)}
    fn between(old:MiddlePressureSnapshot,new:MiddlePressureSnapshot)->Option<Self>{
        let delta=Self{
            admitted:new.admitted.checked_sub(old.admitted)?,
            served:new.served.checked_sub(old.served)?,
            refused:new.refused.checked_sub(old.refused)?,
            early_refused:new.early_refused.checked_sub(old.early_refused)?,
            service_work:new.service_work.checked_sub(old.service_work)?,
        };
        let before=u64::try_from(old.depth).ok()?;
        let after=u64::try_from(new.depth).ok()?;
        if before.checked_add(delta.admitted)?!=after.checked_add(delta.served)?||
            delta.service_work<delta.served||delta.offered().is_none()||delta.hard_refused().is_none(){
            return None
        }
        Some(delta)
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct PeerServiceScope{
    pub logical_epoch:[u8;16],
    /// Active logical carrier generation. A Game lane incarnation is NOT a
    /// logical generation, and all lanes share this one sampler.
    pub generation:u32,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct PeerServiceSample{
    pub scope:PeerServiceScope,
    pub elapsed_ns:u64,
    pub current:MiddlePressureSnapshot,
    pub delta:MiddlePressureDelta,
    pub owner_current:Option<MiddleWorkSnapshot>,
    pub owner_delta:Option<MiddleWorkSnapshot>,
    /// False when no Middle demand was observed. Zero service in idle
    /// is not a zero-capacity estimate and must not throttle the sender.
    pub demand:bool,
    /// Max of two observed interval endpoints, NOT the exact interval peak.
    pub observed_peak_depth:usize,
    /// Proven minimum residence of at least one currently queued packet;
    /// None if nonempty but unsampled/unproven. Empty queue => Some(0).
    /// Not a per-packet timestamp or an exact queue-age measurement.
    pub oldest_age_lower_bound_ns:Option<u64>,
}
impl PeerServiceSample{
    pub(crate) fn per_second(self,count:u64)->u64{
        if self.elapsed_ns==0{return 0}
        ((u128::from(count)*1_000_000_000)/u128::from(self.elapsed_ns))
            .min(u128::from(u64::MAX)) as u64
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum BaselineReason{
    First,
    ClockRollback,
    LongGap,
    CapacityChanged,
    CounterDiscontinuity,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum SampleOutcome{
    StaleScope,
    Unsupported,
    InvalidSnapshot,
    NotDue,
    Baseline(BaselineReason),
    Sample(PeerServiceSample),
}
#[derive(Clone,Copy)]
struct Observation{
    now_ns:u64,
    queue:MiddlePressureSnapshot,
    owner:Option<MiddleWorkSnapshot>,
}
#[derive(Clone,Copy)]
struct Checkpoint{
    /// When served is still strictly below this cumulative admission
    /// watermark, at least one packet present then must still remain.
    admitted:u64,
    now_ns:u64,
}
/// One sampler lives with the existing logical owner. Only the verified
/// active TX owner may call activate at owner take/handoff; observe never
/// changes scope. New scope resets interval/age evidence rather than mixing
/// carrier epochs. An old RX lane cannot switch the active generation by
/// offering a newer-looking counter or timestamp.
#[derive(Default)]
pub(crate) struct PeerServiceSampler{
    active:Option<PeerServiceScope>,
    baseline:Option<Observation>,
    checkpoint:Option<Checkpoint>,
}
impl PeerServiceSampler{
    pub(crate) fn activate(&mut self,scope:PeerServiceScope){
        if self.active!=Some(scope){
            self.active=Some(scope);
            self.baseline=None;
            self.checkpoint=None;
        }
    }
    fn rebase(&mut self,observation:Observation,reason:BaselineReason)->SampleOutcome{
        self.baseline=Some(observation);
        self.checkpoint=(observation.queue.depth!=0).then_some(Checkpoint{
            admitted:observation.queue.admitted,now_ns:observation.now_ns,
        });
        SampleOutcome::Baseline(reason)
    }
    /// Call at an existing completed logical TX-owner turn; sample time is
    /// injected and never read here. FIFO/split lab queues are unsupported.
    /// Invalid/stale observations cannot create a fictitious rate.
    pub(crate) fn observe(&mut self,scope:PeerServiceScope,now_ns:u64,
        queue:Option<MiddlePressureSnapshot>,owner:Option<MiddleWorkSnapshot>)->SampleOutcome{
        if self.active!=Some(scope){return SampleOutcome::StaleScope}
        let Some(queue)=queue else{
            self.baseline=None;self.checkpoint=None;
            return SampleOutcome::Unsupported
        };
        if !queue.valid(){
            self.baseline=None;self.checkpoint=None;
            return SampleOutcome::InvalidSnapshot
        }
        let owner=owner.filter(|v|v.valid());
        let next=Observation{now_ns,queue,owner};
        let Some(old)=self.baseline else{return self.rebase(next,BaselineReason::First)};
        let Some(elapsed_ns)=now_ns.checked_sub(old.now_ns) else{return self.rebase(next,BaselineReason::ClockRollback)};
        if queue.base_capacity!=old.queue.base_capacity{return self.rebase(next,BaselineReason::CapacityChanged)}
        let Some(delta)=MiddlePressureDelta::between(old.queue,queue)else{
            return self.rebase(next,BaselineReason::CounterDiscontinuity)
        };
        if elapsed_ns>MAX_SAMPLE_NS{return self.rebase(next,BaselineReason::LongGap)}
        if elapsed_ns<MIN_SAMPLE_NS{
            // If an early caller can already see missing/reset owner
            // evidence, don't later bridge that discontinuity with an
            // apparently monotonic work total. Queue evidence remains valid.
            if owner.zip(old.owner).and_then(|(new,old)|new.checked_delta(old)).is_none(){
                if let Some(base)=self.baseline.as_mut(){base.owner=None;}
            }
            return SampleOutcome::NotDue
        }
        let owner_delta=owner.zip(old.owner).and_then(|(new,old)|new.checked_delta(old));
        let demand=old.queue.depth!=0||queue.depth!=0||delta.admitted!=0||delta.served!=0||delta.refused!=0;
        let oldest_age_lower_bound_ns=if queue.depth==0{
            self.checkpoint=None;Some(0)
        }else if let Some(p)=self.checkpoint.filter(|p|queue.served<p.admitted){
            now_ns.checked_sub(p.now_ns)
        }else{
            // No exact age can be inferred once the old watermark is
            // cleared. Even if a fair queue serves later arrivals first,
            // we never claim that the old packets have all been delivered.
            self.checkpoint=Some(Checkpoint{admitted:queue.admitted,now_ns});
            None
        };
        let sample=PeerServiceSample{scope,elapsed_ns,current:queue,delta,
            owner_current:owner,owner_delta,demand,
            observed_peak_depth:old.queue.depth.max(queue.depth),oldest_age_lower_bound_ns};
        self.baseline=Some(next);
        SampleOutcome::Sample(sample)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn scope(generation:u32)->PeerServiceScope{PeerServiceScope{logical_epoch:[7;16],generation}}
    fn queue(admitted:u64,served:u64,refused:u64,early:u64)->MiddlePressureSnapshot{
        let depth=(admitted-served) as usize;
        MiddlePressureSnapshot{admitted,served,refused,early_refused:early,depth,
            base_depth:depth,base_capacity:128,middle_limit:112,service_work:served*2}
    }
    fn owner(packets:u64,data_packets:u64,data_bytes:u64)->Option<MiddleWorkSnapshot>{
        Some(MiddleWorkSnapshot{packets,data_packets,data_bytes})
    }
    fn sample(outcome:SampleOutcome)->PeerServiceSample{
        match outcome{SampleOutcome::Sample(s)=>s,_=>panic!("expected sample: {:?}",outcome)}
    }
    #[test]
    fn h3304_sampler_conservation_early_vs_hard_and_work(){
        let mut s=PeerServiceSampler::default();let k=scope(1);s.activate(k);
        assert_eq!(s.observe(k,0,Some(queue(20,10,4,3)),owner(10,8,1000)),
            SampleOutcome::Baseline(BaselineReason::First));
        assert_eq!(s.observe(k,MIN_SAMPLE_NS-1,Some(queue(30,15,6,4)),owner(15,10,2000)),
            SampleOutcome::NotDue);
        let got=sample(s.observe(k,MIN_SAMPLE_NS,Some(queue(50,25,9,6)),owner(25,20,9000)));
        assert_eq!((got.delta.admitted,got.delta.served,got.delta.refused,got.delta.early_refused),(30,15,5,3));
        assert_eq!(got.delta.hard_refused(),Some(2));assert_eq!(got.delta.offered(),Some(35));
        assert_eq!((got.current.depth,got.observed_peak_depth,got.delta.service_work),(25,25,30));
        assert_eq!(10+got.delta.admitted,got.current.depth as u64+got.delta.served);
        assert_eq!(got.owner_delta,owner(15,12,8000));assert_eq!(got.per_second(got.delta.served),150);
        assert!(got.demand);
        // First watermark already cleared, so the nonempty queue's actual
        // oldest age cannot be claimed from the endpoint snapshots.
        assert_eq!(got.oldest_age_lower_bound_ns,None);
    }
    #[test]
    fn h3304_sampler_age_lower_bound_idle_and_actual_interval(){
        let mut s=PeerServiceSampler::default();let k=scope(1);s.activate(k);
        assert_eq!(s.observe(k,0,Some(queue(20,10,0,0)),None),SampleOutcome::Baseline(BaselineReason::First));
        let got=sample(s.observe(k,180_000_000,Some(queue(30,18,0,0)),None));
        assert_eq!(got.oldest_age_lower_bound_ns,Some(180_000_000));
        assert_eq!(got.owner_delta,None);assert_eq!(got.per_second(got.delta.served),44);
        let got=sample(s.observe(k,360_000_000,Some(queue(30,30,0,0)),None));
        assert_eq!(got.oldest_age_lower_bound_ns,Some(0));assert!(got.demand);
        let idle=sample(s.observe(k,540_000_000,Some(queue(30,30,0,0)),None));
        assert!(!idle.demand);assert_eq!(idle.delta.served,0);assert_eq!(idle.oldest_age_lower_bound_ns,Some(0));
    }
    #[test]
    fn h3304_sampler_scope_rekey_and_no_stale_or_cross_epoch_credit(){
        let mut s=PeerServiceSampler::default();let a=scope(1);let b=scope(2);
        assert_eq!(s.observe(a,0,Some(queue(10,0,0,0)),None),SampleOutcome::StaleScope);
        s.activate(a);
        assert_eq!(s.observe(a,0,Some(queue(10,0,0,0)),None),SampleOutcome::Baseline(BaselineReason::First));
        s.activate(b);
        assert_eq!(s.observe(a,MIN_SAMPLE_NS,Some(queue(100,20,9,5)),None),SampleOutcome::StaleScope);
        assert_eq!(s.observe(b,MIN_SAMPLE_NS,Some(queue(50,25,1,0)),None),SampleOutcome::Baseline(BaselineReason::First));
        // Another lane shares the active logical scope: reassertion does not
        // reset valid cumulative evidence.
        s.activate(b);
        let got=sample(s.observe(b,2*MIN_SAMPLE_NS,Some(queue(60,40,1,0)),None));
        assert_eq!((got.scope,got.delta.admitted,got.delta.served),(b,10,15));
        let c=PeerServiceScope{logical_epoch:[8;16],generation:2};s.activate(c);
        assert_eq!(s.observe(b,3*MIN_SAMPLE_NS,Some(queue(60,60,1,0)),None),SampleOutcome::StaleScope);
        assert_eq!(s.observe(c,3*MIN_SAMPLE_NS,Some(queue(1,0,0,0)),None),SampleOutcome::Baseline(BaselineReason::First));
    }
    #[test]
    fn h3304_sampler_rollbacks_invalid_and_unsupported_never_fake_rate(){
        let mut s=PeerServiceSampler::default();let k=scope(1);s.activate(k);
        assert_eq!(s.observe(k,MIN_SAMPLE_NS,None,None),SampleOutcome::Unsupported);
        assert_eq!(s.observe(k,MIN_SAMPLE_NS,Some(queue(30,20,4,2)),owner(20,10,100)),SampleOutcome::Baseline(BaselineReason::First));
        assert_eq!(s.observe(k,MIN_SAMPLE_NS-1,Some(queue(40,30,4,2)),None),SampleOutcome::Baseline(BaselineReason::ClockRollback));
        assert_eq!(s.observe(k,2*MIN_SAMPLE_NS,Some(queue(3,1,0,0)),None),SampleOutcome::Baseline(BaselineReason::CounterDiscontinuity));
        let mut bad=queue(3,1,0,0);bad.depth=0;
        assert_eq!(s.observe(k,3*MIN_SAMPLE_NS,Some(bad),None),SampleOutcome::InvalidSnapshot);
        assert_eq!(s.observe(k,4*MIN_SAMPLE_NS,Some(queue(4,2,0,0)),None),SampleOutcome::Baseline(BaselineReason::First));
        assert_eq!(s.observe(k,4*MIN_SAMPLE_NS+MAX_SAMPLE_NS+1,Some(queue(5,3,0,0)),None),SampleOutcome::Baseline(BaselineReason::LongGap));
        let mut changed=queue(6,4,0,0);changed.base_capacity=256;
        assert_eq!(s.observe(k,8*MIN_SAMPLE_NS,Some(changed),None),SampleOutcome::Baseline(BaselineReason::CapacityChanged));
    }
    #[test]
    fn h3304_sampler_owner_reset_or_missing_is_independent_of_mailbox(){
        let mut s=PeerServiceSampler::default();let k=scope(1);s.activate(k);
        assert_eq!(s.observe(k,0,Some(queue(20,10,0,0)),owner(20,10,1000)),SampleOutcome::Baseline(BaselineReason::First));
        let got=sample(s.observe(k,MIN_SAMPLE_NS,Some(queue(25,15,0,0)),owner(2,1,30)));
        assert_eq!(got.owner_delta,None);assert_eq!(got.delta.served,5);
        let got=sample(s.observe(k,2*MIN_SAMPLE_NS,Some(queue(30,20,0,0)),owner(6,4,90)));
        assert_eq!(got.owner_delta,owner(4,3,60));
        let got=sample(s.observe(k,3*MIN_SAMPLE_NS,Some(queue(35,25,0,0)),None));
        assert_eq!(got.owner_current,None);assert_eq!(got.owner_delta,None);
        let got=sample(s.observe(k,4*MIN_SAMPLE_NS,Some(queue(40,30,0,0)),owner(50,20,2000)));
        assert_eq!(got.owner_delta,None);assert_eq!(got.delta.served,5);
        assert_eq!(s.observe(k,4*MIN_SAMPLE_NS+1,Some(queue(41,30,0,0)),owner(1,0,0)),SampleOutcome::NotDue);
        // Even if the reset total overtakes the old count by sample time,
        // intervening reset evidence prevents a fabricated work delta.
        let got=sample(s.observe(k,5*MIN_SAMPLE_NS,Some(queue(45,35,0,0)),owner(55,23,2500)));
        assert_eq!(got.owner_delta,None);assert_eq!(got.delta.served,5);
    }
}
