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
    #[cfg(any(target_os="windows",test))]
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
struct Flight{
    job:ParityJob,prepared:StagedParity,copied:u8,
    rows:Vec<(LogicalPacketId,bool)>,
}
pub(crate) struct GameFecTx{
    owner:Fec2Owner,
    rs:Rs16,profile:CodecProfile,math_scratch:[Vec<u8>;2],
    repair_scratch:[Vec<u8>;MAX_BATCH_ROWS],
    source_arena:Arena,flights:[Option<Flight>;2],depth:usize,cursor:usize,peak_flights:usize,
    budget:usize,lanes:usize,backend:BackendChoice,counters:GameFecCounters,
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
        let mut owner=Fec2Owner::new(FecMode::Game,owner_profile,
            ConfigRevision(1),Limits{
                pending_bytes:2*1024*1024,pending_jobs:64,
                max_frame:budget.checked_sub(14)?
            })?;
        let source_arena=Arena::new(
            scope.generation^0x4700_0000,128,2048,128,512*1024).ok()?;
        owner.set_interleave_depth(depth);
        eprintln!("WBD_GAME_FEC_PIPELINE_START depth={} lanes={} pressure=graded",depth,lanes);
        Some(Self{owner,rs:Rs16::new(),profile:codec_profile,
            math_scratch:std::array::from_fn(|_|Vec::new()),
            repair_scratch:std::array::from_fn(|_|Vec::new()),
            source_arena,flights:std::array::from_fn(|_|None),depth,cursor:0,peak_flights:0,budget,lanes,
            backend:selected_game_fec_backend(),
            counters:GameFecCounters::default(),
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
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn available_source_credit(&mut self,limit:usize)->usize{
        self.source_arena.source_credit(limit)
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
        due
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
    pub(crate) fn poll<F>(&mut self,now:MonoNs,
        _game_tx_empty:bool,mut submit:F)->Result<usize,GameError>
    where F:FnMut(&[u8])->Result<LogicalPacketId,GameError>{
        self.owner.on_due(now).map_err(|_|GameError::Invalid)?;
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
                self.flights[idx]=Some(Flight{job,prepared,copied:0,rows:Vec::with_capacity(20)});
                self.peak_flights=self.peak_flights.max(self.flights[..self.depth].iter().filter(|f|f.is_some()).count());
            }
        }
        let Some(idx)=(0..self.depth).map(|n|(self.cursor+n)%self.depth).find(|&idx|
            self.flights[idx].as_ref().is_some_and(|f|f.rows.is_empty()&&f.prepared.remaining_rows()>0))
            else{return Ok(0)};
        self.cursor=(idx+1)%self.depth;
        let flight=self.flights[idx].as_mut().unwrap();
        let Some((count,used))=flight.prepared.next_quantum_reuse(
            &self.rs,self.budget,self.backend,
            &mut self.repair_scratch
        ).map_err(|_|GameError::Invalid)? else{return Ok(0)};
        #[cfg(any(target_os="windows",test))]
        {self.counters.parity_generated+=count as u64;}
        match used{
            BackendUsed::NativeIsaL=>self.counters.tx_native_quanta+=1,
            BackendUsed::Scalar=>self.counters.tx_scalar_quanta+=1,
        }
        for row in self.repair_scratch.iter().take(count){
            let mut typed=[0u8;2048];
            typed[0]=3;typed[1..1+row.len()].copy_from_slice(row);
            match submit(&typed[..row.len()+1]){
                Ok(id)=>{
                    flight.rows.push((id,false));
                    self.counters.parity_offered+=1
                }
                Err(_)=>{self.counters.failed+=1}
            }
        }
        Ok(count)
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
        for idx in 0..self.depth{
            if let Some(f)=self.flights[idx].take(){
                self.math_scratch[idx]=f.prepared.into_workspace();
                self.owner.finish_parity(f.job,f.copied,false);
            }
            self.math_scratch[idx].fill(0);self.math_scratch[idx].clear();
        }
        for row in &mut self.repair_scratch{row.fill(0);row.clear();}
        self.owner.stop();self.source_arena.stop();
        self.source_arena.drain_returns();
        eprintln!("WBD_GAME_FEC_PIPELINE_STOP depth={} lanes={} peak_flights={} source_offered={} repair_copied={} pressure_turns={} pressure_reserved_sources={}",
            self.depth,self.lanes,self.peak_flights,self.counters.source_offered,self.counters.parity_kernel_copied,
            self.counters.pressure_turns,self.counters.pressure_reserved_sources);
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
