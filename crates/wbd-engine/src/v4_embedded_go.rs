//! Opt-in, non-_test in-process Go鈫扲ust V4 control adapter.
//! Linux x86_64/aarch64 GNU share the audited 64-bit raw/TUN ABI; ARM64 requires native OS CI.
//! This uses the ordinary ProtectedScopedOwner (real M1/M3 AEAD/PN).
//! It is NOT a standalone credential validator: only package-private Go
//! code after verified TLS credentials may call the feature-gated adapter.
//! Never distribute the feature-enabled shared library as a public installer.
//! Default production ABI features stay zero; M4 driver-held stop NOT_RUN.
#![allow(clippy::missing_safety_doc)]
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[path="v4_linux_server_cpu.rs"]
pub(crate) mod server_cpu;
#[cfg(all(target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[path="v4_lease_route_mtu.rs"]
mod lease_route_mtu;
use std::collections::{BTreeMap,VecDeque};
#[cfg(any(target_os="linux",target_os="android"))]
use std::collections::HashMap;
#[cfg(any(target_os="linux",target_os="android"))]
use crate::v4_rust_tcp::delayed_retrans::{SourceKind,H3299Copies,PairTx,PairRx,pair_tagged};
#[cfg(any(target_os="linux",target_os="android"))]
use crate::v4_owner_crypto::NativeTcpIngressDisposition;
#[cfg(any(target_os="linux",target_os="android"))]
use crate::v4_rust_tcp::{linux_owner::{Owner as NativeTcpOwner,Wake as NativeTcpWake,OwnerHelperJob,OwnerHelperReply,start_owner_helper,OwnerOutput as NativeTcpOutput},native_attempt_fence::AttemptToken};
#[cfg(any(target_os="linux",target_os="android"))]
use std::sync::mpsc::{self,Receiver,SyncSender,TrySendError};
use crate::v4_ingress_fair::{self as fair,WorkClass,WorkMeta,ServiceTurn,mailbox::{self as work_mailbox,WorkTx,WorkRx,OfferError}};
use std::sync::{Mutex,OnceLock,Arc,atomic::{AtomicBool,AtomicU32,AtomicU64,Ordering}};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::thread::{self,JoinHandle};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::ffi::c_int;
use wbd_types::MonoNs;
use wbd_types::buffer_contract::{UniqueSealable,FrozenRecordHandle};
use crate::memory::Arena;
use crate::cold_v4::{UntrustedColdV4,ColdIdentity,COLD_V4_LEN};
use crate::v4_protected_handoff::{PrivateGoV4Handoff,HANDOFF_V1_LEN};
use crate::v4_owner_crypto::{
    ProtectedScopedOwner,NormalOffReceive,ORIGINAL_PROTECTED_EARLY_RECORDS,
};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use crate::v4_owner_crypto::ScopedLinuxBudget;
use wbd_codec::record_frame::FIXED_WIRE_OVERHEAD;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use wbd_codec::link_fec_wire::{LinkPacketPlan,LinkMode};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use wbd_platform::linux_raw_carrier::{ScopedRawIpv4Rx,ScopedRawIpv4Tx};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use wbd_platform::linux_tun_sink::{ScopedTunSink,TunReadyEntry,TunError};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use wbd_platform::ipv4_tcp::{Ipv4Tuple,PacketPersona,Presentation};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::os::fd::BorrowedFd;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::time::Instant;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::net::Ipv4Addr;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use wbd_platform::r1::StopResult;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use wbd_platform::rx_ipv4_tcp::extend_seq32;
use crate::runtime::early_rx::EarlyAccepted;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use crate::runtime::RxPacket;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use crate::runtime::{TxDispatch,batch::FirstSendTurn};
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use std::time::Duration;
const OK:i32=0;
const INVALID:i32=1;
const UNKNOWN:i32=2;
const BAD_STAGE:i32=3;
const FULL:i32=4;
const STOP_INCOMPLETE:i32=5;
const MAX_SESSIONS:usize=32;
// Cold authenticated owner/lane registry bound; not pre-auth FakeTCP or decoy quota.
fn native_session_room(occupied:usize)->bool{occupied<MAX_SESSIONS}
// Same 64-slot native pre-detach reservation as ProtectedScopedOwner and
// the original Go FakeTCP StageTransition. No arbitrary buffer expansion.
const MAX_EARLY:u32=ORIGINAL_PROTECTED_EARLY_RECORDS as u32;
const PH_PREPARED:u32=1;
const PH_ACTIVE:u32=2;
const PH_STOPPED:u32=3;
const PH_STOPPING:u32=4;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct WorkerRouteBudget {
    scoped:ScopedLinuxBudget,
    observed_at:Instant,
    ifindex:u32,
    destination:std::net::IpAddr,
    revision:u64,
    route_event_revision:u64,
}
// Test-only independent receiver for ACTUAL ciphertext observed from the
// kernel raw peer. It reuses M3's actual authenticated replay owner and RS16,
// never another sender/PN allocator. The Go test owns/compares the recovered
// bytes; this is NOT product client ingress or an M2 receipt.
#[cfg(feature="m0_fec2_owner_probe")]
struct Fec2ActualPeerRxProbe{
    opener:wbd_codec::record_replay::ReplayProtectedLaneRx,
    codec:wbd_codec::fec_v2::Rs16,
    block_id:Option<u64>,
    source0:Option<Vec<u8>>,
    finished:bool,
    // Original M2 bounded receive-side feedback, fed only after successful
    // original M3 AEAD/replay + legal FEC2 kind/body checks.
    feedback:wbd_recovery::RxFeedbackState,
    // Only original M3 AEAD-unique first accepted DATA/repair counts.
    // Not a mature loss denominator or fabricated network quality.
    first_sources:u64,
    first_repairs:u64,
    recovered_sources:u64,
}
#[cfg(feature="m0_fec2_owner_probe")]
impl Fec2ActualPeerRxProbe{
    fn consume(&mut self,mut wire:Vec<u8>,budget:usize)
        ->Result<(u64,u8,Vec<u8>),()>{
        // Do real replay/AEAD first even for a completed block, never
        // mistake application-completion status for a PN replay check.
        let decoded=self.opener.open_unique_with_fec2_after_admission_in_place(
            wire.as_mut_slice()
        ).map_err(|_|())?;
        if self.finished||decoded.pn>1{return Err(())}
        let result=match (decoded.pn,decoded.kind){
            (0,2)=>{
                let src=wbd_codec::fec_v2::parse_source(decoded.payload,budget)
                    .map_err(|_|())?;
                if src.block_id==0||src.source_index!=0||
                    self.block_id.is_some(){return Err(())}
                self.block_id=Some(src.block_id);
                self.source0=Some(src.frame.to_vec());
                Ok((decoded.pn,2,Vec::new()))
            }
            (1,3)=>{
                let repair=wbd_codec::fec_v2::parse_repair(decoded.payload,budget)
                    .map_err(|_|())?;
                if repair.block_id!=self.block_id.ok_or(())?||
                   repair.actual_k!=2||repair.parity_row!=0{
                    return Err(())
                }
                let first=self.source0.as_deref().ok_or(())?;
                let (recovered,_)=self.codec.recover_missing(
                    repair.block_id,&[Some(first),None],&[repair],budget,
                    wbd_codec::fec_v2::BackendChoice::Scalar
                ).map_err(|_|())?;
                if recovered.len()!=1||recovered[0].0!=1{return Err(())}
                self.finished=true;
                Ok((decoded.pn,3,recovered.into_iter().next().ok_or(())?.1))
            }
            _=>Err(()),
        };
        if let Ok((pn,kind,recovered))=&result {
            use wbd_recovery::FeedbackReceive;
            if self.feedback.on_authenticated_data(
                wbd_types::RecordPn(*pn),MonoNs(0)
            )!=FeedbackReceive::First {return Err(())}
            match kind {
                2=>self.first_sources=self.first_sources.saturating_add(1),
                3=>{
                    self.first_repairs=self.first_repairs.saturating_add(1);
                    if !recovered.is_empty(){
                        self.recovered_sources=self.recovered_sources.saturating_add(1);
                    }
                },
                _=>return Err(())
            }
        }
        result
    }
}
// M0 single original-session TEST-ONLY sender shadow. It holds the exact
// M1 frozen ciphertext cloned only after synchronous M4 raw kernel copy.
// Receipt admission relies on original M3 reverse AEAD/unique-PN opener.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct Fec2ProbeReceiptSender{
    shadow:wbd_recovery::ReceiptState<crate::memory::FrozenRecord>,
    direction:wbd_recovery::BudgetDirection,
    route:wbd_recovery::ReceiptRouteScope,
    start_ns:u64,
    repair_submitted:bool,
    // Copied-first-send denominator from ORIGINAL M4, never RX counters.
    mature:wbd_recovery::MatureFirstSend,
    mature_2s:wbd_recovery::MatureWindow,
    mature_8s:wbd_recovery::MatureWindow,
    mature_invalid:bool,
}
// Exactly ONE opt-in M0 process owner budget shared by all original
// verified Go TLS sessions (not a per-connection "global" copy).
// Underlying M2 allocator is original M2 and owns all directions/debt.
// A single mutex is ONLY the M0 integration adapter; never hold it while
// a blocking raw kernel syscall is in progress.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct Fec2ProbeProcessQuota{
    broker:wbd_recovery::GlobalRepairAllocator,
    now_ns:u64,
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl Fec2ProbeProcessQuota{
    fn at_least(&mut self,requested:u64)->MonoNs{
        self.now_ns=self.now_ns.max(requested);
        MonoNs(self.now_ns)
    }
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_process_quota()->&'static Mutex<Fec2ProbeProcessQuota>{
    static QUOTA:OnceLock<Mutex<Fec2ProbeProcessQuota>>=OnceLock::new();
    QUOTA.get_or_init(||{
        use wbd_recovery::{GlobalRepairAllocator,GlobalRepairConfig};
        let broker=GlobalRepairAllocator::new(GlobalRepairConfig{
            max_bytes_per_epoch:65_536,max_directions:32,
            max_grant_bytes:32_768,max_grant_lifetime_ns:100_000_000,
            max_pending:32,max_pending_bytes:65_536,
        },MonoNs(0)).expect("private bounded owner config");
        Mutex::new(Fec2ProbeProcessQuota{broker,now_ns:0})
    })
}
// Sole real NORMAL/off sender-owned M2 maturity denominator. The
// original Rust TX loop is the ONLY event source: M4 definite copied
// prefix / one explicitly uncertain index / definitely-not-sent suffix.
// Without authenticated reverse kind1 the matured result is UNKNOWN,
// never zero loss or a fabricated receipt. All state is scoped to this
// Go TLS credential-bound lane+epoch and bounded by M2 capacity.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn m0_sum_mature_window(dst:&mut wbd_recovery::MatureWindow,src:wbd_recovery::MatureWindow){
    dst.first_sent=dst.first_sent.saturating_add(src.first_sent);
    dst.first_sent_wire_bytes=dst.first_sent_wire_bytes.saturating_add(src.first_sent_wire_bytes);
    dst.unambiguous_positive=dst.unambiguous_positive.saturating_add(src.unambiguous_positive);
    dst.positive_wire_bytes=dst.positive_wire_bytes.saturating_add(src.positive_wire_bytes);
    dst.covered_missing=dst.covered_missing.saturating_add(src.covered_missing);
    dst.missing_wire_bytes=dst.missing_wire_bytes.saturating_add(src.missing_wire_bytes);
    dst.repaired_or_ambiguous=dst.repaired_or_ambiguous.saturating_add(src.repaired_or_ambiguous);
    dst.ambiguous_wire_bytes=dst.ambiguous_wire_bytes.saturating_add(src.ambiguous_wire_bytes);
    dst.uncovered=dst.uncovered.saturating_add(src.uncovered);
    dst.uncovered_wire_bytes=dst.uncovered_wire_bytes.saturating_add(src.uncovered_wire_bytes);
    dst.positive_confirmation_lag_ns=dst.positive_confirmation_lag_ns
        .saturating_add(src.positive_confirmation_lag_ns);
    dst.positive_confirmation_samples=dst.positive_confirmation_samples
        .saturating_add(src.positive_confirmation_samples);
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct NormalFirstSendM2 {
    lane:wbd_types::LaneKey,
    route:wbd_recovery::ReceiptRouteScope,
    reverse_direction:wbd_recovery::WireDirection,
    epoch:[u8;16],
    state:wbd_recovery::MatureFirstSend,
    accepted:u64,unknown_2s:u64,unknown_8s:u64,
    covered_2s:u64,covered_8s:u64,positive_2s:u64,
    live_mature_2s:wbd_recovery::MatureWindow,
    live_mature_8s:wbd_recovery::MatureWindow,
    // Bounded authenticated 2s cohort; reset on uncovered source.
    clean_2s:u64,clean_positive_2s:u64,
    authenticated_reverse_reports:u64,censored:bool,
    // Actual native M2 capacity censorship is cumulative and MUST stay
    // exposed to Auto as a monotone counter. APPLIED, however, needs a
    // recent healthy authentic witness, not lifetime zero-capacity history.
    capacity_last_total:u64,capacity_ever_reset:bool,
    capacity_last_change:Option<MonoNs>,
    capacity_positive_at_change:u64,capacity_reverse_at_change:u64,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl NormalFirstSendM2 {
    fn new(lane:wbd_types::LaneKey,epoch:[u8;16],server_side:bool,now:MonoNs)->Result<Self,i32>{
        use wbd_recovery::{ReceiptRouteScope,WireDirection,MaturityConfig,MatureFirstSend};
        let all=(wbd_types::RecordPn(0),wbd_types::RecordPn(u64::MAX));
        let (outbound,reverse_direction)=if server_side{
            (WireDirection::ServerToClient,WireDirection::ClientToServer)
        }else{
            (WireDirection::ClientToServer,WireDirection::ServerToClient)
        };
        let route=ReceiptRouteScope::checked(
            lane,lane,outbound,epoch,all,all
        ).map_err(|_|INVALID)?;
        // Fixed high-rate logical metadata ceiling; payload shadow is separate.
        let state=MatureFirstSend::new(route,MaturityConfig{max_live_data:131_072},now)
            .map_err(|_|INVALID)?;
        Ok(Self{lane,route,reverse_direction,epoch,state,accepted:0,unknown_2s:0,unknown_8s:0,
            covered_2s:0,covered_8s:0,positive_2s:0,
            live_mature_2s:wbd_recovery::MatureWindow::default(),
            live_mature_8s:wbd_recovery::MatureWindow::default(),
            clean_2s:0,clean_positive_2s:0,
            authenticated_reverse_reports:0,censored:false,
            capacity_last_total:0,capacity_ever_reset:false,
            capacity_last_change:None,capacity_positive_at_change:0,
            capacity_reverse_at_change:0})
    }
    // Count only changes in the *real* native capacity-censorship ledger.
    // Never clear or reinterpret the lifetime counter as healthy, and
    // never accept wrap/rollback/saturation as a fresh good interval.
    fn refresh_capacity_witness(&mut self,now:MonoNs){
        let total=self.state.counters().capacity_censored;
        if total<self.capacity_last_total{self.capacity_ever_reset=true}
        if total!=self.capacity_last_total{
            self.capacity_last_total=total;
            self.capacity_last_change=Some(now);
            self.capacity_positive_at_change=self.positive_2s;
            self.capacity_reverse_at_change=self.authenticated_reverse_reports;
        }
    }
    fn poll(&mut self,now:MonoNs){
        match self.state.on_due(now){
            Ok(result)=>{
                // Only actual M4 source first sends covered by original
                // reverse AEAD+PN can advance. Never erase old UNKNOWN.
                if result.window_2s.uncovered>0 || result.capacity_limited {
                    self.clean_2s=0;
                    self.clean_positive_2s=0;
                }else{
                    self.clean_2s=self.clean_2s.saturating_add(result.window_2s.covered());
                    self.clean_positive_2s=self.clean_positive_2s.saturating_add(
                        result.window_2s.unambiguous_positive);
                }
                self.unknown_2s=self.unknown_2s.saturating_add(
                    result.window_2s.uncovered);
                self.unknown_8s=self.unknown_8s.saturating_add(
                    result.window_8s.uncovered);
                self.covered_2s=self.covered_2s.saturating_add(
                    result.window_2s.covered());
                self.positive_2s=self.positive_2s.saturating_add(
                    result.window_2s.unambiguous_positive);
                self.covered_8s=self.covered_8s.saturating_add(
                    result.window_8s.covered());
                m0_sum_mature_window(&mut self.live_mature_2s,result.window_2s);
                m0_sum_mature_window(&mut self.live_mature_8s,result.window_8s);
                if result.capacity_limited{self.censored=true}
            }
            Err(_)=>self.censored=true,
        }
        self.refresh_capacity_witness(now);
    }
    // A configuration APPLIED receipt requires a real 2s-mature positive
    // proof for one original, first-copied DATA PN, not an entire 2s epoch
    // with zero uncovered packets. With IID loss that historical all-clean
    // predicate could remain pending forever despite thousands of genuine
    // authenticated positive receipts. Uncovered, late, old and ambiguous
    // observations remain UNKNOWN in the quality estimator; they never
    // become fake ACKs or zero loss. Genuine capacity censorship freezes
    // the witness for >=16s after the LAST positive native increase,
    // then requires new authentic positive DATA and reverse receipts
    // AFTER that capacity event. A saturated or reset ledger fails closed.
    fn has_verified_fixed_m2_witness(&self,now:MonoNs)->bool{
        if self.capacity_ever_reset||self.capacity_last_total==u64::MAX{
            return false
        }
        if let Some(at)=self.capacity_last_change {
            if now.0<at.0.saturating_add(16_000_000_000) ||
                self.positive_2s<=self.capacity_positive_at_change ||
                self.authenticated_reverse_reports<=self.capacity_reverse_at_change{
                return false
            }
        }
        self.authenticated_reverse_reports>0 &&
        self.covered_2s>0 && self.positive_2s>0
    }
    #[cfg(test)]
    fn has_clean_fixed_m2(&self)->bool{
        self.authenticated_reverse_reports>0 && !self.censored &&
        self.clean_2s>0 && self.clean_positive_2s>0
    }
    // The only telemetry bridge from the SAME original moved server RX
    // (C2S original AEAD/PN) into M2. A real WBC4 kind1 receipt is parsed
    // ONLY by ProtectedBackgroundRx after authenticating ciphertext.
    // No synthetic ACK or alternate C2S decryptor may call this on wire.
    fn on_original_authenticated_reverse(
        &mut self,opened:crate::v4_owner_crypto::AuthenticatedNormalKind1,
        now:MonoNs
    )->Result<wbd_recovery::ScopedAuthenticatedReceipt,wbd_types::DataError>{
        use wbd_recovery::{ReceiptOpenFacts,ReceiptPage,ScopedAuthenticatedReceipt,WireDirection};
        let facts=ReceiptOpenFacts{
            verified_reverse_lane:self.lane,
            verified_reverse_direction:self.reverse_direction,
            verified_tunnel_epoch:self.epoch,
            control_record_pn:wbd_types::RecordPn(opened.reverse_record_pn),
        };
        let pages=opened.receipt.pages.into_iter().map(|page|ReceiptPage{
            base_pn:wbd_types::RecordPn(page.base_pn),bitmap:page.bitmap
        }).collect();
        let scoped=ScopedAuthenticatedReceipt::checked_after_open(
            self.route,facts,wbd_types::RecordPn(opened.receipt.largest_data_pn),
            opened.receipt.report_seq,pages)?;
        // M2 may reject time reversal/capacity without inventing coverage;
        // that case must censor auto observations, not roll back AEAD replay.
        if self.state.on_authenticated_receipt(&scoped,now).is_err(){
            self.censored=true;
            return Err(wbd_types::DataError::Stale)
        }
        self.authenticated_reverse_reports=self.authenticated_reverse_reports.saturating_add(1);
        Ok(scoped)
    }
    fn on_possible_recovery(&mut self,pn:wbd_types::RecordPn,
        result:wbd_recovery::RepairSendResult,now:MonoNs){
        if self.state.on_possible_recovery(self.lane,pn,result,now).is_err(){
            self.censored=true;
        }
    }
    fn on_real_kernel_turn(&mut self,records:&[(wbd_types::RecordPn,u64)],
        result:TxTurnCompletion,now:MonoNs){
        use wbd_recovery::{FirstSendKind,FirstSendOutcome};
        for (index,&(pn,outer_wire_bytes)) in records.iter().enumerate(){
            let outcome=if index < result.copied as usize {
                self.accepted=self.accepted.saturating_add(1);
                FirstSendOutcome::Accepted{pn,wire_bytes:outer_wire_bytes}
            }else if result.uncertain==1 && index==result.copied as usize {
                FirstSendOutcome::Uncertain{pn,wire_bytes:outer_wire_bytes}
            }else{
                FirstSendOutcome::DefinitelyNotSent{pn}
            };
            if self.state.on_first_send(self.lane,FirstSendKind::Data,outcome,now).is_err(){
                // A capacity/error interval is never a valid zero-loss sample.
                self.censored=true;
            }
        }
        self.poll(now);
    }
}
// Actual production V4 original-Go M2 outer retransmit. One shadow of
// immutable first-copied M1 frozen ciphertext per authenticated direction.
// No separate sealer, PN allocator, or Go V3 retransmit is reachable.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[repr(usize)]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum OriginalRepairBlockReason{
    FreshGlobal=0,FreshShadow=1,Grant=2,Burst=3,Quota=4,
    Capacity=5,Stale=6,LocalOther=7,GlobalOther=8,Invariant=9,
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const ORIGINAL_REPAIR_BLOCK_REASON_COUNT:usize=10;
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_repair_reserve_block_reason(
    err:wbd_recovery::GlobalRepairError
)->OriginalRepairBlockReason{
    use wbd_recovery::{BudgetError as B,GlobalRepairError as G};
    match err{
        G::Local(B::BurstPaced)=>OriginalRepairBlockReason::Burst,
        G::Local(B::QuotaExhausted)=>OriginalRepairBlockReason::Quota,
        G::Local(B::NoCapacity)|G::PendingCapacity|G::GlobalCap=>
            OriginalRepairBlockReason::Capacity,
        G::StaleCandidate|G::StaleGrant=>OriginalRepairBlockReason::Stale,
        G::Local(_)=>OriginalRepairBlockReason::LocalOther,
        _=>OriginalRepairBlockReason::GlobalOther,
    }
}
/// Process-wide v3 packet admission/send caps. One atomic counter per 1s
/// epoch, no RNG, heap allocation, syscalls or global hot-path Mutex.
#[cfg(feature="fec2_product_record")]
fn v3_pps_permit(counter:&std::sync::atomic::AtomicU64,
    now:MonoNs,max_packets:u64)->bool{
    use std::sync::atomic::Ordering;
    let epoch=(now.0/1_000_000_000)&0xffff_ffff;
    counter.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|prev|{
        let count=if (prev>>32)==epoch {prev&0xffff_ffff}else{0};
        (count<max_packets).then_some((epoch<<32)|(count+1))
    }).is_ok()
}
#[cfg(feature="fec2_product_record")]
fn v3_admit_shadow(pn:u64,lane:wbd_types::LaneKey,now:MonoNs)->bool{
    use std::sync::atomic::AtomicU64;
    static ADMISSIONS:AtomicU64=AtomicU64::new(0);
    let key=pn^((lane.tunnel.slot as u64)<<48)
        ^((lane.tunnel.generation as u64)<<32)
        ^((lane.slot as u64)<<16)^(lane.generation as u64);
    let mut x=key.wrapping_add(0x9e3779b97f4a7c15);
    x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);
    x^=x>>31;
    x&1==0 && v3_pps_permit(&ADMISSIONS,now,32_768)
}
#[cfg(feature="fec2_product_record")]
fn v3_send_pps_permit(now:MonoNs)->bool{
    use std::sync::atomic::AtomicU64;
    static REPAIRS:AtomicU64=AtomicU64::new(0);
    v3_pps_permit(&REPAIRS,now,8192)
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct OriginalOuterRepair{
    shadow:wbd_recovery::ReceiptState<crate::memory::FrozenRecord>,
    epoch:[u8;16],
    // Optional untrusted carrier ACK index. One lane+epoch and only actual
    // M4-copied first sends; no proof of peer delivery/Health/FEC Auto.
    outer_ack:wbd_recovery::outer_ack::OuterAckIndex,
    direction:wbd_recovery::BudgetDirection,
    route:wbd_recovery::ReceiptRouteScope,
    sent_fresh:u64,
    sent_first_wire_bytes:u64,
    repair_accepted_wire_bytes:u64,
    repair_uncertain_wire_bytes:u64,
    authentic_ack:u64,
    repair_copied:u64,
    repair_uncertain:u64,
    repair_blocked:u64,
    block_reasons:[u64;ORIGINAL_REPAIR_BLOCK_REASON_COUNT],
    retired:u64,
    ready_repairs:VecDeque<wbd_recovery::RepairCandidate<crate::memory::FrozenRecord>>,
    repair_retry_after_ns:Option<u64>,
    repair_burst_deferred:u64,
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl OriginalOuterRepair{
    fn note_block(&mut self,reason:OriginalRepairBlockReason){
        self.repair_blocked=self.repair_blocked.saturating_add(1);
        let slot=&mut self.block_reasons[reason as usize];
        *slot=slot.saturating_add(1);
    }
}
// H2270: PLAN027 retired the per-record M2 Receipt on the ordinary live
// path. These bounded, unauthenticated TCP-like ACK/SACK appearance hints
// ONLY nominate an existing immutable one-shot shadow from actual kernel
// copied original DATA. They never grant delivery, authenticated peer
// activity, RTT samples, fresh bytes, FEC credit or replay admission.
// Keep the same per-lane/epoch index and original <=10% global repair budget
// already used by signed Windows Normal; do not resurrect M2 Receipt.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn apply_original_outer_presentation_feedback<H:
    wbd_types::buffer_contract::FrozenRecordHandle>(
    index:&mut wbd_recovery::outer_ack::OuterAckIndex,
    shadow:&mut wbd_recovery::ReceiptState<H>,
    lane:wbd_types::LaneKey,epoch:[u8;16],
    ack32:u32,sacks:&[wbd_recovery::outer_ack::SackRange32],
    now:MonoNs,
)->(usize,usize){
    // Index scope and cumulative bounds are checked before ANY shadow
    // changes. A forged/stale/out-of-range raw ACK is harmless optional
    // metadata, never an authenticated receipt or packet failure.
    let Ok(update)=index.on_feedback(lane,epoch,ack32,sacks,
        now,20_000_000)else{return(0,0)};
    let mut retired=0;
    for pn in update.retired{
        retired+=usize::from(shadow.discard_outer_ack_hint(pn).is_some());
    }
    let mut nominated=0;
    for pn in update.gap_candidates{
        nominated+=usize::from(shadow.on_outer_gap_hint(pn,now));
    }
    (retired,nominated)
}

#[cfg(all(test,feature="fec2_product_record",target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h2270_original_linux_presentation_ack_restores_one_shot_repair_without_m2_receipt(){
    use wbd_types::{TunnelKey,RecordPn,SeqOffset};
    use wbd_types::buffer_contract::{FrozenMetadata,UniqueSealable};
    let lane=wbd_types::LaneKey{
        tunnel:TunnelKey{slot:11,generation:6},slot:2,generation:7,
    };
    let epoch=[0x77;16];
    let mut index=wbd_recovery::outer_ack::OuterAckIndex::new(
        lane,epoch,1000,16).unwrap();
    let mut shadow=wbd_recovery::ReceiptState::new(
        lane,wbd_recovery::ReceiptConfig{
            max_shadow_entries:16,pto_ns:810_000_000,
            reorder_window_ns:20_000_000,
        }).unwrap();
    shadow.enable_adaptive_timing(600_000_000,50_000_000).unwrap();
    shadow.enable_opportunistic_v3().unwrap();
    let mut arena=Arena::new(113,8,256,8,4096).unwrap();
    for i in 0..4u64{
        let mut loan=arena.allocate().unwrap();
        loan.writable()[..10].copy_from_slice(&[i as u8;10]);
        let pn=RecordPn(i+1);
        let at=MonoNs(i*1_000_000);
        let frozen=loan.freeze(0..10,FrozenMetadata{
            lane,pn,seq:SeqOffset(1000+i*10),carrier_snapshot:12,
        }).unwrap();
        assert!(index.on_definitely_sent(pn,1000+i*10,10,at).unwrap());
        shadow.on_sent_adaptive_with_floor(frozen,at,1_200_000_000)
            .unwrap();
    }
    // No blind DATA PTO and no live per-record M2 Receipt:
    assert!(shadow.on_timer(MonoNs(490_000_000)).candidates.is_empty());
    // A checked true first-send range and subsequent SACK positive span
    // can nominate only original missing ciphertext, never re-seal a PN.
    let hint=wbd_recovery::outer_ack::SackRange32{start:1030,end:1040};
    assert_eq!(apply_original_outer_presentation_feedback(
        &mut index,&mut shadow,lane,[0x66;16],1000,&[hint],
        MonoNs(500_000_000)),(0,0)); // stale/wrong epoch
    assert_eq!(shadow.outstanding(),4);
    let (retired,nominated)=apply_original_outer_presentation_feedback(
        &mut index,&mut shadow,lane,epoch,1000,&[hint],
        MonoNs(500_000_000));
    assert_eq!(retired,1); // positive SACK retires PN4 shadow
    assert!(nominated>0); // real original gap can now be nominated
    assert!(shadow.diagnostic_snapshot().cosmetic_candidates>0);
    assert_eq!(shadow.outstanding(),3);
    assert_eq!(shadow.on_timer(MonoNs(519_999_999)).candidates.len(),0);
    let due=shadow.on_timer(MonoNs(520_000_000)).candidates;
    assert!(!due.is_empty());
    assert!(due.iter().all(|c|c.pn().0<=3));
    // A stale ACK outside original M4 copied boundaries cannot advance
    // optional state or create a false retransmission.
    assert_eq!(apply_original_outer_presentation_feedback(
        &mut index,&mut shadow,lane,epoch,1050,&[],
        MonoNs(530_000_000)),(0,0));
    drop(due);
    drop(shadow);
    arena.drain_returns();
    assert_eq!(arena.report().loaned,0);
}

#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_process_repair_quota()->&'static Mutex<wbd_recovery::GlobalRepairAllocator>{
    static BROKER:OnceLock<Mutex<wbd_recovery::GlobalRepairAllocator>>=OnceLock::new();
    BROKER.get_or_init(||{
        let cfg=wbd_recovery::GlobalRepairConfig{
            max_bytes_per_epoch:16*1024*1024,max_directions:32,
            max_grant_bytes:256*1024,max_grant_lifetime_ns:50_000_000,
            max_pending:256,max_pending_bytes:4*1024*1024,
        };
        Mutex::new(wbd_recovery::GlobalRepairAllocator::new(
            cfg,MonoNs(0)).expect("constant bounded global M2 repair config"))
    })
}

#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct LinuxQualityRx{
    receive:wbd_recovery::quality_window::ReceiveWindows,
    lane:wbd_types::LaneKey,
    epoch:[u8;16],
    direction:wbd_recovery::WireDirection,
    due:VecDeque<(wbd_recovery::quality_window::WindowKey,u64)>,
    reports:VecDeque<wbd_recovery::quality_window::WireReport>,
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl LinuxQualityRx{
    fn new(lane:wbd_types::LaneKey,epoch:[u8;16],
        direction:wbd_recovery::WireDirection)->Self{
        Self{receive:wbd_recovery::quality_window::ReceiveWindows::new(
            lane,epoch,direction),lane,epoch,direction,
            due:VecDeque::with_capacity(4),reports:VecDeque::with_capacity(16)}
    }
    fn on_signal(&mut self,signal:crate::v4_native_health::QualityWindowSignal,
        now:MonoNs)->Result<(),i32>{
        let result=crate::v4_native_health::apply_authenticated_quality_signal(
            &mut self.receive,self.lane,self.epoch,self.direction,signal,now
        );
        if std::env::var_os("WBD_FEC_EGRESS_DIAG").is_some_and(|v|v=="1"){
            eprintln!("V4_PUBLIC_AUTO_QUALITY_RX_SIGNAL kind={:?} id={} first={} last={} sent={} complete={} result={:?}",
                signal.kind,signal.id,signal.first,signal.last,signal.first_sent,signal.complete,result);
        }
        result.map_err(|_|INVALID)?;
        if signal.kind==crate::v4_native_health::QualitySignalKind::Close{
            let key=wbd_recovery::quality_window::WindowKey{
                lane:self.lane,epoch:self.epoch,direction:self.direction,
                id:signal.id,first:wbd_types::RecordPn(signal.first),
                last:wbd_types::RecordPn(signal.last)};
            if self.due.len()==4{self.due.pop_front();}
            self.due.push_back((key,now.0.saturating_add(3_000_000_000)));
        }
        Ok(())
    }
    fn next_deadline(&self)->Option<MonoNs>{
        self.due.front().map(|(_,at)|MonoNs(*at))
    }
    fn mature_due(&mut self,now:MonoNs)->Option<(
        wbd_recovery::quality_window::WindowKey,
        wbd_recovery::quality_window::WireReport)>{
        while let Some(&(key,at))=self.due.front(){
            if now.0<at{return None}
            match self.receive.report_wire(key,now){
                Ok(report)=>return Some((key,report)),
                Err(wbd_recovery::quality_window::QualityError::NotMature)=>{
                    return None
                },
                Err(_)=>{self.due.pop_front();},
            }
        }
        None
    }
    fn retire_sent(&mut self,key:wbd_recovery::quality_window::WindowKey){
        if self.due.front().is_some_and(|x|x.0==key){self.due.pop_front();}
    }
    fn on_report(&mut self,report:wbd_recovery::quality_window::WireReport){
        if self.reports.len()==16{self.reports.pop_front();}
        self.reports.push_back(report);
    }
    fn has_report(&self)->bool{!self.reports.is_empty()}
}

#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct LinuxQualityTx{
    lane:wbd_types::LaneKey,epoch:[u8;16],direction:wbd_recovery::WireDirection,
    sender:Option<wbd_recovery::quality_window::SendWindowSampler>,
    history:wbd_recovery::quality_window::SendHistory,
    closing:Option<wbd_recovery::quality_window::ClosedWindow>,
    last_settled:Option<u64>,next_id:u64,next_open:u64,
    last_report:Option<u64>,counters:[u64;14],
    // No timer after an idle close until genuine M4 first-send progresses.
    last_open_gate_pn:Option<u64>,
    slow:VecDeque<(u64,wbd_recovery::quality_window::LossBounds)>,
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl LinuxQualityTx{
    fn new(lane:wbd_types::LaneKey,epoch:[u8;16],
        direction:wbd_recovery::WireDirection)->Self{
        Self{lane,epoch,direction,sender:None,
            history:wbd_recovery::quality_window::SendHistory::new(lane,epoch,direction),
            closing:None,last_settled:None,next_id:0,next_open:0,last_report:None,
            counters:[0;14],last_open_gate_pn:None,
            slow:VecDeque::with_capacity(16)}
    }
    // A START can be authenticated before any DATA with PN >= first.
    // Its time-based CLOSE is not executable until a REAL first copy
    // enters this window. Never hand a permanently expired, impossible
    // deadline to the TUN worker: that starves original application ingress.
    fn next_close_deadline(&self)->Option<MonoNs>{
        self.sender.as_ref().filter(|sender|
            self.last_settled.is_some_and(|p|p>=sender.key().first.0)
        ).and_then(|sender|sender.timed_close_deadline())
    }
    fn due(&self,now:MonoNs)->bool{
        (self.closing.is_some()&&now.0>=self.next_open)||
        self.sender.as_ref().is_some_and(|s|
            (self.last_settled.is_some_and(|p|p>=s.key().last.0)||
                (s.timed_close_due(now)&&self.last_settled.is_some_and(
                    |p|p>=s.key().first.0))))||
        (self.sender.is_none()&&self.closing.is_none()&&
            now.0>=self.next_open&&self.last_settled.is_some_and(
                |p|self.last_open_gate_pn.is_none_or(|last|p>last)))
    }
    fn next_signal(&mut self,next_pn:u64,now:MonoNs)
        ->Result<Option<crate::v4_native_health::QualityWindowSignal>,i32>{
        use crate::v4_native_health::{QualityWindowSignal as Signal,QualitySignalKind as Kind};
        if self.closing.is_none()&&self.sender.as_ref().is_some_and(|s|
            self.last_settled.is_some_and(|p|p>=s.key().last.0)||
            (s.timed_close_due(now)&&self.last_settled.is_some_and(
                |p|p>=s.key().first.0))){
            let last=self.last_settled.ok_or(BAD_STAGE)?
                .min(self.sender.as_ref().ok_or(BAD_STAGE)?.key().last.0);
            let closed=self.sender.as_mut().ok_or(BAD_STAGE)?
                .close_prefix(now,wbd_types::RecordPn(last))
                .map_err(|_|BAD_STAGE)?;
            self.last_open_gate_pn=self.last_settled;
            self.sender=None;self.closing=Some(closed);
        }
        if let Some(w)=self.closing {
            if now.0<self.next_open{return Ok(None)}
            return Ok(Some(Signal{kind:Kind::Close,id:w.key.id,
                first:w.key.first.0,last:w.key.last.0,first_sent:w.first_sent,
                complete:w.complete,capacity_limited:w.capacity_limited}))
        }
        if self.sender.is_some()||now.0<self.next_open||
            !self.last_settled.is_some_and(|p|
                self.last_open_gate_pn.is_none_or(|last|p>last)){
            return Ok(None)
        }
        let first=next_pn.checked_add(1).ok_or(BAD_STAGE)?;
        let last=first.checked_add(1023).ok_or(BAD_STAGE)?;
        let id=self.next_id.checked_add(1).ok_or(BAD_STAGE)?;
        let key=wbd_recovery::quality_window::WindowKey{
            lane:self.lane,epoch:self.epoch,direction:self.direction,id,
            first:wbd_types::RecordPn(first),last:wbd_types::RecordPn(last)};
        self.sender=Some(wbd_recovery::quality_window::SendWindowSampler::new(
            key,now).map_err(|_|BAD_STAGE)?);
        self.history.begin_sample(key);
        self.next_id=id;
        Ok(Some(Signal{kind:Kind::Start,id,first,last,
            first_sent:0,complete:false,capacity_limited:false}))
    }
    fn complete_signal(&mut self,signal:crate::v4_native_health::QualityWindowSignal,
        accepted:bool,now:MonoNs)->Result<(),i32>{
        use crate::v4_native_health::QualitySignalKind as Kind;
        match signal.kind{
            Kind::Start=>{
                if accepted{self.sender.as_mut().ok_or(BAD_STAGE)?
                    .on_start_send_result(true);}
                else{self.sender=None;self.next_open=now.0.saturating_add(1_000_000_000);}
            },
            Kind::Close=>if accepted{
                let w=self.closing.take().ok_or(BAD_STAGE)?;
                self.history.close(w).map_err(|_|BAD_STAGE)?;
                self.next_open=now.0.saturating_add(1_500_000_000);
            }else{
                // Kernel backpressure is UNKNOWN, not a busy deadline loop.
                self.next_open=now.0.saturating_add(500_000_000);
            }
        }
        Ok(())
    }
    fn settle_batch(&mut self,records:&[(wbd_types::RecordPn,u64)],
        copied:usize,uncertain:usize,control_last:bool,
        fec_mode:bool,fec_sources:&[(u64,u8,u64)]){
        use wbd_recovery::quality_window::FirstSendStatus;
        let data=records.len().saturating_sub(usize::from(control_last));
        for (i,(pn,_)) in records.iter().enumerate(){
            self.last_settled=Some(pn.0);
            if i>=data||fec_mode&&
                !fec_sources.iter().any(|(p,k,_)|*p==pn.0&&*k==2){continue}
            if let Some(sender)=self.sender.as_mut(){
                sender.on_first_send(*pn,if i<copied{
                    FirstSendStatus::Accepted
                }else if i==copied&&uncertain!=0{
                    FirstSendStatus::Uncertain
                }else{FirstSendStatus::DefinitelyNotSent});
            }
        }
    }
    fn accept_report(&mut self,report:wbd_recovery::quality_window::WireReport,
        now:MonoNs){
        if self.last_report.is_some_and(|old|report.id<=old){return}
        match self.history.assess_wire_with_age(report,now){
            Ok((bounds,age))=>{
                self.last_report=Some(report.id);
                if std::env::var_os("WBD_FEC_EGRESS_DIAG").is_some_and(|v|v=="1"){
                    eprintln!("V4_PUBLIC_AUTO_QUALITY_REPORT_ACCEPT id={} first={} last={} sent={} received={} lower={} upper={} age_ns={}",
                        report.id,report.first,report.last,bounds.first,report.received_unique,bounds.lower,bounds.upper,age);
                }
                let vals=[u64::from(bounds.first),u64::from(bounds.first-bounds.upper),
                    u64::from(bounds.lower),0,u64::from(bounds.upper-bounds.lower)];
                for (slot,v) in self.counters[..5].iter_mut().zip(vals){
                    *slot=slot.saturating_add(v);
                }
                self.counters[10]=self.counters[10].saturating_add(1);
                self.counters[12]=self.counters[12].saturating_add(age);
                self.counters[13]=self.counters[13].saturating_add(1);
                if self.slow.len()==16{
                    self.slow.pop_front();
                    self.counters[11]=self.counters[11].saturating_add(1);
                }
                self.slow.push_back((now.0.saturating_add(5_000_000_000),bounds));
            },
            // An unmatched/censored report is not a host-capacity event.
            // It contributes no successful sample and no inferred zero loss.
            Err(err)=>{
                if std::env::var_os("WBD_FEC_EGRESS_DIAG").is_some_and(|v|v=="1"){
                    eprintln!("V4_PUBLIC_AUTO_QUALITY_REPORT_REJECT id={} first={} last={} sent={} received={} complete={} capacity={} error={:?}",
                        report.id,report.first,report.last,report.first_sent,report.received_unique,report.complete,report.capacity_limited,err);
                }
            },
        }
    }
    fn advance(&mut self,now:MonoNs){
        while self.slow.front().is_some_and(|x|x.0<=now.0){
            let Some((_,b))=self.slow.pop_front()else{break};
            let vals=[u64::from(b.first),u64::from(b.first-b.upper),
                u64::from(b.lower),0,u64::from(b.upper-b.lower)];
            for (slot,v) in self.counters[5..10].iter_mut().zip(vals){
                *slot=slot.saturating_add(v);
            }
        }
    }
}
#[cfg(all(test,feature="fec2_product_record",target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn plan027_linux_auto_sender_window_real_kernel_census_and_matched_maturity(){
    use wbd_recovery::quality_window::{WireReport,QualityError};
    use wbd_recovery::WireDirection;
    let lane=wbd_types::LaneKey{
        tunnel:wbd_types::TunnelKey{slot:1,generation:3},slot:2,generation:3};
    let mut tx=LinuxQualityTx::new(lane,[7;16],WireDirection::ClientToServer);
    assert!(!tx.due(MonoNs(1)), "idle sender has no quality work");
    tx.last_settled=Some(40); // one actual first-copy observation
    assert!(tx.due(MonoNs(1)));
    let start=tx.next_signal(40,MonoNs(1)).unwrap().unwrap();
    assert_eq!((start.first,start.last,start.id),(41,1064,1));
    tx.complete_signal(start,true,MonoNs(2)).unwrap();
    assert!(tx.next_close_deadline().is_none(),
        "a START with no in-window DATA must not schedule stale CLOSE");
    assert!(!tx.due(MonoNs(9_000_000_000)),
        "missing DATA cannot manufacture an always-due control");
    assert!(tx.next_signal(40,MonoNs(9_000_000_000)).unwrap().is_none());
    tx.settle_batch(&[(wbd_types::RecordPn(41),132)],1,0,false,false,&[]);
    assert!(tx.next_close_deadline().is_some(),
        "first true M4 DATA permits bounded timed closure");
    for pn in 42..=1064u64{
        tx.settle_batch(&[(wbd_types::RecordPn(pn),132)],1,0,false,false,&[]);
    }
    let close=tx.next_signal(1065,MonoNs(1_000_000_000)).unwrap().unwrap();
    assert_eq!(close.first_sent,1024);
    assert!(close.complete && !close.capacity_limited);
    tx.complete_signal(close,true,MonoNs(1_000_000_100)).unwrap();
    let r=WireReport{id:1,first:41,last:1064,first_sent:1024,
        received_unique:900,possibly_repaired:10,
        mature:true,complete:true,capacity_limited:false};
    tx.accept_report(r,MonoNs(4_000_000_000));
    tx.accept_report(r,MonoNs(4_000_000_000));
    assert_eq!(&tx.counters[..5],&[1024,890,124,0,10]);
    assert_eq!(tx.counters[10],1);
    tx.advance(MonoNs(9_000_000_001));
    assert_eq!(&tx.counters[5..10],&[1024,890,124,0,10]);
    tx.accept_report(WireReport{first_sent:1023,id:2,..r},
        MonoNs(9_000_000_002));
    assert_eq!(tx.counters[11],0);
    assert_eq!(tx.counters[10],1);
    let _=QualityError::Unknown;
}

#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
struct PendingVirtualNormal{
    binding:wbd_platform::virtual_lan::VirtualCarrierBinding,
    budget:crate::v4_owner_crypto::ScopedVirtualBudget,
}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
#[derive(Default)]
struct VirtualWorkerSlots{
    rx:Option<wbd_platform::virtual_lan::SteadyRx>,
    tx:Option<VirtualTxEndpoint>,
}

#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
#[derive(Default)]
struct VirtualTxReceipts{copied:u64,copied_l3:u64,uncertain:u64,uncertain_l3:u64}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
struct VirtualTxEndpoint{
    tx:wbd_platform::virtual_lan::TxAuthority,
    proof:wbd_platform::virtual_lan::VirtualLinkProof,
    budget:crate::v4_owner_crypto::ScopedVirtualBudget,
    generation:u32,
    last_verified:Instant,
    scratch:[u8;80],
    receipts:VirtualTxReceipts,
}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
impl VirtualTxEndpoint{
    fn refresh_existing_boundary(&mut self,now:Instant)->Result<(),i32>{
        if !self.proof.current(){return Err(BAD_STAGE)}
        // Same frequency cap as existing physical route refresh, invoked
        // only in existing owner/TX turn. No added timer, reader or thread.
        if now.saturating_duration_since(self.last_verified)>=Duration::from_secs(1){
            self.tx.verify_same_link(self.proof).map_err(|_|BAD_STAGE)?;
            self.last_verified=now;
        }
        Ok(())
    }
    fn same_scope(&self,flow:crate::v4_protected_handoff::GoFlow,generation:u32,server:bool)->bool{
        generation==self.generation&&!server&&!flow.is_ipv6()&&self.proof.current()
            &&self.tx.carrier_id()==self.proof.tap().carrier_id()&&self.proof.lease().address==flow.client_ip
            &&self.proof.allows_destination(flow.server_ip)
    }
    fn send_ready<H:wbd_types::buffer_contract::FrozenRecordHandle>(&mut self,flow:crate::v4_protected_handoff::GoFlow,
        generation:u32,server:bool,records:&[H],presentations:&[Presentation])->wbd_platform::linux_batch::KernelSendReport{
        use wbd_platform::{TxBatchOutcome,TxError,linux_batch::{KernelSendReport,KernelSendSignal}};
        if !self.same_scope(flow,generation,server){
            return KernelSendReport{outcome:TxBatchOutcome{accepted_prefix:0,uncertain_index:None,error:Some(TxError::IoFailed)},signal:KernelSendSignal::RouteUnavailable}
        }
        let report=wbd_platform::virtual_scatter_adapter::send_original_ready(&mut self.tx,records,flow.ipv4_tuple(false),
            presentations,None,self.budget.frame.effective_packet_mtu,&mut self.scratch);
        let copied=report.outcome.accepted_prefix.min(records.len());
        self.receipts.copied=self.receipts.copied.saturating_add(copied as u64);
        for record in &records[..copied]{self.receipts.copied_l3=self.receipts.copied_l3.saturating_add((flow.overhead()+record.bytes().len()) as u64);}
        if let Some(i)=report.outcome.uncertain_index{
            if i>=copied&&i<records.len(){
                self.receipts.uncertain=self.receipts.uncertain.saturating_add(1);
                self.receipts.uncertain_l3=self.receipts.uncertain_l3.saturating_add((flow.overhead()+records[i].bytes().len()) as u64);
            }
        }
        report
    }
}

#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
#[derive(Default)]
struct VirtualRxReceipts{frames:u64,slots:u64,filtered:u64,arp_copied:u64,arp_failed:u64,ack_copied:u64,ack_failed:u64}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
enum NormalRxEndpoint{
    Physical(Arc<ScopedRawIpv4Rx>),
    Virtual{rx:wbd_platform::virtual_lan::SteadyRx,mtu:usize,receipts:VirtualRxReceipts},
}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
enum NormalRxBatch{
    Physical(wbd_platform::linux_raw_carrier::RawReadyBatch),
    Virtual(wbd_platform::virtual_scatter_adapter::VirtualReadyBatch),
}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
impl NormalRxBatch{
    fn observed(&self)->usize{match self{Self::Physical(b)=>b.observed,Self::Virtual(b)=>b.observed}}
    fn consumed(&self)->usize{match self{Self::Physical(b)=>b.observed,Self::Virtual(b)=>b.frames_consumed}}
    fn would_block(&self)->bool{match self{
        Self::Physical(b)=>b.status==wbd_platform::linux_raw_carrier::RawReadyStatus::WouldBlock,
        Self::Virtual(b)=>b.status==wbd_platform::virtual_scatter_adapter::VirtualRxStatus::WouldBlock,
    }}
    fn virtual_terminal(&self)->bool{match self{
        Self::Physical(_)=>false,
        Self::Virtual(b)=>matches!(b.status,wbd_platform::virtual_scatter_adapter::VirtualRxStatus::End|
            wbd_platform::virtual_scatter_adapter::VirtualRxStatus::Failed(_)|
            wbd_platform::virtual_scatter_adapter::VirtualRxStatus::LeaseExpired|
            wbd_platform::virtual_scatter_adapter::VirtualRxStatus::InvalidBuffers),
    }}
    fn entry(&self,i:usize)->Option<wbd_platform::linux_raw_carrier::RawReadyEntry>{
        match self{Self::Physical(b)=>b.entry(i),Self::Virtual(b)=>b.entry(i)}
    }
}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
impl NormalRxEndpoint{
    fn receive(&mut self,slots:&mut[&mut[u8]],flow:crate::v4_protected_handoff::GoFlow,
        generation:u32,server_side:bool,persona:PacketPersona,sack:bool)->Result<NormalRxBatch,i32>{
        match self{
            Self::Physical(raw)=>{
                let r=if flow.is_ipv6(){raw.receive_kernel_multimsg_ipv6(generation,slots,flow.ipv6_tuple(!server_side),sack)}
                    else{raw.receive_kernel_multimsg_with_sack(generation,slots,flow.ipv4_tuple(!server_side),persona,sack)};
                r.map(NormalRxBatch::Physical).map_err(|_|INVALID)
            }
            Self::Virtual{rx,mtu,receipts}=>{
                if flow.is_ipv6()||server_side{return Err(BAD_STAGE)}
                // Inbound client receive uses server -> client exact tuple.
                let trusted=wbd_platform::rx_ipv4_tcp::TrustedRx{tuple:flow.ipv4_tuple(!server_side),persona,mtu:*mtu,authenticated_options:None};
                let b=wbd_platform::virtual_scatter_adapter::receive_original_slots(rx,slots,trusted,sack);
                receipts.frames+=b.frames_consumed as u64;receipts.slots+=b.observed as u64;
                receipts.filtered+=b.filtered as u64;receipts.arp_copied+=b.control_copied as u64;receipts.arp_failed+=b.control_failed as u64;
                Ok(NormalRxBatch::Virtual(b))
            }
        }
    }
    #[cfg(feature="fec2_product_record")]
    fn send_cosmetic_ack(&mut self,current_tx:&Mutex<Entry>,flow:crate::v4_protected_handoff::GoFlow,
        generation:u32,server_side:bool,seq:u32,ack:u32,sacks:&[wbd_platform::ipv4_tcp::SackRange32])->bool{
        match self{
            Self::Physical(_)=>{
                let current=current_tx.lock().ok().and_then(|entry|entry.raw_tx.as_ref().cloned());
                current.is_some_and(|raw|flow.send_ack(&raw,generation,server_side,seq,ack,sacks).is_ok())
            }
            Self::Virtual{rx,mtu,receipts}=>{
                if server_side||flow.is_ipv6(){return false}
                let copied=rx.submit_pure_ack(flow.ipv4_tuple(false),seq,ack,sacks,*mtu).is_ok();
                if copied{receipts.ack_copied+=1}else{receipts.ack_failed+=1}
                copied
            }
        }
    }
}

struct Entry{
    qos_priority:u8,qos_small:bool,qos_ready_turns:u64,
    generation:u32,
    server_side:bool,
    // Authenticated original TLS server-selected auto-IP /32. One field per
    // native generation; no per-packet registry lock or user IP authority.
    client_lease_ipv4:Option<[u8;4]>,
    owner:ProtectedScopedOwner,normal:Option<NormalOffReceive>,
    #[cfg(feature="m0_fec2_owner_probe")]
    protected_fec2_features:u16,
    #[cfg(feature="m0_fec2_owner_probe")]
    fec2_actual_peer_rx:Option<Fec2ActualPeerRxProbe>,
    #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_live_peer_rx:Option<crate::v4_fec2_live_rx::Fec2LiveRx>,
    // Developer-only separate original-Go TLS client TUN sink. Not a
    // product receive device or public capability grant.
    #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",
        any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_live_peer_tun:Option<Arc<ScopedTunSink>>,
    #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_receipt_sender:Option<Fec2ProbeReceiptSender>,
    #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_probe_budget_direction:Option<wbd_recovery::BudgetDirection>,
    #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_probe_budget_start_ns:u64,
    #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_probe_pending_policy:Option<(u8,u64)>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    tx_route:Option<WorkerRouteBudget>,
    // Original Go TLS-scoped verified interface used by every M4 RX/TX,
    // route, MTU and worker turn. Never accept a different device at Stop.
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    raw_ifname:Option<String>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_firstsend_m2:Option<Arc<Mutex<NormalFirstSendM2>>>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_startup_padding:Option<crate::v4_client_startup_padding::TunnelStartupPadding>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_pad_wire_limit:usize,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_pad_gc_ms:u64,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_pad_staged:Vec<(u64,u16)>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_pad_copied:(u64,u64),
    // Authentic first-delivery feedback, generated by the original moved
    // M3 replay opener; the native TX owner seals on its own PN allocator.
    #[cfg(feature="fec2_product_record")]
    rx_feedback:Option<Arc<Mutex<wbd_recovery::RxFeedbackState>>>,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64"),
        any(target_env="gnu",target_env="musl",target_os="android")))]
    quality_rx:Option<Arc<Mutex<LinuxQualityRx>>>,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    quality_tx:Option<LinuxQualityTx>,
    #[cfg(feature="fec2_product_record")]
    original_public_feedback_armed:bool,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    original_sack_permitted:bool,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
        any(target_env="gnu",target_env="musl",target_os="android")))]
    auto_low_rate_mode:bool,
    // Original credential-Go server sets expected TCP sender once before M4.
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    incoming_peer_persona:PacketPersona,
    #[cfg(feature="fec2_product_record")]
    feedback_queued:Option<(Option<wbd_recovery::FeedbackDraft>,u64,bool)>,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64"),
        any(target_env="gnu",target_env="musl",target_os="android")))]
    quality_report_queued:Option<wbd_recovery::quality_window::WindowKey>,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    quality_signal_queued:Option<crate::v4_native_health::QualityWindowSignal>,
    // One native Rust TX clock per actually armed original-Go product.
    #[cfg(feature="fec2_product_record")]
    native_health:Option<crate::v4_native_health::HealthClock>,
    #[cfg(feature="fec2_product_record")]
    native_health_policy:crate::v4_native_health::HealthPolicy,
    #[cfg(feature="fec2_product_record")]
    native_health_evidence:Option<Arc<crate::v4_native_health::AuthenticatedActivity>>,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    native_outer_quality:Option<Arc<crate::v4_native_health::OuterQuality>>,
    #[cfg(feature="fec2_product_record")]
    native_retire_notice_due:bool,
    #[cfg(feature="fec2_product_record")]
    native_retire_notice_inflight:bool,
    #[cfg(feature="fec2_product_record")]
    native_retire_notice_sent:bool,
    #[cfg(feature="fec2_product_record")]
    native_retire_notice_attempts:u8,
    #[cfg(feature="fec2_product_record")]
    native_retire_retry_not_before_ns:u64,
    #[cfg(feature="fec2_product_record")]
    original_outer:Option<Arc<Mutex<OriginalOuterRepair>>>,
    // One authenticated, immutable-per-worker public policy. V3 ON remains
    // unchanged; OFF cannot hold repair ciphertext or send outer DATA copies.
    #[cfg(feature="fec2_product_record")]
    outer_repair_enabled:bool,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    normal_off_applied_revision:u64,
    // Ordinary non-probe owner: only Go verified TLS feature7 may stage FEC2
    // Fixed. This is an intent, NEVER an applied claim before kernel FEC.
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    protected_features:u16,
    // One original credential-checked Go TLS GoLane snapshot. This remains
    // dormant until a complete original 2/4 lane set consumes it exactly
    // once into ONE native GameAdapter. Never hand caller raw key bytes.
    #[cfg(feature="fec2_product_record")]
    game_pending_cold:Option<UntrustedColdV4>,
    #[cfg(feature="fec2_product_record")]
    game_joined:bool,
    #[cfg(feature="fec2_product_record")]
    game_tx_boundary:u32,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fixed_pending:Option<(u8,u64)>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fixed_applied:Option<(u8,u64)>,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_live_tx:Option<crate::v4_fixed_stream::FixedStream>,
    // Actual pending driver loans, each tagged with its original same
    // M3 AEAD PN and source/repair kind. Reset only after synchronous M4.
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_staged_pns:Vec<(u64,u8,u64)>, // (real M4 PN, kind, exact FEC revision)
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_copied_source:u64,
    #[cfg(feature="fec2_product_record")]
    fec2_pending_m2_positive_baseline:u64,
    #[cfg(feature="fec2_product_record")]
    fec2_pending_m2_reverse_baseline:u64,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_copied_repair:u64,
    // Fixed-size existing TX-owner diagnosis, no payload or hot tracing.
    // source: payload/arena/seal; parity: policy/arena/seal;
    // real M4 noncopy: parity/source. Read once before Stop.
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_fail_reasons:[u64;8],
    // Original Go's EXACT applied policy controls the background FEC
    // receiver, not a second untrusted mode bit or a guessed TLS epoch.
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    fec2_rx_admit:Arc<AtomicBool>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    tx_route_revision:u64,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    raw_tx_lease_mtu:u32,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    h3285_raw_recovery:H3285RawRecovery,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    h3305_sndbuf_adapt:H3305SndbufAdapt,
    // Generation/epoch-scoped, never wrap into an active fragment ID.
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    next_link_packet_id:u32,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    workers:Option<LoopWorkers>,
    #[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    reclaim_registration:Option<crate::v4_allocator_reclaim::Registration>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    shared_tun:Option<SharedTunSession>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    joining:bool,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    counters:Arc<LoopCounts>,
    arena:Arena,phase:u32,
    rx_boundary:u32,wire_limit:u16,staged_count:u32,staged_bytes:u32,
    // Extended only after this same-session AEAD+PN opener admits real data.
    // The fixed Go bootstrap boundary cannot serve as the seq32 anchor forever.
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    rx_seq_anchor:u64,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    flow:crate::v4_protected_handoff::GoFlow,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    raw_rx:Option<Arc<ScopedRawIpv4Rx>>,
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    pending_virtual_normal:Option<PendingVirtualNormal>,
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    virtual_worker_slots:Option<Arc<Mutex<VirtualWorkerSlots>>>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    raw_tx:Option<Arc<ScopedRawIpv4Tx>>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    tun_sink:Option<Arc<ScopedTunSink>>,
}
// Global registry only handles lifetime lookup. Once the original
// authenticated Go control starts perpetual workers, RX's actual AEAD+PN,
// LINK and M1 arena are MOVED to RX; this Entry guards TX/control only.
#[cfg(feature="fec2_product_record")]
struct GameGroupNative{
    qos_priority:u8,qos_small:bool,
    adapter:Arc<Mutex<crate::v4_game_lane::GameAdapter>>,
    handles:Vec<u64>,stopped:bool,stopping:bool,
    original_identity:ColdIdentity,
    client_lease_ipv4:Option<[u8;4]>,
    // Game server's optional shared single-reader route is an authenticated
    // /32. One Game group owns its private receiver and Stop fence only.
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
        any(target_env="gnu",target_env="musl",target_os="android")))]
    shared_tun:Option<SharedTunSession>,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    peer_mss:u16,
    // M4 Game never registers Normal's outer M2 shadow/repair timer.
    outer_repair_enabled:bool,
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
        any(target_env="gnu",target_env="musl",target_os="android")))]
    health_policy:crate::v4_native_health::HealthPolicy,
    // The SAME original-Go server-selected peer persona as Normal, for
    // authentic Windows11 kernel TCP envelopes across 2/4 Game lanes.
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
        any(target_env="gnu",target_env="musl",target_os="android")))]
    peer_persona:PacketPersona,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    server:bool,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    flows:Vec<crate::v4_protected_handoff::GoFlow>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    tx_seqs:Vec<u64>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    rx_seqs:Vec<u32>,
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    drivers:Option<crate::v4_game_public_kernel::GameKernelOwner>,
}
// Dedicated group handles have different low tag from existing original
// committed per-lane Go owner. Both must be stopped/released together.
struct Registry{
    generation:u32,entries:BTreeMap<u64,Arc<Mutex<Entry>>>,
    #[cfg(feature="fec2_product_record")]
    game_groups:BTreeMap<u64,GameGroupNative>,
}
fn registry()->&'static Mutex<Registry>{
    static R:OnceLock<Mutex<Registry>>=OnceLock::new();
    R.get_or_init(||Mutex::new(Registry{
        generation:1,entries:BTreeMap::new(),
        #[cfg(feature="fec2_product_record")]
        game_groups:BTreeMap::new(),
    }))
}
fn session(handle:u64)->Result<Arc<Mutex<Entry>>,i32>{
    let r=registry().lock().map_err(|_|BAD_STAGE)?;
    r.entries.get(&handle).cloned().ok_or(UNKNOWN)
}
fn prepare(cold:&[u8],command:&[u8])->Result<u64,i32>{
    prepare_side(cold,command,true)
}
fn prepare_side(cold:&[u8],command:&[u8],server_side:bool)->Result<u64,i32>{
    let handoff=PrivateGoV4Handoff::decode(command).map_err(|_|INVALID)?;
    let data=UntrustedColdV4::parse(cold).map_err(|_|INVALID)?;
    if data.identity().server!=server_side{return Err(INVALID)}
    // Feature7 is permitted only in the genuine pinned original-Go V4 TLS
    // post-reply/Detach owner and only with compiled M3 source/repair record,
    // true client-side RX, and original M2 reverse feedback native integration.
    if !server_side && handoff.negotiated_features!=3 {
        #[cfg(feature="fec2_product_record")]
        if handoff.negotiated_features!=7{return Err(INVALID)}
        #[cfg(not(feature="fec2_product_record"))]
        {return Err(INVALID)}
    }
    let mut r=registry().lock().map_err(|_|BAD_STAGE)?;
    if !native_session_room(r.entries.len()){return Err(FULL)}
    let generation=r.generation;
    r.generation=generation.checked_add(1).ok_or(FULL)?;
    let handle=(u64::from(generation)<<32)|0x5742;
    // Only in the opt-in trusted original Go TLS callback: create a
    // separate CLIENT receive replay bitmap using the original authenticated
    // Go server-to-client direction key. This is an independent PEER RX for
    // an actual kernel packet, not a new Rust TX owner or product pathway.
    #[cfg(feature="m0_fec2_owner_probe")]
    let fec2_actual_peer_rx=if handoff.negotiated_features==7{
        let (_,s2c)=data.internal_direction_keys();
        let replay=wbd_codec::record_replay::ReplayWindowConfig{
            pn_per_second:1000,cache_horizon_ms:3000,
            fec_horizon_ms:1000,rtt_ms:500,metadata_budget_bytes:8192
        };
        let opener=if data.identity().cipher==4 {
            wbd_codec::record_replay::ReplayProtectedLaneRx::new_xor_obfs(
                s2c,usize::from(data.identity().client_limit),replay
            ).map_err(|_|INVALID)?
        } else {
            let suite=wbd_codec::record_crypto::RecordSuite::try_from(
                data.identity().cipher).map_err(|_|INVALID)?;
            wbd_codec::record_replay::ReplayProtectedLaneRx::new_for_suite(
                s2c,usize::from(data.identity().client_limit),suite,replay
            ).map_err(|_|INVALID)?
        };
        let feedback=wbd_recovery::RxFeedbackState::new(
            wbd_recovery::RxFeedbackConfig{
                max_retained_pages:8,max_pages_per_report:8,
                retention_ns:100_000_000,srtt_ns:8_000_000,
            }
        ).map_err(|_|INVALID)?;
        Some(Fec2ActualPeerRxProbe{
            opener,codec:wbd_codec::fec_v2::Rs16::new(),
            block_id:None,source0:None,finished:false,feedback,
            first_sources:0,first_repairs:0,recovered_sources:0
        })
    }else{None};
    #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    let fec2_live_peer_rx=if handoff.negotiated_features==7{
        let (_,s2c)=data.internal_direction_keys();
        let replay=wbd_codec::record_replay::ReplayWindowConfig{
            pn_per_second:20000,cache_horizon_ms:200,
            fec_horizon_ms:150,rtt_ms:100,metadata_budget_bytes:256*1024,
        };
        let rx=if data.identity().cipher==4 {
            wbd_codec::record_replay::ReplayProtectedLaneRx::new_xor_obfs(
                s2c,usize::from(data.identity().client_limit),replay
            ).map_err(|_|INVALID)?
        } else {
            let suite=wbd_codec::record_crypto::RecordSuite::try_from(
                data.identity().cipher).map_err(|_|INVALID)?;
            wbd_codec::record_replay::ReplayProtectedLaneRx::new_for_suite(
                s2c,usize::from(data.identity().client_limit),suite,replay
            ).map_err(|_|INVALID)?
        };
        let exact=crate::v4_fec2_live_rx::VerifiedReceiveEpoch{
            generation,epoch:data.identity().logical_epoch,
            negotiated_features:handoff.negotiated_features,
            direction_s2c:true,
        };
        Some(crate::v4_fec2_live_rx::Fec2LiveRx::from_original_owner(
            exact,rx,usize::from(data.identity().client_limit))
            .map_err(|_|INVALID)?)
    }else{None};
    let owner=handoff.prepare_scoped_owner_for_side(
        &data,generation,handle,server_side
    ).map_err(|_|INVALID)?;
    let link_mtu=usize::from(if server_side {
        data.identity().server_limit
    }else{
        data.identity().client_limit
    })
        .checked_sub(FIXED_WIRE_OVERHEAD).ok_or(INVALID)?;
    let normal=NormalOffReceive::new_for_owner(&owner,link_mtu,link_mtu)
        .map_err(|_|INVALID)?;
    // The genuine FEC2 owner keeps one original M1 plaintext loan until
    // its short parity job retires PLUS a separate immutable ciphertext loan
    // in the <=2s M2 receipt/repair shadow. At ~100+ actual outer first
    // sends/s, 600ms RTT and partial feedback, the original 128-slot pool
    // starved BOTH fresh systematic and parity (S013 measured 5k/18k
    // NoCapacity failures per side with zero seal/driver failures).
    // In the real 2Mbps/408ms RTT Normal scenario the 128 shared M1 slabs
    // were exhausted (227/234 already-consumed TUN packets lost). The shadow
    // retains immutable M1 slab references until verified ACK or completion.
    // Original Normal/off at 10Mbps with RTT400ms ran out of 496 DATA
    // loans even after reserving 16 receipt slots: zero-netem A/B showed
    // >11k deferred reads per side and 819/936 TUN TX drops during steady.
    // RX unique-to-TUN and successful TX sealing conserve; this is a source
    // flight-capacity boundary, not lost encrypted packets or VM pressure.
    // At Normal/off TCP1 10Mbps/direction, 0% netem loss and RTT ~400ms,
    // actual M1 peak reached 1009/1024 with 16 feedback slots reserved;
    // source TUN kernel TX drops rose 132/359 and inner TCP retransmitted
    // 97/303 times (run39937279597). Enlarging the fixed small-slab backing
    // to 2048 (~4.5MiB charged per endpoint) restores spare source flight
    // capacity without allowing TUN reads before an owned slab exists.
    // This is not the 500Mbps lazy-payload-pool design.
    // FEC feature7 shares the constructor, so its passive cold backing also
    // grows; FEC data algorithms/configuration and tests are not changed.
    // Neither receipt expiry, retry quota, crypto nor Stop changes.
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    let fec2_product_pool=handoff.negotiated_features==7;
    #[cfg(not(all(feature="fec2_product_record",any(target_os="linux",target_os="android"))))]
    let fec2_product_pool=false;
    let public_normal_pool=cfg!(target_os="linux")
        && cfg!(feature="fec2_product_record");
    // Windows original Go/TLS Normal/off uses the same bounded M1 arena
    // ownership as Linux, but its native Npcap/M2 flight needs a distinct
    // 2048-slot, 5MB generation-scoped lease (proven Windows source).
    // Keep all frozen W168 Linux FEC/Game/TUN allocations unchanged.
    let windows_normal_off_pool=cfg!(target_os="windows") &&
        handoff.negotiated_features==3;
    let (slots,bytes)=if windows_normal_off_pool {
        (2048,5_000_000)
    }else if fec2_product_pool || public_normal_pool {
        (2048,4_800_000)
    }else{(128,1_000_000)};
    let arena=Arena::new(generation,slots,2048,128,bytes)
        .map_err(|_|FULL)?;
    r.entries.insert(handle,Arc::new(Mutex::new(Entry{
        generation,server_side,client_lease_ipv4:None,qos_priority:0,qos_small:false,qos_ready_turns:0,
        owner,normal:Some(normal),arena,phase:PH_PREPARED,rx_boundary:handoff.rx_boundary,
        #[cfg(feature="m0_fec2_owner_probe")]
        protected_fec2_features:handoff.negotiated_features,
        #[cfg(feature="m0_fec2_owner_probe")]
        fec2_actual_peer_rx,
        #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_live_peer_rx,
        #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",
            any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_live_peer_tun:None,
        #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_receipt_sender:None,
        #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_probe_budget_direction:None,
        #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_probe_budget_start_ns:0,
        #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_probe_pending_policy:None,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        rx_seq_anchor:u64::from(handoff.rx_boundary),
        wire_limit:if server_side{data.identity().server_limit}else{data.identity().client_limit},
        staged_count:0,staged_bytes:0,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        flow:handoff.flow,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        tx_route:None,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        raw_ifname:None,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_firstsend_m2:None,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_startup_padding:None,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_pad_wire_limit:0,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_pad_gc_ms:0,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_pad_staged:Vec::with_capacity(32),
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_pad_copied:(0,0),
        #[cfg(feature="fec2_product_record")]
        rx_feedback:None,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
            any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        quality_rx:None,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        quality_tx:None,
        #[cfg(feature="fec2_product_record")]
        original_public_feedback_armed:false,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
        original_sack_permitted:false,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        auto_low_rate_mode:false,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        incoming_peer_persona:PacketPersona::Legacy,
        #[cfg(feature="fec2_product_record")]
        feedback_queued:None,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
            any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        quality_report_queued:None,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        quality_signal_queued:None,
        #[cfg(feature="fec2_product_record")]
        native_health:None,
        #[cfg(feature="fec2_product_record")]
        native_health_policy:crate::v4_native_health::HealthPolicy::default_connected(),
        #[cfg(feature="fec2_product_record")]
        native_health_evidence:None,
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        native_outer_quality:None,
        #[cfg(feature="fec2_product_record")]
        native_retire_notice_due:false,
        #[cfg(feature="fec2_product_record")]
        native_retire_notice_inflight:false,
        #[cfg(feature="fec2_product_record")]
        native_retire_notice_sent:false,
        #[cfg(feature="fec2_product_record")]
        native_retire_notice_attempts:0,
        #[cfg(feature="fec2_product_record")]
        native_retire_retry_not_before_ns:0,
        #[cfg(feature="fec2_product_record")]
        original_outer:None,
        #[cfg(feature="fec2_product_record")]
        outer_repair_enabled:true,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        normal_off_applied_revision:0,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        protected_features:handoff.negotiated_features,
        #[cfg(feature="fec2_product_record")]
        game_pending_cold:if handoff.negotiated_features==7{Some(data)}else{None},
        #[cfg(feature="fec2_product_record")]
        game_joined:false,
        #[cfg(feature="fec2_product_record")]
        game_tx_boundary:0,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fixed_pending:None,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fixed_applied:None,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_live_tx:None,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_staged_pns:Vec::new(),
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_copied_source:0,
        #[cfg(feature="fec2_product_record")]
        fec2_pending_m2_positive_baseline:0,
        #[cfg(feature="fec2_product_record")]
        fec2_pending_m2_reverse_baseline:0,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_copied_repair:0,
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_fail_reasons:[0;8],
        #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        fec2_rx_admit:Arc::new(AtomicBool::new(false)),
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        tx_route_revision:0,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        raw_tx_lease_mtu:0,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        h3285_raw_recovery:H3285RawRecovery::default(),
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        h3305_sndbuf_adapt:H3305SndbufAdapt::default(),
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        next_link_packet_id:1,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        workers:None,
        #[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        reclaim_registration:None,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        shared_tun:None,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        joining:false,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        counters:Arc::new(LoopCounts::default()),
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        raw_rx:None,
        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
        pending_virtual_normal:None,
        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
        virtual_worker_slots:None,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        raw_tx:None,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        tun_sink:None,
    })));
    Ok(handle)
}
// Go StageTransition bounds actual queued records and bytes, not a
// contiguous TCP sequence span. Loss/reordering can leave gaps larger
// than 64*wire_limit before Detach. Preserve the same serial boundary.
fn original_early_record_offset(boundary:u32,seq:u32)->Option<u64>{
    let delta=seq.wrapping_sub(boundary);
    (delta<=i32::MAX as u32).then_some(u64::from(boundary)+u64::from(delta))
}
fn stage(handle:u64,seq:u32,payload:&[u8])->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_PREPARED{return BAD_STAGE}
    let len=payload.len();
    let Some(offset)=original_early_record_offset(e.rx_boundary,seq)else{return INVALID};
    if len==0||len>usize::from(e.wire_limit)||e.staged_count>=MAX_EARLY
       ||e.staged_bytes.saturating_add(len as u32)>u32::from(e.wire_limit)*MAX_EARLY{return INVALID}
    let Ok(mut slab)=e.arena.allocate()else{return FULL};
    slab.writable()[..len].copy_from_slice(payload);
    match e.owner.offer_early(slab,0..len,offset,MonoNs(0)){
        Ok(EarlyAccepted::Staged)=>{e.staged_count+=1;e.staged_bytes+=len as u32;OK}
        _=>INVALID
    }
}
fn commit(handle:u64,count:u32,bytes:u32,tx_boundary:u32)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_PREPARED{return BAD_STAGE}
    if count!=e.staged_count||bytes!=e.staged_bytes||count>MAX_EARLY
       ||bytes>u32::from(e.wire_limit)*MAX_EARLY{return INVALID}
    // Only Go's private callback after protected reply and successful
    // DetachTransition knows the exact post-reply SenderNext boundary.
    if e.owner.commit_after_detach(tx_boundary).is_err(){return BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {e.game_tx_boundary=tx_boundary;}
    e.phase=PH_ACTIVE;
    OK
}
// This probe binding is distinct from parsing untrusted WBGH/v2.
// It is called only from the original Go package's credential-checked
// private callback, after actual protected reply, Detach and Rust Commit.
// It is NOT compiled into default production (no public feature enable).
// Restricted, one-shot live M4 raw-kernel SEND probe for the same Go TLS
// authorized generation. It does NOT establish a production FEC2 data
// loop, receive repair, or deliver to a real TUN app.
// First completely materialize M3 source/repair in two original M1 slabs;
// use the SAME ProtectedScopedOwner / AEAD / PN / Seq / FrozenRecord,
// SAME M4 ScopedRawIpv4Tx, and definite synchronous kernel send result.
// Valid IPv4 UDP (127B total, 99B app), not a fake arbitrary RS symbol.
// The Go kernel app independently checks the UDP delivery and payload.
// Underlying original FEC2 parity geometry remains k2, e1.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_expected_udp_ipv4()->Vec<u8>{
    let mut b=vec![0u8;127];
    b[0]=0x45;b[8]=64;b[9]=17;
    b[2..4].copy_from_slice(&127u16.to_be_bytes());
    b[4..6].copy_from_slice(&9102u16.to_be_bytes());
    b[12..16].copy_from_slice(&[10,241,20,2]);
    b[16..20].copy_from_slice(&[10,241,20,1]);
    b[20..22].copy_from_slice(&42001u16.to_be_bytes());
    b[22..24].copy_from_slice(&49231u16.to_be_bytes());
    b[24..26].copy_from_slice(&107u16.to_be_bytes());
    for (i,v) in b[28..].iter_mut().enumerate(){
        *v=((i*7+5)%251) as u8
    }
    let mut sum=0u32;
    for pair in b[..20].chunks_exact(2){
        sum+=u32::from(u16::from_be_bytes([pair[0],pair[1]]));
    }
    while sum>0xffff{sum=(sum&0xffff)+(sum>>16)}
    b[10..12].copy_from_slice(&(!(sum as u16)).to_be_bytes());
    b
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_real_kernel_raw_once(
    handle:u64,ifindex:u32
)->Result<[(u64,u32,usize);2],i32>{
    use crate::v4_fixed_stream::{FixedStream,DriverProof};
    use crate::runtime::fec2_owner::SourceTicket;
    use wbd_types::ConfigRevision;
    let cell=session(handle)?;
    let mut guard=cell.lock().map_err(|_|BAD_STAGE)?;
    let e:&mut Entry=&mut guard;
    if e.phase!=PH_ACTIVE || e.workers.is_some()
        ||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound()
        ||e.fec2_receipt_sender.is_some(){
        return Err(BAD_STAGE)
    }
    // Actual OFF means no new M1 source/parity or M3 PN can be sealed.
    // A newer requested enable may only become applied after M4 copies a
    // new authenticated block; a stale OFF status cannot send anything.
    if e.owner.fec2_probe_applied_policy().is_some_and(|(p,_)|p==7)
        && e.fec2_probe_pending_policy.is_none()
        && e.fixed_pending.is_none(){return Err(BAD_STAGE)}
    if e.raw_tx.is_none(){
        let raw=ScopedRawIpv4Tx::open("lo",ifindex,e.generation)
            .map_err(|_|INVALID)?;
        e.raw_tx=Some(Arc::new(raw));
    }
    let route=e.owner.observe_linux_normal_off_route_budget(
        "lo",ifindex,Ipv4Addr::from(e.flow.client_ip)
    ).map_err(|_|INVALID)?;
    let budget=route.frame;
    let flow=e.flow;
    let tuple=Ipv4Tuple{
        src_ip:&flow.server_ip,dst_ip:&flow.client_ip,
        src_port:flow.server_port,dst_port:flow.client_port,
    };
    let presentation=Presentation{
        ack32:1,advertised_window:65_535,ip_id:43,
        persona:PacketPersona::Legacy,
    };
    let raw=Arc::clone(e.raw_tx.as_ref().ok_or(BAD_STAGE)?);
    let a=(0..113).map(|n|(n%251) as u8).collect::<Vec<_>>();
    let b=fec2_probe_expected_udp_ipv4();
    // Source policy actually chosen by the ORIGINAL Go FecV2Step and
    // bound after its authenticated TLS/Detach commit. No cold/peer
    // unauthenticated value can supply this setting. This is still only
    // the feature-gated one-shot probe, NOT a product continuous scheduler.
    let (policy,revision)=e.fixed_pending
        .or(e.fec2_probe_pending_policy)
        .or_else(||e.owner.fec2_probe_applied_policy())
        .ok_or(BAD_STAGE)?;
    // M0's already Actions-frozen bounded multi-block owner composition,
    // reused by this SAME original Go TLS->Rust owner and M4 raw kernel.
    // The probe requests only one k2 source pair (real multi-block kernel
    // delivery still separately unqualified).
    let mut stream=FixedStream::new(
        policy,revision,budget.record_payload_mtu
    ).ok_or(INVALID)?;
    let mut storage=Vec::with_capacity(1);
    let mut out=[(0u64,0u32,0usize);2];
    let mut tickets:[Option<SourceTicket>;2]=[None,None];
    let mut confirmed:Vec<(crate::memory::FrozenRecord,usize)>=Vec::with_capacity(2);
    for (i,frame) in [&a[..],&b[..]].into_iter().enumerate(){
        let mut source_slab=e.arena.allocate().map_err(|_|FULL)?;
        let end=14usize.checked_add(frame.len()).ok_or(INVALID)?;
        if end>source_slab.writable().len(){return Err(INVALID)}
        source_slab.writable()[14..end].copy_from_slice(frame);
        let mut callback_error=None;
        let accepted=stream.offer_source(
            source_slab,14..end,MonoNs((i as u64)*1_000),
            |ticket,first_frame|{
                if ticket.index!=i as u8 ||
                    ticket.revision!=ConfigRevision(revision) ||
                    first_frame!=frame{
                    callback_error=Some(INVALID);return false
                }
                tickets[i]=Some(ticket);
                // Inject ONE known lost source at the network boundary:
                // source1 was accepted and retained by M1, but not sent.
                // It MUST count as not-enqueued, never as a driver ACK.
                if i==1{return false}
                let sent=(||->Result<(u64,u32,usize),i32>{
                    let payload=wbd_codec::fec_v2::source_owned(
                        ticket.block_id,ticket.index,first_frame,
                        budget.record_payload_mtu
                    ).map_err(|_|INVALID)?;
                    let mut slab=e.arena.allocate().map_err(|_|FULL)?;
                    let last=14usize.checked_add(payload.len()).ok_or(INVALID)?;
                    if last>slab.writable().len(){return Err(INVALID)}
                    slab.writable()[14..last].copy_from_slice(&payload);
                    let sealed=e.owner.seal_fec2_probe_one(
                        slab,payload.len(),2,budget,15,loop_now()
                    ).map_err(|_|INVALID)?;
                    let (copied,frozen)=e.owner.submit_scoped_raw_tx_shadow_probe_reusing(
                        &raw,tuple,presentation,loop_now(),&mut storage
                    ).map_err(|_|INVALID)?;
                    if copied<=sealed.2||frozen.metadata().pn.0!=sealed.0 {
                        return Err(INVALID)
                    }
                    confirmed.push((frozen,copied));
                    Ok(sealed)
                })();
                match sent{
                    Ok(sealed)=>{out[0]=sealed;true},
                    Err(err)=>{callback_error=Some(err);false},
                }
            },
        ).map_err(|_|INVALID)?;
        if let Some(err)=callback_error{return Err(err)}
        if !accepted.fec_retained||accepted.ticket!=tickets[i]
            ||accepted.source_enqueued!=(i==0){
            return Err(INVALID)
        }
    }
    let first=tickets[0].ok_or(INVALID)?;
    let missing=tickets[1].ok_or(INVALID)?;
    if first.block_id!=missing.block_id ||first.index!=0||missing.index!=1{
        return Err(INVALID)
    }
    // Original bounded M1 scheduler closes the sparse k2 block at its
    // due deadline. M3's prepared RS16 quantum is shared with the true
    // multi-block production-composition interface. For this *one-shot*
    // proof only row0 is sent; any other profile-planned rows are strictly
    // NOT_SENT, not a fabricated kernel copy or recovered peer delivery.
    let mut parity_error=None;
    let (emitted,confirmed_rows)=stream.poll_parity(
        MonoNs(8_000_001),|parity,block_id,row,actual_revision|{
            if block_id!=first.block_id ||
                actual_revision!=ConfigRevision(revision){
                parity_error=Some(INVALID);
                return DriverProof::NotSent
            }
            if row!=0{return DriverProof::NotSent}
            let attempt=(||->Result<(u64,u32,usize),i32>{
                let mut repair_slab=e.arena.allocate().map_err(|_|FULL)?;
                let end=14usize.checked_add(parity.len()).ok_or(INVALID)?;
                if end>repair_slab.writable().len(){return Err(INVALID)}
                repair_slab.writable()[14..end].copy_from_slice(parity);
                let sealed=e.owner.seal_fec2_probe_one(
                    repair_slab,parity.len(),3,budget,15,loop_now()
                ).map_err(|_|INVALID)?;
                let (copied,frozen)=e.owner.submit_scoped_raw_tx_shadow_probe_reusing(
                    &raw,tuple,presentation,loop_now(),&mut storage
                ).map_err(|_|INVALID)?;
                if copied<=sealed.2||frozen.metadata().pn.0!=sealed.0{
                    return Err(INVALID)
                }
                confirmed.push((frozen,copied));
                Ok(sealed)
            })();
            match attempt{
                Ok(sealed)=>{out[1]=sealed;DriverProof::Copied},
                Err(err)=>{parity_error=Some(err);DriverProof::NotSent},
            }
        }
    ).map_err(|_|INVALID)?;
    if let Some(err)=parity_error{return Err(err)}
    if emitted==0||confirmed_rows!=1{return Err(INVALID)}
    let report=stream.report();
    if report.outstanding_jobs!=0||report.queued_jobs!=0
        ||report.charged_bytes!=0||report.classes[0].r_sent!=1
        ||report.classes[0].source_not_ready!=1{
        return Err(INVALID)
    }
    stream.stop();
    if stream.poll_parity(MonoNs(8_000_002),|_,_,_,_|DriverProof::Copied).is_ok(){
        return Err(INVALID)
    }
    if confirmed.len()!=2{return Err(INVALID)}
    // Only now has the actual original M1 block formed with the chosen
    // profile and the original M4 kernel positively copied its immutable
    // source+repair. Before this point Go requested != Rust applied.
    if let Some((p,r))=e.fixed_pending {
        let (_,exact_epoch)=e.owner.receipt_probe_identity().ok_or(BAD_STAGE)?;
        e.owner.apply_fec2_probe_new_block_policy(exact_epoch,p,r)
            .map_err(|_|BAD_STAGE)?;
        e.fixed_pending=None;
        e.fixed_applied=Some((p,r)); // confirmed source+repair raw kernel copy
        #[cfg(feature="fec2_product_record")]
        e.fec2_rx_admit.store(true,Ordering::Release);
    }else if let Some((p,r))=e.fec2_probe_pending_policy {
        let (_,exact_epoch)=e.owner.receipt_probe_identity().ok_or(BAD_STAGE)?;
        e.owner.apply_fec2_probe_new_block_policy(exact_epoch,p,r)
            .map_err(|_|BAD_STAGE)?;
        e.fec2_probe_pending_policy=None;
    }
    let (lane,epoch)=e.owner.receipt_probe_identity().ok_or(BAD_STAGE)?;
    use wbd_recovery::{
        BudgetDirection,WireDirection,ReceiptState,ReceiptConfig,
        ReceiptRouteScope,
    };
    let direction=BudgetDirection{
        tunnel:lane.tunnel,direction:WireDirection::ServerToClient
    };
    let route=ReceiptRouteScope::checked(
        lane,lane,WireDirection::ServerToClient,epoch,
        (wbd_types::RecordPn(out[0].0),wbd_types::RecordPn(out[1].0)),
        (wbd_types::RecordPn(0),wbd_types::RecordPn(10))
    ).map_err(|_|INVALID)?;
    let mut shadow=ReceiptState::new(lane,ReceiptConfig{
        max_shadow_entries:4,pto_ns:30_000_000,reorder_window_ns:2_000_000
    }).map_err(|_|INVALID)?;
    if e.fec2_probe_budget_direction!=Some(direction){
        return Err(BAD_STAGE)
    }
    let mut process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let start=process.at_least(e.fec2_probe_budget_start_ns);
    process.broker.bind_receipt_route(direction,route,start)
        .map_err(|_|INVALID)?;
    use wbd_recovery::{MatureFirstSend,MaturityConfig,FirstSendKind,FirstSendOutcome};
    let mut mature=MatureFirstSend::new(
        route,MaturityConfig{max_live_data:4096},start
    ).map_err(|_|INVALID)?;
    for (frozen,outer_bytes) in confirmed {
        // This is the FINAL synchronous original M4 kernel copied prefix:
        // firstsent is never estimated from RX, repair or allocation.
        mature.on_first_send(lane,FirstSendKind::Data,
            FirstSendOutcome::Accepted{
                pn:frozen.metadata().pn,wire_bytes:outer_bytes as u64
            },start).map_err(|_|INVALID)?;
        shadow.on_sent(frozen,start,MonoNs(start.0.saturating_add(150_000_000)))
            .map_err(|_|INVALID)?;
        process.broker.on_fresh_accepted(direction,outer_bytes as u64,start)
            .map_err(|_|INVALID)?;
    }
    if shadow.outstanding()!=2{return Err(INVALID)}
    e.fec2_receipt_sender=Some(Fec2ProbeReceiptSender{
        shadow,direction,route,start_ns:start.0,repair_submitted:false,
        mature,mature_2s:wbd_recovery::MatureWindow::default(),
        mature_8s:wbd_recovery::MatureWindow::default(),mature_invalid:false
    });
    e.arena.drain_returns();
    Ok(out)
}
// Real release-code client FEC2 ingress owner: the ONLY Go caller is the
// verified V4ClientSession ColdSnapshot after original TLS feature7.
// Not reachable from the default engine ABI or the ordinary feature3 Go
// build. Go must still supply a real raw/TCP checked ingress and authenticated
// M2 acknowledgment before this can become a product feature.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct ReleaseClientRx {
    epoch:[u8;16],generation:u32,
    rx:crate::v4_fec2_live_rx::Fec2LiveRx,
    tun:ScopedTunSink,
    // C2S feedback comes only from AEAD-unique S2C DATA, never raw
    // metadata, and never grants remote APPLIED until actual kernel copy.
    feedback:wbd_recovery::RxFeedbackState,
    feedback_tx:wbd_codec::record_crypto::LaneTxCrypto,
    feedback_pending:Option<(wbd_recovery::FeedbackDraft,u64)>,
    delivered:u64,
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct ReleaseClientRegistry {
    next:u32,clients:BTreeMap<u64,ReleaseClientRx>,
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn release_clients()->&'static Mutex<ReleaseClientRegistry>{
    static REG:OnceLock<Mutex<ReleaseClientRegistry>>=OnceLock::new();
    REG.get_or_init(||Mutex::new(ReleaseClientRegistry{
        next:1,clients:BTreeMap::new(),
    }))
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_release_client_fec2_prepare(
    cold:*const u8,cold_len:usize,fd:i32,
    name:*const u8,name_len:usize,out:*mut u64
)->i32{
    if cold.is_null()||cold_len!=COLD_V4_LEN||
       fd<3||name.is_null()||name_len==0||name_len>15||
       out.is_null(){return INVALID}
    let Ok(name)=std::str::from_utf8(unsafe{
        std::slice::from_raw_parts(name,name_len)
    })else{return INVALID};
    let Ok(cold)=UntrustedColdV4::parse(unsafe{
        std::slice::from_raw_parts(cold,cold_len)
    })else{return INVALID};
    let id=cold.identity();
    if id.server||id.logical_epoch==[0;16]{return INVALID}
    let xor_obfs=id.cipher==4;
    let suite=if xor_obfs { None } else {
        match wbd_codec::record_crypto::RecordSuite::try_from(id.cipher){
            Ok(s)=>Some(s),Err(_)=>return INVALID
        }
    };
    let (send,recv)=cold.internal_direction_keys();
    let feedback=match wbd_recovery::RxFeedbackState::new(
        wbd_recovery::RxFeedbackConfig{
            max_retained_pages:8,max_pages_per_report:8,
            retention_ns:100_000_000,srtt_ns:8_000_000,
        }){Ok(f)=>f,Err(_)=>return INVALID};
    let feedback_tx=match (if xor_obfs {
        wbd_codec::record_crypto::LaneTxCrypto::new_xor_obfs(
            send,usize::from(id.server_limit))
    } else {
        wbd_codec::record_crypto::LaneTxCrypto::new_for_suite(
            send,usize::from(id.server_limit),suite.unwrap())
    }){Ok(tx)=>tx,Err(_)=>return INVALID};
    let mut r=match release_clients().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
    if !native_session_room(r.clients.len())||r.next==u32::MAX{return FULL}
    let generation=r.next;r.next+=1;
    let Some(handle)=(u64::from(generation)<<32).checked_add(0x434Cu64)
        else{return FULL};
    let exact=crate::v4_fec2_live_rx::VerifiedReceiveEpoch{
        generation,epoch:id.logical_epoch,negotiated_features:7,
        direction_s2c:true,
    };
    let wire_max=usize::from(id.client_limit);
    let opener=match (if xor_obfs {
        wbd_codec::record_replay::ReplayProtectedLaneRx::new_xor_obfs(
            recv,wire_max,wbd_codec::record_replay::ReplayWindowConfig{
                pn_per_second:20000,cache_horizon_ms:200,fec_horizon_ms:150,
                rtt_ms:100,metadata_budget_bytes:256*1024,
            })
    } else {
        wbd_codec::record_replay::ReplayProtectedLaneRx::new_for_suite(
            recv,wire_max,suite.unwrap(),wbd_codec::record_replay::ReplayWindowConfig{
                pn_per_second:20000,cache_horizon_ms:200,fec_horizon_ms:150,
                rtt_ms:100,metadata_budget_bytes:256*1024,
            })
    }){Ok(rx)=>rx,Err(_)=>return INVALID};
    let rx=match crate::v4_fec2_live_rx::Fec2LiveRx::from_original_owner(
        exact,opener,wire_max){Ok(rx)=>rx,Err(_)=>return INVALID};
    let Ok(dup)=unsafe{BorrowedFd::borrow_raw(fd)}.try_clone_to_owned()
        else{return INVALID};
    let Ok(tun)=ScopedTunSink::from_owned_fd(dup,generation,name)
        else{return INVALID};
    r.clients.insert(handle,ReleaseClientRx{
        epoch:id.logical_epoch,generation,rx,tun,
        feedback,feedback_tx,feedback_pending:None,delivered:0,
    });
    unsafe{out.write(handle)};
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_release_client_fec2_receive(
    handle:u64,epoch:*const u8,epoch_len:usize,
    record:*const u8,record_len:usize,
    delivered:*mut u32,recovered:*mut u32
)->i32{
    if handle==0||epoch.is_null()||epoch_len!=16||
        record.is_null()||record_len<31||record_len>2048||
        delivered.is_null()||recovered.is_null(){return INVALID}
    let epoch=unsafe{std::slice::from_raw_parts(epoch,16)};
    let record=unsafe{std::slice::from_raw_parts(record,record_len)};
    let Ok(mut r)=release_clients().lock()else{return BAD_STAGE};
    let Some(client)=r.clients.get_mut(&handle)else{return UNKNOWN};
    if epoch!=client.epoch||client.tun.is_stopping(){return BAD_STAGE}
    let exact=crate::v4_fec2_live_rx::VerifiedReceiveEpoch{
        generation:client.generation,epoch:client.epoch,
        negotiated_features:7,direction_s2c:true,
    };
    // Keep the original M3 replay bitmap local to this authenticated
    // generation. AEAD/replay rejects raw, duplicate and tampered frames.
    let mut input=record.to_vec();
    let now=loop_now();
    let Ok((authenticated_pn,packets))=client.rx.consume_with_pn(
        exact,&mut input,now)else{return INVALID};
    // Data with authentic AEAD/PN is an M2 received packet even if its
    // FEC repair row yields no new client IPv4. No ACK-of-ACK is possible.
    use wbd_types::RecordPn;
    client.feedback.on_authenticated_data(RecordPn(authenticated_pn),now);
    let mut n=0u32;let mut recovered_n=0u32;
    for packet in packets{
        if client.tun.write_authenticated_ipv4(client.generation,&packet.frame)
            .ok()!=Some(packet.frame.len()){return INVALID}
        n=n.saturating_add(1);
        if packet.recovered{recovered_n=recovered_n.saturating_add(1)}
    }
    client.delivered=client.delivered.saturating_add(u64::from(n));
    unsafe{delivered.write(n);recovered.write(recovered_n)}
    OK
}
// Prepare at most one original-M2 C2S AEAD control record when the
// bounded feedback scheduler says due. The result is ONLY ciphertext:
// Go's real kernel sender must report copied/unsent/uncertain separately.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_release_client_fec2_feedback_due(
    handle:u64,epoch:*const u8,epoch_len:usize,
    out:*mut u8,capacity:usize,used:*mut usize,record_pn:*mut u64
)->i32{
    if handle==0||epoch.is_null()||epoch_len!=16||out.is_null()||
       capacity<512||capacity>2048||used.is_null()||record_pn.is_null(){
        return INVALID
    }
    let scope=unsafe{std::slice::from_raw_parts(epoch,16)};
    let Ok(mut r)=release_clients().lock()else{return BAD_STAGE};
    let Some(client)=r.clients.get_mut(&handle)else{return UNKNOWN};
    if scope!=client.epoch||client.tun.is_stopping()||
        client.feedback_pending.is_some(){return BAD_STAGE}
    let now=loop_now();
    let Some(draft)=client.feedback.on_due(now)else{
        unsafe{used.write(0);record_pn.write(0)};
        return OK
    };
    let msg=wbd_codec::Receipt{
        largest_data_pn:draft.largest_data_pn().0,
        ack_delay_us:0,
        report_seq:draft.report_seq(),
        pages:draft.pages().iter().map(|p|wbd_codec::ReceiptPage{
            base_pn:p.base_pn.0,bitmap:p.bitmap,
        }).collect(),
    };
    let bytes=match wbd_codec::encode_control(
        &[wbd_codec::ControlTlv::Receipt(msg)],512
    ){
        Ok(b)=>b,Err(_)=>{
            let _=client.feedback.on_send_result(&draft,
                wbd_recovery::FeedbackSendResult::NotSent,now);
            return INVALID
        }
    };
    if bytes.len()+31>capacity{
        let _=client.feedback.on_send_result(&draft,
            wbd_recovery::FeedbackSendResult::NotSent,now);
        return FULL
    }
    let mut wire=vec![0u8;capacity];
    wire[14..14+bytes.len()].copy_from_slice(&bytes);
    let (pn,n)=match client.feedback_tx.seal_in_place(
        wbd_codec::record_frame::AUTHENTICATED_HEALTH_KIND,
        &mut wire,bytes.len(),0
    ){
        Ok(a)=>a,Err(_)=>{
            let _=client.feedback.on_send_result(&draft,
                wbd_recovery::FeedbackSendResult::NotSent,now);
            return INVALID
        }
    };
    unsafe{
        std::ptr::copy_nonoverlapping(wire.as_ptr(),out,n);
        used.write(n);record_pn.write(pn);
    }
    client.feedback_pending=Some((draft,pn));
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_release_client_fec2_feedback_result(
    handle:u64,epoch:*const u8,epoch_len:usize,pn:u64,outcome:u32
)->i32{
    if handle==0||epoch.is_null()||epoch_len!=16||outcome>2{return INVALID}
    let scope=unsafe{std::slice::from_raw_parts(epoch,16)};
    let Ok(mut r)=release_clients().lock()else{return BAD_STAGE};
    let Some(client)=r.clients.get_mut(&handle)else{return UNKNOWN};
    if client.epoch!=scope||client.tun.is_stopping(){return BAD_STAGE}
    let Some((draft,expected))=client.feedback_pending.as_ref()
        else{return BAD_STAGE};
    if *expected!=pn{return BAD_STAGE}
    let res=match outcome{
        1=>wbd_recovery::FeedbackSendResult::Accepted,
        2=>wbd_recovery::FeedbackSendResult::Uncertain,
        _=>wbd_recovery::FeedbackSendResult::NotSent
    };
    if client.feedback.on_send_result(draft,res,loop_now()).is_err(){
        return BAD_STAGE
    }
    client.feedback_pending=None;
    OK
}

#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_release_client_fec2_stop(
    handle:u64,epoch:*const u8,epoch_len:usize
)->i32{
    if handle==0||epoch.is_null()||epoch_len!=16{return INVALID}
    let bytes=unsafe{std::slice::from_raw_parts(epoch,16)};
    let Ok(mut r)=release_clients().lock()else{return BAD_STAGE};
    let Some(client)=r.clients.get_mut(&handle)else{return UNKNOWN};
    if bytes!=client.epoch{return BAD_STAGE}
    client.tun.begin_stop();
    if client.tun.stop_until(Instant::now())!=StopResult::Drained{
        return STOP_INCOMPLETE
    }
    client.rx.stop();
    r.clients.remove(&handle);
    OK
}

// The independent authenticated client test owns a separate real Linux
// IFF_TUN+NO_PI descriptor, moved to original M4 ScopedTunSink semantics.
// Opt-in BOTH developer and release-code features, never public product.
#[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",
    any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_live_peer_attach_tun(
    h:u64,fd:i32,name:*const u8,name_len:usize
)->i32{
    if fd<3||name.is_null()||name_len==0||name_len>15{return INVALID}
    let Ok(label)=std::str::from_utf8(unsafe{
        std::slice::from_raw_parts(name,name_len)
    })else{return INVALID};
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.protected_features!=7||
        e.fec2_live_peer_rx.is_none()||e.fec2_live_peer_tun.is_some(){
        return BAD_STAGE
    }
    let Ok(dup)=unsafe{BorrowedFd::borrow_raw(fd)}.try_clone_to_owned()
        else{return INVALID};
    let Ok(tun)=ScopedTunSink::from_owned_fd(dup,e.generation,label)
        else{return INVALID};
    e.fec2_live_peer_tun=Some(Arc::new(tun));
    OK
}
// Developer ONLY: independent verified-original-Go TLS CLIENT FEC receiver
// consumes ciphertext captured from actual M4 Linux raw socket. It is NOT
// a product client, TUN applied ACK, nor a second server replay bitmap.
#[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",
    any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_live_peer_consume(
    handle:u64,wire:*const u8,wire_len:usize,
    count:*mut u32,block:*mut u64,index:*mut u8,
    recovered:*mut u32,original:*mut u8,capacity:usize,
    used:*mut usize
)->i32{
    if wire.is_null()||wire_len<31||wire_len>2048||count.is_null()||
        block.is_null()||index.is_null()||recovered.is_null()||
        original.is_null()||used.is_null()||capacity<2048{return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.protected_features!=7{return BAD_STAGE}
    let exact=crate::v4_fec2_live_rx::VerifiedReceiveEpoch{
        generation:e.generation,
        epoch:match e.owner.normal_firstsend_identity(){
            Some((_,epoch))=>epoch,None=>return BAD_STAGE,
        },negotiated_features:7,direction_s2c:true,
    };
    // Require the real OS device BEFORE spending an authenticated PN.
    let Some(tun)=e.fec2_live_peer_tun.as_ref().cloned()else{return BAD_STAGE};
    let generation=e.generation;
    let Some(client)=e.fec2_live_peer_rx.as_mut()else{return BAD_STAGE};
    let mut ciphertext=unsafe{std::slice::from_raw_parts(wire,wire_len)}.to_vec();
    let Ok(candidates)=client.consume(exact,&mut ciphertext,loop_now())
    else{return INVALID};
    if candidates.len()>1{return FULL}
    unsafe{count.write(candidates.len() as u32);used.write(0)}
    if let Some(first)=candidates.into_iter().next(){
        if first.frame.len()>capacity{return FULL}
        // The same scoped Rust kernel sink validates complete IPv4,
        // real synchronous bytes copied, no count on failure.
        if tun.write_authenticated_ipv4(generation,&first.frame)
            .ok()!=Some(first.frame.len()){return INVALID}
        unsafe{
            block.write(first.block_id);
            index.write(first.index);
            recovered.write(u32::from(first.recovered));
            std::ptr::copy_nonoverlapping(
                first.frame.as_ptr(),original,first.frame.len());
            used.write(first.frame.len());
        }
    }
    OK
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_real_raw_tx(
    handle:u64,ifindex:u32,source_pn:*mut u64,repair_pn:*mut u64,
    source_seq:*mut u32,repair_seq:*mut u32,
    source_len:*mut u32,repair_len:*mut u32
)->i32{
    if source_pn.is_null()||repair_pn.is_null()||
       source_seq.is_null()||repair_seq.is_null()||
       source_len.is_null()||repair_len.is_null(){return INVALID}
    let Ok(sent)=fec2_probe_real_kernel_raw_once(handle,ifindex)
    else{return BAD_STAGE};
    let Ok(slen)=u32::try_from(sent[0].2)else{return INVALID};
    let Ok(rlen)=u32::try_from(sent[1].2)else{return INVALID};
    unsafe{
        source_pn.write(sent[0].0);repair_pn.write(sent[1].0);
        source_seq.write(sent[0].1);repair_seq.write(sent[1].1);
        source_len.write(slen);repair_len.write(rlen);
    }
    OK
}

// Authenticate ciphertext captured by the INDEPENDENT original Go raw
// kernel peer with the original Rust M3 AEAD+PN replay receiver and decode
// exactly the missing original source1 using M3 RS16 (not a fixture result).
// No FEC2 data is admitted before live owner grant or after Stop.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_peer_received_actual_cipher(
    handle:u64,wire:&[u8],out:&mut [u8]
)->Result<(u64,u8,usize),i32>{
    if wire.is_empty()||wire.len()>2048||out.len()>2048{return Err(INVALID)}
    let cell=session(handle)?;
    let mut e=cell.lock().map_err(|_|BAD_STAGE)?;
    if e.phase!=PH_ACTIVE||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound(){return Err(BAD_STAGE)}
    let budget=usize::from(e.wire_limit).checked_sub(
        wbd_codec::record_frame::FIXED_WIRE_OVERHEAD).ok_or(INVALID)?;
    let receiver=e.fec2_actual_peer_rx.as_mut().ok_or(BAD_STAGE)?;
    let (pn,kind,frame)=receiver.consume(wire.to_vec(),budget)
        .map_err(|_|INVALID)?;
    if frame.len()>out.len(){return Err(INVALID)}
    if kind==3 {
        // Only the actual AEAD-unique M3 RS16 result, never Go-supplied
        // plaintext. The ORIGINAL M4 TUN sink owns fd/loan/Stop/generation.
        // A write is kernel copy, not a claim of application delivery.
        let tun=e.tun_sink.as_ref().ok_or(BAD_STAGE)?;
        if tun.write_authenticated_ipv4(e.generation,&frame)
            .ok()!=Some(frame.len()){return Err(INVALID)}
    }
    out[..frame.len()].copy_from_slice(&frame);
    Ok((pn,kind,frame.len()))
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_actual_peer_consume(
    handle:u64,wire:*const u8,wire_len:usize,
    output:*mut u8,output_len:usize,
    pn:*mut u64,kind:*mut u8,recovered_len:*mut u32
)->i32{
    if wire.is_null()||output.is_null()||pn.is_null()||kind.is_null()
        ||recovered_len.is_null()||wire_len==0||wire_len>2048
        ||output_len==0||output_len>2048{return INVALID}
    let input=unsafe{std::slice::from_raw_parts(wire,wire_len)};
    let target=unsafe{std::slice::from_raw_parts_mut(output,output_len)};
    let Ok((received_pn,received_kind,actual_len))=
        fec2_peer_received_actual_cipher(handle,input,target)
    else{return INVALID};
    unsafe{pn.write(received_pn);kind.write(received_kind);
        recovered_len.write(actual_len as u32)}
    OK
}


//// M0 test-scope actual reverse raw kernel C2S kind1, opened by the
//// ORIGINAL scoped owner M3 AEAD+unique PN. No independent decryptor or
//// cold metadata may authorize a receipt. 52B test wire grammar only;
//// product kind1 receipt encoder/peer application remains NOT_RUN.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_reverse_raw_one(handle:u64)->Result<(u32,u32),i32>{
    use wbd_types::RecordPn;
    use wbd_recovery::{ReceiptOpenFacts,ReceiptPage,admit_opened_receipt};
    let cell=session(handle)?;
    let mut e=cell.lock().map_err(|_|BAD_STAGE)?;
    if e.phase!=PH_ACTIVE||e.workers.is_some()
        ||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound(){return Err(BAD_STAGE)}
    let raw=Arc::clone(e.raw_rx.as_ref().ok_or(BAD_STAGE)?);
    if raw.generation()!=e.generation||raw.is_stopping(){return Err(BAD_STAGE)}
    let f=e.flow;
    let tuple=Ipv4Tuple{
        src_ip:&f.client_ip,dst_ip:&f.server_ip,
        src_port:f.client_port,dst_port:f.server_port
    };
    let mut slab=e.arena.allocate().map_err(|_|FULL)?;
    let (len,seq)=raw.recv_one_into(
        e.generation,slab.writable(),tuple,PacketPersona::Legacy
    ).map_err(|_|INVALID)?;
    if len<FIXED_WIRE_OVERHEAD||seq!=e.rx_boundary{return Err(INVALID)}
    // Borrow the ORIGINAL M3 C2S replay and health opener in the one
    // scoped ProtectedScopedOwner. Failed AEAD never reaches M2.
    let opened=e.owner.open_reverse_health_probe(
        &mut slab.writable()[..len]
    ).map_err(|_|INVALID)?;
    if opened.payload.len()!=52{return Err(INVALID)}
    let p=opened.payload;
    let report_seq=u32::from_be_bytes(p[..4].try_into().map_err(|_|INVALID)?);
    let largest=RecordPn(u64::from_be_bytes(
        p[4..12].try_into().map_err(|_|INVALID)?));
    let base=RecordPn(u64::from_be_bytes(
        p[12..20].try_into().map_err(|_|INVALID)?));
    let mut bitmap=[0u8;32];
    bitmap.copy_from_slice(&p[20..52]);
    let (_,verified_epoch)=e.owner.receipt_probe_identity().ok_or(BAD_STAGE)?;
    let peer=e.fec2_receipt_sender.as_mut().ok_or(BAD_STAGE)?;
    let verified=ReceiptOpenFacts{
        verified_reverse_lane:peer.route.outbound_lane(),
        verified_reverse_direction:wbd_recovery::WireDirection::ClientToServer,
        verified_tunnel_epoch:verified_epoch,
        control_record_pn:RecordPn(opened.pn),
    };
    // Deterministic opt-in probe clock: before first PTO at 12ms, after
    // ACTUAL M4 repair / M2 grant at 31ms at 32ms. Never call the global
    // process quota owner with a synthetic backwards time; production must
    // use one real monotonic owner clock rather than this one-shot probe.
    let target=peer.start_ns.saturating_add(
        if peer.repair_submitted{32_000_000}else{12_000_000}
    );
    let mut process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let now=process.at_least(target);
    let pages=vec![ReceiptPage{base_pn:base,bitmap}];
    // Build M2's checked scope only AFTER the ORIGINAL Rust C2S
    // AEAD/replay opener succeeded. The exact same facts must first pass
    // the original process-wide M2 admission, never a raw Go bitmap.
    let scoped=wbd_recovery::ScopedAuthenticatedReceipt::checked_after_open(
        peer.route,verified,largest,report_seq,pages.clone()
    ).map_err(|_|INVALID)?;
    let released=admit_opened_receipt(
        &mut process.broker,peer.direction,&mut peer.shadow,peer.route,
        verified,largest,report_seq,pages,now
    ).map_err(|_|INVALID)?;
    if peer.mature.on_authenticated_receipt(&scoped,now).is_err(){
        // Telemetry errors must not refund or undo a valid receipt.
        // Disable AUTO and report censored, not a guessed zero loss.
        peer.mature_invalid=true;
    }
    let count=released.len() as u32;
    let left=peer.shadow.outstanding() as u32;
    // Original frozen loan releases here; kernel copied bytes are NOT an
    // authenticated ACK, only the admitted reverse control retires it.
    drop(released);
    e.arena.drain_returns();
    Ok((count,left))
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_reverse_raw_receipt(
    handle:u64,released:*mut u32,outstanding:*mut u32
)->i32{
    if released.is_null()||outstanding.is_null(){return INVALID}
    match fec2_probe_reverse_raw_one(handle){
        Ok((done,left))=>{
            unsafe{released.write(done);outstanding.write(left)};
            OK
        },
        Err(err)=>err,
    }
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_sender_shadow_status(
    handle:u64,outstanding:*mut u32
)->i32{
    if outstanding.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||!e.owner.is_fec2_probe_bound(){
        return BAD_STAGE
    }
    let Some(sender)=e.fec2_receipt_sender.as_ref()else{return BAD_STAGE};
    unsafe{outstanding.write(sender.shadow.outstanding() as u32)}
    OK
}

// Test-only REAL M4 raw repair. An M2 PTO candidate borrows the identical
// original FrozenRecord, debits the ONE global process broker through a
// scoped grant, then the original M4 send_one submits exactly the SAME
// authenticated PN/Seq/ciphertext. Its synchronous copied prefix is
// translated using M2's typed driver settlement (never peer delivery).
// Ambiguous send failure is always Unproven and stays charged.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_real_frozen_repair_one(
    handle:u64
)->Result<(u64,u32,u32,u64),i32>{
    use wbd_recovery::{
        reserve_frozen_submission,complete_driver_prefix,
        DriverPrefixObservation,BatchSuffixEvidence,RepairSendResult,
    };
    let cell=session(handle)?;
    let mut e=cell.lock().map_err(|_|BAD_STAGE)?;
    eprintln!("M0_FIXED_DIAG single scope phase={} workers={} features={} bound={} raw_tx={} sender={} generation={}",
        e.phase,e.workers.is_some(),e.protected_fec2_features,
        e.owner.is_fec2_probe_bound(),e.raw_tx.is_some(),
        e.fec2_receipt_sender.is_some(),e.generation);
    if e.phase!=PH_ACTIVE||e.workers.is_some()
        ||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound(){return Err(BAD_STAGE)}
    let raw=Arc::clone(e.raw_tx.as_ref().ok_or(BAD_STAGE)?);
    eprintln!("M0_FIXED_DIAG single raw generation={} expected={} stopping={}",
        raw.generation(),e.generation,raw.is_stopping());
    if raw.generation()!=e.generation || raw.is_stopping(){return Err(BAD_STAGE)}
    let generation=e.generation;
    let flow=e.flow;
    let tuple=Ipv4Tuple{
        src_ip:&flow.server_ip,dst_ip:&flow.client_ip,
        src_port:flow.server_port,dst_port:flow.client_port,
    };
    let presentation=Presentation{
        ack32:1,advertised_window:65_535,ip_id:43,
        persona:PacketPersona::Legacy,
    };
    let sender=e.fec2_receipt_sender.as_mut().ok_or(BAD_STAGE)?;
    // A positive peer receipt for SOURCE PN0 already retired that shadow.
    // The negative PN1 evidence can only form a candidate after its PTO.
    let mut process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let now=process.at_least(sender.start_ns.saturating_add(31_000_000));
    let mut poll=sender.shadow.on_timer(now);
    eprintln!("M0_FIXED_DIAG single after PTO target={} now={} releases={} candidates={} outstanding={}",
        sender.start_ns.saturating_add(31_000_000),now.0,
        poll.releases.len(),poll.candidates.len(),sender.shadow.outstanding());
    if !poll.releases.is_empty()||poll.candidates.len()!=1 {
        return Err(INVALID)
    }
    let candidate=poll.candidates.pop().ok_or(INVALID)?;
    if candidate.pn().0!=1||!sender.shadow.preflight(&candidate,now){
        return Err(INVALID)
    }
    let original=candidate.frozen().metadata();
    let outer_bytes=candidate.frozen().bytes().len()
        .checked_add(40).ok_or(INVALID)? as u64;
    // Whole global grant is process-scoped, not a per-lane sparse mint.
    let before=process.broker.snapshot().charged_repairs;
    eprintln!("M0_FIXED_DIAG single broker before={} pending={} outer={}",
        before,process.broker.snapshot().pending,outer_bytes);
    let lease=process.broker.grant(
        sender.direction,outer_bytes,20_000_000,now
    ).map_err(|err|{eprintln!("M0_FIXED_DIAG single grant refused {:?}",err);INVALID})?;
    let submission=reserve_frozen_submission(
        &mut process.broker,lease,sender.route,&sender.shadow,
        &candidate,outer_bytes,now
    ).map_err(|err|{eprintln!("M0_FIXED_DIAG single reservation refused {:?}",err);INVALID})?;
    eprintln!("M0_FIXED_DIAG single reservation granted id={:?}",submission.reservation_id);
    if submission.driver.metadata!=original
        ||submission.driver.wire.as_ptr()!=candidate.frozen().bytes().as_ptr()
        ||!sender.shadow.preflight(&candidate,now){return Err(INVALID)}
    let ordered=[(submission.reservation_id,sender.route)];
    drop(process);
    // No process-wide quota lock over a blocking M4 kernel write.
    let driver_result=raw.send_one(
        generation,candidate.frozen(),tuple,presentation
    );
    eprintln!("M0_FIXED_DIAG single driver_ok={}",driver_result.is_ok());
    let mut process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let now=process.at_least(now.0);
    // No fabricated "proven-not-attempted" from a syscall failure.
    let observation=if driver_result.is_ok(){
        DriverPrefixObservation::checked(
            1,1,None,BatchSuffixEvidence::Unproven
        )
    }else{
        DriverPrefixObservation::checked(
            1,0,Some(0),BatchSuffixEvidence::Unproven
        )
    }.map_err(|_|INVALID)?;
    let settlement=complete_driver_prefix(
        &mut process.broker,&ordered,observation,now
    ).map_err(|_|INVALID)?;
    if settlement.len()!=1{return Err(INVALID)}
    let status=settlement.shadow_result(0).ok_or(INVALID)?;
    sender.shadow.on_send_result(&candidate,status,now)
        .map_err(|_|INVALID)?;
    if sender.mature.on_possible_recovery(
        sender.route.outbound_lane(),candidate.pn(),status,now
    ).is_err(){sender.mature_invalid=true;}
    eprintln!("M0_FIXED_DIAG single settle status_accepted={} accepted={} uncertain={} held={} not_sent={} pending={} charged={} target={} shadow={} copied={:?} outer={}",
        status==RepairSendResult::Accepted,settlement.counts.accepted,
        settlement.counts.uncertain,settlement.counts.held_unproven,
        settlement.counts.definitely_not_sent,process.broker.snapshot().pending,
        process.broker.snapshot().charged_repairs,before+outer_bytes,
        sender.shadow.outstanding(),driver_result.as_ref().ok(),outer_bytes);
    if driver_result.is_err(){return Err(INVALID)}
    if status!=RepairSendResult::Accepted || settlement.counts.accepted!=1
        ||settlement.counts.uncertain!=0 || settlement.counts.held_unproven!=0
        ||settlement.counts.definitely_not_sent!=0
        ||process.broker.snapshot().pending!=0
        ||process.broker.snapshot().charged_repairs!=before+outer_bytes
        // ReceiptState::on_send_result ends the SINGLE repair chance:
        // the frozen payload is retired on Accepted, not retained until
        // a later peer M2 ACK. Maturity retains source/censored evidence.
        ||sender.shadow.outstanding()!=0 {return Err(INVALID)}
    sender.repair_submitted=true;
    let copied=driver_result.map_err(|_|INVALID)?;
    if copied as u64!=outer_bytes{return Err(INVALID)}
    Ok((candidate.pn().0,original.seq.0 as u32,
        u32::try_from(candidate.frozen().bytes().len()).map_err(|_|INVALID)?,
        outer_bytes))
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_real_frozen_repair(
    handle:u64,pn:*mut u64,seq:*mut u32,wire:*mut u32,
    charged:*mut u64
)->i32{
    if pn.is_null()||seq.is_null()||wire.is_null()||charged.is_null(){
        return INVALID
    }
    let (p,s,w,c)=match fec2_probe_real_frozen_repair_one(handle){
        Ok(v)=>v,Err(rc)=>return rc
    };
    unsafe{pn.write(p);seq.write(s);wire.write(w);charged.write(c)}
    OK
}

// Test-only original-Go-verified live session process capacity probe.
// No forged cold, global grant cannot be minted per connection.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_process_quota_snapshot(handle:u64)->Result<(u32,u64,u64),i32>{
    let cell=session(handle)?;
    let e=cell.lock().map_err(|_|BAD_STAGE)?;
    if e.phase!=PH_ACTIVE||!e.owner.is_fec2_probe_bound()
        ||e.fec2_probe_budget_direction.is_none(){return Err(BAD_STAGE)}
    let process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let snapshot=process.broker.snapshot();
    Ok((snapshot.registered_directions as u32,
        snapshot.held_unused_grants,snapshot.hard_cap))
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_process_quota_snapshot(
    handle:u64,count:*mut u32,held:*mut u64,cap:*mut u64
)->i32{
    if count.is_null()||held.is_null()||cap.is_null(){return INVALID}
    match fec2_probe_process_quota_snapshot(handle){
        Ok((c,h,b))=>{unsafe{count.write(c);held.write(h);cap.write(b)};OK},
        Err(v)=>v,
    }
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_fec2_probe_process_quota_hold(
    handle:u64,bytes:u64
)->i32{
    if bytes==0{return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||!e.owner.is_fec2_probe_bound(){return BAD_STAGE}
    let Some(direction)=e.fec2_probe_budget_direction else{return BAD_STAGE};
    let Ok(mut process)=fec2_probe_process_quota().lock()else{return BAD_STAGE};
    let prior=process.now_ns;
    let now=process.at_least(prior);
    if process.broker.grant(direction,bytes,50_000_000,now).is_err(){
        return INVALID
    }
    OK
}

// Shared M0 adapter: the original M4 KernelSendReport is the ONLY
// source of definite copied prefix. Linux sendmmsg positive-short loses
// errno, while EINTR/short-completion can be ambiguous. M0 conservatively
// holds all not-positively-proven suffix reservation debt; only an
// independently verified never-syscalled suffix may be NotSent.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn m0_fec2_observe_native_m4_repair_prefix(
    report:&wbd_platform::linux_batch::KernelSendReport,total:usize,
)->Result<wbd_recovery::DriverPrefixObservation,wbd_recovery::GlobalRepairError>{
    use wbd_recovery::{DriverPrefixObservation,BatchSuffixEvidence,GlobalRepairError};
    // Fail closed before touching the broker if M4 provides an invalid
    // prefix/uncertain marker, never truncate an out-of-range driver count.
    if total>32||report.outcome.accepted_prefix>total{
        return Err(GlobalRepairError::InvalidBatch)
    }
    let count=report.outcome.accepted_prefix;
    let uncertain=report.outcome.uncertain_index;
    DriverPrefixObservation::checked(
        total,count,uncertain,BatchSuffixEvidence::Unproven
    )
}

// M0 opt-in integration of TWO original M1 FrozenRecord repair candidates
// with the original M4 raw syscall and the original M2 scoped batch contract.
// The first slot is REALLY submitted to Linux; the second is deliberately
// stopped BEFORE the syscall. Only this explicit no-attempt decision makes
// the second suffix ProvenNotAttempted; EAGAIN/short/unknown can NEVER do so.
// It is not a kernel sendmmsg prefix/uncertain classifier, and does not claim
// production M4 batch completion semantics.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_probe_real_frozen_repair_prefix_two(
    handle:u64,actual_kernel_batch:bool,
)->Result<(u64,u32,u32,u64,u64),i32>{
    use wbd_recovery::{
        reserve_frozen_submission,complete_driver_prefix,
        DriverPrefixObservation,BatchSuffixEvidence,RepairSendResult,
    };
    let cell=session(handle)?;
    let mut e=cell.lock().map_err(|_|BAD_STAGE)?;
    eprintln!("M0_FIXED_DIAG double kernel={} scope phase={} workers={} features={} bound={} raw_tx={} sender={} generation={}",
        actual_kernel_batch,e.phase,e.workers.is_some(),e.protected_fec2_features,
        e.owner.is_fec2_probe_bound(),e.raw_tx.is_some(),
        e.fec2_receipt_sender.is_some(),e.generation);
    if e.phase!=PH_ACTIVE||e.workers.is_some()
        ||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound(){return Err(BAD_STAGE)}
    let raw=Arc::clone(e.raw_tx.as_ref().ok_or(BAD_STAGE)?);
    eprintln!("M0_FIXED_DIAG double raw kernel={} generation={} expected={} stopping={}",
        actual_kernel_batch,raw.generation(),e.generation,raw.is_stopping());
    if raw.generation()!=e.generation||raw.is_stopping(){return Err(BAD_STAGE)}
    let generation=e.generation;
    let flow=e.flow;
    let tuple=Ipv4Tuple{
        src_ip:&flow.server_ip,dst_ip:&flow.client_ip,
        src_port:flow.server_port,dst_port:flow.client_port,
    };
    let presentation=Presentation{
        ack32:1,advertised_window:65_535,ip_id:43,
        persona:PacketPersona::Legacy,
    };
    let sender=e.fec2_receipt_sender.as_mut().ok_or(BAD_STAGE)?;
    if sender.repair_submitted{return Err(INVALID)}
    let mut process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let now=process.at_least(sender.start_ns.saturating_add(31_000_000));
    let poll=sender.shadow.on_timer(now);
    eprintln!("M0_FIXED_DIAG double kernel={} target={} now={} releases={} candidates={} outstanding={}",
        actual_kernel_batch,sender.start_ns.saturating_add(31_000_000),now.0,
        poll.releases.len(),poll.candidates.len(),sender.shadow.outstanding());
    if !poll.releases.is_empty()||poll.candidates.len()!=2{return Err(INVALID)}
    let mut iter=poll.candidates.into_iter();
    let first=iter.next().ok_or(INVALID)?;
    let second=iter.next().ok_or(INVALID)?;
    if first.pn().0!=0||second.pn().0!=1
        ||!sender.shadow.preflight(&first,now)
        ||!sender.shadow.preflight(&second,now){return Err(INVALID)}
    let first_meta=first.frozen().metadata();
    let second_meta=second.frozen().metadata();
    let first_outer=first.frozen().bytes().len()
        .checked_add(40).ok_or(INVALID)? as u64;
    let second_outer=second.frozen().bytes().len()
        .checked_add(40).ok_or(INVALID)? as u64;
    let total=first_outer.checked_add(second_outer).ok_or(INVALID)?;
    let before=process.broker.snapshot().charged_repairs;
    eprintln!("M0_FIXED_DIAG double kernel={} broker before={} pending={} total={}",
        actual_kernel_batch,before,process.broker.snapshot().pending,total);
    let lease=process.broker.grant(
        sender.direction,total,20_000_000,now
    ).map_err(|err|{eprintln!("M0_FIXED_DIAG double grant refused {:?}",err);INVALID})?;
    let reserved_first=reserve_frozen_submission(
        &mut process.broker,lease,sender.route,&sender.shadow,
        &first,first_outer,now
    ).map_err(|err|{eprintln!("M0_FIXED_DIAG double first reserve refused {:?}",err);INVALID})?;
    let reserved_second=reserve_frozen_submission(
        &mut process.broker,lease,sender.route,&sender.shadow,
        &second,second_outer,now
    ).map_err(|err|{eprintln!("M0_FIXED_DIAG double second reserve refused {:?}",err);INVALID})?;
    eprintln!("M0_FIXED_DIAG double kernel={} reservations=two-ok",actual_kernel_batch);
    if reserved_first.driver.metadata!=first_meta
        ||reserved_second.driver.metadata!=second_meta
        ||reserved_first.driver.wire.as_ptr()!=first.frozen().bytes().as_ptr()
        ||reserved_second.driver.wire.as_ptr()!=second.frozen().bytes().as_ptr()
        ||!sender.shadow.preflight(&first,now)
        ||!sender.shadow.preflight(&second,now){return Err(INVALID)}
    let ordered=[
        (reserved_first.reservation_id,sender.route),
        (reserved_second.reservation_id,sender.route),
    ];
    drop(process);
    // Actual native M4 sendmmsg consumes BOTH ORIGINAL FrozenRecord Arcs
    // in ONE kernel call, with no plaintext clone, re-seal or PN mutation.
    // The alternate control case remains a REAL single M4 sendto and an
    // explicit, verifiably NEVER-entered-kernel second slot.
    // DO NOT hold global M2 mutex across either blocking syscall.
    let actual_report=if actual_kernel_batch{
        let frozen=[first.frozen().clone(),second.frozen().clone()];
        Some(raw.send_kernel_multimsg(
            generation,&frozen,tuple,&[presentation,presentation]
        ))
    }else{None};
    let first_result=if actual_kernel_batch{None}else{
        Some(raw.send_one(generation,first.frozen(),tuple,presentation))
    };
    eprintln!("M0_FIXED_DIAG double kernel={} send_one_ok={} sendmmsg_prefix={}",
        actual_kernel_batch,first_result.as_ref().is_some_and(|r|r.is_ok()),
        actual_report.as_ref().map_or(0,|r|r.outcome.accepted_prefix));
    let mut process=fec2_probe_process_quota().lock().map_err(|_|BAD_STAGE)?;
    let now=process.at_least(now.0);
    // The original kernel report is the ONLY source of Accepted count.
    // Any positive-short/errno-unknown remainder is Unproven and keeps
    // M2 process debt; NEVER relabel it definitely NotSent.
    let observation=if let Some(report)=actual_report.as_ref(){
        m0_fec2_observe_native_m4_repair_prefix(report,2)
    }else if first_result.as_ref().is_some_and(|r|r.is_ok()){
        DriverPrefixObservation::checked(
            2,1,None,BatchSuffixEvidence::ProvenNotAttempted
        )
    }else{
        DriverPrefixObservation::checked(
            2,0,Some(0),BatchSuffixEvidence::Unproven
        )
    }.map_err(|_|INVALID)?;
    let settled=complete_driver_prefix(
        &mut process.broker,&ordered,observation,now
    ).map_err(|_|INVALID)?;
    if settled.len()!=2{return Err(INVALID)}
    for (index,candidate) in [&first,&second].into_iter().enumerate(){
        let status=settled.shadow_result(index).ok_or(INVALID)?;
        sender.shadow.on_send_result(candidate,status,now)
            .map_err(|_|INVALID)?;
        if sender.mature.on_possible_recovery(
            sender.route.outbound_lane(),candidate.pn(),status,now
        ).is_err(){sender.mature_invalid=true;}
    }
    let all_kernel_copied=actual_report.as_ref().is_some_and(
        |r|r.outcome.accepted_prefix==2
            &&r.outcome.uncertain_index.is_none()
            &&r.outcome.error.is_none()
            &&r.signal==wbd_platform::linux_batch::KernelSendSignal::None
    );
    eprintln!("M0_FIXED_DIAG double kernel={} all_copied={} accepted={} not_sent={} uncertain={} held={} pending={} charged={} target={} shadow={} first_ok={} copied={:?}",
        actual_kernel_batch,all_kernel_copied,
        settled.counts.accepted,settled.counts.definitely_not_sent,
        settled.counts.uncertain,settled.counts.held_unproven,
        process.broker.snapshot().pending,process.broker.snapshot().charged_repairs,
        before+if actual_kernel_batch{total}else{first_outer},
        sender.shadow.outstanding(),
        first_result.as_ref().is_some_and(|x|x.is_ok()),
        first_result.as_ref().and_then(|x|x.as_ref().ok()));
    if actual_kernel_batch&&!all_kernel_copied{return Err(INVALID)}
    if !actual_kernel_batch&&first_result.as_ref().is_none_or(|x|x.is_err()){
        return Err(INVALID)
    }
    let charged=if actual_kernel_batch{total}else{first_outer};
    if settled.shadow_result(0)!=Some(RepairSendResult::Accepted)
        ||settled.shadow_result(1)!=Some(if actual_kernel_batch{
            RepairSendResult::Accepted
        }else{RepairSendResult::NotSent})
        ||settled.counts.accepted!=if actual_kernel_batch{2}else{1}
        ||settled.counts.definitely_not_sent!=if actual_kernel_batch{0}else{1}
        ||settled.counts.uncertain!=0
        ||settled.counts.held_unproven!=0
        ||process.broker.snapshot().pending!=0
        ||process.broker.snapshot().charged_repairs!=before+charged
        // BOTH staged attempts are terminal at actual per-slot driver
        // result; NotSent and Accepted retire their original shadow slots.
        // No source loss or peer delivery is inferred from this.
        ||sender.shadow.outstanding()!=0{return Err(INVALID)}
    // Successful sendmmsg means kernel copies, NOT peer receipt.
    // Unsent test slot explicitly never reached kernel; both scenarios
    // retire FrozenRecord only on subsequent original reverse AEAD receipt.
    process.broker.revoke(lease,now).map_err(|_|INVALID)?;
    sender.repair_submitted=true;
    if !actual_kernel_batch &&
        first_result.as_ref().is_none_or(|r|r.as_ref().ok()
            .is_none_or(|n|*n as u64!=first_outer)){
        return Err(INVALID)
    }
    Ok((first.pn().0,first_meta.seq.0 as u32,
        u32::try_from(first.frozen().bytes().len()).map_err(|_|INVALID)?,
        charged,second_outer))
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_real_frozen_prefix_two(
    handle:u64,pn:*mut u64,seq:*mut u32,wire:*mut u32,
    accepted:*mut u64,not_attempted:*mut u64,
)->i32{
    if pn.is_null()||seq.is_null()||wire.is_null()
        ||accepted.is_null()||not_attempted.is_null(){return INVALID}
    match fec2_probe_real_frozen_repair_prefix_two(handle,false){
        Ok((p,s,w,a,n))=>{
            unsafe{pn.write(p);seq.write(s);wire.write(w);
                accepted.write(a);not_attempted.write(n)};
            OK
        },
        Err(v)=>v,
    }
}

// Same original session/FrozenRecord/M2 setup, but two messages in ONE
// original M4 Linux sendmmsg kernel syscall. The second output denotes
// per-slot outer bytes charged, NOT an unsent/refunded slot.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_real_kernel_multimsg_two(
    handle:u64,pn:*mut u64,seq:*mut u32,wire:*mut u32,
    accepted:*mut u64,second_outer:*mut u64,
)->i32{
    if pn.is_null()||seq.is_null()||wire.is_null()
        ||accepted.is_null()||second_outer.is_null(){return INVALID}
    match fec2_probe_real_frozen_repair_prefix_two(handle,true){
        Ok((p,s,w,a,n))=>{
            unsafe{pn.write(p);seq.write(s);wire.write(w);
                accepted.write(a);second_outer.write(n)};
            OK
        },
        Err(v)=>v,
    }
}

// Receiver observability for the ORIGINAL Go policy starvation guard.
// Counts ONLY M3 AEAD/unique-PN first admissions. Incomplete data/repair
// are NOT inferred as mature packet loss (and must not trigger auto).
// Feature-gated integration, not deployed telemetry.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_verified_peer_counts(
    handle:u64,epoch:*const u8,len:usize,
    source:*mut u64,repair:*mut u64,recovered:*mut u64
)->i32{
    if epoch.is_null()||len!=16||source.is_null()||repair.is_null()
        ||recovered.is_null(){return INVALID}
    let mut exact=[0u8;16];
    exact.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,len)});
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_some()
        ||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound_to(exact){return BAD_STAGE}
    let Some(rx)=e.fec2_actual_peer_rx.as_ref()else{return BAD_STAGE};
    unsafe{
        source.write(rx.first_sources);
        repair.write(rx.first_repairs);
        recovered.write(rx.recovered_sources);
    }
    OK
}

// Actual M2 RX feedback draft created ONLY from authenticated M3 data
// observed above. This stage is not a peer-authenticated receipt encoder,
// not a control kind1 send, and not a quota release or kernel ACK.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn fec2_peer_feedback_draft(
    handle:u64,now_ns:u64,send_result:u8
)->Result<(u32,u64,u64,u8),i32>{
    use wbd_recovery::FeedbackSendResult;
    let send=match send_result{
        0=>FeedbackSendResult::NotSent,
        1=>FeedbackSendResult::Accepted,
        2=>FeedbackSendResult::Uncertain,
        _=>return Err(INVALID),
    };
    let cell=session(handle)?;
    let mut e=cell.lock().map_err(|_|BAD_STAGE)?;
    if e.phase!=PH_ACTIVE || e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound(){return Err(BAD_STAGE)}
    let rx=e.fec2_actual_peer_rx.as_mut().ok_or(BAD_STAGE)?;
    let draft=rx.feedback.on_due(MonoNs(now_ns)).ok_or(INVALID)?;
    if draft.pages().len()!=1{return Err(INVALID)}
    let base=draft.pages()[0].base_pn.0;
    let bits=draft.pages()[0].bitmap[0];
    let output=(draft.report_seq(),draft.largest_data_pn().0,base,bits);
    rx.feedback.on_send_result(&draft,send,MonoNs(now_ns))
        .map_err(|_|INVALID)?;
    Ok(output)
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_actual_m2_rx_feedback(
    handle:u64,now_ns:u64,send_result:u8,
    report_seq:*mut u32,largest:*mut u64,base:*mut u64,bits:*mut u8
)->i32{
    if report_seq.is_null()||largest.is_null()||base.is_null()
        ||bits.is_null(){return INVALID}
    let Ok((seq,max,first,mask))=
        fec2_peer_feedback_draft(handle,now_ns,send_result)
    else{return INVALID};
    unsafe{report_seq.write(seq);largest.write(max);base.write(first);
        bits.write(mask)}
    OK
}

// Actual sender-local M2 observation, feature-gated and validated under
// this SAME original TLS/Detach owner. Eight words are
// firstsent, covered, missing, uncovered for 2s and 8s. Ambiguous
// repair observations are returned separately as CENSORED, never loss=0.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn m0_add_mature_window(
    dst:&mut wbd_recovery::MatureWindow,src:wbd_recovery::MatureWindow
){
    dst.first_sent=dst.first_sent.saturating_add(src.first_sent);
    dst.first_sent_wire_bytes=dst.first_sent_wire_bytes.saturating_add(src.first_sent_wire_bytes);
    dst.unambiguous_positive=dst.unambiguous_positive.saturating_add(src.unambiguous_positive);
    dst.positive_wire_bytes=dst.positive_wire_bytes.saturating_add(src.positive_wire_bytes);
    dst.covered_missing=dst.covered_missing.saturating_add(src.covered_missing);
    dst.missing_wire_bytes=dst.missing_wire_bytes.saturating_add(src.missing_wire_bytes);
    dst.repaired_or_ambiguous=dst.repaired_or_ambiguous.saturating_add(src.repaired_or_ambiguous);
    dst.ambiguous_wire_bytes=dst.ambiguous_wire_bytes.saturating_add(src.ambiguous_wire_bytes);
    dst.uncovered=dst.uncovered.saturating_add(src.uncovered);
    dst.uncovered_wire_bytes=dst.uncovered_wire_bytes.saturating_add(src.uncovered_wire_bytes);
    dst.positive_confirmation_lag_ns=dst.positive_confirmation_lag_ns
        .saturating_add(src.positive_confirmation_lag_ns);
    dst.positive_confirmation_samples=dst.positive_confirmation_samples
        .saturating_add(src.positive_confirmation_samples);
}
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_mature_firstsend(
    handle:u64,epoch:*const u8,len:usize,elapsed_ns:u64,
    fast:*mut u64,slow:*mut u64,validity:*mut u8,
)->i32{
    if epoch.is_null()||len!=16||fast.is_null()||slow.is_null()||
       validity.is_null(){return INVALID}
    let mut exact=[0u8;16];
    exact.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,len)});
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE || e.protected_fec2_features!=7 ||
       !e.owner.is_fec2_probe_bound_to(exact){return BAD_STAGE}
    let Some(sender)=e.fec2_receipt_sender.as_mut()else{return BAD_STAGE};
    let Some(when)=sender.start_ns.checked_add(elapsed_ns)else{return INVALID};
    let pol=sender.mature.on_due(MonoNs(when));
    match pol {
        Ok(pol)=>{
            m0_add_mature_window(&mut sender.mature_2s,pol.window_2s);
            m0_add_mature_window(&mut sender.mature_8s,pol.window_8s);
            if pol.capacity_limited{sender.mature_invalid=true;}
        },
        Err(_)=>sender.mature_invalid=true,
    };
    let a=&sender.mature_2s;
    let b=&sender.mature_8s;
    if !a.conserved()||!b.conserved(){sender.mature_invalid=true;}
    // Distinguish no information (UNKNOWN), uncovered (UNKNOWN), and
    // a true original M4 repair (CENSORED). They are not a zero-loss ACK.
    let state=if sender.mature_invalid {3u8}
        else if a.first_sent==0||b.first_sent==0||a.uncovered!=0||b.uncovered!=0 {1u8}
        else if a.repaired_or_ambiguous!=0||b.repaired_or_ambiguous!=0 {2u8}
        else {0u8};
    let data=|m:&wbd_recovery::MatureWindow|{
        [m.first_sent,
         m.unambiguous_positive.saturating_add(m.covered_missing),
         m.covered_missing,m.uncovered,m.repaired_or_ambiguous]
    };
    let one=data(a);
    let two=data(b);
    unsafe{
        for i in 0..5{fast.add(i).write(one[i]);slow.add(i).write(two[i]);}
        validity.write(state);
    }
    OK
}

#[cfg(feature="m0_fec2_owner_probe")]
fn bind_fec2_from_private_go(
    handle:u64,epoch:[u8;16],features:u16,profile:u8,revision:u64
)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.protected_fec2_features!=7
        ||features!=e.protected_fec2_features{return INVALID}
    if e.owner.bind_fec2_probe_from_private_go(
        features,epoch,profile,revision).is_err(){return INVALID}
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    {
        use wbd_recovery::{BudgetDirection,WireDirection,RepairBudgetConfig};
        if e.fec2_probe_budget_direction.is_some(){return INVALID}
        let Some((lane,_))=e.owner.receipt_probe_identity()else{return INVALID};
        let direction=BudgetDirection{
            tunnel:lane.tunnel,direction:WireDirection::ServerToClient
        };
        let Ok(mut process)=fec2_probe_process_quota().lock()else{return BAD_STAGE};
        let prior=process.now_ns;
    let now=process.at_least(prior);
        if process.broker.register(direction,RepairBudgetConfig{
            outer_mtu:1400,max_repair_bytes_per_epoch:65_536,
            max_pending_reservations:4,max_pending_bytes:5600,
            io_timeout_ns:10_000_000
        },now).is_err(){return INVALID}
        e.fec2_probe_budget_start_ns=now.0;
        e.fec2_probe_budget_direction=Some(direction);
    }
    OK
}
// Pending means requested but NOT applied. The authenticated Go/Detach
// owner, not cold metadata or a peer control frame, may stage a profile.
#[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_stage_policy(
    handle:u64,epoch:*const u8,len:usize,profile:u8,revision:u64
)->i32{
    if epoch.is_null()||len!=16||profile>7||revision==0{return INVALID}
    let mut exact=[0u8;16];
    exact.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,len)});
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_some()
        ||e.protected_fec2_features!=7
        ||!e.owner.is_fec2_probe_bound_to(exact){return BAD_STAGE}
    let Some((_,applied))=e.owner.fec2_probe_applied_policy()else{return BAD_STAGE};
    let latest=e.fec2_probe_pending_policy.map_or(applied,|(_,r)|r);
    if revision<=latest{return INVALID}
    if profile==7 {
        // M0: no new FEC block can be admitted while an old immutable
        // shadow remains unsettled. A process-global repair grant is never
        // inferred released; the existing Stop owner retires its budget.
        if e.arena.report().loaned!=0||
           e.fec2_receipt_sender.as_ref().is_some_and(
               |s|s.shadow.outstanding()!=0
           ){return BAD_STAGE}
        if e.owner.apply_fec2_probe_quiescent_off(exact,revision).is_err(){
            return BAD_STAGE
        }
        e.fec2_probe_pending_policy=None;
        return OK
    }
    e.fec2_probe_pending_policy=Some((profile,revision));
    OK
}
#[cfg(feature="m0_fec2_owner_probe")]
fn scoped_fec2_probe_bound(handle:u64,epoch:[u8;16])->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase==PH_ACTIVE&&e.protected_fec2_features==7
       &&e.owner.is_fec2_probe_bound_to(epoch){OK}else{INVALID}
}
#[cfg(feature="m0_fec2_owner_probe")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_bind_fec2_probe_after_verified_tls(
    h:u64,epoch:*const u8,len:usize,features:u16,profile:u8,revision:u64
)->i32{
    if epoch.is_null()||len!=16{return INVALID}
    let mut bytes=[0u8;16];
    bytes.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,len)});
    bind_fec2_from_private_go(h,bytes,features,profile,revision)
}
// A configuration is "applied" only after original Rust accepted it
// under the verified Go TLS/Detach owner. Go FecV2Apply must additionally
// compare profile/revision/client/direction to its own requested intent.
#[cfg(feature="m0_fec2_owner_probe")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_applied_policy(
    handle:u64,profile:*mut u8,revision:*mut u64
)->i32{
    if profile.is_null()||revision.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE{return BAD_STAGE}
    let Some((p,r))=e.owner.fec2_probe_applied_policy()else{return BAD_STAGE};
    unsafe{profile.write(p);revision.write(r)}
    OK
}

#[cfg(feature="m0_fec2_owner_probe")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fec2_probe_scope_status(
    h:u64,epoch:*const u8,len:usize
)->i32{
    if epoch.is_null()||len!=16{return INVALID}
    let mut bytes=[0u8;16];
    bytes.copy_from_slice(unsafe{std::slice::from_raw_parts(epoch,len)});
    scoped_fec2_probe_bound(h,bytes)
}

fn abort(handle:u64)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase==PH_ACTIVE{return OK} // Go defer after commit
    if e.phase!=PH_PREPARED{return BAD_STAGE}
    // Terminal before unlink, including for racing cloned references.
    let _=e.owner.stop();
    e.phase=PH_STOPPED;
    drop(e);
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    if r.entries.get(&handle).is_some_and(|x|Arc::ptr_eq(x,&cell)){
        r.entries.remove(&handle);
    }
    OK
}
fn stop(handle:u64)->i32{
    // Leave registry unlocked while joining. Driver handles and owner slabs
    // cannot be released while either Rust worker still references them.
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    {
        let Ok(cell)=session(handle)else{return UNKNOWN};
        let workers={
            let Ok(mut e)=cell.lock()else{return BAD_STAGE};
            if e.phase==PH_STOPPED{return OK}
            if e.phase!=PH_ACTIVE && e.phase!=PH_STOPPING{return BAD_STAGE}
            if e.joining{return STOP_INCOMPLETE}
            let w=e.workers.take();
            if let Some(ref w)=w{
                w.shutdown.store(true,Ordering::Release);
                e.joining=true;
            }
            #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
            if let Some(shared)=e.shared_tun.as_ref(){
                retire_shared_tun_session(shared);
            }
            #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
            e.fec2_rx_admit.store(false,Ordering::Release);
            e.phase=PH_STOPPING;
            w
        };
        if let Some(w)=workers{
            let rx=w.rx.join();
            let tx=w.tx.join();
            let ingress=match w.ingress{Some(h)=>h.join(),None=>Ok(())};
            let diagnostic=match w.diagnostic{Some(h)=>h.join(),None=>Ok(())};
            if rx.is_err()||tx.is_err()||ingress.is_err()||diagnostic.is_err(){
                // A failed join cannot authorize driver/slab retirement.
                return STOP_INCOMPLETE
            }
            let Ok(mut e)=cell.lock()else{return BAD_STAGE};
            e.joining=false;
        }
    }
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase==PH_STOPPED{return OK}
    if e.phase!=PH_ACTIVE&&e.phase!=PH_STOPPING{return BAD_STAGE}
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if let Some(pending)=e.pending_virtual_normal.take(){
        let PendingVirtualNormal{binding,budget}=pending;
        if let Err(binding)=binding.stop(){
            e.pending_virtual_normal=Some(PendingVirtualNormal{binding,budget});return STOP_INCOMPLETE
        }
    }
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if let Some(slots)=e.virtual_worker_slots.as_ref(){
        let Ok(mut slots)=slots.lock()else{return STOP_INCOMPLETE};
        let Some(rx)=slots.rx.take()else{return STOP_INCOMPLETE};
        let Some(mut tx)=slots.tx.take()else{slots.rx=Some(rx);return STOP_INCOMPLETE};
        let VirtualTxEndpoint{tx:authority,proof,budget,generation,last_verified,scratch,receipts}=tx;
        if let Err((rx,authority))=rx.stop_with(authority){
            tx=VirtualTxEndpoint{tx:authority,proof,budget,generation,last_verified,scratch,receipts};
            slots.rx=Some(rx);slots.tx=Some(tx);return STOP_INCOMPLETE
        }
    }
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    {e.virtual_worker_slots=None;}
    // Stop the REAL M4 raw driver and TUN sink before quiescing original
    // M1 owner. Both were opened on the same verified generation, never
    // inferred from cold248. A live in-flight kernel borrow must stay held.
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    {
        if let Some(ref raw)=e.raw_rx {raw.begin_stop()}
        if let Some(ref raw)=e.raw_tx {raw.begin_stop()}
        if let Some(ref tun)=e.tun_sink {tun.begin_stop()}
        #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",
            any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        if let Some(ref tun)=e.fec2_live_peer_tun {tun.begin_stop()}
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    {
        // Both kernel workers are joined: M1 retained FEC source/parity
        // slabs may now be retired exactly once, never while M4 borrows
        // cipher bytes or original driver's synchronous call is in flight.
        if let Some(stream)=e.fec2_live_tx.as_mut(){stream.stop()}
        e.fec2_live_tx=None;
        e.fec2_staged_pns.clear();
    }
    let Ok(retired)=e.owner.stop()else{return BAD_STAGE};
    let mut drained=retired.ready.batch_handles_released();
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    {
        if let Some(ref raw)=e.raw_rx{
            drained &= raw.stop_until(Instant::now())==StopResult::Drained;
        }
        if let Some(ref raw)=e.raw_tx{
            drained &= raw.stop_until(Instant::now()+Duration::from_millis(20))==StopResult::Drained;
        }
        if let Some(ref tun)=e.tun_sink{
            drained &= tun.stop_until(Instant::now())==StopResult::Drained;
        }
        #[cfg(all(feature="m0_fec2_owner_probe",feature="fec2_product_record",
            any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        if let Some(ref tun)=e.fec2_live_peer_tun{
            drained &= tun.stop_until(Instant::now())==StopResult::Drained;
        }
    }
    if !drained{
        e.phase=PH_STOPPING;return STOP_INCOMPLETE
    }
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if !e.shared_tun.as_ref().is_some_and(|s|s.native_tcp.is_some()){
        if let Some(ledger)=e.raw_tx.as_ref().and_then(|raw|raw.wire_ledger()){ledger.report("normal",e.generation);}
    }
    if e.qos_small||e.qos_ready_turns!=0{
        let line=format!("WBD_CLIENT_QOS_READY_STOP server={} generation={} small={} reordered_turns={}\n",
            e.server_side,e.generation,e.qos_small,e.qos_ready_turns);
        let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let Some(outer)=e.original_outer.take(){
        let Ok(active)=outer.lock()else{return BAD_STAGE};
        let Ok(mut broker)=original_process_repair_quota().lock()
            else{return BAD_STAGE};
        // Only AFTER joined RX/TX and original M4 kernel borrow drain.
        // An uncertain syscall debt remains charged until this whole
        // generation is retired; per-session Stop never refunds it.
        if broker.retire_tunnel(active.direction.tunnel,loop_now()).ok()
            !=Some(1){return BAD_STAGE}
    }
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let Some(first)=e.normal_firstsend_m2.take(){
        let Ok(mut first)=first.lock()else{return BAD_STAGE};
        let now=loop_now();
        first.poll(now);
        if first.state.stop(now).is_err(){return BAD_STAGE}
    }
    #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let Some(direction)=e.fec2_probe_budget_direction{
        let Ok(mut process)=fec2_probe_process_quota().lock()else{return BAD_STAGE};
        let prior=process.now_ns;
        let now=process.at_least(prior);
        // Do not lose the registered identity if M2 retirement failed.
        // A stopped generation must retire exactly its own direction;
        // ambiguous/unknown retirement must fail closed, not invent credit.
        if process.broker.retire_tunnel(direction.tunnel,now).ok()!=Some(1){
            return BAD_STAGE
        }
        e.fec2_probe_budget_direction=None;
        e.fec2_receipt_sender.take();
    }
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let Some(sh)=e.shared_tun.as_mut(){sh.native_tcp.take();sh.tx_cpu.take();}
    #[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    drop(e.reclaim_registration.take());
    e.phase=PH_STOPPED;OK
}
// A native Game group consumes only already COMMITTED original-Go credential
// TLS lane handles. No exported cold248, KDF material, FakeTCP flow or
// untrusted caller byte can create the group. This is a true shared AEAD/PN
// GameAdapter, but no M4 driver or CLI APPLIED until separately installed.
#[cfg(feature="fec2_product_record")]
fn game_group_join_original(handles:&[u64],server:bool)->Result<u64,i32>{
    if !matches!(handles.len(),2|4){return Err(INVALID)}
    let mut ids=handles.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.len()!=handles.len(){return Err(INVALID)}
    // Resolve references with registry lock released before Entry locks, so
    // original Stop never deadlocks against a group constructor.
    let cells={
        let r=registry().lock().map_err(|_|BAD_STAGE)?;
        ids.iter().map(|id|r.entries.get(id).cloned().ok_or(UNKNOWN))
            .collect::<Result<Vec<_>,_>>()?
    };
    let mut locks=cells.iter().map(|cell|cell.lock().map_err(|_|BAD_STAGE))
        .collect::<Result<Vec<_>,_>>()?;
    let mut epoch=None;
    let mut tunnel=None;
    let mut client_lease:Option<Option<[u8;4]>>=None;
    let mut seen:u8=0;
    for e in &locks{
        if e.phase!=PH_ACTIVE||e.server_side!=server||
           e.protected_features!=7||e.game_joined||
           e.game_pending_cold.is_none(){
            return Err(BAD_STAGE)
        }
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        if e.workers.is_some()||e.raw_tx.is_some()||
           e.raw_rx.is_some()||e.tun_sink.is_some(){
            return Err(BAD_STAGE)
        }
        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
        if e.pending_virtual_normal.is_some()||e.virtual_worker_slots.is_some(){return Err(BAD_STAGE)}
        if let Some(prior)=client_lease{
            if prior!=e.client_lease_ipv4{return Err(INVALID)}
        }
        client_lease=Some(e.client_lease_ipv4);
        let id=e.game_pending_cold.as_ref().ok_or(BAD_STAGE)?.identity();
        if id.server!=server||id.logical_epoch==[0;16]||
           id.go_lane_id==0||usize::from(id.go_lane_id)>handles.len(){
            return Err(INVALID)
        }
        let bit=1u8<<(id.go_lane_id-1);
        if seen&bit!=0{return Err(INVALID)}
        seen|=bit;
        if epoch.is_some_and(|old|old!=id.logical_epoch)||
           tunnel.is_some_and(|old|old!=id.tunnel_id){return Err(INVALID)}
        epoch=Some(id.logical_epoch);tunnel=Some(id.tunnel_id);
    }
    if seen!=((1u8<<handles.len())-1){return Err(INVALID)}
    let mut r=registry().lock().map_err(|_|BAD_STAGE)?;
    if r.game_groups.len()>=MAX_SESSIONS/2{return Err(FULL)}
    let generation=r.generation;
    r.generation=generation.checked_add(1).ok_or(FULL)?;
    let group_handle=(u64::from(generation)<<32)|0x474Du64;
    let original_identity=locks[0].game_pending_cold.as_ref()
        .ok_or(BAD_STAGE)?.identity();
    let mut ordered_handles=vec![0u64;handles.len()];
    for (i,e) in locks.iter().enumerate(){
        let lane=usize::from(e.game_pending_cold.as_ref()
            .ok_or(BAD_STAGE)?.identity().go_lane_id);
        if lane==0||lane>handles.len(){return Err(INVALID)}
        ordered_handles[lane-1]=ids[i];
    }
    let mut cold=Vec::with_capacity(handles.len());
    for e in &mut locks{
        // Consume the sole per-lane original-Go cold authority. Failure in
        // any subsequent native constructor is terminal fail-closed; no
        // duplicate AEAD/PN allocator may be activated on these lane handles.
        e.game_joined=true;
        cold.push(e.game_pending_cold.take().ok_or(BAD_STAGE)?);
    }
    let adapter=crate::v4_game_lane::GameAdapter::from_private_original_go_tls(
        cold,server,wbd_types::TunnelKey{slot:14,generation},generation
    ).map_err(|_|INVALID)?;
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    let (flows,tx_seqs,rx_seqs)={
        let mut ordered=locks.iter().map(|e|{
            let lane=e.owner.normal_firstsend_identity()
                .map(|(k,_)|k.slot).unwrap_or(0);
            (lane,e.flow,u64::from(e.game_tx_boundary),e.rx_boundary)
        }).collect::<Vec<_>>();
        ordered.sort_by_key(|v|v.0);
        if ordered.iter().enumerate().any(|(i,x)|x.0!=i as u32+1||x.2==0){
            return Err(INVALID)
        }
        (ordered.iter().map(|v|v.1).collect::<Vec<_>>(),
         ordered.iter().map(|v|v.2).collect::<Vec<_>>(),
         ordered.iter().map(|v|v.3).collect::<Vec<_>>())
    };
    r.game_groups.insert(group_handle,GameGroupNative{
        adapter:Arc::new(Mutex::new(adapter)),handles:ordered_handles,
        original_identity,
        stopped:false,stopping:false,outer_repair_enabled:true,qos_priority:0,qos_small:false,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        health_policy:crate::v4_native_health::HealthPolicy::default_connected(),
        client_lease_ipv4:client_lease.flatten(),
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        shared_tun:None,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        peer_mss:locks.iter().map(|e|e.owner.peer_mss_for_budget()).min().ok_or(INVALID)?,
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        peer_persona:PacketPersona::Legacy,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        server,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        flows,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        tx_seqs,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        rx_seqs,
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        drivers:None,
    });
    Ok(group_handle)
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_join(
    handles:*const u64,count:usize,server:u32,out:*mut u64
)->i32{
    if handles.is_null()||out.is_null()||!matches!(count,2|4)||server>1{
        return INVALID
    }
    let hs=unsafe{std::slice::from_raw_parts(handles,count)};
    match game_group_join_original(hs,server!=0){
        Ok(h)=>{unsafe{out.write(h)};OK},Err(e)=>e
    }
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_state(
    group:u64,lanes:*mut u32,drivers_installed:*mut u32,
)->i32{
    if lanes.is_null()||drivers_installed.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped{return BAD_STAGE}
    unsafe{
        lanes.write(e.handles.len() as u32);
        #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        drivers_installed.write(u32::from(e.drivers.is_some()));
        #[cfg(not(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android"))))]
        drivers_installed.write(0);
    }
    // Explicit zero is critical: this is authenticated shared crypto owner
    // installation ONLY, not a positive M4 kernel/TUN product readiness.
    OK
}
// Called ONLY after all original-Go TLS Game lane handles have committed and
// before real Game M4 drivers start. Both endpoint operators must select the
// same fixed profile; no automatic Game FEC mode or anonymous grant.
/// Post-M4 native Game FEC proof. Counters are per ORIGINAL group:
/// [sources offered,parity offered,parity copied on >=1 lane,
///  systematic candidate,recovered candidate,expired jobs,failures,
///  M1 parity planned,M1 parity copied,retained source bytes].
/// Candidate is NOT yet actual TUN delivered; final delivery uses native
/// V4_PUBLIC_GAME_KERNEL.delivered on the ORIGINAL kernel sink.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_fec_network_game_group_counters(
    group:u64,out:*mut u64,len:usize
)->i32{
    if out.is_null()||len!=16{return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped{return BAD_STAGE}
    let Ok(game)=e.adapter.lock()else{return BAD_STAGE};
    let Some((c,m1))=game.game_fec_counters()else{return INVALID};
    let planned=m1.classes.iter().map(|s|s.r_planned).sum();
    let sent=m1.classes.iter().map(|s|s.r_sent).sum();
    // Shared Game RX owner is separate from TX after W98. Neither decoded
    // candidate nor parity copied counter implies successful TUN delivery.
    let rx=game.game_fec_rx_counters().unwrap_or_default();
    let values=[
        c.source_offered,c.parity_offered,c.parity_kernel_copied,
        rx.source_first_candidate,rx.recovered_candidate,c.expired,
        c.failed+rx.failed,planned,sent,m1.charged_bytes as u64,
        rx.rx_invalid,rx.rx_conflict,rx.rx_capacity,rx.rx_codec,
        rx.rx_state,rx.rx_frame,
    ];
    unsafe{std::ptr::copy_nonoverlapping(values.as_ptr(),out,values.len())}
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_fec_network_game_group_fixed_configure(
    group:u64,profile:u32
)->i32{
    if profile>6{return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping{return BAD_STAGE}
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if e.drivers.is_some(){return BAD_STAGE}
    let Ok(mut adapter)=e.adapter.lock()else{return BAD_STAGE};
    if adapter.enable_game_fec(profile as u8,e.server).is_err(){
        return INVALID
    }
    OK
}


// Original authenticated Linux Normal/off cold opt-in only. On kind2/3 FEC
// and Game groups caller fails closed; no new wire header or control thread.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_normal_startup_padding_set(
    handle:u64,mode:u32,outer_path_mtu:u32
)->i32{
    use crate::v4_client_startup_padding::{StartupMode,TunnelStartupPadding};
    let selected=match mode{
        0=>StartupMode::Off,1=>StartupMode::Tls,2=>StartupMode::Flows,
        _=>return INVALID
    };
    if !(576..=1500).contains(&outer_path_mtu){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_some()||
        !matches!(e.protected_features,3|7){
        return BAD_STAGE
    }
    let ipv6=e.flow.is_ipv6();
    if e.owner.bind_local_tx_outer_mtu(outer_path_mtu as u16,ipv6).is_err(){return INVALID}
    eprintln!("H3281_LOCAL_TX_OUTER_NORMAL generation={} configured={} ipv6={}",e.generation,outer_path_mtu,ipv6);
    let Some((_,epoch))=e.owner.normal_firstsend_identity()else{return BAD_STAGE};
    // Same Go TLS epoch and flow can exist on both peers. Separate the
    // client->server and server->client random padding streams without
    // modifying the authenticated wire epoch or the record key schedule.
    let directional=crate::v4_client_startup_padding::linux_tx_padding_epoch(
        epoch,e.server_side
    );
    let seed=u64::from_be_bytes(directional[..8].try_into().unwrap_or([0;8]))
        ^u64::from_be_bytes(directional[8..].try_into().unwrap_or([0;8]));
    e.normal_startup_padding=if selected==StartupMode::Off{None}else{
        Some(TunnelStartupPadding::new(selected,seed))
    };
    e.normal_pad_wire_limit=if selected==StartupMode::Off{0}else{
        (outer_path_mtu as usize).saturating_sub(e.flow.overhead())
    };
    e.normal_pad_staged.clear();
    e.normal_pad_copied=(0,0);
    e.normal_pad_gc_ms=0;
    OK
}

#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_normal_startup_padding_counters(
    handle:u64,mode:*mut u32,records:*mut u64,bytes:*mut u64
)->i32{
    if mode.is_null()||records.is_null()||bytes.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none()||
        !matches!(e.protected_features,3|7){
        return BAD_STAGE
    }
    let m=match e.normal_startup_padding.as_ref().map(|p|p.mode_name()){
        None|Some("off")=>0,Some("tls")=>1,Some("flows")=>2,_=>return INVALID
    };
    unsafe{mode.write(m);records.write(e.normal_pad_copied.0);
        bytes.write(e.normal_pad_copied.1);}
    OK
}

#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_client_qos_set(handle:u64,priority:u32,scheduler:u32)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_some()||priority>2||scheduler>1{return INVALID}
    if let Some(shared)=e.shared_tun.as_ref(){if shared.sender.bulk_pressure_enabled()&&scheduler!=1{return BAD_STAGE}}
    e.qos_priority=priority as u8;e.qos_small=scheduler==1;
    if let Some(shared)=e.shared_tun.as_mut(){shared.qos_small=scheduler==1;}
    h3288_configure_bulk_pressure(&mut e)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) fn h3288_sparse_isolation_requested()->bool{
    std::env::var_os("WBD_H3288_SPARSE_ISOLATION").map_or(true,|v|v==std::ffi::OsStr::new("1"))
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3288_configure_bulk_pressure(e:&mut Entry)->i32{
    if !cfg!(any(target_os="linux",target_os="android"))||!e.qos_small||!h3288_sparse_isolation_requested(){return OK}
    if h2836_split_ingress()||
        std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()!=Some(std::ffi::OsStr::new("1"))||
        ["WBD_H3174_SHARDS","WBD_H3180_FLOW_FAIR","WBD_H3218_UPLINK_PRIORITY","WBD_M0_ARCH_L1","WBD_M0_ARCH_L3","WBD_H3239_LOCAL_RELAY_READY","WBD_H3240_TUN_RX_GSO"]
            .iter().any(|key|std::env::var_os(key).as_deref()==Some(std::ffi::OsStr::new("1"))){return OK}
    h3289_configure_shared_sparse_isolation(e.shared_tun.as_mut())
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3289_configure_shared_sparse_isolation(shared:Option<&mut SharedTunSession>)->i32{
    h3289_configure_shared_sparse_requested(shared,h3288_sparse_isolation_requested())
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3289_configure_shared_sparse_requested(shared:Option<&mut SharedTunSession>,requested:bool)->i32{
    let Some(shared)=shared else{return OK};
    // Both Go Normal and authenticated Game group bind may precede the
    // verified QoS setter. Only cold, unpublished shared owners qualify.
    if !cfg!(any(target_os="linux",target_os="android"))||!shared.qos_small||!requested{return OK}
    if shared.sender.bulk_pressure_enabled(){return OK}
    if shared.native_tcp.is_some()||shared.publish_pending||!shared.alive.load(Ordering::Acquire){return BAD_STAGE}
    let Some(rx)=shared.receiver.as_ref()else{return BAD_STAGE};
    match shared.sender.bulk_pressure_cold(rx,ingress_work_pressure_ip,true){
        Ok(Some((tx,rx)))=>{shared.sender=tx;shared.receiver=Some(rx);OK}
        Ok(None)=>OK,Err(())=>BAD_STAGE,
    }
}
#[cfg(all(test,any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[test]
fn h3289_actual_cold_shared_qos_order_and_unpublished_guard(){
    fn session(sender:WorkTx<OriginalTunIngress>,receiver:WorkRx<OriginalTunIngress>)->SharedTunSession{
        SharedTunSession{qos_small:false,router:0,generation:1,ip:[10,66,0,2],authenticated_lease:[10,66,0,2],
            business_mtu:None,alive:Arc::new(AtomicBool::new(true)),sender,receiver:Some(receiver),
            native_tcp:None,tx_cpu:None,publish_pending:false}
    }
    // Normal client bind creates its old Echo/UDP/Middle mailbox first.
    let (tx,rx)=work_mailbox::channel_with_client_middle_admission(1024,ingress_work_meta_client_middle_echo,32,true,true);
    let mut normal=session(tx,rx);
    assert_eq!(h3289_configure_shared_sparse_requested(Some(&mut normal),true),OK);
    assert!(!normal.sender.bulk_isolation_enabled());
    normal.qos_small=true;
    assert_eq!(h3289_configure_shared_sparse_requested(Some(&mut normal),false),OK);
    assert!(!normal.sender.bulk_isolation_enabled());
    assert_eq!(h3289_configure_shared_sparse_requested(Some(&mut normal),true),OK);
    assert!(normal.sender.bulk_isolation_enabled());
    // Game no-reserve uses existing base capacity and original dual-class
    // TCP admission. A published/producers-cloned owner cannot be rebuilt.
    let (tx,rx)=work_mailbox::channel_with_game_tcp_admission(128,ingress_work_meta_game_tcp_admission,0);
    let mut game=session(tx,rx);game.qos_small=true;
    let external=game.sender.clone();
    assert_eq!(h3289_configure_shared_sparse_requested(Some(&mut game),true),BAD_STAGE);
    drop(external);
    game.publish_pending=true;
    assert_eq!(h3289_configure_shared_sparse_requested(Some(&mut game),true),BAD_STAGE);
    game.publish_pending=false;
    assert_eq!(h3289_configure_shared_sparse_requested(Some(&mut game),true),OK);
    assert!(game.sender.bulk_isolation_enabled());
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_qos_set(group:u64,priority:u32,scheduler:u32)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if e.stopped||e.stopping||e.drivers.is_some()||priority>2||scheduler>1{return INVALID}
    if let Some(shared)=e.shared_tun.as_ref(){if shared.sender.bulk_pressure_enabled()&&scheduler!=1{return BAD_STAGE}}
    e.qos_priority=priority as u8;e.qos_small=scheduler==1;
    if let Some(shared)=e.shared_tun.as_mut(){shared.qos_small=scheduler==1;}
    h3289_configure_shared_sparse_isolation(e.shared_tun.as_mut())
}
// PLAN029 Linux Game startup padding: only the already authenticated
// original Go TLS group may configure this before the one Rust M4 begins.
// Never take mode from FakeTCP/plaintext; no ABI change to Windows V5.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_startup_padding_set(
    group:u64,mode:u32,outer_path_mtu:u32
)->i32{
    let mode=match mode{
        0=>crate::v4_client_startup_padding::StartupMode::Off,
        1=>crate::v4_client_startup_padding::StartupMode::Tls,
        2=>crate::v4_client_startup_padding::StartupMode::Flows,
        _=>return INVALID,
    };
    if !(576..=1500).contains(&outer_path_mtu){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping||e.drivers.is_some(){return BAD_STAGE}
    let Ok(mut adapter)=e.adapter.lock()else{return BAD_STAGE};
    // Game 2/4 use the same endpoint-separated random length policy as
    // Normal and FEC. This is only the policy's seed; authenticated epoch,
    // lane keys, source/parity bytes and ciphertext PN are not altered.
    let directional=crate::v4_client_startup_padding::linux_tx_padding_epoch(
        e.original_identity.logical_epoch,e.server
    );
    let Some(first)=e.flows.first()else{return INVALID};
    if adapter.bind_local_tx_outer_mtu(outer_path_mtu as u16,first.is_ipv6()).is_err(){return INVALID}
    adapter.set_native_startup_padding_wire(mode,
        directional,(outer_path_mtu as usize).saturating_sub(first.overhead()));
    OK
}

// These values reflect ONLY actually successful raw AF_PACKET copies, not
// seal requests or rejected sends; zero for off and for FEC parity.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_startup_padding_counters(
    group:u64,mode:*mut u32,records:*mut u64,bytes:*mut u64
)->i32{
    if mode.is_null()||records.is_null()||bytes.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping{return BAD_STAGE}
    let Some(owner)=e.drivers.as_ref()else{return BAD_STAGE};
    let Ok(game)=e.adapter.lock()else{return BAD_STAGE};
    let selected=match game.native_startup_padding_mode(){
        "off"=>0,"tls"=>1,"flows"=>2,_=>return INVALID
    };
    let (copied,padded)=owner.padding_copied_counters();
    unsafe{
        mode.write(selected);
        records.write(copied);
        bytes.write(padded);
    }
    OK
}

// Authenticated original-TLS Game4 ONLY, before driver start.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_fec_network_game4_copy_schedule_set(group:u64,mode:u32)->i32{
    if mode>2{return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping||e.drivers.is_some()||e.handles.len()!=4{
        return BAD_STAGE
    }
    if mode==0{return OK}
    let Ok(mut adapter)=e.adapter.lock()else{return BAD_STAGE};
    if adapter.configure_game4_stagger_mode(mode).is_err(){return INVALID}
    OK
}
// Native readback: mode, scheduled4, actually copied4, abandoned4,
// max due-lateness us4, mean due-lateness us4.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_fec_network_game4_copy_schedule_read(
    group:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||n!=21{return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.handles.len()!=4||e.drivers.is_none(){return BAD_STAGE}
    let Ok(adapter)=e.adapter.lock()else{return BAD_STAGE};
    let mut values=[0u64;21];
    if let Some(c)=adapter.game4_copy_schedule(){
        values[0]=adapter.game4_copy_schedule_mode() as u64;
        for i in 0..4{
            values[1+i]=c.scheduled[i];values[5+i]=c.sent[i];
            values[9+i]=c.abandoned[i];
            values[13+i]=c.late_max_ns[i]/1000;
            values[17+i]=if c.sent[i]==0{0}else{
                c.late_total_ns[i]/c.sent[i]/1000
            };
        }
    }
    unsafe{std::ptr::copy_nonoverlapping(values.as_ptr(),out,21)};
    OK
}
// Explicitly configure the original TLS committed Game group before M4.
// Off cannot create Normal M2 DATA repair shadows; the M4 send path
// independently blocks a repeated Game logical ID on the same lane.
// A verified Linux server's original Go --peer-persona applies to all
// 2/4 Game lanes BEFORE the native Rust M4 starts. It is not client
// authentication, does not modify crypto/FEC, and defaults to Legacy.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_peer_persona_set(
    group:u64,kind:u32,
)->i32{
    if kind>1{return INVALID}
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if !e.server||e.stopped||e.stopping||e.drivers.is_some(){return BAD_STAGE}
    e.peer_persona=if kind==1{
        PacketPersona::Windows11
    }else{PacketPersona::Legacy};
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_health_range(
    group:u64,min_seconds:u32,max_seconds:u32,
)->i32{
    // The existing Game server remains at 90s. Do not allow an idle
    // client to miss more than one third of that window per send interval.
    if min_seconds==0||min_seconds>max_seconds||max_seconds>30{return INVALID}
    let Some(policy)=crate::v4_native_health::HealthPolicy::with_range(
        u64::from(min_seconds)*1_000_000_000,u64::from(max_seconds)*1_000_000_000,
        crate::v4_native_health::HealthPolicy::DEFAULT_DEAD_NS,None,
    )else{return INVALID};
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if e.server||e.stopped||e.stopping||e.drivers.is_some(){return BAD_STAGE}
    e.health_policy=policy;
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_fec_network_game_group_outer_policy_set(
    group:u64,enabled:u32
)->i32{
    if enabled>1{return INVALID}
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if e.stopped||e.stopping||e.drivers.is_some(){return BAD_STAGE}
    e.outer_repair_enabled=enabled!=0;
    OK
}
// Readback is from the original installed Game M4 RAW driver, not a CLI flag.
// Legacy n=4 preserves [enabled, accepted retry count, blocked, first count].
// Extended n=6 appends actual first DATA wire F and actual copied retry R;
// both are accepted original RAW bytes including IPv4+TCP headers.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_fec_network_game_group_outer_policy_read(
    group:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||(n!=4&&n!=6){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    let (repeated,blocked,first,first_wire,repair_wire)=
        driver.outer_policy_counters();
    let values=[u64::from(e.outer_repair_enabled),repeated,blocked,
        first,first_wire,repair_wire];
    unsafe{std::ptr::copy_nonoverlapping(values.as_ptr(),out,n)};
    OK
}
// PLAN028: a complete, credential-protected Game group may attach to the
// SAME one physical TUN reader used by Normal multi-client sessions. This
// reserves a bounded ingress queue; no /32 is published until the genuine
// GameKernelOwner has started. Manual/no-lease groups stay in original
// single-group dedicated-TUN mode and are not multi-client authority.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_shared_tun_bind(
    group:u64,router_handle:u64,
)->i32{
    let Ok(router)=shared_tun_reader(router_handle)else{return UNKNOWN};
    if router.gso_rx_mtu.is_some()||router.stop.load(Ordering::Acquire){return BAD_STAGE}
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(g)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if g.stopped||g.stopping||g.drivers.is_some()||
        g.shared_tun.is_some(){return BAD_STAGE}
    // Server routes by its verified client's destination /32. The sole
    // client installation instead routes ALL outbound TUN packets through
    // the authenticated active Game generation's reserved default route.
    // This route is published only after the actual M4 worker is installed.
    let Some(lease)=g.client_lease_ipv4 else{return BAD_STAGE};
    let ip=if g.server{lease}else{[0u8;4]};
    let generation=(group>>32) as u32;
    let inbox_slots=shared_tun_product_inbox_slots();
    eprintln!("M0_PLAN029_NATIVE_INBOX_BOUND role={} generation={} slots={} probe_only=0 flow_fair=1",if g.server{"server"}else{"client"},generation,inbox_slots);
    // The authenticated Game FEC adapter is installed before this cold bind.
    // Only inspect it for the Linux Game4 client; no data-path mutex or
    // requested/env profile inference. Game4 Off keeps the original 128.
    let actual_game_fec=if cfg!(target_os="linux")&&!g.server&&g.handles.len()==4{
        let Ok(adapter)=g.adapter.lock()else{return BAD_STAGE};
        adapter.has_game_fec()
    }else{false};
    let elastic_extra=h3206_shared_elastic_reserve(h3254_game_shared_default(g.handles.len(),g.server,cfg!(target_os="linux"),actual_game_fec));
    let priority=!g.server&&std::env::var_os("WBD_H3218_UPLINK_PRIORITY").as_deref()==Some(std::ffi::OsStr::new("1"));
    let sparse=!g.server&&std::env::var_os("WBD_H3221_SPARSE_UDP_ADMISSION").as_deref()==Some(std::ffi::OsStr::new("1"));
    // H3277 cold actual-FEC Game4 client default, explicit1 experiment. The existing authenticated
    // logical owner keeps its mailbox through an epoch handoff; don't
    // recreate it, borrow a server seat or alter Game lane/FEC scheduling.
    let game_tcp_admission=cfg!(target_os="linux")&&!g.server&&!priority&&!sparse&&
        h3277_game_tcp_admission_requested(g.handles.len(),actual_game_fec,std::env::var_os("WBD_H3276_GAME_TCP_ADMISSION").as_deref())&&
        std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()==Some(std::ffi::OsStr::new("1"));
    let (sender,receiver)=if game_tcp_admission{
        eprintln!("H3276_GAME_TCP_ADMISSION_START carrier=game role=client margin=8 represented=8 min_class=32");
        work_mailbox::channel_with_game_tcp_admission(inbox_slots,ingress_work_meta_game_tcp_admission,elastic_extra)
    }else if priority||sparse{
        if priority{eprintln!("H3218_UPLINK_SHARED_PRIORITY_START carrier=game role=client");}
        if sparse{eprintln!("H3221_SPARSE_UDP_ADMISSION_START carrier=game role=client");}
        work_mailbox::channel_with_uplink_options(inbox_slots,ingress_work_meta_uplink_priority,false,elastic_extra,priority,sparse)
    }else if elastic_extra!=0{work_mailbox::channel_with_elastic_reserve(inbox_slots,ingress_work_meta,false,elastic_extra)}else{work_mailbox::channel(inbox_slots,ingress_work_meta)};
    g.shared_tun=Some(SharedTunSession{
        router:router_handle,generation,ip,authenticated_lease:lease,business_mtu:None,
        alive:Arc::new(AtomicBool::new(true)),sender,
        receiver:Some(receiver),native_tcp:None,
        tx_cpu:g.server.then(||router.cpu_pool.reserve_game(lease)),qos_small:g.qos_small,publish_pending:false,
    });
    h3289_configure_shared_sparse_isolation(g.shared_tun.as_mut())
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_stop(group:u64)->i32{
    let (adapter,mut driver)={
        let Ok(mut r)=registry().lock()else{return BAD_STAGE};
        let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
        if e.stopped{return OK}
        if e.stopping{return STOP_INCOMPLETE}
        e.stopping=true;
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
            any(target_env="gnu",target_env="musl",target_os="android")))]
        if let Some(shared)=e.shared_tun.as_ref(){
            retire_shared_tun_session(shared);
        }
        (Arc::clone(&e.adapter),
         {
             #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
             {e.drivers.take()}
             #[cfg(not(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android"))))]
             {None::<()>}
         })
    };
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let Some(ref mut native)=driver{
        if native.stop_and_drain().is_err(){
            let Ok(mut r)=registry().lock()else{return BAD_STAGE};
            let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
            e.drivers=driver;e.stopping=false;
            return STOP_INCOMPLETE
        }
    }
    let Ok(mut game)=adapter.lock()else{return STOP_INCOMPLETE};
    // H3317: owner already drained and locked, capture live Stop backlog
    // separately from expiry and read sent only after flight settlement.
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    let fec_before=game.game_fec_counters().map(|(_,owner)|owner);
    game.stop();
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    let fec_after=game.game_fec_counters();
    drop(game);
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let (Some(before),Some((tx,owner)))=(fec_before,fec_after){
        let role=if e.server{"server"}else{"client"};
        for (class,st) in ["Small","Medium","Mtu"].into_iter().zip(owner.classes.iter()){
            eprintln!("H3317_GAME_FEC_CLASS_STOP role={} group={} lanes={} class={} accepted={} source_not_ready={} closed={} full={} partial={} k_hist={:?} r_planned={} r_sent={} expired_jobs={} pressure_jobs={} pressure_sources={} unknown_capacity={} age_max_ns={}",
                role,group,e.handles.len(),class,st.accepted,st.source_not_ready,
                st.closed,st.full,st.partial,st.k_hist,st.r_planned,st.r_sent,
                st.expired_jobs,st.pressure_jobs,st.pressure_sources,st.unknown_capacity,st.age_max_ns);
        }
        eprintln!("H3317_GAME_FEC_ROWS_STOP role={} group={} lanes={} planned={} generated={} offered={} copied={} sent={} source_offered={} expired_flights={} failed={} source_arena_refused={} source_owner_refused={} source_submit_refused={} stop_open_bytes={} stop_charged_bytes={} stop_queued_jobs={} stop_outstanding_jobs={} stop_flight_jobs={} final_charged_bytes={} final_outstanding_jobs={}",
            role,group,e.handles.len(),owner.classes.iter().map(|st|st.r_planned).sum::<u64>(),
            tx.parity_generated,tx.parity_offered,tx.parity_kernel_copied,
            owner.classes.iter().map(|st|st.r_sent).sum::<u64>(),tx.source_offered,tx.expired,tx.failed,
            tx.source_arena_refused,tx.source_owner_refused,tx.source_submit_refused,
            before.open_bytes,before.charged_bytes,before.queued_jobs,before.outstanding_jobs,
            before.outstanding_jobs.saturating_sub(before.queued_jobs),owner.charged_bytes,owner.outstanding_jobs);
    }
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    if let Some(sh)=e.shared_tun.as_mut(){sh.native_tcp.take();sh.tx_cpu.take();}
    e.stopped=true;e.stopping=false;OK
}
// A fully authenticated ORIGINAL Go-TLS per-lane M1 commit may replace
// only its exact preceding Game4 lane in the already running one Rust
// GameAdapter. No second FEC/first-delivery owner or shared TUN registration.
// The caller passes the expected old native handle as a compare-and-swap
// generation fence: stale cold TLS attempts can never replace a newer lane.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_lane_replace(
    group:u64,lane:u32,expected_old:u64,new_handle:u64,
)->i32{
    if !(1..=4).contains(&lane)||new_handle==0||expected_old==new_handle{
        return INVALID
    }
    let slot=(lane-1) as usize;
    // Resolve the newly committed authority without keeping registry
    // locked across per-session locks or native kernel worker acknowledgments.
    let cell={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(g)=r.game_groups.get(&group)else{return UNKNOWN};
        if g.stopped||g.stopping||!matches!(g.handles.len(),2|4)||slot>=g.handles.len()||
           g.handles[slot]!=expected_old||g.drivers.is_none(){
            return BAD_STAGE
        }
        let Some(c)=r.entries.get(&new_handle)else{return UNKNOWN};
        Arc::clone(c)
    };
    let (cold,new_flow,new_seq,new_rx_seq,lease)={
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE||e.game_joined||e.protected_features!=7||
            e.game_pending_cold.is_none()||
            e.workers.is_some()||e.raw_tx.is_some()||
            e.raw_rx.is_some()||e.tun_sink.is_some()||
            e.game_tx_boundary==0{return BAD_STAGE}
        let id=e.game_pending_cold.as_ref().expect("cold above").identity();
        if u32::from(id.go_lane_id)!=lane{return INVALID}
        // New cold is consumed ONLY once by this genuinely committed
        // original M1 handle. No independent unprotected grant exists.
        e.game_joined=true;
        (e.game_pending_cold.take().expect("cold above"),e.flow,
         u64::from(e.game_tx_boundary),e.rx_boundary,e.client_lease_ipv4)
    };
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(g)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if g.stopped||g.stopping||!matches!(g.handles.len(),2|4)||slot>=g.handles.len()||
       g.handles[slot]!=expected_old||g.drivers.is_none(){
        return BAD_STAGE
    }
    let id=cold.identity();
    let base=g.original_identity;
    if id.server!=base.server||id.tunnel_id!=base.tunnel_id||
        id.logical_epoch!=base.logical_epoch||
        id.principal_hash!=base.principal_hash||
        id.cipher!=base.cipher||
        id.client_limit!=base.client_limit||
        id.server_limit!=base.server_limit||
        id.incarnation==base.incarnation||
        lease!=g.client_lease_ipv4||
        // A server observes NAT's public client tuple, not the client's
        // selected physical NIC. The authenticated new lane may use a
        // different egress address; only an unchanged full tuple is stale.
        (!g.server&&new_flow.source(false)!=g.flows[slot].source(false))||
        new_flow.source(true)!=g.flows[slot].source(true)||
        new_flow.server_port!=g.flows[slot].server_port||
        (new_flow.source(false)==g.flows[slot].source(false)&&
         new_flow.client_port==g.flows[slot].client_port){
        return INVALID
    }
    let prepared={
        let Ok(game)=g.adapter.lock()else{return BAD_STAGE};
        match game.prepare_original_game_lane_rekey(cold,g.server){
            Ok(p)=>p,Err(_)=>return INVALID
        }
    };
    let Some(driver)=g.drivers.as_mut()else{return BAD_STAGE};
    if driver.replace_one_authenticated_lane(slot,new_flow,new_seq,new_rx_seq,prepared).is_err(){
        driver.fail_closed_after_hot_rekey();
        return BAD_STAGE
    }
    g.handles[slot]=new_handle;
    g.flows[slot]=new_flow;
    g.tx_seqs[slot]=new_seq;
    g.rx_seqs[slot]=new_rx_seq;
    OK
}

// Existing authenticated Game M4 owner stop flag is authoritative for
// Health90 and fatal native RX. A server with multiple groups checks this
// at its ordinary 1s cold-maintenance turn and retires only the dead group.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_stale_lanes(group:u64,out:*mut u32)->i32{
    if out.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    unsafe{out.write(driver.stale_lanes())};OK
}

#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_m4_live(
    group:u64,out:*mut u32,
)->i32{
    if out.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    unsafe{out.write(if driver.is_live(){1}else{0})};
    OK
}

// Preserve the historical boolean M4-live ABI and expose the actual
// authenticated-vs-local terminal reason to new Linux/Android callers.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_terminal_status(group:u64,out:*mut u32)->i32{
    if out.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped||e.stopping{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    unsafe{out.write(driver.terminal_status())};OK
}

#[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_loop_start(
    group:u64,ifname:*const u8,ifname_len:usize,ifindex:u32,
    fd:i32,tunname:*const u8,tunname_len:usize,
)->i32{
    if ifname.is_null()||ifname_len==0||ifname_len>15||
       tunname.is_null()||tunname_len==0||tunname_len>15||
       ifindex==0||fd<3{return INVALID}
    let Ok(ifname)=std::str::from_utf8(unsafe{
        std::slice::from_raw_parts(ifname,ifname_len)
    })else{return INVALID};
    let Ok(tunname)=std::str::from_utf8(unsafe{
        std::slice::from_raw_parts(tunname,tunname_len)
    })else{return INVALID};
    // Duplicate real Go-owned TUN FD. Original Go retains its descriptor
    // until native joined Stop has reclaimed raw/TUN worker loans.
    let Ok(dup)=unsafe{BorrowedFd::borrow_raw(fd)}.try_clone_to_owned()
    else{return INVALID};
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if e.stopped||e.stopping||e.drivers.is_some(){return BAD_STAGE}
    // Game has one mandatory Rust TCP owner, attached to the existing verified /32 inbox.
    let (qos_priority,qos_small)=(e.qos_priority,e.qos_small);
    let Some(shared)=e.shared_tun.as_mut()else{return BAD_STAGE};
    let alive=Arc::clone(&shared.alive);
    let epoch=e.original_identity.logical_epoch;
    let owner=crate::v4_game_public_kernel::GameKernelOwner::start(
        Arc::clone(&e.adapter),e.flows.clone(),e.tx_seqs.clone(),e.rx_seqs.clone(),e.server,
        ifname,ifindex,dup,tunname,(group>>32) as u32,
        e.outer_repair_enabled,e.peer_persona,
        // Client verified /32 is the shared TUN *outbound* authority; it
        // is NOT the source address of reverse server-origin IPv4 packets.
        // Server must continue enforcing the peer's authenticated /32
        // on every inbound inner source. TLS/AEAD+PN remain required both ways.
        if e.server{e.client_lease_ipv4}else{None},
        shared,alive,epoch,e.peer_mss,qos_priority,qos_small,e.health_policy
    );
    let Ok(owner)=owner else{return BAD_STAGE};
    e.drivers=Some(owner);
    #[cfg(any(target_os="linux",target_os="android"))]
    {
        let server=e.server;
        if let Some(shared)=e.shared_tun.as_mut(){
            let Ok(router)=shared_tun_reader(shared.router)else{return BAD_STAGE};
            if router.stop.load(Ordering::Acquire){return BAD_STAGE}
            let Ok(mut routes)=router.routes.lock()else{return BAD_STAGE};
            let candidate=SharedTunRoute{native_tcp:shared.native_tcp.clone(),flow_fair:true,qos_small:shared.qos_small,
                generation:shared.generation,alive:Arc::clone(&shared.alive),
                send:shared.sender.clone(),
            };
            // Local Game2/4 whole-group M4 start on EITHER side is not
            // proof of its counterpart's RAW RX. Preserve A's unique
            // TUN route while B awaits existing authenticated kind0,
            // and never retire A merely from completed local TLS.
            if shared_route_defer_live_replacement(
                &routes,shared.ip,shared.generation
            ){
                shared.publish_pending=true;
                eprintln!("V4_PUBLIC_GAME_TUN_CANDIDATE_DEFERRED role={} generation={} old_route_preserved=1",if server{"server"}else{"client"},shared.generation);
            }else if !shared_tun_publish_owned_route(&router,&mut routes,shared,candidate){
                return BAD_STAGE
            }
        }
    }
    // After *all* original TLS lanes, genuine Game M4 workers and shared
    // TUN ownership have committed, tell the existing server TX Health
    // owner to issue a bounded authenticated kind0 cold receipt. If any
    // stage above failed, the client may never receive proof.
    if let Some(driver)=e.drivers.as_ref(){
        driver.mark_group_committed();
    }else{return BAD_STAGE}
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_shared_tun_promote_after_rx(group:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if e.server||e.stopped||e.stopping{return BAD_STAGE}
    let (delivered,authenticated_health)=match e.drivers.as_ref(){
        Some(driver) if driver.is_live()=>(
            driver.counters().1,driver.has_authenticated_peer_health()
        ),
        _=>return BAD_STAGE,
    };
    // Both alternatives require this *candidate* generation's original
    // M4 replay/AEAD owner. Health is the canonical encrypted kind0
    // sent only after the remote server's COMPLETE Game group starts.
    // Unauthenticated TCP ACK, local TLS and a kernel TX copy do not
    // satisfy the remote cold-commit barrier.
    let verified=delivered>0||authenticated_health;
    let Some(shared)=e.shared_tun.as_mut()else{return BAD_STAGE};
    let Ok(router)=shared_tun_reader(shared.router)else{return BAD_STAGE};
    if router.stop.load(Ordering::Acquire){return BAD_STAGE}
    let Ok(mut routes)=router.routes.lock()else{return BAD_STAGE};
    if !shared.publish_pending{
        return if verified && routes.get(&shared.ip).is_some_and(|r|
            r.generation==shared.generation &&
            Arc::ptr_eq(&r.alive,&shared.alive) &&
            r.alive.load(Ordering::Acquire)
        ){OK}else{BAD_STAGE}
    }
    let candidate=SharedTunRoute{native_tcp:shared.native_tcp.clone(),flow_fair:true,qos_small:shared.qos_small,
        generation:shared.generation,alive:Arc::clone(&shared.alive),
        send:shared.sender.clone(),
    };
    if !shared_route_promote_authenticated_client(
        &mut routes,shared.ip,candidate,u64::from(verified)
    ){return BAD_STAGE}
    shared.publish_pending=false;
    eprintln!("V4_PUBLIC_GAME_TUN_PROMOTED_AFTER_AUTH_RX generation={} native_delivered={} authenticated_health={} old_route_revoked=1",shared.generation,delivered,u8::from(authenticated_health));
    OK
}

// Server-only exact Game2/4 B: local TLS/M4 is insufficient; a genuine
// AEAD/PN-verified client-B kind0, emitted after client RAW RX/TX start,
// must precede replacement of A's shared /32 TX route. This cannot use
// client-side delivery counters, a FakeTCP ACK or an untrusted ready flag.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_server_promote_after_client_health(group:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get_mut(&group)else{return UNKNOWN};
    if !e.server||e.stopped||e.stopping{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    if !driver.is_live()||!driver.has_authenticated_peer_health(){return BAD_STAGE}
    let Some(shared)=e.shared_tun.as_mut()else{return BAD_STAGE};
    let Ok(router)=shared_tun_reader(shared.router)else{return BAD_STAGE};
    if router.stop.load(Ordering::Acquire){return BAD_STAGE}
    let Ok(mut routes)=router.routes.lock()else{return BAD_STAGE};
    // Like Normal, accept the exact already-published owner if A expired
    // before B started. Never accept a different generation's route.
    if !shared.publish_pending{
        return if routes.get(&shared.ip).is_some_and(|r|
            r.generation==shared.generation &&
            Arc::ptr_eq(&r.alive,&shared.alive) &&
            r.alive.load(Ordering::Acquire)
        ){OK}else{BAD_STAGE}
    }
    let candidate=SharedTunRoute{native_tcp:shared.native_tcp.clone(),flow_fair:true,qos_small:shared.qos_small,
        generation:shared.generation,alive:Arc::clone(&shared.alive),
        send:shared.sender.clone(),
    };
    if !shared_tun_publish_owned_route(&router,&mut routes,shared,candidate){return BAD_STAGE}
    shared.publish_pending=false;
    eprintln!("V4_PUBLIC_GAME_SERVER_TUN_PROMOTED_AFTER_CLIENT_AUTH_RX generation={} verified_client_cold_health=1 old_route_preserved_until_proof=1",shared.generation);
    OK
}
// Cold Go polls this only in the five-second successor overlap barrier.
 // Positive means the client's original Game M4 RX lane has AEAD/PN-opened
 // the server's canonical Health kind0; no app TUN delivery is implied.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_peer_authenticated_health(
    group:u64,out:*mut u32
)->i32{
    if out.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    // The same kernel counter readback is used at both client and server
    // owned Stop. A server never has a client-side "remote server Commit"
    // proof, but its real counters remain valid and must not fail.
    if e.stopped||e.stopping{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    if !driver.is_live(){return BAD_STAGE}
    unsafe{out.write(u32::from(driver.has_authenticated_peer_health()));}
    OK
}
#[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_kernel_counters(
    group:u64,copied:*mut u64,delivered:*mut u64,rejected:*mut u64,
)->i32{
    if copied.is_null()||delivered.is_null()||rejected.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped{return BAD_STAGE}
    let Some(native)=e.drivers.as_ref()else{return BAD_STAGE};
    let (a,b,c)=native.counters();
    unsafe{copied.write(a);delivered.write(b);rejected.write(c)}
    OK
}

#[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_game_group_rx_diagnostics(
    group:u64,raw_copied:*mut u64,auth_rejected:*mut u64,
)->i32{
    if raw_copied.is_null()||auth_rejected.is_null(){return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if e.stopped{return BAD_STAGE}
    let Some(driver)=e.drivers.as_ref()else{return BAD_STAGE};
    let (raw,auth)=driver.receive_diagnostics();
    unsafe{raw_copied.write(raw);auth_rejected.write(auth)}
    OK
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_game_group_release(group:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    let Some(e)=r.game_groups.get(&group)else{return UNKNOWN};
    if !e.stopped{return BAD_STAGE}
    // Native group cannot release a still-live protected Go lane. Original
    // per-lane M4/owner StopAndRelease is a separate hard requirement.
    let ids=e.handles.clone();
    for h in ids{
        let Some(cell)=r.entries.get(&h)else{continue};
        let Ok(guard)=cell.lock()else{return BAD_STAGE};
        if guard.phase!=PH_STOPPED{return BAD_STAGE}
    }
    r.game_groups.remove(&group);
    OK
}

fn release(handle:u64)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_STOPPED{return BAD_STAGE}
    drop(e);
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    if r.entries.get(&handle).is_some_and(|x|Arc::ptr_eq(x,&cell)){
        r.entries.remove(&handle);
    }
    OK
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_prepare(
    cold:*const u8,cold_len:usize,cmd:*const u8,cmd_len:usize,out:*mut u64
)->i32{
    if cold.is_null()||cmd.is_null()||out.is_null()
        ||cold_len!=COLD_V4_LEN||!crate::v4_protected_handoff::handoff_len_valid(cmd_len){return INVALID}
    let cold=unsafe{std::slice::from_raw_parts(cold,cold_len)};
    let cmd=unsafe{std::slice::from_raw_parts(cmd,cmd_len)};
    match prepare(cold,cmd){Ok(h)=>{unsafe{out.write(h)};OK},Err(e)=>e}
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_prepare_client(
    cold:*const u8,cold_len:usize,cmd:*const u8,cmd_len:usize,out:*mut u64
)->i32{
    if cold.is_null()||cmd.is_null()||out.is_null()
        ||cold_len!=COLD_V4_LEN||!crate::v4_protected_handoff::handoff_len_valid(cmd_len){return INVALID}
    let cold=unsafe{std::slice::from_raw_parts(cold,cold_len)};
    let cmd=unsafe{std::slice::from_raw_parts(cmd,cmd_len)};
    match prepare_side(cold,cmd,false){
        Ok(h)=>{unsafe{out.write(h)};OK},Err(e)=>e
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_stage(
    h:u64,seq:u32,data:*const u8,len:usize
)->i32{
    if data.is_null()||len==0||len>2048{return INVALID}
    let b=unsafe{std::slice::from_raw_parts(data,len)};
    stage(h,seq,b)
}
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_commit(h:u64,n:u32,bytes:u32,tx:u32)->i32{
    commit(h,n,bytes,tx)
}
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_abort(h:u64)->i32{abort(h)}
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_stop(h:u64)->i32{stop(h)}
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_release(h:u64)->i32{release(h)}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_state(h:u64,out:*mut u32)->i32{
    if out.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    unsafe{out.write(e.phase)};OK
}

//// Non-test public V4 original TLS owner counters. Only actual M4 copied
/// records and SAME original M3 authenticated reverse receipts may advance
/// these. No positive count from bootstrap ACK, queue acceptance, or Go caller.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_outer_counters(
    h:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||(n!=6 && n!=9){return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE{return BAD_STAGE}
        let Some(outer)=e.original_outer.as_ref()else{return BAD_STAGE};
        let Ok(v)=outer.lock()else{return BAD_STAGE};
        let vals=[v.sent_fresh,v.authentic_ack,v.repair_copied,
            v.repair_uncertain,v.repair_blocked,v.retired,
            v.sent_first_wire_bytes,v.repair_accepted_wire_bytes,
            v.repair_uncertain_wire_bytes];
        unsafe{std::ptr::copy_nonoverlapping(vals.as_ptr(),out,n)}
        OK
    }
}
// Read-only slow-path recovery classifier, sampled once pre-Stop by the
// public CLI. No packet contents, identity, scheduler decision or mutation.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_outer_diagnostics(
    h:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||n!=34{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE{return BAD_STAGE}
        let Some(outer)=e.original_outer.as_ref()else{return BAD_STAGE};
        let Ok(v)=outer.lock()else{return BAD_STAGE};
        let d=v.shadow.diagnostic_snapshot();
        // Explicit low-frequency status read, not a packet log or ACK signal.
        eprintln!("V4_PUBLIC_OUTER_CURSOR unique_candidates={} unique_candidate_cipher_bytes={} checked_once={} burst_wait={} fifo_left={}",
            d.cosmetic_candidates,d.cosmetic_candidate_bytes,v.outer_ack.gap_scanned_once(),v.repair_burst_deferred,v.ready_repairs.len());
        let Some(t)=v.shadow.timing_snapshot()else{return BAD_STAGE};
        let vals=[
            d.candidate_first,d.candidate_retry,
            d.acked_attempt0,d.acked_attempt1,d.acked_attempt2,
            d.expired_attempt0,d.expired_attempt1,d.expired_attempt2,
            d.late_positive_expired,
            t.samples,t.srtt_ns/1_000,t.rttvar_ns/1_000,t.recent_rtt_ns/1_000,
            t.reorder_window_ns/1_000,t.pto_ns/1_000,t.cache_ns/1_000,
            v.shadow.outstanding() as u64,
            v.block_reasons[0],v.block_reasons[1],v.block_reasons[2],
            v.block_reasons[3],v.block_reasons[4],v.block_reasons[5],
            v.block_reasons[6],v.block_reasons[7],v.block_reasons[8],
            v.block_reasons[9],
            d.repair_accepted_retired,d.repair_uncertain_retired,
            d.repair_abandoned_retired,d.max_queue_age_ns/1_000,
            v.shadow.policy_limits().0,v.shadow.policy_limits().1 as u64,
            v.shadow.policy_limits().2/1_000,
        ];
        unsafe{std::ptr::copy_nonoverlapping(vals.as_ptr(),out,34)}
        // A single read-only per-generation marker before Stop; counts are
        // RX-owner only, batched atomics, not an ACK or business qualification.
        let rx=&e.counters.rx_chain;
        let snapshot:Vec<u64>=rx.iter().map(|n|n.load(Ordering::Relaxed)).collect();
        let feedback=e.rx_feedback.as_ref()
            .and_then(|f|f.lock().ok().map(|g|(
                g.retained_pages() as u64,g.feedback_drop()
            ))).unwrap_or((0,0));
        eprintln!(
            "V4_PUBLIC_RX_CHAIN role={} raw_observed={} raw_tuple={} data_unique={} data_lagged32={} link_completed={} tun_delivered={} link_pending={} link_malformed={} link_discarded={} tun_failed={} replay_duplicate={} replay_retired={} open_invalid={} feedback_retained_pages={} feedback_dropped={} tun_udp={} tun_tcp={} tun_other={}",
            if e.server_side{"server"}else{"client"},
            snapshot[0],snapshot[1],snapshot[2],snapshot[3],
            snapshot[4],snapshot[5],snapshot[6],snapshot[7],
            snapshot[8],snapshot[9],snapshot[10],snapshot[11],snapshot[12],
            feedback.0,feedback.1,snapshot[13],snapshot[14],snapshot[15]);
        let tx=&e.counters.tx_chain;
        let t:Vec<u64>=tx.iter().map(|n|n.load(Ordering::Relaxed)).collect();
        eprintln!(
            "V4_PUBLIC_TX_CHAIN role={} tun_udp={} tun_tcp={} tun_other={} tun_rejected={} arena_failed={} staged_udp={} staged_tcp={} pre_read_deferred={}",
            if e.server_side{"server"}else{"client"},
            t[0],t[1],t[2],t[3],t[4],t[5],t[6],t[7]);
        eprintln!(
            "V4_PUBLIC_M1_POOL role={} slots={} peak_loaned={} charged_bytes={} normal_control_reserve={}",
            if e.server_side{"server"}else{"client"},
            e.arena.capacity(),e.arena.peak_loaned(),e.arena.charged_bytes(),
            if e.rx_feedback.is_some() && e.fixed_pending.is_none()
                && e.fixed_applied.is_none(){16}else{0});
        OK
    }
}
// Pure read-only original FixedStream owner snapshot, taken once pre-Stop.
// No per-packet observations, no cryptographic or queue authority.
// ABI: accepted,notready,full,partial,k1,k2..4,k5..12,k13..16,
// planned,confirmed,expired,pressure_jobs,pressure_sources,capacity_unknown.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_fec_tx_snapshot(r:crate::runtime::fec2_owner::OwnerReport)->[u64;14]{
    let mut v=[0u64;14];
    for st in &r.classes{
        v[0]+=st.accepted;v[1]+=st.source_not_ready;
        v[2]+=st.full;v[3]+=st.partial;
        v[4]+=st.k_hist[1];
        v[5]+=st.k_hist[2..=4].iter().sum::<u64>();
        v[6]+=st.k_hist[5..=12].iter().sum::<u64>();
        v[7]+=st.k_hist[13..=16].iter().sum::<u64>();
        v[8]+=st.r_planned;v[9]+=st.r_sent;
        v[10]+=st.expired_jobs;v[11]+=st.pressure_jobs;
        v[12]+=st.pressure_sources;v[13]+=st.unknown_capacity;
    }
    v
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_fec2_tx_snapshot(
    h:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||n!=14{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
        let Some(stream)=e.fec2_live_tx.as_ref()else{return BAD_STAGE};
        let v=original_fec_tx_snapshot(stream.report());
        unsafe{std::ptr::copy_nonoverlapping(v.as_ptr(),out,14)}
        OK
    }
}
// Side-band read-only reason ledger; FEC source/repair failure paths only.
// Eight u64 are unambiguous and scoped to original active generation.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_fec2_tx_failures(
    h:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||n!=8{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
        if e.fec2_live_tx.is_none(){return BAD_STAGE}
        unsafe{std::ptr::copy_nonoverlapping(e.fec2_fail_reasons.as_ptr(),out,8)}
        OK
    }
}
// Public Normal policy is applied after the exact carrier and authenticated
// inner TUN are bound. Physical callers retain their original per-call
// raw RX / interface-name criteria; the private virtual owner has distinct
// actual pending and running evidence, never fabricated raw metadata.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn public_normal_carrier_ready(e:&Entry, require_raw_ifname:bool, allow_running_virtual:bool)->bool{
    if e.raw_rx.is_some()&&(!require_raw_ifname||e.raw_ifname.is_some()){return true}
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    {
        if e.phase!=PH_ACTIVE||e.joining||e.server_side||e.flow.is_ipv6()
            ||e.game_joined||e.auto_low_rate_mode||e.fixed_pending.is_some()||e.fixed_applied.is_some()
            ||e.raw_rx.is_some()||e.raw_tx.is_some()||e.raw_ifname.is_some()
            ||e.tun_sink.is_none()||e.owner.exact_virtual_detached_tx_boundary().is_none(){return false}
        let (Some(lease),Some(shared))=(e.client_lease_ipv4,e.shared_tun.as_ref())else{return false};
        if shared.authenticated_lease!=lease||shared.generation!=e.generation{return false}
        if let Some(pending)=e.pending_virtual_normal.as_ref(){
            let proof=pending.binding.proof();
            return e.workers.is_none()&&e.virtual_worker_slots.is_none()
                &&pending.binding.late_guard_issued()&&pending.budget.proof()==proof&&proof.current()
                &&e.owner.observe_virtual_normal_off_budget(proof,e.flow).is_ok()
        }
        // A running virtual worker took both authorities from the binding;
        // its real worker record and return slots (not the empty slot contents)
        // are the ownership evidence. Its own live link checks remain intact.
        return allow_running_virtual&&e.virtual_worker_slots.is_some()
            &&e.workers.as_ref().is_some_and(|w|!w.shutdown.load(Ordering::Acquire)
                &&!w.rx.is_finished()&&!w.tx.is_finished())
    }
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    {let _=allow_running_virtual;false}
}

// Bind genuine public original-Go V4 TLS session to the SAME original
/// Rust M1/M3/M4 kernel receive -> authenticated M2 feedback -> TX worker.
/// This is a mode authorization, NOT a separate data plane or self-attested
/// epoch: generation handle already required private protected Go Prepare,
/// actual FakeTCP Detach/Commit, and original TX/RX owner activation.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_arm_public_original_m2_feedback(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,peer_persona:u32
)->i32{
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len,peer_persona);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch)||
            e.workers.is_some()||e.original_public_feedback_armed||
            !public_normal_carrier_ready(&e,true,false)||e.tun_sink.is_none(){return BAD_STAGE}
        // Bounded original Go/TLS owner-only policy; never guessed from an
        // unauthenticated packet. Rust AEAD/PN/checksum remain mandatory.
        if peer_persona&!5 !=0{return INVALID}
        e.incoming_peer_persona=match peer_persona&1{
            0=>PacketPersona::Legacy,
            1 if e.server_side=>PacketPersona::Windows11,
            _=>return INVALID,
        };
        // Bit2 came from original Go SYN/SYN-ACK after credential TLS:
        // optional outer-only SACK, never a fresh trust or delivery grant.
        e.original_sack_permitted=peer_persona&4!=0;
        e.original_public_feedback_armed=true;
        OK
    }
}


#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_auto_low_rate_config(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,enabled:u32,
)->i32{
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len,enabled);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        if enabled!=1{return INVALID}
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch)||e.protected_features!=7||
            e.workers.is_some()||e.original_public_feedback_armed||
            e.raw_rx.is_none()||e.tun_sink.is_none(){return BAD_STAGE}
        e.auto_low_rate_mode=true;
        OK
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_auto_low_rate_effective(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,out:*mut u32,
)->i32{
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len,out);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        if out.is_null(){return INVALID}
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch){return BAD_STAGE}
        unsafe{out.write(u32::from(e.auto_low_rate_mode))}
        OK
    }
}
// The exact authenticated original-Go client AND server owner may set
// independent Health interval/dead/sleep once while the native worker is
// stopped. Never let timer ticks, untrusted TCP or GUI intent impersonate
// confirmed Rust M3+M4 liveness. 0 dormant means no automatic sleep.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_native_health_config(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,
    keepalive_seconds:u32,dead_seconds:u32,dormant_seconds:u32,
)->i32{
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len,keepalive_seconds,dead_seconds,dormant_seconds);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let policy=crate::v4_native_health::HealthPolicy::new(
            u64::from(keepalive_seconds)*1_000_000_000,
            u64::from(dead_seconds)*1_000_000_000,
            (dormant_seconds>0).then_some(u64::from(dormant_seconds)*1_000_000_000));
        let Some(policy)=policy else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch)||
            e.workers.is_some()||!public_normal_carrier_ready(&e,false,false)||
            e.tun_sink.is_none(){return BAD_STAGE}
        e.native_health_policy=policy;
        OK
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_native_health_effective(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,out:*mut u32,count:usize,
)->i32{
    if out.is_null()||count!=3{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch)||!public_normal_carrier_ready(&e,false,true)||
            e.tun_sink.is_none(){return BAD_STAGE}
        let p=e.native_health.as_ref().map_or(e.native_health_policy,|clock|clock.policy());
        unsafe{
            out.add(0).write((p.interval_ns()/1_000_000_000) as u32);
            out.add(1).write((p.dead_ns()/1_000_000_000) as u32);
            out.add(2).write(p.dormant_ns().map_or(0,|v|(v/1_000_000_000) as u32));
        }
        OK
    }
}

#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_native_health_range_config(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,
    min_seconds:u32,max_seconds:u32,dead_seconds:u32,dormant_seconds:u32,
)->i32{
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len,min_seconds,max_seconds,dead_seconds,dormant_seconds);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let policy=crate::v4_native_health::HealthPolicy::with_range(
            u64::from(min_seconds)*1_000_000_000,
            u64::from(max_seconds)*1_000_000_000,
            u64::from(dead_seconds)*1_000_000_000,
            (dormant_seconds>0).then_some(u64::from(dormant_seconds)*1_000_000_000));
        let Some(policy)=policy else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch)||
            e.workers.is_some()||!public_normal_carrier_ready(&e,false,false)||
            e.tun_sink.is_none(){return BAD_STAGE}
        e.native_health_policy=policy;
        OK
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_native_health_range_effective(
    h:u64,epoch_ptr:*const u8,epoch_len:usize,out:*mut u32,count:usize,
)->i32{
    if out.is_null()||count!=4{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(h,epoch_ptr,epoch_len);BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(epoch)=verified_normal_off_epoch(epoch_ptr,epoch_len)else{return INVALID};
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if !verified_normal_off_owner(&e,&epoch)||!public_normal_carrier_ready(&e,false,true)||
            e.tun_sink.is_none(){return BAD_STAGE}
        let p=e.native_health.as_ref().map_or(e.native_health_policy,|clock|clock.policy());
        let (min,max)=p.range_ns();
        unsafe{
            out.add(0).write((min/1_000_000_000) as u32);
            out.add(1).write((max/1_000_000_000) as u32);
            out.add(2).write((p.dead_ns()/1_000_000_000) as u32);
            out.add(3).write(p.dormant_ns().map_or(0,|v|(v/1_000_000_000) as u32));
        }
        OK
    }
}

// Policy is set on a committed original TLS session after actual M4 driver
// binding, before arming feedback and starting threads. Never touch FEC
// source/parity, first-send M2 quality, authenticated ACK or keepalive.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_set_public_outer_repair(
    h:u64,enabled:u32
)->i32{
    if enabled>1{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE||e.workers.is_some()||
            e.original_public_feedback_armed||
            !public_normal_carrier_ready(&e,false,false)||e.tun_sink.is_none(){return BAD_STAGE}
        e.outer_repair_enabled=enabled==1;
        OK
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_read_public_outer_repair(
    h:u64,out:*mut u32
)->i32{
    if out.is_null(){return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE{return BAD_STAGE}
        unsafe{out.write(u32::from(e.outer_repair_enabled))};
        OK
    }
}


// Compare the finite late control's intent against the original protected
// Detach, not a caller-selected scope or the advancing M4 transmit sequence.
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
pub(crate) fn validate_virtual_late_scope(handle:u64,t:wbd_platform::virtual_lan::LateAckTemplate)->Result<(),i32>{
    let cell=session(handle).map_err(|_|UNKNOWN)?;
    let e=cell.lock().map_err(|_|BAD_STAGE)?;
    if e.phase!=PH_ACTIVE||e.server_side||e.flow.is_ipv6()||e.workers.is_some()
        ||e.raw_rx.is_some()||e.raw_tx.is_some()||e.pending_virtual_normal.is_some(){return Err(BAD_STAGE)}
    #[cfg(feature="fec2_product_record")]
    if e.game_joined||e.auto_low_rate_mode||e.fixed_pending.is_some()||e.fixed_applied.is_some(){return Err(BAD_STAGE)}
    if e.owner.exact_virtual_detached_tx_boundary()!=Some(t.seq32)||e.rx_boundary!=t.ack32
        ||e.flow.client_ip!=t.src||e.flow.server_ip!=t.dst
        ||e.flow.client_port!=t.src_port||e.flow.server_port!=t.dst_port{return Err(INVALID)}
    Ok(())
}

// Private Rust ownership handoff only. No public FFI or alternate auth
// source. A later genuine H3437 cold owner passes the same binding after
// original protected commit; until virtual TX and inner TUN dispatch are
// connected, start_loop refuses this pending experimental carrier.
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
pub(crate) fn attach_virtual_normal_binding(handle:u64,binding:wbd_platform::virtual_lan::VirtualCarrierBinding)
    ->Result<(),(i32,wbd_platform::virtual_lan::VirtualCarrierBinding)>{
    let Ok(cell)=session(handle)else{return Err((UNKNOWN,binding))};
    let Ok(mut e)=cell.lock()else{return Err((BAD_STAGE,binding))};
    if e.phase!=PH_ACTIVE||e.workers.is_some()||e.raw_rx.is_some()||e.raw_tx.is_some()
        ||e.pending_virtual_normal.is_some()||e.server_side||e.flow.is_ipv6(){
        return Err((BAD_STAGE,binding))
    }
    #[cfg(feature="fec2_product_record")]
    if e.game_joined||e.auto_low_rate_mode||e.fixed_pending.is_some()||e.fixed_applied.is_some(){return Err((BAD_STAGE,binding))}
    let budget=match e.owner.observe_virtual_normal_off_budget(binding.proof(),e.flow){
        Ok(b)=>b,Err(_)=>return Err((INVALID,binding)),
    };
    e.pending_virtual_normal=Some(PendingVirtualNormal{binding,budget});Ok(())
}

// The same non-_test Go-verified owner now owns BOTH actual M4 device
// handles. No shadow/test engine, no alternate AEAD/PN or delivery route.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn attach_raw(handle:u64,ifindex:u32,ifname:&str)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.raw_rx.is_some(){return BAD_STAGE}
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if e.pending_virtual_normal.is_some()||e.virtual_worker_slots.is_some(){return BAD_STAGE}
    // The original Go TLS-verified and frozen owner flow scopes this raw
    // socket in kernel BPF; all AEAD/PN checks remain on the Rust receiver.
    let Ok(driver)=e.flow.open_rx(ifname,ifindex,(handle>>32) as u32,e.server_side)
        else{return INVALID};
    e.raw_rx=Some(Arc::new(driver));
    e.raw_ifname=Some(ifname.to_owned());OK
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
// PLAN028: bind the original Go protected and credential-checked /32 before
// any native M4 worker writes an inner IPv4 datagram to the server TUN.
// This C call is package-private original-Go VERIFIED cold control,
// not a public IP setter. Server uses it as inbound source ownership;
// client uses its verified OS-installed /32 as default M1 TUN authority.
#[cfg(any(target_os="linux",target_os="android"))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_bind_authenticated_client_ipv4(
    handle:u64,ip:*const u8,len:usize
)->i32{
    if ip.is_null()||len!=4{return INVALID}
    let bytes=unsafe{std::slice::from_raw_parts(ip,4)};
    let mut expected=[0u8;4];
    expected.copy_from_slice(bytes);
    if expected==[0;4]||expected[0]==0||expected[0]>=224{return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    // Original-Go verified server lease fences inbound client source;
    // original-Go verified client lease authorizes the process-level
    // default TUN reader after that address was installed/read back.
    // Manual-IP/product callers never reach this protected cold binding.
    if e.phase!=PH_ACTIVE||
       e.workers.is_some()||e.client_lease_ipv4.is_some(){return BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    if e.game_joined{
        return BAD_STAGE
    }
    e.client_lease_ipv4=Some(expected);
    OK
}
fn attach_tun(handle:u64,fd:i32,name:&str)->i32{
    if fd<3{return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.tun_sink.is_some(){return BAD_STAGE}
    // Borrow only for dup(): Rust owns its duplicate, Go owns original FD.
    let Ok(dup)=unsafe{BorrowedFd::borrow_raw(fd)}.try_clone_to_owned()
    else{return INVALID};
    let Ok(tun)=ScopedTunSink::from_owned_fd(dup,(handle>>32) as u32,name)
    else{return INVALID};
    e.tun_sink=Some(Arc::new(tun));OK
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn raw_to_tun(handle:u64)->Result<(u32,u32),i32>{
    let cell=session(handle)?;
    let mut guard=cell.lock().map_err(|_|BAD_STAGE)?;
    let e:&mut Entry=&mut guard;
    if e.phase!=PH_ACTIVE||e.workers.is_some(){return Err(BAD_STAGE)}
    let raw=e.raw_rx.as_ref().ok_or(BAD_STAGE)?;
    let tun=e.tun_sink.as_ref().ok_or(BAD_STAGE)?;
    let f=e.flow;
    let tuple=Ipv4Tuple{
        src_ip:&f.client_ip,dst_ip:&f.server_ip,
        src_port:f.client_port,dst_port:f.server_port,
    };
    let slab=e.arena.allocate().map_err(|_|FULL)?;
    e.owner.receive_scoped_raw_into_owner(
        raw,slab,tuple,PacketPersona::Legacy,
        u64::from(e.rx_boundary),MonoNs(0),
    ).map_err(|_|INVALID)?;
    let normal=e.normal.as_mut().ok_or(BAD_STAGE)?;
    let (returned,report,delivered,failed)=e.owner.drain_normal_off_to_tun(
        normal,tun,MonoNs(0),Vec::with_capacity(32),
    ).map_err(|_|BAD_STAGE)?;
    drop(returned);
    e.arena.drain_returns();
    // A valid authenticated fragment is deliberately NOT a business packet.
    // Keep the M3 reassembly slot for the next raw record; pending must never
    // write a partial IP datagram to TUN or be counted as a failed delivery.
    if report.authenticated.link_ready!=1 || failed!=0 || report.malformed!=0
        || report.discarded!=0{return Err(INVALID)}
    if report.completed==1 && delivered==1 && report.pending==0{
        return Ok((delivered,failed))
    }
    if report.pending==1 && report.completed==0 && delivered==0{
        return Ok((0,0))
    }
    Err(INVALID)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_attach_raw_rx(h:u64,ifindex:u32)->i32{
    // Existing exact-source developer ABI retained unchanged.
    attach_raw(h,ifindex,"lo")
}
/// Real product interface is bound ONCE to the same credential-verified Go
/// generation. M4 opens the real kernel socket and checks ifname+ifindex.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_attach_raw_rx_on_interface(
    h:u64,ifindex:u32,name:*const u8,len:usize
)->i32{
    if name.is_null()||len==0||len>15{return INVALID}
    let bytes=unsafe{std::slice::from_raw_parts(name,len)};
    let Ok(ifname)=std::str::from_utf8(bytes)else{return INVALID};
    attach_raw(h,ifindex,ifname)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_attach_tun(
    h:u64,fd:i32,name:*const u8,len:usize
)->i32{
    if name.is_null()||len==0||len>15{return INVALID}
    let raw=unsafe{std::slice::from_raw_parts(name,len)};
    let Ok(name)=std::str::from_utf8(raw)else{return INVALID};
    attach_tun(h,fd,name)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_raw_to_tun(
    h:u64,out_ok:*mut u32,out_failed:*mut u32
)->i32{
    if out_ok.is_null()||out_failed.is_null(){return INVALID}
    match raw_to_tun(h){
        Ok((ok,failed))=>{unsafe{out_ok.write(ok);out_failed.write(failed)};OK}
        Err(e)=>e,
    }
}


/// Reverse app path using SAME protected generation, non-_test normal Rust
/// LINK AEAD/PN, and real Linux M4 ScopedTunSink/ScopedRawIpv4Tx objects.
/// One trusted Go session tuple and original Tx boundary; never resynthesize
/// keys/seq/PN in the FFI or in Go. Driver is retained through Stop.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn tun_to_raw(handle:u64,ifindex:u32)->Result<(u64,u32,u32,u32),i32>{
    let cell=session(handle)?;
    let mut guard=cell.lock().map_err(|_|BAD_STAGE)?;
    let e:&mut Entry=&mut guard;
    if e.phase!=PH_ACTIVE||e.workers.is_some(){return Err(BAD_STAGE)}
    let ifname=e.raw_ifname.clone().ok_or(BAD_STAGE)?;
    let tun=e.tun_sink.as_ref().ok_or(BAD_STAGE)?;
    let flow=e.flow;
    let server=e.server_side;
    if e.raw_tx.is_none(){
        let driver=ScopedRawIpv4Tx::open(&ifname,ifindex,(handle>>32) as u32)
            .map_err(|_|INVALID)?;
        let observed=wbd_platform::linux_packet_preflight::observe_interface_mtu(
            &ifname,ifindex).map_err(|_|INVALID)?;
        e.raw_tx_lease_mtu=observed.kernel_mtu;
        e.raw_tx=Some(Arc::new(driver));
    }
    let route=e.owner.observe_linux_normal_off_route_budget(
        &ifname,ifindex,Ipv4Addr::from(
            if server{flow.client_ip}else{flow.server_ip}
        )
    ).map_err(|_|INVALID)?;
    let slab=e.arena.allocate().map_err(|_|FULL)?;
    let (pn,seq,_wire_len,app_len)=e.owner.seal_tun_ipv4_normal_off(
        tun,slab,&route,15,MonoNs(0)
    ).map_err(|_|INVALID)?;
    let raw=e.raw_tx.as_ref().ok_or(BAD_STAGE)?;
    let tuple=if server{Ipv4Tuple{
        src_ip:&flow.server_ip,dst_ip:&flow.client_ip,
        src_port:flow.server_port,dst_port:flow.client_port,
    }}else{Ipv4Tuple{
        src_ip:&flow.client_ip,dst_ip:&flow.server_ip,
        src_port:flow.client_port,dst_port:flow.server_port,
    }};
    let presentation=Presentation{
        ack32:1,advertised_window:65_535,ip_id:43,
        persona:PacketPersona::Legacy,
    };
    let full=e.owner.submit_scoped_raw_tx(raw,tuple,presentation,MonoNs(0))
        .map_err(|_|BAD_STAGE)?;
    e.arena.drain_returns();
    Ok((pn,seq,u32::try_from(full).map_err(|_|INVALID)?,
        u32::try_from(app_len).map_err(|_|INVALID)?))
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_tun_to_raw(
    handle:u64,ifindex:u32,pn:*mut u64,seq:*mut u32,
    packet_len:*mut u32,app_len:*mut u32,
)->i32{
    if pn.is_null()||seq.is_null()||packet_len.is_null()||
        app_len.is_null(){return INVALID}
    match tun_to_raw(handle,ifindex){
        Ok((p,s,wire,app))=>{
            unsafe{pn.write(p);seq.write(s);
                packet_len.write(wire);app_len.write(app)};
            OK
        }
        Err(e)=>e,
    }
}


// Development-only perpetual owner processing, never a parallel crypto
// implementation. Two independent Rust kernel-readiness threads; Go app
// sender and receiver do not call per-packet RX/TX helpers. The READY poll
// is outside the shared registry lock. Subsequent owner admission, AEAD/PN,
// Normal/off and kernel driver send use the exact existing Rust functions.
// Unrelated raw TCP is discarded by M4; RX's actual mutable opener/PN,
// reassembly and arena belong to RX alone after Go Detach, not Entry.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[repr(C)]
struct PollFd {fd:c_int,events:i16,revents:i16}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
unsafe extern "C" {fn poll(fds:*mut PollFd,count:usize,timeout:c_int)->c_int;}
#[cfg(feature="fec2_product_record")]
unsafe extern "C" {
    fn ppoll(fds:*mut PollFd,count:usize,timeout:*const ClockTimespec,
        sigmask:*const core::ffi::c_void)->c_int;
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct LoopCounts {
    rx:AtomicU64,tx:AtomicU64,rx_error:AtomicU64,tx_error:AtomicU64,
    // A local driver partial/NotSent is NOT an authenticated peer death.
    // Only the native HealthClock 90s terminal decision sets this bit.
    authenticated_peer_dead:AtomicBool,
    #[cfg(feature="fec2_product_record")]
    h3285_health_tx:[AtomicU64;3], // definite copied, failed, actual zero credit
    #[cfg(feature="fec2_product_record")]
    h3285_health_rx:[AtomicU64;2], // authenticated Health hint, peer retire
    tx_dropped:AtomicU64,tx_uncertain:AtomicU64,tx_backpressure:AtomicU64,
    route_refresh:AtomicU64,
    rx_thread_cpu_ns:AtomicU64,tx_thread_cpu_ns:AtomicU64,
    #[cfg(feature="fec2_product_record")]
    outer_presentation_ack:AtomicU32,
    #[cfg(feature="fec2_product_record")]
    fec_rx:[AtomicU64;11],
    #[cfg(feature="fec2_product_record")]
    fec_rx_ip:[AtomicU64;8],
    // Genuine M1 TUN intake: read IPv4, small owner loan, owner
    // NoCapacity, jumbo, rejected. No packet contents or endpoint logs.
    #[cfg(feature="fec2_product_record")]
    fec_m1_ingress:[AtomicU64;5],
    // Original feature7 post-TUN-loan Fixed stage outcomes: attempted,
    // first_copy_queued, owner_not_ready, stage_error, over_budget,
    // mode_skipped. Only per-session numeric counters, not packet data.
    #[cfg(feature="fec2_product_record")]
    fec_m1_stage:[AtomicU64;6],
    // RX chain aggregates (normal/off) updated per <=32-record kernel batch:
    // observed, tuple, unique, lagged_unique, LINK complete, TUN delivery,
    // pending, malformed, discarded, TUN failed, replay duplicate,
    // replay retired, AEAD/record invalid. No packet identifiers leave owner.
    #[cfg(feature="fec2_product_record")]
    rx_chain:[AtomicU64;16],
    // Real TUN IPv4 ingress classifications and successful immutable
    // Normal/off source staging, batched once per worker turn.
    // UDP,TCP,other,rejected,postread_arena_failed,staged_UDP,
    // staged_TCP,pre_read_deferred (NOT consumed or dropped).
    #[cfg(feature="fec2_product_record")]
    tx_chain:[AtomicU64;8],
    // M0 developer-only deterministic barrier between 32-slot real kernel
    // turns. Never compiled into ordinary FEC2-OFF production builds.
    #[cfg(feature="m0_v4_probe")]
    debug_pause_jumbo:AtomicBool,
    #[cfg(feature="m0_v4_probe")]
    debug_jumbo_paused:AtomicBool,
}
// H3303 cold aggregate only: reuse the already accumulated owner counters.
// Explicit "1" enables; unset, "0", any other value are inactive.
pub(crate) fn h3303_diag_requested(value:Option<&std::ffi::OsStr>)->bool{
    value==Some(std::ffi::OsStr::new("1"))
}
#[cfg(feature="fec2_product_record")]
fn h3303_normal_rx_fields(chain:[u64;16],fec:[u64;11],ip:[u64;8])->String{
    use std::fmt::Write;
    let mut s=String::new();
    for (name,value) in [
        (["kernel_observed","tuple_candidate","normal_unique","normal_late_unique",
          "normal_completed","tun_delivered","pending","normal_malformed",
          "normal_discarded","failed","open_duplicate","open_retired",
          "open_invalid","normal_udp_delivered","normal_tcp_delivered","normal_other_delivered"].as_slice(),chain.as_slice()),
        (["source_seen","source_accepted","parity_seen","parity_accepted",
          "systematic_candidate","recovered_candidate","systematic_tun","recovered_tun",
          "tun_failed","decoder_rejected","admission_disabled"].as_slice(),fec.as_slice()),
        (["tun_sys_udp","tun_rec_udp","tun_sys_tcp","tun_rec_tcp","tun_other_ip",
          "tun_tcp_ack_only","tun_tcp_data","tun_tcp_other"].as_slice(),ip.as_slice()),
    ].into_iter().flat_map(|(names,values)|names.iter().zip(values)){
        let _=write!(&mut s," {}={}",name,value);
    }
    s
}
#[cfg(all(test,feature="fec2_product_record"))]
#[test]
fn h3303_normal_rx_stop_fields_and_explicit_gate(){
    assert!(!h3303_diag_requested(None));
    for bad in ["0","true","01",""]{
        assert!(!h3303_diag_requested(Some(std::ffi::OsStr::new(bad))));
    }
    assert!(h3303_diag_requested(Some(std::ffi::OsStr::new("1"))));
    let fields=h3303_normal_rx_fields(std::array::from_fn(|i|i as u64),
        std::array::from_fn(|i|16+i as u64),std::array::from_fn(|i|27+i as u64));
    assert_eq!(fields.split_whitespace().count(),35);
    assert!(fields.contains(" kernel_observed=0 tuple_candidate=1 "));
    assert!(fields.contains(" open_invalid=12 normal_udp_delivered=13 "));
    assert!(fields.contains(" source_seen=16 source_accepted=17 parity_seen=18 parity_accepted=19 "));
    assert!(fields.contains(" systematic_candidate=20 recovered_candidate=21 "));
    assert!(fields.contains(" admission_disabled=26 tun_sys_udp=27 "));
    assert!(fields.ends_with(" tun_tcp_ack_only=32 tun_tcp_data=33 tun_tcp_other=34"));
}
// Small packet storage recycles after the original per-generation M1 loan
// has copied it. A full recycler drops the buffer; it never waits on TX.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) struct SharedTunPacket{
    bytes:Vec<u8>,
    recycle:std::sync::mpsc::SyncSender<Vec<u8>>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl SharedTunPacket{
    fn len(&self)->usize{self.bytes.len()}
    pub(crate) fn as_slice(&self)->&[u8]{&self.bytes}
    fn into_vec(mut self)->Vec<u8>{std::mem::take(&mut self.bytes)}
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl Drop for SharedTunPacket{
    fn drop(&mut self){
        let mut bytes=std::mem::take(&mut self.bytes);
        if bytes.capacity()==0||bytes.capacity()>4096{return}
        bytes.clear();
        let _=self.recycle.try_send(bytes);
    }
}
// One bounded per-product Normal/off ingress. No AEAD/PN, raw socket or
// forged TCP ACK is owned by this reader. The receiver remains sole M3/M4.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) enum OriginalTunIngress{
    Small(crate::memory::UniqueBuffer,usize),
    Jumbo(Vec<u8>),
    // One process-wide physical TUN read, routed by the protected lease /32.
    // TX converts this owned packet into ITS original per-generation M1 loan
    // before the original Normal/FEC seals it, never a second crypto path.
    Shared(SharedTunPacket),
    // Already authenticated and lease-admitted middle TCP, to the sole TX owner.
    MiddleTcp(Vec<u8>,Option<Instant>),
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta(p:&OriginalTunIngress)->WorkMeta{
    match p{
        OriginalTunIngress::MiddleTcp(bytes,_)=>WorkMeta::packet(WorkClass::Middle,bytes.len(),None),
        OriginalTunIngress::Shared(p)=>WorkMeta::source(p.as_slice()),
        OriginalTunIngress::Jumbo(bytes)=>WorkMeta::source(bytes),
        OriginalTunIngress::Small(_,n)=>WorkMeta::packet(WorkClass::Local,*n,None),
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_uplink_priority(p:&OriginalTunIngress)->WorkMeta{
    match p{
        OriginalTunIngress::Shared(p)=>WorkMeta::h3218_source(p.as_slice()),
        OriginalTunIngress::Jumbo(bytes)=>WorkMeta::h3218_source(bytes),
        _=>ingress_work_meta(p),
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_echo_ready(p:&OriginalTunIngress)->WorkMeta{
    match p{
        OriginalTunIngress::Shared(p)=>WorkMeta::h3247_source(p.as_slice()),
        OriginalTunIngress::Jumbo(bytes)=>WorkMeta::h3247_source(bytes),
        _=>ingress_work_meta(p),
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_middle_fair(p:&OriginalTunIngress)->WorkMeta{
    if let OriginalTunIngress::MiddleTcp(bytes,_)=p{
        WorkMeta::packet(WorkClass::Middle,bytes.len(),crate::v4_ingress_fair::flow_key(bytes))
    }else{ingress_work_meta(p)}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_middle_admission(p:&OriginalTunIngress)->WorkMeta{
    if let OriginalTunIngress::MiddleTcp(bytes,_)=p{WorkMeta::h3271_middle(bytes)}else{ingress_work_meta(p)}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_pressure_ip(p:&OriginalTunIngress)->Option<&[u8]>{
    // Keep the original metadata function and identity for every role,
    // including authenticated Middle and Game4 dual-class admission.
    match p{
        OriginalTunIngress::Shared(p)=>Some(p.as_slice()),
        OriginalTunIngress::Jumbo(p)=>Some(p.as_slice()),
        _=>None,
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_game_tcp_admission(p:&OriginalTunIngress)->WorkMeta{
    match p{
        OriginalTunIngress::MiddleTcp(bytes,_)=>WorkMeta::h3271_middle(bytes),
        OriginalTunIngress::Shared(p)=>WorkMeta::h3276_game_source(p.as_slice()),
        OriginalTunIngress::Jumbo(bytes)=>WorkMeta::h3276_game_source(bytes),
        _=>ingress_work_meta(p),
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_client_middle_echo(p:&OriginalTunIngress)->WorkMeta{
    if let OriginalTunIngress::MiddleTcp(bytes,_)=p{WorkMeta::h3271_middle(bytes)}else{ingress_work_meta_echo_ready(p)}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ingress_work_meta_client_middle_sparse(p:&OriginalTunIngress)->WorkMeta{
    if let OriginalTunIngress::MiddleTcp(bytes,_)=p{WorkMeta::h3271_middle(bytes)}else{ingress_work_meta_uplink_priority(p)}
}
// PLAN028 real Linux process TUN ingress: exactly ONE kernel reader in this
// process, independent of every session's duplicated Rust TUN *writer*.
// Only original-Go verified AUTO /32 owners may bind: on server route
// per destination lease, on client use ONE authenticated default M1 sender.
// This is NOT a second crypto engine, transport, scheduler or recovery stack.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Clone)]
struct SharedTunRoute{
    generation:u32,alive:Arc<AtomicBool>,send:WorkTx<OriginalTunIngress>,
    flow_fair:bool,qos_small:bool,
    native_tcp:Option<Arc<NativeTcpLogical>>,
}
impl SharedTunRoute{
    fn try_send(&self,p:OriginalTunIngress)->Result<(),TrySendError<OriginalTunIngress>>{
        self.send.try_send(p)?;
        if let Some(w)=&self.native_tcp{w.wake.signal()}
        Ok(())
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct SharedTunReader{
    generation:u32,
    tun:Arc<ScopedTunSink>,
    gso_rx_mtu:Option<usize>,
    // Reserve only on original authenticated server bind. The ONE
    // physical TUN reader is not pinned and never calls the CPU pool.
    cpu_pool:server_cpu::ServerCpuPool,
    routes:Mutex<HashMap<[u8;4],SharedTunRoute>>,
    #[cfg(target_os="linux")]
    kernel_lease_mtu:Mutex<lease_route_mtu::KernelLeaseMtu>,
    stop:Arc<AtomicBool>,
    worker:Mutex<Option<JoinHandle<()>>>,
    delivered:AtomicU64,unrouted:AtomicU64,backpressure:AtomicU64,
    queue_full_drops:AtomicU64,queue_byte_drops:AtomicU64,
    queue_age_drops:AtomicU64,retired_drops:AtomicU64,
    recycle_send:SyncSender<Vec<u8>>,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) struct SharedTunSession{
    qos_small:bool,
    router:u64,generation:u32,ip:[u8;4],authenticated_lease:[u8;4],
    // Real server single-IP budget (cold native owner), not the shared
    // device MTU or management estimate. Only published generation owns
    // the kernel /32 route.
    business_mtu:Option<u16>,
    alive:Arc<AtomicBool>,
    sender:WorkTx<OriginalTunIngress>,
    receiver:Option<WorkRx<OriginalTunIngress>>,
    native_tcp:Option<Arc<NativeTcpLogical>>,
    pub(crate) tx_cpu:Option<Arc<server_cpu::ServerCpu>>,
    // Replacement B on EITHER side keeps authenticated A's per-IP route
    // until B's genuine remote M4 readiness proof. Initial generations
    // publish directly; only exact owner Stop revokes an alive generation.
    publish_pending:bool,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
// The TCP endpoint/epoll/socket table and its existing bounded ingress have
// logical-lease lifetime, not TLS/PN/lane lifetime. Only the published TX
// generation borrows them. The mutex is used at cold take/return, never on
// an ordinary DATA/ACK turn. Both authentic RX incarnations use the same
// already-existing ingress during the original retirement grace.
pub(crate) struct NativeTxFrame{
    pub(crate) bytes:Vec<u8>,pub(crate) token:Option<AttemptToken>,
    // Provenance survives a logical Normal carrier handoff. A tokenless
    // generated TCP record is NOT a kernel TUN source.
    raw_tun:bool,pub(crate) kind:SourceKind,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl NativeTxFrame{
    pub(crate) fn plain(bytes:Vec<u8>)->Self{Self::with_kind(bytes,SourceKind::Other)}
    pub(crate) fn with_kind(bytes:Vec<u8>,kind:SourceKind)->Self{Self{bytes,token:None,raw_tun:false,kind}}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl std::ops::Deref for NativeTxFrame{
    type Target=[u8];
    fn deref(&self)->&[u8]{&self.bytes}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) struct NativeTcpRun{
    pub(crate) owner:NativeTcpOwner,
    pub(crate) ingress:WorkRx<OriginalTunIngress>,
    pub(crate) middle_ingress:Option<WorkRx<OriginalTunIngress>>,
    pub(crate) output:VecDeque<NativeTxFrame>,
    pub(crate) ready:NativeTcpOutput,
    pub(crate) wakeup:Option<OriginalTunIngress>,
    pub(crate) deferred:Option<SharedTunPacket>,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) struct NativeTcpLogical{
    epoch:[u8;16],first_generation:u32,carrier:&'static str,tokenized:bool,
    active:AtomicU32,failed:AtomicBool,
    pub(crate) wake:Arc<NativeTcpWake>,
    pub(crate) sender:WorkTx<OriginalTunIngress>,
    pub(crate) middle_sender:Option<WorkTx<OriginalTunIngress>>,
    state:Mutex<Option<NativeTcpRun>>,
    // Same authenticated logical owner owns these across overlapping
    // crypto/carrier generations. Only actual Retx and marked RX lock.
    pair_tx:Mutex<PairTx>,pair_rx:Mutex<PairRx>,pair_observing:AtomicBool,
    pair_private:crate::v4_rust_tcp::private_peer::PrivatePeerTcp,pair_server:bool,
    pub(crate) wire_ledger:Option<Arc<wbd_platform::linux_raw_carrier::ScopedWireLedger>>,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Debug,Clone,Copy,Eq,PartialEq)]
pub(crate) enum NativeMiddleOffer{Accepted,Suppressed,Full,Closed}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3302_offer_middle(sender:&WorkTx<OriginalTunIngress>,pairs:&Mutex<PairRx>,
    private:crate::v4_rust_tcp::private_peer::PrivatePeerTcp,server:bool,
    mut bytes:Vec<u8>,at:Option<Instant>)->NativeMiddleOffer{
    let offer=|bytes|match sender.try_send(OriginalTunIngress::MiddleTcp(bytes,at)){
        Ok(())=>NativeMiddleOffer::Accepted,
        Err(TrySendError::Full(_))=>NativeMiddleOffer::Full,
        Err(TrySendError::Disconnected(_))=>NativeMiddleOffer::Closed,
    };
    if pair_tagged(&bytes)&&!private.pair_passthrough(&bytes,server){
        // One shared lock across Game lanes and same-owner rekey RX. The
        // queue result and committed pair identity cannot interleave.
        let mut pairs=pairs.lock().unwrap();
        if let Some(key)=pairs.decode(&mut bytes){
            let now=Instant::now();
            if pairs.seen(key,now){return NativeMiddleOffer::Suppressed}
            let result=offer(bytes);
            if result==NativeMiddleOffer::Accepted{pairs.commit(key,now);}
            else{pairs.reject();}
            return result
        }
    }
    offer(bytes)
}
#[cfg(all(test,any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[test]
fn h3302_middle_pair_real_mailbox_rejection_then_race(){
    use crate::v4_rust_tcp::delayed_retrans::pair_test_packet;
    let original=pair_test_packet(b"exact middle payload");
    let mut tx=PairTx::new();
    let mut marked=original.clone();
    assert!(tx.mark(&mut marked));
    let (sender,receiver)=work_mailbox::fifo(1);
    let pairs=Mutex::new(PairRx::new());
    let private=crate::v4_rust_tcp::private_peer::PrivatePeerTcp::default();
    assert!(sender.try_send(OriginalTunIngress::MiddleTcp(original.clone(),None)).is_ok());
    // Attempt refused before enqueue: not committed as pair delivery.
    assert_eq!(h3302_offer_middle(&sender,&pairs,private,true,marked.clone(),None),NativeMiddleOffer::Full);
    assert!(receiver.try_recv().is_ok());
    // Two concurrent Game lanes on the same native inbox. The first
    // accepted copy restores the exact original TCP/IP bytes; the second
    // consumes no slot even though the actual queue is now full.
    let results=std::thread::scope(|threads|{
        let a=threads.spawn(||h3302_offer_middle(&sender,&pairs,private,true,marked.clone(),None));
        let b=threads.spawn(||h3302_offer_middle(&sender,&pairs,private,true,marked.clone(),None));
        [a.join().unwrap(),b.join().unwrap()]
    });
    assert!(results.contains(&NativeMiddleOffer::Accepted));
    assert!(results.contains(&NativeMiddleOffer::Suppressed));
    let Ok(OriginalTunIngress::MiddleTcp(frame,_))=receiver.try_recv()else{panic!("actual mailbox missing pair")};
    assert_eq!(frame,original);
    assert!(receiver.try_recv().is_err());
    let mut independent=original.clone();
    assert!(tx.mark(&mut independent));
    assert_ne!(independent,marked);
    assert_eq!(h3302_offer_middle(&sender,&pairs,private,true,independent,None),NativeMiddleOffer::Accepted);
    let Ok(OriginalTunIngress::MiddleTcp(frame,_))=receiver.try_recv()else{panic!("independent retrans missing")};
    assert_eq!(frame,original);
    assert!(receiver.try_recv().is_err());
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl NativeTcpLogical{
    // Cold selector/peer-request transition only; exact zero-copy Stop proof.
    pub(crate) fn observe_pair_sender(&self){self.pair_observing.store(true,Ordering::Relaxed);}
    pub(crate) fn mark_pair_retrans(&self,ip:&mut [u8])->bool{
        !self.pair_private.pair_passthrough(ip,!self.pair_server)&&
            self.pair_tx.lock().unwrap().mark(ip)
    }
    pub(crate) fn offer_middle(&self,bytes:Vec<u8>,at:Option<Instant>)->NativeMiddleOffer{
        h3302_offer_middle(self.middle_sender.as_ref().unwrap_or(&self.sender),&self.pair_rx,
            self.pair_private,self.pair_server,bytes,at)
    }
    pub(crate) fn is_active(&self,generation:u32)->bool{
        !self.failed.load(Ordering::Acquire)&&self.active.load(Ordering::Acquire)==generation
    }
    fn failed(&self)->bool{self.failed.load(Ordering::Acquire)}
    fn activate(&self,generation:u32){
        if !self.failed(){self.active.store(generation,Ordering::Release);}
        if self.failed(){self.active.store(0,Ordering::Release);}
        self.wake.signal();
    }
    fn abort(&self){
        self.failed.store(true,Ordering::Release);self.active.store(0,Ordering::Release);
        self.state.lock().unwrap().take();self.wake.signal();
    }
    fn retire(&self,generation:u32){
        let _=self.active.compare_exchange(generation,0,Ordering::AcqRel,Ordering::Acquire);
        self.wake.signal();
    }
    pub(crate) fn take(&self,generation:u32,mtu:u16)->Option<NativeTcpRun>{
        if !self.is_active(generation){return None}
        let mut slot=self.state.lock().unwrap();
        if !self.is_active(generation){return None}
        let mut run=slot.take()?;
        // Attach may occur while A still owns the route. Only the generation
        // that is already published can set the budget for its new TCP flows.
        if let Some(previous)=run.owner.set_new_flow_mtu(mtu){
            eprintln!("WBD_DUAL_RUST_TCP_NEW_FLOW_MTU generation={} from={} to={}",generation,previous,mtu);
        }
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_TAKE logical_generation={} generation={}",self.first_generation,generation);
        Some(run)
    }
    pub(crate) fn put(&self,generation:u32,run:NativeTcpRun){
        let mut slot=self.state.lock().unwrap();
        if self.failed(){return}
        assert!(slot.is_none());
        *slot=Some(run);
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_RELEASE logical_generation={} generation={}",self.first_generation,generation);
        drop(slot);
        self.wake.signal();
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl Drop for NativeTcpLogical{
    fn drop(&mut self){
        // Last route/session/worker reference: exact logical Stop, not a
        // candidate rejection or retiring physical incarnation.
        self.state.get_mut().unwrap().take();
        if let Some(ledger)=&self.wire_ledger{ledger.report(self.carrier,self.first_generation);}
        let explicit=matches!(std::env::var_os("WBD_H3299_DELAYED_MIDDLE_RETRANS").as_deref(),Some(v)
            if v==std::ffi::OsStr::new("0")||v==std::ffi::OsStr::new("1"));
        let role=if self.pair_server{"server"}else{"client"};
        let tx=self.pair_tx.get_mut().unwrap();
        let observe=explicit||self.pair_observing.load(Ordering::Relaxed);
        if observe||tx.has_activity(){tx.report_for(self.carrier,role,u64::from(self.first_generation));}
        let rx=self.pair_rx.get_mut().unwrap();
        if observe||rx.has_activity(){rx.report_for(self.carrier,role,u64::from(self.first_generation));}
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_STOP generation={} flows_and_sockets_dropped=1 carrier={}",self.first_generation,self.carrier);
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3296_fair_admission_requested(linux:bool,server:bool,qos_small:bool,value:Option<&std::ffi::OsStr>)->bool{
    // Selected for ordinary Linux shared sources and Android native clients.
    // Explicit one remains the native experiment override.
    !qos_small&&value.map_or((linux||!server),|v|v==std::ffi::OsStr::new("1"))
}
#[cfg(all(test,any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[test]
fn h3296_fair_admission_selected_scope_and_override(){
    for linux in [false,true]{for server in [false,true]{for qos_small in [false,true]{
        assert_eq!(h3296_fair_admission_requested(linux,server,qos_small,None),(linux||!server)&&!qos_small);
        assert_eq!(h3296_fair_admission_requested(linux,server,qos_small,Some(std::ffi::OsStr::new("1"))),!qos_small);
        for value in ["0","false","off","","invalid"]{
            assert!(!h3296_fair_admission_requested(linux,server,qos_small,Some(std::ffi::OsStr::new(value))));
        }
    }}}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3297_fair_elastic_service_requested(linux:bool,server:bool,normal:bool,qos_small:bool,fair_admission:bool,value:Option<&std::ffi::OsStr>)->bool{
    // Keep the measured ordinary Linux Normal server default. Explicit one
    // permits native Linux/Android Normal owners on either endpoint for
    // independent uplink qualification; A and ordinary QoS remain mandatory.
    normal&&!qos_small&&fair_admission&&value.map_or(linux&&server,|v|v==std::ffi::OsStr::new("1"))
}
#[cfg(all(test,any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[test]
fn h3297_fair_elastic_service_selected_scope_and_override(){
    for linux in [false,true]{for server in [false,true]{for normal in [false,true]{for qos_small in [false,true]{for fair_admission in [false,true]{
        let eligible=normal&&!qos_small&&fair_admission;
        assert_eq!(h3297_fair_elastic_service_requested(linux,server,normal,qos_small,fair_admission,None),linux&&server&&eligible);
        assert_eq!(h3297_fair_elastic_service_requested(linux,server,normal,qos_small,fair_admission,Some(std::ffi::OsStr::new("1"))),eligible);
        for value in ["0","false","off","","invalid"]{
            assert!(!h3297_fair_elastic_service_requested(linux,server,normal,qos_small,fair_admission,Some(std::ffi::OsStr::new(value))));
        }
    }}}}}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl SharedTunSession{
    pub(crate) fn attach_native_tcp(&mut self,server:bool,epoch:[u8;16],mtu:u16,carrier:&'static str,qos_carrier:&'static str)
        ->Result<Arc<NativeTcpLogical>,i32>{
        let router=shared_tun_reader(self.router)?;
        let existing=router.routes.lock().map_err(|_|BAD_STAGE)?
            .get(&self.ip).and_then(|r|r.native_tcp.clone())
            .filter(|tcp|tcp.epoch==epoch);
        let inherited=existing.is_some();
        let logical=if let Some(tcp)=existing{
            if tcp.failed()||(tcp.tokenized&&(carrier!="normal"||usize::from(mtu)>M0_SMALL_ARENA_PAYLOAD)){return Err(BAD_STAGE)}
            // Authenticated same epoch and existing protected lease route.
            // No new business owner, receiver or socket on a lane candidate.
            if let Some(rx)=self.receiver.as_ref(){self.sender.bulk_pressure_discard_cold(rx);}
            self.sender=tcp.sender.clone();
            self.receiver.take();
            eprintln!("WBD_DUAL_RUST_TCP_OWNER_ATTACH logical_generation={} generation={} server={} mtu={} carrier={}",tcp.first_generation,self.generation,server,mtu,carrier);
            tcp
        }else{
            // Actual authenticated fresh logical owner only. An inherited
            // owner keeps its existing admission policy until retirement.
            if h3296_fair_admission_requested(cfg!(target_os="linux"),server,self.qos_small,std::env::var_os("WBD_H3296_FAIR_ADMISSION").as_deref())&&
                !h2836_split_ingress()&&
                !["WBD_H3174_SHARDS","WBD_H3180_FLOW_FAIR","WBD_H3218_UPLINK_PRIORITY","WBD_M0_ARCH_L1","WBD_M0_ARCH_L3","WBD_H3239_LOCAL_RELAY_READY","WBD_H3240_TUN_RX_GSO"]
                    .iter().any(|key|std::env::var_os(key).as_deref()==Some(std::ffi::OsStr::new("1"))){
                let rx=self.receiver.as_ref().ok_or(BAD_STAGE)?;
                if let Some((tx,rx))=self.sender.h3296_fair_admission_cold(rx,ingress_work_pressure_ip).map_err(|_|BAD_STAGE)?{
                    self.sender=tx;self.receiver=Some(rx);
                    eprintln!("H3296_FAIR_ADMISSION_START carrier={} role={} generation={}",qos_carrier,if server{"server"}else{"client"},self.generation);
                }
            }
            if h3297_fair_elastic_service_requested(cfg!(target_os="linux"),server,carrier=="normal",self.qos_small,
                self.sender.h3296_fair_admission_enabled(),std::env::var_os("WBD_H3297_FAIR_ELASTIC_SERVICE").as_deref()){
                let rx=self.receiver.as_ref().ok_or(BAD_STAGE)?;
                if self.sender.h3297_enable_service_cold(rx).map_err(|_|BAD_STAGE)?{
                    eprintln!("H3297_FAIR_ELASTIC_SERVICE_START carrier=normal role={} generation={}",if server{"server"}else{"client"},self.generation);
                }
            }
            let wake=NativeTcpWake::new().map_err(|_|INVALID)?;
            let mut owner=NativeTcpOwner::new(server,mtu,mtu,Arc::clone(&wake)).map_err(|_|INVALID)?;
            if carrier=="normal"{owner.enable_normal_shards_if_configured().map_err(|_|INVALID)?;}
            let tokenized=server&&carrier=="normal"&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3178_M4_TOKEN").as_deref()==Some(std::ffi::OsStr::new("1"));
            if tokenized{
                if usize::from(mtu)>M0_SMALL_ARENA_PAYLOAD||std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()==Some(std::ffi::OsStr::new("0"))||std::env::var_os("WBD_M0_NATIVE_M4_CLOCK").as_deref()==Some(std::ffi::OsStr::new("0")){return Err(INVALID)}
                owner.enable_attempt_tokens(epoch);
            }
            owner.bind_private_peer(self.authenticated_lease);
            let ingress=self.receiver.take().ok_or(BAD_STAGE)?;
            // Same total admission capacity, two existing producers. Lab only.
            let (middle_sender,middle_ingress)=if carrier=="normal"&&h2836_split_ingress(){
                let (tx,rx)=work_mailbox::fifo(h2836_native_inbox_slots()/2);
                (Some(tx),Some(rx))
            }else{(None,None)};
            if carrier=="normal"&&cfg!(feature="m0_v4_probe"){
                let active=middle_sender.is_some();
                let slots=h2836_native_inbox_slots();
                eprintln!("WBD_M0_H2836_SPLIT active={} local_slots={} middle_slots={}",u8::from(active),if active{slots/2}else{slots},if active{slots/2}else{0});
            }
            eprintln!("WBD_DUAL_RUST_TCP_OWNER_START generation={} server={} mtu={} carrier={}",self.generation,server,mtu,carrier);
            Arc::new(NativeTcpLogical{epoch,first_generation:self.generation,carrier,tokenized,
                active:AtomicU32::new(0),failed:AtomicBool::new(false),wake,sender:self.sender.clone(),middle_sender,
                pair_tx:Mutex::new(PairTx::new()),pair_rx:Mutex::new(PairRx::new()),pair_observing:AtomicBool::new(false),
                pair_private:crate::v4_rust_tcp::private_peer::PrivatePeerTcp::configured(self.authenticated_lease),pair_server:server,
                wire_ledger:if server{None}else{wbd_platform::linux_raw_carrier::ScopedWireLedger::enabled().or_else(||crate::v4_uplink_wire_budget::linux_relay_configured_rate().map(|_|Arc::new(wbd_platform::linux_raw_carrier::ScopedWireLedger::default())))},
                state:Mutex::new(Some(NativeTcpRun{owner,ingress,middle_ingress,output:VecDeque::new(),
                    ready:NativeTcpOutput::default(),wakeup:None,deferred:None}))})
        };
        if cfg!(any(target_os="linux",target_os="android"))&&self.qos_small{
            eprintln!("H3288_SPARSE_ISOLATION_START carrier={} role={} enabled={} generation={} inherited={} witness={}",qos_carrier,if server{"server"}else{"client"},u8::from(h3288_sparse_isolation_requested()&&logical.sender.bulk_isolation_enabled()),self.generation,inherited,u8::from(logical.sender.bulk_pressure_enabled()));
        }
        self.native_tcp=Some(Arc::clone(&logical));
        self.business_mtu=server.then_some(mtu);
        Ok(logical)
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_tun_registry()->&'static Mutex<BTreeMap<u64,Arc<SharedTunReader>>>{
    static R:OnceLock<Mutex<BTreeMap<u64,Arc<SharedTunReader>>>>=OnceLock::new();
    R.get_or_init(||Mutex::new(BTreeMap::new()))
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_tun_reader(handle:u64)->Result<Arc<SharedTunReader>,i32>{
    shared_tun_registry().lock().map_err(|_|BAD_STAGE)?
        .get(&handle).cloned().ok_or(UNKNOWN)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_route_publish(
    routes:&mut HashMap<[u8;4],SharedTunRoute>,ip:[u8;4],route:SharedTunRoute
)->bool{
    // TLS completion/start order does NOT necessarily match protected
    // generation allocation order. A delayed old A must NEVER re-publish
    // its /32 after the fully authenticated successor A2 has taken over.
    if routes.get(&ip).is_some_and(|old|
        old.generation>=route.generation){
        route.alive.store(false,Ordering::Release);
        return false
    }
    // This authenticated destination has exactly one current TUN ingress
    // route. Replacing that route must not revoke the old worker's shared
    // alive fence: the fence also controls old in-flight M4 TX and raw AEAD
    // RX. Original Go's actual 10-20s prior-generation grace was silently
    // canceled by setting that same fence false at B's route promotion.
    // Old raw owner retains its own authenticated in-flight work but cannot
    // receive any NEW TUN packets: only routes[IP] owns new dispatch.
    // Exact owned Stop calls shared_route_retire and revokes the old flag.
    if let Some(tcp)=&route.native_tcp{tcp.activate(route.generation);}
    routes.insert(ip,route);
    true
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_tun_publish_owned_route(router:&SharedTunReader,
    routes:&mut HashMap<[u8;4],SharedTunRoute>,session:&SharedTunSession,route:SharedTunRoute
)->bool{
    // Keep the exact existing ordering check ahead of kernel publication.
    // No old candidate or stale TLS completion can alter another route.
    if routes.get(&session.ip).is_some_and(|old|old.generation>=route.generation){
        return shared_route_publish(routes,session.ip,route)
    }
    #[cfg(target_os="linux")]
    if session.ip!=[0;4]{
        let Ok(mut kernel)=router.kernel_lease_mtu.lock()else{return false};
        if let Some(mtu)=session.business_mtu{
            if kernel.install(router.tun.name(),session.ip,session.generation,mtu).is_err(){
                eprintln!("H3281_LEASE_ROUTE_MTU_PUBLISH_FAILED lease={:?} generation={}",session.ip,session.generation);
                return false
            }
        }else if kernel.has(session.ip){
            // A legacy owner without native cap must never inherit or
            // accidentally delete an unrelated prior route.
            return false
        }
    }
    // Holding the same routes lock from check through commit ensures no
    // old Stop can delete a new kernel identity between publication steps.
    shared_route_publish(routes,session.ip,route)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_route_defer_live_replacement(
    routes:&HashMap<[u8;4],SharedTunRoute>,ip:[u8;4],new_generation:u32
)->bool{
    routes.get(&ip).is_some_and(|old|
        old.alive.load(Ordering::Acquire)&&old.generation<new_generation)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_route_promote_authenticated_client(
    routes:&mut HashMap<[u8;4],SharedTunRoute>,ip:[u8;4],
    next:SharedTunRoute,rx_delivered:u64
)->bool{
    // Crypto/PN/inner-TUN delivery has already happened on the exact new
    // native owner. A local TLS reply, kernel copied TX, or TCP ACK cannot
    // satisfy this barrier. Failure leaves old route and its alive flag.
    rx_delivered>0&&shared_route_publish(routes,ip,next)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_route_retire(
    routes:&mut HashMap<[u8;4],SharedTunRoute>,
    ip:[u8;4],generation:u32,alive:&Arc<AtomicBool>
){
    alive.store(false,Ordering::Release);
    if routes.get(&ip).is_some_and(|r|
        r.generation==generation && Arc::ptr_eq(&r.alive,alive)){
        routes.remove(&ip);
    }
}
// Per-lease backlog has count, byte and age bounds. Materialize a packet
// only after admission, not before discovering a full slow-client queue.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const SHARED_TUN_PENDING_PER_ROUTE:usize=8;
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const SHARED_TUN_PENDING_BYTES_PER_ROUTE:usize=64*1024;
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const SHARED_TUN_PENDING_MAX_AGE:Duration=Duration::from_millis(100);
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const SHARED_TUN_DRAIN_PER_ROUTE:usize=8;
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const SHARED_TUN_DRAIN_PER_TURN:usize=64;
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct PendingSharedTunPacket{
    packet:OriginalTunIngress,bytes:usize,queued_at:Instant,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct PendingSharedTunRoute{
    route:SharedTunRoute,packets:VecDeque<PendingSharedTunPacket>,queued_bytes:usize,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default,Debug)]
struct SharedTunDispatchDelta{
    delivered:u64,backpressure:u64,overflow:u64,byte_limit:u64,expired:u64,retired:u64,
    flow_evicted:u64,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn same_shared_tun_route(a:&SharedTunRoute,b:&SharedTunRoute)->bool{
    (a.generation==b.generation&&Arc::ptr_eq(&a.alive,&b.alive))||
        matches!((&a.native_tcp,&b.native_tcp),(Some(x),Some(y)) if Arc::ptr_eq(x,y))
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn enqueue_shared_tun<F:FnOnce()->OriginalTunIngress>(
    pending:&mut HashMap<[u8;4],PendingSharedTunRoute>,
    key:[u8;4],route:SharedTunRoute,bytes:usize,make:F
)->SharedTunDispatchDelta{
    enqueue_shared_tun_flow(pending,key,route,bytes,None,make)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
use crate::v4_ingress_fair::flow_key as shared_tun_flow_key;
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn prioritize_shared_ready(q:&mut PendingSharedTunRoute){
    if !q.route.qos_small||!q.route.flow_fair{return}
    crate::v4_ingress_fair::schedule_ready(q.packets.make_contiguous(),true,|p|match &p.packet{
        OriginalTunIngress::Shared(v)=>crate::v4_ingress_fair::QosReady::from_ip(v.as_slice()),
        _=>crate::v4_ingress_fair::QosReady::from_ip(&[]),
    });
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_tun_flow_victim(q:&PendingSharedTunRoute,incoming:&[u8],bytes:usize)->Option<usize>{
    let key=shared_tun_flow_key(incoming)?;
    let mut keys=[None;SHARED_TUN_PENDING_PER_ROUTE];
    for (i,p) in q.packets.iter().enumerate(){
        keys[i]=match &p.packet{
            OriginalTunIngress::Shared(v)=>shared_tun_flow_key(v.as_slice()),
            _=>None,
        };
    }
    if q.route.qos_small&&incoming.len()<=256{
        if let Some(i)=q.packets.iter().enumerate().rev().find_map(|(i,p)|
            (p.bytes>256&&keys[i].is_some_and(|k|k!=key)&&q.queued_bytes-p.bytes+bytes<=SHARED_TUN_PENDING_BYTES_PER_ROUTE).then_some(i)){
            return Some(i)
        }
    }
    let incoming_count=keys.iter().filter(|k|**k==Some(key)).count();
    let mut best_count=incoming_count+1;
    let mut best=None;
    // Newest member of the most represented flow. Never evict an equal
    // share or an unknown/fragment flow. Same-flow surviving FIFO is intact.
    for (i,k) in keys.iter().enumerate().rev(){
        let Some(k)=k else{continue};
        if *k==key||(q.route.qos_small&&incoming.len()>256&&q.packets[i].bytes<=256){continue}
        let count=keys.iter().filter(|v|**v==Some(*k)).count();
        if count>best_count&&q.queued_bytes-q.packets[i].bytes+bytes<=SHARED_TUN_PENDING_BYTES_PER_ROUTE{
            best=Some(i);best_count=count;
        }
    }
    best
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn enqueue_shared_tun_flow<F:FnOnce()->OriginalTunIngress>(
    pending:&mut HashMap<[u8;4],PendingSharedTunRoute>,
    key:[u8;4],route:SharedTunRoute,bytes:usize,fair_ip:Option<&[u8]>,make:F
)->SharedTunDispatchDelta{
    let mut d=SharedTunDispatchDelta::default();
    if !route.alive.load(Ordering::Acquire){d.retired+=1;return d}
    if pending.get(&key).is_some_and(|old|!same_shared_tun_route(&old.route,&route)){
        if let Some(old)=pending.remove(&key){d.retired+=old.packets.len() as u64}
    }
    // The live shared work mailbox owns admission and the same slot
    // budget. Do not also enqueue rejected UDP in the old pending FIFO.
    // Classify before the closure copies or transfers a TUN buffer.
    if route.send.is_work(){
        if let Some(old)=pending.remove(&key){d.retired+=old.packets.len() as u64;}
        let meta=fair_ip.map(|ip|route.send.source_meta(ip,bytes))
            .unwrap_or_else(||WorkMeta::packet(WorkClass::Local,bytes,None));
        match route.send.offer(meta,make){
            Ok(())=>{d.delivered+=1;if let Some(w)=&route.native_tcp{w.wake.signal()}},
            Err(OfferError::Full)=>{d.backpressure+=1;d.overflow+=1;},
            Err(OfferError::Disconnected)=>{d.retired+=1;route.alive.store(false,Ordering::Release);}
        }
        return d
    }
    if let Some(q)=pending.get_mut(&key){
        if q.route.generation!=route.generation{q.route=route.clone();}
        // H1292 actual five-lease burst: a stalled source may have one to
        // seven OLD packets queued while its original TX worker has already
        // freed the M1 inbox. Previously we waited until queue FULL (8) to
        // try that recovered receiver, so every intervening TUN batch could
        // needlessly fill the route and overflow on its next CPU hiccup.
        // Try the oldest ONCE for EVERY subsequent arrival while a queue
        // exists. Zero extra calls on the ordinary zero-backlog path. This
        // is bounded, nonblocking, generation-fenced FIFO, not a second
        // reader, more capacity, packet retries, or a high-priority lane.
        // H1461 peak75: if a recovered M1 owner made several inbox slots
        // available, forwarding only ONE oldest packet before admitting
        // the next burst left up to seven stale packets in the 8-slot
        // queue. Drain at most the already-authorized batch (8), ONLY
        // when this lease is near full. The normal empty/partial path
        // still does one attempt; no new capacity, thread, wait or crypto.
        prioritize_shared_ready(q);
        let urgent=q.packets.len()>=SHARED_TUN_PENDING_PER_ROUTE-2;
        let quota=if urgent{SHARED_TUN_DRAIN_PER_ROUTE}else{1};
        for _ in 0..quota{
            let Some(old)=q.packets.pop_front()else{break};
            q.queued_bytes=q.queued_bytes.saturating_sub(old.bytes);
            if old.queued_at.elapsed()>=SHARED_TUN_PENDING_MAX_AGE{
                d.expired+=1;
                continue
            }
            match q.route.try_send(old.packet){
                Ok(())=>d.delivered+=1,
                Err(TrySendError::Full(packet))=>{
                    q.queued_bytes+=old.bytes;
                    q.packets.push_front(PendingSharedTunPacket{
                        packet,bytes:old.bytes,queued_at:old.queued_at,
                    });
                    d.backpressure+=1;
                    break
                },
                Err(TrySendError::Disconnected(_))=>{
                    d.retired+=1+q.packets.len() as u64;
                    q.packets.clear();q.queued_bytes=0;
                    q.route.alive.store(false,Ordering::Release);
                    return d
                },
            }
        }
        // Preserve FIFO: only bypass a once-full queue after *every*
        // older item has left it. Do not needlessly occupy one of the
        // eight pending slots when the original M1 receiver is writable.
        if q.packets.is_empty(){
            match q.route.try_send(make()){
                Ok(())=>{d.delivered+=1;return d},
                Err(TrySendError::Full(packet))=>{
                    d.backpressure+=1;
                    if bytes>SHARED_TUN_PENDING_BYTES_PER_ROUTE{
                        // Even when a previously-full queue just drained,
                        // NEVER retain an over-budget jumbo packet.
                        d.overflow+=1;d.byte_limit+=1;
                        return d
                    }
                    q.queued_bytes=bytes;
                    q.packets.push_back(PendingSharedTunPacket{
                        packet,bytes,queued_at:Instant::now(),
                    });
                    return d
                },
                Err(TrySendError::Disconnected(_))=>{
                    d.retired+=1;
                    q.route.alive.store(false,Ordering::Release);
                    return d
                },
            }
        }
        if q.packets.len()>=SHARED_TUN_PENDING_PER_ROUTE{
            let Some(victim)=fair_ip.and_then(|ip|shared_tun_flow_victim(q,ip,bytes)) else{
                d.overflow+=1;return d
            };
            let old=q.packets.remove(victim).expect("selected pending flow member");
            q.queued_bytes-=old.bytes;
            d.flow_evicted+=1;
        }
        if q.queued_bytes.saturating_add(bytes)>SHARED_TUN_PENDING_BYTES_PER_ROUTE{
            d.overflow+=1;d.byte_limit+=1;return d
        }
        q.queued_bytes+=bytes;
        q.packets.push_back(PendingSharedTunPacket{
            packet:make(),bytes,queued_at:Instant::now(),
        });
        return d
    }
    match route.try_send(make()){
        Ok(())=>d.delivered+=1,
        Err(TrySendError::Full(packet))=>{
            d.backpressure+=1;
            if bytes>SHARED_TUN_PENDING_BYTES_PER_ROUTE{
                d.overflow+=1;d.byte_limit+=1;
            }else{
                let mut packets=VecDeque::with_capacity(SHARED_TUN_PENDING_PER_ROUTE);
                packets.push_back(PendingSharedTunPacket{
                    packet,bytes,queued_at:Instant::now(),
                });
                pending.insert(key,PendingSharedTunRoute{route,packets,queued_bytes:bytes});
            }
        },
        Err(TrySendError::Disconnected(_))=>d.retired+=1,
    }
    d
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn flush_shared_tun(pending:&mut HashMap<[u8;4],PendingSharedTunRoute>)
->SharedTunDispatchDelta{
    let mut d=SharedTunDispatchDelta::default();
    let now=Instant::now();
    let mut attempts_left=SHARED_TUN_DRAIN_PER_TURN;
    pending.retain(|_,q|if q.route.native_tcp.as_ref().map_or_else(||q.route.alive.load(Ordering::Acquire),|tcp|tcp.active.load(Ordering::Acquire)!=0){true}else{
        d.retired+=q.packets.len() as u64;false
    });
    for q in pending.values_mut(){
        if q.route.qos_small{
            // Independent flows may reorder: still expire by individual age.
            let bytes=&mut q.queued_bytes;
            q.packets.retain(|p|{
                if now.saturating_duration_since(p.queued_at)<SHARED_TUN_PENDING_MAX_AGE{return true}
                *bytes-=p.bytes;d.expired+=1;false
            });
            prioritize_shared_ready(q);
        }
        while q.packets.front().is_some_and(|p|
            now.saturating_duration_since(p.queued_at)>=SHARED_TUN_PENDING_MAX_AGE){
            if let Some(old)=q.packets.pop_front(){
                q.queued_bytes=q.queued_bytes.saturating_sub(old.bytes);
                d.expired+=1;
            }
        }
        // A recovered receiver may free a whole TUN batch per turn. Drain up
        // to one batch for this lease, with a shared cap for all leases.
        // Full is a cold backpressure signal: stop this lease immediately.
        for _ in 0..SHARED_TUN_DRAIN_PER_ROUTE{
            if attempts_left==0{break}
            let Some(old)=q.packets.pop_front()else{break};
            attempts_left-=1;
            q.queued_bytes=q.queued_bytes.saturating_sub(old.bytes);
            match q.route.try_send(old.packet){
                Ok(())=>d.delivered+=1,
                Err(TrySendError::Full(packet))=>{
                    q.queued_bytes+=old.bytes;
                    q.packets.push_front(PendingSharedTunPacket{
                        packet,bytes:old.bytes,queued_at:old.queued_at,
                    });
                    d.backpressure+=1;
                    break;
                },
                Err(TrySendError::Disconnected(_))=>{
                    d.retired+=1+q.packets.len() as u64;
                    q.packets.clear();q.queued_bytes=0;
                    q.route.alive.store(false,Ordering::Release);
                    break;
                },
            }
        }
    }
    pending.retain(|_,q|!q.packets.is_empty());
    d
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl SharedTunReader{
    fn note_dispatch(&self,d:SharedTunDispatchDelta){
        if d.delivered!=0{self.delivered.fetch_add(d.delivered,Ordering::Relaxed);}
        if d.backpressure!=0{self.backpressure.fetch_add(d.backpressure,Ordering::Relaxed);}
        let full=d.overflow+d.flow_evicted;
        if full!=0{self.queue_full_drops.fetch_add(full,Ordering::Relaxed);}
        if d.byte_limit!=0{self.queue_byte_drops.fetch_add(d.byte_limit,Ordering::Relaxed);}
        if d.expired!=0{self.queue_age_drops.fetch_add(d.expired,Ordering::Relaxed);}
        if d.retired!=0{self.retired_drops.fetch_add(d.retired,Ordering::Relaxed);}
    }
}
#[cfg(all(test,target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_game_server_b_preserves_a_until_authenticated_client_cold_m4(){
    let (atx,_arx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let (btx,_brx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let alive_a=Arc::new(AtomicBool::new(true));
    let alive_b=Arc::new(AtomicBool::new(true));
    let ip=[10,66,0,194];
    let mut routes=HashMap::new();
    assert!(shared_route_publish(&mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:17,alive:Arc::clone(&alive_a),send:atx,
    }));
    // Group B local TLS/native M4 starts; neither its own first TX
    // nor the server's first Health allows it to steal A's /32.
    assert!(shared_route_defer_live_replacement(&routes,ip,18));
    let client=crate::v4_native_health::AuthenticatedActivity::default();
    client.record_batch(100,0,None);
    assert!(!client.has_verified_peer_health());
    assert!(!shared_route_promote_authenticated_client(&mut routes,ip,
        SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:18,alive:Arc::clone(&alive_b),send:btx.clone()},
        u64::from(client.has_verified_peer_health())));
    assert_eq!(routes[&ip].generation,17);
    assert!(alive_a.load(Ordering::Acquire));
    // Only a real AEAD-verified kind0 from client B AFTER both native
    // workers start makes server promotion eligible; still no dual TX.
    client.record_batch(120,0,Some((120,0)));
    assert!(client.has_verified_peer_health());
    assert!(shared_route_promote_authenticated_client(&mut routes,ip,
        SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:18,alive:Arc::clone(&alive_b),send:btx},
        u64::from(client.has_verified_peer_health())));
    assert_eq!(routes[&ip].generation,18);
    assert!(alive_a.load(Ordering::Acquire));
    shared_route_retire(&mut routes,ip,17,&alive_a);
    assert!(!alive_a.load(Ordering::Acquire));
    assert!(alive_b.load(Ordering::Acquire));
    assert_eq!(routes[&ip].generation,18);
}
#[cfg(all(test,target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_normal_client_no_revocation_until_authenticated_reverse_m4(){
    let (old_tx,_old_rx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let (new_tx,_new_rx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let old_live=Arc::new(AtomicBool::new(true));
    let next_live=Arc::new(AtomicBool::new(true));
    let ip=[0u8;4];
    let mut routes=HashMap::new();
    assert!(shared_route_publish(&mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:24,alive:Arc::clone(&old_live),send:old_tx.clone(),
    }));
    assert!(shared_route_defer_live_replacement(&routes,ip,25));
    assert!(!shared_route_defer_live_replacement(&routes,ip,24));
    assert!(!shared_route_promote_authenticated_client(
        &mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
            generation:25,alive:Arc::clone(&next_live),send:new_tx.clone(),
        },0
    ));
    // The exact H1280 baseline failure: client B READY but server B
    // rejects M4. B Stop must leave A's 24 route alive and unmodified.
    assert_eq!(routes[&ip].generation,24);
    assert!(old_live.load(Ordering::Acquire));
    shared_route_retire(&mut routes,ip,25,&next_live);
    assert!(old_live.load(Ordering::Acquire));
    assert_eq!(routes[&ip].generation,24);
    let verified=crate::v4_native_health::AuthenticatedActivity::default();
    verified.record_batch(100,0,None);
    assert!(!verified.has_verified_peer_health());
    // Native M4's canonical Health hint is recorded only AFTER the
    // original protected AEAD/unique PN owner; zero user IPv4 is normal.
    verified.record_batch(120,0,Some((120,0)));
    assert!(verified.has_verified_peer_health());
    let confirmed=Arc::new(AtomicBool::new(true));
    assert!(shared_route_promote_authenticated_client(
        &mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
            generation:26,alive:Arc::clone(&confirmed),send:new_tx,
        },u64::from(verified.has_verified_peer_health())
    ));
    assert_eq!(routes[&ip].generation,26);
    assert!(old_live.load(Ordering::Acquire));
    assert!(confirmed.load(Ordering::Acquire));
    // Stale A joined Stop finally revokes A without tearing down B.
    shared_route_retire(&mut routes,ip,24,&old_live);
    assert!(!old_live.load(Ordering::Acquire));
    assert_eq!(routes[&ip].generation,26);
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_server_b_waits_real_client_cold_health_before_replacing_a(){
    let ip=[10,66,0,224];
    let (old_tx,_old_rx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let (new_tx,_new_rx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let old_live=Arc::new(AtomicBool::new(true));
    let new_live=Arc::new(AtomicBool::new(true));
    let mut routes=HashMap::new();
    assert!(shared_route_publish(&mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:7,alive:Arc::clone(&old_live),send:old_tx,
    }));
    assert!(shared_route_defer_live_replacement(&routes,ip,8));
    let evidence=crate::v4_native_health::AuthenticatedActivity::default();
    let b=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:8,alive:Arc::clone(&new_live),send:new_tx,
    };
    // B's local TLS/RAW Start without client B's M4 response cannot
    // authorize a server-TUN handover or Stop old A.
    assert!(!evidence.has_verified_peer_health());
    assert!(!shared_route_promote_authenticated_client(
        &mut routes,ip,b.clone(),u64::from(evidence.has_verified_peer_health())
    ));
    assert_eq!(routes[&ip].generation,7);
    assert!(old_live.load(Ordering::Acquire));
    // Authenticated unique peer Health kind0 after client B's RAW RX bind.
    evidence.record_batch(140,0,Some((140,0)));
    assert!(evidence.has_verified_peer_health());
    assert!(shared_route_promote_authenticated_client(
        &mut routes,ip,b,u64::from(evidence.has_verified_peer_health())
    ));
    assert_eq!(routes[&ip].generation,8);
    assert!(old_live.load(Ordering::Acquire),"old in-flight still alive");
    shared_route_retire(&mut routes,ip,7,&old_live);
    assert_eq!(routes[&ip].generation,8);
    assert!(new_live.load(Ordering::Acquire));
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_old_exact_m4_stop_after_route_promotion_preserves_one_tun_owner(){
    let (recycle,_rx)=mpsc::sync_channel::<Vec<u8>>(8);
    let make=|n:u8|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n],recycle:recycle.clone(),
    });
    let ip=[10,66,0,249];
    let (old_tx,old_rx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let (new_tx,new_rx)=work_mailbox::fifo::<OriginalTunIngress>(2);
    let old_live=Arc::new(AtomicBool::new(true));
    let new_live=Arc::new(AtomicBool::new(true));
    let mut routes=HashMap::new();
    assert!(shared_route_publish(&mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:41,alive:Arc::clone(&old_live),send:old_tx,
    }));
    // This is already owned by the old original M4 prior to handoff.
    assert!(routes[&ip].send.try_send(make(41)).is_ok());
    assert!(shared_route_publish(&mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:42,alive:Arc::clone(&new_live),send:new_tx,
    }));
    assert_eq!(routes.len(),1);
    assert_eq!(routes[&ip].generation,42);
    assert!(old_live.load(Ordering::Acquire)); // old exact Stop still due
    assert!(new_live.load(Ordering::Acquire));
    // Subsequent real TUN ingress selects B ONLY.
    assert!(routes[&ip].send.try_send(make(42)).is_ok());
    match new_rx.try_recv().expect("new generation is sole TUN route"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[42]),
        _=>panic!("wrong native new TUN delivery"),
    }
    match old_rx.try_recv().expect("old M4 is still draining in-flight DATA"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[41]),
        _=>panic!("old in-flight authenticated data lost"),
    }
    assert!(old_rx.try_recv().is_err()); // no new DATA sent to old A
    // Old Go timer's exact native Stop is the sole authority to revoke A.
    shared_route_retire(&mut routes,ip,41,&old_live);
    assert!(!old_live.load(Ordering::Acquire));
    assert_eq!(routes[&ip].generation,42);
    assert!(new_live.load(Ordering::Acquire));
    let (late,_late_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let stale=Arc::new(AtomicBool::new(true));
    assert!(!shared_route_publish(&mut routes,ip,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:41,alive:Arc::clone(&stale),send:late,
    }));
    assert!(!stale.load(Ordering::Acquire));
    assert_eq!(routes[&ip].generation,42);
    shared_route_retire(&mut routes,ip,42,&new_live);
    assert!(routes.is_empty());
    assert!(!new_live.load(Ordering::Acquire));
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_shared_tun_full_a_keeps_b_and_bounded_drop(){
    let (recycle,_rx)=mpsc::sync_channel::<Vec<u8>>(32);
    let packet=|n:u8|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n],recycle:recycle.clone(),
    });
    let (a_tx,a_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let (b_tx,b_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    assert!(a_tx.try_send(packet(0)).is_ok());
    let a=Arc::new(AtomicBool::new(true));
    let b=Arc::new(AtomicBool::new(true));
    let ra=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:10,alive:Arc::clone(&a),send:a_tx};
    let rb=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:20,alive:Arc::clone(&b),send:b_tx};
    let ka=[10,66,0,1];let kb=[10,66,0,2];
    let mut pending=HashMap::new();
    assert_eq!(enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(1)).backpressure,1);
    for n in 2..=SHARED_TUN_PENDING_PER_ROUTE as u8{
        assert_eq!(enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(n)).overflow,0);
    }
    assert_eq!(enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(99)).overflow,1);
    assert_eq!(enqueue_shared_tun(&mut pending,kb,rb,1,||packet(55)).delivered,1);
    match b_rx.try_recv().expect("B independent of saturated A"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[55]),
        _=>panic!("wrong B kind"),
    }
    assert_eq!(flush_shared_tun(&mut pending).delivered,0);
    assert_eq!(pending[&ka].packets.len(),SHARED_TUN_PENDING_PER_ROUTE);
    drop(a_rx.try_recv().expect("free only A inbox slot"));
    assert_eq!(flush_shared_tun(&mut pending).delivered,1);
    match a_rx.try_recv().expect("oldest A packet first"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[1]),
        _=>panic!("wrong A kind"),
    }
    a.store(false,Ordering::Release);
    assert_eq!(flush_shared_tun(&mut pending).retired,(SHARED_TUN_PENDING_PER_ROUTE-1) as u64);
    assert!(pending.is_empty());
    let (new_tx,new_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let newer=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:11,alive:Arc::new(AtomicBool::new(true)),send:new_tx,
    };
    assert_eq!(enqueue_shared_tun(&mut pending,ka,newer,1,||packet(101)).delivered,1);
    match new_rx.try_recv().expect("successor A delivered"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[101]),
        _=>panic!("wrong successor kind"),
    }
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_shared_tun_partial_backlog_eager_oldest_fifo_before_full(){
    let (recycle,_recycled)=mpsc::sync_channel::<Vec<u8>>(16);
    let packet=|n:u8|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n],recycle:recycle.clone(),
    });
    let (tx,rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    tx.try_send(packet(0)).unwrap();
    let route=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:101,
        alive:Arc::new(AtomicBool::new(true)),send:tx};
    let key=[10,66,0,101];let mut pending=HashMap::new();
    let first=enqueue_shared_tun(&mut pending,key,route.clone(),1,||packet(1));
    assert_eq!((first.backpressure,first.overflow),(1,0));
    assert_eq!(pending[&key].packets.len(),1);
    // Real M1 TX worker consumed the inbox while the shared-TUN reader
    // had only ONE queued packet; do not wait for eight to fill.
    match rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[0]),
        _=>panic!("wrong original M1 packet"),
    }
    let second=enqueue_shared_tun(&mut pending,key,route.clone(),1,||packet(2));
    assert_eq!((second.delivered,second.overflow),(1,0));
    assert_eq!(pending[&key].packets.len(),1);
    match rx.try_recv().expect("oldest sent before full lease queue"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[1]),
        _=>panic!("wrong eager FIFO packet"),
    }
    let third=enqueue_shared_tun(&mut pending,key,route,1,||packet(3));
    assert_eq!((third.delivered,third.overflow),(1,0));
    match rx.try_recv().expect("second FIFO reclaimed in next turn"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[2]),
        _=>panic!("wrong next eager FIFO packet"),
    }
    assert_eq!(pending[&key].packets.len(),1);
    assert_eq!(flush_shared_tun(&mut pending).delivered,1);
    match rx.try_recv().expect("final packet immediately flushed"){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[3]),
        _=>panic!("wrong last FIFO packet"),
    }
    assert!(pending.is_empty());
    println!("M0_PLAN028_SHARED_TUN_PARTIAL_BACKLOG_EAGER_FIFO_8CAP_PASS");
}

#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_full_lease_opportunistic_oldest_drain_before_drop(){
    let (recycle,_recycled)=mpsc::sync_channel::<Vec<u8>>(64);
    let packet=|n:u8|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n],recycle:recycle.clone(),
    });
    let (tx,rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    tx.try_send(packet(0)).unwrap();
    let route=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:20,alive:Arc::new(AtomicBool::new(true)),send:tx,
    };
    let key=[10,66,0,42];let mut pending=HashMap::new();
    for n in 1..=SHARED_TUN_PENDING_PER_ROUTE{
        let d=enqueue_shared_tun(&mut pending,key,route.clone(),1,
            ||packet(n as u8));
        assert_eq!((d.overflow,d.delivered),(0,0));
    }
    assert_eq!(pending[&key].packets.len(),SHARED_TUN_PENDING_PER_ROUTE);
    // The old inbox is now writable, without a periodic reader flush.
    match rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[0]),
        _=>panic!("wrong old inbox packet"),
    }
    let d=enqueue_shared_tun(&mut pending,key,route.clone(),1,||packet(99));
    assert_eq!((d.overflow,d.delivered),(0,1));
    assert_eq!(pending[&key].packets.len(),SHARED_TUN_PENDING_PER_ROUTE);
    match rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[1]),
        _=>panic!("oldest pending packet must win"),
    }
    assert_eq!(enqueue_shared_tun(&mut pending,key,route.clone(),1,
        ||packet(100)).delivered,1);
    match rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[2]),
        _=>panic!("pending FIFO violated"),
    }
    assert_eq!(enqueue_shared_tun(&mut pending,key,route.clone(),1,
        ||packet(101)).delivered,1);
    assert_eq!(enqueue_shared_tun(&mut pending,key,route,1,
        ||packet(102)).overflow,1,"still full must stay bounded");
}

#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_shared_tun_a_recovers_b_continuous_backlog_drain(){
    // Real bounded mpsc inboxes model the same two leased M1 owners as the
    // process-wide TUN reader. A stops consuming while both A and B keep
    // receiving eight new TUN packets every turn; only A may overflow.
    let (recycle,_recycled)=mpsc::sync_channel::<Vec<u8>>(128);
    let packet=|n:u8|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n],recycle:recycle.clone(),
    });
    let (a_tx,a_rx)=work_mailbox::fifo::<OriginalTunIngress>(8);
    let (b_tx,b_rx)=work_mailbox::fifo::<OriginalTunIngress>(8);
    for n in 0..8{a_tx.try_send(packet(n)).unwrap();}
    let ka=[10,66,0,1];let kb=[10,66,0,2];
    let ra=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:10,alive:Arc::new(AtomicBool::new(true)),send:a_tx,
    };
    let rb=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:20,alive:Arc::new(AtomicBool::new(true)),send:b_tx,
    };
    let mut pending=HashMap::new();
    let mut next_a=8u8;
    let mut next_b=100u8;
    let mut b_received=0usize;
    // A blocked for two turns: first fills its eight-packet pending queue,
    // second must report bounded drops; B never waits for A.
    for turn in 0..2{
        let _=flush_shared_tun(&mut pending);
        let mut a_dropped=0;
        for _ in 0..8{
            let n=next_a;next_a+=1;
            a_dropped+=enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(n)).overflow;
            let n=next_b;next_b+=1;
            assert_eq!(enqueue_shared_tun(&mut pending,kb,rb.clone(),1,||packet(n)).delivered,1);
            match b_rx.try_recv().expect("B stays live while A blocked"){
                OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[n]),
                _=>panic!("B ingress kind"),
            }
            b_received+=1;
        }
        assert_eq!(a_dropped,if turn==0{0}else{8});
    }
    assert_eq!(pending[&ka].packets.len(),8);
    // Unblock A. It consumes eight per turn, matching TUN ingress of eight.
    // A one-packet flush would keep losing seven packets every turn here.
    let mut a_received=0usize;
    let mut last_a=None;
    for _ in 0..6{
        for _ in 0..8{
            match a_rx.try_recv().expect("A drains eight after recovery"){
                OriginalTunIngress::Shared(p)=>{
                    let n=p.as_slice()[0];
                    assert!(last_a.is_none_or(|old|n>old),"A FIFO order");
                    last_a=Some(n);
                },
                _=>panic!("A ingress kind"),
            }
            a_received+=1;
        }
        let d=flush_shared_tun(&mut pending);
        assert_eq!(d.delivered,8,"A must recover a full ingress batch");
        assert_eq!((d.backpressure,d.expired,d.retired),(0,0,0));
        let mut a_dropped=0;
        for _ in 0..8{
            let n=next_a;next_a+=1;
            a_dropped+=enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(n)).overflow;
            let n=next_b;next_b+=1;
            assert_eq!(enqueue_shared_tun(&mut pending,kb,rb.clone(),1,||packet(n)).delivered,1);
            match b_rx.try_recv().expect("B stays live while A recovers"){
                OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[n]),
                _=>panic!("B ingress kind"),
            }
            b_received+=1;
        }
        assert_eq!(a_dropped,0,"no sustained A overflow after recovery");
        assert_eq!(pending[&ka].packets.len(),8);
    }
    assert_eq!(a_received,48);
    assert_eq!(b_received,64);
    println!("M0_PLAN028_SHARED_TUN_A_RECOVERY_B_CONTINUOUS_PASS a_recovered=48 b_continuous=64 post_recovery_drops=0");
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_h1461_peak75_urgent_fifo_drain_without_larger_queue(){
    let (recycle,_r)=mpsc::sync_channel::<Vec<u8>>(32);
    let packet=|n:u8|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n],recycle:recycle.clone(),
    });
    let (a_tx,a_rx)=work_mailbox::fifo::<OriginalTunIngress>(8);
    let (b_tx,b_rx)=work_mailbox::fifo::<OriginalTunIngress>(8);
    let (a_live,b_live)=(Arc::new(AtomicBool::new(true)),
                          Arc::new(AtomicBool::new(true)));
    for i in 0..8{a_tx.try_send(packet(i)).unwrap();}
    let (ka,kb)=([10,66,0,2],[10,66,0,3]);
    let (ra,rb)=(
        SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:10,alive:a_live,send:a_tx},
        SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:20,alive:b_live,send:b_tx},
    );
    let mut pending=HashMap::new();
    for i in 8..16{
        let d=enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(i));
        assert_eq!(d.overflow,0);
    }
    assert_eq!(pending[&ka].packets.len(),8);
    // Original M1 worker consumes eight from the 64-slot owner inbox;
    // here a smaller eight-slot owner fixture forces tight bursts.
    for i in 0..8{
        match a_rx.try_recv().unwrap(){
            OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[i]),
            _=>panic!("wrong original M1 ingress kind"),
        }
    }
    let d=enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||packet(16));
    // Eight older packets fill the receiver, and the newest stays
    // in ONE bounded pending slot instead of being dropped at queue=8.
    assert_eq!((d.delivered,d.overflow,d.backpressure),(8,0,1));
    assert_eq!(pending[&ka].packets.len(),1);
    for i in 8..16{
        match a_rx.try_recv().unwrap(){
            OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[i]),
            _=>panic!("older pending FIFO packet lost or reordered"),
        }
    }
    assert_eq!(flush_shared_tun(&mut pending).delivered,1);
    assert!(pending.is_empty());
    match a_rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[16]),
        _=>panic!("new source packet wrong"),
    }
    let d=enqueue_shared_tun(&mut pending,ka,ra,1,||packet(17));
    assert_eq!((d.delivered,d.overflow),(1,0));
    match a_rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[17]),
        _=>panic!("next direct packet wrong"),
    }
    assert_eq!(enqueue_shared_tun(&mut pending,kb,rb,1,||packet(77)).delivered,1);
    match b_rx.try_recv().unwrap(){
        OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[77]),
        _=>panic!("sibling original route affected"),
    }
    println!("H1461_URGENT_FIFO_EIGHT_SLOT_BOUNDED_DRAIN_NO_OVERFLOW_PASS");
}

#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_shared_tun_precopy_4096_a_b_fair_age_bytes(){
    let (recycle,_rx)=mpsc::sync_channel::<Vec<u8>>(32);
    let packet=|n:u8,size:usize|OriginalTunIngress::Shared(SharedTunPacket{
        bytes:vec![n;size],recycle:recycle.clone(),
    });
    let (a_send,_a_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let (b_send,b_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    assert!(a_send.try_send(packet(0,1)).is_ok());
    let ra=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:10,alive:Arc::new(AtomicBool::new(true)),send:a_send};
    let rb=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:20,alive:Arc::new(AtomicBool::new(true)),send:b_send};
    let ka=[10,66,0,1];let kb=[10,66,0,2];
    let mut pending=HashMap::new();
    let made=std::cell::Cell::new(0u64);
    for n in 0..SHARED_TUN_PENDING_PER_ROUTE{
        let d=enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||{
            made.set(made.get()+1);packet(n as u8+1,1)
        });
        assert_eq!(d.overflow,0);
    }
    assert_eq!(made.get(),8);
    for n in 0..4096{
        assert_eq!(enqueue_shared_tun(&mut pending,ka,ra.clone(),1,||{
            made.set(made.get()+1);packet(99,1)
        }).overflow,1);
        if n%16==0{
            assert_eq!(enqueue_shared_tun(&mut pending,kb,rb.clone(),1,
                ||packet(55,1)).delivered,1);
            match b_rx.try_recv().expect("B independent of full A"){
                OriginalTunIngress::Shared(p)=>assert_eq!(p.as_slice(),&[55]),
                _=>panic!("B packet kind"),
            }
        }
    }
    assert_eq!(made.get(),8); // 4096 discarded without extra Vec/copy.
    assert_eq!(pending[&ka].queued_bytes,8);
    let expired=Instant::now()-SHARED_TUN_PENDING_MAX_AGE-Duration::from_millis(1);
    for item in pending.get_mut(&ka).unwrap().packets.iter_mut(){item.queued_at=expired;}
    let d=flush_shared_tun(&mut pending);
    assert_eq!(d.expired,8);assert_eq!(d.backpressure,0);
    assert!(pending.is_empty()); // Silent A no longer wakes reader at 1ms.
    assert_eq!(enqueue_shared_tun(&mut pending,ka,ra.clone(),1,
        ||packet(88,1)).backpressure,1);
    assert_eq!(pending[&ka].queued_bytes,1);
    let (large_send,_large_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    assert!(large_send.try_send(packet(0,1)).is_ok());
    let large=[10,66,0,3];
    let largeroute=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:30,alive:Arc::new(AtomicBool::new(true)),send:large_send,
    };
    assert_eq!(enqueue_shared_tun(&mut pending,large,largeroute.clone(),40*1024,
        ||packet(1,40*1024)).backpressure,1);
    let d=enqueue_shared_tun(&mut pending,large,largeroute,30*1024,||{
        made.set(made.get()+1);packet(2,30*1024)
    });
    assert_eq!(d.overflow,1);assert_eq!(d.byte_limit,1);
    assert_eq!(made.get(),8); // byte bound rejects before construction.
    assert_eq!(pending[&large].queued_bytes,40*1024);
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_shared_tun_real_generation_scope_and_sibling_fence(){
    let (a_send,_a_recv)=work_mailbox::fifo(2);
    let (b_send,_b_recv)=work_mailbox::fifo(2);
    let (new_send,_new_recv)=work_mailbox::fifo(2);
    let a=Arc::new(AtomicBool::new(true));
    let b=Arc::new(AtomicBool::new(true));
    let new=Arc::new(AtomicBool::new(true));
    let ip_a=[10,66,0,154];
    let ip_b=[10,66,0,155];
    let mut routes=HashMap::<[u8;4],SharedTunRoute>::new();
    shared_route_publish(&mut routes,ip_a,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:10,alive:Arc::clone(&a),send:a_send,
    });
    shared_route_publish(&mut routes,ip_b,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:20,alive:Arc::clone(&b),send:b_send,
    });
    assert_eq!(routes.len(),2);
    // Same-account A and B are distinct installation leases and never
    // share one ingress channel or Rust generation.
    assert_eq!(routes[&ip_a].generation,10);
    assert_eq!(routes[&ip_b].generation,20);
    shared_route_publish(&mut routes,ip_a,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:11,alive:Arc::clone(&new),send:new_send,
    });
    assert!(a.load(Ordering::Acquire));
    assert!(new.load(Ordering::Acquire));
    shared_route_retire(&mut routes,ip_a,10,&a);
    assert!(!a.load(Ordering::Acquire));
    assert_eq!(routes[&ip_a].generation,11);
    assert_eq!(routes[&ip_b].generation,20);
    shared_route_retire(&mut routes,ip_b,20,&b);
    assert!(!routes.contains_key(&ip_b));
    assert_eq!(routes[&ip_a].generation,11);
    shared_route_retire(&mut routes,ip_a,11,&new);
    assert!(routes.is_empty());
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_client_shared_tun_default_generation_fence(){
    let mut routes=HashMap::<[u8;4],SharedTunRoute>::new();
    let (a_send,_a_rx)=work_mailbox::fifo(1);
    let (b_send,_b_rx)=work_mailbox::fifo(1);
    let a=Arc::new(AtomicBool::new(true));
    let b=Arc::new(AtomicBool::new(true));
    let default=[0u8;4];
    shared_route_publish(&mut routes,default,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:1,alive:Arc::clone(&a),send:a_send,
    });
    for destination in [[10,66,0,1],[8,8,8,8],[192,168,1,200]]{
        let selected=routes.get(&destination).or_else(||routes.get(&default))
            .expect("verified client default route");
        assert_eq!(selected.generation,1);
    }
    shared_route_publish(&mut routes,default,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:2,alive:Arc::clone(&b),send:b_send,
    });
    assert!(a.load(Ordering::Acquire));
    shared_route_retire(&mut routes,default,1,&a);
    assert!(!a.load(Ordering::Acquire));
    assert_eq!(routes[&default].generation,2);
    assert!(b.load(Ordering::Acquire));
    shared_route_retire(&mut routes,default,2,&b);
    assert!(routes.is_empty());
}
#[cfg(all(test,feature="fec2_product_record",target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan028_game_groups_share_one_tun_lease_routes_and_exact_stop(){
    // Two different protected /32 Game installations share ONE TUN reader;
    // old generation A may not steal sibling B or remove new generation A2.
    let a=[10,70,0,2];let b=[10,70,0,3];
    let (a1tx,a1rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let (btx,brx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let (a2tx,a2rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let mut routes=HashMap::<[u8;4],SharedTunRoute>::new();
    let a1=Arc::new(AtomicBool::new(true));
    let b1=Arc::new(AtomicBool::new(true));
    let a2=Arc::new(AtomicBool::new(true));
    shared_route_publish(&mut routes,a,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:10,alive:Arc::clone(&a1),send:a1tx,
    });
    shared_route_publish(&mut routes,b,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:20,alive:Arc::clone(&b1),send:btx,
    });
    assert_eq!(routes.len(),2);
    shared_route_publish(&mut routes,a,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:30,alive:Arc::clone(&a2),send:a2tx,
    });
    assert!(a1.load(Ordering::Acquire));
    assert!(b1.load(Ordering::Acquire));
    shared_route_retire(&mut routes,a,10,&a1);
    assert!(!a1.load(Ordering::Acquire));
    assert_eq!(routes.len(),2);
    assert_eq!(routes[&a].generation,30);
    assert_eq!(routes[&b].generation,20);
    // A late old group cannot overtake the protected newer lease owner.
    let (late_tx,_late_rx)=work_mailbox::fifo::<OriginalTunIngress>(1);
    let late=Arc::new(AtomicBool::new(true));
    assert!(!shared_route_publish(&mut routes,a,SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,
        generation:10,alive:Arc::clone(&late),send:late_tx,
    }));
    assert!(!late.load(Ordering::Acquire));
    assert_eq!(routes[&a].generation,30);
    assert_eq!(routes.len(),2);
    shared_route_retire(&mut routes,b,20,&b1);
    assert!(routes.contains_key(&a));
    shared_route_retire(&mut routes,a,30,&a2);
    assert!(routes.is_empty());
    drop((a1rx,brx,a2rx));
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn retire_shared_tun_session(session:&SharedTunSession){
    // Revoke source before any owner/driver joining. A late old generation
    // cannot remove the replacement mapping (exact generation + Arc fence).
    session.alive.store(false,Ordering::Release);
    if let Some(tcp)=&session.native_tcp{tcp.retire(session.generation)}
    if let Ok(router)=shared_tun_reader(session.router){
        if let Ok(mut routes)=router.routes.lock(){
            #[cfg(target_os="linux")]
            if session.ip!=[0;4]{
                if let Ok(mut kernel)=router.kernel_lease_mtu.lock(){
                    if kernel.retire(session.ip,session.generation).is_err(){
                        // Revoke data authority now; retry exact owned
                        // residual route during final shared-reader Close.
                        eprintln!("H3281_LEASE_ROUTE_MTU_RETIRE_PENDING lease={:?} generation={}",session.ip,session.generation);
                    }
                }
            }
            shared_route_retire(&mut routes,session.ip,
                session.generation,&session.alive);
        }
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct SharedTunLeaseQueueDiag {
    offered:u64,direct_delivered:u64,downstream_full:u64,
    pending_overflow:u64,pending_byte_limit:u64,
    pending_peak_packets:usize,pending_peak_bytes:usize,
    flow_evicted:u64,
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h2372_shared_tun_flow_fair_full_only_preserves_fifo_and_equal_share(){
    fn datagram(port:u16,proto:u8,seq:u8)->Vec<u8>{
        let mut ip=vec![0;40];ip[0]=0x45;ip[9]=proto;
        ip[2..4].copy_from_slice(&40u16.to_be_bytes());
        ip[12..16].copy_from_slice(&[10,0,0,1]);ip[16..20].copy_from_slice(&[10,0,0,2]);
        ip[20..22].copy_from_slice(&port.to_be_bytes());ip[22..24].copy_from_slice(&443u16.to_be_bytes());
        ip[39]=seq;ip
    }
    let (send,_recv)=work_mailbox::fifo::<OriginalTunIngress>(0);
    let (recycle,_buffers)=mpsc::sync_channel::<Vec<u8>>(16);
    let route=SharedTunRoute{native_tcp:None,flow_fair:false,qos_small:false,generation:1,alive:Arc::new(AtomicBool::new(true)),send};
    let key=[10,0,0,2];let mut pending=HashMap::new();
    for i in 0..8{
        let ip=datagram(1000+u16::from(i/2),6,i);
        let d=enqueue_shared_tun_flow(&mut pending,key,route.clone(),ip.len(),Some(&ip),||
            OriginalTunIngress::Shared(SharedTunPacket{bytes:ip.clone(),recycle:recycle.clone()}));
        assert_eq!((d.overflow,d.flow_evicted),(0,0));
    }
    let small=datagram(9000,6,9);
    let d=enqueue_shared_tun_flow(&mut pending,key,route.clone(),small.len(),Some(&small),||
        OriginalTunIngress::Shared(SharedTunPacket{bytes:small.clone(),recycle:recycle.clone()}));
    assert_eq!((d.overflow,d.flow_evicted),(0,1));
    let q=&pending[&key];assert_eq!(q.packets.len(),8);assert_eq!(q.queued_bytes,320);
    let order:Vec<_>=q.packets.iter().map(|p|match &p.packet{
        OriginalTunIngress::Shared(v)=>v.as_slice()[39],_=>unreachable!(),
    }).collect();
    assert_eq!(order,vec![0,1,2,3,4,5,6,9]);
    let d=enqueue_shared_tun_flow(&mut pending,key,route.clone(),small.len(),Some(&small),||
        panic!("equal share must not materialize"));
    assert_eq!((d.overflow,d.flow_evicted),(1,0));
    let udp=datagram(9000,17,10);
    let d=enqueue_shared_tun_flow(&mut pending,key,route.clone(),udp.len(),Some(&udp),||
        OriginalTunIngress::Shared(SharedTunPacket{bytes:udp.clone(),recycle:recycle.clone()}));
    assert_eq!((d.overflow,d.flow_evicted),(0,1));
    let mut fragment=udp.clone();fragment[6]=0x20;
    assert!(shared_tun_flow_key(&fragment).is_none());
    let d=enqueue_shared_tun_flow(&mut pending,key,route,fragment.len(),Some(&fragment),||
        panic!("fragment must not evict"));
    assert_eq!((d.overflow,d.flow_evicted),(1,0));
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn run_shared_tun_reader(router:Arc<SharedTunReader>,recycle_recv:Receiver<Vec<u8>>){
    // Existing native nonblocking TUN batch API: at most 8 ready frames,
    // never wait to fill the batch. These kernel receive slots are reused.
    let owned_ingress=std::env::var_os("WBD_M0_ARCH_L1").as_deref()==Some(std::ffi::OsStr::new("1"));
    #[cfg(target_os="linux")]
    let mut gso_rx=router.gso_rx_mtu.map(|mtu|wbd_platform::linux_tun_sink::TunRxGso::new(mtu).expect("checked GSO MTU"));
    #[cfg(target_os="linux")]
    let mut gso_route:Option<SharedTunRoute>=None;
    let mut scratch:[Vec<u8>;8]=std::array::from_fn(|_|if owned_ingress{Vec::new()}else{vec![0u8;M0_TUN_IPV4_MAX]});
    let mut spill=if owned_ingress{vec![0u8;M0_TUN_IPV4_MAX-2048]}else{Vec::new()};
    if owned_ingress{eprintln!("WBD_M0_ARCH_L1 active=1 direct_owned_tun_read=1");}
    let mut pending=HashMap::<[u8;4],PendingSharedTunRoute>::new();
    let h3240_observe=cfg!(target_os="linux")&&(router.gso_rx_mtu.is_some()||std::env::var_os("WBD_H3240_TUN_RX_OBSERVE").as_deref()==Some(std::ffi::OsStr::new("1")));
    let h3240_cpu=h3240_observe.then(owner_thread_cpu_ns);
    let mut h3240_observed=0u64;let mut h3240_valid=0u64;
    // Cold diagnostic opt-in. This worker already owns the verified /32
    // route table: no new per-packet Go bridge, timer, mutex, or unbounded
    // packet cache. All extra accounting is disabled in normal production.
    let lease_diag_enabled=std::env::var("WBD_SHARED_TUN_ROUTE_DIAG")
        .ok().as_deref()==Some("1");
    let mut lease_diag=BTreeMap::<[u8;4],SharedTunLeaseQueueDiag>::new();
    let fd=router.tun.readiness_fd();
    while !router.stop.load(Ordering::Acquire){
        if router.routes.lock().map_or(true,|routes|routes.is_empty()){
            #[cfg(target_os="linux")]
            if let Some(state)=gso_rx.as_mut(){router.retired_drops.fetch_add(state.discard() as u64,Ordering::Relaxed);gso_route=None;}
            let old=std::mem::take(&mut pending);
            router.retired_drops.fetch_add(
                old.values().map(|q|q.packets.len() as u64).sum::<u64>(),Ordering::Relaxed);
            thread::sleep(Duration::from_millis(5));
            continue
        }
        router.note_dispatch(flush_shared_tun(&mut pending));
        #[cfg(target_os="linux")]
        let carrying=if let Some(state)=gso_rx.as_mut(){
            let active=router.routes.lock().ok().and_then(|r|r.get(&[0u8;4]).cloned()).filter(|r|r.alive.load(Ordering::Acquire)&&r.native_tcp.is_some());
            if state.pending(){
                if !active.as_ref().zip(gso_route.as_ref()).is_some_and(|(a,b)|a.generation==b.generation&&Arc::ptr_eq(&a.alive,&b.alive)){
                    router.retired_drops.fetch_add(state.discard() as u64,Ordering::Relaxed);gso_route=None;continue
                }
            }else{
                gso_route=active;
                if gso_route.is_none(){thread::sleep(Duration::from_millis(1));continue}
            }
            state.pending()
        }else{false};
        #[cfg(not(target_os="linux"))]
        let carrying=false;
        if !carrying&&!loop_readiness(fd,&router.stop,if pending.is_empty(){10}else{1}){continue}
        let read=if owned_ingress{
            for slot in &mut scratch{
                if slot.capacity()==0{*slot=recycle_recv.try_recv().unwrap_or_default();}
            }
            router.tun.read_owned_ready_batch(router.generation,&mut scratch,&mut spill)
        }else{
            let [a,b,c,d,e,f,g,h]=&mut scratch;
            let mut slots=[
                a.as_mut_slice(),b.as_mut_slice(),c.as_mut_slice(),d.as_mut_slice(),
                e.as_mut_slice(),f.as_mut_slice(),g.as_mut_slice(),h.as_mut_slice(),
            ];
            #[cfg(target_os="linux")]
            {if let Some(state)=gso_rx.as_mut(){router.tun.read_gso_ready_batch(router.generation,&mut slots,state)}
            else{router.tun.read_ready_batch(router.generation,&mut slots)}}
            #[cfg(not(target_os="linux"))]
            {router.tun.read_ready_batch(router.generation,&mut slots)}
        };
        let batch=match read{
            Ok(batch)=>batch,
            Err(TunError::Stopped)=>break,
            Err(_)=>{
                #[cfg(target_os="linux")]
                if gso_rx.as_ref().is_some_and(|s|s.stats.fatal_offload){
                    // A scoped opt-in driver incapable of this real kernel
                    // metadata must not silently discard further skb groups.
                    // Fail the logical client session and let normal owner
                    // Stop release the FD. Disable opt-in and cold restart;
                    // never toggle offload while partial packets are queued.
                    eprintln!("H3240_TUN_RX_OFFLOAD_FATAL action=stop_shared_owner cold_restart_without_optin_required=1");
                    if let Some(logical)=gso_route.as_ref().and_then(|r|r.native_tcp.as_ref()){logical.abort();}
                    router.stop.store(true,Ordering::Release);break
                }
                continue
            },
        };
        if h3240_observe{h3240_observed+=batch.observed as u64;}
        for i in 0..batch.observed{
            let len=match batch.entry(i){
                Some(TunReadyEntry::UntrustedIpv4{len}) if len>=20=>len,
                _=>continue,
            };
            if h3240_observe{h3240_valid+=1;}
            let mut destination=[0u8;4];
            destination.copy_from_slice(&scratch[i][16..20]);
            let selected=router.routes.lock().ok().and_then(|routes|
                routes.get(&destination).map(|r|(destination,r.clone()))
                .or_else(||routes.get(&[0u8;4]).map(|r|([0u8;4],r.clone()))));
            let Some((key,route))=selected else{
                router.unrouted.fetch_add(1,Ordering::Relaxed);
                #[cfg(target_os="linux")]
                if let Some(state)=gso_rx.as_mut(){router.retired_drops.fetch_add(state.discard() as u64,Ordering::Relaxed);gso_route=None;}
                continue
            };
            #[cfg(target_os="linux")]
            if let Some(state)=gso_rx.as_mut(){
                if key!=[0u8;4]||!gso_route.as_ref().is_some_and(|old|old.generation==route.generation&&Arc::ptr_eq(&old.alive,&route.alive)&&route.alive.load(Ordering::Acquire)){
                    router.retired_drops.fetch_add(1+state.discard() as u64,Ordering::Relaxed);gso_route=None;continue
                }
            }
            // Only the existing fair-flow identity is borrowed during admission.
            // L1 transfers the buffer already filled by TUN; ordinary frames
            // no longer copy from scratch to an intermediate Vec.
            let delta=if owned_ingress{
                let mut header=[0u8;64];
                let hlen=len.min(header.len());
                header[..hlen].copy_from_slice(&scratch[i][..hlen]);
                let fair_ip=(route.flow_fair||route.send.is_work()).then_some(&header[..hlen]);
                enqueue_shared_tun_flow(&mut pending,key,route,len,fair_ip,||{
                    OriginalTunIngress::Shared(SharedTunPacket{
                        bytes:std::mem::take(&mut scratch[i]),recycle:router.recycle_send.clone(),
                    })
                })
            }else{
                let fair_ip=(route.flow_fair||route.send.is_work()).then_some(&scratch[i][..len]);
                enqueue_shared_tun_flow(&mut pending,key,route,len,fair_ip,||{
                    let mut bytes=recycle_recv.try_recv()
                        .unwrap_or_else(|_|Vec::with_capacity(2048));
                    bytes.clear();
                    bytes.extend_from_slice(&scratch[i][..len]);
                    OriginalTunIngress::Shared(SharedTunPacket{
                        bytes,recycle:router.recycle_send.clone(),
                    })
                })
            };
            if lease_diag_enabled{
                let stats=lease_diag.entry(key).or_default();
                stats.offered+=1;
                stats.direct_delivered+=delta.delivered;
                stats.downstream_full+=delta.backpressure;
                stats.pending_overflow+=delta.overflow+delta.flow_evicted;
                stats.flow_evicted+=delta.flow_evicted;
                stats.pending_byte_limit+=delta.byte_limit;
                if let Some(q)=pending.get(&key){
                    stats.pending_peak_packets=stats.pending_peak_packets.max(q.packets.len());
                    stats.pending_peak_bytes=stats.pending_peak_bytes.max(q.queued_bytes);
                }
            }
            router.note_dispatch(delta);
        }
    }
    if lease_diag_enabled{
        for (ip,st) in lease_diag{
            eprintln!("M0_SHARED_TUN_LEASE_QUEUE_DIAG ip={}.{}.{}.{} offered={} direct_delivered={} downstream_full={} pending_overflow={} pending_byte_limit={} pending_peak_packets={} pending_peak_bytes={} flow_evicted={}",
                ip[0],ip[1],ip[2],ip[3],st.offered,st.direct_delivered,
                st.downstream_full,st.pending_overflow,st.pending_byte_limit,
                st.pending_peak_packets,st.pending_peak_bytes,st.flow_evicted);
        }
    }
    let remaining:usize=pending.values().map(|q|q.packets.len()).sum();
    router.retired_drops.fetch_add(remaining as u64,Ordering::Relaxed);
    #[cfg(target_os="linux")]
    if let Some(mut state)=gso_rx{
        router.retired_drops.fetch_add(state.discard() as u64,Ordering::Relaxed);
        eprintln!("H3240_TUN_RX_GSO_STOP {:?}",state.stats);
    }
    if let Some(cpu)=h3240_cpu{eprintln!("H3240_TUN_RX_READER_STOP gso={} logical_observed={} logical_valid={} reader_cpu_ns={}",router.gso_rx_mtu.is_some(),h3240_observed,h3240_valid,owner_thread_cpu_ns().saturating_sub(cpu));}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_shared_tun_open(
    fd:i32,name:*const u8,name_len:usize,out:*mut u64
)->i32{unsafe{shared_tun_open_impl(fd,name,name_len,out,None)}}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_shared_tun_open_gso(
    fd:i32,name:*const u8,name_len:usize,out:*mut u64,max_packet:u32
)->i32{
    if !cfg!(target_os="linux")||!(576..=65535).contains(&max_packet)||
        std::env::var_os("WBD_H3240_TUN_RX_GSO").as_deref()!=Some(std::ffi::OsStr::new("1"))||
        ["WBD_M0_ARCH_L1","WBD_M0_ARCH_L3"].iter().any(|key|std::env::var_os(key).as_deref()==Some(std::ffi::OsStr::new("1"))){return INVALID}
    unsafe{shared_tun_open_impl(fd,name,name_len,out,Some(max_packet as usize))}
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
unsafe fn shared_tun_open_impl(fd:i32,name:*const u8,name_len:usize,out:*mut u64,gso_rx_mtu:Option<usize>)->i32{
    if fd<3||name.is_null()||name_len==0||name_len>15||out.is_null(){
        return INVALID
    }
    let Ok(name)=std::str::from_utf8(unsafe{std::slice::from_raw_parts(name,name_len)})
    else{return INVALID};
    let Ok(owned)=unsafe{BorrowedFd::borrow_raw(fd)}.try_clone_to_owned()
    else{return INVALID};
    let Ok(mut map)=shared_tun_registry().lock()else{return BAD_STAGE};
    // One physical TUN reader per original Go process (server OR client).
    // Multiple generation owners must not independently dequeue one fd.
    if !map.is_empty(){return BAD_STAGE}
    static NEXT:AtomicU32=AtomicU32::new(1);
    let gen=NEXT.fetch_add(1,Ordering::AcqRel);
    if gen==0||gen==u32::MAX{return FULL}
    let Ok(tun)=ScopedTunSink::from_owned_fd(owned,gen,name)else{return INVALID};
    #[cfg(target_os="linux")]
    if gso_rx_mtu.is_some()&&!tun.has_vnet_header(){return INVALID}
    let handle=(u64::from(gen)<<32)|0x5455u64;
    let (recycle_send,recycle_recv)=mpsc::sync_channel::<Vec<u8>>(128);
    let router=Arc::new(SharedTunReader{
        generation:gen,tun:Arc::new(tun),gso_rx_mtu,
        cpu_pool:server_cpu::ServerCpuPool::current(),
        routes:Mutex::new(HashMap::with_capacity(32)),
        #[cfg(target_os="linux")]
        kernel_lease_mtu:Mutex::new(lease_route_mtu::KernelLeaseMtu::new(gen)),
        stop:Arc::new(AtomicBool::new(false)),
        worker:Mutex::new(None),
        delivered:AtomicU64::new(0),unrouted:AtomicU64::new(0),
        backpressure:AtomicU64::new(0),
        queue_full_drops:AtomicU64::new(0),queue_byte_drops:AtomicU64::new(0),
        queue_age_drops:AtomicU64::new(0),retired_drops:AtomicU64::new(0),
        recycle_send,
    });
    // L3 is a client-only experimental process: the authenticated TX
    // generation consumes the original shared FD, not a second reader.
    if std::env::var_os("WBD_M0_ARCH_L3").as_deref()==Some(std::ffi::OsStr::new("1")){
        map.insert(handle,router);
        unsafe{out.write(handle)};
        eprintln!("WBD_M0_ARCH_L3_READER mode=direct no_dispatch_thread=1");
        return OK
    }
    let worker_router=Arc::clone(&router);
    let Ok(worker)=thread::Builder::new().name("wbd-v4-shared-tun-reader".into())
        .spawn(move||run_shared_tun_reader(worker_router,recycle_recv))
    else{return INVALID};
    let Ok(mut slot)=router.worker.lock()else{
        router.stop.store(true,Ordering::Release);
        let _=worker.join();
        return BAD_STAGE
    };
    *slot=Some(worker);
    drop(slot);
    map.insert(handle,router);
    unsafe{out.write(handle)};
    OK
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_shared_tun_close(handle:u64)->i32{
    let Ok(mut registry)=shared_tun_registry().lock()else{return BAD_STAGE};
    let Some(router)=registry.get(&handle).cloned()else{return UNKNOWN};
    let Ok(routes)=router.routes.lock()else{return BAD_STAGE};
    if !routes.is_empty(){return BAD_STAGE}
    #[cfg(target_os="linux")]
    {
        let Ok(mut kernel)=router.kernel_lease_mtu.lock()else{return STOP_INCOMPLETE};
        if kernel.close().is_err(){return STOP_INCOMPLETE}
    }
    drop(routes);
    router.stop.store(true,Ordering::Release);
    let Ok(mut worker)=router.worker.lock()else{return STOP_INCOMPLETE};
    if let Some(join)=worker.take(){
        if join.join().is_err(){return STOP_INCOMPLETE}
    }
    router.tun.begin_stop();
    if router.tun.stop_until(Instant::now())!=StopResult::Drained{
        return STOP_INCOMPLETE
    }
    eprintln!("V4_PUBLIC_SHARED_TUN_STOP generation={} routed={} unrouted={} backpressure={} reader_joined=1 queue_full_drops={} retired_drops={} queue_byte_drops={} queue_age_drops={}",
        router.generation,router.delivered.load(Ordering::Relaxed),
        router.unrouted.load(Ordering::Relaxed),
        router.backpressure.load(Ordering::Relaxed),
        router.queue_full_drops.load(Ordering::Relaxed),
        router.retired_drops.load(Ordering::Relaxed),
        router.queue_byte_drops.load(Ordering::Relaxed),
        router.queue_age_drops.load(Ordering::Relaxed));
    registry.remove(&handle);
    OK
}
// H2437: Game remains latency-oriented; Normal uses 1024 on both ends.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn shared_tun_product_inbox_slots()->usize{128}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h2836_split_ingress()->bool{
    cfg!(feature="m0_v4_probe")&&std::env::var_os("WBD_M0_H2836_SPLIT").as_deref()==Some(std::ffi::OsStr::new("1"))
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h2836_native_inbox_slots()->usize{
    if std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()==Some(std::ffi::OsStr::new("1"))&&
        std::env::var_os("WBD_M0_NATIVE_INBOX_DOUBLE").as_deref()==Some(std::ffi::OsStr::new("1")){2048}else{1024}
}
#[cfg(all(test,target_os="linux",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn m0_plan029_linux_game_default_128(){
    assert_eq!(shared_tun_product_inbox_slots(),128);
}

// H3205/H3212: 32 elastic-exclusive seats where the existing shared-TUN
// classified admission has qualified. Preserve explicit override and original
// shared TCP credits. Dedicated FIFO, direct RX delivery and Windows differ.
fn h3205_elastic_reserve(eligible:bool,platform:bool,value:Option<&std::ffi::OsStr>)->usize{
    if !eligible||!platform{return 0}
    match value.unwrap_or_else(||std::ffi::OsStr::new("32")).to_str(){
        Some("32")=>32,Some("64")=>64,Some("128")=>128,_=>0,
    }
}
// H3212: measured Normal shared-TUN uplink and downlink improvement plus
// exact Android native qualification permits the same default on both ends.
// H3254: real no-probe Game2 allows the default reserve on both Linux
// shared-TUN roles; H3261 narrows Game4 to the client with ACTUAL installed
// authenticated fixed FEC. Off did not benefit in the no-probe guard.
// Game4 server remains explicit after the measured downlink tradeoff.
// Android Game and other scopes retain original explicit all-shared behavior.
// Default only after the cold, TLS-authorized actual FEC adapter install.
// Explicit1 preserves the prior Linux-client-only experiment; explicit0
// (or invalid value) restores the original classified queue.
fn h3277_game_tcp_admission_requested(lanes:usize,actual_game_fec:bool,value:Option<&std::ffi::OsStr>)->bool{
    value.map_or(lanes==4&&actual_game_fec,|v|v==std::ffi::OsStr::new("1"))
}
#[cfg(test)]
#[test]
fn h3277_game_tcp_admission_default_scope_and_escape(){
    use std::ffi::OsStr;
    assert!(h3277_game_tcp_admission_requested(4,true,None));
    assert!(!h3277_game_tcp_admission_requested(4,false,None));
    assert!(!h3277_game_tcp_admission_requested(2,true,None));
    assert!(!h3277_game_tcp_admission_requested(2,false,None));
    assert!(!h3277_game_tcp_admission_requested(4,true,Some(OsStr::new("0"))));
    assert!(!h3277_game_tcp_admission_requested(4,true,Some(OsStr::new("invalid"))));
    assert!(h3277_game_tcp_admission_requested(2,false,Some(OsStr::new("1"))));
}
fn h3254_game_shared_default(lanes:usize,server:bool,linux:bool,actual_game_fec:bool)->bool{
    linux&&(lanes==2||lanes==4&&!server&&actual_game_fec)
}
#[cfg(test)]
#[test]
fn h3254_game_reserve_role_lane_and_platform_scope(){
    use std::ffi::OsStr;
    for fixed in [false,true]{
        assert!(h3254_game_shared_default(2,false,true,fixed));
        assert!(h3254_game_shared_default(2,true,true,fixed));
        assert!(!h3254_game_shared_default(4,true,true,fixed));
        for server in [false,true]{
            assert!(!h3254_game_shared_default(3,server,true,fixed));
            assert!(!h3254_game_shared_default(2,server,false,fixed));
            assert!(!h3254_game_shared_default(4,server,false,fixed));
        }
    }
    assert!(h3254_game_shared_default(4,false,true,true));
    assert!(!h3254_game_shared_default(4,false,true,false));
    let eligible=h3254_game_shared_default(4,false,true,true);
    assert_eq!(h3212_elastic_scope(eligible,true,false,None),32);
    for (value,wanted) in [("0",0),("32",32),("64",64),("128",128)]{
        assert_eq!(h3212_elastic_scope(eligible,true,false,Some(OsStr::new(value))),wanted);
    }
    assert_eq!(h3212_elastic_scope(h3254_game_shared_default(4,true,true,true),true,false,None),0);
    assert_eq!(h3212_elastic_scope(h3254_game_shared_default(4,true,true,true),true,true,None),32);
    assert_eq!(h3212_elastic_scope(h3254_game_shared_default(4,false,true,false),true,false,None),0);
}
fn h3212_elastic_scope(qualified_default:bool,platform:bool,all:bool,value:Option<&std::ffi::OsStr>)->usize{
    h3205_elastic_reserve(qualified_default||all,platform,value)
}
fn h3206_shared_elastic_reserve(qualified_default:bool)->usize{
    let all=std::env::var_os("WBD_H3206_ELASTIC_ALL_SHARED").as_deref()==Some(std::ffi::OsStr::new("1"));
    h3212_elastic_scope(qualified_default,cfg!(any(target_os="linux",target_os="android")),all,std::env::var_os("WBD_H3188_ELASTIC_RESERVE").as_deref())
}
// H3254: production quality selection. The full metadata scheduler is
// default for the measured Normal client source path; server remains
// experimentally selectable explicitly. Original exclusions still apply.
fn h3254_echo_requested(server:bool,value:Option<&std::ffi::OsStr>)->bool{
    value.map_or(!server,|v|v==std::ffi::OsStr::new("1"))
}
#[cfg(test)]
#[test]
fn h3254_echo_client_default_and_override(){
    use std::ffi::OsStr;
    assert!(h3254_echo_requested(false,None));
    assert!(!h3254_echo_requested(true,None));
    for server in [false,true]{
        assert!(h3254_echo_requested(server,Some(OsStr::new("1"))));
        assert!(!h3254_echo_requested(server,Some(OsStr::new("0"))));
        assert!(!h3254_echo_requested(server,Some(OsStr::new("bad"))));
    }
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_shared_tun_bind(
    handle:u64,router_handle:u64
)->i32{
    let Ok(router)=shared_tun_reader(router_handle)else{return UNKNOWN};
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_some()||
       e.shared_tun.is_some(){return BAD_STAGE}
    if router.gso_rx_mtu.is_some()&&(e.server_side||std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()!=Some(std::ffi::OsStr::new("1"))){return BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    if e.game_joined{return BAD_STAGE}
    // Rust requires the verified original-Go /32 lease to have been bound
    // BEFORE any client/server worker or kernel read may start. On server
    // it is the O(1) destination route; on client default routing is keyed
    // at reserved zero, so a new authenticated generation atomically takes
    // all destinations without a second destructive TUN reader.
    let Some(lease)=e.client_lease_ipv4 else{return BAD_STAGE};
    let ip=if e.server_side{lease}else{[0u8;4]};
    if std::env::var_os("WBD_M0_ARCH_L3").as_deref()==Some(std::ffi::OsStr::new("1"))&&e.server_side{return BAD_STAGE}
    // Cold readback confirms the exact Normal client/server queue size once,
    // before native M4 activation; no per-DATA probe or heap growth loop.
    // H2437: 1024 on both Normal endpoints. Explicit paired-TCP
    // capacity experiment only; never alter Game or nondual Normal.
    let inbox_slots=if h2836_split_ingress()&&std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()==Some(std::ffi::OsStr::new("1")){
        h2836_native_inbox_slots()/2
    }else{h2836_native_inbox_slots()};
    eprintln!("M0_PLAN029_NATIVE_INBOX_BOUND role={} generation={} slots={} probe_only=0 flow_fair=1",
        if e.server_side{"server"}else{"client"},e.generation,inbox_slots);
    let middle_fair=e.server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3180_FLOW_FAIR").as_deref()==Some(std::ffi::OsStr::new("1"))&&std::env::var_os("WBD_H3174_SHARDS").as_deref()==Some(std::ffi::OsStr::new("1"))&&server_cpu::owner_split_mode_is("A");
    let elastic_extra=h3206_shared_elastic_reserve(true);
    let priority=!e.server_side&&std::env::var_os("WBD_H3218_UPLINK_PRIORITY").as_deref()==Some(std::ffi::OsStr::new("1"));
    let sparse=!e.server_side&&std::env::var_os("WBD_H3221_SPARSE_UDP_ADMISSION").map_or(cfg!(any(target_os="linux",target_os="android")),|v|v==std::ffi::OsStr::new("1"));
    // H3247 scheduling-only candidate on original full shared metadata.
    // Exclude legacy priority, Local prefix, owned/truncated metadata and
    // alternative source ownership until separately qualified. No rate cap,
    // no new credit, no physical queue or FEC policy change.
    let echo_requested=h3254_echo_requested(e.server_side,std::env::var_os("WBD_H3247_ECHO_READY").as_deref());
    let echo=echo_requested&&!middle_fair&&!priority&&
        !["WBD_H3218_UPLINK_PRIORITY","WBD_H3239_LOCAL_RELAY_READY","WBD_M0_ARCH_L1","WBD_M0_ARCH_L3","WBD_H3240_TUN_RX_GSO","WBD_M0_H2836_SPLIT"]
            .iter().any(|key|std::env::var_os(key).as_deref()==Some(std::ffi::OsStr::new("1")))&&
        crate::v4_uplink_wire_budget::linux_relay_configured_rate().is_none();
    if echo_requested&&!echo{eprintln!("H3247_ECHO_READY_EXCLUDED role={} carrier=normal",if e.server_side{"server"}else{"client"});}
    // H3273 original shared authenticated Middle FIFO on Linux server
    // and Linux/Android clients. Server H3272 scope is unchanged. Client
    // composition preserves validated Local echo and Elastic sparse metadata,
    // service turn, reserve, and same logical-owner mailbox on handoff.
    let middle_platform=if e.server_side{cfg!(target_os="linux")}else{cfg!(any(target_os="linux",target_os="android"))};
    let middle_admission_requested=middle_platform&&
        std::env::var_os("WBD_H3271_MIDDLE_ADMISSION").map_or(true,|v|v==std::ffi::OsStr::new("1"));
    let middle_common=middle_platform&&!priority&&!middle_fair&&!h2836_split_ingress()&&
        std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()==Some(std::ffi::OsStr::new("1"))&&
        !["WBD_H3174_SHARDS","WBD_H3180_FLOW_FAIR","WBD_H3218_UPLINK_PRIORITY","WBD_M0_ARCH_L1","WBD_M0_ARCH_L3"]
            .iter().any(|key|std::env::var_os(key).as_deref()==Some(std::ffi::OsStr::new("1")));
    let middle_scope=middle_common&&if e.server_side{!echo&&!sparse}else{
        router.gso_rx_mtu.is_none()&&crate::v4_uplink_wire_budget::linux_relay_configured_rate().is_none()&&
        !["WBD_H3239_LOCAL_RELAY_READY","WBD_H3240_TUN_RX_GSO","WBD_M0_H2836_SPLIT"]
            .iter().any(|key|std::env::var_os(key).as_deref()==Some(std::ffi::OsStr::new("1")))
    };
    let middle_admission=middle_scope&&middle_admission_requested;
    if !middle_scope&&middle_admission_requested{eprintln!("H3271_MIDDLE_ADMISSION_EXCLUDED role={} carrier=normal",if e.server_side{"server"}else{"client"});}
    let (sender,receiver)=if middle_admission&&e.server_side{
        eprintln!("H3271_MIDDLE_ADMISSION_START carrier=normal role=server margin=32 represented=8");
        work_mailbox::channel_with_middle_admission(inbox_slots,ingress_work_meta_middle_admission,elastic_extra,true)
    }else if middle_admission{
        eprintln!("H3271_MIDDLE_ADMISSION_START carrier=normal role=client margin=32 represented=8");
        if echo{eprintln!("H3247_ECHO_READY_START carrier=normal role=client");}
        if sparse{eprintln!("H3221_SPARSE_UDP_ADMISSION_START carrier=normal role=client");}
        let meta=if echo{ingress_work_meta_client_middle_echo}else if sparse{ingress_work_meta_client_middle_sparse}else{ingress_work_meta_middle_admission};
        work_mailbox::channel_with_client_middle_admission(inbox_slots,meta,elastic_extra,sparse,echo)
    }else if echo{
        eprintln!("H3247_ECHO_READY_START carrier=normal role={}",if e.server_side{"server"}else{"client"});
        if sparse{eprintln!("H3221_SPARSE_UDP_ADMISSION_START carrier=normal role=client");}
        work_mailbox::channel_with_echo_ready(inbox_slots,ingress_work_meta_echo_ready,false,elastic_extra,false,sparse,true)
    }else if priority||sparse{
        if priority{eprintln!("H3218_UPLINK_SHARED_PRIORITY_START carrier=normal role=client");}
        if sparse{eprintln!("H3221_SPARSE_UDP_ADMISSION_START carrier=normal role=client");}
        work_mailbox::channel_with_uplink_options(inbox_slots,ingress_work_meta_uplink_priority,false,elastic_extra,priority,sparse)
    }else if elastic_extra!=0{work_mailbox::channel_with_elastic_reserve(inbox_slots,if middle_fair{ingress_work_meta_middle_fair}else{ingress_work_meta},middle_fair,elastic_extra)}
        else if middle_fair{work_mailbox::channel_with_middle_fair(inbox_slots,ingress_work_meta_middle_fair,true)}else{work_mailbox::channel(inbox_slots,ingress_work_meta)};
    e.shared_tun=Some(SharedTunSession{
        router:router_handle,generation:e.generation,ip,authenticated_lease:lease,business_mtu:None,
        alive:Arc::new(AtomicBool::new(true)),
        sender,receiver:Some(receiver),native_tcp:None,
        tx_cpu:if e.server_side{Some(router.cpu_pool.reserve(lease))}else{router.cpu_pool.reserve_client(lease)},qos_small:e.qos_small,publish_pending:false,
    });
    // Cold bind itself is not active authority. The exact native loop's
    // successful startup publishes this mapping atomically. Server uses
    // its authenticated /32; client uses its one verified default route.
    // Failed worker startup never replaces a healthy old generation.
    drop(router);
    h3288_configure_bulk_pressure(&mut e)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_tun_ingress_worker(
    cell:Arc<Mutex<Entry>>,tun:Arc<ScopedTunSink>,stop:Arc<AtomicBool>,
    generation:u32,send:WorkTx<OriginalTunIngress>,
    tun_fd:i32
){
    use std::sync::mpsc::TrySendError;
    let mut scratch=vec![0u8;M0_TUN_IPV4_MAX];
    while !stop.load(Ordering::Acquire){
        if !loop_readiness(tun_fd,&stop,10){continue}
        // A source M1 slab exists BEFORE any destructive TUN read. The
        // original sixteen authenticated receipt slots remain inaccessible.
        let loan={
            let Ok(mut e)=cell.lock()else{break};
            if e.phase!=PH_ACTIVE{break}
            #[cfg(feature="fec2_product_record")]
            let floor=if e.rx_feedback.is_some()
                && e.fixed_pending.is_none()&&e.fixed_applied.is_none(){
                M0_NORMAL_FEEDBACK_SLAB_RESERVE
            }else{0};
            #[cfg(not(feature="fec2_product_record"))]
            let floor=0;
            e.arena.allocate_preserving(floor)
        };
        let Ok(mut slab)=loan else{
            thread::sleep(Duration::from_micros(100));
            continue
        };
        let batch={let mut slots=[&mut scratch[..]];
            tun.read_ready_batch(generation,&mut slots)};
        let msg=match batch{
            Ok(batch)=>match batch.entry(0){
                Some(TunReadyEntry::UntrustedIpv4{len}) if len<=M0_SMALL_ARENA_PAYLOAD=>{
                    slab.writable()[14..14+len].copy_from_slice(&scratch[..len]);
                    Some(OriginalTunIngress::Small(slab,len))
                },
                Some(TunReadyEntry::UntrustedIpv4{len})=>{
                    // Jumbo uses the existing bounded LINK source path;
                    // no speculative M1 slot is retained for its heap copy.
                    drop(slab);
                    Some(OriginalTunIngress::Jumbo(scratch[..len].to_vec()))
                },
                Some(TunReadyEntry::Rejected)=>None,
                _=>None,
            },
            Err(TunError::Stopped)=>break,
            Err(_)=>None,
        };
        let Some(mut msg)=msg else{continue};
        // Exact finite backpressure: if 512-item inbox is full, RETAIN the
        // already kernel-consumed packet rather than discarding identity.
        // Stop breaks the wait and drops every real owned M1 buffer.
        loop{
            if stop.load(Ordering::Acquire){return}
            match send.try_send(msg){
                Ok(())=>break,
                Err(TrySendError::Full(owned))=>{
                    msg=owned;
                    thread::sleep(Duration::from_micros(100));
                },
                Err(TrySendError::Disconnected(_))=>return,
            }
        }
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct LoopWorkers{
    shutdown:Arc<AtomicBool>,
    rx:JoinHandle<()>,
    tx:JoinHandle<()>,
    ingress:Option<JoinHandle<()>>,
    // Opt-in read-only monitor, never a packet owner.
    diagnostic:Option<JoinHandle<()>>,
    route_events:Option<Arc<wbd_platform::linux_route_events::RouteEvents>>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[repr(C)]
struct ClockTimespec {seconds:i64,nanoseconds:i64}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
unsafe extern "C" {
    fn clock_gettime(clock_id:c_int,raw:*mut ClockTimespec)->c_int;
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_kernel_monotonic_ns()->u64{
    // Same CLOCK_MONOTONIC as Python time.monotonic_ns in the 10ms
    // real-application bins, unlike process-relative loop_now().
    let mut t=ClockTimespec{seconds:0,nanoseconds:0};
    if unsafe{clock_gettime(1,&mut t)}!=0{return 0}
    u64::try_from(t.seconds).unwrap_or(0).saturating_mul(1_000_000_000)
        .saturating_add(u64::try_from(t.nanoseconds).unwrap_or(0))
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) fn owner_thread_cpu_ns()->u64{
    let mut sample=ClockTimespec{seconds:0,nanoseconds:0};
    // Linux CLOCK_THREAD_CPUTIME_ID=3, measures ONLY this original Rust
    // worker's CPU, excluding Go injector/receiver goroutines and sleeps.
    if unsafe{clock_gettime(3,&mut sample)}!=0{return 0}
    u64::try_from(sample.seconds).unwrap_or(0).saturating_mul(1_000_000_000)
        .saturating_add(u64::try_from(sample.nanoseconds).unwrap_or(0))
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) fn loop_now()->MonoNs{
    static START:OnceLock<Instant>=OnceLock::new();
    MonoNs(START.get_or_init(Instant::now).elapsed().as_nanos().min(u64::MAX as u128) as u64)
}

#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
mod stage_probe {
    use super::{Instant,OnceLock,owner_thread_cpu_ns};
    use std::cell::{RefCell,Cell};
    #[derive(Clone,Copy)]
    pub(super) enum Stage { RxReceive,RxConsume,RxOffer,Queue,QueuePrefix,Middle,MiddleBatch,Service,OwnerFlush,StageOutput,TxSeal,FecSource,FecDue,TxDriver,TxSettle,Receipt,Repair }
    const N:usize=17;
    const NAMES:[&str;N]=["rx_receive","rx_consume","rx_offer","queue","queue_prefix","middle","middle_batch","service","owner_flush","stage_output","tx_seal_inclusive","fec_source","fec_due","tx_driver","tx_settle","receipt","repair"];
    #[derive(Clone,Copy,Default)]
    struct Stat{calls:u64,inputs:u64,outputs:u64,samples:u64,sample_inputs:u64,wall_ns:u64,cpu_ns:u64,max_wall_ns:u64}
    thread_local!{static TOTAL:RefCell<[Stat;N]>=RefCell::new([Stat::default();N]);static LAST_REPORT:Cell<Option<Instant>>=Cell::new(None);}
    #[inline]
    fn enabled()->bool{
        if !cfg!(feature="m0_v4_probe"){return false}
        static ENABLED:OnceLock<bool>=OnceLock::new();
        *ENABLED.get_or_init(||std::env::var_os("WBD_M0_STAGE_PROBE").as_deref()==Some(std::ffi::OsStr::new("1")))
    }
    pub(super) struct Scope{index:Option<usize>,start:Option<(Instant,u64,usize)>,output:usize}
    impl Scope{
        pub(super) fn new(stage:Stage,input:usize)->Self{
            if !enabled(){return Self{index:None,start:None,output:0}}
            let index=stage as usize;
            // Sample a deterministic sparse phase; report the true sample population.
            let sampled=TOTAL.with(|t|{let mut t=t.borrow_mut();let v=&mut t[index];
                v.calls+=1;v.inputs=v.inputs.saturating_add(input as u64);
                let n=v.calls-1;let phase=(n>>5).wrapping_mul(13)&31;
                n&31==phase});
            let start=sampled.then(||(Instant::now(),owner_thread_cpu_ns(),input));
            Self{index:Some(index),start,output:0}
        }
        pub(super) fn finish(mut self,output:usize){self.output=output;}
    }
    impl Drop for Scope{
        fn drop(&mut self){
            let Some(index)=self.index else{return};
            let measured=self.start.take().map(|(w,c,i)|(w.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,owner_thread_cpu_ns().saturating_sub(c),i));
            TOTAL.with(|t|{let mut t=t.borrow_mut();let v=&mut t[index];
                v.outputs=v.outputs.saturating_add(self.output as u64);
                if let Some((wall,cpu,input))=measured{
                    v.samples+=1;v.sample_inputs=v.sample_inputs.saturating_add(input as u64);
                    v.wall_ns=v.wall_ns.saturating_add(wall);v.cpu_ns=v.cpu_ns.saturating_add(cpu);
                    v.max_wall_ns=v.max_wall_ns.max(wall);
                }
            });
        }
    }
    pub(super) fn maybe_report(role:&str,generation:u32,thread:&str,thread_cpu:u64){
        if !enabled(){return}
        let now=Instant::now();let due=LAST_REPORT.with(|last|{if last.get().is_none_or(|t|now.duration_since(t)>=std::time::Duration::from_secs(1)){last.set(Some(now));true}else{false}});
        if due{report(role,generation,thread,"live",thread_cpu);}
    }
    pub(super) fn report(role:&str,generation:u32,thread:&str,phase:&str,thread_cpu:u64){
        if !enabled(){return}
        let clock=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        TOTAL.with(|t|{for (name,v) in NAMES.iter().zip(t.borrow().iter()){
            if v.calls!=0{eprintln!("WBD_M0_STAGE role={} generation={} thread={} phase={} clock_ns={} thread_cpu_ns={} stage={} calls={} inputs={} outputs={} samples={} sample_inputs={} wall_ns={} cpu_ns={} max_wall_ns={}",
                role,generation,thread,phase,clock,thread_cpu,name,v.calls,v.inputs,v.outputs,v.samples,v.sample_inputs,v.wall_ns,v.cpu_ns,v.max_wall_ns);}
        }});
    }
}

// Bounded M1 arena return servicing inside one authenticated DATA turn.
// Only Stop/report/quiescence/control paths may drain every outstanding item;
// an arbitrarily long backlog must not monopolize the per-session TX/RX lock.
// Arena::allocate already drains at most 64 before making a new loan.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const M0_DATA_RETURN_TURN_CAP:usize=64;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn drain_data_turn_returns(arena:&mut Arena)->usize{
    arena.drain_returns_bounded(M0_DATA_RETURN_TURN_CAP)
}

// Pure presentation policy: a duplicate cumulative ACK is allowed only
// after a new authenticated future interval in this RX batch. It is a
// low-rate TCP-like appearance hint, never a business delivery receipt.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[inline]
fn original_cosmetic_ack_due(changed:bool,authenticated_future:bool,
    sack_negotiated:bool,has_sack:bool,abandoned:bool)->bool{
    changed||authenticated_future||abandoned||(sack_negotiated&&has_sack)
}

// Only original M3 authenticated contiguous TCP spans may advance the
// presentation ACK, never the unauthenticated highest raw seq32.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
struct OriginalPresentationAck{
    next:u64,future:Vec<(u64,u64)>,stalled:Option<(u64,u64)>
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
impl OriginalPresentationAck{
    fn new(next:u64)->Self{Self{next,future:Vec::with_capacity(256),stalled:None}}
    fn verified(&mut self,start:u64,len:usize)->u32{
        let Some(end)=start.checked_add(len as u64)else{return self.next as u32};
        if end<=self.next{return self.next as u32}
        if start<=self.next{self.next=self.next.max(end)}
        else{
            // Consecutive verified future records form ONE SACK-like span.
            // The old one-entry-per-record 256 cap saturated after ~256
            // packets behind a single genuine hole and could never catch up.
            let at=self.future.partition_point(|(_,last)|*last<start);
            let(mut first,mut last)=(start,end);
            let mut until=at;
            while until<self.future.len() && self.future[until].0<=last{
                first=first.min(self.future[until].0);
                last=last.max(self.future[until].1);
                until+=1;
            }
            if until==at && self.future.len()>=2048{return self.next as u32}
            self.future.splice(at..until,std::iter::once((first,last)));
        }
        while let Some(&(first,end))=self.future.first(){
            if first>self.next{break}
            self.next=self.next.max(end);
            self.future.remove(0);
        }
        self.next as u32
    }
    // Cosmetic appearance only: authentic future spans may abandon a
    // persistent old hole; never marks an original M3 business byte delivered.
    fn abandon_stalled(&mut self,now:u64)->bool{
        let Some((_,end))=self.future.last().copied()else{
            self.stalled=None;return false
        };
        if self.stalled.is_none_or(|(seq,_)|seq!=self.next){
            self.stalled=Some((self.next,now));return false
        }
        if now.saturating_sub(self.stalled.unwrap().1)<250_000_000{return false}
        self.next=self.next.max(end);
        self.future.clear(); // bounded authentic positive spans
        self.stalled=None;
        true
    }
    fn sacks(&self)->Vec<wbd_platform::ipv4_tcp::SackRange32>{
        // One authenticated gap may have hundreds of subsequent records.
        // Four merged positive SACK intervals are enough to nominate the
        // earlier holes; never allocate or scan the outer repair cache.
        // Fresh authenticated positive spans bound the latest eligible
        // gaps. Oldest-four alone repeat stale hints after the first hole.
        self.future.iter().rev().take(4).map(|&(start,end)|
            wbd_platform::ipv4_tcp::SackRange32{
                start:start as u32,end:end as u32,
            }).collect()
    }
}
#[cfg(all(test,feature="fec2_product_record",target_os="linux"))]
mod original_presentation_ack_tests{
    use super::{OriginalPresentationAck,original_cosmetic_ack_due};
    #[test]
    fn r1_m0_cumulative_duplicate_ack_requires_new_authenticated_future(){
        let mut p=OriginalPresentationAck::new(100);
        assert!(!original_cosmetic_ack_due(false,false,false,false,false));
        assert_eq!(p.verified(140,20),100); // unique accepted M3 later
        assert!(original_cosmetic_ack_due(false,true,false,false,false));
        assert!(!original_cosmetic_ack_due(false,false,false,false,false));
        assert!(original_cosmetic_ack_due(false,false,true,true,false));
        assert!(original_cosmetic_ack_due(true,false,false,false,false));
        assert_eq!(p.verified(100,40),160);
        assert!(p.future.is_empty());
        assert!(!original_cosmetic_ack_due(false,false,false,false,false));
    }
    #[test]
    fn h501_unique_crypto_contiguous_only_not_raw_highwater(){
        let mut x=OriginalPresentationAck::new(1000);
        assert_eq!(x.verified(1200,100),1000);
        assert_eq!(x.verified(1000,100),1100);
        assert_eq!(x.verified(1100,100),1300);
        assert_eq!(x.verified(1300,10),1310);
    }
    #[test]
    fn h505_future_is_bounded_by_disjoint_gaps_not_256_adjacent_packets(){
        let mut x=OriginalPresentationAck::new(1000);
        for i in 0..600u64{
            assert_eq!(x.verified(2000+i*10,10),1000);
        }
        assert_eq!(x.future.len(),1);
        assert_eq!(x.future[0],(2000,8000));
        assert_eq!(x.verified(1000,1000),8000);
        assert!(x.future.is_empty());
        assert_eq!(x.verified(7000,20),8000); // duplicate never regresses
    }
    #[test]
    fn h533_stale_gap_abandon_rearms_following_authenticated_opportunity(){
        let mut x=OriginalPresentationAck::new(100);
        for i in 0..2100u64{x.verified(200+i*20,10);}
        assert_eq!(x.future.len(),2048);
        assert!(!x.abandon_stalled(1));
        assert!(!x.abandon_stalled(200_000_000));
        assert!(x.abandon_stalled(250_000_001));
        let last=200+2047*20+10;
        assert_eq!(x.next,last);
        assert!(x.sacks().is_empty());
        x.verified(last+100,10);
        assert!(!x.abandon_stalled(250_000_002));
        assert!(x.abandon_stalled(500_000_003));
        assert_eq!(x.next,last+110);
        x.verified(last+110,10);
        assert_eq!(x.next,last+120);
    }
    #[test]
    fn h2832_retains_and_merges_600_disjoint_positives(){
        let mut x=OriginalPresentationAck::new(1000);
        for i in 0..600u64{x.verified(1010+i*20,10);}
        assert_eq!(x.future.len(),600);
        for i in 0..600u64{x.verified(1000+i*20,10);}
        assert_eq!(x.next,13000);
        assert!(x.future.is_empty());
    }
    #[test]
    fn h515_real_authenticated_gap_exposes_sack_until_contiguous(){
        let mut x=OriginalPresentationAck::new(1000);
        assert_eq!(x.verified(1200,100),1000);
        assert_eq!(x.verified(1400,100),1000);
        let sacks=x.sacks();
        assert_eq!(sacks.len(),2);
        // First block is newest authenticated positive span (RFC SACK
        // ordering); older ACK head no longer monopolizes repeated hints.
        assert_eq!((sacks[0].start,sacks[0].end),(1400,1500));
        assert_eq!((sacks[1].start,sacks[1].end),(1200,1300));
        assert_eq!(x.verified(1000,200),1300);
        assert_eq!(x.sacks().len(),1);
        assert_eq!(x.verified(1300,100),1500);
        assert!(x.sacks().is_empty());
    }
}
// Do not hold global registry lock while M4 RX preflight ignores unrelated
// RST/ACK or polls for up to 750ms. M4 receives directly into the already
// allocated ORIGINAL M1 UniqueBuffer via recvmmsg and checks trusted tuple and
// TCP checksum. On reentry the ONLY decrypt/PN/LINK/TUN path is the original
// Rust ScopedOwner. Stop joins worker before owner/slab/driver retirement.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
// Only a successfully authenticated (AEAD and unique PN) Normal/off LINK
// admission may advance the seq32 reference. A raw TCP tuple/checksum/seq
// is not proof: an attacker could otherwise jump the 64-bit high-water mark.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn authenticated_rx_anchor(anchor:u64,absolute_seq:u64,wire_len:usize,
    admitted_link:u32)->Option<u64>{
    if admitted_link!=1{return Some(anchor)}
    let end=absolute_seq.checked_add(u64::try_from(wire_len).ok()?)?;
    Some(anchor.max(end))
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn background_raw_once(
    owner:&mut crate::v4_owner_crypto::ProtectedBackgroundRx,
    arena:&mut Arena,anchor:&mut u64,
    flow:crate::v4_protected_handoff::GoFlow,generation:u32,
    server_side:bool,peer_persona:PacketPersona,
    authenticated_client_ip:Option<[u8;4]>,
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    raw:&ScopedRawIpv4Rx,
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    raw:&mut NormalRxEndpoint,
    tun:&ScopedTunSink,stop:&AtomicBool,
    rx_pending:&mut Vec<crate::memory::UniqueBuffer>,
    // Actual kernel receive count and would-block, not delivered IP count.
    raw_batch_receipt:&mut (usize,bool),
    mut native_tcp:Option<&mut dyn FnMut(Vec<u8>)->NativeTcpIngressDisposition>,
    mature:&Arc<Mutex<NormalFirstSendM2>>,
    #[cfg(feature="fec2_product_record")]
    fec_stats:&LoopCounts,
    #[cfg(feature="fec2_product_record")]
    presentation_ack:&mut OriginalPresentationAck,
    #[cfg(feature="fec2_product_record")]
    sack_negotiated:bool,
    #[cfg(feature="fec2_product_record")]
    sack_tx:&Mutex<Entry>,
    #[cfg(feature="fec2_product_record")]
    last_sack_tx_ns:&mut u64,
    #[cfg(feature="fec2_product_record")]
    last_ack_sent32:&mut u32,
    #[cfg(feature="fec2_product_record")]
    feedback:Option<&Arc<Mutex<wbd_recovery::RxFeedbackState>>>,
    #[cfg(feature="fec2_product_record")]
    quality:Option<&Arc<Mutex<LinuxQualityRx>>>,
    #[cfg(feature="fec2_product_record")]
    outer:Option<&Arc<Mutex<OriginalOuterRepair>>>,
    #[cfg(feature="fec2_product_record")]
    activity:Option<&Arc<crate::v4_native_health::AuthenticatedActivity>>,
    #[cfg(feature="fec2_product_record")]
    outer_quality:Option<&Arc<crate::v4_native_health::OuterQuality>>,
)->Result<u32,i32>{
    // The SAME original Go credential-derived AEAD+PN opener and M3 LINK
    // table are now owned by RX, not re-initialized or cloned. RX never
    // locks Entry / TX during normal packets, ready or Stop detection.
    while rx_pending.len()<32{
        match arena.allocate(){
            Ok(slab)=>rx_pending.push(slab),
            Err(_)=>break,
        }
    }
    if rx_pending.is_empty(){return Err(FULL)}
    let slot_count=rx_pending.len();
    let mut slots:[&mut [u8];32]=std::array::from_fn(|_|&mut [][..]);
    for (dst,slab) in slots.iter_mut().zip(rx_pending.iter_mut()){
        *dst=slab.writable();
    }
    #[cfg(not(feature="fec2_product_record"))]
    let sack_negotiated=false;
    let stage=stage_probe::Scope::new(stage_probe::Stage::RxReceive,slot_count);
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    let batch=if flow.is_ipv6(){
        raw.receive_kernel_multimsg_ipv6(generation,&mut slots[..slot_count],
            flow.ipv6_tuple(!server_side),sack_negotiated)
    }else{
        raw.receive_kernel_multimsg_with_sack(generation,&mut slots[..slot_count],
            flow.ipv4_tuple(!server_side),peer_persona,sack_negotiated)
    }.map_err(|_|INVALID)?;
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let batch=raw.receive(&mut slots[..slot_count],flow,generation,server_side,peer_persona,sack_negotiated)?;
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    let (observed,consumed,would_block,virtual_terminal)=(batch.observed,batch.observed,batch.status==wbd_platform::linux_raw_carrier::RawReadyStatus::WouldBlock,false);
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let (observed,consumed,would_block,virtual_terminal)=(batch.observed(),batch.consumed(),batch.would_block(),batch.virtual_terminal());
    stage.finish(observed);
    drop(slots);
    *raw_batch_receipt=(consumed,would_block);
    if stop.load(Ordering::Acquire){return Err(BAD_STAGE)}
    if observed==0{
        if virtual_terminal{stop.store(true,Ordering::Release);return Err(BAD_STAGE)}
        return if consumed>0{Ok(0)}else{Err(INVALID)}
    }
    let mut delivered_total=0u32;
    #[cfg(feature="fec2_product_record")]
    let mut rx_chain_batch=[0u64;16];
    #[cfg(feature="fec2_product_record")]
    {rx_chain_batch[0]=observed as u64;}
    #[cfg(feature="fec2_product_record")]
    let mut fec_batch=[0u64;11];
    #[cfg(feature="fec2_product_record")]
    let mut fec_ip_batch=[0u64;8];
    let mut pending_valid=false;
    let mut invalid_seen=false;
    let mut authenticated_control=false;
    #[cfg(feature="fec2_product_record")]
    let mut outer_only_valid=false;
    #[cfg(feature="fec2_product_record")]
    let mut authenticated_future_in_batch=false;
    #[cfg(feature="fec2_product_record")]
    let mut outer_hint=None::<u32>;
    #[cfg(feature="fec2_product_record")]
    // Reuse four stack slots instead of allocating a Vec on EVERY raw RX
    // batch, including ordinary DATA-only batches with no outer SACK.
    let mut outer_sack_hint=[
        wbd_recovery::outer_ack::SackRange32{start:0,end:0};4
    ];
    let mut outer_sack_count=0usize;
    #[cfg(feature="fec2_product_record")]
    let(mut authenticated_at,mut business_at,mut peer_idle_hint,mut peer_retire_at)=(0u64,0u64,None,0u64);
    #[cfg(feature="fec2_product_record")]
    let(mut health_seen,mut retire_seen)=(0u64,0u64);
    #[cfg(feature="fec2_product_record")]
    let outer_rx_before=outer_quality.map(|_|owner.outer_quality_rx_attempts());
    #[cfg(feature="fec2_product_record")]
    let mut outer_reports=Vec::new(); // allocates only on a real authenticated Health report
    // Unused preposted original M1 slabs persist in this RX worker; used
    // ones return through the same bounded per-arena return path.
    for (i,slab) in rx_pending.drain(..observed).enumerate(){
        let (len,seq,ack32)=match batch.entry(i){
            Some(wbd_platform::linux_raw_carrier::RawReadyEntry::Unauthenticated{
                cipher_len,seq32,ack32
            })=>(cipher_len,seq32,ack32),
            #[cfg(feature="fec2_product_record")]
            Some(wbd_platform::linux_raw_carrier::RawReadyEntry::PureAck{ack32})=>{
                // Strict TCP checksum/tuple ACK-only is a legitimate carrier
                // turn, never a crypto failure or peer Health witness.
                outer_only_valid=true;
                if outer_sack_count==0{outer_hint=Some(ack32);}
                drop(slab);continue
            },
            #[cfg(feature="fec2_product_record")]
            Some(wbd_platform::linux_raw_carrier::RawReadyEntry::PureAckSack{
                ack32,sacks,count
            })=>{
                outer_only_valid=true;
                outer_hint=Some(ack32);
                outer_sack_count=usize::from(count);
                if outer_sack_count>outer_sack_hint.len(){
                    invalid_seen=true;
                    drop(slab);continue
                }
                for (dst,src) in outer_sack_hint.iter_mut()
                    .zip(sacks[..outer_sack_count].iter()){
                    *dst=wbd_recovery::outer_ack::SackRange32{
                        start:src.start,end:src.end
                    };
                }
                drop(slab);continue
            },
            _=>{drop(slab);continue},
        };
        if stop.load(Ordering::Acquire){break}
        #[cfg(feature="fec2_product_record")]
        {rx_chain_batch[1]+=1;}
        let absolute=match extend_seq32(*anchor,seq){
            Ok(n)=>n,Err(_)=>{drop(slab);continue}
        };
        // Exactly one actual M3 opener and unique replay PN bitmap.
        let when=loop_now();
        let stage=stage_probe::Scope::new(stage_probe::Stage::RxConsume,1);
        let receipt=owner.consume_original(
            slab,len,tun,when,authenticated_client_ip,
            native_tcp.as_mut().map(|f| &mut **f as &mut dyn FnMut(Vec<u8>)->NativeTcpIngressDisposition));
        stage.finish((receipt.delivered+receipt.native_tcp_admitted) as usize);
        // Do not let a replay-unique, AEAD-valid but retired WBC4
        // Receipt share a frame with Health/Quality and then update
        // authenticated activity, window grades or outer ACK shadows.
        // The original M3 opener has already consumed this PN.
        if receipt.reverse_kind1.is_some(){
            invalid_seen=true;
            continue
        }
        #[cfg(feature="fec2_product_record")]
        if receipt.authenticated_link>0||receipt.authenticated_control{
            // Only an authenticated later interval gives a genuine reason
            // for another cumulative ACK when SACK was not negotiated.
            authenticated_future_in_batch|=absolute>presentation_ack.next;
            if outer_sack_count==0{outer_hint=Some(ack32);}
            let contiguous=presentation_ack.verified(absolute,len);
            fec_stats.outer_presentation_ack.store(contiguous,Ordering::Release);
        }
        #[cfg(not(feature="fec2_product_record"))]
        let _=ack32;
        #[cfg(feature="fec2_product_record")]
        {
            let items=[
                0,0,receipt.normal_unique,receipt.normal_late_unique,
                receipt.normal_completed,receipt.delivered,receipt.pending,
                receipt.normal_malformed,receipt.normal_discarded,
                receipt.failed,receipt.open_duplicate,
                receipt.open_retired,receipt.open_invalid,
                receipt.normal_udp_delivered,
                receipt.normal_tcp_delivered,
                receipt.normal_other_delivered,
            ];
            for (v,n) in rx_chain_batch.iter_mut().zip(items){
                *v+=u64::from(n);
            }
        }
        #[cfg(feature="fec2_product_record")]
        for (dst,n) in fec_batch.iter_mut().zip(receipt.fec_rx.iter()){
            *dst=dst.saturating_add(u64::from(*n));
        }
        #[cfg(feature="fec2_product_record")]
        for (dst,n) in fec_ip_batch.iter_mut().zip(receipt.fec_rx_ip.iter()){
            *dst=dst.saturating_add(u64::from(*n));
        }
        let Some(next)=authenticated_rx_anchor(
            *anchor,absolute,len,receipt.authenticated_link
        )else{continue};
        *anchor=next;
        #[cfg(feature="fec2_product_record")]
        {
            if receipt.authenticated_link>0 || receipt.authenticated_control ||
                receipt.authenticated_data_pn.is_some(){
                authenticated_at=authenticated_at.max(when.0);
            }
            if receipt.delivered>0||receipt.native_tcp_admitted>0{
                business_at=business_at.max(when.0);
            }
            if let Some(report)=receipt.outer_quality{
                if outer_quality.is_some(){outer_reports.push((when.0,report));}
            }
            if let Some(idle)=receipt.authenticated_health_hint{
                peer_idle_hint=Some((when.0,idle));
                health_seen+=1;
            }
            if receipt.authenticated_peer_retire&&receipt.authenticated_control{
                peer_retire_at=peer_retire_at.max(when.0);
                retire_seen+=1;
            }
        }
        pending_valid |=receipt.pending>0 || receipt.native_tcp_admitted>0 || receipt.native_tcp_suppressed>0;
        invalid_seen |=receipt.invalid>0 || receipt.failed>0;
        // The one unique authenticated M3 opener is the ONLY input to
        // first-delivery M2 feedback. Raw tuple/seq, FEC parity guess or
        // a replayed PN can never fabricate an ACK.
        #[cfg(feature="fec2_product_record")]
        if let (Some(feedback),Some(pn))=(feedback,receipt.authenticated_data_pn){
            if let Ok(mut state)=feedback.lock(){
                state.on_authenticated_data(wbd_types::RecordPn(pn),when);
            }else{invalid_seen=true}
        }
        #[cfg(feature="fec2_product_record")]
        if let Some(quality)=quality{
            if receipt.quality_source_pn.is_some() ||
                receipt.quality_signal.is_some()||receipt.quality_report.is_some(){
                if let Ok(mut state)=quality.lock(){
                    if let Some(pn)=receipt.quality_source_pn{
                        state.receive.on_unique_data(wbd_types::RecordPn(pn),false);
                    }
                    if let Some(signal)=receipt.quality_signal{
                        if state.on_signal(signal,when).is_err(){invalid_seen=true}
                    }
                    if let Some(report)=receipt.quality_report{
                        state.on_report(report);
                    }
                }else{invalid_seen=true}
            }
        }
        #[cfg(feature="fec2_product_record")]
        if quality.is_none() &&
            (receipt.quality_signal.is_some()||receipt.quality_report.is_some()){
            invalid_seen=true; // Fixed/off never negotiate Auto low-rate
        }
        authenticated_control|=receipt.authenticated_control;
        if receipt.failed==0{
            delivered_total=delivered_total.saturating_add(receipt.delivered);
        }
    }
    #[cfg(feature="fec2_product_record")]
    if let (Some(quality),Some(before))=(outer_quality,outer_rx_before){
        quality.note_rx(owner.outer_quality_rx_attempts().saturating_sub(before));
        for (when,report) in outer_reports{quality.on_health(when,report);}
    }
    #[cfg(feature="fec2_product_record")]
    if let Some(activity)=activity{
        // Publish real AEAD/unique-PN activity before any cosmetic TX
        // lock, driver ACK or outer feedback. Same batch, same timestamps.
        activity.record_batch(authenticated_at,business_at,peer_idle_hint);
        if peer_retire_at!=0{activity.record_peer_retire(peer_retire_at)}
        if health_seen!=0||retire_seen!=0{
            fec_stats.h3285_health_rx[0].fetch_add(health_seen,Ordering::Relaxed);
            fec_stats.h3285_health_rx[1].fetch_add(retire_seen,Ordering::Relaxed);
            eprintln!("H3285_HEALTH_RX_SEEN carrier=normal generation={} role={} lane=0 count={} retire_seen={} at_ns={}",
                generation,if server_side{"server"}else{"client"},health_seen,retire_seen,
                peer_idle_hint.map_or(peer_retire_at,|(at,_)|at));
        }
    }
    #[cfg(feature="fec2_product_record")]
    // A presentation-only ACK is not M2/Health or an ordered-delivery gate.
    // The same authenticated-positive ledger as Windows Normal decides
    // cumulative progress; real future ranges may generate SACK.
    let abandoned=sack_negotiated&&authenticated_at!=0&&
        presentation_ack.abandon_stalled(loop_now().0);
    #[cfg(feature="fec2_product_record")]
    if outer.is_some() && authenticated_at!=0 {
        let now=loop_now().0;
        let ack32=presentation_ack.next as u32;
        // A normal TCP receiver sends cumulative ACK even without a hole.
        // Keep a bounded 10ms coalescing interval; no per-packet ACK storm,
        // cloned PN, or wait for a missing outer byte. Data can be out of
        // order at its original TUN writer throughout.
        // The old no-SACK path suppressed duplicate ACKs even when truly
        // authenticated later DATA arrived behind a gap. Publish at most
        // one ACK per 10ms on such *new* positive evidence; no PTO, synthetic
        // loss, periodic idle ACK or extra per-record control transport.
        if now.saturating_sub(*last_sack_tx_ns)>=10_000_000 {
            let sacks=if sack_negotiated{presentation_ack.sacks()}
                else{Vec::new()};
            if original_cosmetic_ack_due(
                ack32!=*last_ack_sent32,authenticated_future_in_batch,
                sack_negotiated,!sacks.is_empty(),abandoned){
                let seq=outer.and_then(|own|own.lock().ok().map(|o|
                    o.outer_ack.highest_sent_end() as u32));
                if let Some(seq32)=seq{
                    // Resolve the live physical carrier only for an
                    // actually-due cosmetic ACK. No Entry/outer lock is
                    // held while borrowing the driver or sending.
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    let copied=sack_tx.lock().ok().and_then(|entry|entry.raw_tx.as_ref().cloned())
                        .is_some_and(|raw|flow.send_ack(&raw,generation,server_side,seq32,ack32,&sacks).is_ok());
                    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                    let copied=raw.send_cosmetic_ack(sack_tx,flow,generation,server_side,seq32,ack32,&sacks);
                    if copied{
                        *last_sack_tx_ns=now;
                        *last_ack_sent32=ack32;
                    }
                }
            }
        }
    }
    #[cfg(feature="fec2_product_record")]
    for (dst,n) in fec_stats.rx_chain.iter().zip(rx_chain_batch){
        if n>0{dst.fetch_add(n,Ordering::Relaxed);}
    }
    #[cfg(feature="fec2_product_record")]
    for (dst,n) in fec_stats.fec_rx.iter().zip(fec_batch){
        if n>0{dst.fetch_add(n,Ordering::Relaxed);}
    }
    #[cfg(feature="fec2_product_record")]
    for (dst,n) in fec_stats.fec_rx_ip.iter().zip(fec_ip_batch){
        if n>0{dst.fetch_add(n,Ordering::Relaxed);}
    }
    #[cfg(feature="fec2_product_record")]
    if let (Some(outer),Some(ack32))=(outer,outer_hint){
        if let Ok(mut own)=outer.lock(){
            let lane=own.route.outbound_lane();
            let epoch=own.epoch;
            let now=loop_now();
            let own=&mut *own;
            let _=apply_original_outer_presentation_feedback(
                &mut own.outer_ack,&mut own.shadow,lane,epoch,
                ack32,&outer_sack_hint[..outer_sack_count],now);
        }
    }
    arena.drain_returns_bounded(M0_DATA_RETURN_TURN_CAP);
    // A unique authenticated LINK shard with no completed datagram is
    // healthy progress, not a spurious RX error. A malformed/discarded shard
    // must still register an error even if another pending shard was valid.
    #[cfg(feature="fec2_product_record")]
    let valid_optional_ack=outer_only_valid;
    #[cfg(not(feature="fec2_product_record"))]
    let valid_optional_ack=false;
    // An ACK-only native raw batch is a valid optional carrier turn; it
    // never refreshed Health or delivered app bytes. Before this change
    // legitimate high-rate ACK batches incremented rx_error continuously.
    if virtual_terminal{stop.store(true,Ordering::Release);return Err(BAD_STAGE)}
    if invalid_seen || (delivered_total==0 && !pending_valid &&
        !authenticated_control && !valid_optional_ack){
        return Err(INVALID)
    }
    Ok(delivered_total)
}
// The actual peer ACK is generated only from original M3 authenticated,
// unique RX PNs. Exactly the SAME original TX AEAD/PN, M1 frozen buffer queue
// and M4 sendmmsg dispatch carries this kind1 receipt, including idle time.
// The queued draft is terminally settled ONLY from actual kernel copied /
// uncertain / definitely-not-sent evidence. Never fabricate a peer ACK.
// Linux/Android Normal's original owner decides hard retirement only from
// its authenticated clock and the exact local M4 retirement disposition.
#[cfg(feature="fec2_product_record")]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum H3285Retire{Live,Notice,Retry,InFlight,StopCopied,StopPeer,StopExhausted}
#[cfg(feature="fec2_product_record")]
fn h3285_retire_action(clock:&crate::v4_native_health::HealthClock,now:MonoNs,
    sent:bool,inflight:bool,attempts:u8)->H3285Retire{
    if sent{return H3285Retire::StopCopied}
    if clock.peer_retired(){return H3285Retire::StopPeer}
    if inflight{return H3285Retire::InFlight}
    if !clock.unhealthy(now.0){return H3285Retire::Live}
    if attempts>=3{return H3285Retire::StopExhausted}
    H3285Retire::Notice
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3285_refresh_retire(e:&mut Entry)->H3285Retire{
    let Some(clock)=e.native_health.as_mut()else{return H3285Retire::Live};
    if let Some(evidence)=e.native_health_evidence.as_ref(){evidence.absorb(clock)}
    // Sample AFTER absorbing the latest authenticated activity.
    let now=loop_now();
    let mut action=h3285_retire_action(clock,now,e.native_retire_notice_sent,
        e.native_retire_notice_inflight,e.native_retire_notice_attempts);
    if action==H3285Retire::Notice&&now.0<e.native_retire_retry_not_before_ns{
        action=H3285Retire::Retry;
    }
    e.native_retire_notice_due=action==H3285Retire::Notice;
    if action==H3285Retire::Live{
        e.native_retire_notice_attempts=0;
        e.native_retire_retry_not_before_ns=0;
    }
    action
}
#[cfg(feature="fec2_product_record")]
fn h3285_control_urgent(e:&Entry,now:MonoNs)->bool{
    e.feedback_queued.is_none()&&(e.native_retire_notice_due||
        e.native_health.as_ref().is_some_and(|h|h.tx_due(now.0)
            &&now.0>=e.native_retire_retry_not_before_ns))
}
#[cfg(feature="fec2_product_record")]
fn h3285_control_priority(credit:usize,due:bool)->bool{credit>0&&due}
// No physical seat or an explicit driver credit error means definite NOT
// submitted. Charge a bounded failed opportunity without spending PN or
// claiming copy; only a real zero is counted as blocked.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3285_control_not_submitted(e:&mut Entry,now:MonoNs,actual_zero:bool){
    if !h3285_control_urgent(e,now){return}
    if actual_zero{e.counters.h3285_health_tx[2].fetch_add(1,Ordering::Relaxed);}
    e.counters.h3285_health_tx[1].fetch_add(1,Ordering::Relaxed);
    if e.native_retire_notice_due{
        e.native_retire_notice_due=false;
        e.native_retire_notice_attempts=e.native_retire_notice_attempts.saturating_add(1);
        e.native_retire_retry_not_before_ns=now.0.saturating_add(1_000_000_000);
    }
    if let Some(h)=e.native_health.as_mut(){h.on_health_send_result(now.0,false);}
}
#[cfg(all(test,feature="fec2_product_record"))]
#[test]
fn h3285_linux_control_uses_one_real_seat_only_when_due(){
    assert!(!h3285_control_priority(0,true));
    assert!(h3285_control_priority(1,true));
    assert!(h3285_control_priority(32,true));
    assert!(!h3285_control_priority(1,false));
    assert!(!h3285_control_priority(32,false));
}
#[cfg(all(test,feature="fec2_product_record"))]
#[test]
fn h3285_linux_retire_requires_fresh_evidence_and_commits_definite_copy(){
    use crate::v4_native_health::{HealthClock,HealthPolicy};
    let mut h=HealthClock::new(HealthPolicy::default_connected(),0);
    let dead=MonoNs(90_000_000_000);
    assert_eq!(h3285_retire_action(&h,dead,false,false,0),H3285Retire::Notice);
    assert_eq!(h3285_retire_action(&h,dead,false,false,3),H3285Retire::StopExhausted);
    h.on_authenticated_control(dead.0);
    assert_eq!(h3285_retire_action(&h,dead,false,false,2),H3285Retire::Live);
    assert_eq!(h3285_retire_action(&h,dead,true,false,1),H3285Retire::StopCopied);
    assert_eq!(h3285_retire_action(&h,dead,false,true,1),H3285Retire::InFlight);
    h.on_authenticated_peer_retire(dead.0);
    assert_eq!(h3285_retire_action(&h,dead,false,false,0),H3285Retire::StopPeer);
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn stage_original_reverse_feedback(e:&mut Entry,now:MonoNs,turn:FirstSendTurn,budget:wbd_codec::path_budget::FrameBudget)->Result<bool,i32>{
    if e.feedback_queued.is_some(){return Ok(false)}
    if let (Some(rx),Some(tx))=(e.quality_rx.as_ref(),e.quality_tx.as_mut()){
        let mut inbox=rx.lock().map_err(|_|BAD_STAGE)?;
        while let Some(report)=inbox.reports.pop_front(){tx.accept_report(report,now);}
        tx.advance(now);
    }
    let action=h3285_refresh_retire(e);
    if matches!(action,H3285Retire::StopCopied|H3285Retire::StopPeer|H3285Retire::StopExhausted|H3285Retire::InFlight){return Ok(false)}
    let retire=action==H3285Retire::Notice;
    let next=if e.quality_tx.is_some(){
        Some(e.owner.next_original_record_pn().ok_or(BAD_STAGE)?)
    }else{None};
    let signal=if retire{None}else if let Some(tx)=e.quality_tx.as_mut(){
        tx.next_signal(next.ok_or(BAD_STAGE)?,now)?
    }else{None};
    let quality=if !retire&&signal.is_none(){
        e.quality_rx.as_ref().and_then(|q|
            q.lock().ok().and_then(|mut rx|rx.mature_due(now)))
    }else{None};
    // All live modes retire old per-record M2 drafts.
    let draft:Option<wbd_recovery::FeedbackDraft>=None;
    let now=loop_now();
    let health_due=e.native_health.as_ref().is_some_and(|h|h.tx_due(now.0)
        &&now.0>=e.native_retire_retry_not_before_ns);
    if !retire&&draft.is_none()&&!health_due&&quality.is_none()&&signal.is_none(){
        return Ok(false)
    }
    // Recheck immediately before encoding/AEAD, after optional quality
    // work. A recovered generation must not emit a stale unsent notice.
    if retire&&h3285_refresh_retire(e)!=H3285Retire::Notice{return Ok(false)}
    let now=loop_now();
    let attempt=(||->Result<u64,i32>{
        let idle=e.native_health.as_ref().ok_or(BAD_STAGE)?
            .local_idle_ns(now.0);
        // Auto signal/report receipts also re-arm the ordinary Health
        // clock. Under steady Auto this may suppress health_due forever,
        // so periodically attach telemetry to an already-due Auto control.
        // No extra control is scheduled: the original early return above
        // still gates the entire sealing path. Preserve Auto's original TLV.
        // Retirement is never changed and a tight payload budget does not
        // block the original control message.
        let outer_sample=if retire{None}else if health_due{
            e.native_outer_quality.as_ref().map(|q|q.prepare(now.0))
        }else if signal.is_some()||quality.is_some(){
            let interval=e.native_health_policy.interval_ns().min(15_000_000_000);
            e.native_outer_quality.as_ref().and_then(|q|q.prepare_if_due(now.0,interval))
        }else{None};
        let tlv=if retire{
            crate::v4_native_health::encode_authenticated_retire_live(
                idle,budget.record_payload_mtu).map_err(|_|INVALID)?
        }else if let Some(signal)=signal{
            if let Some(sample)=outer_sample.as_ref(){
                let body=signal.encode().map_err(|_|INVALID)?;
                crate::v4_native_health::encode_authenticated_health_with_outer_quality_live(
                    idle,None,Some(&body),budget.record_payload_mtu,Some(sample)
                ).or_else(|_|crate::v4_native_health::encode_authenticated_low_rate_signal_live(
                    idle,signal,budget.record_payload_mtu)).map_err(|_|INVALID)?
            }else{
                crate::v4_native_health::encode_authenticated_low_rate_signal_live(
                    idle,signal,budget.record_payload_mtu).map_err(|_|INVALID)?
            }
        }else if let Some((_,report))=quality.as_ref(){
            if let Some(sample)=outer_sample.as_ref(){
                let body=report.encode().map_err(|_|INVALID)?;
                crate::v4_native_health::encode_authenticated_health_with_outer_quality_live(
                    idle,None,Some(&body),budget.record_payload_mtu,Some(sample)
                ).or_else(|_|crate::v4_native_health::encode_authenticated_low_rate_quality_live(
                    idle,report,budget.record_payload_mtu)).map_err(|_|INVALID)?
            }else{
                crate::v4_native_health::encode_authenticated_low_rate_quality_live(
                    idle,report,budget.record_payload_mtu).map_err(|_|INVALID)?
            }
        }else if health_due{
            crate::v4_native_health::encode_authenticated_health_with_outer_quality_live(
                idle,None,None,budget.record_payload_mtu,outer_sample.as_ref()
            ).or_else(|_|crate::v4_native_health::encode_authenticated_health_live(
                idle,None,None,budget.record_payload_mtu)).map_err(|_|INVALID)?
        }else{
            return Err(BAD_STAGE) // no Receipt-only fallback
        };
        let slab=e.arena.allocate().map_err(|_|FULL)?;
        let (pn,_,_)=e.owner.seal_original_authenticated_receipt(
            slab,&tlv,budget,15,turn.ready_at()
        ).map_err(|_|BAD_STAGE)?;
        Ok(pn)
    })();
    match attempt{
        Ok(pn)=>{
            if retire{e.native_retire_notice_inflight=true;e.native_retire_notice_due=false;}
            e.quality_report_queued=quality.map(|(key,_)|key);
            e.quality_signal_queued=signal;
            e.feedback_queued=Some((draft,pn,health_due||
                quality.is_some()||signal.is_some()));
            Ok(true)
        },
        Err(err)=>{
            if retire{
                e.native_retire_notice_due=false;
                e.native_retire_notice_attempts=e.native_retire_notice_attempts.saturating_add(1);
                e.native_retire_retry_not_before_ns=now.0.saturating_add(1_000_000_000);
            }
            if let Some(signal)=signal{
                if signal.kind==crate::v4_native_health::QualitySignalKind::Start{
                    e.quality_tx.as_mut().ok_or(BAD_STAGE)?
                        .complete_signal(signal,false,now)?;
                }
            }
            if health_due||retire||quality.is_some()||signal.is_some(){
                e.counters.h3285_health_tx[1].fetch_add(1,Ordering::Relaxed);
            }
            if health_due||retire{
                if let Some(h)=e.native_health.as_mut(){
                    h.on_health_send_result(now.0,false);
                }
            }
            Err(err)
        },
    }
}
// Independently wait for the REAL TUN application RX OUTSIDE registry lock.
// Only original owner grants route-bound budget, seals AEAD/PN and submits
// original frozen M1 record through genuine scoped M4 raw TX.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Debug,Default,Clone,Copy,Eq,PartialEq)]
struct TxTurnCompletion{
    copied:u32,definitely_unsent:u32,uncertain:u32,
    backpressure:bool,failed:bool,invalidate_route:bool,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
pub(crate) struct NativeM4Clock{
    pub(crate) header:[u8;40],pub(crate) len:usize,pn:Option<wbd_types::RecordPn>,pub(crate) at:Instant,pub(crate) copied:bool,token:Option<AttemptToken>,pub(crate) kind:SourceKind,pub(crate) retained_plain:Option<Vec<u8>>,
    #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
    ack_witness:Option<u32>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct ReadyPnIndex<'a>{ready:&'a [(wbd_types::RecordPn,u64)],sorted:bool}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl<'a> ReadyPnIndex<'a>{
    fn new(ready:&'a [(wbd_types::RecordPn,u64)],optimized:bool)->Self{
        // Use binary lookup only for an observed ordered ready list, never
        // infer monotonicity across priority/eviction/rotation. Return the
        // original first matching position even if duplicate PNs appear.
        Self{ready,sorted:optimized&&ready.len()>=8&&ready.windows(2).all(|w|w[0].0.0<=w[1].0.0)}
    }
    fn find(&self,pn:u64)->Option<usize>{
        if !self.sorted{return self.ready.iter().position(|x|x.0.0==pn)}
        let i=self.ready.partition_point(|x|x.0.0<pn);
        self.ready.get(i).is_some_and(|x|x.0.0==pn).then_some(i)
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct NativeSettleReuse{
    enabled:bool,batches:u64,indexed:u64,records:u64,
    #[cfg(feature="fec2_product_record")]
    fec_sources:Vec<(wbd_types::RecordPn,u64)>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl NativeSettleReuse{
    fn new(enabled:bool)->Self{Self{enabled,batches:0,indexed:0,records:0,
        #[cfg(feature="fec2_product_record")]
        fec_sources:Vec::with_capacity(if enabled{32}else{0})}}
    fn observe(&mut self,index:&ReadyPnIndex<'_>){
        if self.enabled{self.batches+=1;self.indexed+=u64::from(index.sorted);self.records+=index.ready.len() as u64;}
    }
    fn report(&self){if self.enabled{eprintln!("H3186_SETTLE batches={} indexed={} records={}",self.batches,self.indexed,self.records);}}
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl NativeM4Clock{
    pub(crate) fn from_inner(ip:&[u8],at:Instant)->Option<Self>{
        if ip.len()<40||ip[0]!=0x45||ip[9]!=6||ip[33]&0x07!=0||20+usize::from(ip[32]>>4)*4>=ip.len(){return None}
        Some(Self{header:ip[..40].try_into().unwrap(),len:ip.len(),pn:None,at,copied:false,token:None,kind:SourceKind::Other,retained_plain:None,
            #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
            ack_witness:None})
    }
    #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
    fn from_ack_witness(ip:&[u8],at:Instant)->Option<Self>{
        let head=crate::v4_rust_tcp::head_trace::ack_m4_head(ip)?;
        Some(Self{header:ip[..40].try_into().unwrap(),len:ip.len(),pn:None,at,copied:false,token:None,kind:SourceKind::Other,retained_plain:None,ack_witness:Some(head)})
    }
    // A Game logical source can have multiple independent physical PNs.
    // First successful actual copy wins; an all-failed attempt still starts
    // inner recovery. No later copy advances the same TCP attempt.
    pub(crate) fn observe_game_attempt(&mut self,pn:wbd_types::RecordPn,at:Instant,copied:bool){
        if !self.copied&&(self.pn.is_none()||copied){
            self.pn=Some(pn);self.at=at;self.copied=copied;
        }
    }
    pub(crate) fn attempted(&self)->bool{self.pn.is_some()}
    fn settle(&mut self,ready:&[(wbd_types::RecordPn,u64)],copied:usize,at:Instant){
        self.settle_indexed(&ReadyPnIndex::new(ready,false),copied,at);
    }
    fn settle_indexed(&mut self,index:&ReadyPnIndex<'_>,copied:usize,at:Instant){
        if let Some(pn)=self.pn{
            if let Some(i)=index.find(pn.0){self.at=at;self.copied=i<copied;}
        }
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3187_root_or_nontcp(ip:&[u8],token:Option<AttemptToken>)->bool{
    match token{
        Some(t)=>t.flow.shard==0,
        // Tokenless TCP can be child SYN/FIN/ACK or stale control with the
        // same tuple; no tuple lookup can certify its generated origin.
        None=>ip.len()>=20&&ip[0]>>4==4&&ip[9]!=6,
    }
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h3187_root_only_gate_never_guesses_tokenless_tcp(){
    use crate::v4_rust_tcp::native_attempt_fence::FlowIdentity;
    let mut ip=[0u8;40];ip[0]=0x45;ip[9]=6;
    let mut token=AttemptToken{flow:FlowIdentity{epoch:[9;16],shard:0,incarnation:1},ordinal:1,seq:1,len:1};
    assert!(!h3187_root_or_nontcp(&ip,None));
    assert!(h3187_root_or_nontcp(&ip,Some(token)));
    token.flow.shard=1;assert!(!h3187_root_or_nontcp(&ip,Some(token)));
    ip[9]=17;assert!(h3187_root_or_nontcp(&ip,None));
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h3186_ready_index_exact_first_prefix(){
    fn oracle(v:&[(wbd_types::RecordPn,u64)]){
        for enabled in [false,true]{
            let index=ReadyPnIndex::new(v,enabled);
            for pn in 0..80{
                let exact=v.iter().position(|x|x.0.0==pn);
                assert_eq!(index.find(pn),exact);
                for copied in 0..=v.len(){
                    assert_eq!(index.find(pn).is_some_and(|i|i<copied),exact.is_some_and(|i|i<copied));
                }
            }
        }
    }
    for n in 0..=32{
        let mut v=(0..n).map(|i|(wbd_types::RecordPn((i*2+3) as u64),i as u64)).collect::<Vec<_>>();
        oracle(&v);
        if n>=2{v[1].0=v[0].0;oracle(&v);v.swap(0,n-1);oracle(&v);}
    }
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn native_m4_clock_only_counts_actual_copied_prefix(){
    let now=Instant::now();let mut ip=[0u8;41];ip[0]=0x45;ip[9]=6;ip[32]=0x50;ip[33]=0x10;
    let mut a=NativeM4Clock::from_inner(&ip,now).unwrap();let mut b=NativeM4Clock::from_inner(&ip,now).unwrap();
    a.pn=Some(wbd_types::RecordPn(5));b.pn=Some(wbd_types::RecordPn(6));
    let later=now+Duration::from_millis(2);let ready=[(wbd_types::RecordPn(5),99),(wbd_types::RecordPn(6),99)];
    a.settle(&ready,1,later);b.settle(&ready,1,later);
    assert!(a.copied);assert!(!b.copied);assert_eq!(a.at,later);assert_eq!(b.at,later);
    let mut missing=NativeM4Clock::from_inner(&ip,now).unwrap();missing.pn=Some(wbd_types::RecordPn(4));missing.settle(&ready,1,later);assert!(!missing.copied);assert_eq!(missing.at,now);
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h3178_m4_clock_retains_exact_generated_token_and_failed_attempt(){
    use crate::v4_rust_tcp::native_attempt_fence::FlowIdentity;
    let started=Instant::now();let mut ip=[0u8;41];ip[0]=0x45;ip[9]=6;ip[32]=0x50;ip[33]=0x10;
    let token=AttemptToken{flow:FlowIdentity{epoch:[4;16],shard:1,incarnation:6},ordinal:9,seq:100,len:1};
    let mut clock=NativeM4Clock::from_inner(&ip,started).unwrap();clock.token=Some(token);
    let later=started+Duration::from_millis(1);
    clock.settle(&[],0,later);assert_eq!(clock.token,Some(token));assert!(!clock.copied);assert_eq!(clock.at,started);
    clock.pn=Some(wbd_types::RecordPn(7));clock.settle(&[(wbd_types::RecordPn(7),99)],0,later);
    assert_eq!(clock.token,Some(token));assert!(!clock.copied);assert_eq!(clock.at,later);
    clock.settle(&[(wbd_types::RecordPn(7),99)],1,later);assert_eq!(clock.token,Some(token));assert!(clock.copied);
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn game_native_m4_clock_first_copied_wins(){
    let at=Instant::now();let mut ip=[0u8;41];ip[0]=0x45;ip[9]=6;ip[32]=0x50;ip[33]=0x10;
    let mut c=NativeM4Clock::from_inner(&ip,at).unwrap();
    assert!(!c.attempted());
    let t=at+Duration::from_micros(1);
    c.observe_game_attempt(wbd_types::RecordPn(1),t,false);
    assert!(c.attempted());assert!(!c.copied);assert_eq!(c.at,t);
    let copied=t+Duration::from_micros(1);
    c.observe_game_attempt(wbd_types::RecordPn(2),copied,true);
    c.observe_game_attempt(wbd_types::RecordPn(3),copied+Duration::from_millis(4),true);
    assert!(c.copied);assert_eq!(c.at,copied);
}
// Same-flow, ordinary TCP DATA only. This is grouping eligibility on
// existing authenticated/locally generated IPv4, not an admission check.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn native_ready_data_key(ip:&[u8])->Option<[u8;12]>{
    if ip.len()<40||ip[0]!=0x45||ip[9]!=6||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0||!matches!(ip[33],0x10|0x18)||
        20+usize::from(ip[32]>>4)*4>=ip.len(){return None}
    Some(ip[12..24].try_into().unwrap())
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn native_ready_data_key_excludes_control_and_other_flow(){
    let mut a=[0u8;41];a[0]=0x45;a[9]=6;a[32]=0x50;a[33]=0x18;
    a[12..24].copy_from_slice(&[1,2,3,4,5,6,7,8,9,10,11,12]);
    let mut b=a;b[24..28].copy_from_slice(&23u32.to_be_bytes());
    assert_eq!(native_ready_data_key(&a),native_ready_data_key(&b));
    b[23]^=1;assert_ne!(native_ready_data_key(&a),native_ready_data_key(&b));
    b=a;b[33]=0x11;assert_eq!(native_ready_data_key(&b),None);
    b=a;b[9]=17;assert_eq!(native_ready_data_key(&b),None);
    assert_eq!(native_ready_data_key(&a[..40]),None);
}
// The only completion translation on the original authenticated TX path.
// Exactly the kernel-copied prefix counts, the untouched suffix is dropped
// by the existing bounded owner drain; an uncertain record is NEVER retried.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn classify_tx_turn(report:Option<&wbd_platform::linux_batch::KernelSendReport>,
    ready:usize,seal_failed:bool)->TxTurnCompletion{
    use wbd_platform::linux_batch::KernelSendSignal as S;
    let sent=report.map_or(0,|r|r.outcome.accepted_prefix.min(ready));
    let uncertain=usize::from(report.is_some_and(|r|
        r.outcome.uncertain_index==Some(sent) && sent<ready));
    let failed=seal_failed || report.is_none_or(|r|
        r.outcome.error.is_some()||r.signal!=S::None||sent!=ready);
    TxTurnCompletion{
        copied:sent as u32,
        definitely_unsent:ready.saturating_sub(sent+uncertain) as u32,
        uncertain:uncertain as u32,
        backpressure:report.is_some_and(|r|r.signal==S::Backpressure),
        failed,
        // Path/device/actual MTU exception only. Ordinary EAGAIN, partial
        // errno-unavailable, or uncertain completion says nothing definite
        // about route change; per-record preflight rejects never invalidate.
        invalidate_route:report.is_some_and(|r|matches!(r.signal,
            S::RouteUnavailable|S::DeviceUnavailable|S::MtuExceeded)),
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn raw_driver_reopen_on_route_change(
    has_cache:bool,previous_refresh_count:u64,observed_mtu:u32,lease_mtu:u32
)->bool{
    // A genuine 65536->1500 MTU shrink MUST continue to reject this
    // authenticated generation, even if the smaller packet would fit.
    // Only after M4 has actually failed and M0 invalidated its route cache,
    // and the trusted kernel observation has recovered to the original
    // lease capacity, may this owner install a fresh same-generation FD.
    !has_cache && previous_refresh_count!=0 && lease_mtu!=0
        && observed_mtu>=lease_mtu
}

#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct H3305SndbufAdapt{
    last_probe:Option<Instant>,probes:u64,qualified:u64,attempted:bool,effective:i32,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum H3305SndbufTrigger{ZeroEagain,Partial}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl H3305SndbufTrigger{
    fn name(self)->&'static str{match self{Self::ZeroEagain=>"zero_eagain",Self::Partial=>"partial"}}
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_adapt_selected(android:bool,server:bool,explicit:Option<bool>,cold:bool)->bool{
    // This selector is reached only by the Normal original TX owner.
    // Actual RAW/non-EDT/current-scope proof is still required at M4.
    android&&!server&&explicit.unwrap_or(true)&&!cold
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android"),test))]
#[test]
fn h3305_sndbuf_adapt_default_is_android_normal_client_only(){
    assert!(h3305_sndbuf_adapt_selected(true,false,None,false));
    assert!(h3305_sndbuf_adapt_selected(true,false,Some(true),false));
    assert!(!h3305_sndbuf_adapt_selected(true,false,Some(false),false));
    assert!(!h3305_sndbuf_adapt_selected(true,false,None,true));
    assert!(!h3305_sndbuf_adapt_selected(true,false,Some(true),true));
    for explicit in [None,Some(false),Some(true)]{
        assert!(!h3305_sndbuf_adapt_selected(false,false,explicit,false));
        assert!(!h3305_sndbuf_adapt_selected(true,true,explicit,false));
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_trigger(signal:wbd_platform::linux_batch::KernelSendSignal,copied:usize,ready:usize,uncertain:bool)->Option<H3305SndbufTrigger>{
    use wbd_platform::linux_batch::KernelSendSignal as S;
    if uncertain||ready==0||copied>=ready{return None}
    match signal{
        S::Backpressure if copied==0=>Some(H3305SndbufTrigger::ZeroEagain),
        S::PartialErrnoUnavailable if copied>0=>Some(H3305SndbufTrigger::Partial),
        _=>None,
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_pressure(trigger:H3305SndbufTrigger,s:wbd_platform::linux_raw_carrier::RawTxSocketReadback)->bool{
    !s.poll_error&&match trigger{
        H3305SndbufTrigger::ZeroEagain=>true,
        H3305SndbufTrigger::Partial=>!s.poll_writable||s.outq_bytes.is_some_and(|n|
            n>=0&&2i64*i64::from(n)>=i64::from(s.sndbuf_effective_bytes)),
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_small(before:i32)->bool{before>0&&before<=262_144}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_current(e:&Entry,raw:&Arc<ScopedRawIpv4Tx>)->bool{
    e.phase==PH_ACTIVE&&!e.server_side&&e.generation==raw.generation()&&
        e.raw_tx.as_ref().is_some_and(|r|Arc::ptr_eq(r,raw))
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_after_report(cell:&Mutex<Entry>,raw:&Arc<ScopedRawIpv4Tx>,stop:&AtomicBool,
    report:&wbd_platform::linux_batch::KernelSendReport,ready:usize){
    let copied=report.outcome.accepted_prefix;
    let Some(trigger)=h3305_sndbuf_trigger(report.signal,copied,ready,report.outcome.uncertain_index.is_some())else{return};
    if stop.load(Ordering::Acquire)||!raw.h3305_raw_sndbuf_adapt_eligible(){return}
    let now=Instant::now();
    let (generation,family,port)={
        let Ok(mut e)=cell.lock()else{return};
        if !h3305_sndbuf_current(&e,raw)||e.h3305_sndbuf_adapt.attempted{return}
        let state=&mut e.h3305_sndbuf_adapt;
        if state.last_probe.is_some_and(|t|now.saturating_duration_since(t)<Duration::from_millis(100)){return}
        state.last_probe=Some(now);state.probes+=1;
        (e.generation,if e.flow.is_ipv6(){6}else{4},e.flow.client_port)
    };
    let readback=raw.diagnostic_tx_socket().ok();
    let before=readback.map_or(-1,|s|s.sndbuf_effective_bytes);
    let pressure=readback.is_some_and(|s|h3305_sndbuf_pressure(trigger,s));
    let eligible=pressure&&h3305_sndbuf_small(before)&&raw.h3305_raw_sndbuf_adapt_eligible()&&!stop.load(Ordering::Acquire);
    eprintln!("H3305_RAW_SNDBUF_ADAPT_SAMPLE generation={} role=client family={} port={} fd={} trigger={} submitted={} copied={} before_effective={} outq={} writable={} poll_error={} pressure={} eligible={}",
        generation,family,port,raw.tx_readiness_fd(),trigger.name(),ready,copied,before,
        readback.and_then(|s|s.outq_bytes).unwrap_or(-1),readback.map_or(-1,|s|if s.poll_writable{1}else{0}),readback.map_or(-1,|s|if s.poll_error{1}else{0}),u8::from(pressure),u8::from(eligible));
    if !eligible{return}
    {
        let Ok(mut e)=cell.lock()else{return};
        if stop.load(Ordering::Acquire)||!h3305_sndbuf_current(&e,raw)||e.h3305_sndbuf_adapt.attempted{return}
        e.h3305_sndbuf_adapt.qualified+=1;e.h3305_sndbuf_adapt.attempted=true;
    }
    // No Entry lock is held during the actual owner-serialized socket
    // option/readback. The original report/PN settlement remains untouched.
    let result=raw.adapt_confirmed_raw_tx_backpressure();
    let actual_before=result.as_ref().ok().map_or(before,|(b,_)|b.sndbuf_effective_bytes);
    let after=result.as_ref().ok().map_or_else(||raw.diagnostic_tx_socket().ok().map_or(-1,|s|s.sndbuf_effective_bytes),
        |(_,a)|a.sndbuf_effective_bytes);
    let increased=result.is_ok()&&h3305_sndbuf_small(actual_before)&&after>actual_before;
    if increased{
        if let Ok(mut e)=cell.lock(){
            if e.generation==generation&&e.raw_tx.as_ref().is_some_and(|r|Arc::ptr_eq(r,raw)){e.h3305_sndbuf_adapt.effective=after;}
        }
    }
    eprintln!("H3305_RAW_SNDBUF_ADAPT_RESULT generation={} role=client family={} port={} fd={} trigger={} before_effective={} after_effective={} increased={} apply_ok={}",
        generation,family,port,raw.tx_readiness_fd(),trigger.name(),actual_before,after,u8::from(increased),u8::from(result.is_ok()&&after>0));
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3305_sndbuf_reapply(raw:&mut ScopedRawIpv4Tx,generation:u32,expected:i32,reason:&str)->bool{
    let actual=raw.configure_cold_tx_sndbuf(1_048_576);
    let after=actual.as_ref().ok().map_or(-1,|s|s.sndbuf_effective_bytes);
    let ok=actual.is_ok()&&expected>0&&after==expected;
    eprintln!("H3305_RAW_SNDBUF_ADAPT_REOPEN generation={} role=client fd={} reason={} requested=1048576 expected_effective={} after_effective={} apply_ok={}",
        generation,raw.tx_readiness_fd(),reason,expected,after,u8::from(ok));
    ok
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[cfg(test)]
#[test]
fn h3305_sndbuf_requires_real_short_and_independent_pressure(){
    use wbd_platform::linux_batch::KernelSendSignal as S;
    use wbd_platform::linux_raw_carrier::RawTxSocketReadback;
    assert_eq!(h3305_sndbuf_trigger(S::Backpressure,0,4,false),Some(H3305SndbufTrigger::ZeroEagain));
    assert_eq!(h3305_sndbuf_trigger(S::PartialErrnoUnavailable,1,4,false),Some(H3305SndbufTrigger::Partial));
    assert_eq!(h3305_sndbuf_trigger(S::PartialErrnoUnavailable,0,4,false),None);
    assert_eq!(h3305_sndbuf_trigger(S::PartialErrnoUnavailable,1,4,true),None);
    assert_eq!(h3305_sndbuf_trigger(S::RouteUnavailable,0,4,false),None);
    assert_eq!(h3305_sndbuf_trigger(S::MtuExceeded,0,4,false),None);
    assert_eq!(h3305_sndbuf_trigger(S::None,4,4,false),None);
    assert!(!h3305_sndbuf_small(-1));assert!(h3305_sndbuf_small(229376));
    assert!(h3305_sndbuf_small(262144));assert!(!h3305_sndbuf_small(262145));
    let sample=RawTxSocketReadback{sndbuf_effective_bytes:229376,poll_writable:true,poll_error:false,outq_bytes:Some(1)};
    assert!(h3305_sndbuf_pressure(H3305SndbufTrigger::ZeroEagain,sample));
    assert!(!h3305_sndbuf_pressure(H3305SndbufTrigger::Partial,sample));
    assert!(h3305_sndbuf_pressure(H3305SndbufTrigger::Partial,RawTxSocketReadback{outq_bytes:Some(114688),..sample}));
    assert!(h3305_sndbuf_pressure(H3305SndbufTrigger::Partial,RawTxSocketReadback{poll_writable:false,..sample}));
    assert!(!h3305_sndbuf_pressure(H3305SndbufTrigger::Partial,RawTxSocketReadback{poll_error:true,poll_writable:false,..sample}));
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct H3285RawRecovery{
    attempts:u8,
    reopened:u8,
    last_attempt:Option<Instant>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl H3285RawRecovery{
    fn can_begin(&self,now:Instant)->bool{
        // Per authenticated physical generation, not a retry timer.
        // A leaking kernel must not cause unlimited FD churn.
        self.attempts<3&&self.last_attempt.is_none_or(|at|now.saturating_duration_since(at)>=Duration::from_secs(10))
    }
    fn begin(&mut self,now:Instant)->Option<u8>{
        if !self.can_begin(now){return None}
        self.attempts+=1;self.last_attempt=Some(now);Some(self.attempts)
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[test]
fn h3285_raw_recovery_is_bounded_and_never_retries_old_receipts(){
    let mut s=H3285RawRecovery::default();let at=Instant::now();
    assert_eq!(s.begin(at),Some(1));assert_eq!(s.begin(at+Duration::from_secs(9)),None);
    assert_eq!(s.begin(at+Duration::from_secs(10)),Some(2));
    assert_eq!(s.begin(at+Duration::from_secs(20)),Some(3));
    assert_eq!(s.begin(at+Duration::from_secs(60)),None);
}
// Only the single native Normal TX owner can replace the already-published
// physical driver. Reuse the original authenticated owner/tuple and exact
// route/MTU/MSS budget, not a new TLS/AEAD/PN or a queued record retry.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3285_recover_stalled_raw(e:&mut Entry,ifname:&str,ifindex:u32,
    destination:std::net::IpAddr,event_revision:u64,stop:&AtomicBool){
    let Some(old)=e.raw_tx.as_ref().filter(|raw|raw.h3285_raw_stall_ready()).cloned()else{return};
    let Some(cache)=e.tx_route.as_ref()else{return};
    if cache.ifindex!=ifindex||cache.destination!=destination||cache.route_event_revision!=event_revision
        ||cache.scoped.observed_interface_mtu!=e.raw_tx_lease_mtu
        ||old.generation()!=e.generation||!e.flow.tx_matches(&old,e.server_side)||old.outstanding()!=0{return}
    let Some(route_mtu)=cache.scoped.observed_route_mtu else{return};
    let expected_record_cap=cache.scoped.frame.record_wire_mtu;
    let Some(revision)=e.tx_route_revision.checked_add(1)else{return};
    let now=Instant::now();
    if !e.h3285_raw_recovery.can_begin(now){return}
    let Some(confirmed)=old.h3285_raw_stall_confirm()else{return};
    let Some(attempt)=e.h3285_raw_recovery.begin(now)else{return};
    let role=if e.server_side{"server"}else{"client"};
    let generation=e.generation;
    let old_fd=old.tx_readiness_fd();
    let old_outq=confirmed.outq_bytes.unwrap_or(-1);
    let old_sndbuf=confirmed.sndbuf_effective_bytes;
    let prepared=(||->Result<(Arc<ScopedRawIpv4Tx>,ScopedLinuxBudget,wbd_platform::linux_raw_carrier::RawTxSocketReadback),&'static str>{
        let snapshot=e.owner.observe_linux_normal_off_route_budget(ifname,ifindex,destination)
            .map_err(|_|"route_observe_failed")?;
        if snapshot.observed_ifindex!=ifindex||snapshot.observed_interface_mtu!=e.raw_tx_lease_mtu
            ||snapshot.observed_route_mtu!=Some(route_mtu)||snapshot.frame.record_wire_mtu!=expected_record_cap{return Err("scope_changed")}
        let mut fresh=e.flow.open_tx_with_reason(ifname,ifindex,generation,e.server_side,"stall_reopen").map_err(|_|"fresh_open_failed")?
            .with_wire_ledger(old.wire_ledger());
        if fresh.uses_l4()||!e.flow.tx_matches(&fresh,e.server_side)
            ||!fresh.h3285_raw_replacement_route(destination,route_mtu){return Err("fresh_scope_mismatch")}
        if e.server_side{fresh.configure_client_priority(e.qos_priority).map_err(|_|"priority_failed")?;}
        if e.h3305_sndbuf_adapt.effective>0&&!h3305_sndbuf_reapply(&mut fresh,generation,old_sndbuf,"stall_reopen"){return Err("adapt_effective_mismatch")}
        let readback=fresh.diagnostic_tx_socket().map_err(|_|"fresh_readback_failed")?;
        if readback.sndbuf_effective_bytes!=old_sndbuf||readback.outq_bytes!=Some(0)
            ||!readback.poll_writable||readback.poll_error{return Err("fresh_not_empty_writable")}
        if stop.load(Ordering::Acquire)||old.outstanding()!=0
            ||old.h3285_raw_stall_confirm()!=Some(confirmed){return Err("old_progress_or_owner_busy")}
        // Stop fences actual outstanding synchronous borrowed records.
        // Kernel-copied skb memory is NOT proved delivered by this drain.
        // Never cancel, reseal, retransmit or credit old kernel copies.
        old.begin_stop();
        if old.stop_until(Instant::now()+Duration::from_millis(20))!=StopResult::Drained{return Err("old_fence_pending")}
        Ok((Arc::new(fresh),snapshot,readback))
    })();
    match prepared{
        Ok((fresh,snapshot,readback))=>{
            let new_fd=fresh.tx_readiness_fd();
            fresh.h3285_raw_mark_replacement();
            e.raw_tx=Some(fresh);
            e.tx_route_revision=revision;
            e.tx_route=Some(WorkerRouteBudget{scoped:snapshot,observed_at:Instant::now(),
                ifindex,destination,revision,route_event_revision:event_revision});
            e.counters.route_refresh.fetch_add(1,Ordering::Relaxed);
            e.h3285_raw_recovery.reopened+=1;
            eprintln!("H3285_RAW_STALL_RECOVERY generation={} role={} attempt={} result=reopened old_fd={} new_fd={} old_outq={} new_outq={} old_sndbuf={} new_sndbuf={} route_mtu={} old_fence=drained",
                generation,role,attempt,old_fd,new_fd,old_outq,readback.outq_bytes.unwrap_or(-1),old_sndbuf,readback.sndbuf_effective_bytes,route_mtu);
        },
        Err(reason)=>eprintln!("H3285_RAW_STALL_RECOVERY generation={} role={} attempt={} result={} old_fd={} new_fd=-1 old_outq={} new_outq=-1 old_sndbuf={} new_sndbuf=-1 route_mtu={}",
            generation,role,attempt,reason,old_fd,old_outq,old_sndbuf,route_mtu),
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const M0_TUN_IPV4_MAX:usize=65_535;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const M0_SMALL_ARENA_PAYLOAD:usize=2048-14;
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
const M0_MAX_PENDING_JUMBO:usize=4;
#[cfg(all(feature="fec2_product_record",
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
const M0_NORMAL_FEEDBACK_SLAB_RESERVE:usize=16;

// The sole background TX worker owns this logical packet. No self-referential
// borrowed plan crosses worker calls: rehydrate M3's immutable planner and
// skip previously ISSUED indices without ever resealing or resending them.
// Every failed/uncertain turn discards the remaining source and reserves
// the old ID forever within this generation. Bound retained jumbo memory
// to four complete IPv4 datagrams plus one currently active plan.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum JumboCarrierStamp{Physical(u64),#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))] Virtual(u64)}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct PendingOriginalJumbo{
    source:Vec<u8>,packet_id:u32,frame_mtu:usize,
    issued:usize,total:usize,generation:u32,carrier_stamp:JumboCarrierStamp,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl PendingOriginalJumbo{
    fn new(source:Vec<u8>,packet_id:u32,frame_mtu:usize,
        generation:u32,route_event_revision:u64)->Result<Self,i32>{
        Self::new_scoped(source,packet_id,frame_mtu,generation,JumboCarrierStamp::Physical(route_event_revision))
    }
    fn new_scoped(source:Vec<u8>,packet_id:u32,frame_mtu:usize,generation:u32,carrier_stamp:JumboCarrierStamp)->Result<Self,i32>{
        if source.len()<=M0_SMALL_ARENA_PAYLOAD
            || source.len()>M0_TUN_IPV4_MAX{return Err(INVALID)}
        let plan=LinkPacketPlan::new(&source,frame_mtu,LinkMode::FixedOff,packet_id)
            .map_err(|_|INVALID)?;
        let total=plan.total_frames();
        if total<=1{return Err(INVALID)}
        Ok(Self{source,packet_id,frame_mtu,issued:0,total,
            generation,carrier_stamp})
    }
    fn done(&self)->bool{self.issued==self.total}
    // One authenticated generation and one original LINK stride own every
    // frame of this packet. A route revision, including MTU +1, is terminal:
    // never silently continue an old packet ID in a new route scope.
    fn valid_for(&self,generation:u32,route_event_revision:u64,
        frame_mtu:usize)->bool{
        self.valid_for_scoped(generation,JumboCarrierStamp::Physical(route_event_revision),frame_mtu)
    }
    fn valid_for_scoped(&self,generation:u32,carrier_stamp:JumboCarrierStamp,frame_mtu:usize)->bool{
        self.generation==generation&&self.carrier_stamp==carrier_stamp&&self.frame_mtu==frame_mtu
    }
    // The original M4 kernel copies at most a definite prefix. After any
    // partial, ambiguous, Stop or route invalidation the remaining immutable
    // LINK tail MUST NOT acquire fresh PN or be sent under the same packet ID.
    fn retire_after_turn(&self,completion:TxTurnCompletion,stopping:bool)->bool{
        stopping || self.done() || completion.failed
            || completion.uncertain!=0 || completion.definitely_unsent!=0
            || completion.invalidate_route
    }
    fn stage_turn(&mut self,arena:&mut Arena,current_frame_mtu:usize,
        available:usize)->Result<Vec<(crate::memory::UniqueBuffer,usize)>,i32>{
        let mut plan=LinkPacketPlan::new(
            &self.source,self.frame_mtu,LinkMode::FixedOff,self.packet_id
        ).map_err(|_|INVALID)?;
        for _ in 0..self.issued{
            // Reconstituting the immutable cursor is not new network output.
            // Past frames are thrown away, NEVER granted a PN or M4 loan.
            plan.issue_next(self.frame_mtu).map_err(|_|INVALID)?
                .ok_or(INVALID)?;
        }
        let parts=stage_next_original_link_turn(
            arena,&mut plan,current_frame_mtu,available
        )?;
        self.issued=plan.issued();
        Ok(parts)
    }
}

// The original M1 arena holds ALL slabs for one LINK packet BEFORE the
// first original owner AEAD/PN/Seq and TX admission. On any bad stride,
// capacity shortage or invalid packet ID the local Vec drops every slab;
// no partial packet is ever queued due to fragment materialization failure.
// This remains a bounded 32-record SAME-turn staging step, NOT yet 64KiB
// cross-turn scheduling or atomic kernel sendmmsg completion.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn stage_bounded_original_link(
    arena:&mut Arena, source:&[u8],frame_mtu:usize,
    packet_id:u32,available_records:usize
)->Result<Vec<(crate::memory::UniqueBuffer,usize)>,i32>{
    let mut plan=LinkPacketPlan::new(
        source,frame_mtu,LinkMode::FixedOff,packet_id
    ).map_err(|_|INVALID)?;
    let count=plan.total_frames();
    if count==0 || count>available_records || count>32{return Err(FULL)}
    let staged=stage_next_original_link_turn(
        arena,&mut plan,frame_mtu,available_records
    )?;
    if staged.len()!=count || plan.issued()!=count
        || plan.issue_next(frame_mtu).map_err(|_|INVALID)?.is_some(){
        return Err(INVALID)
    }
    Ok(staged)
}

// M0 incremental integration: original M1 arena/loan plus original M3
// LINK20 planner stage ONE bounded owner turn of a >32-frame packet.
// Production TUN worker cannot yet persist plan+source across turns.
// On ANY failure caller must retire the whole plan/packet ID, not retry
// after a partially issued cursor, to avoid mixed-stride logical packets.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn stage_next_original_link_turn(
    arena:&mut Arena,plan:&mut LinkPacketPlan<'_>,
    current_frame_mtu:usize,available_records:usize
)->Result<Vec<(crate::memory::UniqueBuffer,usize)>,i32>{
    if available_records==0 || plan.is_abandoned(){return Err(FULL)}
    let remaining=plan.total_frames().checked_sub(plan.issued()).ok_or(INVALID)?;
    if remaining==0{return Ok(Vec::new())}
    let count=remaining.min(available_records).min(32);
    let mut staged=Vec::with_capacity(count);
    for _ in 0..count{
        let part=plan.issue_next(current_frame_mtu).map_err(|_|INVALID)?
            .ok_or(INVALID)?;
        let mut slot=arena.allocate().map_err(|_|FULL)?;
        let end=14usize.checked_add(part.len()).ok_or(INVALID)?;
        if end>slot.writable().len(){return Err(INVALID)}
        slot.writable()[14..end].copy_from_slice(&part);
        staged.push((slot,part.len()));
    }
    Ok(staged)
}
// The public product accepts the same 20 parity row IDs as the FEC2 codec.
// Strong uses rows 0..15; Maximum requires rows 0..19. Never truncate
// Maximum to 16 while calling the unchanged authenticated M3/M4 owner.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_public_fixed_row_allowed(row:u8)->bool{
    usize::from(row)<wbd_codec::fec_v2::MAX_R
}
// Genuine TLS-authorized Fixed/Normal product TX share original owner
// M1 immutable FrozenRecord, M3 authenticated PN and M4 driver. This runs
// ONLY after Go Fixed REQUESTED, not for a peer packet or a feature flag.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_fixed_stage_source(e:&mut Entry,
    slab:crate::memory::UniqueBuffer,n:usize,
    budget:wbd_codec::path_budget::FrameBudget,now:MonoNs,turn:FirstSendTurn)->Result<bool,i32>{
    use crate::v4_fixed_stream::{FixedStream,IdleRepairTiming};
    use wbd_types::ConfigRevision;
    if e.protected_features!=7||e.phase!=PH_ACTIVE{return Err(BAD_STAGE)}
    // Keep original M1/M3/M4 old first-send data and parity intact until
    // the actual FEC stream (not a Go desired flag) is quiescent. This
    // checks at the next natural FIRST source turn, never blocks a packet.
    if let (Some((next_profile,next_rev)),Some((_,old_rev)))=
        (e.fixed_pending,e.fixed_applied){
        // Transition never races outstanding M4 immutable source/parity.
        // The FixedStream seals open old groups into its bounded parity
        // queue, preserves per-job old matrix and monotonically increasing
        // block IDs, then admits the next source immediately under new rev.
        if next_rev>old_rev && e.fec2_staged_pns.is_empty(){
            if let Some(stream)=e.fec2_live_tx.as_mut(){
                if stream.quiescent_change(next_profile,next_rev,now).is_ok(){
                    if e.quality_tx.is_some(){
                        let Some(tx)=e.quality_tx.as_ref()else{return Err(BAD_STAGE)};
                        // Compare only post-revision real mature Quality, never
                        // reuse an earlier profile's authenticated report.
                        e.fec2_pending_m2_positive_baseline=tx.counters[1];
                        e.fec2_pending_m2_reverse_baseline=tx.counters[10];
                    }else{
                        let Some(m2)=e.normal_firstsend_m2.as_ref()
                            else{return Err(BAD_STAGE)};
                        let Ok(mut m2)=m2.lock()else{return Err(BAD_STAGE)};
                        m2.poll(now);
                        e.fec2_pending_m2_positive_baseline=m2.positive_2s;
                        e.fec2_pending_m2_reverse_baseline=
                            m2.authenticated_reverse_reports;
                    }
                    e.fixed_applied=None;
                    e.fec2_copied_source=0;
                    e.fec2_copied_repair=0;
                    // No receiver replay/gen reset; prior peer ciphertext
                    // remains authenticated independently of TX revision.
                }
            }
        }
    }
    let (profile,rev)=e.fixed_applied.or(e.fixed_pending).ok_or(BAD_STAGE)?;
    let (_,epoch)=e.owner.normal_firstsend_identity().ok_or(BAD_STAGE)?;
    if n==0||n>budget.record_payload_mtu.saturating_sub(14){return Err(INVALID)}
    let mut stream=match e.fec2_live_tx.take(){
        Some(old) if old.revision()==ConfigRevision(rev)=>old,
        Some(old)=>{
            // Never silently discard another revision's immutable sources.
            e.fec2_live_tx=Some(old);return Err(BAD_STAGE)
        }
        None=>{
            let mut stream=FixedStream::new(profile,rev,budget.record_payload_mtu).ok_or(INVALID)?;
            let depth=FixedStream::configured_pipeline_depth().ok_or(INVALID)?;
            if depth!=0{
                stream.enable_max_pipeline(depth).ok_or(INVALID)?;
                stream.enable_product_pressure();
                stream.h3341_enable_short_repair(crate::v4_short_fec_tail::short_repair_selected(
                    cfg!(any(target_os="linux",target_os="android")),!e.auto_low_rate_mode,profile,depth,
                    std::env::var_os("WBD_H3341_SHORT_REPAIR").as_deref()));
                if depth==2&&profile==6&&e.server_side{
                    if let Some(cpu)=e.shared_tun.as_ref().and_then(|sh|sh.tx_cpu.as_ref()){
                        if let Some(init)=cpu.helper("B"){stream.trial_encoder(init);}
                        else if let Some(init)=cpu.extra_fec_helper(){stream.trial_encoder(init);}
                    }
                }
                eprintln!("WBD_FEC_MAX_PIPELINE_START depth={} generation={}",depth,e.generation);
                if cfg!(target_os="linux")&&depth==2&&
                    e.original_public_feedback_armed&&!e.auto_low_rate_mode{
                    let requested=std::env::var_os("WBD_FEC_IDLE_REPAIR_SPREAD");
                    let timing=match requested.as_deref().and_then(std::ffi::OsStr::to_str){
                        Some("0")=>IdleRepairTiming::Original,
                        Some("1") if e.server_side=>IdleRepairTiming::First,
                        Some("2") if e.server_side=>IdleRepairTiming::Window,
                        Some("3") if e.server_side=>IdleRepairTiming::Hybrid,
                        Some("4") if e.server_side&&profile==6=>IdleRepairTiming::Compact,
                        Some("5") if e.server_side&&profile==6=>IdleRepairTiming::PairAware,
                        Some("6") if e.server_side&&profile==6=>IdleRepairTiming::PairHold,
                        Some("7") if profile==6=>IdleRepairTiming::Fill,
                        Some("8") if e.server_side&&profile==6=>IdleRepairTiming::FillPair,
                        Some("9") if e.server_side&&profile==6=>IdleRepairTiming::FillPairLong,
                        Some("10") if matches!(profile,3|4|6)=>IdleRepairTiming::FillFair,
                        Some("12")=>IdleRepairTiming::FillFairGraded,
                        Some("13") if matches!(profile,3|4|6)=>IdleRepairTiming::FillFairPair,
                        Some("11") if e.server_side&&profile==6=>IdleRepairTiming::FillFair16,
                        _=>stream.product_pressure_name(),
                    };
                    // The equal-redundancy modes deliberately keep
                    // all rows, even if an old experiment's dense flag
                    // remains set in the server environment.
                    if e.server_side&&profile==6&&!timing.equal_experiment(){
                        let dense=std::env::var_os("WBD_FEC_FIXED6_DENSE_PROFILE");
                        let selected=match dense.as_deref().and_then(std::ffi::OsStr::to_str){
                            Some("4")=>4,Some("5")=>5,_=>6,
                        };
                        if selected!=6&&stream.set_dense_full_repair_profile(selected).is_some(){
                            eprintln!("WBD_FEC_FIXED6_DENSE active=1 full_profile={} generation={}",selected,e.generation);
                        }
                    }
                    // Historic lab settings are explicit. A cold unset
                    // option retains the common product default.
                    if requested.is_some(){
                        stream.set_idle_repair_timing(timing);
                        if timing!=IdleRepairTiming::Original{
                            eprintln!("WBD_FEC_IDLE_REPAIR_SPREAD active=1 policy={timing:?} generation={}",e.generation);
                        }
                    }
                }
                eprintln!("WBD_FEC_PRODUCT_PRESSURE mode=normal policy={:?} depth={} profile={}",
                    stream.product_pressure_name(),depth,profile);
            }
            stream
        },
    };
    let mut callback_error=None;
    let offered=stream.offer_source(slab,14..14+n,now,|ticket,source|{
        let attempt=(||->Result<(),i32>{
            if ticket.revision!=ConfigRevision(rev){return Err(BAD_STAGE)}
            // One immutable M1 source slab is already borrowed. Write the
            // exact authenticated FEC wire directly into the original M1
            // sealer's arena, without allocating a temporary source_owned Vec
            // and copying the same frame twice for every DATA packet.
            // source_into does exactly the same block/index/budget checks.
            let Some(payload_len)=wbd_codec::fec_v2::SOURCE_HEADER
                .checked_add(source.len())else{
                e.fec2_fail_reasons[0]+=1;return Err(INVALID)
            };
            if source.len()>wbd_codec::fec_v2::max_original_for_record_budget(
                budget.record_payload_mtu
            ).map_err(|_|INVALID)? ||
                payload_len>budget.record_payload_mtu {
                e.fec2_fail_reasons[0]+=1;return Err(INVALID)
            }
            let mut sealed=match e.arena.allocate(){
                Ok(slot)=>slot,
                Err(_)=>{e.fec2_fail_reasons[1]+=1;return Err(FULL)}
            };
            let Some(end)=14usize.checked_add(payload_len)else{
                e.fec2_fail_reasons[0]+=1;return Err(INVALID)
            };
            if end>sealed.writable().len(){
                e.fec2_fail_reasons[0]+=1;return Err(FULL)
            }
            let written=match wbd_codec::fec_v2::source_into(
                ticket.block_id,ticket.index,source,budget.record_payload_mtu,
                &mut sealed.writable()[14..end]
            ){
                Ok(n) if n==payload_len=>n,
                _=>{e.fec2_fail_reasons[0]+=1;return Err(INVALID)}
            };
            // Original IPv4 source is immutable in FixedStream; only AEAD
            // trailer zeros are optional, never part of FEC source/index or
            // parity. The original owner still burns PN and TCP seq.
            let room=budget.record_wire_mtu
                .min(e.normal_pad_wire_limit)
                .min(sealed.writable().len())
                .saturating_sub(written.saturating_add(31));
            let now_ms=now.0/1_000_000;
            let pad=if let Some(policy)=e.normal_startup_padding.as_mut(){
                if now_ms.saturating_sub(e.normal_pad_gc_ms)>=30_000{
                    policy.expire_coarse(now_ms);
                    e.normal_pad_gc_ms=now_ms;
                }
                policy.propose(source,now_ms,room)
            }else{0};
            let result=e.owner.seal_fec2_product_one_padded(
                sealed,written,2,budget,15,epoch,turn.ready_at(),pad
            );
            let (pn,_,_)=match result{
                Ok(x)=>x,
                Err(_)=>{e.fec2_fail_reasons[2]+=1;return Err(BAD_STAGE)}
            };
            if pad>0{e.normal_pad_staged.push((pn,pad as u16));}
            e.fec2_staged_pns.push((pn,2,rev));
            Ok(())
        })();
        if let Err(err)=attempt{callback_error=Some(err);false}else{true}
    });
    e.fec2_live_tx=Some(stream);
    let accepted=offered.map_err(|_|INVALID)?;
    if let Some(err)=callback_error{return Err(err)}
    Ok(accepted.source_enqueued)
}
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn original_fixed_stage_due(e:&mut Entry,
    budget:wbd_codec::path_budget::FrameBudget,now:MonoNs,turn:FirstSendTurn,
    remaining_kernel_slots:usize,pipeline_rows:Option<usize>)->Result<usize,i32>{
    use crate::v4_fixed_stream::DriverProof;
    let Some(mut stream)=e.fec2_live_tx.take()else{return Ok(0)};
    let (_,epoch)=e.owner.normal_firstsend_identity().ok_or(BAD_STAGE)?;
    let mut failed=None;
    // Staged old parity of a prior applied revision is still authorized
    // by this same TLS owner during the bounded seamless source transition.
    let active_rev=stream.revision();
    let prior_rev=stream.prior_parity_revision();
    // The original M4 sendmmsg has at most 32 records TOTAL. Never reserve
    // parity before fresh DATA. Leave one slot for real reverse M2 feedback;
    // do not stage a 4-row native quantum that cannot fit. A Maximum k16/r20
    // job now needs only one M4 definite-prefix settlement when all 20 rows
    // fit, rather than 3 separate settlements at high traffic.
    // Every ISA-L call is still a bounded <=4-row quantum.
    let quanta=(remaining_kernel_slots.saturating_sub(1)/4).min(5);
    let mut stage=|parity:&[u8],_block:u64,row:u8,revision:wbd_types::ConfigRevision|{
        // The tag is owner-local only: actual protected record kind stays
        // ordinary FEC repair, with its original legitimate row identity.
        let extra=row&0x80!=0;
        let row=row&0x7f;
        if (revision!=active_rev && Some(revision)!=prior_rev)
            ||!original_public_fixed_row_allowed(row){
            e.fec2_fail_reasons[3]+=1;return DriverProof::NotSent
        }
        let attempt=(||->Result<(),i32>{
            let mut sealed=match e.arena.allocate(){
                Ok(slot)=>slot,
                Err(_)=>{e.fec2_fail_reasons[4]+=1;return Err(FULL)}
            };
            let Some(end)=14usize.checked_add(parity.len())else{
                e.fec2_fail_reasons[5]+=1;return Err(INVALID)
            };
            if end>sealed.writable().len(){
                e.fec2_fail_reasons[5]+=1;return Err(FULL)
            }
            sealed.writable()[14..end].copy_from_slice(parity);
            let (pn,_,_)=match e.owner.seal_fec2_product_one(
                sealed,parity.len(),3,budget,15,epoch,turn.ready_at()
            ){
                Ok(x)=>x,
                Err(_)=>{e.fec2_fail_reasons[5]+=1;return Err(BAD_STAGE)}
            };
            e.fec2_staged_pns.push((pn,if extra{4}else{3},revision.0));
            Ok(())
        })();
        match attempt{
            Ok(())=>DriverProof::Staged,
            Err(err)=>{if !extra{failed=Some(err);}DriverProof::NotSent},
        }
    };
    let result=if stream.pipeline_enabled(){
        let slots=remaining_kernel_slots.saturating_sub(1);
        stream.poll_pipeline_rows(now,pipeline_rows.unwrap_or(slots).min(slots),
            pipeline_rows.is_none(),&mut stage)
    }else{stream.poll_parity_quanta(now,quanta,&mut stage)};
    e.fec2_live_tx=Some(stream);
    if let Some(err)=failed{return Err(err)}
    Ok(result.map_err(|_|BAD_STAGE)?.0)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3198_fixed_scope(e:&Entry,before:bool)->bool{
    if !cfg!(target_os="linux")||!e.server_side||e.auto_low_rate_mode||e.flow.is_ipv6()
        ||!e.raw_tx.as_ref().is_some_and(|r|r.uses_l4()){return false}
    #[cfg(feature="fec2_product_record")]
    {e.protected_features==7&&e.fixed_pending.is_none()&&e.fixed_applied.is_some_and(|(p,_)|p==6)
        &&!e.native_retire_notice_due&&!e.native_retire_notice_inflight&&!e.native_retire_notice_sent
        &&(!before||e.feedback_queued.is_none()&&e.fec2_staged_pns.is_empty())
        &&e.fec2_live_tx.as_ref().is_some_and(|st|st.h3198_actor_scope(before))}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=before;false}
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3193_wide_fixed6(e:&Entry)->bool{
    if !cfg!(target_os="linux")||!e.server_side||e.auto_low_rate_mode||e.flow.is_ipv6()
        ||!e.raw_tx.as_ref().is_some_and(|r|r.uses_l4()){return false}
    #[cfg(feature="fec2_product_record")]
    {e.protected_features==7&&e.fixed_pending.is_none()&&e.fixed_applied.is_some_and(|(p,_)|p==6)
        &&!e.native_retire_notice_due&&!e.native_retire_notice_inflight&&!e.native_retire_notice_sent
        &&e.feedback_queued.is_none()&&e.fec2_staged_pns.is_empty()
        &&e.fec2_live_tx.as_ref().is_some_and(|st|st.h3193_wide_start())}
    #[cfg(not(feature="fec2_product_record"))]
    {false}
}
#[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3193_continue(e:&Entry,now:MonoNs)->bool{
    e.fec2_live_tx.as_ref().is_some_and(|st|st.h3193_wide_continue(now))
}
#[cfg(all(feature="fec2_product_record",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3193_stage_due(e:&mut Entry,budget:wbd_codec::path_budget::FrameBudget,now:MonoNs,turn:FirstSendTurn,
    slots:usize,pipeline_rows:Option<usize>,first:&mut Option<crate::runtime::generation::LoanBatch<TxDispatch>>,
    storage:&mut Vec<TxDispatch>,stopped:&mut bool)->Result<usize,i32>{
    // Never ask the codec for a row that cannot be staged in this original
    // 32-slot M1 queue. A NotSent callback consumes a row, not a pause.
    let total=slots.saturating_sub(1);
    let mut remaining=pipeline_rows.unwrap_or(total).min(total);
    if remaining==0{return original_fixed_stage_due(e,budget,now,turn,slots,pipeline_rows)}
    let mut emitted=0;
    while remaining!=0{
        let staged=e.fec2_staged_pns.len();
        if staged>=31&&!h3193_continue(e,loop_now()){*stopped=true;break}
        if staged>=32{
            if first.is_none(){
                if staged!=32{return Err(BAD_STAGE)}
                *first=Some(h3190_drain_first(e,turn.ready_at(),storage)?);
            }
        }
        // At 31, recheck extension before taking the last old-domain
        // slot; this preserves room for control if extension is declined.
        let boundary=if first.is_none(){if staged<31{31usize}else{32usize}}else{63usize};
        let count=remaining.min(boundary.saturating_sub(staged));
        if count==0{break}
        // Re-evaluate actual deadlines on each natural call (no extension).
        let n=original_fixed_stage_due(e,budget,loop_now(),turn,count+1,pipeline_rows.map(|_|count))?;
        emitted+=n;remaining=remaining.saturating_sub(n);
        if n<count{break}
    }
    Ok(emitted)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3190_wide_off(e:&Entry)->bool{
    if !cfg!(target_os="linux")||!e.server_side||e.auto_low_rate_mode||e.flow.is_ipv6()
        ||!e.raw_tx.as_ref().is_some_and(|r|r.uses_l4()){return false}
    #[cfg(feature="fec2_product_record")]
    if e.fixed_pending.is_some()||e.fixed_applied.is_some()||e.fec2_live_tx.is_some()
        ||!e.fec2_staged_pns.is_empty()||e.feedback_queued.is_some(){return false}
    true
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3190_drain_first(e:&mut Entry,now:MonoNs,storage:&mut Vec<TxDispatch>)
    ->Result<crate::runtime::generation::LoanBatch<TxDispatch>,i32>{
    // The original scoped M1 queue is still 32, and two simultaneously
    // borrowed owner loans are individually tracked by the original ledger.
    if storage.capacity()<32{storage.reserve(32);}
    let available=std::mem::take(storage);
    let loan=match e.owner.drain_tx(now,available){
        Ok(batch)=>batch,
        Err((_,returned))=>{*storage=returned;return Err(BAD_STAGE)}
    };
    let valid=e.owner.checked_tx_ready(&loan)
        .is_ok_and(|ready|ready.len()==32&&ready.iter().all(|x|x.kind==crate::runtime::TxKind::Fresh));
    if !valid{*storage=loan.recycle();return Err(BAD_STAGE)}
    Ok(loan)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct H3197Stats{
    scope_checks:u64,scope_skip:u64,no_cpu:u64,no_worker:u64,busy:u64,outer_skip:u64,cache_hits:u64,cache_misses:u64,cache_resets:u64,lookup_ns:u64,
    tickets:u64,async_tickets:u64,inline_tickets:u64,worker_faults:u64,fault_records:u64,
    driver_calls:u64,driver_copied:u64,driver_wall_ns:u64,driver_cpu_ns:u64,wait_ns:u64,wait_max_ns:u64,
    service_checks:u64,service_skip:[u64;7],service_deferred:u64,service_fenced:u64,service_fallback:u64,service_cancel:u64,service_error:u64,
    service_outputs:u64,service_cpu_ns:u64,service_wall_ns:u64,unblocked:u64,blocked:u64,pending:u64,
    overlap_jobs:u64,overlap_ns:u64,overlap_copied:u64,
    fixed_scope_checks:u64,fixed_scope_eligible:u64,fixed_async:u64,fixed_driver_calls:u64,fixed_driver_copied:u64,
    fixed_overlap_jobs:u64,fixed_overlap_copied:u64,fixed_ready_source:u64,fixed_ready_repair:u64,fixed_copied_source:u64,fixed_copied_repair:u64,
    actor_dispatch_ns:u64,actor_wake_ns:u64,actor_reply_ns:u64,actor_seat_skips:u64,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct H3197Service{begin:Instant,end:Instant,cpu:u64,outputs:usize}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct H3197Cache{
    scope:Option<(std::sync::Weak<ScopedRawIpv4Tx>,u32)>,
    worker:Option<Arc<wbd_platform::linux_raw_carrier::XskM4Worker>>,tried:bool,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl H3197Cache{
    fn clear(&mut self){self.scope=None;self.worker=None;self.tried=false;}
    fn scope(&mut self,raw:&Arc<ScopedRawIpv4Tx>,generation:u32)->bool{
        let ptr=Arc::downgrade(raw);
        if self.scope.as_ref().is_some_and(|(old,g)|*g==generation&&std::sync::Weak::ptr_eq(old,&ptr)){return false}
        self.clear();self.scope=Some((ptr,generation));true
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct H3197Turn<'a>{
    cpu:Option<&'a Arc<server_cpu::ServerCpu>>,cache:&'a mut H3197Cache,
    stats:&'a mut H3197Stats,
    service:&'a mut dyn FnMut(bool)->Result<H3197Service,i32>,
    deferred:bool, fatal:bool, allow_driver:bool,allow_fixed:bool,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl H3197Turn<'_>{
    fn service(&mut self,fenced:bool)->Option<H3197Service>{
        if !self.deferred{return None}
        self.deferred=false;
        if fenced{self.stats.service_fenced+=1}else{self.stats.service_fallback+=1}
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(||(self.service)(fenced))){
            Ok(Ok(s))=>{
                self.stats.service_outputs+=s.outputs as u64;self.stats.service_cpu_ns=self.stats.service_cpu_ns.saturating_add(s.cpu);
                self.stats.service_wall_ns=self.stats.service_wall_ns.saturating_add(s.end.duration_since(s.begin).as_nanos() as u64);
                Some(s)
            }
            _=>{self.stats.service_error+=1;self.fatal=true;None}
        }
    }
    fn cancel_service(&mut self){if self.deferred{self.deferred=false;self.stats.service_cancel+=1}}
    fn worker(&mut self,raw:&Arc<ScopedRawIpv4Tx>,generation:u32)->Option<Arc<wbd_platform::linux_raw_carrier::XskM4Worker>>{
        if self.cache.scope(raw,generation){self.stats.cache_resets+=1;}
        if self.cache.tried{self.stats.cache_hits+=1;return self.cache.worker.clone()}
        self.cache.tried=true;self.stats.cache_misses+=1;
        let begin=Instant::now();
        self.cache.worker=if let Some(init)=self.cpu.and_then(|cpu|cpu.m4_helper()){
            raw.xsk_m4_worker_with_init(init)
        }else{self.stats.no_cpu+=1;None};
        self.stats.lookup_ns=self.stats.lookup_ns.saturating_add(begin.elapsed().as_nanos() as u64);
        self.cache.worker.clone()
    }
}
#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h3197_existing_service_seat_consumed_once_and_failure_sticky(){
    let calls=std::cell::Cell::new(0);
    let mut stats=H3197Stats::default();let mut cache=H3197Cache::default();
    let mut service=|fenced:bool|{
        calls.set(calls.get()+1);assert!(fenced);
        let begin=Instant::now();
        Ok(H3197Service{begin,end:Instant::now(),cpu:0,outputs:1})
    };
    {
        let mut turn=H3197Turn{cpu:None,cache:&mut cache,stats:&mut stats,service:&mut service,deferred:true,fatal:false,allow_driver:true,allow_fixed:false};
        assert!(turn.service(true).is_some());
        assert!(turn.service(false).is_none());assert!(!turn.fatal);
    }
    assert_eq!(calls.get(),1);assert_eq!(stats.service_fenced,1);assert_eq!(stats.service_outputs,1);
    let mut failure=|_:bool|->Result<H3197Service,i32>{panic!("injected service unwind")};
    {
        let mut turn=H3197Turn{cpu:None,cache:&mut cache,stats:&mut stats,service:&mut failure,deferred:true,fatal:false,allow_driver:true,allow_fixed:false};
        assert!(turn.service(true).is_none());assert!(turn.fatal);
        assert!(turn.service(false).is_none());
    }
    assert_eq!(stats.service_error,1);
    let mut forbidden=|_:bool|->Result<H3197Service,i32>{panic!("cancelled service must not execute")};
    {
        let mut turn=H3197Turn{cpu:None,cache:&mut cache,stats:&mut stats,service:&mut forbidden,deferred:true,fatal:false,allow_driver:false,allow_fixed:false};
        turn.cancel_service();assert!(turn.service(false).is_none());assert!(!turn.fatal);
    }
    assert_eq!(stats.service_cancel,1);
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
// Pure read-only opportunity witness. A physical credit snapshot is not a
// reservation. Neither token validation nor the existing ready prefix is
// authority to change original scheduling or send anything.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct H3202TurnObs{
    seen:bool,old:usize,scope_ok:bool,route:Option<(u32,u64,u64)>,frame_mtu:usize,
    control_ok:bool,pad_ok:bool,stop_ok:bool,credit:Option<(usize,usize)>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
// H3204 observes only queues already owned by this TX turn. Their existing
// service limits are not hard length caps; never silently truncate the witness.
// Raw exact records are an upper bound; ordered records additionally stop
// each flow at its first unassignable packet, keeping original per-flow order.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Default)]
struct H3204Stats{
    batches:u64,qualifies:u64,queue_sum:u64,queue_peak:usize,pending_sum:u64,tcp_out_sum:u64,
    raw_sum:u64,raw_peak:usize,ordered_sum:u64,ordered_peak:usize,
    behind_head_raw:u64,behind_head_ordered:u64,behind_head_batches:u64,
    raw_tcp:u64,raw_udp:u64,ordered_tcp:u64,ordered_udp:u64,
    raw_hist:[u64;32],ordered_hist:[u64;32],flow_hist:[u64;32],lane_hist:[u64;8],
    raw_ge:[u64;4],ordered_ge:[u64;4],joint_raw_ge:[u64;4],joint_ordered_ge:[u64;4],
    joint_behind_ge:[u64;4],joint_new_ge:[u64;4],flow_sum:u64,flow_peak:usize,lane_sum:u64,lane_peak:usize,
    raw_flow_sum:u64,raw_flow_peak:usize,raw_lane_sum:u64,raw_lane_peak:usize,
    per_flow_hist:[u64;32],per_flow_max:usize,ordered_blocked:u64,
    reasons:[u64;7],
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3204_tuple(ip:&[u8])->Option<[u8;13]>{
    if ip.len()<20||ip[0]>>4!=4||!matches!(ip[9],6|17){return None}
    let hdr=usize::from(ip[0]&15)*4;
    if hdr<20||hdr+4>ip.len()||u16::from_be_bytes([ip[6],ip[7]])&0x1fff!=0{return None}
    let mut key=[0u8;13];key[0]=ip[9];key[1..9].copy_from_slice(&ip[12..20]);key[9..].copy_from_slice(&ip[hdr..hdr+4]);Some(key)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3204_kind(ip:&[u8],token:Option<AttemptToken>,old:&[NativeM4Clock],seen:&[AttemptToken],
    owner:&NativeTcpOwner,mtu:usize)->Result<bool,usize>{
    if ip.len()<20||ip.len()>mtu||ip[0]>>4!=4{return Err(4)}
    let hdr=usize::from(ip[0]&15)*4;
    if hdr<20||hdr>ip.len()||usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
        u16::from_be_bytes([ip[6],ip[7]])&0x3fff!=0{return Err(4)}
    if let Some(t)=token{
        if old.iter().any(|r|r.token.is_some_and(|o|o.flow==t.flow)){return Err(1)}
        if seen.contains(&t){return Err(5)}
        if !owner.m4_has_exact_pending(t){return Err(3)}
        if ip[9]!=6||hdr!=20||ip.len()<40||ip[33]&0x07!=0||
            ip[32]>>4<5||20+usize::from(ip[32]>>4)*4>=ip.len(){return Err(4)}
        Ok(true)
    }else{
        if ip[9]==6{return Err(2)}
        if ip[9]!=17{return Err(6)}
        if ip.len()<hdr+8||usize::from(u16::from_be_bytes([ip[hdr+4],ip[hdr+5]]))!=ip.len()-hdr{return Err(4)}
        Ok(false)
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl H3204Stats{
    fn observe(&mut self,obs:&H3202TurnObs,owner:&NativeTcpOwner,
        pending:&mut [(crate::memory::UniqueBuffer,usize,Option<AttemptToken>,bool,SourceKind)],
        tcp_out:&VecDeque<NativeTxFrame>,old:&[NativeM4Clock],prefix:usize,qualifies:bool){
        use crate::v4_rust_tcp::native_attempt_fence::FlowIdentity;
        self.batches+=1;self.qualifies+=u64::from(qualifies);
        let len=pending.len()+tcp_out.len();
        self.queue_sum+=len as u64;self.queue_peak=self.queue_peak.max(len);
        self.pending_sum+=pending.len() as u64;self.tcp_out_sum+=tcp_out.len() as u64;
        let mut seen=Vec::<AttemptToken>::with_capacity(len);
        let mut blocked_flows=Vec::<FlowIdentity>::new();
        let mut blocked_keys=Vec::<[u8;13]>::new();
        let mut flows=Vec::<(FlowIdentity,usize)>::new();
        let mut all_flows=Vec::<FlowIdentity>::new();
        let mut lanes=[false;256];let mut raw_lanes=[false;256];
        let mut global_block=false;
        let mut raw=0usize;let mut ordered=0usize;let mut index=0usize;
        let mut behind_raw=0usize;let mut behind_ordered=0usize;
        let mut visit=|ip:&[u8],token:Option<AttemptToken>|{
            let key=h3204_tuple(ip);
            match h3204_kind(ip,token,old,&seen,owner,obs.frame_mtu){
                Ok(tcp)=>{
                    raw+=1;self.raw_tcp+=u64::from(tcp);self.raw_udp+=u64::from(!tcp);
                    if prefix<31&&index>=prefix{behind_raw+=1;}
                    if let Some(t)=token{
                        // Strictly increasing ordinals are necessary for a same-flow
                        // candidate; no assumption about pending-head completeness.
                        if seen.iter().rev().find(|p|p.flow==t.flow).is_some_and(|p|p.ordinal>=t.ordinal)&&!blocked_flows.contains(&t.flow){
                            blocked_flows.push(t.flow);
                        }
                        seen.push(t);
                        if !all_flows.contains(&t.flow){all_flows.push(t.flow);}
                        raw_lanes[usize::from(t.flow.shard)]=true;
                    }
                    let blocked=global_block||token.is_some_and(|t|blocked_flows.contains(&t.flow))||
                        key.is_some_and(|k|blocked_keys.contains(&k));
                    if !blocked{
                        ordered+=1;self.ordered_tcp+=u64::from(tcp);self.ordered_udp+=u64::from(!tcp);
                        if prefix<31&&index>=prefix{behind_ordered+=1;}
                        if let Some(t)=token{
                            lanes[usize::from(t.flow.shard)]=true;
                            if let Some((_,count))=flows.iter_mut().find(|(f,_)|*f==t.flow){*count+=1;}
                            else{flows.push((t.flow,1));}
                        }
                    }else{
                        self.ordered_blocked+=1;
                        if let Some(t)=token{if !blocked_flows.contains(&t.flow){blocked_flows.push(t.flow);}}
                        if let Some(k)=key{if !blocked_keys.contains(&k){blocked_keys.push(k);}}
                    }
                }
                Err(reason)=>{
                    self.reasons[reason]+=1;
                    // An excluded record may not be passed by a later packet of
                    // that flow. Tokenless TCP is identifiable only by tuple.
                    if let Some(t)=token{if !blocked_flows.contains(&t.flow){blocked_flows.push(t.flow);}}
                    if let Some(k)=key{if !blocked_keys.contains(&k){blocked_keys.push(k);}}
                    else if token.is_none(){global_block=true;}
                }
            }
            index+=1;
        };
        for (slab,n,token,_,_) in pending.iter_mut(){
            let ip=match (*n).checked_add(14){Some(hi)=>slab.writable().get(14..hi).unwrap_or(&[]),None=>&[]};
            visit(ip,*token);
        }
        for frame in tcp_out{visit(&frame.bytes,frame.token);}
        drop(visit);
        self.raw_sum+=raw as u64;self.raw_peak=self.raw_peak.max(raw);
        self.ordered_sum+=ordered as u64;self.ordered_peak=self.ordered_peak.max(ordered);
        self.behind_head_raw+=behind_raw as u64;self.behind_head_ordered+=behind_ordered as u64;
        self.behind_head_batches+=u64::from(behind_ordered!=0);
        self.raw_hist[raw.min(31)]+=1;self.ordered_hist[ordered.min(31)]+=1;
        self.flow_hist[flows.len().min(31)]+=1;
        let lane_count=lanes.iter().filter(|&&present|present).count();
        self.lane_hist[lane_count.min(7)]+=1;
        self.flow_sum+=flows.len() as u64;self.flow_peak=self.flow_peak.max(flows.len());
        self.lane_sum+=lane_count as u64;self.lane_peak=self.lane_peak.max(lane_count);
        for (_,n) in flows{self.per_flow_hist[n.min(31)]+=1;self.per_flow_max=self.per_flow_max.max(n);}
        self.raw_flow_sum+=all_flows.len() as u64;self.raw_flow_peak=self.raw_flow_peak.max(all_flows.len());
        let raw_lane_count=raw_lanes.iter().filter(|&&present|present).count();
        self.raw_lane_sum+=raw_lane_count as u64;self.raw_lane_peak=self.raw_lane_peak.max(raw_lane_count);
        for (i,threshold) in [1usize,8,16,31].into_iter().enumerate(){
            self.raw_ge[i]+=u64::from(raw>=threshold);self.ordered_ge[i]+=u64::from(ordered>=threshold);
            let credit=obs.credit.is_some_and(|(seat,free)|seat.min(free)>=obs.old+threshold);
            self.joint_raw_ge[i]+=u64::from(qualifies&&credit&&raw>=threshold);
            self.joint_ordered_ge[i]+=u64::from(qualifies&&credit&&ordered>=threshold);
            self.joint_behind_ge[i]+=u64::from(qualifies&&credit&&ordered>=threshold&&behind_ordered!=0);
            self.joint_new_ge[i]+=u64::from(qualifies&&credit&&ordered>=threshold&&prefix<threshold);
        }
    }
    fn report(&self){
        eprintln!("H3204_FLOW_READY batches={} qualifies={} queue_sum={} queue_peak={} pending_sum={} tcp_out_sum={} raw_sum={} raw_peak={} ordered_sum={} ordered_peak={} behind_head_raw={} behind_head_ordered={} behind_head_batches={} raw_tcp={} raw_udp={} ordered_tcp={} ordered_udp={} raw_hist_31plus={:?} ordered_hist_31plus={:?} flow_hist_31plus={:?} lane_hist_7plus={:?} raw_ge_1_8_16_31={:?} ordered_ge_1_8_16_31={:?} joint_raw_ge_1_8_16_31={:?} joint_ordered_ge_1_8_16_31={:?} joint_behind_ge_1_8_16_31={:?} joint_new_ge_1_8_16_31={:?} raw_flow_sum={} raw_flow_peak={} raw_lane_sum={} raw_lane_peak={} flow_sum={} flow_peak={} lane_sum={} lane_peak={} per_flow_hist_31plus={:?} per_flow_max={} ordered_blocked={} reasons_unused_oldflow_tokenless_unknown_invalid_duplicate_other={:?}",
            self.batches,self.qualifies,self.queue_sum,self.queue_peak,self.pending_sum,self.tcp_out_sum,self.raw_sum,self.raw_peak,self.ordered_sum,self.ordered_peak,self.behind_head_raw,self.behind_head_ordered,self.behind_head_batches,self.raw_tcp,self.raw_udp,self.ordered_tcp,self.ordered_udp,self.raw_hist,self.ordered_hist,self.flow_hist,self.lane_hist,self.raw_ge,self.ordered_ge,self.joint_raw_ge,self.joint_ordered_ge,self.joint_behind_ge,self.joint_new_ge,self.raw_flow_sum,self.raw_flow_peak,self.raw_lane_sum,self.raw_lane_peak,self.flow_sum,self.flow_peak,self.lane_sum,self.lane_peak,self.per_flow_hist,self.per_flow_max,self.ordered_blocked,self.reasons);
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct H3202Stats{
    calls:u64,actual_batches:u64,actual_records:u64,excluded:u64,observed:u64,old_hist:[u64;33],
    scope_ok:u64,route_pre_ok:u64,route_post_ok:u64,control_pre_ok:u64,control_post_ok:u64,pad_ok:u64,pad_post_ok:u64,
    stop_pre_ok:u64,stop_post_ok:u64,old_ok:u64,credit_observed:u64,credit_old_ok:u64,
    credit_seats_sum:u64,credit_free_sum:u64,credit_spare_sum:u64,credit_full_prefix_ok:u64,joint_full_prefix_ok:u64,
    prefix_hist:[u64;32],prefix_bytes:u64,prefix_pending:u64,prefix_tcp:u64,prefix_udp:u64,
    flow_ready:Option<H3204Stats>,prefix_ge:[u64;3],credit_ge:[u64;3],joint_ge:[u64;3],prefix_end:[u64;8],
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl Default for H3202Stats{
    fn default()->Self{Self{calls:0,actual_batches:0,actual_records:0,excluded:0,observed:0,old_hist:[0;33],
        scope_ok:0,route_pre_ok:0,route_post_ok:0,control_pre_ok:0,control_post_ok:0,pad_ok:0,pad_post_ok:0,
        stop_pre_ok:0,stop_post_ok:0,old_ok:0,credit_observed:0,credit_old_ok:0,
        credit_seats_sum:0,credit_free_sum:0,credit_spare_sum:0,credit_full_prefix_ok:0,joint_full_prefix_ok:0,prefix_hist:[0;32],prefix_bytes:0,prefix_pending:0,prefix_tcp:0,prefix_udp:0,
        flow_ready:None,prefix_ge:[0;3],credit_ge:[0;3],joint_ge:[0;3],prefix_end:[0;8]}}
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3202_scope(e:&Entry)->bool{
    if !cfg!(target_os="linux")||!e.server_side||e.auto_low_rate_mode||e.flow.is_ipv6()||
        !e.raw_tx.as_ref().is_some_and(|r|r.uses_l4()){return false}
    #[cfg(feature="fec2_product_record")]
    if e.fixed_pending.is_some()||e.fixed_applied.is_some()||e.fec2_live_tx.is_some()||!e.fec2_staged_pns.is_empty(){return false}
    true
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3202_control_clear(e:&Entry,now:MonoNs)->bool{
    #[cfg(feature="fec2_product_record")]
    {
        if e.feedback_queued.is_some()||e.native_retire_notice_due||e.native_retire_notice_inflight||e.native_retire_notice_sent||
            e.native_health.as_ref().is_some_and(|h|h.tx_due(now.0))||
            e.quality_tx.as_ref().is_some_and(|tx|tx.due(now)){return false}
        // No blocking diagnostic acquisition or consumption of control data.
        if let Some(q)=e.quality_rx.as_ref(){
            let Ok(rx)=q.try_lock()else{return false};
            if !rx.reports.is_empty()||rx.has_report()||rx.next_deadline().is_some_and(|d|d<=now){return false}
        }
        if let Some(f)=e.rx_feedback.as_ref(){
            let Ok(rx)=f.try_lock()else{return false};
            if rx.next_deadline().is_some_and(|d|d.0<=now.0){return false}
        }
    }
    #[cfg(not(feature="fec2_product_record"))]
    {let _=(e,now);}
    true
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3202_route_stamp(e:&Entry,events:&wbd_platform::linux_route_events::RouteEvents)->Option<(u32,u64,u64)>{
    let route=e.tx_route.as_ref()?;
    (route.route_event_revision==e.flow.route_event(events).revision&&route.observed_at.elapsed()<Duration::from_secs(1))
        .then_some((e.generation,route.revision,route.route_event_revision))
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn h3202_prefix_kind(ip:&[u8],token:Option<AttemptToken>,old:&[NativeM4Clock],
    seen:&mut [Option<AttemptToken>;31],n:usize,owner:&NativeTcpOwner,mtu:usize)->Result<bool,usize>{
    // Result true TCP DATA, false UDP; all other heads stop permanently.
    if ip.len()<20||ip.len()>mtu||ip[0]>>4!=4{return Err(4)}
    let hdr=usize::from(ip[0]&15)*4;
    if hdr<20||hdr>ip.len()||usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
        u16::from_be_bytes([ip[6],ip[7]])&0x3fff!=0{return Err(4)}
    if let Some(t)=token{
        if old.iter().any(|r|r.token.is_some_and(|o|o.flow==t.flow)){return Err(1)}
        if seen[..n].contains(&Some(t)){return Err(5)}
        if !owner.m4_has_exact_pending(t){return Err(3)}
        if ip[9]!=6||hdr!=20||ip.len()<40||ip[33]&0x07!=0||
            ip[32]>>4<5||20+usize::from(ip[32]>>4)*4>=ip.len(){return Err(4)}
        seen[n]=Some(t);Ok(true)
    }else{
        if ip[9]==6{return Err(2)}
        if ip[9]!=17{return Err(6)}
        if ip.len()<hdr+8||usize::from(u16::from_be_bytes([ip[hdr+4],ip[hdr+5]]))!=ip.len()-hdr{return Err(4)}
        Ok(false)
    }
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl H3202Stats{
    fn observe(&mut self,obs:&H3202TurnObs,result:&Result<TxTurnCompletion,i32>,
        owner:&NativeTcpOwner,pending:&mut [(crate::memory::UniqueBuffer,usize,Option<AttemptToken>,bool,SourceKind)],
        tcp_out:&VecDeque<NativeTxFrame>,old:&[NativeM4Clock],
        route_post:bool,control_post:bool,pad_post:bool,stop_post:bool,mixed:bool){
        self.observed+=1;self.old_hist[obs.old.min(32)]+=1;
        self.scope_ok+=u64::from(obs.scope_ok&&!mixed);self.route_pre_ok+=u64::from(obs.route.is_some());
        self.route_post_ok+=u64::from(route_post);self.control_pre_ok+=u64::from(obs.control_ok);
        self.control_post_ok+=u64::from(control_post);self.pad_ok+=u64::from(obs.pad_ok);self.pad_post_ok+=u64::from(pad_post);
        self.stop_pre_ok+=u64::from(obs.stop_ok);self.stop_post_ok+=u64::from(stop_post);
        let old_ok=result.as_ref().is_ok_and(|r|!r.failed&&r.copied as usize==obs.old&&r.uncertain==0);
        self.old_ok+=u64::from(old_ok);
        if let Some((seat,free))=obs.credit{
            self.credit_observed+=1;self.credit_seats_sum+=seat as u64;self.credit_free_sum+=free as u64;
            self.credit_old_ok+=u64::from(seat.min(free)>=obs.old);
            self.credit_spare_sum+=seat.min(free).saturating_sub(obs.old) as u64;
        }
        // Caller ensures neither actor service nor an outstanding owner
        // borrow can have changed these queues since the frozen old batch.
        // Read only the original remaining pending prefix, then tcp_out.
        // The UniqueBuffer accessor is mutable by API, but bytes are not written.
        let mut n=0usize;let mut bytes=0u64;let mut tcp=0u64;let mut pending_n=0u64;
        let mut end=0usize;let mut seen=[None;31];
        if obs.frame_mtu==0{end=4}else{
            for (slab,len,token,_,_) in pending.iter_mut(){
                if n==31{end=7;break}
                let Some(hi)=(*len).checked_add(14)else{end=4;break};
                let Some(ip)=slab.writable().get(14..hi)else{end=4;break};
                match h3202_prefix_kind(ip,*token,old,&mut seen,n,owner,obs.frame_mtu){
                    Ok(t)=>{n+=1;bytes+=ip.len() as u64;tcp+=u64::from(t);pending_n+=1;}
                    Err(reason)=>{end=reason;break}
                }
            }
            if end==0{
                for frame in tcp_out.iter(){
                    if n==31{end=7;break}
                    match h3202_prefix_kind(&frame.bytes,frame.token,old,&mut seen,n,owner,obs.frame_mtu){
                        Ok(t)=>{n+=1;bytes+=frame.bytes.len() as u64;tcp+=u64::from(t);}
                        Err(reason)=>{end=reason;break}
                    }
                }
            }
        }
        if n==31{end=7;}
        self.prefix_hist[n]+=1;self.prefix_bytes+=bytes;self.prefix_pending+=pending_n;
        self.prefix_tcp+=tcp;self.prefix_udp+=n as u64-tcp;self.prefix_end[end]+=1;
        let qualifies=obs.scope_ok&&!mixed&&obs.old!=0&&obs.old<=32&&obs.route.is_some()&&route_post&&
            obs.control_ok&&control_post&&obs.pad_ok&&pad_post&&obs.stop_ok&&stop_post&&old_ok;
        if let Some(stats)=self.flow_ready.as_mut(){stats.observe(obs,owner,pending,tcp_out,old,n,qualifies);}
        let full_credit=n!=0&&obs.credit.is_some_and(|(seat,free)|seat.min(free)>=obs.old+n);
        self.credit_full_prefix_ok+=u64::from(full_credit);self.joint_full_prefix_ok+=u64::from(qualifies&&full_credit);
        for (i,threshold) in [8usize,16,31].into_iter().enumerate(){
            if n>=threshold{self.prefix_ge[i]+=1;}
            let credit=obs.credit.is_some_and(|(seat,free)|seat.min(free)>=obs.old+threshold);
            if credit{self.credit_ge[i]+=1;}
            if qualifies&&n>=threshold&&credit{self.joint_ge[i]+=1;}
        }
    }
    fn report(&self){
        eprintln!("H3202_NEXT_STAGE calls={} actual_batches={} actual_records={} excluded={} observed={} old_hist={:?} scope_ok={} route_pre_ok={} route_post_ok={} control_pre_ok={} control_post_ok={} pad_ok={} pad_post_ok={} stop_pre_ok={} stop_post_ok={} old_ok={} credit_observed={} credit_old_ok={} credit_seats_sum={} credit_free_sum={} credit_spare_sum={} credit_full_prefix_ok={} joint_full_prefix_ok={} prefix_hist={:?} prefix_bytes={} prefix_pending={} prefix_tcp={} prefix_udp={} prefix_ge_8_16_31={:?} credit_ge_8_16_31={:?} joint_ge_8_16_31={:?} prefix_end_empty_oldflow_tokenless_unknown_invalid_duplicate_other_cap={:?}",
            self.calls,self.actual_batches,self.actual_records,self.excluded,self.observed,self.old_hist,self.scope_ok,self.route_pre_ok,self.route_post_ok,self.control_pre_ok,self.control_post_ok,self.pad_ok,self.pad_post_ok,self.stop_pre_ok,self.stop_post_ok,self.old_ok,self.credit_observed,self.credit_old_ok,self.credit_seats_sum,self.credit_free_sum,self.credit_spare_sum,self.credit_full_prefix_ok,self.joint_full_prefix_ok,self.prefix_hist,self.prefix_bytes,self.prefix_pending,self.prefix_tcp,self.prefix_udp,self.prefix_ge,self.credit_ge,self.joint_ge,self.prefix_end);
    }
}

#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
struct NormalIpMtuSlow {
    router:Option<[u8;4]>,
    window:Instant, credit:u32,
    oversize:u64, df0_packets:u64, df0_fragments:u64, df1_sent:u64,
    df1_denied:u64, deferred:u64, rejected:u64, generated_oversize:u64,
    new_flow_mtu:Option<u16>,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
impl NormalIpMtuSlow {
    fn new(tun:&ScopedTunSink)->Self{
        // Same trusted, OS-owned TUN identity as the Game slow path.
        Self{router:tun.owned_local_ipv4().ok(),window:Instant::now(),credit:20,
            oversize:0,df0_packets:0,df0_fragments:0,df1_sent:0,df1_denied:0,
            deferred:0,rejected:0,generated_oversize:0,new_flow_mtu:None}
    }
    fn df1(&mut self,tun:&ScopedTunSink,generation:u32,ip:&[u8],mtu:usize){
        if self.window.elapsed()>=Duration::from_secs(1){
            self.window=Instant::now();self.credit=20;
        }
        if let (Some(router),Ok(mtu))=(self.router,u16::try_from(mtu)){
            if self.credit>0{
                // Charge even failed/denied writes, no retry or synthetic
                // authenticated remote receipt.
                self.credit-=1;
                if tun.write_owned_local_pmtu_icmp(generation,ip,router,mtu).is_ok(){
                    self.df1_sent+=1;return
                }
            }
        }
        self.df1_denied+=1;
    }
    fn report(&self,generation:u32){
        eprintln!("WBD_NORMAL_IP_MTU_STOP generation={} oversize={} df0_packets={} df0_fragments={} df1_sent={} df1_denied={} deferred={} rejected={} generated_oversize={} new_flow_mtu={:?}",
            generation,self.oversize,self.df0_packets,self.df0_fragments,self.df1_sent,
            self.df1_denied,self.deferred,self.rejected,self.generated_oversize,self.new_flow_mtu);
    }
}
// Size-exception only. Stage all fragments of a raw IPv4 source or none;
// preserve original source on arena shortage. No PN is issued in this helper.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn stage_normal_ip_fragments(arena:&mut Arena,original:&mut crate::memory::UniqueBuffer,
    parts:&[Vec<u8>],control_floor:usize)
    ->Result<Vec<(crate::memory::UniqueBuffer,usize,Option<AttemptToken>,bool,SourceKind)>,i32>{
    let mut slots=Vec::with_capacity(parts.len().saturating_sub(1));
    for part in parts.iter().skip(1){
        let mut slot=arena.allocate_preserving(control_floor).map_err(|_|FULL)?;
        if part.len()>slot.writable().len().saturating_sub(14){return Err(INVALID)}
        slot.writable()[14..14+part.len()].copy_from_slice(part);
        slots.push((slot,part.len(),None,true,SourceKind::Other));
    }
    if parts.first().is_none_or(|p|p.len()>original.writable().len().saturating_sub(14)){return Err(INVALID)}
    Ok(slots)
}

#[cfg(all(test,any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
fn h3281_normal_raw_fragments_allocate_before_changing_original(){
    let mut arena=Arena::new(1,4,2048,4,32_000).unwrap();
    let mut original=arena.allocate().unwrap();
    original.writable()[14..18].copy_from_slice(&[1,2,3,4]);
    let parts=vec![vec![0xaa;100],vec![0xbb;80],vec![0xcc;64]];
    // Reserve all remaining credit: the helper cannot modify the original.
    assert!(stage_normal_ip_fragments(&mut arena,&mut original,&parts,3).is_err());
    assert_eq!(&original.writable()[14..18],&[1,2,3,4]);
    let mut extra=stage_normal_ip_fragments(&mut arena,&mut original,&parts,0).unwrap();
    assert_eq!(extra.len(),2);
    for (i,(slot,n,token,raw,_)) in extra.iter_mut().enumerate(){
        assert_eq!(&slot.writable()[14..14+*n],parts[i+1].as_slice());
        assert!(token.is_none()&&*raw);
    }
    assert_eq!(&original.writable()[14..18],&[1,2,3,4]);
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[derive(Clone,Copy)]
struct PhysicalTurnRoute<'a>{ifindex:u32,ifname:&'a str,events:&'a wbd_platform::linux_route_events::RouteEvents}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn background_tun_once(cell:&Mutex<Entry>,tun:&ScopedTunSink,
    stop:&Arc<AtomicBool>,
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    ifindex:u32,
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    ifname:&str,
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    physical_route:Option<PhysicalTurnRoute<'_>>,
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    mut virtual_tx:Option<&mut VirtualTxEndpoint>,
    tx_storage:&mut Vec<TxDispatch>,
    tx_storage_extra:&mut Vec<TxDispatch>,dedicated_ingress:bool,h3305_sndbuf_adapt_on:bool,
    pending:&mut Vec<(crate::memory::UniqueBuffer,usize,Option<AttemptToken>,bool,SourceKind)>,
    prefetched:&mut Vec<crate::memory::UniqueBuffer>,
    ready_records:&mut Vec<crate::memory::FrozenRecord>,
    presentations:&mut Vec<Presentation>,
    actual_firstsend:&mut Vec<(wbd_types::RecordPn,u64)>,
    settle_reuse:&mut NativeSettleReuse,
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    events:&wbd_platform::linux_route_events::RouteEvents,
    jumbo_read:&mut [u8],jumbo_queue:&mut VecDeque<Vec<u8>>,
    active_jumbo:&mut Option<PendingOriginalJumbo>,
    mtu_slow:&mut NormalIpMtuSlow,
    native_m4_clock:bool,tokenized:bool,token_fault:&mut bool,native_clock_receipts:&mut Vec<NativeM4Clock>,retain_retrans:bool,pair_logical:Option<&NativeTcpLogical>,
    mut child_driver_window:Option<&mut Option<(Instant,Instant,usize)>>,
    mut p1:Option<&mut H3197Turn<'_>>,carrier_slots:usize,wide_off_enabled:bool,wide_fixed_enabled:bool,
    wide_fec_counts:&mut [usize;5],mut next_obs:Option<&mut H3202TurnObs>,
    #[cfg(feature="fec2_product_record")]
    ingress:&LoopCounts,
    #[cfg(feature="fec2_product_record")]
    fec_ingress_on:bool
)->Result<TxTurnCompletion,i32>{
    // The caller has ALREADY polled the first TUN packet. Never wait for
    // batch fill: one sparse packet is sealed/submitted immediately.
    // The stack-owned vectors are reserved once per worker (not per DATA).
    // Retain already-read but NOT admitted original M1 loaned small packets
    // across a route/coalescing abort. Never silently clear a kernel-consumed
    // packet on the next owner turn; it still belongs to this generation.
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    let physical_route=Some(PhysicalTurnRoute{ifindex,ifname,events});
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    let virtual_mode=false;
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let virtual_mode=virtual_tx.is_some();
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if physical_route.is_some()==virtual_mode||virtual_mode&&(carrier_slots>32||wide_off_enabled||wide_fixed_enabled||p1.is_some()||next_obs.is_some()){
        return Err(BAD_STAGE)
    }
    let requested_wide=carrier_slots>32;
    *wide_fec_counts=[0;5];
    let mut carrier_slots=carrier_slots;
    let recovered_small=!pending.is_empty();
    // Do not carry speculative ownership across turns/generation changes.
    prefetched.clear();
    ready_records.clear();
    presentations.clear();
    actual_firstsend.clear();
    let started=Instant::now();
    let (generation,defer_route,read_cap)={
        let e=cell.lock().map_err(|_|BAD_STAGE)?;
        if e.phase!=PH_ACTIVE{return Err(BAD_STAGE)}
        #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        if e.shared_tun.as_ref().is_some_and(|shared|
            !shared.alive.load(Ordering::Acquire)){return Err(BAD_STAGE)}
        let defer_route=physical_route.is_some_and(|route|{
            let observed_event=e.flow.route_event(route.events);
            e.tx_route.as_ref().is_some_and(|cache|
                wbd_platform::linux_route_events::classify(cache.route_event_revision,observed_event.revision,cache.observed_at.elapsed())
                    ==wbd_platform::linux_route_events::EventRefresh::Defer)
        });
        // Keep one genuine authenticated M2 feedback slot at all times
        // in Fixed/Auto, and reserve two <=4-row M3 quanta ONLY while
        // queued Parity or a native FEC deadline is imminent. New DATA
        // retains at least 23/32 M4 slots; no packet/flow is reordered.
        #[cfg(feature="fec2_product_record")]
        let read_cap=if fec_ingress_on &&
            (e.fixed_pending.is_some()||e.fixed_applied.is_some()){
            let now=loop_now();
            let stream=e.fec2_live_tx.as_ref();
            if requested_wide&&wide_fixed_enabled&&h3193_wide_fixed6(&e){
                stream.map_or(0,|st|st.pipeline_source_cap_for_slots(63))
            }else if let Some(st)=stream.filter(|st|st.pipeline_has_work()){
                st.pipeline_source_cap()
            }else{original_fec_tx_data_cap(true,
                stream.is_some_and(|st|st.immediate_parity()),
                stream.and_then(|st|st.next_deadline()),now)}
        }else{if requested_wide{64}else{32}};
        #[cfg(not(feature="fec2_product_record"))]
        let read_cap:usize=if requested_wide{64}else{32};
        #[cfg(feature="fec2_product_record")]
        let read_cap=if carrier_slots<32&&fec_ingress_on{
            let slots=carrier_slots.saturating_sub(1);
            if let Some(st)=e.fec2_live_tx.as_ref().filter(|st|st.pipeline_has_work()){
                read_cap.min(st.pipeline_source_cap_for_slots(slots).max(1)).min(carrier_slots)
            }else{read_cap.min(slots.max(1)).min(carrier_slots)}
        }else{read_cap.min(carrier_slots)};
        #[cfg(not(feature="fec2_product_record"))]
        let read_cap=read_cap.min(carrier_slots);
        #[cfg(feature="fec2_product_record")]
        let read_cap=if h3285_control_urgent(&e,loop_now()){0}else{read_cap};
        (e.generation,defer_route,read_cap)
    };
    if defer_route{
        // The source has not been read from TUN yet, so its first arrival
        // cannot be lost by the route's 100ms coalescing window. No busy
        // spin on an already-ready TUN fd or active jumbo plan.
        if !stop.load(Ordering::Acquire){
            thread::sleep(Duration::from_millis(1));
        }
        return Ok(TxTurnCompletion::default())
    }
    let mut ingress_error=false;
    let mut observed=0usize;
    // One stack-local numeric batch, no packet identity or per-packet atomic.
    #[cfg(feature="fec2_product_record")]
    let mut tx_trace=[0u64;8];
    if jumbo_read.len()<M0_TUN_IPV4_MAX{return Err(INVALID)}
    loop {
        if recovered_small||dedicated_ingress||read_cap==0{break}
        if stop.load(Ordering::Acquire){return Err(BAD_STAGE)}
        // A full-size, reusable TUN scratch is necessary: Linux TUN read()
        // truncates a packet irreversibly if called with the 2034B small slab.
        // Only jumbo copies are retained; ordinary traffic moves into the
        // original generation-scoped M1 arena immediately after kernel read.
        if jumbo_queue.len()>=M0_MAX_PENDING_JUMBO{break}
        // Linux TUN read is destructive. Reserve a real owner slab BEFORE
        // consuming a business datagram; deferred packets stay in kernel TUN.
        // The jumbo/rejected/no-data branch drops the unused reservation.
        let pre_read=if let Some(loan)=prefetched.pop(){
            Ok(loan)
        }else{
            let mut e=cell.lock().map_err(|_|BAD_STAGE)?;
            if e.phase!=PH_ACTIVE{return Err(BAD_STAGE)}
            // Every borrowed slab precedes the destructive TUN read and
            // respects the existing 16-slot authenticated receipt reserve.
            #[cfg(feature="fec2_product_record")]
            let control_floor=if e.rx_feedback.is_some()
                && e.fixed_pending.is_none() && e.fixed_applied.is_none() {
                M0_NORMAL_FEEDBACK_SLAB_RESERVE
            }else{0};
            #[cfg(not(feature="fec2_product_record"))]
            let control_floor=0;
            let first=e.arena.allocate_preserving(control_floor);
            // Sparse-first: do NOT allocate a 32-slab packet batch when only
            // one datagram is present. Once >=4 real reads proved the TUN
            // hot, amortize one session lock over up to eight bounded loans.
            // All unused loans are returned before crypto/M4 submission.
            if first.is_ok() && observed>=4 {
                for _ in 0..7.min(read_cap.saturating_sub(observed+1)) {
                    match e.arena.allocate_preserving(control_floor){
                        Ok(loan)=>prefetched.push(loan),
                        Err(_)=>break,
                    }
                }
            }
            first
        };
        let mut reserved=match pre_read{
            Ok(slot)=>slot,
            Err(wbd_types::buffer_contract::BufferContractError::NoCapacity)=>{
                #[cfg(feature="fec2_product_record")]
                {tx_trace[7]+=1;}
                // An already-ready TUN fd is level-triggered. No-spin on
                // saturation, but do not delay other pending work this turn.
                if pending.is_empty() && jumbo_queue.is_empty()
                    && active_jumbo.is_none() && !stop.load(Ordering::Acquire){
                    thread::sleep(Duration::from_millis(1));
                }
                break
            },
            Err(_)=>{ingress_error=true;break}
        };
        let read={
            let mut slots=[&mut jumbo_read[..M0_TUN_IPV4_MAX]];
            tun.read_ready_batch(generation,&mut slots)
        };
        observed+=1;
        match read {
            Ok(batch)=>match batch.entry(0) {
                Some(TunReadyEntry::UntrustedIpv4{len})=>{
                    #[cfg(feature="fec2_product_record")]
                    match jumbo_read.get(9).copied(){
                        Some(17)=>tx_trace[0]+=1,
                        Some(6)=>tx_trace[1]+=1,
                        _=>tx_trace[2]+=1,
                    }
                    #[cfg(feature="fec2_product_record")]
                    if fec_ingress_on{
                        ingress.fec_m1_ingress[0].fetch_add(1,Ordering::Relaxed);
                    }
                    if len>M0_SMALL_ARENA_PAYLOAD {
                        #[cfg(feature="fec2_product_record")]
                        if fec_ingress_on{
                            ingress.fec_m1_ingress[3].fetch_add(1,Ordering::Relaxed);
                        }
                        jumbo_queue.push_back(jumbo_read[..len].to_vec());
                    }else{
                        // Small fresh packet always owns an M1 loan before
                        // kernel TUN consumption. No post-read slot failure.
                        reserved.writable()[14..14+len]
                            .copy_from_slice(&jumbo_read[..len]);
                        pending.push((reserved,len,None,true,SourceKind::Other));
                        #[cfg(feature="fec2_product_record")]
                        if fec_ingress_on{
                            ingress.fec_m1_ingress[1].fetch_add(1,Ordering::Relaxed);
                        }
                    }
                }
                Some(TunReadyEntry::Rejected)=>{
                    #[cfg(feature="fec2_product_record")]
                    {tx_trace[3]+=1;}
                    #[cfg(feature="fec2_product_record")]
                    if fec_ingress_on{
                        ingress.fec_m1_ingress[4].fetch_add(1,Ordering::Relaxed);
                    }
                },
                _=>break, // EAGAIN, EINTR or readiness race: healthy idle
            },
            Err(TunError::Stopped)=>return Err(BAD_STAGE),
            Err(_)=>{ingress_error=true;break},
        }
        if observed>=read_cap || stop.load(Ordering::Acquire){break}
        if pending.len()%8==0 && started.elapsed()>=Duration::from_micros(100){break}
        // A second readiness poll is redundant: read_ready_batch already
        // performs a zero-time poll and the exclusively owned TUN fd is
        // O_NONBLOCK. At 500Mbps this path sees ~45k packets/sec, so an
        // additional poll syscall per record competes with draining the
        // kernel TUN ring and can induce LOCAL packet drops/TCP cwnd cuts.
        // Probe the next packet via the driver's own nonblocking readiness;
        // WouldBlock exits the loop immediately without business blocking.
    }
    // Release speculative unread slabs before source sealing and M4; they
    // cannot delay control allocation or pin repair snapshots.
    prefetched.clear();
    if pending.is_empty() && jumbo_queue.is_empty() && active_jumbo.is_none(){
        #[cfg(feature="fec2_product_record")]
        let due={
            let e=cell.lock().map_err(|_|BAD_STAGE)?;
            let fec=e.fec2_live_tx.as_ref().is_some_and(|s|
                s.immediate_parity() ||
                s.next_deadline().is_some_and(|d|d.0<=loop_now().0));
            let reverse=e.feedback_queued.is_none() && (
                e.native_retire_notice_due||
                e.quality_tx.as_ref().is_some_and(|tx|tx.due(loop_now()))||
                e.quality_rx.as_ref().is_some_and(|q|
                    q.lock().ok().is_some_and(|rx|rx.has_report()))||
                e.rx_feedback.as_ref().is_some_and(|f|
                    f.lock().ok().and_then(|rx|rx.next_deadline())
                    .is_some_and(|d|d.0<=loop_now().0)) ||
                h3285_control_urgent(&e,loop_now())||
                e.quality_rx.as_ref().is_some_and(|q|
                    q.lock().ok().and_then(|rx|rx.next_deadline())
                    .is_some_and(|d|d<=loop_now())));
            fec||reverse
        };
        #[cfg(not(feature="fec2_product_record"))]
        let due=false;
        if !due{
            return if ingress_error{Err(INVALID)}else{Ok(TxTurnCompletion::default())}
        }
    }
    // Route validation and original M1/M3 AEAD/PN/queue admission occur
    // under the current generation's owner. M4's real sendmmsg follows
    // OUTSIDE Entry lock with an immutable original LoanBatch.
    let stage=stage_probe::Scope::new(stage_probe::Stage::TxSeal,pending.len());
    let (batch,first_batch,raw,flow,server_side,generation,admitted,seal_failed,jumbo_staged,fec_scope,p1_scope)={
        let mut guard=cell.lock().map_err(|_|BAD_STAGE)?;
        let e:&mut Entry=&mut guard;
        if e.phase!=PH_ACTIVE||stop.load(Ordering::Acquire){return Err(BAD_STAGE)}
        let flow=e.flow;
        let destination=flow.destination(e.server_side);
        let (frame_budget,jumbo_stamp)=if let Some(PhysicalTurnRoute{ifindex,ifname,events})=physical_route{
        let event=flow.route_event(events);
        if event.healthy{
            h3285_recover_stalled_raw(e,ifname,ifindex,destination,event.revision,stop);
        }
        if let Some(cache)=e.tx_route.as_ref(){
            if wbd_platform::linux_route_events::classify(
                cache.route_event_revision,event.revision,cache.observed_at.elapsed()
            )==wbd_platform::linux_route_events::EventRefresh::Defer{
                return Err(INVALID)
            }
        }
        let refresh=e.tx_route.as_ref().is_none_or(|cache|
            cache.observed_at.elapsed()>=Duration::from_secs(1)
            || cache.ifindex!=ifindex || cache.destination!=destination
            || cache.revision!=e.tx_route_revision
            || cache.route_event_revision!=event.revision
        );
        if refresh{
            // M0 owner snapshot refresh alone cannot resurrect M4's
            // deliberately invalidated ScopedRouteBudget, or change the
            // device MTU bound frozen when its raw FD was opened. Reopen the
            // SAME trusted M4 driver, generation and ifindex ONLY on actual
            // link/route revision change or prior invalidation; never on
            // ordinary 1s refresh or DATA. Exact one background TX worker
            // owns this handle, so no other TX batch can be in flight.
            let has_cache=e.tx_route.is_some();
            e.tx_route=None;
            let snapshot=e.owner.observe_linux_normal_off_route_budget(
                ifname,ifindex,destination
            ).map_err(|_|INVALID)?;
            let must_reopen=raw_driver_reopen_on_route_change(
                has_cache,e.tx_route_revision,snapshot.observed_interface_mtu,
                e.raw_tx_lease_mtu
            );
            if must_reopen{
                let old=e.raw_tx.as_ref().ok_or(BAD_STAGE)?;
                let mut fresh=flow.open_tx_with_reason(ifname,ifindex,e.generation,e.server_side,"route_reopen").map_err(|_|INVALID)?
                    .with_wire_ledger(old.wire_ledger());
                if e.server_side{fresh.configure_client_priority(e.qos_priority).map_err(|_|INVALID)?;}
                if e.h3305_sndbuf_adapt.effective>0&&!fresh.uses_l4(){
                    let expected=old.diagnostic_tx_socket().map_err(|_|INVALID)?.sndbuf_effective_bytes;
                    if !h3305_sndbuf_reapply(&mut fresh,e.generation,expected,"route_reopen"){return Err(INVALID)}
                }
                // One unique active TX loop: no asynchronous kernel data
                // loan may remain when the old FD is retired. Failure keeps
                // the owner fail-closed, never drops a live borrowed slab.
                if old.outstanding()!=0{return Err(BAD_STAGE)}
                old.begin_stop();
                if old.stop_until(Instant::now()+Duration::from_millis(20))!=StopResult::Drained{
                    return Err(BAD_STAGE)
                }
                e.raw_tx=Some(Arc::new(fresh));
                e.raw_tx_lease_mtu=snapshot.observed_interface_mtu;
            }
            e.tx_route_revision=e.tx_route_revision.checked_add(1).ok_or(FULL)?;
            e.tx_route=Some(WorkerRouteBudget{
                scoped:snapshot,observed_at:Instant::now(),ifindex,destination,
                revision:e.tx_route_revision,route_event_revision:event.revision,
            });
            e.counters.route_refresh.fetch_add(1,Ordering::Relaxed);
        }
        (e.tx_route.as_ref().ok_or(BAD_STAGE)?.scoped.frame,JumboCarrierStamp::Physical(event.revision))
        }else{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            {
                let v=virtual_tx.as_deref_mut().ok_or(BAD_STAGE)?;
                if e.server_side||e.flow.is_ipv6(){return Err(BAD_STAGE)}
                #[cfg(feature="fec2_product_record")]
                if e.game_joined||e.auto_low_rate_mode||e.fixed_pending.is_some()||e.fixed_applied.is_some(){return Err(BAD_STAGE)}
                if v.refresh_existing_boundary(Instant::now()).is_err(){stop.store(true,Ordering::Release);return Err(BAD_STAGE)}
                let std::net::IpAddr::V4(dest)=destination else{return Err(BAD_STAGE)};
                e.owner.validate_virtual_worker_budget(&v.budget,v.proof,&v.tx,dest).map_err(|_|BAD_STAGE)?;
                (v.budget.frame,JumboCarrierStamp::Virtual(v.proof.tap().carrier_id()))
            }
            #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
            {return Err(BAD_STAGE)}
        };
        #[cfg(any(target_os="linux",target_os="android"))]
        e.normal_pad_staged.clear();
        let p2_pre_scope=p1.as_ref().is_some_and(|t|t.allow_driver&&t.allow_fixed)&&h3198_fixed_scope(e,true);
        let mut accepted=0usize;
        let mut failed=ingress_error;
        let mut jumbo_staged=false;
        #[cfg(feature="fec2_product_record")]
        {
            // The previous kernel send is synchronous and settled before a
            // new turn may allocate new encrypted FEC PNs.
            if !e.fec2_staged_pns.is_empty(){return Err(BAD_STAGE)}
        }
        let mut actual_turn=None;
        let mut first_batch=None;
        #[cfg(feature="fec2_product_record")]
        let control_only=if h3285_control_priority(carrier_slots,h3285_control_urgent(e,loop_now())){
            // Recheck real physical credit just before sealing, including a
            // cold/retiring carrier without an assigned native TCP owner.
            if !virtual_mode {
            let raw=e.raw_tx.as_ref().ok_or(BAD_STAGE)?;
            if raw.uses_l4(){
                match raw.xsk_owner_credit(){
                    Ok((0,_))=>{
                        h3285_control_not_submitted(e,loop_now(),true);
                        return Ok(TxTurnCompletion{backpressure:true,..Default::default()})
                    },
                    Ok((_positive,_))=>{},
                    Err(_)=>{
                        h3285_control_not_submitted(e,loop_now(),false);
                        return Err(BAD_STAGE)
                    },
                }
            }
            }
            let turn=FirstSendTurn::new(loop_now());
            match stage_original_reverse_feedback(e,loop_now(),turn,frame_budget){
                Ok(true)=>{accepted=1;actual_turn=Some(turn);true},
                Ok(false)=>false,
                Err(_)=>{failed=true;false},
            }
        }else{false};
        #[cfg(not(feature="fec2_product_record"))]
        let control_only=false;
        // An actual due authenticated control gets the first real carrier
        // opportunity, even when only one descriptor is free. Already
        // admitted source loans and original FEC/jumbo state stay untouched.
        if !control_only{
        // Shared/native TCP ingress has already loaned up to 32 sources.
        // Apply the same existing FEC source budget at the actual seal turn;
        // excess unsealed loans stay in the original pending FIFO.
        // Only ready ordinary IPv4 Off sources. Recheck the live scoped
        // driver and current policy after taking Entry; any transition or
        // jumbo leaves the original first 32 opportunity unchanged.
        let mut fixed_wide=requested_wide&&wide_fixed_enabled&&h3193_wide_fixed6(e);
        let mut fixed_wide_stopped=false;
        if requested_wide{
            let valid_frame=Some(frame_budget).is_some_and(|frame|{
                let limit=if fixed_wide{frame.record_payload_mtu.saturating_sub(14).min(frame.link_frame_mtu)}else{frame.link_frame_mtu};
                pending.iter().all(|(_,n,_,_,_)|*n!=0&&*n<=limit)
            });
            if !(fixed_wide||wide_off_enabled&&h3190_wide_off(e)&&pending.len()>32)||
                !jumbo_queue.is_empty()||active_jumbo.is_some()||!valid_frame{carrier_slots=32;fixed_wide=false;}
        }
        // Preserve the exact old scheduler's 32-source domains. In a
        // wide turn the second already-ready prefix is scheduled separately.
        if pending.len()<=32{
            // Exact previous scheduling path for the old batch.
            if crate::v4_ingress_fair::schedule_ready(pending,e.qos_small,|p|{
                let n=p.1;crate::v4_ingress_fair::QosReady::from_ip(&p.0.writable()[14..14+n])
            }){e.qos_ready_turns+=1;}
        }else{
            // An explicit wide turn or the still-owned suffix of a prior
            // wide staging turn. If fallback, leave the suffix untouched.
            let count=if carrier_slots>32{pending.len()}else{32};
            for chunk in pending[..count].chunks_mut(32){
                if crate::v4_ingress_fair::schedule_ready(chunk,e.qos_small,|p|{
                    let n=p.1;crate::v4_ingress_fair::QosReady::from_ip(&p.0.writable()[14..14+n])
                }){e.qos_ready_turns+=1;}
            }
        }
        // A policy/route transition may invalidate an earlier wide credit
        // snapshot. Recover the old Fixed source cap, not the wide cap.
        let mut effective_read_cap=read_cap;
        #[cfg(feature="fec2_product_record")]
        if requested_wide&&carrier_slots<=32&&fec_ingress_on&&
            (e.fixed_pending.is_some()||e.fixed_applied.is_some()){
            let now=loop_now();let stream=e.fec2_live_tx.as_ref();
            effective_read_cap=if let Some(st)=stream.filter(|st|st.pipeline_has_work()){
                st.pipeline_source_cap()
            }else{original_fec_tx_data_cap(true,stream.is_some_and(|st|st.immediate_parity()),stream.and_then(|st|st.next_deadline()),now)};
            effective_read_cap=effective_read_cap.min(carrier_slots);
        }
        // Extra turn reserves a real control opportunity at the final slot;
        // no new timer, waiting, or change to original feedback state.
        let mut turn_sources=if requested_wide {
            let cap=if carrier_slots>32{carrier_slots-1}else{32};
            pending.len().min(effective_read_cap).min(cap)
        }else{pending.len().min(read_cap)};
        // Normal Off snapshot reserves no FEC bytes. The genuine live
        // Fixed/Auto source path adds the original 14-byte SOURCE header.
        let budget=frame_budget;
        #[cfg(feature="fec2_product_record")]
        let live_fec=e.protected_features==7&&(e.fixed_pending.is_some()||e.fixed_applied.is_some());
        #[cfg(not(feature="fec2_product_record"))]
        let live_fec=false;
        let business_mtu=if live_fec{budget.record_payload_mtu.saturating_sub(14)}
            else{budget.single_business_payload_mtu};
        // Auto can resume Fixed on a later turn. Keep its new-flow MSS
        // conservative even when its current first-send owner is Off.
        let future_mtu=if e.auto_low_rate_mode||live_fec{
            budget.record_payload_mtu.saturating_sub(14)
        }else{business_mtu};
        mtu_slow.new_flow_mtu=u16::try_from(future_mtu).ok().filter(|&v|v>=68);
        // Ordinary hot traffic does not enter the exception allocator.
        // Normalize only this previously selected source prefix; retain
        // unprocessed original loans, and never increase carrier/FEC cap.
        if pending[..turn_sources].iter().any(|(_,n,t,raw,_)|*raw&&t.is_none()&&*n>business_mtu){
            let selected=turn_sources;
            let fresh_cap=effective_read_cap.min(carrier_slots.saturating_sub(usize::from(live_fec))).max(selected);
            let mut ready=Vec::with_capacity(fresh_cap);
            let mut deferred=Vec::new();
            #[cfg(feature="fec2_product_record")]
            let control_floor=if !live_fec&&e.rx_feedback.is_some(){M0_NORMAL_FEEDBACK_SLAB_RESERVE}else{0};
            #[cfg(not(feature="fec2_product_record"))]
            let control_floor=0;
            for (mut slab,n,token,raw_tun,kind) in pending.drain(..selected){
                if !raw_tun||token.is_some()||n<=business_mtu{
                    if ready.len()<selected{ready.push((slab,n,token,raw_tun,kind));}
                    else{deferred.push((slab,n,token,raw_tun,kind));}
                    continue
                }
                mtu_slow.oversize+=1;
                let parts=match wbd_platform::ipv4_fragment::fragment_ipv4_df0(
                    &slab.writable()[14..14+n],business_mtu,32){
                    Ok(parts)=>parts,
                    Err(wbd_platform::ipv4_fragment::FragmentError::DfSet)=>{
                        mtu_slow.df1(tun,e.generation,&slab.writable()[14..14+n],business_mtu);
                        continue
                    }
                    Err(_)=>{mtu_slow.rejected+=1;failed=true;continue}
                };
                // On a small actual carrier credit, retain just the same
                // original loan and still service unrelated ready small IPs.
                if parts.len()>fresh_cap{
                    // Cannot ever fit this atomic group in the current
                    // restricted turn. Drop one raw datagram rather than
                    // spin or block other traffic on a permanently tiny ring.
                    mtu_slow.rejected+=1;failed=true;continue
                }
                if parts.len()>fresh_cap.saturating_sub(ready.len()){
                    mtu_slow.deferred+=1;deferred.push((slab,n,token,raw_tun,kind));continue
                }
                let extra=match stage_normal_ip_fragments(&mut e.arena,&mut slab,&parts,control_floor){
                    Ok(extra)=>extra,
                    Err(_)=>{mtu_slow.deferred+=1;deferred.push((slab,n,token,raw_tun,kind));continue}
                };
                slab.writable()[14..14+parts[0].len()].copy_from_slice(&parts[0]);
                mtu_slow.df0_packets+=1;mtu_slow.df0_fragments+=parts.len() as u64;
                ready.push((slab,parts[0].len(),None,true,SourceKind::Other));
                ready.extend(extra);
            }
            turn_sources=ready.len();
            // Only transient exception staging expands this vector; all
            // fragments are in the same immediate source turn. The retained
            // original suffix is bounded by the original input inventory.
            pending.splice(0..0,deferred);
            pending.splice(0..0,ready);
        }
        // All M1 admissions in this synchronous native first-send turn
        // are drained as one loan. FEC/health deadlines use real time below.
        // Ordinary data keeps its original timestamp after normalization.
        let turn=FirstSendTurn::new(loop_now());
        actual_turn=Some(turn);
        let mut source_loans=pending.drain(..turn_sources);
        let source_result=(||->Result<(),i32>{
        for _source_index in 0..turn_sources{
            if stop.load(Ordering::Acquire){failed=true;break}
            #[cfg(feature="fec2_product_record")]
            if fixed_wide&&(fixed_wide_stopped||accepted>=31&&!h3193_continue(e,loop_now())){
                fixed_wide_stopped=true;
                // With exactly 32 already staged, retain one independent
                // control opportunity after the first real loan drain; no
                // further source/repair is allowed by fixed_wide_stopped.
                if first_batch.is_none()&&accepted<32{carrier_slots=32;}
                break
            }
            if carrier_slots>32&&accepted==32&&first_batch.is_none(){
                first_batch=Some(h3190_drain_first(e,turn.ready_at(),tx_storage_extra)?);
            }
            let (mut slab,n,token,raw_tun,kind)=source_loans.next().expect("bounded M1 source loan");
            let native_receipt=if native_m4_clock&&!(raw_tun&&n>=8&&
                u16::from_be_bytes(slab.writable()[20..22].try_into().unwrap())&0x3fff!=0){
                let ip=&slab.writable()[14..14+n];
                let r=NativeM4Clock::from_inner(ip,started);
                #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
                let r=r.or_else(||NativeM4Clock::from_ack_witness(ip,started));
                r.map(|mut r|{
                    r.token=token;r.kind=kind;
                    if retain_retrans&&kind==SourceKind::Retx&&pair_logical.is_some_and(|tcp|
                        tcp.mark_pair_retrans(&mut slab.writable()[14..14+n])){
                        r.retained_plain=Some(slab.writable()[14..14+n].to_vec());
                    }
                    let i=native_clock_receipts.len();native_clock_receipts.push(r);i
                })
            }else{None};
            if token.is_some()&&native_receipt.is_none(){*token_fault=true;return Err(INVALID)}
            if n>business_mtu{
                // Never split or synthesize PTB toward a generated Rust
                // TCP attempt. Its original failure receipt drives recovery.
                mtu_slow.generated_oversize+=u64::from(!raw_tun||token.is_some());
                failed=true;continue
            }
            // The NORMAL small-packet path stays unchanged: no LINK20, no
            // packet copy and no extra timer. One oversized real TUN IPv4
            // packet is slow-path fragmented using M3's immutable single-
            // snapshot plan, then EACH frame follows the original M1 owner,
            // real AEAD/PN, scoped raw lease and kernel syscall. Never seal
            // a naked over-budget ordinary frame.
            let frame_mtu=frame_budget.link_frame_mtu;
            #[cfg(feature="fec2_product_record")]
            if e.protected_features==7 &&
                (e.fixed_pending.is_some()||e.fixed_applied.is_some()){
                let budget=frame_budget;
                // Real TUN input already has a bounded M1 slab. Record
                // EXACTLY where the first-source handoff fails, including
                // the pre-offer record-size guard not covered by source_payload.
                e.counters.fec_m1_stage[0].fetch_add(1,Ordering::Relaxed);
                if n>budget.record_payload_mtu.saturating_sub(14){
                    e.counters.fec_m1_stage[4].fetch_add(1,Ordering::Relaxed);
                }
                let stage=stage_probe::Scope::new(stage_probe::Stage::FecSource,1);
                let source=original_fixed_stage_source(e,slab,n,budget,loop_now(),turn);
                stage.finish(usize::from(matches!(source,Ok(true))));
                match source{
                    Ok(true)=>{
                        if let Some(i)=native_receipt {
                            // The synchronous source callback just staged one kind2 PN.
                            if let Some(&(pn,2,_))=e.fec2_staged_pns.last(){
                                native_clock_receipts[i].pn=Some(wbd_types::RecordPn(pn));
                            }
                        }
                        accepted+=1;
                        e.counters.fec_m1_stage[1].fetch_add(1,Ordering::Relaxed);
                        let quota=e.fec2_live_tx.as_mut().map_or(0,|s|s.pipeline_source_quota());
                        // Reserve every remaining fresh source in this SAME
                        // ready turn, plus the original M2 feedback slot.
                        let slots=carrier_slots.saturating_sub(accepted+turn_sources-_source_index-1);
                        if quota!=0&&slots>1{
                            let before=e.fec2_staged_pns.len();
                            let stage=stage_probe::Scope::new(stage_probe::Stage::FecDue,quota);
                            let due=if fixed_wide{h3193_stage_due(e,budget,loop_now(),turn,slots,Some(quota),&mut first_batch,tx_storage_extra,&mut fixed_wide_stopped)}
                                else{original_fixed_stage_due(e,budget,loop_now(),turn,slots,Some(quota))};
                            if due.is_err(){failed=true;if fixed_wide{fixed_wide_stopped=true;}}
                            stage.finish(e.fec2_staged_pns.len().saturating_sub(before));
                            accepted+=e.fec2_staged_pns.len().saturating_sub(before);
                        }
                    }
                    Ok(false)=>{
                        e.counters.fec_m1_stage[2].fetch_add(1,Ordering::Relaxed);
                    }
                    Err(_)=>{
                        failed=true;
                        e.counters.fec_m1_stage[3].fetch_add(1,Ordering::Relaxed);
                    }
                }
                // An authenticated Fixed source must never silently escape
                // onto Normal/off kind1 when oversize or pressure occurs.
                continue
            }
            #[cfg(feature="fec2_product_record")]
            if fec_ingress_on{
                // Read while genuinely Fixed, but switched mode before the
                // owner processed the retained small packet. Do not infer
                // it entered the FEC source counter.
                e.counters.fec_m1_stage[5].fetch_add(1,Ordering::Relaxed);
            }
            if n<=frame_mtu {
                // Exact inner IPv4 protocol is in original owned M1 slab.
                // Stage-success does not claim a kernel copy or delivery.
                #[cfg(feature="fec2_product_record")]
                let proto=slab.writable().get(14+9).copied();
                #[cfg(any(target_os="linux",target_os="android"))]
                let result={
                    let now=loop_now();
                    let room=frame_budget.record_wire_mtu
                        .min(e.normal_pad_wire_limit)
                        .min(slab.writable().len())
                        .saturating_sub(n.saturating_add(31));
                    let now_ms=now.0/1_000_000;
                    let pad=if let Some(policy)=e.normal_startup_padding.as_mut(){
                        if now_ms.saturating_sub(e.normal_pad_gc_ms)>=30_000{
                            policy.expire_coarse(now_ms);
                            e.normal_pad_gc_ms=now_ms;
                        }
                        policy.propose(&slab.writable()[14..14+n],now_ms,room)
                    }else{0};
                    let result=if let Some(route)=physical_route{
                        let scoped=&e.tx_route.as_ref().ok_or(BAD_STAGE)?.scoped;
                        e.owner.seal_normal_off_padded_with_worker_snapshot(slab,n,scoped,route.ifindex,destination,15,turn.ready_at(),pad)
                    }else{
                        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                        {
                            let v=virtual_tx.as_deref().ok_or(BAD_STAGE)?;
                            let std::net::IpAddr::V4(dest)=destination else{return Err(BAD_STAGE)};
                            e.owner.seal_normal_off_padded_with_virtual_snapshot(slab,n,&v.budget,v.proof,&v.tx,dest,15,turn.ready_at(),pad)
                        }
                        #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                        {return Err(BAD_STAGE)}
                    };
                    if let Ok((pn,_,_))=result{
                        if pad>0{e.normal_pad_staged.push((pn,pad as u16));}
                    }
                    result
                };
                #[cfg(not(any(target_os="linux",target_os="android")))]
                let result={
                    let scoped=&e.tx_route.as_ref().ok_or(BAD_STAGE)?.scoped;
                    e.owner.seal_normal_off_with_worker_snapshot(
                        slab,n,scoped,physical_route.ok_or(BAD_STAGE)?.ifindex,destination,15,turn.ready_at()
                    )
                };
                if let Ok((pn,_seal_seq,_))=result{
                    if let Some(i)=native_receipt{
                        native_clock_receipts[i].pn=Some(wbd_types::RecordPn(pn));
                        #[cfg(feature="m0_v4_probe")]
                        {
                            let r=&native_clock_receipts[i];
                            let seq=u32::from_be_bytes(r.header[24..28].try_into().unwrap());
                            if crate::v4_rust_tcp::m0_trace_seq(seq){
                                eprintln!("WBD_M0_RETRANS_TRACE event=seal seq={} len={} src={} dst={} pn={} seal_seq={} at={:?}",seq,r.len-20-usize::from(r.header[32]>>4)*4,u16::from_be_bytes(r.header[20..22].try_into().unwrap()),u16::from_be_bytes(r.header[22..24].try_into().unwrap()),pn,_seal_seq,Instant::now());
                            }
                        }
                    }
                    accepted+=1;
                    #[cfg(feature="fec2_product_record")]
                    match proto{
                        Some(17)=>tx_trace[5]+=1,
                        Some(6)=>tx_trace[6]+=1,
                        _=>{},
                    }
                }else{failed=true}
                continue;
            }
            let id=e.next_link_packet_id;
            if id==0 || id==u32::MAX || n>65_535 {
                failed=true;continue;
            }
            let source=&slab.writable()[14..14+n];
            let staged=match stage_bounded_original_link(
                &mut e.arena,source,frame_mtu,id,carrier_slots.saturating_sub(accepted)
            ){
                Ok(all)=>all,
                Err(_)=>{failed=true;continue}
            };
            // All pieces are now present in original generation-scoped M1
            // slots. No short arena or malformed LINK part can publish a
            // prefix before this point; reserve a never-reused logical ID.
            e.next_link_packet_id=id+1;
            for (fragment_slab,part_len) in staged{
                if stop.load(Ordering::Acquire){failed=true;break}
                let result=if let Some(route)=physical_route{
                    let scoped=&e.tx_route.as_ref().ok_or(BAD_STAGE)?.scoped;
                    e.owner.seal_fragment_with_worker_snapshot(fragment_slab,part_len,scoped,route.ifindex,destination,15,turn.ready_at())
                }else{
                    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                    {
                        let v=virtual_tx.as_deref().ok_or(BAD_STAGE)?;
                        let std::net::IpAddr::V4(dest)=destination else{return Err(BAD_STAGE)};
                        e.owner.seal_fragment_with_virtual_snapshot(fragment_slab,part_len,&v.budget,v.proof,&v.tx,dest,15,turn.ready_at())
                    }
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    {return Err(BAD_STAGE)}
                };
                if result.is_ok(){accepted+=1}else{failed=true;break}
            }
        }
        Ok(())})();
        // Tokenized unsealed suffix was never attempted. Preserve exact
        // bytes+identity for the next turn or logical handoff, even on Stop.
        // Default retains original drain suffix disposition.
        if tokenized||requested_wide{
            let remainder:Vec<_>=source_loans.collect();
            if !remainder.is_empty(){pending.splice(0..0,remainder);}
        }else{drop(source_loans);}
        source_result?;
        #[cfg(feature="fec2_product_record")]
        if e.protected_features==7 &&
            (e.fixed_pending.is_some()||e.fixed_applied.is_some()){
            // Current Fixed mode does not authorize LINK fragmentation as
            // plain Normal/off. Reject jumbo rather than emit mixed kinds.
            if !jumbo_queue.is_empty()||active_jumbo.is_some(){
                failed=true;jumbo_queue.clear();active_jumbo.take();
            }
            let budget=frame_budget;
            let before=e.fec2_staged_pns.len();
            // All fresh sources for this exact bounded native turn have
            // already been processed. Use otherwise vacant carrier slots
            // for the original outstanding rows rather than waiting for
            // their last millisecond. The due helper still reserves the
            // existing feedback slot and the same kernel batch maximum.
            let fill=turn_sources!=0&&e.fec2_live_tx.as_ref().is_some_and(|s|s.fill_after_sources());
            if !fixed_wide_stopped{
                let slots=carrier_slots.saturating_sub(accepted);
                let due=if fixed_wide{h3193_stage_due(e,budget,loop_now(),turn,slots,fill.then_some(usize::MAX),&mut first_batch,tx_storage_extra,&mut fixed_wide_stopped)}
                    else{original_fixed_stage_due(e,budget,loop_now(),turn,slots,fill.then_some(usize::MAX))};
                if due.is_err(){failed=true;if fixed_wide{fixed_wide_stopped=true;}}
            }
            if fixed_wide_stopped&&first_batch.is_none()&&accepted<32{carrier_slots=32;}
            let after_sources=e.fec2_staged_pns.len().saturating_sub(before);
            if let Some(s)=e.fec2_live_tx.as_mut(){s.note_after_sources_rows(after_sources);}
            accepted+=after_sources;
        }
        // A jumbo is eligible for a new <=32-frame turn even without new
        // TUN readiness. Preserve small packet priority within this turn,
        // so an unrelated fresh datagram is not held behind 48+ pieces.
        if active_jumbo.is_none(){
            if let Some(source)=jumbo_queue.pop_front(){
                let id=e.next_link_packet_id;
                let frame_mtu=frame_budget.link_frame_mtu.min(M0_SMALL_ARENA_PAYLOAD);
                if id==0 || id==u32::MAX{failed=true}
                else{
                    // Reserve exactly once, BEFORE first publish. Even a
                    // later route/Stop/error never reuses this packet ID.
                    e.next_link_packet_id=id+1;
                    match PendingOriginalJumbo::new_scoped(
                        source,id,frame_mtu,e.generation,jumbo_stamp
                    ){
                        Ok(plan)=>*active_jumbo=Some(plan),
                        Err(_)=>failed=true,
                    }
                }
            }
        }
        if accepted<carrier_slots{
            if let Some(plan)=active_jumbo.as_mut(){
                // Route invalidation, generation change or MTU shrink is
                // terminal for an already-issued logical LINK packet.
                let frame_mtu=frame_budget.link_frame_mtu.min(M0_SMALL_ARENA_PAYLOAD);
                if !plan.valid_for_scoped(e.generation,jumbo_stamp,frame_mtu){
                    failed=true;active_jumbo.take();
                }else{
                    match plan.stage_turn(
                        &mut e.arena,frame_mtu,carrier_slots.saturating_sub(accepted)
                    ){
                        Ok(staged)=>{
                            jumbo_staged=!staged.is_empty();
                            for (fragment_slab,part_len) in staged{
                                if stop.load(Ordering::Acquire){
                                    failed=true;break
                                }
                                if (if let Some(route)=physical_route{
                    let scoped=&e.tx_route.as_ref().ok_or(BAD_STAGE)?.scoped;
                    e.owner.seal_fragment_with_worker_snapshot(fragment_slab,part_len,scoped,route.ifindex,destination,15,turn.ready_at())
                }else{
                    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                    {
                        let v=virtual_tx.as_deref().ok_or(BAD_STAGE)?;
                        let std::net::IpAddr::V4(dest)=destination else{return Err(BAD_STAGE)};
                        e.owner.seal_fragment_with_virtual_snapshot(fragment_slab,part_len,&v.budget,v.proof,&v.tx,dest,15,turn.ready_at())
                    }
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    {return Err(BAD_STAGE)}
                }).is_ok(){accepted+=1}else{failed=true;break}
                            }
                            if failed{active_jumbo.take();}
                        }
                        Err(_)=>{failed=true;active_jumbo.take();}
                    }
                }
            }
        }
        // Whether the FEC extension stopped at 32 or merely exhausted
        // existing work, all source/repair staging is now over. Drain the
        // original first loan to leave the single real control opportunity.
        // This is not permission to stage a second FEC or source record.
        if carrier_slots>32&&accepted==32&&first_batch.is_none(){
            first_batch=Some(h3190_drain_first(e,turn.ready_at(),tx_storage_extra)?);
        }
        #[cfg(feature="fec2_product_record")]
        if accepted<carrier_slots{
            match stage_original_reverse_feedback(e,loop_now(),turn,frame_budget){
                Ok(true)=>accepted+=1,
                Ok(false)=>{},
                Err(_)=>failed=true,
            }
        }
        } // original DATA/FEC turn; never run it after a sealed control-only turn
        let turn=actual_turn.ok_or(BAD_STAGE)?;
        if accepted==0{
            #[cfg(feature="fec2_product_record")]
            for (slot,count) in ingress.tx_chain.iter().zip(tx_trace) {
                if count>0{slot.fetch_add(count,Ordering::Relaxed);}
            }
            drain_data_turn_returns(&mut e.arena);
            return if failed{Err(INVALID)}else{Ok(TxTurnCompletion::default())}
        }
        let raw=if virtual_mode{None}else{Some(Arc::clone(e.raw_tx.as_ref().ok_or(BAD_STAGE)?))};
        let available=std::mem::take(tx_storage);
        let batch=match e.owner.drain_tx(turn.ready_at(),available){
            Ok(batch)=>batch,
            Err((_,storage))=>{
                *tx_storage=storage;e.tx_route=None;
                if jumbo_staged{active_jumbo.take();}
                drain_data_turn_returns(&mut e.arena);
                return Err(BAD_STAGE)
            }
        };
        let ready=e.owner.checked_tx_ready(&batch).map_err(|_|BAD_STAGE)?;
        let first_ready=match first_batch.as_ref(){Some(first)=>e.owner.checked_tx_ready(first).map_err(|_|BAD_STAGE)?,None=>&[]};
        if ready.len()>32 || (first_batch.is_some()&&first_ready.len()+ready.len()>carrier_slots) || ready.iter().any(
            |x|x.kind!=crate::runtime::TxKind::Fresh){
            *tx_storage=batch.recycle();
            e.tx_route=None;
            if jumbo_staged{active_jumbo.take();}
            drain_data_turn_returns(&mut e.arena);
            return Err(INVALID)
        }
        // No work belonging to a previous turn is kept alive by this
        // clock sample. Preserve the normal empty/short-loan disposition:
        // only records actually accepted by M4 can count as copied; no
        // expired or unsubmitted PN is replayed or credited.
        // Clone only Arc handles into preallocated metadata, NEVER the
        // plaintext/ciphertext. Both vectors are recycled next turn.
        for x in first_ready.iter().chain(ready.iter()){
            // The M4 scatter header is 40 bytes on IPv4 and 60 on IPv6,
            // options=None; count the complete outer bytes, not ciphertext
            // alone or an RX-derived estimate. Reuse fixed 32-slot metadata.
            actual_firstsend.push((x.record.metadata().pn,
                (x.record.bytes().len()+flow.overhead()) as u64));
            ready_records.push(x.record.clone());
            presentations.push(Presentation{
                ack32:{
                    #[cfg(feature="fec2_product_record")]
                    {e.counters.outer_presentation_ack.load(Ordering::Acquire)}
                    #[cfg(not(feature="fec2_product_record"))]
                    {1}
                },advertised_window:65_535,ip_id:43,
                persona:PacketPersona::Legacy,
            });
        }
        #[cfg(feature="fec2_product_record")]
        let fec_scope=e.protected_features==7&&(e.fixed_pending.is_some()||e.fixed_applied.is_some());
        #[cfg(not(feature="fec2_product_record"))]
        let fec_scope=false;
        // Eligibility was checked before real Fixed staging. The original
        // Stage proof is now deliberately outstanding until the one real M4
        // result. No second FEC turn or 64-record carrier path is authorized.
        #[cfg(feature="fec2_product_record")]
        let p2_scope=p2_pre_scope&&fec_scope&&h3198_fixed_scope(e,false)&&e.fec2_staged_pns.iter().any(|(pn,_,_)|actual_firstsend.iter().any(|(p,_)|p.0==*pn));
        #[cfg(not(feature="fec2_product_record"))]
        let p2_scope=false;
        let p1_scope=!control_only&&p1.as_ref().is_some_and(|t|t.allow_driver)&&(p2_scope||!fec_scope&&h3190_wide_off(e))&&!jumbo_staged&&first_batch.is_none()&&ready_records.len()<=32;
        if let Some(obs)=next_obs.as_deref_mut(){
            obs.seen=true;obs.old=ready_records.len();obs.scope_ok=h3202_scope(e)&&!jumbo_staged&&first_batch.is_none();
            obs.route=physical_route.and_then(|route|h3202_route_stamp(e,route.events));obs.frame_mtu=frame_budget.link_frame_mtu.min(frame_budget.single_business_payload_mtu);
            obs.control_ok=h3202_control_clear(e,loop_now());obs.pad_ok=e.normal_startup_padding.is_none()&&e.normal_pad_staged.is_empty();
            obs.stop_ok=e.phase==PH_ACTIVE&&!stop.load(Ordering::Acquire);
        }
        (batch,first_batch,raw,flow,e.server_side,e.generation,ready_records.len(),failed,jumbo_staged,fec_scope,p1_scope)
    };
    stage.finish(admitted);
    if let (Some(obs),Some(raw))=(next_obs.as_deref_mut(),raw.as_ref()){obs.credit=raw.xsk_observe_ready_credit().map(|(_,_,seat,free)|(seat,free));}
    let stage=stage_probe::Scope::new(stage_probe::Stage::TxDriver,admitted);
    let mut m4_submit_at=if native_m4_clock&&!native_clock_receipts.is_empty(){Some(Instant::now())}else{None};
    // Only an original checked <=32-record immutable Off or eligible Fixed6 P2 L4 batch may
    // leave this TX stack. Its M1 loan stays owned until actual completion.
    // No packet copy: the recycled Vec allocations move to the ring worker
    // and return alongside the actual driver report.
    let mut p1_handled=false;
    let mut p1_report=None;
    let mut p2_async_report=false;
    if let (Some(turn),Some(raw))=(p1.as_deref_mut(),raw.as_ref()){
        if turn.cache.scope(raw,generation){turn.stats.cache_resets+=1;}
        turn.stats.scope_checks+=1;
        if turn.allow_fixed&&fec_scope{turn.stats.fixed_scope_checks+=1;if p1_scope{turn.stats.fixed_scope_eligible+=1;}}
        if !p1_scope||admitted==0||stop.load(Ordering::Acquire){
            turn.stats.scope_skip+=1;
        }else{
            if let Some(worker)=turn.worker(raw,generation){
                let records=std::mem::take(ready_records);let presents=std::mem::take(presentations);
                let driver=Arc::clone(raw);let stop_job=Arc::clone(stop);
                let job=move||{
                    let cpu_origin=owner_thread_cpu_ns();let begin=Instant::now();
                    let report=if stop_job.load(Ordering::Acquire){None}else{
                        Some(if fec_scope{driver.send_fec_multimsg_at(generation,records.as_slice(),flow.ipv4_tuple(server_side),presents.as_slice(),None)}
                            else{driver.send_kernel_multimsg_at(generation,records.as_slice(),flow.ipv4_tuple(server_side),presents.as_slice(),None)})
                    };
                    let end=Instant::now();let cpu=owner_thread_cpu_ns().saturating_sub(cpu_origin);
                    (report,records,presents,begin,end,cpu)
                };
                let mut service_sample=None;let mut was_async=false;let mut ticketed=false;
                let dispatch_started=Instant::now();let mut wait_window=None;
                let outcome=match worker.try_dispatch(job){
                    Ok(ticket)=>{
                        ticketed=true;turn.stats.tickets+=1;was_async=ticket.is_async();
                        turn.stats.actor_dispatch_ns=turn.stats.actor_dispatch_ns.saturating_add(dispatch_started.elapsed().as_nanos() as u64);
                        if was_async{turn.stats.async_tickets+=1;if fec_scope{turn.stats.fixed_async+=1;}if stop.load(Ordering::Acquire){turn.cancel_service()}else{service_sample=turn.service(true);}}
                        else{turn.stats.inline_tickets+=1;}
                        let wait=Instant::now();let result=ticket.wait();let returned=Instant::now();
                        wait_window=Some((wait,returned));
                        let ns=returned.duration_since(wait).as_nanos() as u64;
                        turn.stats.wait_ns=turn.stats.wait_ns.saturating_add(ns);turn.stats.wait_max_ns=turn.stats.wait_max_ns.max(ns);
                        result
                    }
                    Err(job)=>{
                        // Busy means no work was ever executed. Preserve the
                        // original service/send order; never replay a ticket.
                        turn.stats.busy+=1;if stop.load(Ordering::Acquire){turn.cancel_service()}else{turn.service(false);}
                        if turn.fatal{
                            drop(job);native_clock_receipts.clear();ready_records.clear();presentations.clear();
                            *tx_storage=batch.recycle();if let Some(first)=first_batch{*tx_storage_extra=first.recycle();}
                            return Err(BAD_STAGE)
                        }
                        Ok(job())
                    }
                };
                match outcome{
                    Ok((report,records,presents,begin,end,cpu))=>{
                        if ticketed&&!was_async{if stop.load(Ordering::Acquire){turn.cancel_service()}else{turn.service(false);}}
                        *ready_records=records;*presentations=presents;
                        if native_m4_clock&&!native_clock_receipts.is_empty(){m4_submit_at=Some(begin);}
                        if ticketed&&report.is_some(){
                            if was_async{
                                turn.stats.actor_wake_ns=turn.stats.actor_wake_ns.saturating_add(begin.saturating_duration_since(dispatch_started).as_nanos() as u64);
                                if let Some((wait,returned))=wait_window{turn.stats.actor_reply_ns=turn.stats.actor_reply_ns.saturating_add(returned.saturating_duration_since(end.max(wait)).as_nanos() as u64);}
                            }
                            let copied=report.as_ref().unwrap().outcome.accepted_prefix.min(admitted);
                            turn.stats.driver_calls+=1;turn.stats.driver_copied+=copied as u64;
                            if fec_scope&&was_async{turn.stats.fixed_driver_calls+=1;turn.stats.fixed_driver_copied+=copied as u64;p2_async_report=true;}
                            turn.stats.driver_wall_ns=turn.stats.driver_wall_ns.saturating_add(end.duration_since(begin).as_nanos() as u64);
                            turn.stats.driver_cpu_ns=turn.stats.driver_cpu_ns.saturating_add(cpu);
                            if was_async{
                                if let Some(service)=service_sample{
                                    let overlap=end.min(service.end).saturating_duration_since(begin.max(service.begin)).as_nanos() as u64;
                                    if overlap!=0{turn.stats.overlap_jobs+=1;turn.stats.overlap_ns=turn.stats.overlap_ns.saturating_add(overlap);turn.stats.overlap_copied+=copied as u64;
                                        if fec_scope{turn.stats.fixed_overlap_jobs+=1;turn.stats.fixed_overlap_copied+=copied as u64;}}
                                }
                            }
                        }
                        p1_report=report;p1_handled=true;
                    }
                    Err(_)=>{
                        // Worker may have panicked after a real driver call.
                        // There is no authenticated actual prefix to settle;
                        // never invent one or replay these frozen records.
                        turn.stats.worker_faults+=1;turn.stats.fault_records+=admitted as u64;turn.fatal=true;turn.cancel_service();
                        #[cfg(feature="fec2_product_record")]
                        if let Ok(e)=cell.lock(){if let Some(quality)=e.native_outer_quality.as_ref(){
                            quality.note_tx(0,admitted as u64);
                        }}
                        native_clock_receipts.clear();ready_records.clear();presentations.clear();
                        *tx_storage=batch.recycle();if let Some(first)=first_batch{*tx_storage_extra=first.recycle();}
                        return Err(BAD_STAGE)
                    }
                }
            }else{turn.stats.no_worker+=1;}
        }
        if !p1_handled{
            if stop.load(Ordering::Acquire){turn.cancel_service()}else{turn.service(false);}
            if turn.fatal{
                native_clock_receipts.clear();ready_records.clear();presentations.clear();
                *tx_storage=batch.recycle();if let Some(first)=first_batch{*tx_storage_extra=first.recycle();}
                return Err(BAD_STAGE)
            }
            // Match the ordinary driver's actual call boundary even when
            // the deferred service had to run synchronously.
            if native_m4_clock&&!native_clock_receipts.is_empty(){m4_submit_at=Some(Instant::now());}
        }
    }
    let report=if p1_handled{p1_report}else if stop.load(Ordering::Acquire)||admitted==0{None}else{
        let driver_begin=child_driver_window.as_ref().map(|_|Instant::now());
        let report=if let Some(raw)=raw.as_ref(){
        if flow.is_ipv6(){
            raw.send_kernel_multimsg_ipv6(generation,ready_records.as_slice(),flow.ipv6_tuple(server_side),presentations.as_slice())
        }else if admitted>32&&fec_scope{
            raw.send_fec_multimsg_wide_at(generation,ready_records.as_slice(),flow.ipv4_tuple(server_side),presentations.as_slice())
        }else if admitted>32&&!fec_scope{
            raw.send_kernel_multimsg_wide_at(generation,ready_records.as_slice(),flow.ipv4_tuple(server_side),presentations.as_slice())
        }else if fec_scope{
            raw.send_fec_multimsg_at(generation,ready_records.as_slice(),flow.ipv4_tuple(server_side),presentations.as_slice(),None)
        }else{
            raw.send_kernel_multimsg_at(generation,ready_records.as_slice(),flow.ipv4_tuple(server_side),presentations.as_slice(),None)
        }
        }else{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            {
                let v=virtual_tx.as_deref_mut().ok_or(BAD_STAGE)?;
                v.send_ready(flow,generation,server_side,ready_records.as_slice(),presentations.as_slice())
            }
            #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
            {return Err(BAD_STAGE)}
        };
        if let (Some(begin),Some(window))=(driver_begin,child_driver_window.as_mut()){**window=Some((begin,Instant::now(),report.outcome.accepted_prefix.min(admitted)));}
        Some(report)
    };
    stage.finish(report.as_ref().map_or(0,|r|r.outcome.accepted_prefix.min(admitted)));
    if h3305_sndbuf_adapt_on{if let (Some(r),Some(raw))=(report.as_ref(),raw.as_ref()){h3305_sndbuf_after_report(cell,raw,stop,r,admitted);}}
    let stage=stage_probe::Scope::new(stage_probe::Stage::TxSettle,admitted);
    let pn_index=ReadyPnIndex::new(actual_firstsend,settle_reuse.enabled);
    settle_reuse.observe(&pn_index);
    if let Some(at)=m4_submit_at{
        let copied=report.as_ref().map_or(0,|r|r.outcome.accepted_prefix.min(admitted));
        for receipt in native_clock_receipts.iter_mut(){receipt.settle_indexed(&pn_index,copied,at);}
    }
    // Hold only immutable Arc frozen records until the actual synchronous
    // M4 syscall returns. No reserve/ACK is inferred from queue acceptance.
    #[cfg(feature="fec2_product_record")]
    let mut frozen_for_outer=if settle_reuse.enabled{std::mem::take(ready_records)}else{ready_records.clone()};
    ready_records.clear();
    presentations.clear();
    *tx_storage=batch.recycle();
    if let Some(first)=first_batch{*tx_storage_extra=first.recycle();}
    let mut guard=cell.lock().map_err(|_|BAD_STAGE)?;
    let e:&mut Entry=&mut guard;
    let finish=classify_tx_turn(report.as_ref(),admitted,seal_failed);
    #[cfg(feature="fec2_product_record")]
    if let Some(quality)=e.native_outer_quality.as_ref(){
        quality.note_tx(u64::from(finish.copied),u64::from(finish.uncertain));
    }
    if e.phase!=PH_ACTIVE||stop.load(Ordering::Acquire){
        drain_data_turn_returns(&mut e.arena);
        return Err(BAD_STAGE)
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    for (pn,pad) in e.normal_pad_staged.drain(..){
        if pn_index.find(pn).is_some_and(|i|i<finish.copied as usize){
            e.normal_pad_copied.0=e.normal_pad_copied.0.saturating_add(1);
            e.normal_pad_copied.1=e.normal_pad_copied.1.saturating_add(u64::from(pad));
        }
    }
    // An original M1 queue-age eviction can remove an appended M2 record
    // before M4. Its draft is still owned but NOT in the ready batch.
    // Only the actual last ready PN may be counted as copied feedback.
    #[cfg(feature="fec2_product_record")]
    let feedback_last=if let Some((_,pn,_))=e.feedback_queued.as_ref(){
        let last=actual_firstsend.last().is_some_and(|x|x.0.0==*pn);
        if !last && pn_index.find(*pn).is_some(){
            return Err(BAD_STAGE) // never allow reordered control
        }
        last
    }else{false};
    #[cfg(not(feature="fec2_product_record"))]
    let feedback_last=false;
    #[cfg(feature="fec2_product_record")]
    if let Some(shared)=e.original_outer.as_ref(){
        let mut original=shared.lock().map_err(|_|BAD_STAGE)?;
        // OFF never copies immutable ciphertext into v3 repair-only storage.
        // Keep genuine DATA first-copy counts and wire-byte ledger for auto.
        let allow_repair=e.outer_repair_enabled;
        let now=loop_now();
        let copied=(finish.copied as usize).min(frozen_for_outer.len());
        // All actual DATA first-copies contribute F once; only one half,
        // mixed by PN+generation, may pin a frozen repair shadow. This
        // unconditionally preserves the independent first-send fast path.
        let data_count=frozen_for_outer.len()-usize::from(feedback_last);
        let real_copied=copied.min(data_count);
        let mut fresh_bytes=0u64;
        for record in frozen_for_outer.iter().take(real_copied){
            let meta=record.metadata();
            let cipher_len=record.bytes().len();
            // Cosmetic repair is optional: OFF or an unsampled first-send
            // only advances the genuine TCP sequence bound (O(1)); it must
            // not allocate an ACK BTree node or optional frozen payload.
            let selected=allow_repair&&v3_admit_shadow(meta.pn.0,meta.lane,now);
            let indexed=if selected{
                original.outer_ack.on_definitely_sent(
                    meta.pn,meta.seq.0,cipher_len as u32,now).unwrap_or(false)
            }else{
                let _=original.outer_ack.on_definitely_sent_untracked(
                    meta.seq.0,cipher_len as u32,now);
                false
            };
            fresh_bytes=fresh_bytes.saturating_add((cipher_len+
                flow.overhead()) as u64);
            original.sent_fresh=original.sent_fresh.saturating_add(1);
            if indexed{
                // Optional: one exact immutable snapshot after actual M4
                // copy; failed admission is invisible to original DATA.
                let tracked=record.try_v3_repair_snapshot().is_some_and(|frozen|
                    original.shadow.on_sent_adaptive_with_floor(
                        frozen,now,LINUX_ORIGINAL_V3_RETAIN_FLOOR_NS).is_ok());
                if !tracked{
                    original.note_block(OriginalRepairBlockReason::FreshShadow);
                }
            }else if selected{
                // Index saturation or invalid optional metadata cannot
                // consume a slab for a repair that has no ACK hint path.
                original.note_block(OriginalRepairBlockReason::Capacity);
            }
        }
        original.sent_first_wire_bytes=original.sent_first_wire_bytes
            .saturating_add(fresh_bytes);
        // Only ON registers first-send credits in the outer repair budget;
        // OFF keeps the authentic F/R counters but creates no grants/timers.
        if allow_repair && fresh_bytes!=0 {
            let mut global=original_process_repair_quota().lock()
                .map_err(|_|BAD_STAGE)?;
            if global.on_fresh_accepted_batch(
                original.direction,fresh_bytes,now).is_err(){
                original.note_block(OriginalRepairBlockReason::FreshGlobal);
            }
        }
    }
    #[cfg(feature="fec2_product_record")]
    if let Some(tx)=e.quality_tx.as_mut(){
        let fec=e.fixed_pending.is_some()||e.fixed_applied.is_some();
        tx.settle_batch(actual_firstsend,
            finish.copied as usize,finish.uncertain as usize,
            feedback_last,fec,&e.fec2_staged_pns);
    }
    // Keep M2 original outbound DATA denominator separate from a native
    // receipt record. Control is appended last after all application
    // first-sends; failure to preserve this order censors the owner, never
    // counts an authenticated ACK as successful new business DATA.
    // An expired M2 has no eligible kernel record. The real ready suffix,
    // not the existence of an owner-held draft, defines the data boundary.
    // These fields exist only with the feature7 authentic M2 product.
    // The ordinary non-FEC original Go TLS/Normal build must compile.
    #[cfg(feature="fec2_product_record")]
    {
    let payload_copied=(finish.copied as usize).min(
        actual_firstsend.len().saturating_sub(usize::from(feedback_last)));
    if payload_copied>0{
        if let Some(h)=e.native_health.as_mut(){
            h.on_local_business(loop_now().0);
        }
    }
    if let Some((draft,_,has_health))=e.feedback_queued.take(){
        let status=if feedback_last {
            let idx=actual_firstsend.len()-1; // proven nonempty above
            if idx<finish.copied as usize{
                wbd_recovery::FeedbackSendResult::Accepted
            }else if finish.uncertain==1&&idx==finish.copied as usize{
                wbd_recovery::FeedbackSendResult::Uncertain
            }else{
                wbd_recovery::FeedbackSendResult::NotSent
            }
        }else{
            // M1 age eviction or no driver: no authenticated peer receipt.
            wbd_recovery::FeedbackSendResult::NotSent
        };
        let retire=e.native_retire_notice_inflight;
        if has_health||retire{
            let accepted=matches!(status,wbd_recovery::FeedbackSendResult::Accepted);
            e.counters.h3285_health_tx[if accepted{0}else{1}].fetch_add(1,Ordering::Relaxed);
            if accepted{
                eprintln!("H3285_HEALTH_TX_COPY carrier=normal generation={} role={} lane=0 at_ns={} retire={}",
                    e.generation,if e.server_side{"server"}else{"client"},loop_now().0,u8::from(retire));
            }
        }
        if retire{
            e.native_retire_notice_inflight=false;
            e.native_retire_notice_attempts=e.native_retire_notice_attempts.saturating_add(1);
            e.native_retire_notice_sent=matches!(status,wbd_recovery::FeedbackSendResult::Accepted);
            if !e.native_retire_notice_sent{
                let at=loop_now().0;
                e.native_retire_retry_not_before_ns=at.saturating_add(1_000_000_000);
                if let Some(h)=e.native_health.as_mut(){h.on_health_send_result(at,false);}
            }
        }
        if let Some(signal)=e.quality_signal_queued.take(){
            if let Some(tx)=e.quality_tx.as_mut(){
                tx.complete_signal(signal,matches!(status,
                    wbd_recovery::FeedbackSendResult::Accepted),loop_now())?;
            }else{return Err(BAD_STAGE)}
        }
        if let Some(key)=e.quality_report_queued.take(){
            if matches!(status,wbd_recovery::FeedbackSendResult::Accepted){
                if let Some(q)=e.quality_rx.as_ref(){
                    q.lock().map_err(|_|BAD_STAGE)?.retire_sent(key);
                }
            }
        }
        if let Some(d)=draft.as_ref(){
            let feedback=e.rx_feedback.as_ref().ok_or(BAD_STAGE)?;
            feedback.lock().map_err(|_|BAD_STAGE)?
                .on_send_result(d,status,loop_now())
                .map_err(|_|BAD_STAGE)?;
        }
        if has_health{
            if let Some(h)=e.native_health.as_mut(){
                h.on_health_send_result(loop_now().0,
                    matches!(status,wbd_recovery::FeedbackSendResult::Accepted));
            }
        }
    }
    }
    #[cfg(feature="fec2_product_record")]
    {
        let mut parity_copied=0u8;
        let mut parity_not_sent=0u8;
        let mut parity_uncertain=0u8;
        let pipeline=e.fec2_live_tx.as_ref().is_some_and(|s|s.pipeline_enabled());
        use crate::v4_fixed_stream::DriverProof;
        let mut parity_proofs=[DriverProof::NotSent;64];
        let mut proof_count=0usize;
        let mut copied_kinds=[0u8;64];
        let mut local_fec_sources=Vec::new();
        let actual_fec_sources=if settle_reuse.enabled{settle_reuse.fec_sources.clear();&mut settle_reuse.fec_sources}else{&mut local_fec_sources};
        let mut source_copied=0u32;
        let mut source_uncertain=0u32;
        let newly_applied_rev=e.fec2_live_tx.as_ref().map(|s|s.revision().0);
        if wide_fixed_enabled&&requested_wide&&fec_scope{wide_fec_counts[4]=usize::from(feedback_last);}
        for (pn,kind,emitted_rev) in e.fec2_staged_pns.drain(..){
            let idx=pn_index.find(pn);
            let copied=idx.is_some_and(|i|i<finish.copied as usize);
            let uncertain=idx.is_some_and(|i|
                finish.uncertain==1&&i==finish.copied as usize);
            if p2_async_report&&idx.is_some(){
                if let Some(t)=p1.as_deref_mut(){
                    if kind==2{t.stats.fixed_ready_source+=1;if copied{t.stats.fixed_copied_source+=1;}}
                    else if kind==3{t.stats.fixed_ready_repair+=1;if copied{t.stats.fixed_copied_repair+=1;}}
                }
            }
            if wide_fixed_enabled&&requested_wide&&fec_scope&&idx.is_some()&&kind!=4{
                let k=usize::from(kind==3);
                wide_fec_counts[k]+=1;
                if copied{wide_fec_counts[2+k]+=1;}
            }
            if pipeline{
                if copied{copied_kinds[idx.unwrap()]=kind;}
                if kind==3||kind==4{
                    parity_proofs[proof_count]=if copied{DriverProof::Copied}
                        else if uncertain{DriverProof::Uncertain}else{DriverProof::NotSent};
                    proof_count+=1;
                }
            }
            if kind==2{
                if let Some(i)=idx{
                    actual_fec_sources.push(actual_firstsend[i]);
                    if copied{
                        source_copied=source_copied.saturating_add(1);
                        e.fec2_copied_source=e.fec2_copied_source.saturating_add(1);
                    }else if uncertain{
                        source_uncertain=source_uncertain.saturating_add(1);
                        e.fec2_fail_reasons[7]+=1;
                    }else{
                        e.fec2_fail_reasons[7]+=1;
                    }
                }
            }else if kind==3{
                if copied{
                    parity_copied+=1;
                    // A successfully copied OLD sealed parity is still
                    // settled against its job, but MUST NOT witness APPLIED
                    // for the new revision. Only actual same-revision M4
                    // parity after new first source may satisfy the gate.
                    if Some(emitted_rev)==newly_applied_rev{
                        e.fec2_copied_repair=e.fec2_copied_repair.saturating_add(1);
                    }
                }else if uncertain{
                    parity_uncertain+=1;
                    e.fec2_fail_reasons[6]+=1;
                }else{
                    parity_not_sent+=1;
                    e.fec2_fail_reasons[6]+=1;
                }
            }
        }
        // Only original M4 definitely-copied kind2 DATA becomes an M2
        // source denominator. Parity is excluded; uncopied or uncertain
        // DATA is censored. The RX worker later admits C2S receipts only
        // after the same original AEAD+unique replay bitmap.
        if !actual_fec_sources.is_empty(){
            if let Some(first)=e.normal_firstsend_m2.as_ref(){
                let observation=TxTurnCompletion{
                    copied:source_copied,uncertain:source_uncertain,
                    definitely_unsent:(actual_fec_sources.len() as u32)
                        .saturating_sub(source_copied)
                        .saturating_sub(source_uncertain),
                    backpressure:finish.backpressure,
                    failed:finish.failed,
                    invalidate_route:finish.invalidate_route,
                };
                match first.lock(){
                    Ok(mut observer)=>observer.on_real_kernel_turn(
                        actual_fec_sources.as_slice(),observation,loop_now()),
                    Err(_)=>return Err(BAD_STAGE)
                }
            }
        }
        if pipeline{
            let stream=e.fec2_live_tx.as_mut().ok_or(BAD_STAGE)?;
            let cap=if requested_wide&&wide_fixed_enabled{64}else{32};
            stream.observe_pipeline_copy(&copied_kinds[..(finish.copied as usize).min(cap)]);
            if proof_count>0{
                let timing=(wide_fixed_enabled&&fec_scope||stream.h3198_age_enabled()).then(loop_now);
                stream.settle_pipeline_timed(&parity_proofs[..proof_count],timing).map_err(|_|BAD_STAGE)?;
            }
        }else if parity_copied+parity_not_sent+parity_uncertain>0{
            let stream=e.fec2_live_tx.as_mut().ok_or(BAD_STAGE)?;
            stream.settle_staged(parity_copied,parity_not_sent,parity_uncertain)
                .map_err(|_|BAD_STAGE)?;
        }
        // A true kernel copy proves local transmission ONLY. No authentic
        // remote receipt and first TUN delivery has yet confirmed the
        // product. Keep Fixed REQUESTED/PENDING, never fabricate APPLIED.
    }
    if let Some(first)=e.normal_firstsend_m2.as_ref(){
        // Original M2 observes Normal/off first sends here. FEC source
        // DATA is separately accounted above with exact kind2 PNs; repair
        // kind3 is excluded from the source denominator.
        #[cfg(feature="fec2_product_record")]
        let has_fec=e.fixed_pending.is_some()||e.fixed_applied.is_some();
        #[cfg(not(feature="fec2_product_record"))]
        let has_fec=false;
        if !has_fec{
            let data_count=actual_firstsend.len()
                .saturating_sub(usize::from(feedback_last));
            let data=&actual_firstsend[..data_count];
            let copied=finish.copied.min(data_count as u32);
            let uncertain=if finish.uncertain==1 &&
                (finish.copied as usize)<data_count{1}else{0};
            let data_finish=TxTurnCompletion{
                copied,uncertain,
                definitely_unsent:(data_count as u32)
                    .saturating_sub(copied).saturating_sub(uncertain),
                ..finish
            };
            match first.lock(){
                Ok(mut observer)=>observer.on_real_kernel_turn(
                    data,data_finish,loop_now()),
                Err(_)=>return Err(BAD_STAGE)
            }
        }
    }
    actual_firstsend.clear();
    if finish.invalidate_route{if virtual_mode{stop.store(true,Ordering::Release)}else{e.tx_route=None}}
    // The kernel's scoped prefix is the only positive send proof. Never
    // resume a mixed-stride/ambiguous/partially copied logical packet.
    if jumbo_staged && active_jumbo.as_ref().is_some_and(
        |x|x.retire_after_turn(finish,stop.load(Ordering::Acquire))
    ){
        active_jumbo.take();
    }
    drain_data_turn_returns(&mut e.arena);
    #[cfg(feature="fec2_product_record")]
    for (slot,count) in ingress.tx_chain.iter().zip(tx_trace){
        if count>0{slot.fetch_add(count,Ordering::Relaxed);}
    }
    // Even when the tail failed, the definite prefix remains copied and
    // accounted. Dropped/uncertain immutable records are only released
    // after synchronous M4 sendmmsg completes; never reseal/reuse PN.
    // Preserve the original release boundary after arena drain; reuse
    // the vector capacity without an extra clone/drop of every Arc.
    #[cfg(feature="fec2_product_record")]
    if settle_reuse.enabled{frozen_for_outer.clear();*ready_records=frozen_for_outer;}
    stage.finish(finish.copied as usize);
    Ok(finish)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
// An absolute native FEC/real authenticated M2 deadline bounds one
// idle TUN wait. ppoll uses an exact relative ns timespec: no truncated
// sub-millisecond poll(0) spin, and a real newly-ready TUN wakes immediately.
#[cfg(feature="fec2_product_record")]
fn original_fec_tun_wait_ns(queued:bool,next_due:Option<MonoNs>,
    now:MonoNs)->u64 {
    if queued{return 0}
    let Some(due)=next_due else{return 10_000_000};
    due.0.saturating_sub(now.0).min(10_000_000)
}
// Preserve source-first order, authenticated M2 control one slot, and a
// strictly bounded 8/32 opportunity for <=2 native 4-row Parity quanta.
// No size-based reordering, new owner queue, packet copy or unbounded
// priority; unavailable parity capacity returns to DATA the next turn.
// NOTE: a pending group can close while staging new DATA, so it will
// qualify for its reservation on the very next original M4 turn.
#[cfg(feature="fec2_product_record")]
fn original_fec_tx_data_cap(fec_active:bool,queued:bool,
    deadline:Option<MonoNs>,now:MonoNs)->usize {
    if !fec_active{return 32}
    if queued || deadline.is_some_and(|d|
        d.0<=now.0.saturating_add(1_000_000)) {23}
    else{31}
}
#[cfg(all(test,feature="fec2_product_record",target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl")))]
#[test]
fn plan027_expired_m1_ready_batch_zero_has_no_fabricated_kernel_copy(){
    let done=classify_tx_turn(None,0,false);
    assert_eq!((done.copied,done.uncertain,done.definitely_unsent),(0,0,0));
    assert!(done.failed); // not a successful send or a new receipt
    assert!(!done.backpressure&&!done.invalidate_route);
}
#[cfg(all(test,feature="fec2_product_record",target_os="linux",
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl")))]
#[test]
fn h3354_normal_outer_quality_counts_kernel_prefix_not_sealed_batch(){
    use wbd_platform::linux_batch::{KernelSendSignal as S,KernelSendReport};
    use wbd_platform::TxBatchOutcome;
    let q=crate::v4_native_health::OuterQuality::new(true);
    let report=KernelSendReport{
        outcome:TxBatchOutcome{accepted_prefix:3,uncertain_index:Some(3),error:None},
        signal:S::PartialErrnoUnavailable,
    };
    let sent=classify_tx_turn(Some(&report),8,false);
    q.note_tx(u64::from(sent.copied),u64::from(sent.uncertain));
    let none=classify_tx_turn(None,5,false);
    q.note_tx(u64::from(none.copied),u64::from(none.uncertain));
    // A one-record frozen repair is a distinct physical attempt even
    // though its ciphertext and PN are identical to the first copy.
    q.note_tx(1,0);
    let sample=q.prepare(5_000_000_000);
    assert_eq!((sample.tx,sample.uncertain),(4,1));
}
#[cfg(all(test,feature="fec2_product_record"))]
#[test]
fn m0_fec_native_deadline_wait_no_submillisecond_spin(){
    let now=MonoNs(1_000_000_000);
    assert_eq!(original_fec_tun_wait_ns(false,None,now),10_000_000);
    assert_eq!(original_fec_tun_wait_ns(true,None,now),0);
    assert_eq!(original_fec_tun_wait_ns(false,Some(now),now),0);
    assert_eq!(original_fec_tun_wait_ns(false,Some(MonoNs(1_000_900_000)),now),900_000);
    assert_eq!(original_fec_tun_wait_ns(false,Some(MonoNs(1_004_500_000)),now),4_500_000);
    assert_eq!(original_fec_tun_wait_ns(false,Some(MonoNs(1_100_000_000)),now),10_000_000);
}
#[cfg(all(test,feature="fec2_product_record"))]
#[test]
fn m0_fec_native_m4_quanta_control_and_source_fairness_budget(){
    let now=MonoNs(2_000_000_000);
    assert_eq!(original_fec_tx_data_cap(false,true,Some(now),now),32);
    assert_eq!(original_fec_tx_data_cap(true,false,None,now),31);
    assert_eq!(original_fec_tx_data_cap(true,false,
        Some(MonoNs(now.0+1_000_001)),now),31);
    assert_eq!(original_fec_tx_data_cap(true,false,
        Some(MonoNs(now.0+1_000_000)),now),23);
    assert_eq!(original_fec_tx_data_cap(true,true,None,now),23);
    assert_eq!(original_fec_tx_data_cap(true,false,Some(now),now),23);
    // Source FIRST, two whole <=4-row quanta and one M2 reply LAST:
    let remaining=32-original_fec_tx_data_cap(true,true,None,now);
    assert_eq!((remaining.saturating_sub(1)/4).min(5),2);
    assert_eq!(remaining-8,1);
}
#[cfg(feature="fec2_product_record")]
fn loop_readiness_ns(fd:i32,stop:&AtomicBool,timeout_ns:u64)->bool{
    if stop.load(Ordering::Acquire){return false}
    let mut p=PollFd{fd,events:1,revents:0};
    let ns=timeout_ns.min(10_000_000);
    let ts=ClockTimespec{seconds:0,nanoseconds:ns as i64};
    // Linux ppoll is the same ready-fd wait with nanosecond timeout,
    // including a genuine sub-ms sleep. No lock is held through this call.
    let got=unsafe{ppoll(&mut p,1,&ts,std::ptr::null())};
    got>0 && p.revents&1!=0
}
#[cfg(feature="fec2_product_record")]
fn original_raw_rx_stage_snapshot(c:&LoopCounts)->(u64,u64,u64,u64){
    (
        c.rx_chain[0].load(Ordering::Relaxed), // native observed raw L3 entries
        c.rx_chain[1].load(Ordering::Relaxed), // tuple/checksum candidates
        c.rx_chain[5].load(Ordering::Relaxed), // owner TUN-delivered IP
        c.rx.load(Ordering::Relaxed),          // LEGACY 'raw_batches' delivered
    )
}
#[cfg(all(test,feature="fec2_product_record"))]
#[test]
fn m0_plan028_original_raw_rx_true_kernel_vs_delivery_counter_contract(){
    let c=LoopCounts::default();
    c.rx_chain[0].store(37,Ordering::Relaxed);
    c.rx_chain[1].store(21,Ordering::Relaxed);
    c.rx_chain[5].store(9,Ordering::Relaxed);
    c.rx.store(7,Ordering::Relaxed);
    // An old 'raw_batches' zero or flat value never proves that the
    // original IPPROTO_TCP raw socket received no bytes.
    assert_eq!(original_raw_rx_stage_snapshot(&c),(37,21,9,7));
    c.rx.store(0,Ordering::Relaxed);
    assert_eq!(original_raw_rx_stage_snapshot(&c),(37,21,9,0));
}
fn loop_readiness(fd:i32,stop:&AtomicBool,timeout_ms:c_int)->bool{
    if stop.load(Ordering::Acquire){return false}
    let mut p=PollFd{fd,events:1,revents:0};
    // Block only to discover the first ready packet. Further work in the
    // same bounded slice only drains immediately ready packets (timeout 0).
    // Never sleep to fill a batch, and never wait under registry.
    let got=unsafe{poll(&mut p,1,timeout_ms)};
    got>0 && p.revents&1!=0
}

// Accept only a single definitely kernel-copied original FrozenRecord.
// A partial, ambiguous, or backpressured M4 KernelSendReport is never a
// success just because a syscall returned a positive prefix elsewhere.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn raw_ready_prefix_copied(report:&wbd_platform::linux_batch::KernelSendReport,
    expected:usize)->bool{
    report.outcome.accepted_prefix==expected
        && report.outcome.error.is_none()
        && report.outcome.uncertain_index.is_none()
        && report.signal==wbd_platform::linux_batch::KernelSendSignal::None
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn raw_one_packet_copied(report:&wbd_platform::linux_batch::KernelSendReport)->bool{
    raw_ready_prefix_copied(report,1)
}

// A single kernel readiness event can service multiple ALREADY ready packets.
// Bounded by both 32 packets and roughly 100us of actual work, so Stop,
// the opposite direction and later control work get regular opportunities.
// The caller owns the packet buffer/driver; no extra packet Vector is built.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn ready_only_slice(
    stop:&AtomicBool,
    mut next_ready:impl FnMut()->bool,
    mut service:impl FnMut()->bool,
    mut within_budget:impl FnMut()->bool,
)->usize{
    let mut count=0;
    while count<32 && !stop.load(Ordering::Acquire){
        // The caller has already observed one ready packet; never wait
        // again for a first packet or for a larger batch.
        if count!=0 && !next_ready(){break}
        let ok=service();
        count+=1;
        // Sample the monotonic work-slice budget every eight packets, not
        // for every DATA. First-packet/low-rate arrival never waits to batch.
        if !ok || (count%8==0 && !within_budget()){break}
    }
    count
}
// Signed 24-scene Win/WSL2 reverse direction proved that Linux's startup
// low-RTT (~25-65ms) samples can expire detached shadow ciphertext at
// 210-314ms BEFORE true 150/300ms one-way netem reverse receipts arrive.
// Client and server share this exact original TLS/M4 first-send path;
// keep both alive at least 1200ms (shared M2 hard max 1500ms), without a
// PTO retransmission, cloned PN, or first-send slab held across an RTT.
const LINUX_ORIGINAL_V3_RETAIN_FLOOR_NS:u64=1_200_000_000;

// REAL original TLS V4 public product outer retransmission, for either
// direction, using M2's EXISTING single-repair PTO/RACK immutable candidate producer,
// process-global sparse/10% byte grants and exact M4 raw syscall result.
// No simulated receipt, alternative encoder or fresh PN is used anywhere.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn background_original_repair_once(
    cell:&Mutex<Entry>,stop:&AtomicBool,
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    mut virtual_tx:Option<&mut VirtualTxEndpoint>,
)->Result<u32,i32>{
    use wbd_recovery::{
        reserve_frozen_submission,complete_driver_prefix,
        DriverPrefixObservation,BatchSuffixEvidence,RepairSendResult
    };
    if stop.load(Ordering::Acquire){return Ok(0)}
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    let virtual_mode=false;
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let virtual_mode=virtual_tx.is_some();
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if let Some(v)=virtual_tx.as_deref_mut(){
        if v.refresh_existing_boundary(Instant::now()).is_err(){stop.store(true,Ordering::Release);return Err(BAD_STAGE)}
    }
    let (shared,raw,flow,server,generation,mature,ack32,outer_quality)={
        let e=cell.lock().map_err(|_|BAD_STAGE)?;
        if e.phase!=PH_ACTIVE||e.workers.is_none()||
            !e.outer_repair_enabled{return Ok(0)}
        let Some(shared)=e.original_outer.as_ref().map(Arc::clone)
            else{return Ok(0)};
        let raw=if virtual_mode{None}else{Some(e.raw_tx.as_ref().map(Arc::clone).ok_or(BAD_STAGE)?)};
        let Some(mature)=e.normal_firstsend_m2.as_ref().map(Arc::clone)
            else{return Err(BAD_STAGE)};
        if let Some(raw)=raw.as_ref(){
            if raw.is_stopping()||e.tx_route.is_none(){return Ok(0)}
        }else{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            {
                let v=virtual_tx.as_deref().ok_or(BAD_STAGE)?;
                if e.server_side||e.flow.is_ipv6(){return Err(BAD_STAGE)}
                let std::net::IpAddr::V4(dest)=e.flow.destination(false) else{return Err(BAD_STAGE)};
                e.owner.validate_virtual_worker_budget(&v.budget,v.proof,&v.tx,dest).map_err(|_|BAD_STAGE)?;
            }
            #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
            {return Err(BAD_STAGE)}
        }
        (shared,raw,e.flow,e.server_side,e.generation,mature,
         e.counters.outer_presentation_ack.load(Ordering::Acquire),e.native_outer_quality.as_ref().map(Arc::clone))
    };
    let presentation=Presentation{
        ack32,advertised_window:65_535,ip_id:43,
        persona:PacketPersona::Legacy,
    };
    let mut repaired=0;
    let mut examined=0usize;
    loop{
        if stop.load(Ordering::Acquire)||examined>=16{break}
        let now=loop_now();
        let candidate={
            let mut own=shared.lock().map_err(|_|BAD_STAGE)?;
            if own.repair_retry_after_ns.is_some_and(|at|at>now.0){None}
            else{
                own.repair_retry_after_ns=None;
                if own.ready_repairs.is_empty(){
                    let polled=own.shadow.on_timer(now);
                    own.retired=own.retired.saturating_add(polled.releases.len() as u64);
                    own.ready_repairs.extend(polled.candidates); // <=32 handles
                }
                own.ready_repairs.pop_front()
            }
        };
        let Some(candidate)=candidate else{break};
        examined+=1;
        let wire_bytes=(candidate.frozen().bytes().len()+
            flow.overhead()) as u64;
        let now=loop_now();
        // Lock order is uniform: this session shadow then ONE shared global
        // process budget. RX authentic receipts use exactly the same order.
        let reserved={
            let mut own=shared.lock().map_err(|_|BAD_STAGE)?;
            if !own.shadow.preflight(&candidate,now){continue}
            if !v3_send_pps_permit(now){
                own.note_block(OriginalRepairBlockReason::Capacity);
                let _=own.shadow.on_quota_exhausted(&candidate,now);
                own.retired=own.retired.saturating_add(1);
                continue
            }
            let dir=own.direction;
            let route=own.route;
            let mut global=original_process_repair_quota().lock()
                .map_err(|_|BAD_STAGE)?;
            match global.grant(dir,wire_bytes,40_000_000,now){
                Ok(lease)=>{
                    match reserve_frozen_submission(
                        &mut global,lease,route,&own.shadow,
                        &candidate,wire_bytes,now
                    ){
                        Ok(submission)=>{
                            // no mutation, cipher duplication, or new AEAD
                            if submission.driver.metadata!=candidate.frozen().metadata()
                                ||submission.driver.wire.as_ptr()!=
                                    candidate.frozen().bytes().as_ptr(){
                                own.note_block(OriginalRepairBlockReason::Invariant);
                                let _=global.revoke(lease,now);
                                if own.shadow.on_send_result(
                                    &candidate,RepairSendResult::NotSent,now).is_ok(){
                                    own.retired=own.retired.saturating_add(1);
                                }
                                continue
                            }
                            Some((lease,submission.reservation_id,route))
                        },
                        Err(err)=>{
                            let _=global.revoke(lease,now);
                            let reason=original_repair_reserve_block_reason(err);
                            own.note_block(reason);
                            if reason==OriginalRepairBlockReason::Burst{
                                // Existing grant/tokens refill. Keep the same
                                // immutable one-shot handle until bounded expiry;
                                // fresh TUN always has priority over this FIFO.
                                own.repair_burst_deferred=
                                    own.repair_burst_deferred.saturating_add(1);
                                own.repair_retry_after_ns=Some(now.0.saturating_add(5_000_000));
                                own.ready_repairs.push_front(candidate);
                                return Ok(repaired)
                            }
                            if reason==OriginalRepairBlockReason::Quota{
                                if own.shadow.on_quota_exhausted(&candidate,now).is_ok(){
                                    own.retired=own.retired.saturating_add(1);
                                }
                            }else if own.shadow.on_send_result(
                                &candidate,RepairSendResult::NotSent,now).is_ok(){
                                own.retired=own.retired.saturating_add(1);
                            }
                            None
                        }
                    }
                },
                Err(_)=>{
                    own.note_block(OriginalRepairBlockReason::Grant);
                    if own.shadow.on_send_result(
                        &candidate,RepairSendResult::NotSent,now).is_ok(){
                        own.retired=own.retired.saturating_add(1);
                    }
                    None
                }
            }
        };
        let Some((lease,id,route))=reserved else{continue};
        // No owner, quota, or RX lock held across the genuine raw socket IO.
        let (copied,uncertain,suffix)=if let Some(raw)=raw.as_ref(){
            let copied=flow.send_one(raw,generation,server,candidate.frozen(),presentation,false);
            (copied,if copied{None}else{Some(0)},BatchSuffixEvidence::Unproven)
        }else{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            {
                let v=virtual_tx.as_deref_mut().ok_or(BAD_STAGE)?;
                let r=v.send_ready(flow,generation,server,std::slice::from_ref(candidate.frozen()),std::slice::from_ref(&presentation));
                // One real synchronous writev, no unobserved suffix. If
                // syscall was interrupted/short/failed, the one slot is
                // conservative uncertain. Admission/EAGAIN never submitted.
                (r.outcome.accepted_prefix==1,r.outcome.uncertain_index,BatchSuffixEvidence::ProvenNotAttempted)
            }
            #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
            {return Err(BAD_STAGE)}
        };
        // Same existing immutable quota owner; actual kernel result only.
        if let Some(quality)=outer_quality.as_ref(){quality.note_tx(u64::from(copied),u64::from(uncertain.is_some()));}
        let now=loop_now();
        let observation=DriverPrefixObservation::checked(1,usize::from(copied),uncertain,suffix).map_err(|_|BAD_STAGE)?;
        // Complete quota/accounting under the established outer->global
        // lock order, then release both before touching maturity. RX uses
        // maturity->outer->global, so never invert that order here.
        let status={
            let mut own=shared.lock().map_err(|_|BAD_STAGE)?;
            let mut global=original_process_repair_quota().lock()
                .map_err(|_|BAD_STAGE)?;
            let results=complete_driver_prefix(
                &mut global,&[(id,route)],observation,now
            );
            let status=match results {
                Ok(s)=>s.shadow_result(0).unwrap_or(RepairSendResult::Uncertain),
                Err(_)=>RepairSendResult::Uncertain,
            };
            let _=global.revoke(lease,now);
            if status==RepairSendResult::Accepted {
                own.repair_accepted_wire_bytes=own.repair_accepted_wire_bytes
                    .saturating_add(wire_bytes);
            }else if status==RepairSendResult::Uncertain {
                own.repair_uncertain_wire_bytes=own.repair_uncertain_wire_bytes
                    .saturating_add(wire_bytes);
            }
            if copied && status==RepairSendResult::Accepted{
                repaired+=1;
                own.repair_copied=own.repair_copied.saturating_add(1);
            }else if !virtual_mode||status==RepairSendResult::Uncertain{
                own.repair_uncertain=own.repair_uncertain.saturating_add(1);
            }
            status
        };
        // Candidate clone keeps immutable payload alive across this metadata
        // update even if a concurrent authentic receipt already retired the
        // shadow. No owner/global lock is held here.
        if let Ok(mut m)=mature.lock(){
            m.on_possible_recovery(candidate.pn(),status,now);
        }
        #[cfg(feature="fec2_product_record")]
        if status!=RepairSendResult::NotSent{
            // The actual immutable one-shot completion, outside outer/global
            // locks. No ACK-as-delivery or new packet feedback.
            let mut entry=cell.lock().map_err(|_|BAD_STAGE)?;
            if let Some(tx)=entry.quality_tx.as_mut(){
                tx.history.note_possible_repair(candidate.pn());
            }
        }
        // Re-acquire only the outer owner for idempotent payload retirement.
        // A racing receipt may have won; stale completion never resurrects.
        if let Ok(mut own)=shared.lock(){
            if own.shadow.on_send_result(&candidate,status,now).is_ok(){
                own.retired=own.retired.saturating_add(1);
            }
        }
    }
    Ok(repaired)
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
enum StartRequest{
    Physical(u32),
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    Virtual,
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn start_loop(handle:u64,ifindex:u32)->i32{start_loop_request(handle,StartRequest::Physical(ifindex))}
#[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
pub(crate) fn start_virtual_normal_loop(handle:u64)->i32{start_loop_request(handle,StartRequest::Virtual)}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn start_loop_request(handle:u64,request:StartRequest)->i32{
    let physical_ifindex=match request{StartRequest::Physical(i)=>Some(i),
        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
        StartRequest::Virtual=>None};
    let virtual_mode=physical_ifindex.is_none();
    // Only the physical carrier uses an actual host route listener.
    let events=physical_ifindex.map(|_|wbd_platform::linux_route_events::subscribe());
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_some(){return BAD_STAGE}
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if virtual_mode!=e.pending_virtual_normal.is_some(){return BAD_STAGE}
    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
    if virtual_mode{return BAD_STAGE}
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    if virtual_mode{
        #[cfg(feature="fec2_product_record")]
        if e.game_joined||e.auto_low_rate_mode||e.fixed_pending.is_some()||e.fixed_applied.is_some(){return BAD_STAGE}
        let pending=e.pending_virtual_normal.as_ref().unwrap();
        if !pending.binding.late_guard_issued()||e.client_lease_ipv4.is_none()||e.shared_tun.is_none()||e.tun_sink.is_none()
            ||e.server_side||e.flow.is_ipv6()||e.raw_rx.is_some()||e.raw_tx.is_some(){return BAD_STAGE}
        let shared=e.shared_tun.as_ref().unwrap();
        if shared.authenticated_lease!=e.client_lease_ipv4.unwrap()||shared.generation!=e.generation
            ||pending.binding.verify_same_link().is_err(){return BAD_STAGE}
        let Ok(updated)=e.owner.observe_virtual_normal_off_budget(pending.binding.proof(),e.flow)else{return INVALID};
        e.pending_virtual_normal.as_mut().unwrap().budget=updated;
    }
    // Grouped Game2/4 consumes these TLS keys into a different SINGLE
    // GameAdapter. Starting a second Normal owner would duplicate PN/AEAD.
    #[cfg(feature="fec2_product_record")]
    if e.game_joined{return BAD_STAGE}
    let Some(tun)=e.tun_sink.as_ref()else{return BAD_STAGE};
    let raw=e.raw_rx.as_ref().map(Arc::clone);
    let ifname=e.raw_ifname.clone();
    if !virtual_mode&&(raw.is_none()||ifname.is_none()){return BAD_STAGE}
    let tun=Arc::clone(tun);
    let raw_fd=raw.as_ref().map(|r|r.readiness_fd());
    let tun_fd=tun.readiness_fd();
    let dual_tcp=std::env::var("WBD_M0_DUAL_RUST_TCP").ok().as_deref()==Some("1");
    if virtual_mode&&!dual_tcp&&e.shared_tun.as_ref().is_some_and(|sh|sh.receiver.is_none()){return BAD_STAGE}
    if e.shared_tun.as_ref().and_then(|sh|shared_tun_reader(sh.router).ok()).is_some_and(|r|r.gso_rx_mtu.is_some())&&(!dual_tcp||e.server_side){return BAD_STAGE}
    let (qos_l4_mixed,repair_outer_mtu)=if let Some(ifindex)=physical_ifindex{
        let ifname=ifname.as_deref().unwrap();
        if e.raw_tx.is_none(){
            let Ok(tx)=e.flow.open_tx(ifname,ifindex,(handle>>32) as u32,e.server_side) else{return INVALID};
            let Ok(observed)=wbd_platform::linux_packet_preflight::observe_interface_mtu(ifname,ifindex) else{return INVALID};
            e.raw_tx_lease_mtu=observed.kernel_mtu;
            e.raw_tx=Some(Arc::new(tx));
        }
        if e.raw_tx_lease_mtu==0{return BAD_STAGE}
        let qos_carrier=e.raw_tx.as_ref().unwrap();
        if e.server_side&&qos_carrier.configure_client_priority(e.qos_priority).is_err(){return INVALID}
        let mixed=e.server_side.then(||qos_carrier.xsk_qos_contended_flag()).flatten();
        eprintln!("WBD_CLIENT_QOS_APPLIED server={} priority={} small={} carrier=normal backend={}",e.server_side,e.qos_priority,e.qos_small,if qos_carrier.uses_l4(){"l4"}else{"raw"});
        (mixed,u64::from(e.raw_tx_lease_mtu))
    }else{
        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
        {
            let p=e.pending_virtual_normal.as_ref().unwrap();
            eprintln!("WBD_CLIENT_QOS_APPLIED server=false priority={} small={} carrier=normal backend=virtual",e.qos_priority,e.qos_small);
            (None,p.budget.frame.effective_packet_mtu as u64)
        }
        #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
        {return BAD_STAGE}
    };
    let (native_tcp_logical,native_tcp_mtu)=if dual_tcp{
        let destination=e.flow.destination(e.server_side);
        use wbd_codec::path_budget::FecReservation;
        #[cfg(feature="fec2_product_record")]
        let fec=if e.auto_low_rate_mode{FecReservation::V3Fec2Adaptive}
            else if e.fixed_pending.is_some()||e.fixed_applied.is_some(){FecReservation::V3Fec2Fixed}
            else{FecReservation::FixedOff};
        #[cfg(not(feature="fec2_product_record"))]
        let fec=FecReservation::FixedOff;
        let frame=if let Some(ifindex)=physical_ifindex{
            let Ok(budget)=e.owner.observe_linux_route_budget(ifname.as_deref().unwrap(),ifindex,destination,fec)else{return INVALID};
            budget.frame
        }else{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            {e.pending_virtual_normal.as_ref().unwrap().budget.frame}
            #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
            {return BAD_STAGE}
        };
        let Ok(mtu)=u16::try_from(frame.single_business_payload_mtu)else{return INVALID};
        let server=e.server_side;
        let Some((_,epoch))=e.owner.normal_firstsend_identity()else{return BAD_STAGE};
        let Some(sh)=e.shared_tun.as_mut()else{return BAD_STAGE};
        match sh.attach_native_tcp(server,epoch,mtu,"normal","normal"){
            Ok(tcp)=>(Some(tcp),mtu),Err(e)=>return e,
        }
    }else{(None,0)};
    if !e.server_side&&!virtual_mode{
        let ledger=if let Some(logical)=&native_tcp_logical{logical.wire_ledger.clone()}else{wbd_platform::linux_raw_carrier::ScopedWireLedger::enabled()};
        if let Some(ledger)=ledger{if e.raw_tx.as_ref().unwrap().bind_wire_ledger(ledger).is_err(){return BAD_STAGE}}
    }
    let direct_tun=if !virtual_mode&&std::env::var_os("WBD_M0_ARCH_L3").as_deref()==Some(std::ffi::OsStr::new("1")){
        if !dual_tcp||e.server_side{return BAD_STAGE}
        let Some(sh)=e.shared_tun.as_ref()else{return BAD_STAGE};
        match shared_tun_reader(sh.router){Ok(r)=>Some(r),Err(rc)=>return rc}
    }else{None};
    let native_tcp_rx=native_tcp_logical.clone();
    let mut native_tcp_owner:Option<Box<NativeTcpOwner>>=None;
    // Build the independent RX arena and move the exact protected opener
    // only after both original raw/TUN devices have been installed. Never
    // allocate a second crypto instance or credential authority.
    let rx_arena_id=e.generation ^ 0x8000_0000;
    if rx_arena_id==0{return FULL}
    let Ok(mut rx_arena)=Arena::new(rx_arena_id,64,2048,64,1_000_000)
    else{return FULL};
    // Preserve pre-Detach early RX bytes. Original M1 32-slot queue is
    // flushed through the SAME opener and LINK table before the move.
    if e.staged_count>0{
        let e:&mut Entry=&mut e;
        let normal=match e.normal.as_mut(){Some(n)=>n,None=>return BAD_STAGE};
        let returned=match e.owner.drain_normal_off_to_tun(
            normal,&tun,loop_now(),Vec::with_capacity(32)){
            Ok((returned,_,_,_))=>returned,
            Err((_,returned))=>{drop(returned);return BAD_STAGE}
        };
        drop(returned);
        drain_data_turn_returns(&mut e.arena);
    }
    // Android Normal Off uses the same M1 flight capacity as Linux. This
    // is the actual Normal worker entry, so the per-lane cold Game pools
    // (whose negotiated feature byte can also be 3) are not expanded.
    #[cfg(all(target_os="android",feature="fec2_product_record"))]
    if !e.server_side&&!e.auto_low_rate_mode&&e.fixed_pending.is_none()&&
        e.fixed_applied.is_none()&&e.arena.capacity()<2048{
        drain_data_turn_returns(&mut e.arena);
        if e.arena.report().loaned!=0{return BAD_STAGE}
        let Ok(pool)=Arena::new(e.generation,2048,2048,128,4_800_000)
            else{return FULL};
        e.arena=pool;
    }
    // Bind M2 to the ORIGINAL authenticated Go TLS identity before moving
    // the sole AEAD/replay RX to its independent worker. No peer receipt is
    // manufactured; every uncovered mature observation stays UNKNOWN.
    let Some((lane,epoch))=e.owner.normal_firstsend_identity()else{return BAD_STAGE};
    let Ok(first)=NormalFirstSendM2::new(lane,epoch,e.server_side,loop_now())
        else{return INVALID};
    #[cfg(feature="fec2_product_record")]
    let original_outer_rx=if e.original_public_feedback_armed{
        let now=loop_now();
        let direction=wbd_recovery::BudgetDirection{
            tunnel:lane.tunnel,
            direction:first.route.outbound_direction(),
        };
        let route=first.route;
        let Ok(mut shadow)=wbd_recovery::ReceiptState::new(
            lane,wbd_recovery::ReceiptConfig{
                max_shadow_entries:65_536,pto_ns:810_000_000,
                reorder_window_ns:20_000_000,
            }
        )else{return INVALID};
        if shadow.enable_adaptive_timing(600_000_000,50_000_000).is_err()
            || shadow.enable_opportunistic_v3().is_err(){
            return INVALID
        }
        let Some(seq)=e.owner.next_original_record_seq()else{return BAD_STAGE};
        let Ok(outer_ack)=wbd_recovery::outer_ack::OuterAckIndex::new(
            lane,epoch,seq,24_576
        )else{return BAD_STAGE};
        let Ok(mut global)=original_process_repair_quota().lock()else{return BAD_STAGE};
        // RepairBudget independently enforces its finite local burst and
        // sparse/10% epoch ledger. The large configured ceiling remains only
        // an absolute safety cap; it is not extra repair credit or fresh HOL.
        if global.register(direction,wbd_recovery::RepairBudgetConfig{
            outer_mtu:repair_outer_mtu,
            max_repair_bytes_per_epoch:8*1024*1024,
            max_pending_reservations:128,max_pending_bytes:4*1024*1024,
            io_timeout_ns:100_000_000,
        },now).is_err(){return BAD_STAGE}
        if global.enable_opportunistic_v3(direction).is_err()
            || global.bind_receipt_route(direction,route,now).is_err(){return BAD_STAGE}
        let active=Arc::new(Mutex::new(OriginalOuterRepair{
            shadow,epoch,outer_ack,direction,route,sent_fresh:0,sent_first_wire_bytes:0,
            repair_accepted_wire_bytes:0,repair_uncertain_wire_bytes:0,
            authentic_ack:0,
            repair_copied:0,repair_uncertain:0,repair_blocked:0,
            block_reasons:[0;ORIGINAL_REPAIR_BLOCK_REASON_COUNT],retired:0,
            ready_repairs:VecDeque::with_capacity(32),
            repair_retry_after_ns:None,repair_burst_deferred:0,
        }));
        e.original_outer=Some(Arc::clone(&active));
        Some(active)
    }else{None};
    #[cfg(feature="fec2_product_record")]
    // PLAN027 搂0.1: ONLY Auto samples continuously. Fixed config
    // installation is separate from mature network-quality observation.
    if e.original_public_feedback_armed && e.protected_features==7 &&
        e.auto_low_rate_mode{
        e.quality_tx=Some(LinuxQualityTx::new(
            first.lane,first.epoch,first.route.outbound_direction()));
    }
    let mature=Arc::new(Mutex::new(first));
    e.normal_firstsend_m2=Some(Arc::clone(&mature));
    // Only the REAL published original-Go product API explicitly arms the
    // native bidirectional M2 feedback worker under verified epoch. Existing
    // separate-sender scoped source proofs keep their independently
    // authenticated Go health sender; no duplicate two-sender race.
    #[cfg(feature="fec2_product_record")]
    let quality_rx=if e.original_public_feedback_armed &&
        e.protected_features==7 && e.auto_low_rate_mode{
        let (lane,exact_epoch)=match e.owner.normal_firstsend_identity(){
            Some(v)=>v,None=>return BAD_STAGE};
        let direction=if e.server_side{wbd_recovery::WireDirection::ClientToServer}
            else{wbd_recovery::WireDirection::ServerToClient};
        let state=Arc::new(Mutex::new(LinuxQualityRx::new(
            lane,exact_epoch,direction)));
        e.quality_rx=Some(Arc::clone(&state));
        Some(state)
    }else{None};
    #[cfg(feature="fec2_product_record")]
    // PLAN027: no non-Auto per-record bitmap owner; existing bounded
    // encrypted Health and outer ACK remain live on the same Rust worker.
    let feedback_rx:Option<Arc<Mutex<wbd_recovery::RxFeedbackState>>>=None;
    #[cfg(feature="fec2_product_record")]
    if e.original_public_feedback_armed{
        // Same authenticated Health owner in Auto without per-PN M2.
        e.native_health=Some(crate::v4_native_health::HealthClock::new(
            e.native_health_policy,loop_now().0));
        e.native_health_evidence=Some(Arc::new(
            crate::v4_native_health::AuthenticatedActivity::default()));
        let outer_quality=crate::v4_native_health::OuterQuality::new(!e.server_side);
        #[cfg(any(target_os="linux",target_os="android"))]
        // A shared-TUN Normal replacement may receive authenticated Health
        // before it owns the route. Do not publish its short provisional
        // windows until initial route publication or exact MBB promotion.
        if !e.server_side&&e.shared_tun.is_some(){outer_quality.set_visible(false);}
        e.native_outer_quality=Some(Arc::new(outer_quality));
    }
    let normal=match e.normal.take(){Some(n)=>n,None=>return BAD_STAGE};
    let mut original_rx=match e.owner.detach_background_rx(normal){
        Ok(rx)=>rx,
        Err((_,normal))=>{e.normal=Some(normal);return BAD_STAGE},
    };
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android")))]
    if e.protected_features==7 {
        let verified=crate::v4_fec2_live_rx::VerifiedReceiveEpoch{
            generation:e.generation,epoch,
            negotiated_features:e.protected_features,
            // Original-Go TLS binding selects the reverse direction:
            // server opens C2S; client opens S2C, never same-direction keys.
            direction_s2c:!e.server_side,
        };
        if original_rx.arm_fec2_original_go_only(
            verified,Arc::clone(&e.fec2_rx_admit),
            usize::from(e.wire_limit)
        ).is_err(){return BAD_STAGE}
    }
    #[cfg(feature="fec2_product_record")]
    if e.original_public_feedback_armed && e.protected_features==7 &&
        e.fixed_pending.is_some(){
        // TLS feature7 + original Go operator's native FIXED/PENDING
        // authorizes inbound FEC source/repair *parsing*. Sender APPLIED
        // remains separate and requires actual kernel copies plus mature
        // authenticated reverse receipts, never a requested flag.
        e.fec2_rx_admit.store(true,Ordering::Release);
    }
    let mut rx_anchor=e.rx_seq_anchor;
    #[cfg(feature="fec2_product_record")]
    e.counters.outer_presentation_ack.store(rx_anchor as u32,Ordering::Release);
    let rx_flow=e.flow;
    let rx_server_side=e.server_side;
    let rx_assigned_ip=if e.server_side{e.client_lease_ipv4}else{None};
    let rx_peer_persona=e.incoming_peer_persona;
    #[cfg(feature="fec2_product_record")]
    let rx_sack_permitted=e.original_sack_permitted;
    #[cfg(feature="fec2_product_record")]
    let raw_sack_tx=Arc::clone(&cell);
    #[cfg(feature="fec2_product_record")]
    let rx_health_evidence=e.native_health_evidence.as_ref().map(Arc::clone);
    #[cfg(feature="fec2_product_record")]
    let rx_outer_quality=e.native_outer_quality.as_ref().map(Arc::clone);
    let generation=e.generation;
    // Diagnostic-only, opt-in, at most 2 timestamps/sec per worker.
    // No new per-packet atomics, locks, blocking IO or production behavior.
    #[cfg(feature="fec2_product_record")]
    let egress_diag=std::env::var("WBD_FEC_EGRESS_DIAG")
        .ok().as_deref()==Some("1");
    let h3303_diag=h3303_diag_requested(std::env::var_os("WBD_H3303_DIAG").as_deref());
    let shutdown=Arc::new(AtomicBool::new(false));
    let stats=Arc::clone(&e.counters);
    #[cfg(feature="fec2_product_record")]
    let fec_ingress_on=e.protected_features==7 &&
        (e.fixed_pending.is_some()||e.fixed_applied.is_some());
    let stop_rx=Arc::clone(&shutdown);
    let stats_rx=Arc::clone(&stats);
    let raw_for_rx=raw.as_ref().map(Arc::clone);
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let virtual_slots=if let Some(PendingVirtualNormal{binding,budget})=e.pending_virtual_normal.take(){
        let (rx,tx,proof)=binding.into_parts();
        let tx=VirtualTxEndpoint{tx,proof,budget,generation,last_verified:Instant::now(),scratch:[0;80],receipts:VirtualTxReceipts::default()};
        let slots=Arc::new(Mutex::new(VirtualWorkerSlots{rx:Some(rx),tx:Some(tx)}));
        e.virtual_worker_slots=Some(Arc::clone(&slots));Some(slots)
    }else{None};
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let rx_slots=virtual_slots.as_ref().map(Arc::clone);
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let tx_slots=virtual_slots.as_ref().map(Arc::clone);
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    let rx_virtual_mtu=e.virtual_worker_slots.as_ref().and_then(|s|s.lock().ok().and_then(|s|s.tx.as_ref().map(|t|t.proof.tap().effective_local_mtu() as usize))).unwrap_or(0);
    let tun_for_rx=Arc::clone(&tun);
    // Whole native lease registration survives RX/TX/TUN-ingress joins.
    #[cfg(feature="fec2_product_record")]
    let reclaim_registration=crate::v4_allocator_reclaim::Registration::new(2);
    #[cfg(feature="fec2_product_record")]
    let mut reclaim_rx=reclaim_registration.publisher(1);
    #[cfg(feature="fec2_product_record")]
    let mut reclaim_tx=reclaim_registration.publisher(0);
    let Ok(rx)=thread::Builder::new().name("wbd-original-m4-rx".into())
        .spawn(move||{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            let mut carrier_for_rx=match rx_slots.as_ref(){
                Some(s)=>NormalRxEndpoint::Virtual{rx:s.lock().unwrap().rx.take().unwrap(),mtu:rx_virtual_mtu,receipts:VirtualRxReceipts::default()},
                None=>NormalRxEndpoint::Physical(raw_for_rx.as_ref().unwrap().clone())
            };
            let cpu_origin=owner_thread_cpu_ns();
            let mut last_cpu_sample=Instant::now();
            #[cfg(feature="fec2_product_record")]
            let mut last_egress_diag=Instant::now();
            // Opt-in original RAW RX poll/worker telemetry. Local u64
            // counters only, no per-packet remote API or public control.
            #[cfg(feature="fec2_product_record")]
            let mut rx_poll_ready_total=0u64;
            #[cfg(feature="fec2_product_record")]
            let mut rx_poll_idle_total=0u64;
            #[cfg(feature="fec2_product_record")]
            let mut rx_processed_total=0u64;
            #[cfg(feature="fec2_product_record")]
            let mut rx_poll_worker_gap_max_ns=0u64;
            #[cfg(feature="fec2_product_record")]
            let mut rx_processing_max_ns=0u64;
            #[cfg(feature="fec2_product_record")]
            let mut rx_prev_loop_start=Instant::now();
            #[cfg(feature="fec2_product_record")]
            let(mut reclaim_rx_last,mut reclaim_rx_cpu)=([0u64;4],0u64);
            let mut rx_pending=Vec::<crate::memory::UniqueBuffer>::with_capacity(32);
            // NAPI-inspired bounded ready drain: only a successful full
            // existing 32-slot batch permits another nonblocking receive.
            // A short/empty/error turn returns to the original readiness
            // wait; at most three follow-ups before checking readiness.
            let client_rx_drain=native_tcp_rx.is_some()&&!rx_server_side&&
                std::env::var_os("WBD_M0_CLIENT_RX_DRAIN").as_deref()==Some(std::ffi::OsStr::new("1"));
            let mut rx_followup=false;
            let mut rx_followup_budget=0u8;
            let mut rx_drain_skipped_polls=0u64;
            let mut rx_drain_empty=0u64;
            let mut rx_drain_packets=0u64;
            let mut rx_drain_full=0u64;
            let mut middle_offered=0u64;
            let mut middle_full=0u64;
            let mut middle_closed=0u64;
            // Existing opt-in research probe only; one timestamp per 128
            // authenticated inputs, no production clock call per packet.
            let middle_diag=rx_server_side&&crate::v4_rust_tcp::m0_ack_probe_enabled();
            let mut middle_diag_last=Instant::now();
            #[cfg(feature="fec2_product_record")]
            let mut rx_presentation_ack=OriginalPresentationAck::new(rx_anchor);
            #[cfg(feature="fec2_product_record")]
            let mut last_sack_tx_ns=0u64;
            #[cfg(feature="fec2_product_record")]
            let mut last_ack_sent32=rx_anchor as u32;
            while !stop_rx.load(Ordering::Acquire){
                #[cfg(feature="fec2_product_record")]
                if egress_diag{
                    // Account for worker scheduling/waiting versus native
                    // RX processing separately. These checks are absent in
                    // the production default when opt-in env is disabled.
                    let tick=Instant::now();
                    rx_poll_worker_gap_max_ns=rx_poll_worker_gap_max_ns.max(
                        tick.duration_since(rx_prev_loop_start).as_nanos()
                            .min(u64::MAX as u128) as u64);
                    rx_prev_loop_start=tick;
                }
                #[cfg(feature="fec2_product_record")]
                if egress_diag && last_egress_diag.elapsed()>=Duration::from_millis(500){
                    last_egress_diag=Instant::now();
                    // raw_batches is a historical label for stats.rx,
                    // which accumulates delivered IP receipts (not native
                    // recvmmsg batch count). Actual raw packet observations
                    // already exist in rx_chain[0], so publish both without
                    // adding any new hot-path counter or kernel call.
                    let (kernel_observed,tuple_candidates,tun_delivered,
                        delivered_legacy)=original_raw_rx_stage_snapshot(&stats_rx);
                    eprintln!("V4_PUBLIC_FEC2_EGRESS_DIAG role={} side=rx client_port={} generation={} ns={} raw_batches={} rx_err={} fec_source={} fec_parity={} fec_recovered={} tun_failure={} poll_ready={} poll_idle={} processed={} max_loop_gap_ns={} max_processing_ns={} worker_cpu_ns={} kernel_raw_observed={} tuple_candidates={} tun_delivered={} delivered_legacy_raw_batches={}",
                        if rx_server_side{"server"}else{"client"},
                        rx_flow.client_port,generation,
                        loop_now().0,stats_rx.rx.load(Ordering::Relaxed),
                        stats_rx.rx_error.load(Ordering::Relaxed),
                        stats_rx.fec_rx[0].load(Ordering::Relaxed),
                        stats_rx.fec_rx[2].load(Ordering::Relaxed),
                        stats_rx.fec_rx[5].load(Ordering::Relaxed),
                        stats_rx.fec_rx[8].load(Ordering::Relaxed),
                        rx_poll_ready_total,rx_poll_idle_total,rx_processed_total,
                        rx_poll_worker_gap_max_ns,rx_processing_max_ns,
                        owner_thread_cpu_ns().saturating_sub(cpu_origin),
                        kernel_observed,tuple_candidates,tun_delivered,
                        delivered_legacy);
                }
                if last_cpu_sample.elapsed()>=Duration::from_millis(100){
                    let thread_cpu=owner_thread_cpu_ns().saturating_sub(cpu_origin);
                    stats_rx.rx_thread_cpu_ns.store(thread_cpu,Ordering::Relaxed);
                    #[cfg(feature="fec2_product_record")]
                    original_rx.maintain_fec2_idle(loop_now());
                    #[cfg(feature="fec2_product_record")]
                    if reclaim_rx.due(loop_now().0){
                        let counts=[stats_rx.rx.load(Ordering::Relaxed),middle_offered,
                            stats_rx.fec_rx[0].load(Ordering::Relaxed),stats_rx.fec_rx[2].load(Ordering::Relaxed)];
                        reclaim_rx.observe(counts!=reclaim_rx_last||thread_cpu.saturating_sub(reclaim_rx_cpu)>200_000_000,
                            false,counts.into_iter().fold(0u64,u64::saturating_add),thread_cpu);
                        reclaim_rx_last=counts;reclaim_rx_cpu=thread_cpu;
                    }
                    stage_probe::maybe_report(if rx_server_side{"server"}else{"client"},generation,"rx",thread_cpu);
                    last_cpu_sample=Instant::now();
                }
                let followup=rx_followup;
                rx_followup=false;
                let ready=if followup{
                    rx_followup_budget-=1;
                    rx_drain_skipped_polls+=1;
                    true
                }else{
                    rx_followup_budget=if client_rx_drain{3}else{0};
                    if let Some(fd)=raw_fd{loop_readiness(fd,&stop_rx,10)}else{
                        #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                        {
                            use wbd_platform::linux_virtual_tap::Ready;
                            match &mut carrier_for_rx{
                                NormalRxEndpoint::Virtual{rx,..}=>match rx.wait_read(10){
                                    Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>true,
                                    Ready::Timeout|Ready::Interrupted=>false,
                                    _=>{stop_rx.store(true,Ordering::Release);false}
                                },
                                _=>false,
                            }
                        }
                        #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                        {false}
                    }
                };
                #[cfg(feature="fec2_product_record")]
                if egress_diag&&!followup{
                    if ready{rx_poll_ready_total=rx_poll_ready_total.saturating_add(1)}
                    else{rx_poll_idle_total=rx_poll_idle_total.saturating_add(1)}
                }
                if !ready{continue}
                #[cfg(feature="fec2_product_record")]
                let processing_started=if egress_diag{Some(Instant::now())}else{None};
                let mut raw_batch_receipt=(0usize,false);
                // The first admitted record wakes immediately. Re-arm at the
                // end of this already-ready batch if more records arrived;
                // the consumer may have cleared the eventfd meanwhile.
                // No batching delay, no extra queue or change to admission.
                let mut admitted_this_batch=0usize;
                let mut native_tcp_input=|bytes:Vec<u8>|->NativeTcpIngressDisposition{
                    let Some(tcp)=&native_tcp_rx else{return NativeTcpIngressDisposition::Rejected};
                    middle_offered+=1;
                    let at=(middle_diag&&middle_offered&127==0).then(Instant::now);
                    #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
                    let witness=crate::v4_rust_tcp::head_trace::ingress(&bytes);
                    let stage=stage_probe::Scope::new(stage_probe::Stage::RxOffer,1);
                    let disposition=match tcp.offer_middle(bytes,at){
                        NativeMiddleOffer::Accepted=>{
                            if admitted_this_batch==0{tcp.wake.signal();}
                            admitted_this_batch+=1;
                            NativeTcpIngressDisposition::Accepted
                        },
                        NativeMiddleOffer::Suppressed=>{
                            middle_offered-=1;
                            NativeTcpIngressDisposition::Suppressed
                        },
                        NativeMiddleOffer::Full=>{middle_full+=1;NativeTcpIngressDisposition::Rejected},
                        NativeMiddleOffer::Closed=>{middle_closed+=1;NativeTcpIngressDisposition::Rejected},
                    };
                    let admitted=disposition==NativeTcpIngressDisposition::Accepted;
                    stage.finish(usize::from(admitted));
                    #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
                    if let Some(w)=witness{w.record(admitted);}
                    if let Some(now)=at{
                        if now.duration_since(middle_diag_last)>=Duration::from_secs(1){
                            middle_diag_last=now;
                            eprintln!("WBD_M0_TCP_INGRESS_LIVE generation={} at={:?} offered={} full={} disconnected={}",
                                generation,now,middle_offered,middle_full,middle_closed);
                        }
                    }
                    disposition
                };
                let result=background_raw_once(
                    &mut original_rx,&mut rx_arena,&mut rx_anchor,
                    rx_flow,generation,rx_server_side,rx_peer_persona,
                    rx_assigned_ip,
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    raw_for_rx.as_ref().unwrap(),
                    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                    &mut carrier_for_rx,
                    &tun_for_rx,
                    &stop_rx,&mut rx_pending,&mut raw_batch_receipt,
                    if native_tcp_rx.is_some(){Some(&mut native_tcp_input)}else{None},&mature,
                    #[cfg(feature="fec2_product_record")]
                    &stats_rx,
                    #[cfg(feature="fec2_product_record")]
                    &mut rx_presentation_ack,
                    #[cfg(feature="fec2_product_record")]
                    rx_sack_permitted,
                    #[cfg(feature="fec2_product_record")]
                    &raw_sack_tx,
                    #[cfg(feature="fec2_product_record")]
                    &mut last_sack_tx_ns,
                    #[cfg(feature="fec2_product_record")]
                    &mut last_ack_sent32,
                    #[cfg(feature="fec2_product_record")]
                    feedback_rx.as_ref(),
                    #[cfg(feature="fec2_product_record")]
                    quality_rx.as_ref(),
                    #[cfg(feature="fec2_product_record")]
                    original_outer_rx.as_ref(),
                    #[cfg(feature="fec2_product_record")]
                    rx_health_evidence.as_ref(),
                    #[cfg(feature="fec2_product_record")]
                    rx_outer_quality.as_ref()
                );
                if admitted_this_batch>1{
                    if let Some(tcp)=&native_tcp_rx{tcp.wake.signal();}
                }
                #[cfg(feature="fec2_product_record")]
                if let Some(t)=processing_started{
                    rx_processing_max_ns=rx_processing_max_ns.max(
                        t.elapsed().as_nanos().min(u64::MAX as u128) as u64);
                }
                if followup{
                    rx_drain_packets+=raw_batch_receipt.0 as u64;
                    if raw_batch_receipt.1{rx_drain_empty+=1;}
                    if raw_batch_receipt.0==32{rx_drain_full+=1;}
                }
                rx_followup=client_rx_drain&&result.is_ok()&&raw_batch_receipt.0==32&&rx_followup_budget!=0;
                match result{
                    Ok(n)=>{
                        stats_rx.rx.fetch_add(u64::from(n),Ordering::Relaxed);
                        #[cfg(feature="fec2_product_record")]
                        if egress_diag{
                            rx_processed_total=rx_processed_total.saturating_add(u64::from(n));
                        }
                    }
                    // A speculative nonblocking EAGAIN is not an RX
                    // error; preserve every other existing error path.
                    Err(_) if followup&&raw_batch_receipt.0==0&&raw_batch_receipt.1=>{},
                    Err(_)=>{stats_rx.rx_error.fetch_add(1,Ordering::Relaxed);}
                }
            }
            #[cfg(feature="fec2_product_record")]
            original_rx.report_fec2_idle_stop();
            #[cfg(feature="fec2_product_record")]
            if h3303_diag{
                let loads=|v:&AtomicU64|v.load(Ordering::Relaxed);
                let fields=h3303_normal_rx_fields(stats_rx.rx_chain.each_ref().map(loads),
                    stats_rx.fec_rx.each_ref().map(loads),stats_rx.fec_rx_ip.each_ref().map(loads));
                eprintln!("H3303_RX_STAGE_STOP carrier=normal role={} generation={} client_port={} outer_family={} fec_enabled={}{} middle_offered={} middle_full={} middle_closed={} cpu_ns={}",
                    if rx_server_side{"server"}else{"client"},generation,rx_flow.client_port,
                    if rx_flow.is_ipv6(){6}else{4},u8::from(fec_ingress_on),fields,
                    middle_offered,middle_full,middle_closed,owner_thread_cpu_ns().saturating_sub(cpu_origin));
            }
            // One numeric-only report on final Stop, never a hot-path log.
            // Bounded high water, age/active eviction, and typed rejected
            // symbols distinguish capacity pressure from genuine codec fail.
            #[cfg(feature="fec2_product_record")]
            if let Some(c)=original_rx.fec2_capacity_report(){
                eprintln!("V4_PUBLIC_FEC2_RX_CAP role={} peak_active={} peak_bytes={} pressure_evicted={} age_evicted={} reorder_evicted={} invalid_retired={} refused_bytes={} reject_invalid={} reject_capacity={} reject_conflict={} reject_codec={} active_limit={}",
                    if rx_server_side{"server"}else{"client"},
                    c.peak_active,c.peak_stored_bytes,c.evicted_pressure,c.evicted_age,
                    c.evicted_reorder,c.invalid_retired,
                    c.refused_bytes,c.rejected_invalid,c.rejected_capacity,
                    c.rejected_conflict,c.rejected_codec,c.active_limit);
                if c.recovery.enabled{
                    let r=c.recovery;
                    eprintln!("WBD_FEC_RECOVERY_SAMPLE role={} full_blocks={} full_missing={} partial_blocks={} partial_symbols={} partial_missing={} unknown_k_blocks={} active_at_snapshot={} non_age_full_missing={} recovered_symbols={} decode_age_bins={:?} pressure_complete={} pressure_incomplete={} pressure_unknown={} pressure_full_missing={}",
                        if rx_server_side{"server"}else{"client"},
                        r.full_blocks,r.full_missing,r.partial_blocks,r.partial_symbols,r.partial_missing,
                        r.unknown_k_blocks,r.active_at_snapshot,r.non_age_full_missing,
                        r.recovered_symbols,r.decode_age_bins,r.pressure_complete,r.pressure_incomplete,
                        r.pressure_unknown,r.pressure_full_missing);
                }
            }
            if native_tcp_rx.is_some(){
                eprintln!("WBD_M0_TCP_INGRESS offered={} full={} disconnected={}",middle_offered,middle_full,middle_closed);
                eprintln!("WBD_M0_CLIENT_RX_DRAIN enabled={} skipped_polls={} packets={} full_batches={} empty={}",client_rx_drain,rx_drain_skipped_polls,rx_drain_packets,rx_drain_full,rx_drain_empty);
                // Fixture-only boundary receipt, once at existing RX Stop.
                // It is not a delivery/controller input or periodic monitor.
                if !virtual_mode&&(h3303_diag||std::env::var_os("WBD_M0_RX_PACKET_STATS").as_deref()==Some(std::ffi::OsStr::new("1"))){
                    match raw_for_rx.as_ref().unwrap().diagnostic_packet_rx_counts(){
                        Ok((packets,drops))=>eprintln!("WBD_M0_RAW_RX_PACKET_STATS packets={} drops={}",packets,drops),
                        Err(e)=>eprintln!("WBD_M0_RAW_RX_PACKET_STATS unavailable={:?}",e),
                    }
                }
            }
            #[cfg(feature="fec2_product_record")]
            eprintln!("H3285_HEALTH_RX_STOP carrier=normal generation={} role={} lane=0 seen={} retire_seen={}",generation,
                if rx_server_side{"server"}else{"client"},stats_rx.h3285_health_rx[0].load(Ordering::Relaxed),stats_rx.h3285_health_rx[1].load(Ordering::Relaxed));
            stage_probe::report(if rx_server_side{"server"}else{"client"},generation,"rx","stop",owner_thread_cpu_ns().saturating_sub(cpu_origin));
            // No outstanding kernel borrow after the synchronous call,
            // and STOP joins this thread before retiring original drivers.
            rx_pending.clear();
            rx_arena.drain_returns_bounded(M0_DATA_RETURN_TURN_CAP);
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            if let (Some(s),NormalRxEndpoint::Virtual{rx,receipts,..})=(rx_slots,carrier_for_rx){
                eprintln!("H3441_VIRTUAL_RX_STOP generation={} frame={} slot={} filtered={} arp_copied={} arp_failed={} ack_copied={} ack_failed={}",generation,receipts.frames,receipts.slots,receipts.filtered,receipts.arp_copied,receipts.arp_failed,receipts.ack_copied,receipts.ack_failed);
                s.lock().unwrap().rx=Some(rx);
            }
            stats_rx.rx_thread_cpu_ns.store(
                owner_thread_cpu_ns().saturating_sub(cpu_origin),Ordering::Relaxed);
        })
    else{
        // The original RX state was consumed by the attempted spawn; fail
        // closed and require normal Stop rather than resurrecting keys.
        e.phase=PH_STOPPING;
        return INVALID
    };
    // A protected server /32 chooses the ONE physical TUN reader; the
    // previous single-owner reader remains unchanged for manual sessions.
    #[cfg(any(target_os="linux",target_os="android"))]
    let shared_mode=e.shared_tun.is_some();
    #[cfg(not(any(target_os="linux",target_os="android")))]
    let shared_mode=false;
    #[cfg(feature="fec2_product_record")]
    let split_ingress=shared_mode||(e.original_public_feedback_armed &&
        e.protected_features==7 && e.fixed_pending.is_none() &&
        e.fixed_applied.is_none());
    #[cfg(not(feature="fec2_product_record"))]
    let split_ingress=shared_mode;
    let (ingress_send,normal_ingress_recv)=work_mailbox::fifo::<OriginalTunIngress>(1024);
    #[cfg(any(target_os="linux",target_os="android"))]
    let mut ingress_recv=if dual_tcp{None}else if shared_mode{
        let Some(rx)=e.shared_tun.as_mut().and_then(|sh|sh.receiver.take())
        else{return BAD_STAGE};
        Some(rx)
    }else{Some(normal_ingress_recv)};
    #[cfg(not(any(target_os="linux",target_os="android")))]
    let mut ingress_recv=Some(normal_ingress_recv);
    // TX and the dedicated FD reader hold independent Arc handles; the
    // original bounded TunSink remains one object/one generation/one FD.
    let tun_for_ingress=Arc::clone(&tun);
    let stop_tx=Arc::clone(&shutdown);
    let tx_events=events.as_ref().map(Arc::clone);
    let tx_cell=Arc::clone(&cell);
    #[cfg(feature="fec2_product_record")]
    let diag_ifname=ifname.clone();
    let tx_ifname=ifname;
    let tx_server_side=e.server_side;
    let tx_sparse_isolation=cfg!(any(target_os="linux",target_os="android"))&&e.qos_small&&h3288_sparse_isolation_requested()&&native_tcp_logical.as_ref().is_some_and(|l|l.sender.bulk_isolation_enabled());
    // Explicit experiment only. Auto and non-grade6 Fixed require a
    // separate prospective liability contract; never enable silently.
    #[cfg(feature="fec2_product_record")]
    let relay_fixed=if e.auto_low_rate_mode{None}else{match e.fixed_applied.or(e.fixed_pending){None=>Some(false),Some((6,_))=>Some(true),_=>None}};
    #[cfg(not(feature="fec2_product_record"))]
    let relay_fixed=Some(false);
    let relay_config=if e.server_side||virtual_mode{None}else{crate::v4_uplink_wire_budget::linux_relay_configured_rate().zip(relay_fixed).and_then(|(rate,fixed)|native_tcp_logical.as_ref().and_then(|l|l.wire_ledger.clone()).map(|ledger|(rate,fixed,ledger)))};
    let tx_cpu=if virtual_mode{None}else{e.shared_tun.as_ref().and_then(|sh|sh.tx_cpu.clone())};
    let Ok(tx)=thread::Builder::new().name("wbd-original-m4-tx".into())
        .spawn(move||{
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            let mut virtual_tx=tx_slots.as_ref().map(|s|s.lock().unwrap().tx.take().unwrap());
            let p1_cpu=tx_cpu.clone();
            let mut cpu=tx_cpu.clone().map(|a|a.pin(generation,if tx_server_side{"normal"}else{"normal-client"}));
            let split_role=tx_cpu.clone();
            let mut split=if cpu.as_ref().is_some_and(|c|c.independent_helper_eligible()){
                tx_cpu.as_ref().and_then(|c|c.helper("A")).and_then(start_owner_helper)
            }else{None};
            if split.is_none(){if let Some(role)=split_role.as_ref(){role.release_helper();}}
            let split_started=split.is_some();
            let mut split_revoked=false;
            let mut split_work=0usize;
            let mut split_inputs=0usize;
            let mut split_pressure=false;
            let mut split_pressure_turns=0u64;
            let h3174_shards=tx_server_side&&std::env::var_os("WBD_H3174_SHARDS").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3187_child=tx_server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3187_CHILD_M4").as_deref()==Some(std::ffi::OsStr::new("1"));
            let mut h3187_gates=[0u64;9];
            let h3192_fence=h3187_child&&std::env::var_os("WBD_H3192_CHILD_FENCE").as_deref()==Some(std::ffi::OsStr::new("1"));
            let mut h3192_gates=[0u64;11];let mut h3192_inventory=[0u64;5];let mut h3192_blocked_hist=[0u64;5];
            let mut h3192_front_classes=[0u64;9];
            // Metadata scratch only: no extra packet queue or credit.
            let mut h3192_seen=Vec::<AttemptToken>::with_capacity(if h3192_fence{96}else{0});
            let h3179_all=h3174_shards&&std::env::var_os("WBD_H3179_ALL_MIDDLE").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3179_batch=h3174_shards&&(h3179_all||std::env::var_os("WBD_H3179_MAILBOX_BATCH").as_deref()==Some(std::ffi::OsStr::new("1")));
            let mut shard_prefix=Vec::<(u8,OriginalTunIngress)>::with_capacity(if h3179_batch{8}else{0});
            let h3171_ack=tx_server_side&&std::env::var_os("WBD_H3171_ACK_PARALLEL").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3171_budget=tx_server_side&&std::env::var_os("WBD_H3171_BUDGET").as_deref()==Some(std::ffi::OsStr::new("1"));
            let mut h3171_debt=false;let mut h3171_failed=false;
            let mut split_skipped_ready=0u64;
            let mut split_frames=Vec::<Vec<u8>>::new();
            let cpu_origin=owner_thread_cpu_ns();
            let mut last_cpu_sample=Instant::now();
            #[cfg(feature="fec2_product_record")]
            let mut last_egress_diag=Instant::now();
            #[cfg(feature="fec2_product_record")]
            let mut diag_turn_err=[0u64;4]; // aggregate only in explicit opt-in
            let h3190_wide=tx_server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3190_WIDE_OFF").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3193_wide=tx_server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3193_WIDE_FIXED6").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h319x_wide=h3190_wide||h3193_wide;
            let h3197_requested=tx_server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3197_M4_WORKER").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3197_enabled=h3197_requested&&!h3187_child&&!h319x_wide;
            let h3198_fixed=h3197_enabled&&std::env::var_os("WBD_H3198_FIXED_M4").as_deref()==Some(std::ffi::OsStr::new("1"));
            // H3200 variants isolate actual independent-service eligibility
            // and the A4 helper/actor same-core competition. Both opt-in.
            let h3200_seat_only=h3197_enabled&&std::env::var_os("WBD_H3200_M4_SEAT_ONLY").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3200_local_service=h3197_enabled&&std::env::var_os("WBD_H3200_M4_LOCAL_SERVICE").as_deref()==Some(std::ffi::OsStr::new("1"));
            let h3204_obs=tx_server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3204_FLOW_READY_OBS").as_deref()==Some(std::ffi::OsStr::new("1"));
             let h3202_obs=h3204_obs||(tx_server_side&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3202_NEXT_STAGE_OBS").as_deref()==Some(std::ffi::OsStr::new("1")));
            let mut h3202_stats=H3202Stats::default();
             if h3204_obs{h3202_stats.flow_ready=Some(H3204Stats::default());}
            let mut h3197_stats=H3197Stats::default();let mut h3197_cache=H3197Cache::default();
            let mut h3197_seen=Vec::<AttemptToken>::with_capacity(if h3197_enabled{96}else{0});
            let mut h3193_encoded=0u64;let mut h3193_records=0u64;
            let mut h3193_fec_wide=[0u64;6];let mut h3193_control_only_wide=0u64;
            let mut h3190_turns=0u64;let mut h3190_copied=0u64;
            let mut h3190_ready_wide=0u64;let mut h3190_pending_peak=0usize;
            let mut tx_storage=Vec::<TxDispatch>::with_capacity(32);
            let mut tx_storage_extra=Vec::<TxDispatch>::with_capacity(if h319x_wide{32}else{0});
            let mut tx_pending=Vec::<(crate::memory::UniqueBuffer,usize,Option<AttemptToken>,bool,SourceKind)>::with_capacity(if h319x_wide{64}else{32});
            let mut tx_prefetched=Vec::<crate::memory::UniqueBuffer>::with_capacity(8);
            let mut tx_records=Vec::<crate::memory::FrozenRecord>::with_capacity(if h319x_wide{64}else{32});
            let mut tx_presentations=Vec::<Presentation>::with_capacity(if h319x_wide{64}else{32});
            let mut tx_actual_firstsend=Vec::<(wbd_types::RecordPn,u64)>::with_capacity(if h319x_wide{64}else{32});
            let mut settle_reuse=NativeSettleReuse::new(tx_server_side&&cfg!(target_os="linux")&&std::env::var("WBD_H3186_SETTLE_REUSE").as_deref()==Ok("1"));
            let mut native_clock_receipts=Vec::<NativeM4Clock>::with_capacity(if h319x_wide{64}else{32});
            let mut native_m4_counts=[0u64;3];
            // One reusable TUN read slot, not 128 enlarged M1 owner slabs.
            let mut jumbo_read=vec![0u8;M0_TUN_IPV4_MAX];
            let mut jumbo_queue=VecDeque::<Vec<u8>>::with_capacity(M0_MAX_PENDING_JUMBO);
            let mut direct_buffers:[Vec<u8>;4]=std::array::from_fn(|_|if direct_tun.is_some(){vec![0;M0_TUN_IPV4_MAX]}else{Vec::new()});
            let mut direct_loans=Vec::<crate::memory::UniqueBuffer>::with_capacity(if direct_tun.is_some(){4}else{0});
            let mut direct_raw_blocked=false;
            let h3305_sndbuf_adapt_mode=std::env::var_os("WBD_H3305_RAW_SNDBUF_ADAPT").and_then(|s|match s.to_str(){Some("0")=>Some(false),Some("1")=>Some(true),_=>None});
            let h3305_sndbuf_adapt_on=!virtual_mode&&h3305_sndbuf_adapt_selected(cfg!(target_os="android"),tx_server_side,h3305_sndbuf_adapt_mode,
                std::env::var_os("WBD_H3305_RAW_SNDBUF").as_deref()==Some(std::ffi::OsStr::new("1")));
            // Each L4 sender has one TX owner. Apply the existing opt-in
            // credit before M1/FEC admission on server downlink as on client uplink.
            let xsk_credit_enabled=!virtual_mode&&dual_tcp&&std::env::var_os("WBD_M0_ARCH_L7").as_deref()==Some(std::ffi::OsStr::new("1"));
            let mut qos_ready=false;
            let mut credit_limited=0u64;let mut credit_zero=0u64;let mut credit_ring_wait=0u64;let mut credit_cq_wait=0u64;let mut credit_source_limited=0u64;let mut credit_min=32usize;
            if xsk_credit_enabled{eprintln!("WBD_M0_ARCH_L7 active=1 real_xsk_credit=1");}
            let direct_ready_first=direct_tun.is_some()&&std::env::var_os("WBD_M0_ARCH_L6").as_deref()==Some(std::ffi::OsStr::new("1"));
            let mut direct_with_output=0u64;
            if direct_ready_first{eprintln!("WBD_M0_ARCH_L6 active=1 first_ready_source_quantum=4");}
            let mut direct_reads=0u64;let mut direct_turns=0u64;let mut direct_no_credit=0u64;
            if direct_tun.is_some(){eprintln!("WBD_M0_ARCH_L3 active=1 client_tx_owned_read=1 raw_sendmmsg=1");}
            let mut active_jumbo=None::<PendingOriginalJumbo>;
            let mut mtu_slow=NormalIpMtuSlow::new(&tun);
            let mut applied_flow_mtu=native_tcp_mtu;
            let mut deferred_shared=None::<SharedTunPacket>;
            let mut wakeup_shared=None::<OriginalTunIngress>;
            let mut tcp_out=VecDeque::<NativeTxFrame>::new();
            let mut source_turn=ServiceTurn::default();
            #[cfg(feature="fec2_product_record")]
            let mut reclaim_source_work=[0u64;3];
            let mut middle_ingress:Option<WorkRx<OriginalTunIngress>>=None;
            let mut prefer_middle=true;
            let mut prefer_generated=false;
            let (mut split_middle_dequeued,mut split_local_dequeued,mut split_generated_staged)=(0u64,0u64,0u64);
            let native_round_robin=dual_tcp&&std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()!=Some(std::ffi::OsStr::new("0"));
            let fair_native_turn=native_round_robin&&if tx_server_side{
                std::env::var_os("WBD_M0_NATIVE_INGRESS_FIRST").as_deref()!=Some(std::ffi::OsStr::new("0"))
            }else{
                std::env::var_os("WBD_M0_CLIENT_INGRESS_FIRST").as_deref()!=Some(std::ffi::OsStr::new("0"))
            };
            let native_m4_clock=native_round_robin&&std::env::var_os("WBD_M0_NATIVE_M4_CLOCK").as_deref()!=Some(std::ffi::OsStr::new("0"));
            let copy_scope=(cfg!(target_os="linux")||(cfg!(target_os="android")&&!tx_server_side))&&native_m4_clock&&!h3174_shards&&native_tcp_logical.as_ref().is_some_and(|l|!l.tokenized);
            let pair_mode=std::env::var_os("WBD_H3299_DELAYED_MIDDLE_RETRANS");
            // Native Linux/Android senders use delayed paired DATA recovery
            // by default. Supported scope remains the real M4 logical owner.
            let mut copies=H3299Copies::selected(copy_scope,true,pair_mode.as_deref());
            if copies.observing(){
                if let Some(logical)=&native_tcp_logical{logical.observe_pair_sender();}
                eprintln!("H3299_DELAYED_RETRANS_START carrier=normal role={} enabled={} generation={}",if tx_server_side{"server"}else{"client"},u8::from(copies.enabled()),generation);
            }
            // Same selected bounded ingress-first policy on both Linux endpoints.
            // Finish already-generated output, then give authenticated ingress
            // its existing bounded turn before servicing due TCP/origin work.
            let native_ingress_first=native_round_robin&&fair_native_turn;
            // Probe-build crossover only. Baseline keeps the existing policy.
            #[cfg(feature="m0_v4_probe")]
            let (trial_ready4,trial_cap_service)={
                let trial=std::env::var("WBD_M0_H2834_STAGING_TURN").unwrap_or_default();
                let ready=matches!(trial.as_str(),"ready4"|"both");
                let service=matches!(trial.as_str(),"service"|"both");
                eprintln!("WBD_M0_H2834_TURN ready4={} cap_exit_service={}",u8::from(ready),u8::from(service));
                (ready,service)
            };
            #[cfg(not(feature="m0_v4_probe"))]
            let (trial_ready4,trial_cap_service)=(false,false);
            let mut ingress_first_service_turns=0u64;
            let mut ingress_turn_peak=0usize;
            let mut ingress_with_pending=0u64;
            let mut middle_dequeued=0u64;
            let mut middle_dwell_samples=0u64;
            let mut middle_dwell_total_us=0u64;
            let mut middle_dwell_max_us=0u64;
            let mut middle_dwell_last=Instant::now();
            let mut publish_calls=0u64;
            let mut local_batch_max=0usize;
            let mut middle_batch_max=0usize;
            let mut pending_peak=0usize;
            let mut local_write_failed=0u64;
            let mut local_gso_groups=0u64;let mut local_gso_segments=0u64;
            let h3239_relay_ready=!tx_server_side&&std::env::var_os("WBD_H3239_LOCAL_RELAY_READY").as_deref()==Some(std::ffi::OsStr::new("1"))&&std::env::var_os("WBD_H3218_UPLINK_PRIORITY").as_deref()!=Some(std::ffi::OsStr::new("1"));
            let mut h3239_groups=0u64;let mut h3239_packets=0u64;let mut h3239_bytes=0u64;
            let mut h3239_drive_saved=0u64;let mut h3239_max=0u64;let mut h3239_no_plan=0u64;let mut h3239_fallback=0u64;
            let local_ready_group=native_round_robin&&!tx_server_side&&std::env::var_os("WBD_M0_LOCAL_READY_GROUP").as_deref()!=Some(std::ffi::OsStr::new("0"));
            // Only the current already-ready ingress turn, never across a
            // readiness wait, timer/service event, another flow or M4 send.
            let mut local_ready=if local_ready_group{Vec::with_capacity(32)}else{Vec::new()};
            let mut local_ready_joins=0u64;let mut local_ready_flushes=0u64;let mut local_ready_segments=0u64;
            // Actual local TCP replies use the existing generation TUN writer;
            // middle segments use the original M1 slab / M3 / RAW sender.
            let mut publish_tcp=|owner:&mut NativeTcpOwner,mut out:NativeTcpOutput,pending:&mut VecDeque<NativeTxFrame>,held:&mut Vec<Vec<u8>>,group:Option<[u8;12]>|{
                if out.local.is_empty()&&out.tunnel.is_empty()&&held.is_empty(){return}
                publish_calls+=1;
                local_batch_max=local_batch_max.max(out.local.len());
                middle_batch_max=middle_batch_max.max(out.tunnel.len());
                let mut write_local=|frames:&[Vec<u8>]|{
                for frames in frames.chunks(32){
                    if native_round_robin&&frames.len()>1{
                        if let Ok((attempts,failed,groups,segments))=tun.write_native_ipv4_ready(generation,frames){
                            local_gso_groups+=groups as u64;local_gso_segments+=segments as u64;
                            local_write_failed+=failed as u64;
                            if failed!=0{stats.tx_error.fetch_add(failed as u64,Ordering::Relaxed);}
                            for (frame,attempted) in frames.iter().zip(attempts){if let Some(attempted)=attempted{if owner.admit(true,frame,attempted).is_err(){stats.tx_error.fetch_add(1,Ordering::Relaxed);}}}
                            continue
                        }
                    }
                    for frame in frames{
                        let attempted=if native_round_robin&&frame.len()>40&&frame.len()>20+usize::from(frame[32]>>4)*4{Some(Instant::now())}else{None};
                        if tun.write_authenticated_ipv4(generation,frame).is_err(){local_write_failed+=1;stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                        if let Some(attempted)=attempted{if owner.admit(true,frame,attempted).is_err(){stats.tx_error.fetch_add(1,Ordering::Relaxed);}}
                    }
                }
                };
                let merge=group.is_some_and(|key|out.local.len()<=32&&out.local.iter().all(|frame|native_ready_data_key(frame)==Some(key)));
                if !held.is_empty()&&(!merge||held.len()+out.local.len()>32){
                    local_ready_flushes+=1;local_ready_segments+=held.len() as u64;
                    write_local(held);held.clear();
                }
                if merge{
                    if !held.is_empty()&&!out.local.is_empty(){local_ready_joins+=1;}
                    held.append(&mut out.local);
                    if held.len()==32{
                        local_ready_flushes+=1;local_ready_segments+=held.len() as u64;
                        write_local(held);held.clear();
                    }
                }else{write_local(&out.local);}
                let mut tokens=out.tokens.into_iter().peekable();
                let mut retrans=out.retrans.into_iter().peekable();
                for (index,bytes) in out.tunnel.into_iter().enumerate(){
                    let kind=if retrans.peek()==Some(&index){retrans.next();SourceKind::Retx}else{SourceKind::Original};
                    let token=if tokens.peek().is_some_and(|(i,_)|*i==index){Some(tokens.next().unwrap().1)}else{None};
                    pending.push_back(NativeTxFrame{bytes,token,raw_tun:false,kind});
                }
                assert!(tokens.next().is_none(),"native output token index");assert!(retrans.next().is_none(),"native retrans output index");
                pending_peak=pending_peak.max(pending.len());
            };
            let mut isolation_active=false;
            let mut isolation_sample_at:Option<Instant>=None;
            'native_tx: while !stop_tx.load(Ordering::Acquire){
                // H3160: prior exclusive helper job has settled at this
                // original boundary. A new primary has priority to its core.
                if split.is_some()&&split_role.as_ref().is_some_and(|role|!role.helper_permitted()){
                    drop(split.take());split_revoked=true;
                    eprintln!("H3154_HELPER_REVOKED role=primary_reclaimed");
                }
                if let Some(logical)=&native_tcp_logical{
                    if logical.failed(){stop_tx.store(true,Ordering::Release);break 'native_tx}
                    if logical.is_active(generation){
                        if native_tcp_owner.is_none(){
                            if let Some(mut run)=logical.take(generation,native_tcp_mtu){
                                applied_flow_mtu=native_tcp_mtu;
                                run.owner.configure_linux_relay_gate(relay_config.clone());
                                // Existing explicit0/1 and H3303 marks are independent.
                                if cfg!(any(target_os="linux",target_os="android"))&&pair_mode.is_none(){run.owner.h3307_set_pair_observe(copies.observing());}
                                if tx_sparse_isolation{
                                    isolation_active=run.ingress.bulk_isolation_set_active(true);
                                    if isolation_active{isolation_sample_at=Some(Instant::now());}
                                    eprintln!("H3288_SPARSE_ISOLATION_OWNER_START generation={} enabled={} carrier=normal role={}",generation,u8::from(isolation_active),if tx_server_side{"server"}else{"client"});
                                }
                                native_tcp_owner=Some(Box::new(run.owner));
                                ingress_recv=Some(run.ingress);
                                middle_ingress=run.middle_ingress;
                                tcp_out=run.output;
                                wakeup_shared=run.wakeup;
                                deferred_shared=run.deferred;
                                publish_tcp(native_tcp_owner.as_mut().unwrap(),run.ready,&mut tcp_out,&mut local_ready,None);
                            }
                        }
                    }else{
                        if let Some(owner)=native_tcp_owner.take(){
                        if isolation_active{if let Some(rx)=ingress_recv.as_ref(){rx.bulk_isolation_set_active(false);}
                            eprintln!("H3288_SPARSE_ISOLATION_OWNER_STOP generation={} carrier=normal role={} reason=handoff",generation,if tx_server_side{"server"}else{"client"});
                            isolation_sample_at=None;isolation_active=false;}
                        h3197_cache.clear();
                        // Only unsealed local M1 loans are carried over; frozen
                        // records/FEC/repair remain with the retiring carrier.
                        let mut output=VecDeque::new();
                        for (mut slab,n,token,raw_tun,kind) in tx_pending.drain(..){
                            if kind==SourceKind::Extra{copies.note_extra_copied(n,false,Instant::now());}else{output.push_back(NativeTxFrame{bytes:slab.writable()[14..14+n].to_vec(),token,raw_tun,kind});}
                        }
                        output.extend(jumbo_queue.drain(..).map(NativeTxFrame::plain));
                        for frame in tcp_out.drain(..){if frame.kind==SourceKind::Extra{copies.note_extra_copied(frame.len(),false,Instant::now());}else{output.push_back(frame);}}
                        copies.clear();tx_prefetched.clear();
                        logical.put(generation,NativeTcpRun{owner:*owner,ingress:ingress_recv.take().unwrap(),middle_ingress:middle_ingress.take(),
                            output,ready:NativeTcpOutput{local:std::mem::take(&mut local_ready),..Default::default()},
                            wakeup:wakeup_shared.take(),deferred:deferred_shared.take()});
                    }
                    }
                }
                #[cfg(feature="fec2_product_record")]
                if egress_diag && last_egress_diag.elapsed()>=Duration::from_millis(500){
                    last_egress_diag=Instant::now();
                    // Native M1/FEC and M4 counters already exist; take only
                    // one best-effort *slow* session snapshot, never sleep
                    // waiting for a diagnostic lock in the DATA sender.
                    let slow=tx_cell.try_lock().ok().and_then(|e|
                        e.fec2_live_tx.as_ref().map(|stream|{
                            let report=stream.report();
                            (e.server_side,e.flow.client_port,e.generation,
                                original_fec_tx_snapshot(report),
                                report.queued_jobs,report.open_bytes,
                                e.fec2_staged_pns.len(),e.fec2_fail_reasons,
                                stream.next_deadline().map(|d|d.0))
                        }));
                    if let Some((server_side,client_port,owner_generation,
                        fec,queued,open,staged,reasons,next_due))=slow {
                        // Logging only after the owner mutex has been dropped.
                        let chain:Vec<u64>=stats.tx_chain.iter().map(|x|
                            x.load(Ordering::Relaxed)).collect();
                        eprintln!("V4_PUBLIC_FEC2_EGRESS_DIAG role={} side=tx client_port={} generation={} ns={} tun_read={} source_queued={} m4_copied={} m4_errors={} m4_uncertain={} backpressure={} route_refresh={} fec_first={} fec_parity_planned={} fec_parity_sent={} queued={} open_bytes={} staged={} reasons={:?} next_due={:?} turn_err={:?} chain={:?}",
                            if server_side{"server"}else{"client"},
                            client_port,owner_generation,loop_now().0,
                            stats.fec_m1_ingress[0].load(Ordering::Relaxed),
                            stats.fec_m1_stage[1].load(Ordering::Relaxed),
                            stats.tx.load(Ordering::Relaxed),
                            stats.tx_error.load(Ordering::Relaxed),
                            stats.tx_uncertain.load(Ordering::Relaxed),
                            stats.tx_backpressure.load(Ordering::Relaxed),
                            stats.route_refresh.load(Ordering::Relaxed),
                            fec[0],fec[8],fec[9],queued,open,staged,
                            reasons,next_due,diag_turn_err,chain);
                    }
                }
                if let Some(owner)=native_tcp_owner.as_mut(){
                    if isolation_active{
                        let now=Instant::now();
                        if isolation_sample_at.is_some_and(|at|now>=at){
                            if ingress_recv.as_ref().and_then(|r|r.bulk_pressure_snapshot(loop_now().0)).is_some(){
                                isolation_sample_at=Some(now+Duration::from_millis(100));
                            }else{
                                // A real logical receiver is mandatory for
                                // the witness; disable instead of guessing.
                                if let Some(rx)=ingress_recv.as_ref(){rx.bulk_isolation_set_active(false);}
                                isolation_active=false;
                                isolation_sample_at=None;
                                eprintln!("H3288_SPARSE_ISOLATION_WITNESS_MISSING generation={}",generation);
                            }
                        }
                    }
                    owner.refresh_linux_relay_gate();
                    if tcp_out.is_empty()&&!native_ingress_first{
                        match {
                            let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                            let out=owner.service_sharded(split.as_ref(),Duration::ZERO,None);
                            stage.finish(out.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len()));out
                        }{
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);break}
                        }
                    }
                }
                // QoS preflights real ready sources against physical CQ/TX
                // seats before sealing. Shared producers can consume seats
                // between turns, so the driver still owns the actual prefix.
                let mixed=qos_l4_mixed.as_ref().is_some_and(|s|s.load(Ordering::Relaxed));
                let active_qos=mixed&&native_tcp_owner.is_some()&&
                    (!tcp_out.is_empty()||!tx_pending.is_empty()||!jumbo_queue.is_empty()||
                    active_jumbo.is_some()||deferred_shared.is_some()||
                    matches!(wakeup_shared.as_ref(),Some(OriginalTunIngress::Shared(_)))||
                    ingress_recv.as_ref().is_some_and(|r|r.elastic_ready()));
                if qos_ready&&!active_qos{
                    if let Some(raw)=tx_cell.lock().ok().and_then(|e|e.raw_tx.clone()){raw.xsk_qos_clear_ready();}
                }
                qos_ready=active_qos;
                let (wide_ready,fixed_wide_ready)=if h319x_wide&&split_ingress&&!mixed&&jumbo_queue.is_empty()&&active_jumbo.is_none()&&native_tcp_owner.is_some(){
                    tx_cell.lock().ok().map_or((false,false),|e|{let fixed=h3193_wide&&h3193_wide_fixed6(&e);(fixed||h3190_wide&&h3190_wide_off(&e),fixed)})
                }else{(false,false)};
                let (carrier_slots,credit_fd)=if (xsk_credit_enabled||active_qos||wide_ready)&&native_tcp_owner.is_some(){
                    let raw=tx_cell.lock().ok().and_then(|e|e.raw_tx.as_ref().cloned());
                    let Some(raw)=raw else{stats.tx_error.fetch_add(1,Ordering::Relaxed);break};
                    let credit=if active_qos{raw.xsk_qos_ready_credit()}else{raw.xsk_owner_credit()};
                    let (credit,fd)=match credit{
                        Ok(v)=>v,Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);break}
                    };
                    let seats=credit.min(if wide_ready&&credit>=64{64}else{32});
                    credit_min=credit_min.min(seats);
                    credit_limited+=u64::from(seats<32);
                    credit_zero+=u64::from(seats==0);
                    direct_raw_blocked=seats==0;
                    (seats,fd)
                }else{(32,None)};
                // Fixed6 needs at most 28 raw sources in a 63-slot ratio;
                // the other existing ready records are actual staged repair.
                let source_stage_slots=if fixed_wide_ready&&carrier_slots>32{28}else{carrier_slots};
                if copies.enabled()&&native_tcp_owner.is_some(){
                    let now=Instant::now();
                    while let Some(bytes)=copies.take_due(now){tcp_out.push_back(NativeTxFrame::with_kind(bytes,SourceKind::Extra));}
                }
                let mut tcp_input_exhausted=false;
                let mut child_m4_borrowed=false;
                let mut p1_deferred_service=false;
                let mut direct_empty=false;
                let mut direct_can_wait=true;
                // RAW has no exact descriptor credit. Only an actual
                // previous M4 EAGAIN invokes this real writable readback.
                let blocked_raw=if direct_tun.is_some()&&direct_raw_blocked&&!xsk_credit_enabled{
                    let raw=tx_cell.lock().ok().and_then(|e|e.raw_tx.as_ref().cloned());
                    match raw{
                        Some(raw) if raw.tx_is_writable().unwrap_or(false)=>{direct_raw_blocked=false;None},
                        other=>other,
                    }
                }else{None};
                let mut split_budget=0usize;
                // A4: actual existing work debt, only on the optional split path.
                // Reuse the original inline ordering before saturation and keep it
                // until one input turn or less remains. No new data queue or timer.
                if split.is_some()||h3171_ack||h3171_budget||h3174_shards{
                    let pending=ingress_recv.as_ref().map_or(0,|r|r.queued_work());
                    if split.is_some(){
                        split_pressure=if split_pressure{pending>32}else{pending>=4*32};
                        split_pressure_turns+=u64::from(split_pressure);
                    }
                    if h3171_ack||h3171_budget||h3174_shards{
                        h3171_debt=if h3171_debt{pending>32}else{pending>=4*32};
                        if let Some(owner)=native_tcp_owner.as_mut(){owner.set_ingress_debt(h3171_debt);}
                    }
                }
                if split_ingress&&(!dual_tcp||native_tcp_owner.is_some()) {
                    // The per-client TX remains the SOLE consumer of its
                    // source ingress; shared packets take original M1 loans.
                    // Ingress budget counts actual dequeues, not staging
                    // generated TCP output. M1 still has the same 32
                    // packet cap; drain only already-ready work.
                    let mut input_turns=0;
                    let mut input_empty=false;
                    let mut native_service_done=false;
                    let mut staged_tcp=0usize;
                    let mut elastic_turn=ingress_recv.as_ref().is_some_and(|r|r.elastic_ready());
                    loop {
                        if tx_pending.len()+jumbo_queue.len()>=source_stage_slots ||
                            jumbo_queue.len()>=M0_MAX_PENDING_JUMBO{break}
                        // Existing owner queue only. Give already-ready ingress a
                        // bounded chance before staging more generated output.
                        // Above the soft watermark, drain output first; one
                        // normal owner event may exceed it, never drop frames.
                        // A failed try_recv immediately falls through to output.
                        // A: keep the remaining ingress quantum for the helper once
                        // there is enough output for a useful overlap. Never wait to fill.
                        let parallel=split.is_some()&&native_m4_clock&&middle_ingress.is_none()
                            &&native_tcp_owner.as_ref().is_none_or(|o|!o.shards_active())
                            &&wakeup_shared.is_none()&&deferred_shared.is_none()
                            &&!split_pressure&&input_turns<32&&tx_pending.len()+tcp_out.len()>=8;
                        split_budget=if parallel{(32-input_turns).min(16)}else{0};
                        let output_first = parallel||if middle_ingress.is_some(){
                            // Alternate actual ready work, not a priority or a rate cap.
                            prefer_generated||input_empty||input_turns>=32||tcp_out.len()>=64
                        }else if native_round_robin&&!native_ingress_first {
                            // Explicit historical output-first comparison.
                            true
                        }else{
                            // Both endpoints: consume already-ready feedback before
                            // another send grant, bounded by the EXISTING input
                            // turn and generated-output watermark. No ACK
                            // filtering, queue enlargement or wait-to-fill.
                            !fair_native_turn||input_empty||input_turns>=32||tcp_out.len()>=64||
                                (elastic_turn&&!tcp_out.is_empty()&&source_turn.choose([true,false,true])==Some(WorkClass::Middle))||
                                (trial_ready4&&input_turns==0&&staged_tcp<4)
                        };
                        // L6: one existing ready TUN quantum at the start
                        // of the owner turn, even with generated TCP output.
                        // Do not create a queue or wait for a packet. An empty
                        // read falls straight through to the existing owner.
                        let direct_source_due=direct_ready_first&&input_turns==0&&!direct_empty&&!direct_raw_blocked;
                        if let Some(frame)=tcp_out.front().filter(|_|output_first&&!direct_source_due){
                            let _stage=stage_probe::Scope::new(stage_probe::Stage::StageOutput,1);
                            let loan=if let Some(slab)=tx_prefetched.pop(){Ok(slab)}else{let Ok(mut e)=tx_cell.lock()else{break};
                                if e.phase!=PH_ACTIVE{break}
                                #[cfg(feature="fec2_product_record")]
                                let floor=if e.rx_feedback.is_some() && e.fixed_pending.is_none()&&e.fixed_applied.is_none(){M0_NORMAL_FEEDBACK_SLAB_RESERVE}else{0};
                                #[cfg(not(feature="fec2_product_record"))]
                                let floor=0;
                                let first=e.arena.allocate_preserving(floor);
                                if native_m4_clock&&first.is_ok(){
                                    let extra=7.min(tcp_out.len().saturating_sub(1)).min(31usize.saturating_sub(tx_pending.len()+jumbo_queue.len()));
                                    for _ in 0..extra{match e.arena.allocate_preserving(floor){Ok(s)=>tx_prefetched.push(s),Err(_)=>break}}
                                }
                                first};
                            let Ok(mut slab)=loan else{break};
                            let n=frame.len();
                            source_turn.charge(WorkMeta::packet(WorkClass::Middle,n,None));
                            if n>M0_SMALL_ARENA_PAYLOAD{
                                if frame.token.is_some(){eprintln!("H3178_TOKEN_UNSUPPORTED_JUMBO");h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                                if native_round_robin&&frame.len()>40&&frame.len()>20+usize::from(frame[32]>>4)*4{if let Some(owner)=native_tcp_owner.as_mut(){if owner.admit(false,frame,Instant::now()).is_err(){stats.tx_error.fetch_add(1,Ordering::Relaxed);}}}
                                jumbo_queue.push_back(tcp_out.pop_front().unwrap().bytes);staged_tcp+=1;
                                if middle_ingress.is_some(){prefer_generated=false;split_generated_staged+=1;}
                                continue
                            }
                            slab.writable()[14..14+n].copy_from_slice(frame);
                            if native_round_robin&&!native_m4_clock&&frame.len()>40&&frame.len()>20+usize::from(frame[32]>>4)*4{if let Some(owner)=native_tcp_owner.as_mut(){if owner.admit(false,frame,Instant::now()).is_err(){stats.tx_error.fetch_add(1,Ordering::Relaxed);}}}
                            let frame=tcp_out.pop_front().unwrap();tx_pending.push((slab,n,frame.token,frame.raw_tun,frame.kind));staged_tcp+=1;
                            if middle_ingress.is_some(){prefer_generated=false;split_generated_staged+=1;}
                            continue
                        }
                        if parallel&&tx_pending.len()>=8{break}
                        split_budget=0;
                        if input_turns==32{
                            if !local_ready.is_empty(){
                                let owner=native_tcp_owner.as_mut().expect("native local ready owner");
                                publish_tcp(owner,NativeTcpOutput::default(),&mut tcp_out,&mut local_ready,None);
                            }
                            tcp_input_exhausted=native_tcp_owner.is_some();
                            // A continuously ready ACK stream cannot starve
                            // origin readiness or due TCP timers. Service at
                            // most once after this bounded ingress turn.
                            if native_ingress_first&&!native_service_done&&tcp_out.is_empty(){
                                native_service_done=true;
                                ingress_first_service_turns+=1;
                                let owner=native_tcp_owner.as_mut().expect("native ingress owner");
                                match {
                            let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                            let out=owner.service_sharded(split.as_ref(),Duration::ZERO,None);
                            stage.finish(out.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len()));out
                        }{
                                    Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                                    Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);break 'native_tx}
                                }
                                if !tcp_out.is_empty(){continue}
                            }
                            break
                        }
                        let stage=stage_probe::Scope::new(stage_probe::Stage::Queue,1);
                        let next=if let Some(middle)=middle_ingress.as_ref(){
                            // Preserve FIFO within each producer; when one is empty,
                            // spend its unused turn on the other immediately.
                            let local=||if let Some(buf)=deferred_shared.take(){
                                Ok(OriginalTunIngress::Shared(buf))
                            }else if let Some(packet)=wakeup_shared.take(){
                                Ok(packet)
                            }else{ingress_recv.as_ref().unwrap().try_recv()};
                            let mut local=local;
                            let ready=if prefer_middle{
                                middle.try_recv().or_else(|_|local())
                            }else{
                                local().or_else(|_|middle.try_recv())
                            };
                            match &ready{
                                Ok(OriginalTunIngress::MiddleTcp(..))=>{prefer_middle=false;split_middle_dequeued+=1;prefer_generated=true;},
                                Ok(_)=>{prefer_middle=true;split_local_dequeued+=1;prefer_generated=true;},
                                Err(_)=>{},
                            }
                            Some(ready)
                        }else if direct_source_due{None}else if let Some(buf)=deferred_shared.take(){
                            Some(Ok(OriginalTunIngress::Shared(buf)))
                        }else if let Some(packet)=wakeup_shared.take(){
                            Some(Ok(packet))
                        }else{Some(ingress_recv.as_ref().unwrap().try_recv())};
                        stage.finish(usize::from(matches!(&next,Some(Ok(_)))));
                        input_turns+=1;
                        if matches!(&next,Some(Ok(_))){
                            ingress_turn_peak=ingress_turn_peak.max(input_turns);
                            ingress_with_pending+=u64::from(!tcp_out.is_empty());
                        }
                        let group=if local_ready_group{
                            match &next{Some(Ok(OriginalTunIngress::MiddleTcp(frame,_)))=>native_ready_data_key(frame),_=>None}
                        }else{None};
                        if !local_ready.is_empty()&&group!=native_ready_data_key(&local_ready[0]){
                            let owner=native_tcp_owner.as_mut().expect("native local ready owner");
                            publish_tcp(owner,NativeTcpOutput::default(),&mut tcp_out,&mut local_ready,None);
                        }
                        match next{
                            Some(Ok(OriginalTunIngress::Small(buf,n)))=>tx_pending.push((buf,n,None,true,SourceKind::Other)),
                            Some(Ok(OriginalTunIngress::Jumbo(buf)))=>jumbo_queue.push_back(buf),
                            Some(Ok(OriginalTunIngress::MiddleTcp(frame,queued_at)))=>{
                                let Some(owner)=native_tcp_owner.as_mut()else{continue};
                                middle_dequeued+=1;
                                if let Some(at)=queued_at{
                                    let now=Instant::now();
                                    let us=now.saturating_duration_since(at).as_micros() as u64;
                                    middle_dwell_samples+=1;middle_dwell_total_us=middle_dwell_total_us.saturating_add(us);
                                    middle_dwell_max_us=middle_dwell_max_us.max(us);
                                    if now.duration_since(middle_dwell_last)>=Duration::from_secs(1){
                                        middle_dwell_last=now;
                                        eprintln!("WBD_M0_TCP_INGRESS_SERVICE generation={} at={:?} dequeued={} samples={} dwell_total_us={} dwell_max_us={} pending={}",
                                            generation,now,middle_dequeued,middle_dwell_samples,middle_dwell_total_us,middle_dwell_max_us,tcp_out.len());
                                    }
                                }
                                // Two stable flow partitions, one shared ingress budget.
                                // Pack existing consecutive established ACKs, preserving
                                // per-lane order even for repeated same-flow records.
                                if h3174_shards&&owner.shard_batch_ready()&&middle_ingress.is_none()
                                    &&wakeup_shared.is_none()&&deferred_shared.is_none()&&input_turns<32{
                                    let cap=(if tcp_out.len()<16{8}else if tcp_out.len()<48{4}else if tcp_out.len()<64{2}else{1})
                                        .min(33usize.saturating_sub(input_turns));
                                    if cap>1{
                                        if let (Some(helper),Some(lane),Some(rx))=(split.as_ref(),if h3179_all{Some(0)}else{owner.shard_lane(&frame)},ingress_recv.as_ref()){
                                            let mut inputs=Vec::with_capacity(cap);inputs.push((lane,frame));
                                            let prefix_stage=stage_probe::Scope::new(stage_probe::Stage::QueuePrefix,cap-1);
                                            if h3179_batch{
                                                rx.try_recv_mapped_prefix(cap-1,|item|{
                                                    if let OriginalTunIngress::MiddleTcp(f,_)=item{if h3179_all{Some(0)}else{owner.shard_lane(f)}}else{None}
                                                },&mut shard_prefix);
                                                for (picked,item) in shard_prefix.drain(..){
                                                    let OriginalTunIngress::MiddleTcp(f,at)=item else{unreachable!("mapped existing Middle prefix")};
                                                    inputs.push((picked,f));input_turns+=1;middle_dequeued+=1;
                                                    ingress_turn_peak=ingress_turn_peak.max(input_turns);
                                                    ingress_with_pending+=u64::from(!tcp_out.is_empty());
                                                    if let Some(at)=at{let us=Instant::now().saturating_duration_since(at).as_micros() as u64;middle_dwell_samples+=1;middle_dwell_total_us=middle_dwell_total_us.saturating_add(us);middle_dwell_max_us=middle_dwell_max_us.max(us);}
                                                }
                                            }else{while inputs.len()<cap{
                                                let mut picked=None;
                                                let next=rx.try_recv_if(|item|{
                                                    if let OriginalTunIngress::MiddleTcp(f,_)=item{
                                                        if let Some(l)=owner.shard_lane(f){picked=Some(l);return true}
                                                    }
                                                    false
                                                });
                                                let Some(OriginalTunIngress::MiddleTcp(f,at))=next else{break};
                                                inputs.push((picked.expect("conditional shard ACK head"),f));
                                                input_turns+=1;middle_dequeued+=1;
                                                ingress_turn_peak=ingress_turn_peak.max(input_turns);
                                                ingress_with_pending+=u64::from(!tcp_out.is_empty());
                                                if let Some(at)=at{
                                                    let us=Instant::now().saturating_duration_since(at).as_micros() as u64;
                                                    middle_dwell_samples+=1;middle_dwell_total_us=middle_dwell_total_us.saturating_add(us);middle_dwell_max_us=middle_dwell_max_us.max(us);
                                                }
                                            }}
                                            prefix_stage.finish(inputs.len()-1);
                                            let middle_stage=stage_probe::Scope::new(stage_probe::Stage::MiddleBatch,inputs.len());
                                            if h3179_all{owner.plan_shard_frames(&mut inputs);}
                                            let result=owner.shard_middle_batch(helper,inputs);
                                            middle_stage.finish(result.as_ref().map_or(0,|r|r.outputs.iter().map(|o|o.tunnel.len()+o.local.len()).sum()));
                                            match result{
                                                Ok(result)=>{
                                                    if result.errors!=0{stats.tx_error.fetch_add(result.errors,Ordering::Relaxed);}
                                                    for out in result.outputs{publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);}
                                                }
                                                Err(e)=>{
                                                    eprintln!("H3174_SHARD_BATCH_FAIL error={:?}",e);
                                                    stats.tx_error.fetch_add(1,Ordering::Relaxed);h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx
                                                }
                                            }
                                            continue
                                        }
                                    }
                                }
                                // Synchronous distinct-flow ACK batch: no wait-to-fill,
                                // no extra admission credit, no speculative carrier output.
                                // The head predicate does not remove any nonmatching packet.
                                // Restrict actual output headroom and original 32-input turn.
                                if h3171_ack&&owner.parallel_ready()&&middle_ingress.is_none()
                                    &&wakeup_shared.is_none()&&deferred_shared.is_none()&&input_turns<32{
                                    let cap=(if tcp_out.len()<16{4}else if tcp_out.len()<32{2}else{1})
                                        .min(33usize.saturating_sub(input_turns));
                                    if cap>1{
                                        if let (Some(helper),Some(id),Some(rx))=(split.as_ref(),owner.parallel_ack_id(&frame),ingress_recv.as_ref()){
                                            let mut seen=[0u64;4];seen[0]=id;
                                            let mut chosen=None;
                                            let second=rx.try_recv_if(|item|{
                                                if let OriginalTunIngress::MiddleTcp(f,_)=item{
                                                    if let Some(other)=owner.parallel_ack_id(f).filter(|&v|v!=id){chosen=Some(other);return true}
                                                }
                                                false
                                            });
                                            if let Some(OriginalTunIngress::MiddleTcp(f,at))=second{
                                                let mut inputs=Vec::with_capacity(cap);inputs.push((id,frame));
                                                let second_id=chosen.expect("conditional ACK head");
                                                seen[1]=second_id;inputs.push((second_id,f));
                                                input_turns+=1;middle_dequeued+=1;
                                                ingress_turn_peak=ingress_turn_peak.max(input_turns);
                                                ingress_with_pending+=u64::from(!tcp_out.is_empty());
                                                if let Some(at)=at{
                                                    let us=Instant::now().saturating_duration_since(at).as_micros() as u64;
                                                    middle_dwell_samples+=1;middle_dwell_total_us=middle_dwell_total_us.saturating_add(us);middle_dwell_max_us=middle_dwell_max_us.max(us);
                                                }
                                                while inputs.len()<cap{
                                                    let mut picked=None;
                                                    let n=inputs.len();
                                                    let next=rx.try_recv_if(|item|{
                                                        if let OriginalTunIngress::MiddleTcp(f,_)=item{
                                                            if let Some(other)=owner.parallel_ack_id(f).filter(|v|!seen[..n].contains(v)){picked=Some(other);return true}
                                                        }
                                                        false
                                                    });
                                                    let Some(OriginalTunIngress::MiddleTcp(f,at))=next else{break};
                                                    let other=picked.expect("conditional ACK head");
                                                    seen[n]=other;inputs.push((other,f));
                                                    input_turns+=1;middle_dequeued+=1;
                                                    ingress_turn_peak=ingress_turn_peak.max(input_turns);
                                                    ingress_with_pending+=u64::from(!tcp_out.is_empty());
                                                    if let Some(at)=at{
                                                        let us=Instant::now().saturating_duration_since(at).as_micros() as u64;
                                                        middle_dwell_samples+=1;middle_dwell_total_us=middle_dwell_total_us.saturating_add(us);middle_dwell_max_us=middle_dwell_max_us.max(us);
                                                    }
                                                }
                                                let middle_stage=stage_probe::Scope::new(stage_probe::Stage::MiddleBatch,inputs.len());
                                                let result=owner.parallel_middle_batch(helper,inputs);
                                                middle_stage.finish(result.as_ref().map_or(0,|r|r.outputs.iter().map(|o|o.tunnel.len()+o.local.len()).sum()));
                                                match result{
                                                    Ok(result)=>{
                                                        if result.errors!=0{stats.tx_error.fetch_add(result.errors,Ordering::Relaxed);}
                                                        for out in result.outputs{publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);}
                                                    }
                                                    Err(e)=>{
                                                        eprintln!("H3171_ACK_BATCH_FAIL error={:?}",e);
                                                        stats.tx_error.fetch_add(1,Ordering::Relaxed);h3171_failed=true;
                                                        stop_tx.store(true,Ordering::Release);break 'native_tx
                                                    }
                                                }
                                                continue
                                            }
                                        }
                                    }
                                }
                                let stage=stage_probe::Scope::new(stage_probe::Stage::Middle,1);
                                let middle=owner.middle(&frame);
                                stage.finish(middle.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len()));
                                match middle{Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,group),Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);}}
                            },
                            Some(Ok(OriginalTunIngress::Shared(buf)))=>{
                                if let Some(owner)=native_tcp_owner.as_mut(){
                                    // Only a selected contiguous Local DATA prefix. No wait,
                                    // no new queue, no additional native credit. Receive/ACK
                                    // and publish each input normally; defer only the relay drive.
                                    if h3239_relay_ready&&native_ingress_first&&fair_native_turn&&!elastic_turn&&!parallel
                                        &&split.is_none()&&middle_ingress.is_none()&&deferred_shared.is_none()&&wakeup_shared.is_none()
                                        &&input_turns<32&&tcp_out.len()<16{
                                        if let (Some(mut plan),Some(rx))=(owner.local_relay_plan(buf.as_slice()),ingress_recv.as_ref()){
                                            match owner.local_relay_step(buf.as_slice(),&mut plan){
                                                Ok(Some((out,mut more)))=>{
                                                    publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);
                                                    let mut count=1u64;
                                                    if !more{h3239_fallback+=1;}
                                                    while more&&count<4&&input_turns<32&&tcp_out.len()<16&&!rx.elastic_ready(){
                                                        let Some(OriginalTunIngress::Shared(next_buf))=rx.try_recv_if(|item|{
                                                            if let OriginalTunIngress::Shared(b)=item{plan.matches(b.as_slice())}else{false}
                                                        })else{break};
                                                        match owner.local_relay_step(next_buf.as_slice(),&mut plan){
                                                            Ok(Some((out,accepted)))=>{
                                                                count+=1;input_turns+=1;
                                                                ingress_turn_peak=ingress_turn_peak.max(input_turns);
                                                                ingress_with_pending+=u64::from(!tcp_out.is_empty());
                                                                publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);
                                                                more=accepted;
                                                                if !more{h3239_fallback+=1;}
                                                            },
                                                            Ok(None)=>{h3239_fallback+=1;deferred_shared=Some(next_buf);break},
                                                            Err(_)=>{h3239_fallback+=1;input_turns+=1;ingress_turn_peak=ingress_turn_peak.max(input_turns);stats.tx_error.fetch_add(1,Ordering::Relaxed);break}
                                                        }
                                                    }
                                                    let accepted=plan.received() as u64;
                                                    match owner.finish_local_relay(plan){
                                                        Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                                                        Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                                                    }
                                                    if count>1{h3239_groups+=1;h3239_packets+=count;h3239_bytes+=accepted;h3239_drive_saved+=count-1;h3239_max=h3239_max.max(count);}
                                                    continue
                                                },
                                                Err(_)=>{if let Ok(out)=owner.finish_local_relay(plan){publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);}h3239_fallback+=1;stats.tx_error.fetch_add(1,Ordering::Relaxed);continue},
                                                Ok(None)=>{h3239_fallback+=1;}
                                            }
                                        }else{h3239_no_plan+=1;}
                                    }
                                    match owner.local(buf.as_slice()){
                                        Ok(Some(out))=>{publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);continue},
                                        Ok(None)=>{},
                                        Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);continue}
                                    }
                                }
                                if buf.len()>M0_SMALL_ARENA_PAYLOAD{
                                    let meta=WorkMeta::source(buf.as_slice());
                                    elastic_turn|=meta.class==WorkClass::Elastic;
                                    source_turn.charge(meta);
                                    jumbo_queue.push_back(buf.into_vec());
                                }else{
                                    let loan={
                                        let Ok(mut owner)=tx_cell.lock()else{break};
                                        if owner.phase!=PH_ACTIVE{break}
                                        #[cfg(feature="fec2_product_record")]
                                        let floor=if owner.rx_feedback.is_some() &&
                                            owner.fixed_pending.is_none()&&
                                            owner.fixed_applied.is_none(){
                                            M0_NORMAL_FEEDBACK_SLAB_RESERVE
                                        }else{0};
                                        #[cfg(not(feature="fec2_product_record"))]
                                        let floor=0;
                                        owner.arena.allocate_preserving(floor)
                                    };
                                    match loan{
                                        Ok(mut slab)=>{
                                            let n=buf.len();
                                            let meta=WorkMeta::source(buf.as_slice());
                                    elastic_turn|=meta.class==WorkClass::Elastic;
                                    source_turn.charge(meta);
                                            slab.writable()[14..14+n].copy_from_slice(buf.as_slice());
                                            tx_pending.push((slab,n,None,true,SourceKind::Other));
                                        },
                                        Err(_)=>{deferred_shared=Some(buf);break}
                                    }
                                }
                            },
                            Some(Err(_))|None=>{
                                // No dispatch queue for local client packets.
                                // Preserve the existing middle-TCP inbox and
                                // generated output priority. Reserve real M1
                                // seats and the existing FEC source quota
                                // before consuming any kernel TUN packet.
                                if let Some(router)=direct_tun.as_ref().filter(|_|!direct_empty&&!direct_raw_blocked&&(tcp_out.is_empty()||direct_source_due)){
                                    let max=4usize.min(33usize.saturating_sub(input_turns))
                                        .min(32usize.saturating_sub(tx_pending.len()+jumbo_queue.len()))
                                        .min(M0_MAX_PENDING_JUMBO.saturating_sub(jumbo_queue.len()));
                                    {
                                        let Ok(mut e)=tx_cell.lock()else{break 'native_tx};
                                        if e.phase!=PH_ACTIVE{break 'native_tx}
                                        let event=e.flow.route_event(tx_events.as_ref().expect("physical direct TUN"));
                                        let defer=e.tx_route.as_ref().is_some_and(|cache|
                                            wbd_platform::linux_route_events::classify(cache.route_event_revision,event.revision,cache.observed_at.elapsed())==
                                            wbd_platform::linux_route_events::EventRefresh::Defer);
                                        #[cfg(feature="fec2_product_record")]
                                        let quota=if fec_ingress_on{
                                            let stream=e.fec2_live_tx.as_ref();
                                            if let Some(st)=stream.filter(|st|st.pipeline_has_work()){st.pipeline_source_cap()}
                                            else{original_fec_tx_data_cap(true,stream.is_some_and(|st|st.immediate_parity()),stream.and_then(|st|st.next_deadline()),loop_now())}
                                        }else{32};
                                        #[cfg(not(feature="fec2_product_record"))]
                                        let quota=32usize;
                                        #[cfg(feature="fec2_product_record")]
                                        let floor=if e.rx_feedback.is_some()&&e.fixed_pending.is_none()&&e.fixed_applied.is_none(){M0_NORMAL_FEEDBACK_SLAB_RESERVE}else{0};
                                        #[cfg(not(feature="fec2_product_record"))]
                                        let floor=0;
                                        #[cfg(feature="fec2_product_record")]
                                        let quota=if carrier_slots<32&&fec_ingress_on{
                                            let slots=carrier_slots.saturating_sub(1);
                                            if let Some(st)=e.fec2_live_tx.as_ref().filter(|st|st.pipeline_has_work()){
                                                quota.min(st.pipeline_source_cap_for_slots(slots).max(1)).min(carrier_slots)
                                            }else{quota.min(slots.max(1)).min(carrier_slots)}
                                        }else{quota.min(carrier_slots)};
                                        #[cfg(not(feature="fec2_product_record"))]
                                        let quota=quota.min(carrier_slots);
                                        if carrier_slots<32&&max.min(quota.saturating_sub(tx_pending.len()+jumbo_queue.len()))<max{credit_source_limited+=1;}
                                        if !defer{
                                            for _ in 0..max.min(quota.saturating_sub(tx_pending.len()+jumbo_queue.len())){
                                                match e.arena.allocate_preserving(floor){Ok(s)=>direct_loans.push(s),Err(_)=>break}
                                            }
                                        }
                                    }
                                    if direct_loans.is_empty(){
                                        direct_no_credit+=1;direct_empty=true;direct_can_wait=false;
                                    }else{
                                        // The route mutex is the existing
                                        // authenticated generation publication
                                        // fence, acquired once per ready batch.
                                        // Never hold it across TCP/crypto/M4.
                                        let batch={
                                            let routes=router.routes.lock().unwrap();
                                            if routes.get(&[0;4]).is_some_and(|r|r.generation==generation&&r.alive.load(Ordering::Acquire)){
                                                let [a,b,c,d]=&mut direct_buffers;
                                                let mut slots=[a.as_mut_slice(),b.as_mut_slice(),c.as_mut_slice(),d.as_mut_slice()];
                                                Some(router.tun.read_ready_batch(router.generation,&mut slots[..direct_loans.len()]))
                                            }else{None}
                                        };
                                        match batch{
                                            Some(Ok(batch))=>{
                                                direct_turns+=1;
                                                if direct_source_due&&!tcp_out.is_empty(){direct_with_output+=batch.observed as u64;}
                                                direct_empty=batch.observed<direct_loans.len();
                                                input_turns+=batch.observed.saturating_sub(1);
                                                for (i,mut slab) in direct_loans.drain(..).enumerate(){
                                                    let Some(TunReadyEntry::UntrustedIpv4{len})=batch.entry(i)else{continue};
                                                    let frame=&direct_buffers[i][..len];
                                                    direct_reads+=1;
                                                    let owner=native_tcp_owner.as_mut().expect("active client source owner");
                                                    match owner.local(frame){
                                                        Ok(Some(out))=>{publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);continue},
                                                        Ok(None)=>{},
                                                        Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);continue}
                                                    }
                                                    if len>M0_SMALL_ARENA_PAYLOAD{jumbo_queue.push_back(frame.to_vec());}
                                                    else{slab.writable()[14..14+len].copy_from_slice(frame);tx_pending.push((slab,len,None,true,SourceKind::Other));}
                                                }
                                                router.delivered.fetch_add(batch.observed as u64,Ordering::Relaxed);
                                                if batch.observed!=0{continue}
                                            },
                                            Some(Err(_))=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);direct_empty=true;direct_can_wait=false;},
                                            None=>{direct_empty=true;direct_can_wait=false;}
                                        }
                                        direct_loans.clear();
                                    }
                                }
                                if direct_source_due{continue}
                                if native_ingress_first&&!native_service_done&&tcp_out.is_empty(){
                                    native_service_done=true;
                                    ingress_first_service_turns+=1;
                                    let owner=native_tcp_owner.as_mut().expect("native ingress owner");
                                    match {
                            let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                            let out=owner.service_sharded(split.as_ref(),Duration::ZERO,None);
                            stage.finish(out.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len()));out
                        }{
                                        Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                                        Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);break 'native_tx}
                                    }
                                    // service may have cleared the coalesced
                                    // eventfd; recheck the queue before sleep.
                                    continue
                                }
                                if (fair_native_turn||native_round_robin)&&!tcp_out.is_empty()&&!input_empty{
                                    input_empty=true;continue
                                }
                                break
                            },
                        }
                    }
                    // Every actual turn exit publishes the ready output.
                    // No wait for a full GSO group and no cross-flow hold.
                    if !local_ready.is_empty(){
                        let owner=native_tcp_owner.as_mut().expect("native local ready owner");
                        publish_tcp(owner,NativeTcpOutput::default(),&mut tcp_out,&mut local_ready,None);
                    }
                    // A full ingress turn can hit the existing M1 staging cap
                    // before the in-loop service branch. Do not skip ready
                    // origin socket work just because ACK output is staged.
                    // Same single service grant and existing output watermark.
                    if input_turns==32 {
                        tcp_input_exhausted=native_tcp_owner.is_some();
                    }
                    // Diagnostic contrast: the existing packet staging cap
                    // may end this turn before the input quantum is reached.
                    // Service only real active TCP work, once in this actual
                    // turn; no new timer, wake, queue or sleep.
                    let cap_service=(elastic_turn||trial_cap_service)&&input_turns>0&&carrier_slots>0&&
                        (tx_pending.len()+jumbo_queue.len()>=source_stage_slots||jumbo_queue.len()>=M0_MAX_PENDING_JUMBO)&&
                        native_tcp_owner.as_ref().is_some_and(|o|o.has_service_work());
                    // Under split admission, actual input work at a staging exit
                    // also earns the original service opportunity. No new wake or timer.
                    let split_service=middle_ingress.is_some()&&input_turns>0&&carrier_slots>0;
                    if (input_turns==32||cap_service||split_service)&&native_ingress_first&&!native_service_done&&tcp_out.len()<64 {
                        ingress_first_service_turns+=1;
                        let owner=native_tcp_owner.as_mut().expect("native ingress owner");
                        // P1 defers only this existing tail service seat, and
                        // only when its old output tokens are exactly accounted.
                        if h3197_enabled{
                            h3197_stats.service_checks+=1;h3197_seen.clear();
                            let reason=if !native_m4_clock||!owner.attempt_tokens_enabled()||p1_cpu.is_none(){Some(0)}
                                else if tx_pending.is_empty()||carrier_slots==0||carrier_slots>32||!jumbo_queue.is_empty()||active_jumbo.is_some(){Some(1)}
                                else if split_budget!=0&&!owner.shards_active(){Some(2)}
                                else if !tx_cell.lock().ok().is_some_and(|e|h3190_wide_off(&e)||h3198_fixed&&h3198_fixed_scope(&e,true)){Some(3)}
                                else if let Some((blocked,unblocked,pending))=owner.m4_fence_snapshot(){
                                    h3197_stats.blocked+=blocked as u64;h3197_stats.unblocked+=unblocked as u64;h3197_stats.pending+=pending as u64;
                                    if unblocked==0{Some(4)}else{
                                        let mut known=|ip:&[u8],token:Option<AttemptToken>|{
                                            if let Some(t)=token{
                                                if !owner.m4_has_exact_pending(t)||h3197_seen.len()>=96||h3197_seen.contains(&t){return false}
                                                h3197_seen.push(t);true
                                            }else{ip.len()>=20&&ip[0]>>4==4&&ip[9]!=6}
                                        };
                                        if !tcp_out.iter().all(|f|known(&f.bytes,f.token))||!tx_pending.iter_mut().all(|(slab,n,t,_,_)|known(&slab.writable()[14..14+*n],*t)){Some(5)}
                                        else if h3197_seen.len()!=pending{Some(6)}else{None}
                                    }
                                }else{Some(4)};
                            h3197_seen.clear();
                            if let Some(i)=reason{h3197_stats.service_skip[i]+=1;}else{p1_deferred_service=true;h3197_stats.service_deferred+=1;}
                        }
                        if !p1_deferred_service{
                        // Only the original tail service opportunity, with
                        // an imminent actual carrier turn. The child job is
                        // never allowed to process ACKs or a second ready turn.
                        let mut h3192_gate_partial=false;
                        let gate=if h3192_fence{
                            h3192_gates[0]+=1;h3192_seen.clear();
                            let reason=if !native_m4_clock||split.is_none()||!owner.attempt_tokens_enabled(){1}
                                else if tx_pending.is_empty()||carrier_slots==0||!jumbo_queue.is_empty()||active_jumbo.is_some(){2}
                                else if let Some((blocked,unblocked,pending))=owner.child_fence_snapshot(){
                                    h3192_inventory[0]+=1;h3192_inventory[1]+=blocked as u64;h3192_inventory[2]+=unblocked as u64;h3192_inventory[3]+=pending as u64;
                                    h3192_gate_partial=blocked!=0&&unblocked!=0;
                                    h3192_front_classes[if blocked==0{0}else if unblocked==0{2}else{1}]+=1;
                                    h3192_blocked_hist[if blocked==0{0}else if blocked==1{1}else if blocked<=4{2}else if blocked<=8{3}else{4}]+=1;
                                    if unblocked==0{4}else{
                                        // Existing native output locations must account for every
                                        // outstanding live child token exactly once, not guess from
                                        // the current tuple or permit any tokenless TCP control.
                                        let mut known=|ip:&[u8],token:Option<AttemptToken>|{
                                            if h3187_root_or_nontcp(ip,token){return true}
                                            let Some(t)=token else{return false};
                                            if !owner.child_has_exact_pending(t)||h3192_seen.len()>=96||h3192_seen.contains(&t){return false}
                                            h3192_seen.push(t);true
                                        };
                                        if !tcp_out.iter().all(|f|known(&f.bytes,f.token)){5}
                                        else if !tx_pending.iter_mut().all(|(slab,n,token,_,_)|known(&slab.writable()[14..14+*n],*token)){6}
                                        else if h3192_seen.len()!=pending{7}else{h3192_inventory[4]+=pending as u64;8}
                                    }
                                }else{3};
                            h3192_seen.clear();h3192_gates[reason]+=1;if reason==8{h3192_front_classes[if h3192_gate_partial{4}else{3}]+=1;}reason==8
                        }else if h3187_child{
                            h3187_gates[0]+=1;
                            let reason=if !native_m4_clock||split.is_none()||!owner.attempt_tokens_enabled(){1}
                                else if tx_pending.is_empty()||carrier_slots==0||!jumbo_queue.is_empty()||active_jumbo.is_some(){2}
                                else if !owner.child_carrier_eligible(){3}
                                else if !tcp_out.iter().all(|f|h3187_root_or_nontcp(&f.bytes,f.token)){4}
                                else if !tx_pending.iter_mut().all(|(slab,n,token,_,_)|h3187_root_or_nontcp(&slab.writable()[14..14+*n],*token)){5}
                                else{6};
                            h3187_gates[reason]+=1;reason==6
                        }else{false};
                        match {
                            let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                            let out=if gate&&h3192_fence{owner.service_sharded_for_carrier_fenced(split.as_ref().unwrap())}
                                else if gate{owner.service_sharded_for_carrier(split.as_ref().unwrap())}
                                else{owner.service_sharded(split.as_ref(),Duration::ZERO,None).map(|o|(o,false))};
                            stage.finish(out.as_ref().map_or(0,|(o,_)|o.tunnel.len()+o.local.len()));out
                        }{
                            Ok((out,loaned))=>{
                                child_m4_borrowed=loaned;
                                if gate{if h3192_fence{h3192_gates[if loaned{9}else{10}]+=1;h3192_front_classes[match (loaned,h3192_gate_partial){(true,false)=>5,(true,true)=>6,(false,false)=>7,(false,true)=>8}]+=1;}else{h3187_gates[if loaned{7}else{8}]+=1;}}
                                publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None)
                            },
                            Err(_)=>{
                                stats.tx_error.fetch_add(1,Ordering::Relaxed);
                                if gate{h3171_failed=true;stop_tx.store(true,Ordering::Release);}
                                break 'native_tx
                            }
                        }
                        }
                    }
                }
                if let Some(owner)=native_tcp_owner.as_mut(){
                    let _stage=stage_probe::Scope::new(stage_probe::Stage::OwnerFlush,0);
                    if owner.finish_middle_turn().is_err(){
                        if p1_deferred_service{h3197_stats.service_cancel+=1;h3171_failed=true;stop_tx.store(true,Ordering::Release);}
                        if child_m4_borrowed{let _=owner.finish_carrier_child(split.as_ref().unwrap(),None);h3171_failed=true;stop_tx.store(true,Ordering::Release);}
                        stats.tx_error.fetch_add(1,Ordering::Relaxed);break 'native_tx
                    }
                }
                if last_cpu_sample.elapsed()>=Duration::from_millis(100){
                    let thread_cpu=owner_thread_cpu_ns().saturating_sub(cpu_origin);
                    stats.tx_thread_cpu_ns.store(thread_cpu,Ordering::Relaxed);
                    stage_probe::maybe_report(if tx_server_side{"server"}else{"client"},generation,"tx",thread_cpu);
                    if !virtual_mode{wbd_platform::linux_raw_carrier::report_driver_profile(if tx_server_side{"server"}else{"client"},generation,"live",thread_cpu);}
                    last_cpu_sample=Instant::now();
                }
                // Snapshot actual FEC close / pending parity and authentic
                // M2 deadlines BEFORE sleeping for TUN. Never hold Entry
                // or feedback locks during poll; recalculate due after poll,
                // including a deadline that became due during that wait.
                #[cfg(feature="fec2_product_record")]
                let (wait_ns,initial_due)={
                    let now=loop_now();
                    tx_cell.lock().ok().map_or((10_000_000,false),|mut guard|{
                        let e:&mut Entry=&mut guard;
                        if let (Some(clock),Some(evidence))=(
                            e.native_health.as_mut(),e.native_health_evidence.as_ref()
                        ){evidence.absorb(clock)}
                        let queued=e.fec2_live_tx.as_ref().is_some_and(|s|
                            s.immediate_parity());
                        let fec_deadline=e.fec2_live_tx.as_ref()
                            .and_then(|s|s.next_deadline());
                        // Same owner/timer, no extra Entry lock or per-packet atomic.
                        if reclaim_tx.due(now.0){
                            let work=source_turn.work();
                            let age=e.native_health.as_ref().map_or(0,|h|h.local_business_age_ns(now.0));
                            let hard_debt=(dual_tcp&&native_tcp_owner.is_none())||
                                e.native_health.as_ref().is_none_or(|h|h.cold_receipts_pending())||
                                queued||fec_deadline.is_some_and(|d|d<=now)||!tx_pending.is_empty()||!tcp_out.is_empty()||
                                !local_ready.is_empty()||!jumbo_queue.is_empty()||active_jumbo.is_some()||
                                deferred_shared.is_some()||wakeup_shared.is_some()||
                                ingress_recv.as_ref().is_some_and(|r|r.queued_work()!=0)||
                                middle_ingress.as_ref().is_some_and(|r|r.queued_work()!=0)||
                                child_m4_borrowed||p1_deferred_service;
                            let busy=work!=reclaim_source_work||age<1_500_000_000||hard_debt||fec_deadline.is_some();
                            let pending= !busy&&age>=20_000_000_000&&native_tcp_owner.as_ref().is_some_and(|o|o.reclaim_busy());
                            // The original strict idle scan protects existing TCP pending state.
                            // Low-work trim only returns allocator-free pages; an idle FIN/RTO
                            // alone is not immediate carrier backlog and must not block it.
                            reclaim_tx.observe(busy||pending,hard_debt,
                                work.into_iter().fold(0u64,u64::saturating_add),
                                stats.tx_thread_cpu_ns.load(Ordering::Relaxed));
                            reclaim_source_work=work;
                        }
                        let feedback_deadline=if e.feedback_queued.is_none(){
                            e.rx_feedback.as_ref().and_then(|f|
                                f.lock().ok().and_then(|rx|rx.next_deadline()))
                        }else{None};
                        let quality_deadline=if e.feedback_queued.is_none(){
                            e.quality_rx.as_ref().and_then(|q|
                                q.lock().ok().and_then(|rx|rx.next_deadline()))
                        }else{None};
                        let low_due=e.quality_tx.as_ref()
                            .filter(|tx|tx.due(now)).map(|_|now);
                        let low_next=e.quality_tx.as_ref()
                            .filter(|tx|tx.sender.is_none()&&tx.closing.is_none()&&
                                tx.last_settled.is_some_and(|p|
                                    tx.last_open_gate_pn.is_none_or(|last|p>last)))
                            .map(|tx|MonoNs(tx.next_open));
                        // Exactly the same executable predicate as
                        // LinuxQualityTx::due/next_signal; no overdue START
                        // deadline can busy-loop before the first DATA PN.
                        let low_close=e.quality_tx.as_ref()
                            .and_then(|tx|tx.next_close_deadline());
                        let earliest=fec_deadline.into_iter()
                            .chain(feedback_deadline).chain(low_due).chain(low_next)
                            .chain(low_close).chain(quality_deadline)
                            .chain(e.native_health.as_ref()
                                .and_then(|h|h.next_tx_deadline()).map(|d|MonoNs(d.max(e.native_retire_retry_not_before_ns))))
                            .min_by_key(|x|x.0);
                        let wait=original_fec_tun_wait_ns(queued,earliest,now);
                        (wait,queued||earliest.is_some_and(|d|d<=now))
                    })
                };
                #[cfg(not(feature="fec2_product_record"))]
                let (wait_ns,initial_due)=(10_000_000,false);
                let wait_ns=if copies.enabled(){let now=Instant::now();copies.next_wake(now).map_or(wait_ns,|d|wait_ns.min(d.saturating_duration_since(now).as_nanos().min(u128::from(u64::MAX)) as u64))}else{wait_ns};
                let tun_ready=if split_ingress {
                    !tx_pending.is_empty()||!jumbo_queue.is_empty()
                }else{
                    #[cfg(feature="fec2_product_record")]
                    {loop_readiness_ns(tun_fd,&stop_tx,wait_ns)}
                    #[cfg(not(feature="fec2_product_record"))]
                    {loop_readiness(tun_fd,&stop_tx,(wait_ns/1_000_000) as c_int)}
                };
                #[cfg(feature="fec2_product_record")]
                let (fec_due,mut feedback_due)=tx_cell.lock().ok().map_or(
                    (initial_due,false),|mut guard|{
                        let e:&mut Entry=&mut guard;
                        if let (Some(clock),Some(evidence))=(
                            e.native_health.as_mut(),e.native_health_evidence.as_ref()
                        ){evidence.absorb(clock)}
                        let now=loop_now();
                        let fec=e.fec2_live_tx.as_ref().is_some_and(|s|
                            s.immediate_parity() ||
                            s.next_deadline().is_some_and(|d|d<=now));
                        // Authenticated feedback is independently due, even
                        // for strictly one-way data with an idle local TUN.
                        let fb=e.feedback_queued.is_none() && (
                            e.native_retire_notice_due||
                            e.quality_tx.as_ref().is_some_and(|tx|tx.due(now))||
                            e.quality_rx.as_ref().is_some_and(|q|
                                q.lock().ok().is_some_and(|rx|rx.has_report()))||
                            e.rx_feedback.as_ref().is_some_and(|f|
                                f.lock().ok().and_then(|rx|rx.next_deadline())
                                .is_some_and(|d|d<=now)) ||
                            h3285_control_urgent(e,now)||
                            e.quality_rx.as_ref().is_some_and(|q|
                                q.lock().ok().and_then(|rx|rx.next_deadline())
                                .is_some_and(|d|d<=now)));
                        (fec,fb)
                    });
                #[cfg(not(feature="fec2_product_record"))]
                let (fec_due,feedback_due)=(false,false);
                // A server must distinguish dead authenticated peer from
                // ordinary zero-business idle. Expired health never implies
                // DORMANT; Stop is owned by the existing joined workers.
                #[cfg(feature="fec2_product_record")]
                let (dead_decision,health_due)=tx_cell.lock().ok().map(|mut e|{
                    let action=h3285_refresh_retire(&mut e);
                    let now=loop_now();
                    let terminal=matches!(action,H3285Retire::StopCopied|H3285Retire::StopPeer|H3285Retire::StopExhausted);
                    if terminal{
                        if let Some(h)=e.native_health.as_ref(){
                            eprintln!("H3285_HEALTH_TERMINAL carrier=normal generation={} role={} cause={:?} last_authenticated_age_ns={:?} local_business_age_ns={} retire_notice_sent={} retire_notice_attempts={}",
                                e.generation,if e.server_side{"server"}else{"client"},action,h.last_authenticated_age_ns(now.0),
                                h.local_business_age_ns(now.0),e.native_retire_notice_sent,e.native_retire_notice_attempts);
                        }
                    }
                    (terminal,h3285_control_urgent(&e,now))
                }).unwrap_or((false,false));
                #[cfg(feature="fec2_product_record")]
                {feedback_due|=health_due;}
                // Without the optional FEC2 product feature, no native
                // retirement notice exists; preserve the old non-FEC clock.
                #[cfg(not(feature="fec2_product_record"))]
                let dead_decision=false;
                if dead_decision{
                    if p1_deferred_service{h3197_stats.service_cancel+=1;}
                    if child_m4_borrowed{
                        let owner=native_tcp_owner.as_mut().expect("borrowed child root");
                        match owner.finish_carrier_child(split.as_ref().unwrap(),None){
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{h3171_failed=true;stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                        }
                    }
                    eprintln!("WBD_M0_NATIVE_HEALTH_TIMEOUT side=tx reason=authenticated_dead_or_peer_retired");
                    stats.tx_error.fetch_add(1,Ordering::Relaxed);
                    stats.authenticated_peer_dead.store(true,Ordering::Release);
                    stop_tx.store(true,Ordering::Release);
                    break
                }
                if carrier_slots==0{
                    #[cfg(feature="fec2_product_record")]
                    if health_due{
                        if let Ok(mut e)=tx_cell.lock(){
                            // Another authenticated activity may have
                            // recovered while the original credit turn ran.
                            let _=h3285_refresh_retire(&mut e);
                            h3285_control_not_submitted(&mut e,loop_now(),true);
                        }
                    }
                    if p1_deferred_service{
                        p1_deferred_service=false;h3197_stats.service_fallback+=1;
                        let owner=native_tcp_owner.as_mut().expect("deferred native service");
                        match owner.service_sharded(split.as_ref(),Duration::ZERO,None){
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{h3197_stats.service_error+=1;h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                        }
                    }
                    if child_m4_borrowed{
                        let owner=native_tcp_owner.as_mut().expect("borrowed child root");
                        match owner.finish_carrier_child(split.as_ref().unwrap(),None){
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                        }
                    }
                    // Actual zero credit only. A full TX ring can use the
                    // real XSK fd; if only CQ is outstanding, POLLOUT is
                    // not a completion event. Reuse the existing bounded
                    // owner service wait (no new idle periodic wake).
                    if credit_fd.is_some(){credit_ring_wait+=1}else{credit_cq_wait+=1}
                    let wait=Duration::from_millis(1);
                    if let Some(owner)=native_tcp_owner.as_mut().filter(|_|tcp_out.len()<64){
                        match {
                            let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                            let out=owner.service_sharded(split.as_ref(),wait,credit_fd.map(|fd|(fd,4)));
                            stage.finish(out.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len()));out
                        }{
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);break}
                        }
                    }else{thread::sleep(wait);}
                    continue
                }
                if !tun_ready && active_jumbo.is_none() &&
                    jumbo_queue.is_empty()&&!fec_due&&!feedback_due{
                    if p1_deferred_service{
                        p1_deferred_service=false;h3197_stats.service_fallback+=1;
                        let owner=native_tcp_owner.as_mut().expect("deferred native service");
                        match owner.service_sharded(split.as_ref(),Duration::ZERO,None){
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{h3197_stats.service_error+=1;h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                        }
                    }
                    if child_m4_borrowed{
                        let owner=native_tcp_owner.as_mut().expect("borrowed child root");
                        match owner.finish_carrier_child(split.as_ref().unwrap(),None){
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                        }
                    }
                    #[cfg(feature="fec2_product_record")]
                    if {
                        let stage=stage_probe::Scope::new(stage_probe::Stage::Repair,0);
                        let out=background_original_repair_once(&tx_cell,&stop_tx,
                            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                            virtual_tx.as_mut(),
                        );
                        stage.finish(0);out
                    }.is_err(){
                        stats.tx_error.fetch_add(1,Ordering::Relaxed);
                    }
                    // The older worker blocks for 10ms inside tun poll.
                    // Split-ingress mode must NOT poll the same owned fd:
                    // allow the separate reader to make progress without
                    // spinning on an empty bounded queue and starving CPU.
                    if let Some(owner)=native_tcp_owner.as_mut(){
                        // A full actual input turn may leave queued items after
                        // the coalesced eventfd was consumed. Drain them before sleep.
                        if tcp_input_exhausted{continue}
                        if !tcp_out.is_empty()||deferred_shared.is_some(){
                            // No native send seat in this turn; retain the existing
                            // route/backpressure wait, never spin on a full arena.
                            thread::sleep(Duration::from_millis(1));continue
                        }
                        let wait=wait_ns.clamp(1,10_000_000);
                        let wait=isolation_sample_at.map_or(wait,|d|wait.min(d.saturating_duration_since(Instant::now()).as_nanos().min(u128::from(u64::MAX)) as u64));
                        let input=if let Some(raw)=blocked_raw.as_ref(){Some((raw.tx_readiness_fd(),4))}
                            else if !direct_raw_blocked&&direct_can_wait{direct_tun.as_ref().map(|r|(r.tun.readiness_fd(),1))}
                            else{None};
                        match {
                            let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                            let out=owner.service_sharded(split.as_ref(),Duration::from_nanos(wait),input);
                            stage.finish(out.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len()));out
                        }{
                            Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                            Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);break}
                        }
                    }else if split_ingress{
                        if dual_tcp{
                            // Candidate/retiring carrier still services its
                            // existing FEC/Health deadlines, never takes ingress.
                            thread::sleep(Duration::from_nanos(wait_ns.clamp(1,10_000_000)));
                        }else if deferred_shared.is_some(){
                            thread::sleep(Duration::from_millis(1));
                        }else{
                            // Queue arrival OR nearest existing FEC/health
                            // deadline, with no 250us periodic empty wake.
                            let delay=Duration::from_nanos(wait_ns.clamp(1,10_000_000));
                            match ingress_recv.as_ref().unwrap().recv_timeout(delay){
                                Ok(packet)=>wakeup_shared=Some(packet),
                                Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>{},
                                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)=>{
                                    if stop_tx.load(Ordering::Acquire){break}
                                    thread::sleep(Duration::from_millis(1));
                                },
                            }
                        }
                    }
                    continue
                }
                let slice_start=Instant::now();
                // Unused ready loans return before sealing, same original owner rule.
                tx_prefetched.clear();native_clock_receipts.clear();
                // Only consume an already queued prefix, before sealing. Do
                // not let a new ACK race the corresponding carrier receipts.
                // Keep any first non-TCP item at the existing FIFO head.
                let overlap=split.as_ref().filter(|_|!p1_deferred_service&&!child_m4_borrowed&&split_budget>0&&tx_pending.len()>=8
                    &&(tx_server_side||local_ready.is_empty())
                    &&tcp_out.len()<32&&native_tcp_owner.as_ref().is_some_and(|o|!o.shards_active()));
                if let Some(helper)=overlap{
                    for _ in 0..split_budget{
                        match ingress_recv.as_ref().unwrap().try_recv(){
                            Ok(OriginalTunIngress::MiddleTcp(frame,_))=>split_frames.push(frame),
                            Ok(next)=>{wakeup_shared=Some(next);break}
                            Err(_)=>break,
                        }
                    }
                    if !split_frames.is_empty(){
                        middle_dequeued+=split_frames.len() as u64;
                        split_inputs+=split_frames.len();
                        let o=native_tcp_owner.take().unwrap();
                        match helper.offer(OwnerHelperJob::Whole(o,std::mem::take(&mut split_frames))){
                            Ok(())=>{},
                            Err(OwnerHelperJob::Whole(mut o,frames))=>{
                                split_frames=frames;
                                for frame in split_frames.drain(..){
                                    match o.middle(&frame){
                                        Ok(out)=>publish_tcp(&mut o,out,&mut tcp_out,&mut local_ready,None),
                                        Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                                    }
                                }
                                if o.finish_middle_turn().is_err(){stats.tx_error.fetch_add(1,Ordering::Relaxed);break 'native_tx}
                                native_tcp_owner=Some(o);
                            }
                            Err(_)=>unreachable!("whole owner offer returned a different variant"),
                        }
                    }
                }
                let borrowed=overlap.is_some()&&native_tcp_owner.is_none();
                let mut token_fault=false;
                let child_m4_begin=child_m4_borrowed.then(||(Instant::now(),owner_thread_cpu_ns()));
                let mut child_driver_window=None;
                if h319x_wide{h3190_pending_peak=h3190_pending_peak.max(tx_pending.len());h3190_ready_wide+=u64::from(carrier_slots>32&&tx_pending.len()>32);}
                let mut wide_fec_counts=[0usize;5];
                let p1_driver_possible=h3197_enabled&&native_m4_clock&&native_tcp_owner.is_some()&&native_tcp_logical.as_ref().is_some_and(|l|l.tokenized)&&!borrowed&&!child_m4_borrowed&&jumbo_queue.is_empty()&&active_jumbo.is_none()&&carrier_slots<=32;
                let p1_driver_allowed=p1_driver_possible&&(!h3200_seat_only||p1_deferred_service);
                if p1_driver_possible&&!p1_driver_allowed{h3197_stats.actor_seat_skips+=1;}
                if h3197_requested&&!p1_driver_allowed{h3197_stats.outer_skip+=1;}
                let p1_active=p1_driver_allowed||p1_deferred_service;
                let mut h3202_turn=H3202TurnObs::default();
                let h3202_stable=h3202_obs&&!p1_active&&!borrowed&&!child_m4_borrowed&&native_tcp_owner.is_some()&&native_m4_clock&&native_tcp_logical.as_ref().is_some_and(|l|l.tokenized)&&split_ingress&&jumbo_queue.is_empty()&&active_jumbo.is_none()&&carrier_slots<=32;
                let mut p1_fatal=false;
                let result={
                    let mut p1_service=|fenced:bool|->Result<H3197Service,i32>{
                        let begin=Instant::now();let cpu=owner_thread_cpu_ns();
                        let owner=native_tcp_owner.as_mut().ok_or(BAD_STAGE)?;
                        let stage=stage_probe::Scope::new(stage_probe::Stage::Service,0);
                        let out=if fenced{owner.service_m4_fenced(if h3200_local_service{None}else{split.as_ref()})}else{owner.service_sharded(split.as_ref(),Duration::ZERO,None)};
                        let outputs=out.as_ref().map_or(0,|o|o.tunnel.len()+o.local.len());stage.finish(outputs);
                        let out=out.map_err(|_|BAD_STAGE)?;
                        publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None);
                        Ok(H3197Service{begin,end:Instant::now(),cpu:owner_thread_cpu_ns().saturating_sub(cpu),outputs})
                    };
                    let mut p1=H3197Turn{cpu:p1_cpu.as_ref(),cache:&mut h3197_cache,stats:&mut h3197_stats,service:&mut p1_service,deferred:p1_deferred_service,fatal:false,allow_driver:p1_driver_allowed,allow_fixed:h3198_fixed};
                    let result=background_tun_once(
                    &tx_cell,&tun,&stop_tx,
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    physical_ifindex.unwrap(),
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    tx_ifname.as_deref().unwrap(),
                    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                    physical_ifindex.zip(tx_ifname.as_deref()).zip(tx_events.as_deref()).map(|((ifindex,ifname),events)|PhysicalTurnRoute{ifindex,ifname,events}),
                    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                    virtual_tx.as_mut(),
                    &mut tx_storage,&mut tx_storage_extra,
                    split_ingress,h3305_sndbuf_adapt_on,&mut tx_pending,&mut tx_prefetched,
                    &mut tx_records,&mut tx_presentations,
                    &mut tx_actual_firstsend,&mut settle_reuse,
                    #[cfg(not(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android"))))]
                    tx_events.as_deref().unwrap(),
                    &mut jumbo_read,&mut jumbo_queue,&mut active_jumbo,&mut mtu_slow,
                    native_m4_clock,native_tcp_logical.as_ref().is_some_and(|l|l.tokenized),&mut token_fault,&mut native_clock_receipts,copies.enabled(),native_tcp_logical.as_deref(),
                    if child_m4_borrowed{Some(&mut child_driver_window)}else{None},if p1_active{Some(&mut p1)}else{None},carrier_slots,h3190_wide,h3193_wide,&mut wide_fec_counts,if h3202_stable{Some(&mut h3202_turn)}else{None},
                    #[cfg(feature="fec2_product_record")]
                    &stats,
                    #[cfg(feature="fec2_product_record")]
                    fec_ingress_on
                    );
                    // Early route/credit/Stop exit before the driver must not
                    // silently lose the original tail service opportunity.
                    if p1.deferred{if stop_tx.load(Ordering::Acquire){p1.cancel_service()}else{p1.service(false);}}
                    p1_fatal=p1.fatal;result
                };
                let mut child_m4_failed=false;
                if let Some((begin,cpu))=child_m4_begin{
                    let end=Instant::now();let cpu=owner_thread_cpu_ns().saturating_sub(cpu);
                    let owner=native_tcp_owner.as_mut().expect("borrowed child root");
                    match owner.finish_carrier_child(split.as_ref().unwrap(),Some((begin,end,cpu,child_driver_window))){
                        Ok(out)=>publish_tcp(owner,out,&mut tcp_out,&mut local_ready,None),
                        Err(_)=>{child_m4_failed=true;stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                    }
                }
                if borrowed{
                    let Ok(OwnerHelperReply::Whole(owner,frames,out,output,errors,skip_ready))=overlap.unwrap().take() else{
                        if let Some(logical)=native_tcp_logical.as_ref().filter(|l|l.tokenized){logical.abort();stop_tx.store(true,Ordering::Release);}
                        stats.tx_error.fetch_add(1,Ordering::Relaxed);break 'native_tx
                    };
                    native_tcp_owner=Some(owner);
                    split_frames=frames;
                    split_skipped_ready+=u64::from(skip_ready);
                    if errors!=0{stats.tx_error.fetch_add(errors,Ordering::Relaxed);}
                    split_work+=out.tunnel.len();
                    publish_tcp(native_tcp_owner.as_mut().unwrap(),out,&mut tcp_out,&mut local_ready,None);
                    match output{
                        Ok(out)=>{
                            split_work+=out.tunnel.len();
                            publish_tcp(native_tcp_owner.as_mut().unwrap(),out,&mut tcp_out,&mut local_ready,None);
                        }
                        Err(_)=>{stats.tx_error.fetch_add(1,Ordering::Relaxed);stop_tx.store(true,Ordering::Release);}
                    }
                }
                if h3202_obs{
                    h3202_stats.calls+=1;
                    if let Ok(done)=result.as_ref(){let old=done.copied+done.definitely_unsent+done.uncertain;if old!=0{h3202_stats.actual_batches+=1;h3202_stats.actual_records+=u64::from(old);}}
                    if h3202_stable&&h3202_turn.seen{
                        if let Some(owner)=native_tcp_owner.as_ref(){
                            let (route_post,control_post,pad_post)=tx_cell.lock().ok().map_or((false,false,false),|e|{
                                (e.phase==PH_ACTIVE&&h3202_turn.route.is_some()&&h3202_route_stamp(&e,tx_events.as_ref().expect("physical diagnostic"))==h3202_turn.route&&h3202_scope(&e),h3202_control_clear(&e,loop_now()),e.normal_startup_padding.is_none()&&e.normal_pad_staged.is_empty())});
                            h3202_stats.observe(&h3202_turn,&result,owner,&mut tx_pending,&tcp_out,&native_clock_receipts,route_post,control_post,pad_post,!stop_tx.load(Ordering::Acquire),mixed||qos_l4_mixed.as_ref().is_some_and(|q|q.load(Ordering::Relaxed)));
                        }else{h3202_stats.excluded+=1;}
                    }else{h3202_stats.excluded+=1;}
                }
                // Apply only to NEW flows, at the exclusive native TCP
                // owner boundary after A4 helper return. Existing negotiated
                // flows and outstanding attempt tokens are unchanged.
                if let (Some(owner),Some(mtu))=(native_tcp_owner.as_mut(),mtu_slow.new_flow_mtu){
                    let mtu=mtu.min(native_tcp_mtu);
                    if mtu!=applied_flow_mtu{
                        if let Some(previous)=owner.set_new_flow_mtu(mtu){
                            eprintln!("WBD_NORMAL_NEW_FLOW_ROUTE_MTU generation={} from={} to={}",generation,previous,mtu);
                        }
                        applied_flow_mtu=mtu;
                    }
                }
                // No Entry lock is held. Even a failed seal or definite
                // unsent suffix settles the inner TCP attempt, never an
                // outer re-seal/retry. A copied PN alone is a positive M4 receipt.
                if let Some(owner)=native_tcp_owner.as_mut(){
                    let stage=stage_probe::Scope::new(stage_probe::Stage::Receipt,native_clock_receipts.len());
                    let copy_receipt_now=copies.observing().then(Instant::now);
                    for mut receipt in native_clock_receipts.drain(..){
                        if receipt.kind==SourceKind::Extra{
                            if let Some(now)=copy_receipt_now{copies.note_extra_copied(receipt.len,receipt.copied,now);}
                            continue;
                        }
                        if receipt.copied{if let Some(now)=copy_receipt_now{
                            copies.record_original_copied(receipt.kind,receipt.len,now);
                            if let Some(bytes)=receipt.retained_plain.take(){copies.enqueue_retrans(bytes,now);}
                        }}
                        #[cfg(all(target_os="linux",feature="m0_v4_probe"))]
                        if let Some(head)=receipt.ack_witness{
                            let ack=u32::from_be_bytes(receipt.header[28..32].try_into().unwrap());
                            eprintln!("WBD_H2872_HEAD stage=m4_ack head={} ack={} pn={:?} copied={} at={:?} wall_ns={}",head,ack,receipt.pn,receipt.copied,receipt.at,crate::v4_rust_tcp::head_trace::wall());
                            continue // trace-only receipt, not inner DATA admission
                        }
                        native_m4_counts[if receipt.copied{0}else if receipt.pn.is_some(){1}else{2}]+=1;
                        #[cfg(feature="m0_v4_probe")]
                        {
                            let seq=u32::from_be_bytes(receipt.header[24..28].try_into().unwrap());
                            if crate::v4_rust_tcp::m0_sack_sample_enabled()&&crate::v4_rust_tcp::m0_sack_sample_seq(seq){
                                let src=u16::from_be_bytes(receipt.header[20..22].try_into().unwrap());
                                let dst=u16::from_be_bytes(receipt.header[22..24].try_into().unwrap());
                                let len=receipt.len-20-usize::from(receipt.header[32]>>4)*4;
                                eprintln!("WBD_M0_SACK_SAMPLE event=m4 seq={} len={} src={} dst={} at={:?} copied={} edt={:?} pn={:?}",seq,len,src,dst,receipt.at,receipt.copied,None::<Instant>,receipt.pn);
                            }
                            #[cfg(any(target_os="linux",target_os="android"))]
                            if crate::v4_rust_tcp::head_trace::tx_data(u16::from_be_bytes(receipt.header[20..22].try_into().unwrap()),u16::from_be_bytes(receipt.header[22..24].try_into().unwrap()),seq){
                                eprintln!("WBD_H2872_HEAD stage=m4 head={} seq={} len={} pn={:?} copied={} at={:?} wall_ns={}",seq,seq,receipt.len-20-usize::from(receipt.header[32]>>4)*4,receipt.pn,receipt.copied,receipt.at,crate::v4_rust_tcp::head_trace::wall());
                            }
                            if crate::v4_rust_tcp::m0_trace_seq(seq){
                                let src=u16::from_be_bytes(receipt.header[20..22].try_into().unwrap());
                                let dst=u16::from_be_bytes(receipt.header[22..24].try_into().unwrap());
                                let len=receipt.len-20-usize::from(receipt.header[32]>>4)*4;
                                eprintln!("WBD_M0_RETRANS_TRACE event=m4 seq={} len={} src={} dst={} at={:?} copied={} edt={:?} pn={:?}",seq,len,src,dst,receipt.at,receipt.copied,None::<Instant>,receipt.pn);
                            }
                        }
                        if let Some(token)=receipt.token{
                            if owner.admit_attempt_token(token,receipt.at).is_err(){
                                eprintln!("H3178_ATTEMPT_ORDER_FAIL token={:?}",token);stats.tx_error.fetch_add(1,Ordering::Relaxed);h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx
                            }
                        }else if !owner.attempt_tokens_enabled()&&owner.admit_header_at(false,&receipt.header,receipt.len,receipt.at,None).is_err(){stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                    }
                }
                if p1_fatal{eprintln!("H3197_M4_FATAL");h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                if child_m4_failed{eprintln!("H3187_CHILD_M4_FAIL");h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                if token_fault{eprintln!("H3178_TOKEN_CLOCK_MISSING");h3171_failed=true;stop_tx.store(true,Ordering::Release);break 'native_tx}
                match result{
                    Ok(done)=>{
                        let actual_ready=done.copied+done.definitely_unsent+done.uncertain;
                        if h3193_wide&&actual_ready>32{
                            h3193_encoded+=1;h3193_records+=u64::from(actual_ready);
                            if wide_fec_counts[0]+wide_fec_counts[1]>32{
                                h3193_fec_wide[0]+=1;h3193_fec_wide[1]+=wide_fec_counts[0] as u64;h3193_fec_wide[2]+=wide_fec_counts[1] as u64;
                            }else if actual_ready==33&&wide_fec_counts[4]==1&&wide_fec_counts[0]+wide_fec_counts[1]==32{h3193_control_only_wide+=1;}
                            if wide_fec_counts[2]+wide_fec_counts[3]>32{
                                h3193_fec_wide[3]+=1;h3193_fec_wide[4]+=wide_fec_counts[2] as u64;h3193_fec_wide[5]+=wide_fec_counts[3] as u64;
                            }
                        }
                        if done.copied>32{h3190_turns+=1;h3190_copied+=u64::from(done.copied);}
                        if direct_tun.is_some(){direct_raw_blocked=done.backpressure;}
                        #[cfg(feature="fec2_product_record")]
                        if egress_diag && done.failed {
                            diag_turn_err[0]=diag_turn_err[0].saturating_add(1);
                        }
                        stats.tx.fetch_add(u64::from(done.copied),Ordering::Relaxed);
                        if done.copied!=0{
                            if let Some(worker)=cpu.as_mut(){worker.copied();}
                        }
                        stats.tx_dropped.fetch_add(u64::from(done.definitely_unsent),Ordering::Relaxed);
                        stats.tx_uncertain.fetch_add(u64::from(done.uncertain),Ordering::Relaxed);
                        if done.backpressure{
                            stats.tx_backpressure.fetch_add(1,Ordering::Relaxed);
                        }
                        if done.failed{stats.tx_error.fetch_add(1,Ordering::Relaxed);}
                    }
                    Err(code)=>{
                        #[cfg(feature="fec2_product_record")]
                        if egress_diag {
                            let slot=if code==BAD_STAGE{1}else if code==FULL{2}else{3};
                            diag_turn_err[slot]=diag_turn_err[slot].saturating_add(1);
                        }
                        stats.tx_error.fetch_add(1,Ordering::Relaxed);
                    }
                }
                #[cfg(feature="fec2_product_record")]
                if {
                        let stage=stage_probe::Scope::new(stage_probe::Stage::Repair,0);
                        let out=background_original_repair_once(&tx_cell,&stop_tx,
                            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
                            virtual_tx.as_mut(),
                        );
                        stage.finish(0);out
                    }.is_err(){
                    stats.tx_error.fetch_add(1,Ordering::Relaxed);
                }
                // Deterministic developer probe: the first real kernel
                // sendmmsg has COMPLETED and loans returned, but the next
                // 65KiB LINK turn has not sealed any fresh AEAD/PN. Stop
                // always overrides the barrier; no lock is held here.
                #[cfg(feature="m0_v4_probe")]
                if active_jumbo.as_ref().is_some_and(
                    |p|p.issued>0 && !p.done()
                ) && stats.debug_pause_jumbo.load(Ordering::Acquire){
                    stats.debug_jumbo_paused.store(true,Ordering::Release);
                    while stats.debug_pause_jumbo.load(Ordering::Acquire)
                        && !stop_tx.load(Ordering::Acquire){
                        thread::sleep(Duration::from_millis(1));
                    }
                    stats.debug_jumbo_paused.store(false,Ordering::Release);
                }
                let _=slice_start;
            }
            active_jumbo.take();
            if direct_tun.is_some(){eprintln!("WBD_M0_ARCH_L3_STOP reads={} turns={} no_credit={} sole_source_reader=1",direct_reads,direct_turns,direct_no_credit);}
            if direct_ready_first{eprintln!("WBD_M0_ARCH_L6_STOP reads_with_generated_output={}",direct_with_output);}
            if xsk_credit_enabled{eprintln!("WBD_M0_ARCH_L7_STOP min_credit={} limited_turns={} zero_turns={} ring_wait={} cq_wait={} source_limited={}",credit_min,credit_limited,credit_zero,credit_ring_wait,credit_cq_wait,credit_source_limited);}
            if split_started{eprintln!("H3154_TCP output_frames={split_work} inputs={split_inputs} pressure_turns={split_pressure_turns} skipped_ready={split_skipped_ready} role_revoked={}",u8::from(split_revoked));}
            if dual_tcp{
                eprintln!("WBD_M0_WORK_SOURCE_STOP carrier=normal work={:?}",source_turn.work());
            if h3239_relay_ready{eprintln!("H3239_LOCAL_RELAY_STOP groups={} packets={} accepted_bytes={} drive_saved={} max_prefix={} no_plan={} fallback={}",h3239_groups,h3239_packets,h3239_bytes,h3239_drive_saved,h3239_max,h3239_no_plan,h3239_fallback);}
            if h2836_split_ingress(){eprintln!("WBD_M0_H2836_SPLIT_STOP middle_dequeued={} local_dequeued={} generated_staged={}",split_middle_dequeued,split_local_dequeued,split_generated_staged);}
                if local_ready_group{eprintln!("WBD_M0_LOCAL_READY_GROUP joins={} flushes={} segments={}",local_ready_joins,local_ready_flushes,local_ready_segments);}
                if native_m4_clock{eprintln!("WBD_M0_TCP_M4_CLOCK copied={} not_proven_copied={} no_normal_pn={}",native_m4_counts[0],native_m4_counts[1],native_m4_counts[2]);}
                if local_gso_groups!=0||std::env::var_os("WBD_M0_LOCAL_TUN_GSO").as_deref()==Some(std::ffi::OsStr::new("1")){eprintln!("WBD_M0_LOCAL_TUN_GSO groups={} segments={}",local_gso_groups,local_gso_segments);}
                eprintln!("WBD_M0_TCP_INGRESS_SERVICE_STOP generation={} dequeued={} samples={} dwell_total_us={} dwell_max_us={}",
                    generation,middle_dequeued,middle_dwell_samples,middle_dwell_total_us,middle_dwell_max_us);
                eprintln!("WBD_M0_TCP_PUBLISH calls={} local_batch_max={} middle_batch_max={} pending_peak={} local_write_failed={} ingress_first={} ingress_turn_peak={} ingress_with_pending={} admission_drain_before_service={} ingress_first_service_turns={}",publish_calls,local_batch_max,middle_batch_max,pending_peak,local_write_failed,fair_native_turn,ingress_turn_peak,ingress_with_pending,native_round_robin,ingress_first_service_turns);
            }
            if h3193_wide{eprintln!("H3193_WIDE_FIXED6 encoded_gt32_turns={} encoded_in_gt32_turns={} copied_gt32_turns={} copied_in_gt32_turns={} pending_peak={} fec_encoded_gt32_turns={} fec_encoded_source={} fec_encoded_repair={} fec_copied_gt32_turns={} fec_copied_source={} fec_copied_repair={} control_only_gt32_turns={}",
                h3193_encoded,h3193_records,h3190_turns,h3190_copied,h3190_pending_peak,h3193_fec_wide[0],h3193_fec_wide[1],h3193_fec_wide[2],h3193_fec_wide[3],h3193_fec_wide[4],h3193_fec_wide[5],h3193_control_only_wide);}
            if h3190_wide{eprintln!("H3190_WIDE_OFF copied_gt32_turns={} copied_in_gt32_turns={} ready_gt32_turns={} pending_peak={}",h3190_turns,h3190_copied,h3190_ready_wide,h3190_pending_peak);}
            h3197_cache.clear();
            if h3202_obs{h3202_stats.report();if let Some(stats)=h3202_stats.flow_ready.as_ref(){stats.report();}}
            if h3197_requested{eprintln!("H3200_M4 seat_only={} local_service={} seat_skips={} dispatch_ns={} wake_ns={} reply_ns={}",h3200_seat_only,h3200_local_service,h3197_stats.actor_seat_skips,h3197_stats.actor_dispatch_ns,h3197_stats.actor_wake_ns,h3197_stats.actor_reply_ns);}
            if h3198_fixed{eprintln!("H3198_FIXED_M4 scope_checks={} eligible={} async={} driver_calls={} driver_copied={} overlap_jobs={} overlap_copied={} ready_source={} ready_repair={} copied_source={} copied_repair={}",h3197_stats.fixed_scope_checks,h3197_stats.fixed_scope_eligible,h3197_stats.fixed_async,h3197_stats.fixed_driver_calls,h3197_stats.fixed_driver_copied,h3197_stats.fixed_overlap_jobs,h3197_stats.fixed_overlap_copied,h3197_stats.fixed_ready_source,h3197_stats.fixed_ready_repair,h3197_stats.fixed_copied_source,h3197_stats.fixed_copied_repair);}
            if h3197_requested{eprintln!("H3197_M4 enabled={} scope_checks={} scope_skip={} outer_skip={} no_cpu={} no_worker={} busy={} cache_hits={} cache_misses={} cache_resets={} lookup_ns={} tickets={} async={} inline={} worker_faults={} fault_records={} driver_calls={} driver_copied={} driver_wall_ns={} driver_cpu_ns={} wait_ns={} wait_max_ns={} service_checks={} service_skip={:?} deferred={} fenced={} fallback={} cancel={} service_error={} service_outputs={} service_cpu_ns={} service_wall_ns={} blocked={} unblocked={} pending={} overlap_jobs={} overlap_ns={} overlap_copied={}",h3197_enabled,h3197_stats.scope_checks,h3197_stats.scope_skip,h3197_stats.outer_skip,h3197_stats.no_cpu,h3197_stats.no_worker,h3197_stats.busy,h3197_stats.cache_hits,h3197_stats.cache_misses,h3197_stats.cache_resets,h3197_stats.lookup_ns,h3197_stats.tickets,h3197_stats.async_tickets,h3197_stats.inline_tickets,h3197_stats.worker_faults,h3197_stats.fault_records,h3197_stats.driver_calls,h3197_stats.driver_copied,h3197_stats.driver_wall_ns,h3197_stats.driver_cpu_ns,h3197_stats.wait_ns,h3197_stats.wait_max_ns,h3197_stats.service_checks,h3197_stats.service_skip,h3197_stats.service_deferred,h3197_stats.service_fenced,h3197_stats.service_fallback,h3197_stats.service_cancel,h3197_stats.service_error,h3197_stats.service_outputs,h3197_stats.service_cpu_ns,h3197_stats.service_wall_ns,h3197_stats.blocked,h3197_stats.unblocked,h3197_stats.pending,h3197_stats.overlap_jobs,h3197_stats.overlap_ns,h3197_stats.overlap_copied);}
            if h3192_fence{eprintln!("H3192_GATES checked={} flags_or_helper={} no_m1_or_jumbo={} child_state={} all_blocked={} queued_unknown={} staged_unknown={} ledger_mismatch={} eligible={} launched={} sync_fallback={} inventory_checks={} blocked_sum={} unblocked_sum={} pending_sum={} exact_eligible_pending_sum={} blocked_hist={:?}",h3192_gates[0],h3192_gates[1],h3192_gates[2],h3192_gates[3],h3192_gates[4],h3192_gates[5],h3192_gates[6],h3192_gates[7],h3192_gates[8],h3192_gates[9],h3192_gates[10],h3192_inventory[0],h3192_inventory[1],h3192_inventory[2],h3192_inventory[3],h3192_inventory[4],h3192_blocked_hist);}
            if h3192_fence{eprintln!("H3192_FRONT_CLASS inventory_clear={} inventory_partial={} inventory_all_blocked={} eligible_clear={} eligible_partial={} launched_clear={} launched_partial={} fallback_clear={} fallback_partial={}",h3192_front_classes[0],h3192_front_classes[1],h3192_front_classes[2],h3192_front_classes[3],h3192_front_classes[4],h3192_front_classes[5],h3192_front_classes[6],h3192_front_classes[7],h3192_front_classes[8]);}
            if h3187_child{eprintln!("H3187_GATES checked={} flags_or_helper={} no_m1_or_jumbo={} child_state={} queued_unknown={} staged_unknown={} eligible={} launched={} sync_fallback={}",h3187_gates[0],h3187_gates[1],h3187_gates[2],h3187_gates[3],h3187_gates[4],h3187_gates[5],h3187_gates[6],h3187_gates[7],h3187_gates[8]);}
            if let Some(logical)=&native_tcp_logical{
                if let Some(owner)=native_tcp_owner.take(){
                    if isolation_active{if let Some(rx)=ingress_recv.as_ref(){rx.bulk_isolation_set_active(false);}
                        eprintln!("H3288_SPARSE_ISOLATION_OWNER_STOP generation={} carrier=normal role={} reason=stop",generation,if tx_server_side{"server"}else{"client"});}
                    if h3171_failed||owner.parallel_poisoned()||logical.failed(){
                        logical.abort();
                        eprintln!("H3171_ACK_OWNER_ABORT generation={} no_logical_handoff=1",generation);
                        drop(owner);drop(ingress_recv.take());drop(middle_ingress.take());
                    }else{
                        // Only unsealed local M1 loans are carried over; frozen
                        // records/FEC/repair remain with the retiring carrier.
                        let mut output=VecDeque::new();
                        for (mut slab,n,token,raw_tun,kind) in tx_pending.drain(..){
                            if kind==SourceKind::Extra{copies.note_extra_copied(n,false,Instant::now());}else{output.push_back(NativeTxFrame{bytes:slab.writable()[14..14+n].to_vec(),token,raw_tun,kind});}
                        }
                        output.extend(jumbo_queue.drain(..).map(NativeTxFrame::plain));
                        for frame in tcp_out.drain(..){if frame.kind==SourceKind::Extra{copies.note_extra_copied(frame.len(),false,Instant::now());}else{output.push_back(frame);}}
                        copies.clear();tx_prefetched.clear();
                        logical.put(generation,NativeTcpRun{owner:*owner,ingress:ingress_recv.take().unwrap(),middle_ingress:middle_ingress.take(),
                            output,ready:NativeTcpOutput{local:std::mem::take(&mut local_ready),..Default::default()},
                            wakeup:wakeup_shared.take(),deferred:deferred_shared.take()});
                    }
                }
            }
            if copies.enabled(){
                tcp_out.retain(|f|{if f.kind==SourceKind::Extra{copies.note_extra_copied(f.len(),false,Instant::now());false}else{true}});
                tx_pending.retain(|(_,n,_,_,kind)|{if *kind==SourceKind::Extra{copies.note_extra_copied(*n,false,Instant::now());false}else{true}});
            }
            copies.clear();copies.report();
            mtu_slow.report(generation);
            settle_reuse.report();
            if let Ok(e)=tx_cell.lock(){
                if let Some(on)=h3305_sndbuf_adapt_mode{let s=&e.h3305_sndbuf_adapt;eprintln!("H3305_RAW_SNDBUF_ADAPT_STOP generation={} role={} enabled={} probes={} qualified={} attempted={} increased={} effective={}",generation,if tx_server_side{"server"}else{"client"},u8::from(on),s.probes,s.qualified,u8::from(s.attempted),u8::from(s.effective>0),s.effective);}
                if e.raw_tx.as_ref().is_some_and(|raw|!raw.uses_l4()){
                    eprintln!("H3285_RAW_STALL_RECOVERY_STOP generation={} role={} attempts={} reopened={} route_refresh={}",
                        generation,if tx_server_side{"server"}else{"client"},e.h3285_raw_recovery.attempts,e.h3285_raw_recovery.reopened,e.counters.route_refresh.load(Ordering::Relaxed));
                }
            }
            #[cfg(feature="fec2_product_record")]
            eprintln!("H3285_HEALTH_TX_STOP carrier=normal generation={} role={} accepted={} failed={} blocked={}",generation,
                if tx_server_side{"server"}else{"client"},stats.h3285_health_tx[0].load(Ordering::Relaxed),
                stats.h3285_health_tx[1].load(Ordering::Relaxed),stats.h3285_health_tx[2].load(Ordering::Relaxed));
            stage_probe::report(if tx_server_side{"server"}else{"client"},generation,"tx","stop",owner_thread_cpu_ns().saturating_sub(cpu_origin));
            #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
            if let (Some(s),Some(tx))=(tx_slots,virtual_tx){
                eprintln!("H3441_VIRTUAL_TX_STOP generation={} copied={} copied_l3={} uncertain={} uncertain_l3={}",generation,tx.receipts.copied,tx.receipts.copied_l3,tx.receipts.uncertain,tx.receipts.uncertain_l3);
                s.lock().unwrap().tx=Some(tx);
            }
            if !virtual_mode{wbd_platform::linux_raw_carrier::report_driver_profile(if tx_server_side{"server"}else{"client"},generation,"stop",owner_thread_cpu_ns().saturating_sub(cpu_origin));}
            stats.tx_thread_cpu_ns.store(
                owner_thread_cpu_ns().saturating_sub(cpu_origin),Ordering::Relaxed);
        })
    else{
        shutdown.store(true,Ordering::Release);
        // No worker may still deliver after a failed second spawn.
        e.phase=PH_STOPPING;
        drop(e);
        let _=rx.join();
        return INVALID
    };
    let ingress=if split_ingress && !shared_mode{
        let stop_ingress=Arc::clone(&shutdown);
        let ingress_cell=Arc::clone(&cell);
        let ingress_tun=Arc::clone(&tun_for_ingress);
        let Some(worker)=thread::Builder::new().name("wbd-original-tun-ingress".into())
            .spawn(move||original_tun_ingress_worker(
                ingress_cell,ingress_tun,stop_ingress,generation,
                ingress_send,tun_fd
            )).ok()else{
                shutdown.store(true,Ordering::Release);
                e.phase=PH_STOPPING;
                drop(e);
                let _=tx.join();
                let _=rx.join();
                return INVALID
            };
        Some(worker)
    }else{None};
    // No logging or timer in the original M4 RX/TX loops for this probe.
    // H1295 isolated genuine Erin app gaps; H1296's in-loop 500ms
    // eprintln! changed scheduling and made two runs green. Observe the
    // existing atomic stage counters from an independent, opt-in observer.
    // Its CLOCK_MONOTONIC timestamp aligns with the real 10ms traffic bins.
    #[cfg(feature="fec2_product_record")]
    let diagnostic=if !virtual_mode&&std::env::var("WBD_PLAN028_EXTERNAL_STAGE_DIAG")
        .ok().as_deref()==Some("1"){
        let diag_stats=Arc::clone(&e.counters);
        let diag_stop=Arc::clone(&shutdown);
        let diag_raw=raw.as_ref().unwrap().clone();
        let diag_ifname=diag_ifname.as_deref().unwrap();
        // Native Linux sysfs counters of the validated physical RAW NIC.
        let diag_nic_rx=format!("/sys/class/net/{diag_ifname}/statistics/rx_packets");
        let diag_nic_tx=format!("/sys/class/net/{diag_ifname}/statistics/tx_packets");
        let diag_nic_drop=format!("/sys/class/net/{diag_ifname}/statistics/rx_dropped");
        let diag_port=e.flow.client_port;
        let diag_generation=e.generation;
        let diag_role=if e.server_side{"server"}else{"client"};
        thread::Builder::new().name("wbd-original-m4-observe".into())
            .spawn(move||{
                let mut last=Instant::now();
                while !diag_stop.load(Ordering::Acquire){
                    thread::sleep(Duration::from_millis(100));
                    if diag_stop.load(Ordering::Acquire){break}
                    if last.elapsed()<Duration::from_millis(500){continue}
                    last=Instant::now();
                    let (kernel,tuple,tun,legacy)=
                        original_raw_rx_stage_snapshot(&diag_stats);
                    // Independent, read-only 500ms diagnostic: no socket
                    // consumption or hot-path lock, and no per-packet work.
                    let readable=loop_readiness_ns(
                        diag_raw.readiness_fd(),&diag_stop,0);
                    let physical=|path:&str|{
                        std::fs::read_to_string(path).ok()
                            .and_then(|s|s.trim().parse::<u64>().ok())
                            .map(|n|n.to_string())
                            .unwrap_or_else(||"UNAVAILABLE".to_string())
                    };
                    let nic_rx=physical(&diag_nic_rx);
                    let nic_tx=physical(&diag_nic_tx);
                    let nic_drop=physical(&diag_nic_drop);
                    eprintln!("V4_PUBLIC_M4_EXTERNAL_STAGE_DIAG role={} client_port={} generation={} mono_ns={} kernel_raw_observed={} tuple_candidates={} fec_source={} fec_parity={} fec_recovered={} tun_delivered={} legacy_delivered={} source_queued={} m4_copied={} tx_err={} tx_backpressure={} rx_err={} rx_worker_cpu_ns={} tx_worker_cpu_ns={} raw_socket_readable={} physical_rx_packets={} physical_tx_packets={} physical_rx_dropped={}",
                        diag_role,diag_port,diag_generation,
                        original_kernel_monotonic_ns(),kernel,tuple,
                        diag_stats.fec_rx[0].load(Ordering::Relaxed),
                        diag_stats.fec_rx[2].load(Ordering::Relaxed),
                        diag_stats.fec_rx[5].load(Ordering::Relaxed),tun,legacy,
                        diag_stats.fec_m1_stage[1].load(Ordering::Relaxed),
                        diag_stats.tx.load(Ordering::Relaxed),
                        diag_stats.tx_error.load(Ordering::Relaxed),
                        diag_stats.tx_backpressure.load(Ordering::Relaxed),
                        diag_stats.rx_error.load(Ordering::Relaxed),
                        diag_stats.rx_thread_cpu_ns.load(Ordering::Relaxed),
                        diag_stats.tx_thread_cpu_ns.load(Ordering::Relaxed),
                        u8::from(readable),nic_rx,nic_tx,nic_drop);
                }
            }).ok()
    }else{None};
    #[cfg(not(feature="fec2_product_record"))]
    let diagnostic=None;
    #[cfg(feature="fec2_product_record")]
    {e.reclaim_registration=Some(reclaim_registration);}
    e.workers=Some(LoopWorkers{shutdown,rx,tx,ingress,diagnostic,route_events:events});
    #[cfg(any(target_os="linux",target_os="android"))]
    {
        let server=e.server_side;
        // H2397: the same pre-encryption full-queue admission for every role/mode.
        let flow_fair=true;
        if let Some(sh)=e.shared_tun.as_mut(){
            let Ok(router)=shared_tun_reader(sh.router)else{return BAD_STAGE};
            if router.stop.load(Ordering::Acquire){return BAD_STAGE}
            let Ok(mut routes)=router.routes.lock()else{return BAD_STAGE};
            let new=SharedTunRoute{native_tcp:sh.native_tcp.clone(),flow_fair,qos_small:sh.qos_small,
                generation:sh.generation,alive:Arc::clone(&sh.alive),
                send:sh.sender.clone(),
            };
            // A still owns the ONLY client TUN reader route while B waits
            // for the existing native M3 AEAD/replay+TUN receipt. If the
            // protected server M4 rejects B, close B without disturbing A.
            // Do not defer initial client install or server /32 publication.
            if shared_route_defer_live_replacement(
                &routes,sh.ip,sh.generation
            ){
                sh.publish_pending=true;
                eprintln!("V4_PUBLIC_NORMAL_TUN_CANDIDATE_DEFERRED role={} generation={} old_route_preserved=1",
                    if server{"server"}else{"client"},sh.generation);
            }else if !shared_tun_publish_owned_route(&router,&mut routes,sh,new){
                return BAD_STAGE
            }else if !server{
                #[cfg(feature="fec2_product_record")]
                if let Some(q)=e.native_outer_quality.as_ref(){
                    q.set_visible(true);q.publish(loop_now().0);
                }
            }
        }
    }
    // This is a *server* proof only AFTER real original TLS-derived M4
    // workers and the authenticated shared-TUN /32 route are installed.
    // Normal Off/Fixed6/Auto reuse the existing AEAD+PN Health kind0
    // envelope: no reverse user traffic, new wire kind or Go DATA pump.
    // Never mark client B ready from local TLS or a TCP-only ACK.
    #[cfg(feature="fec2_product_record")]
    if e.server_side && e.original_public_feedback_armed {
        let Some(clock)=e.native_health.as_mut()else{return BAD_STAGE};
        clock.arm_server_cold_commit(loop_now().0);
    }else if !e.server_side && e.original_public_feedback_armed {
        // An independent reauthenticated client B may own a separate local
        // TUN while the SERVER still holds old A's /32 route. The client
        // cannot infer that server-side overlap from local publish_pending.
        // After this genuine M4 RX/TX startup, send the existing bounded
        // five-copy authenticated Health kind0 cold receipt. The server
        // still requires its actual AEAD/PN-opened Health before promoting
        // B; no application DATA, new wire type or steady worker is added.
        let Some(clock)=e.native_health.as_mut()else{return BAD_STAGE};
        clock.arm_client_cold_ready(loop_now().0);
    }
    OK
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_loop_start(handle:u64,ifindex:u32)->i32{
    start_loop(handle,ifindex)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_client_shared_tun_promote_after_rx(handle:u64)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.server_side||e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    let received=e.counters.rx.load(Ordering::Acquire);
    #[cfg(feature="fec2_product_record")]
    let authenticated_health=e.native_health_evidence.as_ref()
        .is_some_and(|x|x.has_verified_peer_health());
    #[cfg(not(feature="fec2_product_record"))]
    let authenticated_health=false;
    let proven=received>0||authenticated_health;
    let flow_fair=true;
    let Some(sh)=e.shared_tun.as_mut()else{return BAD_STAGE};
    let Ok(router)=shared_tun_reader(sh.router)else{return BAD_STAGE};
    if router.stop.load(Ordering::Acquire){return BAD_STAGE}
    let Ok(mut routes)=router.routes.lock()else{return BAD_STAGE};
    // The old candidate may already have stopped before this genuine
    // cold start. In that case B legitimately published directly; still
    // demand actual native new-generation reverse IP, but do not demand
    // a non-existent deferred A route.
    if !sh.publish_pending{
        return if proven && routes.get(&sh.ip).is_some_and(|r|
            r.generation==sh.generation &&
            Arc::ptr_eq(&r.alive,&sh.alive) &&
            r.alive.load(Ordering::Acquire)
        ){OK}else{BAD_STAGE}
    }
    let candidate=SharedTunRoute{native_tcp:sh.native_tcp.clone(),flow_fair,qos_small:sh.qos_small,
        generation:sh.generation,alive:Arc::clone(&sh.alive),
        send:sh.sender.clone(),
    };
    if !shared_route_promote_authenticated_client(
        &mut routes,sh.ip,candidate,u64::from(proven)
    ){return BAD_STAGE}
    sh.publish_pending=false;
    eprintln!("V4_PUBLIC_NORMAL_TUN_PROMOTED_AFTER_AUTH_RX generation={} native_rx={} authenticated_health={} old_route_revoked=1",sh.generation,received,u8::from(authenticated_health));
    #[cfg(feature="fec2_product_record")]
    if let Some(q)=e.native_outer_quality.as_ref(){
        q.set_visible(true);q.publish(loop_now().0);
    }
    OK
}

// Server-only cold B replacement: unlike initial native M4 Start,
 // publication of a replacement shared TUN /32 is authorized ONLY by the
 // new client generation's AEAD/PN-opened canonical Health kind0. The
 // client arms exactly one such existing control after its RAW RX socket
 // and worker have been installed. A remains routed while B is pending.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_server_shared_tun_promote_after_rx(handle:u64)->i32{
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if !e.server_side||e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    let proof=e.native_health_evidence.as_ref()
        .is_some_and(|a|a.has_verified_peer_health());
    #[cfg(not(feature="fec2_product_record"))]
    let proof=false;
    let Some(sh)=e.shared_tun.as_mut()else{return BAD_STAGE};
    let Ok(router)=shared_tun_reader(sh.router)else{return BAD_STAGE};
    if router.stop.load(Ordering::Acquire){return BAD_STAGE}
    let Ok(mut routes)=router.routes.lock()else{return BAD_STAGE};
    if !sh.publish_pending{
        // Initial server owners have no A to protect and publish directly.
        return if routes.get(&sh.ip).is_some_and(|r|
            r.generation==sh.generation &&
            Arc::ptr_eq(&r.alive,&sh.alive) &&
            r.alive.load(Ordering::Acquire)
        ){OK}else{BAD_STAGE}
    }
    let next=SharedTunRoute{native_tcp:sh.native_tcp.clone(),flow_fair:true,qos_small:sh.qos_small,
        generation:sh.generation,alive:Arc::clone(&sh.alive),
        send:sh.sender.clone(),
    };
    if !proof||!shared_tun_publish_owned_route(&router,&mut routes,sh,next){return BAD_STAGE}
    sh.publish_pending=false;
    eprintln!("V4_PUBLIC_NORMAL_SERVER_TUN_PROMOTED_AFTER_CLIENT_AUTH_RX generation={} verified_client_cold_health=1 old_route_preserved_until_proof=1",sh.generation);
    OK
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_stats(
    h:u64,rx:*mut u64,tx:*mut u64,rx_err:*mut u64,tx_err:*mut u64)->i32{
    if rx.is_null()||tx.is_null()||rx_err.is_null()||tx_err.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    unsafe{
        rx.write(e.counters.rx.load(Ordering::Relaxed));
        tx.write(e.counters.tx.load(Ordering::Relaxed));
        rx_err.write(e.counters.rx_error.load(Ordering::Relaxed));
        tx_err.write(e.counters.tx_error.load(Ordering::Relaxed));
    }
    OK
}

// Cold Go polls once per second. A retryable raw M4 partial send contributes
// to tx_error/tx_dropped but never authorizes TLS reauthentication. Only
// actual native authenticated Health dead-after-90s does. No timer or Go
// per-record observation, and no second liveness controller.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_authenticated_dead(
    h:u64,dead:*mut u32
)->i32{
    if dead.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.workers.is_none(){return BAD_STAGE}
    unsafe{dead.write(u32::from(
        e.counters.authenticated_peer_dead.load(Ordering::Acquire)))};
    OK
}

// Separate local native terminal readback. A worker shutdown/exit is NOT
// authenticated peer-death; Go must join the exact owner before reconnect.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_native_stopped(
    handle:u64,out:*mut u32
)->i32{
    if out.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    let Some(w)=e.workers.as_ref()else{return BAD_STAGE};
    let stopped=w.shutdown.load(Ordering::Acquire)||w.rx.is_finished()||w.tx.is_finished()
        ||w.ingress.as_ref().is_some_and(|worker|worker.is_finished());
    unsafe{out.write(u32::from(stopped))};
    OK
}

// Client-only preterminal health observation. Unlike the existing
// terminal flag, this is a COLD intent to prepare B WHILE authenticated
// A is still transmitting. It never stops A, promotes a route, resets
// the native 90s deadline or treats an unauthenticated TCP ACK as evidence.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_loop_authenticated_peer_predead(
    handle:u64,out:*mut u32
)->i32{
    if out.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    let predead= !e.server_side && e.native_health.as_ref()
        .is_some_and(|h|h.preterminal_cold_reauth_due(loop_now().0));
    #[cfg(not(feature="fec2_product_record"))]
    let predead=false;
    unsafe{out.write(u32::from(predead))}
    OK
}
// Both original Normal Off/Fixed/Auto cold peers can read this during B's
// bounded overlap. It is their candidate's own AEAD/PN-verified canonical
// Health kind0; it never turns TLS/local READY or TCP ACK into proof.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub extern "C" fn wbd_m0_embedded_go_loop_authenticated_peer_health(
    handle:u64,out:*mut u32
)->i32{
    if out.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    let proof=e.native_health_evidence.as_ref()
        .is_some_and(|a|a.has_verified_peer_health());
    #[cfg(not(feature="fec2_product_record"))]
    let proof=false;
    unsafe{out.write(u32::from(proof))}
    OK
}
// Developer-only device netlink witness; event revision is NOT MTU authority.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_route_events(
    h:u64,out_revision:*mut u64,out_healthy:*mut u32)->i32{
    if out_revision.is_null()||out_healthy.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    let Some(w)=e.workers.as_ref()else{return BAD_STAGE};
    let Some(events)=w.route_events.as_ref()else{return BAD_STAGE};
    let snapshot=e.flow.route_event(events);
    unsafe{
        out_revision.write(snapshot.revision);
        out_healthy.write(u32::from(snapshot.healthy));
    }
    OK
}

// Read-only original TLS session first-send M2 observation. Real DATA
// denominator comes only from the original kernel-copied prefix; until an
// authenticated reverse kind1 is wired, mature windows are UNKNOWN, not
// loss=0. No Go per-packet callback, no control or FEC2 activation.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_firstsend_m2(
    h:u64,accepted:*mut u64,not_sent:*mut u64,uncertain:*mut u64,
    unknown_2s:*mut u64,unknown_8s:*mut u64,censored:*mut u32
)->i32{
    if accepted.is_null()||not_sent.is_null()||uncertain.is_null()
        ||unknown_2s.is_null()||unknown_8s.is_null()||censored.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    let Some(first)=e.normal_firstsend_m2.as_ref()else{return BAD_STAGE};
    let Ok(mut first)=first.lock()else{return BAD_STAGE};
    first.poll(loop_now());
    let counts=first.state.counters();
    unsafe{
        accepted.write(first.accepted);
        not_sent.write(counts.definitely_not_sent);
        uncertain.write(counts.uncertain_originals);
        unknown_2s.write(first.unknown_2s);
        unknown_8s.write(first.unknown_8s);
        censored.write(u32::from(first.censored));
    }
    OK
}
// Exact original credential-bound Normal/OFF native mode acknowledgment.
// This does not stage any FEC2 fixed/auto sender, nor activate a policy
// from untrusted 248B cold metadata; actual Go TLS+Detach owns the handle.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn verified_normal_off_epoch(ptr:*const u8,len:usize)->Result<[u8;16],i32>{
    if ptr.is_null()||len!=16{return Err(INVALID)}
    let mut epoch=[0u8;16];
    epoch.copy_from_slice(unsafe{std::slice::from_raw_parts(ptr,16)});
    if epoch==[0u8;16]{return Err(INVALID)}
    Ok(epoch)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
fn verified_normal_off_owner(e:&Entry,epoch:&[u8;16])->bool{
    e.phase==PH_ACTIVE&&!e.joining&&
        e.owner.normal_firstsend_identity()
        .is_some_and(|(_,real_epoch)|&real_epoch==epoch)
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_normal_off_stage(
    h:u64,epoch:*const u8,epoch_len:usize,revision:u64
)->i32{
    if revision==0{return INVALID}
    let Ok(epoch)=verified_normal_off_epoch(epoch,epoch_len)else{return INVALID};
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if !verified_normal_off_owner(&e,&epoch){return BAD_STAGE}
    // Reject an old OFF revision relative to either a pending or an
    // already kernel-copied original-Go Fixed policy. A stale operator
    // intent can never wipe more recent data-plane authority.
    let latest=e.normal_off_applied_revision
        .max(e.fixed_pending.map_or(0,|(_,r)|r))
        .max(e.fixed_applied.map_or(0,|(_,r)|r));
    if revision<=latest{return INVALID}
    #[cfg(feature="m0_fec2_owner_probe")]
    if e.fixed_applied.is_some() && e.fec2_receipt_sender.is_some(){
        // Real source/repair is copied, but until all immutable original
        // sender shadows are settled by genuine M2 acknowledgments, even
        // an authenticated OFF request is not quiescent. Never rewrite
        // the Go-facing ACK simply to silence the FEC scheduler.
        if e.arena.report().loaned!=0||
            e.fec2_receipt_sender.as_ref().is_some_and(
                |s|s.shadow.outstanding()!=0
            ){return BAD_STAGE}
        if e.owner.apply_fec2_probe_quiescent_off(epoch,revision).is_err(){
            return BAD_STAGE
        }
    }
    #[cfg(feature="fec2_product_record")]
    {
        // Fixed remains PENDING until a remote authenticated M2/product
        // receipt. Even an OFF request must not discard old FEC plaintext
        // or a staged ciphertext while an M1 job or real M4 kernel copy is
        // unsettled. No queue acceptance is a quiescent proof.
        if !e.fec2_staged_pns.is_empty()||
            e.fec2_live_tx.as_ref().is_some_and(|s|{
                let r=s.report();
                r.open_bytes!=0||r.charged_bytes!=0||
                    r.queued_jobs!=0||r.outstanding_jobs!=0
            }){
            return BAD_STAGE
        }
    }
    // Only an authenticated, quiescent original owner can publish OFF.
    e.normal_off_applied_revision=revision;
    e.fixed_pending=None;
    e.fixed_applied=None;
    #[cfg(feature="fec2_product_record")]
    {
        e.fec2_rx_admit.store(false,Ordering::Release);
        if let Some(stream)=e.fec2_live_tx.as_mut(){stream.stop()}
        e.fec2_live_tx=None;
        e.fec2_staged_pns.clear();
    }
    OK
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_normal_off_readback(
    h:u64,epoch:*const u8,epoch_len:usize,out:*mut u64
)->i32{
    if out.is_null(){return INVALID}
    let Ok(epoch)=verified_normal_off_epoch(epoch,epoch_len)else{return INVALID};
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if !verified_normal_off_owner(&e,&epoch){return BAD_STAGE}
    unsafe{out.write(e.normal_off_applied_revision)};
    OK
}

// Original-Go authenticated mode intent boundary, independent of the
// m0_fec2_owner_probe test-only ABI. The ordinary Rust owner can accept
// Fixed REQUEST/PENDING only for a negotiated TLS feature7 epoch, but has
// NO authority to call this APPLIED until real source+parity kernel copies
// and authenticated RX recovery are connected. No synthetic readiness flag.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fixed_stage_pending(
    h:u64,epoch:*const u8,len:usize,profile:u8,revision:u64
)->i32{
    if profile>6 || revision==0{return INVALID}
    let Ok(epoch)=verified_normal_off_epoch(epoch,len)else{return INVALID};
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if !verified_normal_off_owner(&e,&epoch)
        ||e.protected_features!=7{return BAD_STAGE}
    let current=e.fixed_pending.map_or(e.normal_off_applied_revision,|(_,r)|r);
    if revision<=current || revision<=e.normal_off_applied_revision{return INVALID}
    #[cfg(feature="fec2_product_record")]
    {
        // A new policy is NOT allowed to truncate or reprofile any older
        // unretired FEC source/parity block; preserve old authority until
        // a genuine application control quiescent transition.
        if e.fixed_applied.is_none(){
            if e.fec2_live_tx.as_ref().is_some_and(|s|
                s.report().charged_bytes!=0 || s.report().outstanding_jobs!=0
                || s.report().open_bytes!=0) || !e.fec2_staged_pns.is_empty(){
                return BAD_STAGE
            }
            if let Some(old)=e.fec2_live_tx.as_mut(){old.stop()}
            e.fec2_live_tx=None;
            e.fec2_copied_source=0;
            e.fec2_copied_repair=0;
            e.fec2_pending_m2_positive_baseline=0;
            e.fec2_pending_m2_reverse_baseline=0;
            e.fec2_rx_admit.store(false,Ordering::Release);
        }else{
            // Live Auto stage does not reset or truncate any old FEC owner.
            if e.fixed_pending.is_some()||e.fec2_live_tx.is_none(){return BAD_STAGE}
        }
    }
    e.fixed_pending=Some((profile,revision));
    // Private legacy FEC probe must never leave a different pending policy
    // overriding an original-Go Fixed revision in a feature-enabled test.
    #[cfg(feature="m0_fec2_owner_probe")]
    {e.fec2_probe_pending_policy=None;}
    OK
}
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fixed_pending_readback(
    h:u64,epoch:*const u8,len:usize,profile:*mut u8,
    revision:*mut u64,applied:*mut u32
)->i32{
    if profile.is_null()||revision.is_null()||applied.is_null(){return INVALID}
    let Ok(epoch)=verified_normal_off_epoch(epoch,len)else{return INVALID};
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if !verified_normal_off_owner(&e,&epoch)
        ||e.protected_features!=7{return BAD_STAGE}
    let Some((p,r,published))=e.fixed_pending.map(|(p,r)|(p,r,false))
        .or_else(||e.fixed_applied.map(|(p,r)|(p,r,true)))
    else{return BAD_STAGE};
    unsafe{
        profile.write(p);
        revision.write(r);
        // Only the M0 opt-in original M1+M3+M4 native real kernel copy
        // path may commit this; ordinary builds never publish APPLIED.
        applied.write(u32::from(published));
    }
    OK
}

// PLAN027 搂0.1: this stable historical ABI now confirms that the
// authenticated original-Go TLS revision and chosen Fixed profile are
// INSTALLED in the active Rust FEC owner with native M4 worker attached.
// It does NOT require old WBC4 per-record M2 or a 1024-PN/3s v2 sample.
// Real user data delivery, peer agreement, Health and quality are separate.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_fixed_commit_mature_m2(
    h:u64,epoch:*const u8,len:usize,revision:u64
)->i32{
    if revision==0{return INVALID}
    let Ok(epoch)=verified_normal_off_epoch(epoch,len)else{return INVALID};
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    let Some((profile,pending_revision))=e.fixed_pending else{return BAD_STAGE};
    if !verified_normal_off_owner(&e,&epoch)||
        e.phase!=PH_ACTIVE||e.workers.is_none()||
        e.protected_features!=7||pending_revision!=revision||
        e.fec2_live_tx.as_ref().is_none_or(|s|
            s.revision().0!=revision||s.profile_index()!=profile){
        return BAD_STAGE
    }
    let Some(policy)=e.fixed_pending.take()else{return BAD_STAGE};
    e.fixed_applied=Some(policy);
    e.fec2_rx_admit.store(true,Ordering::Release);
    OK
}
// Sole original Go TLS M3 FEC RX/M4 TUN low-cost numeric-only counters.
// No alternate opener, per-packet trace, payload, fake success or hot lock.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_fec_rx_proof(
    h:u64,out:*mut u64,len:usize
)->i32{
    if out.is_null()||len!=11{return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none()||e.protected_features!=7{
        return BAD_STAGE
    }
    for (i,counter) in e.counters.fec_rx.iter().enumerate(){
        unsafe{out.add(i).write(counter.load(Ordering::Relaxed))};
    }
    OK
}
// Real post-TUN-loan Fixed source staging outcomes, exact six counters.
// Private native feature7 owner. No alternate input or packet classification.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_fec_m1_stage(
    h:u64,out:*mut u64,len:usize
)->i32{
    if out.is_null()||len!=6{return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none()||e.protected_features!=7{
        return BAD_STAGE
    }
    for (i,counter) in e.counters.fec_m1_stage.iter().enumerate(){
        unsafe{out.add(i).write(counter.load(Ordering::Relaxed))};
    }
    OK
}

// Read-only original M1 TUN intake evidence. This observes packet ownership
// BEFORE FEC source staging and distinguishes genuine post-read NoCapacity.
// No second device reader, data sampling or changed forwarding semantics.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_fec_m1_ingress(
    h:u64,out:*mut u64,len:usize
)->i32{
    if out.is_null()||len!=5{return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none()||e.protected_features!=7{
        return BAD_STAGE
    }
    for (i,counter) in e.counters.fec_m1_ingress.iter().enumerate(){
        unsafe{out.add(i).write(counter.load(Ordering::Relaxed))};
    }
    OK
}

// Read-only FEC M3鈫扢4 IP class numbers from original copied packets.
// Private feature7 owner, exact 8 fields. Does not alter admission or TUN.
#[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
    any(target_arch="x86_64",target_arch="aarch64"),
    any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_fec_rx_ip_classes(
    h:u64,out:*mut u64,len:usize
)->i32{
    if out.is_null()||len!=8{return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none()||e.protected_features!=7{
        return BAD_STAGE
    }
    for (i,value) in e.counters.fec_rx_ip.iter().enumerate(){
        unsafe{out.add(i).write(value.load(Ordering::Relaxed))};
    }
    OK
}

// Explicit coverage counters are separate from UNKNOWN and kernel copied.
// A positive number requires actual original C2S kind1 received, opened
// with the moved M3 replay state and pinned into M2, not an RX count.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_firstsend_m2_coverage(
    h:u64,covered_2s:*mut u64,covered_8s:*mut u64,
    reverse_reports:*mut u64,censored:*mut u32
)->i32{
    if covered_2s.is_null()||covered_8s.is_null()
        ||reverse_reports.is_null()||censored.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    let Some(first)=e.normal_firstsend_m2.as_ref()else{return BAD_STAGE};
    let Ok(mut first)=first.lock()else{return BAD_STAGE};
    first.poll(loop_now());
    unsafe{
        covered_2s.write(first.covered_2s);
        covered_8s.write(first.covered_8s);
        reverse_reports.write(first.authenticated_reverse_reports);
        censored.write(u32::from(first.censored));
    }
    OK
}
// Native AUTHENTIC M2 cumulative 2s/8s and exact FEC actual-k histogram.
// Counts are post-M4 FIRST DATA only, excluding parity/outer retransmit;
// real positive ACK confirmation latency is not the shadow default RTT.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_public_fec2_mature_quality(
    h:u64,out:*mut u64,n:usize
)->i32{
    if out.is_null()||n!=30{return INVALID}
    #[cfg(not(feature="fec2_product_record"))]
    {let _=h;BAD_STAGE}
    #[cfg(feature="fec2_product_record")]
    {
        let Ok(cell)=session(h)else{return UNKNOWN};
        let Ok(mut e)=cell.lock()else{return BAD_STAGE};
        if e.phase!=PH_ACTIVE||e.protected_features!=7||e.workers.is_none(){
            return BAD_STAGE
        }
        let mut v=[0u64;30];
        if e.quality_tx.is_some(){
            // Native matched START/CLOSE v2 summaries only; a missing
            // summary is UNKNOWN, not a synthetic positive M2 receipt.
            let Some(tx)=e.quality_tx.as_mut()else{return BAD_STAGE};
            tx.advance(loop_now());
            v[..14].copy_from_slice(&tx.counters);
        }else{
            // Fixed legacy readback retained pending ACK/SACK replacement.
            let Some(m2)=e.normal_firstsend_m2.as_ref()else{return BAD_STAGE};
            let Ok(mut m)=m2.lock()else{return BAD_STAGE};
            m.poll(loop_now());
            let a=m.live_mature_2s;let b=m.live_mature_8s;
            let w=|x:wbd_recovery::MatureWindow|->[u64;5]{
                [x.first_sent,x.unambiguous_positive,x.covered_missing,
                    x.uncovered,x.repaired_or_ambiguous]
            };
            v[..5].copy_from_slice(&w(a));
            v[5..10].copy_from_slice(&w(b));
            v[10]=m.authenticated_reverse_reports;
            v[11]=m.state.counters().capacity_censored;
            v[12]=b.positive_confirmation_lag_ns;
            v[13]=b.positive_confirmation_samples;
        }
        let Some(stream)=e.fec2_live_tx.as_ref()else{return BAD_STAGE};
        for cl in &stream.report().classes {
            for k in 1..=16 {
                v[13+k]=v[13+k].saturating_add(cl.k_hist[k]);
            }
        }
        unsafe{std::ptr::copy_nonoverlapping(v.as_ptr(),out,30)}
        OK
    }
}
// M0 developer-only test rendezvous. A real original M4 sendmmsg prefix
// must finish before the concurrent Go netlink MTU mutation is permitted.
// Never blocks under the M0 registry or owner lock; no synthetic driver
// result or alternate packet sender exists.
#[cfg(all(feature="m0_v4_probe",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_debug_pause_jumbo(
    handle:u64,enabled:u32,paused:*mut u32,loaned:*mut u32
)->i32{
    if paused.is_null()||loaned.is_null()||enabled>1{return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(mut e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.workers.is_none(){return BAD_STAGE}
    e.counters.debug_pause_jumbo.store(enabled!=0,Ordering::Release);
    unsafe{
        paused.write(u32::from(e.counters.debug_jumbo_paused.load(Ordering::Acquire)));
        loaned.write(e.arena.report().loaned as u32);
    }
    OK
}
// Developer-mode per-worker *actual Linux thread CPU time* for 10s+60s
// receipt. Combined process CPU includes Go sender/reader; independent
// exact user-vs-kernel attribution within that residual is NOT available.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_route_refresh(
    handle:u64,out:*mut u64)->i32{
    if out.is_null(){return INVALID}
    let Ok(cell)=session(handle)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    unsafe{out.write(e.counters.route_refresh.load(Ordering::Relaxed))}
    OK
}
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_loop_thread_cpu(
    h:u64,rx_ns:*mut u64,tx_ns:*mut u64)->i32{
    if rx_ns.is_null()||tx_ns.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    unsafe{
        rx_ns.write(e.counters.rx_thread_cpu_ns.load(Ordering::Relaxed));
        tx_ns.write(e.counters.tx_thread_cpu_ns.load(Ordering::Relaxed));
    }
    OK
}

// Query the real M1/M3 original Rust owner Route/PeerMSS budget after the
// credential-verified private Go control Commit and exact M4 interface bind.
// This value is NOT a cold-self-attested cap or a way to mutate the budget.
#[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_embedded_go_observed_tx_ipv4_mtu(
    h:u64,ifindex:u32,out:*mut u32)->i32{
    if out.is_null(){return INVALID}
    let Ok(cell)=session(h)else{return UNKNOWN};
    let Ok(e)=cell.lock()else{return BAD_STAGE};
    if e.phase!=PH_ACTIVE||e.tun_sink.is_none()||e.raw_rx.is_none(){
        return BAD_STAGE
    }
    let Some(ifname)=e.raw_ifname.as_deref()else{return BAD_STAGE};
    let route=e.owner.observe_linux_normal_off_route_budget(
        ifname,ifindex,Ipv4Addr::from(
            if e.server_side{e.flow.client_ip}else{e.flow.server_ip}
        ));
    let Ok(route)=route else{return INVALID};
    let Ok(limit)=u32::try_from(route.frame.single_business_payload_mtu)
    else{return INVALID};
    if limit<28{return INVALID}
    unsafe{out.write(limit)};
    OK
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn h3205_elastic_reserve_exact_value_and_scope(){
        use std::ffi::OsStr;
        assert_eq!(h3205_elastic_reserve(true,true,None),32);
        assert_eq!(h3205_elastic_reserve(true,true,Some(OsStr::new("0"))),0);
        assert_eq!(h3205_elastic_reserve(true,true,Some(OsStr::new("32"))),32);
        assert_eq!(h3205_elastic_reserve(true,true,Some(OsStr::new("64"))),64);
        assert_eq!(h3205_elastic_reserve(true,true,Some(OsStr::new("128"))),128);
        assert_eq!(h3205_elastic_reserve(true,true,Some(OsStr::new("invalid"))),0);
        for (server,linux) in [(false,true),(true,false),(false,false)]{
            assert_eq!(h3205_elastic_reserve(server,linux,None),0);
            assert_eq!(h3205_elastic_reserve(server,linux,Some(OsStr::new("64"))),0);
        }
    }
    #[test]
    fn h3212_normal_shared_bidirectional_default_game_explicit_only(){
        use std::ffi::OsStr;
        assert_eq!(h3212_elastic_scope(true,true,false,None),32);
        assert_eq!(h3212_elastic_scope(true,true,false,Some(OsStr::new("0"))),0);
        assert_eq!(h3212_elastic_scope(true,true,false,Some(OsStr::new("128"))),128);
        assert_eq!(h3212_elastic_scope(false,true,false,None),0);
        assert_eq!(h3212_elastic_scope(false,true,false,Some(OsStr::new("128"))),0);
        assert_eq!(h3212_elastic_scope(false,true,true,None),32);
        assert_eq!(h3212_elastic_scope(false,true,true,Some(OsStr::new("128"))),128);
        assert_eq!(h3212_elastic_scope(true,false,true,Some(OsStr::new("128"))),0);
    }
    #[test]
    fn m0_h2213_linux_native_32_lane_limit_33rd_denied(){
        assert_eq!(MAX_SESSIONS,32);
        for occupied in 0..MAX_SESSIONS{
            assert!(native_session_room(occupied),"slot {occupied} should admit");
        }
        assert!(!native_session_room(32),"33rd lane must be rejected");
        assert!(!native_session_room(33),"overflow must stay closed");
        // Game2 consumes two native lanes; this upper group bound stays
        // subordinate to the same verified 32-lane registry.
        assert_eq!(MAX_SESSIONS/2,16);
    }
    #[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_original_wbc4_authenticated_kind1_m2_covered_vs_uncovered_and_replay_boundary(){
        use wbd_types::{LaneKey,TunnelKey,RecordPn};
        use crate::v4_owner_crypto::AuthenticatedNormalKind1;
        let lane=LaneKey{tunnel:TunnelKey{slot:13,generation:5},slot:1,generation:5};
        let mut first=NormalFirstSendM2::new(lane,[7;16],true,MonoNs(0)).unwrap();
        let send=TxTurnCompletion{copied:2,..Default::default()};
        first.on_real_kernel_turn(
            &[(RecordPn(7),100),(RecordPn(8),100)],send,MonoNs(100));
        assert_eq!(first.accepted,2);
        let mut bitmap=[0u8;32];
        bitmap[0]=1u8<<7; // PN7 positive, PN8 explicitly missing
        let positive=AuthenticatedNormalKind1{
            reverse_record_pn:0,receipt:wbd_codec::Receipt{
                largest_data_pn:8,ack_delay_us:0,report_seq:1,
                pages:vec![wbd_codec::ReceiptPage{base_pn:0,bitmap}],
            }
        };
        let wire=wbd_codec::encode_control(
            &[wbd_codec::ControlTlv::Receipt(positive.receipt.clone())],512
        ).unwrap();
        assert_eq!(wbd_codec::decode_control(&wire,512).unwrap().len(),1);
        first.on_original_authenticated_reverse(positive,MonoNs(200)).unwrap();
        first.poll(MonoNs(2_000_000_200));
        assert_eq!(first.authenticated_reverse_reports,1);
        assert_eq!(first.covered_2s,2);
        assert_eq!(first.unknown_2s,0);
        first.poll(MonoNs(8_000_000_200));
        assert_eq!(first.covered_8s,2);
        assert_eq!(first.unknown_8s,0);
        assert!(!first.censored);
        // Plain wire, malformed WBC4, and forged kind are NEVER accepted
        // by this M2 bridge. Only the moved owner's AEAD opener constructs
        // AuthenticatedNormalKind1; these checks are pure post-open logic.
        assert!(wbd_codec::decode_control(b"garbage",512).is_err());
        assert!(wbd_codec::decode_control(&wire[..wire.len()-1],512).is_err());
        let wrong_kind=wbd_codec::encode_control(
            &[wbd_codec::ControlTlv::LegacyHealth(vec![1])],512
        ).unwrap();
        assert!(matches!(
            wbd_codec::decode_control(&wrong_kind,512).unwrap()[0],
            wbd_codec::ControlTlv::LegacyHealth(_)
        ));
    }

    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64")))]
    #[test]
    fn m0_original_fixed_m2_continuous_clean_cohort_unknown_resets_without_forgery(){
        use wbd_types::{LaneKey,TunnelKey,RecordPn};
        use crate::v4_owner_crypto::AuthenticatedNormalKind1;
        let lane=LaneKey{tunnel:TunnelKey{slot:102,generation:3},slot:1,generation:3};
        let mut first=NormalFirstSendM2::new(lane,[9;16],false,MonoNs(0)).unwrap();
        assert!(!first.has_clean_fixed_m2());
        let copied=TxTurnCompletion{copied:1,..Default::default()};
        first.on_real_kernel_turn(&[(RecordPn(7),1200)],copied,MonoNs(100));
        first.poll(MonoNs(2_000_000_200));
        assert_eq!(first.unknown_2s,1);
        assert!(!first.has_clean_fixed_m2());
        first.on_real_kernel_turn(&[(RecordPn(8),1200)],copied,MonoNs(2_100_000_000));
        let mut bitmap=[0u8;32];
        bitmap[1]=1;
        first.on_original_authenticated_reverse(AuthenticatedNormalKind1{
            reverse_record_pn:3,receipt:wbd_codec::Receipt{
                largest_data_pn:8,ack_delay_us:0,report_seq:1,
                pages:vec![wbd_codec::ReceiptPage{base_pn:0,bitmap}],
            },
        },MonoNs(2_200_000_000)).unwrap();
        first.poll(MonoNs(4_100_000_100));
        assert_eq!(first.unknown_2s,1);
        assert_eq!((first.clean_2s,first.clean_positive_2s),(1,1));
        assert!(first.has_clean_fixed_m2());
        assert!(first.has_verified_fixed_m2_witness(MonoNs(4_100_000_100)));
        first.on_real_kernel_turn(&[(RecordPn(9),1200)],copied,MonoNs(4_200_000_000));
        first.poll(MonoNs(6_200_000_100));
        assert!(!first.has_clean_fixed_m2());
        // A real mature positive witness survives unrelated later UNKNOWNs;
        // the quality estimate is still censored, not re-labelled clean.
        assert!(first.has_verified_fixed_m2_witness(MonoNs(6_200_000_100)));
        first.censored=true;
        assert!(!first.has_clean_fixed_m2());
        assert!(first.has_verified_fixed_m2_witness(MonoNs(6_200_000_100)));

        // Saturation and rollback are NEVER silently healthy.
        first.capacity_ever_reset=true;
        assert!(!first.has_verified_fixed_m2_witness(MonoNs(40_000_000_000)));
        first.capacity_ever_reset=false;
        first.capacity_last_total=u64::MAX;
        assert!(!first.has_verified_fixed_m2_witness(MonoNs(40_000_000_000)));
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64")))]
    #[test]
    fn m0_original_w71_native_capacity_recovers_after_real_positive_window(){
        use wbd_types::{LaneKey,TunnelKey,RecordPn};
        use crate::v4_owner_crypto::AuthenticatedNormalKind1;
        use wbd_recovery::{MatureFirstSend,MaturityConfig};
        let lane=LaneKey{tunnel:TunnelKey{slot:105,generation:4},slot:1,generation:4};
        let mut m=NormalFirstSendM2::new(lane,[6;16],false,MonoNs(0)).unwrap();
        // Native M2 ledger REAL capacity error with a bounded 1-PN test
        // fixture; first source is confirmed M4, second cannot be tracked.
        m.state=MatureFirstSend::new(m.route,MaturityConfig{max_live_data:1},MonoNs(0)).unwrap();
        let copied=TxTurnCompletion{copied:1,..Default::default()};
        m.on_real_kernel_turn(&[(RecordPn(7),1000)],copied,MonoNs(100));
        m.on_real_kernel_turn(&[(RecordPn(8),1000)],copied,MonoNs(200));
        m.poll(MonoNs(2_000_000_300));
        assert_eq!(m.capacity_last_total,1);
        assert_eq!(m.capacity_last_change.map(|at|at.0),Some(200));
        assert!(!m.has_verified_fixed_m2_witness(MonoNs(15_900_000_000)));
        // Mature the old resident source at its real long deadline so a
        // NEW same-generation first source can safely enter M2 capacity.
        m.poll(MonoNs(8_000_000_300));
        m.on_real_kernel_turn(&[(RecordPn(9),1000)],copied,MonoNs(8_100_000_000));
        let mut bitmap=[0u8;32];bitmap[1]=2;
        m.on_original_authenticated_reverse(AuthenticatedNormalKind1{
            reverse_record_pn:4,receipt:wbd_codec::Receipt{
                largest_data_pn:9,ack_delay_us:0,report_seq:1,
                pages:vec![wbd_codec::ReceiptPage{base_pn:0,bitmap}],
            },
        },MonoNs(8_200_000_000)).unwrap();
        m.poll(MonoNs(10_100_000_200));
        assert_eq!(m.capacity_last_total,1); // never erase original loss
        assert!(m.positive_2s>m.capacity_positive_at_change);
        assert!(m.authenticated_reverse_reports>m.capacity_reverse_at_change);
        // Capacity increase is stamped at original M4 firstsend failure
        // MonoNs(200), not later at its first 2s maturity poll.
        assert!(!m.has_verified_fixed_m2_witness(MonoNs(16_000_000_100)));
        assert!(m.has_verified_fixed_m2_witness(MonoNs(16_000_000_300)));
        m.capacity_ever_reset=true;
        assert!(!m.has_verified_fixed_m2_witness(MonoNs(60_000_000_000)));
        m.capacity_ever_reset=false;
        m.capacity_last_total=u64::MAX;
        assert!(!m.has_verified_fixed_m2_witness(MonoNs(60_000_000_000)));
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64")))]
    #[test]
    fn m0_original_repair_block_reason_classifier_is_stable(){
        use wbd_recovery::{BudgetError as B,GlobalRepairError as G};
        assert_eq!(original_repair_reserve_block_reason(G::Local(B::BurstPaced)),
            OriginalRepairBlockReason::Burst);
        assert_eq!(original_repair_reserve_block_reason(G::Local(B::QuotaExhausted)),
            OriginalRepairBlockReason::Quota);
        assert_eq!(original_repair_reserve_block_reason(G::Local(B::NoCapacity)),
            OriginalRepairBlockReason::Capacity);
        assert_eq!(original_repair_reserve_block_reason(G::PendingCapacity),
            OriginalRepairBlockReason::Capacity);
        assert_eq!(original_repair_reserve_block_reason(G::GlobalCap),
            OriginalRepairBlockReason::Capacity);
        assert_eq!(original_repair_reserve_block_reason(G::StaleCandidate),
            OriginalRepairBlockReason::Stale);
        assert_eq!(original_repair_reserve_block_reason(G::StaleGrant),
            OriginalRepairBlockReason::Stale);
        assert_eq!(original_repair_reserve_block_reason(G::Local(B::InvalidFrame)),
            OriginalRepairBlockReason::LocalOther);
        assert_eq!(original_repair_reserve_block_reason(G::WrongReceiptScope),
            OriginalRepairBlockReason::GlobalOther);
    }
    #[test]
    fn ready_only_batch_0_1_32_33_and_failure_do_not_wait(){
        use std::cell::Cell;
        let stop=AtomicBool::new(false);
        let count=Cell::new(0usize);
        let polls=Cell::new(0usize);
        // First packet never has to poll a second time. A solitary ready
        // packet terminates immediately at the nonblocking next probe.
        let n=ready_only_slice(&stop,||{polls.set(polls.get()+1);false},
            ||{count.set(count.get()+1);true},||true);
        assert_eq!((n,count.get(),polls.get()),(1,1,1));
        for offered in [1usize,32,33] {
            let complete=Cell::new(0usize);
            let n=ready_only_slice(&stop,
                ||complete.get()<offered,
                ||{complete.set(complete.get()+1);true},
                ||true);
            assert_eq!(n,offered.min(32));
            assert_eq!(complete.get(),offered.min(32));
        }
        let complete=Cell::new(0usize);
        let n=ready_only_slice(&stop,||true,||{
            complete.set(complete.get()+1);
            complete.get()!=3
        },||true);
        assert_eq!((n,complete.get()),(3,3)); // error ends burst
        let n=ready_only_slice(&stop,||true,||true,||false);
        assert_eq!(n,8); // budget is checked once per eight packets
        stop.store(true,Ordering::Release);
        let n=ready_only_slice(&stop,||panic!("unexpected poll"),
            ||panic!("unexpected packet"),||true);
        assert_eq!(n,0);
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn r1_m0_live_authenticated_seq32_anchor_wrap_and_untrusted_no_advance(){
        // Same helper and wbd-platform::extend_seq32 used by background_raw_once:
        // Go bootstrap is near wrap and each accepted original LINK frame
        // advances the trusted reference without a real 2GiB allocation.
        let initial=0xffff_ff00u64;
        let first=extend_seq32(initial,0xffff_ff00).unwrap();
        let crossed=authenticated_rx_anchor(initial,first,0x200,1).unwrap();
        assert_eq!(crossed,0x1_0000_0100);
        assert_eq!(extend_seq32(crossed,0x100),Ok(crossed));
        let next=extend_seq32(crossed,0x100).unwrap();
        let ahead=authenticated_rx_anchor(crossed,next,0x180,1).unwrap();
        assert_eq!(ahead,0x1_0000_0280);
        // These exact same apparent seq32 bits must remain high-generation
        // candidates even after advancing >half-space beyond the old Go base.
        let far=0x1_8000_1000u64;
        assert!(far-initial>0x8000_0000);
        assert_ne!(extend_seq32(initial,far as u32),Ok(far));
        assert_eq!(extend_seq32(far,far as u32),Ok(far));
        // Untrusted and replay packets cannot poison the owner anchor.
        assert_eq!(authenticated_rx_anchor(ahead,far,512,0),Some(ahead));
        assert_eq!(authenticated_rx_anchor(ahead,far,512,2),Some(ahead));
        assert_eq!(authenticated_rx_anchor(ahead,ahead-128,64,1),Some(ahead));
        assert_eq!(authenticated_rx_anchor(ahead,u64::MAX,2,1),None);
        assert_eq!(extend_seq32(0,0x8000_0000),
            Err(wbd_platform::rx_ipv4_tcp::SeqExtendError::HalfSpaceAmbiguous));
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_link_65k_original_owner_cross_turn_48_fragment_gate_and_no_hol(){
        use wbd_codec::link_reassembly::{
            ReassemblyTable,ReassemblyScope,LinkDirection,LinkDelivery
        };
        // Maximum allowed inner logical LINK datagram, not a spoofed
        // shortened test record. Original M3 LINK20 uses 1400B budget.
        let original=(0..65_535usize)
            .map(|i|((i*19+7)%251) as u8).collect::<Vec<_>>();
        let scope=|id|ReassemblyScope{
            tunnel_epoch:81,direction:LinkDirection::ServerToClient,
            packet_id_ext:id
        };
        let mut producer=LinkPacketPlan::new(
            &original,1400,LinkMode::FixedOff,41
        ).expect("legally bounded original LINK message");
        assert_eq!(producer.total_frames(),48);
        let mut m3=ReassemblyTable::new(1400,1400,LinkMode::FixedOff)
            .expect("original bounded M3 reassembly table");
        for turn in 0u64..48{
            let wire=producer.issue_next(1400).unwrap()
                .expect("exactly one issued LINK frame per owner turn");
            assert!(wire.len()<=1400);
            // Authentication is a REQUIRED call-site precondition. The
            // isolated parser+reassembly here does not counterfeit M3
            // AEAD or claim protected Go TLS original kernel delivery.
            let observation=m3.push_after_record_auth(
                &wire,scope(41),turn*10
            ).unwrap();
            if turn<47{
                assert_eq!(observation,LinkDelivery::Pending);
                assert_eq!(
                    m3.push_after_record_auth(b"small-after-fragment",
                        scope(0),turn*10+1).unwrap(),
                    LinkDelivery::Ordinary(b"small-after-fragment"),
                    "incomplete 65KiB packet must not HOL ordinary DATA"
                );
            }else{
                assert_eq!(
                    observation,LinkDelivery::Reassembled(original.clone())
                );
            }
        }
        assert!(producer.issue_next(1400).unwrap().is_none());
        assert_eq!(m3.state().assemblies,0);

        // Stop/timeout mid-stream: retiring an incomplete 65KiB frame
        // scope must not replay a late tail or stop small complete data.
        let mut abandoned=LinkPacketPlan::new(
            &original,1400,LinkMode::FixedOff,42
        ).unwrap();
        for turn in 0u64..12{
            let frame=abandoned.issue_next(1400).unwrap().unwrap();
            assert_eq!(m3.push_after_record_auth(
                &frame,scope(42),1000+turn*10
            ),Ok(LinkDelivery::Pending));
        }
        assert_eq!(m3.state().assemblies,1);
        m3.expire(6200);
        assert_eq!(m3.state().assemblies,0);
        assert_eq!(
            m3.push_after_record_auth(
                &abandoned.issue_next(1400).unwrap().unwrap(),
                scope(42),6201
            ),
            Ok(LinkDelivery::Discarded)
        );
        assert_eq!(
            m3.push_after_record_auth(b"independent",scope(0),6202),
            Ok(LinkDelivery::Ordinary(b"independent"))
        );

        // Actual ORIGINAL M0 sending materializer is still capped by
        // one 32-entry owner turn. 48 > 32 MUST fail before any slab
        // acquisition, PN seal, M4 syscall or packet half-admission.
        // This is a detected PRE-PRODUCT BLOCKER, not a full 65KiB PASS.
        let mut owner=Arena::new(244,32,2048,32,96_000).unwrap();
        assert_eq!(
            stage_bounded_original_link(
                &mut owner,&original,1400,43,32
            ).err(),Some(FULL)
        );
        owner.drain_returns();
        assert_eq!(owner.report().loaned,0);
        let healthy=vec![0x4a;700];
        let one=stage_bounded_original_link(
            &mut owner,&healthy,1400,44,32
        ).unwrap();
        assert_eq!(one.len(),1);
        drop(one);
        owner.drain_returns();
        assert_eq!(owner.report().loaned,0);
        println!(
            "M0_LINK_65K_CROSS_TURN_48_CODED_FRAGMENTS_NOHOL_PASS \
             original_owner_32_slot_gate=BLOCKED_FAIL_CLOSED \
             staged_partial=0 loan_leak=0 real_tls_kernel=NOT_RUN"
        );
    }

    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_link_original_m1_arena_two_turn_65k_32_plus_16_stop_mtu_nohol(){
        use wbd_codec::link_reassembly::{
            ReassemblyTable,ReassemblyScope,LinkDirection,LinkDelivery
        };
        let data=(0..65_535usize).map(|i|((i*23+5)%251) as u8)
            .collect::<Vec<_>>();
        let scope=|packet:u64|ReassemblyScope{
            tunnel_epoch:91,direction:LinkDirection::ServerToClient,
            packet_id_ext:packet
        };
        let mut original_m1=Arena::new(410,32,2048,32,128_000).unwrap();
        let mut plan=LinkPacketPlan::new(
            &data,1400,LinkMode::FixedOff,91
        ).unwrap();
        let mut original_m3=ReassemblyTable::new(
            1400,1400,LinkMode::FixedOff
        ).unwrap();
        assert_eq!(plan.total_frames(),48);
        for (turn,expected) in [(0usize,32usize),(1,16)]{
            let staged=stage_next_original_link_turn(
                &mut original_m1,&mut plan,1400,32
            ).unwrap();
            assert_eq!(staged.len(),expected);
            for (idx,(mut loan,len)) in staged.into_iter().enumerate(){
                let frame=&loan.writable()[14..14+len];
                let opened=original_m3.push_after_record_auth(
                    frame,scope(91),(turn*32+idx) as u64
                ).unwrap();
                if turn==1 && idx==15{
                    assert_eq!(opened,LinkDelivery::Reassembled(data.clone()));
                }else{
                    assert_eq!(opened,LinkDelivery::Pending);
                    assert_eq!(
                        original_m3.push_after_record_auth(
                            b"unrelated-small-packet",scope(0),
                            (turn*32+idx) as u64
                        ),
                        Ok(LinkDelivery::Ordinary(b"unrelated-small-packet"))
                    );
                }
            }
            original_m1.drain_returns();
            assert_eq!(original_m1.report().loaned,0);
            assert_eq!(plan.issued(),if turn==0{32}else{48});
        }
        assert!(stage_next_original_link_turn(
            &mut original_m1,&mut plan,1400,32
        ).unwrap().is_empty());
        assert_eq!(original_m3.state().assemblies,0);

        let mut abandoned=LinkPacketPlan::new(
            &data,1400,LinkMode::FixedOff,92
        ).unwrap();
        let prefix=stage_next_original_link_turn(
            &mut original_m1,&mut abandoned,1400,12
        ).unwrap();
        assert_eq!(prefix.len(),12);
        drop(prefix);
        original_m1.drain_returns();
        assert_eq!(original_m1.report().loaned,0);
        assert_eq!(
            stage_next_original_link_turn(
                &mut original_m1,&mut abandoned,1300,32
            ).err(),Some(INVALID)
        );
        assert!(abandoned.is_abandoned());
        assert_eq!(
            stage_next_original_link_turn(
                &mut original_m1,&mut abandoned,1400,32
            ).err(),Some(FULL)
        );
        assert_eq!(original_m1.report().loaned,0);
        let mut healthy=LinkPacketPlan::new(
            b"healthy-following-packet",1400,LinkMode::FixedOff,93
        ).unwrap();
        let loans=stage_next_original_link_turn(
            &mut original_m1,&mut healthy,1400,32
        ).unwrap();
        assert_eq!(loans.len(),1);
        drop(loans);
        original_m1.drain_returns();
        assert_eq!(original_m1.report().loaned,0);
        println!("M0_ORIGINAL_M1_65K_TWO_TURN_LOANS_32_PLUS_16_MTU_STOP_NOHOL_PASS production_tun_worker=WIRING_NOT_PROVEN_BY_THIS_TEST real_kernel=NOT_RUN");
    }


    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_background_owned_jumbo_persists_65k_generation_32_16_nohol_mtu_stop(){
        use wbd_codec::link_reassembly::{
            ReassemblyTable,ReassemblyScope,LinkDirection,LinkDelivery
        };
        let input=(0..65_535usize).map(|i|((i*17+9)%251) as u8)
            .collect::<Vec<_>>();
        let mut owner=Arena::new(715,32,2048,32,128_000).unwrap();
        let mut pending=PendingOriginalJumbo::new(
            input.clone(),715,1400,715,22
        ).unwrap();
        assert_eq!((pending.generation,pending.carrier_stamp),(715,JumboCarrierStamp::Physical(22)));
        assert_eq!(pending.total,48);
        let mut table=ReassemblyTable::new(1400,1400,LinkMode::FixedOff).unwrap();
        let scope=ReassemblyScope{
            tunnel_epoch:715,direction:LinkDirection::ServerToClient,
            packet_id_ext:715,
        };
        for (round,wanted) in [(0usize,32usize),(1,16)]{
            let parts=pending.stage_turn(&mut owner,1400,32).unwrap();
            assert_eq!(parts.len(),wanted);
            for (i,(mut slot,len)) in parts.into_iter().enumerate(){
                let received=table.push_after_record_auth(
                    &slot.writable()[14..14+len],scope,(round*32+i) as u64
                ).unwrap();
                if round==1 && i==15{
                    assert_eq!(received,LinkDelivery::Reassembled(input.clone()));
                }else{
                    assert_eq!(received,LinkDelivery::Pending);
                    assert_eq!(
                        table.push_after_record_auth(
                            b"small-unrelated",ReassemblyScope{
                                tunnel_epoch:715,
                                direction:LinkDirection::ServerToClient,
                                packet_id_ext:716
                            },(round*32+i) as u64
                        ),Ok(LinkDelivery::Ordinary(b"small-unrelated"))
                    );
                }
            }
            owner.drain_returns();
            assert_eq!(owner.report().loaned,0);
            assert_eq!(pending.issued,if round==0{32}else{48});
        }
        assert!(pending.done());
        assert!(pending.stage_turn(&mut owner,1400,32).unwrap().is_empty());
        let mut shrunk=PendingOriginalJumbo::new(input,716,1400,715,22).unwrap();
        let prefix=shrunk.stage_turn(&mut owner,1400,12).unwrap();
        assert_eq!(prefix.len(),12);
        drop(prefix);
        owner.drain_returns();
        assert_eq!(owner.report().loaned,0);
        assert_eq!(shrunk.stage_turn(&mut owner,1300,32).err(),Some(INVALID));
        // A failed/uncertain kernel turn or Stop drops the generation-bound
        // source, not an alternate-stride tail with the same packet ID.
        let mut active=Some(shrunk);
        active.take();
        assert!(active.is_none());
        assert_eq!(owner.report().loaned,0);
        println!("M0_BACKGROUND_OWNED_JUMBO_65K_32_PLUS_16_MTU_STOP_NOHOL_NATIVE_PASS real_tun_tls_m4_kernel=NOT_RUN");
    }

    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[cfg(all(feature="virtual_lan_m4_experiment",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_os="android")))]
    #[test]
    fn h3441_jumbo_physical_and_virtual_stamp_distinct(){
        assert_ne!(JumboCarrierStamp::Physical(22),JumboCarrierStamp::Virtual(22));
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_pending_jumbo_midflight_scope_stop_prefix_matrix(){
        use wbd_platform::linux_batch::{KernelSendReport,KernelSendSignal as S};
        use wbd_platform::{TxBatchOutcome,TxError};
        let payload=(0..65_535usize).map(|i|(i%251) as u8)
            .collect::<Vec<_>>();
        let mut arena=Arena::new(811,32,2048,32,128_000).unwrap();
        let mut tested=0usize;
        // Each independent source has one real original M1 slab turn issued
        // and then a typed original M4 completion outcome. This tests
        // deterministic owner retirement, not a synthetic network PASS.
        for prefix in 0..=32usize{
            for uncertain in [false,true]{
                if prefix==32 && uncertain{continue}
                let mut plan=PendingOriginalJumbo::new(
                    payload.clone(),811+tested as u32,1400,811,27
                ).unwrap();
                assert_eq!(plan.total,48);
                assert!(plan.valid_for(811,27,1400));
                // Changing either direction of frame MTU, generation or
                // route revision MUST never resume the same packet ID.
                assert!(!plan.valid_for(811,27,1399));
                assert!(!plan.valid_for(811,27,1401));
                assert!(!plan.valid_for(812,27,1400));
                assert!(!plan.valid_for(811,28,1400));
                let parts=plan.stage_turn(&mut arena,1400,32).unwrap();
                assert_eq!((parts.len(),plan.issued),(32,32));
                drop(parts);
                arena.drain_returns();
                assert_eq!(arena.report().loaned,0);
                // The only all-copied leg can continue; all partial,
                // uncertain, EAGAIN, and Stop legs permanently retire.
                let report=KernelSendReport{
                    outcome:TxBatchOutcome{
                        accepted_prefix:prefix,
                        uncertain_index:uncertain.then_some(prefix),
                        error:if prefix==32{None}else if uncertain{
                            Some(TxError::IoUncertain)
                        }else{Some(TxError::WouldBlock)},
                    },
                    signal:if prefix==32{S::None}else if uncertain{
                        S::AmbiguousCompletion
                    }else{S::Backpressure},
                };
                let result=classify_tx_turn(Some(&report),32,false);
                assert_eq!(result.copied,prefix as u32);
                assert_eq!(result.uncertain,u32::from(uncertain));
                assert_eq!(result.copied+result.uncertain+
                    result.definitely_unsent,32);
                assert_eq!(plan.retire_after_turn(result,false),prefix!=32);
                assert!(plan.retire_after_turn(result,true));
                // No same-ID late tail after Stop or any uncertain prefix.
                let mut active=Some(plan);
                if active.as_ref().unwrap().retire_after_turn(result,true){
                    active.take();
                }
                assert!(active.is_none());
                assert_eq!(arena.report().loaned,0);
                tested+=1;
            }
        }
        let mut accepted=PendingOriginalJumbo::new(
            payload,999,1400,811,27
        ).unwrap();
        drop(accepted.stage_turn(&mut arena,1400,32).unwrap());
        arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
        let full=classify_tx_turn(Some(&KernelSendReport{
            outcome:TxBatchOutcome::copied_all(32),signal:S::None
        }),32,false);
        assert!(!accepted.retire_after_turn(full,false));
        assert_eq!(accepted.stage_turn(&mut arena,1400,32).unwrap().len(),16);
        arena.drain_returns();
        assert_eq!(arena.report().loaned,0);
        assert!(accepted.done());
        assert!(accepted.retire_after_turn(full,false));
        assert_eq!(tested,65);
        println!("M0_ORIGINAL_JUMBO_MIDFLIGHT_PREFIX_SCOPE_STOP_MATRIX_PASS tested=65 generation=1 mtu_plus_minus=1 route_revision=1 loans=0 real_kernel=NOT_RUN");
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_link_materialization_never_admits_half_packet_on_arena_failure(){
        // Actual M1 unique loans + original M3 LINK20 planner. A synthetic
        // 1500B logical input needs THREE fixed-600B framed slabs.
        let original=(0..1500usize).map(|i|(i%251) as u8).collect::<Vec<_>>();
        let mut small=Arena::new(141,2,2048,2,16_000).unwrap();
        assert_eq!(stage_bounded_original_link(
            &mut small,&original,600,41,32).err(),Some(FULL));
        // Both preallocated loans were returned; zero actual owner seals or
        // AEAD packet-number commits could have occurred.
        small.drain_returns();
        assert_eq!(small.report().loaned,0);
        assert_eq!(stage_bounded_original_link(
            &mut small,&original,600,41,2).err(),Some(FULL));
        small.drain_returns();
        assert_eq!(small.report().loaned,0);

        let mut full=Arena::new(142,4,2048,4,32_000).unwrap();
        let staged=stage_bounded_original_link(
            &mut full,&original,600,41,3).unwrap();
        assert_eq!(staged.len(),3);
        assert_eq!(full.report().loaned,3);
        let parts=staged.iter().map(|(slot,n)|slot.origin()).collect::<Vec<_>>();
        assert_eq!(parts.len(),3);
        let mut table=Vec::new();
        for (mut slot,n) in staged{
            let bytes=slot.writable()[14..14+n].to_vec();
            assert!(matches!(
                wbd_codec::link_fec_wire::inspect_link(
                    &bytes,600,LinkMode::FixedOff
                ),
                Ok(wbd_codec::link_fec_wire::LinkView::Fragment(_))
            ));
            table.push(bytes);
        }
        assert_eq!(table.len(),3);
        for (index,wire) in table.iter().enumerate(){
            let wbd_codec::link_fec_wire::LinkView::Fragment(frag)=
                wbd_codec::link_fec_wire::inspect_link(
                    wire,600,LinkMode::FixedOff
                ).unwrap() else{panic!("not a LINK fragment")};
            assert_eq!(usize::from(frag.index),index);
            assert_eq!(usize::from(frag.count),3);
            assert_eq!(frag.packet_id,41);
        }
        full.drain_returns();
        assert_eq!(full.report().loaned,0);
        assert_eq!(stage_bounded_original_link(
            &mut full,&original,600,0,3).err(),Some(INVALID));
        assert_eq!(stage_bounded_original_link(
            &mut full,&original,20,41,3).err(),Some(INVALID));
        assert_eq!(full.report().loaned,0);
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn r1_m0_original_data_return_budget_yields_at_64_128_33(){
        // Exactly the M1 owner slab and ReturnPath used in authenticated
        // real Linux data, not a synthetic stand-in or another lock.
        let mut arena=Arena::new(31,128,256,32,256_000).unwrap();
        let loans=(0..128).map(|_|arena.allocate().unwrap()).collect::<Vec<_>>();
        drop(loans); // mpsc(32) + bounded fallback; 128 real unique loans.
        assert_eq!(drain_data_turn_returns(&mut arena),64);
        assert_eq!(drain_data_turn_returns(&mut arena),64);
        assert_eq!(drain_data_turn_returns(&mut arena),0);
        assert_eq!(arena.report().loaned,0);
        let loans=(0..33).map(|_|arena.allocate().unwrap()).collect::<Vec<_>>();
        drop(loans);
        assert_eq!(drain_data_turn_returns(&mut arena),33);
        assert_eq!(drain_data_turn_returns(&mut arena),0);
        assert_eq!(arena.report().loaned,0);
        // Control / Stop still uses the full drain and retirement fence.
        let stopped=arena.stop();
        assert_eq!(stopped.loaned,0);
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_route_refresh_rearms_real_m4_only_after_change_or_invalidation(){
        assert!(!raw_driver_reopen_on_route_change(false,0,65536,65536));
        assert!(!raw_driver_reopen_on_route_change(true,3,65536,65536));
        assert!(!raw_driver_reopen_on_route_change(false,3,1500,65536));
        assert!(raw_driver_reopen_on_route_change(false,3,65536,65536));
        assert!(raw_driver_reopen_on_route_change(false,3,65536,1500));
        assert!(!raw_driver_reopen_on_route_change(false,3,65536,0));
    }
    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_tx_turn_completion_preserves_prefix_tail_and_typed_path(){
        use wbd_platform::linux_batch::{KernelSendSignal as S,KernelSendReport};
        use wbd_platform::{TxBatchOutcome,TxError};
        let full=KernelSendReport{outcome:TxBatchOutcome::copied_all(32),signal:S::None};
        assert_eq!(classify_tx_turn(Some(&full),32,false),
            TxTurnCompletion{copied:32,..Default::default()});
        assert_eq!(classify_tx_turn(Some(&KernelSendReport{outcome:TxBatchOutcome::copied_all(0),signal:S::None}),0,false),
            TxTurnCompletion::default());
        let examples=[
            (1,0,None,S::Backpressure,0,1,0,true,false),
            (32,5,None,S::PartialErrnoUnavailable,5,27,0,false,false),
            (33,32,None,S::Backpressure,32,1,0,true,false),
            (32,5,Some(5),S::AmbiguousCompletion,5,26,1,false,false),
            (32,7,None,S::MtuExceeded,7,25,0,false,true),
            (32,0,None,S::PreflightRejected,0,32,0,false,false),
            (32,0,None,S::DeviceUnavailable,0,32,0,false,true),
            (32,0,None,S::RouteUnavailable,0,32,0,false,true),
            (32,0,None,S::Stopping,0,32,0,false,false),
        ];
        for (total,prefix,unknown,signal,copied,dropped,uncertain,backpressure,invalidate) in examples {
            let report=KernelSendReport{
                outcome:TxBatchOutcome{accepted_prefix:prefix,
                    uncertain_index:unknown,error:Some(if unknown.is_some(){
                        TxError::IoUncertain
                    }else if backpressure{TxError::WouldBlock}else{TxError::IoFailed})},
                signal
            };
            let done=classify_tx_turn(Some(&report),total,false);
            assert_eq!((done.copied,done.definitely_unsent,done.uncertain,
                done.backpressure,done.invalidate_route),
                (copied,dropped,uncertain,backpressure,invalidate));
            assert!(done.failed);
            assert_eq!(done.copied+done.definitely_unsent+done.uncertain,total as u32);
        }
        assert!(classify_tx_turn(Some(&full),32,true).failed);
    }
    #[cfg(all(feature="m0_fec2_owner_probe",any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_fec2_original_m4_m2_batch_0_32_unknown_prefix_never_refunds(){
        use wbd_platform::linux_batch::{KernelSendReport,KernelSendSignal as S};
        use wbd_platform::{TxBatchOutcome,TxError};
        // Exhaust every legitimate size, accepted prefix, no-uncertain
        // and unknown-at-first-nonaccepted variations. NotSent is NEVER
        // derived merely from a native kernel return or elapsed timeout.
        let mut checked=0usize;
        for total in 0..=32{
            for copied in 0..=total{
                for unknown in [None,(copied<total).then_some(copied)]{
                    let report=KernelSendReport{
                        outcome:TxBatchOutcome{
                            accepted_prefix:copied,uncertain_index:unknown,
                            error:if copied==total&&unknown.is_none(){None}
                                  else{Some(TxError::IoUncertain)},
                        },
                        signal:if unknown.is_some(){S::Interrupted}
                               else if copied<total{S::PartialErrnoUnavailable}
                               else{S::None},
                    };
                    let obs=m0_fec2_observe_native_m4_repair_prefix(
                        &report,total
                    ).expect("all 0..32 typed M4 prefix shapes legal");
                    // The observer does not publish private M2 fields.
                    // Its Debug output must carry explicitly Unproven,
                    // never a fabricated ProvenNotAttempted refund.
                    let desc=format!("{obs:?}");
                    assert!(desc.contains("Unproven"));
                    assert!(!desc.contains("ProvenNotAttempted"));
                    checked+=1;
                }
            }
            for copied in [total+1,33,usize::MAX]{
                let report=KernelSendReport{
                    outcome:TxBatchOutcome{accepted_prefix:copied,
                        uncertain_index:None,error:Some(TxError::IoUncertain)},
                    signal:S::AmbiguousCompletion,
                };
                assert!(m0_fec2_observe_native_m4_repair_prefix(
                    &report,total
                ).is_err(),"out-of-range must fail BEFORE global debit");
            }
        }
        for (signal,err,unknown) in [
            (S::Backpressure,TxError::WouldBlock,None),
            (S::Interrupted,TxError::IoUncertain,Some(0)),
            (S::AmbiguousCompletion,TxError::IoUncertain,Some(0)),
            (S::PreflightRejected,TxError::IoFailed,None),
            (S::Stopping,TxError::Stopping,None),
            (S::MtuExceeded,TxError::IoFailed,None),
            (S::DeviceUnavailable,TxError::IoFailed,None),
            (S::RouteUnavailable,TxError::IoFailed,None),
        ]{
            let report=KernelSendReport{
                outcome:TxBatchOutcome{
                    accepted_prefix:0,uncertain_index:unknown,error:Some(err)
                },signal,
            };
            let observed=m0_fec2_observe_native_m4_repair_prefix(
                &report,32
            ).expect("typed conservative no-refund classification");
            let desc=format!("{observed:?}");
            assert!(desc.contains("Unproven"));
            assert!(!desc.contains("ProvenNotAttempted"));
        }
        let malformed=KernelSendReport{
            outcome:TxBatchOutcome{
                accepted_prefix:1,uncertain_index:Some(0),
                error:Some(TxError::IoUncertain)
            },signal:S::AmbiguousCompletion,
        };
        assert!(m0_fec2_observe_native_m4_repair_prefix(
            &malformed,32
        ).is_err());
        assert!(m0_fec2_observe_native_m4_repair_prefix(
            &KernelSendReport{
                outcome:TxBatchOutcome::copied_all(33),signal:S::None
            },33
        ).is_err());
        assert!(checked>=1000);
        println!("M0_FEC2_NATIVE_M4_M2_PREFIX_0_32_UNPROVEN_FAIL_CLOSED_PASS shapes={checked}");
    }

    #[cfg(all(any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_raw_original_owner_kernel_prefix_and_uncertain_never_conflate(){
        use wbd_platform::linux_batch::{KernelSendSignal,KernelSendReport};
        use wbd_platform::{TxBatchOutcome,TxError};
        let full=KernelSendReport{
            outcome:TxBatchOutcome::copied_all(1),
            signal:KernelSendSignal::None,
        };
        assert!(raw_one_packet_copied(&full));
        for (outcome,signal) in [
            (TxBatchOutcome{accepted_prefix:0,uncertain_index:None,
                error:Some(TxError::WouldBlock)},KernelSendSignal::Backpressure),
            (TxBatchOutcome{accepted_prefix:0,uncertain_index:None,
                error:Some(TxError::IoFailed)},KernelSendSignal::MtuExceeded),
            (TxBatchOutcome{accepted_prefix:0,uncertain_index:None,
                error:Some(TxError::IoFailed)},KernelSendSignal::DeviceUnavailable),
            (TxBatchOutcome{accepted_prefix:0,uncertain_index:Some(0),
                error:Some(TxError::IoUncertain)},KernelSendSignal::AmbiguousCompletion),
            (TxBatchOutcome{accepted_prefix:1,uncertain_index:None,
                error:Some(TxError::WouldBlock)},KernelSendSignal::None),
        ]{
            assert!(!raw_one_packet_copied(&KernelSendReport{outcome,signal}));
        }
    }
    #[cfg(all(feature="fec2_product_record",any(target_os="linux",target_os="android"),
        any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
    #[test]
    fn m0_public_fixed_maximum_all_20_rows_supported(){
        assert_eq!(wbd_codec::fec_v2::MAX_R,20);
        for row in 0..20u8{
            assert!(original_public_fixed_row_allowed(row),"maximum parity row {row}");
        }
        assert!(!original_public_fixed_row_allowed(20));
        assert!(!original_public_fixed_row_allowed(u8::MAX));
    }
    #[test]
    fn m0_plan028_original_go_tls_native_m4_early_64_records_capacity_contract(){
        // Go StageTransition.MaxTransitionRecords=64 and this Rust C ABI
        // stage() must agree with the actual Prepared owner reservation.
        // 65th DATA is dropped by Go without ACK, not passed to stage().
        assert_eq!(ORIGINAL_PROTECTED_EARLY_RECORDS,64);
        assert_eq!(MAX_EARLY,64);
        let wire=1420usize;
        assert_eq!(wire.saturating_mul(MAX_EARLY as usize),90_880);
        // Only actual occupied bytes are bounded; sparse records retain
        // their true serial position even when the prefix was lost.
        let boundary=u32::MAX-1024;
        for delta in [0u32,1400,90_880,400_000,1_000_000] {
            assert_eq!(original_early_record_offset(boundary,boundary.wrapping_add(delta)),
                Some(u64::from(boundary)+u64::from(delta)));
        }
        assert_eq!(original_early_record_offset(boundary,boundary.wrapping_sub(1)),None);
        assert_eq!(original_early_record_offset(boundary,boundary.wrapping_add(0x80000000)),None);
        println!("M0_PLAN028_ORIGINAL_TLS_EARLY_M4_64_GO_RUST_CONTRACT_PASS");
    }
    #[test]
    fn m0_embedded_go_private_control_rejects_unknown_and_null(){
        assert_eq!(unsafe{wbd_m0_embedded_go_prepare(
            std::ptr::null(),COLD_V4_LEN,std::ptr::null(),HANDOFF_V1_LEN,
            std::ptr::null_mut())},INVALID);
        assert_eq!(stage(0x5742,1,&[1]),UNKNOWN);
        assert_eq!(commit(0x5742,0,0,3),UNKNOWN);
        assert_eq!(stop(0x5742),UNKNOWN);
        assert_eq!(release(0x5742),UNKNOWN);
    }
}
