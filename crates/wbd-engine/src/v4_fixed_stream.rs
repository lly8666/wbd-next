//! M0 original-owner *composition* for many FEC Fixed blocks. No credential
//! grant, AEAD, kernel-send, peer-delivery or product-mode authority lives here.
//! Only Go-verified original owner may call this after exact epoch policy.
//! Source-first callback is synchronous; deferred parity takes bounded turns.
//! Existing M1 Fec2Owner and M3 StagedParity remain the sole sources of truth.
#![forbid(unsafe_code)]
use std::ops::Range;
use crate::memory::UniqueBuffer;
use crate::runtime::fec2_owner::{
    Accepted,Fec2Owner,FecMode,FecError,Limits,ParityJob,Profile as OwnerProfile,
    OwnerReport,SourceTicket,
};
use crate::fec2_staged::StagedParity;
use wbd_codec::fec_v2::{
    BackendChoice,Profile as CodecProfile,Rs16,Error as CodecError,MAX_BATCH_ROWS
};
use wbd_types::{ConfigRevision,MonoNs};

/// This confirms an immutable ciphertext kernel-copy prefix, not delivery.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum DriverProof { Copied, NotSent, Uncertain, Staged }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum IdleRepairTiming { Original, First, Window, Hybrid, Compact, PairAware, PairHold,
    Fill, FillPair, FillPairLong, FillFair, FillFair16, FillFairGraded, FillFairPair }
impl IdleRepairTiming {
    fn window(self, rows:u8)->bool{
        self==Self::Window||self==Self::Hybrid&&rows>=3
    }
    fn first(self, rows:u8)->bool{
        self==Self::First||self==Self::Hybrid&&rows==2
    }
    fn pair(self)->bool{matches!(self,Self::PairAware|Self::PairHold|Self::FillPair|Self::FillPairLong|Self::FillFairPair)}
    fn fill(self)->bool{matches!(self,Self::Fill|Self::FillPair|Self::FillPairLong|Self::FillFair|Self::FillFair16|Self::FillFairGraded|Self::FillFairPair)}
    fn fair(self)->bool{matches!(self,Self::FillFair|Self::FillFair16|Self::FillFairGraded|Self::FillFairPair)}
    fn horizon(self)->Option<u64>{match self{
        Self::FillPairLong=>Some(32_000_000),
        Self::FillFair16=>Some(16_000_000),
        _=>None,
    }}
    pub(crate) fn equal_experiment(self)->bool{self.pair()||self.fill()}
}
const PAIR_GAP_NS:u64=1_000_000;
const PAIR_LIFETIME_NS:u64=32_000_000;
#[derive(Debug)]
pub enum StreamError { Stopped, StaleRevision, Busy, Invalid, Owner(FecError), Codec(CodecError) }
struct InFlight {
    job:ParityJob,
    prepared:StagedParity,
    copied:u8,
    staged:u8,
    capacity_known:bool,
}
// Only the optional Fixed High/Maximum scheduler uses these flights. Each keeps one
// native <=4-row quantum; a row is sealed only at its actual M4 position.
type Rows=[Vec<u8>;MAX_BATCH_ROWS];
struct Tail {
    data: Option<StagedParity>,
    batches:[Rows;4],
}
impl Tail {
    fn empty()->Box<Self>{
        Box::new(Self{data:None,batches:Default::default()})
    }
}
impl Drop for Tail {
    fn drop(&mut self){
        if let Some(data)=self.data.take(){data.into_workspace().fill(0)}
        for row in self.batches.iter_mut().flatten(){row.fill(0)}
    }
}
struct Encoder {
    helper:crate::h3154_worker::Helper<Box<Tail>,Result<Box<Tail>,CodecError>>,
    active:Option<(usize,u64,ConfigRevision)>,
    pool:[Option<Box<Tail>>;2],
    ready:u64,late:u64,
}
impl Encoder {
    fn new(budget:usize,init:impl FnOnce()->bool+Send+'static)->Option<Box<Self>>{
        let codec=Rs16::new();
        let helper=crate::h3154_worker::Helper::start("wbd-fec-tail",init,move |mut tail:Box<Tail>|{
            let data=tail.data.as_mut().unwrap();
            for rows in &mut tail.batches{
                data.next_quantum_reuse(&codec,budget,BackendChoice::default(),rows)?;
            }
            Ok(tail)
        })?;
        Some(Box::new(Self{helper,active:None,pool:[Some(Tail::empty()),Some(Tail::empty())],ready:0,late:0}))
    }
    // Only unsealed math leaves this stream. Do not hold up a new source,
    // spin for results or change expiry. Discard a retired flight's return.
    fn collect(&mut self,flights:&mut [Option<PipelineFlight>;2])->Result<(),StreamError>{
        let Some((i,id,revision))=self.active else{return Ok(())};
        let mut tail=match self.helper.ready(){
            Ok(result)=>result.map_err(StreamError::Codec)?,
            Err(std::sync::mpsc::TryRecvError::Empty)=>return Ok(()),
            Err(_)=>return Err(StreamError::Invalid),
        };
        self.active=None;
        if let Some(f)=flights[i].as_mut().filter(|f|f.job.block_id==id&&f.job.revision==revision&&f.prepared.is_none()){
            f.prepared=tail.data.take();
            f.end=20;
            f.tail=Some(tail);
            self.ready+=1;
        }else{
            self.late+=1;
            if let Some(data)=tail.data.take(){data.into_workspace().fill(0)}
            self.pool[i]=Some(tail);
        }
        Ok(())
    }
    fn launch(&mut self,i:usize,f:&mut PipelineFlight){
        if self.active.is_some()||f.job.k!=16||f.job.r!=20||f.prepared.as_ref().unwrap().remaining_rows()!=16{return}
        let Some(mut tail)=self.pool[i].take()else{return};
        tail.data=f.prepared.take();
        match self.helper.offer(tail){
            Ok(())=>self.active=Some((i,f.job.block_id,f.job.revision)),
            Err(mut tail)=>{f.prepared=tail.data.take();self.pool[i]=Some(tail);}
        }
    }
}
impl Drop for Encoder{
    fn drop(&mut self){eprintln!("H3154_FEC ready_blocks={} retired_returns={}",self.ready,self.late);}
}
struct PipelineFlight{
    tail:Option<Box<Tail>>,
    job:ParityJob,prepared:Option<StagedParity>,rows:[Vec<u8>;MAX_BATCH_ROWS],
    next:usize,end:usize,copied:u8,staged:u8,known:bool,
    repair_window:Option<RepairWindow>,
    pair_due:Option<u64>,idle_turn:Option<u64>,
}
impl PipelineFlight{
    fn remaining(&self)->usize{self.prepared.as_ref().map_or(16,StagedParity::remaining_rows)+self.end-self.next}
    fn final_turn(&self,pressure:bool)->u64{
        let mut normal=self.job.expire_at.0.saturating_sub(1_000_000);
        if let Some(idle)=self.idle_turn{normal=normal.min(idle);}
        if pressure{normal.min(self.job.closed_at.0.saturating_add(9_000_000))}else{normal}
    }
    fn next_repair_turn(&self,pressure:bool)->u64{
        self.repair_window.as_ref().map(|w|w.due).or(self.pair_due)
            .map_or(self.final_turn(pressure),|due|due.min(self.final_turn(pressure)))
    }
}

/// Finite window for a short block under burst erasures. Source timetables
/// and the two existing held jobs do not change. A slow worker may still
/// drain the genuine remaining rows in the final turn as before.
struct RepairWindow{spacing:u64,due:u64}
impl RepairWindow{
    fn short_job(job:&mut ParityJob, compact:bool)->Option<Self>{
        if compact {
            // Two adjacent emissions can share one erasure. Allow the
            // smallest partial blocks one existing deadline turn per row,
            // but retain the original lifetime and full-block schedule.
            let last_early_turn=8u64;
            if job.k>5||job.r<2||u64::from(job.r)>last_early_turn{return None}
            return Some(Self{spacing:1_000_000,due:job.closed_at.0.saturating_add(1_000_000)});
        }
        if usize::from(job.k)>=crate::runtime::fec2_owner::SOURCE_MAX||
            job.r<2||4*u16::from(job.r)<=u16::from(job.k.saturating_sub(1)){return None}
        // At most another ten ms for an already active job. Equal spacing
        // up to three ms gives distinct ordinary send opportunities while
        // keeping the common small-r repair from waiting for the full limit.
        let spacing=(19/u64::from(job.r)).clamp(1,3)*1_000_000;
        let last=job.closed_at.0.saturating_add(spacing*u64::from(job.r));
        job.expire_at.0=job.expire_at.0.max(last.saturating_add(1_000_000));
        Some(Self{spacing,due:job.closed_at.0.saturating_add(spacing)})
    }
}
// Experimental rotating 1/32 thread CPU/wall samples; no timing or FEC
// policy uses these observations. Report on the original stream Stop.
#[derive(Default)]
struct FecMathSample { calls:u64,samples:u64,cpu_ns:u64,wall_ns:u64 }
fn fec_math_thread_cpu()->u64{
    #[cfg(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    { crate::v4_embedded_go::owner_thread_cpu_ns() }
    #[cfg(not(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android"))))]
    { 0 }
}
impl FecMathSample{
    fn begin(&mut self,enabled:bool)->Option<(std::time::Instant,u64)>{
        if !enabled{return None}
        self.calls+=1;
        if self.calls%32!=(self.calls/32)%32{return None}
        Some((std::time::Instant::now(),fec_math_thread_cpu()))
    }
    fn finish(&mut self,start:Option<(std::time::Instant,u64)>){
        if let Some((wall,cpu))=start{
            self.samples+=1;
            self.cpu_ns=self.cpu_ns.saturating_add(fec_math_thread_cpu().saturating_sub(cpu));
            self.wall_ns=self.wall_ns.saturating_add(wall.elapsed().as_nanos().min(u64::MAX as u128) as u64);
        }
    }
    fn report(&self,stage:&str){
        eprintln!("H3183_FEC_MATH stage={stage} calls={} samples={} cpu_ns={} wall_ns={}",self.calls,self.samples,self.cpu_ns,self.wall_ns);
    }
}
// H3341 is an opt-in physical duplicate tail. The original RS row and
// deadline stay unchanged; only already encoded bytes can be repeated.
const H3341_EXTRA_TAG:u8=0x80;
const H3341_TAIL_CAP:usize=128;
fn h3341_target(k:u8,r:u8)->u8{
    if k>=16{return r}
    r.max(k.saturating_mul(5).min(20))
}
struct ShortBytes(Vec<u8>);
impl Drop for ShortBytes{fn drop(&mut self){self.0.fill(0);}}
struct ShortCopy{
    bytes:std::sync::Arc<ShortBytes>,block:u64,row:u8,rev:ConfigRevision,due:u64,expire:u64,
}
#[derive(Default)]
struct ShortRepair{
    enabled:bool,queue:Vec<ShortCopy>,planned:u64,cached:u64,copied:u64,
    not_sent:u64,uncertain:u64,groups:[u64;4],
}
impl ShortRepair{
    fn start_group(&mut self,k:u8,r:u8){
        let extra=h3341_target(k,r)-r;
        if extra==0{return}
        self.planned+=u64::from(extra);
        self.groups[usize::from(k.min(4)-1)]+=1;
    }
    fn cache(&mut self,wire:&[u8],job:&ParityJob,row:u8){
        let extra=h3341_target(job.k,job.r)-job.r;
        if extra==0{return}
        let bytes=std::sync::Arc::new(ShortBytes(wire.to_vec()));
        // Round robin over original row identities, with a block-dependent
        // rotation. At most one plaintext clone per independent row.
        let rotation=(job.block_id%u64::from(job.r)) as u8;
        for n in 0..extra{
            if (n+rotation)%job.r!=row{continue}
            if self.queue.len()>=H3341_TAIL_CAP{continue}
            let closed=job.closed_at.0;
            let due=closed.saturating_add(14_000_000+u64::from(n)*18_000_000/u64::from(extra.saturating_sub(1).max(1)));
            self.queue.push(ShortCopy{bytes:bytes.clone(),block:job.block_id,row,rev:job.revision,
                due,expire:closed.saturating_add(34_000_000)});
            self.cached+=1;
        }
    }
    fn reap(&mut self,now:MonoNs){self.queue.retain(|c|c.expire>=now.0);}
    fn deadline(&self)->Option<MonoNs>{self.queue.iter().map(|c|MonoNs(c.due)).min()}
    fn take(&mut self,now:MonoNs)->Option<ShortCopy>{
        let i=self.queue.iter().enumerate().filter(|(_,c)|c.due<=now.0)
            .min_by_key(|(_,c)|c.due).map(|(i,_)|i)?;
        Some(self.queue.swap_remove(i))
    }
    fn settle(&mut self,proof:DriverProof)->Result<(),StreamError>{
        match proof{
            DriverProof::Copied=>self.copied+=1,
            DriverProof::NotSent=>self.not_sent+=1,
            DriverProof::Uncertain=>self.uncertain+=1,
            DriverProof::Staged=>return Err(StreamError::Invalid),
        }
        Ok(())
    }
}
struct MaxPipeline{
    short:ShortRepair,
    math_profile:bool,math_pack:FecMathSample,math_quantum:FecMathSample,math_callback:FecMathSample,
    encoder:Option<Box<Encoder>>,
    depth:usize,flights:[Option<PipelineFlight>;2],cursor:usize,phase:usize,
    idle_repair_timing:IdleRepairTiming,
    last_symbol:Option<(u64,u64)>,pair_credit:usize,observe_pair_order:bool,
    close_pairs:u64,same_close_pairs:u64,deferred_turns:u64,terminal_collisions:u64,after_sources_rows:u64,
    repair_backlog_samples:[u64;4],
    staged_slots:Vec<usize>,copied_sources:u64,copied_repairs:u64,
    wide_audit:bool,actor_age_audit:bool,wide_staged:u64,wide_max_stage_age_ns:u64,wide_settled:u64,wide_max_settle_age_ns:u64,wide_expired_settle:u64,
    mixed_turns:u64,kind_switches:u64,
    generated_rows:u64,expired_flight_rows:u64,
    source_workspace:[Vec<u8>;2],
    row_workspace:[[Vec<u8>;MAX_BATCH_ROWS];2],
}
impl MaxPipeline{
    fn new(depth:usize)->Self{
        Self{short:ShortRepair::default(),math_profile:std::env::var("WBD_H3183_FEC_PROFILE").as_deref()==Ok("1"),math_pack:FecMathSample::default(),math_quantum:FecMathSample::default(),math_callback:FecMathSample::default(),encoder:None,depth,flights:std::array::from_fn(|_|None),cursor:0,phase:0,
            idle_repair_timing:IdleRepairTiming::Original,last_symbol:None,pair_credit:0,
            observe_pair_order:std::env::var_os("WBD_FEC_RECOVERY_OBSERVE").as_deref()==Some(std::ffi::OsStr::new("1")),
            close_pairs:0,same_close_pairs:0,deferred_turns:0,terminal_collisions:0,after_sources_rows:0,
            repair_backlog_samples:[0;4],
            staged_slots:Vec::with_capacity(32),copied_sources:0,copied_repairs:0,
            wide_audit:cfg!(target_os="linux")&&std::env::var_os("WBD_H3193_WIDE_FIXED6").as_deref()==Some(std::ffi::OsStr::new("1")),
            actor_age_audit:cfg!(target_os="linux")&&std::env::var_os("WBD_H3198_FEC_AGE").as_deref()==Some(std::ffi::OsStr::new("1")),
            wide_staged:0,wide_max_stage_age_ns:0,wide_settled:0,wide_max_settle_age_ns:0,wide_expired_settle:0,
            mixed_turns:0,kind_switches:0,generated_rows:0,expired_flight_rows:0,
            source_workspace:std::array::from_fn(|_|Vec::new()),
            row_workspace:std::array::from_fn(|_|std::array::from_fn(|_|Vec::new()))}
    }
    fn track_order(&self)->bool{self.observe_pair_order||self.idle_repair_timing.pair()}
    // Diagnostic on staging order only. Neither a driver readback nor a
    // claim about when a physical link emits the corresponding frame.
    fn note_symbol(&mut self,block:u64,now:MonoNs){
        if let Some((old,at))=self.last_symbol{
            if now.0.saturating_sub(at)<25_000{
                self.close_pairs+=1;
                self.same_close_pairs+=u64::from(old==block);
            }
        }
        self.last_symbol=Some((block,now.0));
    }
    fn retire(&mut self,owner:&mut Fec2Owner,now:Option<MonoNs>){
        for i in 0..self.depth{
            let slot=&mut self.flights[i];
            if slot.as_ref().is_some_and(|f|f.staged==0&&
                (f.remaining()==0||now.is_some_and(|t|t.0>f.job.expire_at.0))){
                let f=slot.take().unwrap();
                let complete=f.remaining()==0;
                if !complete{self.expired_flight_rows+=f.remaining() as u64;}
                // Return precisely this settled slot's buffers. Neither
                // encoded rows awaiting M4 nor another flight can borrow them.
                if let Some(data)=f.prepared{self.source_workspace[i]=data.into_workspace();}
                if let (Some(enc),Some(tail))=(&mut self.encoder,f.tail){enc.pool[i]=Some(tail);}
                self.row_workspace[i]=f.rows;
                owner.finish_parity(f.job,f.copied,f.known&&complete);
            }
        }
    }
    fn scrub_idle(&mut self){
        for bytes in &mut self.source_workspace{bytes.fill(0);}
        for rows in &mut self.row_workspace{for row in rows{row.fill(0);}}
    }
    fn waiting_for_slot(&self,owner:&Fec2Owner)->bool{
        matches!(self.idle_repair_timing,IdleRepairTiming::Window|IdleRepairTiming::Hybrid|
            IdleRepairTiming::Compact|IdleRepairTiming::PairHold|IdleRepairTiming::FillPairLong|IdleRepairTiming::FillFair16)&&owner.has_ready_parity()&&
            self.flights[..self.depth].iter().all(Option::is_some)
    }
    // A single existing source opportunity can be deferred only when
    // both parity flights still have rows and a completed group waits.
    // Never reserve work for a hypothetical future repair.
    fn actual_repair_backlog(&self,owner:&Fec2Owner)->usize{
        if self.depth==2&&self.flights[..self.depth].iter().all(|slot|
            slot.as_ref().is_some_and(|f|f.remaining()>0)){owner.queued_parity_jobs()}else{0}
    }
    fn fair_penalty(&self,owner:&Fec2Owner)->usize{
        if !self.idle_repair_timing.fair(){return 0}
        let waiting=self.actual_repair_backlog(owner);
        if waiting==0{return 0}
        if self.idle_repair_timing==IdleRepairTiming::FillFairGraded{
            // Same two native flights, bounded existing queues. At
            // higher actual backlog, defer at most three new sources;
            // no added wait, feedback, repair, or cache capacity.
            crate::runtime::fec2_owner::graded_repair_penalty(waiting)
        }else{1}
    }
    fn next_deadline(&self,owner:&Fec2Owner)->Option<MonoNs>{
        let pressure=self.waiting_for_slot(owner);
        owner.pipeline_deadline(!pressure).into_iter().chain(self.flights[..self.depth].iter()
            .filter_map(|f|f.as_ref()).filter(|f|f.remaining()>0)
            .map(|f|MonoNs(f.next_repair_turn(pressure))))
            .chain(self.short.deadline()).min_by_key(|t|t.0)
    }
}
/// Exactly one original generation/direction owns one instance; no global queue.
pub struct FixedStream {
    owner:Fec2Owner,
    codec:Rs16,
    profile:CodecProfile,
    revision:ConfigRevision,
    record_payload_budget:usize,
    in_flight:Option<InFlight>,
    pipeline:Option<Box<MaxPipeline>>,
    // At most one prior applied revision can have bounded old parity jobs
    // draining through the same original M4 / same monotone block-id owner.
    // The new source is first-sealed immediately; only old parity rows use
    // the prior profile's codec shape, never a newly selected matrix.
    prior_profile:Option<(ConfigRevision,CodecProfile)>,
    // Bounded 4-row plaintext parity scratch, reused for every block,
    // never exposed or borrowed across the synchronous original M4 seal.
    parity_scratch:[Vec<u8>;MAX_BATCH_ROWS],
    // One bounded MAX_K*symbol_len source workspace. Recovered ONLY after
    // original M4 finishes the previous job; zeroed on Stop.
    source_scratch:Vec<u8>,
    stopped:bool,
}
impl FixedStream {
    /// Caller must have validated original Go TLS principal/epoch, feature7,
    /// direction and monotone requested revision. No permission is minted here.
    pub fn new(profile:u8,revision:u64,record_payload_budget:usize)->Option<Self>{
        if revision==0||record_payload_budget<=14||record_payload_budget>65535{
            return None;
        }
        let (m1,m3)=match profile {
            0=>(OwnerProfile::Light,CodecProfile::Light),
            1=>(OwnerProfile::Mild,CodecProfile::Mild),
            2=>(OwnerProfile::Medium,CodecProfile::Medium),
            3=>(OwnerProfile::Balanced,CodecProfile::Balanced),
            4=>(OwnerProfile::High,CodecProfile::High),
            5=>(OwnerProfile::Strong,CodecProfile::Strong),
            6=>(OwnerProfile::Maximum,CodecProfile::Maximum),
            _=>return None,
        };
        let owner=Fec2Owner::new(FecMode::Normal,m1,ConfigRevision(revision),
            Limits{
                pending_bytes:2*1024*1024,
                pending_jobs:64,
                max_frame:record_payload_budget-14,
            })?;
        Some(Self{owner,codec:Rs16::new(),profile:m3,
            revision:ConfigRevision(revision),record_payload_budget,
            in_flight:None,pipeline:None,prior_profile:None,
            parity_scratch:std::array::from_fn(|_|Vec::new()),
            source_scratch:Vec::new(),stopped:false})
    }
    /// Read-only authentic profile of the original FixedStream, not GUI intent.
    pub fn profile_index(&self)->u8{
        match self.profile{
            CodecProfile::Light=>0,CodecProfile::Mild=>1,
            CodecProfile::Medium=>2,CodecProfile::Balanced=>3,
            CodecProfile::High=>4,CodecProfile::Strong=>5,
            CodecProfile::Maximum=>6,
        }
    }
    pub fn revision(&self)->ConfigRevision{self.revision}
    pub fn report(&self)->OwnerReport{self.owner.report()}
    // Product P2 by default; explicit P0/P1 remain historical lab comparisons, read only at attach.
    pub(crate) fn configured_pipeline_depth()->Option<usize>{
        match std::env::var("WBD_FEC_MAX_PIPELINE"){
            Err(std::env::VarError::NotPresent)=>Some(2),
            Ok(v) if v=="0"=>Some(0),
            Ok(v) if v=="1"=>Some(1),
            Ok(v) if v=="2"=>Some(2),
            _=>None,
        }
    }
    pub(crate) fn enable_max_pipeline(&mut self,depth:usize)->Option<()>{
        if !matches!(depth,1|2)
            ||self.owner.report().open_bytes!=0||self.owner.report().outstanding_jobs!=0{return None}
        self.owner.set_interleave_depth(depth);
        self.pipeline=Some(Box::new(MaxPipeline::new(depth)));
        Some(())
    }
    /// Production P2 default; keep all original rows and source/repair
    /// deadlines. Historic standalone/P1/P0 comparisons remain selectable.
    pub(crate) fn trial_encoder(&mut self,init:impl FnOnce()->bool+Send+'static){
        if let Some(p)=&mut self.pipeline{p.encoder=Encoder::new(self.record_payload_budget,init)}
    }
    pub(crate) fn enable_product_pressure(&mut self){
        if let Some(p)=self.pipeline.as_mut(){
            if p.depth==2{p.idle_repair_timing=IdleRepairTiming::FillFairGraded;}
        }
    }
    pub(crate) fn h3341_enable_short_repair(&mut self,enabled:bool){
        if let Some(p)=self.pipeline.as_mut(){
            p.short.enabled=enabled&&p.depth==2&&self.profile==CodecProfile::Maximum;
            eprintln!("H3341_SHORT_REPAIR_START enabled={}",u8::from(p.short.enabled));
        }
    }
    pub(crate) fn product_pressure_name(&self)->IdleRepairTiming{
        self.pipeline.as_ref().map_or(IdleRepairTiming::Original,|p|p.idle_repair_timing)
    }
    /// Cold opt-in for ordinary short-block repair scheduling.
    pub(crate) fn set_idle_repair_timing(&mut self,choice:IdleRepairTiming){
        if let Some(p)=self.pipeline.as_mut(){
            if let Some(ns)=choice.horizon(){if !self.owner.extend_normal_repair_horizon(ns){return}}
            p.idle_repair_timing=choice;
        }
    }
    pub(crate) fn fill_after_sources(&self)->bool{
        self.pipeline.as_ref().is_some_and(|p|p.idle_repair_timing.fill())
    }
    pub(crate) fn note_after_sources_rows(&mut self,rows:usize){
        if let Some(p)=self.pipeline.as_mut(){
            if p.track_order()||p.idle_repair_timing.fill(){p.after_sources_rows+=rows as u64;}
        }
    }
    /// Optional Normal Fixed6 shape, on an empty authenticated owner.
    pub(crate) fn set_dense_full_repair_profile(&mut self,index:u8)->Option<()>{
        if !self.pipeline.as_ref().is_some_and(|p|p.depth==2){return None}
        let profile=match index {
            4=>OwnerProfile::High,5=>OwnerProfile::Strong,_=>return None
        };
        self.owner.set_dense_full_repair_profile(profile)
    }
    fn job_codec_profile(owner:&Fec2Owner,job:&ParityJob,configured:CodecProfile)->CodecProfile{
        if configured!=CodecProfile::Maximum{return configured}
        match owner.dense_full_repair_profile(job.class,job.k){
            Some(OwnerProfile::High)=>CodecProfile::High,
            Some(OwnerProfile::Strong)=>CodecProfile::Strong,
            _=>configured,
        }
    }
    pub(crate) fn pipeline_enabled(&self)->bool{self.pipeline.is_some()}
    pub(crate) fn pipeline_has_work(&self)->bool{
        self.pipeline.as_ref().is_some_and(|p|{
            #[cfg(any(target_os="linux",target_os="android"))]
            if self.owner.row_planner_enabled()&&self.owner.has_open_sources(){return true}
            p.flights.iter().any(Option::is_some)||self.owner.has_ready_parity()||!p.short.queue.is_empty()
        })
    }
    // A pending pipeline row is not immediate timer work; sources provide
    // opportunities and the existing owner deadline drains the quiet tail.
    pub(crate) fn immediate_parity(&self)->bool{
        self.pipeline.is_none()&&self.owner.has_ready_parity()
    }
    // Existing 32-record M4 turn, with one authentic feedback slot.
    // Use the selected codec's ratio, not Maximum's quota for High.
    // Conservative wide eligibility: same already-live P2 Maximum profile;
    // control transitions and unfinished prior driver proofs stay on old turns.
    // The existing P2 flights may contain real Staged proof after sealing
    // a single ordinary M4 turn. They must be empty BEFORE that turn, not
    // after it: actor execution does not require a fictitious settlement.
    pub(crate) fn h3198_actor_scope(&self,before:bool)->bool{
        !self.stopped&&self.profile==CodecProfile::Maximum&&self.prior_profile.is_none()
            &&self.pipeline.as_ref().is_some_and(|p|p.depth==2&&(!before||p.staged_slots.is_empty()))
    }
    pub(crate) fn h3198_age_enabled(&self)->bool{self.pipeline.as_ref().is_some_and(|p|p.actor_age_audit)}
    pub(crate) fn h3193_wide_start(&self)->bool{
        !self.stopped&&self.profile==CodecProfile::Maximum&&self.prior_profile.is_none()
            &&self.pipeline.as_ref().is_some_and(|p|p.depth==2&&p.staged_slots.is_empty())
    }
    // A staged complete job cannot recycle a P2 flight until the real M4
    // prefix settles. If a next job is waiting or a deadline has expired,
    // publish the existing prefix now rather than delaying that boundary.
    pub(crate) fn h3193_wide_continue(&self,now:MonoNs)->bool{
        if self.stopped||self.profile!=CodecProfile::Maximum||self.prior_profile.is_some(){return false}
        let Some(p)=self.pipeline.as_ref()else{return false};
        p.depth==2&&!p.flights[..2].iter().flatten().any(|f|
            f.staged>0&&f.remaining()<=1||now.0>=f.job.expire_at.0)
            &&!(p.flights[..2].iter().all(Option::is_some)&&self.owner.has_ready_parity())
    }
    pub(crate) fn pipeline_source_cap(&self)->usize{
        self.pipeline_source_cap_for_slots(31)
    }
    pub(crate) fn pipeline_source_cap_for_slots(&self,slots:usize)->usize{
        let (n,d)=self.profile.ratio();
        let normal=slots*d/(n+d);
        // Supply one extra opportunity to already-planned repair only
        // under real backlog. The same total native slot budget applies.
        if normal<=1{return normal}
        let penalty=self.pipeline.as_ref().map_or(0,|p|p.fair_penalty(&self.owner));
        #[cfg(any(target_os="linux",target_os="android"))]
        if self.owner.row_planner_enabled(){
            if let Some(p)=self.pipeline.as_ref(){
                let now=self.owner.last_observed_clock();
                let live:usize=p.flights[..p.depth].iter().flatten()
                    .filter(|f|f.job.expire_at.0>=now.0)
                    .map(|f|f.remaining()).sum();
                let rows=self.owner.ready_queued_rows(now).saturating_add(live);
                let bonus=crate::runtime::fec2_owner::repair_slot_bonus(rows,slots.saturating_sub(normal),normal.saturating_sub(1));
                return normal.saturating_sub(penalty.max(bonus)).max(1)
            }
        }
        normal.saturating_sub(penalty).max(1)
    }
    pub(crate) fn pipeline_source_quota(&mut self)->usize{
        let Some(p)=self.pipeline.as_mut()else{return 0};
        let (n,d)=self.profile.ratio();
        p.phase+=n;
        let rows=p.phase/d;
        p.phase%=d;
        // A blocked opportunity is merely a count, never an already
        // encoded row. The existing carrier slot check still caps staging.
        rows+std::mem::take(&mut p.pair_credit)
    }
    pub fn next_deadline(&self)->Option<MonoNs>{
        if let Some(p)=self.pipeline.as_ref(){return p.next_deadline(&self.owner)}
        if self.in_flight.as_ref().is_some_and(|j|
            j.staged==0&&j.prepared.remaining_rows()>0){
            // No new kernel borrow outstanding: schedule the next <=4
            // rows immediately without waiting for another TUN packet.
            return Some(MonoNs(0))
        }
        self.owner.next_deadline()
    }
    /// One source is handed to the original owner's AEAD+driver IMMEDIATELY.
    /// A false/not-sent callback is never counted as an accepted send;
    /// FEC storage remains charged through its original M1 slab lifetime.
    pub fn offer_source<F>(&mut self,buffer:UniqueBuffer,wire:Range<usize>,
        now:MonoNs,mut on_source:F)->Result<Accepted,(FecError,UniqueBuffer)>
    where F:FnMut(SourceTicket,&[u8])->bool{
        if self.stopped{return Err((FecError::Stopped,buffer))}
        let accepted=self.owner.push_source(buffer,wire,now,|first|
            first.ticket.is_some_and(|ticket|on_source(ticket,first.frame)));
        if let Ok(a)=accepted.as_ref(){
            if a.source_enqueued {
                if let (Some(p),Some(ticket))=(self.pipeline.as_mut(),a.ticket){
                    if p.track_order(){p.note_symbol(ticket.block_id,now);}
                }
            }
        }
        accepted
    }
    // W71 real own-60Mbps small-PPS: waiting for all three continuously
    // populated open groups to be empty can leave a genuinely REQUESTED
    // downshift PENDING forever. The M4 batch is already synchronously
    // settled at this caller's boundary. Seal old open blocks under their
    // ORIGINAL profile, retain queued old parity and unique block IDs in
    // this same owner, and immediately stage the next fresh first-send with
    // the new profile. No fake APPLIED: kernel source+repair and authentic
    // reverse M2 still gate the revision.
    pub fn quiescent_change(&mut self,profile:u8,revision:u64,now:MonoNs)
        ->Result<(),StreamError>{
        if self.stopped{return Err(StreamError::Stopped)}
        if revision<=self.revision.0{return Err(StreamError::StaleRevision)}
        // A staged batch must settle M4; an already-settled pipeline flight
        // owns its original matrix and may coexist with the new revision.
        if self.in_flight.is_some()||self.pipeline.as_ref().is_some_and(|p|
            !p.staged_slots.is_empty()){
            return Err(StreamError::Busy)
        }
        if let Some((old,_))=self.prior_profile {
            if self.owner.pending_revision(old){return Err(StreamError::Busy)}
            self.prior_profile=None;
        }
        let next=Self::new(profile,revision,self.record_payload_budget)
            .ok_or(StreamError::Invalid)?;
        self.owner.change_policy(FecMode::Normal,
            match profile{
                0=>OwnerProfile::Light,1=>OwnerProfile::Mild,
                2=>OwnerProfile::Medium,3=>OwnerProfile::Balanced,
                4=>OwnerProfile::High,5=>OwnerProfile::Strong,
                6=>OwnerProfile::Maximum,_=>return Err(StreamError::Invalid),
            },ConfigRevision(revision),
            self.record_payload_budget-14,now).map_err(StreamError::Owner)?;
        if let Some(p)=self.pipeline.as_mut(){p.short.queue.clear();}
        self.prior_profile=Some((self.revision,self.profile));
        if self.profile!=next.profile{
            if let Some(p)=self.pipeline.as_mut(){p.phase=0;}
        }
        self.profile=next.profile;
        self.revision=ConfigRevision(revision);
        Ok(())
    }
    pub fn prior_parity_revision(&self)->Option<ConfigRevision>{
        self.prior_profile.map(|(revision,_)|revision)
    }
    /// Default M3 call stays a single <=4-row quantum for existing callers.
    /// A product M4 turn may explicitly coalesce up to five such quanta of
    /// the SAME parity job only AFTER staging fresh DATA and only within its
    /// remaining kernel-send budget. The caller reserves authentic M2 feedback
    /// space separately; no extra PN, row or retry is generated. Zero quanta
    /// only advances time-based owner closure/expiry, never takes a parity job.
    pub fn poll_parity<F>(&mut self,now:MonoNs,on_parity:F)
        ->Result<(usize,u8),StreamError>
    where F:FnMut(&[u8],u64,u8,ConfigRevision)->DriverProof {
        self.poll_parity_quanta(now,1,on_parity)
    }
    pub fn poll_parity_quanta<F>(&mut self,now:MonoNs,max_quanta:usize,
        mut on_parity:F)->Result<(usize,u8),StreamError>
    where F:FnMut(&[u8],u64,u8,ConfigRevision)->DriverProof {
        if self.stopped{return Err(StreamError::Stopped)}
        if max_quanta>5{return Err(StreamError::Invalid)}
        self.owner.on_due(now).map_err(StreamError::Owner)?;
        if max_quanta==0{return Ok((0,0))}
        if self.in_flight.is_none(){
            let Some(mut job)=self.owner.take_parity(now)
                .map_err(StreamError::Owner)? else{return Ok((0,0))};
            // Old CLOSED jobs are protected with their old parity matrix,
            // even while new sources already have the newer applied intent.
            let job_profile=if job.revision==self.revision{self.profile}
                else if let Some((revision,prior))=self.prior_profile {
                    if job.revision!=revision{
                        self.owner.finish_parity(job,0,false);
                        return Err(StreamError::Invalid)
                    }
                    prior
                }else{
                    self.owner.finish_parity(job,0,false);
                    return Err(StreamError::Invalid)
                };
            let job_profile=Self::job_codec_profile(&self.owner,&job,job_profile);
            let prepared=match StagedParity::from_owner_job_with_workspace(
                &mut job,job_profile,self.record_payload_budget,
                std::mem::take(&mut self.source_scratch)
            ){
                Ok(x)=>x,
                Err(e)=>{
                    self.owner.finish_parity(job,0,false);
                    return Err(StreamError::Codec(e))
                }
            };
            self.in_flight=Some(InFlight{job,prepared,copied:0,staged:0,capacity_known:true});
        }
        let cur=self.in_flight.as_mut().ok_or(StreamError::Invalid)?;
        // The original kernel batch still borrows these immutable
        // ciphertexts. Never complete or encode another parity job until
        // actual M4 definite-prefix resolution is reported.
        if cur.staged>0{return Ok((0,0))}
        if now.0>cur.job.expire_at.0{
            let job=self.in_flight.take().ok_or(StreamError::Invalid)?;
            self.source_scratch=job.prepared.into_workspace();
            self.owner.finish_parity(job.job,job.copied,false);
            return Ok((0,0))
        }
        let mut emitted=0usize;
        let mut copied_now=0u8;
        for _ in 0..max_quanta{
            // M3 still processes exactly one <=4-row quantum per call.
            // All selected batches share only this block and M4 sendmmsg.
            if cur.prepared.remaining_rows()==0{break}
            let row_start=cur.job.r as usize-cur.prepared.remaining_rows();
            let count=match cur.prepared.next_quantum_reuse(
                &self.codec,self.record_payload_budget,BackendChoice::default(),
                &mut self.parity_scratch
            ){
                Ok(Some((count,_)))=>count,
                Ok(None)=>break,
                Err(e)=>{
                    if emitted>0 {
                        // The first quantum is already sealed/staged; keep
                        // the in-flight job for genuine M4 completion. Never
                        // discard its completion state or reseal a row.
                        return Err(StreamError::Codec(e))
                    }
                    let job=self.in_flight.take().ok_or(StreamError::Invalid)?;
                    self.source_scratch=job.prepared.into_workspace();
                    self.owner.finish_parity(job.job,job.copied,false);
                    return Err(StreamError::Codec(e))
                }
            };
            for (i,wire) in self.parity_scratch[..count].iter().enumerate(){
                let row=u8::try_from(row_start+i).map_err(|_|StreamError::Invalid)?;
                match on_parity(wire,cur.job.block_id,row,cur.job.revision){
                    DriverProof::Copied=>{
                        cur.copied=cur.copied.saturating_add(1);copied_now+=1;
                    },
                    DriverProof::NotSent=>{},
                    DriverProof::Uncertain=>cur.capacity_known=false,
                    DriverProof::Staged=>cur.staged=cur.staged.saturating_add(1),
                }
            }
            emitted+=count;
        }
        if cur.prepared.remaining_rows()==0 && cur.staged==0{
            let finished=self.in_flight.take().ok_or(StreamError::Invalid)?;
            self.source_scratch=finished.prepared.into_workspace();
            self.owner.finish_parity(
                finished.job,finished.copied,finished.capacity_known
            );
        }
        Ok((emitted,copied_now))
    }
    // Source opportunity: up to 5 rows per 4 fresh source offers. On an
    // idle/short tail only the existing expiry-minus-one-ms deadline
    // releases remaining rows; no dummy traffic, sleeping or new thread.
    // Multiple calls belong to the SAME synchronous M4 batch.
    pub(crate) fn poll_pipeline_rows<F>(&mut self,now:MonoNs,limit:usize,
        deadline_only:bool,mut on_parity:F)->Result<(usize,u8),StreamError>
    where F:FnMut(&[u8],u64,u8,ConfigRevision)->DriverProof{
        if self.stopped{return Err(StreamError::Stopped)}
        self.owner.on_due(now).map_err(StreamError::Owner)?;
        let p=self.pipeline.as_mut().ok_or(StreamError::Invalid)?;
        p.retire(&mut self.owner,Some(now));
        if p.short.enabled{p.short.reap(now);}
        if p.observe_pair_order{
            let tier=match p.actual_repair_backlog(&self.owner){0=>0,1=>1,2..=3=>2,_=>3};
            // Diagnostic snapshots at actual repair polls, not wall time
            // or a count of source cap adjustments.
            p.repair_backlog_samples[tier]+=1;
        }
        let mut emitted=0;let mut copied_now=0;
        for _ in 0..limit{
            // Only existing closed jobs; the two-slot mode alternates rows
            // when both are eligible. No wait for a second ready block.
            for (i,slot) in p.flights[..p.depth].iter_mut().enumerate(){
                if slot.is_none(){
                    let Some(mut job)=self.owner.take_parity(now).map_err(StreamError::Owner)?
                        else{break};
                    let profile=if job.revision==self.revision{self.profile}
                        else if let Some((rev,profile))=self.prior_profile{
                            if job.revision!=rev{
                                self.owner.finish_parity(job,0,false);return Err(StreamError::Invalid)
                            }
                            profile
                        }else{
                            self.owner.finish_parity(job,0,false);return Err(StreamError::Invalid)
                        };
                    let profile=Self::job_codec_profile(&self.owner,&job,profile);
                    let pack_start=p.math_pack.begin(p.math_profile);
                    let packed=StagedParity::from_owner_job_with_workspace(
                        &mut job,profile,self.record_payload_budget,
                        std::mem::take(&mut p.source_workspace[i]));
                    p.math_pack.finish(pack_start);
                    let prepared=match packed{
                        Ok(x)=>x,Err(err)=>{
                            self.owner.finish_parity(job,0,false);return Err(StreamError::Codec(err))
                        }
                    };
                    if p.short.enabled&&profile==CodecProfile::Maximum&&job.revision==self.revision{
                        p.short.start_group(job.k,job.r);
                    }
                    let compact=p.idle_repair_timing==IdleRepairTiming::Compact;
                    let repair_window=(compact||p.idle_repair_timing.window(job.r))
                        .then(||RepairWindow::short_job(&mut job,compact)).flatten();
                    // Hold only original unsealed repair work. No added
                    // symbol, no extended source lifetime or frozen ciphertext.
                    let pair_due=if p.idle_repair_timing==IdleRepairTiming::PairHold{
                        job.expire_at.0=job.expire_at.0.max(job.closed_at.0.saturating_add(PAIR_LIFETIME_NS));
                        Some(job.closed_at.0.saturating_add(PAIR_GAP_NS))
                    }else{None};
                    // A longer repair lifetime does not force idle delay.
                    // Keep the original nine-ms opportunity for quiet tails.
                    let idle_turn=p.idle_repair_timing.horizon().is_some()
                        .then_some(job.closed_at.0.saturating_add(9_000_000));
                    *slot=Some(PipelineFlight{job,tail:None,prepared:Some(prepared),rows:std::mem::take(&mut p.row_workspace[i]),
                        next:0,end:0,copied:0,staged:0,known:true,repair_window,pair_due,idle_turn});
                }
            }
            let slots=||(0..p.depth).map(|i|(p.cursor+i)%p.depth);
            if let Some(enc)=&mut p.encoder{
                if enc.active.is_some_and(|(i,_,_)|p.flights[i].as_ref().is_none_or(|f|f.next==f.end||f.prepared.is_some())){
                    enc.collect(&mut p.flights)?;
                }
            }
            let eligible=|f:&PipelineFlight|(f.next<f.end||f.prepared.is_some())&&f.remaining()>0&&now.0<=f.job.expire_at.0;
            // If both flights are occupied and another block needs room,
            // use the original terminal turn instead of expanding its wait.
            let pressure=p.waiting_for_slot(&self.owner);
            let due_ready=|f:&PipelineFlight|eligible(f)&&(now.0>=f.final_turn(pressure)||
                f.repair_window.is_none()&&!deadline_only||
                f.pair_due.is_some_and(|due|now.0>=due));
            // A different ready FEC block is preferable to another symbol
            // for the most recently staged block. The original cursor orders
            // interchangeable alternatives. No source is held back here.
            let distinct=if p.idle_repair_timing.pair(){
                slots().find(|&i|p.flights[i].as_ref().is_some_and(|f|
                    due_ready(f)&&p.last_symbol.is_none_or(|(id,_)|id!=f.job.block_id)))
            }else{None};
            let due=distinct.or_else(||slots().find(|&i|p.flights[i].as_ref().is_some_and(due_ready)));
            let spread_due=||slots().find(|&i|p.flights[i].as_ref().is_some_and(|f|
                eligible(f)&&f.repair_window.as_ref().is_some_and(|w|now.0>=w.due)));
            // Finish normal due work first. With no such work, an idle
            // close can move row zero ahead of the existing final turn.
            // Full blocks, single-row jobs and natural source turns are
            // unchanged. Never emit a second early row for the same block.
            let early=||{
                if !deadline_only{return None}
                slots().find(|&i|p.flights[i].as_ref().is_some_and(|f|
                    eligible(f)&&usize::from(f.job.k)<crate::runtime::fec2_owner::SOURCE_MAX&&
                    f.job.r>=2&&p.idle_repair_timing.first(f.job.r)&&f.remaining()==usize::from(f.job.r)))
            };
            let Some(slot)=due.or_else(spread_due).or_else(early)else{
                // Optional tail consumes only vacant real M4 slots, after
                // original repairs. Each row gets a new authenticated PN.
                let Some(c)=p.short.take(now)else{break};
                let proof=on_parity(c.bytes.0.as_slice(),c.block,c.row|H3341_EXTRA_TAG,c.rev);
                if proof==DriverProof::Staged{p.staged_slots.push(2);}
                else{p.short.settle(proof)?;}
                emitted+=1;
                continue
            };
            if p.idle_repair_timing==IdleRepairTiming::PairHold {
                let f=p.flights[slot].as_mut().unwrap();
                if let Some((last,at))=p.last_symbol{
                    if last==f.job.block_id&&now.0<at.saturating_add(PAIR_GAP_NS){
                        let final_turn=f.final_turn(pressure);
                        if now.0<final_turn{
                            f.pair_due=Some(at.saturating_add(PAIR_GAP_NS).min(final_turn));
                            if !deadline_only {
                                p.pair_credit=(p.pair_credit+limit-emitted).min(16);
                            }
                            p.deferred_turns+=1;
                            break
                        }
                        p.terminal_collisions+=1;
                    }
                }
            }
            let f=p.flights[slot].as_mut().unwrap();
            if f.next==f.end{
                let math_start=p.math_quantum.begin(p.math_profile);
                let quantum=f.prepared.as_mut().ok_or(StreamError::Invalid)?.next_quantum_reuse(&self.codec,self.record_payload_budget,
                    BackendChoice::default(),&mut f.rows);
                p.math_quantum.finish(math_start);
                let (count,_)=quantum.map_err(StreamError::Codec)?.ok_or(StreamError::Invalid)?;
                p.generated_rows+=count as u64;
                f.next=0;f.end=count;
                if !deadline_only&&now.0<f.final_turn(false){
                    if let Some(enc)=&mut p.encoder{enc.launch(slot,f);}
                }
            }
            let row=(usize::from(f.job.r)-f.remaining()) as u8;
            let block=f.job.block_id;
            let wire=if f.next<MAX_BATCH_ROWS{&f.rows[f.next]}else{
                &f.tail.as_ref().ok_or(StreamError::Invalid)?.batches[f.next/4-1][f.next%4]
            };
            if p.short.enabled&&self.profile==CodecProfile::Maximum&&f.job.revision==self.revision{
                p.short.cache(wire,&f.job,row);
            }
            let callback_start=p.math_callback.begin(p.math_profile);
            let proof=on_parity(wire,block,row,f.job.revision);
            p.math_callback.finish(callback_start);
            match proof{
                DriverProof::Copied=>{f.copied+=1;copied_now+=1;}
                DriverProof::NotSent=>{},
                DriverProof::Uncertain=>f.known=false,
                DriverProof::Staged=>{f.staged+=1;p.staged_slots.push(slot);
                    if p.wide_audit||p.actor_age_audit{p.wide_staged+=1;p.wide_max_stage_age_ns=p.wide_max_stage_age_ns.max(now.0.saturating_sub(f.job.closed_at.0));}
                }
            }
            if let Some(w)=f.repair_window.as_mut(){w.due=now.0.saturating_add(w.spacing);}
            if let Some(due)=f.pair_due.as_mut(){*due=now.0.saturating_add(PAIR_GAP_NS);}
            f.next+=1;emitted+=1;p.cursor=(slot+1)%p.depth;
            if p.track_order()&&proof!=DriverProof::NotSent{p.note_symbol(block,now)}
            p.retire(&mut self.owner,None);
        }
        Ok((emitted,copied_now))
    }
    // Each actual M4 PN is resolved in staging order, including holes
    // caused by a locally retired record. Counts alone cannot attribute
    // a mixed batch to the two distinct RS jobs.
    pub(crate) fn settle_pipeline(&mut self,proofs:&[DriverProof])->Result<(),StreamError>{
        self.settle_pipeline_timed(proofs,None)
    }
    pub(crate) fn settle_pipeline_timed(&mut self,proofs:&[DriverProof],now:Option<MonoNs>)->Result<(),StreamError>{
        let p=self.pipeline.as_mut().ok_or(StreamError::Invalid)?;
        if proofs.len()!=p.staged_slots.len(){return Err(StreamError::Invalid)}
        for (slot,proof) in p.staged_slots.drain(..).zip(proofs.iter().copied()){
            if slot==2{p.short.settle(proof)?;continue}
            let f=p.flights[slot].as_mut().ok_or(StreamError::Invalid)?;
            f.staged-=1;
            if p.wide_audit||p.actor_age_audit {if let Some(now)=now{
                p.wide_settled+=1;p.wide_max_settle_age_ns=p.wide_max_settle_age_ns.max(now.0.saturating_sub(f.job.closed_at.0));
                p.wide_expired_settle+=u64::from(now.0>f.job.expire_at.0);
            }}
            match proof{
                DriverProof::Copied=>f.copied+=1,
                DriverProof::NotSent=>{},
                DriverProof::Uncertain=>f.known=false,
                DriverProof::Staged=>return Err(StreamError::Invalid),
            }
        }
        p.retire(&mut self.owner,None);
        Ok(())
    }
    // Existing M4 proof, aggregate once per native batch, only for this
    // selected experiment. Count actual copied order, not offered rows.
    pub(crate) fn observe_pipeline_copy(&mut self,kinds:&[u8]){
        if let Some(p)=self.pipeline.as_mut(){
            let mut prev=0;let mut switches=0;
            for &kind in kinds{
                match kind{2=>p.copied_sources+=1,3=>p.copied_repairs+=1,_=>continue}
                if prev!=0&&prev!=kind{switches+=1;}
                prev=kind;
            }
            if switches>0{p.mixed_turns+=1;p.kind_switches+=switches;}
        }
    }
    /// The SAME original M4 kernel batch resolves staged immutable parity
    /// records only after its synchronous sendmmsg definite prefix. Neither
    /// a Rust queue acceptance nor an uncertain syscall counts copied.
    pub fn settle_staged(&mut self,copied:u8,not_sent:u8,uncertain:u8)
        ->Result<(),StreamError>{
        if self.stopped{return Err(StreamError::Stopped)}
        let cur=self.in_flight.as_mut().ok_or(StreamError::Invalid)?;
        if u16::from(copied)+u16::from(not_sent)+u16::from(uncertain)
            !=u16::from(cur.staged){return Err(StreamError::Invalid)}
        cur.copied=cur.copied.saturating_add(copied);
        cur.capacity_known &= uncertain==0;
        cur.staged=0;
        if cur.prepared.remaining_rows()==0{
            let done=self.in_flight.take().ok_or(StreamError::Invalid)?;
            self.source_scratch=done.prepared.into_workspace();
            self.owner.finish_parity(done.job,done.copied,done.capacity_known);
        }
        Ok(())
    }
    /// Stop cancels owned parity and prevents all subsequent source/cipher
    /// outputs. Outer original Go/Rust generation stops its driver separately.
    pub fn stop(&mut self){
        if self.stopped{return}
        self.stopped=true;
        if let Some(flight)=self.in_flight.take(){
            self.source_scratch=flight.prepared.into_workspace();
            self.owner.finish_parity(flight.job,flight.copied,false);
        }
        if let Some(mut p)=self.pipeline.take(){
            if p.math_profile{p.math_pack.report("pack");p.math_quantum.report("quantum");p.math_callback.report("callback");}
            eprintln!("WBD_FEC_MAX_PIPELINE_STOP depth={} source_copied={} repair_copied={} mixed_turns={} kind_switches={}",
                p.depth,p.copied_sources,p.copied_repairs,p.mixed_turns,p.kind_switches);
            if p.track_order()||p.idle_repair_timing.fill(){
                eprintln!("WBD_FEC_PAIR_ORDER staged_close_adjacent={} same_staged_block={} deferred_turns={} terminal_collisions={} after_sources_rows={} backlog0={} backlog1={} backlog2_3={} backlog4plus={}",
                    p.close_pairs,p.same_close_pairs,p.deferred_turns,p.terminal_collisions,p.after_sources_rows,
                    p.repair_backlog_samples[0],p.repair_backlog_samples[1],p.repair_backlog_samples[2],p.repair_backlog_samples[3]);
            }
            let short=&p.short;
            eprintln!("H3341_SHORT_REPAIR_STOP planned={} cached={} copied={} expired={} not_sent={} uncertain={} pending=0 groups1={} groups2={} groups3={} groups4plus={}",
                short.planned,short.cached,short.copied,short.planned.saturating_sub(short.copied+short.not_sent+short.uncertain),
                short.not_sent,short.uncertain,short.groups[0],short.groups[1],short.groups[2],short.groups[3]);
            p.short.queue.clear();
            let report=self.owner.report();
            let trimmed=self.owner.trimmed_full_mtu_blocks();
            if trimmed!=0{
                eprintln!("WBD_FEC_FIXED6_DENSE_STOP full_mtu_blocks={} mtu_partial_blocks={}",
                    trimmed,report.classes[2].partial);
            }
            let planned:u64=report.classes.iter().map(|s|s.r_planned).sum();
            let expired_jobs:u64=report.classes.iter().map(|s|s.expired_jobs).sum();
            let pressure_jobs:u64=report.classes.iter().map(|s|s.pressure_jobs).sum();
            let stop_rows:usize=p.flights.iter().flatten().map(|f|f.remaining()).sum();
            eprintln!("WBD_H3066_FIXED_REPAIR_STOP planned={} generated={} driver_copied={} expired_pending_jobs={} expired_flight_rows={} pressure_jobs={} stop_flight_rows={} stop_queued_jobs={}",
                planned,p.generated_rows,p.copied_repairs,expired_jobs,p.expired_flight_rows,pressure_jobs,stop_rows,report.queued_jobs);
            if p.wide_audit{eprintln!("H3193_FEC_AGE staged={} stage_max_ns={} settled={} settle_max_ns={} settle_after_expiry={}",p.wide_staged,p.wide_max_stage_age_ns,p.wide_settled,p.wide_max_settle_age_ns,p.wide_expired_settle);}
            if p.actor_age_audit{eprintln!("H3198_FEC_AGE staged={} stage_max_ns={} settled={} settle_max_ns={} settle_after_expiry={}",p.wide_staged,p.wide_max_stage_age_ns,p.wide_settled,p.wide_max_settle_age_ns,p.wide_expired_settle);}
            for f in p.flights.iter_mut().filter_map(Option::take){
                if let Some(data)=f.prepared{data.into_workspace().fill(0)}
                for mut row in f.rows{row.fill(0)}
                self.owner.finish_parity(f.job,f.copied,false);
            }
            p.scrub_idle();
        }
        // H3344 audit only: exact owner histograms, not an inference from
        // aggregate row counts. Sample after all active flights settle, and
        // before Stop cancels open groups; k_hist covers closed groups only.
        #[cfg(target_os="linux")]
        for (class,s) in ["small","medium","mtu"].into_iter().zip(self.owner.report().classes.iter()){
            eprintln!("H3344_NORMAL_FEC_CLASS_STOP class={} accepted={} closed={} full={} partial={} k_hist={:?} r_planned={} r_sent={}",
                class,s.accepted,s.closed,s.full,s.partial,s.k_hist,s.r_planned,s.r_sent);
        }
        self.owner.stop();
        self.prior_profile=None;
        // Retained parity scratch may contain plaintext-derived bytes;
        // scrub once on Stop and never reuse across the stopped generation.
        for row in &mut self.parity_scratch{row.fill(0);row.clear();}
        self.source_scratch.fill(0);self.source_scratch.clear();
    }
}

#[cfg(test)]
#[path="v4_fixed_stream_idle_spread_tests.rs"]
mod h3132_idle_repair;

#[cfg(test)]
mod tests{
    use super::*;
    use crate::memory::Arena;
    use wbd_types::buffer_contract::UniqueSealable;
    use wbd_codec::fec_v2::{parse_repair,Rs16};

    fn push(owner:&mut FixedStream,arena:&mut Arena,bytes:&[u8],at:u64,
        ready:&mut Vec<(u64,u8,Vec<u8>)>){
        let mut slab=arena.allocate().unwrap();
        slab.writable()[14..14+bytes.len()].copy_from_slice(bytes);
        let r=owner.offer_source(slab,14..14+bytes.len(),MonoNs(at),
            |ticket,view|{
                ready.push((ticket.block_id,ticket.index,view.to_vec()));
                true
            }).unwrap();
        assert!(r.fec_retained&&r.source_enqueued);
    }
    #[test]
    fn h3341_short_targets(){
        assert_eq!([h3341_target(1,2),h3341_target(2,3),h3341_target(3,4),h3341_target(4,5),h3341_target(16,20)],[5,10,15,20,20]);
    }
    #[test]
    fn h3341_singleton_reuses_original_rows(){
        let mut s=FixedStream::new(6,1,1400).unwrap();
        s.enable_max_pipeline(2).unwrap();
        s.h3341_enable_short_repair(true);
        let mut arena=Arena::new(700,128,2048,128,512*1024).unwrap();
        let mut src=Vec::new();
        push(&mut s,&mut arena,&[7;100],0,&mut src);
        let mut base=std::collections::BTreeMap::new();
        s.poll_pipeline_rows(MonoNs(6_000_000),32,false,|wire,id,row,_|{
            base.insert((id,row),wire.to_vec());DriverProof::Copied
        }).unwrap();
        assert_eq!(base.len(),2);
        let mut extra=0;
        for t in [20_000_000,29_000_000,38_000_000]{
            let n=s.poll_pipeline_rows(MonoNs(t),32,true,|wire,id,row,_|{
                assert_ne!(row&H3341_EXTRA_TAG,0);
                assert_eq!(wire,base[&(id,row&!H3341_EXTRA_TAG)].as_slice());
                extra+=1;DriverProof::Staged
            }).unwrap().0;
            s.settle_pipeline(&vec![DriverProof::Copied;n]).unwrap();
        }
        assert_eq!(extra,3);
        let p=s.pipeline.as_ref().unwrap();
        assert_eq!((p.generated_rows,p.short.planned,p.short.cached,p.short.copied),(2,3,3,3));
    }
    #[test]
    fn h3154_tail_matches_all_twenty_rows(){
        let mut s=FixedStream::new(6,1,1400).unwrap();
        s.enable_max_pipeline(2).unwrap();
        s.trial_encoder(||true);
        let mut arena=Arena::new(700,128,2048,128,512*1024).unwrap();
        let mut src=Vec::new();
        for n in 0..32 {push(&mut s,&mut arena,&[n as u8;1000],n*1000,&mut src);}
        let mut seen=std::collections::BTreeSet::new();
        let codec=Rs16::new();
        let stop=std::time::Instant::now()+std::time::Duration::from_secs(2);
        while seen.len()<40&&std::time::Instant::now()<stop{
            s.poll_pipeline_rows(MonoNs(100_000),32,false,|wire,id,row,_|{
                let refs:Vec<_>=src.iter().filter(|x|x.0==id).map(|x|x.2.as_slice()).collect();
                let expected=codec.encode_owned(id,&refs,CodecProfile::Maximum,
                    row as usize,1,1400,BackendChoice::Scalar).unwrap();
                assert_eq!(wire,expected.0[0].as_slice());
                assert!(seen.insert((id,row)));
                DriverProof::Copied
            }).unwrap();
            std::thread::yield_now();
        }
        assert_eq!(seen.len(),40);
        assert!(s.pipeline.as_ref().unwrap().encoder.as_ref().unwrap().ready>0);
        s.stop();
    }
    #[test]
    fn m0_max_pipeline_one_and_two_exact_rows_and_m4_proof(){
        for depth in [1usize,2]{
            let mut stream=FixedStream::new(6,1,1400).unwrap();
            stream.enable_max_pipeline(depth).unwrap();
            let mut arena=Arena::new(700,128,2048,128,512*1024).unwrap();
            let mut src=Vec::new();
            let mut rows=Vec::new();
            for i in 0..16*depth{
                push(&mut stream,&mut arena,&[i as u8;1000],i as u64*100_000,&mut src);
                assert_eq!(src[i].1,(i/depth) as u8);
                assert_eq!(src[i].0,1+(i%depth) as u64);
            }
            for i in 0..16*depth{
                let now=(16*depth+i) as u64*100_000;
                push(&mut stream,&mut arena,&[i as u8;1000],now,&mut src);
                let quota=stream.pipeline_source_quota();
                let (n,_)=stream.poll_pipeline_rows(MonoNs(now),quota,false,|wire,id,row,_|{
                    let parsed=parse_repair(wire,1400).unwrap();
                    assert_eq!((parsed.block_id,parsed.parity_row),(id,row));
                    rows.push((id,row));DriverProof::Staged
                }).unwrap();
                stream.settle_pipeline(&vec![DriverProof::Copied;n]).unwrap();
            }
            assert_eq!(rows.len(),20*depth);
            for (i,&(id,row)) in rows.iter().enumerate(){
                assert_eq!(id,1+(i%depth) as u64);
                assert_eq!(row,(i/depth) as u8);
            }
            assert_eq!(stream.report().classes[2].r_sent,20*depth as u64);
            stream.stop();assert_eq!(stream.report().charged_bytes,0);
        }
    }
    #[test]
    fn m0_max_pipeline_high_ratio_exact_rows_and_source_cap(){
        let mut stream=FixedStream::new(4,1,1400).unwrap();
        stream.enable_max_pipeline(2).unwrap();
        assert_eq!(stream.pipeline_source_cap(),17);
        assert_eq!((0..4).map(|_|stream.pipeline_source_quota()).collect::<Vec<_>>(),vec![0,1,1,1]);
        let mut arena=Arena::new(707,128,2048,128,512*1024).unwrap();
        let mut src=Vec::new();
        for i in 0..32{
            push(&mut stream,&mut arena,&[i as u8;1000],i as u64*100_000,&mut src);
            assert_eq!((src[i].0,src[i].1),(1+(i%2) as u64,(i/2) as u8));
        }
        let mut rows=Vec::new();
        for i in 0..32{
            let now=(32+i) as u64*100_000;
            push(&mut stream,&mut arena,&[i as u8;1000],now,&mut src);
            let quota=stream.pipeline_source_quota();
            let (n,_)=stream.poll_pipeline_rows(MonoNs(now),quota,false,|wire,id,row,_|{
                let frames:Vec<&[u8]>=src.iter().filter(|x|x.0==id).map(|x|x.2.as_slice()).collect();
                let expected=Rs16::new().encode_owned(id,&frames,CodecProfile::High,row as usize,1,1400,BackendChoice::Scalar).unwrap();
                assert_eq!(wire,expected.0[0].as_slice());
                rows.push((id,row));DriverProof::Staged
            }).unwrap();
            stream.settle_pipeline(&vec![DriverProof::Copied;n]).unwrap();
        }
        assert_eq!(rows.len(),24);
        for (i,&(id,row)) in rows.iter().enumerate(){
            assert_eq!((id,row),(1+(i%2) as u64,(i/2) as u8));
        }
        assert_eq!(stream.report().classes[2].r_sent,24);
        stream.stop();assert_eq!(stream.report().charged_bytes,0);
        let mut max=FixedStream::new(6,1,1400).unwrap();
        max.enable_max_pipeline(2).unwrap();
        assert_eq!(max.pipeline_source_cap(),13);
        assert_eq!((0..4).map(|_|max.pipeline_source_quota()).collect::<Vec<_>>(),vec![1,1,1,2]);
    }
    #[test]
    fn m0_max_pipeline_all_profiles_and_live_revision_keeps_old_matrix(){
        for profile in 0..7u8{
            let mut stream=FixedStream::new(profile,1,1400).unwrap();
            stream.enable_max_pipeline(2).unwrap();
            let (n,d)=stream.profile.ratio();
            assert_eq!(stream.pipeline_source_cap(),31*d/(n+d));
            assert_eq!((0..d).map(|_|stream.pipeline_source_quota()).sum::<usize>(),n);
        }
        let mut stream=FixedStream::new(6,1,1400).unwrap();
        stream.enable_max_pipeline(2).unwrap();
        let mut arena=Arena::new(708,128,2048,128,512*1024).unwrap();
        let mut src=Vec::new();
        for i in 0..32u64{
            push(&mut stream,&mut arena,&[i as u8;1000],i*100_000,&mut src);
        }
        assert_eq!(stream.poll_pipeline_rows(MonoNs(3_200_000),1,false,
            |_,_,_,_|DriverProof::Staged).unwrap().0,1);
        assert!(matches!(stream.quiescent_change(0,2,MonoNs(3_200_001)),Err(StreamError::Busy)));
        stream.settle_pipeline(&[DriverProof::Copied]).unwrap();
        stream.quiescent_change(0,2,MonoNs(3_200_002)).unwrap();
        assert!(stream.pipeline_enabled());
        push(&mut stream,&mut arena,&[99u8;1000],3_200_003,&mut src);
        assert_eq!((src.last().unwrap().0,src.last().unwrap().1),(3,0));
        let (n,c)=stream.poll_pipeline_rows(MonoNs(3_200_004),39,false,|wire,id,row,rev|{
            assert_eq!(rev,ConfigRevision(1));
            let frames:Vec<&[u8]>=src.iter().filter(|x|x.0==id).map(|x|x.2.as_slice()).collect();
            let oracle=Rs16::new().encode_owned(id,&frames,CodecProfile::Maximum,row as usize,1,1400,BackendChoice::Scalar).unwrap();
            assert_eq!(wire,oracle.0[0].as_slice());
            DriverProof::Copied
        }).unwrap();
        assert_eq!((n,c),(39,39));
        assert_eq!(stream.report().classes[2].r_sent,40);
        stream.stop();assert_eq!(stream.report().charged_bytes,0);
    }
    #[test]
    fn h3198_actor_scope_allows_staged_proof_only_after_original_turn(){
        let mut stream=FixedStream::new(6,1,1400).unwrap();
        assert!(!stream.h3198_actor_scope(true));
        stream.enable_max_pipeline(2).unwrap();
        assert!(stream.h3198_actor_scope(true));
        let mut arena=Arena::new(719,128,2048,128,512*1024).unwrap();
        let mut src=Vec::new();
        // Fixed6 distributes full sources across two flights. Use the same
        // complete real 32-input fixture as the existing qualified two-P2 test.
        for i in 0..32u64{push(&mut stream,&mut arena,&vec![i as u8;1000],i*100_000,&mut src);}
        let now=MonoNs(3_200_000);
        let (n,c)=stream.poll_pipeline_rows(now,4,false,|_,_,_,_|DriverProof::Staged).unwrap();
        assert_eq!((n,c),(4,0));assert!(!stream.h3198_actor_scope(true));assert!(stream.h3198_actor_scope(false));
        assert_eq!(stream.report().classes[2].r_sent,0);
        assert!(matches!(stream.quiescent_change(0,2,now),Err(StreamError::Busy)));
        stream.settle_pipeline(&[DriverProof::Copied,DriverProof::NotSent,DriverProof::Copied,DriverProof::Uncertain]).unwrap();
        assert!(stream.h3198_actor_scope(true));
        stream.stop();assert_eq!(stream.report().charged_bytes,0);
    }
    #[test]
    fn h3193_two_p2_flights_keep_actual_staged_proof_until_single_settle(){
        let mut stream=FixedStream::new(6,1,1400).unwrap();
        stream.enable_max_pipeline(2).unwrap();
        let mut arena=Arena::new(718,128,2048,128,512*1024).unwrap();
        let mut src=Vec::new();
        for i in 0..32u64{push(&mut stream,&mut arena,&vec![i as u8;1000],i*100_000,&mut src);}
        assert!(stream.h3193_wide_start());
        assert_eq!(stream.pipeline_source_cap_for_slots(63),28);
        let mut rows=Vec::new();
        let now=MonoNs(3_200_000);
        let (n,c)=stream.poll_pipeline_rows(now,32,false,|_,id,row,_|{rows.push((id,row));DriverProof::Staged}).unwrap();
        assert_eq!((n,c),(32,0));assert!(stream.h3193_wide_continue(now));
        let (n,c)=stream.poll_pipeline_rows(now,8,false,|_,id,row,_|{rows.push((id,row));DriverProof::Staged}).unwrap();
        assert_eq!((n,c),(8,0));assert_eq!(rows.len(),40);
        assert!(!stream.h3193_wide_continue(now)); // both flights need real retirement
        assert_eq!(stream.report().classes[2].r_sent,0);
        assert!(matches!(stream.quiescent_change(0,2,now),Err(StreamError::Busy)));
        let mut proofs=vec![DriverProof::NotSent;40];proofs[..35].fill(DriverProof::Copied);
        stream.settle_pipeline(&proofs).unwrap();
        assert_eq!(stream.report().classes[2].r_sent,35);
        assert!(stream.h3193_wide_start());
        stream.stop();assert_eq!(stream.report().charged_bytes,0);
    }
    #[test]
    fn m0_max_pipeline_workspace_reuses_each_settled_slot_and_exact_rows(){
        for depth in [1usize,2]{
            let mut stream=FixedStream::new(6,1,1400).unwrap();
            stream.enable_max_pipeline(depth).unwrap();
            let mut arena=Arena::new(706,128,2048,128,512*1024).unwrap();
            let mut src=Vec::new();
            let mut prior=Vec::new();
            for round in 0..2{
                for i in 0..16*depth{
                    let len=if round==0{1000}else{701};
                    push(&mut stream,&mut arena,&vec![(round*51+i) as u8;len],
                        (round*5_000_000+i*100_000) as u64,&mut src);
                }
                let now=MonoNs((round*5_000_000+16*depth*100_000) as u64);
                let oracle=Rs16::new();
                let (n,_)=stream.poll_pipeline_rows(now,20*depth,false,|wire,id,row,_|{
                    let frames:Vec<&[u8]>=src.iter().filter(|x|x.0==id).map(|x|x.2.as_slice()).collect();
                    let expected=oracle.encode_owned(id,&frames,CodecProfile::Maximum,
                        row as usize,1,1400,BackendChoice::Scalar).unwrap();
                    assert_eq!(wire,expected.0[0].as_slice());
                    DriverProof::Copied
                }).unwrap();
                assert_eq!(n,20*depth);
                let p=stream.pipeline.as_ref().unwrap();
                assert!(p.flights[..depth].iter().all(Option::is_none));
                let actual:Vec<_>=(0..depth).map(|i|(
                    p.source_workspace[i].as_ptr(),
                    p.row_workspace[i].each_ref().map(|v|v.as_ptr())
                )).collect();
                assert!(p.source_workspace[..depth].iter().all(|v|!v.is_empty()));
                if round==0{prior=actual;}else{assert_eq!(actual,prior);}
                arena.drain_returns();
            }
            assert_eq!(stream.report().classes[2].r_sent,40*depth as u64);
            stream.stop();assert_eq!(stream.report().charged_bytes,0);
        }
    }
    #[test]
    fn h3066_sparse_closed_group_can_send_early_without_touching_open_group(){
        let mut stream=FixedStream::new(6,1,1400).unwrap();
        stream.enable_max_pipeline(1).unwrap();
        let mut arena=Arena::new(706,8,2048,8,64*1024).unwrap();
        let mut src=Vec::new();
        push(&mut stream,&mut arena,&[7u8;80],0,&mut src);
        assert_eq!(stream.poll_pipeline_rows(MonoNs(5_999_999),4,false,|_,_,_,_|panic!("open group")).unwrap(),(0,0));
        assert_eq!(stream.poll_pipeline_rows(MonoNs(6_000_000),4,true,|_,_,_,_|panic!("deadline-only")).unwrap(),(0,0));
        let mut rows=Vec::new();
        assert_eq!(stream.poll_pipeline_rows(MonoNs(6_000_000),4,false,|_,id,row,_|{
            rows.push((id,row));DriverProof::Staged
        }).unwrap(),(2,0));
        assert_eq!(rows,vec![(1,0),(1,1)]);
        stream.settle_pipeline(&[DriverProof::Copied,DriverProof::NotSent]).unwrap();
        assert_eq!(stream.report().classes[0].r_sent,1);
        assert_eq!(stream.pipeline.as_ref().unwrap().generated_rows,2);
        stream.stop();assert_eq!(stream.report().charged_bytes,0);
    }
    #[test]
    fn m0_max_pipeline_sparse_tail_uses_existing_deadline(){
        let mut stream=FixedStream::new(6,1,1400).unwrap();
        stream.enable_max_pipeline(1).unwrap();
        let mut arena=Arena::new(705,8,2048,8,64*1024).unwrap();
        let mut src=Vec::new();push(&mut stream,&mut arena,&[7u8;80],0,&mut src);
        assert_eq!(stream.next_deadline(),Some(MonoNs(6_000_000)));
        assert_eq!(stream.poll_pipeline_rows(MonoNs(6_000_000),20,true,|_,_,_,_|panic!("not due")).unwrap(),(0,0));
        assert_eq!(stream.next_deadline(),Some(MonoNs(15_000_000)));
        let mut seen=Vec::new();
        assert_eq!(stream.poll_pipeline_rows(MonoNs(15_000_000),20,true,|_,id,row,_|{
            seen.push((id,row));DriverProof::Staged
        }).unwrap(),(2,0));
        assert_eq!(seen,vec![(1,0),(1,1)]);
        stream.settle_pipeline(&[DriverProof::Copied,DriverProof::NotSent]).unwrap();
        assert_eq!(stream.report().classes[0].r_sent,1);
        stream.stop();assert_eq!(stream.report().charged_bytes,0);
    }
    #[test]
    fn m0_fixed_stream_multiple_live_blocks_first_send_no_hol_codec_recover_stop(){
        let mut arena=Arena::new(604,24,2048,24,1_000_000).unwrap();
        let mut stream=FixedStream::new(1,9,1400).unwrap();
        let mut sources=Vec::new();
        let mut repairs:Vec<(u64,Vec<u8>)>=Vec::new();
        let a=(0..127).map(|i|i as u8).collect::<Vec<_>>();
        let b=(0..127).map(|i|(i*7%251) as u8).collect::<Vec<_>>();
        for block in 0..3 {
            let start=block*7_000_000;
            push(&mut stream,&mut arena,&a,start,&mut sources);
            push(&mut stream,&mut arena,&b,start+1,&mut sources);
            let (rows,copied)=stream.poll_parity(MonoNs(start+6_100_000),
                |row,id,index,revision|{
                    assert_eq!(revision,ConfigRevision(9));
                    assert_eq!(index,0);
                    repairs.push((id,row.to_vec()));
                    DriverProof::Copied
                }).unwrap();
            assert_eq!((rows,copied),(1,1));
            assert_eq!(stream.report().outstanding_jobs,0);
        }
        assert_eq!(sources.len(),6);
        assert_eq!(repairs.len(),3);
        for (i,(id,wire)) in repairs.iter().enumerate(){
            assert_eq!(*id,(i+1) as u64);
            assert_eq!(&sources[i*2].0,id);
            assert_eq!(sources[i*2].1,0);
            assert_eq!(sources[i*2+1].1,1);
            let reparsed=parse_repair(wire,1400).unwrap();
            let (restored,_)=Rs16::new().recover_missing(
                *id,&[Some(a.as_slice()),None],&[reparsed],1400,
                BackendChoice::Scalar
            ).unwrap();
            assert_eq!(restored[0].0,1);
            assert_eq!(restored[0].1,b);
        }
        assert_eq!(stream.report().classes[0].r_sent,3);
        assert!(matches!(stream.quiescent_change(1,9,MonoNs(22_000_000)),
            Err(StreamError::StaleRevision)));
        stream.quiescent_change(4,10,MonoNs(22_000_001)).unwrap();
        stream.stop();stream.stop();
        assert!(matches!(stream.poll_parity(MonoNs(22_100_000),|_,_,_,_|DriverProof::Copied),
            Err(StreamError::Stopped)));
        arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }
    #[test]
    fn m0_fixed_stream_staged_parity_requires_genuine_m4_prefix_ack(){
        let mut arena=Arena::new(606,24,2048,24,1_000_000).unwrap();
        let mut stream=FixedStream::new(1,11,1400).unwrap();
        let mut sends=Vec::new();
        push(&mut stream,&mut arena,&[1u8;96],1,&mut sends);
        push(&mut stream,&mut arena,&[2u8;96],2,&mut sends);
        let (emitted,copied)=stream.poll_parity(MonoNs(6_100_001),
            |_,_,_,_|DriverProof::Staged).unwrap();
        assert_eq!((emitted,copied),(1,0));
        assert_eq!(stream.report().classes[0].r_sent,0);
        assert_eq!(stream.poll_parity(MonoNs(6_100_002),
            |_,_,_,_|panic!("cannot repeat staged job")).unwrap(),(0,0));
        assert!(matches!(stream.settle_staged(0,0,0),
            Err(StreamError::Invalid)));
        stream.settle_staged(1,0,0).unwrap();
        assert_eq!(stream.report().classes[0].r_sent,1);
        stream.stop();arena.stop();arena.drain_returns();
    }
    #[test]
    fn plan027_original_m1_expired_parity_batch_settles_not_sent_without_retry(){
        // The Linux ready queue may expire while M3's <=4-row parity
        // quanta are encoded. Its original M4 owner then sees an EMPTY
        // batch: all staged PNs must be conclusively retired as NotSent,
        // never retried or left behind to block each subsequent TX turn.
        let mut arena=Arena::new(609,48,2048,48,1_000_000).unwrap();
        let mut stream=FixedStream::new(5,1,1400).unwrap(); // Strong k8 r8
        let mut source=Vec::new();
        for i in 0..8{
            push(&mut stream,&mut arena,&[i as u8;120],i,&mut source);
        }
        let mut staged=0u8;
        assert_eq!(stream.poll_parity_quanta(MonoNs(6_100_000),2,
            |_,_,row,_| {
                if row==7 {DriverProof::NotSent}else{
                    staged+=1;DriverProof::Staged
                }
            }).unwrap(),(8,0));
        assert_eq!(staged,7);
        assert_eq!(stream.report().classes[0].r_sent,0);
        // M1 expired ALL seven staged records, never reached kernel M4.
        stream.settle_staged(0,staged,0).unwrap();
        assert_eq!(stream.report().classes[0].r_sent,0);
        assert_eq!(stream.report().outstanding_jobs,0);
        assert!(stream.next_deadline().is_none());
        assert_eq!(stream.poll_parity_quanta(MonoNs(6_100_001),2,
            |_,_,_,_|panic!("expired parity must not be resealed")).unwrap(),(0,0));
        push(&mut stream,&mut arena,&[99u8;120],6_100_002,&mut source);
        assert_eq!(source.last().unwrap().0,2);
        stream.stop();arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }
    #[test]
    fn m0_fixed_stream_two_quanta_one_m4_settlement_no_reseal_no_data_hol(){
        let mut arena=Arena::new(607,48,2048,48,1_000_000).unwrap();
        let mut stream=FixedStream::new(6,21,1400).unwrap(); // Maximum k8 r10
        let mut fresh=Vec::new();
        for i in 0..8 {
            push(&mut stream,&mut arena,&[i as u8;125],i,&mut fresh);
        }
        assert_eq!(fresh.len(),8);
        let mut staged=Vec::new();
        assert!(matches!(stream.poll_parity_quanta(
            MonoNs(6_100_000),6,|_,_,_,_|DriverProof::Staged
        ),Err(StreamError::Invalid)));
        let (n,c)=stream.poll_parity_quanta(MonoNs(6_100_000),2,
            |wire,id,row,rev|{
                assert_eq!(rev,ConfigRevision(21));
                assert_eq!(id,1);
                assert_eq!(parse_repair(wire,1400).unwrap().parity_row,row);
                staged.push(row);
                DriverProof::Staged
            }).unwrap();
        assert_eq!((n,c),(8,0));
        assert_eq!(staged,(0..8).collect::<Vec<u8>>());
        assert_eq!(stream.report().classes[0].r_sent,0);
        assert_eq!(stream.poll_parity_quanta(MonoNs(6_100_001),2,
            |_,_,_,_|panic!("cannot generate rows while M4 unsettled")
        ).unwrap(),(0,0));
        // A fresh source from the next block is admitted without waiting
        // for parity kernel copy or an artificial FEC ACK.
        push(&mut stream,&mut arena,&[99u8;125],6_100_002,&mut fresh);
        assert_eq!(fresh.last().unwrap().0,2);
        assert!(matches!(stream.settle_staged(7,0,0),Err(StreamError::Invalid)));
        stream.settle_staged(8,0,0).unwrap();
        assert_eq!(stream.report().classes[0].r_sent,0); // remaining 2 rows
        let (n,c)=stream.poll_parity_quanta(MonoNs(6_100_003),2,
            |_,_,row,_|{
                assert!(row>=8 && row<10);
                DriverProof::Copied
            }).unwrap();
        assert_eq!((n,c),(2,2));
        assert_eq!(stream.report().classes[0].r_sent,10);
        assert_eq!(stream.report().outstanding_jobs,0);
        stream.stop();arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }

    #[test]
    fn m0_fixed_stream_full_maximum_five_quanta_one_genuine_m4_prefix(){
        let mut arena=Arena::new(608,80,2048,80,1_000_000).unwrap();
        let mut stream=FixedStream::new(6,33,1400).unwrap();
        let mut fresh=Vec::new();
        for i in 0..16 {
            push(&mut stream,&mut arena,&[i as u8;135],i,&mut fresh);
        }
        assert_eq!(fresh.len(),16);
        let original=(0..16).map(|i|vec![i as u8;135]).collect::<Vec<_>>();
        let refs=original.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let mut oracle=Vec::new();
        for first in (0..20).step_by(4){
            let (mut batch,_)=Rs16::new().encode_owned(
                1,&refs,CodecProfile::Maximum,first,4,1400,
                BackendChoice::Scalar
            ).unwrap();
            oracle.append(&mut batch);
        }
        assert_eq!(oracle.len(),20);
        // At an exhausted M4 kernel budget, time/expiry advances but no PN
        // can be allocated to unsendable parity.
        assert_eq!(stream.poll_parity_quanta(MonoNs(6_100_000),0,
            |_,_,_,_|panic!("zero slots cannot seal PN")).unwrap(),(0,0));
        let mut rows=Vec::new();
        assert_eq!(stream.poll_parity_quanta(MonoNs(6_100_001),5,
            |wire,id,row,rev|{
                assert_eq!(id,1);
                assert_eq!(rev,ConfigRevision(33));
                assert_eq!(parse_repair(wire,1400).unwrap().parity_row,row);
                assert_eq!(wire,oracle[usize::from(row)].as_slice());
                rows.push(row);
                DriverProof::Staged
            }).unwrap(),(20,0));
        assert_eq!(rows,(0u8..20u8).collect::<Vec<_>>());
        assert_eq!(stream.report().classes[0].r_sent,0);
        assert_eq!(stream.poll_parity_quanta(MonoNs(6_100_002),5,
            |_,_,_,_|panic!("must wait for M4 definite prefix")).unwrap(),(0,0));
        push(&mut stream,&mut arena,&[1u8;135],6_100_003,&mut fresh);
        assert_eq!(fresh.last().unwrap().0,2); // new M1 DATA unaffected
        assert!(matches!(stream.settle_staged(19,0,0),Err(StreamError::Invalid)));
        stream.settle_staged(20,0,0).unwrap();
        assert_eq!(stream.report().classes[0].r_sent,20);
        assert_eq!(stream.report().outstanding_jobs,0);
        assert_eq!(stream.source_scratch.len(),16*(135+2));
        let ptr=stream.source_scratch.as_ptr();
        // Second DIFFERENT full block MUST reuse the same continuous
        // source symbol allocation with exact per-block zero-tail bytes.
        let mut second=Vec::new();
        for i in 0..16{push(&mut stream,&mut arena,&[i as u8;77],7_000_000+i as u64,&mut second);}
        assert_eq!(stream.poll_parity_quanta(MonoNs(13_100_000),5,
            |wire,id,row,_|{
                assert_eq!(id,2);
                assert_eq!(parse_repair(wire,1400).unwrap().parity_row,row);
                DriverProof::Staged
            }).unwrap(),(20,0));
        stream.settle_staged(20,0,0).unwrap();
        assert_eq!(stream.source_scratch.as_ptr(),ptr);
        // Block 2 begins with the preserved 135B first-send DATA; the
        // other 15 symbols are only 77B, so its maximum remains 137B.
        assert_eq!(stream.source_scratch.len(),16*(135+2));
        stream.stop();arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }

    #[test]
    fn m0_auto_w71_continuous_small_sources_quiescent_reprofile_keeps_old_parity(){
        let mut arena=Arena::new(606,64,2048,64,1_000_000).unwrap();
        let mut stream=FixedStream::new(5,1,1400).unwrap();
        let mut ready=Vec::new();
        for i in 0..6 {
            push(&mut stream,&mut arena,&[i as u8;64],i,&mut ready);
        }
        // Original M4 has settled every first-source borrow. These open
        // groups have not emptied naturally; the new request must NOT stall.
        stream.quiescent_change(0,2,MonoNs(7)).unwrap();
        assert_eq!(stream.prior_parity_revision(),Some(ConfigRevision(1)));
        push(&mut stream,&mut arena,&[99u8;64],8,&mut ready);
        assert_eq!(ready.last().unwrap().0,2); // block IDs never reset
        let mut actual=Vec::new();
        let (n,c)=stream.poll_parity_quanta(MonoNs(10),5,|wire,id,row,rev|{
            let r=parse_repair(wire,1400).unwrap();
            actual.push((id,row,rev,r.actual_k));
            DriverProof::Copied
        }).unwrap();
        assert_eq!((n,c),(6,6)); // old Strong k6 -> SIX old rows, not new Light1
        assert_eq!(actual.len(),6);
        assert!(actual.iter().all(|(id,_,rev,k)|
            *id==1 && *rev==ConfigRevision(1) && *k==6));
        let st=stream.report().classes[0];
        assert_eq!(st.accepted,7);
        assert_eq!(st.r_sent,6);
        // Once old M4 proof has drained, the next revision is again legal;
        // no stale matrices or old block identity can cross into rev3.
        stream.quiescent_change(1,3,MonoNs(11)).unwrap();
        stream.stop();arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }
    #[test]
    fn m0_auto_prior_three_classes_sealed_same_owner_no_cross_revision_parity(){
        // The W75 native seamless transition must preserve ALL three source
        // classes and reject an overlapping second revision until original
        // old-parity M4 proof has settled. No extra sender, synthetic ACK
        // or block-id reset is permitted.
        let mut arena=Arena::new(607,96,2048,96,1_000_000).unwrap();
        let mut stream=FixedStream::new(5,10,1400).unwrap();
        let mut sources=Vec::new();
        for (i,n) in [65usize,300,1100].into_iter().enumerate(){
            push(&mut stream,&mut arena,&vec![i as u8;n],i as u64,&mut sources);
        }
        assert_eq!(sources.iter().map(|v|v.0).collect::<Vec<_>>(),vec![1,2,3]);
        // Genuine M4 kernel batches for old sources have settled, but
        // nonempty open groups remain at the control revision boundary.
        stream.quiescent_change(2,11,MonoNs(4)).unwrap();
        assert_eq!(stream.prior_parity_revision(),Some(ConfigRevision(10)));
        assert!(matches!(stream.quiescent_change(1,12,MonoNs(5)),
            Err(StreamError::Busy)));
        push(&mut stream,&mut arena,&[99u8;65],6,&mut sources);
        assert_eq!(sources.last().unwrap().0,4);
        // Each old class keeps STRONG original matrix and actual-k, even
        // though new systematic source id4 already uses rev11 Medium.
        let mut old=Vec::new();
        for now in 7..10u64{
            let (rows,copied)=stream.poll_parity(MonoNs(now),
                |wire,id,row,revision|{
                    let parsed=parse_repair(wire,1400).unwrap();
                    old.push((id,row,revision,parsed.actual_k));
                    DriverProof::Copied
                }).unwrap();
            assert_eq!((rows,copied),(1,1));
        }
        assert_eq!(old.len(),3);
        assert_eq!(old.iter().map(|v|v.0).collect::<Vec<_>>(),vec![1,2,3]);
        assert!(old.iter().all(|(_,row,rev,k)|
            *row==0&&*rev==ConfigRevision(10)&&*k==1));
        // Once old same-owner parity drained, another revision may seal
        // the newly open class; no prior job can cross the revision fence.
        stream.quiescent_change(1,12,MonoNs(10)).unwrap();
        let mut new_parity=Vec::new();
        assert_eq!(stream.poll_parity(MonoNs(11),|wire,id,row,rev|{
            let parsed=parse_repair(wire,1400).unwrap();
            new_parity.push((id,row,rev,parsed.actual_k));
            DriverProof::Copied
        }).unwrap(),(1,1));
        assert_eq!(new_parity,vec![(4,0,ConfigRevision(11),1)]);
        push(&mut stream,&mut arena,&[77u8;65],12,&mut sources);
        assert_eq!(sources.last().unwrap().0,5);
        stream.stop();stream.stop();
        arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }
    #[test]
    fn m0_fixed_stream_eight_repair_rows_bounded_quantum_and_pressure_no_hol(){
        let mut arena=Arena::new(605,32,2048,32,1_000_000).unwrap();
        let mut stream=FixedStream::new(5,1,1400).unwrap(); // Strong k8 r8
        let mut ready=Vec::new();
        for i in 0..8{
            push(&mut stream,&mut arena,&[i as u8;120],i,&mut ready);
        }
        assert_eq!(ready.len(),8);
        let mut rows=Vec::new();
        let (n,c)=stream.poll_parity(MonoNs(6_100_000),|_,id,row,revision|{
            assert_eq!(id,1);assert_eq!(revision,ConfigRevision(1));
            rows.push(row);
            if row==1{DriverProof::Uncertain}else{DriverProof::Copied}
        }).unwrap();
        assert_eq!((n,c),(4,3));
        // Old parity job cannot block fresh M1 source callback.
        push(&mut stream,&mut arena,&[55u8;100],6_100_010,&mut ready);
        assert_eq!(ready.last().unwrap().0,2);
        assert!(matches!(stream.quiescent_change(4,2,MonoNs(6_100_011)),
            Err(StreamError::Busy)));
        let (n,c)=stream.poll_parity(MonoNs(6_100_020),|_,id,row,_|{
            assert_eq!(id,1);
            rows.push(row);
            DriverProof::Copied
        }).unwrap();
        assert_eq!((n,c),(4,4));
        assert_eq!(rows,(0u8..8u8).collect::<Vec<_>>());
        assert_eq!(stream.report().classes[0].r_sent,7);
        stream.stop();
        assert_eq!(stream.report().charged_bytes,0);
        arena.stop();arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
    }
}
