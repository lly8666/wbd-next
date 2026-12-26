//! H3288 candidate: local CPU/egress pressure-driven new origin payload
//! admission. No configured bitrate, wire inference, protocol or TCP window.
use std::time::{Duration,Instant};

const SAMPLE:Duration=Duration::from_millis(100);
const REFILL:Duration=Duration::from_millis(20);
const ADJUST:Duration=Duration::from_millis(300);
const SHORT_LIMIT:u64=64*1024;
const SHORT_GRANT:usize=16*1024;
const BULK_TURN:usize=32*1024;

#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct BulkPressureInput{
    pub base_used:usize,pub base_capacity:usize,pub base_peak_since_snapshot:usize,
    pub sparse_offered:u64,pub sparse_served:u64,pub sparse_refused:u64,pub sparse_evicted:u64,
    pub sparse_demand:bool,pub pressure_active:bool,
}
#[derive(Clone,Copy,Default)]
pub(super) struct FlowPressure{pub bytes:u64}
impl FlowPressure{fn large(self)->bool{self.bytes>=SHORT_LIMIT}}
pub(super) struct Gate{
    sample_at:Instant,last_sample:Instant,refill_at:Option<Instant>,next_adjust:Instant,
    previous:Option<BulkPressureInput>,read_sample:u64,bulk_sample:u64,blocked_sample:u64,
    reference:u64,target:Option<u64>,floor:u64,bulk_left:usize,short_left:usize,
    bad:u8,good:u8,quiet:u8,plateau:u8,entry_loss:u64,entry_reference:u64,
    last_id:u64,
    samples:u64,activations:u64,exits:u64,retreats:u64,probes:u64,
    read_total:u64,bulk_total:u64,blocked_total:u64,granted_bulk:u64,granted_short:u64,
    min_target:u64,max_target:u64,
}
impl Gate{
    pub(super) fn new(now:Instant,mtu:u16)->Self{
        let floor=u64::from(mtu.saturating_sub(40).max(64))*2*5;
        eprintln!("H3288_BULK_CONTROL_START local_origin_only=1 sample_ms=100 refill_ms=20 short_bytes=65536 floor_sample_bytes={floor}");
        Self{sample_at:now,last_sample:now,refill_at:None,next_adjust:now,previous:None,
            read_sample:0,bulk_sample:0,blocked_sample:0,reference:0,target:None,floor,
            bulk_left:0,short_left:0,bad:0,good:0,quiet:0,plateau:0,entry_loss:0,entry_reference:0,
            last_id:0,samples:0,activations:0,exits:0,retreats:0,probes:0,read_total:0,bulk_total:0,
            blocked_total:0,granted_bulk:0,granted_short:0,min_target:u64::MAX,max_target:0}
    }
    pub(super) fn due(&self,now:Instant)->bool{now>=self.sample_at}
    pub(super) fn deadline(&self)->Option<Instant>{self.target.map(|_|self.refill_at.map_or(self.sample_at,|d|d.min(self.sample_at)))}
    pub(super) fn active(&self)->bool{self.target.is_some()}
    pub(super) fn last_id(&self)->u64{self.last_id}
    pub(super) fn room(&self,flow:FlowPressure)->usize{
        if !self.active(){return usize::MAX}
        if flow.large(){self.bulk_left.min(BULK_TURN)}
        else{self.short_left.min((SHORT_LIMIT-flow.bytes) as usize)}
    }
    pub(super) fn read(&mut self,id:u64,flow:&mut FlowPressure,n:usize,eligible:bool)->bool{
        // Classification is cumulative bytes actually read into Middle,
        // not packet size/ports; count a bounded short prefix per flow.
        let was_large=flow.large();
        let old=flow.bytes;flow.bytes=old.saturating_add(n as u64);
        self.read_sample=self.read_sample.saturating_add(n as u64);
        self.read_total=self.read_total.saturating_add(n as u64);
        let bulk=if eligible{flow.bytes.saturating_sub(SHORT_LIMIT).saturating_sub(old.saturating_sub(SHORT_LIMIT))}else{0};
        self.bulk_sample=self.bulk_sample.saturating_add(bulk);
        self.bulk_total=self.bulk_total.saturating_add(bulk);
        if !eligible||!self.active(){return false}
        let (original,next)=if was_large{let a=self.bulk_left;self.bulk_left=self.bulk_left.saturating_sub(n);(a,self.bulk_left)}
            else{let a=self.short_left;self.short_left=self.short_left.saturating_sub(n);(a,self.short_left)};
        if n!=0{self.last_id=id}
        if n!=0&&next==0{self.blocked();}
        original!=0&&next==0
    }
    pub(super) fn blocked(&mut self){self.blocked_sample+=1;self.blocked_total+=1;}
    fn install_target(&mut self,now:Instant,target:u64){
        let t=target.max(self.floor);self.target=Some(t);
        self.min_target=self.min_target.min(t);self.max_target=self.max_target.max(t);
        // Avoid carrying unsent grants or accumulating idle burst debt.
        self.bulk_left=self.bulk_left.min((t/5).max(1) as usize);
        self.next_adjust=now+ADJUST;
        if self.refill_at.is_none(){self.refill_at=Some(now);}
    }
    fn release(&mut self,reason:&str){
        if self.target.take().is_some(){
            self.exits+=1;eprintln!("H3288_BULK_CONTROL_EXIT reason={reason} samples={} read={} bulk={} blocked={}",self.samples,self.read_total,self.bulk_total,self.blocked_total);
        }
        self.bulk_left=0;self.short_left=0;self.refill_at=None;self.bad=0;self.good=0;self.quiet=0;self.plateau=0;
    }
    pub(super) fn refill(&mut self,now:Instant)->bool{
        if self.refill_at.is_none_or(|t|now<t){return false}
        let Some(t)=self.target else {self.refill_at=None;return false};
        self.bulk_left=(t/5).max(1).min(usize::MAX as u64) as usize;
        self.short_left=SHORT_GRANT;
        self.granted_bulk=self.granted_bulk.saturating_add(self.bulk_left as u64);
        self.granted_short=self.granted_short.saturating_add(self.short_left as u64);
        self.refill_at=Some(now+REFILL);
        true
    }
    pub(super) fn observe(&mut self,now:Instant,s:BulkPressureInput)->bool{
        if !self.due(now){return false}
        let elapsed=now.saturating_duration_since(self.last_sample).as_millis().max(1);
        self.last_sample=now;self.sample_at=now+SAMPLE;self.samples+=1;
        let bulk=((self.bulk_sample as u128)*100/elapsed).min(u64::MAX as u128) as u64;
        let demand_bulk=self.bulk_sample!=0||self.blocked_sample!=0;
        self.read_sample=0;self.bulk_sample=0;self.blocked_sample=0;
        let prev=self.previous.replace(s);
        let Some(p)=prev else{return false};
        let offered=s.sparse_offered.saturating_sub(p.sparse_offered);
        let served=s.sparse_served.saturating_sub(p.sparse_served);
        let lost=s.sparse_refused.saturating_sub(p.sparse_refused).saturating_add(s.sparse_evicted.saturating_sub(p.sparse_evicted));
        let near=s.base_capacity!=0&&s.base_peak_since_snapshot.max(s.base_used)>=s.base_capacity.saturating_mul(3)/4;
        let pressure=s.sparse_demand&&offered!=0&&lost!=0&&near&&demand_bulk;
        if !self.active(){
            if bulk!=0 {self.reference=if self.reference==0{bulk}else{self.reference.saturating_mul(3)/4+bulk/4};self.quiet=0;}
            else if !demand_bulk{self.quiet=self.quiet.saturating_add(1);if self.quiet>=2{self.reference=0;}}
            self.bad=if pressure&&bulk!=0{self.bad.saturating_add(1)}else{0};
            if self.bad>=2&&self.reference>self.floor{
                self.activations+=1;self.entry_reference=self.reference;self.entry_loss=lost;
                self.install_target(now,self.reference.saturating_mul(3)/4);
                eprintln!("H3288_BULK_CONTROL_ENTER ref_sample_bytes={} target_sample_bytes={} sparse_offer={} sparse_served={} sparse_loss={} mailbox_peak={} cap={} pressure_active={}",self.reference,self.target.unwrap(),offered,served,lost,s.base_peak_since_snapshot,s.base_capacity,s.pressure_active as u8);
                return true
            }
            return false
        }
        if !s.sparse_demand {self.release("no_sparse_demand");return true}
        self.quiet=if !demand_bulk{self.quiet.saturating_add(1)}else{0};
        if self.quiet>=2{self.release("no_bulk_progress_or_waiter");return true}
        self.good=if lost==0&&!near{self.good.saturating_add(1)}else{0};
        self.bad=if pressure{self.bad.saturating_add(1)}else{0};
        if self.bad!=0&&bulk!=0&&self.entry_reference!=0&&bulk.saturating_mul(10)<self.entry_reference.saturating_mul(7)&&lost>=self.entry_loss{
            self.plateau=self.plateau.saturating_add(1)
        }else{self.plateau=0}
        if now<self.next_adjust{return false}
        let target=self.target.unwrap();
        if self.bad>=2&&bulk!=0&&self.plateau<3&&target>self.floor{
            self.retreats+=1;self.install_target(now,target.saturating_mul(3)/4);
            eprintln!("H3288_BULK_CONTROL_ADJUST direction=down target_sample_bytes={} actual_bulk_sample={} sparse_loss={}",self.target.unwrap(),bulk,lost);
            true
        }else if self.good>=3||self.plateau>=3{
            // A local loss mechanism unchanged after real bulk reduction
            // is not evidence to keep reducing until zero; conservative probe.
            self.probes+=1;let step=(self.reference/12).max(self.floor/5).max(1);
            let next=target.saturating_add(step);
            if next>=self.reference&&self.good>=3{self.release("recovered_reference");return true}
            self.install_target(now,next.min(self.reference.max(target)));
            eprintln!("H3288_BULK_CONTROL_ADJUST direction=up target_sample_bytes={} actual_bulk_sample={} plateau={} sparse_loss={}",self.target.unwrap(),bulk,self.plateau,lost);
            true
        }else{false}
    }
}
impl Drop for Gate{
    fn drop(&mut self){
        eprintln!("H3288_BULK_CONTROL_STOP samples={} activation={} exit={} retreats={} probes={} reference={} min_target={} max_target={} final_active={} read={} bulk={} blocked={} granted_bulk={} granted_short={}",self.samples,self.activations,self.exits,self.retreats,self.probes,self.reference,if self.min_target==u64::MAX{0}else{self.min_target},self.max_target,self.active() as u8,self.read_total,self.bulk_total,self.blocked_total,self.granted_bulk,self.granted_short);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn input(n:u64,lost:u64,high:bool,demand:bool)->BulkPressureInput{
        BulkPressureInput{base_used:if high{900}else{100},base_capacity:1024,base_peak_since_snapshot:if high{1024}else{300},sparse_offered:n,sparse_refused:lost,sparse_demand:demand,pressure_active:high,..Default::default()}
    }
    #[test]
    fn h3288_controller_only_actual_pressure_and_grant_then_recovers(){
        let now=Instant::now();let mut g=Gate::new(now,1400);let mut f=FlowPressure{bytes:SHORT_LIMIT};
        g.observe(now,input(0,0,false,false));
        g.read(1,&mut f,1_000_000,true);
        g.observe(now+SAMPLE,input(100,0,true,true));
        assert!(!g.active());
        g.read(1,&mut f,1_000_000,true);
        g.observe(now+SAMPLE*2,input(110,2,true,true));
        assert!(!g.active());
        g.read(1,&mut f,1_000_000,true);
        assert!(g.observe(now+SAMPLE*3,input(120,4,true,true)));
        assert!(g.active());assert_eq!(g.target,Some(750_000));
        assert!(g.refill(now+SAMPLE*3));assert_eq!(g.bulk_left,150_000);
        assert!(!g.refill(now+SAMPLE*3));
        for i in 4..=5{
            g.read(1,&mut f,10_000,true);
            g.observe(now+SAMPLE*i,input(120+10*u64::from(i-3),4+2*u64::from(i-3),true,true));
            assert_eq!(g.target,Some(750_000)); // settle/hold interval
        }
        assert!(g.observe(now+SAMPLE*6,input(150,8,false,false)));
        assert!(!g.active());assert_eq!(g.room(f),usize::MAX);
    }
    #[test]
    fn h3288_controller_real_hold_retreat_short_and_slow_recovery(){
        let now=Instant::now();let mut g=Gate::new(now,1400);let mut f=FlowPressure{bytes:SHORT_LIMIT};
        g.observe(now,input(0,0,false,false));
        for i in 1..=2{g.read(1,&mut f,1_000_000,true);g.observe(now+SAMPLE*i,input(u64::from(i)*10,u64::from(i)*2,true,true));}
        assert_eq!(g.target,Some(750_000));
        let t=now+SAMPLE*2;
        g.refill(t);
        let mut short=FlowPressure::default();assert_eq!(g.room(short),SHORT_GRANT);
        g.read(2,&mut short,SHORT_GRANT,true);
        assert_eq!(g.room(FlowPressure::default()),0,"no unlimited fresh-short bypass");
        assert_eq!(g.room(f),BULK_TURN);
        for i in 3..=5 {
            // Actual bulk read progress under continued local pressure.
            g.refill(now+SAMPLE*i);
            for _ in 0..4{let n=g.room(f);g.read(1,&mut f,n,true);}
            g.observe(now+SAMPLE*i,input(u64::from(i)*10,u64::from(i),true,true));
        }
        assert_eq!(g.retreats,1);assert!(g.target.unwrap()<750_000);
        let low=g.target.unwrap();
        for i in 6..=8{
            g.refill(now+SAMPLE*i);
            let n=g.room(f);g.read(1,&mut f,n,true);
            g.observe(now+SAMPLE*i,input(u64::from(i)*10,5,false,true));
        }
        assert_eq!(g.probes,1);assert!(g.target.unwrap()>low&&g.target.unwrap()<g.reference);
        assert!(g.active());
        assert!(g.observe(now+SAMPLE*9,input(90,5,false,false)));
        assert!(!g.active());
    }
    #[test]
    fn h3288_controller_zero_bulk_or_no_sparse_loss_never_limits(){
        let now=Instant::now();let mut g=Gate::new(now,1400);let mut f=FlowPressure{bytes:SHORT_LIMIT};
        for i in 0..5 {g.observe(now+SAMPLE*i,input(u64::from(i)*10,u64::from(i),true,true));assert!(!g.active());}
        for i in 5..10 {g.read(1,&mut f,100_000,true);g.observe(now+SAMPLE*i,input(50+u64::from(i)*10,4,true,false));assert!(!g.active());}
    }
}
