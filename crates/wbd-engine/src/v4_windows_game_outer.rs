//! Original Game2/4 lanes use the SAME Normal outer-repair primitives:
//! original frozen ciphertext, OuterAckIndex, ReceiptState, process-global
//! v3 repair grant, preflight and exact NPF M4 settlement. Never reseal a PN.
use super::*;
use std::collections::VecDeque;
use wbd_types::{LaneKey,TunnelKey,SeqOffset,BufferKey};
use wbd_types::buffer_contract::{BufferOrigin,FrozenMetadata,FrozenRecordHandle};
use wbd_recovery::outer_ack::SackRange32;
use wbd_recovery::{ReceiptState,ReceiptConfig,OuterAckIndex,RepairCandidate,
    RepairSendResult,ReceiptRouteScope,BudgetDirection,WireDirection,
    RepairBudgetConfig,GrantLease,GlobalReservationId,reserve_frozen_submission,
    complete_driver_prefix,DriverPrefixObservation,BatchSuffixEvidence};
use wbd_recovery::{GlobalRepairError,BudgetError};
use wbd_types::{MonoNs,RecordPn};
use std::sync::Arc;

// Normal's original frozen-receipt/ACK index only when a real optional
// shadow can be retained. The old dense index wasted tree work on
// first sends that were never eligible for a cosmetic copy.
// Use Normal's single mixed PN/lane 1/2 eligibility in OFF and fixed FEC.

/// GameAdapter owns the distinct original-Go-TLS-derived AEAD/PN, not Normal
/// M1's key. After real NPF firstsend, this bounded immutable snapshot
/// satisfies Normal's exact FrozenRecordHandle interface without re-sealing.
#[derive(Clone)]
struct GameFrozen{
    wire:Arc<[u8]>,meta:FrozenMetadata,origin:BufferOrigin,
}
impl FrozenRecordHandle for GameFrozen{
    fn origin(&self)->BufferOrigin{self.origin}
    fn metadata(&self)->FrozenMetadata{self.meta}
    fn bytes(&self)->&[u8]{&self.wire}
}
struct RepairHold{
    candidate:RepairCandidate<GameFrozen>,
    lease:GrantLease,reservation:GlobalReservationId,
}
struct GameOuterLane{
    lane:LaneKey,direction:BudgetDirection,route:ReceiptRouteScope,
    ack:OuterAckIndex,shadow:ReceiptState<GameFrozen>,
    ready:VecDeque<RepairCandidate<GameFrozen>>,
    held:Option<RepairHold>,retry_after_ns:Option<u64>,
}
pub(super) struct GameRepair{
    pub index:usize,pub seq:u32,pub pn:u64,pub wire:Arc<[u8]>,
}
pub(super) struct GameOuter{
    lanes:Vec<GameOuterLane>,epoch:[u8;16],
    // GameFEC uses Normal's full first-copy ACK/ReceiptState/M2 path
    // plus classic bounded PTO fallback; same original ciphertext/PN/seq.
    // Keep the single-repair hard expiry and per-lane rate cap.
    pub(super) repair_enabled:bool,
    fec_sparse:bool,fec_seen:Vec<u64>,fec_copied:u64,
    // Original NPF successful first-copy and repair wire bytes (Ethernet+
    // IP+TCP+ciphertext). All siblings and replacements use the same
    // authenticated address family; the frame overhead is 54 or 74 bytes.
    record_offset:usize,
    first_record_wire_bytes:u64,copy_record_wire_bytes:u64,
}
impl GameOuter{
    pub(super) fn new(cfg:&WbdWinGameNativeAttachV3,
        lanes:&[LaneConfig])->Result<Self,i32>{
        // ONLY AFTER native_game_group has checked every original cold
        // TLS lane, owner handle, epoch, Wintun lease and kernel capture.
        let generation=(cfg.group>>32) as u32;
        if generation==0{return Err(INVALID)}
        // FEC presentation retransmission is NOT a second logical DATA,
        // a decode retry, nor authenticated feedback. It uses Normal's
        // validated cumulative ACK/immutable shadow, Normal PTO and
        // global driver settlement. Performance tuning is deferred.
        let fec_sparse=cfg.fec==1;
        let repair_enabled=cfg.disable_outer_repair==0;
        let mut owner=Self{lanes:Vec::with_capacity(lanes.len()),
            epoch:cfg.first.epoch,repair_enabled,fec_sparse,
            record_offset:carrier::record_offset(&lanes.first().ok_or(INVALID)?.flow),
            fec_seen:vec![0;lanes.len()],fec_copied:0,
            first_record_wire_bytes:0,copy_record_wire_bytes:0};
        for (index,entry) in lanes.iter().enumerate(){
            owner.lanes.push(Self::build_lane(index,generation,cfg.first.epoch,
                cfg.first.path_mtu,entry.tx_seq,repair_enabled)?);
        }
        Ok(owner)
    }
    fn build_lane(index:usize,generation:u32,epoch:[u8;16],path_mtu:u32,
        tx_seq:u32,repair_enabled:bool)->Result<GameOuterLane,i32>{
            // Each independent Game TCP sequence stream needs its OWN
            // Normal budget direction. No collision with the group crypto
            // tunnel or other Normal/Fixed account; global hard cap SHARED.
            let tunnel=TunnelKey{
                slot:0x474d_0000|(index as u32+1),generation
            };
            let lane=LaneKey{tunnel,slot:index as u32+1,generation};
            let dir=BudgetDirection{tunnel,direction:WireDirection::ClientToServer};
            let all=(RecordPn(0),RecordPn(u64::MAX));
            let route=ReceiptRouteScope::checked(lane,lane,
                WireDirection::ClientToServer,epoch,all,all)
                .map_err(|_|BAD_STAGE)?;
            let mut shadow=ReceiptState::new(lane,ReceiptConfig{
                max_shadow_entries:MAX_M2_FIXED_FROZEN,
                pto_ns:810_000_000,
                reorder_window_ns:20_000_000,
            }).map_err(|_|BAD_STAGE)?;
            shadow.enable_adaptive_timing(600_000_000,50_000_000)
                .map_err(|_|BAD_STAGE)?;
            // H813 genuine 10%-loss Windows GameFEC had 263 expired
            // shadows and ZERO candidates: sparse ACK-head matching with
            // v3 gap-only mode had no dependable retransmit wake. Use the
            // SAME Normal receipt/810ms adaptive PTO when FEC is enabled;
            // Game/off continues its existing v3 ACK-only path.
            // Game OFF and fixed6 both follow Normal's true-gap-only
            // cosmetic policy: no healthy 810ms DATA PTO.
            shadow.enable_opportunistic_v3().map_err(|_|BAD_STAGE)?;
            let ack=OuterAckIndex::new(lane,epoch,
                u64::from(tx_seq),MAX_M2_FIXED_FROZEN)
                .map_err(|_|BAD_STAGE)?;
            if repair_enabled {
                let now=m2_clock();
                let mut g=m2_global().lock().map_err(|_|BAD_STAGE)?;
                g.register(dir,RepairBudgetConfig{
                    // Native Game path_mtu is already a full IP ceiling.
                    outer_mtu:u64::from(path_mtu)+carrier::L2 as u64,
                    max_repair_bytes_per_epoch:7_000_000,
                    max_pending_reservations:256,
                    max_pending_bytes:524_288,
                    io_timeout_ns:100_000_000,
                },now).map_err(|_|BAD_STAGE)?;
                if g.enable_opportunistic_v3(dir).is_err()||
                    g.bind_receipt_route(dir,route,now).is_err(){
                    let _=g.retire_tunnel(tunnel,now);
                    return Err(BAD_STAGE)
                }
            }
            Ok(GameOuterLane{
                lane,direction:dir,route,ack,shadow,
                ready:VecDeque::new(),held:None,retry_after_ns:None,
            })
    }
    /// A new physical tuple starts its own PN/SEQ/repair scope. Old frozen
    /// ciphertext must never be transmitted with the candidate tuple.
    /// Call at the existing TX work boundary after settling driver prefix;
    /// no old repair reservation can remain held across promotion.
    pub(super) fn replace_lane(&mut self,index:usize,new_generation:u32,
        path_mtu:u32,tx_seq:u32)->Result<(),i32>{
        let old=self.lanes.get(index).ok_or(INVALID)?;
        if new_generation==0||new_generation==old.lane.generation||old.held.is_some(){
            return Err(BAD_STAGE)
        }
        let next=Self::build_lane(index,new_generation,self.epoch,path_mtu,tx_seq,self.repair_enabled)?;
        if self.repair_enabled{
            let now=m2_clock();
            let mut global=m2_global().lock().map_err(|_|BAD_STAGE)?;
            let _=global.retire_tunnel(old.lane.tunnel,now);
        }
        // Keep cumulative group byte accounting and all sibling scopes.
        // The old ready/shadow queues leave with the retired TX authority.
        self.lanes[index]=next;
        Ok(())
    }
    pub(super) fn on_firstsend(&mut self,index:usize,pn:u64,seq:u32,
        wire:&[u8])->Result<(),i32>{
        // Both Game OFF and fixed6 share Normal's cheap 1/2 sample.
        // ALL real first copies still count towards F further below.
        let seen=self.fec_seen.get_mut(index).ok_or(INVALID)?;
        *seen=seen.wrapping_add(1);
        let m=self.lanes.get_mut(index).ok_or(INVALID)?;
        let high=m.ack.highest_sent_end();
        let delta=seq.wrapping_sub(high as u32) as i32;
        // Only the exact next original TCP sequence. An old/overlapped
        // carrier cannot become repair-eligible or spend new first credit.
        if delta!=0{return Err(BAD_STAGE)}
        if !self.repair_enabled{
            // Preserve exact FakeTCP sequence without M2 shadow/index,
            // optional global repair-credit lock or ciphertext Arc copy.
            return m.ack.advance_untracked(high,wire.len() as u32)
                .map_err(|_|BAD_STAGE)
        }
        let now=m2_clock();
        let sampled=win_v3_admit_shadow(pn,m.lane,now);
        let bytes=wire.len().checked_add(self.record_offset).ok_or(INVALID)? as u64;
        // ALL successful original first copies count toward F, even
        // unselected FEC samples; the shared R/F cap cannot be diluted.
        m2_global().lock().map_err(|_|BAD_STAGE)?
            .on_fresh_accepted(m.direction,bytes,now).map_err(|_|BAD_STAGE)?;
        self.first_record_wire_bytes=self.first_record_wire_bytes
            .saturating_add(bytes);
        // No BTree node unless the original frozen snapshot is both
        // sampled and admitted. Guard optional CPU before tree mutation.
        if !sampled||m.shadow.outstanding()>=MAX_M2_FIXED_FROZEN{
            m.ack.advance_untracked(high,wire.len() as u32)
                .map_err(|_|BAD_STAGE)?;
            return Ok(())
        }
        if !m.ack.on_definitely_sent(RecordPn(pn),high,
            wire.len() as u32,now).map_err(|_|BAD_STAGE)?{
            return Ok(())
        }
        let frozen=GameFrozen{
            wire:Arc::from(wire),
            meta:FrozenMetadata{
                lane:m.lane,seq:SeqOffset(high),pn:RecordPn(pn),
                carrier_snapshot:0,
            },
            origin:BufferOrigin{
                owner_arena:m.lane.tunnel.slot,
                key:BufferKey{slot:pn as u32,generation:(pn>>32) as u32},
            },
        };
        let _=m.shadow.on_sent_adaptive_with_floor(
            frozen,now,WIN_NORMAL_M2_MIN_RETAIN_NS);
        Ok(())
    }
    // Game Health is an original authenticated kind0 record with its OWN
    // PN and TCP sequence bytes. It advances the exact outbound sequence
    // ledger but NEVER enters the DATA repair shadow or first-send F.
    pub(super) fn on_health_copy(&mut self,index:usize,pn:u64,
        seq:u32,wire_len:usize)->Result<(),i32>{
        let m=self.lanes.get_mut(index).ok_or(INVALID)?;
        let high=m.ack.highest_sent_end();
        if seq!=high as u32 || wire_len==0{return Err(BAD_STAGE)}
        // Authenticated Health advances the original TCP sequence only;
        // never index it as repairable DATA in either Game mode.
        let _=pn;
        m.ack.advance_untracked(high,wire_len as u32)
            .map_err(|_|BAD_STAGE)
    }
    pub(super) fn on_hint(&mut self,index:usize,ack:u32,
        sacks:&[SackRange32])->bool{
        // Untrusted ACK can only nominate a Normal M2 shadow; an FEC
        // candidate must begin at the exact first missing TCP byte. Full
        // first-copy indexing makes such gaps observable. No FEC credit.
        if !self.repair_enabled{return false}
        let Some(m)=self.lanes.get_mut(index)else{return false};
        let now=m2_clock();
        let Ok(update)=m.ack.on_feedback(
            m.lane,self.epoch,ack,sacks,now,20_000_000)else{return false};
        for pn in update.retired{let _=m.shadow.discard_outer_ack_hint(pn);}
        let mut work=false;
        // Normal permits SACK-proven gaps even if cumulative ACK points
        // to a skipped sample; the index itself guards cumulative hints.
        for pn in update.gap_candidates{
            work|=m.shadow.on_outer_gap_hint(pn,now);
        }
        work
    }
    pub(super) fn prepare(&mut self,active:&[bool])
        ->Result<Option<GameRepair>,i32>{
        if !self.repair_enabled{return Ok(None)}
        let now=m2_clock();
        for (index,m) in self.lanes.iter_mut().enumerate(){
            if !active[index]||m.held.is_some()||
                m.retry_after_ns.is_some_and(|at|at>now.0){continue}
            m.retry_after_ns=None;
            if m.ready.is_empty(){m.ready.extend(m.shadow.on_timer(now).candidates);}
            while let Some(candidate)=m.ready.pop_front(){
                if !m.shadow.preflight(&candidate,now){continue}
                if !win_v3_send_pps_permit(now){
                    let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
                    continue
                }
                let wire=candidate.frozen().bytes();
                if wire.is_empty()||wire.len()>1536{
                    let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
                    continue
                }
                let bytes=wire.len() as u64+self.record_offset as u64;
                let mut g=m2_global().lock().map_err(|_|BAD_STAGE)?;
                let lease=match g.grant(m.direction,bytes,40_000_000,now){
                    Ok(v)=>v,Err(_)=>{
                        let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
                        continue
                    }
                };
                let submission=reserve_frozen_submission(
                    &mut g,lease,m.route,&m.shadow,&candidate,bytes,now);
                let reservation=match submission{
                    Ok(v) if v.driver.metadata==candidate.frozen().metadata()
                        && v.driver.wire.as_ptr()==wire.as_ptr()=>v.reservation_id,
                    Err(GlobalRepairError::Local(BudgetError::BurstPaced))=>{
                        let _=g.revoke(lease,now);
                        m.retry_after_ns=Some(now.0.saturating_add(5_000_000));
                        m.ready.push_front(candidate);
                        return Ok(None)
                    },
                    _=>{
                        let _=g.revoke(lease,now);
                        let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
                        continue
                    }
                };
                let result=GameRepair{
                    index,seq:candidate.frozen().metadata().seq.0 as u32,
                    pn:candidate.pn().0,wire:Arc::clone(&candidate.frozen().wire),
                };
                m.held=Some(RepairHold{candidate,lease,reservation});
                return Ok(Some(result))
            }
        }
        Ok(None)
    }
    pub(super) fn complete(&mut self,index:usize,pn:u64,sent:u32)
        ->Result<(),i32>{
        if sent>2{return Err(INVALID)}
        let m=self.lanes.get_mut(index).ok_or(INVALID)?;
        let held=m.held.take().ok_or(BAD_STAGE)?;
        if held.candidate.pn()!=RecordPn(pn){
            m.held=Some(held);return Err(INVALID)
        }
        let now=m2_clock();
        let observation=DriverPrefixObservation::checked(
            1,usize::from(sent==1),if sent==1{None}else{Some(0)},
            BatchSuffixEvidence::Unproven
        ).map_err(|_|BAD_STAGE)?;
        let mut g=m2_global().lock().map_err(|_|BAD_STAGE)?;
        let settled=complete_driver_prefix(
            &mut g,&[(held.reservation,m.route)],observation,now
        );
        let status=match settled{
            Ok(v)=>v.shadow_result(0).unwrap_or(RepairSendResult::Uncertain),
            Err(_)=>RepairSendResult::Uncertain,
        };
        let _=m.shadow.on_send_result(&held.candidate,status,now);
        let _=g.revoke(held.lease,now);
        if sent==1{
            // NPF's exact copied prefix is the authority; count only one
            // original ciphertext replay, never a FEC parity first-send.
            self.copy_record_wire_bytes=self.copy_record_wire_bytes
                .saturating_add(held.candidate.frozen().bytes().len() as u64+self.record_offset as u64);
            if self.fec_sparse{
                self.fec_copied=self.fec_copied.saturating_add(1);
            }
        }
        Ok(())
    }
    pub(super) fn next_deadline(&self)->Option<u64>{
        if !self.repair_enabled{return None}
        self.lanes.iter().filter_map(|m|{
            let shadow=m.shadow.next_deadline().map(|x|x.0);
            // A past-due shadow under the FEC per-lane rate cap must
            // not force a busy-spin until the next permitted attempt.
            match (shadow,m.retry_after_ns){
                (Some(s),Some(r))=>Some(s.max(r)),
                (Some(s),None)=>Some(s),
                (None,Some(r))=>Some(r),
                (None,None)=>None,
            }
        }).min()
    }
}
impl Drop for GameOuter{
    fn drop(&mut self){
        if !self.repair_enabled{
            eprintln!("WBD_GAME_NORMAL_SHARED_OUTER_STOP enabled=0 lanes={} copied_appearance=0 optional_shadow=0",self.lanes.len());
            return
        }
        eprintln!("WBD_GAME_WINDOWS_NORMAL_OUTER_WIRE first_record_wire_bytes={} copy_record_wire_bytes={} r_f_ppm={} exact_npf_copied=1 source_original=1",
            self.first_record_wire_bytes,self.copy_record_wire_bytes,
            if self.first_record_wire_bytes>0{
                self.copy_record_wire_bytes.saturating_mul(1_000_000)
                    /self.first_record_wire_bytes
            }else{0});
        if self.fec_sparse{
            eprintln!("WBD_GAME_FEC_NORMAL_OUTER_STOP copied_appearance={} firstsend_records={:?} normal_ack_gap=1 same_original_pn_seq=1 no_fec_recovery_credit=1",
                self.fec_copied,self.fec_seen);
        }
        if let Ok(mut g)=m2_global().lock(){
            let now=m2_clock();
            for lane in &self.lanes{
                let d=lane.shadow.diagnostic_snapshot();
                eprintln!("WBD_GAME_NORMAL_SHARED_OUTER_STOP lane={} fec_sparse={} candidates={} repair_accepted={} expiry={} shadows={} ACK_examined={}",
                    lane.lane.slot,self.fec_sparse,d.cosmetic_candidates,
                    d.repair_accepted_retired,d.expired_attempt0,
                    lane.shadow.outstanding(),lane.ack.gap_scanned_once());
                let _=g.retire_tunnel(lane.lane.tunnel,now);
            }
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn plan027_game_cold_outer_off_preserves_original_seq_without_shadow_or_timer(){
        // Synthetic authenticated attachment values ONLY; this does not
        // claim OS/Wintun/NPF native business success.
        let generation=877;
        let lane=LaneKey{tunnel:TunnelKey{
            slot:0x474d_0001,generation},slot:1,generation};
        let dir=BudgetDirection{tunnel:lane.tunnel,
            direction:WireDirection::ClientToServer};
        let route=ReceiptRouteScope::checked(lane,lane,
            WireDirection::ClientToServer,[3;16],
            (RecordPn(0),RecordPn(u64::MAX)),
            (RecordPn(0),RecordPn(u64::MAX))).unwrap();
        let shadow=ReceiptState::<GameFrozen>::new(lane,ReceiptConfig{
            max_shadow_entries:MAX_M2_FIXED_FROZEN,
            pto_ns:810_000_000,reorder_window_ns:20_000_000,
        }).unwrap();
        let ack=OuterAckIndex::new(lane,[3;16],200,MAX_M2_FIXED_FROZEN).unwrap();
        let mut owner=GameOuter{lanes:vec![GameOuterLane{
            lane,direction:dir,route,ack,shadow,
            ready:VecDeque::new(),held:None,retry_after_ns:None,
        }],epoch:[3;16],repair_enabled:false,record_offset:54,
        fec_sparse:false,fec_seen:vec![0],fec_copied:0,
        first_record_wire_bytes:0,copy_record_wire_bytes:0};
        assert!(!owner.repair_enabled);
        assert_eq!(owner.on_firstsend(0,1,200,&[7u8;120]),Ok(()));
        assert_eq!(owner.lanes[0].ack.highest_sent_end(),320);
        assert_eq!(owner.lanes[0].shadow.outstanding(),0);
        assert_eq!(owner.on_health_copy(0,2,320,40),Ok(()));
        assert_eq!(owner.lanes[0].ack.highest_sent_end(),360);
        assert!(!owner.on_hint(0,360,&[]));
        assert!(owner.prepare(&[true]).unwrap().is_none());
        assert_eq!(owner.next_deadline(),None);
    }
    #[test]
    fn winxdp_rotation_outer_new_seq_scope_does_not_reset_siblings(){
        for repair in [false,true]{
            let gen=if repair{74002}else{74001};
            let epoch=[3;16];
            let mut owner=GameOuter{lanes:(0..4).map(|i|
                GameOuter::build_lane(i,gen,epoch,1460,1000+i as u32*100,repair).unwrap()).collect(),
                epoch,repair_enabled:repair,record_offset:74,fec_sparse:false,fec_seen:vec![0;4],
                fec_copied:0,first_record_wire_bytes:0,copy_record_wire_bytes:0};
            for i in 0..4{assert_eq!(owner.on_firstsend(i,1,1000+i as u32*100,&[7;120]),Ok(()));}
            let old_lane=owner.lanes[1].lane;
            let old_sibling=owner.lanes[2].lane;
            let total=owner.first_record_wire_bytes;
            if repair{assert_eq!(total,4*(120+74));}
            assert_eq!(owner.replace_lane(1,gen,1460,9000),Err(BAD_STAGE));
            assert_eq!(owner.replace_lane(1,gen+100,1460,9000),Ok(()));
            assert_ne!(owner.lanes[1].lane,old_lane);
            assert_eq!(owner.lanes[2].lane,old_sibling);
            assert_eq!(owner.lanes[2].ack.highest_sent_end(),1320);
            assert_eq!(owner.lanes[1].ack.highest_sent_end(),9000);
            assert_eq!(owner.lanes[1].shadow.outstanding(),0);
            assert_eq!(owner.first_record_wire_bytes,total);
            assert!(!owner.on_hint(1,1220,&[]));
            assert_eq!(owner.on_firstsend(1,1,9000,&[9;120]),Ok(()));
            assert_eq!(owner.on_firstsend(2,2,1320,&[8;120]),Ok(()));
        }
    }
    #[test]
    fn r1_game_windows_off_and_fixed_share_normal_half_sample(){
        let key=LaneKey{tunnel:TunnelKey{slot:0x474d_0001,generation:1},
            slot:1,generation:1};
        let selected=(1..=512u64).filter(|pn|{
            win_v3_admit_shadow(*pn,key,MonoNs(1_000_000_000))
        }).count();
        assert!((190..=322).contains(&selected));
    }
    #[test]
    fn h811_fec_reuses_normal_cumulative_gap_without_flooding_every_record(){
        // Normal budget pacing is shared; no Game-only 80ms throttle.
        // All original FEC sends now have an exact Normal ACK entry.
        // No earlier untracked hole may suppress the only appearance retry.
        let lane=LaneKey{tunnel:TunnelKey{slot:29,generation:7},slot:1,generation:7};
        let mut ack=OuterAckIndex::new(lane,[7;16],100,128).unwrap();
        for i in 1..=32u64{
            let seq=ack.highest_sent_end();
            // Test-specific sparse alternate sample; production uses the Normal mixed hash.
            if i&1==0{
                ack.on_definitely_sent(RecordPn(i),seq,10,
                    MonoNs(i*1_000_000)).unwrap();
            }else{
                ack.advance_untracked(seq,10).unwrap();
            }
        }
        assert_eq!(ack.highest_sent_end(),420);
        assert!(!ack.tracks_cumulative_head(100));
        assert!(ack.tracks_cumulative_head(250)); // packet 16
        assert!(!ack.tracks_cumulative_head(260)); // unsampled packet 17
        assert!(ack.tracks_cumulative_head(410)); // packet 32
        // No fake M4/FEC credit is awarded by the optional ACK index.
    }
    #[test]
    fn r1_game_fec_receipt_needs_authentic_gap_without_unsolicited_pto(){
        let lane=LaneKey{tunnel:TunnelKey{slot:0x474d0001,generation:9},
            slot:1,generation:9};
        let mut s=ReceiptState::<GameFrozen>::new(lane,ReceiptConfig{
            max_shadow_entries:MAX_M2_FIXED_FROZEN,
            pto_ns:810_000_000,reorder_window_ns:20_000_000,
        }).unwrap();
        s.enable_adaptive_timing(600_000_000,50_000_000).unwrap();
        s.enable_opportunistic_v3().unwrap();
        assert!(s.is_opportunistic_v3());
        let frozen=GameFrozen{
            wire:Arc::from([0x5au8;120].as_slice()),
            meta:FrozenMetadata{lane,seq:SeqOffset(100),pn:RecordPn(7),carrier_snapshot:0},
            origin:BufferOrigin{owner_arena:lane.tunnel.slot,
                key:BufferKey{slot:7,generation:0}},
        };
        s.on_sent_adaptive_with_floor(
            frozen,MonoNs(0),WIN_NORMAL_M2_MIN_RETAIN_NS).unwrap();
        assert!(s.on_timer(MonoNs(900_000_000)).candidates.is_empty());
        assert!(s.on_outer_gap_hint(RecordPn(7),MonoNs(910_000_000)));
        let due=s.next_deadline().unwrap();
        assert!(due.0>=930_000_000);
        let candidates=s.on_timer(due).candidates;
        assert_eq!(candidates.len(),1);
        assert_eq!(candidates[0].pn(),RecordPn(7));
        s.on_send_result(&candidates[0],RepairSendResult::Accepted,due).unwrap();
        assert_eq!(s.outstanding(),0);
    }
    #[test]
    fn game_outer_budget_lanes_have_distinct_real_scope(){
        let generation=17u32;
        let x=LaneKey{tunnel:TunnelKey{slot:0x474d0001,generation},slot:1,generation};
        let y=LaneKey{tunnel:TunnelKey{slot:0x474d0002,generation},slot:2,generation};
        assert_ne!(x.tunnel,y.tunnel);
        assert!(ReceiptRouteScope::checked(x,x,WireDirection::ClientToServer,
            [9;16],(RecordPn(0),RecordPn(u64::MAX)),
            (RecordPn(0),RecordPn(u64::MAX))).is_ok());
    }
}
