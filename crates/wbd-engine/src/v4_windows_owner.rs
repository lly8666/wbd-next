//! Windows-only developer-opt-in half of the *original* credential-checked
//! Go V4 -> Rust private owner handoff. NO Windows product network activation.
//! The caller must be the same-process original Go post-TLS callback; valid
//! cold248/WBGH bytes alone are NOT credentials or a kernel driver lease.
//! This module reuses the normal M1/M3 ProtectedScopedOwner, not fake crypto.
#![cfg(all(target_os="windows",feature="m0_v4_embedded_go"))]
use std::collections::{BTreeMap,BTreeSet,VecDeque};
use std::sync::{Arc,Mutex,OnceLock};
use std::time::Instant;
use crate::cold_v4::{UntrustedColdV4,COLD_V4_LEN};
#[cfg(feature="winxdp_native_trial")]
#[path = "v4_windows_cold_port.rs"]
mod cold_port;
#[path = "v4_windows_native_runtime.rs"]
mod native_runtime;
#[path = "v4_windows_game_owner.rs"]
mod game;
#[cfg(feature="fec2_product_record")]
#[path = "v4_windows_game_native_runtime.rs"]
mod game_native;
#[cfg(feature="fec2_product_record")]
#[path = "v4_windows_rust_auto.rs"]
mod auto_native;
#[cfg(feature="fec2_product_record")]
#[path = "v4_windows_fec2_owner.rs"]
mod fec2;
use crate::v4_protected_handoff::{GoFlow,PrivateGoV4Handoff,handoff_len_valid};
#[cfg(test)]
use crate::v4_protected_handoff::HANDOFF_V1_LEN;
#[path = "v4_windows_carrier.rs"]
mod carrier;
use crate::v4_owner_crypto::ProtectedScopedOwner;
use crate::memory::{Arena,FrozenRecord};
use crate::runtime::early_rx::EarlyAccepted;
use crate::runtime::{TxDispatch,RxPacket};
use crate::runtime::generation::LoanBatch;
use crate::runtime::batch::FirstSendTurn;
use wbd_types::{MonoNs,RecordPn};
use wbd_recovery::quality_window::{ReceiveWindows,WindowKey,QualityError,WireReport,
    SendWindowSampler,SendHistory,ClosedWindow,FirstSendStatus};
use wbd_recovery::outer_ack::{OuterAckIndex,SackRange32};
use wbd_types::buffer_contract::{UniqueSealable,FrozenRecordHandle};
use wbd_codec::path_budget::{FrameBudget,FrameBudgetInput,FecReservation};
use wbd_codec::link_fec_wire::{inspect_link,LinkMode,LinkView};
use wbd_codec::record_frame::FIXED_WIRE_OVERHEAD;
use wbd_recovery::{BudgetDirection,WireDirection,ReceiptConfig,ReceiptState,ReceiptRouteScope,ReceiptOpenFacts,ReceiptPage,ScopedAuthenticatedReceipt,GlobalRepairAllocator,GlobalRepairConfig,RepairBudgetConfig,RepairCandidate,GrantLease,GlobalReservationId,RepairSendResult,reserve_frozen_submission,complete_driver_prefix,DriverPrefixObservation,BatchSuffixEvidence,RxFeedbackState,RxFeedbackConfig,FeedbackDraft,FeedbackSendResult};

const OK:i32=0;
const INVALID:i32=1;
const UNKNOWN:i32=2;
const BAD_STAGE:i32=3;
const FULL:i32=4;
const STOP_INCOMPLETE:i32=5;
const MAX_SESSIONS:usize=32;
// Cold authenticated owner/lane registry bound; not pre-auth FakeTCP or decoy quota.
fn native_session_room(occupied:usize)->bool{occupied<MAX_SESSIONS}
// Genuine AEAD+unique-PN kind1 receives pending exact M2 route binding.
const MAX_AUTHENTICATED_KIND1:usize=32;
// Original M1 arena has 64 slots: hold at most 48 DATA shadows + one
// pending first-send while leaving room for RX and authentic control.
const MAX_M2_FROZEN:usize=24_576; // Normal/off independent snapshots only
const MAX_M2_FIXED_FROZEN:usize=1536; // preserve existing Fixed FEC arena-backed shadow and tests
// Source-observed Windows Netem300/600ms RTT step: startup low RTT samples
// shortened v3 H to 250ms, retiring ~all shadows BEFORE authentic feedback.
// Bound Normal-only protection to the original 600ms RTT bootstrap horizon;
// no blind PTO, no percentage increase, no retained fresh M1 slabs.
const WIN_NORMAL_M2_MIN_RETAIN_NS:u64=1_200_000_000;
const M2_HARD_EXPIRY_NS:u64=2_000_000_000;
const MAX_EARLY:u32=32;
const PH_PREPARED:u32=1;
const PH_ACTIVE:u32=2;
const PH_STOPPED:u32=3;
const PH_STOPPING:u32=4;
const ABI_V1:u32=1;
const HANDLE_KIND:u64=0x574Eu64; // not a generic public engine token
// Explicitly 0: even an authenticated native Rust owner without a trusted
// Windows M4 device and OS WFP/route readback has not APPLIED a product.
const PRODUCT_APPLIED:u32=0;

// The SAME original protected TLS lane and M1 FrozenRecord handles are
// authoritative. Fresh shadow admission is only after the synchronous real
// Npcap pcap_sendpacket return; TCP cumulative ACK cannot call this owner.
struct WindowsM2QueuedRepair {
    candidate:RepairCandidate<FrozenRecord>,
    lease:GrantLease,
    reservation_id:GlobalReservationId,
}
struct WindowsOriginalM2 {
    outer_repair_enabled:bool, // cold owner policy; no optional DATA repair for OFF
    shadow:ReceiptState<FrozenRecord>,
    outer_ack:OuterAckIndex, // untrusted hints retire optional shadow only
    pending:BTreeMap<RecordPn,FrozenRecord>,
    direction:BudgetDirection,
    route:ReceiptRouteScope,
    in_flight:Option<WindowsM2QueuedRepair>,
    ready_repairs:VecDeque<RepairCandidate<FrozenRecord>>, // 32 immutable handles, no extra ciphertext
    repair_retry_after_ns:Option<u64>, // one direction-wide paced deadline
    repair_burst_deferred:u64,
    reverse_authenticated_receipts:u64,
    repair_polls:u64,
    repair_preflight_stale:u64,
    repair_quota_rejected:u64,
    // Feedback comes ONLY from this original M3 opener's unique reverse PN.
    // At most one immutable original-M1 kind1 draft is awaiting real NPF send.
    feedback:RxFeedbackState,
    feedback_pending:Option<(Option<FeedbackDraft>,u64,bool)>,
    // Explicit N1 Normal client only; one negotiated session, one pending
    // suffix receipt, carried by the original authenticated Health draft.
    peer_pressure:Option<crate::v4_peer_pressure_link::PeerPressureLink>,
    peer_pressure_pending:Option<crate::v4_peer_pressure_link::PreparedPressure>,
    // Only four sender-announced Auto windows: no per-record report queue.
    quality_receive:ReceiveWindows,
    quality_due:VecDeque<(WindowKey,u64)>,
    quality_awaiting:Option<WindowKey>,
    // Original M3 PN allocator is the single authority for TX boundaries.
    // Only actual NPF outcomes enter F. No second controller/timer thread.
    quality_sender:Option<SendWindowSampler>,
    quality_history:SendHistory,
    quality_close_waiting:Option<ClosedWindow>,
    quality_signal_awaiting:Option<crate::v4_native_health::QualityWindowSignal>,
    quality_next_id:u64,
    quality_next_open_ns:u64,
    // Only native mode2 enables sampling; survives the Auto actor's take().
    auto_low_rate_mode:bool,
    quality_last_report_id:Option<u64>,
    quality_slow_due:VecDeque<(u64,wbd_recovery::quality_window::LossBounds)>,
    // Per-lane state, no thread/timer; TX Health deadline not yet activated.
    health:crate::v4_native_health::HealthClock,
    verified_peer_health:bool, // exact original Health hint, not generic authenticated activity
    health_rx_count:u64,health_quality_rx_count:u64,health_retire_rx_count:u64,
    health_rx_last_log_ns:Option<u64>,
    retire_notice_due:bool,retire_notice_inflight:bool,
    retire_notice_sent:bool,retire_notice_attempts:u8,
    // Same W168 mature source-only denominator as Linux Fixed; never a
    // Go carrier ACK or configuration-intent receipt.
    #[cfg(feature="fec2_product_record")]
    mature:Option<wbd_recovery::MatureFirstSend>,
    #[cfg(feature="fec2_product_record")]
    fec_copied_source:u64,
    #[cfg(feature="fec2_product_record")]
    fec_copied_parity:u64,
    #[cfg(feature="fec2_product_record")]
    fec_reverse_reports:u64,
    #[cfg(feature="fec2_product_record")]
    fec_positive_2s:u64,
    #[cfg(feature="fec2_product_record")]
    fec_covered_2s:u64,
    #[cfg(feature="fec2_product_record")]
    fec_censored:bool,
    // A temporary quality metadata shortage is interval UNKNOWN, never
    // a permanent dead session or a forged line-loss measurement.
    #[cfg(feature="fec2_product_record")]
    fec_last_capacity_at:Option<MonoNs>,
    // Same Linux M2 first-send 2s/8s and closed-block k histogram
    // exported to the one shared Go FecV2Step Auto policy. These are
    // CUMULATIVE, not fabricated success from TCP appearance ACK.
    #[cfg(feature="fec2_product_record")]
    auto_quality:[u64;30],
    // The native revision-local MatureFirstSend resets on a real profile
    // change. Keep only genuinely M3-authenticated reverse reports
    // cumulative for Linux FecV2Step's monotone 8s delta projection.
    #[cfg(feature="fec2_product_record")]
    auto_reverse_base:u64,
}
// Exact Linux v3 half-sampled PN/generation selection and global bounded PPS.
// No RNG, time query or global mutex per business packet; now comes from M2.
fn win_v3_pps_permit(counter:&std::sync::atomic::AtomicU64,
    now:MonoNs,max_packets:u64)->bool {
    use std::sync::atomic::Ordering;
    let epoch=(now.0/1_000_000_000)&0xffff_ffff;
    counter.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|old|{
        let count=if (old>>32)==epoch {old&0xffff_ffff}else{0};
        (count<max_packets).then_some((epoch<<32)|(count+1))
    }).is_ok()
}
fn win_v3_sample(pn:u64,lane:wbd_types::LaneKey)->bool {
    let key=pn^((lane.tunnel.slot as u64)<<48)
        ^((lane.tunnel.generation as u64)<<32)
        ^((lane.slot as u64)<<16)^(lane.generation as u64);
    let mut x=key.wrapping_add(0x9e3779b97f4a7c15);
    x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);
    x^=x>>31;
    x&1==0
}
fn win_v3_admit_shadow(pn:u64,lane:wbd_types::LaneKey,now:MonoNs)->bool {
    static ADMISSIONS:std::sync::atomic::AtomicU64=
        std::sync::atomic::AtomicU64::new(0);
    win_v3_sample(pn,lane) && win_v3_pps_permit(&ADMISSIONS,now,32_768)
}
fn win_v3_send_pps_permit(now:MonoNs)->bool {
    static REPAIRS:std::sync::atomic::AtomicU64=
        std::sync::atomic::AtomicU64::new(0);
    win_v3_pps_permit(&REPAIRS,now,8_192)
}
/// Rust-Auto desired vs genuine M2-verified Applied, read-only cold C ABI.
#[cfg(feature="fec2_product_record")]
#[repr(C)]
pub struct WbdWindowsRustAutoStateV1{
    pub version:u32,pub size:u32,
    pub requested_revision:u64,pub applied_revision:u64,
    pub profile:u32,pub applied:u32,
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v9_rust_auto_state(
    handle:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    out:*mut WbdWindowsRustAutoStateV1,size:u32,
)->i32{
    if out.is_null()||size!=std::mem::size_of::<WbdWindowsRustAutoStateV1>() as u32{
        return INVALID
    }
    let Some(epoch)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(registry)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=registry.entries.get(&handle)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    if !v3_ready(&e,epoch,luid,ifindex)||!e.feature7||
        e.game_group.is_some(){return BAD_STAGE}
    let Some(actor)=e.auto_actor.as_ref()else{return BAD_STAGE};
    // Applied is the locally installed real FixedStream revision/profile,
    // independent of sampled Quality or the now-retired per-record Receipt.
    let valid=e.fec2_tx.as_ref().is_some_and(|tx|
        tx.revision().0==actor.revision()&&
        tx.profile_index()==actor.profile());
    let requested_revision=actor.revision();
    unsafe{out.write(WbdWindowsRustAutoStateV1{
        version:1,size,requested_revision,
        applied_revision:if valid{requested_revision}else{0},
        profile:u32::from(actor.profile()),applied:u32::from(valid),
    })};
    OK
}

// Authenticated cold original-Go TLS / scoped M4 device health policy.
// A config write never claims network/GUI Applied. The effective readback
// comes from the same native Rust HealthClock the TX worker really uses.
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWinHealthPolicyV1{
    pub version:u32,pub size:u32,
    pub interval_seconds:u32,pub dead_seconds:u32,
    pub dormant_seconds:u32,pub configured:u32,
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v9_native_health_config(
    handle:u64,epoch_ptr:*const u8,epoch_len:usize,
    luid:u64,ifindex:u32,ptr:*const WbdWinHealthPolicyV1,
)->i32{
    if ptr.is_null(){return INVALID}
    let c=unsafe{*ptr};
    if c.version!=1||c.size as usize!=std::mem::size_of::<WbdWinHealthPolicyV1>()||
        c.configured!=0{return INVALID}
    let Some(epoch)=v3_epoch(epoch_ptr,epoch_len)else{return INVALID};
    let interval=u64::from(c.interval_seconds).saturating_mul(1_000_000_000);
    let dead=u64::from(c.dead_seconds).saturating_mul(1_000_000_000);
    let dormant=(c.dormant_seconds>0).then_some(
        u64::from(c.dormant_seconds).saturating_mul(1_000_000_000));
    let Some(policy)=crate::v4_native_health::HealthPolicy::new(
        interval,dead,dormant)else{return INVALID};
    if native_runtime::active_owner(handle){return BAD_STAGE}
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&handle)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if !v3_ready(&e,epoch,luid,ifindex)||
        e.role_server||e.game_group.is_some(){return BAD_STAGE}
    let Some(m)=e.m2.as_mut()else{return BAD_STAGE};
    if m.shadow.outstanding()>0||m.in_flight.is_some()||
        m.feedback_pending.is_some(){return BAD_STAGE}
    m.health=crate::v4_native_health::HealthClock::new(policy,m2_clock().0);
    m.verified_peer_health=false;
    OK
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v9_native_health_effective(
    handle:u64,epoch_ptr:*const u8,epoch_len:usize,
    luid:u64,ifindex:u32,out:*mut WbdWinHealthPolicyV1,
)->i32{
    if out.is_null(){return INVALID}
    let Some(epoch)=v3_epoch(epoch_ptr,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&handle)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    if !v3_ready(&e,epoch,luid,ifindex)||
        e.role_server||e.game_group.is_some(){return BAD_STAGE}
    let Some(m)=e.m2.as_ref()else{return BAD_STAGE};
    let p=m.health.policy();
    unsafe{out.write(WbdWinHealthPolicyV1{
        version:1,size:std::mem::size_of::<WbdWinHealthPolicyV1>() as u32,
        interval_seconds:(p.interval_ns()/1_000_000_000) as u32,
        dead_seconds:(p.dead_ns()/1_000_000_000) as u32,
        dormant_seconds:p.dormant_ns().map_or(0,|v|(v/1_000_000_000) as u32),
        configured:1,
    })};
    OK
}
fn m2_clock()->MonoNs{
    static START:OnceLock<Instant>=OnceLock::new();
    let elapsed=START.get_or_init(Instant::now).elapsed().as_nanos();
    MonoNs(elapsed.min(u128::from(u64::MAX)) as u64)
}
fn m2_global()->&'static Mutex<GlobalRepairAllocator>{
    static GLOBAL:OnceLock<Mutex<GlobalRepairAllocator>>=OnceLock::new();
    GLOBAL.get_or_init(||Mutex::new(GlobalRepairAllocator::new(
        GlobalRepairConfig{
            // Absolute safety caps above 9% v3 credit for simultaneous
            // 500Mbps outer C2S + S2C; v3 share and actual first-send
            // receipt remain the authoritative *lower* ceilings.
            max_bytes_per_epoch:14_000_000,max_directions:32,
            max_grant_bytes:262_144,max_grant_lifetime_ns:50_000_000,
            max_pending:256,max_pending_bytes:524_288,
        },MonoNs(0)).expect("bounded M2 process allocator")))
}
fn m2_repair_frame_budget(path_mtu:u16,path_mtu_is_outer:bool,offset:usize)->RepairBudgetConfig{
    // The repair ledger charges the actual Ethernet frame (ciphertext + 54 or 74).
    // V5 binds a complete IP MTU, so only the Ethernet header is added here.
    // The older v4 inner-budget API retains its existing conversion.
    RepairBudgetConfig{
        outer_mtu:u64::from(path_mtu)+if path_mtu_is_outer{carrier::L2 as u64}else{offset as u64},
        max_repair_bytes_per_epoch:7_000_000,max_pending_reservations:256,
        max_pending_bytes:524_288,io_timeout_ns:100_000_000,
    }
}
fn m2_arm_entry(e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32)->Result<(),i32>{
    if !v3_ready(e,epoch,luid,ifindex)||e.m2.is_some()||e.game_budget.is_some() {
        return Err(BAD_STAGE)
    }
    let (lane,protected_epoch)=e.owner.normal_firstsend_identity().ok_or(BAD_STAGE)?;
    if protected_epoch!=epoch{return Err(INVALID)}
    let outbound=if e.role_server{WireDirection::ServerToClient}
        else{WireDirection::ClientToServer};
    let direction=BudgetDirection{tunnel:lane.tunnel,direction:outbound};
    let all=(RecordPn(0),RecordPn(u64::MAX));
    let route=ReceiptRouteScope::checked(lane,lane,outbound,epoch,all,all)
        .map_err(|_|INVALID)?;
    // Windows original Go/Npcap M2 uses W168's *same opportunistic-v3*
    // policy, not pre-freeze PTO/RACK blind two-repair retries. The verified
    // original sender holds at most 24,576 separately charged immutable snapshots.
    let mut shadow=ReceiptState::new(lane,ReceiptConfig{
        max_shadow_entries:if e.feature7{MAX_M2_FIXED_FROZEN}else{MAX_M2_FROZEN},
        pto_ns:810_000_000,
        reorder_window_ns:20_000_000,
    }).map_err(|_|INVALID)?;
    shadow.enable_adaptive_timing(600_000_000,50_000_000)
        .map_err(|_|BAD_STAGE)?;
    shadow.enable_opportunistic_v3().map_err(|_|BAD_STAGE)?;
    let initial_seq=e.owner.next_original_record_seq().ok_or(BAD_STAGE)?;
    let outer_ack=OuterAckIndex::new(lane,epoch,initial_seq,
        if e.feature7{MAX_M2_FIXED_FROZEN}else{MAX_M2_FROZEN})
        .map_err(|_|BAD_STAGE)?;
    let reverse=if e.role_server{WireDirection::ClientToServer}
        else{WireDirection::ServerToClient};
    let quality_receive=ReceiveWindows::new(lane,epoch,reverse);
    let quality_history=SendHistory::new(lane,epoch,outbound);
    let feedback=RxFeedbackState::new(RxFeedbackConfig{
        max_retained_pages:1024,max_pages_per_report:8,
        retention_ns:2_000_000_000,srtt_ns:600_000_000,
    }).map_err(|_|INVALID)?;
    let now=m2_clock();
    let mut g=m2_global().lock().map_err(|_|BAD_STAGE)?;
    g.register(direction,m2_repair_frame_budget(e.path_mtu,e.path_mtu_is_outer,carrier::record_offset(&e.flow)),now)
        .map_err(|_|BAD_STAGE)?;
    if g.enable_opportunistic_v3(direction).is_err() ||
        g.bind_receipt_route(direction,route,now).is_err(){
        let _=g.retire_tunnel(lane.tunnel,now);
        return Err(BAD_STAGE)
    }
    #[cfg(feature="fec2_product_record")]
    let mature=if e.feature7 {
        Some(wbd_recovery::MatureFirstSend::new(
            route,wbd_recovery::MaturityConfig{max_live_data:524_288},now
        ).map_err(|_|BAD_STAGE)?)
    }else{None};
    #[cfg(feature="fec2_product_record")]
    if e.feature7 {
        let budget=normal_off_windows_budget(e)?;
        // Exactly the Linux frozen M1 source grouping / staged-parity owner.
        // Fixed6 equals Linux W168 Maximum profile 6; same class grouping,
        // k<=16, r<=20, no alternative Windows FEC scheduler.
        e.fec2_tx=Some(crate::v4_fixed_stream::FixedStream::new(
            6,1,budget.record_payload_mtu
        ).ok_or(BAD_STAGE)?);
    }
    e.m2=Some(WindowsOriginalM2{
        outer_repair_enabled:true,
        shadow,outer_ack,pending:BTreeMap::new(),direction,route,in_flight:None,
        ready_repairs:VecDeque::with_capacity(32),
        reverse_authenticated_receipts:0,repair_polls:0,
        repair_preflight_stale:0,repair_quota_rejected:0,
        repair_retry_after_ns:None,repair_burst_deferred:0,
        feedback,feedback_pending:None,peer_pressure:None,peer_pressure_pending:None,
        quality_receive,quality_due:VecDeque::with_capacity(4),
        quality_awaiting:None,
        quality_sender:None,quality_history,quality_close_waiting:None,
        quality_signal_awaiting:None,quality_next_id:0,quality_next_open_ns:0,
        auto_low_rate_mode:false,
        quality_last_report_id:None,
        quality_slow_due:VecDeque::with_capacity(16),
        health:crate::v4_native_health::HealthClock::new(
            crate::v4_native_health::HealthPolicy::default_connected(),now.0),
        verified_peer_health:false,
        health_rx_count:0,health_quality_rx_count:0,health_retire_rx_count:0,health_rx_last_log_ns:None,
        retire_notice_due:false,retire_notice_inflight:false,
        retire_notice_sent:false,retire_notice_attempts:0,
        #[cfg(feature="fec2_product_record")]
        mature,
        #[cfg(feature="fec2_product_record")]
        fec_copied_source:0,
        #[cfg(feature="fec2_product_record")]
        fec_copied_parity:0,
        #[cfg(feature="fec2_product_record")]
        fec_reverse_reports:0,
        #[cfg(feature="fec2_product_record")]
        fec_positive_2s:0,
        #[cfg(feature="fec2_product_record")]
        fec_covered_2s:0,
        #[cfg(feature="fec2_product_record")]
        fec_censored:false,
        #[cfg(feature="fec2_product_record")]
        fec_last_capacity_at:None,
        #[cfg(feature="fec2_product_record")]
        auto_quality:[0;30],
        #[cfg(feature="fec2_product_record")]
        auto_reverse_base:0,
    });
    Ok(())
}
// Same authenticated owner, old-generation scoped; cold-only configuration.
fn m2_set_outer_repair_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,enabled:bool)->Result<(),i32>{
    if !v3_ready(e,epoch,luid,ifindex)||e.role_server||
        e.game_group.is_some(){return Err(BAD_STAGE)}
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    if m.shadow.outstanding()>0||!m.pending.is_empty()||
        m.in_flight.is_some()||!m.ready_repairs.is_empty()||
        m.feedback_pending.is_some(){return Err(BAD_STAGE)}
    m.outer_repair_enabled=enabled;
    Ok(())
}
// Only the four announced RX windows can become mature low-rate summaries.
// Expiry and missing sender CLOSE stay UNKNOWN, never fabricated zero loss.
fn win_mature_quality_due(m:&mut WindowsOriginalM2,now:MonoNs)
    ->Option<(WindowKey,WireReport)>{
    while let Some(&(key,due))=m.quality_due.front(){
        if now.0<due{return None}
        match m.quality_receive.report_wire(key,now){
            Ok(report)=>return Some((key,report)),
            Err(QualityError::NotMature)=>return None,
            Err(_)=>{m.quality_due.pop_front();},
        }
    }
    None
}
// S865 original TLS-bound Windows reverse feedback: one bounded M3-unique
// receipt draft. No TCP-appearance ACK, untrusted carrier, or replayed PN
// may create a bit in this original-Go M2 receive bitmap.
fn m2_next_feedback_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,out:&mut [u8]
)->Result<Option<(usize,u32,u64)>,i32>{
    if !v3_ready(e,epoch,luid,ifindex){return Err(INVALID)}
    let now=m2_clock();
    // Only Normal Auto sends low-rate loss windows. Fixed/off still
    // carry authenticated Health, but never bootstrap a quality cycle.
    let auto=e.feature7&&e.m2.as_ref().is_some_and(|m|m.auto_low_rate_mode)
        &&e.game_group.is_none();
    let next_pn=e.owner.next_original_record_pn().ok_or(BAD_STAGE)?;
    let (draft,health_due,quality,signal,retire)={
        let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
        if m.feedback_pending.is_some(){return Ok(None)}
        let retire=m.retire_notice_due;
        let signal=if retire{None}else if auto{
            if let Some(window)=m.quality_close_waiting {
                Some(crate::v4_native_health::QualityWindowSignal{
                    kind:crate::v4_native_health::QualitySignalKind::Close,
                    id:window.key.id,first:window.key.first.0,last:window.key.last.0,
                    first_sent:window.first_sent,complete:window.complete,
                    capacity_limited:window.capacity_limited,
                })
            }else if m.quality_sender.as_ref().is_some_and(|s|
                (next_pn>s.key().last.0 ||
                    (s.timed_close_due(now)&&next_pn>s.key().first.0)) &&
                m.pending.range(s.key().first..=s.key().last).next().is_none()){
                let last=next_pn.checked_sub(1).ok_or(BAD_STAGE)?
                    .min(m.quality_sender.as_ref().ok_or(BAD_STAGE)?.key().last.0);
                let closed=m.quality_sender.as_mut().ok_or(BAD_STAGE)?
                    .close_prefix(now,RecordPn(last)).map_err(|_|BAD_STAGE)?;
                m.quality_sender=None;
                m.quality_close_waiting=Some(closed);
                Some(crate::v4_native_health::QualityWindowSignal{
                    kind:crate::v4_native_health::QualitySignalKind::Close,
                    id:closed.key.id,first:closed.key.first.0,
                    last:closed.key.last.0,first_sent:closed.first_sent,
                    complete:closed.complete,capacity_limited:closed.capacity_limited,
                })
            }else if m.quality_sender.is_none() &&
                auto &&
                now.0>=m.quality_next_open_ns{
                let first=next_pn.checked_add(1).ok_or(BAD_STAGE)?;
                let last=first.checked_add(1023).ok_or(BAD_STAGE)?;
                let id=m.quality_next_id.checked_add(1).ok_or(BAD_STAGE)?;
                let key=WindowKey{lane:m.route.outbound_lane(),
                    epoch:e.authenticated_epoch,direction:m.route.outbound_direction(),
                    id,first:RecordPn(first),last:RecordPn(last)};
                m.quality_sender=Some(SendWindowSampler::new(key,now)
                    .map_err(|_|BAD_STAGE)?);
                m.quality_history.begin_sample(key);
                m.quality_next_id=id;
                Some(crate::v4_native_health::QualityWindowSignal{
                    kind:crate::v4_native_health::QualitySignalKind::Start,
                    id,first,last,first_sent:0,complete:false,capacity_limited:false,
                })
            }else{None}
        }else{None};
        let quality=if retire||signal.is_some(){None}else{win_mature_quality_due(m,now)};
        // Auto explicitly disables old bitmap draft generation; other
        // modes temporarily retain their existing unmodified repair path.
        let draft:Option<FeedbackDraft>=None;
        let health_due=m.health.tx_due(now.0);
        let negotiation_due=m.peer_pressure.as_ref().is_some_and(|link|
            link.negotiation_due(u64::from(e.generation),now.0));
        if !retire&&draft.is_none()&&!health_due&&quality.is_none()&&signal.is_none()&&!negotiation_due{
            return Ok(None)
        }
        (draft,health_due,quality,signal,retire)
    };
    // First HELLO uses an ordinary due Health. A matched authenticated
    // response may request one independent control opportunity; retain
    // retire/Auto signal/quality precedence and do not reset Health on it.
    let scope_gen=u64::from(e.generation);
    let mut pressure=if !retire&&signal.is_none()&&quality.is_none(){
        e.m2.as_mut().and_then(|m|m.peer_pressure.as_mut()).and_then(|link|{
            if health_due{link.next_health_suffix(scope_gen,now.0)}
            else{link.prepare_negotiation_response(scope_gen,now.0)}
        })
    }else{None};
    if !retire&&!health_due&&quality.is_none()&&signal.is_none()&&pressure.is_none(){return Ok(None)}
    let mut pressure_encoded=false;
    let prepared=(||->Result<(usize,u32,u64),i32>{
        // PLAN027: only sparse Quality or authenticated Health controls.
        // Fixed/off must never send per-record bitmap Receipts.
        let budget=normal_off_windows_budget(e)?;
        let tlv=if retire{
            let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
            crate::v4_native_health::encode_authenticated_retire_live(
                m.health.local_idle_ns(now.0),budget.record_payload_mtu
            ).map_err(|_|INVALID)?
        }else if let Some(signal)=signal{
            let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
            crate::v4_native_health::encode_authenticated_low_rate_signal_live(
                m.health.local_idle_ns(now.0),signal,budget.record_payload_mtu
            ).map_err(|_|INVALID)?
        }else if let Some((_,report))=quality.as_ref(){
            let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
            crate::v4_native_health::encode_authenticated_low_rate_quality_live(
                m.health.local_idle_ns(now.0),report,budget.record_payload_mtu
            ).map_err(|_|INVALID)?
        }else if health_due||pressure.is_some(){
            let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
            let idle=m.health.local_idle_ns(now.0);
            // Optional negotiation may not consume space required by the
            // original Health. On any encoding failure, send it unchanged.
            let with_pressure=pressure.as_ref().and_then(|pending|{
                crate::v4_native_health::encode_authenticated_health_with_suffix_live(
                    idle,None,None,budget.record_payload_mtu,Some(pending.suffix())).ok()
            });
            if let Some(body)=with_pressure{pressure_encoded=true;body}else{
                if !health_due{return Err(FULL)} // optional response did not fit; no extra Health
                crate::v4_native_health::encode_authenticated_health_live(
                    idle,None,None,budget.record_payload_mtu).map_err(|_|INVALID)?
            }
        }else{
            return Err(BAD_STAGE) // no Receipt-only control fallback
        };
        // Preflight the *actual encoded receipt* against the caller's
        // C ABI output BEFORE spending an AEAD PN and original TCP sequence.
        // A short buffer is backpressure, not a silently emitted control:
        // returning Ok(None) after seal would strand exactly one ciphertext
        // length in Rust's stream while Go's sendNext stayed unchanged.
        let needed=tlv.len().checked_add(FIXED_WIRE_OVERHEAD).ok_or(FULL)?;
        if needed>out.len(){return Err(FULL)}
        let slab=e.arena.allocate().map_err(|_|FULL)?;
        let (pn,seq,used)=e.owner.seal_original_authenticated_receipt(
            slab,&tlv,budget,15,now
        ).map_err(|_|BAD_STAGE)?;
        let storage=std::mem::take(&mut e.tx_scratch);
        let batch=match e.owner.drain_tx(now,storage){
            Ok(batch)=>batch,
            Err((_,storage))=>{
                e.tx_scratch=storage;
                return Err(BAD_STAGE)
            },
        };
        let read=(||{
            let ready=e.owner.checked_tx_ready(&batch).map_err(|_|BAD_STAGE)?;
            if ready.len()!=1 || ready[0].record.bytes().len()!=used ||
                ready[0].record.metadata().pn!=RecordPn(pn) ||
                ready[0].record.metadata().seq.0 as u32!=seq {
                return Err(BAD_STAGE)
            }
            // Should be impossible after preflight. Never demote a
            // post-seal inconsistency to optional/no-feedback (FULL):
            // the Rust PN/sequence has already advanced and Go must Stop.
            if used!=needed || used>out.len(){return Err(BAD_STAGE)}
            out[..used].copy_from_slice(ready[0].record.bytes());
            Ok((used,seq,pn))
        })();
        e.tx_scratch=batch.recycle();
        read
    })();
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    if !pressure_encoded||prepared.is_err(){
        if let (Some(link),Some(pending))=(m.peer_pressure.as_mut(),pressure.take()){
            let _=link.on_send_result(scope_gen,pending,false,now.0);
        }
    }
    match prepared{
        Ok((n,seq,pn))=>{
            m.peer_pressure_pending=pressure;
            if retire{m.retire_notice_inflight=true;m.retire_notice_due=false;}
            m.quality_awaiting=quality.map(|(key,_)|key);
            m.quality_signal_awaiting=signal;
            m.feedback_pending=Some((draft,pn,retire||health_due||
                m.quality_awaiting.is_some()||signal.is_some()));
            Ok(Some((n,seq,pn)))
        },
        Err(err)=>{
            if retire{
                m.retire_notice_due=false;
                m.retire_notice_attempts=m.retire_notice_attempts.saturating_add(1);
            }
            // No NPF syscall accepted this draft: restore dirty coverage.
            if let Some(draft)=draft.as_ref(){
                let _=m.feedback.on_send_result(
                    draft,FeedbackSendResult::NotSent,now
                );
            }
            if signal.is_some_and(|s|
                s.kind==crate::v4_native_health::QualitySignalKind::Start){
                m.quality_sender=None; // no accepted START, next attempt rekeys PN
            }
            if health_due{m.health.on_health_send_result(now.0,false)}
            if err==FULL{Ok(None)}else{Err(err)}
        },
    }
}
fn m2_finish_feedback_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,pn:u64,npcap_sent:u32
)->Result<(),i32>{
    if !v3_ready(e,epoch,luid,ifindex)||npcap_sent>1{return Err(INVALID)}
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    let Some((_,expected,_))=m.feedback_pending.as_ref()
        else{return Err(BAD_STAGE)};
    if *expected!=pn{return Err(INVALID)}
    let (draft,_,has_health)=m.feedback_pending.take().ok_or(BAD_STAGE)?;
    let now=m2_clock();
    if let (Some(link),Some(pending))=(m.peer_pressure.as_mut(),m.peer_pressure_pending.take()){
        let _=link.on_send_result(u64::from(e.generation),pending,npcap_sent==1,now.0);
    }
    if m.retire_notice_inflight{
        m.retire_notice_inflight=false;
        m.retire_notice_attempts=m.retire_notice_attempts.saturating_add(1);
        m.retire_notice_sent=npcap_sent==1;
    }
    if let Some(signal)=m.quality_signal_awaiting.take(){
        match signal.kind{
            crate::v4_native_health::QualitySignalKind::Start=>{
                if npcap_sent==1{
                    if let Some(sampler)=m.quality_sender.as_mut(){
                        sampler.on_start_send_result(true);
                    }
                }else{m.quality_sender=None;}
            }
            crate::v4_native_health::QualitySignalKind::Close=>{
                if npcap_sent==1{
                    let closed=m.quality_close_waiting.take().ok_or(BAD_STAGE)?;
                    m.quality_history.close(closed).map_err(|_|BAD_STAGE)?;
                    m.quality_next_open_ns=now.0.saturating_add(1_500_000_000);
                }
                // Failed CLOSE retains the exact closed F for later retry.
            }
        }
    }
    if let Some(key)=m.quality_awaiting.take(){
        if npcap_sent==1&&m.quality_due.front().is_some_and(|(k,_)|*k==key){
            m.quality_due.pop_front();
        }
    }
    if let Some(draft)=draft.as_ref(){
        m.feedback.on_send_result(draft,if npcap_sent==1{
            FeedbackSendResult::Accepted
        }else{FeedbackSendResult::NotSent},now).map_err(|_|BAD_STAGE)?;
    }
    if has_health{m.health.on_health_send_result(now.0,npcap_sent==1)}
    Ok(())
}
fn m2_kernel_firstsend_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,pn:u64,seq:u32,wire_len:usize,sent:u32,
)->Result<u32,i32>{
    // 2 is explicit unknown driver completion, not definitely NotSent:
    // burn the original PN without fabricating peer delivery or fresh F.
    if !v3_ready(e,epoch,luid,ifindex)||sent>2{return Err(INVALID)}
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    let key=RecordPn(pn);
    let row=m.pending.get(&key).ok_or(INVALID)?;
    if row.metadata().pn!=key||row.metadata().seq.0 as u32!=seq
        ||row.bytes().len()!=wire_len {return Err(INVALID)}
    let frozen=m.pending.remove(&key).ok_or(INVALID)?;
    if sent==1 && m.outer_repair_enabled{
        // Optional index contention or capacity never blocks fresh data.
        let _=m.outer_ack.on_definitely_sent(key,
            frozen.metadata().seq.0,wire_len as u32,m2_clock());
    }
    if m.auto_low_rate_mode || m.quality_sender.is_some() {
    if let Some(sampler)=m.quality_sender.as_mut(){
        let status=match sent{
            1=>FirstSendStatus::Accepted,
            0=>FirstSendStatus::DefinitelyNotSent,
            _=>FirstSendStatus::Uncertain,
        };
        sampler.on_first_send(key,status);
    }
    }
    // Retired per-record MatureFirstSend no longer receives DATA events.
    // Retain only the actual successful source count needed by diagnostics.
    #[cfg(feature="fec2_product_record")]
    if sent==1 && e.feature7{
        m.fec_copied_source=m.fec_copied_source.saturating_add(1);
    }
    if sent!=1{return Ok(m.shadow.outstanding() as u32)}
    // The caller's synchronous pcap_sendpacket success is a copied
    // kernel submission, NEVER proof of remote peer delivery.
    let now=m2_clock();
    let bytes=wire_len.checked_add(carrier::record_offset(&e.flow)).ok_or(INVALID)? as u64;
    if !m.outer_repair_enabled{return Ok(0)}
    let mut global=m2_global().lock().map_err(|_|BAD_STAGE)?;
    global.on_fresh_accepted(m.direction,bytes,now).map_err(|_|BAD_STAGE)?;
    // Every successful NPF submission counts as a first send. Repair
    // retention is optional under v3, not an ACK window or DATA credit.
    // Keep a bounded immutable shadow while there is room; once saturated,
    // release only the optional copy, never reject accepted fresh traffic.
    if e.feature7 {
        // Fixed/Auto still uses the historical 1536-slot original M1
        // contract. This Normal/off-only opportunity repair must not
        // silently change Fixed FEC protected regression semantics.
        if m.shadow.outstanding()<MAX_M2_FIXED_FROZEN {
            m.shadow.on_sent_adaptive(frozen,now).map_err(|_|BAD_STAGE)?;
        }
    }else if m.shadow.outstanding()<MAX_M2_FROZEN &&
        win_v3_admit_shadow(pn,m.route.outbound_lane(),now) {
        // Linux v3 exact frozen-record detached repair snapshot:
        // returned first-send M1 loan is never pinned through an RTT.
        // Candidate memory denial is optional and cannot fail fresh DATA.
        if let Some(snapshot)=frozen.try_v3_repair_snapshot(){
            let _=m.shadow.on_sent_adaptive_with_floor(
                snapshot,now,WIN_NORMAL_M2_MIN_RETAIN_NS);
        }
    }
    Ok(m.shadow.outstanding() as u32)
}
// Poll is owner-time-only; an actual repair remains byte-exact from its
// original M1 FrozenRecord and gets a GLOBAL process quota reservation BEFORE
// going to the Windows Npcap sink. No private Go 750ms reseal/retry timer.
// Successful return publishes one bounded repair candidate for Go to send;
// no candidate never fabricates a peer ACK or consumes a new AEAD PN.
// Only a checked current-lane/epoch outer appearance ACK hint. It is
// NOT proof of business delivery, authenticated Health or Auto loss.
fn m2_outer_ack_hint_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,ack32:u32,sacks:&[SackRange32]
)->Result<(),i32>{
    if !v3_ready(e,epoch,luid,ifindex){return Err(INVALID)}
    let (lane,scope_epoch)=e.owner.normal_firstsend_identity().ok_or(BAD_STAGE)?;
    if scope_epoch!=epoch{return Err(INVALID)}
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    if !m.outer_repair_enabled{return Ok(())}
    // Auto and Normal share authentic outer ACK/SACK gap feedback.
    let now=m2_clock();
    let Ok(result)=m.outer_ack.on_feedback(lane,epoch,ack32,sacks,
        now,20_000_000)else{return Ok(())};
    for pn in result.retired{let _=m.shadow.discard_outer_ack_hint(pn);}
    // Each new real ACK/SACK gap is handled once per owner turn. The shared
    // original-shadow cursor selects mature PNs, never newest-256 by cadence.
    if !result.gap_candidates.is_empty(){
        // Original first-send snapshots already have one 50% PN sample.
        // Do not independently halve genuine authenticated gaps again.
        for pn in result.gap_candidates{
            let _=m.shadow.on_outer_gap_hint(pn,now);
        }
    }
    Ok(())
}
fn m2_next_repair_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,out:&mut [u8],
)->Result<Option<(usize,u32,u64)>,i32>{
    if !v3_ready(e,epoch,luid,ifindex){return Err(INVALID)}
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    if m.in_flight.is_some(){return Err(BAD_STAGE)}
    if !m.outer_repair_enabled{return Ok(None)}
    let now=m2_clock();
    m.repair_polls+=1;
    if m.repair_retry_after_ns.is_some_and(|at|at>now.0){return Ok(None)}
    m.repair_retry_after_ns=None;
    // A single timer call supplies up to 32 ready candidates; Windows
    // previously threw away every one after the first. Preserve the bounded
    // turn and recheck authenticated positives just before driver send.
    if m.ready_repairs.is_empty(){
        m.ready_repairs.extend(m.shadow.on_timer(now).candidates);
    }
    while let Some(candidate)=m.ready_repairs.pop_front(){
        if !m.shadow.preflight(&candidate,now){
            m.repair_preflight_stale+=1;continue
        }
        if !win_v3_send_pps_permit(now){
            let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
            continue
        }
        let wire=candidate.frozen().bytes();
        if wire.len()>out.len()||wire.len()>2048 { 
            let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
            continue
        }
        let bytes=wire.len().checked_add(carrier::record_offset(&e.flow)).ok_or(INVALID)? as u64;
        let mut g=m2_global().lock().map_err(|_|BAD_STAGE)?;
        let lease=match g.grant(m.direction,bytes,40_000_000,now){
            Ok(v)=>v,
            Err(_)=>{
                m.repair_quota_rejected+=1;
                let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
                continue
            }
        };
        let submission=reserve_frozen_submission(
            &mut g,lease,m.route,&m.shadow,&candidate,bytes,now
        );
        let reservation_id=match submission {
            Ok(v) if v.driver.metadata==candidate.frozen().metadata()
                && v.driver.wire.as_ptr()==candidate.frozen().bytes().as_ptr() =>
                v.reservation_id,
            Err(wbd_recovery::GlobalRepairError::Local(
                wbd_recovery::BudgetError::BurstPaced))=>{
                let _=g.revoke(lease,now);
                // Temporarily paced, NOT permanently lost. Same immutable
                // candidate stays at the head until its 20ms hard deadline.
                m.repair_burst_deferred=m.repair_burst_deferred.saturating_add(1);
                m.repair_retry_after_ns=Some(now.0.saturating_add(5_000_000));
                m.ready_repairs.push_front(candidate);
                return Ok(None)
            }
            _=>{
                let _=g.revoke(lease,now);
                let _=m.shadow.on_send_result(&candidate,RepairSendResult::NotSent,now);
                continue
            }
        };
        let n=wire.len();
        let seq=candidate.frozen().metadata().seq.0 as u32;
        let pn=candidate.pn().0;
        // Only a byte-for-byte copy into the Go carrier writer: original M1
        // frozen ciphertext itself stays pinned through actual kernel send.
        out[..n].copy_from_slice(wire);
        m.in_flight=Some(WindowsM2QueuedRepair{
            candidate,lease,reservation_id
        });
        return Ok(Some((n,seq,pn)));
    }
    Ok(None)
}
fn m2_complete_repair_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,pn:u64,sent:u32
)->Result<u32,i32>{
    if !v3_ready(e,epoch,luid,ifindex)||sent>2{return Err(INVALID)}
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    let held=m.in_flight.take().ok_or(BAD_STAGE)?;
    if held.candidate.pn()!=RecordPn(pn){
        m.in_flight=Some(held);return Err(INVALID)
    }
    let now=m2_clock();
    let observation=DriverPrefixObservation::checked(
        1,usize::from(sent==1),if sent==1{None}else{Some(0)},
        BatchSuffixEvidence::Unproven
    ).map_err(|_|BAD_STAGE)?;
    let mut g=m2_global().lock().map_err(|_|BAD_STAGE)?;
    let settled=complete_driver_prefix(
        &mut g,&[(held.reservation_id,m.route)],observation,now
    );
    let status=match settled{
        Ok(v)=>v.shadow_result(0).unwrap_or(RepairSendResult::Uncertain),
        Err(_)=>RepairSendResult::Uncertain,
    };
    // If a real authenticated reverse ACK arrived between polls, the
    // candidate is now stale and must never resurrect a retired shadow.
    let _=m.shadow.on_send_result(&held.candidate,status,now);
    let _=g.revoke(held.lease,now);
    #[cfg(feature="fec2_product_record")]
    if m.auto_low_rate_mode&&status!=RepairSendResult::NotSent{
        m.quality_history.note_possible_repair(RecordPn(pn));
    }
    Ok(m.shadow.outstanding() as u32)
}
fn m2_authenticated_kind1_entry(e:&mut Entry,reverse_pn:u64,
    control:&crate::v4_native_health::AuthenticatedControl,
)->Result<u32,i32>{
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    // Fail atomically: even a valid replay-unique legacy Receipt mixed
    // with Health or Quality must not refresh peer liveness, grade a
    // window, or retire a ciphertext shadow before being rejected.
    if control.receipt.is_some(){return Err(INVALID)}
    let now=m2_clock();
    // Never grant Fixed/off/Game an Auto-quality control side effect,
    // even when the encrypted control also contains a valid idle hint.
    if (control.low_rate_quality.is_some()||control.low_rate_signal.is_some())&&
        (!e.feature7||e.game_group.is_some()||!m.auto_low_rate_mode){
        return Err(INVALID)
    }
    // This exact old-generation retirement is admitted only by M3 AEAD
    // + replay-unique PN on the current bound epoch (never raw NPF ACK).
    // It is not an Auto quality sample or receipt bitmap.
    if control.peer_retire{
        m.health.on_authenticated_peer_retire(now.0);
    }else if let Some(idle)=control.peer_idle_ns{
        m.health.on_peer_idle_hint(now.0,idle);
        m.verified_peer_health=true;
    }else{m.health.on_authenticated_control(now.0)}
    #[cfg(feature="fec2_product_record")]
    if let Some(summary)=control.low_rate_quality{
        if m.auto_low_rate_mode &&
            !m.quality_last_report_id.is_some_and(|id|summary.id<=id){
            match m.quality_history.assess_wire_with_age(summary,now){
                Ok((bounds,age_ns))=>{
                    m.quality_last_report_id=Some(summary.id);
                    // Count only mature, matched samples. Potentially repaired
                    // source PN cannot masquerade as unambiguous first arrival.
                    let safe_positive=u64::from(bounds.first-bounds.upper);
                    let first=u64::from(bounds.first);
                    let missing=u64::from(bounds.lower);
                    let ambiguous=u64::from(bounds.upper-bounds.lower);
                    for (i,value) in [first,safe_positive,missing,ambiguous,0]
                        .into_iter().enumerate(){
                        m.auto_quality[i]=m.auto_quality[i].saturating_add(value);
                    }
                    m.auto_quality[10]=m.auto_quality[10].saturating_add(1);
                    m.auto_quality[12]=m.auto_quality[12].saturating_add(age_ns);
                    m.auto_quality[13]=m.auto_quality[13].saturating_add(1);
                    if m.quality_slow_due.len()==16{
                        m.quality_slow_due.pop_front();
                        m.auto_quality[11]=m.auto_quality[11].saturating_add(1);
                    }
                    m.quality_slow_due.push_back((
                        now.0.saturating_add(5_000_000_000),bounds
                    ));
                },
                // Unknown/expired contributes no valid sample, not a
                // fabricated host-capacity counter or zero loss.
                Err(_) => {},
            }
        }
    }
    if let Some(signal)=control.low_rate_signal{
        // Authenticated Normal Auto only, never a per-record Receipt.
        let inbound=if e.role_server{WireDirection::ClientToServer}
            else{WireDirection::ServerToClient};
        crate::v4_native_health::apply_authenticated_quality_signal(
            &mut m.quality_receive,m.route.outbound_lane(),e.authenticated_epoch,
            inbound,signal,now
        ).map_err(|_|INVALID)?;
        if signal.kind==crate::v4_native_health::QualitySignalKind::Close{
            let key=WindowKey{lane:m.route.outbound_lane(),
                epoch:e.authenticated_epoch,direction:inbound,id:signal.id,
                first:RecordPn(signal.first),last:RecordPn(signal.last)};
            if m.quality_due.len()==4{m.quality_due.pop_front();}
            m.quality_due.push_back((key,now.0.saturating_add(3_000_000_000)));
        }
    }
    // The original authenticated current Entry/replay gate has already
    // passed. An unknown/old/retiring scope cannot publish peer service.
    // The single latest report stays in the existing Entry owner lock.
    if !control.peer_retire&&control.peer_idle_ns.is_some(){
        if let (Some(link),Some(suffix))=(m.peer_pressure.as_mut(),control.peer_pressure_suffix.as_ref()){
            let _=link.observe_suffix(u64::from(e.generation),suffix,now.0);
        }
    }
    // Actual replay-unique authenticated control passed the existing
    // policy and parsing checks. Count only a real Health hint (including
    // accepted Quality coalescing), or separately an authenticated retire.
    let observed=if control.peer_retire{
        m.health_retire_rx_count=m.health_retire_rx_count.saturating_add(1);Some("retire")
    }else if control.peer_idle_ns.is_some(){
        m.health_rx_count=m.health_rx_count.saturating_add(1);
        if control.quality||control.low_rate_quality.is_some()||control.low_rate_signal.is_some(){
            m.health_quality_rx_count=m.health_quality_rx_count.saturating_add(1);Some("health_quality")
        }else{Some("health")}
    }else{None};
    if let Some(kind)=observed{
        if m.health_rx_last_log_ns.is_none_or(|at|now.0.saturating_sub(at)>=1_000_000_000){
            m.health_rx_last_log_ns=Some(now.0);
            eprintln!("H3285_HEALTH_RX carrier=normal generation={} mono_ms={} kind={} received={} quality_received={} retire_received={} source=authenticated_unique_control",
                e.generation,now.0/1_000_000,kind,m.health_rx_count,m.health_quality_rx_count,m.health_retire_rx_count);
        }
    }
    // No legacy Receipt enters this authenticated control path.
    Ok(0)
}
struct Entry {
    // Immutable, taken only from the original post-TLS private handoff.
    flow:GoFlow,
    generation:u32,
    phase:u32,
    role_server:bool,
    rx_boundary:u32,
    rx_unwrapped_high:u64, // original Go Detach boundary, serial wrap safe
    limit:u16,
    count:u32,
    bytes:u32,
    owner:ProtectedScopedOwner,
    arena:Arena,
    // Returned M1 loan containers are re-used across bounded records.
    // Packet ownership still lives in the original generation arena.
    tx_scratch:Vec<TxDispatch>,
    rx_scratch:Vec<RxPacket>,
    // Only the exact original Go TLS-derived M3 opener can append here.
    // This is a bounded M2 ingress staging lane, NOT an ACK or a repair grant.
    authenticated_kind1:VecDeque<(u64,wbd_codec::Receipt)>,
    m2:Option<WindowsOriginalM2>,
    authenticated_epoch:[u8;16],
    peer_mss:u16,
    peer_mss_advertised:bool,
    record_wire_limit:usize,
    // v5 holds configured OUTER full IP MTU. The original v4 ABI still
    // stores the pre-Apply inner Wintun MTU for legacy callers.
    path_mtu:u16,
    path_mtu_is_outer:bool,
    // Some(fec) only for a V5 Game bind. Legacy V4 remains unchanged.
    game_budget:Option<bool>,
    device:Option<ScopedWindowsWintunIdentity>,
    feature7:bool,
    #[cfg(feature="fec2_product_record")]
    fec2_tx:Option<crate::v4_fixed_stream::FixedStream>,
    #[cfg(feature="fec2_product_record")]
    auto_actor:Option<auto_native::NativeAutoActor>,
    game_cold:Option<UntrustedColdV4>,
    game_group:Option<u64>,
    #[cfg(feature="fec2_product_record")]
    fec2_rx:Option<crate::v4_fec2_live_rx::Fec2LiveRx>,
}
// An original-Go-verified WintunReservation.Hold on the actual native OS
// adapter is REQUIRED before this private record can be created. This C ABI
// cannot itself open or validate a Wintun and does NOT grant OS Apply.
#[derive(Clone,Copy)]
struct ScopedWindowsWintunIdentity {
    luid:u64,ifindex:u32,quiesced:bool,
}
#[derive(Default)]
struct Registry {
    generation:u32,
    entries:BTreeMap<u64,Arc<Mutex<Entry>>>,
    game_groups:BTreeMap<u64,Arc<Mutex<game::WinGameGroup>>>,
}
static REGISTRY:OnceLock<Mutex<Registry>>=OnceLock::new();
fn registry()->&'static Mutex<Registry>{
    REGISTRY.get_or_init(||Mutex::new(Registry{generation:1,entries:BTreeMap::new(),game_groups:BTreeMap::new()}))
}
fn allocate(r:&mut Registry, cold:&[u8],command:&[u8],server:bool)->Result<u64,i32>{
    if !native_session_room(r.entries.len()){return Err(FULL)}
    let handoff=PrivateGoV4Handoff::decode(command).map_err(|_|INVALID)?;
    // Feature7 is admitted only by explicit Rust FEC2 test-channel build.
    // This is a cryptographic lane candidate, never a WFP/OS Applied grant.
    if handoff.negotiated_features!=3 &&
       !(cfg!(feature="fec2_product_record") && handoff.negotiated_features==7){
        return Err(INVALID)
    }
    let parsed=UntrustedColdV4::parse(cold).map_err(|_|INVALID)?;
    if parsed.identity().server!=server{return Err(INVALID)}
    let identity=parsed.identity();
    let generation=r.generation;
    if generation==0{return Err(FULL)}
    let next=generation.checked_add(1).ok_or(FULL)?;
    let handle=(u64::from(generation)<<32)|HANDLE_KIND;
    if r.entries.contains_key(&handle){return Err(FULL)}
    let owner=handoff.prepare_scoped_owner_for_side(
        &parsed,generation,handle,server).map_err(|_|INVALID)?;
    // Normal/off M2 stores genuine M1 FrozenRecord slabs over the 300ms
    // each-direction + reverse-feedback flight. 10Mb/s * 0.6s / ~1280B
    // requires ~586 immutable in-flight records, not a 48-slot smoke pool.
    // This is only safe after the authenticated M2 receipt+global repair
    // actor is bound; no public bit is promoted, and all memory is bounded.
    // Normal/off negotiated inside ORIGINAL protected Go TLS. A 600ms
    // RTT at 10Mbps and 661B mean-symbol needs ~1135 immutable in-flight
    // M1 records. Linux v3 detaches only sampled repair ciphertext; M1
    // retains the proven bounded 2048 slots/5MB (Arena hard cap 8192).
    let normal=handoff.negotiated_features==3;
    // Actual Windows feature7 owner: up to 1536 original frozen repair
    // slabs plus <= floor(2MiB/(2048+48))=1000 FEC source slabs, staged
    // seals, transient RX/control and returned slab headroom.
    // Arena need not be a power of two. Keep original ciphertext loans
    // and existing repair/FEC policies, not a second copy or queue.
    let (slots,bytes)=if handoff.negotiated_features==7{
        (3072,7_500_000)
    }else if normal{(2048,5_000_000)}else{(64,3_000_000)};
    let arena=Arena::new(generation,slots,2048,64,bytes)
        .map_err(|_|FULL)?;
    let rx_limit=if server{parsed.identity().server_limit}
        else{parsed.identity().client_limit};
    let record_wire_limit=usize::from(if server{
        parsed.identity().client_limit
    }else{parsed.identity().server_limit});
    r.generation=next;
    r.entries.insert(handle,Arc::new(Mutex::new(Entry{
        flow:handoff.flow,generation,phase:PH_PREPARED,role_server:server,
        rx_boundary:handoff.rx_boundary,
        rx_unwrapped_high:u64::from(handoff.rx_boundary),
        limit:rx_limit,count:0,bytes:0,
        owner,arena,tx_scratch:Vec::with_capacity(16),rx_scratch:Vec::with_capacity(8),
        authenticated_kind1:VecDeque::with_capacity(MAX_AUTHENTICATED_KIND1),m2:None,
        authenticated_epoch:identity.logical_epoch,
        peer_mss:handoff.peer_mss,
        peer_mss_advertised:handoff.peer_mss_advertised,
        record_wire_limit,path_mtu:0,path_mtu_is_outer:false,game_budget:None,device:None,
        feature7:handoff.negotiated_features==7,
        #[cfg(feature="fec2_product_record")]
        fec2_tx:None,
        #[cfg(feature="fec2_product_record")]
        auto_actor:None,
        game_cold:if handoff.negotiated_features==7{Some(parsed)}else{None},
        game_group:None,
        #[cfg(feature="fec2_product_record")]
        fec2_rx:None,
    })));
    Ok(handle)
}
fn stage(r:&mut Registry,h:u64,seq:u32,bytes:&[u8])->i32{
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if e.phase!=PH_PREPARED{return BAD_STAGE}
    let len=bytes.len();
    let delta=seq.wrapping_sub(e.rx_boundary);
    let max=u32::from(e.limit).saturating_mul(MAX_EARLY);
    if len==0||len>usize::from(e.limit)||e.count>=MAX_EARLY
        ||e.bytes.saturating_add(len as u32)>max
        ||delta>=max||delta.saturating_add(len as u32)>max{return INVALID}
    let Ok(mut slab)=e.arena.allocate()else{return FULL};
    slab.writable()[..len].copy_from_slice(bytes);
    let absolute=u64::from(e.rx_boundary)+u64::from(delta);
    match e.owner.offer_early(slab,0..len,absolute,MonoNs(0)){
        Ok(EarlyAccepted::Staged)=>{
            e.count+=1;
            e.bytes+=len as u32;
            OK
        }
        _=>INVALID
    }
}
fn commit(r:&mut Registry,h:u64,count:u32,total:u32,tx_boundary:u32)->i32{
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if e.phase!=PH_PREPARED{return BAD_STAGE}
    if count!=e.count||total!=e.bytes||count>MAX_EARLY{return INVALID}
    // Only original protected reply / Detach owns the actual SenderNext.
    if e.owner.commit_after_detach(tx_boundary).is_err(){return BAD_STAGE}
    e.phase=PH_ACTIVE;
    OK
}
fn bind_wintun(r:&mut Registry,h:u64,epoch:[u8;16],luid:u64,ifindex:u32)->i32{
    if luid==0||ifindex==0||epoch==[0;16]{return INVALID}
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.device.is_some(){return BAD_STAGE}
    if epoch!=e.authenticated_epoch{return INVALID}
    e.device=Some(ScopedWindowsWintunIdentity{luid,ifindex,quiesced:false});
    OK
}
// Control plane only: Go verified this CURRENT Win32 Wintun and reads OS MTU.
fn set_path_mtu(r:&mut Registry,h:u64,epoch:[u8;16],luid:u64,
    ifindex:u32,mtu:u16)->Result<u32,i32>{
    if !(576..=2048).contains(&mtu){return Err(INVALID)}
    let lane=r.entries.get(&h).ok_or(UNKNOWN)?;
    let mut e=lane.lock().map_err(|_|BAD_STAGE)?;
    if e.phase!=PH_ACTIVE||e.authenticated_epoch!=epoch||
        !e.device.is_some_and(|d|!d.quiesced&&d.luid==luid&&d.ifindex==ifindex)||
        e.path_mtu!=0 {return Err(BAD_STAGE)}
    e.path_mtu=mtu;
    e.path_mtu_is_outer=false;
    // Feature7 must reserve enough room for BOTH canonical FEC2
    // 10B source and 12B+2B protected-symbol repair, never return the
    // larger Normal/off packet ceiling and fail in the live seal path.
    let business=normal_off_windows_budget(&e).ok().and_then(|b|
        if e.feature7 {
            b.record_payload_mtu.checked_sub(wbd_codec::fec_v2::RECORD_RESERVATION)
        }else{Some(b.single_business_payload_mtu)}
    );
    match business {
        Some(n) if n>=20=>Ok(n as u32),
        _=>{e.path_mtu=0;Err(INVALID)},
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_bind_real_path_mtu(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    mtu:u32,out:*mut u32,
)->i32{
    if out.is_null()||mtu>2048{return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let Ok(mut registry)=registry().lock()else{return BAD_STAGE};
    match set_path_mtu(&mut registry,h,exact,luid,ifindex,mtu as u16){
        Ok(bound)=>{unsafe{out.write(bound)};OK},
        Err(e)=>e,
    }
}
// Only called with authenticated TLS + CURRENT Wintun identity, before
// the existing five-stage M4 OS Apply. Inner is a planned receive ceiling;
// the true OS MTU readback remains separately required for Applied.
fn set_outer_inner_budget(r:&mut Registry,h:u64,epoch:[u8;16],luid:u64,
    ifindex:u32,outer:u16,planned_inner:u16)->Result<u32,i32>{
    set_outer_inner_budget_mode(r,h,epoch,luid,ifindex,outer,planned_inner,None)
}
fn set_outer_inner_budget_mode(r:&Registry,h:u64,epoch:[u8;16],luid:u64,
    ifindex:u32,outer:u16,planned_inner:u16,game:Option<bool>)->Result<u32,i32>{
    if !(576..=1500).contains(&outer)||!(576..=1500).contains(&planned_inner)
        ||planned_inner>outer{return Err(INVALID)}
    let mut e=r.entries.get(&h).ok_or(UNKNOWN)?.lock().map_err(|_|BAD_STAGE)?;
    if e.path_mtu!=0||!v3_ready(&e,epoch,luid,ifindex){return Err(BAD_STAGE)}
    if game.is_some()&&(!e.feature7||e.game_cold.is_none()){return Err(INVALID)}
    // SEND (peer receiver) and RECEIVE (this Wintun) limits are distinct.
    // Narrow only TX; use the exact family and mode before binding once.
    let cold=crate::v4_mtu_budget_ffi::WbdV4MTUBudgetInputV1{
        version:crate::v4_mtu_budget_ffi::MTU_BUDGET_ABI_VERSION,
        struct_size:36,configured_outer_ip_mtu:u32::from(outer),
        physical_outer_ip_mtu:0,
        peer_advertised_mss:if e.peer_mss_advertised {u32::from(e.peer_mss)}else{0},
        agreed_record_wire_cap:u32::try_from(e.record_wire_limit).map_err(|_|INVALID)?,
        ipv4_header_bytes:carrier::ip_header(&e.flow) as u32,tcp_data_header_bytes:20,
        mode:game.map_or(u32::from(e.feature7),|fec|2+u32::from(fec)),
    };
    let receive=crate::v4_mtu_budget_ffi::derive_receive_family(
        crate::v4_mtu_budget_ffi::WbdV4MTUReceiveInputV1{
            cold,receiving_inner_ip_mtu:u32::from(planned_inner),
        },e.flow.is_ipv6()).map_err(|_|INVALID)?;
    if !(576..=u32::from(planned_inner)).contains(&receive.single_inner_ip_cap)||
        receive.record_wire_cap as usize>e.record_wire_limit{return Err(INVALID)}
    // No intermediate legacy/inner-MTU binding. A failed calculation
    // cannot alter RX eligibility, PN state, or leave a partial bind.
    e.record_wire_limit=receive.record_wire_cap as usize;
    e.path_mtu=outer;
    e.path_mtu_is_outer=true;
    e.game_budget=game;
    Ok(receive.single_inner_ip_cap)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v5_bind_outer_inner_budget(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    outer_ip_mtu:u32,planned_inner_ip_mtu:u32,out:*mut u32,
)->i32{
    if out.is_null()||outer_ip_mtu>1500||planned_inner_ip_mtu>1500{
        return INVALID
    }
    let Some(epoch)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let Ok(mut registry)=registry().lock()else{return BAD_STAGE};
    match set_outer_inner_budget(&mut registry,h,epoch,luid,ifindex,
        outer_ip_mtu as u16,planned_inner_ip_mtu as u16){
        Ok(b)=>{unsafe{out.write(b)};OK},
        Err(e)=>e,
    }
}
// Separate Game entry: the original V5 Normal ABI is unchanged. This
// reserves the 16B logical envelope and the optional typed FEC symbol
// exactly once, on each original TLS lane and its same-epoch successor.
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v5_bind_game_outer_inner_budget(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    outer_ip_mtu:u32,planned_inner_ip_mtu:u32,mode:u32,out:*mut u32,
)->i32{
    if out.is_null()||outer_ip_mtu>1500||planned_inner_ip_mtu>1500||!matches!(mode,2|3){
        return INVALID
    }
    let Some(epoch)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let Ok(registry)=registry().lock()else{return BAD_STAGE};
    match set_outer_inner_budget_mode(&registry,h,epoch,luid,ifindex,
        outer_ip_mtu as u16,planned_inner_ip_mtu as u16,Some(mode==3)){
        Ok(b)=>{unsafe{out.write(b)};OK},
        Err(e)=>e,
    }
}
fn quiesce_wintun(r:&mut Registry,h:u64,epoch:[u8;16],luid:u64,ifindex:u32)->i32{
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE{return BAD_STAGE}
    if epoch!=e.authenticated_epoch{return INVALID}
    let Some(device)=e.device.as_mut()else{return BAD_STAGE};
    if luid!=device.luid||ifindex!=device.ifindex{
        return INVALID
    }
    device.quiesced=true;
    OK
}
fn stop(r:&mut Registry,h:u64)->i32{
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if e.phase==PH_STOPPED{return OK}
    if e.phase!=PH_ACTIVE&&e.phase!=PH_STOPPING{return BAD_STAGE}
    if e.game_group.is_some(){return STOP_INCOMPLETE}
    // Keep authenticated crypto owner alive if M4's current Wintun hold
    // has not ended its packet workers and completed the exact close fence.
    if e.device.is_some_and(|d|!d.quiesced){return STOP_INCOMPLETE}
    e.phase=PH_STOPPING;
    if let Some(m)=e.m2.take(){
        if let Some(link)=m.peer_pressure.as_ref(){link.report_stop("client","normal",u64::from(e.generation));}
        eprintln!("H3285_HEALTH_RX_STOP carrier=normal generation={} received={} quality_received={} retire_received={} source=authenticated_unique_control",
            e.generation,m.health_rx_count,m.health_quality_rx_count,m.health_retire_rx_count);
        // One sparse joined Stop receipt exposes causal M2 state. No
        // per-packet timers/logging, no dump of keys/PN/ciphertext.
        let d=m.shadow.diagnostic_snapshot();
        eprintln!("WBD_WINDOWS_NATIVE_M2_OPPORTUNITY_STOP authenticated_reverse_reports={} repair_polls={} shadow_outstanding={} candidate_first={} expired_first={} acked_first={} repair_accepted={} repair_abandoned={} preflight_stale={} quota_rejected={} queued={} joined=true",
            m.reverse_authenticated_receipts,m.repair_polls,
            m.shadow.outstanding(),d.candidate_first,d.expired_attempt0,
            d.acked_attempt0,d.repair_accepted_retired,
            d.repair_abandoned_retired,m.repair_preflight_stale,
            m.repair_quota_rejected,m.ready_repairs.len());
        eprintln!("WBD_WINDOWS_NATIVE_OUTER_CURSOR unique_candidates={} unique_candidate_cipher_bytes={} checked_once={} burst_wait={} fifo_left={}",
            d.cosmetic_candidates,d.cosmetic_candidate_bytes,
            m.outer_ack.gap_scanned_once(),
            m.repair_burst_deferred,m.ready_repairs.len());
        // Return original M1 frozen clones and retire the exact global
        // direction before original owner retirement. No late kernel sender.
        let Ok(mut global)=m2_global().lock()else{return STOP_INCOMPLETE};
        if global.retire_tunnel(m.direction.tunnel,m2_clock()).is_err(){
            return STOP_INCOMPLETE
        }
        drop(m);
    }
    let Ok(retired)=e.owner.stop()else{return STOP_INCOMPLETE};
    if !retired.ready.batch_handles_released(){return STOP_INCOMPLETE}
    #[cfg(feature="fec2_product_record")]
    {e.auto_actor.take();}
    #[cfg(feature="fec2_product_record")]
    if let Some(mut tx)=e.fec2_tx.take(){tx.stop()}
    #[cfg(feature="fec2_product_record")]
    if let Some(mut rx)=e.fec2_rx.take(){rx.stop()}
    // This STOP receipt covers Rust owner loans alone, never claims native
    // Windows WFP/TUN/route Stop; the product gate is permanently false.
    e.authenticated_kind1.clear();
    e.phase=PH_STOPPED;
    OK
}
fn abort(r:&mut Registry,h:u64)->i32{
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    // A half-prepared owner holds no published DATA or native device lease.
    // A failed original protected TLS/transition must discard this generation
    // rather than ever making a forged Detach/Stop look successful.
    if e.phase!=PH_PREPARED{return BAD_STAGE}
    drop(e);
    r.entries.remove(&h);
    OK
}
fn release(r:&mut Registry,h:u64)->i32{
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    if e.phase!=PH_STOPPED{return BAD_STAGE}
    drop(e);
    r.entries.remove(&h);
    OK
}
#[repr(C)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct WbdOriginalWindowsOwnerStateV1 {
    pub abi_version:u32,
    pub struct_size:u32,
    pub generation:u32,
    pub phase:u32,
    pub role_server:u32,
    pub product_applied:u32,
    pub kernel_loans_drained:u32,
    pub reserved:u32,
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v1_query(
    out:*mut WbdOriginalWindowsOwnerStateV1,out_size:u32)->i32{
    if out.is_null()||out_size!=std::mem::size_of::<WbdOriginalWindowsOwnerStateV1>() as u32{
        return INVALID
    }
    unsafe{out.write(WbdOriginalWindowsOwnerStateV1{
        abi_version:ABI_V1,struct_size:out_size,generation:0,phase:0,
        role_server:0,product_applied:PRODUCT_APPLIED,
        kernel_loans_drained:0,reserved:0
    })}
    OK
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v1_prepare(
    cold:*const u8,cold_len:usize,command:*const u8,command_len:usize,
    server:u32,out:*mut u64,
)->i32{
    if cold.is_null()||command.is_null()||out.is_null()
        ||cold_len!=COLD_V4_LEN||!handoff_len_valid(command_len)||server>1{return INVALID}
    // SAFETY: restricted developer FFI requires caller-owned contiguous
    // buffers of exactly these checked fixed lengths, valid for this call.
    let c=unsafe{std::slice::from_raw_parts(cold,cold_len)};
    let cmd=unsafe{std::slice::from_raw_parts(command,command_len)};
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    match allocate(&mut r,c,cmd,server==1){
        Ok(h)=>{unsafe{out.write(h)};OK},Err(e)=>e
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v1_stage(
    h:u64,seq:u32,data:*const u8,len:usize,
)->i32{
    if data.is_null()||len==0||len>2048{return INVALID}
    let bytes=unsafe{std::slice::from_raw_parts(data,len)};
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    stage(&mut r,h,seq,bytes)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v1_abort(h:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    abort(&mut r,h)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v1_commit(
    h:u64,staged_count:u32,staged_bytes:u32,exact_go_sender_next:u32,
)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    commit(&mut r,h,staged_count,staged_bytes,exact_go_sender_next)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v1_state(
    h:u64,out:*mut WbdOriginalWindowsOwnerStateV1,out_size:u32,
)->i32{
    if out.is_null()||out_size!=std::mem::size_of::<WbdOriginalWindowsOwnerStateV1>() as u32{
        return INVALID
    }
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    unsafe{out.write(WbdOriginalWindowsOwnerStateV1{
        abi_version:ABI_V1,struct_size:out_size,generation:e.generation,
        phase:e.phase,role_server:u32::from(e.role_server),
        product_applied:PRODUCT_APPLIED,
        kernel_loans_drained:u32::from(e.phase==PH_STOPPED),reserved:0
    })}
    OK
}
// All v2 device calls are bounded, fixed-size and private to SAME-PROCESS
// original-Go post-credential callback. A token/record is not proof of WFP,
// real OS applied network, packet TX or M4 Stop; product_applied stays zero.
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsDeviceFenceV2{
    pub abi_version:u32,
    pub struct_size:u32,
    pub generation:u32,
    pub bound:u32,
    pub quiesced:u32,
    pub product_applied:u32,
    pub ifindex:u32,
    pub reserved:u32,
    pub luid:u64,
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v2_bind_wintun(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
)->i32{
    if epoch.is_null()||epoch_len!=16{return INVALID}
    let mut exact=[0u8;16];
    exact.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,16)});
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    bind_wintun(&mut r,h,exact,luid,ifindex)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v2_quiesce_wintun(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
)->i32{
    if epoch.is_null()||epoch_len!=16{return INVALID}
    let mut exact=[0u8;16];
    exact.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,16)});
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    quiesce_wintun(&mut r,h,exact,luid,ifindex)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v2_device_state(
    h:u64,out:*mut WbdWindowsDeviceFenceV2,out_size:u32,
)->i32{
    if out.is_null()||out_size!=std::mem::size_of::<WbdWindowsDeviceFenceV2>() as u32{
        return INVALID
    }
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    let (bound,quiesced,ifindex,luid)=match e.device{
        Some(d)=>(1,u32::from(d.quiesced),d.ifindex,d.luid),
        None=>(0,0,0,0)
    };
    unsafe{out.write(WbdWindowsDeviceFenceV2{
        abi_version:2,struct_size:out_size,generation:e.generation,
        bound,quiesced,product_applied:PRODUCT_APPLIED,ifindex,reserved:0,luid
    })}
    OK
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v1_stop(h:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    stop(&mut r,h)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v1_release(h:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    release(&mut r,h)
}

// This read-only ABI binds public Windows mode claims to the actual
// END-TO-END native owner contract, not to isolated Rust codecs or a
// half-wired Windows CLI mode selector. Bits: Normal=1, Fixed=2,
// Auto=4, Game2=8, Game4=16. Source-locked Windows/Linux Normal/off
// kernel UDP/TCP and owned Stop have positive product evidence;
// Fixed/Auto/Game lack their independent public mode-positive proof.
// Reuse Linux shared architecture before promoting another bit.
// Never use an advertised mode mask as an FEC2 feature/test switch.
#[repr(C)]
pub struct WbdWindowsV4ModeCapabilities {
    pub version:u32,
    pub size:u32,
    pub supported_modes:u32,
    pub authenticated_lanes:u32,
    pub reserved:u32,
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_mode_capabilities(
    out:*mut WbdWindowsV4ModeCapabilities,size:u32,
)->i32{
    if out.is_null()||size!=std::mem::size_of::<WbdWindowsV4ModeCapabilities>() as u32{
        return INVALID
    }
    unsafe{out.write(WbdWindowsV4ModeCapabilities{
        // Isolated Draft full-wiring CANDIDATE: exact source functional run
        // must qualify all five original-Go modes before public release.
        version:4,size,supported_modes:31,authenticated_lanes:4,reserved:0,
    })};
    OK
}
// V3 is deliberately a private RECORD boundary, not a Windows OS Applied
// decision. The source of the real credentials is the existing original-Go
// protected callback that issued this handle, never these C bytes alone.
// Real OS pinned Wintun MTU + original Go TLS MSS, shared FrameBudget.
// No arbitrary conservative 576/512 cap on the live packet path.
fn normal_off_windows_budget(e:&Entry)->Result<FrameBudget,i32>{
    if e.path_mtu<576{return Err(INVALID)}
    let mtu=usize::from(e.path_mtu);
    let input=FrameBudgetInput{
        connection_mtu:mtu,local_packet_mtu:mtu,
        ipv4_header_len:carrier::ip_header(&e.flow),tcp_header_len:20,
        peer_mss:if e.peer_mss_advertised {Some(e.peer_mss)} else {None},
        record_wire_limit:e.record_wire_limit,
        fec:FecReservation::FixedOff,game:false,
    };
    if e.flow.is_ipv6(){FrameBudget::derive_ipv6(input)}
    else{FrameBudget::derive(input)}.map_err(|_|INVALID)
}
fn v3_ready(e:&Entry,epoch:[u8;16],luid:u64,ifindex:u32)->bool{
    e.phase==PH_ACTIVE && e.authenticated_epoch==epoch &&
    e.device.is_some_and(|d|!d.quiesced && d.luid==luid && d.ifindex==ifindex)
}
fn v3_seal_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,ipv4:&[u8],out:&mut [u8]
)->Result<(usize,u32,u64),i32>{
    v3_seal_entry_with_padding(e,epoch,luid,ifindex,ipv4,out,0)
}
fn v3_seal_entry_with_padding(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,ipv4:&[u8],out:&mut [u8],padding:usize
)->Result<(usize,u32,u64),i32>{
    if !v3_ready(e,epoch,luid,ifindex){return Err(INVALID)}
    let budget=normal_off_windows_budget(e)?;
    let now=m2_clock();
    let (pn,seq,used)=v3_queue_source(e,ipv4,budget,now,padding,out.len())?;
    v3_drain_sources(e,now,&[(pn,seq,used)],|_,wire|{
        out[..wire.len()].copy_from_slice(wire);
    })?;
    Ok((used,seq,pn))
}

// Native TX holds the same Entry throughout a ready source batch. The
// budget, generation and monotonic timestamp belong to that entire turn.
// Each packet still uses the original M1 PN/Seq allocator and AEAD.
fn v3_queue_source(e:&mut Entry,ipv4:&[u8],budget:FrameBudget,
    now:MonoNs,padding:usize,out_capacity:usize
)->Result<(u64,u32,usize),i32>{
    if padding>500||ipv4.len()<20||ipv4.len()>2048||
        ipv4[0]>>4!=4||ipv4[0]&15<5||
        ipv4.len()>budget.single_business_payload_mtu||
        ipv4.len().saturating_add(FIXED_WIRE_OVERHEAD).saturating_add(padding)>out_capacity{
        return Err(INVALID)
    }
    let mut slab=e.arena.allocate().map_err(|_|FULL)?;
    slab.writable()[14..14+ipv4.len()].copy_from_slice(ipv4);
    if padding==0{
        e.owner.seal_normal_off_one(slab,ipv4.len(),budget,0,now)
    }else{
        e.owner.seal_normal_off_one_padded(slab,ipv4.len(),budget,0,now,padding)
    }.map_err(|_|BAD_STAGE)
}

// Drain already-ready original records once, not one LoanBatch per packet.
// The caller writes each immutable wire prefix into its final carrier slot.
// Driver receipt and optional shadow admission remain after actual NPF TX.
fn v3_drain_sources(e:&mut Entry,now:MonoNs,meta:&[(u64,u32,usize)],
    copy_wire:impl FnMut(usize,&[u8])
)->Result<(),i32>{
    let batch=v3_drain_source_loan(e,now,meta,true,copy_wire)?;
    e.tx_scratch=batch.recycle();
    Ok(())
}

// Native synchronous Normal OFF has no repair shadow or Auto sender
// window to settle. Its original M1 loan itself can span the driver
// call. The Go ABI and repair/Fixed paths still require pending handles.
fn v3_native_off_loan(e:&Entry)->bool {
    !e.feature7 && e.m2.as_ref().is_some_and(|m|
        !m.outer_repair_enabled && !m.auto_low_rate_mode &&
        m.quality_sender.is_none())
}
fn v3_drain_source_loan(e:&mut Entry,now:MonoNs,meta:&[(u64,u32,usize)],
    keep_pending:bool,copy_wire:impl FnMut(usize,&[u8])
)->Result<LoanBatch<TxDispatch>,i32>{
    v3_drain_mixed_loan(e,FirstSendTurn::new(now),meta,|_|keep_pending,copy_wire)
}
fn v3_drain_mixed_loan(e:&mut Entry,turn:FirstSendTurn,meta:&[(u64,u32,usize)],
    mut keep_pending:impl FnMut(usize)->bool,mut copy_wire:impl FnMut(usize,&[u8])
)->Result<LoanBatch<TxDispatch>,i32>{
    let storage=std::mem::take(&mut e.tx_scratch);
    let batch=match e.owner.drain_tx(turn.ready_at(),storage){
        Ok(batch)=>batch,
        Err((_,storage))=>{e.tx_scratch=storage;return Err(BAD_STAGE)}
    };
    let result=(||{
        let ready=e.owner.checked_tx_ready(&batch).map_err(|_|BAD_STAGE)?;
        if ready.len()!=meta.len(){
            eprintln!("WBD_WINDOWS_M1_TX_FAILURE stage=mixed_loan expected={} ready={} turn_us={}",
                meta.len(),ready.len(),m2_clock().elapsed_since(turn.ready_at())/1_000);
            return Err(BAD_STAGE)
        }
        for (i,(row,&(pn,seq,used))) in ready.iter().zip(meta).enumerate(){
            let original=&row.record;
            if original.bytes().len()!=used||
                original.metadata().pn!=RecordPn(pn)||
                original.metadata().seq.0 as u32!=seq{
                return Err(BAD_STAGE)
            }
            if keep_pending(i){
                if let Some(m)=e.m2.as_mut(){
                    if m.pending.insert(RecordPn(pn),original.clone()).is_some(){
                        return Err(BAD_STAGE)
                    }
                }
            }
            copy_wire(i,original.bytes());
        }
        Ok(())
    })();
    if let Err(err)=result{
        e.tx_scratch=batch.recycle();
        return Err(err)
    }
    Ok(batch)
}
// The driver has returned; the exact same checked original M1 batch is
// now finished. OFF records have no M2 per-record state. A short or
// uncertain send still burns the original PN and is never resubmitted.
fn v3_finish_native_off_loan(e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    batch:LoanBatch<TxDispatch>
)->Result<(),i32>{
    let current=v3_ready(e,epoch,luid,ifindex)&&v3_native_off_loan(e);
    e.tx_scratch=batch.recycle();
    if current{Ok(())}else{Err(BAD_STAGE)}
}
// One bounded zero-wait staged SOURCE batch (not a kernel submission).
// Native Go captures a maximum of four actually ready Wintun frames and
// holds its real M4 lease while one Rust M1 Entry lock seals each original
// contiguous PN/SEQ. No cipher, packet receipt or fresh F is forged here.
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsOriginalSourceInput {
    pub length:u32,pub reserved:u32,pub ipv4:[u8;2048],
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsOriginalSourceOutput {
    pub used:u32,pub seq:u32,pub pn:u64,pub wire:[u8;2048],
}
const MAX_WINDOWS_SOURCE_BATCH:usize=4;
fn original_source_batch_entry(
    e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    rows:&[WbdWindowsOriginalSourceInput],
    outputs:&mut [WbdWindowsOriginalSourceOutput],
)->(i32,u32){
    if !v3_ready(e,epoch,luid,ifindex)||
        rows.is_empty()||rows.len()>MAX_WINDOWS_SOURCE_BATCH||
        rows.len()!=outputs.len()||e.m2.is_none(){
        return (BAD_STAGE,0)
    }
    let budget=match normal_off_windows_budget(e){
        Ok(v)=>v,Err(code)=>return (code,0),
    };
    // Preflight ALL original IPv4 bounds and the expected 31/45-byte
    // wire budget before spending even one Rust AEAD nonce/TCP serial.
    let max=if e.feature7{
        #[cfg(feature="fec2_product_record")]
        {if e.fec2_tx.is_none(){return (BAD_STAGE,0)};}
        #[cfg(not(feature="fec2_product_record"))]
        {return (BAD_STAGE,0);}
        budget.record_payload_mtu.saturating_sub(14)
    }else{budget.single_business_payload_mtu};
    for row in rows{
        let n=row.length as usize;
        if row.reserved!=0||n<20||n>max||n>2048||
           row.ipv4[0]>>4!=4||row.ipv4[0]&15<5||
           n.checked_add(if e.feature7{45}else{31})
             .is_none_or(|wire|wire>2048){
            return (INVALID,0)
        }
    }
    let mut produced=0u32;
    for (row,out) in rows.iter().zip(outputs.iter_mut()){
        let ipv4=&row.ipv4[..row.length as usize];
        let result=if e.feature7{
            #[cfg(feature="fec2_product_record")]
            {fec2::stage_fixed_source_entry(e,epoch,luid,ifindex,
                ipv4,&mut out.wire)}
            #[cfg(not(feature="fec2_product_record"))]
            {Err(BAD_STAGE)}
        }else{
            v3_seal_entry(e,epoch,luid,ifindex,ipv4,&mut out.wire)
        };
        match result{
            Ok((used,seq,pn))=>{
                out.used=used as u32;
                out.seq=seq;
                out.pn=pn;
                produced+=1;
            },
            // Partial post-seal failure is terminal. Go cannot call this
            // C ABI again for the same Wintun source, and must Stop the
            // whole epoch without inventing a compensating TCP sequence.
            Err(code)=>return (code,produced),
        }
    }
    (OK,produced)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v11_stage_original_sources_batch(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    inputs:*const WbdWindowsOriginalSourceInput,count:u32,
    outputs:*mut WbdWindowsOriginalSourceOutput,capacity:u32,
    produced:*mut u32,
)->i32{
    if inputs.is_null()||outputs.is_null()||produced.is_null()||
       count==0||count as usize>MAX_WINDOWS_SOURCE_BATCH||
       capacity!=count||
       (inputs as usize)%std::mem::align_of::<WbdWindowsOriginalSourceInput>()!=0||
       (outputs as usize)%std::mem::align_of::<WbdWindowsOriginalSourceOutput>()!=0{
        return INVALID
    }
    // No mutable alias of caller's encrypted output and immutable source.
    let in_start=inputs as usize;
    let out_start=outputs as usize;
    let in_end=in_start.checked_add(
        count as usize*std::mem::size_of::<WbdWindowsOriginalSourceInput>());
    let out_end=out_start.checked_add(
        count as usize*std::mem::size_of::<WbdWindowsOriginalSourceOutput>());
    if in_end.is_none_or(|end|out_start<end&&in_start<out_end.unwrap_or(0))||
       out_end.is_none(){
        return INVALID
    }
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let input=unsafe{std::slice::from_raw_parts(inputs,count as usize)};
    let output=unsafe{std::slice::from_raw_parts_mut(outputs,count as usize)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    let (status,n)=original_source_batch_entry(
        &mut e,exact,luid,ifindex,input,output);
    unsafe{produced.write(n)}
    status
}
// Post-Detach TCP appearance sequence is not a delivery window. Use the
// same serial arithmetic as Linux; independent later records must reach
// M3 authentication after a gap. Keep the original generation boundary
// and checked extent. The caller advances the trusted anchor only after
// its existing AEAD/unique PN acceptance.
fn m0_tcp_unwrap(e:&Entry,seq:u32,len:usize)->Result<u64,i32>{
    let choice=wbd_platform::rx_ipv4_tcp::extend_seq32(e.rx_unwrapped_high,seq)
        .map_err(|_|INVALID)?;
    if choice<u64::from(e.rx_boundary) ||
        choice.checked_add(len as u64).is_none(){
        return Err(INVALID)
    }
    Ok(choice)
}
fn v5_open_record_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,seq:u32,wire:&[u8],out:&mut [u8]
)->Result<(usize,u32,u64),i32>{
    if !v3_ready(e,epoch,luid,ifindex)||
        wire.len()<=FIXED_WIRE_OVERHEAD || wire.len()>2048 ||
        out.len()<wire.len(){return Err(INVALID)}
    let mut slab=e.arena.allocate().map_err(|_|FULL)?;
    slab.writable()[..wire.len()].copy_from_slice(wire);
    let unfolded=m0_tcp_unwrap(e,seq,wire.len())?;
    let now=m2_clock();
    e.owner.offer_after_active(slab,0..wire.len(),unfolded,now)
        .map_err(|_|INVALID)?;
    let mut len=0usize;
    let mut valid=false;
    let mut opened_data_pn=None;
    let mut opened_kind1=None;
    let rx_storage=std::mem::take(&mut e.rx_scratch);
    let draining=e.owner.drain_windows_authenticated_kind1(
        now,rx_storage,|pn,link|{
            // No unauthenticated DATA, replay, HEALTH or fragmented LINK
            // can reach a Windows kernel packet sink from this v3 boundary.
            // Fragmentation will be installed with the complete M3 table.
            if matches!(inspect_link(link,wire.len(),LinkMode::FixedOff),
                Ok(LinkView::Ordinary(_))) &&
                link.len()>=20 && link[0]>>4==4 &&
                link[0]&15>=5 && link.len()<=out.len(){
                out[..link.len()].copy_from_slice(link);
                len=link.len();valid=true;opened_data_pn=Some(pn);
            }
        },|pn,receipt|{opened_kind1=Some((pn,receipt))});
    let (storage,report)=match draining{
        Ok(v)=>v,
        Err((_,scratch))=>{e.rx_scratch=scratch;return Err(BAD_STAGE)}
    };
    e.rx_scratch=storage;
    if valid && report.link_ready==1 && report.rejected==0
        && report.control_ready==0 {
        let unique_pn=opened_data_pn.ok_or(INVALID)?;
        // Only the same owner-replay-checked M3 successful DATA opens
        // activate RxFeedbackState. Control kind1 cannot ACK itself.
        if let Some(m)=e.m2.as_mut(){
            if m.auto_low_rate_mode {
                m.quality_receive.on_unique_data(RecordPn(unique_pn),false);
            }
            m.health.on_authenticated_business(m2_clock().0);
        }
        e.rx_unwrapped_high=e.rx_unwrapped_high.max(unfolded+wire.len() as u64);
        Ok((len,1,unique_pn))
    }
    // Only after the SAME original protected M3 AEAD and replay admission
    // can this typed kind1 enter the bounded staging lane. It does not yet
    // authorize shadow retirement or Go TCP carrier receipt.
    else if report.link_ready==0&&report.control_ready==1&&report.rejected==0 {
        let Some((pn,control))=opened_kind1 else{return Err(INVALID)};
        if e.m2.is_some(){
            // Health-only is verified liveness, not a frozen DATA receipt.
            m2_authenticated_kind1_entry(e,pn,&control)?;
        }else if let Some(receipt)=control.receipt{
            if e.authenticated_kind1.len()>=MAX_AUTHENTICATED_KIND1{return Err(FULL)}
            e.authenticated_kind1.push_back((pn,receipt));
        }
        e.rx_unwrapped_high=e.rx_unwrapped_high.max(unfolded+wire.len() as u64);
        Ok((0,2,pn)) // kind1 is not an IPv4 packet or M2 shadow-release grant
    } else {Err(INVALID)}
}
// Existing v3 semantics remain data-only: even authenticated control may not
// be reinterpreted as application IPv4 when a legacy caller uses this ABI.
fn v3_open_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,seq:u32,wire:&[u8],out:&mut [u8]
)->Result<usize,i32>{
    let (size,kind,_pn)=v5_open_record_entry(e,epoch,luid,ifindex,seq,wire,out)?;
    if kind==1 {Ok(size)} else {Err(INVALID)}
}
// Test helper; each production FFI clones a session Arc while the
// registry mutex is briefly held, then releases it before AEAD and loans.
fn v3_seal_one(r:&Registry,h:u64,epoch:[u8;16],luid:u64,
    ifindex:u32,ipv4:&[u8],out:&mut [u8],
)->Result<(usize,u32,u64),i32>{
    let lane=r.entries.get(&h).ok_or(UNKNOWN)?;
    let mut e=lane.lock().map_err(|_|BAD_STAGE)?;
    v3_seal_entry(&mut e,epoch,luid,ifindex,ipv4,out)
}
fn v3_open_one(r:&Registry,h:u64,epoch:[u8;16],luid:u64,
    ifindex:u32,seq:u32,wire:&[u8],out:&mut [u8],
)->Result<usize,i32>{
    let lane=r.entries.get(&h).ok_or(UNKNOWN)?;
    let mut e=lane.lock().map_err(|_|BAD_STAGE)?;
    v3_open_entry(&mut e,epoch,luid,ifindex,seq,wire,out)
}
fn v5_open_record_one(r:&Registry,h:u64,epoch:[u8;16],luid:u64,
    ifindex:u32,seq:u32,wire:&[u8],out:&mut [u8]
)->Result<(usize,u32,u64),i32>{
    let lane=r.entries.get(&h).ok_or(UNKNOWN)?;
    let mut e=lane.lock().map_err(|_|BAD_STAGE)?;
    v5_open_record_entry(&mut e,epoch,luid,ifindex,seq,wire,out)
}
fn v3_epoch(ptr:*const u8,len:usize)->Option<[u8;16]>{
    if ptr.is_null()||len!=16{return None}
    let mut epoch=[0;16];
    epoch.copy_from_slice(unsafe{std::slice::from_raw_parts(ptr,16)});
    Some(epoch)
}
// A transport-layer Go driver still must prove the native Wintun OS
// ownership/route readback before using this wire on an actual socket.
// Epoch/luid/index are checked AGAINST an already bound Rust owner; passing
// them as params cannot bind or grant an unauthorized device.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v3_seal_normal_off(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    ipv4:*const u8,ipv4_len:usize,out:*mut u8,capacity:usize,
    used:*mut usize,seq:*mut u32,pn:*mut u64,
)->i32{
    if ipv4.is_null()||out.is_null()||used.is_null()||seq.is_null()||
        pn.is_null()||ipv4_len<20||ipv4_len>2048||
        capacity<ipv4_len+FIXED_WIRE_OVERHEAD||capacity>65535{return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    // No mutable-aliasing FFI: input and output must not overlap.
    let src_start=ipv4 as usize;let dst_start=out as usize;
    if src_start.checked_add(ipv4_len).is_none_or(|end|
        dst_start<end && src_start<dst_start.saturating_add(capacity)){return INVALID}
    let data=unsafe{std::slice::from_raw_parts(ipv4,ipv4_len)};
    let dst=unsafe{std::slice::from_raw_parts_mut(out,capacity)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match v3_seal_entry(&mut e,exact,luid,ifindex,data,dst){
        Ok((n,s,p))=>{
            unsafe{used.write(n);seq.write(s);pn.write(p)};OK
        },
        Err(e)=>e,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v3_open_normal_off(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    seq:u32,wire:*const u8,wire_len:usize,out:*mut u8,capacity:usize,
    used:*mut usize,
)->i32{
    if wire.is_null()||out.is_null()||used.is_null()||
        wire_len<=FIXED_WIRE_OVERHEAD||wire_len>2048||
        capacity<wire_len||capacity>65535{return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let src_start=wire as usize;let dst_start=out as usize;
    if src_start.checked_add(wire_len).is_none_or(|end|
        dst_start<end && src_start<dst_start.saturating_add(capacity)){return INVALID}
    let data=unsafe{std::slice::from_raw_parts(wire,wire_len)};
    let dst=unsafe{std::slice::from_raw_parts_mut(out,capacity)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match v3_open_entry(&mut e,exact,luid,ifindex,seq,data,dst){
        Ok(n)=>{unsafe{used.write(n)};OK},Err(e)=>e,
    }
}


// One Rust-owned timer/repair turn. Caller must report its true Npcap
// outcome before the next poll or Stop. A zero used means no repair ready.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v6_next_frozen_repair(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    out:*mut u8,capacity:usize,used:*mut usize,seq:*mut u32,pn:*mut u64,
)->i32{
    if out.is_null()||used.is_null()||seq.is_null()||pn.is_null()||
        capacity<51||capacity>65535{return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let dst=unsafe{std::slice::from_raw_parts_mut(out,capacity)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match m2_next_repair_entry(&mut e,exact,luid,ifindex,dst){
        Ok(Some((n,s,p)))=>{unsafe{used.write(n);seq.write(s);pn.write(p)};OK},
        Ok(None)=>{unsafe{used.write(0);seq.write(0);pn.write(0)};OK},
        Err(err)=>err,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v6_finish_frozen_repair(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    pn:u64,npcap_sent:u32,outstanding:*mut u32
)->i32{
    if outstanding.is_null(){return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match m2_complete_repair_entry(&mut e,exact,luid,ifindex,pn,npcap_sent){
        Ok(n)=>{unsafe{outstanding.write(n)};OK},
        Err(err)=>err
    }
}

#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v6_m2_outstanding(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    out:*mut u32
)->i32{
    if out.is_null(){return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    if !v3_ready(&e,exact,luid,ifindex){return INVALID}
    let Some(m)=e.m2.as_ref()else{return BAD_STAGE};
    unsafe{out.write(m.shadow.outstanding() as u32)};OK
}

// Source-locked runtime-effective M2 bounds, not CLI-requested defaults or
// a claim of product/OS Applied. C ABI cannot expose mutable Rust owners.
#[repr(C)]
#[derive(Clone,Copy,Debug)]
pub struct WbdWindowsM2Effective {
    pub version:u32,pub size:u32,
    pub path_mtu:u32,pub business_ipv4_mtu:u32,
    pub shadow_limit:u32,pub feedback_page_limit:u32,
    pub mature_live_limit:u32,pub v3_enabled:u32,
    pub process_repair_hard_cap:u64,
    pub direction_epoch_limit:u64,
    pub direction_fresh_confirmed:u64,
    pub process_charged_repairs:u64,
    pub process_pending_bytes:u64,
}
fn m2_effective_entry(e:&Entry,epoch:[u8;16],luid:u64,ifindex:u32)
    ->Result<WbdWindowsM2Effective,i32>{
    if !v3_ready(e,epoch,luid,ifindex){return Err(INVALID)}
    let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
    let budget=normal_off_windows_budget(e)?;
    let mtu=if e.feature7{
        budget.record_payload_mtu.saturating_sub(14)
    }else{budget.single_business_payload_mtu};
    if mtu<20||mtu>2048{return Err(INVALID)}
    let g=m2_global().lock().map_err(|_|BAD_STAGE)?;
    let dir=g.local_snapshot(m.direction).ok_or(BAD_STAGE)?;
    let process=g.snapshot();
    Ok(WbdWindowsM2Effective{
        version:1,size:std::mem::size_of::<WbdWindowsM2Effective>() as u32,
        path_mtu:u32::from(e.path_mtu),
        business_ipv4_mtu:mtu as u32,
        shadow_limit:if m.outer_repair_enabled{m.shadow.policy_limits().1 as u32}else{0},
        feedback_page_limit:m.feedback.config().max_retained_pages as u32,
        mature_live_limit:{
            #[cfg(feature="fec2_product_record")]
            {m.mature.as_ref().map_or(0,|x|x.max_live_data() as u32)}
            #[cfg(not(feature="fec2_product_record"))]
            {0}
        },
        v3_enabled:u32::from(m.outer_repair_enabled&&m.shadow.is_opportunistic_v3()),
        process_repair_hard_cap:process.hard_cap,
        direction_epoch_limit:dir.epoch_repair_limit,
        direction_fresh_confirmed:dir.fresh_confirmed_bytes,
        process_charged_repairs:process.charged_repairs,
        process_pending_bytes:process.pending_bytes as u64,
    })
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v9_m2_effective(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    out:*mut WbdWindowsM2Effective,size:u32,
)->i32{
    if out.is_null()||size!=std::mem::size_of::<WbdWindowsM2Effective>() as u32{
        return INVALID
    }
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    match m2_effective_entry(&e,epoch,luid,ifindex){
        Ok(v)=>{unsafe{out.write(v)};OK},Err(code)=>code
    }
}
// V6 firstsend callback is valid only for the SAME activated, OS Wintun
// epoch. Every callback matches exact original frozen PN/SEQ/len. Status 1
// means actual Npcap pcap_sendpacket returned success, not remote Applied.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v6_arm_original_m2(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32
)->i32{
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match m2_arm_entry(&mut e,exact,luid,ifindex){
        Ok(())=>OK,Err(err)=>err
    }
}
// Protected cold original-Go owner only: real driver identity and native
// worker absence required. No writable packet-path or Go steady controller.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v12_set_outer_repair(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,enabled:u32
)->i32{
    if enabled>1||native_runtime::active_owner(h){return BAD_STAGE}
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match m2_set_outer_repair_entry(&mut e,epoch,luid,ifindex,enabled==1){
        Ok(())=>OK,Err(code)=>code
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v6_report_npcap_firstsend(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    pn:u64,seq:u32,wire_len:usize,sent:u32,outstanding:*mut u32
)->i32{
    if outstanding.is_null()||wire_len<FIXED_WIRE_OVERHEAD||wire_len>2048{
        return INVALID
    }
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match m2_kernel_firstsend_entry(
        &mut e,exact,luid,ifindex,pn,seq,wire_len,sent
    ){
        Ok(n)=>{unsafe{outstanding.write(n)};OK},
        Err(err)=>err
    }
}

// Complete up to 32 already-accepted native firstsend outcomes under ONE
// original generation/Entry lock and one real TLS-bound Wintun lease.
// Every row is untrusted until matched to immutable pending Rust M1 PN/SEQ.
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsM2FirstsendResult{
    pub pn:u64,pub seq:u32,pub wire_len:u32,pub outcome:u32,pub reserved:u32,
}
const MAX_WINDOWS_M2_COMPLETIONS:usize=32;
fn m2_kernel_firstsend_batch_entry(
    e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    rows:&[WbdWindowsM2FirstsendResult],
)->(i32,u32,u32){
    if !v3_ready(e,epoch,luid,ifindex)||
        rows.is_empty()||rows.len()>MAX_WINDOWS_M2_COMPLETIONS{
        return (INVALID,0,0)
    }
    let Some(m)=e.m2.as_ref()else{return (BAD_STAGE,0,0)};
    let mut unique=BTreeSet::new();
    let mut next=None;
    // Check every original immutable PN/SEQ/length and all consecutive
    // byte ranges BEFORE removing any pending M1 handle. On preflight
    // failure no staged record is lost, nor is any peer receipt forged.
    for row in rows{
        if row.reserved!=0||row.outcome>2||
            (row.wire_len as usize)<FIXED_WIRE_OVERHEAD||
            row.wire_len>2048||!unique.insert(row.pn)||
            next.is_some_and(|prior:u32|prior!=row.seq){return (INVALID,0,0)}
        let Some(original)=m.pending.get(&RecordPn(row.pn))else{
            return (INVALID,0,0)
        };
        if original.metadata().pn!=RecordPn(row.pn)||
            original.metadata().seq.0 as u32!=row.seq||
            original.bytes().len()!=row.wire_len as usize{
            return (INVALID,0,0)
        }
        next=Some(row.seq.wrapping_add(row.wire_len));
    }
    let mut settled=0u32;
    let mut outstanding=m.shadow.outstanding() as u32;
    for row in rows{
        // If a post-NPF internal owner failure occurs, report the exact
        // already-settled prefix and fail closed. Neither the remaining
        // accepted NPF rows nor the settled prefix may be blindly retried.
        match m2_kernel_firstsend_entry(e,epoch,luid,ifindex,row.pn,
            row.seq,row.wire_len as usize,row.outcome){
            Ok(left)=>{settled+=1;outstanding=left},
            Err(code)=>return (code,settled,outstanding),
        }
    }
    (OK,settled,outstanding)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v10_report_npcap_firstsend_batch(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    rows:*const WbdWindowsM2FirstsendResult,count:u32,
    settled:*mut u32,outstanding:*mut u32,
)->i32{
    if rows.is_null()||settled.is_null()||outstanding.is_null()||
        count==0||count as usize>MAX_WINDOWS_M2_COMPLETIONS||
        (rows as usize)%std::mem::align_of::<WbdWindowsM2FirstsendResult>()!=0 {
        return INVALID
    }
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let rows=unsafe{std::slice::from_raw_parts(rows,count as usize)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    let (status,n,m)=m2_kernel_firstsend_batch_entry(
        &mut e,exact,luid,ifindex,rows);
    unsafe{settled.write(n);outstanding.write(m)}
    status
}
// Bounded C ABI only through the exact credential-checked Go native owner,
// current Wintun LUID/index and one original Rust M1/PN sender. No callback
// indicates remote delivery: success here means ciphertext was staged.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v7_reverse_m2_feedback_due(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    out:*mut u8,capacity:usize,used:*mut usize,seq:*mut u32,pn:*mut u64
)->i32{
    if out.is_null()||used.is_null()||seq.is_null()||pn.is_null()||
        capacity<128||capacity>2048{return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    let dst=unsafe{std::slice::from_raw_parts_mut(out,capacity)};
    match m2_next_feedback_entry(&mut e,exact,luid,ifindex,dst){
        Ok(Some((n,s,p)))=>{unsafe{
            used.write(n);seq.write(s);pn.write(p);
        };OK},
        Ok(None)=>{unsafe{used.write(0);seq.write(0);pn.write(0)};OK},
        Err(err)=>err,
    }
}
// Commit exactly the NPF actual pcap_sendpacket result. Not a peer ACK.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v7_reverse_m2_feedback_result(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    pn:u64,npcap_sent:u32
)->i32{
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match m2_finish_feedback_entry(&mut e,exact,luid,ifindex,pn,npcap_sent){
        Ok(())=>OK,Err(err)=>err,
    }
}
// V5 returns TYPE only after the SAME real original M3 AEAD + unique PN
// opener. Kind 1=verified business IPv4, 2=verified canonical M2 kind1;
// kind2 is STAGED in the Rust owner and cannot authorize shadow release
// until a separately scoped M2 recovery state consumes it.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v5_open_data_or_kind1(
    h:u64,epoch:*const u8,epoch_len:usize,luid:u64,ifindex:u32,
    seq:u32,wire:*const u8,wire_len:usize,out:*mut u8,capacity:usize,
    used:*mut usize,kind:*mut u32,pn:*mut u64,
)->i32{
    if wire.is_null()||out.is_null()||used.is_null()||kind.is_null()||
        pn.is_null()||wire_len<=FIXED_WIRE_OVERHEAD||wire_len>2048||
        capacity<wire_len||capacity>65535{return INVALID}
    let Some(exact)=v3_epoch(epoch,epoch_len)else{return INVALID};
    let src_start=wire as usize;let dst_start=out as usize;
    if src_start.checked_add(wire_len).is_none_or(|end|
        dst_start<end && src_start<dst_start.saturating_add(capacity)){return INVALID}
    let data=unsafe{std::slice::from_raw_parts(wire,wire_len)};
    let dst=unsafe{std::slice::from_raw_parts_mut(out,capacity)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match v5_open_record_entry(&mut e,exact,luid,ifindex,seq,data,dst){
        Ok((n,k,p)) if k==1||k==2=>{
            unsafe{used.write(n);kind.write(k);pn.write(p)};OK
        },
        Ok(_)=>INVALID,
        Err(err)=>err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn m0_h2213_windows_real_32_prepared_owners_then_33rd_full(){
        let mut r=Registry{generation:2200,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let cold=cold(false);
        let command=cmd();
        for i in 0..MAX_SESSIONS{
            assert!(native_session_room(i));
            assert!(allocate(&mut r,&cold,&command,false).is_ok(),"owner {i}");
        }
        assert_eq!(r.entries.len(),32);
        assert!(!native_session_room(r.entries.len()));
        assert!(matches!(allocate(&mut r,&cold,&command,false),Err(FULL)));
    }
    fn cold(server:bool)->[u8;COLD_V4_LEN]{
        let mut a=[0;COLD_V4_LEN];
        a[..4].copy_from_slice(b"WBCO");
        a[4..6].copy_from_slice(&1u16.to_be_bytes());
        a[6..8].copy_from_slice(&(COLD_V4_LEN as u16).to_be_bytes());
        a[8]=u8::from(server);a[9]=1;a[10]=1;
        a[12..28].fill(1);a[28..44].fill(2);
        a[44..60].fill(3);a[60..62].copy_from_slice(&1400u16.to_be_bytes());
        a[62..64].copy_from_slice(&1400u16.to_be_bytes());
        a[64..96].fill(4);a[96..172].fill(5);a[172..].fill(6);
        a
    }
    fn cmd()->[u8;HANDOFF_V1_LEN]{
        let mut a=[0;HANDOFF_V1_LEN];
        a[..4].copy_from_slice(b"WBGH");
        a[4..6].copy_from_slice(&1u16.to_be_bytes());
        a[6..8].copy_from_slice(&(HANDOFF_V1_LEN as u16).to_be_bytes());
        a[8..12].copy_from_slice(&[10,25,0,2]);
        a[12..16].copy_from_slice(&[10,25,0,1]);
        a[16..18].copy_from_slice(&41001u16.to_be_bytes());
        a[18..20].copy_from_slice(&443u16.to_be_bytes());
        a[20..24].copy_from_slice(&500u32.to_be_bytes());
        a[24..26].copy_from_slice(&1360u16.to_be_bytes());
        a[26]=1;a
    }
    #[test]
    fn m0_windows_original_m1_2048_slots_and_m2_detached_shadow_contract(){
        // This is a REAL Windows-only original M1 ownership fixture. It is
        // never an OS/product or 10Mbps performance qualification.
        assert_eq!(MAX_M2_FROZEN,24_576,
            "original Npcap frozen-M2 limit must match Go admission");
        let mut r=Registry{generation:711,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        {
            let e=r.entries[&h].lock().unwrap();
            assert_eq!(e.arena.capacity(),2048,
                "Normal feature3 original Windows M1 slabs cannot regress");
            assert!(e.m2.is_none());
        }
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let epoch=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        assert!(set_path_mtu(&mut r,h,epoch,91,19,1400).is_ok());
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert!(m2_arm_entry(&mut e,epoch,91,19).is_ok());
            assert_eq!(e.arena.capacity(),2048);
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),0);
        }
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_original_m2_effective_readback_is_actual_runtime_budget(){
        let mut r=Registry{generation:712,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let ep=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,ep,93,21),OK);
        let bound=set_path_mtu(&mut r,h,ep,93,21,1400).unwrap();
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,93,21).unwrap();
            let actual=m2_effective_entry(&e,ep,93,21).unwrap();
            assert_eq!(actual.version,1);
            assert_eq!(actual.size,std::mem::size_of::<WbdWindowsM2Effective>() as u32);
            assert_eq!(actual.path_mtu,1400);
            assert_eq!(actual.business_ipv4_mtu,bound);
            assert_eq!(actual.shadow_limit,MAX_M2_FROZEN as u32);
            assert_eq!(actual.feedback_page_limit,1024);
            assert_eq!(actual.mature_live_limit,0);
            assert_eq!(actual.v3_enabled,1);
            assert_eq!(actual.process_repair_hard_cap,14_000_000);
            assert_eq!(actual.direction_fresh_confirmed,0);
            assert!(actual.direction_epoch_limit>0);
            assert_eq!(m2_effective_entry(&e,[9;16],93,21).map(|_|()),Err(INVALID));
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,93,21),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn plan027_cold_windows_outer_off_skips_optional_data_work(){
        let mut r=Registry{generation:873,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let ep=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,ep,93,21),OK);
        assert!(set_path_mtu(&mut r,h,ep,93,21,1400).is_ok());
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,93,21).unwrap();
            assert_eq!(m2_set_outer_repair_entry(&mut e,ep,93,21,false),Ok(()));
            let x=m2_effective_entry(&e,ep,93,21).unwrap();
            assert_eq!((x.v3_enabled,x.shadow_limit),(0,0));
            assert_eq!(x.feedback_page_limit,1024);
        }
        let mut ipv4=[0u8;90];ipv4[0]=0x45;
        ipv4[2..4].copy_from_slice(&90u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        let mut wire=[0u8;2048];
        let (used,seq,pn)=v3_seal_one(&r,h,ep,93,21,&ipv4,&mut wire).unwrap();
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert_eq!(m2_kernel_firstsend_entry(&mut e,ep,93,21,pn,seq,used,1),Ok(0));
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),0);
            let mut out=[0u8;2048];
            assert!(m2_next_repair_entry(&mut e,ep,93,21,&mut out).unwrap().is_none());
            assert_eq!(e.m2.as_ref().unwrap().repair_polls,0);
            assert_eq!(m2_effective_entry(&e,ep,93,21).unwrap().direction_fresh_confirmed,0);
            assert_eq!(m2_set_outer_repair_entry(&mut e,ep,93,21,true),Ok(()));
            assert_eq!(m2_effective_entry(&e,ep,93,21).unwrap().v3_enabled,1);
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,93,21),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_owner_real_native_prepare_commit_stop_generation_scoped(){
        let mut r=Registry{generation:11,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(h>>32,11);
        assert_eq!(r.entries[&h].lock().unwrap().phase,PH_PREPARED);
        assert_eq!(commit(&mut r,h,1,9,800),INVALID);
        assert_eq!(stop(&mut r,h),BAD_STAGE);
        assert_eq!(release(&mut r,h),BAD_STAGE);
        assert_eq!(commit(&mut r,h,0,0,800),OK);
        assert_eq!(r.entries[&h].lock().unwrap().phase,PH_ACTIVE);
        assert_eq!(commit(&mut r,h,0,0,800),BAD_STAGE);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(r.entries[&h].lock().unwrap().phase,PH_STOPPED);
        assert_eq!(release(&mut r,h),OK);
        assert_eq!(commit(&mut r,h,0,0,801),UNKNOWN);
        let prepared=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(abort(&mut r,prepared),OK);
        assert_eq!(abort(&mut r,prepared),UNKNOWN);
        let newer=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_ne!(newer,h);
        assert_eq!(stop(&mut r,h),UNKNOWN);
        assert_eq!(r.entries[&newer].lock().unwrap().phase,PH_PREPARED);
    }
    #[test]
    fn plan027a_v5_receive_inner_cold_only_narrows_tx_not_authenticated_rx(){
        let epoch=[2u8;16];
        let mut r=Registry{generation:760,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,[0u8;16],91,19),INVALID); // wrong epoch not authority
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        let before_rx=r.entries[&h].lock().unwrap().limit;
        // Negotiated outer/server record 1400, peer MSS1360. Local planned
        // inner=1250 requires wire=1250+31, cannot force whole owner Stop.
        assert_eq!(set_outer_inner_budget(&mut r,h,epoch,91,19,1460,1250),Ok(1250));
        {
            let e=r.entries[&h].lock().unwrap();
            assert_eq!(e.record_wire_limit,1281);
            assert_eq!(e.limit,before_rx,"authenticated RX window unchanged");
            assert_eq!(e.path_mtu,1460);
            assert!(e.path_mtu_is_outer);
            assert_eq!(normal_off_windows_budget(&e).unwrap().single_business_payload_mtu,1250);
        }
        assert_eq!(set_outer_inner_budget(&mut r,h,epoch,91,19,1460,1240),Err(BAD_STAGE));
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
        // Exact real source failure: Windows Fixed feature7, TLS receive
        // inner1273 and cold record1318, not unconditional invalid binding.
        #[cfg(feature="fec2_product_record")]
        {
            let mut fixed=cmd();
            fixed[4..6].copy_from_slice(&2u16.to_be_bytes());
            fixed[27..29].copy_from_slice(&7u16.to_be_bytes());
            let mut r=Registry{generation:761,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
            let h=allocate(&mut r,&cold(false),&fixed,false).unwrap();
            assert_eq!(commit(&mut r,h,0,0,500),OK);
            assert_eq!(bind_wintun(&mut r,h,epoch,93,21),OK);
            assert_eq!(set_outer_inner_budget(&mut r,h,epoch,93,21,1400,1273),Ok(1273));
            {
                let e=r.entries[&h].lock().unwrap();
                assert_eq!(e.record_wire_limit,1318);
                assert!(e.path_mtu_is_outer);
            }
            assert_eq!(quiesce_wintun(&mut r,h,epoch,93,21),OK);
            assert_eq!(stop(&mut r,h),OK);
            assert_eq!(release(&mut r,h),OK);
        }
    }
    #[test]
    fn m0_windows_owner_role_fec2_bad_handoff_stale_and_prevent_public_apply(){
        let mut r=Registry{generation:3,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        assert_eq!(allocate(&mut r,&cold(true),&cmd(),false),Err(INVALID));
        assert_eq!(allocate(&mut r,&cold(false),&cmd(),true),Err(INVALID));
        let mut bad=cmd();bad[27]=1;
        assert_eq!(allocate(&mut r,&cold(false),&bad,false),Err(INVALID));
        bad=cmd();bad[4..6].copy_from_slice(&2u16.to_be_bytes());
        bad[27..29].copy_from_slice(&7u16.to_be_bytes());
        let feature7=allocate(&mut r,&cold(false),&bad,false);
        if cfg!(feature="fec2_product_record"){
            let candidate=feature7.expect("feature7 candidate scope");
            assert_eq!(abort(&mut r,candidate),OK);
        }else{assert_eq!(feature7,Err(INVALID));}
        assert_eq!(PRODUCT_APPLIED,0);
        let good=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(stage(&mut r,good,500,&[]),INVALID);
        assert_eq!(stage(&mut r,good,500,&[0u8;9]),OK);
        assert_eq!(commit(&mut r,good,0,0,900),INVALID);
        assert_eq!(commit(&mut r,good,1,9,900),OK);
        assert_eq!(abort(&mut r,good),BAD_STAGE);
        assert_eq!(stage(&mut r,good,500,&[0u8;9]),BAD_STAGE);
        assert_eq!(stop(&mut r,good),OK);
        assert_eq!(release(&mut r,good),OK);
    }
    #[test]
    fn m0_windows_authenticated_generation_real_wintun_lease_stop_fence_and_stale(){
        let mut r=Registry{generation:91,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        // cold fixture uses [28..44] as logical_epoch; [44..60] is incarnation.
        let exact=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,exact,123,77),BAD_STAGE);
        assert_eq!(commit(&mut r,h,0,0,901),OK);
        assert_eq!(bind_wintun(&mut r,h,[0;16],123,77),INVALID);
        assert_eq!(bind_wintun(&mut r,h,[9;16],123,77),INVALID);
        assert_eq!(bind_wintun(&mut r,h,exact,0,77),INVALID);
        assert_eq!(bind_wintun(&mut r,h,exact,123,77),OK);
        assert_eq!(bind_wintun(&mut r,h,exact,123,77),BAD_STAGE);
        assert_eq!(stop(&mut r,h),STOP_INCOMPLETE);
        assert_eq!(release(&mut r,h),BAD_STAGE);
        assert_eq!(quiesce_wintun(&mut r,h,[9;16],123,77),INVALID);
        assert_eq!(quiesce_wintun(&mut r,h,exact,124,77),INVALID);
        assert_eq!(quiesce_wintun(&mut r,h,exact,123,78),INVALID);
        assert_eq!(stop(&mut r,h),STOP_INCOMPLETE);
        assert_eq!(quiesce_wintun(&mut r,h,exact,123,77),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
        assert_eq!(quiesce_wintun(&mut r,h,exact,123,77),UNKNOWN);
        let next=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_ne!(h,next);
        assert_eq!(bind_wintun(&mut r,h,exact,123,77),UNKNOWN);
        assert_eq!(PRODUCT_APPLIED,0);
    }

    #[test]
    fn m0_windows_owner_v3_real_m1_m3_aead_pn_replay_and_generation(){
        let mut r=Registry{generation:101,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let client=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let server=allocate(&mut r,&cold(true),&cmd(),true).unwrap();
        // Synthetic unit credentials do NOT authorize Windows product;
        // positive record bytes still pass the actual M3 AEAD/PN and M1
        // immutable FrozenRecord/borrowed owner queues (not a mock cipher).
        assert_eq!(commit(&mut r,client,0,0,500),OK);
        assert_eq!(commit(&mut r,server,0,0,500),OK);
        let epoch=[2u8;16];
        assert_eq!(v3_seal_one(&mut r,client,epoch,7,11,&[0x45;40],&mut [0;256]),
            Err(INVALID)); // cannot seal without real original Wintun bind
        assert_eq!(bind_wintun(&mut r,client,epoch,7,11),OK);
        assert_eq!(bind_wintun(&mut r,server,epoch,8,12),OK);
        assert!(set_path_mtu(&mut r,client,epoch,7,11,1400).is_ok());
        assert!(set_path_mtu(&mut r,server,epoch,8,12,1400).is_ok());
        let mut packet=[0u8;40];packet[0]=0x45;packet[2..4].copy_from_slice(&40u16.to_be_bytes());
        packet[8]=64;packet[9]=17;
        let mut encrypted=[0u8;256];
        let (n,seq,pn)=v3_seal_one(&mut r,client,epoch,7,11,&packet,&mut encrypted).unwrap();
        assert_eq!(n,packet.len()+FIXED_WIRE_OVERHEAD);
        assert_eq!(pn,0);
        assert_ne!(&encrypted[..n],packet.as_slice());
        let mut output=[0u8;256];
        let used=v3_open_one(&mut r,server,epoch,8,12,seq,&encrypted[..n],&mut output).unwrap();
        assert_eq!(&output[..used],packet.as_slice());
        assert_eq!(v3_open_one(&mut r,server,epoch,8,12,seq,&encrypted[..n],&mut output),Err(INVALID));
        let mut tampered=encrypted;
        tampered[n-1]^=1;
        assert_eq!(v3_open_one(&mut r,server,epoch,8,12,seq+n as u32,&tampered[..n],&mut output),Err(INVALID));
        assert_eq!(v3_seal_one(&mut r,client,[9;16],7,11,&packet,&mut encrypted),Err(INVALID));
        assert_eq!(v3_seal_one(&mut r,client,epoch,9,11,&packet,&mut encrypted),Err(INVALID));
        // Actual same M1 FrozenRecord/M3 AEAD/PN: beyond the obsolete 512B
        // smoke limit, then a newer authenticated TCP record arriving FIRST.
        // The gap must not make the newer independent business packet wait.
        let mut large=vec![0x42u8;1100];
        large[0]=0x45;large[2..4].copy_from_slice(&1100u16.to_be_bytes());
        large[8]=64;large[9]=17;
        let mut small=[0u8;84];
        small[0]=0x45;small[2..4].copy_from_slice(&84u16.to_be_bytes());
        small[8]=64;small[9]=17;
        let mut big_cipher=[0u8;2048];
        let mut small_cipher=[0u8;2048];
        let (big_len,big_seq,big_pn)=v3_seal_one(
            &r,client,epoch,7,11,&large,&mut big_cipher).unwrap();
        let (short_len,short_seq,short_pn)=v3_seal_one(
            &r,client,epoch,7,11,&small,&mut small_cipher).unwrap();
        assert_eq!(big_len,large.len()+FIXED_WIRE_OVERHEAD);
        assert_eq!(short_seq,big_seq+big_len as u32);
        assert_eq!((big_pn,short_pn),(1,2));
        let mut plaintext=[0u8;2048];
        let first=v3_open_one(&r,server,epoch,8,12,short_seq,
            &small_cipher[..short_len],&mut plaintext).unwrap();
        assert_eq!(&plaintext[..first],small.as_slice());
        assert_eq!(v3_open_one(&r,server,epoch,8,12,short_seq,
            &small_cipher[..short_len],&mut plaintext),Err(INVALID));
        let late=v3_open_one(&r,server,epoch,8,12,big_seq,
            &big_cipher[..big_len],&mut plaintext).unwrap();
        assert_eq!(&plaintext[..late],large.as_slice());

        assert_eq!(quiesce_wintun(&mut r,client,epoch,7,11),OK);
        assert_eq!(v3_seal_one(&mut r,client,epoch,7,11,&packet,&mut encrypted),Err(INVALID));
        assert_eq!(stop(&mut r,client),OK);
        assert_eq!(release(&mut r,client),OK);
        // Registry lookup after the exact generation was released must be UNKNOWN,
        // not an admitted stale record or an already-present inactive session.
        assert_eq!(v3_seal_one(&mut r,client,epoch,7,11,&packet,&mut encrypted),Err(UNKNOWN));
        assert_eq!(quiesce_wintun(&mut r,server,epoch,8,12),OK);
        assert_eq!(stop(&mut r,server),OK);
        assert_eq!(release(&mut r,server),OK);
    }

    #[test]
    fn win_v3_half_sampling_is_mixed_bounded_and_repair_is_single(){
        let lane=wbd_types::LaneKey{
            tunnel:wbd_types::TunnelKey{slot:3,generation:11},
            slot:9,generation:2,
        };
        let selected=(0..4096u64).filter(|pn|
            win_v3_admit_shadow(*pn,lane,MonoNs(2_000_000_000))
        ).count();
        assert!((1800..2300).contains(&selected));
        assert_eq!(MAX_M2_FROZEN,24_576);
        assert_eq!(WIN_NORMAL_M2_MIN_RETAIN_NS,1_200_000_000);
        assert_eq!(wbd_recovery::receipt::OUTER_REPAIR_ATTEMPT_LIMIT,1);
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn m0_windows_ipv6_v5_normal_fixed_and_auto_protected_frames(){
        use wbd_platform::ipv6_tcp;
        for (generation,fixed,auto,inner,frame_len) in
            [(9291,false,false,1369u16,1474usize),(9292,true,false,1355,1470),
             (9294,true,true,1175,1290)]{
            let mut r=Registry{generation,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
            let mut cmd=carrier::ipv6_command(41001,fixed);
            // Auto: 1460-byte path and negotiated 1400-byte TLS record
            // limit, but the peer omitted its MSS. The implicit 1220 cap
            // must survive profile selection, pipeline and owner staging.
            if auto{cmd[48..50].copy_from_slice(&1220u16.to_be_bytes());cmd[50]=0;}
            let h=allocate(&mut r,&cold(false),&cmd,false).unwrap();
            let epoch=[2;16];
            assert_eq!(commit(&mut r,h,0,0,500),OK);
            assert_eq!(bind_wintun(&mut r,h,epoch,93,21),OK);
            assert_eq!(set_outer_inner_budget(&mut r,h,epoch,93,21,1279,1100),Err(INVALID));
            assert_eq!(set_outer_inner_budget(&mut r,h,epoch,93,21,1460,inner),Ok(u32::from(inner)));
            let mut plain=vec![0u8;usize::from(inner)];
            plain[0]=0x45;plain[2..4].copy_from_slice(&inner.to_be_bytes());
            plain[8]=64;plain[9]=17;
            let mut wire=[0u8;2048];
            let (flow,used,seq)={
                let mut e=r.entries[&h].lock().unwrap();
                assert_eq!(e.record_wire_limit,if auto{1220}else{1400});
                m2_arm_entry(&mut e,epoch,93,21).unwrap();
                if auto{
                    native_runtime::configure_native_auto(&mut e,Some(false)).unwrap();
                    assert!(e.m2.as_ref().unwrap().auto_low_rate_mode);
                    let a=e.auto_actor.as_ref().unwrap();
                    assert_eq!((a.profile(),a.revision()),(6,1));
                    assert_eq!(m2_effective_entry(&e,epoch,93,21).unwrap().business_ipv4_mtu,
                        u32::from(inner));
                }
                let (used,seq,pn)=if fixed{
                    fec2::stage_fixed_source_entry(&mut e,epoch,93,21,&plain,&mut wire).unwrap()
                }else{v3_seal_entry(&mut e,epoch,93,21,&plain,&mut wire).unwrap()};
                assert_eq!(e.m2.as_ref().unwrap().pending[&RecordPn(pn)].bytes(),&wire[..used]);
                m2_kernel_firstsend_entry(&mut e,epoch,93,21,pn,seq,used,1).unwrap();
                let budget=m2_repair_frame_budget(e.path_mtu,e.path_mtu_is_outer,
                    carrier::record_offset(&e.flow));
                assert_eq!(budget.outer_mtu,1474);
                (e.flow,used,seq)
            };
            let tx=carrier::Tx{flow:&flow,source_mac:[2;6],next_hop_mac:[4;6],mtu:1460};
            let mut scratch=[0u8;1536];
            let frame=tx.frame(seq,500,0,carrier::Payload::Record(&wire[..used]),&mut scratch).unwrap();
            assert_eq!(frame.len(),frame_len);
            let ip=carrier::ethernet(&flow,frame).unwrap();
            let data=ipv6_tcp::parse_data_packet(ip,ipv6_tcp::TrustedRx{
                tuple:flow.ipv6_tuple(false),mtu:1460,authenticated_options:None}).unwrap();
            assert_eq!(data.ciphertext,&wire[..used]);
            if !fixed{
                let server=allocate(&mut r,&cold(true),&cmd,true).unwrap();
                assert_eq!(commit(&mut r,server,0,0,500),OK);
                assert_eq!(bind_wintun(&mut r,server,epoch,94,22),OK);
                assert_eq!(set_outer_inner_budget(&mut r,server,epoch,94,22,1460,inner),
                    Ok(u32::from(inner)));
                let mut out=[0u8;2048];
                let n=v3_open_one(&r,server,epoch,94,22,data.seq32,data.ciphertext,&mut out).unwrap();
                assert_eq!(&out[..n],plain.as_slice());
                assert_eq!(v3_open_one(&r,server,epoch,94,22,data.seq32,data.ciphertext,
                    &mut out),Err(INVALID));
                assert_eq!(quiesce_wintun(&mut r,server,epoch,94,22),OK);
                assert_eq!(stop(&mut r,server),OK);
                assert_eq!(release(&mut r,server),OK);
            }
            assert_eq!(quiesce_wintun(&mut r,h,epoch,93,21),OK);
            assert_eq!(stop(&mut r,h),OK);
            assert_eq!(release(&mut r,h),OK);
        }
    }
    #[cfg(feature="fec2_product_record")]
    #[test]
    fn m0_windows_m2_v5_ipv4_mtu_charges_full_ethernet_repair(){
        use wbd_platform::ipv4_tcp::{self,Ipv4Tuple,PacketPersona,Presentation};
        use wbd_recovery::budget::{BudgetError,RepairBudget};

        assert_eq!(m2_repair_frame_budget(1460,false,54).outer_mtu,1514);
        // Exercise both original protected M1 modes with real frozen
        // ciphertext. Only the native IO completion is simulated here.
        for (generation,fixed,inner_len,expected_ip_len) in
            [(9121,false,1389u16,1460usize),(9122,true,1375,1456)] {
            let mut r=Registry{generation,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
            let mut prepared=cold(false);
            prepared[60..62].copy_from_slice(&1420u16.to_be_bytes());
            prepared[62..64].copy_from_slice(&1420u16.to_be_bytes());
            let mut command=cmd();
            command[24..26].copy_from_slice(&1420u16.to_be_bytes());
            if fixed{
                command[4..6].copy_from_slice(&2u16.to_be_bytes());
                command[27..29].copy_from_slice(&7u16.to_be_bytes());
            }
            let h=allocate(&mut r,&prepared,&command,false).unwrap();
            let epoch=[2;16];
            assert_eq!(commit(&mut r,h,0,0,500),OK);
            assert_eq!(bind_wintun(&mut r,h,epoch,93,21),OK);
            assert_eq!(set_outer_inner_budget(&mut r,h,epoch,93,21,1460,inner_len),
                Ok(u32::from(inner_len)));
            let mut plain=vec![0u8;usize::from(inner_len)];
            plain[0]=0x45;
            plain[2..4].copy_from_slice(&inner_len.to_be_bytes());
            plain[8]=64;plain[9]=17;
            let mut wire=[0u8;2048];
            let (frozen,direction,limit)={
                let mut e=r.entries[&h].lock().unwrap();
                m2_arm_entry(&mut e,epoch,93,21).unwrap();
                let (used,seq,pn)=if fixed{
                    fec2::stage_fixed_source_entry(&mut e,epoch,93,21,&plain,&mut wire).unwrap()
                }else{
                    v3_seal_entry(&mut e,epoch,93,21,&plain,&mut wire).unwrap()
                };
                let m=e.m2.as_ref().unwrap();
                let frozen=m.pending[&RecordPn(pn)].clone();
                let direction=m.direction;
                assert_eq!(frozen.bytes(),&wire[..used]);
                m2_kernel_firstsend_entry(&mut e,epoch,93,21,pn,seq,used,1).unwrap();
                let limit=m2_repair_frame_budget(e.path_mtu,e.path_mtu_is_outer,carrier::record_offset(&e.flow));
                (frozen,direction,limit)
            };
            let tuple=Ipv4Tuple{
                src_ip:&[10,25,0,2],dst_ip:&[10,25,0,1],src_port:41001,dst_port:443,
            };
            let presentation=Presentation{ack32:500,advertised_window:65535,
                ip_id:1,persona:PacketPersona::Windows11};
            let mut packet=[0;2048];
            let ip=ipv4_tcp::build(tuple,presentation,&frozen,None,1460,&mut packet).unwrap();
            assert_eq!(ip.len(),expected_ip_len);
            let ethernet_bytes=(ip.len()+14) as u64;
            assert_eq!(ethernet_bytes,(frozen.bytes().len()+54) as u64);
            assert_eq!(limit.outer_mtu,1474);
            assert!(ethernet_bytes>1460);
            assert!(matches!(
                ipv4_tcp::build(tuple,presentation,&frozen,None,expected_ip_len-1,&mut packet),
                Err(ipv4_tcp::PacketError::MtuExceeded{..})));

            let meta=frozen.metadata();
            let mut shadow=ReceiptState::new(meta.lane,ReceiptConfig{
                max_shadow_entries:2,pto_ns:810_000_000,reorder_window_ns:20_000_000,
            }).unwrap();
            shadow.enable_opportunistic_v3().unwrap();
            shadow.on_sent(frozen,MonoNs(1),MonoNs(300_000_000)).unwrap();
            assert!(shadow.on_outer_gap_hint(meta.pn,MonoNs(50_000_000)));
            let due=shadow.next_deadline().unwrap();
            let candidate=shadow.on_timer(due).candidates.remove(0);
            // Exact pre/post unit difference, no changed long-run credit;
            // new packet bigger than IPv4 MTU still cannot reserve/send.
            for (cfg,should_admit) in [(RepairBudgetConfig{outer_mtu:1460,..limit},false),
                (limit,true)] {
                let mut budget=RepairBudget::new(direction,cfg,MonoNs(0)).unwrap();
                budget.enable_opportunistic_v3();
                budget.on_fresh_accepted(1_000_000,MonoNs(1)).unwrap();
                assert_eq!(budget.snapshot().epoch_repair_limit,100_000);
                assert_eq!(budget.snapshot().pacer_burst_limit,cfg.outer_mtu*8);
                assert_eq!(budget.reserve(&candidate,1475,due),Err(BudgetError::InvalidFrame));
                let reservation=budget.reserve(&candidate,ethernet_bytes,due);
                if should_admit{
                    budget.on_send_result(reservation.unwrap(),RepairSendResult::Accepted,due).unwrap();
                    assert_eq!(budget.snapshot().charged_repair_bytes,ethernet_bytes);
                }else{
                    assert_eq!(reservation,Err(BudgetError::InvalidFrame));
                }
            }
            assert_eq!(quiesce_wintun(&mut r,h,epoch,93,21),OK);
            assert_eq!(stop(&mut r,h),OK);
            assert_eq!(release(&mut r,h),OK);
        }
    }

    #[test]
    fn m0_windows_m2_v3_no_unsolicited_pto_repair_and_owned_stop(){
        // Original-Windows feature3 owner, real frozen firstsend and M2
        // shadow. W168 opportunistic-v3 MUST NOT turn an elapsed PTO into
        // plaintext refresh, new PN, fabricated ACK, or two blind repairs.
        use std::time::Duration;
        let mut r=Registry{generation:399,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let epoch=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        assert!(set_path_mtu(&mut r,h,epoch,91,19,1400).is_ok());
        let mut ipv4=[0u8;90];ipv4[0]=0x45;
        ipv4[2..4].copy_from_slice(&90u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        let mut wire=[0u8;2048];
        {
            let mut entry=r.entries[&h].lock().unwrap();
            assert_eq!(m2_arm_entry(&mut entry,epoch,91,19),Ok(()),
                "original M2 bootstrap must admit current generation");
            assert!(entry.m2.as_ref().unwrap().shadow.timing_snapshot().is_some());
            assert_eq!(entry.m2.as_ref().unwrap().shadow.policy_limits().1,MAX_M2_FROZEN);
        }
        let (used,seq,pn)=v3_seal_one(&r,h,epoch,91,19,&ipv4,&mut wire).unwrap();
        assert_eq!(pn,0);
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert_eq!(m2_kernel_firstsend_entry(&mut e,epoch,91,19,pn,seq,used,1),Ok(1));
        }
        std::thread::sleep(Duration::from_millis(95));
        let mut candidate=[0u8;2048];
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert!(m2_next_repair_entry(&mut e,epoch,91,19,&mut candidate)
                .unwrap().is_none(),"W168 v3 must not invent PTO repair without authenticated mature negative");
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),1);
            assert!(e.m2.as_ref().unwrap().in_flight.is_none());
        }
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
        assert_eq!(v3_seal_one(&r,h,epoch,91,19,&ipv4,&mut wire),Err(UNKNOWN));
    }

    #[cfg(feature="fec2_product_record")]
    #[test]
    fn plan027_windows_old_m2_receipt_rejected_after_authenticated_open(){
        use wbd_codec::{ControlTlv,Receipt,ReceiptPage};
        // Use the same production M1 frozen owner and genuine AEAD/PN
        // crypto. Test fixture cold is NOT original TLS and proves no OS
        // public connection, only exact-source recovery state transitions.
        let mut r=Registry{generation:301,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let client=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let server=allocate(&mut r,&cold(true),&cmd(),true).unwrap();
        let epoch=[2u8;16];
        assert_eq!(commit(&mut r,client,0,0,500),OK);
        assert_eq!(commit(&mut r,server,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,client,epoch,71,91),OK);
        assert_eq!(bind_wintun(&mut r,server,epoch,72,92),OK);
        assert!(set_path_mtu(&mut r,client,epoch,71,91,1400).is_ok());
        assert!(set_path_mtu(&mut r,server,epoch,72,92,1400).is_ok());
        {
            let mut e=r.entries[&client].lock().unwrap();
            assert_eq!(m2_arm_entry(&mut e,[9;16],71,91),Err(BAD_STAGE));
            assert!(m2_arm_entry(&mut e,epoch,71,91).is_ok());
            assert_eq!(m2_arm_entry(&mut e,epoch,71,91),Err(BAD_STAGE));
        }
        let mut ipv4=[0u8;80];ipv4[0]=0x45;
        ipv4[2..4].copy_from_slice(&80u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        let mut wire=[0u8;2048];
        let (size,seq,pn)=v3_seal_one(
            &r,client,epoch,71,91,&ipv4,&mut wire).unwrap();
        let selected={
            let e=r.entries[&client].lock().unwrap();
            usize::from(win_v3_sample(pn,e.m2.as_ref().unwrap().route.outbound_lane()))
        };
        {
            let e=r.entries[&client].lock().unwrap();
            let m=e.m2.as_ref().unwrap();
            assert_eq!(m.shadow.outstanding(),0); // sealing is NOT kernel send
            assert_eq!(m.pending.len(),1); // same immutable M1 frozen handle
            assert_eq!(m.pending[&RecordPn(pn)].bytes(),&wire[..size]);
        }
        {
            let mut e=r.entries[&client].lock().unwrap();
            assert_eq!(m2_kernel_firstsend_entry(
                &mut e,epoch,71,91,pn,seq,size+1,1),Err(INVALID));
            assert_eq!(m2_kernel_firstsend_entry(
                &mut e,epoch,71,91,pn,seq,size,1),Ok(selected as u32));
            assert_eq!(m2_kernel_firstsend_entry(
                &mut e,epoch,71,91,pn,seq,size,1),Err(INVALID));
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),selected);
        }
        // TCP presentation ACK never enters this recovery state.
        let mut bitmap=[0u8;32];bitmap[0]=1;
        let receipt=wbd_codec::encode_control(&[ControlTlv::Receipt(Receipt{
            largest_data_pn:pn,ack_delay_us:0,report_seq:1,
            pages:vec![ReceiptPage{base_pn:0,bitmap}]
        })],512).unwrap();
        let (rseq,rwire)={
            let mut e=r.entries[&server].lock().unwrap();
            let slab=e.arena.allocate().unwrap();
            let budget=normal_off_windows_budget(&e).unwrap();
            let (_,seq,len)=e.owner.seal_original_authenticated_receipt(
                slab,&receipt,budget,0,MonoNs(0)).unwrap();
            let storage=std::mem::take(&mut e.tx_scratch);
            let batch=e.owner.drain_tx(MonoNs(0),storage)
                .unwrap_or_else(|_|panic!("same protected M1 control missing"));
            let out={
                let rows=e.owner.checked_tx_ready(&batch).unwrap();
                assert_eq!(rows.len(),1);
                assert_eq!(rows[0].record.bytes().len(),len);
                rows[0].record.bytes().to_vec()
            };
            e.tx_scratch=batch.recycle();
            (seq,out)
        };
        let mut tamper=rwire.clone();*tamper.last_mut().unwrap()^=1;
        let mut plain=[0u8;2048];
        assert_eq!(v5_open_record_one(&r,client,epoch,71,91,rseq,
            &tamper,&mut plain),Err(INVALID));
        assert_eq!(r.entries[&client].lock().unwrap()
            .m2.as_ref().unwrap().shadow.outstanding(),selected);
        assert_eq!(v5_open_record_one(&r,client,epoch,71,91,rseq,
            &rwire,&mut plain),Err(INVALID)); // retired M2 receipt
        assert_eq!(r.entries[&client].lock().unwrap()
            .m2.as_ref().unwrap().shadow.outstanding(),selected);
        assert_eq!(v5_open_record_one(&r,client,epoch,71,91,rseq,
            &rwire,&mut plain),Err(INVALID)); // PN replay not receipt reapply
        {
            let e=r.entries[&client].lock().unwrap();
            assert!(e.authenticated_kind1.is_empty()); // consumed scoped M2
        }
        assert_eq!(quiesce_wintun(&mut r,client,epoch,71,91),OK);
        assert_eq!(stop(&mut r,client),OK);
        assert_eq!(release(&mut r,client),OK);
        assert_eq!(quiesce_wintun(&mut r,server,epoch,72,92),OK);
        assert_eq!(stop(&mut r,server),OK);
        assert_eq!(release(&mut r,server),OK);
    }

    #[cfg(feature="fec2_product_record")]
    #[test]
    fn m0_windows_original_m3_kind1_aead_unique_pn_stages_only_once_then_stop_retires(){
        use wbd_codec::{ControlTlv,Receipt,ReceiptPage};
        let mut r=Registry{generation:201,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let server=allocate(&mut r,&cold(true),&cmd(),true).unwrap();
        let client=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,server,0,0,500),OK);
        assert_eq!(commit(&mut r,client,0,0,500),OK);
        let epoch=[2u8;16];
        assert_eq!(bind_wintun(&mut r,server,epoch,9,13),OK);
        assert_eq!(bind_wintun(&mut r,client,epoch,8,12),OK);
        assert!(set_path_mtu(&mut r,server,epoch,9,13,1400).is_ok());
        assert!(set_path_mtu(&mut r,client,epoch,8,12,1400).is_ok());
        let mut bitmap=[0u8;32];bitmap[0]=1;
        let control= wbd_codec::encode_control(&[ControlTlv::Receipt(Receipt{
            largest_data_pn:0,ack_delay_us:0,report_seq:1,
            pages:vec![ReceiptPage{base_pn:0,bitmap}],
        })],512).unwrap();
        let (seq,pn,wire)={
            let lane=r.entries.get(&server).unwrap();
            let mut e=lane.lock().unwrap();
            let budget=normal_off_windows_budget(&e).unwrap();
            let slab=e.arena.allocate().unwrap();
            let (pn,seq,used)=e.owner.seal_original_authenticated_receipt(
                slab,&control,budget,0,MonoNs(0)).unwrap();
            let storage=std::mem::take(&mut e.tx_scratch);
            let batch=e.owner.drain_tx(MonoNs(0),storage)
                .unwrap_or_else(|_|panic!("actual M1 TX batch must drain"));
            let wire={
                let ready=e.owner.checked_tx_ready(&batch).unwrap();
                assert_eq!(ready.len(),1);
                assert_eq!(ready[0].record.bytes().len(),used);
                ready[0].record.bytes().to_vec()
            };
            e.tx_scratch=batch.recycle();
            (seq,pn,wire)
        };
        assert_eq!(pn,0);
        assert!(wire.len()>FIXED_WIRE_OVERHEAD);
        assert_ne!(&wire[..control.len()],control.as_slice());
        let mut out=[0u8;2048];
        // Legacy v3 boundary publishes business IPv4 ONLY. Exact same
        // replay opener retains the authenticated kind1 for future M2.
        assert_eq!(v5_open_record_one(&r,client,epoch,8,12,seq,&wire,&mut out),
            Ok((0,2,0)));
        {
            let e=r.entries.get(&client).unwrap().lock().unwrap();
            assert_eq!(e.authenticated_kind1.len(),1);
            let (opened_pn,receipt)=e.authenticated_kind1.front().unwrap();
            assert_eq!(*opened_pn,0);
            assert_eq!(receipt.report_seq,1);
            assert_eq!(receipt.pages.len(),1);
            assert_eq!(receipt.pages[0].bitmap[0],1);
        }
        assert_eq!(v3_open_one(&r,client,epoch,8,12,seq,&wire,&mut out),Err(INVALID));
        assert_eq!(r.entries[&client].lock().unwrap().authenticated_kind1.len(),1);
        let mut corrupt=wire.clone();*corrupt.last_mut().unwrap()^=1;
        assert_eq!(v3_open_one(&r,client,epoch,8,12,seq+wire.len() as u32,
            &corrupt,&mut out),Err(INVALID));
        assert_eq!(r.entries[&client].lock().unwrap().authenticated_kind1.len(),1);
        assert_eq!(quiesce_wintun(&mut r,client,epoch,8,12),OK);
        assert_eq!(stop(&mut r,client),OK);
        assert_eq!(r.entries[&client].lock().unwrap().authenticated_kind1.len(),0);
        assert_eq!(release(&mut r,client),OK);
        assert_eq!(quiesce_wintun(&mut r,server,epoch,9,13),OK);
        assert_eq!(stop(&mut r,server),OK);
        assert_eq!(release(&mut r,server),OK);
    }

    #[test]
    fn m0_windows_m2_short_feedback_output_does_not_burn_original_tx_sequence(){
        // A deterministic real-M1 sealing boundary, no fake peer delivery.
        // The previous code sealed kind1 BEFORE discovering that out was too
        // short, returned Ok(None), and silently skipped one TCP wire span.
        let mut r=Registry{generation:590,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let epoch=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        assert!(set_path_mtu(&mut r,h,epoch,91,19,1400).is_ok());
        let mut ipv4=[0u8;90];ipv4[0]=0x45;
        ipv4[2..4].copy_from_slice(&90u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert!(m2_arm_entry(&mut e,epoch,91,19).is_ok());
        }
        let mut first=[0u8;2048];
        let (first_len,first_seq,_pn)=v3_seal_one(
            &r,h,epoch,91,19,&ipv4,&mut first).unwrap();
        // Inject a verified-M3 DATA observation *only* into this internal
        // unit fixture's feedback state. This is not an OS product PASS.
        {
            let mut e=r.entries[&h].lock().unwrap();
            e.m2.as_mut().unwrap().feedback.on_authenticated_data(
                RecordPn(19),m2_clock());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut short=[0u8;64]; // encoded kind1 (one page) cannot fit
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert_eq!(m2_next_feedback_entry(
                &mut e,epoch,91,19,&mut short),Ok(None));
            assert!(e.m2.as_ref().unwrap().feedback_pending.is_none());
        }
        let mut second=[0u8;2048];
        let (_second_len,second_seq,_)=v3_seal_one(
            &r,h,epoch,91,19,&ipv4,&mut second).unwrap();
        assert_eq!(second_seq,first_seq.wrapping_add(first_len as u32),
            "unsent M2 draft must never create a hidden Rust/Go seq gap");
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn m0_windows_native_original_source_batch_preflights_all_then_contiguous_m1(){
        assert_eq!(std::mem::size_of::<WbdWindowsOriginalSourceInput>(),2056);
        assert_eq!(std::mem::size_of::<WbdWindowsOriginalSourceOutput>(),2064);
        let mut r=Registry{generation:611,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let ep=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,ep,81,18),OK);
        assert!(set_path_mtu(&mut r,h,ep,81,18,1400).is_ok());
        let mut e=r.entries[&h].lock().unwrap();
        m2_arm_entry(&mut e,ep,81,18).unwrap();
        let make=|seed:u8|{
            let mut ipv4=[0u8;2048];
            ipv4[0]=0x45;
            ipv4[2..4].copy_from_slice(&90u16.to_be_bytes());
            ipv4[8]=64;ipv4[9]=17;
            ipv4[20]=seed;
            WbdWindowsOriginalSourceInput{
                length:90,reserved:0,ipv4,
            }
        };
        let inputs=[make(1),make(2),make(3),make(4)];
        let empty=||WbdWindowsOriginalSourceOutput{
            used:0,seq:0,pn:0,wire:[0;2048],
        };
        let mut out=[empty(),empty(),empty(),empty()];
        let mut invalid=inputs;
        invalid[3].reserved=1;
        assert_eq!(original_source_batch_entry(
            &mut e,ep,81,18,&invalid,&mut out),(INVALID,0));
        assert!(e.m2.as_ref().unwrap().pending.is_empty(),
            "batch input error may not spend even first original PN");
        let (status,n)=original_source_batch_entry(
            &mut e,ep,81,18,&inputs,&mut out);
        assert_eq!((status,n),(OK,4));
        let mut distinct=BTreeSet::new();
        for (i,row) in out.iter().enumerate(){
            assert_eq!(row.used,121);
            assert!(distinct.insert(row.pn));
            if i>0{
                assert_eq!(row.seq,
                    out[i-1].seq.wrapping_add(out[i-1].used));
            }
        }
        assert_eq!(e.m2.as_ref().unwrap().pending.len(),4,
            "only genuine future NPF firstsend callbacks can give F credit");
        assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),0);
        // Explicitly settle original pending PNs as Uncertain for this
        // native unit: no fake Accepted/F credit, no frozen staging
        // retained into owned Stop, and no reusable nonce/SEQ.
        for row in &out{
            m2_kernel_firstsend_entry(&mut e,ep,81,18,
                row.pn,row.seq,row.used as usize,2).unwrap();
        }
        assert!(e.m2.as_ref().unwrap().pending.is_empty());
        assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),0);
        drop(e);
        assert_eq!(quiesce_wintun(&mut r,h,ep,81,18),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_native_m1_ready_batch_sixteen_then_sparse(){
        let mut r=Registry{generation:612,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let ep=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,ep,81,18),OK);
        assert!(set_path_mtu(&mut r,h,ep,81,18,1400).is_ok());
        let mut e=r.entries[&h].lock().unwrap();
        m2_arm_entry(&mut e,ep,81,18).unwrap();
        let budget=normal_off_windows_budget(&e).unwrap();
        let mut next_seq=None;
        let mut next_pn=None;
        for count in [16usize,1,8]{
            let now=m2_clock();
            let mut meta=[(0u64,0u32,0usize);16];
            let mut wire=[[0u8;2048];16];
            for (i,slot) in meta[..count].iter_mut().enumerate(){
                let mut ipv4=[0u8;90];
                ipv4[0]=0x45;
                ipv4[2..4].copy_from_slice(&90u16.to_be_bytes());
                ipv4[8]=64;ipv4[9]=17;ipv4[20]=i as u8;
                let pad=if i%2==0{0}else{11};
                *slot=v3_queue_source(&mut e,&ipv4,budget,now,pad,2048).unwrap();
                let (pn,seq,used)=*slot;
                if let Some(p)=next_pn{assert_eq!(pn,p)}
                if let Some(s)=next_seq{assert_eq!(seq,s)}
                assert_eq!(used,90+FIXED_WIRE_OVERHEAD+pad);
                next_pn=Some(pn+1);
                next_seq=Some(seq.wrapping_add(used as u32));
            }
            assert!(e.m2.as_ref().unwrap().pending.is_empty());
            v3_drain_sources(&mut e,now,&meta[..count],|i,bytes|{
                wire[i][..bytes.len()].copy_from_slice(bytes);
            }).unwrap();
            assert_eq!(e.m2.as_ref().unwrap().pending.len(),count);
            assert!(e.tx_scratch.is_empty());
            assert!(e.tx_scratch.capacity()>=16);
            for (i,&(pn,seq,used)) in meta[..count].iter().enumerate(){
                assert_eq!(e.m2.as_ref().unwrap().pending[&RecordPn(pn)].bytes(),&wire[i][..used]);
                m2_kernel_firstsend_entry(&mut e,ep,81,18,pn,seq,used,2).unwrap();
            }
            assert!(e.m2.as_ref().unwrap().pending.is_empty());
        }
        drop(e);
        assert_eq!(quiesce_wintun(&mut r,h,ep,81,18),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn m0_windows_native_off_loan_spans_driver_without_pending_clones(){
        let mut r=Registry{generation:614,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let ep=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,ep,81,18),OK);
        assert!(set_path_mtu(&mut r,h,ep,81,18,1400).is_ok());
        let mut e=r.entries[&h].lock().unwrap();
        m2_arm_entry(&mut e,ep,81,18).unwrap();
        assert!(!v3_native_off_loan(&e));
        m2_set_outer_repair_entry(&mut e,ep,81,18,false).unwrap();
        assert!(v3_native_off_loan(&e));
        let budget=normal_off_windows_budget(&e).unwrap();
        let mut frame=[0u8;90];frame[0]=0x45;
        frame[2..4].copy_from_slice(&90u16.to_be_bytes());
        frame[8]=64;frame[9]=17;
        for count in [16usize,1,8]{
            let now=m2_clock();
            let mut meta=[(0u64,0u32,0usize);16];
            let mut wire=[[0u8;2048];16];
            for (i,row) in meta[..count].iter_mut().enumerate(){
                frame[20]=i as u8;
                *row=v3_queue_source(&mut e,&frame,budget,now,0,2048).unwrap();
            }
            let loan=v3_drain_source_loan(&mut e,now,&meta[..count],false,|i,bytes|{
                wire[i][..bytes.len()].copy_from_slice(bytes);
            }).unwrap();
            assert!(e.m2.as_ref().unwrap().pending.is_empty());
            assert!(e.tx_scratch.is_empty());
            // The real original dispatch owns the frozen bytes until the
            // synchronous driver's return; no extra shadow/pending handle.
            let ready=e.owner.checked_tx_ready(&loan).unwrap();
            for (i,row) in ready.iter().enumerate(){
                assert_eq!(row.record.bytes(),&wire[i][..meta[i].2]);
            }
            v3_finish_native_off_loan(&mut e,ep,81,18,loan).unwrap();
            assert!(e.m2.as_ref().unwrap().pending.is_empty());
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),0);
            assert!(e.tx_scratch.capacity()>=16);
            // FFI cannot re-report a synchronous native loan as new DATA.
            let (pn,seq,used)=meta[0];
            assert_eq!(m2_kernel_firstsend_entry(&mut e,ep,81,18,pn,seq,used,1),Err(INVALID));
        }
        drop(e);
        assert_eq!(quiesce_wintun(&mut r,h,ep,81,18),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_m2_batch_validates_entire_original_seq_and_uncertain_once(){
        assert_eq!(std::mem::size_of::<WbdWindowsM2FirstsendResult>(),24);
        let mut r=Registry{generation:601,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let ep=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,ep,81,18),OK);
        assert!(set_path_mtu(&mut r,h,ep,81,18,1400).is_ok());
        let mut e=r.entries[&h].lock().unwrap();
        m2_arm_entry(&mut e,ep,81,18).unwrap();
        let mut frame=[0u8;90];frame[0]=0x45;
        frame[2..4].copy_from_slice(&90u16.to_be_bytes());
        frame[8]=64;frame[9]=17;
        let mut dst=[0u8;2048];
        let (n1,seq1,pn1)=v3_seal_entry(
            &mut e,ep,81,18,&frame,&mut dst).unwrap();
        let (n2,seq2,pn2)=v3_seal_entry(
            &mut e,ep,81,18,&frame,&mut dst).unwrap();
        assert_eq!(seq2,seq1.wrapping_add(n1 as u32));
        let a=WbdWindowsM2FirstsendResult{
            pn:pn1,seq:seq1,wire_len:n1 as u32,outcome:1,reserved:0};
        let b=WbdWindowsM2FirstsendResult{
            pn:pn2,seq:seq2,wire_len:n2 as u32,outcome:2,reserved:0};
        assert_eq!(m2_kernel_firstsend_batch_entry(
            &mut e,ep,81,18,&[a,a]),(INVALID,0,0));
        assert_eq!(m2_kernel_firstsend_batch_entry(
            &mut e,ep,81,18,&[a,WbdWindowsM2FirstsendResult{
                seq:seq2.wrapping_add(1),..b}]),(INVALID,0,0));
        assert_eq!(e.m2.as_ref().unwrap().pending.len(),2,
            "invalid batch must not consume any original pending PN");
        let (status,settled,count)=m2_kernel_firstsend_batch_entry(
            &mut e,ep,81,18,&[a,b]);
        assert_eq!((status,settled,count),(OK,2,1));
        assert!(e.m2.as_ref().unwrap().pending.is_empty());
        assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),1,
            "only actually copied NPF row earns retained immutable repair");
        assert_eq!(m2_kernel_firstsend_batch_entry(
            &mut e,ep,81,18,&[a]),(INVALID,0,0),
            "same PN cannot be reported as an additional fresh send");
        drop(e);
        assert_eq!(quiesce_wintun(&mut r,h,ep,81,18),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn plan029_v3_native_tunnel_startup_padding_real_original_m1_length_sequence(){
        let mut r=Registry{generation:709,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let epoch=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        assert!(set_path_mtu(&mut r,h,epoch,91,19,1400).is_ok());
        let mut source=[0u8;100];
        source[0]=0x45;source[2..4].copy_from_slice(&100u16.to_be_bytes());
        source[8]=64;source[9]=17;
        let mut out=[0u8;2048];
        let (n,seq,pn)={
            let mut e=r.entries[&h].lock().unwrap();
            v3_seal_entry_with_padding(&mut e,epoch,91,19,&source,&mut out,400).unwrap()
        };
        assert_eq!(n,100+FIXED_WIRE_OVERHEAD+400);
        let (n2,seq2,pn2)={
            let mut e=r.entries[&h].lock().unwrap();
            v3_seal_entry(&mut e,epoch,91,19,&source,&mut out).unwrap()
        };
        assert_eq!(n2,100+FIXED_WIRE_OVERHEAD);
        assert_eq!(seq2,seq.wrapping_add(n as u32));
        assert_eq!(pn2,pn+1);
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn plan029_original_m1_authenticated_link_padding_same_pn_seq_and_slab(){
        // Component-only wire contract: product cold mode, classification
        // and GUI have NOT enabled this function yet. The ordinary
        // authenticated M1 sealer must own PN, Seq and FrozenRecord bytes.
        let mut r=Registry{generation:705,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let epoch=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        assert!(set_path_mtu(&mut r,h,epoch,91,19,1400).is_ok());
        let mut ipv4=[0u8;90];
        ipv4[0]=0x45;ipv4[2..4].copy_from_slice(&90u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        let (pn,seq,n)={
            let mut e=r.entries[&h].lock().unwrap();
            let budget=normal_off_windows_budget(&e).unwrap();
            let mut slab=e.arena.allocate().unwrap();
            slab.writable()[14..14+ipv4.len()].copy_from_slice(&ipv4);
            let now=m2_clock();
            let (pn,seq,used)=e.owner.seal_normal_off_one_padded(
                slab,ipv4.len(),budget,0,now,400).unwrap();
            assert_eq!(used,ipv4.len()+FIXED_WIRE_OVERHEAD+400);
            let storage=std::mem::take(&mut e.tx_scratch);
            let batch=e.owner.drain_tx(now,storage)
                .unwrap_or_else(|_|panic!("original M1 padded FrozenRecord drain failed"));
            {
                let rows=e.owner.checked_tx_ready(&batch).unwrap();
                assert_eq!(rows.len(),1);
                assert_eq!(rows[0].record.bytes().len(),used);
                assert_eq!(rows[0].record.metadata().pn,RecordPn(pn));
                assert_eq!(rows[0].record.metadata().seq.0 as u32,seq);
            }
            e.tx_scratch=batch.recycle();
            (pn,seq,used)
        };
        let mut normal=[0u8;2048];
        let (next_len,next_seq,next_pn)=v3_seal_one(
            &r,h,epoch,91,19,&ipv4,&mut normal).unwrap();
        assert_eq!(next_pn,pn+1);
        assert_eq!(next_seq,seq.wrapping_add(n as u32));
        assert_eq!(next_len,ipv4.len()+FIXED_WIRE_OVERHEAD);
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_original_source_after_real_clock_feedback_has_contiguous_seq(){
        // Fixed/off can no longer generate a per-record M2 receipt;
        // absence of feedback must never burn PN/Seq or block new DATA.
        let mut r=Registry{generation:701,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        let ep=[2u8;16];
        assert_eq!(bind_wintun(&mut r,h,ep,91,19),OK);
        assert!(set_path_mtu(&mut r,h,ep,91,19,1400).is_ok());
        let mut first=[0u8;2048];
        let mut frame=[0u8;90];
        frame[0]=0x45;frame[2..4].copy_from_slice(&90u16.to_be_bytes());
        frame[8]=64;frame[9]=17;
        let (n1,s1,_)=v3_seal_one(&r,h,ep,91,19,&frame,&mut first).unwrap();
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert!(m2_arm_entry(&mut e,ep,91,19).is_ok());
        }
        let mut wire=[0u8;2048];
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert_eq!(m2_next_feedback_entry(&mut e,ep,91,19,&mut wire),
                Ok(None), "Fixed/off must not emit Receipt");
        }
        let (n2,s2,_)=v3_seal_one(&r,h,ep,91,19,&frame,&mut first)
            .expect("fresh DATA after kind1 must keep monotonic owner clock");
        assert_eq!(s2,s1.wrapping_add(n1 as u32));
        assert!(n2>51);
        assert_eq!(quiesce_wintun(&mut r,h,ep,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_tcp_sequence_unwrap_gap_wrap_and_halfspace(){
        let mut r=Registry{generation:3,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let lane=r.entries.get(&h).unwrap();
        let mut e=lane.lock().unwrap();
        e.rx_unwrapped_high=(1u64<<32)-50;
        assert_eq!(m0_tcp_unwrap(&e,30,100).unwrap(),(1u64<<32)+30);
        assert_eq!(m0_tcp_unwrap(&e,u32::MAX-80,40).unwrap(),
            u64::from(u32::MAX-80));
        assert_eq!(m0_tcp_unwrap(&e,200_000,100).unwrap(),(1u64<<32)+200_000);
        assert_eq!(m0_tcp_unwrap(&e,5*1024*1024,100),Ok((1u64<<32)+5*1024*1024));
        e.rx_unwrapped_high=(1u64<<32)+120;
        assert_eq!(m0_tcp_unwrap(&e,30,40).unwrap(),(1u64<<32)+30);
        assert_eq!(m0_tcp_unwrap(&e,150,40).unwrap(),(1u64<<32)+150);
        assert_eq!(m0_tcp_unwrap(&e,120u32.wrapping_add(0x8000_0000),40),Err(INVALID));
    }

    #[test]
    fn plan027_windows_retire_control_original_m4_driver_settlement(){
        let mut r=Registry{generation:2027,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let ep=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,ep,91,19),OK);
        assert!(set_path_mtu(&mut r,h,ep,91,19,1400).is_ok());
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,91,19).unwrap();
            assert!(!e.m2.as_ref().unwrap().health.unhealthy(m2_clock().0));
            // The native TX loop only requests this after original Rust
            // authenticated Health expires. This exercises the actual
            // sealed M3 record / driver completion state.
            e.m2.as_mut().unwrap().retire_notice_due=true;
            let mut buf=[0u8;2048];
            let (n,_,pn)=m2_next_feedback_entry(&mut e,ep,91,19,&mut buf).unwrap().unwrap();
            assert!(n>51);
            assert!(e.m2.as_ref().unwrap().retire_notice_inflight);
            assert_eq!(m2_finish_feedback_entry(&mut e,ep,91,19,pn,1),Ok(()));
            let m=e.m2.as_ref().unwrap();
            assert!(!m.retire_notice_due&&!m.retire_notice_inflight);
            assert!(m.retire_notice_sent);
            assert_eq!(m.retire_notice_attempts,1);
            assert_eq!(m.shadow.outstanding(),0);
            // Healthy fresh inbound after actual local retire copy cannot
            // revoke the already committed old-generation transition.
            let now=m2_clock().0;
            let m=e.m2.as_mut().unwrap();m.health.on_authenticated_control(now);
            assert!(!m.health.unhealthy(now));
            assert!(native_runtime::health_tx::finish_same_generation(m.health.peer_retired(),m.retire_notice_sent,false,m.retire_notice_attempts));
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn h3304_windows_health_suffix_real_driver_receipt_fence(){
        let mut r=Registry{generation:3304,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let ep=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,ep,91,19),OK);
        assert!(set_path_mtu(&mut r,h,ep,91,19,1400).is_ok());
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,91,19).unwrap();
            let generation=u64::from(e.generation);
            let m=e.m2.as_mut().unwrap();
            m.peer_pressure=crate::v4_peer_pressure_link::PeerPressureLink::new(generation,[17;16]);
            assert!(m.peer_pressure.is_some());
            m.health.arm_client_cold_ready(m2_clock().0);
            let mut buf=[0u8;2048];
            let (n,_,pn)=m2_next_feedback_entry(&mut e,ep,91,19,&mut buf).unwrap().unwrap();
            assert!(n>51);
            assert!(e.m2.as_ref().unwrap().peer_pressure_pending.is_some());
            assert_eq!(m2_finish_feedback_entry(&mut e,ep,91,19,pn.wrapping_add(1),1),Err(INVALID));
            assert!(e.m2.as_ref().unwrap().peer_pressure_pending.is_some());
            assert_eq!(m2_finish_feedback_entry(&mut e,ep,91,19,pn,0),Ok(()));
            let m=e.m2.as_ref().unwrap();
            assert!(m.peer_pressure_pending.is_none());
            assert!(!m.peer_pressure.as_ref().unwrap().active(generation));
            assert!(m.peer_pressure.as_ref().unwrap().latest_report(generation).is_none());
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn plan027_windows_receives_only_authenticated_old_generation_retire(){
        let mut r=Registry{generation:1991,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=allocate(&mut r,&cold(false),&cmd(),false).unwrap();
        let ep=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,ep,91,19),OK);
        assert!(set_path_mtu(&mut r,h,ep,91,19,1400).is_ok());
        {
            let mut e=r.entries[&h].lock().unwrap();
            assert!(m2_arm_entry(&mut e,ep,91,19).is_ok());
            assert!(!e.m2.as_ref().unwrap().health.unhealthy(m2_clock().0));
            let unchanged=crate::v4_native_health::encode_authenticated_health(0,None,None).unwrap();
            let plain=crate::v4_native_health::parse_authenticated_control(&unchanged).unwrap();
            assert_eq!(m2_authenticated_kind1_entry(&mut e,1,&plain),Ok(0));
            assert!(!e.m2.as_ref().unwrap().health.peer_retired());
            assert_eq!(e.m2.as_ref().unwrap().health_rx_count,1);
            assert_eq!(e.m2.as_ref().unwrap().health_retire_rx_count,0);
            // One caller: the already-AEAD-opened M3 kind1 replay gate;
            // a synthetic raw wire alone NEVER calls this Rust function.
            let wire=crate::v4_native_health::encode_authenticated_retire_live(0,512).unwrap();
            let control=crate::v4_native_health::parse_authenticated_control(&wire).unwrap();
            assert!(control.peer_retire);
            assert_eq!(m2_authenticated_kind1_entry(&mut e,2,&control),Ok(0));
            assert!(e.m2.as_ref().unwrap().health.peer_retired());
            assert!(e.m2.as_ref().unwrap().health.unhealthy(m2_clock().0));
            assert_eq!(e.m2.as_ref().unwrap().health_rx_count,1);
            assert_eq!(e.m2.as_ref().unwrap().health_retire_rx_count,1);
            assert_eq!(e.m2.as_ref().unwrap().health_quality_rx_count,0);
            assert!(e.m2.as_ref().unwrap().quality_due.is_empty());
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[cfg(feature="fec2_product_record")]
    #[test]
    fn plan027_windows_owner_auto_quality_close_matures_fixed_rejects(){
        use crate::v4_native_health::{QualityWindowSignal,QualitySignalKind};
        let mut r=Registry{generation:991,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let mut handoff=cmd();
        handoff[4..6].copy_from_slice(&2u16.to_be_bytes());
        handoff[27..29].copy_from_slice(&7u16.to_be_bytes());
        let h=allocate(&mut r,&cold(false),&handoff,false).unwrap();
        let epoch=[2u8;16];
        assert_eq!(commit(&mut r,h,0,0,500),OK);
        assert_eq!(bind_wintun(&mut r,h,epoch,91,19),OK);
        assert!(set_path_mtu(&mut r,h,epoch,91,19,1400).is_ok());
        let mut e=r.entries[&h].lock().unwrap();
        assert!(m2_arm_entry(&mut e,epoch,91,19).is_ok());
        let start=QualityWindowSignal{
            kind:QualitySignalKind::Start,id:17,first:100,last:103,
            first_sent:0,complete:false,capacity_limited:false,
        };
        let close=QualityWindowSignal{
            kind:QualitySignalKind::Close,first_sent:4,complete:true,..start
        };
        let start_wire=crate::v4_native_health::encode_authenticated_low_rate_signal_live(
            0,start,512).unwrap();
        let start_control=crate::v4_native_health::parse_authenticated_control(
            &start_wire).unwrap();
        // Fixed must reject an Auto-only signal before touching Health.
        assert_eq!(m2_authenticated_kind1_entry(&mut e,16,&start_control),Err(INVALID));
        assert!(e.m2.as_ref().unwrap().quality_due.is_empty());
        e.m2.as_mut().unwrap().auto_low_rate_mode=true;
        assert_eq!(m2_authenticated_kind1_entry(&mut e,16,&start_control),Ok(0));
        // Feed only replay-unique DATA while the authenticated Fixed
        // startup START is active. The old loop also supplied START,
        // but after H446 it is already consumed immediately above.
        {
            let m=e.m2.as_mut().unwrap();
            m.quality_receive.on_unique_data(RecordPn(100),false);
            m.quality_receive.on_unique_data(RecordPn(102),false);
        }
        for signal in [close]{
            let wire=crate::v4_native_health::encode_authenticated_low_rate_signal_live(
                0,signal,512).unwrap();
            let parsed=crate::v4_native_health::parse_authenticated_control(&wire).unwrap();
            assert!(parsed.receipt.is_none());
            assert_eq!(m2_authenticated_kind1_entry(&mut e,17,&parsed),Ok(0));
        }
        let m=e.m2.as_mut().unwrap();
        assert_eq!(m.quality_due.len(),1);
        assert!(win_mature_quality_due(m,m2_clock()).is_none());
        let future=MonoNs(m2_clock().0+3_000_000_001);
        let (_,summary)=win_mature_quality_due(m,future).unwrap();
        assert_eq!((summary.first_sent,summary.received_unique),(4,2));
        assert!(summary.mature && summary.complete);
        // Unsent summary stays queued; it is never retired on a timer alone.
        assert_eq!(m.quality_due.len(),1);
        drop(e);
        assert_eq!(quiesce_wintun(&mut r,h,epoch,91,19),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

}
