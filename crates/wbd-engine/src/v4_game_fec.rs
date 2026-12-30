//! Authenticated Game2/4 fixed-FEC inner-symbol composition.
//! Original Game per-lane AEAD/PN and logical de-dup happen BEFORE M3 recovery.
//! Game+FEC is explicitly configured on both endpoints; no silent downgrade.
#![forbid(unsafe_code)]
use crate::memory::Arena;
use crate::runtime::fec2_owner::{
    Fec2Owner,FecMode,Profile as OwnerProfile,Limits,ParityJob,OwnerReport
};
use crate::fec2_staged::StagedParity;
use crate::v4_fec2_live_rx::{Fec2LiveRx,VerifiedReceiveEpoch,ReceiveError};
use crate::v4_game_lane::Error as GameError;
use wbd_codec::fec_v2::{self,Profile as CodecProfile,Rs16,BackendChoice,BackendUsed,MAX_BATCH_ROWS};

// A/B-only, read once when a genuine authenticated Game FEC owner is installed.
// Production stays PreferNative: native only if ISA-L was really linked.
fn selected_game_fec_backend()->BackendChoice{
    if std::env::var("WBD_GAME_FEC_BACKEND").ok().as_deref()==Some("scalar"){
        BackendChoice::Scalar
    }else{BackendChoice::PreferNative}
}
use wbd_types::{ConfigRevision,MonoNs,LogicalPacketId};
use wbd_types::buffer_contract::UniqueSealable;

#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct GameFecCounters{
    pub source_offered:u64,pub parity_offered:u64,
    #[cfg(any(target_os="windows",target_os="linux",target_os="android",test))]
    pub parity_generated:u64,
    pub parity_kernel_copied:u64,pub recovered_candidate:u64,
    pub source_first_candidate:u64,pub expired:u64,pub failed:u64,
    // RX FEC decoder error classes are AFTER original lane AEAD/PN and
    // MUST NOT be conflated with a cryptographic tag failure.
    pub rx_invalid:u64,pub rx_conflict:u64,pub rx_capacity:u64,
    pub rx_codec:u64,pub rx_state:u64,pub rx_frame:u64,
    pub tx_native_quanta:u64,pub tx_scalar_quanta:u64,
    pub rx_native_decodes:u64,pub rx_scalar_decodes:u64,
    pub rx_late_complete_repair_skips:u64,
    pub pressure_turns:u64,pub pressure_reserved_sources:u64,
    // Cold Stop diagnosis; increment only on an actual offer failure.
    pub source_arena_refused:u64,pub source_owner_refused:u64,pub source_submit_refused:u64,
}
#[cfg(any(target_os="windows",test))]
#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct GameRepairRows{pub queued:usize,pub active:usize,pub uncredited:usize,pub provisional:usize,pub full:usize}
// Shared Game math owner facts, sampled by the existing Windows TX turn.
#[cfg(target_os="windows")]
#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct GameRepairWork{
    pub ready:usize,pub live:usize,pub uncredited:usize,pub provisional:usize,pub full:usize,
    pub open_mtu_tail:Option<usize>,pub terminal:Option<(u64,u64)>,
}
struct Flight{
    job:ParityJob,prepared:StagedParity,copied:u8,
    rows:Vec<(LogicalPacketId,bool)>,
}
// Android uses the same actual row ledger, while allowing an already-open
// MTU group to close whenever the physical sender just proved no shortage.
// No ready work means the normal source turn stays completely work-conserving.
#[cfg(any(target_os="android",test))]
fn android_row_source_cap(baseline:usize,ready:usize,adapt:usize,raw_short:bool,tail:Option<usize>)->(usize,usize){
    if baseline<=1||ready==0{return (baseline,0)}
    let debt=crate::runtime::fec2_owner::repair_slot_bonus(ready,if raw_short{0}else{16},baseline-1);
    if adapt==baseline&&debt==0{return (baseline,0)}
    let allowed=baseline.saturating_sub(debt).max(1);
    if let Some(tail)=tail.filter(|&t|t<=baseline){
        let adapt_tail=if !raw_short{adapt.max(tail)}else if adapt>2&&tail==adapt.saturating_add(1){tail}else{adapt};
        (allowed.max(tail).min(adapt_tail),debt)
    }else{(allowed.min(adapt),debt)}
}
#[test]
fn h3329_android_row_coord_work_conserving_and_physical_short(){
    assert_eq!(android_row_source_cap(8,0,1,true,None),(8,0));
    assert_eq!(android_row_source_cap(8,16,8,false,None),(8,0));
    assert_eq!(android_row_source_cap(8,20,8,false,None),(4,4));
    assert_eq!(android_row_source_cap(8,4,8,true,None),(4,4));
    assert_eq!(android_row_source_cap(8,20,2,false,Some(7)),(7,4));
    assert_eq!(android_row_source_cap(8,20,2,true,Some(7)),(2,4));
}
#[cfg(any(target_os="linux",target_os="android",target_os="windows"))]
pub(crate) struct GameRepairAdapt{
    cap:usize,min_cap:usize,max_cap:usize,
    checked_at:u64,sampled_at:u64,last:(u64,u64),healthy:u8,
    samples:u64,cuts:u64,probes:u64,idle_probes:u64,
}
#[cfg(any(target_os="linux",target_os="android",target_os="windows"))]
impl GameRepairAdapt{
    pub(crate) fn new()->Self{
        Self{cap:usize::MAX,min_cap:usize::MAX,max_cap:0,checked_at:0,sampled_at:0,
            last:(0,0),healthy:0,samples:0,cuts:0,probes:0,idle_probes:0}
    }
    pub(crate) fn due(&self,now:MonoNs)->bool{now.0.saturating_sub(self.checked_at)>=100_000_000}
    pub(crate) fn cap(&mut self,baseline:usize)->usize{
        self.cap=self.cap.min(baseline);
        self.min_cap=self.min_cap.min(self.cap);
        self.max_cap=self.max_cap.max(self.cap);
        self.cap
    }
    pub(crate) fn observe(&mut self,now:MonoNs,terminal:(u64,u64),baseline:usize){
        self.checked_at=now.0;
        self.cap(baseline);
        let total=terminal.0.saturating_sub(self.last.0);
        let missing=terminal.1.saturating_sub(self.last.1);
        // Low grades / idle owners may not have 64 rows every 100ms.
        // Keep accumulating without revisiting the ledger each turn.
        let old=now.0.saturating_sub(self.sampled_at)>=500_000_000;
        if total<64&&!old{return}
        self.last=terminal;self.sampled_at=now.0;
        if total==0{
            self.healthy=0;
            if self.cap<baseline{self.cap+=1;self.probes+=1;self.idle_probes+=1;}
        }else{
            self.samples+=1;
            if missing.saturating_mul(100)>total.saturating_mul(2){
                let next=(self.cap*3/4).max(1);
                if next<self.cap{self.cuts+=1;self.cap=next;}
                self.healthy=0;
            }else if missing.saturating_mul(100)<=total{
                self.healthy=self.healthy.saturating_add(1);
                if self.healthy>=3{
                    if self.cap<baseline{self.cap+=1;self.probes+=1;}
                    self.healthy=0;
                }
            }else{self.healthy=0;}
        }
        self.cap(baseline);
    }
    #[cfg(target_os="windows")]
    pub(crate) fn work_stats(&self)->[u64;7]{
        [if self.min_cap==usize::MAX{0}else{self.min_cap as u64},self.max_cap as u64,
         if self.cap==usize::MAX{0}else{self.cap as u64},self.samples,self.cuts,self.probes,self.idle_probes]
    }

}
// H3342: bounded OPTIONAL physical repetitions of existing valid RS rows.
// Fresh Game logical IDs get the unchanged per-lane copy scheduling.
// Original owner/flight accounting never sees these additional sends.
use crate::v4_short_fec_tail::{ShortPolicy,ShortTail,ShortCopy};
#[derive(Default)]
struct ShortRepair{
    enabled:bool,grade:u8,policy:ShortPolicy,queue:ShortTail<()>,
    // Positive M4 lane mask; retain through the original Game4 future
    // 140ms copies, independent of the base FEC math/flight deadline.
    live:std::collections::BTreeMap<u64,(u8,u64)>,
    planned:u64,cached:u64,offered:u64,copied:u64,physical:[u64;4],groups:[u64;4],
}
impl ShortRepair{
    fn start_group(&mut self,k:u8,r:u8){
        let extra=self.policy.target(self.grade,k,r)-r;
        if extra==0{return}
        self.planned+=u64::from(extra);self.groups[usize::from(k.min(4)-1)]+=1;
    }
    fn cache(&mut self,wire:&[u8],job:&ParityJob,row:u8){
        self.cached+=self.queue.cache(self.policy,self.grade,wire,job,row,());
    }
    fn reap(&mut self,now:MonoNs){
        self.queue.reap(now);
        self.live.retain(|_,(_,expiry)|*expiry>=now.0);
    }
    fn deadline(&self)->Option<u64>{self.queue.deadline()}
    fn take(&mut self,now:MonoNs)->Option<ShortCopy<()>>{self.queue.take(now)}
    fn offer(&mut self,id:LogicalPacketId,now:MonoNs){
        self.live.insert(id.0,(0,now.0.saturating_add(250_000_000)));
        self.offered+=1;
    }
    fn copied(&mut self,id:LogicalPacketId,lane:usize,lanes:usize){
        if lane>=lanes{return}
        let Some((mask,_))=self.live.get_mut(&id.0)else{return};
        let bit=1u8<<lane;
        if *mask&bit!=0{return}
        if *mask==0{self.copied+=1;}
        *mask|=bit;self.physical[lane]+=1;
        if *mask==(1u8<<lanes)-1{self.live.remove(&id.0);}
    }
}
pub(crate) struct GameFecTx{
    short:ShortRepair,
    owner:Fec2Owner,
    rs:Rs16,profile:CodecProfile,math_scratch:[Vec<u8>;2],
    repair_scratch:[Vec<u8>;MAX_BATCH_ROWS],
    source_arena:Arena,flights:[Option<Flight>;2],depth:usize,cursor:usize,peak_flights:usize,
    budget:usize,lanes:usize,backend:BackendChoice,counters:GameFecCounters,
    #[cfg(any(target_os="linux",target_os="android"))]
    source_debt:bool,
    #[cfg(any(target_os="linux",target_os="android"))]
    repair_adapt:Option<GameRepairAdapt>,
    #[cfg(target_os="android")]
    android_raw_short_until:Option<MonoNs>,
    #[cfg(target_os="android")]
    android_raw_short_reports:u64,
    #[cfg(target_os="android")]
    android_raw_short_records:u64,
    #[cfg(target_os="android")]
    android_raw_reserved_turns:u64,
    #[cfg(any(target_os="windows",test))]
    feedback_source_bytes:Option<u64>,
}
impl GameFecTx{
    pub(crate) fn is_maximum_depth_two(&self)->bool{
        matches!(self.profile,CodecProfile::Maximum)&&self.depth==2
    }
    pub(crate) fn actual_parity_copied(&self)->u64{self.counters.parity_kernel_copied}
    pub(crate) fn new(profile:u8,scope:VerifiedReceiveEpoch,
        game_inner_mtu:usize,lanes:usize,depth:usize)->Option<Self>{
        if !matches!(lanes,2|4)||game_inner_mtu<=32 {return None}
        let (owner_profile,codec_profile)=match profile{
            0=>(OwnerProfile::Light,CodecProfile::Light),
            1=>(OwnerProfile::Mild,CodecProfile::Mild),
            2=>(OwnerProfile::Medium,CodecProfile::Medium),
            3=>(OwnerProfile::Balanced,CodecProfile::Balanced),
            4=>(OwnerProfile::High,CodecProfile::High),
            5=>(OwnerProfile::Strong,CodecProfile::Strong),
            6=>(OwnerProfile::Maximum,CodecProfile::Maximum),
            _=>return None,
        };
        // Game logical payload budget after a one-byte typed FEC symbol.
        // FEC M3 reserves its full 14 bytes for either source or parity.
        let budget=game_inner_mtu-1;
        #[cfg(target_os="android")]
        let android_enabled=crate::runtime::fec2_owner::android_row_coord_selected(FecMode::Game,Some(lanes),
            crate::runtime::fec2_owner::android_row_coord_explicit());
        #[cfg(target_os="android")]
        let android_selection=Some(android_enabled);
        #[cfg(not(target_os="android"))]
        let android_selection=None;
        let mut owner=Fec2Owner::new_with_row_planner(FecMode::Game,owner_profile,
            ConfigRevision(1),Limits{
                pending_bytes:2*1024*1024,pending_jobs:64,
                max_frame:budget.checked_sub(14)?
            },android_selection)?;
        let source_arena=Arena::new(
            scope.generation^0x4700_0000,128,2048,128,512*1024).ok()?;
        owner.set_interleave_depth(depth);
        eprintln!("WBD_GAME_FEC_PIPELINE_START depth={} lanes={} pressure=graded",depth,lanes);
        let enabled=crate::v4_short_fec_tail::short_repair_selected(
            cfg!(any(target_os="linux",target_os="android",target_os="windows")),true,profile,depth,
            std::env::var_os("WBD_H3342_GAME_SHORT_REPAIR").as_deref());
        eprintln!("H3342_GAME_SHORT_REPAIR_START enabled={} lanes={} profile={}",u8::from(enabled),lanes,profile);
        Some(Self{short:ShortRepair{enabled,grade:profile,policy:if lanes==4{ShortPolicy::Game4}else{ShortPolicy::Game2},..ShortRepair::default()},owner,rs:Rs16::new(),profile:codec_profile,
            math_scratch:std::array::from_fn(|_|Vec::new()),
            repair_scratch:std::array::from_fn(|_|Vec::new()),
            source_arena,flights:std::array::from_fn(|_|None),depth,cursor:0,peak_flights:0,budget,lanes,
            backend:selected_game_fec_backend(),
            counters:GameFecCounters::default(),
            #[cfg(any(target_os="linux",target_os="android"))]
            source_debt:{
                #[cfg(target_os="android")]
                let enabled=android_enabled;
                #[cfg(target_os="linux")]
                let enabled=std::env::var_os("WBD_H3319_GAME_SOURCE_DEBT").as_deref().map_or(true,|v|v==std::ffi::OsStr::new("1"));
                eprintln!("H3319_GAME_SOURCE_DEBT_START lanes={} profile={} enabled={}",lanes,profile,u8::from(enabled));
                enabled
            },
            #[cfg(any(target_os="linux",target_os="android"))]
            repair_adapt:{
                #[cfg(target_os="android")]
                let enabled=android_enabled;
                #[cfg(target_os="linux")]
                let enabled=std::env::var_os("WBD_H3319_GAME_REPAIR_ADAPT").as_deref().map_or(true,|v|v==std::ffi::OsStr::new("1"));
                eprintln!("H3319_GAME_REPAIR_ADAPT_START lanes={} profile={} enabled={}",lanes,profile,u8::from(enabled));
                enabled.then(GameRepairAdapt::new)
            },
            #[cfg(target_os="android")]
            android_raw_short_until:None,
            #[cfg(target_os="android")]
            android_raw_short_reports:0,
            #[cfg(target_os="android")]
            android_raw_short_records:0,
            #[cfg(target_os="android")]
            android_raw_reserved_turns:0,
            #[cfg(any(target_os="windows",test))]
            feedback_source_bytes:None})
    }
    /// Same bounded backlog rule as Normal, applied to the existing
    /// logical-source admission budget, not a physical lane or copy quota.
    /// The existing Game repair poll/copy owner remains sole authority.
    pub(crate) fn source_cap(&mut self,baseline:usize)->usize{
        if baseline<=1||self.depth!=2||!self.flights[..self.depth].iter().all(|slot|
            slot.as_ref().is_some_and(|f|f.prepared.remaining_rows()>0||
                f.rows.iter().any(|(_,credited)|!*credited))){
            return baseline
        }
        let penalty=crate::runtime::fec2_owner::graded_repair_penalty(self.owner.queued_parity_jobs());
        let allowed=baseline.saturating_sub(penalty).max(1);
        if allowed<baseline{
            self.counters.pressure_turns+=1;
            self.counters.pressure_reserved_sources+=(baseline-allowed) as u64;
        }
        allowed
    }
    // Cold-selected WinDivert Game FEC pacing samples real closed jobs
    // and flights with unfinished work, never open groups or line guesses.
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn repair_debt(&self)->(usize,usize){
        let busy=self.flights[..self.depth].iter().flatten().filter(|f|
            f.prepared.remaining_rows()>0||f.rows.iter().any(|(_,credited)|!*credited)).count();
        (self.owner.queued_parity_jobs(),busy)
    }
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn enable_repair_feedback(&mut self){self.feedback_source_bytes=Some(0);}
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn repair_feedback_counters(&self)->(u64,u64,u64){
        let planned=self.owner.report().classes.iter().map(|c|c.r_planned).sum();
        (planned,self.counters.parity_kernel_copied,self.feedback_source_bytes.unwrap_or(0))
    }
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn repair_rows(&self)->GameRepairRows{
        let uncredited:usize=self.flights[..self.depth].iter().flatten().map(|f|
            f.rows.iter().filter(|(_,credited)|!*credited).count()).sum();
        let remaining:usize=self.flights[..self.depth].iter().flatten().map(|f|f.prepared.remaining_rows()).sum();
        GameRepairRows{queued:self.owner.queued_parity_rows(),active:remaining+uncredited,uncredited,
            provisional:self.owner.provisional_repair_rows(),full:self.owner.full_repair_rows()}
    }
    #[cfg(target_os="windows")]
    pub(crate) fn repair_work(&self,now:MonoNs,terminal:bool)->GameRepairWork{
        // A descheduled owner may wake after every old 5ms row deadline.
        // Do not mistake expired inventory (not yet polled) for LIVE work.
        // Terminal accounting still waits for the original expiry/settlement.
        let queued=self.owner.ready_queued_rows(now);
        let mut live=queued;let mut uncredited=0usize;
        for f in self.flights[..self.depth].iter().flatten().filter(|f|now.0<=f.job.expire_at.0){
            let rows=f.rows.iter().filter(|(_,credited)|!*credited).count();
            uncredited=uncredited.saturating_add(rows);
            live=live.saturating_add(f.prepared.remaining_rows()).saturating_add(rows);
        }
        GameRepairWork{ready:self.ready_repair_rows(now),live,uncredited,
            provisional:self.owner.provisional_repair_rows(),full:self.owner.full_repair_rows(),
            open_mtu_tail:self.owner.open_mtu_remaining(now),
            terminal:terminal.then(||self.terminal_repair_rows())}
    }
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn available_source_credit(&mut self,limit:usize)->usize{
        self.source_arena.source_credit(limit)
    }
    #[cfg(any(target_os="linux",target_os="android",target_os="windows"))]
    fn ready_repair_rows(&self,now:MonoNs)->usize{
        let mut ready=0usize;
        let mut free=false;
        for slot in &self.flights[..self.depth]{
            match slot{
                Some(f) if f.job.expire_at.0>=now.0=>{
                    if f.rows.iter().all(|(_,credited)|*credited){ready+=f.prepared.remaining_rows();}
                }
                _=>free=true,
            }
        }
        // A ready flight can finish and release a seat within the old turn.
        if free||ready>0{ready=ready.saturating_add(self.owner.ready_queued_rows(now));}
        ready
    }
    // A definite real RAW accepted-prefix shortage, not a guessed buffer size.
    // Retain one existing 5ms Game repair-service horizon. No retry/replay,
    // socket option, system call or new timer is introduced by this feedback.
    #[cfg(target_os="android")]
    pub(crate) fn note_android_raw_short(&mut self,now:MonoNs,missed:usize){
        if !self.source_debt||missed==0{return}
        self.android_raw_short_until=Some(MonoNs(now.0.saturating_add(5_000_000)));
        self.android_raw_short_reports+=1;
        self.android_raw_short_records=self.android_raw_short_records.saturating_add(missed as u64);
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(crate) fn repair_turn_quanta(&self,now:MonoNs)->usize{
        if !self.owner.row_planner_enabled(){return 4}
        4+usize::from(crate::runtime::fec2_owner::repair_slot_bonus(self.ready_repair_rows(now),16,4)>0)
    }
    // The application-TCP generated-source budget is a real 8-seat turn,
    // unlike the aggregate (16-seat) Game input cap. Reserve up to four of
    // those opportunities only against ready old math beyond the original
    // 4x4 service turn. Let a nearly full Mtu group finish within this turn.
    #[cfg(any(target_os="linux",target_os="android",target_os="windows"))]
    fn terminal_repair_rows(&self)->(u64,u64){
        // Conservation under the single Game TX owner. Closed jobs either
        // queued, live in a flight, or terminal. Do NOT equate expiry or
        // math generation with repayment. No Stop cancellation is sampled.
        let planned=self.owner.planned_repair_rows();
        let queued=self.owner.queued_parity_rows() as u64;
        let (live,live_copied)=self.flights[..self.depth].iter().flatten()
            .fold((0u64,0u64),|(r,c),f|(r+u64::from(f.job.r),c+u64::from(f.copied)));
        let terminal=planned.saturating_sub(queued).saturating_sub(live);
        let terminal_copied=self.counters.parity_kernel_copied.saturating_sub(live_copied);
        (terminal,terminal.saturating_sub(terminal_copied))
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(crate) fn generated_bulk_cap(&mut self,now:MonoNs,baseline:usize)->usize{
        if !self.source_debt&&self.repair_adapt.is_none(){return baseline}
        if baseline<=1{return baseline}
        let sample=self.repair_adapt.as_ref().filter(|a|a.due(now)).map(|_|self.terminal_repair_rows());
        let adapt=if let Some(a)=self.repair_adapt.as_mut(){
            if let Some(rows)=sample{a.observe(now,rows,baseline);}
            a.cap(baseline)
        }else{baseline};
        let ready=if self.source_debt{self.ready_repair_rows(now)}else{0};
        #[cfg(target_os="android")]
        {
            let raw_short=self.android_raw_short_until.is_some_and(|until|now.0<until.0);
            let (allowed,debt)=android_row_source_cap(baseline,ready,adapt,raw_short,self.owner.open_mtu_remaining(now));
            if raw_short&&debt!=0&&allowed<baseline{self.android_raw_reserved_turns+=1;}
            allowed
        }
        #[cfg(target_os="linux")]
        {
            let debt=crate::runtime::fec2_owner::repair_slot_bonus(ready,16,baseline.saturating_sub(1));
            if adapt==baseline&&debt==0{return baseline}
            let mut allowed=baseline.saturating_sub(debt).max(1);
            if let Some(tail)=self.owner.open_mtu_remaining(now).filter(|&tail|tail<=baseline){
                allowed=allowed.max(tail);
                let adapt_tail=if adapt>2&&tail==adapt.saturating_add(1){tail}else{adapt};
                allowed.min(adapt_tail)
            }else{allowed.min(adapt)}
        }
    }
    pub(crate) fn max_original(&self)->usize{
        self.budget.saturating_sub(14)
    }
    pub(crate) fn counters(&self)->GameFecCounters{self.counters}
    pub(crate) fn owner_report(&self)->OwnerReport{self.owner.report()}
    /// Earliest work that can wake the existing Game M4 TX owner. Sparse
    /// source groups close on the REAL FEC deadline, not the later Game4
    /// 20/60ms copy due. Ready queued parity or the next settled SIMD quantum
    /// must not sleep; an uncredited in-flight row waits only until expiry.
    /// No per-packet timer or new source-group ownership is created.
    pub(crate) fn next_due_ns(&self,now:MonoNs)->Option<u64>{
        let mut due=None;
        let mut free=false;
        for slot in &self.flights[..self.depth]{
            if let Some(f)=slot{
                if f.prepared.remaining_rows()>0&&f.rows.iter().all(|(_,ok)|*ok){
                    return Some(now.0)
                }
                let expiry=f.job.expire_at.0.saturating_add(1);
                due=Some(due.map_or(expiry,|v:u64|v.min(expiry)));
            }else{free=true}
        }
        // A free P2 flight can progress independently. With all flights
        // awaiting native copy, do not busy-poll an unrelated open deadline.
        if free{
            if self.owner.has_ready_parity(){return Some(now.0)}
            if let Some(t)=self.owner.next_deadline(){
                due=Some(due.map_or(t.0,|v|v.min(t.0)));
            }
        }
        due.into_iter().chain(self.short.deadline()).min()
    }

    /// The callback submits a logical Game symbol to the existing GameTx.
    /// Caller immediately drains first source copies before any parity.
    pub(crate) fn offer<F>(&mut self,frame:&[u8],now:MonoNs,
        mut submit:F)->Result<LogicalPacketId,GameError>
    where F:FnMut(&[u8])->Result<LogicalPacketId,GameError>{
        if frame.is_empty()||frame.len()>self.max_original(){
            return Err(GameError::Invalid)
        }
        let mut slab=match self.source_arena.allocate(){
            Ok(s)=>s,
            Err(_)=>{self.counters.source_arena_refused+=1;return Err(GameError::Capacity)}
        };
        slab.writable()[..frame.len()].copy_from_slice(frame);
        let mut ready=None;
        let mut bad=None;
        let budget=self.budget;
        let accepted=self.owner.push_source(slab,0..frame.len(),now,|first|{
            let Some(ticket)=first.ticket else{return false};
            let mut typed=[0u8;2048];
            typed[0]=2;
            let Ok(count)=fec_v2::source_into(ticket.block_id,
                ticket.index,first.frame,budget,&mut typed[1..])
                else{bad=Some(GameError::Invalid);return false};
            match submit(&typed[..count+1]){
                Ok(id)=>{ready=Some(id);true},
                Err(e)=>{bad=Some(e);false},
            }
        }).map_err(|(e,_)|{
            self.counters.source_owner_refused+=1;
            match e{
                crate::runtime::fec2_owner::FecError::Stopped=>GameError::Stopped,
                crate::runtime::fec2_owner::FecError::Exhausted=>GameError::Capacity,
                _=>GameError::Invalid
            }
        })?;
        if !accepted.source_enqueued {
            self.counters.failed+=1;
            self.counters.source_submit_refused+=1;
        }
        let Some(id)=ready else{return Err(bad.unwrap_or(GameError::Capacity))};
        self.counters.source_offered+=1;
        #[cfg(any(target_os="windows",test))]
        if let Some(bytes)=self.feedback_source_bytes.as_mut(){*bytes=bytes.saturating_add(frame.len() as u64);}
        Ok(id)
    }
    /// At most one 4-row SIMD quantum per call; never wait for a second group,
    /// never allocate a separate timer or stall a fresh source.
    #[cfg(test)]
    pub(crate) fn poll<F>(&mut self,now:MonoNs,
        extra_room:bool,mut submit:F)->Result<usize,GameError>
    where F:FnMut(&[u8])->Result<LogicalPacketId,GameError>{
        self.poll_with_extra(now,extra_room,|symbol,_extra|submit(symbol))
    }
    pub(crate) fn poll_with_extra<F>(&mut self,now:MonoNs,
        extra_room:bool,mut submit:F)->Result<usize,GameError>
    where F:FnMut(&[u8],bool)->Result<LogicalPacketId,GameError>{
        self.owner.on_due(now).map_err(|_|GameError::Invalid)?;
        if self.short.enabled{self.short.reap(now);}
        // Each flight has its own actual logical-row copy receipts. An
        // uncredited row in one block cannot stall the other ready block.
        self.settle_when_quiet(false);
        for idx in 0..self.depth{
            if self.flights[idx].as_ref().is_some_and(|f|now.0>f.job.expire_at.0){
                let done=self.flights[idx].take().unwrap();
                self.math_scratch[idx]=done.prepared.into_workspace();
                self.owner.finish_parity(done.job,done.copied,false);
                self.counters.expired+=1;
            }
        }
        if let Some(idx)=self.flights[..self.depth].iter().position(Option::is_none){
            if let Some(mut job)=self.owner.take_parity(now).map_err(|_|GameError::Invalid)?{
                let prepared=match StagedParity::from_owner_job_with_workspace(
                    &mut job,self.profile,self.budget,std::mem::take(&mut self.math_scratch[idx])){
                    Ok(p)=>p,
                    Err(_)=>{self.counters.failed+=1;self.owner.finish_parity(job,0,false);return Err(GameError::Invalid)}
                };
                if self.short.enabled{self.short.start_group(job.k,job.r);}
                self.flights[idx]=Some(Flight{job,prepared,copied:0,rows:Vec::with_capacity(20)});
                self.peak_flights=self.peak_flights.max(self.flights[..self.depth].iter().filter(|f|f.is_some()).count());
            }
        }
        let Some(idx)=(0..self.depth).map(|n|(self.cursor+n)%self.depth).find(|&idx|
            self.flights[idx].as_ref().is_some_and(|f|f.rows.is_empty()&&f.prepared.remaining_rows()>0))
            else{
                // Only spare turns, never a primary repair quantum or a
                // fresh source seat. On pressure, discard due optional
                // work rather than forcing an overdue timer busy loop.
                let Some(c)=self.short.take(now)else{return Ok(0)};
                if !extra_room||self.short.live.len()>=256{
                    self.short.queue.discard_due(now);return Ok(0)
                }
                return match submit(c.wire(),true){
                    Ok(id)=>{self.short.offer(id,now);Ok(1)},
                    Err(_)=>Ok(0),
                }
            };
        self.cursor=(idx+1)%self.depth;
        let flight=self.flights[idx].as_mut().unwrap();
        let Some((count,used))=flight.prepared.next_quantum_reuse(
            &self.rs,self.budget,self.backend,
            &mut self.repair_scratch
        ).map_err(|_|GameError::Invalid)? else{return Ok(0)};
        #[cfg(any(target_os="windows",target_os="linux",target_os="android",test))]
        {self.counters.parity_generated+=count as u64;}
        match used{
            BackendUsed::NativeIsaL=>self.counters.tx_native_quanta+=1,
            BackendUsed::Scalar=>self.counters.tx_scalar_quanta+=1,
        }
        let first=usize::from(flight.job.r)-flight.prepared.remaining_rows()-count;
        for (i,row) in self.repair_scratch.iter().take(count).enumerate(){
            let mut typed=[0u8;2048];
            typed[0]=3;typed[1..1+row.len()].copy_from_slice(row);
            if self.short.enabled{self.short.cache(&typed[..row.len()+1],&flight.job,(first+i) as u8);}
            match submit(&typed[..row.len()+1],false){
                Ok(id)=>{
                    flight.rows.push((id,false));
                    self.counters.parity_offered+=1
                }
                Err(_)=>{self.counters.failed+=1}
            }
        }
        Ok(count)
    }
    pub(crate) fn h3342_m4_copy(&mut self,id:LogicalPacketId,lane:usize){
        if self.short.enabled{self.short.copied(id,lane,self.lanes);}
        self.copied(id);
    }
    pub(crate) fn copied(&mut self,id:LogicalPacketId){
        for flight in self.flights[..self.depth].iter_mut().filter_map(Option::as_mut){
            // Range rejection is O(1) for each existing flight. Credit a
            // logical parity row once, not once for each physical lane.
            let Some((low,_))=flight.rows.first()else{continue};
            let Some((high,_))=flight.rows.last()else{continue};
            if id.0<low.0||id.0>high.0{continue}
            if let Some((_,credited))=flight.rows.iter_mut().find(|(row,_)|*row==id){
                if !*credited{
                    *credited=true;flight.copied=flight.copied.saturating_add(1);
                    self.counters.parity_kernel_copied+=1;
                }
                return
            }
        }
    }
    pub(crate) fn settle_when_quiet(&mut self,game_tx_empty:bool){
        for idx in 0..self.depth{
            if let Some(f)=self.flights[idx].as_mut(){
                if f.rows.iter().all(|(_,credited)|*credited)||game_tx_empty{f.rows.clear();}
            }
            if self.flights[idx].as_ref().is_some_and(|f|f.rows.is_empty()&&f.prepared.remaining_rows()==0){
                let f=self.flights[idx].take().unwrap();
                self.math_scratch[idx]=f.prepared.into_workspace();
                self.owner.finish_parity(f.job,f.copied,true);
            }
        }
    }
    pub(crate) fn stop(&mut self){
        #[cfg(target_os="android")]
        eprintln!("H3329_ANDROID_ROW_COORD_STOP lanes={} enabled={} raw_short_reports={} raw_short_records={} raw_reserved_turns={}",
            self.lanes,u8::from(self.source_debt),self.android_raw_short_reports,self.android_raw_short_records,self.android_raw_reserved_turns);
        #[cfg(any(target_os="linux",target_os="android"))]
        if let Some(a)=self.repair_adapt.as_ref(){
            // Cold snapshot BEFORE canceling any live/queued repair.
            let (terminal,missing)=self.terminal_repair_rows();
            eprintln!("H3319_GAME_REPAIR_ADAPT_STOP lanes={} cap_min={} cap_max={} cap_final={} samples={} cuts={} probes={} idle_probes={} terminal_resolved={} terminal_missing={}",
                self.lanes,if a.min_cap==usize::MAX{0}else{a.min_cap},a.max_cap,
                if a.cap==usize::MAX{0}else{a.cap},a.samples,a.cuts,a.probes,a.idle_probes,terminal,missing);
        }
        for idx in 0..self.depth{
            if let Some(f)=self.flights[idx].take(){
                self.math_scratch[idx]=f.prepared.into_workspace();
                self.owner.finish_parity(f.job,f.copied,false);
            }
            self.math_scratch[idx].fill(0);self.math_scratch[idx].clear();
        }
        for row in &mut self.repair_scratch{row.fill(0);row.clear();}
        let s=&self.short;
        eprintln!("H3342_GAME_SHORT_REPAIR_STOP lanes={} planned={} cached={} offered={} copied={} expired={} physical_planned={} physical_copied={} lane0={} lane1={} lane2={} lane3={} groups1={} groups2={} groups3={} groups4plus={}",
            self.lanes,s.planned,s.cached,s.offered,s.copied,s.planned.saturating_sub(s.copied),s.planned*self.lanes as u64,
            s.physical.iter().sum::<u64>(),s.physical[0],s.physical[1],s.physical[2],s.physical[3],
            s.groups[0],s.groups[1],s.groups[2],s.groups[3]);
        self.short.queue.clear();self.short.live.clear();
        self.owner.stop();self.source_arena.stop();
        self.source_arena.drain_returns();
        eprintln!("WBD_GAME_FEC_PIPELINE_STOP depth={} lanes={} peak_flights={} source_offered={} repair_copied={} pressure_turns={} pressure_reserved_sources={}",
            self.depth,self.lanes,self.peak_flights,self.counters.source_offered,self.counters.parity_kernel_copied,
            self.counters.pressure_turns,self.counters.pressure_reserved_sources);
    }
}

#[test]
fn h3342_short_targets_and_m4(){
    assert_eq!([ShortPolicy::Game2.target(6,1,2),ShortPolicy::Game2.target(6,2,3),ShortPolicy::Game2.target(6,3,4),ShortPolicy::Game2.target(6,4,5),ShortPolicy::Game2.target(6,16,20)],[4,8,12,12,20]);
    let mut s=ShortRepair{grade:6,..ShortRepair::default()};
    s.start_group(1,2);
    let id=LogicalPacketId(10);s.offer(id,MonoNs(20_000_000));
    s.copied(id,0,4);s.copied(id,0,4);s.copied(id,1,4);
    assert_eq!(s.copied,1);assert_eq!(s.physical,[1,1,0,0]);
    s.reap(MonoNs(200_000_000));
    s.copied(id,2,4);s.copied(id,3,4);
    assert_eq!(s.physical,[1,1,1,1]);assert!(s.live.is_empty());
}

#[test]
fn h3347_game_grade_singleton_fresh_physical_receipts(){
    let scope=VerifiedReceiveEpoch{generation:9,epoch:[9;16],negotiated_features:7,direction_s2c:true};
    for grade in 4..=6{
        for lanes in [2,4]{
            let mut tx=GameFecTx::new(grade,scope,1353,lanes,2).unwrap();
            tx.short.enabled=true;
            tx.offer(&[7;100],MonoNs(0),|_|Ok(LogicalPacketId(1))).unwrap();
            let due=tx.next_due_ns(MonoNs(0)).unwrap();
            let mut seq=1;
            let mut base=Vec::new();
            tx.poll_with_extra(MonoNs(due),true,|wire,extra|{
                assert!(!extra);
                seq+=1;
                base.push((LogicalPacketId(seq),wire.to_vec()));Ok(LogicalPacketId(seq))
            }).unwrap();
            let r=if grade==6{2}else{1};
            assert_eq!(base.len(),r);
            for (id,_) in &base{for lane in 0..lanes{tx.h3342_m4_copy(*id,lane);}}
            tx.settle_when_quiet(false);
            let mut extras=0;
            let at=MonoNs(due+32_000_000);
            loop{
                let mut id=None;
                let n=tx.poll_with_extra(at,true,|wire,extra|{
                    assert!(extra);
                    assert!(base.iter().any(|(_,b)|b.as_slice()==wire));
                    seq+=1;id=Some(LogicalPacketId(seq));Ok(LogicalPacketId(seq))
                }).unwrap();
                if n==0{break}
                extras+=1;
                for lane in 0..lanes{tx.h3342_m4_copy(id.unwrap(),lane);}
            }
            let target=if lanes==2{4}else{3};
            assert_eq!(extras,target-r);
            assert_eq!(tx.counters.parity_generated,r as u64);
            assert_eq!(tx.counters.parity_kernel_copied,r as u64);
            assert_eq!(tx.short.copied,extras as u64);
            assert_eq!(tx.short.physical.iter().sum::<u64>(),(extras*lanes) as u64);
        }
    }
}

/// Original per-lane authenticators are owned by GameReceiveOwner. The
/// decoder is ONE shared logical RX for all lanes, never an extra key opener.
pub(crate) struct GameFecRx{
    rx:Fec2LiveRx,scope:VerifiedReceiveEpoch,budget:usize,
    counters:GameFecCounters,
}
impl GameFecRx{
    pub(crate) fn new(profile:u8,scope:VerifiedReceiveEpoch,inner_mtu:usize)
        ->Option<Self>{
        if profile>6||inner_mtu<=32{return None}
        let budget=inner_mtu.checked_sub(1)?;
        let mut rx=Fec2LiveRx::from_authenticated_scope(scope,budget+31).ok()?;
        rx.configure_backend(selected_game_fec_backend());
        eprintln!("WBD_FEC_PRODUCT_RX mode=game active_limit={}",rx.capacity_report().active_limit);
        Some(Self{rx,scope,budget,counters:GameFecCounters::default()})
    }
    pub(crate) fn counters(&self)->GameFecCounters{
        let mut c=self.counters;
        let rx=self.rx.capacity_report();
        c.rx_native_decodes=rx.backend_native_decodes;
        c.rx_scalar_decodes=rx.backend_scalar_decodes;
        c.rx_late_complete_repair_skips=rx.late_complete_repair_skips;
        c
    }
    pub(crate) fn maintain_idle(&mut self,now:MonoNs)->Option<MonoNs>{
        self.rx.maintain_idle(now)
    }
    pub(crate) fn receive(&mut self,data:&[u8],now:MonoNs)
        ->Result<Vec<Vec<u8>>,GameError>{
        let Some((&kind,body))=data.split_first() else{
            self.counters.failed+=1;
            self.counters.rx_frame+=1;
            return Err(GameError::Invalid)
        };
        // FEC source(2)/parity(3) is already behind lane-specific AEAD+replay
        // and one shared authenticated cross-lane Game logical ID precheck.
        let delivered=self.rx.accept_authenticated(self.scope,kind,body,now)
            .map_err(|reason|{
                self.counters.failed+=1;
                match reason{
                    ReceiveError::Invalid=>self.counters.rx_invalid+=1,
                    ReceiveError::ConflictingBlock=>self.counters.rx_conflict+=1,
                    ReceiveError::Capacity=>self.counters.rx_capacity+=1,
                    ReceiveError::Codec=>self.counters.rx_codec+=1,
                    ReceiveError::Authorization|ReceiveError::Stopped|
                    ReceiveError::ReplayOrAuthentication=>self.counters.rx_state+=1,
                }
                GameError::Invalid
            })?;
        let mut out=Vec::with_capacity(delivered.len());
        for value in delivered{
            if value.frame.is_empty()||value.frame.len()>self.budget-14{
                self.counters.failed+=1;
                self.counters.rx_frame+=1;
                return Err(GameError::Invalid)
            }
            if value.recovered{
                self.counters.recovered_candidate+=1
            }else{
                self.counters.source_first_candidate+=1
            }
            out.push(value.frame)
        }
        Ok(out)
    }
    #[cfg(test)]
    fn w101_original_game_fec_decoder_rejections_have_separate_causes(){
        let epoch=VerifiedReceiveEpoch{
            generation:7,epoch:[7;16],negotiated_features:7,
            direction_s2c:true
        };
        let mut fec=GameFecRx::new(6,epoch,1353).unwrap();
        assert!(fec.receive(&[],MonoNs(0)).is_err());
        assert!(fec.receive(&[0xff,1,2],MonoNs(1)).is_err());
        let c=fec.counters();
        assert_eq!(c.failed,2);
        assert_eq!(c.rx_frame,1);
        assert_eq!(c.rx_invalid,1);
        assert_eq!(c.rx_conflict,0);
        assert_eq!(c.rx_capacity,0);
        assert_eq!(c.rx_codec,0);
        assert_eq!(c.rx_state,0);
        fec.stop();
    }
    pub(crate) fn stop(&mut self){
        // Same recovery observation and retirement snapshot as Normal.
        // Read before the original Stop; do not retire active blocks,
        // synthesize missing symbols or change the existing RX lifecycle.
        let c=self.rx.capacity_report();
        #[cfg(all(feature="m0_v4_embedded_go",any(target_os="linux",target_os="android")))]
        if crate::v4_embedded_go::h3303_diag_requested(std::env::var_os("WBD_H3303_DIAG").as_deref()){
            eprintln!("H3303_GAME_FEC_RX_CAP_STOP carrier=game role={} generation={} peak_active={} peak_bytes={} pressure_evicted={} age_evicted={} reorder_evicted={} invalid_retired={} refused_bytes={} reject_invalid={} reject_capacity={} reject_conflict={} reject_codec={} active_limit={}",
                if self.scope.direction_s2c{"client"}else{"server"},self.scope.generation,
                c.peak_active,c.peak_stored_bytes,c.evicted_pressure,c.evicted_age,c.evicted_reorder,
                c.invalid_retired,c.refused_bytes,c.rejected_invalid,c.rejected_capacity,c.rejected_conflict,
                c.rejected_codec,c.active_limit);
        }
        if c.recovery.enabled{
            let r=c.recovery;
            eprintln!("H3203_GAME_FEC_RECOVERY role={} generation={} full_blocks={} full_missing={} partial_blocks={} partial_symbols={} partial_missing={} unknown_k_blocks={} active_at_snapshot={} non_age_full_missing={} recovered_symbols={} decode_age_bins={:?} pressure_complete={} pressure_incomplete={} pressure_unknown={} pressure_full_missing={} peak_active={} peak_bytes={} pressure_evicted={} age_evicted={} reorder_evicted={} invalid_retired={} refused_bytes={} reject_invalid={} reject_capacity={} reject_conflict={} reject_codec={} active_limit={} rx_state={} rx_frame={}",
                if self.scope.direction_s2c{"client"}else{"server"},self.scope.generation,
                r.full_blocks,r.full_missing,r.partial_blocks,r.partial_symbols,r.partial_missing,
                r.unknown_k_blocks,r.active_at_snapshot,r.non_age_full_missing,
                r.recovered_symbols,r.decode_age_bins,r.pressure_complete,r.pressure_incomplete,
                r.pressure_unknown,r.pressure_full_missing,
                c.peak_active,c.peak_stored_bytes,c.evicted_pressure,c.evicted_age,
                c.evicted_reorder,c.invalid_retired,c.refused_bytes,c.rejected_invalid,
                c.rejected_capacity,c.rejected_conflict,c.rejected_codec,c.active_limit,
                self.counters.rx_state,self.counters.rx_frame);
        }
        self.rx.stop();
    }
}

#[cfg(test)]
#[test]
fn w101_original_game_fec_decoder_rejections_have_separate_causes(){
    // Rust #[test] must be free-standing, never an associated impl fn.
    GameFecRx::w101_original_game_fec_decoder_rejections_have_separate_causes();
}


#[cfg(test)]
#[test]
fn h3147_game_all_profiles_graded_pressure_is_local_and_bounded(){
    let scope=VerifiedReceiveEpoch{generation:9,epoch:[9;16],negotiated_features:7,direction_s2c:true};
    for lanes in [2,4]{
        for profile in 0..=6{
            let mut tx=GameFecTx::new(profile,scope,1353,lanes,2).unwrap();
            assert_eq!(tx.is_maximum_depth_two(),profile==6);
            let single=GameFecTx::new(profile,scope,1353,lanes,1).unwrap();
            assert!(!single.is_maximum_depth_two());drop(single);
            let mut id=0u64;
            let mut offered=Vec::new();
            let mut submit=|p:&[u8]|{id+=1;offered.push((LogicalPacketId(id),p.to_vec()));Ok(LogicalPacketId(id))};
            assert_eq!(tx.source_cap(16),16);
            for i in 0..96{
                let frame=vec![i as u8;1200];
                tx.offer(&frame,MonoNs(i as u64*10_000),&mut submit).unwrap();
            }
            let r=match profile{0=>2,1=>4,2=>6,3=>8,4=>12,5=>16,_=>20};
            assert_eq!(tx.owner_report().classes[2].r_planned,6*r as u64);
            assert_eq!(tx.source_cap(16),16); // pending without occupied flights
            assert!(tx.poll(MonoNs(1_000_000),false,&mut submit).unwrap()>0);
            assert!(tx.poll(MonoNs(1_000_001),false,&mut submit).unwrap()>0);
            assert_eq!(tx.source_cap(16),13); // 2 live + 4 queued
            assert_eq!(tx.source_cap(1),1);assert_eq!(tx.source_cap(0),0);
            assert_eq!(tx.counters().pressure_reserved_sources,3);
            for i in 0..40u64{
                let outstanding:Vec<_>=tx.flights.iter().filter_map(Option::as_ref)
                    .flat_map(|f|f.rows.iter().map(|(id,_)|*id)).collect();
                for row in outstanding{tx.copied(row);}
                tx.settle_when_quiet(false);
                tx.poll(MonoNs(1_000_002+i),false,&mut submit).unwrap();
            }
            assert_eq!(tx.source_cap(16),16);
            assert_eq!(tx.counters().parity_kernel_copied,6*r as u64);
            assert_eq!(tx.counters().parity_offered,6*r as u64);
            assert_eq!(tx.owner_report().charged_bytes,0);
            tx.stop();
            let rx=GameFecRx::new(profile,scope,1353).unwrap();
            assert_eq!(rx.rx.capacity_report().active_limit,896);
        }
    }
}

#[cfg(test)]
#[test]
fn h3289_win_game_source_seat_zero_does_not_block_repair_due(){
    let scope=VerifiedReceiveEpoch{generation:9,epoch:[9;16],negotiated_features:7,direction_s2c:true};
    let mut tx=GameFecTx::new(6,scope,1353,2,2).unwrap();
    let mut id=0u64;
    let mut submit=|_:&[u8]|{id+=1;Ok(LogicalPacketId(id))};
    // Two open groups, full under depth2, with real pending parity.
    for i in 0..32{
        tx.offer(&[7;1200],MonoNs(i*10_000),&mut submit).unwrap();
    }
    let mut held=Vec::new();
    while let Ok(slab)=tx.source_arena.allocate(){held.push(slab);}
    assert_eq!(tx.available_source_credit(16),0);
    assert_eq!(tx.counters.source_offered,32);
    assert!(tx.next_due_ns(MonoNs(320_000)).is_some());
    // No new source consumed; existing parity still gets a bounded quantum.
    assert!(tx.poll(MonoNs(320_000),false,&mut submit).unwrap()>0);
    let returned=held.pop().unwrap();
    drop(returned);
    assert_eq!(tx.available_source_credit(1),1);
    assert_eq!(tx.counters.source_arena_refused,0);
    assert!(tx.offer(&[8;1200],MonoNs(330_000),&mut submit).is_ok());
    assert_eq!(tx.counters.source_offered,33);
}

#[cfg(test)]
#[test]
fn h3314_active_rows_not_double_counted_after_generation_and_copy(){
    let scope=VerifiedReceiveEpoch{generation:9,epoch:[9;16],negotiated_features:7,direction_s2c:true};
    let mut tx=GameFecTx::new(6,scope,1353,4,2).unwrap();
    let mut id=0u64;
    let mut submit=|_:&[u8]|{id+=1;Ok(LogicalPacketId(id))};
    for i in 0..32{tx.offer(&vec![0u8;1200],MonoNs(i*1000),&mut submit).unwrap();}
    let r=tx.repair_rows();assert_eq!((r.queued,r.active,r.provisional,r.full),(40,0,0,20));
    assert_eq!(tx.poll(MonoNs(33_000),false,&mut submit).unwrap(),4);
    let r=tx.repair_rows();assert_eq!((r.queued,r.active,r.uncredited),(20,20,4));
    assert_eq!(tx.counters().parity_generated,4);assert_eq!(tx.counters().parity_kernel_copied,0);
    for i in 33..=36{tx.copied(LogicalPacketId(i));}
    let r=tx.repair_rows();assert_eq!((r.queued,r.active,r.uncredited),(20,16,0));
    assert_eq!(tx.counters().parity_kernel_copied,4);
}

#[cfg(all(test,any(target_os="linux",target_os="windows")))]
#[test]
fn h3319_game_repair_adapt_terminal_deficit_cuts_and_recovers(){
    let mut a=GameRepairAdapt::new();
    assert_eq!(a.cap(8),8);
    a.observe(MonoNs(100_000_000),(100,10),8);
    assert_eq!(a.cap(8),6);
    a.observe(MonoNs(200_000_000),(200,20),8);
    assert_eq!(a.cap(8),4);
    a.observe(MonoNs(300_000_000),(300,20),8);
    a.observe(MonoNs(400_000_000),(400,20),8);
    assert_eq!(a.cap(8),4);
    a.observe(MonoNs(500_000_000),(500,20),8);
    assert_eq!(a.cap(8),5);
    a.observe(MonoNs(600_000_000),(500,20),8);
    assert_eq!(a.cap(8),5);
    a.observe(MonoNs(1_000_000_000),(500,20),8);
    assert_eq!(a.cap(8),6);
    assert_eq!((a.samples,a.cuts,a.probes,a.idle_probes),(5,2,2,1));
}

#[cfg(all(test,any(target_os="linux",target_os="windows")))]
#[test]
fn h3319_game_repair_adapt_terminal_ledger_excludes_live_debt(){
    let scope=VerifiedReceiveEpoch{generation:9,epoch:[9;16],negotiated_features:7,direction_s2c:true};
    let mut tx=GameFecTx::new(6,scope,1353,2,1).unwrap();
    let mut id=0u64;
    let mut submit=|_:&[u8]|{id+=1;Ok(LogicalPacketId(id))};
    for i in 0..32u64{tx.offer(&[0x31;1000],MonoNs(i+1),&mut submit).unwrap();}
    assert_eq!(tx.owner.planned_repair_rows(),40);
    assert_eq!(tx.terminal_repair_rows(),(0,0)); // planned, queued only
    assert_eq!(tx.poll(MonoNs(33),false,&mut submit).unwrap(),4);
    tx.copied(LogicalPacketId(33));
    tx.copied(LogicalPacketId(34));
    assert_eq!(tx.terminal_repair_rows(),(0,0)); // live debt and copies excluded
    assert_eq!(tx.poll(MonoNs(5_000_100),false,&mut submit).unwrap(),0);
    assert_eq!(tx.terminal_repair_rows(),(40,38)); // queued and live expiry
    tx.stop();
}

#[cfg(all(test,target_os="windows"))]
#[test]
fn h3329_game_work_expired_inventory_is_not_current_live_debt(){
    let scope=VerifiedReceiveEpoch{generation:19,epoch:[19;16],negotiated_features:7,direction_s2c:true};
    let mut tx=GameFecTx::new(6,scope,1353,4,2).unwrap();
    let mut id=0u64;let mut submit=|_:&[u8]|{id+=1;Ok(LogicalPacketId(id))};
    for i in 0..32u64{tx.offer(&[0x31;1000],MonoNs(i*1000+1),&mut submit).unwrap();}
    let active=tx.repair_work(MonoNs(33_000),true);
    assert_eq!((active.live,active.ready,active.full),(40,40,20));
    assert_eq!(active.terminal,Some((0,0)));
    assert_eq!(tx.poll(MonoNs(34_000),false,&mut submit).unwrap(),4);
    let staged=tx.repair_work(MonoNs(35_000),true);
    assert_eq!(staged.uncredited,4);assert_eq!(staged.live,40);
    // Pure view excludes expired active/queued debt without fake receipt or
    // mutating the ledger. Original poll performs the actual retirement.
    let expired=tx.repair_work(MonoNs(250_000_000),true);
    assert_eq!((expired.live,expired.ready,expired.uncredited),(0,0,0));
    assert_eq!(expired.terminal,Some((0,0)));
    assert_eq!(tx.poll(MonoNs(250_000_000),false,&mut submit).unwrap(),0);
    assert_eq!(tx.repair_work(MonoNs(250_000_001),true).terminal,Some((40,40)));
    tx.stop();
}
