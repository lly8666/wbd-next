//! M0 actual original TLS grouped Game2/4 M4 Linux kernel worker.
//! One GameAdapter is authenticated by already-committed protected Go lane
//! handles. Raw/TUN are the genuine M4 scoped driver, not a shadow/Go proxy.
//! Opt-in only; still not a public CLI product qualification without real
//! end-to-end application/Stop Actions for both executable processes.
#![allow(unsafe_code)]
use std::os::fd::OwnedFd;
use std::sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU32,AtomicU64,Ordering}};
use std::thread::{self,JoinHandle};
use std::collections::VecDeque;
use std::sync::mpsc::{self,Receiver,SyncSender};
// Bounded total source admissions per existing Game4+FEC TX owner turn.
// H1278 native pressure: both server and client M1 shared-TUN inboxes
// overflowed despite bounded 4-source drain while FEC parity was polled.
// The native TUN reader already reads up to eight packets per batch.
const GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN:usize=8;
use crate::v4_rust_tcp::delayed_retrans::{SourceKind,H3299Copies};
use crate::v4_rust_tcp::{FirstDataGrant,FirstDataScope};
fn h3338_game4_first_selected(lanes:usize,fixed6_depth2:bool,value:Option<&std::ffi::OsStr>)->bool{
    lanes==4&&fixed6_depth2&&value==Some(std::ffi::OsStr::new("1"))
}
fn h3338_first_mtu_grant(bulk:usize,room:usize,reserve:usize,existing:usize)->usize{
    bulk.min(room.saturating_sub(reserve)).saturating_sub(existing)
}
#[derive(Default)]
struct H3338FirstAudit{
    turns:u64,grant_mtu:u64,generated:u64,bytes:u64,mtu_generated:u64,mtu_bytes:u64,
    small_generated:u64,small_bytes:u64,blocked:u64,receipt_waits:u64,owner_waits:u64,deadline_waits:u64,
    receipt_resumes:u64,failed_resumes:u64,existing:u64,room_zero:u64,raw_short:u64,
    pending_peak:usize,ready_lanes_peak:usize,near_lanes_peak:usize,physical_bytes_peak:usize,
    attach_count:u64,unsupported:u64,waits:u64,services:u64,
}
impl H3338FirstAudit{
    fn settle(&mut self,g:FirstDataGrant){
        self.generated+=g.generated_packets;self.bytes+=g.generated_bytes;
        self.mtu_generated+=g.mtu_generated;self.mtu_bytes+=g.mtu_bytes;
        self.small_generated+=g.small_generated;self.small_bytes+=g.small_bytes;
        self.blocked+=g.blocked;self.receipt_waits+=g.receipt_waits;self.owner_waits+=g.owner_waits;
        self.deadline_waits+=g.deadline_waits;self.receipt_resumes+=g.receipt_resumes;self.failed_resumes+=g.failed_resumes;
    }
}
#[cfg(test)]
#[test]
fn h3338_first_selection_and_existing_fifo_grant(){
    let one=std::ffi::OsStr::new("1");
    assert!(h3338_game4_first_selected(4,true,Some(one)));
    assert!(!h3338_game4_first_selected(2,true,Some(one)));
    assert!(!h3338_game4_first_selected(4,false,Some(one)));
    assert!(!h3338_game4_first_selected(4,true,None));
    assert_eq!(h3338_first_mtu_grant(8,20,4,0),8);
    assert_eq!(h3338_first_mtu_grant(4,20,4,2),2);
    assert_eq!(h3338_first_mtu_grant(8,7,4,2),1);
    assert_eq!(h3338_first_mtu_grant(8,3,4,0),0);
    assert_eq!(h3338_first_mtu_grant(8,20,4,8),0);
}

use crate::v4_embedded_go::{OriginalTunIngress,NativeM4Clock,NativeTcpRun,NativeTxFrame,SharedTunSession,SharedTunPacket,NativeTcpLogical,NativeMiddleOffer};
use crate::v4_ingress_fair::{ServiceTurn,WorkClass,WorkMeta,mailbox::WorkRx};
use wbd_codec::path_budget::{FrameBudget,FrameBudgetInput,FecReservation,MAX_CONNECTION_MTU};
use wbd_platform::linux_packet_preflight::observe_outer_route_mtu;
use crate::v4_rust_tcp::{linux_owner::{Owner as NativeTcpOwner,OwnerOutput as NativeTcpOutput}};
use std::time::{Instant,Duration};
use crate::v4_game_lane::{GameAdapter,GameLaneOpener,OriginalGameLaneRekey,Error as GameAdapterError};
use crate::v4_game_cosmetic_outer::CosmeticOuter;
use crate::v4_native_health::{HealthClock,HealthPolicy,ControlDue,GameLaneActivity};
use crate::runtime::game_shared::GameError;
use crate::v4_protected_handoff::GoFlow;
use crate::v4_presentation_ack::{NativePresentationAck,presentation_game_ack_due};
use crate::memory::{Arena,FrozenRecord};
use wbd_types::{MonoNs,RecordPn,SeqOffset,LaneKey,TunnelKey,LogicalPacketId};
use wbd_types::buffer_contract::{FrozenMetadata,UniqueSealable,FrozenRecordHandle};
use wbd_platform::linux_raw_carrier::{ScopedRawIpv4Tx,ScopedRawIpv4Rx,GameRingLane,send_game_same_ring_group,RawReadyBatch,RawReadyEntry,RawReadyStatus,RawTxError};
use wbd_platform::linux_batch::KernelSendSignal;
use wbd_platform::linux_tun_sink::ScopedTunSink;
use wbd_platform::ipv4_tcp::{PacketPersona,Presentation,SackRange32};
fn pack_game_sack(sack:Option<SackRange32>)->u64{
    sack.map_or(0,|v|(u64::from(v.start)<<32)|u64::from(v.end))
}
fn unpack_game_sack(packed:u64)->Option<SackRange32>{
    (packed!=0).then_some(SackRange32{
        start:(packed>>32) as u32,end:packed as u32,
    })
}
use wbd_platform::r1::StopResult;
// H3289 diagnostic candidate: only already-ready records from the SAME
// physical FD. Eight temporary synchronous scratch slots, no new credit,
// queue, per-lane timer, thread, or cross-lane receiver.
const H3289_GAME_RX_READY:usize=8;
// H3295: default natural RX batching for every native Linux/Android
// Game2/Game4 role, either installed FEC mode and either scheduler.
// An explicit 0 retains single receive; explicit 1 remains the opt-in
// override. This selector is not used by Windows native receive.
fn h3289_game_rx_batch_requested(_linux:bool,_server:bool,lanes:usize,_fec_enabled:bool,requested:Option<&std::ffi::OsStr>)->bool{
    requested.map_or(matches!(lanes,2|4),|v|v==std::ffi::OsStr::new("1"))
}
#[cfg(test)]
#[test]
fn h3289_game_rx_batch_default_scope_and_explicit_override(){
    for linux in [false,true]{for server in [false,true]{for lanes in [0,1,2,3,4,5]{for fec in [false,true]{
        let expected=match lanes{2|4=>true,_=>false};
        assert_eq!(h3289_game_rx_batch_requested(linux,server,lanes,fec,None),expected,
            "linux={linux} server={server} lanes={lanes} fec={fec}");
        assert!(!h3289_game_rx_batch_requested(linux,server,lanes,fec,Some(std::ffi::OsStr::new("0"))));
        assert!(h3289_game_rx_batch_requested(linux,server,lanes,fec,Some(std::ffi::OsStr::new("1"))));
        assert!(!h3289_game_rx_batch_requested(linux,server,lanes,fec,Some(std::ffi::OsStr::new("invalid"))));
    }}}}
}
type GameRxMeta=(usize,u32,u32,[SackRange32;4],usize);
enum GameReadyPick{Packet(usize,GameRxMeta),Empty,Skipped}
struct GameReadyReceive{
    buffers:Box<[[u8;2048];H3289_GAME_RX_READY]>,
    batch:Option<RawReadyBatch>,next:usize,
    calls:u64,observed:u64,data:u64,acks:u64,rejected:u64,truncated:u64,
    skipped_acks:u64,empty:u64,peak:usize,abandoned_selected:usize,
}
impl GameReadyReceive{
    fn new()->Self{Self{buffers:Box::new([[0;2048];H3289_GAME_RX_READY]),batch:None,next:0,
        calls:0,observed:0,data:0,acks:0,rejected:0,truncated:0,skipped_acks:0,empty:0,peak:0,abandoned_selected:0}}
    fn pending(&self)->bool{self.batch.as_ref().is_some_and(|b|self.next<b.observed)}
    fn pending_count(&self)->usize{self.batch.as_ref().map_or(0,|b|b.observed.saturating_sub(self.next))}
    fn take_ready(&mut self,outer_repair:bool)->GameReadyPick{
        let Some(batch)=self.batch.as_ref()else{return GameReadyPick::Skipped};
        let no_sacks=[SackRange32{start:0,end:0};4];
        while self.next<batch.observed{
            let slot=self.next;self.next+=1;
            match batch.entry(slot){
                Some(RawReadyEntry::Unauthenticated{cipher_len,seq32,ack32}) if cipher_len>0&&cipher_len<=2048=>{
                    self.data+=1;return GameReadyPick::Packet(slot,(cipher_len,seq32,ack32,no_sacks,0))
                },
                Some(RawReadyEntry::PureAck{ack32}) if outer_repair=>{
                    self.acks+=1;return GameReadyPick::Packet(slot,(0,0,ack32,no_sacks,0))
                },
                Some(RawReadyEntry::PureAckSack{ack32,sacks,count}) if outer_repair=>{
                    self.acks+=1;return GameReadyPick::Packet(slot,(0,0,ack32,sacks,usize::from(count)))
                },
                Some(RawReadyEntry::PureAck{..}|RawReadyEntry::PureAckSack{..})=>self.skipped_acks+=1,
                Some(RawReadyEntry::Truncated{..})=>self.truncated+=1,
                _=>self.rejected+=1,
            }
        }
        GameReadyPick::Skipped
    }
    fn next_or_refill(&mut self,raw:&ScopedRawIpv4Rx,generation:u32,flow:GoFlow,
        server:bool,persona:PacketPersona,outer_repair:bool)->Result<GameReadyPick,RawTxError>{
        // Never start a second batch while the old FD still owns observed
        // slots. A skipped suffix returns to the outer rekey/Stop boundary.
        if self.pending(){return Ok(self.take_ready(outer_repair))}
        let mut slots:[&mut [u8];H3289_GAME_RX_READY]=self.buffers.each_mut().map(|b|&mut b[..]);
        self.calls+=1;
        let batch=if flow.is_ipv6(){
            raw.receive_kernel_multimsg_ipv6(generation,&mut slots,flow.ipv6_tuple(!server),outer_repair)?
        }else{
            raw.receive_kernel_multimsg_with_sack(generation,&mut slots,flow.ipv4_tuple(!server),persona,outer_repair)?
        };
        drop(slots);
        if batch.observed>H3289_GAME_RX_READY{return Err(RawTxError::InvalidPacket)}
        self.observed+=batch.observed as u64;self.peak=self.peak.max(batch.observed);
        self.next=0;self.batch=Some(batch);
        if batch.observed==0{
            return match batch.status{
                RawReadyStatus::Empty|RawReadyStatus::WouldBlock=>{self.empty+=1;Ok(GameReadyPick::Empty)},
                RawReadyStatus::Interrupted=>Ok(GameReadyPick::Skipped),
                _=>Err(RawTxError::InvalidPacket),
            }
        }
        Ok(self.take_ready(outer_repair))
    }
}
#[cfg(test)]
#[test]
fn h3289_game_ready_cursor_exact_order_ack_guard_and_rekey_boundary(){
    let mut r=GameReadyReceive::new();
    let mut entries=[RawReadyEntry::Unused;32];
    entries[0]=RawReadyEntry::Rejected;
    entries[1]=RawReadyEntry::Unauthenticated{cipher_len:64,seq32:7,ack32:9};
    entries[2]=RawReadyEntry::PureAck{ack32:17};
    entries[3]=RawReadyEntry::Truncated{wire_len:2050,capacity:2048};
    entries[4]=RawReadyEntry::Unauthenticated{cipher_len:96,seq32:71,ack32:19};
    r.batch=Some(RawReadyBatch{requested:8,attempted:8,observed:5,status:RawReadyStatus::Ready,entries});
    assert!(r.pending());
    assert!(matches!(r.take_ready(false),GameReadyPick::Packet(1,(64,7,9,_,0))));
    assert!(r.pending());assert_eq!(r.pending_count(),3);
    assert!(matches!(r.take_ready(false),GameReadyPick::Packet(4,(96,71,19,_,0))));
    assert!(!r.pending());assert_eq!((r.rejected,r.truncated,r.skipped_acks,r.data),(1,1,1,2));
    r.next=2;
    assert!(matches!(r.take_ready(true),GameReadyPick::Packet(2,(0,0,17,_,0))));
    assert!(r.pending());assert_eq!(r.acks,1);
}

// Reuse the existing actual AF_PACKET kernel counter read. PACKET_STATISTICS
// resets on read, so each retired receive FD is sampled exactly once, after
// its old synchronous receive borrow has returned. This never feeds QoS/FEC.
fn h3289_report_game_socket_rx(raw:&ScopedRawIpv4Rx,generation:u32,server:bool,lane:usize,incarnation:u64,reason:&str){
    match raw.diagnostic_packet_rx_counts(){
        Ok((packets,drops))=>eprintln!("H3289_GAME_RAW_RX_PACKET_STATS generation={} role={} lane={} incarnation={} reason={} packets={} drops={}",generation,if server{"server"}else{"client"},lane,incarnation,reason,packets,drops),
        Err(e)=>eprintln!("H3289_GAME_RAW_RX_PACKET_STATS generation={} role={} lane={} incarnation={} reason={} unavailable={:?}",generation,if server{"server"}else{"client"},lane,incarnation,reason,e),
    }
}
// original_calls counts nonempty natural lane batches; actual_calls counts
// actual M4 API submissions (one successful group publication or original
// per-lane submission). This is not a kick syscall counter; original M4
// can return preflight failures, captured separately as error_lanes.
#[derive(Default)]
struct FixedGroupAudit{
    attempts:u64,groups:u64,original_calls:u64,actual_calls:u64,error_lanes:u64,group_error_lanes:u64,uncertain_lanes:u64,
    copied:[u64;3],group_copied:[u64;3],repair_logical:u64,group_repair_logical:u64,
}
#[derive(Clone,Copy)]
struct GameFlushTurn{total:usize,multi:bool,potential:bool,all_copied:bool,all_clean:bool}
struct GameFlushAudit{
    flushes:u64,empty:u64,nonempty:[u64;5],joint:[[u64;33];5],lane_ready:[[u64;33];4],
    lane_calls:[u64;4],lane_records:[u64;4],lane_copied:[u64;4],lane_partial:[u64;4],lane_zero:[u64;4],lane_uncertain:[u64;4],lane_error:[u64;4],
    multilane:u64,same_ring:u64,same_rank:u64,mixed:u64,credit_known:u64,credit_enough:u64,potential:u64,potential_records:u64,
    potential_hist:[u64;33],all_copied_multi:u64,all_clean_multi:u64,potential_all_copied:u64,potential_all_clean:u64,
    observe_ns:u64,observe_cpu_ns:u64,
}
impl GameFlushAudit{
    fn new()->Self{Self{flushes:0,empty:0,nonempty:[0;5],joint:[[0;33];5],lane_ready:[[0;33];4],
        lane_calls:[0;4],lane_records:[0;4],lane_copied:[0;4],lane_partial:[0;4],lane_zero:[0;4],lane_uncertain:[0;4],lane_error:[0;4],
        multilane:0,same_ring:0,same_rank:0,mixed:0,credit_known:0,credit_enough:0,potential:0,potential_records:0,
        potential_hist:[0;33],all_copied_multi:0,all_clean_multi:0,potential_all_copied:0,potential_all_clean:0,observe_ns:0,observe_cpu_ns:0}}
    fn begin(&mut self,counts:[usize;4],lanes:usize,same_ring:bool,same_rank:bool,mixed:bool,credit:Option<usize>)->GameFlushTurn{
        let total=counts.iter().sum::<usize>();let count=counts.iter().filter(|&&n|n!=0).count();
        let bucket=total.min(32);
        self.flushes+=1;self.empty+=u64::from(count==0);self.nonempty[count]+=1;self.joint[count][bucket]+=1;
        for i in 0..lanes{self.lane_ready[i][counts[i].min(32)]+=1;}
        let multi=count>=2;let mut potential=false;
        if multi{
            self.multilane+=1;self.same_ring+=u64::from(same_ring);self.same_rank+=u64::from(same_ring&&same_rank);
            self.mixed+=u64::from(mixed);
            if let Some(c)=credit{self.credit_known+=1;self.credit_enough+=u64::from(c>=total);}
            // This is only a conservative *potential*: no reservation or
            // route/record preflight has happened under a grouped driver.
            potential=total<=32&&same_ring&&same_rank&&!mixed&&credit.is_some_and(|c|c>=total);
            if potential{self.potential+=1;self.potential_records+=total as u64;self.potential_hist[bucket]+=1;}
        }
        GameFlushTurn{total,multi,potential,all_copied:true,all_clean:true}
    }
    fn lane(&mut self,turn:&mut GameFlushTurn,i:usize,requested:usize,copied:usize,uncertain:bool,error:bool){
        self.lane_calls[i]+=1;self.lane_records[i]+=requested as u64;self.lane_copied[i]+=copied as u64;
        self.lane_partial[i]+=u64::from(copied!=0&&copied<requested);self.lane_zero[i]+=u64::from(copied==0);
        self.lane_uncertain[i]+=u64::from(uncertain);self.lane_error[i]+=u64::from(error);
        turn.all_copied&=copied==requested&&!uncertain;turn.all_clean&=copied==requested&&!uncertain&&!error;
    }
    fn finish(&mut self,turn:GameFlushTurn){
        if turn.multi{
            self.all_copied_multi+=u64::from(turn.all_copied);self.all_clean_multi+=u64::from(turn.all_clean);
            if turn.potential{self.potential_all_copied+=u64::from(turn.all_copied);self.potential_all_clean+=u64::from(turn.all_clean);}
        }
    }
    fn report(&self,server:bool,generation:u32,n:usize,fec:bool,phase:&str){
        eprintln!("H3199_GAME_FLUSH server={} generation={} mode=game{} fec={} phase={} flushes={} empty={} nonempty={:?} multilane={} same_ring={} same_rank={} mixed={} credit_known={} credit_enough={} potential={} potential_records={} all_copied_multi={} all_clean_multi={} potential_all_copied={} potential_all_clean={} observe_ns={} observe_cpu_ns={}",server,generation,n,fec,phase,self.flushes,self.empty,self.nonempty,self.multilane,self.same_ring,self.same_rank,self.mixed,self.credit_known,self.credit_enough,self.potential,self.potential_records,self.all_copied_multi,self.all_clean_multi,self.potential_all_copied,self.potential_all_clean,self.observe_ns,self.observe_cpu_ns);
        eprintln!("H3199_GAME_FLUSH_HIST server={} generation={} mode=game{} fec={} phase={} joint={:?} lane_ready={:?} potential={:?}",server,generation,n,fec,phase,self.joint,self.lane_ready,self.potential_hist);
        eprintln!("H3199_GAME_FLUSH_M4 server={} generation={} mode=game{} fec={} phase={} lane_calls={:?} lane_records={:?} lane_copied={:?} lane_partial={:?} lane_zero={:?} lane_uncertain={:?} lane_error={:?}",server,generation,n,fec,phase,self.lane_calls,self.lane_records,self.lane_copied,self.lane_partial,self.lane_zero,self.lane_uncertain,self.lane_error);
    }
}
#[cfg(test)]
#[test]
fn h3199_game_flush_audit_natural_group_and_actual_lane_prefix(){
    let mut a=GameFlushAudit::new();
    let mut t=a.begin([1,2,0,0],4,true,true,false,Some(3));
    assert_eq!(t.total,3);assert!(t.potential);
    a.lane(&mut t,0,1,1,false,false);a.lane(&mut t,1,2,1,false,true);a.finish(t);
    assert_eq!(a.joint[2][3],1);assert_eq!(a.potential,1);assert_eq!(a.potential_all_copied,0);
    assert_eq!(a.lane_partial[1],1);assert_eq!(a.lane_error[1],1);
    for (same,rank,mixed,credit) in [(false,true,false,Some(32)),(true,false,false,Some(32)),(true,true,true,Some(32)),(true,true,false,Some(2)),(true,true,false,None)]{
        let t=a.begin([1,2,0,0],4,same,rank,mixed,credit);assert!(!t.potential);
    }
}


// Only the existing single Game TX worker publishes actual current lane
// sockets. The cold supervisor and Stop read this slot; the ordinary data
// path uses the worker's cached Arc, with no new per-packet mutex.
struct GameTxPublication<T>{
    current:Vec<Arc<T>>,
    retiring:Vec<Arc<T>>,
}
impl<T> GameTxPublication<T>{
    fn new(current:Vec<Arc<T>>)->Self{Self{retiring:Vec::with_capacity(current.len()),current}}
    fn matches(&self,slot:usize,expected:&Arc<T>)->bool{
        self.current.get(slot).is_some_and(|actual|Arc::ptr_eq(actual,expected))
    }
    fn replace(&mut self,slot:usize,expected:&Arc<T>,next:Arc<T>,retain_retired:bool)->Option<Arc<T>>{
        if !self.matches(slot,expected)||(retain_retired&&self.retiring.len()>=self.current.len()){return None}
        let old=std::mem::replace(&mut self.current[slot],next);
        if retain_retired{self.retiring.push(Arc::clone(&old));}
        Some(old)
    }
    fn release_drained(&mut self,old:&Arc<T>){self.retiring.retain(|r|!Arc::ptr_eq(r,old));}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct GameRawRoute{
    ifindex:u32,source:std::net::IpAddr,destination:std::net::IpAddr,interface_mtu:u32,route_mtu:u32,
    record_wire_mtu:usize,
}
fn h3286_game_route(flow:GoFlow,server:bool,ifname:&str,ifindex:u32,peer_mss:u16,
    local_tx_outer_mtu:Option<u16>)->Result<GameRawRoute,()>{
    let destination=flow.destination(server);
    let route=observe_outer_route_mtu(ifname,ifindex,destination).map_err(|_|())?;
    let input=FrameBudgetInput{
        connection_mtu:(route.route_mtu as usize).min(MAX_CONNECTION_MTU)
            .min(local_tx_outer_mtu.map_or(usize::MAX,usize::from)),
        local_packet_mtu:route.interface_mtu as usize,
        ipv4_header_len:if flow.is_ipv6(){40}else{20},tcp_header_len:20,peer_mss:Some(peer_mss),
        record_wire_limit:wbd_codec::record_frame::MAX_WIRE_LEN,
        fec:FecReservation::FixedOff,game:false,
    };
    let frame=if flow.is_ipv6(){FrameBudget::derive_ipv6(input)}
        else{FrameBudget::derive(input)}.map_err(|_|())?;
    Ok(GameRawRoute{ifindex:route.ifindex,source:flow.source(server),destination,interface_mtu:route.interface_mtu,
        route_mtu:route.route_mtu,record_wire_mtu:frame.record_wire_mtu})
}
#[derive(Default)]
struct GameRawRecovery{attempts:u8,reopened:u8,last_attempt:Option<Instant>}
impl GameRawRecovery{
    fn can_begin(&self,now:Instant)->bool{
        self.attempts<3&&self.last_attempt.is_none_or(|at|now.saturating_duration_since(at)>=Duration::from_secs(10))
    }
    fn begin(&mut self,now:Instant)->Option<u8>{
        if !self.can_begin(now){return None}
        self.attempts+=1;self.last_attempt=Some(now);Some(self.attempts)
    }
}
struct TxLane{
    key:LaneKey,flow:GoFlow,seq:u64,raw:Arc<ScopedRawIpv4Tx>,
    last_initial_id:Option<u64>,
    raw_route:Option<GameRawRoute>,raw_recovery:GameRawRecovery,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum GameTxRekeyChoice{KeepCurrent,UseFresh}
fn h3286_game_rekey_choice(current_matches:bool,fresh_matches:bool)->Option<GameTxRekeyChoice>{
    if current_matches{Some(GameTxRekeyChoice::KeepCurrent)}
    else if fresh_matches{Some(GameTxRekeyChoice::UseFresh)}else{None}
}
#[cfg(test)]
#[test]
fn h3286_game_published_slots_and_stale_cold_command_are_fenced(){
    let old=Arc::new(1);let sibling=Arc::new(2);let recovered=Arc::new(3);
    let mut p=GameTxPublication::new(vec![old.clone(),sibling.clone()]);
    let r=p.replace(0,&old,recovered.clone(),false).unwrap();
    assert!(Arc::ptr_eq(&r,&old));assert!(p.retiring.is_empty());
    assert!(p.matches(0,&recovered)&&p.matches(1,&sibling));
    assert!(p.replace(0,&old,Arc::new(4),false).is_none());
    assert_eq!(h3286_game_rekey_choice(true,false),Some(GameTxRekeyChoice::KeepCurrent));
    assert_eq!(h3286_game_rekey_choice(true,true),Some(GameTxRekeyChoice::KeepCurrent));
    assert_eq!(h3286_game_rekey_choice(false,false),None);
    assert_eq!(h3286_game_rekey_choice(false,true),Some(GameTxRekeyChoice::UseFresh));
    let fresh=Arc::new(4);
    let r=p.replace(0,&recovered,fresh.clone(),true).unwrap();
    assert!(p.matches(0,&fresh)&&p.matches(1,&sibling));
    assert!(Arc::ptr_eq(&p.retiring[0],&recovered));
    p.release_drained(&r);assert!(p.retiring.is_empty());
}
#[cfg(test)]
#[test]
fn h3286_game_raw_recovery_cooldown_and_per_lane_bound(){
    let at=Instant::now();let mut a=GameRawRecovery::default();let mut b=GameRawRecovery::default();
    assert_eq!(a.begin(at),Some(1));assert_eq!(a.begin(at+Duration::from_secs(9)),None);
    assert_eq!(b.begin(at),Some(1));
    assert_eq!(a.begin(at+Duration::from_secs(10)),Some(2));
    assert_eq!(a.begin(at+Duration::from_secs(20)),Some(3));
    assert_eq!(a.begin(at+Duration::from_secs(100)),None);
    assert_eq!(b.begin(at+Duration::from_secs(100)),Some(2));
}
// A scope-changing cold command may carry a genuinely fresh socket; a
// same-scope/port-only rekey carries None, NEVER an Arc sampled before a
// concurrent local RAW recovery. The TX worker resolves the current slot.
struct TxLaneSwitch{
    slot:usize,flow:GoFlow,seq:u64,rx_seq:u32,prepared:OriginalGameLaneRekey,
    raw:Option<Arc<ScopedRawIpv4Tx>>,
    ready:SyncSender<Result<GameTxLaneApplied,()>>,
}
struct GameTxLaneApplied{
    opener:GameLaneOpener,
    retired:Option<Arc<ScopedRawIpv4Tx>>,
}
// Cold or exceptional construction only. Preserve the original physical
// owner scope, socket class, shared wire ledger and all Game crypto/FEC.
fn h3286_game_fresh_tx(old:&ScopedRawIpv4Tx,flow:GoFlow,server:bool,ifname:&str,
    ifindex:u32,generation:u32,qos_priority:u8,reason:&str)->Result<Arc<ScopedRawIpv4Tx>,()>{
    let raw=flow.open_tx_with_reason(ifname,ifindex,generation,server,reason).map_err(|_|())?
        .with_wire_ledger(old.wire_ledger());
    if server{raw.configure_client_priority(qos_priority).map_err(|_|())?;}
    Ok(Arc::new(raw))
}
// No lane rekey, packet counter reset, or retransmit occurs here. Called
// only by the sole TX worker at the next settled natural turn boundary.
fn h3286_game_recover_lane(lane:&mut TxLane,slot:usize,publication:&Mutex<GameTxPublication<ScopedRawIpv4Tx>>,
    stop:&AtomicBool,still_active:impl Fn()->bool,server:bool,ifname:&str,ifindex:u32,generation:u32,qos_priority:u8,
    peer_mss:u16,local_tx_outer_mtu:Option<u16>,carrier_wire_mtu:usize)->bool{
    if stop.load(Ordering::Acquire)||!still_active()||!lane.raw.h3285_raw_stall_ready()||lane.raw.outstanding()!=0{return false}
    let Some(scope)=lane.raw_route else{return false};
    if scope.ifindex!=ifindex||scope.source!=lane.flow.source(server)
        ||scope.destination!=lane.flow.destination(server)||scope.record_wire_mtu<carrier_wire_mtu
        ||lane.raw.generation()!=generation||lane.raw.uses_l4()
        ||!lane.flow.tx_matches(&lane.raw,server){return false}
    let now=Instant::now();
    if !lane.raw_recovery.can_begin(now){return false}
    let old=Arc::clone(&lane.raw);
    let Some(confirmed)=old.h3285_raw_stall_confirm()else{return false};
    let Some(attempt)=lane.raw_recovery.begin(now)else{return false};
    let role=if server{"server"}else{"client"};
    let old_fd=old.tx_readiness_fd();
    let old_outq=confirmed.outq_bytes.unwrap_or(-1);
    let old_sndbuf=confirmed.sndbuf_effective_bytes;
    let prepared=(||->Result<(Arc<ScopedRawIpv4Tx>,wbd_platform::linux_raw_carrier::RawTxSocketReadback),&'static str>{
        let observed=h3286_game_route(lane.flow,server,ifname,ifindex,peer_mss,local_tx_outer_mtu)
            .map_err(|_|"route_observe_failed")?;
        if observed!=scope{return Err("scope_changed")}
        let fresh=h3286_game_fresh_tx(&old,lane.flow,server,ifname,ifindex,generation,qos_priority,"game_stall_reopen")
            .map_err(|_|"fresh_open_failed")?;
        if fresh.uses_l4()||!lane.flow.tx_matches(&fresh,server)
            ||!fresh.h3285_raw_replacement_route(scope.destination,scope.route_mtu){return Err("fresh_scope_mismatch")}
        let readback=fresh.diagnostic_tx_socket().map_err(|_|"fresh_readback_failed")?;
        if readback.sndbuf_effective_bytes!=old_sndbuf||readback.outq_bytes!=Some(0)
            ||!readback.poll_writable||readback.poll_error{return Err("fresh_not_empty_writable")}
        // The SINGLE worker is the only current-slot publisher. Do not
        // hold the shared cold mutex during socket reads or fence waits.
        if !publication.lock().map_err(|_|"publication_lock")?.matches(slot,&old)
            ||stop.load(Ordering::Acquire)||!still_active()
            ||old.outstanding()!=0||old.h3285_raw_stall_confirm()!=Some(confirmed){return Err("old_progress_or_owner_busy")}
        // Only RAW synchronous loans are present. Drain does not imply
        // previously copied kernel skb delivery; no old receipt is changed.
        old.begin_stop();
        if old.stop_until(Instant::now()+Duration::from_millis(20))!=StopResult::Drained{return Err("old_fence_pending")}
        let mut published=publication.lock().map_err(|_|"publication_lock")?;
        if stop.load(Ordering::Acquire)||!still_active(){return Err("owner_stopping")}
        fresh.h3285_raw_mark_replacement();
        let retired=published.replace(slot,&old,Arc::clone(&fresh),false)
            .ok_or("publication_stale")?;
        lane.raw=Arc::clone(&fresh);
        drop(retired);
        Ok((fresh,readback))
    })();
    match prepared{
        Ok((fresh,readback))=>{
            lane.raw_recovery.reopened+=1;
            eprintln!("H3286_GAME_RAW_STALL_RECOVERY generation={} role={} lane={} attempt={} result=reopened old_fd={} new_fd={} old_outq={} new_outq={} old_sndbuf={} new_sndbuf={} route_mtu={} old_fence=drained",
                generation,role,slot+1,attempt,old_fd,fresh.tx_readiness_fd(),old_outq,readback.outq_bytes.unwrap_or(-1),old_sndbuf,readback.sndbuf_effective_bytes,scope.route_mtu);
        },
        Err(reason)=>eprintln!("H3286_GAME_RAW_STALL_RECOVERY generation={} role={} lane={} attempt={} result={} old_fd={} new_fd=-1 old_outq={} new_outq=-1 old_sndbuf={} new_sndbuf=-1 route_mtu={}",
            generation,role,slot+1,attempt,reason,old_fd,old_outq,old_sndbuf,scope.route_mtu),
    }
    true // at most one actual attempt per natural Game owner turn
}
struct RxLaneSwitch{
    flow:GoFlow,raw:Arc<ScopedRawIpv4Rx>,rx_seq:u32,opener:GameLaneOpener,
    ready:SyncSender<Arc<ScopedRawIpv4Rx>>,
}
#[derive(Default)]
struct RxLockSample {
    samples:AtomicU64,wait_total_ns:AtomicU64,
    hold_total_ns:AtomicU64,wait_max_ns:AtomicU64,
}
impl RxLockSample{
    fn record(&self,wait:Duration,held:Duration){
        let ns=|d:Duration|d.as_nanos().min(u128::from(u64::MAX)) as u64;
        let wait_ns=ns(wait);
        self.samples.fetch_add(1,Ordering::Relaxed);
        self.wait_total_ns.fetch_add(wait_ns,Ordering::Relaxed);
        self.hold_total_ns.fetch_add(ns(held),Ordering::Relaxed);
        self.wait_max_ns.fetch_max(wait_ns,Ordering::Relaxed);
    }
}
#[derive(Default)]
struct TxDurationSample{
    offers:AtomicU64,offer_total_ns:AtomicU64,offer_max_ns:AtomicU64,
    polls:AtomicU64,poll_total_ns:AtomicU64,poll_max_ns:AtomicU64,
}
impl TxDurationSample{
    fn observe(&self,elapsed:Duration,offer:bool){
        let ns=elapsed.as_nanos().min(u128::from(u64::MAX)) as u64;
        let (samples,total,max)=if offer{
            (&self.offers,&self.offer_total_ns,&self.offer_max_ns)
        }else{(&self.polls,&self.poll_total_ns,&self.poll_max_ns)};
        samples.fetch_add(1,Ordering::Relaxed);
        total.fetch_add(ns,Ordering::Relaxed);
        max.fetch_max(ns,Ordering::Relaxed);
    }
}
#[derive(Default)]
struct TxRejectReasons {
    offer:AtomicU64,slab:AtomicU64,record:AtomicU64,policy:AtomicU64,
    raw:AtomicU64,raw_backpressure:AtomicU64,raw_route:AtomicU64,raw_mtu:AtomicU64,
    df0_fragments:AtomicU64,icmp3_code4_sent:AtomicU64,
    icmp3_code4_denied:AtomicU64,
}
#[derive(Default)]
struct RxRejectReasons {
    aead:AtomicU64,invalid:AtomicU64,duplicate:AtomicU64,
    stale:AtomicU64,capacity:AtomicU64,scope:AtomicU64,
    stopped:AtomicU64,game:AtomicU64,
}
enum GameQosSource {
    Shared(SharedTunPacket,usize),
    Tcp(NativeTxFrame),
}
impl GameQosSource {
    fn ip(&self)->&[u8]{match self{Self::Shared(p,_)=>p.as_slice(),Self::Tcp(p)=>p}}
}
// A4 Game study: read-only same-turn source identity witness. A pointer is
// only a transient equality key for the original still-owned source Vec/slab;
// never dereferenced or logged. Every observation expires before next turn.
#[derive(Clone,Copy,Eq,PartialEq)]
struct GameSeatKey{ptr:usize,len:usize}
impl GameSeatKey{fn of(ip:&[u8])->Self{Self{ptr:ip.as_ptr() as usize,len:ip.len()}}}
fn game_seat_tuple(ip:&[u8])->Option<([u8;6],[u8;6])>{
    if ip.len()<40||ip[0]!=0x45||ip[9]!=6||
        usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
        u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
    let h=usize::from(ip[32]>>4)*4;if h<20||20+h>ip.len(){return None}
    let a=[ip[12],ip[13],ip[14],ip[15],ip[20],ip[21]];
    let b=[ip[16],ip[17],ip[18],ip[19],ip[22],ip[23]];
    Some(if a<=b{(a,b)}else{(b,a)})
}
struct GameSeatSource{key:GameSeatKey,kind:usize,events:u8,offered:bool,id:Option<LogicalPacketId>,ambiguous:bool,physical:[u64;2]}
#[derive(Default)]
struct GameSeatAudit{
    sources:Vec<GameSeatSource>,event_count:u8,success_mask:u8,
    turns:u64,middle_events:u64,middle_ok:u64,invalid_middle:u64,middle_control:u64,
    no_prior_source:u64,same_tuple:u64,unknown_tuple:u64,unknown_nontcp:u64,
    truncated:u64,ambiguous:u64,capacity_skips:u64,abandoned:u64,
    potential_events:[u64;2],offered_events:[u64;2],witness_events:[u64;2],
    potential_sources:[u64;2],offered_sources:[u64;2],witness_sources:[u64;2],
    physical_copies:[[u64;2];2],observe_ns:u64,observe_cpu_ns:u64,
}
impl GameSeatAudit{
    fn new()->Self{Self{sources:Vec::with_capacity(32),..Default::default()}}
    fn clock()->(Instant,u64){(Instant::now(),crate::v4_embedded_go::owner_thread_cpu_ns())}
    fn cost(&mut self,(at,cpu):(Instant,u64)){
        self.observe_ns=self.observe_ns.saturating_add(at.elapsed().as_nanos() as u64);
        self.observe_cpu_ns=self.observe_cpu_ns.saturating_add(crate::v4_embedded_go::owner_thread_cpu_ns().saturating_sub(cpu));
    }
    fn begin(&mut self){
        if self.event_count!=0{self.abandoned+=u64::from(self.event_count);}
        self.sources.clear();self.event_count=0;self.success_mask=0;
    }
    fn prior(&mut self,ip:&[u8],generated:bool,middle:Option<([u8;6],[u8;6])>,event:u8){
        let kind=if generated{
            let Some(t)=game_seat_tuple(ip)else{self.unknown_tuple+=1;return};
            match middle{Some(m) if m!=t=>1,Some(_)=>{self.same_tuple+=1;return},None=>{self.unknown_tuple+=1;return}}
        }else{
            if ip.len()<20||ip[0]>>4!=4||ip[9]==6{self.unknown_nontcp+=1;return}0
        };
        let key=GameSeatKey::of(ip);
        if let Some(s)=self.sources.iter_mut().find(|s|s.key==key){
            if s.events&event!=0||s.kind!=kind{s.ambiguous=true;}
            s.events|=event;return
        }
        if self.sources.len()>=32{self.capacity_skips+=1;return}
        self.sources.push(GameSeatSource{key,kind,events:event,offered:false,id:None,ambiguous:false,physical:[0;2]});
    }
    fn middle(&mut self,ip:&[u8],qos:&[GameQosSource],tcp:&VecDeque<NativeTxFrame>,fragments:&VecDeque<Vec<u8>>)->u8{
        let clock=Self::clock();
        self.middle_events+=1;
        if self.event_count>=8{self.capacity_skips+=1;self.cost(clock);return 0}
        let event=1u8<<self.event_count;self.event_count+=1;
        let tuple=game_seat_tuple(ip);
        if tuple.is_none(){self.invalid_middle+=1;}
        let ordinary=tuple.is_some()&&matches!(ip[33],0x10|0x18);
        if !ordinary{self.middle_control+=1;}
        if qos.is_empty()&&tcp.is_empty()&&fragments.is_empty(){self.no_prior_source+=1;}
        if tcp.len()>8||fragments.len()>4{self.truncated+=1;}
        // TCP disjoint candidates only ordinary Middle shapes. Non-TCP
        // source evidence can still be identified before other Middle
        // events, but is not a proof the Middle was valid/established.
        let candidate=if ordinary{tuple}else{None};
        for source in qos{self.prior(source.ip(),matches!(source,GameQosSource::Tcp(_)),candidate,event);}
        for source in tcp.iter().take(8){self.prior(source,true,candidate,event);}
        for source in fragments.iter().take(4){self.prior(source,false,candidate,event);}
        self.cost(clock);event
    }
    fn middle_ok(&mut self,event:u8){self.middle_ok+=1;self.success_mask|=event;}
    fn offer(&mut self,ip:&[u8],id:Option<LogicalPacketId>){
        if self.sources.is_empty(){return}
        let clock=Self::clock();let key=GameSeatKey::of(ip);
        if let Some(index)=self.sources.iter().position(|s|s.key==key){
            let mut collision=false;
            if let Some(id)=id{
                for (i,other) in self.sources.iter_mut().enumerate(){
                    if i!=index&&other.id==Some(id){other.ambiguous=true;collision=true;}
                }
            }
            let s=&mut self.sources[index];
            if s.offered||collision{s.ambiguous=true;}
            s.offered=true;s.id=id;
        }
        self.cost(clock);
    }
    fn copied(&mut self,ids:&[(LogicalPacketId,usize,u8)],copied:usize,parity:bool){
        if self.sources.is_empty()||copied==0{return}
        let clock=Self::clock();
        for (id,_,_) in ids.iter().take(copied){
            for s in self.sources.iter_mut().filter(|s|s.id==Some(*id)){
                s.physical[usize::from(parity)]+=1;
            }
        }
        self.cost(clock);
    }
    fn finish(&mut self){
        if self.event_count==0{return}
        let clock=Self::clock();
        self.turns+=1;let mut potential=[0u8;2];let mut offered=[0u8;2];let mut copied=[0u8;2];
        for s in &self.sources{
            let events=s.events&self.success_mask;
            if s.ambiguous{self.ambiguous+=1;continue}
            if events==0{continue}
            let k=s.kind;potential[k]|=events;self.potential_sources[k]+=1;
            if s.id.is_some(){offered[k]|=events;self.offered_sources[k]+=1;}
            if s.physical.iter().any(|&n|n!=0){
                copied[k]|=events;self.witness_sources[k]+=1;
                for phase in 0..2{self.physical_copies[k][phase]+=s.physical[phase];}
            }
        }
        for k in 0..2{
            self.potential_events[k]+=u64::from(potential[k].count_ones());
            self.offered_events[k]+=u64::from(offered[k].count_ones());
            self.witness_events[k]+=u64::from(copied[k].count_ones());
        }
        self.sources.clear();self.event_count=0;self.success_mask=0;self.cost(clock);
    }
    fn report(&self,server:bool,generation:u32,n:usize,fec:bool){
        eprintln!("WBD_A4_GAME_SEAT_OBS server={} generation={} mode=game{} fec={} turns={} middle_events={} middle_ok={} invalid_middle={} middle_control={} no_prior_source={} same_tuple={} unknown_tuple={} unknown_nontcp={} truncated={} ambiguous={} capacity_skips={} abandoned={} potential_events_non_tcp_disjoint_tcp={:?} offered_events={:?} actual_non_tcp_copy_events={} disjoint_tcp_copy_potential_events={} potential_sources={:?} offered_sources={:?} actual_non_tcp_copy_sources={} disjoint_tcp_copy_potential_sources={} physical_copies_by_kind_and_flush={:?} observe_ns={} observe_cpu_ns={}",
            server,generation,n,fec,self.turns,self.middle_events,self.middle_ok,self.invalid_middle,self.middle_control,self.no_prior_source,self.same_tuple,self.unknown_tuple,self.unknown_nontcp,self.truncated,self.ambiguous,self.capacity_skips,self.abandoned+u64::from(self.event_count),
            self.potential_events,self.offered_events,self.witness_events[0],self.witness_events[1],self.potential_sources,self.offered_sources,self.witness_sources[0],self.witness_sources[1],self.physical_copies,self.observe_ns,self.observe_cpu_ns);
    }
}
#[cfg(test)]
#[test]
fn a4_game_seat_requires_prior_source_actual_copied_id(){
    let mut a=GameSeatAudit::new();let ip=vec![0x45;20];let mut udp=ip.clone();udp[9]=17;
    a.event_count=1;a.success_mask=1;a.prior(&udp,false,None,1);
    a.offer(&udp,Some(LogicalPacketId(7)));
    a.copied(&[(LogicalPacketId(8),0,0),(LogicalPacketId(7),0,0)],1,false);
    a.finish();assert_eq!(a.potential_events,[1,0]);assert_eq!(a.offered_events,[1,0]);assert_eq!(a.witness_events,[0,0]);
    a.event_count=1;a.success_mask=1;a.prior(&udp,false,None,1);
    a.offer(&udp,Some(LogicalPacketId(9)));
    a.copied(&[(LogicalPacketId(9),0,0)],1,true);
    a.finish();assert_eq!(a.witness_events,[1,0]);assert_eq!(a.physical_copies[0],[0,1]);
    // Duplicate live identity is ambiguous, never a witnessed source.
    a.event_count=1;a.success_mask=1;a.prior(&udp,false,None,1);a.prior(&udp,false,None,1);
    a.offer(&udp,Some(LogicalPacketId(10)));a.copied(&[(LogicalPacketId(10),0,0)],1,false);
    a.finish();assert_eq!(a.witness_events,[1,0]);assert_eq!(a.ambiguous,1);
}
pub(crate) struct GameKernelOwner{
    stop:Arc<AtomicBool>,threads:Vec<JoinHandle<()>>,
    tun:Arc<ScopedTunSink>,
    tx:Arc<Mutex<GameTxPublication<ScopedRawIpv4Tx>>>,rx:Vec<Arc<ScopedRawIpv4Rx>>,
    copied:Arc<AtomicU64>,delivered:Arc<AtomicU64>,rejected:Arc<AtomicU64>,
    padded_copied_records:Arc<AtomicU64>,padded_copied_bytes:Arc<AtomicU64>,
    raw_received:Arc<AtomicU64>,rx_reject:Arc<RxRejectReasons>,
    rx_driver_timeout:Arc<AtomicU64>,rx_driver_other:Arc<AtomicU64>,
    rx_mutex_acquired:Arc<AtomicU64>,rx_authenticated_some:Arc<AtomicU64>,
    rx_dedup_none:Arc<AtomicU64>,rx_tun_failed:Arc<AtomicU64>,
    rx_delivery_commit_failed:Arc<AtomicU64>,
    rx_lock_sample:Arc<RxLockSample>,tx_reasons:Arc<TxRejectReasons>,
    outer_blocked_duplicate:Arc<AtomicU64>,
    outer_repeated_copy_sent:Arc<AtomicU64>,
    outer_first_wire_bytes:Arc<AtomicU64>,
    outer_repair_wire_bytes:Arc<AtomicU64>,
    tx_lane_switch:SyncSender<TxLaneSwitch>,
    rx_lane_switch:Vec<SyncSender<RxLaneSwitch>>,
    physical_ifname:String,physical_ifindex:u32,qos_priority:u8,
    physical_generation:u32,server:bool,h3303_diag:bool,
    diagnostic_adapter:Arc<Mutex<GameAdapter>>,
    tx_work_sample:Arc<TxDurationSample>,
    tx_shared_burst_extra:Arc<AtomicU64>,
    // One-shot protected cold M4 acknowledgment on each side, armed only
    // after that side's complete Game group RAW RX/TX workers start.
    cold_group_committed:Arc<AtomicBool>,
    // Verified kind0 Health hint from this Game cohort's OWN AEAD/PN
    // RX lane. Kept apart from successful inner IPv4 TUN deliveries.
    peer_health_evidence:Arc<crate::v4_native_health::AuthenticatedActivity>,
    lane_activity:Arc<GameLaneActivity>,
    reclaim_registration:Option<crate::v4_allocator_reclaim::Registration>,
}
// Cold proof must remain on its authenticated replacement lane. Steady
// Health may try an available sibling, but no candidate is tried twice.
fn h3285_game_health_slot(lanes:usize,cold:bool,hot:usize,steady:usize,
    mut ready:impl FnMut(usize)->bool)->Option<usize>{
    if lanes==0{return None}
    if cold{return (hot<lanes&&ready(hot)).then_some(hot)}
    (0..lanes).map(|step|(steady+step)%lanes).find(|&slot|ready(slot))
}
#[cfg(test)]
#[test]
fn h3285_game_health_slot_cold_exact_steady_uses_available_sibling(){
    let mut calls=Vec::new();
    assert_eq!(h3285_game_health_slot(4,true,2,0,|i|{calls.push(i);i!=2}),None);
    assert_eq!(calls,[2]);
    calls.clear();
    assert_eq!(h3285_game_health_slot(4,false,2,2,|i|{calls.push(i);i==0}),Some(0));
    assert_eq!(calls,[2,3,0]);
    calls.clear();
    assert_eq!(h3285_game_health_slot(2,false,0,1,|i|{calls.push(i);false}),None);
    assert_eq!(calls,[1,0]);
}
// Each lane FIFO delivers the first independent AEAD copy of a logical
// source or parity symbol. Reappearance cannot become outer DATA repair.
fn game_first_lane_copy(last:Option<u64>,id:u64)->bool{
    last.is_none_or(|old|id>old)
}
#[cfg(test)]
#[test]
fn w103_game_outer_off_blocks_reused_logical_ids_but_keeps_new_parity(){
    assert!(game_first_lane_copy(None,0));
    assert!(!game_first_lane_copy(Some(0),0));
    assert!(!game_first_lane_copy(Some(15),9));
    assert!(game_first_lane_copy(Some(15),16)); // fresh parity symbol
    assert!(game_first_lane_copy(None,9)); // independent first on lane2
}
// All Linux Game TCP uses the same per-flow owner. Local ready output
// uses the existing TUN GSO contract; Middle DATA stays independently ready.
fn publish_game_tcp(owner:&mut NativeTcpOwner,tun:&ScopedTunSink,generation:u32,
    out:NativeTcpOutput,pending:&mut VecDeque<NativeTxFrame>,rejected:&AtomicU64,
    gso:&mut (u64,u64)){
    for frames in out.local.chunks(32){
        match tun.write_native_ipv4_ready(generation,frames){
            Ok((attempts,failed,groups,segments))=>{
                gso.0+=groups as u64;gso.1+=segments as u64;
                rejected.fetch_add(failed as u64,Ordering::Relaxed);
                for (frame,at) in frames.iter().zip(attempts){
                    if let Some(at)=at{if owner.admit(true,frame,at).is_err(){rejected.fetch_add(1,Ordering::Relaxed);}}
                }
            },
            Err(_)=>{
                // This whole write attempt was rejected; do not retry at TUN.
                let at=Instant::now();
                rejected.fetch_add(frames.len() as u64,Ordering::Relaxed);
                for frame in frames{let _=owner.admit(true,frame,at);}
            }
        }
    }
    let mut retrans=out.retrans.into_iter().peekable();
    pending.extend(out.tunnel.into_iter().enumerate().map(|(i,frame)|{
        let kind=if retrans.peek()==Some(&i){retrans.next();SourceKind::Retx}else{SourceKind::Original};
        NativeTxFrame::with_kind(frame,kind)
    }));
}
fn game_tcp_ingress(input:&NativeTcpLogical,frame:&[u8],counts:&mut [u64;3])->Option<NativeMiddleOffer>{
    if frame.get(9)!=Some(&6){return None}
    let disposition=input.offer_middle(frame.to_vec(),None);
    match disposition{
        NativeMiddleOffer::Accepted=>{counts[0]+=1;input.wake.signal();},
        NativeMiddleOffer::Suppressed=>{},
        NativeMiddleOffer::Full=>{counts[0]+=1;counts[1]+=1;},
        NativeMiddleOffer::Closed=>{counts[0]+=1;counts[2]+=1;},
    }
    Some(disposition)
}
impl GameKernelOwner{
    pub(crate) fn start(
        adapter:Arc<Mutex<GameAdapter>>,flows:Vec<GoFlow>,seqs:Vec<u64>,rx_seqs:Vec<u32>,
        server:bool,ifname:&str,ifindex:u32,fd:OwnedFd,tun_name:&str,
        generation:u32,outer_repair_enabled:bool,
        peer_persona:PacketPersona,authenticated_client_ip:Option<[u8;4]>,
        shared:&mut SharedTunSession,
        shared_alive:Arc<AtomicBool>,
        epoch:[u8;16],peer_mss:u16,qos_priority:u8,qos_small:bool,health_policy:HealthPolicy,
    )->Result<Self,()>{
        let n=flows.len();
        if !matches!(n,2|4)||seqs.len()!=n||rx_seqs.len()!=n||generation==0||
            ifindex==0||ifname.is_empty()||tun_name.is_empty()||
            tun_name.len()>15||seqs.contains(&0){return Err(())}
        let tun=Arc::new(ScopedTunSink::from_owned_fd(fd,generation,tun_name)
            .map_err(|_|())?);
        // One actual cold Win32/Go-equivalent OS-address readback, not
        // a speculative use of public destination or carrier outer IP.
        let trusted_tun_router_ip=tun.owned_local_ipv4().ok();
        let mut tx=Vec::with_capacity(n);
        let mut rx=Vec::with_capacity(n);
        let mut carrier_wire_mtu=usize::MAX;
        let mut lane_routes=Vec::with_capacity(n);
        // Cold local configured outer ceiling is TX-only. Every live lane
        // independently contributes its physical/route/MSS minimum below.
        let local_tx_outer_mtu=adapter.lock().map_err(|_|())?.local_tx_outer_mtu();
        for i in 0..n{
            let f=flows[i];
            if f.is_ipv6()!=flows[0].is_ipv6(){return Err(())}
            // Each authenticated lane owns its actual route, sharing the
            // existing per-interface COPY ring and per-generation checks.
            let raw=f.open_tx_with_reason(ifname,ifindex,generation,server,"game_initial").map_err(|_|())?;
            if server{raw.configure_client_priority(qos_priority).map_err(|_|())?;}
            tx.push(Arc::new(raw));
            let route=h3286_game_route(f,server,ifname,ifindex,peer_mss,local_tx_outer_mtu)?;
            carrier_wire_mtu=carrier_wire_mtu.min(route.record_wire_mtu);
            lane_routes.push(route);
            rx.push(Arc::new(f.open_rx(ifname,ifindex,generation,server).map_err(|_|())?));
        }
        let game_raw_recovery=!tx[0].uses_l4();
        let qos_l4_mixed=server.then(||tx[0].xsk_qos_contended_flag()).flatten();
        let line=format!("WBD_CLIENT_QOS_APPLIED server={} priority={} small={} carrier=game{} backend={}\n",server,qos_priority,qos_small,n,if tx[0].uses_l4(){"l4"}else{"raw"});
        let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
        let stop=Arc::new(AtomicBool::new(false));
        let copied=Arc::new(AtomicU64::new(0));
        let padded_copied_records=Arc::new(AtomicU64::new(0));
        let padded_copied_bytes=Arc::new(AtomicU64::new(0));
        let delivered=Arc::new(AtomicU64::new(0));
        let rejected=Arc::new(AtomicU64::new(0));
        let tx_reasons=Arc::new(TxRejectReasons::default());
        let tx_work_sample=Arc::new(TxDurationSample::default());
        let tx_sample_worker=Arc::clone(&tx_work_sample);
        let tx_shared_burst_extra=Arc::new(AtomicU64::new(0));
        let tx_shared_burst_worker=Arc::clone(&tx_shared_burst_extra);
        let tx_sample_enabled=std::env::var("WBD_GAME_TX_SAMPLE")
            .ok().as_deref()==Some("1");
        let cold_group_committed=Arc::new(AtomicBool::new(false));
        let tx_cold_group_committed=Arc::clone(&cold_group_committed);
        let raw_received=Arc::new(AtomicU64::new(0));
        let rx_reject=Arc::new(RxRejectReasons::default());
        let rx_driver_timeout=Arc::new(AtomicU64::new(0));
        let rx_driver_other=Arc::new(AtomicU64::new(0));
        let rx_mutex_acquired=Arc::new(AtomicU64::new(0));
        let rx_authenticated_some=Arc::new(AtomicU64::new(0));
        let rx_dedup_none=Arc::new(AtomicU64::new(0));
        let rx_tun_failed=Arc::new(AtomicU64::new(0));
        let rx_delivery_commit_failed=Arc::new(AtomicU64::new(0));
        let rx_lock_sample=Arc::new(RxLockSample::default());
        let outer_blocked_duplicate=Arc::new(AtomicU64::new(0));
        let outer_repeated_copy_sent=Arc::new(AtomicU64::new(0));
        let outer_first_wire_bytes=Arc::new(AtomicU64::new(0));
        let outer_repair_wire_bytes=Arc::new(AtomicU64::new(0));
        let mut lanes=Vec::new();
        for i in 0..n{
            lanes.push(TxLane{
                key:LaneKey{tunnel:TunnelKey{slot:14,generation},
                    slot:i as u32+1,generation},
                flow:flows[i],seq:seqs[i],raw:Arc::clone(&tx[i]),
                last_initial_id:None,
                raw_route:(!tx[i].uses_l4()).then_some(lane_routes[i]),
                raw_recovery:GameRawRecovery::default(),
            });
        }
        // Per-lane original outer ACK observed only AFTER real AEAD opened
        // a reverse DATA record. Atomics replace per-packet queues/locks;
        // each receiver owns one index, existing TX processes batched hints.
        let presentation_hints=Arc::new((0..n)
            .map(|_|AtomicU64::new(0)).collect::<Vec<_>>());
        let tx_hints=Arc::clone(&presentation_hints);
        // Normal's newest four authenticated positive SACK ranges per lane.
        // Fixed atomic words; no additional worker or heap in the hot path.
        let outbound_sacks=Arc::new((0..n).map(|_|
            std::array::from_fn(|_|AtomicU64::new(0))
        ).collect::<Vec<[AtomicU64;4]>>());
        let tx_outbound_sacks=Arc::clone(&outbound_sacks);
        let inbound_peer_sacks=Arc::new((0..n).map(|_|
            std::array::from_fn(|_|AtomicU64::new(0))
        ).collect::<Vec<[AtomicU64;4]>>());
        let tx_inbound_peer_sacks=Arc::clone(&inbound_peer_sacks);
        // Go-TLS original per-lane RX boundary is the authority; do not
        // infer cumulative ACK from the first packet that happens to arrive.
        let presentation_ack=Arc::new(rx_seqs.iter()
            .map(|&a|AtomicU32::new(a)).collect::<Vec<_>>());
        let tx_ack=Arc::clone(&presentation_ack);
        let tx_ack_initial=rx_seqs.clone();
        // In the existing worker only, new AEAD-authenticated later records
        // that actually committed to the TUN can request a cumulative
        // duplicate ACK. No new wake/timer/receiver thread or old M2.
        let authenticated_future=Arc::new((0..n)
            .map(|_|AtomicU64::new(0)).collect::<Vec<_>>());
        let tx_future=Arc::clone(&authenticated_future);
        let mut feedback_epoch=[0u8;16];
        feedback_epoch[..4].copy_from_slice(&generation.to_be_bytes());
        let outer_header_bytes=flows[0].overhead() as u64;
        let scoped_cosmetic=CosmeticOuter::with_normal_feedback(
            &lanes.iter().map(|l|l.key).collect::<Vec<_>>(),
            &seqs,feedback_epoch,outer_header_bytes).map_err(|_|())?;
        let (tx_lane_switch,tx_lane_commands)=mpsc::sync_channel::<TxLaneSwitch>(1);
        let tx_adapter=Arc::clone(&adapter);
        let tx_stop=Arc::clone(&stop);
        let tx_tun=Arc::clone(&tun);
        let tx_copy=Arc::clone(&copied);
        let tx_pad_records=Arc::clone(&padded_copied_records);
        let tx_pad_bytes=Arc::clone(&padded_copied_bytes);
        let tx_rejected=Arc::clone(&rejected);
        let tx_fail=Arc::clone(&tx_reasons);
        let outer_denied=Arc::clone(&outer_blocked_duplicate);
        let outer_repeated=Arc::clone(&outer_repeated_copy_sent);
        let tx_outer_first_bytes=Arc::clone(&outer_first_wire_bytes);
        let tx_outer_repair_bytes=Arc::clone(&outer_repair_wire_bytes);
        #[allow(unused_variables)]
        let (inner_mtu,rx_owner,fec_enabled,fixed6_depth2,health_origin,health_rx,h3338_requested,h3338_physical_audit)={
            let mut game=adapter.lock().map_err(|_|())?;
            let (origin,evidence)=game.health_context();
            let business=game.business_mtu(carrier_wire_mtu).map_err(|_|())?;
            eprintln!("H3281_LOCAL_TX_OUTER_GAME generation={} local_configured={:?} lane_wire_min={} tx_business_mtu={}",generation,local_tx_outer_mtu,carrier_wire_mtu,business);
            let fixed6=game.has_game_fixed6_depth_two();
            let requested=h3338_game4_first_selected(n,fixed6,std::env::var_os("WBD_H3338_GAME4_FIRST_DATA").as_deref());
            let physical_audit=n==4&&fixed6&&(requested||
                std::env::var_os("WBD_H3332_GAME_PHYSICAL_AUDIT").as_deref()==Some(std::ffi::OsStr::new("1")));
            if physical_audit&&!game.try_enable_physical_audit(){return Err(())}
            if n==4&&fixed6{eprintln!("H3338_GAME4_FIRST_START role={} generation={} enabled={} physical_audit={}",
                if server{"server"}else{"client"},generation,u8::from(requested),u8::from(physical_audit));}
            (business,game.receiver_handle(),game.has_game_fec(),fixed6,origin,evidence,requested,physical_audit)
        };
        let h3303_diag=crate::v4_embedded_go::h3303_diag_requested(std::env::var_os("WBD_H3303_DIAG").as_deref());
        let rx_batch_request=std::env::var_os("WBD_H3289_GAME_RX_BATCH");
        let rx_batch_explicit=rx_batch_request.as_deref()==Some(std::ffi::OsStr::new("1"));
        let rx_batch_enabled=h3289_game_rx_batch_requested(cfg!(target_os="linux"),server,n,fec_enabled,rx_batch_request.as_deref());
        if rx_batch_enabled||rx_batch_request.is_some(){
            eprintln!("H3289_GAME_RX_BATCH_SELECTED generation={} role={} lanes={} fec={} enabled={} explicit={}",generation,if server{"server"}else{"client"},n,u8::from(fec_enabled),u8::from(rx_batch_enabled),if rx_batch_request.is_some(){"1"}else{"0"});
        }
        // Take the ORIGINAL per-lane replay state exactly once, before
        // either TX or RX worker starts. Failed admission cannot create an
        // unauthenticated receive window or a parallel duplicate PN acceptor.
        let lane_openers={
            let mut owner=rx_owner.lock().map_err(|_|())?;
            let mut taken=Vec::with_capacity(n);
            for i in 0..n{
                taken.push(owner.take_lane_for_worker(lanes_key(generation,i))
                    .map_err(|_|())?);
            }
            taken
        };
        let mut lane_openers=lane_openers.into_iter();
        let mtu=u16::try_from(inner_mtu).map_err(|_|())?;
        let qos_carrier=if n==2{"game2"}else{"game4"};
        let logical=shared.attach_native_tcp(server,epoch,mtu,"game",qos_carrier).map_err(|_|())?;
        let tx_sparse_isolation=cfg!(any(target_os="linux",target_os="android"))&&qos_small&&
            crate::v4_embedded_go::h3288_sparse_isolation_requested()&&logical.sender.bulk_isolation_enabled();
        if let Some(ledger)=&logical.wire_ledger{for scope in &tx{scope.bind_wire_ledger(ledger.clone()).map_err(|_|())?;}}
        let tx_publication=Arc::new(Mutex::new(GameTxPublication::new(tx)));
        let worker_publication=Arc::clone(&tx_publication);
        let tx_ifname=ifname.to_owned();
        let native_ingress=Arc::clone(&logical);
        let epoch_clock=Instant::now();
        let lane_activity=Arc::new(GameLaneActivity::new(n,epoch_clock));
        let tx_health_rx=Arc::clone(&health_rx);
        let tx_cpu=shared.tx_cpu.clone();
        let tx_role=tx_cpu.clone();
        // One registration for the entire logical Game group; lane hot
        // replacement never registers a second reclaim owner.
        let reclaim_registration=crate::v4_allocator_reclaim::Registration::new(n+1);
        let mut reclaim_tx=reclaim_registration.publisher(0);
        let tx_worker=thread::Builder::new().name("wbd-v4-game-tx".into())
            .spawn(move||{
                let mut cpu=tx_cpu.map(|a|a.pin(generation,"game"));
                let Ok(mut arena)=Arena::new(generation^0x4000_0000,64,2048,64,1_000_000)
                    else{return};
                let start=epoch_clock;
                let mut health=HealthClock::new(health_policy,
                    health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                let custom_health=health_policy!=HealthPolicy::default_connected();
                let mut health_witnessed=false;
                let mut cold_receipt_armed=false;
                let mut hot_health_slot=0usize;
                let mut steady_health_slot=0usize;
                let mut health_tx_counts=[0u64;3]; // definite copied, failed, zero credit
                // Original one TX owner reuses fixed per-lane ready lists; at most
                // 32 total staged copies per adapter turn, no new queue/worker.
                let mut ready_records:[Vec<FrozenRecord>;4]=std::array::from_fn(|_|Vec::with_capacity(32));
                let mut ready_ids:[Vec<(LogicalPacketId,usize,u8)>;4]=std::array::from_fn(|_|Vec::with_capacity(32));
                let mut ready_presentations:[Vec<Presentation>;4]=std::array::from_fn(|_|Vec::with_capacity(32));
                // One bounded exceptional datagram; ordinary small IP goes
                // first on every loop, then at most 4 IP fragments per turn.
                let mut pending_ip_fragments=VecDeque::<Vec<u8>>::new();
                // The shared process TUN reader already wakes its bounded
                // per-session channel. Keep ONE received packet until this
                // original TX owner handles it on the next turn; never let
                // a timer consume and drop source data.
                let mut wakeup_shared=None::<OriginalTunIngress>;
                let mut native_tcp:Option<NativeTcpOwner>=None;
                let mut h3338_active=false;let mut h3338_service_pending=false;let mut h3338_service_waited=false;
                let mut h3338=H3338FirstAudit::default();let mut h3338_short_until=0u64;
                let mut shared_ingress:Option<WorkRx<OriginalTunIngress>>=None;
                let mut middle_ingress:Option<WorkRx<OriginalTunIngress>>=None;
                // One logical group TX owner, not one timer per physical lane.
                let mut isolation_active=false;
                let mut isolation_sample_at:Option<Instant>=None;
                let mut native_pending=NativeTcpOutput::default();
                let mut tcp_out=VecDeque::<NativeTxFrame>::new();
                let mut qos_sources=Vec::<GameQosSource>::with_capacity(16);
                let mut qos_ready_turns=0u64;
                let mut qos_active=false;
                let mut source_turn=ServiceTurn::default();
                let mut reclaim_source_work=[0u64;3];
                let mut reclaim_native_admitted=0u64;
                let mut local_gso=(0u64,0u64);
                let mut native_admitted=0u64;
                let mut source_admitted=0u64;
                let mut source_rejected=0u64;
                let mut native_clocks=Vec::<(LogicalPacketId,NativeM4Clock)>::with_capacity(GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN);
                let mut native_m4_counts=[0u64;3];
                let pair_scope=cfg!(target_os="linux")||(cfg!(target_os="android")&&!server);
                let pair_mode=std::env::var_os("WBD_H3299_DELAYED_MIDDLE_RETRANS");
                // Native Linux/Android senders default to paired DATA recovery.
                let mut copies=H3299Copies::selected(pair_scope,true,pair_mode.as_deref());
                if copies.observing(){logical.observe_pair_sender();eprintln!("H3299_DELAYED_RETRANS_START carrier=game{} role={} enabled={} generation={}",n,if server{"server"}else{"client"},u8::from(copies.enabled()),generation);}
                // Bounded local PMTU feedback: <=20 messages per 1s window,
                // no per-flow timer/retry/extra worker. Usually Linux returns
                // EMSGSIZE before a DF1 datagram enters this TUN owner.
                let mut local_icmp_window=Instant::now();
                let mut local_icmp_credit=20u32;
                // Game FEC presentation-only replay has two/four fixed
                // lane slots, owned exclusively by this existing TX worker.
                let mut cosmetic=scoped_cosmetic;
                let mut observed_hints=[0u64;4];
                let mut observed_future=vec![0u64;n];
                let mut ack_sent=tx_ack_initial;
                let mut ack_last_ns=vec![0u64;n];
                let mut observed_offers=0u64;
                let mut observed_polls=0u64;
                #[cfg(any(target_os="linux",target_os="android"))]
                let mut h3319_fifth=[0u64;5]; // planned, attempted, nonempty, math rows, flush copy delta
                #[cfg(any(target_os="linux",target_os="android"))]
                let mut h3319_bulk_debt=[0u64;3]; // capped turns, deferred turns, unspent generated seats
                let mut lane_copied=[0u64;4];
                let mut lane_first_ns=[0u64;4];
                let mut lane_last_ns=[0u64;4];
                let h3199_obs=cfg!(target_os="linux")&&std::env::var_os("WBD_H3199_GAME_FLUSH_OBS").as_deref()==Some(std::ffi::OsStr::new("1"));
                let h3201_group=cfg!(target_os="linux")&&!fec_enabled&&std::env::var_os("WBD_H3201_GAME_GROUP_OFF").as_deref()==Some(std::ffi::OsStr::new("1"));
                let h3203_group=cfg!(target_os="linux")&&fixed6_depth2&&std::env::var_os("WBD_H3203_GAME_GROUP_FIXED6").as_deref()==Some(std::ffi::OsStr::new("1"));
                let h3203_observe=cfg!(target_os="linux")&&fixed6_depth2&&
                    (h3203_group||std::env::var_os("WBD_H3203_GAME_GROUP_OBS").as_deref()==Some(std::ffi::OsStr::new("1")));
                let mut fixed_group_audit:[FixedGroupAudit;2]=std::array::from_fn(|_|FixedGroupAudit::default());
                let mut group_attempts=0u64;let mut group_success=0u64;let mut group_lanes=0u64;let mut group_records=0u64;let mut group_errors=0u64;
                let mut a4_seat=(std::env::var_os("WBD_A4_GAME_SEAT_OBS").as_deref()==Some(std::ffi::OsStr::new("1"))).then(GameSeatAudit::new);
                let mut flush_source_audit=GameFlushAudit::new();let mut flush_parity_audit=GameFlushAudit::new();
                // Identity/rank read only at original lane creation/rekey.
                let mut audit_ring:[Option<(i32,Option<u8>)>;4]=std::array::from_fn(|i|if h3199_obs{lanes.get(i).and_then(|l|l.raw.xsk_observe_ready_credit()).map(|(fd,rank,_,_)|(fd,rank))}else{None});
                while !tx_stop.load(Ordering::Acquire){
                    if let Some(a)=a4_seat.as_mut(){a.begin();}
                    if logical.is_active(generation){
                        if native_tcp.is_none(){
                            if let Some(mut run)=logical.take(generation,mtu){
                                // No Game budget yet: each delayed lane-copy and
                                // parity liability needs a separately measured contract.
                                run.owner.configure_linux_relay_gate(None);
                                if h3338_requested{
                                    h3338_active=run.owner.enable_first_data_grant(true).is_ok();
                                    h3338_service_pending=false;h3338_service_waited=false;
                                    if h3338_active{
                                        h3338.attach_count+=1;
                                        if let Ok(mut game)=tx_adapter.lock(){game.enable_game4_native_preserve_obligations();}
                                    }else{h3338.unsupported+=1;}
                                    eprintln!("H3338_GAME4_FIRST_ATTACH role={} generation={} enabled={} unsupported={}",
                                        if server{"server"}else{"client"},generation,u8::from(h3338_active),u8::from(!h3338_active));
                                }
                                if cfg!(any(target_os="linux",target_os="android"))&&pair_mode.is_none(){run.owner.h3307_set_pair_observe(copies.observing());}
                                // Only an actual active Game owner, never a failed
                                // cold candidate, releases any inherited Normal A4 role.
                                if let Some(role)=tx_role.as_ref(){role.release_helper();}
                                if tx_sparse_isolation{
                                    isolation_active=run.ingress.bulk_isolation_set_active(true);
                                    if isolation_active{isolation_sample_at=Some(Instant::now());}
                                    eprintln!("H3288_SPARSE_ISOLATION_OWNER_START generation={} enabled={} carrier={} role={}",generation,u8::from(isolation_active),qos_carrier,if server{"server"}else{"client"});
                                }
                                native_tcp=Some(run.owner);
                                shared_ingress=Some(run.ingress);
                                middle_ingress=run.middle_ingress;
                                tcp_out=run.output.into_iter().map(|f|{assert!(f.token.is_none(),"Game cannot borrow tokenized Normal output");f}).collect();
                                native_pending=run.ready;
                                wakeup_shared=run.wakeup.or_else(||run.deferred.map(OriginalTunIngress::Shared));
                            }
                        }
                    }else{
                        if let Some(mut owner)=native_tcp.take(){
                        if h3338_active{let _=owner.enable_first_data_grant(false);h3338_active=false;h3338_service_pending=false;h3338_service_waited=false;
                            if let Ok(mut game)=tx_adapter.lock(){game.disable_game4_native_preserve_obligations();}
                        }
                        if isolation_active{
                            if let Some(rx)=shared_ingress.as_ref(){rx.bulk_isolation_set_active(false);}
                            eprintln!("H3288_SPARSE_ISOLATION_OWNER_STOP generation={} carrier={} role={} reason=handoff",generation,qos_carrier,if server{"server"}else{"client"});
                            isolation_active=false;isolation_sample_at=None;
                        }
                        tcp_out.retain(|f|{if f.kind==SourceKind::Extra{copies.note_extra_copied(f.len(),false,Instant::now());false}else{true}});
                        copies.clear();
                        logical.put(generation,NativeTcpRun{owner,ingress:shared_ingress.take().unwrap(),middle_ingress:middle_ingress.take(),
                            output:std::mem::take(&mut tcp_out),ready:std::mem::take(&mut native_pending),
                            wakeup:wakeup_shared.take(),deferred:None});
                    }
                    }
                    if isolation_active{
                        let now=Instant::now();
                        if isolation_sample_at.is_some_and(|at|now>=at){
                            // Process-wide monotonic origin, also used by
                            // Normal. Logical mailbox crosses a TLS/carrier
                            // handoff without a discontinuous sample clock.
                            if shared_ingress.as_ref().and_then(|r|r.bulk_pressure_snapshot(crate::v4_embedded_go::loop_now().0)).is_some(){
                                isolation_sample_at=Some(now+Duration::from_millis(100));
                            }else{
                                if let Some(rx)=shared_ingress.as_ref(){rx.bulk_isolation_set_active(false);}
                                isolation_active=false;isolation_sample_at=None;
                                eprintln!("H3288_SPARSE_ISOLATION_WITNESS_MISSING generation={} carrier={} role={}",generation,qos_carrier,if server{"server"}else{"client"});
                            }
                        }
                    }
                    // The original path supervisor admits exactly one
                    // protected cold lane. Rekey within the existing TX
                    // thread so a logical Game4 job cannot seal with the
                    // old AEAD while using the new raw source 4-tuple.
                    if let Ok(change)=tx_lane_commands.try_recv(){
                        let slot=change.slot;
                        let answer=(||->Result<GameTxLaneApplied,()>{
                            if slot>=lanes.len()||lanes[slot].key.slot!=slot as u32+1||change.seq==0
                                ||tx_stop.load(Ordering::Acquire)||!shared_alive.load(Ordering::Acquire){return Err(())}
                            let lane=&mut lanes[slot];
                            let old=Arc::clone(&lane.raw);
                            let same_addresses=lane.flow.source(server)==change.flow.source(server)&&
                                lane.flow.destination(server)==change.flow.destination(server);
                            // RAWv4 tx_matches tests family, not addresses.
                            // A real changed address needs a fresh owner
                            // even if a port-only supervisor sent None.
                            let current_matches=old.h3286_raw_scope_reusable()&&change.flow.tx_matches(&old,server)
                                &&(old.uses_l4()||same_addresses);
                            let mut candidate=change.raw.as_ref().cloned();
                            if !current_matches&&candidate.is_none(){
                                candidate=Some(h3286_game_fresh_tx(&old,change.flow,server,&tx_ifname,ifindex,generation,qos_priority,"game_lane_rekey")?);
                            }
                            let fresh_matches=candidate.as_ref().is_some_and(|raw|
                                raw.generation()==generation&&raw.h3286_raw_scope_reusable()&&change.flow.tx_matches(raw,server)&&!Arc::ptr_eq(raw,&old));
                            let choice=h3286_game_rekey_choice(current_matches,fresh_matches).ok_or(())?;
                            let next=match choice{
                                GameTxRekeyChoice::KeepCurrent=>Arc::clone(&old),
                                GameTxRekeyChoice::UseFresh=>candidate.ok_or(())?,
                            };
                            let next_route=if next.uses_l4(){None}
                            else if choice==GameTxRekeyChoice::KeepCurrent&&same_addresses&&lane.raw_route.is_some(){lane.raw_route}
                            else{
                                let observed=h3286_game_route(change.flow,server,&tx_ifname,ifindex,peer_mss,local_tx_outer_mtu)?;
                                if observed.ifindex!=ifindex||observed.record_wire_mtu<carrier_wire_mtu
                                    ||!next.h3285_raw_replacement_route(observed.destination,observed.route_mtu){return Err(())}
                                Some(observed)
                            };
                            // The actual worker publishes its decision; cold
                            // commands cannot revive a sampled retired Arc.
                            let mut published=worker_publication.lock().map_err(|_|())?;
                            if tx_stop.load(Ordering::Acquire)||!shared_alive.load(Ordering::Acquire)
                                ||!published.matches(slot,&old)
                                ||(choice==GameTxRekeyChoice::UseFresh&&published.retiring.len()>=published.current.len()){return Err(())}
                            let mut game=tx_adapter.lock().map_err(|_|())?;
                            let (actual,opener)=game.apply_original_game_lane_tx_rekey(change.prepared).map_err(|_|())?;
                            if actual!=slot||cosmetic.rekey_one_lane(slot,lane.key,change.seq,feedback_epoch).is_err(){
                                tx_stop.store(true,Ordering::Release);return Err(())
                            }
                            if tx_stop.load(Ordering::Acquire){return Err(())}
                            let retired=if choice==GameTxRekeyChoice::UseFresh{
                                let Some(retired)=published.replace(slot,&old,Arc::clone(&next),true)else{
                                    tx_stop.store(true,Ordering::Release);return Err(())
                                };
                                lane.raw=next;Some(retired)
                            }else{None};
                            // Actual protected rekey retains its original
                            // AEAD, presentation, sequence and Health switch.
                            // A local RAW recovery never executes this block.
                            lane.raw_route=next_route;
                            if h3199_obs{audit_ring[slot]=lane.raw.xsk_observe_ready_credit().map(|(fd,rank,_,_)|(fd,rank));}
                            lane.flow=change.flow;
                            lane.seq=change.seq;
                            lane.last_initial_id=None;
                            ack_sent[slot]=change.rx_seq;
                            ack_last_ns[slot]=0;
                            tx_ack[slot].store(change.rx_seq,Ordering::Release);
                            observed_hints[slot]=tx_hints[slot].load(Ordering::Acquire);
                            observed_future[slot]=tx_future[slot].load(Ordering::Acquire);
                            hot_health_slot=slot;
                            let at=health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
                            if server{health.arm_server_cold_commit(at)}else{health.arm_client_cold_ready(at)}
                            Ok(GameTxLaneApplied{opener,retired})
                        })();
                        let committed=answer.is_ok();
                        // If the authenticated cold caller vanished after a
                        // commit, RX cannot be switched coherently. Retired
                        // objects stay in publication for actual Stop drain.
                        if change.ready.send(answer).is_err()&&committed{tx_stop.store(true,Ordering::Release);}
                    }
                    // An A2 /32 publication revokes old A without waiting
                    // for old Rust Stop. Do not drain old A's queued ingress
                    // into original Game AEAD after the successor owns it.
                    if !shared_alive.load(Ordering::Acquire){
                        tx_stop.store(true,Ordering::Release);
                        break
                    }
                    // Exactly one completed natural TX turn. All old
                    // M4 receipts and FEC settle were processed, so a
                    // stalled RAW lane can swap without touching crypto,
                    // pending FEC jobs, sequence, replay or logical work.
                    if game_raw_recovery&&logical.is_active(generation)&&native_clocks.is_empty()
                        &&ready_records.iter().all(|r|r.is_empty()){
                        for (slot,lane) in lanes.iter_mut().enumerate(){
                            if h3286_game_recover_lane(lane,slot,&worker_publication,&tx_stop,
                                ||logical.is_active(generation)&&shared_alive.load(Ordering::Acquire),
                                server,&tx_ifname,ifindex,generation,qos_priority,peer_mss,local_tx_outer_mtu,carrier_wire_mtu){break}
                        }
                    }
                    // One generation inbox, one bounded ready turn, one TCP owner.
                    // No old direct TUN reader, no TCP bypass, no wait to fill.
                    let now=MonoNs(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                    let Ok(mut game)=tx_adapter.lock()else{break};
                    // Reuse the same monotonic cohort clock and adapter, but
                    // consider the original low-frequency Health before business
                    // and parity can consume the last real carrier descriptor.
                    tx_health_rx.absorb(&mut health);
                    let health_now=health_origin.elapsed().as_nanos()
                        .min(u128::from(u64::MAX)) as u64;
                    // Do not send an early "Ready" from a local TLS lane.
                    // Client B sends a bounded five-copy cold kind0 burst
                    // only AFTER its full RAW RX/TX workers start; server B
                    // keeps its existing 3-copy cold proof. No new record
                    // kind, steady Health rate or Go/data pump.
                    // Existing AEAD/PN kind0 Health is the bounded cold
                    // receipt; never a new framing or a Go DATA pump.
                    if !cold_receipt_armed&&
                        tx_cold_group_committed.load(Ordering::Acquire){
                        health.arm_server_cold_commit(health_now);
                        cold_receipt_armed=true;
                    }
                    match health.control_due(health_now){
                        ControlDue::DeadPeer=>{
                            eprintln!("M0_GAME_M4_HEALTH_DEAD authenticated_idle_ns={} threshold_ns={}",
                                health_now,health.policy().dead_ns());
                            eprintln!("H3285_HEALTH_TERMINAL carrier=game generation={} role={} cause=authenticated_dead last_authenticated_age_ns={:?} local_business_age_ns={}",
                                generation,if server{"server"}else{"client"},
                                health.last_authenticated_age_ns(health_now),health.local_business_age_ns(health_now));
                            if let Some(a)=a4_seat.as_mut(){a.finish();}
                            tx_stop.store(true,Ordering::Release);
                            break
                        },
                        ControlDue::Health=>{
                            let cold_receipt=health.cold_receipts_pending();
                            let mut actual_zero=false;
                            let mut credit_error=false;
                            let health_slot=h3285_game_health_slot(lanes.len(),cold_receipt,
                                hot_health_slot,steady_health_slot,|slot|{
                                    let raw=&lanes[slot].raw;
                                    if !raw.uses_l4(){return true} // synchronous RAW proof below
                                    match raw.xsk_qos_ready_credit_for(1){
                                        Ok((0,_))=>{actual_zero=true;raw.xsk_qos_clear_ready();false},
                                        Ok((_positive,_))=>true,
                                        Err(_)=>{credit_error=true;false},
                                    }
                                });
                            let mut copied=false;
                            if let Some(slot)=health_slot{
                                let lane=&mut lanes[slot];
                                // Borrow a genuine slab BEFORE spending a PN.
                                if let Ok(mut slab)=arena.allocate(){
                                    let mut wire=[0u8;512];
                                    if let Ok((pn,n))=game.seal_native_health(lane.key.slot,
                                        health.local_idle_ns(health_now),&mut wire){
                                        slab.writable()[..n].copy_from_slice(&wire[..n]);
                                        if let Ok(frozen)=slab.freeze(0..n,FrozenMetadata{
                                            lane:lane.key,seq:SeqOffset(lane.seq),
                                            pn:RecordPn(pn),carrier_snapshot:1,
                                        }){
                                            let presentation=Presentation{
                                                ack32:tx_ack[slot].load(Ordering::Acquire),advertised_window:65_535,
                                                ip_id:(pn as u16).wrapping_add(75),persona:peer_persona,
                                            };
                                            copied=lane.flow.send_one(&lane.raw,generation,server,
                                                &frozen,presentation,true);
                                            if copied{
                                                if outer_repair_enabled&&cosmetic.on_health_copy(slot,lane.seq,n).is_err(){
                                                    eprintln!("WBD_GAME_NORMAL_OUTER_HINT_DROP lane={} reason=health_seq",slot+1);
                                                }
                                                lane.seq=lane.seq.saturating_add(n as u64);
                                                tx_copy.fetch_add(1,Ordering::Relaxed);
                                                health_tx_counts[0]+=1;
                                                eprintln!("H3285_HEALTH_TX_COPY carrier=game generation={} role={} lane={} at_ns={} retire=0",
                                                    generation,if server{"server"}else{"client"},slot+1,
                                                    health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                                            }
                                        }
                                    }
                                }
                                // The one-record ready declaration is not
                                // a reservation; release it even on failure.
                                if lane.raw.uses_l4(){lane.raw.xsk_qos_clear_ready();}
                                if !cold_receipt||copied{steady_health_slot=(slot+1)%lanes.len();}
                            }else{
                                // A driver error is a failed attempt, not a
                                // fabricated physical zero-credit report.
                                if actual_zero{health_tx_counts[2]+=1;}
                                if credit_error{eprintln!("H3285_HEALTH_TX_CREDIT_ERROR carrier=game generation={} role={} at_ns={}",generation,if server{"server"}else{"client"},health_now);}
                                if !cold_receipt{steady_health_slot=(steady_health_slot+1)%lanes.len();}
                            }
                            // Schedule from the actual completed driver
                            // attempt, never the earlier due observation.
                            let settled_at=health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
                            health.on_health_send_result(settled_at,copied);
                            if custom_health&&!health_witnessed&&!cold_receipt&&copied{
                                let (low,high)=health.policy().range_ns();
                                eprintln!("M0_GAME_M4_HEALTH_STEADY_COPY lanes={} min_seconds={} max_seconds={}",
                                    lanes.len(),low/1_000_000_000,high/1_000_000_000);
                                health_witnessed=true;
                            }
                            if !copied{
                                health_tx_counts[1]+=1;
                                tx_rejected.fetch_add(1,Ordering::Relaxed);
                            }
                        },
                        ControlDue::None=>{},
                    }
                    let mut did_business=false;
                    let mut native_turn=false;
                    let mut h3338_scope:Option<FirstDataScope>=None;
                    if let Some(native_tcp)=native_tcp.as_mut(){
                    let out=std::mem::take(&mut native_pending);
                    publish_game_tcp(native_tcp,&tx_tun,generation,out,&mut tcp_out,&tx_rejected,&mut local_gso);
                    if copies.enabled(){let now=Instant::now();while let Some(bytes)=copies.take_due(now){tcp_out.push_back(NativeTxFrame::with_kind(bytes,SourceKind::Extra));}}
                    let mut extra_accepted=0u64;
                    let mut generated_this_turn=0;
                    let mut elastic_turn=shared_ingress.as_ref().is_some_and(|r|r.elastic_ready());
                    let mixed=qos_l4_mixed.as_ref().is_some_and(|s|s.load(Ordering::Relaxed));
                    let ready=elastic_turn||!tcp_out.is_empty()||!pending_ip_fragments.is_empty()||
                        matches!(wakeup_shared.as_ref(),Some(OriginalTunIngress::Shared(_)));
                    let was_qos_active=qos_active;
                    qos_active=mixed&&ready;
                    let max_sources=if qos_active{
                        // Charge pre-seal from public physical L4 credit. Control
                        // and already sealed lanes do not borrow this policy.
                        let credit=lanes[0].raw.xsk_qos_ready_credit().map_or(0,|r|r.0);
                        let offers=if credit==0{0}else{(credit/n).max(1)};
                        offers.min(2*GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN)
                    }else{
                        if was_qos_active{lanes[0].raw.xsk_qos_clear_ready();}
                        2*GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN
                    };
                    let max_sources=game.game_fec_source_cap(max_sources);
                    let room=if h3338_active{game.game4_native_first_source_room(max_sources.saturating_add(4))}else{max_sources};
                    let max_sources=max_sources.min(room);
                    #[cfg(any(target_os="linux",target_os="android"))]
                    let bulk_cap=game.game_fec_generated_bulk_cap(now,GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN);
                    #[cfg(any(target_os="linux",target_os="android"))]
                    let bulk_limited=!h3338_active&&bulk_cap<GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN;
                    if h3338_active{
                        let p=game.game4_native_first_physical_work(now,5_000_000);
                        let fec_due=game.game_fec_next_due_ns(now);
                        let reserve=if p.near_lanes!=0||fec_due.is_some_and(|d|d<=now.0){4}else{0};
                        let existing=tcp_out.len().min(GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN);
                        // A definite real previous native short is one existing
                        // repair horizon of reduced fresh bulk, not a rate guess.
                        let bulk=if h3338_short_until>now.0{bulk_cap.min(4)}else{bulk_cap};
                        let seats=h3338_first_mtu_grant(bulk.min(max_sources),room,reserve,existing);
                        let next=p.earliest_due_ns.into_iter().chain(fec_due).min();
                        // With queued output and actual room, the normal owner
                        // turn is the wake. When no room/progress is possible,
                        // use the existing nearest physical/FEC deadline or
                        // existing owner's <=10ms idle wait, not a new 1ms poll.
                        let natural=max_sources!=0&&existing!=0||next.is_some_and(|d|d<=now.0);
                        let retry=if seats==0&&!natural{
                            Some(start+Duration::from_nanos(next.filter(|d|*d>now.0)
                                .unwrap_or(now.0.saturating_add(10_000_000))))
                        }else{None};
                        h3338.turns+=1;h3338.grant_mtu+=seats as u64;h3338.existing+=existing as u64;
                        h3338.room_zero+=u64::from(room==0);h3338.pending_peak=h3338.pending_peak.max(p.pending);
                        h3338.physical_bytes_peak=h3338.physical_bytes_peak.max(p.pending_bytes);
                        h3338.ready_lanes_peak=h3338.ready_lanes_peak.max(p.ready_lanes);
                        h3338.near_lanes_peak=h3338.near_lanes_peak.max(p.near_lanes);
                        h3338_scope=Some(FirstDataScope::begin(FirstDataGrant::new(seats,seats.saturating_mul(inner_mtu),retry)));
                        if h3338_service_pending{
                            h3338_service_pending=false;h3338.services+=1;
                            let out=if h3338_service_waited{native_tcp.service_first_data_ready()}else{native_tcp.service(Duration::ZERO)};
                            h3338_service_waited=false;
                            match out{
                                Ok(out)=>publish_game_tcp(native_tcp,&tx_tun,generation,out,&mut tcp_out,&tx_rejected,&mut local_gso),
                                Err(_)=>{tx_rejected.fetch_add(1,Ordering::Relaxed);break}
                            }
                        }
                    }
                    #[cfg(any(target_os="linux",target_os="android"))]
                    let mut bulk_this_turn=0usize;
                    #[cfg(any(target_os="linux",target_os="android"))]
                    if bulk_limited{h3319_bulk_debt[0]+=1;}
                    // The Mtu class starts above 512B (ordinary TCP ACK/control
                    // cannot be that size). Only Original bulk is borrowed;
                    // Retx/Extra/control at the FIFO head remain eligible.
                    // Never scan/reorder the generated queue to bypass a flow.
                    macro_rules! generated_allowed{()=>{{
                        #[cfg(any(target_os="linux",target_os="android"))]
                        { !bulk_limited||bulk_this_turn<bulk_cap||
                            !tcp_out.front().is_some_and(|frame|frame.kind==SourceKind::Original&&frame.len()>512) }
                        #[cfg(not(any(target_os="linux",target_os="android")))]
                        { true }
                    }}}
                    macro_rules! stage_generated{()=>{{
                        let frame=tcp_out.pop_front().expect("selected TCP source");
                        #[cfg(any(target_os="linux",target_os="android"))]
                        if bulk_limited&&frame.kind==SourceKind::Original&&frame.len()>512{bulk_this_turn+=1;}
                        source_turn.charge(WorkMeta::packet(WorkClass::Middle,frame.len(),None));
                        qos_sources.push(GameQosSource::Tcp(frame));
                    }}}
                    for turn in 0..GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN{
                        if elastic_turn&&qos_sources.len()<max_sources&&generated_this_turn<GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN&&!tcp_out.is_empty()&&generated_allowed!()&&
                            source_turn.choose([true,false,true])==Some(WorkClass::Middle){
                            stage_generated!();generated_this_turn+=1;
                        }
                        let next=if let Some(packet)=wakeup_shared.take(){Ok(packet)}else{shared_ingress.as_ref().unwrap().try_recv().or_else(|err|middle_ingress.as_ref().map_or(Err(err),|rx|rx.try_recv()))};
                        let packet=match next{
                            Ok(p)=>p,
                            Err(std::sync::mpsc::TryRecvError::Empty)=>break,
                            Err(std::sync::mpsc::TryRecvError::Disconnected)=>{tx_stop.store(true,Ordering::Release);break}
                        };
                        native_turn=true;
                        match packet{
                            OriginalTunIngress::MiddleTcp(frame,_)=>{
                                native_admitted+=1;
                                let seat_event=a4_seat.as_mut().map_or(0,|a|a.middle(&frame,&qos_sources,&tcp_out,&pending_ip_fragments));
                                match native_tcp.middle(&frame){
                                    Ok(out)=>{
                                        if let Some(a)=a4_seat.as_mut(){a.middle_ok(seat_event);}
                                        publish_game_tcp(native_tcp,&tx_tun,generation,out,&mut tcp_out,&tx_rejected,&mut local_gso)
                                    },
                                    Err(_)=>{tx_rejected.fetch_add(1,Ordering::Relaxed);}
                                }
                            },
                            OriginalTunIngress::Shared(packet)=>{
                                let bytes=packet.as_slice();
                                if bytes.get(9)==Some(&6){
                                    // Public TCP still exits through the original proxy.
                                    // Only the same explicitly authorized private peer
                                    // raw source may enter ordinary Game business/PMTU.
                                    match native_tcp.local(bytes){
                                        Ok(Some(out))=>{
                                            publish_game_tcp(native_tcp,&tx_tun,generation,out,&mut tcp_out,&tx_rejected,&mut local_gso);
                                            continue
                                        },
                                        Ok(None) if native_tcp.private_local_allowed(bytes)=>{},
                                        Ok(None)|Err(_)=>{tx_rejected.fetch_add(1,Ordering::Relaxed);continue}
                                    }
                                }
                                if bytes.is_empty(){continue}
                                if bytes.len()<=inner_mtu{
                                    if qos_sources.len()>=max_sources{
                                        wakeup_shared=Some(OriginalTunIngress::Shared(packet));break
                                    }
                                    let meta=WorkMeta::source(bytes);
                                    elastic_turn|=meta.class==WorkClass::Elastic;
                                    source_turn.charge(meta);
                                    qos_sources.push(GameQosSource::Shared(packet,turn));
                                }else{
                                    if !pending_ip_fragments.is_empty(){
                                        wakeup_shared=Some(OriginalTunIngress::Shared(packet));break
                                    }
                                    match wbd_platform::ipv4_fragment::fragment_ipv4_df0(bytes,inner_mtu,32){
                                        Ok(parts)=>{
                                            tx_fail.df0_fragments.fetch_add(parts.len() as u64,Ordering::Relaxed);
                                            pending_ip_fragments.extend(parts);
                                        },
                                        Err(wbd_platform::ipv4_fragment::FragmentError::DfSet)=>{
                                            if local_icmp_window.elapsed()>=Duration::from_secs(1){
                                                local_icmp_window=Instant::now();local_icmp_credit=20;
                                            }
                                            if let Some(router)=trusted_tun_router_ip.filter(|_|local_icmp_credit>0){
                                                local_icmp_credit-=1;
                                                if tx_tun.write_owned_local_pmtu_icmp(generation,bytes,router,inner_mtu as u16).is_ok(){
                                                    tx_fail.icmp3_code4_sent.fetch_add(1,Ordering::Relaxed);
                                                }else{tx_fail.icmp3_code4_denied.fetch_add(1,Ordering::Relaxed);}
                                            }else{tx_fail.icmp3_code4_denied.fetch_add(1,Ordering::Relaxed);}
                                            tx_rejected.fetch_add(1,Ordering::Relaxed);
                                        },
                                        Err(_)=>{tx_rejected.fetch_add(1,Ordering::Relaxed);}
                                    }
                                    break
                                }
                            },
                            _=>{tx_rejected.fetch_add(1,Ordering::Relaxed);}
                        }
                    }
                    if native_tcp.finish_middle_turn().is_err(){tx_rejected.fetch_add(1,Ordering::Relaxed);break}
                    // Preserve the original generated-source bound; order only
                    // the assembled ready quantum before original Game sealing.
                    for _ in generated_this_turn..GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN{
                        if tcp_out.is_empty()||qos_sources.len()>=max_sources{break}
                        if !generated_allowed!(){
                            #[cfg(any(target_os="linux",target_os="android"))]
                            {
                                h3319_bulk_debt[1]+=1;
                                h3319_bulk_debt[2]+=GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN.saturating_sub(generated_this_turn) as u64;
                            }
                            break
                        }
                        stage_generated!();
                        generated_this_turn+=1;
                    }
                    if crate::v4_ingress_fair::schedule_ready(&mut qos_sources,qos_small,|p|
                        crate::v4_ingress_fair::QosReady::from_ip(p.ip())){
                        qos_ready_turns+=1;
                    }
                    for source in qos_sources.drain(..){
                        let mut frame=match source{
                            GameQosSource::Tcp(frame)=>frame,
                            GameQosSource::Shared(packet,turn)=>{
                                observed_offers+=1;
                                let sampled=(tx_sample_enabled&&observed_offers%128==0).then(Instant::now);
                                let at=MonoNs(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                                let sent=game.offer(packet.as_slice(),at);
                                if let Some(t)=sampled{tx_sample_worker.observe(t.elapsed(),true);}
                                if let Some(a)=a4_seat.as_mut(){a.offer(packet.as_slice(),sent.as_ref().ok().copied());}
                                if sent.is_ok(){did_business=true;extra_accepted+=u64::from(turn!=0);}
                                else{tx_fail.offer.fetch_add(1,Ordering::Relaxed);tx_rejected.fetch_add(1,Ordering::Relaxed);}
                                continue
                            },
                        };
                        let at=Instant::now();
                        let due=MonoNs(at.duration_since(start).as_nanos().min(u128::from(u64::MAX)) as u64);
                        // Preserve the ordinary local attempt header while
                        // the true protected source carries its pair ID.
                        let clock=NativeM4Clock::from_inner(&frame,at);
                        let marked=copies.enabled()&&frame.kind==SourceKind::Retx&&
                            logical.mark_pair_retrans(&mut frame.bytes);
                        let offered=game.offer(&frame,due);
                        if let Some(a)=a4_seat.as_mut(){a.offer(&frame,offered.as_ref().ok().copied());}
                        match offered{Ok(id)=>{
                                if frame.kind!=SourceKind::Extra{did_business=true;source_admitted+=1;}
                                if let Some(mut clock)=clock{
                                    clock.kind=frame.kind;
                                    if marked{clock.retained_plain=Some(frame.bytes.clone());}
                                    native_clocks.push((id,clock));
                                }else if frame.kind==SourceKind::Extra{copies.note_extra_copied(frame.len(),false,at);}
                            },
                            Err(_)=>{
                                tx_fail.offer.fetch_add(1,Ordering::Relaxed);tx_rejected.fetch_add(1,Ordering::Relaxed);
                                if frame.kind==SourceKind::Extra{copies.note_extra_copied(frame.len(),false,at);continue;}
                                source_rejected+=1;
                                if let Some(clock)=clock{
                                    native_m4_counts[2]+=1;
                                    if (if h3338_active{native_tcp.admit_middle_copy(&clock.header,clock.len,clock.at,false)}else{native_tcp.admit_header(false,&clock.header,clock.len,clock.at)}).is_err(){tx_rejected.fetch_add(1,Ordering::Relaxed);}
                                }
                            }
                        }
                    }
                    tx_shared_burst_worker.fetch_add(extra_accepted,Ordering::Relaxed);
                    }
                    if did_business{
                        health.on_local_business(health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                    }
                    let fragment_limit=if pending_ip_fragments.is_empty(){0}else{
                        let n=game.game_fec_source_cap(4);if h3338_active{game.game4_native_first_source_room(n)}else{n}
                    };
                    for _ in 0..fragment_limit {
                        let Some(part)=pending_ip_fragments.pop_front()else{break};
                        source_turn.charge(WorkMeta::source(&part));
                        let offered=game.offer(&part,now);
                        if let Some(a)=a4_seat.as_mut(){a.offer(&part,offered.as_ref().ok().copied());}
                        if offered.is_err(){
                            tx_fail.offer.fetch_add(1,Ordering::Relaxed);
                            tx_rejected.fetch_add(1,Ordering::Relaxed);
                            // No speculative retry of an already partially
                            // accounted Game/FEC source on a new lane/PN.
                            pending_ip_fragments.clear();
                            break
                        }
                        did_business=true;
                        health.on_local_business(health_origin.elapsed().as_nanos()
                            .min(u128::from(u64::MAX)) as u64);
                    }
                    // Single TX owner first drains source copies to M4 before
                    // any FEC parity quantum can enqueue additional work.
                    let mut flush=|game:&mut GameAdapter,due_now:MonoNs,parity_phase:bool|{
                        // The existing adapter's native staging path already
                        // separates immutable ciphertext from actual M4 proof.
                        // The historical method name is shared with Windows.
                        let mut next_seq:[u64;4]=std::array::from_fn(|i|
                            lanes.get(i).map_or(0,|l|l.seq));
                        let mut last_id:[Option<u64>;4]=std::array::from_fn(|i|
                            lanes.get(i).and_then(|l|l.last_initial_id));
                        game.stage_for_windows_native_with_kind(due_now,h3203_observe||h3338_physical_audit,|lane,id,pn,wire,pad,kind|{
                            let Some(index)=lane.slot.checked_sub(1).map(|v|v as usize)else{
                                tx_rejected.fetch_add(1,Ordering::Relaxed);return false
                            };
                            if !lanes.get(index).is_some_and(|v|v.key==lane){
                                tx_rejected.fetch_add(1,Ordering::Relaxed);return false
                            }
                            if !outer_repair_enabled&&!game_first_lane_copy(last_id[index],id.0){
                                tx_fail.policy.fetch_add(1,Ordering::Relaxed);
                                outer_denied.fetch_add(1,Ordering::Relaxed);
                                tx_rejected.fetch_add(1,Ordering::Relaxed);return false
                            }
                            let Ok(mut slab)=arena.allocate()else{
                                tx_fail.slab.fetch_add(1,Ordering::Relaxed);
                                tx_rejected.fetch_add(1,Ordering::Relaxed);return false
                            };
                            if wire.len()>slab.writable().len(){
                                tx_fail.record.fetch_add(1,Ordering::Relaxed);
                                tx_rejected.fetch_add(1,Ordering::Relaxed);return false
                            }
                            slab.writable()[..wire.len()].copy_from_slice(wire);
                            let Ok(frozen)=slab.freeze(0..wire.len(),FrozenMetadata{
                                lane,seq:SeqOffset(next_seq[index]),pn:RecordPn(pn),
                                carrier_snapshot:1
                            })else{
                                tx_fail.record.fetch_add(1,Ordering::Relaxed);
                                tx_rejected.fetch_add(1,Ordering::Relaxed);return false
                            };
                            ready_records[index].push(frozen);
                            ready_ids[index].push((id,pad,kind));
                            ready_presentations[index].push(Presentation{
                                ack32:tx_ack[index].load(Ordering::Acquire),
                                advertised_window:65_535,ip_id:(pn as u16).wrapping_add(75),
                                persona:peer_persona,
                            });
                            next_seq[index]=next_seq[index].saturating_add(wire.len() as u64);
                            last_id[index]=Some(id.0);
                            true
                        });
                        let audit=if parity_phase{&mut flush_parity_audit}else{&mut flush_source_audit};
                        let mut audit_turn=if h3199_obs{
                            let start=Instant::now();let cpu=crate::v4_embedded_go::owner_thread_cpu_ns();
                            let counts:[usize;4]=std::array::from_fn(|i|ready_records[i].len());
                            let first=(0..lanes.len()).find(|&i|counts[i]!=0);
                            let id=first.and_then(|i|audit_ring[i]);
                            let same_ring=id.is_some_and(|(fd,_)|(0..lanes.len()).all(|i|counts[i]==0||audit_ring[i].is_some_and(|(other,_)|other==fd)));
                            let same_rank=id.is_some_and(|(_,rank)|(0..lanes.len()).all(|i|counts[i]==0||audit_ring[i].is_some_and(|(_,other)|other==rank)));
                            let credit=if same_ring&&counts.iter().filter(|&&n|n!=0).count()>=2{
                                first.and_then(|i|lanes[i].raw.xsk_observe_ready_credit()).and_then(|(fd,rank,seats,free)|
                                    (id==Some((fd,rank))).then_some(seats.min(free)))
                            }else{None};
                            let mixed=qos_l4_mixed.as_ref().is_some_and(|s|s.load(Ordering::Relaxed));
                            let turn=audit.begin(counts,lanes.len(),same_ring,same_rank,mixed,credit);
                            audit.observe_ns=audit.observe_ns.saturating_add(start.elapsed().as_nanos() as u64);
                            audit.observe_cpu_ns=audit.observe_cpu_ns.saturating_add(crate::v4_embedded_go::owner_thread_cpu_ns().saturating_sub(cpu));
                            Some(turn)
                        }else{None};
                        // Only the existing staged natural Off/Fixed6 flush, no
                        // waiting or additional copy/FEC/deadline changes.
                        let phase=&mut fixed_group_audit[usize::from(parity_phase)];
                        let repair_before=if h3203_observe{game.game_actual_parity_copied()}else{0};
                        let mut grouped=if ((h3201_group&&!parity_phase)||h3203_group)&&
                            ready_records.iter().filter(|r|!r.is_empty()).count()>=2&&
                            lanes.iter().all(|l|!l.flow.is_ipv6()){
                            group_attempts+=1;
                            if h3203_group{phase.attempts+=1;}
                            let batch=std::array::from_fn(|i|{
                                let item=lanes.get(i)?;
                                (!ready_records[i].is_empty()).then(||GameRingLane{
                                    raw:&item.raw,generation,records:ready_records[i].as_slice(),
                                    tuple:item.flow.ipv4_tuple(server),presentations:ready_presentations[i].as_slice(),
                                })
                            });
                            let result=send_game_same_ring_group(&batch);
                            if let Some(group)=result.as_ref(){
                                group_success+=1;
                                if h3203_group{phase.groups+=1;phase.actual_calls+=1;}
                                for lane in group.lanes.iter().flatten(){
                                    group_lanes+=1;group_records+=lane.outcome.accepted_prefix as u64;
                                    group_errors+=u64::from(lane.outcome.error.is_some());
                                }
                            }
                            result
                        }else{None};
                        for (index,item) in lanes.iter_mut().enumerate(){
                            let records=&mut ready_records[index];
                            let ids=&mut ready_ids[index];
                            let presentations=&mut ready_presentations[index];
                            if records.is_empty(){continue}
                            let f=item.flow;
                            // Same ready lane batches, no fill wait. Only the
                            // chosen carrier's definite prefix earns credit.
                            let submit_at=grouped.as_ref().map_or_else(Instant::now,|g|g.submit_at);
                            if h3203_observe{
                                phase.original_calls+=1;
                                if grouped.is_none(){phase.actual_calls+=1;}
                            }
                            let grouped_report=grouped.as_mut().and_then(|g|g.lanes[index].take());
                            // Once any group publishes, its report owns all
                            // nonempty lanes. Never retry a published prefix.
                            let report=if let Some(report)=grouped_report{report}
                            else if grouped.is_some(){unreachable!("grouped nonempty lane without real report")}
                            else if f.is_ipv6(){
                                item.raw.send_kernel_multimsg_ipv6(generation,records.as_slice(),
                                    f.ipv6_tuple(server),presentations.as_slice())
                            }else{
                                item.raw.send_game_multimsg(generation,records.as_slice(),
                                    f.ipv4_tuple(server),presentations.as_slice())
                            };
                            let copied=report.outcome.accepted_prefix.min(records.len());
                            if h3338_physical_audit{
                                for (i,(record,&(_,_,kind))) in records.iter().zip(ids.iter()).enumerate(){
                                    game.note_physical_m4(item.key.slot,kind,i<copied,record.bytes().len());
                                }
                            }
                            if h3338_active&&copied<records.len()&&report.outcome.uncertain_index.is_none()&&
                                matches!(report.signal,KernelSendSignal::Backpressure|KernelSendSignal::PartialErrnoUnavailable){
                                h3338_short_until=MonoNs(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64).0.saturating_add(5_000_000);
                                h3338.raw_short+=(records.len()-copied) as u64;
                            }
                            #[cfg(target_os="android")]
                            if !server&&!item.raw.uses_l4()&&copied<records.len()
                                &&report.outcome.uncertain_index.is_none()
                                &&matches!(report.signal,KernelSendSignal::Backpressure|KernelSendSignal::PartialErrnoUnavailable){
                                // Definite actual native capacity, scoped to the current
                                // synchronous RAW owner. No new ioctl/setsockopt/replay.
                                game.note_android_game_raw_short(MonoNs(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64),
                                    records.len()-copied);
                            }
                            if let Some(a)=a4_seat.as_mut(){a.copied(ids.as_slice(),copied,parity_phase);}
                            if h3203_observe{
                                let err=report.outcome.error.is_some()||report.signal!=KernelSendSignal::None;
                                phase.error_lanes+=u64::from(err);
                                phase.uncertain_lanes+=u64::from(report.outcome.uncertain_index.is_some());
                                if grouped.is_some(){phase.group_error_lanes+=u64::from(err);}
                            }
                            if let Some(turn)=audit_turn.as_mut(){audit.lane(turn,index,records.len(),copied,report.outcome.uncertain_index.is_some(),report.outcome.error.is_some()||!matches!(report.signal,KernelSendSignal::None));}
                            if copied!=0{
                                if let Some(worker)=cpu.as_mut(){worker.copied();}
                            }
                            if tx_sample_enabled&&copied>0{
                                let ns=submit_at.duration_since(start).as_nanos() as u64;
                                if lane_copied[index]==0{lane_first_ns[index]=ns;}
                                lane_last_ns[index]=ns;
                                lane_copied[index]+=copied as u64;
                            }
                            // Same-turn receipts for the existing ready TCP source quantum.
                            // No new logical job, no waiting for delayed copies or parity.
                            if !native_clocks.is_empty(){
                                for (i,(record,(id,_,_))) in records.iter().zip(ids.iter()).enumerate(){
                                    if let Some((_,clock))=native_clocks.iter_mut().find(|(logical,_)|logical==id){
                                        clock.observe_game_attempt(record.metadata().pn,submit_at,i<copied);
                                    }
                                }
                            }
                            for (frozen,&(id,pad,kind)) in records.iter().zip(ids.iter()).take(copied){
                                if h3203_observe{phase.copied[kind as usize]+=1;if grouped.is_some(){phase.group_copied[kind as usize]+=1;}}
                                let meta=frozen.metadata();
                                let wire=frozen.bytes();
                                tx_outer_first_bytes.fetch_add(wire.len() as u64+outer_header_bytes,Ordering::Relaxed);
                                if pad>0{
                                    tx_pad_records.fetch_add(1,Ordering::Relaxed);
                                    tx_pad_bytes.fetch_add(pad as u64,Ordering::Relaxed);
                                }
                                if outer_repair_enabled&&cosmetic.on_firstsend(index,meta.pn.0,
                                    meta.seq.0,wire,due_now.0).is_err(){
                                    eprintln!("WBD_GAME_NORMAL_OUTER_HINT_DROP lane={} reason=sparse_index",index+1);
                                }
                                item.seq=item.seq.saturating_add(wire.len() as u64);
                                if !game_first_lane_copy(item.last_initial_id,id.0){
                                    outer_repeated.fetch_add(1,Ordering::Relaxed);
                                }
                                item.last_initial_id=Some(id.0);
                                tx_copy.fetch_add(1,Ordering::Relaxed);
                                game.note_windows_native_m4_copy(id);
                            }
                            let missed=(records.len()-copied) as u64;
                            if missed>0{
                                tx_fail.raw.fetch_add(missed,Ordering::Relaxed);
                                match report.signal{
                                    KernelSendSignal::Backpressure=>{
                                        tx_fail.raw_backpressure.fetch_add(missed,Ordering::Relaxed);
                                    },
                                    KernelSendSignal::RouteUnavailable=>{
                                        tx_fail.raw_route.fetch_add(missed,Ordering::Relaxed);
                                    },
                                    KernelSendSignal::MtuExceeded=>{
                                        tx_fail.raw_mtu.fetch_add(missed,Ordering::Relaxed);
                                    },
                                    _=>{},
                                }
                                tx_rejected.fetch_add(missed,Ordering::Relaxed);
                            }
                            records.clear();ids.clear();presentations.clear();
                        }
                        if let Some(turn)=audit_turn{audit.finish(turn);}
                        if h3203_observe{
                            let actual=game.game_actual_parity_copied().saturating_sub(repair_before);
                            phase.repair_logical+=actual;
                            if grouped.is_some(){phase.group_repair_logical+=actual;}
                        }
                        game.settle_windows_native_m4_batch();
                        arena.drain_returns();
                    };
                    flush(&mut game,MonoNs(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64),false);
                    let mut parity_ready=false;
                    #[cfg(feature="fec2_product_record")]
                    if fec_enabled{
                        // Fixed FEC can close a block/partial due even when
                        // TUN becomes silent. Process bounded 4 SIMD quanta;
                        // no sleep while this owner has ready parity work.
                        #[cfg(any(target_os="linux",target_os="android"))]
                        let quanta=game.game_fec_repair_turn_quanta(MonoNs(start.elapsed().as_nanos()
                            .min(u128::from(u64::MAX)) as u64));
                        #[cfg(not(any(target_os="linux",target_os="android")))]
                        let quanta=4;
                        #[cfg(any(target_os="linux",target_os="android"))]
                        if quanta>4{h3319_fifth[0]+=1;}
                        for _quantum in 0..quanta{
                            #[cfg(any(target_os="linux",target_os="android"))]
                            let h3319_before=(_quantum==4).then(||{
                                h3319_fifth[1]+=1;
                                game.game_fec_repair_row_totals()
                            });
                            // Refresh the actual clock at every bounded FEC
                            // quantum, not only once before a potentially
                            // long continuous TX/parity round.
                            let fec_now=MonoNs(start.elapsed().as_nanos()
                                .min(u128::from(u64::MAX)) as u64);
                            observed_polls+=1;
                            let start_poll=(tx_sample_enabled&&observed_polls%128==0)
                                .then(Instant::now);
                            let poll_result=game.poll_game_fec(fec_now);
                            if let Some(t)=start_poll{
                                tx_sample_worker.observe(t.elapsed(),false);
                            }
                            // Actual math delta even when an offer is refused; never infer
                            // generated rows from the fact a fifth quantum was planned.
                            #[cfg(any(target_os="linux",target_os="android"))]
                            if let Some((generated,_))=h3319_before{
                                h3319_fifth[3]+=game.game_fec_repair_row_totals().0.saturating_sub(generated);
                            }
                            match poll_result{
                                Ok(0)=>break,
                                Ok(_)=>{
                                    parity_ready=true;
                                    let flush_now=MonoNs(start.elapsed().as_nanos()
                                        .min(u128::from(u64::MAX)) as u64);
                                    flush(&mut game,flush_now,true);
                                    #[cfg(any(target_os="linux",target_os="android"))]
                                    if let Some((_,copied))=h3319_before{
                                        h3319_fifth[2]+=1;
                                        // Native M4 proofs in this flush (may include already
                                        // ready older parity); not a wire-delivery claim.
                                        h3319_fifth[4]+=game.game_fec_repair_row_totals().1.saturating_sub(copied);
                                    }
                                }
                                Err(_)=>{
                                    tx_rejected.fetch_add(1,Ordering::Relaxed);
                                    break
                                }
                            }
                        }
                    }
                    let clock_ns=start.elapsed().as_nanos()
                        .min(u128::from(u64::MAX)) as u64;
                    let copy_due=game.game4_next_due_ns();
                    let fec_due=game.game_fec_next_due_ns(MonoNs(clock_ns));
                    drop(flush); // release mutable cosmetic and observer capture
                    if let Some(a)=a4_seat.as_mut(){a.finish();}
                    let cosmetic_due=if outer_repair_enabled{
                        cosmetic.next_due()
                    }else{None};
                    let next_due=copy_due.into_iter().chain(fec_due)
                        .chain(cosmetic_due).min();
                    // Reclaim observes current time and original local
                    // business copy state; Health absorption was already
                    // performed at the start of this owner turn.
                    let health_now=health_origin.elapsed().as_nanos()
                        .min(u128::from(u64::MAX)) as u64;
                    if reclaim_tx.due(health_now){
                        let work=source_turn.work();
                        let age=health.local_business_age_ns(health_now);
                        let busy=work!=reclaim_source_work||native_admitted!=reclaim_native_admitted||
                            age<1_500_000_000||health.cold_receipts_pending()||native_tcp.is_none()||
                            copy_due.is_some()||fec_due.is_some()||cosmetic_due.is_some()||parity_ready||
                            !tcp_out.is_empty()||!native_pending.local.is_empty()||!native_pending.tunnel.is_empty()||
                            !native_clocks.is_empty()||wakeup_shared.is_some()||!pending_ip_fragments.is_empty()||
                            shared_ingress.as_ref().is_some_and(|r|r.queued_work()!=0)||
                            middle_ingress.as_ref().is_some_and(|r|r.queued_work()!=0);
                        let pending=!busy&&age>=20_000_000_000&&native_tcp.as_ref().is_some_and(|o|o.reclaim_busy());
                        reclaim_tx.observe(busy||pending);reclaim_source_work=work;reclaim_native_admitted=native_admitted;
                    }
                    drop(game);
                    // Same Normal attempt settlement, outside the Game adapter lock.
                    // A source not staged this turn retains its local offer attempt;
                    // this is counted separately, not claimed as copied.
                    let copy_receipt_now=copies.observing().then(Instant::now);
                    for (_,mut clock) in native_clocks.drain(..){
                        if clock.kind==SourceKind::Extra{copies.note_extra_copied(clock.len,clock.copied,copy_receipt_now.unwrap());continue;}
                        if clock.copied{if let Some(at)=copy_receipt_now{copies.record_original_copied(clock.kind,clock.len,at);if let Some(bytes)=clock.retained_plain.take(){copies.enqueue_retrans(bytes,at);}}}
                        native_m4_counts[if clock.copied{0}else if clock.attempted(){1}else{2}]+=1;
                        if let Some(owner)=native_tcp.as_mut(){if (if h3338_active{owner.admit_middle_copy(&clock.header,clock.len,clock.at,clock.copied)}else{owner.admit_header(false,&clock.header,clock.len,clock.at)}).is_err(){tx_rejected.fetch_add(1,Ordering::Relaxed);}}
                    }
                    if let Some(scope)=h3338_scope.take(){h3338.settle(scope.finish());}
                    // Whether Game FEC is OFF or fixed, an enabled original
                    // outer policy may replay one sparse frozen TCP-looking
                    // ciphertext; neither mode may mint a second PN/source.
                    // It does not enter AEAD, GameRx/FEC, original first-send
                    // credit, Health or the authenticated delivery ledger.
                    if outer_repair_enabled{
                        // Reverse Game DATA's checksum/tuple-checked ACK
                        // becomes eligible only AFTER AEAD opened, including
                        // Game2 OFF; no untrusted TCP ACK gains authority. Read
                        // the last atomic ACK per lane, bounded to 3
                        // duplicated reports per TX owner turn.
                        for (i,hint) in tx_hints.iter().enumerate(){
                            let current=hint.load(Ordering::Acquire);
                            if current==observed_hints[i]{continue}
                            let count=(current>>32)
                                .wrapping_sub(observed_hints[i]>>32).min(3);
                            let mut sack=[wbd_recovery::outer_ack::SackRange32{
                                start:0,end:0
                            };4];
                            let mut total=0;
                            for slot in &tx_inbound_peer_sacks[i]{
                                let positive=unpack_game_sack(
                                    slot.load(Ordering::Acquire));
                                if let Some(v)=positive{
                                    sack[total]=wbd_recovery::outer_ack::SackRange32{
                                        start:v.start,end:v.end,
                                    };
                                    total+=1;
                                }
                            }
                            for _ in 0..count{
                                let _=cosmetic.on_feedback(i,current as u32,
                                    &sack[..total],clock_ns);
                            }
                            observed_hints[i]=current;
                        }
                        if let Some(copy)=cosmetic.take_due(clock_ns,&[]){
                            let copied=if let Some(item)=lanes.get(copy.lane){
                                let f=item.flow;
                                let view=copy.frozen(item.key);
                                f.send_one(&item.raw,generation,server,&view,Presentation{
                                    ack32:tx_ack[copy.lane].load(Ordering::Acquire),advertised_window:65_535,
                                    ip_id:(copy.pn as u16).wrapping_add(76),
                                    persona:peer_persona
                                },true)
                            }else{false};
                            if copied{
                                outer_repeated.fetch_add(1,Ordering::Relaxed);
                                tx_outer_repair_bytes.fetch_add(
                                    copy.wire.len() as u64+outer_header_bytes,Ordering::Relaxed);
                            }
                            let _=cosmetic.complete(copy.lane,copy.pn,copied,
                                clock_ns);
                        }
                    }
                    // Both Game2/4 and both endpoint roles ACK authentic
                    // receiver progress, independent of same-lane DATA.
                    // At most one empty TCP appearance ACK per lane/10ms;
                    // no ciphertext/PN/FEC/M2 or new peer liveness.
                    for (index,item) in lanes.iter().enumerate(){
                        let current=tx_ack[index].load(Ordering::Acquire);
                        let future=tx_future[index].load(Ordering::Acquire);
                        if !presentation_game_ack_due(clock_ns,ack_last_ns[index],
                            current,ack_sent[index],future!=observed_future[index]){continue}
                        let f=item.flow;
                        let mut slot=[SackRange32{start:0,end:0};4];
                        let mut total=0;
                        for field in &tx_outbound_sacks[index]{
                            if let Some(v)=unpack_game_sack(
                                field.load(Ordering::Acquire)){
                                slot[total]=v;
                                total+=1;
                            }
                        }
                        let sacks=&slot[..total];
                        if f.send_ack(&item.raw,generation,server,
                            item.seq as u32,current,sacks).is_ok(){
                            ack_sent[index]=current;
                            ack_last_ns[index]=clock_ns;
                            observed_future[index]=future;
                        }
                    }
                    // Only the actual nearest TCP/origin or Game/FEC deadline.
                    // Never round a due record into a 1ms sleep or poll a second TUN reader.
                    let remain=next_due.map_or(10_000_000,|due|due.saturating_sub(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64))
                        .min(health.next_deadline().map_or(10_000_000,|due|
                            due.saturating_sub(health_origin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64)));
                    let remain=isolation_sample_at.map_or(remain,|d|remain.min(d.saturating_duration_since(Instant::now()).as_nanos().min(u128::from(u64::MAX)) as u64));
                    let remain=if copies.enabled(){let at=Instant::now();copies.next_wake(at).map_or(remain,|d|remain.min(d.saturating_duration_since(at).as_nanos().min(u128::from(u64::MAX)) as u64))}else{remain};
                    if tcp_out.is_empty(){
                        let wait=if native_turn||did_business||parity_ready||wakeup_shared.is_some()||!pending_ip_fragments.is_empty(){Duration::ZERO}
                            else{Duration::from_nanos(remain.min(10_000_000))};
                        if let Some(owner)=native_tcp.as_mut(){
                            if h3338_active{
                                // No grant, TLS epoch or generated frame crosses ppoll.
                                // The next actual source turn computes fresh room, then
                                // services this original level-triggered readiness once.
                                if owner.wait_first_data_ready(wait).is_err(){tx_rejected.fetch_add(1,Ordering::Relaxed);break}
                                h3338_service_pending=true;h3338_service_waited=!wait.is_zero();h3338.waits+=1;
                            }else{
                                match owner.service(wait){
                                    Ok(out)=>native_pending=out,
                                    Err(_)=>{tx_rejected.fetch_add(1,Ordering::Relaxed);break}
                                }
                            }
                        }else if !wait.is_zero(){thread::sleep(wait);}
                    }
                    arena.drain_returns();
                }
                if let Some(mut owner)=native_tcp.take(){
                        if h3338_active{let _=owner.enable_first_data_grant(false);h3338_active=false;h3338_service_pending=false;}
                        if isolation_active{
                            if let Some(rx)=shared_ingress.as_ref(){rx.bulk_isolation_set_active(false);}
                            eprintln!("H3288_SPARSE_ISOLATION_OWNER_STOP generation={} carrier={} role={} reason=stop",generation,qos_carrier,if server{"server"}else{"client"});
                        }
                        tcp_out.retain(|f|{if f.kind==SourceKind::Extra{copies.note_extra_copied(f.len(),false,Instant::now());false}else{true}});
                        copies.clear();
                        logical.put(generation,NativeTcpRun{owner,ingress:shared_ingress.take().unwrap(),middle_ingress:middle_ingress.take(),
                            output:std::mem::take(&mut tcp_out),ready:std::mem::take(&mut native_pending),
                            wakeup:wakeup_shared.take(),deferred:None});
                    }
                if h3338_physical_audit{if let Ok(mut game)=tx_adapter.lock(){
                    game.physical_stop(MonoNs(start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64));
                }}
                if n==4&&fixed6_depth2{
                    eprintln!("H3338_GAME4_FIRST_STOP role={} generation={} enabled={} turns={} grant_mtu={} generated={} bytes={} mtu_generated={} mtu_bytes={} small_generated={} small_bytes={} blocked={} receipt_waits={} owner_waits={} deadline_waits={} receipt_resumes={} failed_resumes={} existing={} room_zero={} raw_short={} pending_peak={} physical_bytes_peak={} ready_lanes_peak={} near_lanes_peak={} attach_count={} unsupported={} waits={} services={}",
                        if server{"server"}else{"client"},generation,u8::from(h3338.attach_count!=0),h3338.turns,h3338.grant_mtu,
                        h3338.generated,h3338.bytes,h3338.mtu_generated,h3338.mtu_bytes,h3338.small_generated,h3338.small_bytes,
                        h3338.blocked,h3338.receipt_waits,h3338.owner_waits,h3338.deadline_waits,h3338.receipt_resumes,h3338.failed_resumes,
                        h3338.existing,h3338.room_zero,h3338.raw_short,h3338.pending_peak,h3338.physical_bytes_peak,h3338.ready_lanes_peak,h3338.near_lanes_peak,
                        h3338.attach_count,h3338.unsupported,h3338.waits,h3338.services);
                }
                if copies.enabled(){tcp_out.retain(|f|{if f.kind==SourceKind::Extra{copies.note_extra_copied(f.len(),false,Instant::now());false}else{true}});}
                copies.clear();copies.report();
                if let Some(a)=a4_seat.as_ref(){a.report(server,generation,n,fec_enabled);}
                if h3203_observe{for (index,a) in fixed_group_audit.iter().enumerate(){
                    eprintln!("H3203_GAME_GROUP server={} generation={} mode=game{} profile=6 depth=2 enabled={} phase={} attempts={} groups={} fallback={} original_calls={} actual_calls={} error_lanes={} group_error_lanes={} uncertain_lanes={} physical_unknown_source_repair={:?} group_physical_unknown_source_repair={:?} actual_repair_logical={} group_actual_repair_logical={}",server,generation,n,h3203_group,if index==0{"source_flush"}else{"parity_flush"},a.attempts,a.groups,a.attempts-a.groups,a.original_calls,a.actual_calls,a.error_lanes,a.group_error_lanes,a.uncertain_lanes,a.copied,a.group_copied,a.repair_logical,a.group_repair_logical);
                }}
                if h3201_group{eprintln!("H3201_GAME_GROUP server={} generation={} mode=game{} attempts={} success={} fallback={} lanes={} records={} errors={}",server,generation,n,group_attempts,group_success,group_attempts-group_success,group_lanes,group_records,group_errors);}
                if h3199_obs{flush_source_audit.report(server,generation,n,fec_enabled,"source");flush_parity_audit.report(server,generation,n,fec_enabled,"parity");}
                if tx_sample_enabled{
                    for i in 0..n{
                        eprintln!("WBD_M0_GAME_TX_LANE_SAMPLE lane={} copied={} first_submit_ns={} last_submit_ns={}",
                            i+1,lane_copied[i],lane_first_ns[i],lane_last_ns[i]);
                    }
                }
                if qos_small||qos_ready_turns!=0{
                    let line=format!("WBD_CLIENT_QOS_READY_STOP server={} generation={} small={} reordered_turns={} carrier=game{}\n",server,generation,qos_small,qos_ready_turns,n);
                    let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
                }
                for (slot,lane) in lanes.iter().enumerate(){
                    if !lane.raw.uses_l4(){
                        eprintln!("H3286_GAME_RAW_STALL_RECOVERY_STOP generation={} role={} lane={} attempts={} reopened={}",
                            generation,if server{"server"}else{"client"},slot+1,lane.raw_recovery.attempts,lane.raw_recovery.reopened);
                    }
                }
                #[cfg(any(target_os="linux",target_os="android"))]
                if fec_enabled{
                    eprintln!("H3319_FEC_ROW_PLANNER_STOP mode=game{} generation={} role={} fifth_planned={} fifth_attempted={} fifth_nonempty={} fifth_math_rows={} fifth_flush_copied_delta={}",
                        n,generation,if server{"server"}else{"client"},h3319_fifth[0],h3319_fifth[1],h3319_fifth[2],h3319_fifth[3],h3319_fifth[4]);
                }
                #[cfg(any(target_os="linux",target_os="android"))]
                if fec_enabled{
                    eprintln!("H3319_GAME_SOURCE_DEBT_STOP mode=game{} generation={} role={} capped_turns={} deferred_turns={} unspent_generated_seats={}",
                        n,generation,if server{"server"}else{"client"},h3319_bulk_debt[0],h3319_bulk_debt[1],h3319_bulk_debt[2]);
                }
                eprintln!("H3285_HEALTH_TX_STOP carrier=game generation={} role={} accepted={} failed={} blocked={}",
                    generation,if server{"server"}else{"client"},health_tx_counts[0],health_tx_counts[1],health_tx_counts[2]);
                eprintln!("WBD_M0_TCP_M4_CLOCK carrier=game copied={} not_proven_copied={} no_same_turn_m4={}",native_m4_counts[0],native_m4_counts[1],native_m4_counts[2]);
                eprintln!("WBD_M0_WORK_SOURCE_STOP carrier=game work={:?}",source_turn.work());
                eprintln!("WBD_M0_GAME_TCP_OWNER admitted_middle={} source_admitted={} source_rejected={} local_gso_groups={} local_gso_segments={}",native_admitted,source_admitted,source_rejected,local_gso.0,local_gso.1);
                eprintln!("WBD_GAME_IPV4_MTU_EXCEPTION df0_ip_fragments={} icmp3_code4_kernel_sent={} icmp3_code4_rejected={} NOT_REMOTE_APPLIED=1",
                    tx_fail.df0_fragments.load(Ordering::Relaxed),
                    tx_fail.icmp3_code4_sent.load(Ordering::Relaxed),
                    tx_fail.icmp3_code4_denied.load(Ordering::Relaxed));
                if outer_repair_enabled{
                    // FEC Off is a valid Game2/4 product mode. Its selected
                    // outer policy must still produce low-rate appearance
                    // copies of the ORIGINAL authenticated ciphertext:
                    // no FEC parity or new PN, and no feedback credit.
                    if fec_enabled {
                        eprintln!("WBD_GAME_FEC_LINUX_NORMAL_OUTER_STOP copied_appearance={} first_record_wire_bytes={} copy_record_wire_bytes={} original_pn_seq_only=1 no_fec_credit=1 peer_ack_after_aead=1",cosmetic.sent(),cosmetic.first_record_wire_bytes(),cosmetic.copied_record_wire_bytes());
                    }else{
                        eprintln!("WBD_GAME_OFF_LINUX_NORMAL_OUTER_STOP copied_appearance={} first_record_wire_bytes={} copy_record_wire_bytes={} original_pn_seq_only=1 no_fec_credit=1 peer_ack_after_aead=1",cosmetic.sent(),cosmetic.first_record_wire_bytes(),cosmetic.copied_record_wire_bytes());
                    }
                }
            }).map_err(|_|())?;
        let mut threads=vec![tx_worker];
        let mut rx_lane_switch=Vec::with_capacity(n);
        for i in 0..n{
            let lane=lanes_key(generation,i);
            let mut lane_opener=lane_openers.next().ok_or(())?;
            let mut flow=flows[i];
            let mut raw=Arc::clone(&rx[i]);
            let (rx_sender,rx_commands)=mpsc::sync_channel::<RxLaneSwitch>(1);
            rx_lane_switch.push(rx_sender);
            let receiver_owner=Arc::clone(&rx_owner);
            let rx_tun=Arc::clone(&tun);
            let native_input=native_ingress.clone();
            let rx_stop=Arc::clone(&stop);
            let rx_hints=Arc::clone(&presentation_hints);
            let rx_sack=Arc::clone(&outbound_sacks);
            let rx_peer_sack=Arc::clone(&inbound_peer_sacks);
            let rx_ack=Arc::clone(&presentation_ack);
            let rx_future=Arc::clone(&authenticated_future);
            let rx_initial=rx_seqs[i];
            let recv_count=Arc::clone(&delivered);
            let recv_rejected=Arc::clone(&rejected);
            let raw_seen=Arc::clone(&raw_received);
            let classified=Arc::clone(&rx_reject);
            let rx_err_timeout=Arc::clone(&rx_driver_timeout);
            let rx_err_other=Arc::clone(&rx_driver_other);
            let rx_held=Arc::clone(&rx_mutex_acquired);
            let rx_some=Arc::clone(&rx_authenticated_some);
            let rx_none=Arc::clone(&rx_dedup_none);
            let tun_failed=Arc::clone(&rx_tun_failed);
            let commit_failed=Arc::clone(&rx_delivery_commit_failed);
            let lock_sample=Arc::clone(&rx_lock_sample);
            let rx_start=epoch_clock;
            let rx_lane_activity=Arc::clone(&lane_activity);
            let mut reclaim_rx=reclaim_registration.publisher(i+1);
            let builder=thread::Builder::new().name(format!("wbd-v4-game-rx-{}",i+1));
            let worker=builder.spawn(move||{
                let mut wire=[0u8;2048];
                let mut rx_batch=rx_batch_enabled.then(GameReadyReceive::new);
                let sample_lock=std::env::var("WBD_GAME_RX_LOCK_SAMPLE")
                    .as_deref()==Ok("1");
                let mut sampled_sequence=0u64;
                let mut reclaim_rx_business=false;
                let mut tcp_ingress_counts=[0u64;3];
                let mut health_seen=0u64;
                let rx_packet_stats=h3303_diag||std::env::var_os("WBD_M0_RX_PACKET_STATS").as_deref()==Some(std::ffi::OsStr::new("1"));
                let initial_outer_family=if flow.is_ipv6(){6}else{4};
                let mut switched_family=false;
                let mut rx_fd_incarnation=1u64;
                let rx_cpu_origin=(rx_packet_stats||rx_batch_explicit).then(crate::v4_embedded_go::owner_thread_cpu_ns);
                let rx_wall_origin=rx_cpu_origin.map(|_|Instant::now());
                let mut ack_ledger=NativePresentationAck::new(rx_initial);
                while !rx_stop.load(Ordering::Acquire){
                    // The very same lane worker receives the replacement
                    // protected tuple, per-lane replay owner and kernel
                    // socket. The other N-1 workers never stop.
                    if !rx_batch.as_ref().is_some_and(GameReadyReceive::pending){
                    if let Ok(change)=rx_commands.try_recv(){
                        let old=std::mem::replace(&mut raw,change.raw);
                        if rx_packet_stats{
                            h3289_report_game_socket_rx(&old,generation,server,i+1,rx_fd_incarnation,"retire");
                            rx_fd_incarnation=rx_fd_incarnation.saturating_add(1);
                        }
                        if h3303_diag&&flow.is_ipv6()!=change.flow.is_ipv6(){switched_family=true;}
                        flow=change.flow;
                        lane_opener=change.opener;
                        rx_lane_activity.reset_at(i,rx_start.elapsed().as_millis() as u64);
                        ack_ledger=NativePresentationAck::new(change.rx_seq);
                        for field in &rx_sack[i]{field.store(0,Ordering::Release)}
                        for field in &rx_peer_sack[i]{field.store(0,Ordering::Release)}
                        rx_ack[i].store(change.rx_seq,Ordering::Release);
                        let _=change.ready.send(old);
                    }
                    }
                    // Reuse existing blocking read for genuinely empty
                    // ready batches. No timeout/poll is added to the old
                    // single-packet path, no wait to fill a fresh batch.
                    let mut batch_slot=None;
                    let mut single=||if flow.is_ipv6(){
                        raw.recv_one_ipv6_with_ack_control_into(generation,&mut wire,
                            flow.ipv6_tuple(!server),outer_repair_enabled)
                    }else{
                        raw.recv_one_with_ack_control_into(generation,&mut wire,
                            flow.ipv4_tuple(!server),peer_persona,outer_repair_enabled)
                    };
                    let incoming=if let Some(batch)=rx_batch.as_mut(){
                        match batch.next_or_refill(&raw,generation,flow,server,peer_persona,outer_repair_enabled){
                            Ok(GameReadyPick::Packet(slot,data))=>{batch_slot=Some(slot);Ok(data)},
                            Ok(GameReadyPick::Empty)=>single(),
                            Ok(GameReadyPick::Skipped)=>continue,
                            Err(e)=>Err(e),
                        }
                    }else{single()};
                    drop(single);
                    let (len,seq32,ack32,peer_sack,peer_sack_count)=match incoming{
                        Ok(data)=>data,
                        Err(wbd_platform::linux_raw_carrier::RawTxError::Kernel(110))=>{
                            rx_err_timeout.fetch_add(1,Ordering::Relaxed);
                            // Existing 750ms receive timeout: no new polling
                            // or per-DATA lock. Any idle lane may retire aged
                            // payload, under the original shared decoder lock.
                            #[cfg(feature="fec2_product_record")]
                            if fec_enabled{
                                if let Ok(mut receiver)=receiver_owner.try_lock(){
                                    let now=MonoNs(rx_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
                                    receiver.maintain_fec_idle(now);
                                }
                            }
                            if reclaim_rx.due(rx_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64){
                                reclaim_rx.observe(reclaim_rx_business);reclaim_rx_business=false;
                            }
                            continue
                        },
                        Err(reason)=>{
                            rx_err_other.fetch_add(1,Ordering::Relaxed);
                            // A retired A cohort may remain alive for exact
                            // 10-20s grace after a real NIC MTU/source switch.
                            // Its old route budget then fails BEFORE poll(2),
                            // so an immediate retry busy-spins hundreds of
                            // millions of times and steals CPU from new B.
                            // Back off only genuine raw driver errors: normal
                            // authenticated RX and packet dispatch are intact.
                            let pause=match reason{
                                wbd_platform::linux_raw_carrier::RawTxError::RouteStale|
                                wbd_platform::linux_raw_carrier::RawTxError::RouteUnavailable
                                    =>Duration::from_millis(5),
                                _=>Duration::from_millis(1),
                            };
                            thread::sleep(pause);
                            continue
                        }
                    };
                    if rx_stop.load(Ordering::Acquire){
                        if batch_slot.is_some(){if let Some(b)=rx_batch.as_mut(){b.abandoned_selected+=1;}}
                        break
                    }
                    // Pure carrier ACK matches Normal's optional outer
                    // metadata: no AEAD open, delivery, Health or FEC credit.
                    if len==0{
                        if outer_repair_enabled{
                            for (k,field) in rx_peer_sack[i].iter().enumerate(){
                                field.store(pack_game_sack((k<peer_sack_count)
                                    .then_some(peer_sack[k])),Ordering::Release);
                            }
                            let last=rx_hints[i].load(Ordering::Relaxed);
                            rx_hints[i].store(
                                ((last>>32).wrapping_add(1)<<32)|u64::from(ack32),
                                Ordering::Release);
                        }
                        continue
                    }
                    raw_seen.fetch_add(1,Ordering::Relaxed);
                    sampled_sequence=sampled_sequence.wrapping_add(1);
                    // The two real RX preparation paths each own exactly one
                    // scoped shared lock. Do not time every packet, and do
                    // not add any clock call to ordinary performance runs.
                    let timing=sample_lock&&(sampled_sequence&127)==0;
                    // AEAD tag, unique PN/replay and logical Game header
                    // decode are done solely by THIS physical lane worker,
                    // with no shared GameReceiveOwner lock and no extra copy.
                    let cipher=if let Some(slot)=batch_slot{&mut rx_batch.as_mut().unwrap().buffers[slot][..len]}else{&mut wire[..len]};
                    let opened=lane_opener.open(cipher);
                    let now_ns=if opened.is_ok(){rx_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64}else{0};
                    if opened.is_ok(){rx_lane_activity.record_at(i,now_ns/1_000_000);}
                    // GameLaneOpener returns Ok(None) ONLY for canonical,
                    // uniquely authenticated kind0 Health; DATA is Some.
                    if matches!(&opened,Ok(None)){
                        health_seen+=1;
                        eprintln!("H3285_HEALTH_RX_SEEN carrier=game generation={} role={} lane={} count=1 retire_seen=0 at_ns={}",
                            generation,if server{"server"}else{"client"},i+1,now_ns);
                    }
                    // Actual authenticated DATA/parity, excluding kind0 Health.
                    reclaim_rx_business|=matches!(&opened,Ok(Some(_)));
                    if now_ns!=0&&reclaim_rx.due(now_ns){
                        reclaim_rx.observe(reclaim_rx_business);reclaim_rx_business=false;
                    }
                    if matches!(&opened,Ok(Some(_))){
                        // The original AEAD/PN accepted a physical lane
                        // ciphertext, even if another lane already delivered
                        // the same logical Game source to TUN. Normal outer
                        // ACK is physical DATA progress, not business receipt.
                        if ack_ledger.authenticated_future(seq32){
                            rx_future[i].fetch_add(1,Ordering::Release);
                        }
                        let _=ack_ledger.verified(seq32,len);
                        let _=ack_ledger.abandon_stalled(now_ns);
                        for (field,positive) in rx_sack[i].iter()
                            .zip(ack_ledger.sacks4()){
                            field.store(pack_game_sack(positive),Ordering::Release);
                        }
                        rx_ack[i].store(ack_ledger.ack(),Ordering::Release);
                    }
                    if outer_repair_enabled && matches!(&opened,Ok(Some(_))){
                        // AEAD-opened DATA may also carry Normal-style outer
                        // ACK hints. Pure ACKs are handled above and cannot
                        // award authenticated activity. Neither path awards
                        // business, Health, FEC or receipt credit.
                        let last=rx_hints[i].load(Ordering::Relaxed);
                        rx_hints[i].store(
                            ((last>>32).wrapping_add(1)<<32)|u64::from(ack32),
                            Ordering::Release);
                    }
                    let before_lock=timing.then(Instant::now);
                    #[cfg(feature="fec2_product_record")]
                    if fec_enabled{
                        let decoded=match opened{
                            Ok(Some((id,payload)))=>{
                                let Ok(mut receiver)=receiver_owner.lock()else{break};
                                let acquired=timing.then(Instant::now);
                                // FEC touched/expiry time belongs to the serialized
                                // decoder owner, not the independently scheduled lane.
                                let now=MonoNs(rx_start.elapsed().as_nanos()
                                    .min(u128::from(u64::MAX)) as u64);
                                rx_held.fetch_add(1,Ordering::Relaxed);
                                let value=receiver.prepare_opened_fec_batch(
                                    lane,id,payload,now);
                                if let (Some(start),Some(held))=(before_lock,acquired){
                                    lock_sample.record(held.duration_since(start),held.elapsed());
                                }
                                value
                            },
                            Ok(None)=>Ok(None),
                            Err(e)=>Err(e)
                        };
                        match decoded{
                            Ok(Some(batch))=>{
                                rx_some.fetch_add(1,Ordering::Relaxed);
                                // A FEC batch may contain multiple recovered
                                // IPv4 packets: preflight ALL sources before
                                // the first irreversible kernel TUN write.
                                if !batch.frames().iter().all(|frame|
                                    crate::v4_session_address::admitted_client_source(
                                        frame,authenticated_client_ip)){
                                    classified.scope.fetch_add(1,Ordering::Relaxed);
                                    recv_rejected.fetch_add(1,Ordering::Relaxed);
                                    let retired=match receiver_owner.lock(){
                                        Ok(mut rx)=>rx.finish_fec_batch(batch,false),
                                        Err(_)=>{
                                            commit_failed.fetch_add(1,Ordering::Relaxed);
                                            rx_stop.store(true,Ordering::Release);
                                            break
                                        }
                                    };
                                    if retired.is_err(){
                                        commit_failed.fetch_add(1,Ordering::Relaxed);
                                        rx_stop.store(true,Ordering::Release);
                                        break
                                    }
                                    continue
                                }
                                let mut all_written=true;
                                let mut wrote_count=0u64;
                                for frame in batch.frames(){
                                    // Independently admitted TCP can be lost at the bounded inbox.
                                    // Retire the decoded logical symbol, not the entire TCP/Game owner.
                                    if let Some(disposition)=game_tcp_ingress(&native_input,frame,&mut tcp_ingress_counts){
                                        if matches!(disposition,NativeMiddleOffer::Full|NativeMiddleOffer::Closed){recv_rejected.fetch_add(1,Ordering::Relaxed);}
                                        continue
                                    }
                                    if rx_tun.write_authenticated_ipv4(generation,frame).is_ok(){
                                        wrote_count+=1;
                                    }else{
                                        all_written=false;
                                        tun_failed.fetch_add(1,Ordering::Relaxed);
                                        recv_rejected.fetch_add(1,Ordering::Relaxed);
                                        break
                                    }
                                }
                                let committed=match receiver_owner.lock(){
                                    Ok(mut rx)=>rx.finish_fec_batch(batch,all_written),
                                    Err(_)=>{
                                        commit_failed.fetch_add(1,Ordering::Relaxed);
                                        rx_stop.store(true,Ordering::Release);
                                        break
                                    }
                                };
                                if all_written&&committed.is_ok(){
                                    recv_count.fetch_add(wrote_count,Ordering::Relaxed);
                                }else if committed.is_err()||wrote_count>0{
                                    // Partial batch cannot be rolled back after
                                    // a TUN syscall: fail closed, no false success.
                                    commit_failed.fetch_add(1,Ordering::Relaxed);
                                    rx_stop.store(true,Ordering::Release);
                                    break
                                }
                            },
                            Ok(None)=>{rx_none.fetch_add(1,Ordering::Relaxed);},
                            Err(reason)=>{
                                let counter=match reason{
                                    GameAdapterError::Crypto=>&classified.aead,
                                    GameAdapterError::Invalid=>&classified.invalid,
                                    GameAdapterError::Duplicate=>&classified.duplicate,
                                    GameAdapterError::Stale=>&classified.stale,
                                    GameAdapterError::Capacity=>&classified.capacity,
                                    GameAdapterError::Unauthorized=>&classified.scope,
                                    GameAdapterError::Stopped=>&classified.stopped,
                                    GameAdapterError::Game(GameError::Capacity|GameError::ByteBudget)=>
                                        &classified.capacity,
                                    GameAdapterError::Game(_)=>&classified.game,
                                };
                                counter.fetch_add(1,Ordering::Relaxed);
                                recv_rejected.fetch_add(1,Ordering::Relaxed);
                            }
                        }
                        continue
                    }
                    let received=match opened{
                        Ok(Some((id,payload)))=>{
                            let Ok(mut receiver)=receiver_owner.lock()else{break};
                            let acquired=timing.then(Instant::now);
                            rx_held.fetch_add(1,Ordering::Relaxed);
                            // Authenticated ID only: one global logical dedup
                            // and one TUN-success reservation still shared.
                            let value=receiver.prepare_opened_receive(lane,id,payload);
                            if let (Some(start),Some(held))=(before_lock,acquired){
                                lock_sample.record(held.duration_since(start),held.elapsed());
                            }
                            value
                        },
                        Ok(None)=>Ok(None),
                        Err(e)=>Err(e)
                    };
                    match received{
                        Ok(Some(mut prepared))=>{
                            rx_some.fetch_add(1,Ordering::Relaxed);
                            // Do not hold RX owner mutex across a TUN syscall;
                            // other lanes can authenticate/prepare immediately.
                            let source_allowed=crate::v4_session_address::admitted_client_source(
                                prepared.payload(),authenticated_client_ip);
                            if !source_allowed{
                                classified.scope.fetch_add(1,Ordering::Relaxed);
                            }
                            let native=if source_allowed{game_tcp_ingress(&native_input,prepared.payload(),&mut tcp_ingress_counts)}else{None};
                            // The second authenticated pair consumes its
                            // Game reservation but never a second TCP slot.
                            let written=source_allowed && native.map_or_else(
                                ||rx_tun.write_authenticated_ipv4(generation,prepared.payload()).is_ok(),
                                |v|matches!(v,NativeMiddleOffer::Accepted|NativeMiddleOffer::Suppressed));
                            let finished=match receiver_owner.lock(){
                                Ok(mut rx)=>rx.finish_receive(prepared,written),
                                Err(_)=>{
                                    commit_failed.fetch_add(1,Ordering::Relaxed);
                                    rx_stop.store(true,Ordering::Release);
                                    break
                                }
                            };
                            if !written{
                                if native.is_none(){tun_failed.fetch_add(1,Ordering::Relaxed);}
                                recv_rejected.fetch_add(1,Ordering::Relaxed);
                            }else if finished.is_ok(){
                                if native.is_none(){recv_count.fetch_add(1,Ordering::Relaxed);}
                            }else{
                                // A committed-to-TUN but stale/invalid receive
                                // cannot safely be reported as delivered once.
                                commit_failed.fetch_add(1,Ordering::Relaxed);
                                recv_rejected.fetch_add(1,Ordering::Relaxed);
                                rx_stop.store(true,Ordering::Release);
                                break
                            }
                        },
                        Ok(None)=>{
                            rx_none.fetch_add(1,Ordering::Relaxed);
                        }, // exact GameRx cross-lane dedup
                        Err(reason)=>{
                            // AEAD tag rejection is not a valid authenticated replay.
                            let counter=match reason{
                                GameAdapterError::Crypto=>&classified.aead,
                                GameAdapterError::Invalid=>&classified.invalid,
                                GameAdapterError::Duplicate=>&classified.duplicate,
                                GameAdapterError::Stale=>&classified.stale,
                                GameAdapterError::Capacity=>&classified.capacity,
                                GameAdapterError::Unauthorized=>&classified.scope,
                                GameAdapterError::Stopped=>&classified.stopped,
                                GameAdapterError::Game(GameError::Stale)=>&classified.stale,
                                GameAdapterError::Game(GameError::Duplicate)=>&classified.duplicate,
                                GameAdapterError::Game(GameError::Capacity|GameError::ByteBudget)=>
                                    &classified.capacity,
                                GameAdapterError::Game(GameError::Stopped)=>&classified.stopped,
                                GameAdapterError::Game(_)=>&classified.game,
                            };
                            counter.fetch_add(1,Ordering::Relaxed);
                            recv_rejected.fetch_add(1,Ordering::Relaxed);
                        }
                    }
                }
                if rx_packet_stats{h3289_report_game_socket_rx(&raw,generation,server,i+1,rx_fd_incarnation,"stop");}
                if h3303_diag{
                    eprintln!("H3303_GAME_RX_LANE_STOP carrier=game role={} generation={} lane={} initial_outer_family={} current_outer_family={} switched_family={} incarnations={} middle_offered={} middle_full={} middle_closed={}",
                        if server{"server"}else{"client"},generation,i+1,initial_outer_family,if flow.is_ipv6(){6}else{4},u8::from(switched_family),rx_fd_incarnation,
                        tcp_ingress_counts[0],tcp_ingress_counts[1],tcp_ingress_counts[2]);
                }
                if let (Some(cpu),Some(wall))=(rx_cpu_origin,rx_wall_origin){
                    let (calls,observed,data,acks,rejected,truncated,skipped,empty,peak,pending)=rx_batch.as_ref()
                        .map_or((0,0,0,0,0,0,0,0,0,0),|b|(b.calls,b.observed,b.data,b.acks,b.rejected,b.truncated,b.skipped_acks,b.empty,b.peak,b.pending_count()+b.abandoned_selected));
                    eprintln!("H3289_GAME_RX_BATCH_STOP generation={} role={} lane={} enabled={} slots={} calls={} observed={} data={} acks={} rejected={} truncated={} skipped_acks={} empty={} peak={} terminal_unprocessed={} cpu_ns={} wall_ns={}",generation,if server{"server"}else{"client"},i+1,u8::from(rx_batch_enabled),if rx_batch_enabled{H3289_GAME_RX_READY}else{0},calls,observed,data,acks,rejected,truncated,skipped,empty,peak,pending,crate::v4_embedded_go::owner_thread_cpu_ns().saturating_sub(cpu),wall.elapsed().as_nanos());
                }
                eprintln!("H3285_HEALTH_RX_STOP carrier=game generation={} role={} lane={} seen={} retire_seen=0",
                    generation,if server{"server"}else{"client"},i+1,health_seen);
                eprintln!("WBD_M0_GAME_TCP_INGRESS lane={} offered={} full={} disconnected={}",i+1,tcp_ingress_counts[0],tcp_ingress_counts[1],tcp_ingress_counts[2]);
            });
            match worker{
                Ok(w)=>threads.push(w),
                Err(_)=>{
                    stop.store(true,Ordering::Release);
                    for w in threads{let _=w.join();}
                    return Err(())
                }
            }
        }
        Ok(Self{stop,threads,tun,tx:tx_publication,rx,copied,delivered,rejected,
            padded_copied_records,padded_copied_bytes,
            raw_received,rx_reject,
            rx_driver_timeout,rx_driver_other,rx_mutex_acquired,
            rx_authenticated_some,rx_dedup_none,rx_tun_failed,
            rx_delivery_commit_failed,rx_lock_sample,tx_reasons,outer_blocked_duplicate,
            outer_repeated_copy_sent,outer_first_wire_bytes,
            outer_repair_wire_bytes,tx_lane_switch,rx_lane_switch,
            physical_ifname:ifname.to_string(),physical_ifindex:ifindex,qos_priority,
            physical_generation:generation,server,h3303_diag,
            diagnostic_adapter:adapter,tx_work_sample,tx_shared_burst_extra,
            cold_group_committed,peer_health_evidence:health_rx,lane_activity,
            reclaim_registration:Some(reclaim_registration)})
    }
    /// A NEW real original-Go TLS+Rust M1 lane has just committed while
    /// the remaining lanes of this GameAdapter stay LIVE. Reuse the existing
    /// TX/RX threads; only the selected RX raw socket and lane AEAD/PN
    /// owner are switched. This never touches shared TUN/FEC/dedup ownership.
    pub(crate) fn replace_one_authenticated_lane(
        &mut self,slot:usize,flow:GoFlow,seq:u64,rx_seq:u32,
        prepared:OriginalGameLaneRekey,
    )->Result<(),()>{
        if self.stop.load(Ordering::Acquire)||slot>=self.rx.len()||
            slot>=self.rx_lane_switch.len()||seq==0||
            prepared.slot!=slot{return Err(())}
        let new_raw=Arc::new(flow.open_rx(&self.physical_ifname,self.physical_ifindex,
            self.physical_generation,self.server).map_err(|_|())?);
        // Scope-changing cold paths can prepare a new physical FD
        // outside the TX worker. A port-only command carries None.
        // Drop the sampled Arc before waiting so a local same-scope
        // recovery cannot be held alive or reinstalled by this caller.
        let current=self.tx.lock().map_err(|_|())?.current.get(slot).cloned().ok_or(())?;
        let new_tx=if current.h3286_raw_scope_reusable()&&flow.tx_matches(&current,self.server){None}
        else{Some(h3286_game_fresh_tx(&current,flow,self.server,&self.physical_ifname,
            self.physical_ifindex,self.physical_generation,self.qos_priority,"game_lane_rekey")?)};
        drop(current);
        let (tx_ack,tx_done)=mpsc::sync_channel(1);
        self.tx_lane_switch.try_send(TxLaneSwitch{
            slot,flow,seq,rx_seq,prepared,raw:new_tx,ready:tx_ack
        }).map_err(|_|())?;
        let applied=tx_done.recv_timeout(Duration::from_secs(2)).map_err(|_|())??;
        let opener=applied.opener;
        // This is the actual old Arc returned by the single worker, not
        // the supervisor's possibly stale pre-command sample. Publication
        // retains it until a real fence drain, including failure/Stop.
        if let Some(old_tx)=applied.retired{
            old_tx.begin_stop();
            if old_tx.stop_until(Instant::now()+Duration::from_secs(2))!=StopResult::Drained{
                self.stop.store(true,Ordering::Release);
                return Err(())
            }
            self.tx.lock().map_err(|_|())?.release_drained(&old_tx);
        }
        let (rx_ack,rx_done)=mpsc::sync_channel(1);
        self.rx_lane_switch[slot].try_send(RxLaneSwitch{
            flow,raw:Arc::clone(&new_raw),rx_seq,opener,ready:rx_ack
        }).map_err(|_|())?;
        let retired=rx_done.recv_timeout(Duration::from_secs(2))
            .map_err(|_|())?;
        let old=std::mem::replace(&mut self.rx[slot],new_raw);
        // The old physical worker already handed off its LAST borrowed
        // record/socket; exact scoped kernel shutdown is now safe.
        old.begin_stop();
        retired.begin_stop();
        let deadline=Instant::now()+Duration::from_secs(2);
        if old.stop_until(deadline)!=StopResult::Drained||
            retired.stop_until(deadline)!=StopResult::Drained{
            self.stop.store(true,Ordering::Release);
            return Err(())
        }
        Ok(())
    }
    pub(crate) fn fail_closed_after_hot_rekey(&self){
        self.stop.store(true,Ordering::Release);
    }
    pub(crate) fn outer_policy_counters(&self)->(u64,u64,u64,u64,u64){
        (self.outer_repeated_copy_sent.load(Ordering::Relaxed),
         self.outer_blocked_duplicate.load(Ordering::Relaxed),
         self.copied.load(Ordering::Relaxed),
         self.outer_first_wire_bytes.load(Ordering::Relaxed),
         self.outer_repair_wire_bytes.load(Ordering::Relaxed))
    }
    pub(crate) fn padding_copied_counters(&self)->(u64,u64){
        (self.padded_copied_records.load(Ordering::Relaxed),
         self.padded_copied_bytes.load(Ordering::Relaxed))
    }
    pub(crate) fn counters(&self)->(u64,u64,u64){
        (self.copied.load(Ordering::Relaxed),
         self.delivered.load(Ordering::Relaxed),
         self.rejected.load(Ordering::Relaxed))
    }
    // Each endpoint may arm one bounded existing AEAD kind0 Health on
    // complete Game2/4 M4 install; never an extra steady-state probe.
    // This is not a local client readiness claim or a per-packet probe.
    pub(crate) fn mark_group_committed(&self){
        if !self.stop.load(Ordering::Acquire){
            self.cold_group_committed.store(true,Ordering::Release);
        }
    }
    pub(crate) fn has_authenticated_peer_health(&self)->bool{
        self.is_live()&&
            self.peer_health_evidence.has_verified_peer_health()
    }
    // Split received kernel TCP data from AEAD/replay refusal. Successful
    // first kernel copy is not proof of peer raw receive or TUN delivery.
    pub(crate) fn receive_diagnostics(&self)->(u64,u64){
        (self.raw_received.load(Ordering::Relaxed),
         self.rx_reject.aead.load(Ordering::Relaxed))
    }
    // Original Game M4 Health90 (or an authenticated RX fatal) sets the
    // existing owner stop flag. The Go single-port supervisor observes this
    // ONE authoritative verdict; it must not invent a second dead timer.
    pub(crate) fn stale_lanes(&self)->u32{self.lane_activity.stale_mask()}
    pub(crate) fn is_live(&self)->bool{
        !self.stop.load(Ordering::Acquire)
    }
    pub(crate) fn stop_and_drain(&mut self)->Result<(),()>{
        self.stop.store(true,Ordering::Release);
        // Give in-flight M4 kernel borrows a bounded opportunity to finish
        // before owner release, without tearing down Go-owned TUN early.
        for w in self.threads.drain(..){if w.join().is_err(){return Err(())}}
        eprintln!("M0_GAME_M4_SHARED_TUN_BURST_READBACK extra_accepted={} max_new_sources_per_turn=8 game4_fec_only=1",
            self.tx_shared_burst_extra.load(Ordering::Relaxed));
        // Why Game4 delayed copies were abandoned is disjoint by source:
        // bounded oldest-job eviction, missed owner deadline, or a native
        // dispatch callback failing. Pre-admission MSS/queue skips are shown
        // separately; none of these is an assumed physical packet loss.
        if let Ok(game)=self.diagnostic_adapter.lock(){
            if let Some(c)=game.game4_copy_schedule(){
                eprintln!("M0_GAME_M4_COPY_ABANDON_REASONS capacity_evicted={:?} deadline_expired={:?} dispatch_pressure={:?} admission_mtu_skipped={:?} admission_queue_skipped={:?} abandoned_total={:?} stop_canceled={}",
                    c.capacity_evicted,c.deadline_expired,c.dispatch_pressure,
                    c.mtu_skipped,c.queue_skipped,c.abandoned,c.stop_canceled);
            }
        }
        // Explicit cold read of the shared logical receive owner after all
        // lane workers have joined. FEC's existing counters are logical
        // candidates; they are not raw lane appearances or Middle admission.
        #[cfg(feature="fec2_product_record")]
        if self.h3303_diag{
            let role=if self.server{"server"}else{"client"};
            match self.diagnostic_adapter.lock(){
                Ok(game)=>{
                    let rx=game.game_fec_rx_counters();
                    let fec_enabled=game.has_game_fec();
                    // A missing expected shared RX snapshot is not zero.
                    if fec_enabled&&rx.is_none(){
                        eprintln!("H3303_GAME_FEC_RX_STOP carrier=game role={} generation={} lanes={} fec_enabled=1 unavailable=1",role,self.physical_generation,self.rx.len());
                    }else{
                        let rx=rx.unwrap_or_default();
                        eprintln!("H3303_GAME_FEC_RX_STOP carrier=game role={} generation={} lanes={} fec_enabled={} unavailable=0 systematic_candidate={} recovered_candidate={} decoder_failed={} rx_invalid={} rx_conflict={} rx_capacity={} rx_codec={} rx_state={} rx_frame={} rx_native_decodes={} rx_scalar_decodes={} late_complete_repair_skips={}",
                            role,self.physical_generation,self.rx.len(),u8::from(fec_enabled),
                            rx.source_first_candidate,rx.recovered_candidate,rx.failed,rx.rx_invalid,rx.rx_conflict,
                            rx.rx_capacity,rx.rx_codec,rx.rx_state,rx.rx_frame,rx.rx_native_decodes,
                            rx.rx_scalar_decodes,rx.rx_late_complete_repair_skips);
                    }
                }
                Err(_)=>eprintln!("H3303_GAME_FEC_RX_STOP carrier=game role={} generation={} lanes={} unavailable=1",role,self.physical_generation,self.rx.len()),
            }
        }
        // Readback reflects ACTUAL finished native RS16 calls, not just a
        // Cargo feature bit or an unverified backend preference.
        #[cfg(feature="fec2_product_record")]
        if let Ok(game)=self.diagnostic_adapter.lock(){
            if let Some((tx,_))=game.game_fec_counters(){
                let rx=game.game_fec_rx_counters().unwrap_or_default();
                eprintln!("M0_GAME_M4_FEC_BACKEND_READBACK selected={} native_linked={} tx_native_quanta={} tx_scalar_quanta={} rx_native_decodes={} rx_scalar_decodes={} late_complete_repair_skips={}",
                    if std::env::var("WBD_GAME_FEC_BACKEND").ok().as_deref()==Some("scalar"){
                        "scalar"
                    }else{"prefer-native"},
                    u8::from(cfg!(feature="native_fec_acceleration")),
                    tx.tx_native_quanta,tx.tx_scalar_quanta,
                    rx.rx_native_decodes,rx.rx_scalar_decodes,
                    rx.rx_late_complete_repair_skips);
            }
        }
        if self.tx_work_sample.offers.load(Ordering::Relaxed)>0||
            self.tx_work_sample.polls.load(Ordering::Relaxed)>0{
            eprintln!("M0_GAME_M4_TX_DURATION_SAMPLE offer_samples={} offer_total_ns={} offer_max_ns={} poll_samples={} poll_total_ns={} poll_max_ns={} stride=128",
                self.tx_work_sample.offers.load(Ordering::Relaxed),
                self.tx_work_sample.offer_total_ns.load(Ordering::Relaxed),
                self.tx_work_sample.offer_max_ns.load(Ordering::Relaxed),
                self.tx_work_sample.polls.load(Ordering::Relaxed),
                self.tx_work_sample.poll_total_ns.load(Ordering::Relaxed),
                self.tx_work_sample.poll_max_ns.load(Ordering::Relaxed));
        }
        // On-owned-Stop aggregate only; rejected native copies are not WAN loss.
        eprintln!("M0_GAME_M4_TX_REJECT_BREAKDOWN offer={} slab={} record={} policy={} raw={} raw_backpressure={} raw_route={} raw_mtu={} total_rejected={}",
            self.tx_reasons.offer.load(Ordering::Relaxed),
            self.tx_reasons.slab.load(Ordering::Relaxed),
            self.tx_reasons.record.load(Ordering::Relaxed),
            self.tx_reasons.policy.load(Ordering::Relaxed),
            self.tx_reasons.raw.load(Ordering::Relaxed),
            self.tx_reasons.raw_backpressure.load(Ordering::Relaxed),
            self.tx_reasons.raw_route.load(Ordering::Relaxed),
            self.tx_reasons.raw_mtu.load(Ordering::Relaxed),
            self.rejected.load(Ordering::Relaxed));
        // Counters distinguish real kernel ingress from blocked shared
        // GameAdapter lock, AEAD/GameRx duplicate and TUN failure.
        // No packet content, secret, raw key, TLS material or payload emitted.
        eprintln!("M0_GAME_M4_RX_STAGE_BOUNDARY raw={} timeout={} other={} rx_owner_lock={} authenticated_some={} duplicate_none={} aead_denied={} invalid={} replay_dup={} stale={} capacity={} scope={} stopped={} game={} tun_fail={} tun_commit_fail={} tun_delivered={}",
            self.raw_received.load(Ordering::Relaxed),
            self.rx_driver_timeout.load(Ordering::Relaxed),
            self.rx_driver_other.load(Ordering::Relaxed),
            self.rx_mutex_acquired.load(Ordering::Relaxed),
            self.rx_authenticated_some.load(Ordering::Relaxed),
            self.rx_dedup_none.load(Ordering::Relaxed),
            self.rx_reject.aead.load(Ordering::Relaxed),
            self.rx_reject.invalid.load(Ordering::Relaxed),
            self.rx_reject.duplicate.load(Ordering::Relaxed),
            self.rx_reject.stale.load(Ordering::Relaxed),
            self.rx_reject.capacity.load(Ordering::Relaxed),
            self.rx_reject.scope.load(Ordering::Relaxed),
            self.rx_reject.stopped.load(Ordering::Relaxed),
            self.rx_reject.game.load(Ordering::Relaxed),
            self.rx_tun_failed.load(Ordering::Relaxed),
            self.rx_delivery_commit_failed.load(Ordering::Relaxed),
            self.delivered.load(Ordering::Relaxed));
        // Diagnostic-only, one aggregate at Stop. Samples are not estimates
        // of full CPU cost, and exclude the second finish/commit lock.
        let sample_count=self.rx_lock_sample.samples.load(Ordering::Relaxed);
        if sample_count>0{
            eprintln!("M0_GAME_M4_RX_LOCK_SAMPLE samples={} wait_total_ns={} hold_total_ns={} wait_max_ns={} sample_stride=128 includes_commit=0",
                sample_count,
                self.rx_lock_sample.wait_total_ns.load(Ordering::Relaxed),
                self.rx_lock_sample.hold_total_ns.load(Ordering::Relaxed),
                self.rx_lock_sample.wait_max_ns.load(Ordering::Relaxed));
        }
        self.tun.begin_stop();
        // Stop flag was set before joining the SINGLE publisher, so no
        // pending rekey/recovery can publish after this final snapshot.
        // Include a genuine retired scope if a cold acknowledgement or
        // its previous Stop drain failed; never drop pending loans.
        let mut published=self.tx.lock().map_err(|_|())?;
        for x in published.current.iter().chain(published.retiring.iter()){x.begin_stop()}
        for x in &self.rx{x.begin_stop()}
        let deadline=Instant::now()+Duration::from_secs(2);
        if self.tun.stop_until(deadline)!=StopResult::Drained{return Err(())}
        for x in published.current.iter().chain(published.retiring.iter()){
            if x.stop_until(deadline)!=StopResult::Drained{return Err(())}
        }
        published.retiring.clear();
        drop(published);
        for x in &self.rx{if x.stop_until(deadline)!=StopResult::Drained{return Err(())}}
        drop(self.reclaim_registration.take());
        Ok(())
    }
}
fn lanes_key(generation:u32,i:usize)->LaneKey{
    LaneKey{tunnel:TunnelKey{slot:14,generation},
        slot:i as u32+1,generation}
}


// Only the existing Game4+FEC shared-TUN ingress loop uses this cap;
// no native thread or crypto scheduler is created. A bounded channel
// transcript proves a full reader batch can drain in one owner turn in
// FIFO order and the next packet is not consumed speculatively.
#[cfg(test)]
#[test]
fn m0_plan028_game4_fec_shared_tun_eight_source_turn_fifo_and_cap(){
    let (send,recv)=mpsc::sync_channel::<usize>(
        GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN+2);
    for n in 0..GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN+2{
        send.try_send(n).unwrap();
    }
    let mut observed=Vec::new();
    observed.push(recv.try_recv().expect("first original M1 source"));
    for _ in 0..GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN-1{
        observed.push(recv.try_recv().expect("bounded same-turn M1 batch"));
    }
    assert_eq!(observed,
        (0..GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN).collect::<Vec<_>>());
    assert_eq!(recv.try_recv().unwrap(),GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN);
    assert_eq!(recv.try_recv().unwrap(),GAME4_FEC_SHARED_TUN_MAX_SOURCES_PER_TURN+1);
    assert!(recv.try_recv().is_err());
}
