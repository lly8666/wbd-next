//! M0 original-Go-authorized, generation-local FEC2 **receive** composition.
//! Not a credential grant, product enable switch, socket or TUN writer.
//! One AEAD/PN replay owner protects all interleaved blocks, then M3 RS16
//! emits first-delivery candidates. M4 must validate/submit each candidate.
#![forbid(unsafe_code)]
use std::collections::{BTreeMap,BTreeSet};
use wbd_codec::fec_v2::{self,BackendChoice,BackendUsed,Rs16};
// The authenticated original-owner RX opener is MOVED here; never minted
// separately from keys, or duplicate normal/FEC PN windows could exist.
use wbd_codec::record_replay::{ReplayProtectedLaneRx,ReplayWindowConfig};
use wbd_types::MonoNs;

// Frozen W15 100Mbps: 96/96 active, 29,425 pressure retirements/side,
// 3.61MiB stored (well below 8MiB); 75Mbps: 83 blocks, no pressure.
// Extrapolate <=~(100Mbps equivalent 110 live)*3.5=385 blocks at
// 350Mbps, then reserve ~1.66x for actual-k/feedback/reordering bursts.
// The cache is on-demand, not a preallocated 48MiB slab. Keep the same
// 150ms age and never reclaim completed groups early (W11 regression).
// Retire with a monotonic touched-time index rather than O(live blocks)
// scans on every authenticated source/parity symbol.
const MAX_ACTIVE:usize=896;
const ORIGINAL_ACTIVE_TRIAL:usize=640;
const MAX_STORED_BYTES:usize=48*1024*1024;
const MAX_BLOCK_AGE_NS:u64=150_000_000;
const BLOCK_REORDER_SPAN:u64=1024;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct VerifiedReceiveEpoch {
    pub generation:u32,pub epoch:[u8;16],
    pub negotiated_features:u16,pub direction_s2c:bool,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum ReceiveError {
    Authorization,Stopped,Invalid,Capacity,ReplayOrAuthentication,
    ConflictingBlock,Codec
}
#[derive(Debug,PartialEq,Eq)]
pub(crate) struct FirstDelivery {
    pub block_id:u64,pub index:u8,pub recovered:bool,pub frame:Vec<u8>,
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct RecoveryObservation{
    pub enabled:bool,pub full_blocks:u64,pub full_missing:u64,
    pub partial_blocks:u64,pub partial_symbols:u64,pub partial_missing:u64,
    pub unknown_k_blocks:u64,pub active_at_snapshot:u64,
    pub non_age_full_missing:u64,pub recovered_symbols:u64,
    pub pressure_complete:u64,pub pressure_incomplete:u64,pub pressure_unknown:u64,
    pub pressure_full_missing:u64,
    // From first observed symbol in this block, not network trip time.
    // Buckets upper bound 1,2,4,8,16,32,64,>64 ms.
    pub decode_age_bins:[u64;8],
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(crate) struct Fec2RxCapacityReport {
    pub active_limit:u64,
    pub peak_active:u64,
    pub peak_stored_bytes:u64,
    pub evicted_age:u64,
    pub evicted_reorder:u64,
    pub evicted_pressure:u64,
    pub invalid_retired:u64,
    pub refused_bytes:u64,
    pub rejected_invalid:u64,
    pub rejected_capacity:u64,
    pub rejected_conflict:u64,
    pub rejected_codec:u64,
    pub backend_scalar_decodes:u64,pub backend_native_decodes:u64,
    pub late_complete_repair_skips:u64,
    pub idle_retired_blocks:u64,pub idle_reclaimed_bytes:u64,
    pub recovery:RecoveryObservation,
}
struct LiveBlock {
    touched:MonoNs,first_seen:MonoNs,observed_k:Option<u8>,
    sources:[Option<Vec<u8>>;fec_v2::MAX_K],
    repairs:[Option<Vec<u8>>;fec_v2::MAX_R],
    repair_count:usize,
    actual_k:Option<u8>,
    delivered:u16,
    bytes:usize,
}
impl LiveBlock {
    fn new(now:MonoNs)->Self{
        Self{touched:now,first_seen:now,observed_k:None,sources:std::array::from_fn(|_|None),
            repairs:std::array::from_fn(|_|None),repair_count:0,
            actual_k:None,delivered:0,bytes:0}
    }
}
pub(crate) struct Fec2LiveRx {
    credential:VerifiedReceiveEpoch,
    // Optional only for standalone native tests. Background original Go
    // owner keeps the *one* moved opener and supplies AEAD-admitted frames.
    opener:Option<ReplayProtectedLaneRx>,
    rs:Rs16,budget:usize,stopped:bool,backend:BackendChoice,
    highest_block:u64,max_active:usize,
    blocks:BTreeMap<u64,LiveBlock>,retired:BTreeMap<u64,(u16,Option<u8>)>,
    // One (last genuine receive ns, block id) entry per live block.
    // O(log n) update / amortized oldest-only expiration at 350Mbps.
    touched_order:BTreeSet<(u64,u64)>,
    stored:usize,evicted:u64,
    capacity_report:Fec2RxCapacityReport,
}
impl Fec2LiveRx{
    // This evidence must be supplied by the same Rust Go TLS owner that
    // verified the original exporter's principal, epoch and feature bit2.
    // A raw packet, peer request or config file is NEVER an admission fact.
    pub(crate) fn from_original_owner(
        verified:VerifiedReceiveEpoch,opener:ReplayProtectedLaneRx,
        wire_max:usize)->Result<Self,ReceiveError>{
        let mut rx=Self::from_authenticated_scope(verified,wire_max)?;
        rx.opener=Some(opener);
        Ok(rx)
    }
    /// M0 original-Go background owner already moved the only replay opener
    /// to its RX worker. This bounded FEC cache MUST NOT clone its keys.
    pub(crate) fn from_authenticated_scope(
        verified:VerifiedReceiveEpoch,wire_max:usize)->Result<Self,ReceiveError>{
        if verified.generation==0||verified.epoch==[0;16]||
           verified.negotiated_features!=7{
            return Err(ReceiveError::Authorization)
        }
        // Direction is authenticated by the original Go owner and carried
        // in this immutable scope. Both C2S and S2C are legitimate V2
        // directions; never infer one from an unauthenticated wire header.
        let budget=wire_max.checked_sub(wbd_codec::record_frame::FIXED_WIRE_OVERHEAD)
            .ok_or(ReceiveError::Invalid)?;
        if budget<32||budget>2048{return Err(ReceiveError::Invalid)}
        Ok(Self{credential:verified,opener:None,rs:Rs16::new(),budget,
            stopped:false,backend:BackendChoice::default(),
            highest_block:0,max_active:MAX_ACTIVE,blocks:BTreeMap::new(),retired:BTreeMap::new(),
            touched_order:BTreeSet::new(),stored:0,evicted:0,
            capacity_report:Fec2RxCapacityReport{recovery:RecoveryObservation{
                enabled:std::env::var_os("WBD_FEC_RECOVERY_OBSERVE").as_deref()==Some(std::ffi::OsStr::new("1")),
                ..RecoveryObservation::default()},..Fec2RxCapacityReport::default()}})
    }
    pub(crate) fn configure_backend(&mut self,choice:BackendChoice){self.backend=choice;}
    /// Cold, explicit Normal-owner count-only comparison. The original
    /// byte, age, block-ID and authenticated delivery rules are unchanged.
    pub(crate) fn use_original_active_trial(&mut self){
        debug_assert!(self.blocks.is_empty()&&self.retired.is_empty());
        self.max_active=ORIGINAL_ACTIVE_TRIAL;
    }
    pub(crate) fn active_blocks(&self)->usize{self.blocks.len()}
    pub(crate) fn stored_bytes(&self)->usize{self.stored}
    /// Lost/expired old blocks are never counted as delivered or credited.
    pub(crate) fn evicted_blocks(&self)->u64{self.evicted}
    pub(crate) fn capacity_report(&self)->Fec2RxCapacityReport{
        let mut result=self.capacity_report;
        result.active_limit=self.max_active as u64;
        if result.recovery.enabled{result.recovery.active_at_snapshot=self.blocks.len() as u64;}
        result
    }
    pub(crate) fn record_rejection(&mut self,error:ReceiveError){
        match error{
            ReceiveError::Invalid=>self.capacity_report.rejected_invalid+=1,
            ReceiveError::Capacity=>self.capacity_report.rejected_capacity+=1,
            ReceiveError::ConflictingBlock=>self.capacity_report.rejected_conflict+=1,
            ReceiveError::Codec=>self.capacity_report.rejected_codec+=1,
            _=>{}
        }
    }
    // The next strictly eligible idle maintenance boundary. The original
    // receive-side policy keeps a block when elapsed <= 150ms. This is the
    // same touched time and clock; no timer can shorten that horizon.
    pub(crate) fn next_idle_deadline(&self)->Option<MonoNs>{
        if self.stopped{return None}
        self.touched_order.first().map(|(t,_)|
            MonoNs(t.saturating_add(MAX_BLOCK_AGE_NS).saturating_add(1)))
    }
    // Called by existing serialized native owner maintenance; not another
    // receiver, decoder or packet source. Retire only genuinely aged blocks,
    // preserving the original compact delivered mask and actual_k identity.
    pub(crate) fn maintain_idle(&mut self,now:MonoNs)->Option<MonoNs>{
        if self.next_idle_deadline().is_some_and(|due|due<=now){
            let (before_count,before_bytes)=(self.blocks.len(),self.stored);
            self.retire(now);
            let count=before_count.saturating_sub(self.blocks.len());
            let bytes=before_bytes.saturating_sub(self.stored);
            self.capacity_report.idle_retired_blocks=self.capacity_report.idle_retired_blocks.saturating_add(count as u64);
            self.capacity_report.idle_reclaimed_bytes=self.capacity_report.idle_reclaimed_bytes.saturating_add(bytes as u64);
        }
        self.next_idle_deadline()
    }
    pub(crate) fn report_idle_stop(&self){
        eprintln!("H3284_FEC_IDLE_STOP generation={} role={} retired_blocks={} reclaimed_bytes={} remaining_active={} remaining_bytes={}",
            self.credential.generation,if self.credential.direction_s2c{"client"}else{"server"},
            self.capacity_report.idle_retired_blocks,self.capacity_report.idle_reclaimed_bytes,
            self.blocks.len(),self.stored);
    }
    pub(crate) fn stop(&mut self){
        if !self.stopped{self.report_idle_stop();}
        self.stopped=true;self.blocks.clear();self.retired.clear();
        self.touched_order.clear();self.stored=0;
    }
    fn retire_one(&mut self,id:u64,reason:u8){
        if let Some(block)=self.blocks.remove(&id){
            self.touched_order.remove(&(block.touched.0,id));
            self.stored=self.stored.saturating_sub(block.bytes);
            self.retired.insert(id,(block.delivered,block.actual_k));
            self.evicted=self.evicted.saturating_add(1);
            if self.capacity_report.recovery.enabled{
                // Observation at the existing retirement boundary only.
                // A wholly unseen block is unknowable; no change to delivery
                // or the live/retired cache. Index 15 is proof of full k=16.
                let k=block.actual_k.or(block.observed_k).or_else(||
                    (block.delivered&0x8000!=0).then_some(16));
                let report=&mut self.capacity_report.recovery;
                if let Some(k)=k{
                    let mask=u16::MAX>>(16-k);
                    let missing=u64::from((mask&!block.delivered).count_ones());
                    if reason==2{
                        if missing==0{report.pressure_complete+=1;}
                        else{report.pressure_incomplete+=1;}
                        if k==16{report.pressure_full_missing+=missing;}
                    }
                    if k==16{
                        report.full_blocks+=1;report.full_missing+=missing;
                        if reason!=0{report.non_age_full_missing+=missing;}
                    }else{
                        report.partial_blocks+=1;report.partial_symbols+=u64::from(k);
                        report.partial_missing+=missing;
                    }
                }else{
                    report.unknown_k_blocks+=1;
                    if reason==2{report.pressure_unknown+=1;}
                }
            }
            match reason{
                0=>self.capacity_report.evicted_age+=1,
                1=>self.capacity_report.evicted_reorder+=1,
                _=>self.capacity_report.evicted_pressure+=1,
            }
        }
    }
    fn retire(&mut self,now:MonoNs){
        let floor=self.highest_block.saturating_sub(BLOCK_REORDER_SPAN);
        // Both indices are ordered. Work proportional to actually expired
        // blocks, not to all cached blocks per one received packet.
        while let Some((&id,_))=self.retired.first_key_value(){
            if id>=floor{break}
            self.retired.pop_first();
        }
        while let Some((&id,_))=self.blocks.first_key_value(){
            if id>=floor{break}
            self.retire_one(id,1);
        }
        while let Some(&(touched,id))=self.touched_order.first(){
            if now.elapsed_since(MonoNs(touched))<=MAX_BLOCK_AGE_NS{break}
            self.retire_one(id,0);
        }
    }
    /// First delivery can occur from a systematic source before ANY prior
    /// block completes. An independent AEAD/replay bitmap is forbidden.
    pub(crate) fn consume(&mut self,scope:VerifiedReceiveEpoch,
        wire:&mut [u8],now:MonoNs)->Result<Vec<FirstDelivery>,ReceiveError>{
        self.consume_with_pn(scope,wire,now).map(|(_,deliveries)|deliveries)
    }
    /// The exact M3 AEAD+unique replay PN consumed for this DATA record.
    /// Only after this return may M2 native RX count it as received.
    /// Never infer record PN from untrusted outer header or application ID.
    pub(crate) fn consume_with_pn(&mut self,scope:VerifiedReceiveEpoch,
        wire:&mut [u8],now:MonoNs)
        ->Result<(u64,Vec<FirstDelivery>),ReceiveError>{
        if self.stopped{return Err(ReceiveError::Stopped)}
        if scope!=self.credential{return Err(ReceiveError::Authorization)}
        let rec=self.opener.as_mut().ok_or(ReceiveError::Authorization)?
            .open_unique_with_fec2_after_admission_in_place(wire)
            .map_err(|_|ReceiveError::ReplayOrAuthentication)?;
        let pn=rec.pn;
        let deliveries=self.accept_authenticated(scope,rec.kind,rec.payload,now)?;
        Ok((pn,deliveries))
    }
    /// Only callable from the original worker AFTER its single moved
    /// ReplayProtectedLaneRx has admitted AEAD and a unique PN. There is
    /// no independent decryptor, seq/PN acceptance or peer grant here.
    pub(crate) fn accept_authenticated(&mut self,scope:VerifiedReceiveEpoch,
        kind:u8,payload:&[u8],now:MonoNs)
        ->Result<Vec<FirstDelivery>,ReceiveError>{
        let mut output=Vec::new();
        self.accept_authenticated_into(scope,kind,payload,now,&mut output)?;
        Ok(output)
    }
    /// Reuse an owner's ready delivery vector without deferring any delivery.
    /// On every error, no partial delivery escapes (same as the owned return).
    pub(crate) fn accept_authenticated_into(&mut self,scope:VerifiedReceiveEpoch,
        kind:u8,payload:&[u8],now:MonoNs,output:&mut Vec<FirstDelivery>)
        ->Result<(),ReceiveError>{
        output.clear();
        let result=self.accept_authenticated_into_inner(scope,kind,payload,now,output);
        if result.is_err(){output.clear();}
        result
    }
    fn accept_authenticated_into_inner(&mut self,scope:VerifiedReceiveEpoch,
        kind:u8,payload:&[u8],now:MonoNs,output:&mut Vec<FirstDelivery>)
        ->Result<(),ReceiveError>{
        if self.stopped{return Err(ReceiveError::Stopped)}
        if scope!=self.credential{return Err(ReceiveError::Authorization)}
        let (id,index,kind,body,k)=match kind{
            2=>{
                let src=fec_v2::parse_source(payload,self.budget)
                    .map_err(|_|ReceiveError::Invalid)?;
                (src.block_id,src.source_index,2,src.frame,None)
            }
            3=>{
                let repair=fec_v2::parse_repair(payload,self.budget)
                    .map_err(|_|ReceiveError::Invalid)?;
                (repair.block_id,repair.parity_row,3,payload,
                    Some(repair.actual_k))
            }
            _=>return Err(ReceiveError::Invalid)
        };
        if id==0||id<self.highest_block.saturating_sub(BLOCK_REORDER_SPAN){
            return Err(ReceiveError::Invalid)
        }
        if !self.retired.contains_key(&id){
            self.highest_block=self.highest_block.max(id);
            self.retire(now);
        }
        // Retirement releases RS workspace, not first systematic delivery.
        // Keep the existing bounded identity's delivery mask and known k.
        // Also covers retirement triggered by this very receive turn.
        if let Some((delivered,actual_k))=self.retired.get_mut(&id){
            if kind==2 && *delivered & (1u16<<index)==0 &&
                !actual_k.is_some_and(|k|index>=k){
                *delivered|=1u16<<index;
                output.push(FirstDelivery{block_id:id,index,
                    recovered:false,frame:body.to_vec()});
                return Ok(())
            }
            self.capacity_report.invalid_retired+=1;
            return Err(ReceiveError::Invalid)
        }
        if !self.blocks.contains_key(&id)&&self.blocks.len()>=self.max_active{
            // Never allow old incomplete parity/source work to block a
            // freshly authenticated source. Evict ONE oldest
            // block; a completed group may be retired too.
            let oldest=self.touched_order.first().map(|(_,id)|*id)
                .ok_or(ReceiveError::Capacity)?;
            self.retire_one(oldest,2);
        }
        let old=self.blocks.get(&id);
        if old.is_some_and(|b|b.touched.0>now.0){return Err(ReceiveError::Invalid)}
        if body.len()>MAX_STORED_BYTES.saturating_sub(self.stored){
            self.capacity_report.refused_bytes+=1;
            return Err(ReceiveError::Capacity)
        }
        // Valid authenticated late repair of a fully delivered block has
        // no missing originals to recover. Avoid allocating/copying/parsing
        // all previously cached parity a second time. No replay shortcut:
        // the original per-lane unique AEAD/PN and Game logical ID were
        // already admitted before entering this function.
        if kind==3 {
            if let (Some(actual_k),Some(previous))=(k,self.blocks.get(&id)){
                if previous.actual_k.is_some_and(|old|old!=actual_k){
                    return Err(ReceiveError::ConflictingBlock)
                }
                if previous.sources.iter().take(actual_k as usize)
                    .all(Option::is_some){
                    self.capacity_report.late_complete_repair_skips+=1;
                    // The usual fast skip leaves actual_k unset. Record
                    // its consistent shape for measurement only; do not
                    // make it an input to packet acceptance.
                    if self.capacity_report.recovery.enabled&&
                        previous.sources.iter().skip(actual_k as usize).all(Option::is_none){
                        self.blocks.get_mut(&id).unwrap().observed_k=Some(actual_k);
                    }
                    return Ok(())
                }
            }
        }
        // Reject duplicate authenticated sources and parity BEFORE copying
        // their payload into the bounded FEC cache.
        if let Some(previous)=self.blocks.get(&id){
            if kind==2{
                let idx=index as usize;
                if previous.sources[idx].is_some()||
                    previous.delivered & (1u16<<idx)!=0||
                    previous.actual_k.is_some_and(|k|idx>=usize::from(k)){
                    return Err(ReceiveError::ConflictingBlock)
                }
            }else if previous.repairs[index as usize].is_some(){
                return Err(ReceiveError::ConflictingBlock)
            }
        }
        let body=body.to_vec();
        // Mirror the last-touch semantics even if this authenticated
        // unique-PN symbol later proves to conflict with an already
        // delivered source; no stale expiry-index entries are left behind.
        if let Some(old)=self.blocks.get(&id){
            self.touched_order.remove(&(old.touched.0,id));
        }
        let b=self.blocks.entry(id).or_insert_with(||LiveBlock::new(now));
        b.touched=now;
        self.touched_order.insert((now.0,id));
        if kind==2{
            let index=index as usize;
            if b.sources[index].is_some()||(b.delivered & (1u16<<index))!=0||
                b.actual_k.is_some_and(|k|index>=usize::from(k)){
                return Err(ReceiveError::ConflictingBlock)
            }
            // An authenticated source can be immediately returned to the
            // original LINK or IP candidate validator, without waiting for
            // parity or a previous block (first-arrival, no cross-block HOL).
            b.delivered|=1u16<<index;
            output.push(FirstDelivery{block_id:id,index:index as u8,
                recovered:false,frame:body.clone()});
            b.sources[index]=Some(body);
        }else{
            let Some(actual_k)=k else{return Err(ReceiveError::Invalid)};
            if b.actual_k.is_some_and(|old|old!=actual_k)||
                b.sources.iter().enumerate().any(|(i,s)|i>=actual_k as usize&&s.is_some())||
                b.repairs[index as usize].is_some(){
                return Err(ReceiveError::ConflictingBlock)
            }
            b.actual_k=Some(actual_k);
            b.repairs[index as usize]=Some(body);
            b.repair_count+=1;
        }
        let charge=if kind==2{b.sources[index as usize].as_ref().map_or(0,Vec::len)}
            else{b.repairs[index as usize].as_ref().map_or(0,Vec::len)};
        self.stored=self.stored.saturating_add(charge);
        b.bytes=b.bytes.saturating_add(charge);
        if let Some(k)=b.actual_k {
            // Source presence and delivered bits are published together.
            // No reference array or heap allocation until RS can run.
            let mask=u16::MAX>>(fec_v2::MAX_K-k as usize);
            let missing=(mask&!b.delivered).count_ones() as usize;
            if missing>0&&b.repair_count>=missing{
                let live:[Option<&[u8]>;fec_v2::MAX_K]=
                    std::array::from_fn(|i|b.sources[i].as_deref());
                // Row slots retain the old ascending row order and bytes.
                let repairs=b.repairs.iter().filter_map(Option::as_ref).map(|bytes|
                    fec_v2::parse_repair(bytes,self.budget)
                ).collect::<Result<Vec<_>,_>>().map_err(|_|ReceiveError::Codec)?;
                let (recovered,used)=self.rs.recover_missing(id,&live[..k as usize],&repairs,
                    self.budget,self.backend).map_err(|_|ReceiveError::Codec)?;
                match used{
                    BackendUsed::NativeIsaL=>self.capacity_report.backend_native_decodes+=1,
                    BackendUsed::Scalar=>self.capacity_report.backend_scalar_decodes+=1,
                }
                let recovered_bytes=recovered.iter()
                    .try_fold(0usize,|total,(_,frame)|total.checked_add(frame.len()))
                    .ok_or(ReceiveError::Capacity)?;
                if recovered_bytes>MAX_STORED_BYTES.saturating_sub(self.stored){
                    self.capacity_report.refused_bytes+=1;
                    return Err(ReceiveError::Capacity)
                }
                let recovered_count=recovered.len() as u64;
                for (i,frame) in recovered {
                    let bit=1u16<<i;
                    if b.delivered&bit!=0{return Err(ReceiveError::ConflictingBlock)}
                    b.delivered|=bit;
                    self.stored+=frame.len();
                    b.bytes+=frame.len();
                    b.sources[i as usize]=Some(frame.clone());
                    output.push(FirstDelivery{block_id:id,index:i,
                        recovered:true,frame});
                }
                if self.capacity_report.recovery.enabled{
                    let age=now.0.saturating_sub(b.first_seen.0);
                    let bucket=[1,2,4,8,16,32,64].iter().position(|&ms|age<=ms*1_000_000).unwrap_or(7);
                    self.capacity_report.recovery.recovered_symbols+=recovered_count;
                    self.capacity_report.recovery.decode_age_bins[bucket]+=recovered_count;
                }
            }
        }
        self.capacity_report.peak_active=self.capacity_report.peak_active
            .max(self.blocks.len() as u64);
        self.capacity_report.peak_stored_bytes=self.capacity_report.peak_stored_bytes
            .max(self.stored as u64);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wbd_codec::record_crypto::{LaneTxCrypto,DirectionKeys,RecordSuite};
    fn opened(suite:RecordSuite)->ReplayProtectedLaneRx{
        ReplayProtectedLaneRx::new_for_suite(keys(),1400,suite,
            ReplayWindowConfig{
                pn_per_second:20000,cache_horizon_ms:200,
                fec_horizon_ms:150,rtt_ms:100,
                metadata_budget_bytes:256*1024
            }).unwrap()
    }
    fn keys()->DirectionKeys{DirectionKeys{
        aead_key:[39;32],iv:[40;12],hp_key:[41;32]}}
    fn epoch()->VerifiedReceiveEpoch{VerifiedReceiveEpoch{
        generation:2,epoch:[10;16],negotiated_features:7,direction_s2c:true}}
    fn seal(tx:&mut LaneTxCrypto,kind:u8,payload:&[u8])->Vec<u8>{
        let mut wire=vec![0u8;1400];
        wire[14..14+payload.len()].copy_from_slice(payload);
        let (_,n)=tx.seal_fec2_after_admission_in_place(
            kind,&mut wire,payload.len(),0).unwrap();
        wire.truncate(n);wire
    }
    #[test]
    fn m0_fec2_live_rx_background_receiver_cannot_admit_without_original_opener(){
        let suite=RecordSuite::ChaCha20Poly1305;
        let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
        let mut blocks=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        let payload=fec_v2::source_owned(7,0,b"source",1369).unwrap();
        let mut wire=seal(&mut tx,2,&payload);
        assert_eq!(blocks.consume(epoch(),&mut wire,MonoNs(1)),
            Err(ReceiveError::Authorization));
        assert_eq!(blocks.accept_authenticated(
            VerifiedReceiveEpoch{epoch:[99;16],..epoch()},2,
            &payload,MonoNs(1)),Err(ReceiveError::Authorization));
        // This packet has NOT been AEAD opened: only an authentic worker
        // may call accept_authenticated; native API is module-private.
        let mut admitted=opened(suite);
        let actual=admitted.open_unique_with_fec2_after_admission_in_place(
            &mut wire).unwrap();
        let result=blocks.accept_authenticated(epoch(),actual.kind,
            actual.payload,MonoNs(2)).unwrap();
        assert_eq!(result.len(),1);
        assert_eq!(result[0].frame,b"source");
        blocks.stop();
        assert_eq!(blocks.accept_authenticated(epoch(),2,&payload,MonoNs(3)),
            Err(ReceiveError::Stopped));
    }
    #[test]
    fn m0_fec2_live_rx_late_fully_received_repair_skips_without_copy_or_decode(){
        // Two AEAD-distinct authenticated source records reach the TUN
        // candidate BEFORE a late but valid first parity row. This parity
        // can recover nothing; it must not allocate/cache or retry RS.
        let suite=RecordSuite::ChaCha20Poly1305;
        let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
        let mut rx=Fec2LiveRx::from_original_owner(
            epoch(),opened(suite),1400).unwrap();
        rx.capacity_report.recovery.enabled=true;
        let a=vec![0x55u8;128];
        let b=vec![0x66u8;128];
        for (i,frame) in [a.as_slice(),b.as_slice()].iter().enumerate(){
            let payload=fec_v2::source_owned(23,i as u8,frame,1369).unwrap();
            let mut wire=seal(&mut tx,2,&payload);
            let output=rx.consume(epoch(),&mut wire,MonoNs(10+i as u64)).unwrap();
            assert_eq!(output.len(),1);
            assert!(!output[0].recovered);
        }
        let before=rx.stored_bytes();
        let repair=Rs16::new().encode_owned(
            23,&[a.as_slice(),b.as_slice()],fec_v2::Profile::Maximum,
            0,1,1369,BackendChoice::Scalar
        ).unwrap().0.remove(0);
        let mut wire=seal(&mut tx,3,&repair);
        assert!(rx.consume(epoch(),&mut wire,MonoNs(13)).unwrap().is_empty());
        assert_eq!(rx.capacity_report().late_complete_repair_skips,1);
        assert_eq!(rx.capacity_report().backend_native_decodes,0);
        assert_eq!(rx.capacity_report().backend_scalar_decodes,0);
        assert_eq!(rx.stored_bytes(),before,"late parity must not be copied");
        assert_eq!(rx.active_blocks(),1);
        assert_eq!(rx.blocks[&23].actual_k,None,"observation is not input to acceptance");
        assert_eq!(rx.blocks[&23].observed_k,Some(2));
        // A separately authenticated later source still advances normally.
        let next=fec_v2::source_owned(24,0,&a,1369).unwrap();
        let mut next_wire=seal(&mut tx,2,&next);
        assert_eq!(rx.consume(epoch(),&mut next_wire,MonoNs(14)).unwrap().len(),1);
    }
    #[test]
    fn m0_fec2_live_rx_same_turn_age_retirement_cannot_redeliver_k1(){
        // Actual M3 AEAD accepts two DISTINCT legitimate record PNs.
        // The first systematic source is delivered at time 1; an old k1
        // parity arriving after the 150ms block lifetime MUST NOT revive
        // this already-delivered block, even if retirement occurs inside
        // the SAME accept_authenticated call, not on a prior packet.
        let suite=RecordSuite::ChaCha20Poly1305;
        let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
        let mut rx=Fec2LiveRx::from_original_owner(
            epoch(),opened(suite),1400).unwrap();
        let frame=vec![0x63u8;120];
        let source=fec_v2::source_owned(7,0,&frame,1369).unwrap();
        let repair=Rs16::new().encode_owned(
            7,&[frame.as_slice()],fec_v2::Profile::Maximum,
            0,1,1369,BackendChoice::Scalar
        ).unwrap().0.remove(0);
        let mut systematic=seal(&mut tx,2,&source);
        assert_eq!(rx.consume(epoch(),&mut systematic,MonoNs(1)).unwrap(),
            vec![FirstDelivery{block_id:7,index:0,recovered:false,
                frame:frame.clone()}]);
        let mut late_parity=seal(&mut tx,3,&repair);
        assert_eq!(rx.consume(epoch(),&mut late_parity,
            MonoNs(MAX_BLOCK_AGE_NS+3)),Err(ReceiveError::Invalid));
        assert_eq!(rx.evicted_blocks(),1);
        assert_eq!(rx.active_blocks(),0);
        // A later independent verified block remains free to deliver.
        let later=fec_v2::source_owned(8,0,&[0x42u8;120],1369).unwrap();
        let mut fresh=seal(&mut tx,2,&later);
        assert_eq!(rx.consume(epoch(),&mut fresh,
            MonoNs(MAX_BLOCK_AGE_NS+4)).unwrap().len(),1);
        rx.stop();
        assert_eq!(rx.stored_bytes(),0);
    }
    #[test]
    fn h3300_fec_rx_reuses_ready_delivery_storage_and_preserves_receipts(){
        let mut old=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        let mut reuse=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        let mut ready=Vec::with_capacity(fec_v2::MAX_K);
        let ptr=ready.as_ptr();
        let frames=[vec![0x11u8;128],vec![0x22u8;125],
                    vec![0x33u8;130],vec![0x44u8;127]];
        let refs=frames.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let source=|i:usize|fec_v2::source_owned(7,i as u8,&frames[i],1369).unwrap();
        let row=|r|Rs16::new().encode_owned(7,&refs,fec_v2::Profile::Maximum,
            r,1,1369,BackendChoice::Scalar).unwrap().0.remove(0);
        let inputs=[(2,source(0)),(2,source(2)),(2,source(2)),
                    (3,row(3)),(3,row(3)),(3,row(1)),(2,source(1)),(3,row(0))];
        for (i,(kind,payload)) in inputs.iter().enumerate(){
            let now=MonoNs(i as u64+1);
            let expected=old.accept_authenticated(epoch(),*kind,payload,now);
            let actual=reuse.accept_authenticated_into(epoch(),*kind,payload,now,&mut ready);
            match expected{
                Ok(deliveries)=>{assert_eq!(actual,Ok(()));assert_eq!(ready,deliveries);},
                Err(e)=>{assert_eq!(actual,Err(e));assert!(ready.is_empty());}
            }
            assert_eq!(ready.as_ptr(),ptr);
        }
        assert_eq!(reuse.blocks[&7].delivered,old.blocks[&7].delivered);
        assert_eq!(reuse.stored_bytes(),old.stored_bytes());
        let late=source(0);
        old.stop();reuse.stop();
        assert_eq!(reuse.accept_authenticated_into(epoch(),2,&late,MonoNs(99),&mut ready),
            Err(ReceiveError::Stopped));
        assert!(ready.is_empty());
        assert_eq!(ready.as_ptr(),ptr);
    }
    #[test]
    fn m0_fec2_live_rx_fixed_slots_noncontiguous_rows_recover_once(){
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        rx.capacity_report.recovery.enabled=true;
        let frames=[vec![0x11u8;128],vec![0x22u8;125],
                    vec![0x33u8;130],vec![0x44u8;127]];
        let refs=frames.iter().map(Vec::as_slice).collect::<Vec<_>>();
        for i in [0usize,2]{
            let src=fec_v2::source_owned(7,i as u8,&frames[i],1369).unwrap();
            let got=rx.accept_authenticated(epoch(),2,&src,MonoNs(1)).unwrap();
            assert_eq!(got[0].frame,frames[i]);
        }
        let row=|r|Rs16::new().encode_owned(7,&refs,fec_v2::Profile::Maximum,
            r,1,1369,BackendChoice::Scalar).unwrap().0.remove(0);
        let row3=row(3);
        assert!(rx.accept_authenticated(epoch(),3,&row3,MonoNs(2)).unwrap().is_empty());
        assert_eq!(rx.accept_authenticated(epoch(),3,&row3,MonoNs(3)),
            Err(ReceiveError::ConflictingBlock));
        let out=rx.accept_authenticated(epoch(),3,&row(1),MonoNs(4)).unwrap();
        assert_eq!(out.len(),2);
        assert!(out.iter().all(|v|v.recovered&&v.frame==frames[v.index as usize]));
        assert_eq!(rx.blocks[&7].delivered,0b1111);
        assert_eq!(rx.blocks[&7].repair_count,2);
        assert_eq!(rx.capacity_report().backend_scalar_decodes+
                   rx.capacity_report().backend_native_decodes,1);
        assert_eq!(rx.capacity_report().recovery.recovered_symbols,2);
        assert_eq!(rx.capacity_report().recovery.decode_age_bins,[2,0,0,0,0,0,0,0]);
        rx.retire_one(7,0);
        let r=rx.capacity_report().recovery;
        assert_eq!((r.partial_blocks,r.partial_symbols,r.partial_missing),(1,4,0));
        rx.stop();
    }
    #[test]
    fn m0_fec2_live_rx_retired_unseen_systematic_delivers_without_reopening(){
        let suite=RecordSuite::ChaCha20Poly1305;
        let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
        let mut rx=Fec2LiveRx::from_original_owner(
            epoch(),opened(suite),1400).unwrap();
        let frames=[vec![0x11u8;128],vec![0x22u8;128],vec![0x33u8;128]];
        let refs=frames.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let repair=Rs16::new().encode_owned(7,&refs,fec_v2::Profile::Maximum,
            0,1,1369,BackendChoice::Scalar).unwrap().0.remove(0);
        let source=|i:usize|fec_v2::source_owned(7,i as u8,&frames[i],1369).unwrap();
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&source(0)),
            MonoNs(1)).unwrap().len(),1);
        assert!(rx.consume(epoch(),&mut seal(&mut tx,3,&repair),
            MonoNs(2)).unwrap().is_empty());
        let late=MAX_BLOCK_AGE_NS+3;
        let out=rx.consume(epoch(),&mut seal(&mut tx,2,&source(1)),MonoNs(late)).unwrap();
        assert_eq!(out,vec![FirstDelivery{block_id:7,index:1,
            recovered:false,frame:frames[1].clone()}]);
        assert_eq!(rx.active_blocks(),0);
        assert_eq!(rx.stored_bytes(),0);
        assert_eq!(rx.evicted_blocks(),1);
        for i in [0,1]{
            assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&source(i)),
                MonoNs(late+1)),Err(ReceiveError::Invalid));
        }
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,3,&repair),
            MonoNs(late+2)),Err(ReceiveError::Invalid));
        let out=rx.consume(epoch(),&mut seal(&mut tx,2,&source(2)),
            MonoNs(late+3)).unwrap();
        assert_eq!(out[0].frame,frames[2]);
        assert_eq!(rx.active_blocks(),0);
        assert_eq!(rx.stored_bytes(),0);
        let invalid=fec_v2::source_owned(7,3,&frames[0],1369).unwrap();
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&invalid),
            MonoNs(late+4)),Err(ReceiveError::Invalid));
        rx.stop();
    }
    #[test]
    fn h3284_idle_expiry_keeps_exact_age_and_late_first_arrival(){
        let suite=RecordSuite::ChaCha20Poly1305;
        let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
        let mut rx=Fec2LiveRx::from_original_owner(epoch(),opened(suite),1400).unwrap();
        assert_eq!(rx.maintain_idle(MonoNs(0)),None);
        let frames=[vec![0x11u8;128],vec![0x22u8;128],vec![0x33u8;128]];
        let refs=frames.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let repair=Rs16::new().encode_owned(7,&refs,fec_v2::Profile::Maximum,
            0,1,1369,BackendChoice::Scalar).unwrap().0.remove(0);
        let source=|i:usize|fec_v2::source_owned(7,i as u8,&frames[i],1369).unwrap();
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&source(0)),MonoNs(1)).unwrap().len(),1);
        assert!(rx.consume(epoch(),&mut seal(&mut tx,3,&repair),MonoNs(2)).unwrap().is_empty());
        let bytes=rx.stored_bytes();
        assert!(bytes>0);
        let boundary=MonoNs(MAX_BLOCK_AGE_NS+2);
        let due=MonoNs(boundary.0+1);
        assert_eq!(rx.next_idle_deadline(),Some(due));
        assert_eq!(rx.maintain_idle(boundary),Some(due));
        assert_eq!(rx.stored_bytes(),bytes);
        // No incoming symbol was needed to retire actual allocated payload.
        assert_eq!(rx.maintain_idle(due),None);
        assert_eq!(rx.stored_bytes(),0);
        assert_eq!(rx.active_blocks(),0);
        assert_eq!(rx.retired[&7],(1,Some(3)));
        assert_eq!(rx.capacity_report().idle_retired_blocks,1);
        assert_eq!(rx.capacity_report().idle_reclaimed_bytes,bytes as u64);
        assert_eq!(rx.maintain_idle(MonoNs(due.0+1_000_000)),None);
        let out=rx.consume(epoch(),&mut seal(&mut tx,2,&source(1)),MonoNs(due.0+1)).unwrap();
        assert_eq!(out,vec![FirstDelivery{block_id:7,index:1,recovered:false,frame:frames[1].clone()}]);
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&source(0)),MonoNs(due.0+2)),Err(ReceiveError::Invalid));
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,3,&repair),MonoNs(due.0+3)),Err(ReceiveError::Invalid));
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&source(2)),MonoNs(due.0+4)).unwrap()[0].frame,frames[2]);
        let invalid=fec_v2::source_owned(7,3,&frames[0],1369).unwrap();
        assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&invalid),MonoNs(due.0+5)),Err(ReceiveError::Invalid));
        assert_eq!(rx.next_idle_deadline(),None);
        // A fresh block re-arms the one-shot wait; Stop clears it.
        let fresh=fec_v2::source_owned(8,0,&frames[0],1369).unwrap();
        let at=MonoNs(due.0+6);
        rx.consume(epoch(),&mut seal(&mut tx,2,&fresh),at).unwrap();
        assert_eq!(rx.next_idle_deadline(),Some(MonoNs(at.0+MAX_BLOCK_AGE_NS+1)));
        rx.stop();
        assert_eq!(rx.maintain_idle(MonoNs(u64::MAX)),None);
        assert_eq!(rx.stored_bytes(),0);
    }
    #[test]
    fn h3284_idle_expiry_preserves_freshly_touched_block(){
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        let frame=|id,i|fec_v2::source_owned(id,i,&[0x42;128],1369).unwrap();
        rx.accept_authenticated(epoch(),2,&frame(1,0),MonoNs(10)).unwrap();
        rx.accept_authenticated(epoch(),2,&frame(2,0),MonoNs(20)).unwrap();
        rx.accept_authenticated(epoch(),2,&frame(1,1),MonoNs(30)).unwrap();
        let due=MonoNs(MAX_BLOCK_AGE_NS+21);
        assert_eq!(rx.next_idle_deadline(),Some(due));
        assert_eq!(rx.maintain_idle(due),Some(MonoNs(MAX_BLOCK_AGE_NS+31)));
        assert!(!rx.blocks.contains_key(&2));
        assert!(rx.blocks.contains_key(&1));
        assert_eq!(rx.maintain_idle(MonoNs(MAX_BLOCK_AGE_NS+31)),None);
        assert_eq!(rx.stored_bytes(),0);
        assert_eq!(rx.capacity_report().idle_retired_blocks,2);
    }
    #[test]
    fn h3140_observation_counts_only_known_shapes_and_existing_retirement(){
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        rx.capacity_report.recovery.enabled=true;
        let mut full=LiveBlock::new(MonoNs(1));
        full.actual_k=Some(16);
        full.delivered=0x7fff;
        let mut unknown=LiveBlock::new(MonoNs(2));
        unknown.delivered=1;
        let mut partial=LiveBlock::new(MonoNs(3));
        partial.observed_k=Some(3);
        partial.delivered=0b101;
        rx.blocks.insert(1,full);rx.blocks.insert(2,unknown);rx.blocks.insert(3,partial);
        assert_eq!(rx.capacity_report().recovery.active_at_snapshot,3);
        rx.retire_one(1,2);rx.retire_one(2,0);rx.retire_one(3,0);
        let r=rx.capacity_report().recovery;
        assert_eq!((r.full_blocks,r.full_missing,r.non_age_full_missing),(1,1,1));
        assert_eq!((r.unknown_k_blocks,r.partial_blocks,r.partial_symbols,r.partial_missing),(1,1,3,1));
        assert_eq!(r.active_at_snapshot,0);
        assert_eq!(rx.retired.get(&1),Some(&(0x7fff,Some(16))));
        assert_eq!(rx.retired.get(&3),Some(&(0b101,None)));
    }
    #[test]
    fn m0_fec2_350mbps_bounded_touch_index_retirement_no_full_scan(){
        // Capacity derived from W15 100Mbps 96/96 pressure at 150ms:
        // 640 live blocks admit the >=~385 extrapolated 350Mbps window.
        // All 450 independent distinct blocks are incomplete, so there
        // is no premature complete-block retirement, no pressure or HOL.
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        for id in 1..=450u64{
            let frame=fec_v2::source_owned(id,0,&[id as u8;1287],1369).unwrap();
            let r=rx.accept_authenticated(epoch(),2,&frame,MonoNs(id*1000)).unwrap();
            assert_eq!(r.len(),1);
            assert!(!r[0].recovered);
        }
        assert_eq!(rx.active_blocks(),450);
        assert_eq!(rx.touched_order.len(),450);
        assert_eq!(rx.capacity_report().evicted_pressure,0);
        assert_eq!(rx.capacity_report().evicted_reorder,0);
        assert_eq!(rx.capacity_report().evicted_age,0);
        assert!(rx.stored_bytes()<=MAX_STORED_BYTES);
        // Refresh a block without copying the entire metadata table.
        let more=fec_v2::source_owned(1,1,&[0x42;1287],1369).unwrap();
        assert_eq!(rx.accept_authenticated(epoch(),2,&more,MonoNs(1_000_000))
            .unwrap().len(),1);
        assert_eq!(rx.touched_order.len(),rx.blocks.len());
        // Expire all OTHER blocks; the last refreshed record stays live.
        let recent=fec_v2::source_owned(451,0,&[0x31;1287],1369).unwrap();
        let now=MonoNs(MAX_BLOCK_AGE_NS+600_000);
        assert_eq!(rx.accept_authenticated(epoch(),2,&recent,now).unwrap().len(),1);
        assert_eq!(rx.capacity_report().evicted_age,449);
        assert_eq!(rx.active_blocks(),2);
        assert_eq!(rx.touched_order.len(),2);
        assert_eq!(rx.blocks.len(),2);
        rx.stop();
        assert_eq!(rx.stored_bytes(),0);
        assert!(rx.touched_order.is_empty());
    }
    #[test]
    fn m0_fec2_live_rx_old_incomplete_blocks_cannot_head_of_line_fresh(){
        let suite=RecordSuite::ChaCha20Poly1305;
        let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
        let mut rx=Fec2LiveRx::from_original_owner(
            epoch(),opened(suite),1400).unwrap();
        for id in 1..=MAX_ACTIVE as u64+1{
            // Every block is deliberately incomplete. A busy old block
            // cannot force an authenticated new source to wait.
            let src=fec_v2::source_owned(id,0,&[id as u8;32],1369).unwrap();
            let mut wire=seal(&mut tx,2,&src);
            let out=rx.consume(epoch(),&mut wire,MonoNs(id)).unwrap();
            assert_eq!(out.len(),1);
            assert_eq!(out[0].block_id,id);
        }
        assert_eq!(rx.active_blocks(),MAX_ACTIVE);
        assert_eq!(rx.capacity_report().evicted_pressure,1);
        assert_eq!(rx.evicted_blocks(),1);
        assert!(rx.stored_bytes()<=MAX_STORED_BYTES);
        // Even a distinct authenticated PN with the same retired block
        // identity MUST NOT redeliver the evicted source.
        let prior=fec_v2::source_owned(1,0,&[99u8;32],1369).unwrap();
        let mut late=seal(&mut tx,2,&prior);
        assert_eq!(rx.consume(epoch(),&mut late,MonoNs(34)),
            Err(ReceiveError::Invalid));
        rx.stop();assert_eq!(rx.stored_bytes(),0);
    }
    #[test]
    fn m0_fec2_highrate_maximum_iid_missing_sources_recover_and_reclaim(){
        // ~56 full k16 groups at 50Mbps/150ms used to exceed MAX_ACTIVE=32.
        // Deliver eleven real first sources and five timely independent
        // Maximum parity rows; all five missing must be recovered. This
        // tests live RX cardinality, memory and late duplicate suppression,
        // not an invented sender or a simulated TUN-success receipt.
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        let codec=Rs16::new();
        let mut delivered=0usize;
        let mut recovered=0usize;
        for block_id in 1..=56u64 {
            let frames=(0..16usize).map(|i|vec![(i as u8)^block_id as u8;1287])
                .collect::<Vec<_>>();
            let refs=frames.iter().map(Vec::as_slice).collect::<Vec<_>>();
            for i in 0..16usize {
                if [0,3,6,9,12].contains(&i){continue}
                let source=fec_v2::source_owned(block_id,i as u8,&frames[i],1369).unwrap();
                let out=rx.accept_authenticated(epoch(),2,&source,
                    MonoNs(block_id*1_000_000)).unwrap();
                delivered+=out.len();
            }
            // Live M4 parity policy batches at most MAX_BATCH_ROWS=4.
            // Five genuine rows therefore require two bounded polls.
            let mut parity=codec.encode_owned(block_id,&refs,
                fec_v2::Profile::Maximum,0,4,1369,BackendChoice::Scalar)
                .unwrap().0;
            parity.extend(codec.encode_owned(block_id,&refs,
                fec_v2::Profile::Maximum,4,1,1369,BackendChoice::Scalar)
                .unwrap().0);
            assert_eq!(parity.len(),5);
            for row in &parity{
                let out=rx.accept_authenticated(epoch(),3,row,
                    MonoNs(block_id*1_000_000+400)).unwrap();
                for recovered_source in &out{
                    assert!(recovered_source.recovered);
                    assert_eq!(recovered_source.frame,
                        frames[recovered_source.index as usize]);
                }
                recovered+=out.len();
            }
            assert!(rx.active_blocks()<=MAX_ACTIVE);
            assert!(rx.stored_bytes()<=MAX_STORED_BYTES);
        }
        assert_eq!(delivered,56*11);
        assert_eq!(recovered,56*5);
        assert_eq!(rx.active_blocks(),56);
        assert!(rx.stored_bytes()>0);
        assert_eq!(rx.capacity_report().evicted_pressure,0);
        assert_eq!(rx.capacity_report().refused_bytes,0);
        let duplicate=fec_v2::source_owned(56,0,&frames_for_late(),1369).unwrap();
        assert_eq!(rx.accept_authenticated(epoch(),2,&duplicate,MonoNs(57_000_000)),
            Err(ReceiveError::ConflictingBlock));
        rx.stop();
    }
    fn frames_for_late()->Vec<u8>{vec![0u8;1287]}
    #[test]
    fn m0_fec2_live_rx_interleaved_four_blocks_3_ciphers_no_hol_and_stop(){
        for suite in [RecordSuite::ChaCha20Poly1305,
                RecordSuite::Aes128Gcm,RecordSuite::Aes256Gcm]{
            let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
            let mut rx=Fec2LiveRx::from_original_owner(epoch(),opened(suite),1400).unwrap();
            assert_eq!(Fec2LiveRx::from_original_owner(VerifiedReceiveEpoch{
                negotiated_features:3,..epoch()},opened(suite),1400)
                .err(),Some(ReceiveError::Authorization));
            let codec=Rs16::new();
            let mut queued=Vec::new();
            for id in 1..=4u64{
                let first=vec![id as u8;100];
                let second=vec![(id as u8)+9;100];
                let src=fec_v2::source_owned(id,0,&first,1369).unwrap();
                let repaired=codec.encode_owned(id,&[&first,&second],
                    fec_v2::Profile::Mild,0,1,1369,BackendChoice::Scalar)
                    .unwrap().0.remove(0);
                let mut ciphertext=seal(&mut tx,2,&src);
                let original=ciphertext.clone();
                let delivery=rx.consume(epoch(),&mut ciphertext,MonoNs(id*1_000)).unwrap();
                assert_eq!(delivery,vec![FirstDelivery{block_id:id,index:0,
                    recovered:false,frame:first}]);
                let mut again=original;
                assert_eq!(rx.consume(epoch(),&mut again,MonoNs(id*1_001)),
                    Err(ReceiveError::ReplayOrAuthentication));
                queued.push((id,second,seal(&mut tx,3,&repaired)));
            }
            assert_eq!(rx.active_blocks(),4);
            let mut recovered=0;
            for (id,second,mut parity) in queued.into_iter().rev(){
                let out=rx.consume(epoch(),&mut parity,MonoNs(20_000+id)).unwrap();
                assert_eq!(out,vec![FirstDelivery{block_id:id,index:1,
                    recovered:true,frame:second}]);
                recovered+=1;
            }
            assert_eq!(recovered,4);
            assert!(rx.stored_bytes()>0);
            assert_eq!(rx.active_blocks(),4);
            rx.stop();assert_eq!(rx.active_blocks(),0);
            assert_eq!(rx.stored_bytes(),0);
            assert_eq!(rx.consume(epoch(),&mut vec![0u8;40],MonoNs(30_000)),
                Err(ReceiveError::Stopped));
        }
    }

    #[test]
    fn h3146_count_only_preserves_late_repair_and_single_delivery(){
        let frames=[vec![0x21;128],vec![0x43;128]];
        let refs=frames.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let first=fec_v2::source_owned(1,0,&frames[0],1369).unwrap();
        let second=fec_v2::source_owned(1,1,&frames[1],1369).unwrap();
        let parity=Rs16::new().encode_owned(1,&refs,fec_v2::Profile::Balanced,
            0,1,1369,BackendChoice::Scalar).unwrap().0.remove(0);
        for expanded in [false,true]{
            let suite=RecordSuite::ChaCha20Poly1305;
            let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
            let mut rx=Fec2LiveRx::from_original_owner(epoch(),opened(suite),1400).unwrap();
            rx.capacity_report.recovery.enabled=true;
            if !expanded{rx.use_original_active_trial();}
            let limit=if expanded{896}else{640};
            assert_eq!(rx.capacity_report().active_limit,limit as u64);
            assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&first),MonoNs(1)).unwrap()[0].frame,frames[0]);
            for id in 2..=701u64{
                let src=fec_v2::source_owned(id,0,&[0x55;32],1369).unwrap();
                assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&src),MonoNs(id)).unwrap().len(),1);
            }
            assert_eq!(rx.active_blocks(),701.min(limit));
            assert_eq!(rx.capacity_report().evicted_pressure,701u64.saturating_sub(limit as u64));
            let result=rx.consume(epoch(),&mut seal(&mut tx,3,&parity),MonoNs(702));
            if expanded{
                let out=result.unwrap();assert_eq!(out.len(),1);
                assert!(out[0].recovered);assert_eq!(out[0].frame,frames[1]);
            }else{
                assert_eq!(result,Err(ReceiveError::Invalid));
                let out=rx.consume(epoch(),&mut seal(&mut tx,2,&second),MonoNs(703)).unwrap();
                assert_eq!(out.len(),1);assert_eq!(out[0].frame,frames[1]);assert!(!out[0].recovered);
            }
            assert!(rx.consume(epoch(),&mut seal(&mut tx,2,&second),MonoNs(704)).is_err());
            // The count does not extend the old block-ID or age limits.
            let later=fec_v2::source_owned(2048,0,b"later",1369).unwrap();
            assert_eq!(rx.consume(epoch(),&mut seal(&mut tx,2,&later),MonoNs(150_001_000)).unwrap().len(),1);
            assert_eq!(rx.active_blocks(),1);
            assert!(rx.consume(epoch(),&mut seal(&mut tx,2,&first),MonoNs(150_001_001)).is_err());
            assert!(rx.stored_bytes()<=MAX_STORED_BYTES);
            rx.stop();assert_eq!(rx.active_blocks(),0);
        }
    }

    #[test]
    fn h3146_pressure_counters_distinguish_complete_incomplete_and_unknown(){
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        rx.capacity_report.recovery.enabled=true;
        for (id,k,delivered) in [(1,Some(16),u16::MAX),(2,Some(16),0x7fff),(3,None,1)]{
            let mut b=LiveBlock::new(MonoNs(id));
            b.actual_k=k;b.delivered=delivered;rx.blocks.insert(id,b);
            rx.retire_one(id,2);
        }
        let cap=rx.capacity_report();
        assert_eq!(cap.evicted_pressure,3);
        let r=cap.recovery;
        assert_eq!((r.pressure_complete,r.pressure_incomplete,r.pressure_unknown,r.pressure_full_missing),(1,1,1,1));
    }

}
