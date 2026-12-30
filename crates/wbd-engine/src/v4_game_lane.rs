//! M0 original-owner Game2/4 lane adapter. Receives ONLY original Go TLS
//! validated epoch, generation, lane IDs and distinct exporter keys.
//! Reuses frozen M1 GameTx shared-buffer dispatch and GameRx dedup;
//! per-lane AEAD/PN/replay are independently allocated; no public Go grant.
#![forbid(unsafe_code)]
use crate::memory::{Arena,UniqueBuffer};
#[cfg(feature="fec2_product_record")]
use crate::v4_game_fec::{GameFecTx,GameFecRx,GameFecCounters};
#[cfg(feature="fec2_product_record")]
use crate::v4_fec2_live_rx::VerifiedReceiveEpoch;
use std::sync::{Arc,Mutex};
use std::time::Instant;
use crate::v4_native_health::{AuthenticatedActivity,OuterQuality,parse_authenticated_control,encode_authenticated_health_with_outer_quality_live};
use crate::cold_v4::UntrustedColdV4;
use wbd_types::TunnelKey;
use crate::runtime::game_shared::{
    ActiveLaneSnapshot,DispatchOutcome,FlowDirection,GameCounters,GameError,
    GameLimits,GameRx,GameScope,GameTx,Mode,QualifiedLane,RxLimits
};
use wbd_types::{LaneKey,LogicalPacketId,MonoNs};
use wbd_types::buffer_contract::UniqueSealable;
use wbd_codec::record_crypto::{DirectionKeys,LaneTxCrypto,RecordSuite};
use wbd_codec::record_replay::{ReplayProtectedLaneRx,ReplayWindowConfig,UniqueOpenError};
use wbd_codec::record_crypto::CryptoError;
#[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
use crate::v4_client_startup_padding::{StartupMode,TunnelStartupPadding};
pub struct ScopedKeys{pub lane:QualifiedLane,pub tx:DirectionKeys,pub rx:DirectionKeys}
struct TxLane{key:LaneKey,tx:LaneTxCrypto}
struct RxLane{key:LaneKey,rx:ReplayProtectedLaneRx}
/// One authenticated original Go-TLS rekey for one *existing* physical Game
/// slot. The shared GameTx logical counter, all FEC windows and GameRx
/// first-delivery state are deliberately NOT recreated.
pub(crate) struct OriginalGameLaneRekey{
    pub(crate) slot:usize,
    tx:LaneTxCrypto,
    pub(crate) opener:GameLaneOpener,
}
/// Windows same-slot make-before-break. The fresh candidate owns both
/// directions before promotion; neither old DATA nor sibling crypto can
/// satisfy its readiness proof. Its exact PN and replay state move intact.
#[cfg(any(target_os="windows",test))]
pub(crate) struct WindowsGameLaneCandidate{
    rekey:OriginalGameLaneRekey,
    probe_pending:Option<u64>,
    probe_copied:bool,
    peer_authenticated:bool,
}
#[cfg(any(target_os="windows",test))]
impl WindowsGameLaneCandidate{
    pub(crate) fn slot(&self)->usize{self.rekey.slot}
    /// Original kind0 Health only, no new wire message or DATA scheduler.
    pub(crate) fn seal_probe(&mut self,idle_ns:u64,wire:&mut [u8])
        ->Result<(u64,usize),Error>{
        if self.probe_pending.is_some(){return Err(Error::Invalid)}
        let now=self.rekey.opener.health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        let quality=self.rekey.opener.outer_quality.as_ref().map(|q|q.prepare(now));
        let body=encode_authenticated_health_with_outer_quality_live(idle_ns,None,None,
            wire.len().saturating_sub(31),quality.as_ref()).map_err(|_|Error::Invalid)?;
        if 14+body.len()>wire.len(){return Err(Error::Invalid)}
        wire[14..14+body.len()].copy_from_slice(&body);
        let (pn,len)=self.rekey.tx.seal_in_place(0,wire,body.len(),0)
            .map_err(|_|Error::Crypto)?;
        self.probe_pending=Some(pn);Ok((pn,len))
    }
    /// Caller must supply the exact existing M4 driver's accepted prefix.
    /// A local seal or an outer TCP ACK is not this receipt.
    pub(crate) fn probe_result(&mut self,pn:u64,copied:bool)->Result<(),Error>{
        if self.probe_pending!=Some(pn){return Err(Error::Invalid)}
        self.probe_pending=None;self.probe_copied|=copied;
        if copied{if let Some(q)=self.rekey.opener.outer_quality.as_ref(){q.note_tx(1,0);}}
        Ok(())
    }
    /// Only the candidate's distinct AEAD/replay owner can prove reverse
    /// path readiness. Any DATA is returned for the original shared GameRx
    /// /FEC writer, not discarded or committed by this cold state.
    pub(crate) fn open_peer<'a>(&mut self,wire:&'a mut [u8])
        ->Result<Option<(LogicalPacketId,&'a [u8])>,Error>{
        let opened=self.rekey.opener.open(wire);
        self.rekey.opener.flush_outer_quality_rx();
        let opened=opened?;
        self.peer_authenticated=true;Ok(opened)
    }
    pub(crate) fn ready(&self)->bool{
        self.probe_pending.is_none()&&self.probe_copied&&self.peer_authenticated
    }
}
/// One original per-lane AEAD/replay owner, moved (not cloned) into its
/// sole authenticated Linux worker before any DATA can be delivered.
pub(crate) struct GameLaneOpener{
    lane:RxLane,inner_mtu:usize,health_origin:Instant,
    health:Arc<AuthenticatedActivity>,last_health_record_ns:u64,
    outer_quality:Option<Arc<OuterQuality>>,outer_rx_pending:u64,
}
impl GameLaneOpener{
    /// Settle authenticated receive attempts once at the real driver batch boundary.
    pub(crate) fn flush_outer_quality_rx(&mut self){
        let n=std::mem::take(&mut self.outer_rx_pending);
        if n!=0{if let Some(q)=self.outer_quality.as_ref(){q.note_rx(n);}}
    }
    pub(crate) fn open<'a>(&mut self,wire:&'a mut [u8])
        ->Result<Option<(LogicalPacketId,&'a [u8])>,Error>{
        let opened=self.lane.rx.open_unique_in_place(wire);
        if matches!(&opened,Ok(_)|Err(UniqueOpenError::Duplicate|UniqueOpenError::Retired)){
            self.outer_rx_pending+=1;
        }
        let opened=opened.map_err(|e|match e{
            UniqueOpenError::InvalidRecord(CryptoError::Authentication)=>Error::Crypto,
            UniqueOpenError::InvalidRecord(_)=>Error::Invalid,
            UniqueOpenError::Duplicate=>Error::Duplicate,
            UniqueOpenError::Retired=>Error::Stale,
        })?;
        let now=self.health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        if opened.kind==0{
            self.flush_outer_quality_rx();
            read_game_health(opened.payload,now,&self.health,self.outer_quality.as_deref())?;
            return Ok(None)
        }
        if opened.kind!=1{return Err(Error::Invalid)}
        let (id,payload)=wbd_codec::decode_game(opened.payload,self.inner_mtu+16)
            .map_err(|_|Error::Invalid)?;
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}
        if now.saturating_sub(self.last_health_record_ns)>=500_000_000{
            self.health.record_batch(now,0,None);
            self.last_health_record_ns=now;
        }
        Ok(Some((id,payload)))
    }
}
fn read_game_health(wire:&[u8],now:u64,evidence:&AuthenticatedActivity,quality:Option<&OuterQuality>)
    ->Result<(),Error>{
    let value=parse_authenticated_control(wire).map_err(|_|Error::Invalid)?;
    let idle=value.peer_idle_ns.ok_or(Error::Invalid)?;
    if value.receipt.is_some()||value.quality{return Err(Error::Invalid)}
    evidence.record_batch(now,0,Some((now,idle)));
    if let (Some(q),Some(report))=(quality,value.outer_quality){q.on_health(now,report);}
    #[cfg(target_os="windows")]
    if !value.peer_retire{evidence.record_windows_game_health(now);}
    Ok(())
}
#[derive(Debug,PartialEq,Eq)]
pub enum Error{Unauthorized,Invalid,Capacity,Stopped,Duplicate,Stale,Crypto,Game(GameError)}
/// One bounded RX owner for all authenticated Game lanes; independent of the
/// TX owner mutex even while TX is sealing or executing raw send syscalls.
/// Temporary authenticated, scope-bound source reserved against concurrent
/// lane duplicates, but NOT yet marked delivered in the shared Game window.
/// Its original slab remains frozen to this worker until the TUN result.
pub(crate) struct PreparedGameDelivery{
    id:LogicalPacketId,lane:LaneKey,len:usize,slab:UniqueBuffer,
}
impl PreparedGameDelivery{
    pub(crate) fn payload(&mut self)->&[u8]{
        &self.slab.writable()[14..14+self.len]
    }
}

/// One logical Game FEC symbol may yield MULTIPLE distinct recovered IP
/// frames. Keep every candidate alive until all corresponding TUN writes
/// resolve; the logical symbol is committed only if ALL writes succeed.
#[cfg(feature="fec2_product_record")]
pub(crate) struct PreparedGameFecBatch{
    id:LogicalPacketId,lane:LaneKey,slab:UniqueBuffer,
    frames:Vec<Vec<u8>>,
}
#[cfg(feature="fec2_product_record")]
impl PreparedGameFecBatch{
    pub(crate) fn frames(&self)->&[Vec<u8>]{&self.frames}
}
pub(crate) struct GameReceiveOwner{
    rx:GameRx,rx_scope:GameScope,lanes:Vec<RxLane>,
    arena:Arena,stopped:bool,inner_mtu:usize,lane_count:usize,
    // At most one in-flight TUN write per RX lane, no per-packet HashSet.
    // A pending entry suppresses a concurrent duplicate but does not set
    // shared delivery bits until the genuine TUN write succeeds.
    pending:Vec<LogicalPacketId>,
    health_origin:Instant,health:Arc<AuthenticatedActivity>,
    last_health_record_ns:u64,
    outer_quality:Option<Arc<OuterQuality>>,outer_rx_pending:u64,
    #[cfg(feature="fec2_product_record")]
    fec:Option<GameFecRx>,
}
impl GameReceiveOwner{
    /// Shared Windows owner settles a full natural receive batch with one atomic increment.
    pub(crate) fn flush_outer_quality_rx(&mut self){
        let n=std::mem::take(&mut self.outer_rx_pending);
        if n!=0{if let Some(q)=self.outer_quality.as_ref(){q.note_rx(n);}}
    }
    /// Remove exactly one replay owner; repeated handoff is unauthorized.
    /// Shared GameRx still validates lane key, generation and epoch.
    pub(crate) fn take_lane_for_worker(&mut self,lane_key:LaneKey)
        ->Result<GameLaneOpener,Error>{
        if self.stopped{return Err(Error::Stopped)}
        let at=self.lanes.iter().position(|l|l.key==lane_key)
            .ok_or(Error::Unauthorized)?;
        Ok(GameLaneOpener{
            lane:self.lanes.swap_remove(at),inner_mtu:self.inner_mtu,
            health_origin:self.health_origin,health:Arc::clone(&self.health),
            last_health_record_ns:0,
            outer_quality:self.outer_quality.clone(),outer_rx_pending:0,
        })
    }
    pub(crate) fn prepare_receive(&mut self,lane_key:LaneKey,wire:&mut [u8])
        ->Result<Option<PreparedGameDelivery>,Error>{
        if self.stopped{return Err(Error::Stopped)}
        #[cfg(feature="fec2_product_record")]
        if self.fec.is_some(){return Err(Error::Invalid)}
        let lane=self.lanes.iter_mut().find(|l|l.key==lane_key)
            .ok_or(Error::Unauthorized)?;
        let opened=lane.rx.open_unique_in_place(wire);
        if matches!(&opened,Ok(_)|Err(UniqueOpenError::Duplicate|UniqueOpenError::Retired)){
            self.outer_rx_pending+=1;
        }
        let opened=opened.map_err(|e|match e{
            UniqueOpenError::InvalidRecord(CryptoError::Authentication)=>Error::Crypto,
            UniqueOpenError::InvalidRecord(_)=>Error::Invalid,
            UniqueOpenError::Duplicate=>Error::Duplicate,
            UniqueOpenError::Retired=>Error::Stale,
        })?;
        let observed=self.health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        if opened.kind==0{
            self.flush_outer_quality_rx();
            read_game_health(opened.payload,observed,&self.health,self.outer_quality.as_deref())?;
            return Ok(None)
        }
        if opened.kind!=1{return Err(Error::Invalid)}
        let (id,payload)=wbd_codec::decode_game(opened.payload,self.inner_mtu+16)
            .map_err(|_|Error::Invalid)?;
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}
        if observed.saturating_sub(self.last_health_record_ns)>=500_000_000{
            self.health.record_batch(observed,0,None);
            self.last_health_record_ns=observed;
        }
        self.prepare_opened_receive(lane_key,id,payload)
    }
    /// Only callable after authentic original lane AEAD/replay open.
    pub(crate) fn prepare_opened_receive(&mut self,lane_key:LaneKey,
        id:LogicalPacketId,payload:&[u8])
        ->Result<Option<PreparedGameDelivery>,Error>{
        if self.stopped{return Err(Error::Stopped)}
        #[cfg(feature="fec2_product_record")]
        if self.fec.is_some(){return Err(Error::Invalid)}
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}
        // Duplicate/stale after AEAD, BEFORE allocating the owned frame.
        match self.rx.first_delivery_candidate(self.rx_scope,lane_key,id){
            Ok(true)=>{},
            Ok(false)=>return Ok(None),
            Err(e)=>return Err(Error::Game(e)),
        }
        if self.pending.contains(&id){return Ok(None)}
        if self.pending.len()>=self.lane_count{
            return Err(Error::Capacity)
        }
        let mut slab=self.arena.allocate().map_err(|_|Error::Capacity)?;
        slab.writable()[14..14+payload.len()].copy_from_slice(payload);
        self.pending.push(id);
        Ok(Some(PreparedGameDelivery{id,lane:lane_key,len:payload.len(),slab}))
    }
    /// The call site MUST invoke this only after the real kernel TUN write
    /// resolves; unsuccessful writes release reservation without touching the
    /// logical delivery window. A future authenticated lane copy may retry.
    pub(crate) fn finish_receive(&mut self,prepared:PreparedGameDelivery,
        tun_written:bool)->Result<(),Error>{
        let Some(at)=self.pending.iter().position(|id|*id==prepared.id)
            else{return Err(Error::Invalid)};
        self.pending.swap_remove(at);
        if !tun_written{return Ok(())}
        match self.rx.first_delivery(self.rx_scope,prepared.lane,
            prepared.id,prepared.slab){
            // This exact pending reservation was admitted before releasing
            // the owner lock. If a sibling advanced the dedup window while
            // delivery completed, the ID is already permanently retired.
            // No stale arrival is newly admitted and no bit is reinserted.
            Ok(_)|Err((GameError::Stale,_))=>Ok(()),
            Err((e,_))=>Err(Error::Game(e)),
        }
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn fec_active(&self)->bool{self.fec.is_some()}
    /// This is the Linux Game+FEC receive entry, distinct from Game OFF.
    /// All AEAD/replay and logical ID precheck happen before one shared FEC
    /// decoder; a bounded batch is handed to the M4 writer without a lock.
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn prepare_fec_batch(&mut self,lane_key:LaneKey,
        wire:&mut [u8],now:MonoNs)->Result<Option<PreparedGameFecBatch>,Error>{
        if self.stopped||self.fec.is_none(){return Err(Error::Invalid)}
        let lane=self.lanes.iter_mut().find(|l|l.key==lane_key)
            .ok_or(Error::Unauthorized)?;
        let opened=lane.rx.open_unique_in_place(wire);
        if matches!(&opened,Ok(_)|Err(UniqueOpenError::Duplicate|UniqueOpenError::Retired)){
            self.outer_rx_pending+=1;
        }
        let opened=opened.map_err(|e|match e{
            UniqueOpenError::InvalidRecord(CryptoError::Authentication)=>Error::Crypto,
            UniqueOpenError::InvalidRecord(_)=>Error::Invalid,
            UniqueOpenError::Duplicate=>Error::Duplicate,
            UniqueOpenError::Retired=>Error::Stale,
        })?;
        let observed=self.health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        if opened.kind==0{
            self.flush_outer_quality_rx();
            read_game_health(opened.payload,observed,&self.health,self.outer_quality.as_deref())?;
            return Ok(None)
        }
        if opened.kind!=1{return Err(Error::Invalid)}
        let (id,payload)=wbd_codec::decode_game(opened.payload,self.inner_mtu+16)
            .map_err(|_|Error::Invalid)?;
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}
        if observed.saturating_sub(self.last_health_record_ns)>=500_000_000{
            self.health.record_batch(observed,0,None);
            self.last_health_record_ns=observed;
        }
        self.prepare_opened_fec_batch(lane_key,id,payload,now)
    }
    /// Shared cross-lane GameRX and ONE FEC recovery owner. Only AEAD
    /// authenticated payloads are supplied by the unique RX worker.
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn prepare_opened_fec_batch(&mut self,lane_key:LaneKey,
        id:LogicalPacketId,payload:&[u8],now:MonoNs)
        ->Result<Option<PreparedGameFecBatch>,Error>{
        if self.stopped||self.fec.is_none(){return Err(Error::Invalid)}
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}
        match self.rx.first_delivery_candidate(self.rx_scope,lane_key,id){
            Ok(true)=>{},
            Ok(false)=>return Ok(None),
            Err(e)=>return Err(Error::Game(e))
        }
        if self.pending.contains(&id){return Ok(None)}
        if self.pending.len()>=self.lane_count{return Err(Error::Capacity)}
        // Reserve GameRx commit slab BEFORE modifying inner FEC cache.
        let mut slab=self.arena.allocate().map_err(|_|Error::Capacity)?;
        slab.writable()[14..14+payload.len()].copy_from_slice(payload);
        let frames=self.fec.as_mut().unwrap().receive(payload,now)?;
        if frames.len()>16||frames.iter().any(|f|f.is_empty()||
                f.len()>self.inner_mtu.saturating_sub(15)){
            return Err(Error::Invalid)
        }
        self.pending.push(id);
        Ok(Some(PreparedGameFecBatch{id,lane:lane_key,slab,frames}))
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn finish_fec_batch(&mut self,batch:PreparedGameFecBatch,
        all_tun_writes_succeeded:bool)->Result<(),Error>{
        let Some(pos)=self.pending.iter().position(|id|*id==batch.id)
            else{return Err(Error::Invalid)};
        self.pending.swap_remove(pos);
        if !all_tun_writes_succeeded{return Ok(())}
        // Empty parity candidate also retires the authenticated Game symbol
        // after successful native decoder acceptance; no TUN write required.
        match self.rx.first_delivery(self.rx_scope,batch.lane,
            batch.id,batch.slab){
            // Same reserved-delivery rule as Game OFF. A sibling may
            // retire the logical ID while this accepted batch is delivered.
            Ok(_)|Err((GameError::Stale,_))=>Ok(()),
            Err((e,_))=>Err(Error::Game(e)),
        }
    }
    /// Existing owner serialization; all physical lanes share this ONE
    /// expiry index and compact delivery identity.
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn maintain_fec_idle(&mut self,now:MonoNs)->Option<MonoNs>{
        if self.stopped{return None}
        self.fec.as_mut().and_then(|fec|fec.maintain_idle(now))
    }
    /// Native/test stage of shared FEC RX after original lane AEAD/replay.
    /// Production TUN routing is added only with a bounded multi-delivery
    /// acknowledgment contract (not by calling ordinary prepare_receive).
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn receive_fec_at(&mut self,lane_key:LaneKey,
        wire:&mut [u8],now:MonoNs)->Result<Vec<Vec<u8>>,Error>{
        if self.stopped||self.fec.is_none(){return Err(Error::Invalid)}
        let lane=self.lanes.iter_mut().find(|l|l.key==lane_key)
            .ok_or(Error::Unauthorized)?;
        let opened=lane.rx.open_unique_in_place(wire);
        if matches!(&opened,Ok(_)|Err(UniqueOpenError::Duplicate|UniqueOpenError::Retired)){
            self.outer_rx_pending+=1;
        }
        let opened=opened.map_err(|e|match e{
            UniqueOpenError::InvalidRecord(CryptoError::Authentication)=>Error::Crypto,
            UniqueOpenError::InvalidRecord(_)=>Error::Invalid,
            UniqueOpenError::Duplicate=>Error::Duplicate,
            UniqueOpenError::Retired=>Error::Stale
        })?;
        let observed=self.health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        if opened.kind==0{
            self.flush_outer_quality_rx();
            read_game_health(opened.payload,observed,&self.health,self.outer_quality.as_deref())?;
            return Ok(Vec::new())
        }
        if opened.kind!=1{return Err(Error::Invalid)}
        let (id,payload)=wbd_codec::decode_game(opened.payload,self.inner_mtu+16)
            .map_err(|_|Error::Invalid)?;
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}
        if observed.saturating_sub(self.last_health_record_ns)>=500_000_000{
            self.health.record_batch(observed,0,None);
            self.last_health_record_ns=observed;
        }
        match self.rx.first_delivery_candidate(self.rx_scope,lane_key,id){
            Ok(true)=>{},
            Ok(false)=>return Ok(Vec::new()),
            Err(e)=>return Err(Error::Game(e)),
        }
        // Transactional admission: malformed FEC must not mark logical
        // Game ID as delivered. Before enabling real TUN writes, FEC symbol
        // and individual restored source commits need a shared owner fence.
        let restored=self.fec.as_mut().unwrap().receive(payload,now)?;
        let mut loan=self.arena.allocate().map_err(|_|Error::Capacity)?;
        loan.writable()[14..14+payload.len()].copy_from_slice(payload);
        match self.rx.first_delivery(self.rx_scope,lane_key,id,loan){
            Ok(_)=>Ok(restored),
            Err((GameError::Duplicate,_))=>Ok(Vec::new()),
            Err((e,_))=>Err(Error::Game(e))
        }
    }
    /// In-memory test/adapter path: the caller accepts the payload as the
    /// delivery boundary. The live Linux worker uses prepare + TUN + finish.
    pub(crate) fn receive(&mut self,lane_key:LaneKey,wire:&mut [u8])
        ->Result<Option<Vec<u8>>,Error>{
        let prepared=self.prepare_receive(lane_key,wire);
        self.flush_outer_quality_rx();
        let Some(mut prepared)=prepared? else{return Ok(None)};
        let result=prepared.payload().to_vec();
        self.finish_receive(prepared,true)?;
        Ok(Some(result))
    }
    fn stop(&mut self){
        self.flush_outer_quality_rx();
        if self.stopped{return}
        self.stopped=true;
        self.pending.clear();
        #[cfg(feature="fec2_product_record")]
        if let Some(f)=self.fec.as_mut(){f.stop()}
        self.rx.stop();self.arena.stop();self.arena.drain_returns();
    }
}
pub struct GameAdapter{
    tx:GameTx,rx_owner:Arc<Mutex<GameReceiveOwner>>,
    lanes:Vec<TxLane>,arena:Arena,stopped:bool,inner_mtu:usize,
    record_wire_mtu:usize,
    // Native Linux Game has a separate TX ceiling. Keep the original
    // authenticated receive/replay/FEC limits unchanged.
    local_tx_outer_mtu:Option<u16>,
    native_tx_record_wire_mtu:Option<usize>,
    native_tx_business_mtu:Option<usize>,
    original_suite:RecordSuite,
    wire_scratch:[u8;2048],
    // Windows original Game native only: no table or parsing when OFF.
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    startup_padding:Option<TunnelStartupPadding>,
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    startup_pad_wire_limit:usize,
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    startup_pad_last_gc_ms:u64,
    health_origin:Instant,health:Arc<AuthenticatedActivity>,
    outer_quality:Option<Arc<OuterQuality>>,
    #[cfg(feature="fec2_product_record")]
    fec:Option<GameFecTx>,
}
impl GameAdapter{
    /// Caller MUST independently check Go TLS feature, KDF, lane owner and
    /// epoch. This constructor does not authorize a public mode.
    pub fn new(tx_scope:GameScope,rx_scope:GameScope,
        materials:Vec<ScopedKeys>,suite:RecordSuite)->Result<Self,Error>{
        if !matches!(materials.len(),2|4)||tx_scope.direction!=FlowDirection::Tx||
            rx_scope.direction!=FlowDirection::Rx||
            tx_scope.tunnel!=rx_scope.tunnel||tx_scope.epoch!=rx_scope.epoch||
            tx_scope.epoch==[0;16]{return Err(Error::Unauthorized)}
        let mut infos=Vec::new();let mut lanes=Vec::new();
        let mut rx_lanes=Vec::new();
        let mut identities=Vec::new();
        let mut record_wire_mtu=2048usize;
        for m in materials {
            if m.lane.key.tunnel!=tx_scope.tunnel||
                m.lane.key.generation==0||
                m.lane.mss<64||m.lane.mss>2048||
                identities.iter().any(|(key,k,iv,hp):&(LaneKey,[u8;32],[u8;12],[u8;32])|
                    *key==m.lane.key||
                    (*k==m.tx.aead_key&&*iv==m.tx.iv&&*hp==m.tx.hp_key)){
                return Err(Error::Unauthorized)
            }
            identities.push((m.lane.key,m.tx.aead_key,m.tx.iv,m.tx.hp_key));
            // Record31 + logical Game16. This also keeps the 14B arena
            // prefix within the existing2048 slab; no larger hot allocation.
            record_wire_mtu=record_wire_mtu.min(m.lane.mss);
            let tx=LaneTxCrypto::new_for_suite(m.tx,m.lane.mss,suite)
                .map_err(|_|Error::Crypto)?;
            let rx=ReplayProtectedLaneRx::new_for_suite(m.rx,m.lane.mss,
                suite,ReplayWindowConfig{pn_per_second:8000,
                    cache_horizon_ms:200,fec_horizon_ms:200,rtt_ms:100,
                    metadata_budget_bytes:131072}).map_err(|_|Error::Crypto)?;
            infos.push(m.lane);
            lanes.push(TxLane{key:m.lane.key,tx});
            rx_lanes.push(RxLane{key:m.lane.key,rx});
        }
        let inner_mtu=wbd_codec::path_budget::FrameBudget::single_business_from_record(record_wire_mtu,wbd_codec::path_budget::FecReservation::FixedOff,true).map_err(|_|Error::Invalid)?;
        let txsnap=ActiveLaneSnapshot::new(tx_scope,infos.clone())
            .ok_or(Error::Unauthorized)?;
        let rxsnap=ActiveLaneSnapshot::new(rx_scope,infos)
            .ok_or(Error::Unauthorized)?;
        let tx=GameTx::new(txsnap,GameLimits{jobs:128,
            logical_bytes:256*1024,lane_slots:64,lane_bytes:128*1024,
            max_age_ns:5_000_000}).ok_or(Error::Invalid)?;
        let rx=GameRx::new(rxsnap,RxLimits{
            delivered_window:4096,open_blocks:64,open_bytes:256*1024
        }).ok_or(Error::Invalid)?;
        // Independent bounded arenas avoid TX slab capacity making RX stall.
        // Generation and scope remain checked by the authenticated lane owner.
        let arena=Arena::new(905,256,2048,256,1024*1024)
            .map_err(|_|Error::Capacity)?;
        let rx_arena=Arena::new(906,256,2048,256,1024*1024)
            .map_err(|_|Error::Capacity)?;
        let lane_count=rx_lanes.len();
        let health_origin=Instant::now();
        let health=Arc::new(AuthenticatedActivity::default());
        let rx_owner=Arc::new(Mutex::new(GameReceiveOwner{
            rx,rx_scope,lanes:rx_lanes,arena:rx_arena,stopped:false,inner_mtu,lane_count,
            pending:Vec::with_capacity(lane_count),
            health_origin,health:Arc::clone(&health),last_health_record_ns:0,
            outer_quality:None,outer_rx_pending:0,
            #[cfg(feature="fec2_product_record")]
            fec:None
        }));
        Ok(Self{tx,rx_owner,lanes,arena,stopped:false,inner_mtu,record_wire_mtu,
            local_tx_outer_mtu:None,native_tx_record_wire_mtu:None,native_tx_business_mtu:None,
            original_suite:suite,
            wire_scratch:[0u8;2048],
            #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
            startup_padding:None,
            #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
            startup_pad_wire_limit:0,
            #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
            startup_pad_last_gc_ms:0,
            health_origin,health,outer_quality:None,
            #[cfg(feature="fec2_product_record")]
            fec:None})
    }
    /// The only prospective Go TLS→Game adapter construction boundary.
    /// The Go caller MUST have run its private 2/4 original TLS ColdSnapshot
    /// verification on the same live sessions. Input bytes alone are NOT
    /// authentication; do not export this as a public installer or enable
    /// Game production using this scoped composition.
    pub(crate) fn from_private_original_go_tls(
        cold:Vec<UntrustedColdV4>,server:bool,owner_tunnel:TunnelKey,
        generation:u32,
    )->Result<Self,Error>{
        let n=cold.len();
        if !matches!(n,2|4)||owner_tunnel.slot==0||
            owner_tunnel.generation==0||generation==0 {
            return Err(Error::Unauthorized)
        }
        let first=cold[0].identity();
        if first.server!=server || first.logical_epoch==[0;16]{
            return Err(Error::Unauthorized)
        }
        let suite=RecordSuite::try_from(first.cipher)
            .map_err(|_|Error::Unauthorized)?;
        let mut indexed:Vec<Option<ScopedKeys>>=
            (0..n).map(|_|None).collect();
        let mut incarnations=Vec::new();
        let mut all_materials=Vec::new();
        for b in &cold {
            let id=b.identity();
            if id.server!=server||id.tunnel_id!=first.tunnel_id||
                id.logical_epoch!=first.logical_epoch||
                id.principal_hash!=first.principal_hash||
                id.cipher!=first.cipher||
                id.client_limit!=first.client_limit||
                id.server_limit!=first.server_limit||
                id.go_lane_id==0||usize::from(id.go_lane_id)>n||
                indexed[usize::from(id.go_lane_id)-1].is_some()||
                incarnations.contains(&id.incarnation){
                return Err(Error::Unauthorized)
            }
            let (c2s,s2c)=b.internal_direction_keys();
            // DirectionKeys intentionally does not implement PartialEq
            // (crypto material must not be casually compared). This private
            // TLS lane admission checks exact exporter bytes explicitly.
            let same=|a:&DirectionKeys,b:&DirectionKeys|
                a.aead_key==b.aead_key&&a.iv==b.iv&&a.hp_key==b.hp_key;
            if same(&c2s,&s2c) ||
               all_materials.iter().any(|old:&([u8;32],[u8;12],[u8;32])|{
                   let match_dir=|d:&DirectionKeys|
                       old.0==d.aead_key&&old.1==d.iv&&old.2==d.hp_key;
                   match_dir(&c2s)||match_dir(&s2c)
               }) {
                return Err(Error::Unauthorized)
            }
            // Retain immutable comparable bytes only, never move the
            // non-Copy key owners before constructing Tx/Rx AEAD sessions.
            all_materials.push((c2s.aead_key,c2s.iv,c2s.hp_key));
            all_materials.push((s2c.aead_key,s2c.iv,s2c.hp_key));
            incarnations.push(id.incarnation);
            let mss=id.client_limit.min(id.server_limit).min(2048);
            if mss<64{return Err(Error::Invalid)}
            let (tx,rx)=if server{(s2c,c2s)}else{(c2s,s2c)};
            indexed[usize::from(id.go_lane_id)-1]=Some(ScopedKeys{
                lane:QualifiedLane{key:LaneKey{tunnel:owner_tunnel,
                    slot:u32::from(id.go_lane_id),generation},mss:usize::from(mss)},
                tx,rx,
            });
        }
        let material=indexed.into_iter()
            .collect::<Option<Vec<_>>>().ok_or(Error::Unauthorized)?;
        let tx_scope=GameScope{
            tunnel:owner_tunnel,epoch:first.logical_epoch,
            direction:FlowDirection::Tx
        };
        let rx_scope=GameScope{direction:FlowDirection::Rx,..tx_scope};
        let mut adapter=Self::new(tx_scope,rx_scope,material,suite)?;
        let quality=Arc::new(OuterQuality::new(!server));
        adapter.rx_owner.lock().map_err(|_|Error::Stopped)?.outer_quality=Some(Arc::clone(&quality));
        adapter.outer_quality=Some(quality);
        Ok(adapter)
    }
    /// An existing ORIGINAL TLS/M1 committed single lane may be renewed
    /// without a new GameAdapter or per-lane GameRx/FEC duplicate authority.
    /// Caller MUST check group owner handle and the complete original Go
    /// protected principal/tunnel/epoch/cipher/policy before invoking.
    /// The slot and its GameScope/LaneKey stay stable; the new TLS exporter
    /// provides fresh AEAD/IV/HP and a new PN/replay owner.
    pub(crate) fn prepare_original_game_lane_rekey(
        &self,cold:UntrustedColdV4,server:bool,
    )->Result<OriginalGameLaneRekey,Error>{
        if self.stopped{return Err(Error::Stopped)}
        let id=cold.identity();
        let slot=usize::from(id.go_lane_id).checked_sub(1)
            .ok_or(Error::Unauthorized)?;
        if slot>=self.lanes.len()||id.server!=server||
           id.logical_epoch!=self.tx.scope().epoch||
           RecordSuite::try_from(id.cipher).ok()!=Some(self.original_suite){
            return Err(Error::Unauthorized)
        }
        let key=self.lanes[slot].key;
        if key.slot!=u32::from(id.go_lane_id)||
           key.tunnel!=self.tx.scope().tunnel{return Err(Error::Unauthorized)}
        // Never raise the already installed process TUN MTU or lower the
        // existing single-GameAdapter logical budget during a hot rekey.
        let mss=usize::from(id.client_limit.min(id.server_limit).min(2048));
        if mss<64||mss.saturating_sub(31+16)<self.inner_mtu{
            return Err(Error::Invalid)
        }
        let (c2s,s2c)=cold.internal_direction_keys();
        let (tx,rx)=if server{(s2c,c2s)}else{(c2s,s2c)};
        if tx.aead_key==rx.aead_key&&tx.iv==rx.iv&&tx.hp_key==rx.hp_key{
            return Err(Error::Unauthorized)
        }
        let sender=LaneTxCrypto::new_for_suite(tx,mss,self.original_suite)
            .map_err(|_|Error::Crypto)?;
        let receiver=ReplayProtectedLaneRx::new_for_suite(
            rx,mss,self.original_suite,
            ReplayWindowConfig{pn_per_second:8000,cache_horizon_ms:200,
                fec_horizon_ms:200,rtt_ms:100,metadata_budget_bytes:131072},
        ).map_err(|_|Error::Crypto)?;
        let owner=self.rx_owner.lock().map_err(|_|Error::Stopped)?;
        if owner.stopped{return Err(Error::Stopped)}
        Ok(OriginalGameLaneRekey{
            slot,tx:sender,opener:GameLaneOpener{
                lane:RxLane{key,rx:receiver},inner_mtu:self.inner_mtu,
                health_origin:owner.health_origin,
                health:Arc::clone(&owner.health),
                last_health_record_ns:0,
                outer_quality:owner.outer_quality.clone(),outer_rx_pending:0,
            },
        })
    }
    /// Called ONLY in the existing single Game TX worker, serialized with
    /// all fresh logical offers and queued scheduled FEC/physical copies.
    /// RX is switched independently in its sole physical slot worker;
    /// neither FEC logical ID nor any other lane crypto owner resets.
    pub(crate) fn apply_original_game_lane_tx_rekey(
        &mut self,swap:OriginalGameLaneRekey,
    )->Result<(usize,GameLaneOpener),Error>{
        if self.stopped||swap.slot>=self.lanes.len(){return Err(Error::Stopped)}
        self.lanes[swap.slot].tx=swap.tx;
        Ok((swap.slot,swap.opener))
    }
    /// The Windows cold owner must first validate the full same-epoch
    /// protected identity, record budget, distinct exporter, and slot.
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn prepare_windows_lane_candidate(
        &self,cold:UntrustedColdV4,server:bool,
    )->Result<WindowsGameLaneCandidate,Error>{
        let rekey=self.prepare_original_game_lane_rekey(cold,server)?;
        Ok(WindowsGameLaneCandidate{rekey,probe_pending:None,
            probe_copied:false,peer_authenticated:false})
    }
    /// At the existing TX/RX work boundary, replace only this slot.
    /// Old RX replay state is MOVED to a retiring tuple owner; the
    /// shared FEC, dedup and GameTx remain in the original adapter.
    /// The caller still owns the old tuple and retirement deadline.
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn commit_windows_lane_candidate(
        &mut self,candidate:WindowsGameLaneCandidate,
    )->Result<GameLaneOpener,Error>{
        if self.stopped||!candidate.ready(){return Err(Error::Unauthorized)}
        let OriginalGameLaneRekey{slot,tx,mut opener}=candidate.rekey;
        opener.flush_outer_quality_rx();
        let lane=self.lanes.get_mut(slot).ok_or(Error::Unauthorized)?;
        if lane.key!=opener.lane.key{return Err(Error::Unauthorized)}
        let mut receiver=self.rx_owner.lock().map_err(|_|Error::Stopped)?;
        if receiver.stopped{return Err(Error::Stopped)}
        receiver.flush_outer_quality_rx();
        let existing=receiver.lanes.iter_mut().find(|l|l.key==lane.key)
            .ok_or(Error::Unauthorized)?;
        let old=std::mem::replace(existing,opener.lane);
        lane.tx=tx;
        Ok(GameLaneOpener{lane:old,inner_mtu:receiver.inner_mtu,
            health_origin:receiver.health_origin,health:Arc::clone(&receiver.health),
            last_health_record_ns:receiver.last_health_record_ns,
            outer_quality:receiver.outer_quality.clone(),outer_rx_pending:0})
    }
    pub fn counters(&self)->GameCounters{self.tx.counters()}
    pub(crate) fn inner_mtu(&self)->usize{self.inner_mtu}
    // Cold private original-Go bind before the first native Game worker.
    // The existing group lane receive identities and original wire are unchanged.
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    pub(crate) fn bind_local_tx_outer_mtu(&mut self,mtu:u16,ipv6:bool)->Result<(),Error>{
        if self.stopped||self.tx.in_use().0!=0||self.native_tx_record_wire_mtu.is_some()||
            !((if ipv6{1280}else{576})..=1500).contains(&mtu)||
            self.local_tx_outer_mtu.is_some_and(|old|old!=mtu){return Err(Error::Invalid)}
        self.local_tx_outer_mtu=Some(mtu);Ok(())
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    pub(crate) fn local_tx_outer_mtu(&self)->Option<u16>{self.local_tx_outer_mtu}
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    pub(crate) fn business_mtu(&mut self,carrier_wire_mtu:usize)->Result<usize,Error>{
        use wbd_codec::path_budget::{FrameBudget,FecReservation};
        let fec=if self.fec.is_some(){FecReservation::V3Fec2Fixed}else{FecReservation::FixedOff};
        let wire=self.record_wire_mtu.min(carrier_wire_mtu);
        let inner=FrameBudget::single_business_from_record(wire,fec,true).map_err(|_|Error::Invalid)?;
        if self.native_tx_record_wire_mtu.is_some_and(|old|old!=wire){return Err(Error::Invalid)}
        self.native_tx_record_wire_mtu=Some(wire);
        self.native_tx_business_mtu=Some(inner);
        self.startup_pad_wire_limit=self.startup_pad_wire_limit.min(wire);
        Ok(inner)
    }
    // Only an already authenticated Windows or Linux Game native attach calls this
    // once before starting either kernel worker. No extra lane crypto/PN.
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    pub(crate) fn set_native_startup_padding(&mut self,mode:StartupMode,
        epoch:[u8;16],outer_path_mtu:usize){
        self.set_native_startup_padding_wire(mode,epoch,outer_path_mtu.saturating_sub(40));
    }
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    pub(crate) fn set_native_startup_padding_wire(&mut self,mode:StartupMode,
        epoch:[u8;16],record_wire_mtu:usize){
        if mode==StartupMode::Off{
            self.startup_padding=None;self.startup_pad_wire_limit=0;
            self.startup_pad_last_gc_ms=0;return
        }
        let a=u64::from_be_bytes(epoch[..8].try_into().unwrap());
        let b=u64::from_be_bytes(epoch[8..].try_into().unwrap());
        self.startup_padding=Some(TunnelStartupPadding::new(
            mode,a^b^0x574244_47414d45));
        self.startup_pad_last_gc_ms=0;
        // The selected family's record cap already excludes IP and TCP.
        self.startup_pad_wire_limit=record_wire_mtu
            .min(self.inner_mtu+31+16).min(1536);
    }
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    pub(crate) fn native_startup_padding_mode(&self)->&'static str{
        self.startup_padding.as_ref().map_or("off",|p|p.mode_name())
    }
    /// One logical-session ledger survives every physical-lane rekey.
    pub(crate) fn outer_quality_context(&self)->Option<Arc<OuterQuality>>{
        self.outer_quality.clone()
    }
    pub(crate) fn note_native_outer_tx(&self,positive:u64,uncertain:u64){
        if positive!=0||uncertain!=0{if let Some(q)=self.outer_quality.as_ref(){q.note_tx(positive,uncertain);}}
    }
    pub(crate) fn health_context(&self)->(Instant,Arc<AuthenticatedActivity>){
        (self.health_origin,Arc::clone(&self.health))
    }
    // Authenticated control kind0 shares per-lane AEAD/PN but never enters
    // Game logical source/FEC/TUN. This is a cold control packet at 15s.
    pub(crate) fn seal_native_health(&mut self,slot:u32,idle_ns:u64,
        wire:&mut [u8])->Result<(u64,usize),Error>{
        if self.stopped{return Err(Error::Stopped)}
        let idx=slot.checked_sub(1).and_then(|v|usize::try_from(v).ok())
            .filter(|&v|v<self.lanes.len()).ok_or(Error::Unauthorized)?;
        // Limit only outgoing Health padding for the Linux cold carrier.
        let wire_cap=wire.len().min(self.native_tx_record_wire_mtu.unwrap_or(usize::MAX));
        let wire=&mut wire[..wire_cap];
        let now=self.health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        let quality=self.outer_quality.as_ref().map(|q|q.prepare(now));
        let body=encode_authenticated_health_with_outer_quality_live(idle_ns,None,None,
            wire.len().saturating_sub(31),quality.as_ref()).map_err(|_|Error::Invalid)?;
        if 14+body.len()>wire.len(){return Err(Error::Invalid)}
        wire[14..14+body.len()].copy_from_slice(&body);
        self.lanes[idx].tx.seal_in_place(0,wire,body.len(),0)
            .map_err(|_|Error::Crypto)
    }
    pub(crate) fn receiver_handle(&self)->Arc<Mutex<GameReceiveOwner>>{
        Arc::clone(&self.rx_owner)
    }
    pub(crate) fn game_fec_source_cap(&mut self,baseline:usize)->usize{
        let baseline=self.tx.wide_source_credit(baseline,self.inner_mtu.saturating_add(16),self.inner_mtu.saturating_add(47));
        if baseline==0{return 0}
        #[cfg(feature="fec2_product_record")]
        if let Some(fec)=self.fec.as_mut(){return fec.source_cap(baseline)}
        baseline
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(crate) fn game_fec_generated_bulk_cap(&mut self,_now:MonoNs,baseline:usize)->usize{
        #[cfg(feature="fec2_product_record")]
        if let Some(fec)=self.fec.as_mut(){return fec.generated_bulk_cap(_now,baseline)}
        baseline
    }
    #[cfg(target_os="android")]
    pub(crate) fn note_android_game_raw_short(&mut self,_now:MonoNs,_missed:usize){
        #[cfg(feature="fec2_product_record")]
        if let Some(fec)=self.fec.as_mut(){fec.note_android_raw_short(_now,_missed);}
    }
    // Native Windows only: cap BEFORE Wintun/generated sources are consumed.
    // Linux retains its established mailbox/source admission contract.
    #[cfg(all(feature="fec2_product_record",any(target_os="windows",test)))]
    pub(crate) fn windows_game_fec_source_credit(&mut self,baseline:usize)->usize{
        let max_bytes=self.inner_mtu.saturating_add(16);
        let max_wire=max_bytes.saturating_add(31);
        let baseline=self.tx.wide_source_credit(baseline,max_bytes,max_wire);
        let Some(fec)=self.fec.as_mut()else{return baseline};
        let actual=fec.available_source_credit(baseline);
        if self.tx.staggered(){return actual}
        self.tx.fresh_source_credit(self.arena.source_credit(actual),max_bytes,max_wire)
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="windows",test)))]
    pub(crate) fn game_fec_repair_debt(&self)->(usize,usize){
        self.fec.as_ref().map_or((0,0),|fec|fec.repair_debt())
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="windows",test)))]
    pub(crate) fn enable_game_repair_feedback(&mut self){
        if let Some(fec)=self.fec.as_mut(){fec.enable_repair_feedback();}
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="windows",test)))]
    pub(crate) fn game_repair_feedback_counters(&self)->(u64,u64,u64){
        self.fec.as_ref().map_or((0,0,0),|fec|fec.repair_feedback_counters())
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="windows",test)))]
    pub(crate) fn game_fec_repair_rows(&self)->crate::v4_game_fec::GameRepairRows{
        self.fec.as_ref().map_or_else(Default::default,|fec|fec.repair_rows())
    }
    #[cfg(all(feature="fec2_product_record",target_os="windows"))]
    pub(crate) fn game_fec_repair_work(&self,now:MonoNs,terminal:bool)->crate::v4_game_fec::GameRepairWork{
        self.fec.as_ref().map_or_else(Default::default,|fec|fec.repair_work(now,terminal))
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    pub(crate) fn game_fec_repair_turn_quanta(&self,now:MonoNs)->usize{
        self.fec.as_ref().map_or(4,|f|f.repair_turn_quanta(now))
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    pub(crate) fn game_fec_repair_row_totals(&self)->(u64,u64){
        self.fec.as_ref().map_or((0,0),|f|{
            let c=f.counters();(c.parity_generated,c.parity_kernel_copied)
        })
    }
    pub(crate) fn has_game_fec(&self)->bool{
        #[cfg(feature="fec2_product_record")]
        {self.fec.is_some()}
        #[cfg(not(feature="fec2_product_record"))]
        {false}
    }
    // Reads the actual installed TLS-authorized sender, not env grade or
    // a requested profile. No configuration or fallback is applied.
    pub(crate) fn has_game_fixed6_depth_two(&self)->bool{
        #[cfg(feature="fec2_product_record")]
        {self.fec.as_ref().is_some_and(GameFecTx::is_maximum_depth_two)}
        #[cfg(not(feature="fec2_product_record"))]
        {false}
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn game_actual_parity_copied(&self)->u64{
        self.fec.as_ref().map_or(0,GameFecTx::actual_parity_copied)
    }
    /// Only the original Go TLS-protected BOTH-endpoint fixed profile may
    /// call this BEFORE the network workers start. Game Auto is excluded.
    /// TX and RX FEC remain independent owners, both use one logical FEC
    /// state per direction and still retain separate lane authentication.
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn enable_game_fec(&mut self,profile:u8,server:bool)
        ->Result<(),Error>{
        let depth=crate::v4_fixed_stream::FixedStream::configured_pipeline_depth()
            .ok_or(Error::Invalid)?.max(1);
        self.enable_game_fec_depth(profile,server,depth)
    }
    #[cfg(feature="fec2_product_record")]
    fn enable_game_fec_depth(&mut self,profile:u8,server:bool,depth:usize)
        ->Result<(),Error>{
        if self.stopped||self.fec.is_some()||self.tx.in_use().0!=0{
            return Err(Error::Invalid)
        }
        let mut rx=self.rx_owner.lock().map_err(|_|Error::Stopped)?;
        if rx.stopped||rx.fec.is_some()||!rx.pending.is_empty(){
            return Err(Error::Invalid)
        }
        let scope=VerifiedReceiveEpoch{
            generation:rx.rx_scope.tunnel.generation,
            epoch:rx.rx_scope.epoch,negotiated_features:7,
            direction_s2c:!server,
        };
        let receiver=GameFecRx::new(profile,scope,self.inner_mtu)
            .ok_or(Error::Invalid)?;
        let sender=GameFecTx::new(profile,scope,self.inner_mtu,self.lanes.len(),depth)
            .ok_or(Error::Invalid)?;
        rx.fec=Some(receiver);
        self.fec=Some(sender);
        Ok(())
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn game_fec_counters(&self)
        ->Option<(GameFecCounters,crate::runtime::fec2_owner::OwnerReport)>{
        self.fec.as_ref().map(|f|(f.counters(),f.owner_report()))
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn game_fec_rx_counters(&self)->Option<GameFecCounters>{
        self.rx_owner.lock().ok()?.fec.as_ref().map(|f|f.counters())
    }
    /// Original single Game logical envelope (16B) contains either plaintext
    /// or one typed FEC source/parity symbol. All lane AEAD stays independent.
    fn enqueue(tx:&mut GameTx,arena:&mut Arena,bytes:&[u8],
        inner_mtu:usize,now:MonoNs)->Result<LogicalPacketId,Error>{
        Self::enqueue_policy(tx,arena,bytes,inner_mtu,now,false)
    }
    fn enqueue_policy(tx:&mut GameTx,arena:&mut Arena,bytes:&[u8],
        inner_mtu:usize,now:MonoNs,optional_extra:bool)->Result<LogicalPacketId,Error>{
        if bytes.is_empty()||bytes.len()>inner_mtu{return Err(Error::Invalid)}
        let id=tx.next_packet().ok_or(Error::Stopped)?;
        let packet=wbd_codec::encode_game(id,bytes,inner_mtu+16)
            .map_err(|_|Error::Invalid)?;
        // Hard saturation fallback cancels oldest remaining refs BEFORE
        // borrowing a source slab (including future copies, not deadline
        // expiration). The wide pre-generation guard reduces this fallback.
        if !optional_extra{tx.reserve_game4_first(packet.len(),31+packet.len());}
        let mut slab=arena.allocate().map_err(|_|Error::Capacity)?;
        let end=14+packet.len();
        slab.writable()[14..end].copy_from_slice(&packet);
        let offered=tx.offer(slab,14..end,Mode::Game,31+packet.len(),
            None,now).map_err(|(e,_)|Error::Game(e))?;
        if offered!=Some(id){return Err(Error::Invalid)}
        Ok(id)
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn poll_game_fec(&mut self,now:MonoNs)->Result<usize,Error>{
        if self.stopped{return Err(Error::Stopped)}
        let Some(fec)=self.fec.as_mut()else{return Ok(0)};
        let tx=&mut self.tx;
        let arena=&mut self.arena;
        let mtu=self.inner_mtu;
        // Optional duplicates may use spare seats only, never evict a
        // crowded original GameTx queue. Same source/repair path otherwise.
        let extra_room=tx.in_use().0 < if self.lanes.len()==4{256}else{128};
        fec.poll_with_extra(now,extra_room,|symbol,extra|Self::enqueue_policy(tx,arena,symbol,mtu,now,extra))
    }
    pub fn configure_game4_stagger(&mut self)->Result<(),Error>{
        self.configure_game4_stagger_mode(1)
    }
    pub fn configure_game4_stagger_mode(&mut self,mode:u32)->Result<(),Error>{
        self.configure_game4_stagger_mode_with_backend(mode,false)
    }
    // Cold native Windows startup supplies the validated actual carrier_kind,
    // not an environment/backend preference. NPF/WinDivert keep the old cap.
    pub(crate) fn configure_game4_stagger_mode_with_backend(&mut self,mode:u32,winxdp_native:bool)->Result<(),Error>{
        let cache=Self::h3353_game_wide_cache_requested(mode,
            std::env::var_os("WBD_H3349_GAME_WIDE_CACHE").as_deref(),
            cfg!(target_os="linux"),cfg!(target_os="windows")&&winxdp_native);
        let pressure=std::env::var_os("WBD_H3349_GAME_WIDE_PRESSURE").as_deref()==Some(std::ffi::OsStr::new("1"));
        self.configure_game4_stagger_policy(mode,cache,pressure)
    }
    fn h3353_game_wide_cache_requested(mode:u32,override_value:Option<&std::ffi::OsStr>,linux:bool,winxdp:bool)->bool{
        mode==2&&override_value.map_or(linux||winxdp,|v|v==std::ffi::OsStr::new("1"))
    }
    fn configure_game4_stagger_policy(&mut self,mode:u32,cache:bool,pressure:bool)->Result<(),Error>{
        if mode!=1&&mode!=2{return Err(Error::Invalid)}
        if self.stopped||self.lanes.len()!=4{return Err(Error::Invalid)}
        let jobs=if mode==2&&cache{8192}else{4096};
        #[cfg(feature="fec2_product_record")]
        // Game4 fixed FEC symbols are deep-copied into an independently
        // owned GameTx slab before the encoder can retire a block. Their
        // +60ms data-copy lifetime does NOT pin the encoder's source arena.
        let arena=Arena::new(905,jobs,2048,jobs,jobs*4096)
            .map_err(|_|Error::Capacity)?;
        self.rx_owner.lock().map_err(|_|Error::Stopped)?.rx
            .widen_delivery_window_before_start(65536).map_err(Error::Game)?;
        let offsets=if mode==2{
            [0,4_000_000,50_000_000,140_000_000]
        }else{[0,4_000_000,20_000_000,60_000_000]};
        self.tx.configure_game4_stagger_capacity(offsets,cache,pressure).map_err(Error::Game)?;
        #[cfg(feature="fec2_product_record")]
        {self.arena=arena;}
        Ok(())
    }
    pub fn game4_copy_schedule_mode(&self)->u32{self.tx.copy_schedule_mode()}
    pub fn game4_copy_schedule(&self)->Option<GameCounters>{
        self.tx.staggered().then_some(self.tx.counters())
    }
    pub fn game4_next_due_ns(&self)->Option<u64>{self.tx.next_due_ns()}
    pub(crate) fn game_fec_next_due_ns(&self,now:MonoNs)->Option<u64>{
        #[cfg(feature="fec2_product_record")]
        {self.fec.as_ref().and_then(|fec|fec.next_due_ns(now))}
        #[cfg(not(feature="fec2_product_record"))]
        {let _=now;None}
    }

    pub fn game4_stagger_enabled(&self)->bool{self.tx.staggered()}
    pub fn offer(&mut self,data:&[u8],now:MonoNs)->Result<LogicalPacketId,Error>{
        if self.stopped{return Err(Error::Stopped)}
        if self.native_tx_business_mtu.is_some_and(|cap|data.len()>cap){return Err(Error::Invalid)}
        #[cfg(feature="fec2_product_record")]
        if let Some(fec)=self.fec.as_mut(){
            let tx=&mut self.tx;
            let arena=&mut self.arena;
            let mtu=self.inner_mtu;
            return fec.offer(data,now,|symbol|Self::enqueue(tx,arena,symbol,mtu,now))
        }
        Self::enqueue(&mut self.tx,&mut self.arena,data,self.inner_mtu,now)
    }
    /// Each ready lane gets a distinct AEAD nonce/PN and cipher buffer;
    /// network copy acknowledgement is supplied by the M0 kernel driver.
    /// Real Linux M4 kernel copy reports directly through drain().
    /// Windows original Go must FIRST stage immutable ciphertext, then
    /// report the actual Npcap syscall result by scoped Game logical ID.
    pub fn drain<F>(&mut self,now:MonoNs,mut kernel_copy:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8])->bool{
        self.drain_dispatch(now,32,true,false,|lane,id,pn,wire,_pad,_kind|
            kernel_copy(lane,id,pn,wire))
    }
    // The real Linux Game M4 raw send callback receives the actual sealed
    // per-lane padding length; only a successful kernel send is a receipt.
    // Existing public drain() and Windows staging ABI remain unchanged.
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(crate) fn drain_for_linux_native<F>(&mut self,now:MonoNs,mut kernel_copy:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8],usize)->bool{
        self.drain_dispatch(now,32,true,false,|lane,id,pn,wire,pad,_|kernel_copy(lane,id,pn,wire,pad))
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn stage_for_windows_native<F>(&mut self,now:MonoNs,mut stage:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8],usize)->bool{
        self.drain_dispatch(now,32,false,false,|lane,id,pn,wire,pad,_|stage(lane,id,pn,wire,pad))
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn stage_for_windows_native_with_credit<F>(&mut self,now:MonoNs,credit:usize,mut stage:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8],usize)->bool{
        // Apply credit BEFORE dequeue or PN allocation, not as a callback
        // failure after the original scheduler has popped an entry.
        self.drain_dispatch(now,credit,false,false,|lane,id,pn,wire,pad,_|stage(lane,id,pn,wire,pad))
    }
    /// H3203 observation only: kind is read from the original logical
    /// envelope before AEAD, never inferred from the natural flush phase.
    /// 0 unknown, 1 source, 2 repair (physical copy, not logical receipt).
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn stage_for_windows_native_with_kind<F>(&mut self,now:MonoNs,audit_kind:bool,stage:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8],usize,u8)->bool{
        self.drain_dispatch(now,32,false,audit_kind,stage)
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn stage_for_windows_native_with_credit_and_kind<F>(&mut self,now:MonoNs,credit:usize,audit_kind:bool,stage:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8],usize,u8)->bool{
        self.drain_dispatch(now,credit,false,audit_kind,stage)
    }
    fn fec_copy_kind(payload:&[u8],mtu:usize)->u8{
        match wbd_codec::decode_game(payload,mtu+16).ok().and_then(|(_,body)|body.first().copied()){
            Some(2)=>1,Some(3)=>2,_=>0
        }
    }
    // Game logical sources carry a 16B envelope. FEC wraps the original
    // IPv4 within a typed source symbol; parity has no business flow key.
    #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
    fn startup_source<'a>(game_payload:&'a [u8],inner_mtu:usize,
        fec_enabled:bool)->Option<&'a [u8]>{
        let (_,body)=wbd_codec::decode_game(game_payload,inner_mtu+16).ok()?;
        if !fec_enabled{return Some(body)}
        if body.first().copied()!=Some(2){return None}
        wbd_codec::fec_v2::parse_source(&body[1..],inner_mtu-1)
            .ok().map(|source|source.frame)
    }
    fn drain_dispatch<F>(&mut self,now:MonoNs,budget:usize,
        copied_by_native_kernel:bool,audit_kind:bool,mut kernel_copy:F)->usize
    where F:FnMut(LaneKey,LogicalPacketId,u64,&[u8],usize,u8)->bool{
        if self.stopped{return 0}
        #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
        if let Some(p)=self.startup_padding.as_mut(){
            let ms=now.0/1_000_000;
            if ms.saturating_sub(self.startup_pad_last_gc_ms)>=1000{
                self.startup_pad_last_gc_ms=ms;
                p.expire_coarse(ms); // existing TX tick, no new timer
            }
        }
        let audit_mtu=self.inner_mtu;
        let tx_wire_cap=self.native_tx_record_wire_mtu.unwrap_or(usize::MAX);
        let lanes=&mut self.lanes;
        let scratch=&mut self.wire_scratch;
        #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
        let (padding,pad_wire_limit,inner_mtu)=(&mut self.startup_padding,
            self.startup_pad_wire_limit,self.inner_mtu);
        #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
        let fec_enabled={
            #[cfg(feature="fec2_product_record")]
            {self.fec.is_some()}
            #[cfg(not(feature="fec2_product_record"))]
            {false}
        };
        #[cfg(feature="fec2_product_record")]
        let fec=&mut self.fec;
        let mut actual_native_copied=0u64;
        let processed=self.tx.drain_ready(now,budget,|view|{
            let Some(id)=view.logical_id else{return DispatchOutcome::PressureDrop};
            let Some((lane_index,lane))=lanes.iter_mut().enumerate().find(|(_,l)|l.key==view.lane)
            else{return DispatchOutcome::PressureDrop};
            let len=view.common_payload.len();
            let Some(end)=31usize.checked_add(len)else{
                return DispatchOutcome::PressureDrop
            };
            if end>scratch.len()||end>tx_wire_cap{return DispatchOutcome::PressureDrop}
            // Only TUNNEL Game DATA may consume flow startup slots. Game4
            // copies count as genuine lane records; parity/health never do.
            // The 0-room proposal still advances the existing finite window.
            #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
            let pad=if let Some(state)=padding.as_mut(){
                let room=pad_wire_limit.min(tx_wire_cap).saturating_sub(end).min(scratch.len()-end);
                Self::startup_source(view.common_payload,inner_mtu,fec_enabled)
                    .map_or(0,|ipv4|state.propose(ipv4,now.0/1_000_000,room))
            }else{0};
            #[cfg(not(any(target_os="windows",any(target_os="linux",target_os="android"),test)))]
            let pad=0usize;
            let wire=&mut scratch[..end+pad];
            wire[14..14+len].copy_from_slice(view.common_payload);
            let Ok((pn,n))=lane.tx.seal_in_place(1,wire,len,pad)
            else{return DispatchOutcome::PressureDrop};
            let kind=if audit_kind{Self::fec_copy_kind(view.common_payload,audit_mtu)}else{0};
            if kernel_copy(view.lane,id,pn,&wire[..n],pad,kind){
                if copied_by_native_kernel{actual_native_copied+=1;}
                #[cfg(feature="fec2_product_record")]
                if copied_by_native_kernel {
                    if let Some(f)=fec.as_mut(){f.h3342_m4_copy(id,lane_index);}
                }
                DispatchOutcome::Accepted
            }else{DispatchOutcome::PressureDrop}
        });
        #[cfg(feature="fec2_product_record")]
        if copied_by_native_kernel {
            if let Some(f)=self.fec.as_mut(){
                f.settle_when_quiet(self.tx.in_use().0==0);
            }
        }
        #[cfg(not(feature="fec2_product_record"))]
        let _=copied_by_native_kernel;
        self.note_native_outer_tx(actual_native_copied,0);
        processed
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn note_windows_native_m4_copy(&mut self,id:LogicalPacketId){
        if let Some(f)=self.fec.as_mut(){f.copied(id);}
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn note_h3342_native_m4_copy(&mut self,id:LogicalPacketId,lane:usize){
        if let Some(f)=self.fec.as_mut(){f.h3342_m4_copy(id,lane);}
    }
    #[cfg(feature="fec2_product_record")]
    pub(crate) fn settle_windows_native_m4_batch(&mut self){
        if let Some(f)=self.fec.as_mut(){
            f.settle_when_quiet(self.tx.in_use().0==0);
        }
    }
    /// Synchronous adapter callers preserve the original API. The Linux
    /// worker instead keeps the RX handle once and NEVER takes TX mutex.
    pub fn receive(&mut self,lane_key:LaneKey,mut wire:Vec<u8>)
        ->Result<Option<Vec<u8>>,Error>{
        if self.stopped{return Err(Error::Stopped)}
        self.rx_owner.lock().map_err(|_|Error::Stopped)?
            .receive(lane_key,wire.as_mut_slice())
    }
    pub fn stop(&mut self){
        if self.stopped{return}
        self.stopped=true;
        #[cfg(feature="fec2_product_record")]
        if let Some(f)=self.fec.as_mut(){f.stop()}
        self.tx.stop();self.arena.stop();self.arena.drain_returns();
        #[cfg(any(target_os="windows",any(target_os="linux",target_os="android"),test))]
        {self.startup_padding=None;self.startup_pad_wire_limit=0;}
        if let Ok(mut receiver)=self.rx_owner.lock(){receiver.stop();}
    }
}
#[cfg(test)]
#[test]
fn h3203_kind_is_original_envelope_not_phase(){
    let id=LogicalPacketId(7);
    let source=wbd_codec::encode_game(id,&[2,0],64).unwrap();
    let repair=wbd_codec::encode_game(id,&[3,0],64).unwrap();
    assert_eq!(GameAdapter::fec_copy_kind(&source,64),1);
    assert_eq!(GameAdapter::fec_copy_kind(&repair,64),2);
    assert_eq!(GameAdapter::fec_copy_kind(&[],64),0);
}
#[cfg(test)]
mod tests{
    use super::*;
    use wbd_types::TunnelKey;
    fn keys(n:u8)->DirectionKeys{DirectionKeys{
        aead_key:[n;32],iv:[n.wrapping_add(11);12],hp_key:[n.wrapping_add(21);32]}}
    fn build(n:usize)->GameAdapter{
        let tx=GameScope{tunnel:TunnelKey{slot:4,generation:7},
            epoch:[7;16],direction:FlowDirection::Tx};
        let rx=GameScope{direction:FlowDirection::Rx,..tx};
        GameAdapter::new(tx,rx,(0..n).map(|i|ScopedKeys{
            lane:QualifiedLane{key:LaneKey{tunnel:tx.tunnel,slot:(i+1) as u32,
                generation:7},mss:1400},
            tx:keys((i+1) as u8),rx:keys((i+1) as u8)
        }).collect(),RecordSuite::ChaCha20Poly1305).unwrap()
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    #[test]
    fn h3281_game_native_tx_budget_does_not_narrow_receive(){
        let mut game=build(2);
        let rx_before=game.receiver_handle().lock().unwrap().inner_mtu;
        game.bind_local_tx_outer_mtu(1300,false).unwrap();
        assert_eq!(game.local_tx_outer_mtu(),Some(1300));
        assert!(game.bind_local_tx_outer_mtu(1400,false).is_err());
        // Explicit actual lane wire min after the configured outer cap.
        let business=game.business_mtu(1260).unwrap();
        assert_eq!(game.native_tx_record_wire_mtu,Some(1260));
        assert!(game.offer(&vec![1;business+1],MonoNs(1)).is_err());
        game.offer(&vec![1;business],MonoNs(1_000_000)).unwrap();
        let mut wire=Vec::new();
        assert!(game.drain(MonoNs(2_000_000),|_,_,_,w|{wire.push(w.len());true})>0);
        assert!(wire.iter().all(|&n|n<=1260));
        assert_eq!(game.receiver_handle().lock().unwrap().inner_mtu,rx_before);
        assert_eq!(game.record_wire_mtu,1400);
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    #[test]
    fn h3281_game_fixed6_source_and_repair_fit_actual_tx_cap(){
        let mut game=build(2);
        game.enable_game_fec_depth(6,false,1).unwrap();
        game.bind_local_tx_outer_mtu(1300,false).unwrap();
        let rx_before=game.receiver_handle().lock().unwrap().inner_mtu;
        let business=game.business_mtu(1260).unwrap();
        assert!(game.offer(&vec![1;business+1],MonoNs(1)).is_err());
        let mut wires=Vec::new();
        for i in 0..16u8{
            let t=MonoNs(1000+u64::from(i));
            game.offer(&vec![i;business],t).unwrap();
            game.drain(t,|_,_,_,w|{wires.push(w.len());true});
        }
        assert!(game.poll_game_fec(MonoNs(1030)).unwrap()>0);
        game.drain(MonoNs(1030),|_,_,_,w|{wires.push(w.len());true});
        assert!(game.game_fec_counters().unwrap().0.parity_kernel_copied>0);
        assert!(wires.iter().all(|&n|n<=1260));
        assert_eq!(game.receiver_handle().lock().unwrap().inner_mtu,rx_before);
        game.stop();
    }
    fn rotation_cold(server:bool,lane:u8)->UntrustedColdV4{
        let mut a=[0u8;crate::cold_v4::COLD_V4_LEN];
        let len=a.len() as u16;
        a[..4].copy_from_slice(b"WBCO");
        a[4..6].copy_from_slice(&1u16.to_be_bytes());
        a[6..8].copy_from_slice(&len.to_be_bytes());
        a[8]=u8::from(server);a[9]=lane;a[10]=1;
        a[12..28].fill(1);a[28..44].fill(7);a[44..60].fill(99);
        a[60..62].copy_from_slice(&1400u16.to_be_bytes());
        a[62..64].copy_from_slice(&1400u16.to_be_bytes());
        a[64..96].fill(4);a[96..172].fill(31);a[172..].fill(52);
        UntrustedColdV4::parse(&a).unwrap()
    }
    #[test]
    fn winxdp_rotation_crypto_requires_fresh_peer_then_keeps_old_rx_and_sibling_pn(){
        let mut client=build(4);let mut server=build(4);
        let slot=2;
        let key=client.lanes[slot-1].key;
        // Health uses genuine randomized padding; never compare sizes.
        let mut old_wire=[0u8;512];
        let (_,n)=server.seal_native_health(slot as u32,0,&mut old_wire).unwrap();
        let (sibling_before,_)=client.seal_native_health(3,0,&mut [0u8;512]).unwrap();
        let premature=client.prepare_windows_lane_candidate(rotation_cold(false,slot as u8),false).unwrap();
        assert!(matches!(client.commit_windows_lane_candidate(premature),Err(Error::Unauthorized)));
        let mut a=client.prepare_windows_lane_candidate(rotation_cold(false,slot as u8),false).unwrap();
        let mut b=server.prepare_windows_lane_candidate(rotation_cold(true,slot as u8),true).unwrap();
        assert_eq!(a.slot(),slot-1);
        let mut old_trial=old_wire;
        assert!(a.open_peer(&mut old_trial[..n]).is_err());
        let mut cw=[0u8;512];let mut sw=[0u8;512];
        let (cp,cn)=a.seal_probe(0,&mut cw).unwrap();
        let (sp,sn)=b.seal_probe(0,&mut sw).unwrap();
        assert!(!a.ready());assert!(!b.ready());
        assert!(a.probe_result(cp+1,true).is_err());
        a.probe_result(cp,true).unwrap();
        b.probe_result(sp,true).unwrap();
        let mut duplicate=sw;
        assert!(a.open_peer(&mut sw[..sn]).unwrap().is_none());
        assert!(b.open_peer(&mut cw[..cn]).unwrap().is_none());
        assert!(a.ready()&&b.ready());
        let mut retired=client.commit_windows_lane_candidate(a).unwrap();
        let _server_retired=server.commit_windows_lane_candidate(b).unwrap();
        // The earlier candidate Health PN is still consumed after commit.
        let rx=client.receiver_handle();
        assert!(rx.lock().unwrap().prepare_receive(key,&mut duplicate[..sn]).is_err());
        // A packet in flight on the old tuple can still authenticate once,
        // without being admitted to the new candidate replay window.
        let mut old_duplicate=old_wire;
        assert!(retired.open(&mut old_wire[..n]).unwrap().is_none());
        assert!(retired.open(&mut old_duplicate[..n]).is_err());
        let (new_pn,new_len)=server.seal_native_health(slot as u32,0,&mut sw).unwrap();
        assert_eq!(new_pn,sp+1);
        assert!(rx.lock().unwrap().prepare_receive(key,&mut sw[..new_len]).unwrap().is_none());
        let (sibling_after,_)=client.seal_native_health(3,0,&mut [0u8;512]).unwrap();
        assert_eq!(sibling_after,sibling_before+1);
        let (new_client_pn,_)=client.seal_native_health(slot as u32,0,&mut cw).unwrap();
        assert_eq!(new_client_pn,cp+1);
    }
    fn game_padding_udp()->Vec<u8>{
        let mut p=vec![0u8;44];p[0]=0x45;
        p[2..4].copy_from_slice(&44u16.to_be_bytes());p[8]=64;p[9]=17;
        p[12..16].copy_from_slice(&[10,66,0,2]);
        p[16..20].copy_from_slice(&[198,51,100,33]);
        p[20..22].copy_from_slice(&40555u16.to_be_bytes());
        p[22..24].copy_from_slice(&443u16.to_be_bytes());
        p[24..26].copy_from_slice(&24u16.to_be_bytes());p
    }
    fn game_padding_tls()->Vec<u8>{
        let mut p=vec![0u8;50];p[0]=0x45;
        p[2..4].copy_from_slice(&50u16.to_be_bytes());p[8]=64;p[9]=6;
        p[12..16].copy_from_slice(&[10,66,0,2]);
        p[16..20].copy_from_slice(&[198,51,100,33]);
        p[20..22].copy_from_slice(&40555u16.to_be_bytes());
        p[22..24].copy_from_slice(&443u16.to_be_bytes());
        p[32]=0x50;p[40..45].copy_from_slice(&[22,3,3,0,5]);p
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn windows_game_dispatch_credit_one_leaves_original_sibling_ready(){
        let mut game=build(2);
        let now=MonoNs(100_000_000);
        game.offer(&game_padding_udp(),now).unwrap();
        let mut records=Vec::new();
        assert_eq!(game.stage_for_windows_native_with_credit(now,0,|_,_,_,_,_|panic!("no credit")),0);
        assert_eq!(game.stage_for_windows_native_with_credit(now,1,|lane,id,pn,_,_|{
            records.push((lane,id,pn));true
        }),1);
        assert_eq!(game.stage_for_windows_native_with_credit(now,1,|lane,id,pn,_,_|{
            records.push((lane,id,pn));true
        }),1);
        assert_eq!(game.stage_for_windows_native_with_credit(now,1,|_,_,_,_,_|panic!("no remaining record")),0);
        assert_eq!(records[0].1,records[1].1);
        assert_ne!(records[0].0,records[1].0);
        game.stop();
    }
    #[test]
    fn game2_original_aead_startup_padding_off_tls_flows_and_mtu(){
        let udp=game_padding_udp();let tcp=game_padding_tls();
        for (mode,pkt,expect_pad) in [
            (StartupMode::Off,&udp,false),
            (StartupMode::Tls,&udp,false),
            (StartupMode::Tls,&tcp,true),
            (StartupMode::Flows,&udp,true),
        ]{
            let mut game=build(2);
            game.set_native_startup_padding(mode,[7;16],1460);
            let base=31+16+pkt.len();let mut oversized=false;
            let mut delivered=0usize;
            for i in 0..8{
                let now=MonoNs(100_000_000+i*10_000_000);
                game.offer(pkt,now).unwrap();
                let mut wires=Vec::new();
                game.drain(now,|lane,_,_,wire|{
                    wires.push((lane,wire.to_vec()));true
                });
                assert!(!wires.is_empty());
                for (lane,wire) in wires{
                    assert!(wire.len()<=1400);
                    oversized|=wire.len()>base;
                    let received=game.receive(lane,wire).unwrap();
                    if let Some(bytes)=received{
                        assert_eq!(bytes,pkt.as_slice());delivered+=1;
                    }
                }
            }
            assert_eq!(oversized,expect_pad,"mode={mode:?}");
            assert_eq!(delivered,8,"original authenticated first delivery");
            game.stop();
        }
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn game4_fixed_fec_source_padding_not_parity_original_aead_mtu(){
        let udp=game_padding_udp();
        let mut game=build(4);
        game.configure_game4_stagger().unwrap();
        game.enable_game_fec_depth(3,false,1).unwrap();
        game.set_native_startup_padding(StartupMode::Flows,[8;16],1460);
        let base=31+16+1+10+udp.len();
        let mut padded_source=false;
        for i in 0..8{
            let now=MonoNs(100_000_000+i*10_000_000);
            game.offer(&udp,now).unwrap();
            game.drain(now,|_,_,_,wire|{
                assert!(wire.len()<=1400);
                padded_source|=wire.len()>base;
                true
            });
        }
        assert!(padded_source,"Game4 FEC typed source stayed unpadded");
        game.stop();
    }
    #[test]
    fn h3354_game_outer_quality_counts_physical_attempts_and_shared_lane_health(){
        let mut game=build(2);
        let quality=Arc::new(OuterQuality::new(true));
        game.outer_quality=Some(Arc::clone(&quality));
        let receiver=game.receiver_handle();
        let lane1=LaneKey{tunnel:TunnelKey{slot:4,generation:7},slot:1,generation:7};
        let lane2=LaneKey{slot:2,..lane1};
        let mut opener={
            let mut guard=receiver.lock().unwrap();
            guard.outer_quality=Some(Arc::clone(&quality));
            guard.take_lane_for_worker(lane1).unwrap()
        };
        game.note_native_outer_tx(2,1);
        let mut wire=[0u8;512];
        let (_,n)=game.seal_native_health(1,0,&mut wire).unwrap();
        let mut duplicate=wire;
        let mut invalid=wire;invalid[n-1]^=1;
        assert!(matches!(opener.open(&mut invalid[..n]),Err(Error::Crypto)));
        opener.flush_outer_quality_rx();
        assert_eq!(quality.prepare(0).rx,0);
        assert!(opener.open(&mut wire[..n]).unwrap().is_none());
        assert_eq!(quality.prepare(0).rx,1);
        assert!(matches!(opener.open(&mut duplicate[..n]),Err(Error::Duplicate)));
        opener.flush_outer_quality_rx();
        assert_eq!(quality.prepare(0).rx,2);
        let (_,n)=game.seal_native_health(2,0,&mut wire).unwrap();
        assert!(receiver.lock().unwrap().prepare_receive(lane2,&mut wire[..n]).unwrap().is_none());
        let report=quality.prepare(0);
        assert_eq!((report.tx,report.uncertain,report.rx),(2,1,3));
        // AEAD health did not enter the logical Game delivery or FEC source queue.
        game.stop();
    }
    #[test]
    fn game_health_kind0_has_authenticated_PN_but_no_game_delivery(){
        let mut sender=build(2);
        let (origin,activity)=sender.health_context();
        let mut wire=[0u8;512];
        let (_,size)=sender.seal_native_health(1,20_000_000_000,&mut wire).unwrap();
        let receiver=sender.receiver_handle();
        let mut guard=receiver.lock().unwrap();
        let lane=LaneKey{tunnel:TunnelKey{slot:4,generation:7},slot:1,generation:7};
        assert!(!activity.has_verified_peer_health());
        #[cfg(target_os="windows")]
        let mut replay=wire;
        let mut bad=wire;
        bad[size-1]^=1; // original AEAD tag, not a permitted fake ACK.
        assert!(guard.prepare_receive(lane,&mut bad[..size]).is_err());
        assert!(!activity.has_verified_peer_health());
        assert!(guard.prepare_receive(lane,&mut wire[..size]).unwrap().is_none());
        // Genuine unique AEAD kind0 Health is a proven remote M4 TX
        // even with NO user IPv4, FEC symbol or TUN delivery.
        assert!(activity.has_verified_peer_health());
        #[cfg(target_os="windows")]
        {
            assert_eq!(activity.windows_game_health_received(),1);
            assert!(guard.prepare_receive(lane,&mut replay[..size]).is_err());
            assert_eq!(activity.windows_game_health_received(),1);
        }
        let mut clock=crate::v4_native_health::HealthClock::new(
            crate::v4_native_health::HealthPolicy::default_connected(),0);
        activity.absorb(&mut clock);
        assert!(!clock.unhealthy(origin.elapsed().as_nanos() as u64));
        assert!(guard.pending.is_empty());
    }
    #[test]
    fn game4_stagger_due_fifo_source_immediate_and_tail_not_5ms_expired(){
        let mut game=build(4);
        game.configure_game4_stagger().unwrap();
        assert!(game.game4_stagger_enabled());
        assert_eq!(game.game4_next_due_ns(),None);
        let start=1_000_000u64;
        let first=game.offer(&[0x42;128],MonoNs(start)).unwrap();
        assert_eq!(first.0,0);
        let mut observed=Vec::new();
        assert_eq!(game.drain(MonoNs(start),|lane,id,_,_|{
            observed.push((lane.slot,id.0));true
        }),1); // T0 first copy: zero intentional wait
        assert_eq!(game.drain(MonoNs(start+3_999_999),|_,_,_,_|true),0);
        assert_eq!(game.drain(MonoNs(start+4_000_000),|lane,id,_,_|{
            observed.push((lane.slot,id.0));true
        }),1);
        assert_eq!(game.drain(MonoNs(start+19_999_999),|_,_,_,_|true),0);
        assert_eq!(game.drain(MonoNs(start+20_000_000),|lane,id,_,_|{
            observed.push((lane.slot,id.0));true
        }),1);
        assert_eq!(game.drain(MonoNs(start+59_999_999),|_,_,_,_|true),0);
        assert_eq!(game.drain(MonoNs(start+60_000_000),|lane,id,_,_|{
            observed.push((lane.slot,id.0));true
        }),1);
        assert_eq!(observed.len(),4);
        let proof=game.game4_copy_schedule().unwrap();
        assert_eq!(proof.scheduled,[1;4]);
        assert_eq!(proof.sent,[1;4]);
        assert_eq!(proof.abandoned,[0;4]);
        assert_eq!(game.game4_next_due_ns(),None);
        game.stop();
    }
    #[test]
    fn game4_stagger_wide_50_140_preserves_immediate_source_and_bounded_tail(){
        let mut game=build(4);
        game.configure_game4_stagger_mode(2).unwrap();
        assert_eq!(game.game4_copy_schedule_mode(),2);
        let t=1_000_000u64;
        let id=game.offer(&[0x41;128],MonoNs(t)).unwrap();
        let mut got=Vec::new();
        assert_eq!(game.drain(MonoNs(t),|lane,copy,_,_|{
            got.push((lane.slot,copy.0));true
        }),1);
        for (before,due) in [(3_999_999,4_000_000),
                             (49_999_999,50_000_000),
                             (139_999_999,140_000_000)]{
            assert_eq!(game.drain(MonoNs(t+before),|_,_,_,_|true),0);
            assert_eq!(game.drain(MonoNs(t+due),|lane,copy,_,_|{
                got.push((lane.slot,copy.0));true
            }),1);
        }
        assert_eq!(got,vec![(1,id.0),(2,id.0),(3,id.0),(4,id.0)]);
        let proof=game.game4_copy_schedule().unwrap();
        assert_eq!(proof.scheduled,[1;4]);
        assert_eq!(proof.sent,[1;4]);
        assert_eq!(proof.abandoned,[0;4]);
        assert_eq!(game.game4_next_due_ns(),None);
        game.stop();
        assert_eq!(game.tx.in_use().0,0);
    }
    #[test]
    fn game4_stagger_lanes_fifo_burst_capacity_and_stop(){
        let mut game=build(4);
        game.configure_game4_stagger().unwrap();
        // Multiple overlapping jobs share ONE arena source apiece.
        for i in 0..32u8{
            game.offer(&[i;128],MonoNs(1_000_000+u64::from(i)*1000)).unwrap();
        }
        let mut last=[None;4];
        for now in [1_031_000,5_031_000,21_031_000,61_031_000]{
            game.drain(MonoNs(now),|lane,id,_,_|{
                let pos=(lane.slot-1) as usize;
                if let Some(prev)=last[pos]{assert!(id.0>prev);}
                last[pos]=Some(id.0);true
            });
        }
        assert_eq!(game.game4_copy_schedule().unwrap().abandoned,[0;4]);
        // Stop cancels a pending future copy; it must never outlive generation.
        game.offer(&[0x55;128],MonoNs(70_000_000)).unwrap();
        game.drain(MonoNs(70_000_000),|_,_,_,_|true);
        game.stop();
        assert_eq!(game.drain(MonoNs(150_000_000),|_,_,_,_|true),0);
    }
    #[test]
    fn h3353_wide_cache_cold_backend_scope_and_override(){
        use std::ffi::OsStr;
        for (linux,winxdp,default_wide) in [
            (true,false,true), // Linux native
            (false,true,true), // actual Windows XDP
            (false,false,false), // Android, WinDivert, NPF
        ]{
            for mode in [1,2]{
                for (value,expected) in [(None,default_wide),(Some("0"),false),
                    (Some("1"),true),(Some("invalid"),false)]{
                    assert_eq!(GameAdapter::h3353_game_wide_cache_requested(mode,
                        value.map(OsStr::new),linux,winxdp),mode==2&&expected);
                }
            }
        }
    }
    #[test]
    fn h3349_wide_cache_and_pressure_preserve_four_lane_receipts(){
        let mut game=build(4);
        game.configure_game4_stagger_policy(2,true,true).unwrap();
        // 4300 logical symbols in <140ms: old 4096 cap evicts even
        // before lane4 becomes due. Synthetic monotonic time only.
        let t=1_000_000u64;
        for i in 0..4300u64{
            let now=t+i*32_000;
            assert_eq!(game.game_fec_source_cap(1),1);
            game.offer(&[0x41;128],MonoNs(now)).unwrap();
            game.drain(MonoNs(now),|_,_,_,_|true);
        }
        for i in 4300..8800u64{game.drain(MonoNs(t+i*32_000),|_,_,_,_|true);}
        let c=game.game4_copy_schedule().unwrap();
        assert_eq!(c.scheduled,[4300;4]);assert_eq!(c.sent,[4300;4]);
        assert_eq!(c.capacity_evicted,[0;4]);assert_eq!(c.deadline_expired,[0;4]);
        assert_eq!(game.tx.in_use().0,0);
        // Independent pressure gate on same bounded cache (no generation).
        for _ in 0..(8192-256){game.offer(&[0x42;128],MonoNs(400_000_000)).unwrap();}
        assert_eq!(game.game_fec_source_cap(32),0);
        assert_eq!(game.tx.in_use().0,8192-256);
        game.stop();assert_eq!(game.tx.in_use().0,0);
    }
    #[test]
    fn game4_stagger_capacity_evicts_old_refs_to_admit_new_first(){
        let mut game=build(4);
        game.configure_game4_stagger().unwrap();
        // No draining: fill the exact 4096-job and backing slab cap.
        // Only queued older refs can be canceled to admit the new first.
        for i in 0..4096u32{
            let id=game.offer(&[(i&255) as u8;64],MonoNs(1_000_000)).unwrap();
            assert_eq!(id.0,i as u64);
        }
        assert_eq!(game.tx.in_use().0,4096);
        let id=game.offer(&[0x91;64],MonoNs(1_000_000)).unwrap();
        assert_eq!(id.0,4096);
        let c=game.game4_copy_schedule().unwrap();
        assert_eq!(c.scheduled,[4097;4]);
        assert!(c.abandoned.iter().sum::<u64>()>=4);
        assert_eq!(c.capacity_evicted.iter().sum::<u64>(),
            c.abandoned.iter().sum::<u64>());
        assert_eq!(c.deadline_expired,[0;4]);
        assert_eq!(c.dispatch_pressure,[0;4]);
        assert_eq!(game.tx.in_use().0,4096);
        let mut fresh_first=false;
        // Fair bounded turns progress all lane1 first copies; keep now=T0
        // to isolate capacity vs due scheduling, no wall clock sleeps.
        for _ in 0..129{
            game.drain(MonoNs(1_000_000),|lane,pid,_,_|{
                if pid.0==4096&&lane.slot==1{fresh_first=true;}
                true
            });
        }
        assert!(fresh_first);
        game.stop();
        assert_eq!(game.tx.in_use().0,0);
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn game4_stagger_fixed6_parity_credit_ignores_unrelated_source_ids(){
        let mut tx=build(4);
        tx.enable_game_fec_depth(6,false,1).unwrap();
        tx.configure_game4_stagger().unwrap();
        for i in 0..16u8{
            let t=MonoNs(1_000+u64::from(i));
            tx.offer(&[i;128],t).unwrap();
            tx.drain(t,|lane,_,_,_|lane.slot==1);
        }
        assert!(tx.poll_game_fec(MonoNs(1_030)).unwrap()>0);
        // Parity M4 receipts are still outstanding. The scheduler must
        // wait for the bounded flight expiry or an actual kernel-copy wake,
        // NOT spin on an already matured source block deadline.
        let waiting=tx.game_fec_next_due_ns(MonoNs(1_031)).unwrap();
        assert!(waiting>1_031,"uncredited parity flight must not spin");
        tx.drain(MonoNs(1_031),|_,_,_,_|true);
        let credited=tx.game_fec_counters().unwrap().0.parity_kernel_copied;
        assert!(credited>0);
        // Source IDs later than the active parity quantum must not
        // inflate the parity credit, nor prevent the next real quantum.
        for i in 0..4u8{
            tx.offer(&[i;128],MonoNs(1_032+u64::from(i))).unwrap();
        }
        tx.drain(MonoNs(1_036),|_,_,_,_|true);
        assert_eq!(tx.game_fec_counters().unwrap().0.parity_kernel_copied,credited);
        assert!(tx.poll_game_fec(MonoNs(1_037)).unwrap()>0);
        tx.stop();
        assert_eq!(tx.game_fec_counters().unwrap().1.charged_bytes,0);
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn w137_sparse_fixed6_fec_close_preempts_game4_20ms_copy(){
        let mut game=build(4);
        game.enable_game_fec_depth(6,false,1).unwrap();
        game.configure_game4_stagger().unwrap();
        let start=1_000_000_000u64;
        let original=game.offer(&[0x31;128],MonoNs(start)).unwrap();
        // Genuine first business copy goes immediately, second at 4ms.
        assert_eq!(game.drain(MonoNs(start),|lane,_,_,_|{
            assert_eq!(lane.slot,1);true
        }),1);
        assert_eq!(game.drain(MonoNs(start+4_000_000),|lane,_,_,_|{
            assert_eq!(lane.slot,2);true
        }),1);
        let next_copy=game.game4_next_due_ns().unwrap();
        assert_eq!(next_copy,start+20_000_000);
        let fec_due=game.game_fec_next_due_ns(MonoNs(start+4_000_000))
            .expect("one sparse source must retain FEC close deadline");
        assert!(fec_due>start && fec_due<next_copy,
            "sparse FEC must close before Game4 20ms copy");
        let before=game.game_fec_counters().unwrap().0.parity_offered;
        assert_eq!(game.poll_game_fec(MonoNs(fec_due-1)).unwrap(),0);
        assert!(game.poll_game_fec(MonoNs(fec_due)).unwrap()>0,
            "one source group must close at its original owner deadline");
        assert!(game.game_fec_counters().unwrap().0.parity_offered>before);
        // No copy schedule reconfiguration: later 20/60ms positions remain.
        game.drain(MonoNs(fec_due),|_,_,_,_|true);
        let mut original_third=false;
        for _ in 0..4{
            game.drain(MonoNs(start+20_000_000),|lane,id,_,_|{
                if id==original&&lane.slot==3{original_third=true;}
                true
            });
        }
        assert!(original_third,
            "repair parity must not steal or reschedule the original 20ms copy");
        game.stop();
        assert_eq!(game.game_fec_counters().unwrap().1.charged_bytes,0);
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn game4_fixed6_stagger_parity_does_not_wait_for_all_60ms_copies(){
        let mut game=build(4);
        // Original public config order: authenticated fixed6 first, then
        // apply default 0/4/20/60ms copies before the M4 kernel starts.
        game.enable_game_fec_depth(6,false,1).unwrap();
        game.configure_game4_stagger().unwrap();
        for i in 0..16u8{
            let now=MonoNs(100+u64::from(i));
            game.offer(&[i;128],now).unwrap();
            // Only immediate physical lane1 should dispatch so far.
            assert_eq!(game.drain(now,|lane,_,_,_|{
                assert_eq!(lane.slot,1);true
            }),1);
        }
        // The other three ranks still hold their own GameTx source slabs,
        // so the global GameTx queue CANNOT be empty under steady load.
        assert!(game.tx.in_use().0>=16);
        let first=game.poll_game_fec(MonoNs(120)).unwrap();
        assert!(first>0,"fixed6 first quantum must issue");
        let dispatched=game.drain(MonoNs(121),|lane,_,_,_|{
            assert_eq!(lane.slot,1);true
        });
        assert!(dispatched>0);
        let proof=game.game_fec_counters().unwrap().0;
        assert!(proof.parity_kernel_copied>0);
        assert!(game.tx.in_use().0>=16);
        // This is the previously blocked case: a second parity quantum
        // must progress although the 60ms GameTx copy tails remain queued.
        let second=game.poll_game_fec(MonoNs(122)).unwrap();
        assert!(second>0,"parity blocked by unrelated delayed GameTx refs");
        game.drain(MonoNs(123),|_,_,_,_|true);
        // T+60ms is not misinterpreted as a 5ms-old source deadline.
        game.drain(MonoNs(60_000_200),|_,_,_,_|true);
        assert!(game.game4_copy_schedule().unwrap().sent[3]>0);
        game.stop();
        assert_eq!(game.tx.in_use().0,0);
        assert_eq!(game.game_fec_counters().unwrap().1.charged_bytes,0);
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn w98_shared_fixed_native_m4_batch_commits_all_restored_after_success(){
        for n in [2,4]{
            let mut tx=build(n);
            let mut rx=build(n);
            tx.enable_game_fec_depth(6,false,1).unwrap();
            rx.enable_game_fec_depth(6,true,1).unwrap();
            let mut delivered=Vec::new();
            for i in 0..16u8{
                let msg=vec![i;128];
                let now=MonoNs(100+u64::from(i));
                tx.offer(&msg,now).unwrap();
                tx.drain(now,|lane,id,_,wire|{
                    if id.0>=2&&lane.slot==1{
                        let mut packet=wire.to_vec();
                        let recv=rx.receiver_handle();
                        let mut owner=recv.lock().unwrap();
                        let batch=owner.prepare_fec_batch(lane,&mut packet,now)
                            .unwrap().unwrap();
                        delivered.extend(batch.frames().iter().cloned());
                        owner.finish_fec_batch(batch,true).unwrap();
                    }
                    true
                });
            }
            assert_eq!(delivered.len(),14);
            assert_eq!(tx.poll_game_fec(MonoNs(120)).unwrap(),4);
            tx.drain(MonoNs(121),|lane,_,_,wire|{
                if lane.slot==1{
                    let mut packet=wire.to_vec();
                    let recv=rx.receiver_handle();
                    let mut owner=recv.lock().unwrap();
                    if let Some(batch)=owner.prepare_fec_batch(lane,&mut packet,MonoNs(121))
                        .unwrap(){
                        delivered.extend(batch.frames().iter().cloned());
                        owner.finish_fec_batch(batch,true).unwrap();
                    }
                }
                true
            });
            assert_eq!(delivered.len(),16);
            assert_eq!(delivered.iter().filter(|f|*f==&vec![0;128]).count(),1);
            assert_eq!(delivered.iter().filter(|f|*f==&vec![1;128]).count(),1);
            tx.stop();rx.stop();
        }
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn w98_game_fixed_split_tx_rx_shared_recovery_native_only(){
        for n in [2,4]{
            let mut tx=build(n);
            let mut rx=build(n);
            tx.enable_game_fec_depth(6,false,1).unwrap();
            rx.enable_game_fec_depth(6,true,1).unwrap();
            let mut delivered=Vec::new();
            for i in 0..16u8{
                let msg=vec![i;128];
                let now=MonoNs(100+u64::from(i));
                assert_eq!(tx.offer(&msg,now).unwrap().0,u64::from(i));
                tx.drain(now,|lane,id,_,wire|{
                    if id.0!=0&&lane.slot==1{
                        let mut packet=wire.to_vec();
                        let recv=rx.receiver_handle();
                        delivered.extend(recv.lock().unwrap()
                            .receive_fec_at(lane,&mut packet,now).unwrap());
                    }
                    true
                });
            }
            assert_eq!(delivered.len(),15);
            assert_eq!(tx.poll_game_fec(MonoNs(120)).unwrap(),4);
            tx.drain(MonoNs(121),|lane,_,_,wire|{
                if lane.slot==1{
                    let mut packet=wire.to_vec();
                    let recv=rx.receiver_handle();
                    delivered.extend(recv.lock().unwrap()
                        .receive_fec_at(lane,&mut packet,MonoNs(121)).unwrap());
                }
                true
            });
            assert_eq!(delivered.len(),16);
            assert_eq!(delivered.iter().filter(|v|*v==&vec![0;128]).count(),1);
            let stats=rx.game_fec_rx_counters().unwrap();
            assert_eq!(stats.recovered_candidate,1);
            assert_eq!(stats.source_first_candidate,15);
            assert!(tx.game_fec_counters().unwrap().0.parity_kernel_copied>0);
            tx.stop();rx.stop();
            assert_eq!(tx.game_fec_counters().unwrap().1.charged_bytes,0);
        }
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn w98_fec_pending_source_keeps_first_delivery_before_parity(){
        let mut tx=build(2);
        tx.enable_game_fec_depth(6,false,1).unwrap();
        let frame=vec![1u8;128];
        assert_eq!(tx.offer(&frame,MonoNs(10)).unwrap().0,0);
        assert_eq!(tx.drain(MonoNs(11),|_,_,_,_|true),2);
        assert_eq!(tx.poll_game_fec(MonoNs(15)).unwrap(),0);
        tx.stop();
        assert!(matches!(tx.poll_game_fec(MonoNs(16)),Err(Error::Stopped)));
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn game_p2_independent_flights_recover_both_blocks(){
        for n in [2,4]{
            let mut tx=build(n);
            let mut rx=build(n);
            tx.enable_game_fec_depth(6,false,2).unwrap();
            rx.enable_game_fec_depth(6,true,2).unwrap();
            let mut delivered=Vec::new();
            for i in 0..32u8{
                let now=MonoNs(100+u64::from(i));
                tx.offer(&[i;128],now).unwrap();
                tx.drain(now,|lane,id,_,wire|{
                    if id.0>=2&&lane.slot==1{
                        let mut packet=wire.to_vec();
                        delivered.extend(rx.receiver_handle().lock().unwrap()
                            .receive_fec_at(lane,&mut packet,now).unwrap());
                    }
                    true
                });
            }
            assert_eq!(delivered.len(),30);
            assert_eq!(tx.poll_game_fec(MonoNs(140)).unwrap(),4);
            // The first flight has not been copied. The second may still
            // emit independently without waiting for the first.
            assert_eq!(tx.poll_game_fec(MonoNs(141)).unwrap(),4);
            assert!(tx.game_fec_next_due_ns(MonoNs(142)).unwrap()>142);
            tx.drain(MonoNs(143),|lane,_,_,wire|{
                if lane.slot==1{
                    let mut packet=wire.to_vec();
                    delivered.extend(rx.receiver_handle().lock().unwrap()
                        .receive_fec_at(lane,&mut packet,MonoNs(143)).unwrap());
                }
                true
            });
            assert_eq!(delivered.len(),32);
            for i in 0..32u8{assert_eq!(delivered.iter().filter(|v|**v==vec![i;128]).count(),1);}
            assert_eq!(rx.game_fec_rx_counters().unwrap().recovered_candidate,2);
            assert!(tx.game_fec_counters().unwrap().0.parity_kernel_copied>=8);
            tx.stop();rx.stop();
            assert_eq!(tx.game_fec_counters().unwrap().1.charged_bytes,0);
        }
    }
    #[test]
    fn game_tun_write_failure_does_not_commit_logical_delivery(){
        for n in [2,4]{
            let mut game=build(n);
            game.offer(b"deliver-only-after-tun",MonoNs(1)).unwrap();
            let mut copies=Vec::new();
            game.drain(MonoNs(2),|lane,_,_,wire|{
                copies.push((lane,wire.to_vec()));true
            });
            let rx=game.receiver_handle();
            let mut receiver=rx.lock().unwrap();
            let (first_lane,mut first_wire)=copies.remove(0);
            let failed=receiver.prepare_receive(first_lane,&mut first_wire)
                .unwrap().unwrap();
            // Kernel write fails: the payload is NOT in the delivered bitmap.
            assert_eq!(receiver.pending.len(),1);
            receiver.finish_receive(failed,false).unwrap();
            assert!(receiver.pending.is_empty());
            let (other_lane,mut other_wire)=copies.remove(0);
            let mut alternate=receiver.prepare_receive(other_lane,&mut other_wire)
                .unwrap().expect("another independently authenticated lane may deliver");
            assert_eq!(alternate.payload(),b"deliver-only-after-tun");
            receiver.finish_receive(alternate,true).unwrap();
            assert!(receiver.pending.is_empty());
            // An additional authenticated lane is a true duplicate only
            // AFTER a successful write; every per-lane AEAD remains unique.
            if n==4{
                let (lane,mut wire)=copies.remove(0);
                assert!(receiver.prepare_receive(lane,&mut wire).unwrap().is_none());
            }
            drop(receiver);
            game.stop();
        }
    }
    #[test]
    fn w143_lane_opener_single_replay_owner_before_shared_tun_commit(){
        for n in [2,4]{
            let mut tx=build(n);
            let mut rx=build(n);
            let key=tx.offer(b"w143-lane-owned",MonoNs(1)).unwrap();
            let mut copies=Vec::new();
            assert_eq!(tx.drain(MonoNs(2),|lane,_,_,wire|{
                copies.push((lane,wire.to_vec()));true
            }),n);
            let owner=rx.receiver_handle();
            let (lane0,mut wire0)=copies.remove(0);
            let (lane1,mut wire1)=copies.remove(0);
            let mut opener0=owner.lock().unwrap().take_lane_for_worker(lane0)
                .unwrap();
            let mut opener1=owner.lock().unwrap().take_lane_for_worker(lane1)
                .unwrap();
            assert!(matches!(owner.lock().unwrap().take_lane_for_worker(lane0),
                Err(Error::Unauthorized)),"same replay state cannot be detached twice");
            let mut broken=wire0.clone();
            *broken.last_mut().unwrap()^=1;
            assert!(matches!(opener0.open(&mut broken),Err(Error::Crypto)));
            let mut sealed_replay=wire0.clone();
            let (id,payload)=opener0.open(&mut wire0).unwrap().unwrap();
            assert_eq!(id,key);
            let mut candidate=owner.lock().unwrap()
                .prepare_opened_receive(lane0,id,payload).unwrap().unwrap();
            assert_eq!(candidate.payload(),b"w143-lane-owned");
            assert!(matches!(opener0.open(&mut sealed_replay),Err(Error::Duplicate)),
                "replay MUST present unchanged sealed ciphertext");
            let (other_id,other_payload)=opener1.open(&mut wire1).unwrap().unwrap();
            assert_eq!(other_id,key);
            assert!(owner.lock().unwrap().prepare_opened_receive(
                lane1,other_id,other_payload).unwrap().is_none(),
                "pending source suppresses parallel cross-lane delivery");
            owner.lock().unwrap().finish_receive(candidate,false).unwrap();
            if n==4 {
                let (lane2,mut wire2)=copies.remove(0);
                let mut opener2=owner.lock().unwrap().take_lane_for_worker(lane2)
                    .unwrap();
                let (third_id,third_payload)=opener2.open(&mut wire2).unwrap().unwrap();
                let received=owner.lock().unwrap().prepare_opened_receive(
                    lane2,third_id,third_payload).unwrap().unwrap();
                owner.lock().unwrap().finish_receive(received,true).unwrap();
                let (lane3,mut wire3)=copies.remove(0);
                let mut opener3=owner.lock().unwrap().take_lane_for_worker(lane3)
                    .unwrap();
                let (id3,payload3)=opener3.open(&mut wire3).unwrap().unwrap();
                assert!(owner.lock().unwrap().prepare_opened_receive(
                    lane3,id3,payload3).unwrap().is_none(),
                    "after TUN-success commit another fully authenticated copy must be deduped");
            }
            tx.stop();rx.stop();
        }
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn w143_lane_opener_fixed6_shared_decoder_partial_tun_failure_recovery(){
        let mut tx=build(4);
        let mut rx=build(4);
        tx.enable_game_fec_depth(6,false,1).unwrap();
        rx.enable_game_fec_depth(6,true,1).unwrap();
        tx.offer(&[0x65;128],MonoNs(10)).unwrap();
        let mut copies=Vec::new();
        tx.drain(MonoNs(11),|lane,_,_,wire|{
            copies.push((lane,wire.to_vec()));true
        });
        assert_eq!(copies.len(),4);
        let owner=rx.receiver_handle();
        let (lane0,mut wire0)=copies.remove(0);
        let (lane1,_wire1)=copies.remove(0);
        let mut opener0=owner.lock().unwrap().take_lane_for_worker(lane0).unwrap();
        let mut opener1=owner.lock().unwrap().take_lane_for_worker(lane1).unwrap();
        let (id,payload)=opener0.open(&mut wire0).unwrap().unwrap();
        let batch=owner.lock().unwrap().prepare_opened_fec_batch(
            lane0,id,payload,MonoNs(11)).unwrap().unwrap();
        assert!(!batch.frames().is_empty());
        owner.lock().unwrap().finish_fec_batch(batch,false).unwrap();
        // Failed TUN write MUST NOT mark the logical Game symbol
        // delivered; that does not imply an already-mutated FEC decoder
        // must accept the exact same source symbol a second time.
        {
            let shared=owner.lock().unwrap();
            assert!(shared.rx.first_delivery_candidate(
                shared.rx_scope,lane0,id).unwrap());
        }
        // A fresh unique symbol on lane1 still enters one shared FEC owner.
        tx.offer(&[0x66;128],MonoNs(13)).unwrap();
        let mut fresh=None;
        tx.drain(MonoNs(14),|lane,_,_,wire|{
            if lane==lane1 {fresh=Some(wire.to_vec());}
            true
        });
        let mut sealed=fresh.expect("fresh source on second physical lane");
        let (fresh_id,fresh_payload)=opener1.open(&mut sealed).unwrap().unwrap();
        assert_ne!(fresh_id,id);
        let batch=owner.lock().unwrap().prepare_opened_fec_batch(
            lane1,fresh_id,fresh_payload,MonoNs(14)).unwrap().unwrap();
        assert!(!batch.frames().is_empty());
        owner.lock().unwrap().finish_fec_batch(batch,true).unwrap();
        tx.stop();rx.stop();
    }
    #[test]
    fn game_pending_delivery_survives_sibling_window_retirement(){
        let mut game=build(2);
        game.offer(b"first",MonoNs(1)).unwrap();
        let mut copies=Vec::new();
        game.drain(MonoNs(2),|lane,_,_,wire|{
            copies.push((lane,wire.to_vec()));true
        });
        let rx=game.receiver_handle();
        let mut owner=rx.lock().unwrap();
        let (lane0,mut wire0)=copies.remove(0);
        let (lane1,_)=copies.remove(0);
        let first=owner.prepare_receive(lane0,&mut wire0).unwrap().unwrap();
        let id=first.id;
        // Simulate the first writer descheduled after admission, with
        // a sibling committing an authenticated later logical packet.
        let later=owner.prepare_opened_receive(lane1,
            LogicalPacketId(id.0+4096),b"later").unwrap().unwrap();
        owner.finish_receive(later,true).unwrap();
        assert!(matches!(owner.rx.first_delivery_candidate(
            owner.rx_scope,lane0,id),Err(GameError::Stale)));
        owner.finish_receive(first,true).unwrap();
        assert!(matches!(owner.prepare_opened_receive(lane1,id,b"first"),
            Err(Error::Game(GameError::Stale))));
        assert!(owner.pending.is_empty());
        drop(owner);game.stop();
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn game_pending_delivery_fec_survives_sibling_window_retirement(){
        let mut tx=build(2);
        let mut rx=build(2);
        tx.enable_game_fec_depth(6,false,1).unwrap();
        rx.enable_game_fec_depth(6,true,1).unwrap();
        tx.offer(&[0x65;128],MonoNs(10)).unwrap();
        let mut copies=Vec::new();
        tx.drain(MonoNs(11),|lane,_,_,wire|{
            copies.push((lane,wire.to_vec()));true
        });
        let (lane0,mut wire0)=copies.remove(0);
        let (lane1,_)=copies.remove(0);
        let handle=rx.receiver_handle();
        let mut owner=handle.lock().unwrap();
        let first=owner.prepare_fec_batch(lane0,&mut wire0,MonoNs(11))
            .unwrap().unwrap();
        assert!(!first.frames().is_empty());
        let id=first.id;
        // Model a sibling's already committed authenticated symbol.
        let scope=owner.rx_scope;
        let slab=owner.arena.allocate().unwrap();
        owner.rx.first_delivery(scope,lane1,LogicalPacketId(id.0+4096),slab)
            .map_err(|(e,_)|e).unwrap();
        assert!(matches!(owner.rx.first_delivery_candidate(scope,lane0,id),
            Err(GameError::Stale)));
        owner.finish_fec_batch(first,true).unwrap();
        assert!(matches!(owner.rx.first_delivery_candidate(scope,lane1,id),
            Err(GameError::Stale)));
        assert!(owner.pending.is_empty());
        drop(owner);tx.stop();rx.stop();
    }
    #[test]
    fn game_pending_tun_write_suppresses_concurrent_duplicate_without_early_commit(){
        let mut game=build(4);
        game.offer(b"inflight",MonoNs(1)).unwrap();
        let mut copies=Vec::new();
        game.drain(MonoNs(2),|lane,_,_,wire|{
            copies.push((lane,wire.to_vec()));true
        });
        let rx=game.receiver_handle();
        let mut receiver=rx.lock().unwrap();
        let (lane0,mut wire0)=copies.remove(0);
        let first=receiver.prepare_receive(lane0,&mut wire0).unwrap().unwrap();
        let (lane1,mut wire1)=copies.remove(0);
        assert!(receiver.prepare_receive(lane1,&mut wire1).unwrap().is_none());
        receiver.finish_receive(first,false).unwrap();
        let (lane2,mut wire2)=copies.remove(0);
        let mut next=receiver.prepare_receive(lane2,&mut wire2)
            .unwrap().expect("failed TUN write did not poison shared dedup");
        assert_eq!(next.payload(),b"inflight");
        receiver.finish_receive(next,true).unwrap();
        drop(receiver);
        game.stop();
    }
    #[test]
    fn game_reused_tx_scratch_mixed_lengths_across_lanes_and_rx_duplicate_precheck(){
        let mut sender=build(4);
        let mut receiver=build(4);
        for (step,len) in [128usize,1260,77,1200,60,1300].iter().enumerate(){
            let payload=vec![(step+11) as u8;*len];
            let now=MonoNs((step as u64)*20);
            sender.offer(&payload,now).unwrap();
            let mut wires=Vec::new();
            let written=sender.drain(MonoNs(now.0+1),|lane,_,_,wire|{
                wires.push((lane,wire.to_vec()));true
            });
            assert_eq!(written,4);
            let mut delivered=Vec::new();
            for (lane,wire) in wires{
                if let Some(data)=receiver.receive(lane,wire).unwrap(){delivered.push(data)}
            }
            assert_eq!(delivered,vec![payload]);
        }
        sender.stop();receiver.stop();
    }
    #[test]
    fn game_receive_owner_progress_while_tx_adapter_lock_held(){
        use std::sync::mpsc;
        use std::time::Duration;
        let mut game=build(2);
        game.offer(b"no-tx-lock-hol",MonoNs(0)).unwrap();
        let mut copies=Vec::new();
        game.drain(MonoNs(1),|lane,_,_,wire|{
            copies.push((lane,wire.to_vec()));true
        });
        let (lane,mut wire)=copies.remove(0);
        let rx=game.receiver_handle();
        let game=Arc::new(Mutex::new(game));
        let hold_tx=game.lock().unwrap();
        let (tx,ch)=mpsc::channel();
        let worker=std::thread::spawn(move||{
            let result=rx.lock().unwrap().receive(lane,wire.as_mut_slice());
            tx.send(result).unwrap();
        });
        // Receive while TX lock is STILL held: do not create a deadlock
        // by allowing RX to access the legacy combined GameAdapter mutex.
        let outcome=ch.recv_timeout(Duration::from_millis(750));
        drop(hold_tx);
        worker.join().unwrap();
        assert_eq!(outcome.unwrap().unwrap(),Some(b"no-tx-lock-hol".to_vec()));
        game.lock().unwrap().stop();
    }
    #[test]
    fn game_rx_aeAD_tag_failure_not_replay_or_malformed(){
        let mut game=build(2);
        game.offer(b"first",MonoNs(0)).unwrap();
        let mut wires=Vec::new();
        game.drain(MonoNs(1),|lane,_,_,wire|{
            wires.push((lane,wire.to_vec()));true
        });
        let (lane,wire)=wires.remove(0);
        let mut tampered=wire.clone();
        *tampered.last_mut().unwrap()^=1;
        assert!(matches!(game.receive(lane,tampered),Err(Error::Crypto)));
        assert_eq!(game.receive(lane,wire.clone()).unwrap(),Some(b"first".to_vec()));
        assert!(matches!(game.receive(lane,wire),Err(Error::Duplicate)));
        assert!(matches!(game.receive(lane,vec![0;3]),Err(Error::Invalid)));
        game.stop();
    }
    #[test]
    fn game_mtu_uses_negotiated_record_budget_above_old1200(){
        let mut game=build(2);
        assert_eq!(game.inner_mtu(),1353); // authenticated record1400 -31 -16
        assert!(matches!(game.offer(&vec![7;1354],MonoNs(0)),Err(Error::Invalid)));
        let data=vec![7;1353];
        game.offer(&data,MonoNs(1)).unwrap();
        let mut copies=Vec::new();
        assert_eq!(game.drain(MonoNs(2),|lane,_,_,wire|{
            assert_eq!(wire.len(),1400);copies.push((lane,wire.to_vec()));true
        }),2);
        let (lane,wire)=copies.pop().unwrap();
        assert_eq!(game.receive(lane,wire).unwrap(),Some(data));
        game.stop();
    }
    #[test]
    fn m0_game_2_4_independent_record_pn_and_cross_lane_first_delivery(){
        for n in [2,4] {
            let mut game=build(n);
            assert_eq!(game.offer(b"business",MonoNs(0)).unwrap(),LogicalPacketId(0));
            let mut sends=Vec::new();
            assert_eq!(game.drain(MonoNs(1),|lane,id,pn,wire|{
                sends.push((lane,id,pn,wire.to_vec()));true
            }),n);
            assert_eq!(sends.len(),n);
            assert!(sends.iter().all(|x|x.1==LogicalPacketId(0)&&x.2==0));
            assert!(sends.iter().any(|x|x.3!=sends[0].3));
            sends.reverse();let mut accepted=Vec::new();
            for (lane,_,_,wire) in sends{
                if let Some(bytes)=game.receive(lane,wire).unwrap(){accepted.push(bytes);}
            }
            assert_eq!(accepted,vec![b"business".to_vec()]);
            game.stop();
            assert!(matches!(game.offer(b"retry",MonoNs(2)),Err(Error::Stopped)));
        }
    }
    #[test]
    fn m0_game_four_lane_stalled_copy_never_hol_other_lanes(){
        let mut game=build(4);
        game.offer(b"one",MonoNs(0)).unwrap();
        let mut sent=Vec::new();
        game.drain(MonoNs(1),|lane,_,_,wire|{
            if lane.slot==1{return false}
            sent.push((lane,wire.to_vec()));true
        });
        assert_eq!(game.counters().lane_copy_drop,1);
        assert_eq!(sent.len(),3);
        let (lane,wire)=sent.pop().unwrap();
        assert_eq!(game.receive(lane,wire).unwrap(),Some(b"one".to_vec()));
        game.offer(b"two",MonoNs(2)).unwrap();
        let mut newer=Vec::new();
        game.drain(MonoNs(3),|lane,_,_,wire|{
            newer.push((lane,wire.to_vec()));true
        });
        assert_eq!(newer.len(),4);
        let (lane,wire)=newer.pop().unwrap();
        assert_eq!(game.receive(lane,wire).unwrap(),Some(b"two".to_vec()));
        game.stop();
    }    #[test]
    fn m0_private_go_game_2_4_real_tls_independent_native_first_delivery(){
        use std::path::Path;
        let Ok(dir)=std::env::var("WBD_GAME_TLS_FIXTURE_DIR") else {
            // Real TLS fixture is required by the combined GitHub Actions
            // harness. Ordinary local native suite cannot claim this proof.
            return
        };
        let mut cases=0;
        for n in [2,4] {
            let mut read=|side:&str|->Vec<UntrustedColdV4>{
                (1..=n).map(|i|{
                    let path=Path::new(&dir).join(format!("game{n}-{side}-{i}.cold"));
                    let bytes=std::fs::read(path).expect("actual original Go TLS cold fixture");
                    UntrustedColdV4::parse(&bytes).expect("real original Go TLS cold grammar")
                }).collect()
            };
            let tunnel=TunnelKey{slot:14,generation:n as u32};
            let mut client=GameAdapter::from_private_original_go_tls(
                read("client"),false,tunnel,7).expect("client real Go TLS");
            let mut server=GameAdapter::from_private_original_go_tls(
                read("server"),true,tunnel,7).expect("server real Go TLS");
            assert_eq!(client.offer(b"actual-original-Go-TLS",MonoNs(0)).unwrap(),LogicalPacketId(0));
            let mut wires=Vec::new();
            assert_eq!(client.drain(MonoNs(1),|lane,id,pn,wire|{
                wires.push((lane,id,pn,wire.to_vec()));true
            }),n);
            assert_eq!(wires.len(),n);
            let mut seen=Vec::new();
            for (lane,id,pn,wire) in wires.into_iter().rev(){
                assert_eq!(id,LogicalPacketId(0));assert_eq!(pn,0);
                if let Some(payload)=server.receive(lane,wire).unwrap(){
                    seen.push(payload)
                }
            }
            assert_eq!(seen,vec![b"actual-original-Go-TLS".to_vec()]);
            server.offer(b"server-back",MonoNs(2)).unwrap();
            let mut back=Vec::new();
            assert_eq!(server.drain(MonoNs(3),|lane,_,_,wire|{
                back.push((lane,wire.to_vec()));true
            }),n);
            let mut received=Vec::new();
            for (lane,wire) in back.into_iter().rev(){
                if let Some(msg)=client.receive(lane,wire).unwrap(){received.push(msg)}
            }
            assert_eq!(received,vec![b"server-back".to_vec()]);
            let mut forged=read("client");
            forged[1]=UntrustedColdV4::parse(&std::fs::read(
                Path::new(&dir).join(format!("game{n}-client-1.cold"))
            ).unwrap()).unwrap();
            assert!(matches!(
                GameAdapter::from_private_original_go_tls(forged,false,tunnel,7),
                Err(Error::Unauthorized)));
            assert!(matches!(
                GameAdapter::from_private_original_go_tls(read("client"),true,tunnel,7),
                Err(Error::Unauthorized)));
            client.stop();server.stop();
            assert!(matches!(client.offer(b"stale",MonoNs(4)),Err(Error::Stopped)));
            println!("M0_ORIGINAL_GO_TLS_GAME_NATIVE_AEAD_PN_FIRST_DELIVERY_PASS lanes={n} independent_exporters=1 original_tls_fixture=1 REAL_M4_RAW_TUN_FIRST_APP_NOT_RUN=1");
            cases+=1;
        }
        assert_eq!(cases,2);
    }

}
