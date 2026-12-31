//! Game2/4 single bidirectional native owner; cold Go TLS lane handoff.
//! Original independent Go TLS lanes and the SINGLE Linux GameAdapter
//! remain the sole cryptographic/FEC authorities. Go has no steady packet
//! callbacks. Every M4 outcome is an actual Npcap driver receipt.
use super::*;
#[path="v4_windows_game_outer.rs"]
mod outer;
use std::sync::atomic::{AtomicBool,AtomicI32,AtomicU32,AtomicU64,Ordering};
use std::sync::{Arc,Mutex,OnceLock};
use std::collections::{BTreeMap,VecDeque};
use std::sync::mpsc::{sync_channel,SyncSender,Receiver,TryRecvError,TrySendError};
use std::time::{Instant,Duration};
use crate::v4_windows_native_split::{NativeSplitWorker,NativeDecision,NativeReverse,ColdSplitSourceV1};
use crate::v4_windows_native_dns_tunnel::TunnelDnsMap;
use crate::v4_client_startup_padding::StartupMode;
use crate::v4_rust_tcp::delayed_retrans::{H3299Copies,SourceKind};
use std::thread::{self,JoinHandle};
use crate::v4_native_health::{HealthClock,HealthPolicy,ControlDue,GameLaneActivity};
use wbd_platform::windows_native_io::{
    self as io,NpcapRx,NpcapTx,NpcapFns,WintunRx,WintunTx,
    WintunFns,WakeEvent,ReadResult,WaitResult,NativeIoError,
};
use wbd_platform::ipv4_tcp::{PacketPersona,SackRange32};
#[cfg(test)]
use wbd_platform::ipv4_tcp::{build_bytes,Ipv4Tuple,Presentation};
#[cfg(test)]
use wbd_platform::rx_ipv4_tcp::{parse_data_packet,TrustedRx};
use super::native_runtime::{RxCommand as GameRxCommand,RxStep as GameRxStep,RxOwner as GameRxOwner,WbdWinNativeAttachV1,WbdWinNativeStatsV1,rust_tcp::{NormalTcp,TcpRx,ReturnTx,ReturnRx,return_channel}};
use super::native_runtime::health_tx::{carrier_wait_ms,health_attempt_next_cursor,next_active_health_slot,HealthPriorityProgress,PriorityOutcome};
const FRAME_CAP:usize=2304;
#[cfg(feature="winxdp_native_trial")]
use super::carrier_io::{WinTx,WinRx};
#[cfg(feature="winxdp_native_trial")]
type GameTx=WinTx;
#[cfg(not(feature="winxdp_native_trial"))]
type GameTx=Vec<NpcapTx>;
#[cfg(feature="winxdp_native_trial")]
type GameRx=WinRx;
#[cfg(not(feature="winxdp_native_trial"))]
type GameRx=Vec<NpcapRx>;
#[cfg(feature="winxdp_native_trial")]
type CaptureFns=[usize;6];
#[cfg(not(feature="winxdp_native_trial"))]
type CaptureFns=NpcapFns;
const NPF_CAP:usize=65535+64;
const MAX_IPV4:usize=2048;
const EARLY_CAP:usize=256;
const BATCH:usize=io::NPF_QUEUE_PACKETS;
// XdpRx lends 32 receive descriptors; NPF_QUEUE_PACKETS is the TX quantum.
#[cfg(feature="winxdp_native_trial")]
const GAME_XDP_RX_QUANTUM:usize=32;
// Game4 OFF offers four physical copies per source. Use current physical
// staging seats; one positive seat still permits first delivery progress.
fn game_source_limit(credit:usize,lanes:usize,fec:bool)->usize{
    if lanes==4&&!fec&&credit!=0{(credit/4).max(1).min(BATCH)}else{credit.min(BATCH)}
}
// Same cold-control status as the original Normal native owner.
const AUTHENTICATED_PEER_DEAD:i32=6;
// Linux Game FEC services up to four ready SIMD quanta after one source turn.
// WinDivert may use the same four total quanta, prioritizing existing
// real repair work before the fresh source turn when ready.
// Candidate: all genuine WinDivert fixed Game profiles use actual row
// scheduling and loss feedback by default. Exact 0 retains the historical
// B/row-only comparison; other carriers and Game Off cannot activate them.
fn h3315_feedback_scope(row_mode:bool,lanes:usize)->bool{
    row_mode&&matches!(lanes,2|4)
}
fn h3315_feedback_selected(value:Option<&std::ffi::OsStr>)->bool{
    value.is_none_or(|v|v==std::ffi::OsStr::new("1"))
}
fn h3314_row_selected(divert_fec:bool,value:Option<&std::ffi::OsStr>)->bool{
    divert_fec&&value.is_none_or(|v|v==std::ffi::OsStr::new("1"))
}
fn h3329_game_work_selected(winxdp:bool,fec:bool,lanes:usize,value:Option<&std::ffi::OsStr>)->bool{
    // Selected actual WinXDP Game Fixed scope only. An explicit comparison
    // flag cannot silently replace the separate WinDivert production path.
    winxdp&&fec&&matches!(lanes,2|4)&&value.is_none_or(|v|v==std::ffi::OsStr::new("1"))
}
fn game_due_quantum_limit(l3:bool,fec:bool)->usize{
    if l3&&fec{4}else{1}
}
// An idle Game2/4 tunnel has no periodic TX timer. Only real Game4/FEC
// deadlines, Npcap-derived ACK wake, new Wintun sources or Stop wake TX.
fn game_wait_timeout_ms(now_ns:u64,next_due_ns:Option<u64>)->u32{
    next_due_ns.map(|due|{
        due.saturating_sub(now_ns).div_ceil(1_000_000)
            .max(1).min(u64::from(u32::MAX-1)) as u32
    }).unwrap_or(u32::MAX)
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWinGameExtraLaneV3 {
    pub owner:u64,
    pub initial_tx_seq:u32,
    pub initial_rx_seq:u32,
    pub local_port:u16,
    pub peer_port:u16,
    pub rx_capture:usize,
    pub tx_capture:usize,
    pub npcap:CaptureFns,
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWinGameNativeAttachV3{
    pub version:u32,pub size:u32,
    pub group:u64,pub lanes:u32,pub fec:u32,
    pub disable_outer_repair:u32, // 0=default ON, 1=real no optional DATA shadow
    pub first:WbdWinNativeAttachV1,
    pub extra:[WbdWinGameExtraLaneV3;3],
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWinGameNativeAttachV4 {
    pub version:u32,pub size:u32,
    pub game:WbdWinGameNativeAttachV3,
    pub split:ColdSplitSourceV1,
}
// V5 extends the authenticated cold-only Game V4. Keep the same last
// word: bits 0-1 are startup padding (0=off, 1=tls, 2=flows),
// bit 2 selects authenticated small-strict. V3/V4 stay flow-fair.
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWinGameNativeAttachV5 {
    pub version:u32,pub size:u32,
    pub game:WbdWinGameNativeAttachV3,
    pub split:ColdSplitSourceV1,
    pub cold_options:u32,
}
#[derive(Clone,Copy)]
struct LaneConfig{
    owner:u64,tx_seq:u32,rx_seq:u32,
    flow:GoFlow,
    rx_capture:usize,tx_capture:usize,npcap:CaptureFns,
}
struct GameCounters{
    outer_quality:Option<Arc<crate::v4_native_health::OuterQuality>>,
    lane_activity:GameLaneActivity,
    stop:AtomicBool,err:AtomicI32,workers:AtomicU32,tx:AtomicU64,
    rx:AtomicU64,after:AtomicU64,rejected:AtomicU64,
    ack:[AtomicU32;4],ack_sent:[AtomicU32;4],tx_seq:[AtomicU32;4],
    authenticated_future:[AtomicU32;4],
    sack:[[AtomicU64;4];4],
    first_due_entry:AtomicBool,first_send_failure:AtomicBool,
    #[cfg(feature="winxdp_native_trial")]
    download_diag:bool,
    #[cfg(feature="winxdp_native_trial")]
    download_bp:[AtomicU64;6],
}
impl GameCounters{
    fn new(lanes:&[LaneConfig],clock:Instant)->Self{
        Self{outer_quality:None,lane_activity:GameLaneActivity::new(lanes.len(),clock),stop:AtomicBool::new(false),err:AtomicI32::new(0),workers:AtomicU32::new(1),
            tx:AtomicU64::new(0),rx:AtomicU64::new(0),
            after:AtomicU64::new(0),rejected:AtomicU64::new(0),
            ack:std::array::from_fn(|i|AtomicU32::new(lanes.get(i).map_or(0,|x|x.rx_seq))),
            ack_sent:std::array::from_fn(|i|AtomicU32::new(lanes.get(i).map_or(0,|x|x.rx_seq))),
            tx_seq:std::array::from_fn(|i|AtomicU32::new(lanes.get(i).map_or(0,|x|x.tx_seq))),
            authenticated_future:std::array::from_fn(|_|AtomicU32::new(0)),
            sack:std::array::from_fn(|_|std::array::from_fn(|_|AtomicU64::new(0))),
            first_due_entry:AtomicBool::new(false),first_send_failure:AtomicBool::new(false),
            #[cfg(feature="winxdp_native_trial")]
            download_diag:option_env!("WBD_XDP_PRESSURE_LAB")==Some("1")&&
                std::env::var("WBD_XDP_GAME_DOWNLOAD_DIAG").ok().as_deref()==Some("1"),
            #[cfg(feature="winxdp_native_trial")]
            download_bp:std::array::from_fn(|_|AtomicU64::new(0)),
        }
    }
    fn note_outer_tx(&self,positive:usize,uncertain:bool){
        if let Some(q)=self.outer_quality.as_ref(){q.note_tx(positive as u64,u64::from(uncertain));}
    }
    fn snapshot(&self,workers:u32)->WbdWinNativeStatsV1{
        WbdWinNativeStatsV1{
            version:1,size:std::mem::size_of::<WbdWinNativeStatsV1>() as u32,
            tx_copied:self.tx.load(Ordering::Relaxed),
            rx_delivered:self.rx.load(Ordering::Acquire),
            tx_after_rx:self.after.load(Ordering::Relaxed),
            rejected:self.rejected.load(Ordering::Relaxed),
            worker_error:self.err.load(Ordering::Acquire),workers,
        }
    }
}
// Game Windows and Linux use exactly the same bounded authenticated
// presentation-only ACK ledger. No M2 feedback or TUN ordered-delivery gate.
use crate::v4_presentation_ack::{NativePresentationAck as AckLedger,presentation_game_ack_due};
enum GameTcpColdCommand{
    Prepare(SyncSender<Result<u16,i32>>),
    Enable(u16,SyncSender<Result<u16,i32>>),
}
// Cold TLS for ONE candidate port runs through the existing two native
// carrier owners. No second ring reader, no Go access to a live XSK.
// Only candidate frames enter this FIFO; active siblings keep the fast path.
#[cfg(feature="winxdp_native_trial")]
struct GameColdCandidate {
    transport:super::cold_port::NativeColdPort,
    proof:Mutex<Option<NativeCandidateProof>>,
    staged:AtomicBool,
    divert_adopted_port:AtomicU32,
    probe_needed:AtomicBool,
    promotion:AtomicU32, // 0 idle, 1 requested, 2 RX parked, 3 TX switched, 4 grace
    grace_ms:AtomicU32,
    switched:Mutex<Option<GameLaneHandoff>>,
    last_promoted:AtomicU64,last_retired:AtomicU64,
    early:Mutex<VecDeque<(u32,Vec<u8>)>>,
}
#[cfg(feature="winxdp_native_trial")]
struct NativeCandidateProof{
    prepared:game::PreparedWinGameLane,
    lane:LaneConfig,
    ack:AckLedger,
    probe_sent:bool,
    divert_tx:Option<GameTx>,
}
#[cfg(feature="winxdp_native_trial")]
struct GameLaneHandoff{
    slot:usize,next:LaneConfig,ack:AckLedger,old:LaneConfig,
    retired:game::RetiredWinGameLane,deadline:Instant,promoted_ms:u64,
}
#[cfg(feature="winxdp_native_trial")]
fn game_retirement_ready(divert:bool,grace_elapsed:bool,tx_proven:bool,rx_proven:bool)->bool{
    grace_elapsed&&(!divert||(tx_proven&&rx_proven))
}
#[cfg(feature="winxdp_native_trial")]
impl GameColdCandidate {
    fn new(raw_rx:usize,lanes:&[LaneConfig],divert:bool)->Result<Self,i32>{
        let ports=std::array::from_fn(|i|lanes.get(i).map_or(0,|l|l.flow.client_port));
        let transport=if divert{super::cold_port::NativeColdPort::new_divert(raw_rx,ports,lanes[0].flow)?}
            else{super::cold_port::NativeColdPort::new(raw_rx,ports,lanes[0].flow)};
        Ok(Self{transport,
            proof:Mutex::new(None),staged:AtomicBool::new(false),divert_adopted_port:AtomicU32::new(0),probe_needed:AtomicBool::new(false),
            promotion:AtomicU32::new(0),grace_ms:AtomicU32::new(0),switched:Mutex::new(None),
            last_promoted:AtomicU64::new(0),last_retired:AtomicU64::new(0),early:Mutex::new(VecDeque::new())})
    }
    fn begin(&self,port:u16)->Result<(),i32>{
        if self.promotion.load(Ordering::Acquire)!=0||self.divert_adopted_port.load(Ordering::Acquire)!=0{return Err(BAD_STAGE)}
        self.transport.begin(port)
    }
    fn close(&self,port:u16,rx_wake:Option<&WakeEvent>)->Result<(),i32>{
        if self.port.load(Ordering::Acquire)!=u32::from(port){return Err(INVALID)}
        {
            let mut proof=self.proof.lock().map_err(|_|BAD_STAGE)?;
            *proof=None;
            self.staged.store(false,Ordering::Release);
            self.probe_needed.store(false,Ordering::Release);
        }
        if self.divert_adopted_port.load(Ordering::Acquire)==u32::from(port){
            if let Some(wake)=rx_wake{
                wake.wake().map_err(|_|BAD_STAGE)?;
                let until=Instant::now()+Duration::from_secs(2);
                while self.divert_adopted_port.load(Ordering::Acquire)!=0{
                    if Instant::now()>=until{return Err(BAD_STAGE)}
                    std::thread::sleep(Duration::from_millis(1));
                }
            }else{
                // Stop already joined RX; no remaining live borrowed batch.
                self.transport.remove_live(port)?;
                self.divert_adopted_port.store(0,Ordering::Release);
            }
        }
        self.transport.close(port)?;
        self.early.lock().map_err(|_|BAD_STAGE)?.clear();
        Ok(())
    }
    // Only the original native TX worker seals and sends candidate Health.
    // No fresh DATA waits for this probe or its reverse receipt.
    fn send_probe(&self,cfg:&WbdWinNativeAttachV1,npf:&mut GameTx,c:&GameCounters,id:&mut u16)->Result<(),i32>{
        if !self.probe_needed.load(Ordering::Acquire){return Ok(())}
        let mut p=match self.proof.try_lock(){
            Ok(v)=>v,Err(std::sync::TryLockError::WouldBlock)=>return Ok(()),
            Err(_)=>return Err(BAD_STAGE),
        };
        let Some(p)=p.as_mut()else{return Ok(())};
        let divert=p.divert_tx.is_some();
        let sender=p.divert_tx.as_mut().unwrap_or(npf);
        if p.probe_sent{return Ok(())}
        match sender.credit(1){
            Ok(0)=>return Ok(()),Ok(_)=>{},
            Err(_) if divert=>{self.probe_needed.store(false,Ordering::Release);return Ok(())},
            Err(_)=>return Err(BAD_STAGE),
        }
        let mut wire=[0u8;512];let mut frame=[0u8;FRAME_CAP];
        let (pn,n)=p.prepared.crypto.seal_probe(0,&mut wire).map_err(|_|BAD_STAGE)?;
        let bytes=wire_frame(cfg,&p.lane,p.lane.tx_seq,p.ack.ack(),&wire[..n],*id,&mut frame)?;
        *id=id.wrapping_add(1);
        let outcome=if divert{
            match sender.send_batch(&[bytes]){
                Ok(v)=>v,
                Err(e)=>{
                    if e==wbd_platform::TxError::IoUncertain{c.note_outer_tx(0,true);}
                    p.prepared.crypto.probe_result(pn,false).map_err(|_|BAD_STAGE)?;
                    self.probe_needed.store(false,Ordering::Release);
                    return Ok(()) // isolated cold B failure never stops siblings
                }
            }
        }else{send_lane(sender,p.prepared.slot(),&[bytes])?};
        let copied=outcome.accepted_prefix==1&&outcome.uncertain_index.is_none();
        p.prepared.crypto.probe_result(pn,copied).map_err(|_|BAD_STAGE)?;
        // Candidate positive already counted by its shared adapter.
        if outcome.uncertain_index.is_some(){c.note_outer_tx(0,true);}
        if copied{p.lane.tx_seq=p.lane.tx_seq.wrapping_add(n as u32);p.probe_sent=true;
            self.probe_needed.store(false,Ordering::Release);}
        if outcome.error.is_some_and(|e|e!=wbd_platform::TxError::WouldBlock){
            if divert{self.probe_needed.store(false,Ordering::Release);}else{return Err(BAD_STAGE)}
        }
        Ok(())
    }
    // Called only by the original TX owner after its last staged driver batch.
    fn promote_tx(&self,cfg:&WbdWinGameNativeAttachV3,lanes:&mut [LaneConfig],
        group:&Arc<Mutex<game::WinGameGroup>>,outer:&Arc<Mutex<outer::GameOuter>>,
        c:&GameCounters,active:&mut [bool],ack_last:&mut [u64;4],
        future_sent:&mut [u32;4],rx_wake:&WakeEvent,npf:&mut GameTx)->Result<(),i32>{
        if self.promotion.load(Ordering::Acquire)!=2{return Ok(())}
        let p=self.proof.lock().map_err(|_|BAD_STAGE)?.take().ok_or(BAD_STAGE)?;
        let slot=p.prepared.slot();
        let next=p.lane;let old=lanes[slot];
        if self.transport.is_divert(){npf.divert_replace_port(old.flow.client_port,next.flow.client_port).map_err(|_|BAD_STAGE)?;}
        let retired={
            let mut g=group.lock().map_err(|_|BAD_STAGE)?;
            game::commit_native_lane_candidate(&mut g,cfg.group,p.prepared)?
        };
        outer.lock().map_err(|_|BAD_STAGE)?.replace_lane(slot,
            (next.owner>>32) as u32,cfg.first.path_mtu,next.tx_seq)?;
        lanes[slot]=next;active[slot]=true;
        c.tx_seq[slot].store(next.tx_seq,Ordering::Release);
        c.ack[slot].store(p.ack.ack(),Ordering::Release);
        c.ack_sent[slot].store(next.rx_seq,Ordering::Release);
        c.authenticated_future[slot].store(0,Ordering::Release);
        for (field,sack) in c.sack[slot].iter().zip(p.ack.sacks4()){
            field.store(sack.map_or(0,|s|(u64::from(s.start)<<32)|u64::from(s.end)),Ordering::Release);
        }
        ack_last[slot]=0;future_sent[slot]=0;
        let grace=self.grace_ms.load(Ordering::Acquire);
        *self.switched.lock().map_err(|_|BAD_STAGE)?=Some(GameLaneHandoff{
            slot,next,ack:p.ack,old,retired,deadline:Instant::now()+Duration::from_millis(u64::from(grace)),promoted_ms:0});
        self.promotion.store(3,Ordering::Release);
        rx_wake.wake().map_err(|_|BAD_STAGE)
    }
}
#[cfg(feature="winxdp_native_trial")]
impl std::ops::Deref for GameColdCandidate{
    type Target=super::cold_port::NativeColdPort;
    fn deref(&self)->&Self::Target{&self.transport}
}
#[link(name="kernel32")]
unsafe extern "system"{fn GetCurrentThreadId()->u32;}

struct GameSession{
    stop:Arc<WakeEvent>,tx_wake:Arc<WakeEvent>,rx_wake:Arc<WakeEvent>,
    early:Arc<Mutex<VecDeque<(usize,u32,Vec<u8>)>>>,
    counters:Arc<GameCounters>,
    tx:JoinHandle<i32>,
    repair_enabled:bool, // read back from constructed actual GameOuter
    first_owner:u64,epoch:[u8;16],luid:u64,ifindex:u32,
    tcp_control:Option<SyncSender<GameTcpColdCommand>>,
    #[cfg(feature="winxdp_native_trial")]
    cold_candidate:Option<Arc<GameColdCandidate>>,
}
static GAME_NATIVE:OnceLock<Mutex<BTreeMap<u64,GameSession>>>=OnceLock::new();
fn sessions()->&'static Mutex<BTreeMap<u64,GameSession>>{
    GAME_NATIVE.get_or_init(||Mutex::new(BTreeMap::new()))
}
fn configs(c:&WbdWinGameNativeAttachV3)->Result<(Arc<Mutex<game::WinGameGroup>>,Vec<LaneConfig>),i32>{
    if c.version!=3||c.size as usize!=std::mem::size_of::<WbdWinGameNativeAttachV3>()||
        !matches!(c.lanes,2|4)||c.group==0||c.fec>1||
        c.disable_outer_repair>1||
        c.first.version!=1||
        c.first.size as usize!=std::mem::size_of::<WbdWinNativeAttachV1>()||
        c.first.wintun_session==0||c.first.wintun_read_event==0||
        c.first.luid==0||c.first.ifindex==0||c.first.carrier_kind>1{return Err(INVALID)}
    #[cfg(not(feature="winxdp_native_trial"))]
    if c.first.carrier_kind!=0{return Err(INVALID)}
    let extra=&c.extra[..c.lanes as usize-1];
    let owners=std::iter::once(c.first.owner).chain(extra.iter().map(|x|x.owner)).collect::<Vec<_>>();
    let (group,flows)=game::native_game_group(c.group,c.first.epoch,c.first.luid,
        c.first.ifindex,c.first.path_mtu,&owners)?;
    if flows.len()!=owners.len(){return Err(INVALID)}
    let first=&c.first;
    if !carrier::matches_attach(&flows[0],first.local_ip,first.peer_ip,
        first.local_port,first.peer_port){return Err(INVALID)}
    let mut a=Vec::with_capacity(c.lanes as usize);
    a.push(LaneConfig{
        owner:first.owner,tx_seq:first.initial_tx_seq,rx_seq:first.initial_rx_seq,
        flow:flows[0],rx_capture:first.rx_capture,tx_capture:first.tx_capture,npcap:first.npcap,
    });
    for (x,&flow) in extra.iter().zip(&flows[1..]){
        if !carrier::matches_attach(&flow,first.local_ip,first.peer_ip,x.local_port,x.peer_port){
            return Err(INVALID)
        }
        a.push(LaneConfig{owner:x.owner,tx_seq:x.initial_tx_seq,rx_seq:x.initial_rx_seq,
            flow,rx_capture:x.rx_capture,tx_capture:x.tx_capture,npcap:x.npcap})
    }
    if a.iter().any(|x|x.owner==0||x.rx_capture==0||x.tx_capture==0){return Err(INVALID)}
    if a.iter().enumerate().any(|(i,x)|
        a.iter().skip(i+1).any(|y|x.owner==y.owner||x.flow.client_port==y.flow.client_port)
    ){return Err(INVALID)}
    #[cfg(feature="winxdp_native_trial")]
    if a.iter().any(|l|l.npcap!=[0;6]||l.rx_capture!=a[0].rx_capture||l.tx_capture!=a[0].tx_capture){return Err(INVALID)}
    Ok((group,a))
}
#[inline]
fn send_lane(npf:&mut GameTx,_lane:usize,frames:&[&[u8]])->Result<wbd_platform::TxBatchOutcome,i32>{
    #[cfg(not(feature="winxdp_native_trial"))]
    {Ok(npf[_lane].send_batch(frames))}
    #[cfg(feature="winxdp_native_trial")]
    {let mut result=npf.send_batch(frames).map_err(|_|BAD_STAGE)?;
     if npf.failed(){result.error=Some(wbd_platform::TxError::IoFailed)}
     Ok(result)}
}
#[inline]
fn retire_tx_carrier(active:&mut [bool],lane:usize){
    #[cfg(not(feature="winxdp_native_trial"))]
    {let _=retire_game_tx_lane(active,lane);}
    #[cfg(feature="winxdp_native_trial")]
    {let _=lane;active.fill(false);}
}
fn wire_frame<'a>(cfg:&WbdWinNativeAttachV1,l:&LaneConfig,
    seq:u32,ack:u32,wire:&[u8],id:u16,out:&'a mut [u8],
)->Result<&'a [u8],i32>{
    cfg.tx(&l.flow).frame(seq,ack,id,carrier::Payload::Record(wire),out)
        .map_err(|rc|{
            static FIRST_WIRE_ERROR:AtomicBool=AtomicBool::new(false);
            if !FIRST_WIRE_ERROR.swap(true,Ordering::AcqRel){
                eprintln!("M0_PLAN027_GAME_DUE_FAULT stage=wire_frame_build_bytes wire_len={} path_mtu={} seq={} local_port={} rc={rc}",wire.len(),cfg.path_mtu,seq,l.flow.client_port);
            }
            rc
        })
}
fn game_send_failure(c:&GameCounters,stage:&str,rc:i32,
    r:&game::WbdWindowsGameRecordV4,cfg:&WbdWinNativeAttachV1,
    origin:&str,
)->i32{
    if !c.first_send_failure.swap(true,Ordering::AcqRel){
        eprintln!("M0_PLAN027_GAME_DUE_FAULT first_failure=1 stage={stage} origin={origin} lane={} pn={} cipher_len={} path_mtu={} logical_id={} rc={rc}",r.lane,r.pn,r.length,cfg.path_mtu,r.logical_id);
    }
    rc
}
#[cfg(feature="winxdp_native_trial")]
fn settle_game_row_original(group:u64,cfg:&WbdWinNativeAttachV1,
    owner:&Arc<Mutex<game::WinGameGroup>>,outer:&Arc<Mutex<outer::GameOuter>>,
    c:&GameCounters,r:&game::WbdWindowsGameRecordV4,idx:usize,seq:u32,ack:u32,
    copied:bool,origin:&str)->Result<(),i32>{
    let rc={
        let mut g=owner.lock().map_err(|_|game_send_failure(c,"m4_owner_lock",BAD_STAGE,r,cfg,origin))?;
        game::game_m4_result_group(&mut g,group,r.lane,r.logical_id,r.pn,copied)
    };
    if rc!=OK{return Err(game_send_failure(c,"m4_receipt",rc,r,cfg,origin))}
    if copied{
        outer.lock().map_err(|_|BAD_STAGE)?
            .on_firstsend(idx,r.pn,seq,&r.wire[..r.length as usize])
            .map_err(|rc|game_send_failure(c,"on_firstsend",rc,r,cfg,origin))?;
        c.tx_seq[idx].fetch_add(r.length,Ordering::Release);
        c.ack_sent[idx].store(ack,Ordering::Release);
        c.tx.fetch_add(1,Ordering::Relaxed);
        if c.rx.load(Ordering::Acquire)>0{c.after.fetch_add(1,Ordering::Relaxed);}
    }
    Ok(())
}
// WinDivert's shared NETWORK send handle takes packed IP datagrams from
// every lane. Keep the original lane ordering, but don't spend an IOCTL and
// the M4/outer locks on each small lane-specific ready subset. No wait or
// second staging queue: only the records already returned by the Game owner.
#[cfg(feature="winxdp_native_trial")]
fn send_divert_game_ready(group:u64,cfg:&WbdWinNativeAttachV1,
    owner:&Arc<Mutex<game::WinGameGroup>>,outer:&Arc<Mutex<outer::GameOuter>>,
    lanes:&[LaneConfig],npf:&mut GameTx,c:&GameCounters,
    records:&[game::WbdWindowsGameRecordV4],ip_id:&mut u16,origin:&str,
    clocks:&mut [(u64,Option<(Instant,bool)>)],
)->Result<(),i32>{
    // Exactly the same lane-major order as the original loop. Batches can
    // span lane boundaries; every lane's own FIFO/sequence stays unchanged.
    let mut next=(0..lanes.len()).flat_map(|idx|
        records.iter().filter(move|r|r.lane as usize==idx+1));
    loop{
        let mut selected:[Option<&game::WbdWindowsGameRecordV4>;BATCH]=[None;BATCH];
        let mut count=0;
        for slot in &mut selected{
            if let Some(row)=next.next(){*slot=Some(row);count+=1;}else{break}
        }
        if count==0{break}
        let mut seq:[u32;4]=std::array::from_fn(|i|c.tx_seq[i].load(Ordering::Acquire));
        let ack:[u32;4]=std::array::from_fn(|i|c.ack[i].load(Ordering::Acquire));
        let mut seqs=[0u32;BATCH];
        let offset=carrier::staging_offset(&lanes[0].flow,true);
        let layout:[usize;BATCH]=std::array::from_fn(|i|selected[i].map_or(0,|r|offset+r.length as usize));
        let mut batch=npf.reserve(count).map_err(|_|BAD_STAGE)?;
        batch.prepare_lengths(&layout[..count]).map_err(|_|BAD_STAGE)?;
        let attempt_at=Instant::now();
        for i in 0..count{
            let r=selected[i].unwrap();
            let idx=r.lane as usize-1;
            seqs[i]=seq[idx];
            let n=wire_frame(cfg,&lanes[idx],seq[idx],ack[idx],&r.wire[..r.length as usize],
                *ip_id,batch.frame(i))?.len();
            if n!=layout[i]{return Err(BAD_STAGE)}
            *ip_id=ip_id.wrapping_add(1);
            seq[idx]=seq[idx].wrapping_add(r.length);
        }
        // WinDivert success is all or unknown; unknown returns fatal even
        // if its driver supplied a processed-byte count. Never forge prefix.
        let outcome=batch.submit(&layout[..count]).map_err(|_|BAD_STAGE)?;
        c.note_outer_tx(outcome.accepted_prefix,outcome.uncertain_index.is_some());
        if outcome.accepted_prefix!=count||outcome.uncertain_index.is_some()||outcome.error.is_some()||npf.failed(){
            return Err(BAD_STAGE)
        }
        {
            let mut g=owner.lock().map_err(|_|BAD_STAGE)?;
            game::native_game_m4_result_batch(&mut g,group,&selected[..count],count)
                .map_err(|(i,rc)|game_send_failure(c,"m4_divert_batch_receipt",rc,selected[i].unwrap(),cfg,origin))?;
        }
        {
            let mut m=outer.lock().map_err(|_|BAD_STAGE)?;
            for i in 0..count{
                let r=selected[i].unwrap();
                let idx=r.lane as usize-1;
                m.on_firstsend(idx,r.pn,seqs[i],&r.wire[..r.length as usize])
                    .map_err(|rc|game_send_failure(c,"on_firstsend_divert_batch",rc,r,cfg,origin))?;
                c.tx_seq[idx].fetch_add(r.length,Ordering::Release);
                c.ack_sent[idx].store(ack[idx],Ordering::Release);
                if let Some((_,stamp))=clocks.iter_mut().find(|(key,_)|*key==r.logical_id){
                    if stamp.is_none()||!stamp.is_some_and(|(_,ok)|ok){*stamp=Some((attempt_at,true));}
                }
            }
            c.tx.fetch_add(count as u64,Ordering::Relaxed);
            if c.rx.load(Ordering::Acquire)>0{c.after.fetch_add(count as u64,Ordering::Relaxed);}
        }
    }
    Ok(())
}
fn send_records(group:u64,cfg:&WbdWinNativeAttachV1,
    owner:&Arc<Mutex<game::WinGameGroup>>,
    outer:&Arc<Mutex<outer::GameOuter>>,
    lanes:&[LaneConfig],npf:&mut GameTx,c:&GameCounters,
    records:Vec<game::WbdWindowsGameRecordV4>,ip_id:&mut u16,
    active:&mut [bool],origin:&str,_lab_batch:bool,
    clocks:&mut [(u64,Option<(Instant,bool)>)],
)->Result<usize,i32>{
    let total=records.len();
    if origin=="due" && !records.is_empty() &&
        !c.first_due_entry.swap(true,Ordering::AcqRel){
        let first=&records[0];
        eprintln!("M0_PLAN027_GAME_DUE_FAULT stage=send_records_entry origin=due batch={} lane={} pn={} cipher_len={} path_mtu={} logical_id={}",
            total,first.lane,first.pn,first.length,cfg.path_mtu,first.logical_id);
    }
    for r in &records{
        if r.lane==0||r.lane as usize>lanes.len(){
            return Err(game_send_failure(c,"lane",INVALID,r,cfg,origin))
        }
        if r.length<32||r.length>1536{
            return Err(game_send_failure(c,"cipher_length",INVALID,r,cfg,origin))
        }
    }
    #[cfg(feature="winxdp_native_trial")]
    if cfg.is_l3()&&active.iter().all(|&v|v){
        send_divert_game_ready(group,cfg,owner,outer,lanes,npf,c,&records,ip_id,origin,clocks)?;
        return Ok(total)
    }
    // Preserve order within each original physical lane; all input rows
    // are already ready. No waiting for another lane or future FEC row.
    for idx in 0..lanes.len(){
        let mut next=records.iter().filter(|r|r.lane as usize==idx+1);
        loop{
            let mut selected:[Option<&game::WbdWindowsGameRecordV4>;BATCH]=[None;BATCH];
            let mut count=0usize;
            for slot in &mut selected{
                if let Some(r)=next.next(){*slot=Some(r);count+=1;}else{break}
            }
            if count==0{break}
            let ack=c.ack[idx].load(Ordering::Acquire);
            let mut seq=c.tx_seq[idx].load(Ordering::Acquire);
            let mut seqs=[0u32;BATCH];
            let mut lengths=[0usize;BATCH];
            let attempt_at=Instant::now();
            #[cfg(not(feature="winxdp_native_trial"))]
            let outcome={
                let mut frames=[[0u8;FRAME_CAP];BATCH];
                if active[idx]{
                    for i in 0..count{
                        let r=selected[i].unwrap();seqs[i]=seq;
                        lengths[i]=wire_frame(cfg,&lanes[idx],seq,ack,&r.wire[..r.length as usize],
                            *ip_id,&mut frames[i]).map_err(|rc|game_send_failure(c,"wire_frame",rc,r,cfg,origin))?.len();
                        *ip_id=ip_id.wrapping_add(1);seq=seq.wrapping_add(r.length);
                    }
                    let ready:[&[u8];BATCH]=std::array::from_fn(|i|&frames[i][..lengths[i]]);
                    Some(send_lane(npf,idx,&ready[..count])?)
                }else{None}
            };
            #[cfg(feature="winxdp_native_trial")]
            let outcome=if active[idx]{
                let mut result=match npf.reserve(count){
                    Ok(mut batch)=>{
                        if cfg.is_l3(){
                            let offset=carrier::staging_offset(&lanes[idx].flow,true);
                            let layout:[usize;BATCH]=std::array::from_fn(|i|selected[i].map_or(0,|r|offset+r.length as usize));
                            batch.prepare_lengths(&layout[..count]).map_err(|_|BAD_STAGE)?;
                        }
                        for i in 0..count{
                            let r=selected[i].unwrap();seqs[i]=seq;
                            lengths[i]=wire_frame(cfg,&lanes[idx],seq,ack,&r.wire[..r.length as usize],
                                *ip_id,batch.frame(i)).map_err(|rc|game_send_failure(c,"wire_frame",rc,r,cfg,origin))?.len();
                            *ip_id=ip_id.wrapping_add(1);seq=seq.wrapping_add(r.length);
                        }
                        batch.submit(&lengths[..count]).map_err(|_|BAD_STAGE)?
                    },
                    Err(e)=>wbd_platform::TxBatchOutcome{accepted_prefix:0,uncertain_index:None,error:Some(e)},
                };
                if npf.failed(){result.error=Some(wbd_platform::TxError::IoFailed)}
                Some(result)
            }else{None};
            let copied_prefix=outcome.as_ref().map_or(0,|x|x.accepted_prefix);
            if let Some(o)=outcome.as_ref(){c.note_outer_tx(o.accepted_prefix,o.uncertain_index.is_some());}
            if outcome.is_some(){
                for (i,r) in selected[..count].iter().enumerate(){
                    let id=r.unwrap().logical_id;
                    if let Some((_,stamp))=clocks.iter_mut().find(|(key,_)|*key==id){
                        let copied=i<copied_prefix;
                        if stamp.is_none()||copied&&!stamp.is_some_and(|(_,ok)|ok){
                            *stamp=Some((attempt_at,copied));
                        }
                    }
                }
            }
            // Experimental same-publish batch: reduce lock acquisitions
            // and repeated lane validation, without changing order, PN,
            // shadow admission, or the original driver's definite prefix.
            #[cfg(feature="winxdp_native_trial")]
            if _lab_batch{
                {
                    let mut g=owner.lock().map_err(|_|BAD_STAGE)?;
                    game::native_game_m4_result_batch(&mut g,group,&selected[..count],copied_prefix)
                        .map_err(|(i,rc)|game_send_failure(c,"m4_batch_receipt",rc,selected[i].unwrap(),cfg,origin))?;
                }
                if copied_prefix>0{
                    let mut m=outer.lock().map_err(|_|BAD_STAGE)?;
                    for i in 0..copied_prefix{
                        let r=selected[i].unwrap();
                        m.on_firstsend(idx,r.pn,seqs[i],&r.wire[..r.length as usize])
                            .map_err(|rc|game_send_failure(c,"on_firstsend_batch",rc,r,cfg,origin))?;
                        c.tx_seq[idx].fetch_add(r.length,Ordering::Release);
                    }
                    c.ack_sent[idx].store(ack,Ordering::Release);
                    c.tx.fetch_add(copied_prefix as u64,Ordering::Relaxed);
                    if c.rx.load(Ordering::Acquire)>0{
                        c.after.fetch_add(copied_prefix as u64,Ordering::Relaxed);
                    }
                }
            }else{
                for i in 0..count{
                    settle_game_row_original(group,cfg,owner,outer,c,selected[i].unwrap(),
                        idx,seqs[i],ack,i<copied_prefix,origin)?;
                }
            }
            #[cfg(not(feature="winxdp_native_trial"))]
            for i in 0..count{
                let r=selected[i].unwrap();
                let copied=i<copied_prefix;
                let rc={
                    let mut g=owner.lock().map_err(|_|game_send_failure(c,"m4_owner_lock",BAD_STAGE,r,cfg,origin))?;
                    game::game_m4_result_group(&mut g,group,r.lane,r.logical_id,r.pn,copied)
                };
                if rc!=OK{return Err(game_send_failure(c,"m4_receipt",rc,r,cfg,origin))}
                if copied{
                    outer.lock().map_err(|_|BAD_STAGE)?
                        .on_firstsend(idx,r.pn,seqs[i],&r.wire[..r.length as usize])
                        .map_err(|rc|game_send_failure(c,"on_firstsend",rc,r,cfg,origin))?;
                    c.tx_seq[idx].fetch_add(r.length,Ordering::Release);
                    c.ack_sent[idx].store(ack,Ordering::Release);
                    c.tx.fetch_add(1,Ordering::Relaxed);
                    if c.rx.load(Ordering::Acquire)>0{c.after.fetch_add(1,Ordering::Relaxed);}
                }
            }
            if let Some(outcome)=outcome{
                if outcome.error.is_some()||outcome.uncertain_index.is_some(){
                    eprintln!("M0_PLAN026_GAME_NATIVE_TX_LANE_RETIRED lane={} stage=npcap_send_driver accepted_prefix={} uncertain_index={:?} error={:?}",idx+1,outcome.accepted_prefix,outcome.uncertain_index,outcome.error);
                    retire_tx_carrier(active,idx);
                }
            }
        }
    }
    if !active.iter().any(|&ok|ok){return Err(BAD_STAGE)}
    Ok(total)
}
fn send_ack(cfg:&WbdWinNativeAttachV1,lanes:&[LaneConfig],
    npf:&mut GameTx,c:&GameCounters,ip_id:&mut u16,
    active:&mut [bool],last_ns:&mut [u64;4],future_sent:&mut [u32;4],
)->Result<(),i32>{
    let now=m2_clock().0;
    for (i,l) in lanes.iter().enumerate(){
        if !active[i]{continue}
        let ack=c.ack[i].load(Ordering::Acquire);
        let future=c.authenticated_future[i].load(Ordering::Acquire);
        if !presentation_game_ack_due(now,last_ns[i],ack,
            c.ack_sent[i].load(Ordering::Acquire),
            future!=future_sent[i]){continue}
        #[cfg(feature="winxdp_native_trial")]
        if npf.credit(1).map_err(|_|BAD_STAGE)?==0{break}
        let mut slot=[SackRange32{start:0,end:0};4];
        let mut count=0;
        for field in &c.sack[i]{
            let packed=field.load(Ordering::Acquire);
            if packed!=0{
                slot[count]=SackRange32{
                    start:(packed>>32) as u32,end:packed as u32,
                };
                count+=1;
            }
        }
        let sacks=&slot[..count];
        let mut scratch=[0u8;FRAME_CAP];
        let frame=cfg.tx(&l.flow).frame(c.tx_seq[i].load(Ordering::Acquire),ack,*ip_id,
            carrier::Payload::Ack(sacks),&mut scratch)?;
        *ip_id=ip_id.wrapping_add(1);
        let status=send_lane(npf,i,&[frame])?;
        if status.accepted_prefix==1{
            c.ack_sent[i].store(ack,Ordering::Release);
            future_sent[i]=future;
            last_ns[i]=now;
        }
        if status.error.is_some()||status.uncertain_index.is_some(){
            eprintln!("M0_PLAN026_GAME_NATIVE_TX_LANE_RETIRED lane={} stage=npcap_ack_send_driver accepted_prefix={} uncertain_index={:?} error={:?}",i+1,status.accepted_prefix,status.uncertain_index,status.error);
            retire_tx_carrier(active,i);
        }
        if !active.iter().any(|&ok|ok){
            eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=all_npcap_ack_lanes_retired");
            return Err(BAD_STAGE)
        }
    }
    Ok(())
}
// Identical existing cold-ready Health kind0 as Normal. This constructor
// is used once per whole native Game client, never by a lane or DATA loop.
fn game_client_health_clock(at:u64)->HealthClock{
    let mut clock=HealthClock::new(HealthPolicy::default_connected(),at);
    clock.arm_client_cold_ready(at);
    clock
}
#[path="v4_windows_game_sparse_pressure.rs"]
mod sparse_pressure;
// Report once on every exit, including early failure and Stop.
struct GameDelayedCopies(H3299Copies);
impl Drop for GameDelayedCopies{
    fn drop(&mut self){self.0.clear();self.0.report();}
}
fn tx_loop(cfg:WbdWinGameNativeAttachV3,mut lanes:Vec<LaneConfig>,
    group:Arc<Mutex<game::WinGameGroup>>,
    outer:Arc<Mutex<outer::GameOuter>>,
    mut tun:WintunRx,mut npf:GameTx,stop:Arc<WakeEvent>,
    wake:Arc<WakeEvent>,c:Arc<GameCounters>,
    mut split:Option<NativeSplitWorker>,
    direct_return:Option<ReturnTx>,
    direct_wake:Arc<WakeEvent>,
    tcp_control:Option<Receiver<GameTcpColdCommand>>,
    split_clock:Instant,mut tcp:NormalTcp,rx:&mut GameRxOwner,small_strict:bool,
    #[cfg(feature="winxdp_native_trial")] cold_candidate:Option<Arc<GameColdCandidate>>,
)->i32{
    let mut delayed=GameDelayedCopies(match std::env::var("WBD_H3299_DELAYED_MIDDLE_RETRANS").ok().as_deref(){
        Some("1")=>H3299Copies::new(true),Some("0")=>H3299Copies::observe_only(),_=>H3299Copies::new(false),
    });
    let copies=&mut delayed.0;
    if copies.observing(){eprintln!("H3299_DELAYED_RETRANS_START carrier=game{} role=client enabled={} generation={}",lanes.len(),u8::from(copies.enabled()),cfg.group);}
    let mut id=1u16;
    let mut ready_scheduler=super::native_runtime::NativeReadyScheduler::new("game",small_strict);
    let mut sparse=sparse_pressure::enabled(small_strict,cfg.fec==1,lanes.len(),
        std::env::var_os("WBD_H3290_WIN_GAME_SPARSE_PRESSURE").as_deref())
        .then(sparse_pressure::SparsePressure::default);
    if sparse.is_some(){eprintln!("H3290_WIN_GAME_SPARSE_START source_limit=existing keys=16 max_shed_per_turn=4");}
    // Resolve once at cold TX start; release defaults to original path.
    let lab_batch=cfg!(feature="winxdp_native_trial") &&
        option_env!("WBD_XDP_PRESSURE_LAB")==Some("1") &&
        std::env::var("WBD_XDP_LAB_POLICY").ok().as_deref()==Some("game-batch");
    if lab_batch{eprintln!("WBD_XDP_GAME_BATCH_RECEIPT enabled=1");}
    // TX and RX capture endpoints have distinct native failure lifetimes.
    // Retiring one local TX handle must never stop another lane's NPF send.
    let mut active=vec![true;lanes.len()];
    let mut ack_last_ns=[0u64;4];
    let mut ack_future_sent=[0u32;4];
    let (health_origin,health_evidence,adaptive_strength)={
        let g=match group.lock(){Ok(g)=>g,Err(_)=>return BAD_STAGE};
        let (origin,evidence)=game::native_game_health_context(&g);
        (origin,evidence,game::native_game_adaptive_strength(&g))
    };
    let divert_fec=cfg.first.is_l3()&&cfg.fec==1;
    let unified_requested=h3329_game_work_selected(cfg!(feature="winxdp_native_trial")&&!cfg.first.is_l3(),cfg.fec==1,lanes.len(),
        std::env::var_os("WBD_H3329_WIN_GAME_FEC_WORK").as_deref());
    let mut row_was_limited=false;
    let adaptive_mode=crate::v4_uplink_wire_budget::h3303_mode(crate::v4_uplink_wire_budget::h3303_default_game(lanes.len(),cfg.fec==1));
    let (manual_wire,manual_relay,sentinel)=if divert_fec||adaptive_mode.is_some()||unified_requested{
        (crate::v4_uplink_wire_budget::configured_rate().is_some(),
         crate::v4_uplink_wire_budget::relay_configured_rate().is_some(),
         super::native_runtime::rust_tcp::h3303_legacy_sentinel_requested())
    }else{(false,false,false)};
    let unified_work=unified_requested&&!manual_wire&&!manual_relay&&!sentinel;
    let row_mode=unified_work||divert_fec&&h3314_row_selected(divert_fec,std::env::var_os("WBD_H3314_DIVERT_GAME_REPAIR_ROWS").as_deref());
    let feedback_scope=!unified_work&&h3315_feedback_scope(row_mode,lanes.len());
    let feedback_requested=feedback_scope&&h3315_feedback_selected(std::env::var_os("WBD_H3315_DIVERT_GAME_REPAIR_LOSS_FEEDBACK").as_deref());
    if let Some(mode)=adaptive_mode{
        let carrier=if lanes.len()==4{"windows-game4"}else{"windows-game2"};
        // The legacy selectors remain explicit and take precedence; no
        // new automatic gate when a caller requested another policy.
        if manual_wire||manual_relay||sentinel{
            eprintln!("H3303_WIN_UPLINK_EXCLUDED carrier={} role=client manual_wire_requested={} manual_relay_requested={} sentinel_requested={}",carrier,manual_wire,manual_relay,sentinel);
        }else{
            tcp.h3303_start(mode,split_clock.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,Some(carrier));
            tcp.h3303_grade(adaptive_strength);
        }
    }
    if divert_fec||unified_work{
        match group.lock(){
            Ok(mut g)=>{
                let gate=!manual_wire&&!manual_relay&&!sentinel;
                game::native_game_enable_repair_debt(&mut g,!row_mode&&gate);
                game::native_game_enable_row_repair(&mut g,row_mode,gate&&!unified_work);
                if unified_work{
                    game::native_game_enable_repair_feedback(&mut g,false);
                    game::native_game_enable_unified_work(&mut g,if cfg.first.is_l3(){"divert"}else{"xdp"},BATCH);
                }else if feedback_scope{game::native_game_enable_repair_feedback(&mut g,feedback_requested&&gate);}
            },
            Err(_)=>return BAD_STAGE,
        }
    }
    let mut health=game_client_health_clock(
        health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
    let mut health_slot_cursor=0usize;
    let mut health_priority=HealthPriorityProgress::new("game");
    let mut extra_rx_used=false;
    loop{
        if c.stop.load(Ordering::Acquire){return OK}
        let (rx_work,mut rx_wait,rx_full)=match rx(GameRxCommand::Drive,&mut []){
            Ok(GameRxStep::Progress{worked,wait_ms,full})=>(worked,wait_ms,full),
            Ok(GameRxStep::Stop)=>return OK,
            Err(rc)=>return rc,
            _=>unreachable!(),
        };
        #[cfg(feature="winxdp_native_trial")]
        if let Some(candidate)=cold_candidate.as_ref(){
            if let Err(e)=candidate.send_one(&mut npf){return e}
            if let Err(e)=candidate.send_probe(&cfg.first,&mut npf,&c,&mut id){return e}
            let owners:[u64;4]=if copies.enabled(){std::array::from_fn(|i|lanes.get(i).map_or(0,|l|l.owner))}else{[0;4]};
            if let Err(e)=candidate.promote_tx(&cfg,&mut lanes,&group,&outer,&c,&mut active,
                &mut ack_last_ns,&mut ack_future_sent,&direct_wake,&mut npf){return e}
            if copies.enabled()&&lanes.iter().enumerate().any(|(i,l)|owners[i]!=l.owner){
                copies.clear();
                let at=Instant::now();
                tcp.discard_extra(|n|copies.note_extra_copied(n,false,at));
            }
        }
        // PLAN029: ONE original Game TX classifies already-copied Wintun
        // frames before GameAdapter staging. Direct sockets and DNS use
        // the same NativeSplitWorker as Normal; Game FEC/PN never sees Direct.
        let adaptive_now=split_clock.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        let now_ms=adaptive_now/1_000_000;
        let mut direct_progress=false;
        if let (Some(actor),Some(commands))=(split.as_mut(),tcp_control.as_ref()){
            match commands.try_recv(){
                Ok(GameTcpColdCommand::Prepare(reply))=>{
                    let _=reply.send(actor.prepare_tcp_after_apply().map_err(|_|BAD_STAGE));
                },
                Ok(GameTcpColdCommand::Enable(port,reply))=>{
                    let _=reply.send(actor.enable_tcp_after_defender(port)
                        .map(|()|port).map_err(|_|BAD_STAGE));
                },
                Err(TryRecvError::Empty|TryRecvError::Disconnected)=>{},
            }
        }
        if let Some(actor)=split.as_mut(){
            direct_progress=actor.tick(now_ms);
            if actor.has_udp_flows(){
                let mut scratch=[0u8;MAX_IPV4];
                let mut moved=0usize;
                for _ in 0..32{
                    let Some(reply)=actor.poll_udp_reverse(&mut scratch,now_ms)else{break};
                    let bytes=match reply{
                        NativeReverse::Owned(v)=>v,
                        NativeReverse::InScratch(n)=>scratch[..n].to_vec(),
                    };
                    let Some(queue)=direct_return.as_ref()else{return BAD_STAGE};
                    match queue.try_send(bytes){
                        Ok(())=>moved+=1,
                        Err(TrySendError::Full(packet))=>{
                            if packet.len()>=20&&packet[0]>>4==4&&packet[9]==6{
                                if actor.requeue_tcp_reverse(packet).is_err(){return BAD_STAGE}
                                break
                            }
                            c.rejected.fetch_add(1,Ordering::Relaxed);
                        },
                        Err(TrySendError::Disconnected(_))=>return BAD_STAGE,
                    }
                }
                if moved>0{
                    direct_progress=true;
                    let _=direct_wake.wake(); // original sole RX Wintun writer
                }
            }
        }
        let mut did_work=direct_progress||rx_work;
        let Some(return_queue)=direct_return.as_ref()else{return BAD_STAGE};
        if tcp.h3303_sample_due(adaptive_now){
            // The original TX owner owns this <=4-slot driver eligibility
            // bitmap; no RX lock or presentation ACK is involved. Retired
            // local carriers are excluded, promoted carriers rejoin it.
            tcp.h3303_game_lanes(h3303_game_tx_lanes(&active));
        }
        let mut row_limit=None;let mut row_actual_grant=None;let mut row_pre_budget=0usize;
        let repair_paused=if unified_work{
            row_pre_budget=match group.lock(){Ok(g)=>game::native_game_unified_pre_budget(&g),Err(_)=>return BAD_STAGE};
            // Keep the independent C3 quality control; no H3314 relay cap
            // or H3315 long-rate grant in the unified work candidate.
            tcp.h3303_refresh(adaptive_now);
            false
        }else if row_mode{
            let feedback_limit;
            (row_limit,feedback_limit,row_pre_budget)=match group.lock(){
                Ok(mut g)=>game::native_game_sample_row_repair(&mut g,adaptive_now,tcp.uplink_relay_credit()),
                Err(_)=>return BAD_STAGE,
            };
            let limit=match (row_limit,feedback_limit){
                (Some(a),Some(b))=>Some(a.min(b)),
                (a,b)=>a.or(b),
            };
            row_actual_grant=tcp.h3314_refresh_relay(adaptive_now,limit,row_was_limited);
            row_was_limited=limit.is_some();
            limit==Some(0)
        }else if divert_fec{
            let (paused,was_paused)=match group.lock(){
                Ok(mut g)=>game::native_game_sample_repair_debt(&mut g),
                Err(_)=>return BAD_STAGE,
            };
            tcp.h3303_refresh_with_repair_pause(adaptive_now,paused,was_paused);
            paused
        }else{
            tcp.h3303_refresh(adaptive_now);
            false
        };
        match tcp.pump(return_queue,&direct_wake){
            Ok(v)=>did_work|=v,Err(e)=>return e,
        }
        // Due plaintext joins the existing generated-source FIFO. No extra
        // rate/driver-seat test and no second Middle admission.
        if copies.enabled()&&copies.pending()!=0{
            let at=Instant::now();
            while let Some(p)=copies.take_due(at){tcp.append_extra(p);did_work=true;}
        }
        // Only unique AEAD-opened inbound Game records/Health refresh
        // the live peer deadline. Raw presentation ACK cannot.
        health_evidence.absorb(&mut health);
        let mut now_health=health_origin.elapsed().as_nanos()
            .min(u128::from(u64::MAX)) as u64;
        let mut terminal_rx_checked=false;
        // At the exact dead boundary the existing extra ready RX batch
        // may contain authenticated proof. Give it its original one turn
        // before local terminal decision, never defer a verified retire.
        if health.unhealthy(now_health)&&!health.peer_retired()&&rx_full{
            terminal_rx_checked=true;
            match rx(GameRxCommand::Drive,&mut []){
                Ok(GameRxStep::Progress{worked,wait_ms,..})=>{did_work|=worked;rx_wait=rx_wait.min(wait_ms);},
                Ok(GameRxStep::Stop)=>return OK,
                Err(rc)=>return rc,
                _=>unreachable!(),
            }
            health_evidence.absorb(&mut health);
            now_health=health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        }
        // Genuinely due Health takes at most one actual available credit
        // before the existing source/parity/repair/appearance-ACK turns.
        // No reservation on ordinary traffic and no seal at zero credit.
        match health.control_due(now_health){
            ControlDue::DeadPeer=>{
                eprintln!("M0_GAME_NATIVE_HEALTH_DEAD age_ns={} threshold_ns={}",
                    now_health,health.policy().dead_ns());
                return AUTHENTICATED_PEER_DEAD
            },
            ControlDue::Health=>{
                #[cfg(feature="winxdp_native_trial")]
                let health_credit=match npf.credit(1){Ok(n)=>n>0,Err(_)=>return BAD_STAGE};
                #[cfg(not(feature="winxdp_native_trial"))]
                let health_credit=true;
                if !health_credit{health_priority.observe(now_health,false,PriorityOutcome::NoCredit);}else{
                let Some(index)=next_active_health_slot(&active,health_slot_cursor)else{return BAD_STAGE};
                let mut wire=[0u8;512];
                let sealed={
                    let mut g=match group.lock(){Ok(g)=>g,Err(_)=>return BAD_STAGE};
                    game::native_game_seal_health(&mut g,(index+1) as u32,
                        health.local_idle_ns(now_health),&mut wire)
                };
                let copied=match sealed{
                    Ok((health_pn,n))=>{
                        let mut scratch=[0u8;FRAME_CAP];
                        let seq=c.tx_seq[index].load(Ordering::Acquire);
                        let ack=c.ack[index].load(Ordering::Acquire);
                        match wire_frame(&cfg.first,&lanes[index],seq,ack,
                            &wire[..n],id,&mut scratch){
                            Ok(frame)=>{
                                id=id.wrapping_add(1);
                                let result=match send_lane(&mut npf,index,&[frame]){Ok(v)=>v,Err(rc)=>return rc};
                                c.note_outer_tx(result.accepted_prefix,result.uncertain_index.is_some());
                                let copied=result.accepted_prefix==1;
                                if copied{
                                    // Health consumes real TCP sequence
                                    // bytes, not an M2 DATA repair candidate.
                                    if !outer.lock().is_ok_and(|mut m|
                                        m.on_health_copy(index,health_pn,seq,n).is_ok()){
                                        return BAD_STAGE
                                    }
                                    c.tx_seq[index].fetch_add(n as u32,Ordering::Release);
                                    c.ack_sent[index].store(ack,Ordering::Release);
                                    c.tx.fetch_add(1,Ordering::Relaxed);
                                }
                                if result.error.is_some()||result.uncertain_index.is_some(){
                                    retire_tx_carrier(&mut active,index);
                                }
                                copied
                            },
                            Err(_)=>false,
                        }
                    },
                    Err(_)=>false,
                };
                health.on_health_send_result(now_health,copied);
                health_priority.observe(now_health,false,if copied{PriorityOutcome::Accepted}else{PriorityOutcome::NotAccepted});
                // A real attempted lane (including definitely not-copied)
                // rotates retry choice; NoCredit never advances the cursor.
                health_slot_cursor=health_attempt_next_cursor(index,active.len());
                if !active.iter().any(|v|*v){return BAD_STAGE}
                // A genuine failed control copy waits >=1s; fresh DATA and
                // parity are independent, never blocked behind Health.
                }
            },
            ControlDue::None=>health_priority.not_due(now_health),
        }
        // Previous closed FEC work competes with a fresh source turn on
        // a 5ms repair lifetime. Service up to three genuine ready quanta
        // after the original Health priority, leaving at least one original
        // post-source due turn for newly closed blocks. No stagger-only
        // work gets an extra pre-source poll.
        let mut pre_repair_quanta=0usize;
        if divert_fec||unified_work{
            for _ in 0..(if row_mode{row_pre_budget}else{3}){
                if c.stop.load(Ordering::Acquire){return OK}
                #[cfg(feature="winxdp_native_trial")]
                let credit=match npf.credit(32){Ok(n)=>n,Err(_)=>return BAD_STAGE};
                #[cfg(not(feature="winxdp_native_trial"))]
                let credit=32;
                if credit==0{break}
                let rows=match group.lock(){
                    Ok(mut g)=>if row_mode{game::native_game_row_due(&mut g,cfg.group,credit,false,true)}else{game::native_game_fec_due_pre(&mut g,cfg.group,credit,repair_paused&&pre_repair_quanta==0)},
                    Err(_)=>return BAD_STAGE,
                };
                let rows=match rows{Ok(Some(v))=>v,Ok(None)=>break,Err(rc)=>return rc};
                pre_repair_quanta+=1;
                if rows.is_empty(){if row_mode{continue}else{break}}
                if let Err(rc)=send_records(cfg.group,&cfg.first,&group,&outer,&lanes,
                    &mut npf,&c,rows,&mut id,&mut active,"due",lab_batch,&mut []){return rc}
                did_work=true;
            }
        }
        // Credit caps the existing 32-ready dispatch BEFORE dequeue.
        // With a single available descriptor fresh DATA can still proceed.
        #[cfg(feature="winxdp_native_trial")]
        let source_credit=match npf.credit(32){Ok(n)=>n,Err(_)=>return BAD_STAGE};
        #[cfg(not(feature="winxdp_native_trial"))]
        let source_credit=32;
        let source_limit=game_source_limit(source_credit,lanes.len(),cfg.fec==1);
        let (source_limit,base_source_limit,bulk_limit)=if cfg.fec==1{
            match group.lock(){
                Ok(mut g)=>{
                    let base=game::native_game_source_cap(&mut g,source_limit);
                    let cap=if row_mode&&!unified_work{
                        game::native_game_row_grant(&mut g,row_limit,row_actual_grant);
                        game::native_game_row_source_cap(&mut g,base)
                    }else{base};
                    let bulk=if unified_work{game::native_game_unified_bulk_cap(&mut g,BATCH)}else{BATCH};
                    (cap,base,bulk)
                },
                Err(_)=>return BAD_STAGE
            }
        }else{(source_limit,source_limit,BATCH)};
        // Row pacing is real repair work, not simulated physical credit.
        // Preserve the existing sparse/ordinary physical-pressure decision.
        let credit_limited=base_source_limit<game_source_limit(32,lanes.len(),cfg.fec==1);
        if let Some(s)=sparse.as_mut(){s.begin(now_ms,credit_limited,source_limit);}
        let mut pressure_overflow=false;
        let mut pressure_drained=false;
        let mut sources=[[0u8;MAX_IPV4];BATCH];
        let mut lengths=[0usize;BATCH];
        let mut count=0usize;
        let mut generated:[Option<Vec<u8>>;BATCH]=std::array::from_fn(|_|None);
        let mut kinds=[SourceKind::Other;BATCH];
        let mut captured=0usize;
        let mut tcp_consumed=0usize;
        let mut bulk_used=0usize;let mut bulk_blocked=false;
        let mut pressure_scratch=[0u8;MAX_IPV4];
        loop{
            let room=count<source_limit;
            if !room&&(source_limit==0||captured==BATCH||
                !(tcp_consumed>0||generated[..count].iter().any(Option::is_some)||
                    sparse.as_ref().is_some_and(|s|s.can_scan(now_ms,credit_limited,source_limit)))||
                !tcp.pressure_scan_allowed(count)){break}
            if c.stop.load(Ordering::Acquire){return OK}
            if captured<BATCH&&room&&count==0{
                if let Some(s)=sparse.as_mut(){
                    if tcp.pressure_deferred().is_some_and(|p|s.can_promote(p,now_ms,credit_limited,source_limit,tcp.sparse_source_work())){
                        if let Some(p)=tcp.take_sparse_deferred(count,room){
                            s.promoted(tcp.sparse_source_work());
                            let len=p.len();sources[count][..len].copy_from_slice(&p);lengths[count]=len;count+=1;continue
                        }
                    }
                }
            }
            if captured<BATCH{if let Some(p)=tcp.take_priority_deferred(count,room){
                let len=p.len();sources[count][..len].copy_from_slice(&p);
                lengths[count]=len;count+=1;continue
            }}
            if room&&(captured==BATCH||!tcp.source_local_first(count)){
                let bulk=unified_work&&tcp.tunnel_head_is_bulk_original();
                if !bulk||bulk_used<bulk_limit{
                    if let Some((p,kind))=tcp.pop_tunnel_tagged(){
                        bulk_used+=usize::from(bulk);
                        lengths[count]=p.len();kinds[count]=kind;generated[count]=Some(p);count+=1;continue
                    }
                }else{bulk_blocked=true;}
            }
            if captured==BATCH||!tcp.can_accept()||tcp.settle_before_local(count){break}
            if room{if let Some(p)=tcp.take_pressure_deferred(){
                let len=p.len();sources[count][..len].copy_from_slice(&p);
                tcp.note_elastic_source(&p);lengths[count]=len;count+=1;continue
            }}
            let pressure_keys:[Option<[u8;13]>;BATCH]=if room{[None;BATCH]}else{
                std::array::from_fn(|i|if i<count&&generated[i].is_none(){crate::v4_ingress_fair::flow_key(&sources[i][..lengths[i]])}else{None})
            };
            let bytes=if room{&mut sources[count]}else{&mut pressure_scratch};
            match tun.read(bytes){
                Ok(ReadResult::Frame(n))=>{
                    captured+=1;
                    let mut keep=false;
                    if let Some(actor)=split.as_mut(){
                        if actor.real_direct_tcp(&bytes[..n]){
                            let (source,ifindex,hard)=actor.direct_underlay();
                            if let Err(e)=tcp.local_direct(&bytes[..n],source,ifindex,hard){return e}
                            did_work=true;continue
                        }
                        match actor.on_packet(&bytes[..n],now_ms){
                            NativeDecision::Tunnel=>{},
                            NativeDecision::TunnelDns=>{
                                keep=true;
                                if !actor.rewrite_tunnel_dns(&mut bytes[..n],now_ms){
                                    let _=actor.reject_tunnel_dns(&bytes[..n]);
                                    c.rejected.fetch_add(1,Ordering::Relaxed);
                                    continue
                                }
                            },
                            NativeDecision::DirectHandled=>{did_work=true;continue},
                            NativeDecision::LocalDrop=>{
                                c.rejected.fetch_add(1,Ordering::Relaxed);continue
                            },
                        }
                    }
                    if tcp.local(&bytes[..n]){tcp_consumed+=1;did_work=true;continue}
                    if let Some(s)=sparse.as_mut(){
                        if !keep{s.observe(&bytes[..n],now_ms);}
                        let shed=s.shed(&bytes[..n],now_ms,credit_limited,source_limit,room,keep);
                        if room&&shed{
                            tcp.note_sparse_room_drop();c.rejected.fetch_add(1,Ordering::Relaxed);did_work=true;continue
                        }
                        if !room{
                            pressure_overflow=true;
                            if tcp.pressure_source_decided(&bytes[..n],shed){c.rejected.fetch_add(1,Ordering::Relaxed);did_work=true;continue}
                            break
                        }
                    }else if !room{
                        pressure_overflow=true;
                        if tcp.pressure_source(&bytes[..n],&pressure_keys,keep,credit_limited){c.rejected.fetch_add(1,Ordering::Relaxed);did_work=true;continue}
                        break
                    }
                    tcp.note_elastic_source(&bytes[..n]);
                    lengths[count]=n;count+=1;
                },
                Ok(ReadResult::NoPacket|ReadResult::EndOfStream)=>{
                    pressure_overflow=false; // drained capture queue
                    pressure_drained=true;
                    if room{
                        let bulk=unified_work&&tcp.tunnel_head_is_bulk_original();
                        if !bulk||bulk_used<bulk_limit{
                            if let Some((p,kind))=tcp.pop_tunnel_tagged(){
                                bulk_used+=usize::from(bulk);
                                lengths[count]=p.len();kinds[count]=kind;generated[count]=Some(p);count+=1;continue
                            }
                        }else{bulk_blocked=true;}
                    }
                    break
                },
                Ok(ReadResult::Skipped|ReadResult::SkippedIpv6)=>{
                    captured+=1;c.rejected.fetch_add(1,Ordering::Relaxed);
                },
                Err(err)=>{
                    eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=wintun_read reason={err:?}");
                    return BAD_STAGE
                },
            }
        }
        tcp.finish_pressure_turn(pressure_overflow,credit_limited);
        if let Some(s)=sparse.as_mut(){s.finish(now_ms,pressure_overflow,credit_limited,source_limit,pressure_drained);}
        if count>0{
            let source=|i:usize|generated[i].as_deref().unwrap_or(&sources[i][..lengths[i]]);
            let order=ready_scheduler.order::<BATCH>(count,&source);
            let ready:[&[u8];BATCH]=std::array::from_fn(|i|{
                source(order[i])
            });
            let mut ids=[None;BATCH];
            let offered_at=Instant::now();
            let (rows,accepted)=match group.lock(){
                Ok(mut g)=>{
                    if unified_work{game::native_game_unified_bulk_used(&mut g,bulk_used,bulk_blocked);}
                    match game::native_game_offer_batch(&mut g,cfg.group,&ready[..count],source_credit,&mut ids[..count]){
                        Ok(v)=>v,Err(e)=>return e
                    }
                },
                Err(_)=>return BAD_STAGE,
            };
            if accepted<count{c.rejected.fetch_add((count-accepted) as u64,Ordering::Relaxed);}
            let mut clocks:Vec<(u64,Option<(Instant,bool)>)>=ids[..count].iter().enumerate()
                .filter_map(|(i,id)|if generated[order[i]].is_some(){id.map(|id|(id,None))}else{None}).collect();
            tcp.note_batch(generated.iter().zip(kinds.iter()).filter(|(p,k)|p.is_some()&&**k!=SourceKind::Extra).count());
            if let Err(rc)=send_records(cfg.group,&cfg.first,&group,&outer,&lanes,&mut npf,
                &c,rows,&mut id,&mut active,"offer",lab_batch,&mut clocks){return rc}
            // Same Linux logical-attempt convention: actual M4 copy if
            // staged now; an unstaged/rejected offer is NOT claimed copied.
            let copied_at=copies.observing().then(Instant::now);
            for i in 0..count{
                if let Some(p)=generated[order[i]].take(){
                    let kind=kinds[order[i]];
                    let attempt=ids[i].and_then(|id|clocks.iter().find(|(key,_)|*key==id).and_then(|(_,stamp)|*stamp));
                    let (at,copied)=attempt.unwrap_or((offered_at,false));
                    if kind==SourceKind::Extra{
                        if let Some(now)=copied_at{copies.note_extra_copied(p.len(),copied,now);}
                        continue
                    }
                    if let Err(e)=tcp.note_middle(&p,at,copied,kind,attempt.is_some()){return e}
                    if copied&&p.len()>=40&&p[0]==0x45&&p[9]==6&&u16::from_be_bytes([p[6],p[7]])&0xbfff==0&&20+usize::from(p[32]>>4)*4<p.len()&&p[33]&0x07==0{
                        if let Some(now)=copied_at{
                            copies.record_original_copied(kind,p.len(),now);
                            if copies.enabled()&&kind==SourceKind::Retx{copies.enqueue_retrans(p,now);}
                        }
                    }
                }
            }
            if accepted>0{health.on_local_business(health_origin.elapsed().as_nanos()
                .min(u128::from(u64::MAX)) as u64);}
            did_work=true;
        }
        // Same Game RX turn; one extra bounded read only after a real full batch.
        if rx_full&&!terminal_rx_checked{
                let observe=tcp.observe_extra_rx_begin();
                let extra=rx(GameRxCommand::Drive,&mut []);
                tcp.observe_extra_rx_end(observe,matches!(&extra,Ok(GameRxStep::Progress{worked:true,..})));
                match extra{
                    Ok(GameRxStep::Progress{worked,wait_ms,..})=>{
                        did_work|=worked;rx_wait=rx_wait.min(wait_ms);
                        if worked&&!extra_rx_used{
                            extra_rx_used=true;
                            eprintln!("WBD_M0_ARCH_WIN_GAME_RX_EXTRA mode=w1q ready_after_full=1");
                        }
                    },
                    Ok(GameRxStep::Stop)=>return OK,
                    Err(rc)=>return rc,
                    _=>unreachable!(),
                }
        }
        // Preserve the original first post-source due turn (including
        // delayed Game4 copies). Divert FEC can use the remaining portion
        // of the same total four-quanta budget; a real M4 settlement always
        // precedes each additional ready-only quantum.
        let post_repair_budget=if unified_work{
            match group.lock(){Ok(g)=>game::native_game_unified_post_budget(&g,pre_repair_quanta),Err(_)=>return BAD_STAGE}
        }else if row_mode{
            match group.lock(){Ok(mut g)=>game::native_game_row_post_budget(&mut g,pre_repair_quanta),Err(_)=>return BAD_STAGE}
        }else{game_due_quantum_limit(cfg.first.is_l3(),cfg.fec==1).saturating_sub(pre_repair_quanta)};
        for quantum in 0..post_repair_budget{
            if quantum!=0&&c.stop.load(Ordering::Acquire){break}
            #[cfg(feature="winxdp_native_trial")]
            let due_credit=match npf.credit(32){Ok(n)=>n,Err(_)=>return BAD_STAGE};
            #[cfg(not(feature="winxdp_native_trial"))]
            let due_credit=32;
            if due_credit==0{break}
            let due=match group.lock(){
                Ok(mut g)=>if row_mode{
                    game::native_game_row_due(&mut g,cfg.group,due_credit,quantum==0,false)
                }else if quantum==0{
                    game::native_game_due(&mut g,cfg.group,due_credit).map(Some)
                }else{
                    game::native_game_fec_due_ready(&mut g,cfg.group,due_credit).map(Some)
                },
                Err(_)=>{eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=due_lock");return BAD_STAGE},
            };
            match due{
                Ok(Some(rows)) if !rows.is_empty()=>{
                    if let Err(rc)=send_records(cfg.group,&cfg.first,&group,&outer,&lanes,
                        &mut npf,&c,rows,&mut id,&mut active,"due",lab_batch,&mut []){eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=due_send_records rc={rc}");return rc}
                    did_work=true;
                },
                Err(rc)=>{eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=game_native_due rc={rc}");return rc},
                Ok(Some(_)) if row_mode=>continue,
                _=>break,
            }
        }
        // Exactly one Normal M2 opportunity per owner turn, using the
        // original same-lane Game ciphertext/PN and original TCP Seq.
        #[cfg(feature="winxdp_native_trial")]
        let repair_credit=match npf.credit(1){Ok(n)=>n>0,Err(_)=>return BAD_STAGE};
        #[cfg(not(feature="winxdp_native_trial"))]
        let repair_credit=true;
        let repair=if repair_credit{match outer.lock(){
            Ok(mut m)=>match m.prepare(&active){Ok(v)=>v,Err(e)=>return e},
            Err(_)=>return BAD_STAGE,
        }}else{None};
        if let Some(row)=repair{
            let index=row.index;
            let seq=row.seq;let pn=row.pn;
            let ack=c.ack[index].load(Ordering::Acquire);
            let mut scratch=[0u8;FRAME_CAP];
            let frame=match wire_frame(&cfg.first,&lanes[index],seq,ack,
                row.wire.as_ref(),id,&mut scratch){
                Ok(v)=>v,Err(e)=>return e,
            };
            id=id.wrapping_add(1);
            let outcome=match send_lane(&mut npf,index,&[frame]){Ok(v)=>v,Err(rc)=>return rc};
            c.note_outer_tx(outcome.accepted_prefix,outcome.uncertain_index.is_some());
            let copied=outcome.accepted_prefix==1;
            let sent=if copied{1}else if outcome.uncertain_index.is_some(){2}else{0};
            let rc=match outer.lock(){Ok(mut m)=>m.complete(index,pn,sent),Err(_)=>Err(BAD_STAGE)};
            if let Err(e)=rc{return e}
            if copied{
                c.tx.fetch_add(1,Ordering::Relaxed);
                c.ack_sent[index].store(ack,Ordering::Release);
            }
            if outcome.error.is_some()||outcome.uncertain_index.is_some(){
                eprintln!("M0_PLAN027_GAME_NORMAL_OUTER_LANE_RETIRED lane={} npf={:?}",index+1,outcome.error);
                retire_tx_carrier(&mut active,index);
            }
            if !active.iter().any(|x|*x){return BAD_STAGE}
            did_work=true;
        }
        if let Err(rc)=send_ack(&cfg.first,&lanes,&mut npf,&c,&mut id,
            &mut active,&mut ack_last_ns,&mut ack_future_sent){
            eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=send_ack rc={rc}");
            return rc
        }
        // Any authenticated RX in the optional extra batch updates the
        // original clock before we derive its next event deadline.
        health_evidence.absorb(&mut health);
        let now_health=health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        if did_work{continue}
        #[cfg(feature="winxdp_native_trial")]
        let (carrier_credit,completion)={
            let credit=match npf.credit(1){Ok(v)=>v,Err(_)=>return BAD_STAGE};
            let event=if credit==0{
                match npf.completion_event(){Ok(h)=>Some(h),Err(_)=>return BAD_STAGE}
            }else{None};
            (credit,event)
        };
        #[cfg(not(feature="winxdp_native_trial"))]
        let (carrier_credit,completion)=(32,None::<usize>);
        // A zero FEC source seat must not spin on a Wintun event whose
        // head cannot be consumed. The original due/receipt turn above
        // may have released seats without emitting rows: recheck before park.
        let source_blocked=if cfg.fec==1&&source_limit==0&&carrier_credit>0{
            let available=match group.lock(){
                Ok(mut g)=>game::native_game_source_credit(&mut g),Err(_)=>return BAD_STAGE
            };
            if available>0{continue}
            true
        }else{false};
        let timeout={
            let group=match group.lock(){Ok(g)=>g,Err(_)=>return BAD_STAGE};
            // Expiry can clear the debt without a copied repair row. Do
            // not park with the old zero relay grant once debt is gone.
            if row_mode&&!unified_work{
                if row_limit!=game::native_game_row_relay_limit(&group){continue}
            }else if repair_paused&&!game::native_game_repair_debt_now(&group){continue}
            let (now,due)=game::native_game_wait_deadline(&group);
            // One shared RX cache, even across 2/4 lanes. Original idle
            // wait only, no new DATA-path lock or permanent timer.
            let rx_idle_due=match game::native_game_rx_idle_due(&group){Ok(d)=>d,Err(rc)=>return rc};
            let game_timeout=if carrier_credit==0{u32::MAX}else{game_wait_timeout_ms(now,due)};
            let health_wait=if carrier_credit==0{
                let age=health.last_authenticated_age_ns(now_health)
                    .unwrap_or_else(||health.attached_age_ns(now_health));
                health.policy().dead_ns().saturating_sub(age)
                    .div_ceil(1_000_000).min(u64::from(u32::MAX-1)) as u32
            }else{health.next_deadline().map(|at|{
                at.saturating_sub(health_origin.elapsed().as_nanos()
                    .min(u128::from(u64::MAX)) as u64)
                    .div_ceil(1_000_000).max(1).min(u64::from(u32::MAX-1)) as u32
            }).unwrap_or(u32::MAX)};
            let outer_wait=if carrier_credit==0{u32::MAX}else{
                let m=match outer.lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
                game_wait_timeout_ms(m2_clock().0,m.next_deadline())
            };
            let feedback_wait=if feedback_requested{
                let at=split_clock.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
                game::native_game_repair_feedback_wait(&group,at,tcp.uplink_relay_credit(),row_limit).unwrap_or(u32::MAX)
            }else{u32::MAX};
            carrier_wait_ms(game_timeout.min(health_wait).min(outer_wait),carrier_credit==0)
                .min(game_wait_timeout_ms(now,rx_idle_due)).min(feedback_wait)
        };
        let timeout=if split.as_ref().is_some_and(|s|s.needs_10ms_poll()){
            timeout.min(10)
        }else{timeout};
        let timeout=if let Some(due)=split.as_ref().and_then(|s|s.next_tcp_cleanup_due_ms()){
            timeout.min(due.saturating_sub(now_ms).max(1).min(u64::from(u32::MAX)) as u32)
        }else{timeout};
        let timeout=if tcp.h3303_observing()&&!repair_paused{
            let now=split_clock.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
            tcp.h3303_credit_wait_ms(now).map_or(timeout,|ms|timeout.min(ms))
        }else{timeout};
        let timeout=if copies.enabled()&&copies.pending()!=0{
            let now=Instant::now();
            match copies.next_wake(now){
                Some(due)=>timeout.min(due.saturating_duration_since(now).as_nanos()
                    .div_ceil(1_000_000).max(1).min(u128::from(u32::MAX-1)) as u32),
                // Delay expired during this turn: next iteration drains it.
                None=>continue,
            }
        }else{timeout};
        // Stop remains absolute first. 3 existing events + <=16 TCP shards
        // + <=16 Direct UDP socket FD_READ handles (<64 WAIT_ANY).
        let mut handles=vec![stop.handle(),wake.handle()];
        if let Some(event)=completion{handles.push(event);}
        else if !source_blocked&&tcp.can_accept(){handles.push(tun.event());}
        let base=handles.len();
        let mut tcp_count=0usize;
        let mut udp_count=0usize;
        if let Some(actor)=split.as_ref(){
            if let Some(events)=actor.tcp_socket_wait_handles(){
                if events.len()!=16{return BAD_STAGE}
                tcp_count=events.len();handles.extend_from_slice(events);
            }
            let events=actor.udp_socket_wait_handles();
            if events.len()>16{return BAD_STAGE}
            udp_count=events.len();handles.extend_from_slice(events);
        }
        let direct_begin=handles.len();
        handles.extend_from_slice(tcp.direct_wait_handles());
        let direct_end=handles.len();
        match tcp.wait_event(){
            Ok(Some(timer))=>handles.push(timer),Ok(None)=>{},Err(e)=>return e,
        }
        let rx_begin=handles.len();
        let mut events=[0usize;io::MAX_WAIT_HANDLES];
        let Some(remaining)=io::MAX_WAIT_HANDLES.checked_sub(rx_begin)else{return BAD_STAGE};
        match rx(GameRxCommand::Arm,&mut events[..remaining]){
            Ok(GameRxStep::Armed(n))=>handles.extend_from_slice(&events[..n]),
            Err(rc)=>return rc,
            _=>unreachable!(),
        }
        match io::wait_ready(&handles,timeout.min(rx_wait)){
            Ok(WaitResult::Ready(0))=>return OK,
            Ok(WaitResult::Ready(index)) if index>=rx_begin&&index<handles.len()=>{
                if let Err(rc)=rx(GameRxCommand::Signaled(index-rx_begin),&mut []){return rc}
            },
            Ok(WaitResult::Ready(index)) if index<base=>{},
            Ok(WaitResult::Ready(index)) if index<base+tcp_count=>{
                if let Some(actor)=split.as_mut(){
                    actor.note_tcp_socket_wake(index-base);
                }
            },
            Ok(WaitResult::Ready(index)) if index<base+tcp_count+udp_count=>{
                if let Some(actor)=split.as_mut(){
                    actor.note_udp_socket_wake(index-base-tcp_count);
                }
            },
            Ok(WaitResult::Ready(index)) if index<direct_end=>{
                if let Err(e)=tcp.direct_wake(index-direct_begin){return e}
            },
            Ok(WaitResult::Ready(index)) if index==direct_end=>{},
            Ok(WaitResult::Timeout)=>{},
            Ok(other)=>{
                eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=event_wait unexpected={other:?} timeout_ms={timeout}");
                return BAD_STAGE
            },
            Err(err)=>{
                eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=event_wait reason={err:?} timeout_ms={timeout}");
                return BAD_STAGE
            },
        }
    }
}
// Authenticated original Linux Game server uses peer_persona=Windows11
// when its opposite Go TLS client is Windows. This persona also governs
// post-handoff Rust raw packets, not just earlier FakeTCP Go handshake.
// A strict frozen peer expectation: never learn persona from wire bytes.
fn trusted_windows_game_rx(flow:&GoFlow,mtu:usize)->carrier::Rx<'_>{
    carrier::Rx::new(flow,mtu,PacketPersona::Windows11)
}
// A verified Game-FEC decoder candidate is NOT a Wintun delivery. Keep
// its exact bounded batch while the shared Wintun is temporarily full;
// the original AEAD/PN and FEC decode MUST NOT be replayed on retry.
struct DeferredFec{
    copied:u32,frames:Vec<Vec<u8>>,
}
// Original authenticated Tunnel DNS responses are the only Game DATA
// that touch transaction maps. Ordinary Game/FEC DATA never locks here.
fn game_tunnel_dns_reply(packet:&mut [u8],
    map:Option<&Arc<Mutex<TunnelDnsMap>>>,now_ms:u64)->Result<bool,i32>{
    let Some(map)=map else{return Ok(true)};
    if packet.len()<28||packet[0]>>4!=4||packet[9]!=17{return Ok(true)}
    let ihl=usize::from(packet[0]&15)*4;
    if packet.len()<ihl+8||packet[ihl..ihl+2]!=[0,53]{return Ok(true)}
    let mut map=map.lock().map_err(|_|BAD_STAGE)?;
    Ok(map.rewrite_reply(packet,now_ms).unwrap_or(true))
}
fn receive_one(cfg:&WbdWinGameNativeAttachV3,
    group:&Arc<Mutex<game::WinGameGroup>>,tun:&mut WintunTx,
    c:&GameCounters,ledgers:&mut [AckLedger],
    deferred:&mut [Option<DeferredFec>],lane:usize,seq:u32,wire:&[u8],
    tunnel_dns:Option<&Arc<Mutex<TunnelDnsMap>>>,now_ms:u64,tcp_rx:&mut TcpRx,
)->Result<(),i32>{
    // Original Go TLS-derived GameAdapter M3+PN open and stage happens
    // under ONE group lock; the actual Wintun kernel writes MUST happen
    // outside the group lock or a blocked TUN send would stall every
    // sibling Game4 TX lane. AllCopied is settled only after real kernel
    // results, with exact per-lane prefix on partial failure.
    let (frames,pending)={
        let mut g=group.lock().map_err(|_|BAD_STAGE)?;
        if game::native_game_has_fec(&g){
            game::receive_fec_group(&mut g,cfg.group,(lane+1) as u32,wire)?
        }else{
            let (frame,pending)=game::prepare_off_group(
                &mut g,cfg.group,(lane+1) as u32,wire)?;
            (frame.into_iter().collect(),pending)
        }
    };
    c.lane_activity.record_at(lane,now_ms);
    // Normal's outer presentation ACK follows the original valid Game
    // physical ciphertext, NOT the logical first TUN copy. Every Game lane
    // independently authenticates its own original PN/AEAD; a sibling may
    // already have delivered the same source, or FEC may have no new frame.
    if ledgers[lane].authenticated_future(seq){
        c.authenticated_future[lane].fetch_add(1,Ordering::Release);
    }
    let _=ledgers[lane].verified(seq,wire.len());
    let _=ledgers[lane].abandon_stalled(now_ms.saturating_mul(1_000_000));
    let latest_ack=ledgers[lane].ack();
    let sacks=ledgers[lane].sacks4();
    for (field,positive) in c.sack[lane].iter().zip(sacks){
        field.store(positive.map_or(0,|s|
            (u64::from(s.start)<<32)|u64::from(s.end)),Ordering::Release);
    }
    c.ack[lane].store(latest_ack,Ordering::Release);
    deliver_game_frames(group,tun,c,deferred,lane,frames,pending,tunnel_dns,now_ms,tcp_rx)
}
fn deliver_game_frames(group:&Arc<Mutex<game::WinGameGroup>>,tun:&mut WintunTx,
    c:&GameCounters,deferred:&mut [Option<DeferredFec>],lane:usize,
    mut frames:Vec<Vec<u8>>,pending:bool,
    tunnel_dns:Option<&Arc<Mutex<TunnelDnsMap>>>,now_ms:u64,tcp_rx:&mut TcpRx,
)->Result<(),i32>{
    // Rewrite all DNS frames before any kernel Wintun write or deferred
    // copy: a full ring cannot trigger a second DNS transaction rewrite.
    let mut blocked=false;
    for frame in frames.iter_mut(){
        if !game_tunnel_dns_reply(frame,tunnel_dns,now_ms)?{
            blocked=true;break
        }
    }
    if blocked{
        c.rejected.fetch_add(1,Ordering::Relaxed);
        if pending{
            let mut g=group.lock().map_err(|_|BAD_STAGE)?;
            let rc=if game::native_game_has_fec(&g){
                game::finish_fec_group(&mut g,(lane+1) as u32,0)
            }else{
                game::finish_off_group(&mut g,(lane+1) as u32,false)
            };
            if rc!=OK{return Err(rc)}
        }
        return Ok(())
    }
    let total=frames.len();
    let mut copied=0u32;
    let mut failed=false;
    let mut backpressure=false;
    for frame in &frames{
        if tcp_rx.capture_middle(frame){copied+=1;c.rx.fetch_add(1,Ordering::Release);continue}
        match tun.deliver_authenticated(frame){
            Ok(())=>{copied+=1;c.rx.fetch_add(1,Ordering::Release);},
            Err(NativeIoError::BufferTooSmall)=>{
                // ERROR_BUFFER_OVERFLOW from Wintun AllocateSendPacket:
                // this bounded packet cannot be copied right now. Release
                // its prepared Game first-delivery reservation as NOT copied;
                // later authenticated sibling lanes may still deliver it.
                #[cfg(feature="winxdp_native_trial")]
                if c.download_diag{c.download_bp[0].fetch_add(1,Ordering::Relaxed);}
                backpressure=true;break
            },
            Err(err)=>{
                eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=RX stage=shared_wintun_delivery error={err:?}");
                failed=true;break
            },
        }
    }
    if backpressure && pending{
        // The decoder already consumed the unique authenticated symbol.
        // Retiring it now loses recovered source frames permanently, since
        // replay will correctly reject the same original PN. Preserve the
        // remaining payloads and their exact accepted kernel prefix instead.
        let slot=deferred.get_mut(lane).ok_or(INVALID)?;
        if slot.is_some(){return Err(BAD_STAGE)}
        #[cfg(feature="winxdp_native_trial")]
        if c.download_diag{c.download_bp[1].fetch_add(1,Ordering::Relaxed);}
        *slot=Some(DeferredFec{copied,frames});
        return Ok(())
    }
    if pending{
        let mut g=group.lock().map_err(|_|BAD_STAGE)?;
        let rc=if game::native_game_has_fec(&g){
            game::finish_fec_group(&mut g,(lane+1) as u32,copied)
        }else{
            game::finish_off_group(&mut g,(lane+1) as u32,copied==1)
        };
        if rc!=OK{return Err(rc)}
    }
    if failed{return Err(BAD_STAGE)}
    if backpressure{
        c.rejected.fetch_add(1,Ordering::Relaxed);
        return Ok(()) // no kernel-delivery ledger, no synthetic TCP ACK
    }
    if copied as usize!=total{return Err(BAD_STAGE)}
    Ok(())
}
// Per-capture retirement never substitutes a shared Wintun or owner Stop.
// A real last-lane loss is terminal. No timers or replacement threads.
fn h3303_game_tx_lanes(active:&[bool])->u8{
    active.iter().filter(|&&ok|ok).count().min(4) as u8
}
fn retire_game_tx_lane(active:&mut [bool],lane:usize)->bool{
    if let Some(slot)=active.get_mut(lane){*slot=false}
    active.iter().any(|&ok|ok)
}
fn retire_game_rx_lane(active:&mut [bool],lane:usize)->bool{
    if let Some(slot)=active.get_mut(lane){*slot=false}
    active.iter().any(|&ok|ok)
}
// Only one RX worker owns all deferred FEC batches. Up to 4 lanes x
// 16 restored frames; never a new decoder, packet seal, or TX timer.
fn flush_deferred_fec(
    group:&Arc<Mutex<game::WinGameGroup>>,tun:&mut WintunTx,
    c:&GameCounters,ledgers:&mut [AckLedger],
    deferred:&mut [Option<DeferredFec>],tcp_rx:&mut TcpRx,
)->Result<bool,i32>{
    let mut finished_any=false;
    for (i,slot) in deferred.iter_mut().enumerate(){
        let Some(row)=slot.as_mut()else{continue};
        while (row.copied as usize)<row.frames.len(){
            if tcp_rx.capture_middle(&row.frames[row.copied as usize]){
                row.copied+=1;c.rx.fetch_add(1,Ordering::Release);continue
            }
            match tun.deliver_authenticated(&row.frames[row.copied as usize]){
                Ok(())=>{
                    row.copied+=1;
                    c.rx.fetch_add(1,Ordering::Release);
                },
                Err(NativeIoError::BufferTooSmall)=>{
                    #[cfg(feature="winxdp_native_trial")]
                    if c.download_diag{c.download_bp[2].fetch_add(1,Ordering::Relaxed);}
                    break
                },
                Err(err)=>{
                    eprintln!("M0_PLAN027_GAME_FEC_DEFERRED_TUN_FATAL lane={} copied={} error={err:?}",i+1,row.copied);
                    return Err(BAD_STAGE)
                },
            }
        }
        if row.copied as usize==row.frames.len(){
            // Commit Game logical-first delivery only after ALL restored
            // frames have actually passed the original Wintun kernel writer.
            let rc={
                let mut g=group.lock().map_err(|_|BAD_STAGE)?;
                if game::native_game_has_fec(&g){game::finish_fec_group(&mut g,(i+1) as u32,row.copied)}
                else{game::finish_off_group(&mut g,(i+1) as u32,row.copied==1)}
            };
            if rc!=OK{return Err(rc)}
            // Physical ACK already advanced when the original ciphertext
            // was opened; deferred Wintun completion is a separate ledger.
            #[cfg(feature="winxdp_native_trial")]
            if c.download_diag{c.download_bp[3].fetch_add(1,Ordering::Relaxed);}
            *slot=None;
            finished_any=true;
        }
    }
    Ok(finished_any)
}
fn abort_deferred_fec(group:&Arc<Mutex<game::WinGameGroup>>,
    deferred:&mut [Option<DeferredFec>])->i32{
    let Ok(mut g)=group.lock()else{return BAD_STAGE};
    for (i,slot) in deferred.iter_mut().enumerate(){
        if let Some(row)=slot.take(){
            let rc=if game::native_game_has_fec(&g){game::finish_fec_group(&mut g,(i+1) as u32,row.copied)}
                else{game::finish_off_group(&mut g,(i+1) as u32,row.copied==1)};
            if rc!=OK{return rc}
        }
    }
    OK
}
// Shared original parser, M3, ACK and settlement for both carriers.
fn receive_game_carrier_frame(cfg:&WbdWinGameNativeAttachV3,lanes:&[LaneConfig],i:usize,ip:&[u8],
    group:&Arc<Mutex<game::WinGameGroup>>,outer:&Arc<Mutex<outer::GameOuter>>,
    tun:&mut WintunTx,c:&GameCounters,ledgers:&mut [AckLedger],deferred:&mut [Option<DeferredFec>],
    early:&Arc<Mutex<VecDeque<(usize,u32,Vec<u8>)>>>,tx_wake:&WakeEvent,
    tunnel_dns:Option<&Arc<Mutex<TunnelDnsMap>>>,now_ms:u64,tcp_rx:&mut TcpRx,
)->Result<bool,i32>{
                let l=&lanes[i];
                let trusted=trusted_windows_game_rx(&l.flow,cfg.first.path_mtu as usize);
                // Pure checksum/tuple-checked ACK is only an appearance
                // hint. It never creates FEC recovery, Health or delivered.
                if let Some(hint)=trusted.ack(ip,true){
                    let mut sack=[wbd_recovery::outer_ack::SackRange32{
                        start:0,end:0
                    };4];
                    let count=hint.sacks().len().min(4);
                    for (dst,src) in sack.iter_mut().zip(hint.sacks()){
                        *dst=wbd_recovery::outer_ack::SackRange32{
                            start:src.start,end:src.end,
                        };
                    }
                    let changed=match outer.lock(){
                        Ok(mut m)=>m.on_hint(i,hint.ack32,&sack[..count]),
                        Err(_)=>return Err(BAD_STAGE),
                    };
                    if changed{let _=tx_wake.wake();}
                    return Ok(false)
                }
                let Ok(p)=trusted.data(ip)else{return Ok(false)};
                // Shared rings must keep siblings moving during rare Wintun backpressure.
                // Reuse the existing bounded early FIFO only for the blocked lane.
                if deferred[i].is_some(){
                    let mut q=early.lock().map_err(|_|BAD_STAGE)?;
                    if q.len()<EARLY_CAP{
                        q.push_back((i,p.seq32,p.ciphertext.to_vec()));
                        #[cfg(feature="winxdp_native_trial")]
                        if c.download_diag{c.download_bp[4].fetch_add(1,Ordering::Relaxed);}
                    }else{
                        #[cfg(feature="winxdp_native_trial")]
                        if c.download_diag{c.download_bp[5].fetch_add(1,Ordering::Relaxed);}
                        c.rejected.fetch_add(1,Ordering::Relaxed);
                    }
                    return Ok(false)
                }
                match receive_one(cfg,group,tun,c,ledgers,
                    deferred,i,p.seq32,p.ciphertext,tunnel_dns,now_ms,tcp_rx){
                    Ok(())=>{
                        let changed=match outer.lock(){
                            Ok(mut m)=>m.on_hint(i,p.presentation_ack32,&[]),
                            Err(_)=>return Err(BAD_STAGE),
                        };
                        if changed{let _=tx_wake.wake();}
                        return Ok(true)
                    },
                    Err(INVALID)=>{c.rejected.fetch_add(1,Ordering::Relaxed);},
                    Err(e)=>return Err(e),
                }
    Ok(false)
}
#[cfg(feature="winxdp_native_trial")]
fn deliver_opened_game(cfg:&WbdWinGameNativeAttachV3,group:&Arc<Mutex<game::WinGameGroup>>,
    tun:&mut WintunTx,c:&GameCounters,deferred:&mut [Option<DeferredFec>],
    slot:usize,logical:wbd_types::LogicalPacketId,payload:&[u8],
    dns:Option<&Arc<Mutex<TunnelDnsMap>>>,now_ms:u64,tcp_rx:&mut TcpRx)->Result<(),i32>{
    let result={let mut g=group.lock().map_err(|_|BAD_STAGE)?;
        game::prepare_opened_native_lane(&mut g,cfg.group,slot,logical,payload)};
    match result{
        Ok((frames,pending))=>deliver_game_frames(group,tun,c,deferred,slot,frames,pending,dns,now_ms,tcp_rx),
        Err(INVALID)=>Ok(()),Err(e)=>Err(e),
    }
}
#[cfg(feature="winxdp_native_trial")]
fn receive_retiring_game(cfg:&WbdWinGameNativeAttachV3,h:&mut GameLaneHandoff,ip:&[u8],
    group:&Arc<Mutex<game::WinGameGroup>>,tun:&mut WintunTx,c:&GameCounters,
    deferred:&mut [Option<DeferredFec>],dns:Option<&Arc<Mutex<TunnelDnsMap>>>,now_ms:u64,tcp_rx:&mut TcpRx)->Result<(),i32>{
    let trusted=trusted_windows_game_rx(&h.old.flow,cfg.first.path_mtu as usize);
    let Ok(data)=trusted.data(ip)else{return Ok(())};
    let mut wire=[0u8;FRAME_CAP];let n=data.ciphertext.len();
    wire[..n].copy_from_slice(data.ciphertext);
    if let Ok(Some((id,payload)))=h.retired.opener.open(&mut wire[..n]){
        deliver_opened_game(cfg,group,tun,c,deferred,h.slot,id,payload,dns,now_ms,tcp_rx)?;
    }
    Ok(())
}
fn stop_game_rx(group:&Arc<Mutex<game::WinGameGroup>>,deferred:&mut [Option<DeferredFec>])->Result<GameRxStep,i32>{
    let rc=abort_deferred_fec(group,deferred);
    if rc==OK{Ok(GameRxStep::Stop)}else{Err(rc)}
}
fn make_game_rx_owner(cfg:WbdWinGameNativeAttachV3,mut lanes:Vec<LaneConfig>,
    group:Arc<Mutex<game::WinGameGroup>>,
    outer:Arc<Mutex<outer::GameOuter>>,mut tun:WintunTx,
    mut npf:GameRx,wake:Arc<WakeEvent>,
    tx_wake:Arc<WakeEvent>,early:Arc<Mutex<VecDeque<(usize,u32,Vec<u8>)>>>,
    c:Arc<GameCounters>,direct_returns:Option<ReturnRx>,
    tunnel_dns:Option<Arc<Mutex<TunnelDnsMap>>>,split_clock:Instant,mut tcp_rx:TcpRx,
    #[cfg(feature="winxdp_native_trial")] cold_candidate:Option<Arc<GameColdCandidate>>,
)->Result<GameRxOwner,i32>{
    let quality_receiver={let g=group.lock().map_err(|_|BAD_STAGE)?;
        game::native_game_outer_quality_context(&g).1};
    let mut ledgers:Vec<AckLedger>=lanes.iter().map(|x|AckLedger::new(x.rx_seq)).collect();
    let mut deferred:Vec<Option<DeferredFec>>=(0..lanes.len()).map(|_|None).collect();
    // A dead Npcap capture is lane-local. Stop/shared Wintun errors remain
    // group-wide. Rebuild the wait set only upon lane retirement (cold path).
    #[cfg(not(feature="winxdp_native_trial"))]
    let mut active=vec![true;lanes.len()];
    #[cfg(not(feature="winxdp_native_trial"))]
    let mut events=vec![0usize;npf.len()];
    #[cfg(not(feature="winxdp_native_trial"))]
    for (i,rx) in npf.iter().enumerate(){
        match rx.event(){
            Ok(e)=>events[i]=e,
            Err(err)=>{
                eprintln!("M0_PLAN026_GAME_NATIVE_RX_LANE_RETIRED lane={} stage=event reason={err:?}",i+1);
                active[i]=false;
            },
        }
    }
    #[cfg(not(feature="winxdp_native_trial"))]
    if !active.iter().any(|&ok|ok){return Err(BAD_STAGE)}
    #[cfg(not(feature="winxdp_native_trial"))]
    let mut frame=[0u8;NPF_CAP];
    let mut deferred_direct_tcp:Option<Vec<u8>>=None;
    #[cfg(feature="winxdp_native_trial")]
    let (mut parked,mut retiring,mut old_frames,mut next_frames)=(None::<usize>,None::<GameLaneHandoff>,VecDeque::<Vec<u8>>::new(),VecDeque::<Vec<u8>>::new());
    #[cfg(feature="winxdp_native_trial")]
    let mut next_slot:Option<usize>=None;
    #[cfg(feature="winxdp_native_trial")]
    let mut contiguous=lanes.iter().enumerate().all(|(i,l)|
        l.flow.client_port==lanes[0].flow.client_port.wrapping_add(i as u16));
    #[cfg(feature="winxdp_native_trial")]
    let mut armed=0usize;
    #[cfg(not(feature="winxdp_native_trial"))]
    let mut npf_pending=false;
    Ok(Box::new(move|command,out|{
        match command{
            GameRxCommand::Drive=>{},
            GameRxCommand::Stop=>{
                if let Ok(mut rx)=quality_receiver.lock(){rx.flush_outer_quality_rx();}
                #[cfg(feature="winxdp_native_trial")]
                if let Some(h)=retiring.as_mut(){h.retired.opener.flush_outer_quality_rx();}
                return stop_game_rx(&group,&mut deferred)
            },
            GameRxCommand::Arm=>{
                #[cfg(feature="winxdp_native_trial")]
                {
                    let Some(room)=out.len().checked_sub(1)else{return Err(BAD_STAGE)};
                    let n=npf.arm_events(&mut out[..room]).map_err(|_|BAD_STAGE)?;
                    out[n]=wake.handle();armed=n;
                    return Ok(GameRxStep::Armed(n+1))
                }
                #[cfg(not(feature="winxdp_native_trial"))]
                {
                    if out.is_empty(){return Err(BAD_STAGE)}
                    out[0]=wake.handle();let mut n=1;
                    for (i,&e) in events.iter().enumerate(){
                        if active[i]&&deferred[i].is_none(){
                            if n==out.len(){return Err(BAD_STAGE)}
                            out[n]=e;n+=1;
                        }
                    }
                    return Ok(GameRxStep::Armed(n))
                }
            },
            GameRxCommand::Signaled(i)=>{
                #[cfg(feature="winxdp_native_trial")]
                if i<armed{npf.note_event(i)}
                #[cfg(not(feature="winxdp_native_trial"))]
                if i>0{npf_pending=true;}
                return Ok(GameRxStep::Signaled)
            },
        }
        if c.stop.load(Ordering::Acquire)||c.err.load(Ordering::Acquire)!=0{
            return Ok(GameRxStep::Stop)
        }
        let mut worked=false;
        let mut full=false;
        // Physical socket return is already a complete local IPv4 reply.
        // Only this original RX worker may allocate/submit Wintun TX.
        if let Some(queue)=direct_returns.as_ref(){
            let mut released=false;
            for _ in 0..32{
                let packet=if let Some(p)=deferred_direct_tcp.take(){p}else{
                    match queue.try_recv(){
                        Ok(p)=>{released=true;p},
                        Err(TryRecvError::Empty)=>break,
                        Err(TryRecvError::Disconnected)=>return Err(BAD_STAGE),
                    }
                };
                let tcp=packet.len()>=20&&packet[0]>>4==4&&packet[9]==6;
                let at=Instant::now();
                match tun.deliver_native_direct_response(&packet){
                    Ok(())=>{tcp_rx.local_attempt(&packet,at);worked=true;},
                    Err(NativeIoError::BufferTooSmall) if tcp=>{
                        deferred_direct_tcp=Some(packet);break
                    },
                    Err(NativeIoError::BufferTooSmall)=>{
                        c.rejected.fetch_add(1,Ordering::Relaxed);
                    },
                    Err(_) if tcp=>return Err(BAD_STAGE),
                    Err(_)=>{c.rejected.fetch_add(1,Ordering::Relaxed);},
                }
            }
            if released{if let Err(rc)=queue.finish_turn(){return Err(rc)}let _=tx_wake.wake();}
        }
        match flush_deferred_fec(&group,&mut tun,&c,&mut ledgers,&mut deferred,&mut tcp_rx){
            Ok(true)=>{worked=true;let _=tx_wake.wake();},
            Ok(false)=>{},
            Err(e)=>return Err(e),
        }
        #[cfg(feature="winxdp_native_trial")]
        if let Some(candidate)=cold_candidate.as_ref(){
            if candidate.transport.is_divert(){
                // B's exact-port receive owner enters the existing aggregate
                // only here, after the cold Go reader has transferred it.
                let adopted=candidate.divert_adopted_port.load(Ordering::Acquire) as u16;
                if adopted!=0&&!candidate.staged.load(Ordering::Acquire)&&candidate.promotion.load(Ordering::Acquire)==0{
                    if let Err(e)=candidate.transport.remove_live(adopted){return Err(e)}
                    candidate.divert_adopted_port.store(0,Ordering::Release);
                }
                if adopted==0&&candidate.staged.load(Ordering::Acquire){
                    let proof=candidate.proof.lock().map_err(|_|BAD_STAGE)?;
                    if proof.is_some()&&candidate.staged.load(Ordering::Acquire){
                        let port=candidate.port.load(Ordering::Acquire) as u16;
                        let Some(mut b)=candidate.transport.take_divert_rx(port)?else{return Err(BAD_STAGE)};
                        npf.adopt_divert(&mut b).map_err(|_|BAD_STAGE)?;
                        candidate.divert_adopted_port.store(u32::from(port),Ordering::Release);
                    }
                }
            }
            if candidate.promotion.load(Ordering::Acquire)==3{
                let Some(mut h)=candidate.switched.lock().ok().and_then(|mut h|h.take())else{return Err(BAD_STAGE)};
                let slot=h.slot;
                lanes[slot]=h.next;
                h.promoted_ms=split_clock.elapsed().as_millis() as u64;
                c.lane_activity.reset_at(slot,h.promoted_ms);
                contiguous=lanes.iter().enumerate().all(|(i,l)|l.flow.client_port==lanes[0].flow.client_port.wrapping_add(i as u16));
                next_slot=Some(slot);
                // The old ledger is no longer a TX authority. The candidate
                // replay state and its verified ACK ledger move intact.
                std::mem::swap(&mut ledgers[slot],&mut h.ack);
                next_frames=match candidate.rx.lock(){Ok(mut q)=>std::mem::take(&mut *q),Err(_)=>return Err(BAD_STAGE)};
                if let Err(e)=candidate.transport.detach(h.next.flow.client_port){return Err(e)}
                candidate.divert_adopted_port.store(0,Ordering::Release);
                candidate.staged.store(false,Ordering::Release);
                parked=None;
                candidate.last_promoted.store(h.next.owner,Ordering::Release);
                candidate.promotion.store(4,Ordering::Release);
                eprintln!("WBD_WINDOWS_GAME_SLOT_PROMOTED lane={} old_owner={} new_owner={} old_port={} new_port={} same_game_adapter=1 same_wintun=1",
                    slot+1,h.old.owner,h.next.owner,h.old.flow.client_port,h.next.flow.client_port);
                retiring=Some(h);
            }
            if let Some(slot)=next_slot{
                for _ in 0..32{
                    if deferred[slot].is_some(){break}
                    let Some(frame)=next_frames.pop_front()else{break};
                    if let Some(ip)=carrier::ip_packet(&lanes[slot].flow,&frame,cfg.first.is_l3()){
                        match receive_game_carrier_frame(&cfg,&lanes,slot,ip,&group,&outer,&mut tun,&c,
                            &mut ledgers,&mut deferred,&early,&tx_wake,tunnel_dns.as_ref(),
                            split_clock.elapsed().as_millis() as u64,&mut tcp_rx){
                            Ok(_)=>{},Err(e)=>return Err(e),
                        }
                    }
                }
                if next_frames.is_empty(){next_slot=None;if retiring.is_none(){candidate.promotion.store(0,Ordering::Release);}}
            }
            if let Some(h)=retiring.as_mut(){
                let slot=h.slot;
                for _ in 0..32{
                    if deferred[slot].is_some(){break}
                    let Some(frame)=old_frames.pop_front()else{break};
                    if let Some(ip)=carrier::ip_packet(&h.old.flow,&frame,cfg.first.is_l3()){
                        if let Err(e)=receive_retiring_game(&cfg,h,ip,&group,&mut tun,&c,&mut deferred,
                            tunnel_dns.as_ref(),split_clock.elapsed().as_millis() as u64,&mut tcp_rx){return Err(e)}
                    }
                }
                let tx_proven=c.tx_seq[slot].load(Ordering::Acquire)!=h.next.tx_seq;
                let rx_proven=c.lane_activity.last_ms_at(slot)>h.promoted_ms;
                // Minimum grace is unchanged; idle slots wait for actual
                // existing authenticated Health/traffic rather than fake DATA.
                if game_retirement_ready(candidate.transport.is_divert(),Instant::now()>=h.deadline,tx_proven,rx_proven){
                    if let Err(e)=candidate.transport.remove_live(h.old.flow.client_port){return Err(e)}
                    eprintln!("WBD_WINDOWS_GAME_SLOT_OLD_RX_RETIRED lane={} owner={} old_port={} native_rx_joined=1 tx_proven={} rx_proven={} since_promotion_ms={}",
                        slot+1,h.retired.handle,h.old.flow.client_port,u8::from(tx_proven),u8::from(rx_proven),split_clock.elapsed().as_millis() as u64-h.promoted_ms);
                    candidate.last_retired.store(h.retired.handle,Ordering::Release);
                    h.retired.opener.flush_outer_quality_rx();
                    retiring=None;old_frames.clear();
                    if next_slot.is_none(){candidate.promotion.store(0,Ordering::Release);}
                }
            }
            if candidate.staged.load(Ordering::Acquire)&&parked.is_none(){
                // One bounded cold mailbox, only this candidate. Never hold
                // the candidate mutex across shared decoder/Wintun writes.
                for _ in 0..32{
                    let mut wire=[0u8;FRAME_CAP];
                    let (slot,opened)={
                        let mut proof=match candidate.proof.lock(){Ok(v)=>v,Err(_)=>return Err(BAD_STAGE)};
                        let Some(p)=proof.as_mut()else{break};
                        let slot=p.prepared.slot();
                        if deferred[slot].is_some(){break}
                        let early=match candidate.early.lock(){Ok(mut q)=>q.pop_front(),Err(_)=>return Err(BAD_STAGE)};
                        let (seq,n)=if let Some((seq,bytes))=early{
                            let n=bytes.len();wire[..n].copy_from_slice(&bytes);(seq,n)
                        }else{
                            let Some(frame)=candidate.rx.lock().ok().and_then(|mut q|q.pop_front())else{break};
                            let Some(ip)=carrier::ip_packet(&p.lane.flow,&frame,cfg.first.is_l3())else{continue};
                            let trusted=trusted_windows_game_rx(&p.lane.flow,cfg.first.path_mtu as usize);
                            let Ok(data)=trusted.data(ip)else{continue};
                            let n=data.ciphertext.len();wire[..n].copy_from_slice(data.ciphertext);(data.seq32,n)
                        };
                        let opened=match p.prepared.crypto.open_peer(&mut wire[..n]){
                            Ok(v)=>v,Err(_)=>continue,
                        };
                        let _=p.ack.verified(seq,n);
                        (slot,opened)
                    };
                    if candidate.probe_needed.load(Ordering::Acquire){let _=tx_wake.wake();}
                    if let Some((logical,payload))=opened{
                        if let Err(e)=deliver_opened_game(&cfg,&group,&mut tun,&c,&mut deferred,
                            slot,logical,payload,tunnel_dns.as_ref(),split_clock.elapsed().as_millis() as u64,&mut tcp_rx){return Err(e)}
                    }
                }
            }
        }
        // A backpressured lane must not block sibling original Go TLS
        // handoff records behind it in the bounded early queue. Rotate only
        // the already admitted prefix; no second packet owner or busy loop.
        let queued=match early.lock(){Ok(q)=>q.len(),Err(_)=>return Err(BAD_STAGE)};
        for _ in 0..queued{
            let row=match early.lock(){Ok(mut q)=>q.pop_front(),Err(_)=>return Err(BAD_STAGE)};
            let Some((i,seq,wire))=row else{break};
            if deferred.get(i).is_some_and(Option::is_some){
                let Ok(mut q)=early.lock()else{return Err(BAD_STAGE)};
                q.push_back((i,seq,wire));continue
            }
            match receive_one(&cfg,&group,&mut tun,&c,&mut ledgers,
                &mut deferred,i,seq,&wire,tunnel_dns.as_ref(),
                split_clock.elapsed().as_millis() as u64,&mut tcp_rx){
                Ok(())=>{worked=true;let _=tx_wake.wake();},
                Err(INVALID)=>{c.rejected.fetch_add(1,Ordering::Relaxed);},
                Err(e)=>return Err(e),
            }
        }
        #[cfg(feature="winxdp_native_trial")]
        if let Some(candidate)=cold_candidate.as_ref(){
            if candidate.promotion.load(Ordering::Acquire)==1{
                let slot=match candidate.proof.lock(){Ok(p)=>p.as_ref().map(|p|p.prepared.slot()),Err(_)=>return Err(BAD_STAGE)};
                if let Some(slot)=slot{
                    if deferred[slot].is_none()&&early.lock().is_ok_and(|q|!q.iter().any(|x|x.0==slot)){
                        parked=Some(slot);candidate.promotion.store(2,Ordering::Release);let _=tx_wake.wake();
                    }
                }
            }
        }
        // Flush any already queued/candidate/retiring authenticated work
        // on the existing turn before an idle return. No per-packet atomic.
        if queued>0||worked{
            if let Ok(mut rx)=quality_receiver.lock(){rx.flush_outer_quality_rx();}
        }
        #[cfg(feature="winxdp_native_trial")]
        {
            if next_slot.is_some(){if let Ok(mut rx)=quality_receiver.lock(){rx.flush_outer_quality_rx();}}
            if let Some(h)=retiring.as_mut(){h.retired.opener.flush_outer_quality_rx();}
        }
        // Never park indefinitely while a real decoded FEC batch is
        // awaiting Wintun capacity; never poll when there is no backlog.
        let timeout=if deferred.iter().any(Option::is_some)||
            deferred_direct_tcp.is_some(){5}else{u32::MAX};
        #[cfg(feature="winxdp_native_trial")]
        let timeout=if cold_candidate.as_ref().is_some_and(|candidate|
            candidate.port.load(Ordering::Acquire)!=0&&candidate.proof.lock().is_ok_and(|p|
                p.as_ref().is_some_and(|p|deferred[p.prepared.slot()].is_none()))&&
            candidate.rx.lock().is_ok_and(|q|!q.is_empty())){1}else{timeout};
        #[cfg(feature="winxdp_native_trial")]
        let timeout=if let Some(h)=retiring.as_ref(){
            let waiting_proof=cfg.first.is_l3()&&Instant::now()>=h.deadline&&
                (c.tx_seq[h.slot].load(Ordering::Acquire)==h.next.tx_seq||
                 c.lane_activity.last_ms_at(h.slot)<=h.promoted_ms);
            let due=if waiting_proof{u32::MAX}else{h.deadline.saturating_duration_since(Instant::now()).as_millis().max(1) as u32};
            timeout.min(if !old_frames.is_empty()||!next_frames.is_empty(){due.min(5)}else{due})
        }else{timeout};
        #[cfg(feature="winxdp_native_trial")]
        let timeout=if next_slot.is_some(){timeout.min(5)}else{timeout};
        if let Err(e)=tcp_rx.publish(&tx_wake){return Err(e)}
        let mut verified=false;
        #[cfg(not(feature="winxdp_native_trial"))]
        {
        // Nonblocking NPF loan: only a carrier event or exhausted batch
        // requests another read on the same bidirectional owner.
        if !std::mem::take(&mut npf_pending){
            let mut ready=[0usize;4];let mut n=0;
            for (i,&e) in events.iter().enumerate(){
                if active[i]&&deferred[i].is_none(){ready[n]=e;n+=1;}
            }
            if n==0{return Ok(GameRxStep::Progress{worked,full:false,wait_ms:timeout})}
            match io::wait_ready(&ready[..n],0){
                Ok(WaitResult::Ready(_))=>{},
                Ok(WaitResult::Timeout)=>return Ok(GameRxStep::Progress{worked,full:false,wait_ms:timeout}),
                _=>return Err(BAD_STAGE),
            }
        }
        for (i,rx) in npf.iter_mut().enumerate(){
            if !active[i]||deferred[i].is_some(){continue}
            let mut read=0;
            for _ in 0..32{
                if c.stop.load(Ordering::Acquire){
                    return Ok(GameRxStep::Stop)
                }
                let n=match rx.read(&mut frame){
                    Ok(ReadResult::Frame(n))=>{read+=1;n},
                    Ok(ReadResult::Skipped|ReadResult::SkippedIpv6)=>{read+=1;continue},
                    Ok(ReadResult::NoPacket)=>break,
                    Ok(ReadResult::EndOfStream)=>{
                        eprintln!("M0_PLAN026_GAME_NATIVE_RX_LANE_RETIRED lane={} stage=npcap_read reason=EndOfStream",i+1);
                        let _=retire_game_rx_lane(&mut active,i);break
                    },
                    Err(err)=>{
                        eprintln!("M0_PLAN026_GAME_NATIVE_RX_LANE_RETIRED lane={} stage=npcap_read reason={err:?}",i+1);
                        let _=retire_game_rx_lane(&mut active,i);break
                    },
                };
                let Some(ip)=carrier::ethernet(&lanes[i].flow,&frame[..n])else{continue};
                match receive_game_carrier_frame(&cfg,&lanes,i,ip,&group,&outer,&mut tun,&c,
                    &mut ledgers,&mut deferred,&early,&tx_wake,tunnel_dns.as_ref(),
                    split_clock.elapsed().as_millis() as u64,&mut tcp_rx){
                    Ok(v)=>verified|=v,Err(e)=>return Err(e),
                }
            }
            worked|=read>0;full|=read==32;
        }
        npf_pending=full;
        }
        #[cfg(feature="winxdp_native_trial")]
        {
            let batch=npf.try_ready().map_err(|_|BAD_STAGE)?;
            if let Some(batch)=batch{
                    worked|=batch.len()>0;
                    full=batch.len()==GAME_XDP_RX_QUANTUM;
                    for j in 0..batch.len(){
                        if c.stop.load(Ordering::Acquire){return Ok(GameRxStep::Stop)}
                        let Some(ip)=carrier::ip_packet(&lanes[0].flow,batch.frame(j),cfg.first.is_l3())else{continue};
                        // Contiguous original Game destination ports index the
                        // lane directly; original parser still verifies its tuple.
                        let Some(port)=carrier::destination_port(ip)else{continue};
                        let idx=if contiguous{
                            let i=port.wrapping_sub(lanes[0].flow.client_port) as usize;
                            (i<lanes.len()).then_some(i)
                        }else{lanes.iter().position(|l|l.flow.client_port==port)};
                        let Some(i)=idx else{
                            if let Some(h)=retiring.as_mut().filter(|h|h.old.flow.client_port==port){
                                if deferred[h.slot].is_some(){if old_frames.len()<EARLY_CAP{old_frames.push_back(batch.frame(j).to_vec());}}
                                else if let Err(e)=receive_retiring_game(&cfg,h,ip,&group,&mut tun,&c,&mut deferred,
                                    tunnel_dns.as_ref(),split_clock.elapsed().as_millis() as u64,&mut tcp_rx){return Err(e)}
                            }else if let Some(candidate)=cold_candidate.as_ref(){candidate.offer_rx(port,batch.frame(j));}
                            continue
                        };
                        if parked==Some(i){if old_frames.len()<EARLY_CAP{old_frames.push_back(batch.frame(j).to_vec());}continue}
                        match receive_game_carrier_frame(&cfg,&lanes,i,ip,&group,&outer,&mut tun,&c,
                    &mut ledgers,&mut deferred,&early,&tx_wake,tunnel_dns.as_ref(),
                    split_clock.elapsed().as_millis() as u64,&mut tcp_rx){
                    Ok(v)=>verified|=v,Err(e)=>return Err(e),
                }
                    }
            }
        }
        if worked||verified||full{
            if let Ok(mut rx)=quality_receiver.lock(){rx.flush_outer_quality_rx();}
            #[cfg(feature="winxdp_native_trial")]
            if let Some(h)=retiring.as_mut(){h.retired.opener.flush_outer_quality_rx();}
        }
        if let Err(e)=tcp_rx.publish(&tx_wake){return Err(e)}
        if verified{let _=tx_wake.wake();}
        #[cfg(not(feature="winxdp_native_trial"))]
        {
        // All lanes lost is a genuine terminal group failure; a single
        // inactive Npcap RX handle must NOT stop sibling genuine copies.
        if !active.iter().any(|&ok|ok){
            eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=RX stage=all_npcap_lanes_retired");
            return Err(BAD_STAGE)
        }
        }
        Ok(GameRxStep::Progress{worked:worked||verified,full,wait_ms:timeout})
    }))
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v3_start(
    ptr:*const WbdWinGameNativeAttachV3,
)->i32{
    if ptr.is_null(){return INVALID}
    start_game_native(unsafe{*ptr},None,StartupMode::Off,false)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v4_start(
    ptr:*const WbdWinGameNativeAttachV4,
)->i32{
    if ptr.is_null(){return INVALID}
    let v4=unsafe{*ptr};
    if v4.version!=4||
        v4.size as usize!=std::mem::size_of::<WbdWinGameNativeAttachV4>(){
        return INVALID
    }
    let mut split=match unsafe{NativeSplitWorker::new(&v4.split)}{
        Ok(v)=>v,Err(())=>return INVALID,
    };
    if split.set_wintun_ifindex(v4.game.first.ifindex).is_err(){return INVALID}
    start_game_native(v4.game,Some(split),StartupMode::Off,false)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v5_start(
    ptr:*const WbdWinGameNativeAttachV5,
)->i32{
    if ptr.is_null(){return INVALID}
    let v5=unsafe{*ptr};
    if v5.version!=5||
        v5.size as usize!=std::mem::size_of::<WbdWinGameNativeAttachV5>(){
        return INVALID
    }
    let (mode,small_strict)=match game_v5_cold_options(v5.cold_options){
        Ok(options)=>options,Err(code)=>return code,
    };
    let mut split=match unsafe{NativeSplitWorker::new(&v5.split)}{
        Ok(v)=>v,Err(())=>return INVALID,
    };
    if split.set_wintun_ifindex(v5.game.first.ifindex).is_err(){return INVALID}
    start_game_native(v5.game,Some(split),mode,small_strict)
}
fn game_v5_cold_options(flags:u32)->Result<(StartupMode,bool),i32>{
    if flags&!7!=0{return Err(INVALID)}
    let mode=match flags&3{
        0=>StartupMode::Off,1=>StartupMode::Tls,
        2=>StartupMode::Flows,_=>return Err(INVALID),
    };
    Ok((mode,flags&4!=0))
}
#[cfg(test)]
#[test]
fn windows_qos_game_v5_cold_options_keep_padding_and_strict_separate(){
    for (flags,mode) in [(0,StartupMode::Off),(1,StartupMode::Tls),(2,StartupMode::Flows)]{
        assert_eq!(game_v5_cold_options(flags),Ok((mode,false)));
        assert_eq!(game_v5_cold_options(flags|4),Ok((mode,true)));
    }
    for flags in [3,7,8,16,u32::MAX]{
        assert_eq!(game_v5_cold_options(flags),Err(INVALID));
    }
}
fn start_game_native(cfg:WbdWinGameNativeAttachV3,
    mut split:Option<NativeSplitWorker>,padding_mode:StartupMode,small_strict:bool)->i32{
    let (group,lanes)=match configs(&cfg){Ok(v)=>v,Err(e)=>return e};
    eprintln!("H3310_WINDOWS_NATIVE_CARRIER kind={} mode=game{} fec={} ipv6={}",if cfg.first.is_l3(){"divert"}else{"xdp"},cfg.lanes,cfg.fec,u8::from(lanes[0].flow.is_ipv6()));
    if split.as_ref().is_some_and(|s|!s.valid_for_outer(lanes[0].flow.is_ipv6())){return INVALID}
    {
        let mut g=match group.lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
        if game::native_game_has_fec(&g)!=(cfg.fec==1){return INVALID}
        if let Err(rc)=game::native_game_configure_copy_schedule(&mut g,
            cfg!(feature="winxdp_native_trial")&&cfg.first.carrier_kind==0){return rc}
        if let Err(rc)=game::native_game_set_padding(&mut g,padding_mode,
            cfg.first.epoch,cfg.group,cfg.first.path_mtu as usize,&lanes[0].flow){return rc}
        eprintln!("WBD_PLAN029_GAME_PADDING_COLD_EFFECTIVE mode={} lanes={} fec={} original_authenticated_game_owner=1",
            game::native_game_padding_mode(&g),lanes.len(),cfg.fec);
    }
    let (tun_rx,tun_tx)=match unsafe{io::split_borrowed_wintun(
        cfg.first.wintun_session,cfg.first.wintun_read_event,cfg.first.wintun)}{
        Ok(v)=>v,Err(_)=>return BAD_STAGE,
    };
    #[cfg(not(feature="winxdp_native_trial"))]
    let (captures,senders)={
    let mut captures=Vec::with_capacity(lanes.len());
    let mut senders=Vec::with_capacity(lanes.len());
    for l in &lanes{
        let rx=match unsafe{NpcapRx::from_borrowed(l.rx_capture,l.npcap)}{
            Ok(v)=>v,Err(_)=>return BAD_STAGE
        };
        if rx.event().is_err(){return BAD_STAGE}
        let tx=match unsafe{NpcapTx::from_borrowed(l.tx_capture,l.npcap)}{
            Ok(v)=>v,Err(_)=>return BAD_STAGE
        };
        captures.push(rx);senders.push(tx);
    }
    (captures,senders)
    };
    #[cfg(feature="winxdp_native_trial")]
    let (captures,senders)={
        let rx=match unsafe{WinRx::from_cold(lanes[0].rx_capture,cfg.first.carrier_kind)}{Ok(v)=>v,Err(_)=>return BAD_STAGE};
        let tx=match unsafe{WinTx::from_cold(lanes[0].tx_capture,cfg.first.carrier_kind)}{Ok(v)=>v,Err(_)=>return BAD_STAGE};
        (rx,tx)
    };
    let stop=match WakeEvent::new(){Ok(v)=>Arc::new(v),Err(_)=>return BAD_STAGE};
    let tx_wake=match WakeEvent::new_auto(){Ok(v)=>Arc::new(v),Err(_)=>return BAD_STAGE};
    let rx_wake=match WakeEvent::new_auto(){Ok(v)=>Arc::new(v),Err(_)=>return BAD_STAGE};
    let split_clock=Instant::now();
    let mut counter_state=GameCounters::new(&lanes,split_clock);
    counter_state.outer_quality=match group.lock(){
        Ok(g)=>game::native_game_outer_quality_context(&g).0,Err(_)=>return BAD_STAGE,
    };
    let counters=Arc::new(counter_state);
    let early=Arc::new(Mutex::new(VecDeque::with_capacity(EARLY_CAP)));
    let mtu=match group.lock().map_err(|_|BAD_STAGE).and_then(|g|game::game_effective_payload_mtu(&g,cfg.group)){
        Ok(v)=>v as u16,Err(e)=>return e,
    };
    let (mut tcp,tcp_rx)=match NormalTcp::with_carrier(mtu,cfg.group,"windows-game"){
        Ok(v)=>v,Err(e)=>return e,
    };
    tcp.bind_private_peer(split.as_ref().map(|s|s.authenticated_lease4()));
    let tunnel_dns=split.as_ref().map(|s|s.tunnel_map());
    let (tcp_sender,tcp_receiver)=if split.as_ref().is_some_and(|s|s.has_deferred_tcp()){
        let (tx,rx)=sync_channel::<GameTcpColdCommand>(1);
        (Some(tx),Some(rx))
    }else{(None,None)};
    let (direct_sender,direct_receiver)={
        let (tx,rx)=return_channel();
        (Some(tx),Some(rx))
    };
    let mut sessions=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    if sessions.contains_key(&cfg.group){return BAD_STAGE}
    // The protected native_game_group lookup above already verified every
    // genuine lane and borrowed NPF handle. Distinct per-lane M2 accounts,
    // identical shared Normal global process cap.
    let outer=match outer::GameOuter::new(&cfg,&lanes){
        Ok(v)=>Arc::new(Mutex::new(v)),Err(rc)=>return rc,
    };
    let repair_enabled=match outer.lock(){
        Ok(v)=>v.repair_enabled,Err(_)=>return BAD_STAGE,
    };
    #[cfg(feature="winxdp_native_trial")]
    let cold_candidate=if cfg.first.is_l3()||unsafe{wbd_platform::windows_xdp_rx::is_rotatable(lanes[0].rx_capture)}{
        match GameColdCandidate::new(lanes[0].rx_capture,&lanes,cfg.first.is_l3()){
            Ok(c)=>Some(Arc::new(c)),Err(e)=>return e
        }
    }else{None};
    #[cfg(feature="winxdp_native_trial")]
    let tx_candidate=cold_candidate.clone();
    #[cfg(feature="winxdp_native_trial")]
    let rx_candidate=cold_candidate.clone();
    let tx_outer=Arc::clone(&outer);
    let rx_outer=Arc::clone(&outer);
    let tx_group=Arc::clone(&group);
    let tx_stop=Arc::clone(&stop);
    let tx_notify=Arc::clone(&tx_wake);
    let tx_counters=Arc::clone(&counters);
    let tx_lanes=lanes.clone();
    let direct_wake=Arc::clone(&rx_wake);
    let tx_clock=split_clock;
    // Construct the RX half on the single W1Q owner before its first TX turn.
    let rx_group=Arc::clone(&group);
    let rx_notify=Arc::clone(&rx_wake);
    let wake_tx=Arc::clone(&tx_wake);
    let rx_counter=Arc::clone(&counters);
    let rx_early=Arc::clone(&early);
    let rx_clock=split_clock;
    let make_rx=move||make_game_rx_owner(cfg,lanes,rx_group,rx_outer,tun_tx,captures,
        rx_notify,wake_tx,rx_early,rx_counter,direct_receiver,tunnel_dns,rx_clock,tcp_rx,
        #[cfg(feature="winxdp_native_trial")] rx_candidate);
    let tx=match thread::Builder::new().name("wbd-game-native-tx".into()).spawn(move||{
        crate::v4_rust_tcp::monitor::begin();
        let rc=(||{
            let rx=match make_rx(){Ok(v)=>v,Err(rc)=>return rc};
            let tid=unsafe{GetCurrentThreadId()};
            let tx_cpu_start=super::native_runtime::native_thread_cpu_100ns();
            let (mut rx,rx_worker)=super::native_runtime::start_parallel_rx(rx,Arc::clone(&direct_wake),Arc::clone(&tx_notify),"game");
            eprintln!("WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=TX tid={tid}");
            let (mode,single,rx_tid)=if let Some(worker)=rx_worker.as_ref(){
                tx_counters.workers.store(2,Ordering::Release);("w2q",0,worker.tid)
            }else{
                eprintln!("WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=RX tid={tid}");
                ("w1q",1,tid)
            };
            // One write to the shared Go/Rust stderr, as for L4 Stop.
            let line=format!("WBD_M0_ARCH_WIN_GAME_OWNER mode={mode} lanes={} single_bidirectional_worker={single} rx_tid={rx_tid} tx_tid={tid}\n",cfg.lanes);
            let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
            super::native_runtime::native_ready_scheduler_receipt("game",small_strict);
            let rc=tx_loop(cfg,tx_lanes,tx_group,tx_outer,tun_rx,senders,
                Arc::clone(&tx_stop),tx_notify,Arc::clone(&tx_counters),
                split,direct_sender,direct_wake,tcp_receiver,tx_clock,tcp,&mut rx,small_strict,
                #[cfg(feature="winxdp_native_trial")] tx_candidate);
            let rx_rc=if let Some(worker)=rx_worker{worker.finish()}else{match rx(GameRxCommand::Stop,&mut []){
                Ok(GameRxStep::Stop)=>OK,Err(e)=>e,_=>unreachable!(),
            }};
            let rc=if rc==OK{rx_rc}else{rc};
            eprintln!("H3302_WIN_TX_WORKER_STOP carrier=game tid={tid} processor={} cpu_100ns={} rc={rc}",super::native_runtime::native_processor(),super::native_runtime::native_thread_cpu_100ns().saturating_sub(tx_cpu_start));
            rc
        })();
        crate::v4_rust_tcp::monitor::finish();
        if rc!=OK{
            eprintln!("M0_PLAN026_GAME_NATIVE_FIRST_ERROR role=TX stage=worker_exit rc={rc}");
            tx_counters.err.store(rc,Ordering::Release);
            let _=tx_stop.wake();
        }
        rc
    }){
        Ok(t)=>t,Err(_)=>{
            counters.stop.store(true,Ordering::Release);
            let _=stop.wake();
            return BAD_STAGE
        }
    };
    sessions.insert(cfg.group,GameSession{
        stop,tx_wake,rx_wake,early,counters,tx,repair_enabled,
        first_owner:cfg.first.owner,epoch:cfg.first.epoch,
        luid:cfg.first.luid,ifindex:cfg.first.ifindex,
        tcp_control:tcp_sender,
        #[cfg(feature="winxdp_native_trial")]
        cold_candidate,
    });
    OK
}
// Same current-generation authenticated first Game lane and original
// post-Apply owned Defender grant protocol as Normal. No Game per-packet
// Go callback or second TCP stack.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v4_tcp_control(
    ptr:*mut super::native_runtime::WbdWinNativeTcpControlV1,
)->i32{
    if ptr.is_null(){return INVALID}
    let mut q=unsafe{*ptr};
    if q.version!=1||
        q.size as usize!=std::mem::size_of::<super::native_runtime::WbdWinNativeTcpControlV1>()||
        q.owner==0||q.ifindex==0||!matches!(q.operation,1|2)||
        (q.operation==1&&q.port!=0)||(q.operation==2&&q.port==0){
        return INVALID
    }
    let (reply_tx,reply_rx)=sync_channel::<Result<u16,i32>>(1);
    let (group,wake)={
        let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
        let Some((&group,s))=map.iter().find(|(_,s)|s.first_owner==q.owner &&
             s.epoch==q.epoch&&s.luid==q.luid&&s.ifindex==q.ifindex)else{return UNKNOWN};
        if s.counters.stop.load(Ordering::Acquire){return BAD_STAGE}
        let Some(commands)=s.tcp_control.as_ref()else{return BAD_STAGE};
        let cmd=if q.operation==1{
            GameTcpColdCommand::Prepare(reply_tx)
        }else{GameTcpColdCommand::Enable(q.port,reply_tx)};
        if commands.try_send(cmd).is_err(){return FULL}
        (group,Arc::clone(&s.tx_wake))
    };
    if wake.wake().is_err(){return BAD_STAGE}
    let port=match reply_rx.recv_timeout(Duration::from_secs(4)){
        Ok(Ok(v)) if v!=0=>v,
        Ok(Err(rc))=>return rc,
        _=>return STOP_INCOMPLETE,
    };
    {
        let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
        let Some(s)=map.get(&group)else{return UNKNOWN};
        if s.epoch!=q.epoch||s.counters.stop.load(Ordering::Acquire){
            return BAD_STAGE
        }
    }
    q.port=port;
    unsafe{ptr.write(q)};
    OK
}
// Serialized original cold candidate transport. The group handle comes
// from the already authenticated live native Game4 owner, not the wire.
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_game_candidate_port(h:u64,port:u16,add:u32)->i32{
    let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    if s.counters.stop.load(Ordering::Acquire)||add>1{return BAD_STAGE}
    let Some(c)=s.cold_candidate.as_ref()else{return INVALID};
    match if add==1{c.begin(port)}else{c.close(port,Some(&s.rx_wake))}{Ok(())=>{let _=s.rx_wake.wake();OK},Err(e)=>e}
}
// Cold stage after the real original Go TLS owner and candidate reader
// have been joined. The physical port remains reserved on the same XSK.
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_game_candidate_stage(h:u64,lane:u32,old:u64,new:u64,
    local_port:u16,peer_port:u16,tx_seq:u32,rx_seq:u32)->i32{
    if local_port==0||peer_port==0||tx_seq==0||rx_seq==0{return INVALID}
    let prepared={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        match game::prepare_native_lane_candidate(&r,h,lane,old,new){Ok(v)=>v,Err(e)=>return e}
    };
    let Ok(map)=sessions().lock()else{return BAD_STAGE};
    let Some(session)=map.get(&h)else{return UNKNOWN};
    let Some(candidate)=session.cold_candidate.as_ref()else{return INVALID};
    if session.counters.stop.load(Ordering::Acquire)||
        candidate.port.load(Ordering::Acquire)!=u32::from(local_port){return BAD_STAGE}
    let Ok(mut p)=candidate.proof.lock()else{return BAD_STAGE};
    if p.is_some(){return BAD_STAGE}
    let flow=prepared.flow;
    if flow.client_port!=local_port||flow.server_port!=peer_port{return INVALID}
    let divert_tx=if candidate.transport.is_divert(){match candidate.transport.take_divert_tx(local_port){Ok(Some(v))=>Some(v),Ok(None)=>return BAD_STAGE,Err(e)=>return e}}else{None};
    *p=Some(NativeCandidateProof{prepared,lane:LaneConfig{owner:new,tx_seq,rx_seq,
        flow,rx_capture:candidate.raw_rx,tx_capture:0,npcap:[0;6]},
        ack:AckLedger::new(rx_seq),probe_sent:false,divert_tx});
    candidate.staged.store(true,Ordering::Release);
    candidate.probe_needed.store(true,Ordering::Release);
    drop(p);
    if session.rx_wake.wake().is_err()||session.tx_wake.wake().is_err(){return BAD_STAGE}
    OK
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_game_candidate_ready(h:u64,port:u16)->i32{
    let Ok(map)=sessions().lock()else{return -1};
    let Some(session)=map.get(&h)else{return -1};
    let Some(candidate)=session.cold_candidate.as_ref()else{return -1};
    if session.counters.stop.load(Ordering::Acquire)||
        candidate.port.load(Ordering::Acquire)!=u32::from(port){return -1}
    let Ok(p)=candidate.proof.lock()else{return -1};
    i32::from(p.as_ref().is_some_and(|p|p.prepared.crypto.ready()))
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_candidate_early(h:u64,port:u16,seq:u32,wire:*const u8,len:usize)->i32{
    if wire.is_null()||len<32||len>1536{return INVALID}
    let Ok(map)=sessions().lock()else{return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    let Some(c)=s.cold_candidate.as_ref()else{return INVALID};
    if c.port.load(Ordering::Acquire)!=u32::from(port)||!c.staged.load(Ordering::Acquire){return BAD_STAGE}
    let Ok(mut q)=c.early.lock()else{return BAD_STAGE};
    if q.len()>=EARLY_CAP{return FULL}
    q.push_back((seq,unsafe{std::slice::from_raw_parts(wire,len)}.to_vec()));
    drop(q);let _=s.rx_wake.wake();OK
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_game_candidate_promote(h:u64,port:u16,grace_ms:u32)->i32{
    if !(10000..=20000).contains(&grace_ms){return INVALID}
    let Ok(map)=sessions().lock()else{return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    let Some(c)=s.cold_candidate.as_ref()else{return INVALID};
    if c.port.load(Ordering::Acquire)!=u32::from(port)||c.promotion.load(Ordering::Acquire)!=0{return BAD_STAGE}
    if !c.proof.lock().is_ok_and(|p|p.as_ref().is_some_and(|p|p.prepared.crypto.ready())){return BAD_STAGE}
    c.grace_ms.store(grace_ms,Ordering::Release);c.promotion.store(1,Ordering::Release);
    let _=s.rx_wake.wake();OK
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_game_candidate_status(h:u64,old:u64,new:u64)->i32{
    let Ok(map)=sessions().lock()else{return -1};
    let Some(s)=map.get(&h)else{return -1};
    let Some(c)=s.cold_candidate.as_ref()else{return -1};
    if s.counters.err.load(Ordering::Acquire)!=0{return -1}
    if c.last_promoted.load(Ordering::Acquire)!=new{return 0}
    if c.last_retired.load(Ordering::Acquire)==old{2}else{1}
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_candidate_read(h:u64,port:u16,dst:*mut u8,cap:usize)->i32{
    if dst.is_null()||cap==0||cap>4096{return -1}
    let c={
        let Ok(map)=sessions().lock()else{return -1};
        let Some(s)=map.get(&h)else{return -1};
        if s.counters.stop.load(Ordering::Acquire){return -1}
        let Some(c)=s.cold_candidate.as_ref()else{return -1};Arc::clone(c)
    };
    if c.staged.load(Ordering::Acquire){return -1}
    c.read(port,unsafe{std::slice::from_raw_parts_mut(dst,cap)})
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_candidate_write(h:u64,port:u16,frame:*const u8,len:usize)->i32{
    if frame.is_null()||len<54||len>FRAME_CAP{return -1}
    let bytes=unsafe{std::slice::from_raw_parts(frame,len)};
    let (wake,candidate)={
        let Ok(map)=sessions().lock()else{return -1};
        let Some(s)=map.get(&h)else{return -1};
        if s.counters.stop.load(Ordering::Acquire){return -1}
        let Some(c)=s.cold_candidate.as_ref()else{return -1};
        if c.staged.load(Ordering::Acquire){return -1}
        (Arc::clone(&s.tx_wake),Arc::clone(c))
    };
    candidate.transport.write(port,bytes,&wake)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v3_early(
    h:u64,lane:u32,seq:u32,wire:*const u8,len:usize,
)->i32{
    if wire.is_null()||len<32||len>1536{return INVALID}
    let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    let Ok(i)=usize::try_from(lane)else{return INVALID};
    if i==0||i>4{return INVALID}
    let mut q=match s.early.lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    if q.len()>=EARLY_CAP{return FULL}
    q.push_back((i-1,seq,unsafe{std::slice::from_raw_parts(wire,len)}.to_vec()));
    drop(q);let _=s.rx_wake.wake();OK
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v3_stats(
    h:u64,out:*mut WbdWinNativeStatsV1,
)->i32{
    if out.is_null(){return INVALID}
    let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    unsafe{out.write(s.counters.snapshot(s.counters.workers.load(Ordering::Acquire)))};OK
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_stale_lanes(h:u64,out:*mut u32)->i32{
    if out.is_null(){return INVALID}
    let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    unsafe{out.write(s.counters.lane_activity.stale_mask())};OK
}
// Exact authenticated native group readback, not a Go CLI echo or another
// per-packet controller. The bool is frozen from the actual GameOuter.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_game_native_v4_outer_repair_effective(
    h:u64,out:*mut u32,
)->i32{
    if out.is_null(){return INVALID}
    let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    let Some(s)=map.get(&h)else{return UNKNOWN};
    unsafe{out.write(u32::from(s.repair_enabled))};
    OK
}
// A Win32/NPF worker may be stuck in its original kernel read even after
// native Stop/wake. A Rust JoinHandle has no context-aware blocking join.
// Wait with bounded polling *before* removing the session: if the deadline
// expires, retain both worker handles, NPF/Wintun loans and WAL ownership.
// The caller may retry Stop; never publish a false drained receipt.
fn game_native_stop_wait<F:FnMut()->Result<bool,i32>>(
    mut finished:F,limit:std::time::Duration,
)->Result<(),i32>{
    let start=std::time::Instant::now();
    loop{
        if finished()?{return Ok(())}
        if start.elapsed()>=limit{return Err(STOP_INCOMPLETE)}
        thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_game_native_v3_stop(h:u64)->i32{
    let (counters,stop,tx_wake,rx_wake)={
        let map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
        let Some(s)=map.get(&h)else{return UNKNOWN};
        (Arc::clone(&s.counters),Arc::clone(&s.stop),
         Arc::clone(&s.tx_wake),Arc::clone(&s.rx_wake))
    };
    counters.stop.store(true,Ordering::Release);
    let _=stop.wake();
    let _=tx_wake.wake();let _=rx_wake.wake();
    if let Err(rc)=game_native_stop_wait(||{
        let map=sessions().lock().map_err(|_|BAD_STAGE)?;
        let s=map.get(&h).ok_or(UNKNOWN)?;
        Ok(s.tx.is_finished())
    },std::time::Duration::from_secs(12)){
        let (tx_done,rx_done,worker_rc)=match sessions().lock(){
            Ok(map)=>map.get(&h).map(|s|(
                s.tx.is_finished(),s.tx.is_finished(),
                s.counters.err.load(Ordering::Acquire)
            )).unwrap_or((false,false,UNKNOWN)),
            Err(_)=>(false,false,BAD_STAGE),
        };
        eprintln!("M0_PLAN027_GAME_NATIVE_STOP_NOT_DRAINED group={h} rc={rc} tx_finished={tx_done} rx_finished={rx_done} worker_rc={worker_rc} retained_loans=1 retryable=1");
        return rc
    }
    let session={
        let mut map=match sessions().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
        let Some(s)=map.remove(&h)else{return UNKNOWN};s
    };
    // This can no longer block on native I/O: both workers finished before
    // their owning sessions were removed from the single original registry.
    let tx=session.tx.join().unwrap_or(STOP_INCOMPLETE);
    #[cfg(feature="winxdp_native_trial")]
    if counters.download_diag{
        let v=counters.download_bp.each_ref().map(|x|x.load(Ordering::Relaxed));
        eprintln!("WBD_XDP_GAME_DOWNLOAD_STOP wintun_full={} deferred_created={} deferred_retry_full={} deferred_finished={} deferred_early_queued={} deferred_early_full={}",v[0],v[1],v[2],v[3],v[4],v[5]);
    }
    #[cfg(feature="winxdp_native_trial")]
    if let Some(c)=session.cold_candidate.as_ref(){
        let port=c.port.load(Ordering::Acquire) as u16;
        if port!=0&&c.close(port,None).is_err(){return STOP_INCOMPLETE}
    }
    eprintln!("M0_PLAN027_GAME_NATIVE_STOP_JOIN group={h} tx_finished=true rx_finished=true tx_rc={tx} rx_rc={tx} single_owner=1");
    if tx!=OK&&tx!=BAD_STAGE&&tx!=AUTHENTICATED_PEER_DEAD{return tx}
    OK // Both native workers ended before Wintun/NPF loans return to Go.
}
#[cfg(test)]
mod tests{
    use super::*;
    #[cfg(feature="winxdp_native_trial")]
    #[test]
    fn h3357_divert_game_grace_requires_actual_new_lane_tx_and_rx(){
        for grace in [false,true]{for tx in [false,true]{for rx in [false,true]{
            assert_eq!(game_retirement_ready(true,grace,tx,rx),grace&&tx&&rx);
            assert_eq!(game_retirement_ready(false,grace,tx,rx),grace);
        }}}
    }
    #[test]
    fn h3317_feedback_default_all_divert_fixed_game_profiles(){
        use std::ffi::OsStr;
        assert!(h3315_feedback_selected(None));
        for value in ["0","true","","01"]{assert!(!h3315_feedback_selected(Some(OsStr::new(value))))}
        assert!(h3315_feedback_selected(Some(OsStr::new("1"))));
        for lanes in [2,4]{
            assert!(h3315_feedback_scope(true,lanes));
            assert!(!h3315_feedback_scope(false,lanes));
        }
        assert!(!h3315_feedback_scope(true,1));
        assert!(!h3315_feedback_scope(true,3));
    }
    #[test]
    fn h3329_work_selector_only_selected_winxdp_game_fec(){
        use std::ffi::OsStr;
        for winxdp in [false,true]{for fec in [false,true]{for lanes in [1,2,3,4]{
            let selected=winxdp&&fec&&matches!(lanes,2|4);
            assert_eq!(h3329_game_work_selected(winxdp,fec,lanes,None),selected);
            assert_eq!(h3329_game_work_selected(winxdp,fec,lanes,Some(OsStr::new("1"))),selected);
            for value in ["0","true","","01"]{
                assert!(!h3329_game_work_selected(winxdp,fec,lanes,Some(OsStr::new(value))))
            }
        }}}
    }
    #[test]
    fn h3314_row_selector_exact_divert_fec_only(){
        use std::ffi::OsStr;
        assert!(h3314_row_selected(true,None));
        assert!(!h3314_row_selected(false,None));
        for value in ["0","true","","01"]{assert!(!h3314_row_selected(true,Some(OsStr::new(value))))}
        assert!(h3314_row_selected(true,Some(OsStr::new("1"))));
        assert!(!h3314_row_selected(false,Some(OsStr::new("1"))));
    }
    #[test]
    fn h3311c_due_quantum_limit_divert_fec_only(){
        assert_eq!(game_due_quantum_limit(false,false),1);
        assert_eq!(game_due_quantum_limit(false,true),1);
        assert_eq!(game_due_quantum_limit(true,false),1);
        assert_eq!(game_due_quantum_limit(true,true),4);
    }
    #[test]
    fn rust_tcp_game4_off_physical_source_credit(){
        assert_eq!(game_source_limit(0,4,false),0);
        assert_eq!(game_source_limit(1,4,false),1);
        assert_eq!(game_source_limit(7,4,false),1);
        assert_eq!(game_source_limit(32,4,false),8);
        assert_eq!(game_source_limit(32,2,false),BATCH);
        assert_eq!(game_source_limit(32,4,true),BATCH);
    }
    #[test]
    fn game_native_client_cold_health_uses_existing_ready_before_server_gate(){
        let at=10_000_000_000;
        let mut clock=game_client_health_clock(at);
        assert_eq!(clock.policy().interval_ns(),15_000_000_000);
        assert_eq!(clock.policy().dead_ns(),90_000_000_000);
        let mut now=at;
        let mut copies=0;
        loop{
            assert_eq!(clock.control_due(now),ControlDue::Health);
            copies+=1;
            clock.on_health_send_result(now,true);
            let due=clock.next_tx_deadline().unwrap();
            if due>at+5_000_000_000{break}
            assert!(copies<7);
            now=due;
        }
        assert!((4..=7).contains(&copies));
        assert!(now-at<=3_500_000_000);
    }
    #[test]
    fn game_native_stop_wait_preserves_unfinished_workers_and_allows_later_true_join(){
        // A synthetic parked worker tests only the native Stop ownership
        // contract, never claims NPF/Wintun or product kernel Stop PASS.
        let release=Arc::new(AtomicBool::new(false));
        let copied=Arc::clone(&release);
        let tx=thread::spawn(move||{
            while !copied.load(Ordering::Acquire){
                thread::sleep(std::time::Duration::from_millis(1));
            }
            OK
        });
        let rx=thread::spawn(||OK);
        let short=game_native_stop_wait(||Ok(tx.is_finished()&&rx.is_finished()),
            std::time::Duration::from_millis(15));
        assert_eq!(short,Err(STOP_INCOMPLETE));
        assert!(!tx.is_finished());
        release.store(true,Ordering::Release);
        assert_eq!(game_native_stop_wait(||Ok(tx.is_finished()&&rx.is_finished()),
            std::time::Duration::from_secs(2)),Ok(()));
        assert_eq!(tx.join().unwrap(),OK);
        assert_eq!(rx.join().unwrap(),OK);
    }
    #[test]
    fn game_v3_rejects_missing_owned_attachment_without_driver_borrow(){
        assert_eq!(unsafe{wbd_m0_win_game_native_v3_start(std::ptr::null())},INVALID);
        assert_eq!(unsafe{wbd_m0_win_game_native_v3_early(
            1,1,100,std::ptr::null(),32)},INVALID);
        assert_eq!(unsafe{wbd_m0_win_game_native_v3_stats(
            1,std::ptr::null_mut())},INVALID);
    }
    #[test]
    fn native_game_idle_waits_for_event_and_stagger_deadline_not_fixed_10ms_poll(){
        assert_eq!(game_wait_timeout_ms(1_000_000,None),u32::MAX);
        assert_eq!(game_wait_timeout_ms(0,Some(4_000_000)),4);
        assert_eq!(game_wait_timeout_ms(0,Some(50_000_000)),50);
        assert_eq!(game_wait_timeout_ms(0,Some(140_000_000)),140);
        assert_eq!(game_wait_timeout_ms(140_000_000,Some(140_000_000)),1);
        assert_eq!(game_wait_timeout_ms(140_000_000,Some(140_000_001)),1);
    }
    fn game_flow(client:[u8;4],server:[u8;4])->GoFlow{
        GoFlow{client_ip:client,server_ip:server,client_ip6:[0;16],server_ip6:[0;16],
            client_port:41031,server_port:443}
    }
    #[test]
    fn game_native_npf_rx_accepts_original_linux_server_windows11_persona_only(){
        let server=[172,24,106,93];let client=[172,24,96,1];
        let flow=game_flow(client,server);
        let carrier::Rx::V4(trusted)=trusted_windows_game_rx(&flow,1400)else{panic!("expected IPv4")};
        assert_eq!(trusted.persona,PacketPersona::Windows11);
        let tuple=Ipv4Tuple{src_ip:&server,dst_ip:&client,
            src_port:443,dst_port:41031};
        let mut scratch=[0u8;256];
        let data=build_bytes(tuple,Presentation{
            ack32:991,advertised_window:4096,ip_id:75,
            persona:PacketPersona::Windows11,
        },u64::from(1234u32),&[8,7,6,5,4],None,1400,&mut scratch)
            .unwrap().to_vec();
        let accepted=parse_data_packet(&data,trusted).unwrap();
        assert_eq!(accepted.seq32,1234);
        assert_eq!(accepted.ciphertext,&[8,7,6,5,4]);
        // A received TTL is a mutable hop limit, never an identity check.
        // A valid carrier reaches the still-mandatory M3 AEAD/replay gate.
        assert_eq!(parse_data_packet(&data,TrustedRx{
            persona:PacketPersona::Legacy,..trusted
        }).unwrap().ciphertext,&[8,7,6,5,4]);
        // A received TTL64 cannot prove Legacy origin: an authentic
        // Windows11 packet may have traversed 64 routers from TTL128.
        // Carrier parsing is deliberately UNAUTHENTICATED. The real native
        // M3 AEAD and replay gate, not TTL, decides whether a packet is ours.
        let mut other=[0u8;256];
        let legacy=build_bytes(tuple,Presentation{
            ack32:991,advertised_window:4096,ip_id:75,
            persona:PacketPersona::Legacy,
        },u64::from(1234u32),&[8,7,6,5,4],None,1400,&mut other)
            .unwrap().to_vec();
        assert_eq!(parse_data_packet(&legacy,trusted).unwrap().ciphertext,
            &[8,7,6,5,4]);
        // The same packet reaches M3 independent of the sender's persona hint.
        assert_eq!(parse_data_packet(&data,TrustedRx{
            persona:PacketPersona::Legacy,..trusted
        }).unwrap().ciphertext,&[8,7,6,5,4]);
    }
    #[test]
    fn game_presentation_ack_is_real_empty_payload_tcp_control_not_empty_data(){
        use wbd_platform::ipv4_tcp::PacketError;
        let src=[172,18,80,1];let dst=[172,18,95,17];
        let tuple=Ipv4Tuple{src_ip:&src,dst_ip:&dst,src_port:41031,dst_port:443};
        let src_mac=[0,0x15,0x5d,0xbd,0xd7,0x55];
        let dst_mac=[0,0x15,0x5d,0xc5,0x4c,0x29];
        let mut bytes=[0u8;FRAME_CAP];
        let flow=game_flow(src,dst);
        let tx=carrier::Tx{flow:&flow,source_mac:src_mac,next_hop_mac:dst_mac,mtu:1500,l3:false};
        let packet=tx.frame(0x11223344,0x55667788,9,carrier::Payload::Ack(&[]),&mut bytes).unwrap();
        assert_eq!(packet.len(),54); // 14 Ethernet + 20 IPv4 + 20 TCP
        let mut ip_only=[0u8;40];
        let ip=carrier::Tx{l3:true,..tx}.frame(0x11223344,0x55667788,9,
            carrier::Payload::Ack(&[]),&mut ip_only).unwrap();
        assert_eq!(ip,&packet[carrier::L2..]);
        assert_eq!(&packet[0..6],&dst_mac);
        assert_eq!(&packet[6..12],&src_mac);
        assert_eq!(&packet[12..14],&[0x08,0x00]);
        assert_eq!(&packet[16..18],&40u16.to_be_bytes());
        assert_eq!(&packet[14+20..14+22],&41031u16.to_be_bytes());
        assert_eq!(&packet[14+22..14+24],&443u16.to_be_bytes());
        assert_eq!(&packet[14+24..14+28],&0x11223344u32.to_be_bytes());
        assert_eq!(&packet[14+28..14+32],&0x55667788u32.to_be_bytes());
        assert_eq!(packet[14+20+13],0x10); // ACK only, not PSH+ACK data
        assert!(packet[14+20+16..14+20+18].iter().any(|&x|x!=0));
        let mut data_scratch=[0u8;256];
        let data=build_bytes(tuple,Presentation{
            ack32:0x55667788,advertised_window:65535,
            ip_id:9,persona:PacketPersona::Windows11,
        },u64::from(0x11223344u32),&[],None,1500,&mut data_scratch);
        assert_eq!(data,Err(PacketError::EmptyRecord));
    }
    #[test]
    fn game_presentation_ack_fails_closed_for_too_small_native_mtu(){
        let src=[172,18,80,1];let dst=[172,18,95,17];
        let mut bytes=[0xa5;FRAME_CAP];
        let flow=game_flow(src,dst);
        let tx=carrier::Tx{flow:&flow,source_mac:[1;6],next_hop_mac:[2;6],mtu:39,l3:false};
        let result=tx.frame(1,1,1,carrier::Payload::Ack(&[]),&mut bytes);
        assert_eq!(result,Err(INVALID));
        assert!(bytes.iter().all(|&x|x==0xa5));
    }
    #[test]
    fn one_tx_npf_driver_failure_keeps_sibling_copy_and_last_loss_is_fatal(){
        let mut active=[true,true,true,true];
        assert!(retire_game_tx_lane(&mut active,0));
        assert_eq!(active,[false,true,true,true]);
        assert_eq!(h3303_game_tx_lanes(&active),3);
        assert!(retire_game_tx_lane(&mut active,2));
        assert_eq!(h3303_game_tx_lanes(&active),2);
        assert!(retire_game_tx_lane(&mut active,1));
        assert_eq!(h3303_game_tx_lanes(&active),1);
        assert!(!retire_game_tx_lane(&mut active,3));
        assert_eq!(h3303_game_tx_lanes(&active),0);
    }
    #[test]
    fn one_npf_capture_failure_keeps_other_game_lanes_and_stop_wait_live(){
        let mut active=[true,true,true,true];
        assert!(retire_game_rx_lane(&mut active,1));
        assert_eq!(active,[true,false,true,true]);
        assert!(retire_game_rx_lane(&mut active,0));
        assert!(retire_game_rx_lane(&mut active,2));
        assert!(!retire_game_rx_lane(&mut active,3)); // all genuinely retired
    }
    #[test]
    fn game_ack_ledger_copies_only_actual_gap_closure(){
        let mut a=AckLedger::new(1000);
        assert_eq!(a.verified(1200,100),1000);
        assert_eq!(a.verified(1000,200),1300);
        assert_eq!(a.verified(1300,200),1500);
        assert_eq!(a.verified(1000,100),1500);
    }
}
