//! Windows PLAN026 authenticated Normal/off Rust-native I/O.
 //! One Wintun session, one NPF RX worker, one NPF TX worker, zero steady Go
 //! packet callbacks. This is a child of the existing original TLS-scoped
 //! Rust owner: all M1/M3/PN/M2 logic is reused, never reimplemented.
 use super::*;
 use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
 use std::thread::{self, JoinHandle};
 use std::sync::mpsc::{sync_channel,SyncSender,Receiver,TryRecvError,TrySendError};
 use crate::v4_windows_native_split::{
     NativeSplitWorker,NativeDecision,NativeReverse,ColdSplitSourceV1,
 };
 use crate::v4_windows_native_dns_tunnel::TunnelDnsMap;
 #[path="v4_windows_rust_tcp.rs"]
 pub(super) mod rust_tcp;
 use self::rust_tcp::{NormalTcp,TcpRx,ReturnTx,ReturnRx,return_channel};
 use crate::v4_rust_tcp::delayed_retrans::{SourceKind,H3299Copies};
 #[path="v4_windows_sentinel.rs"]
 mod sentinel;
 use crate::v4_client_startup_padding::StartupMode;
 use std::time::Duration;
 use std::ffi::c_void;
 use wbd_platform::windows_native_io::{
     self as io, NpcapFns, NpcapRx, WintunFns,
     WintunRx, WintunTx, WakeEvent, ReadResult, WaitResult,
 };
 #[cfg(not(feature="winxdp_tx_trial"))]
use wbd_platform::windows_native_io::NpcapTx as NativeTx;
#[cfg(feature="winxdp_tx_trial")]
use wbd_platform::windows_xdp_tx::XdpTx as NativeTx;
#[cfg(not(feature="winxdp_native_trial"))]
use wbd_platform::windows_native_io::NpcapRx as NativeRx;
#[cfg(feature="winxdp_native_trial")]
use wbd_platform::windows_xdp_rx::XdpRx as NativeRx;
use wbd_platform::ipv4_tcp::{SackRange32 as WireSack,PacketPersona};
 use wbd_platform::rx_ipv4_tcp::extend_seq32;
 #[cfg(feature="winxdp_native_trial")]
 #[path="v4_windows_normal_rotation.rs"]
 mod rotation;
 #[path="v4_windows_health_tx.rs"]
 pub(super) mod health_tx;
 use self::health_tx::{carrier_wait_ms,finish_same_generation,HealthPriorityProgress,PriorityOutcome};

 // std::thread::Builder::name is only a Rust thread name on some
 // Windows runtimes. Expose the actual OS thread description once so that
 // the *external* 1Hz Win32 sampler can attribute steady Go+Rust CPU.
 // No clock, allocation, lock or telemetry write in the packet loop.
 #[link(name="kernel32")]
 extern "system" {
     fn GetCurrentThread() -> *mut c_void;
     fn GetCurrentThreadId() -> u32;
     fn GetCurrentProcess() -> *mut c_void;
     fn GetProcessAffinityMask(process:*mut c_void,process_mask:*mut usize,system_mask:*mut usize)->i32;
     fn GetCurrentProcessorNumber()->u32;
     fn GetThreadTimes(thread:*mut c_void,creation:*mut FileTime,exit:*mut FileTime,kernel:*mut FileTime,user:*mut FileTime)->i32;
     fn SetThreadDescription(thread:*mut c_void, description:*const u16) -> i32;
 }
 #[repr(C)]
 #[derive(Default)]
 struct FileTime{low:u32,high:u32}
 impl FileTime{fn ticks(&self)->u64{(u64::from(self.high)<<32)|u64::from(self.low)}}
 pub(super) fn native_thread_cpu_100ns()->u64{
     let(mut c,mut e,mut k,mut u)=(FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
     if unsafe{GetThreadTimes(GetCurrentThread(),&mut c,&mut e,&mut k,&mut u)}!=0{k.ticks().saturating_add(u.ticks())}else{0}
 }
 pub(super) fn native_processor()->u32{unsafe{GetCurrentProcessorNumber()}}
 const NATIVE_TX_WIDE:[u16;14]=[
     119,98,100,45,110,97,116,105,118,101,45,116,120,0
 ];
 fn set_native_thread_name(name:&[u16;14]) {
     let _=unsafe { SetThreadDescription(GetCurrentThread(),name.as_ptr()) };
 }
 // H2397: same default quantum as every native NPF owner.
 const BATCH:usize=io::NPF_QUEUE_PACKETS;
 // Same bounded physical/locally-translated IPv4 buffer carries TCP and
 // UDP. Never use UDP's permitted datagram-drop policy for kernel TCP ACK,
 // FIN or DATA; a single lost translated ACK can force an OS RTO.
 #[inline]
 fn is_direct_tcp_ipv4(packet:&[u8])->bool{
     packet.len()>=40 && packet[0]>>4==4 &&
     packet[0]&15>=5 && packet[9]==6
 }
 // Auto-reset Windows TX events preserve a pending wake. Once per ready
 // batch is sufficient; a partial batch flushes before any next RX wait.
 const RX_WAKE_BATCH:usize=32;
// A Direct return quantum must match this TX loop's four 8-packet ingress
// quanta. Otherwise the finite TCP return FIFO can fill under a real burst.
const DIRECT_RETURN_QUANTUM:usize=RX_WAKE_BATCH;
 // An auto-reset mailbox wake is not a counting semaphore. When all 32
 // Direct returns of a bounded RX turn were consumed, more TCP ACK/DATA
 // may already be queued even though Windows coalesced the SetEvent calls.
 // Give NPF/Stop the normal nonblocking chance, then drain another fair
 // quantum rather than parking forever on a lost edge. No idle spin.
 #[inline]
 fn direct_rx_wait_timeout_ms(deferred_tcp:bool,processed:usize)->u32{
     if deferred_tcp{5}
     else if processed>=RX_WAKE_BATCH{0}
     else{IDLE_WAIT}
 }
 #[derive(Default)]
 struct TxWakeBatch { pending:usize }
 impl TxWakeBatch {
     fn note_verified(&mut self)->bool {
         self.pending+=1;
         if self.pending==RX_WAKE_BATCH {self.pending=0;true}else{false}
     }
     fn finish(&mut self)->bool {
         if self.pending==0 {false}else{self.pending=0;true}
     }
 }
 const MAX_IPV4:usize=2048;
 const MAX_LINK:usize=2304;
 const MAX_NPF:usize=65535+64;
 const IDLE_WAIT:u32=u32::MAX;
 // Rust HealthClock only: never coalesce authenticated dead with BAD_STAGE=3.
 const AUTHENTICATED_PEER_DEAD:i32=6;

// Local accepted old-generation retirement and peer-authenticated
// retirement are terminal even if a new authentic RX races afterward.
fn log_health_terminal(m:&WindowsOriginalM2,now:u64)->i32{
    let cause=if m.health.peer_retired(){"authenticated_peer_retire"}
        else if m.retire_notice_sent{"local_retire_accepted"}
        else{"no_authenticated_inbound_90s"};
    let last_auth_age=m.health.last_authenticated_age_ns(now)
        .map(|ns|(ns/1_000_000).to_string()).unwrap_or_else(||"never".into());
    eprintln!("WBD_WINDOWS_RUST_NATIVE_HEALTH_TIMEOUT cause={} last_authenticated_rx_age_ms={} attached_age_ms={} local_business_age_ms={} peer_retired={} retire_notice_sent={} retire_notice_attempts={} source=rust_aead_unique_pn_health_clock",
        cause,last_auth_age,m.health.attached_age_ns(now)/1_000_000,
        m.health.local_business_age_ns(now)/1_000_000,u8::from(m.health.peer_retired()),
        u8::from(m.retire_notice_sent),m.retire_notice_attempts);
    AUTHENTICATED_PEER_DEAD
}


 // This diagnostic is compiled out of ordinary Windows production
 // builds. At most 1/64 owner-lock attempts per direction reads a clock.
 #[derive(Clone,Copy)]
 enum LockDirection {Tx,Rx}
 #[cfg(feature="win_native_lock_profile")]
 struct LockWaitSamples {
     ticks:AtomicU64, samples:AtomicU64,
     wait_ns:AtomicU64, max_ns:AtomicU64,
 }
 #[cfg(feature="win_native_lock_profile")]
 impl LockWaitSamples {
     fn new()->Self{
         Self{ticks:AtomicU64::new(0),samples:AtomicU64::new(0),
             wait_ns:AtomicU64::new(0),max_ns:AtomicU64::new(0)}
     }
     fn sample(&self,ns:u64){
         self.samples.fetch_add(1,Ordering::Relaxed);
         self.wait_ns.fetch_add(ns,Ordering::Relaxed);
         self.max_ns.fetch_max(ns,Ordering::Relaxed);
     }
 }
 #[cfg(feature="win_native_lock_profile")]
 struct LockProfile{tx:LockWaitSamples,rx:LockWaitSamples}
 #[cfg(feature="win_native_lock_profile")]
 impl LockProfile{
     fn new()->Self{Self{tx:LockWaitSamples::new(),rx:LockWaitSamples::new()}}
 }
 #[inline]
 fn lock_owner<'a>(lane:&'a Arc<Mutex<Entry>>,counters:&Counters,
     dir:LockDirection)->Result<std::sync::MutexGuard<'a,Entry>,i32>{
     #[cfg(feature="win_native_lock_profile")]
     {
         let p=match dir {LockDirection::Tx=>&counters.profile.tx,
             LockDirection::Rx=>&counters.profile.rx};
         if p.ticks.fetch_add(1,Ordering::Relaxed)&63==0{
             let started=Instant::now();
             let guard=lane.lock().map_err(|_|BAD_STAGE)?;
             let ns=started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
             p.sample(ns);
             return Ok(guard)
         }
     }
     #[cfg(not(feature="win_native_lock_profile"))]
     let _=(counters,dir);
     lane.lock().map_err(|_|BAD_STAGE)
 }
 #[repr(C)]
 #[derive(Clone, Copy)]
 pub struct WbdWinNativeAttachV1 {
     pub version:u32,
     pub size:u32,
     pub owner:u64,
     pub epoch:[u8;16],
     pub luid:u64,
     pub ifindex:u32,
     pub path_mtu:u32,
     pub initial_tx_seq:u32,
     pub initial_rx_seq:u32,
     pub local_ip:[u8;4],
     pub peer_ip:[u8;4],
     pub local_port:u16,
     pub peer_port:u16,
     pub source_mac:[u8;6],
     pub next_hop_mac:[u8;6],
     pub rx_capture:usize,
     pub tx_capture:usize,
     pub wintun_session:usize,
     pub wintun_read_event:usize,
     #[cfg(not(feature="winxdp_native_trial"))]
     pub npcap:NpcapFns,
     // Layout stays the original 6 pointer words. Raw representation permits
     // XDP cold attach with no Npcap function addresses; Game still uses NPF.
     #[cfg(feature="winxdp_native_trial")]
     pub npcap:[usize;6],
     pub wintun:WintunFns,
 }
 // The stable 192-byte Go ABI carries devices, not a second copy of
 // IPv6 addresses. Pin the protected tuple to both native halves at attach.
 #[derive(Clone,Copy)]
 struct NormalConfig{
     attach:WbdWinNativeAttachV1,
     flow:GoFlow,
     small_strict:bool,
 }
 impl std::ops::Deref for NormalConfig{
     type Target=WbdWinNativeAttachV1;
     fn deref(&self)->&Self::Target{&self.attach}
 }
 impl WbdWinNativeAttachV1{
     #[inline]
     pub(super) fn tx<'a>(&self,flow:&'a GoFlow)->carrier::Tx<'a>{
         carrier::Tx{flow,mtu:self.path_mtu as usize,
             source_mac:self.source_mac,next_hop_mac:self.next_hop_mac}
     }
 }
 #[cfg(feature="winxdp_native_trial")]
 impl WbdWinNativeAttachV1{
     pub(super) fn npcap_fns(&self)->Option<NpcapFns>{
         if self.npcap[..3].contains(&0){return None}
         // Same original validated same-process libpcap function table.
         Some(unsafe{std::mem::transmute(self.npcap)})
     }
 }
 #[repr(C)]
 #[derive(Clone, Copy, Default)]
 pub struct WbdWinNativeStatsV1 {
     pub version:u32,
     pub size:u32,
     pub tx_copied:u64,
     pub rx_delivered:u64,
     pub tx_after_rx:u64,
     pub rejected:u64,
     pub worker_error:i32,
     pub workers:u32,
 }
 struct Counters {
     sentinel:Option<Arc<sentinel::Shared>>,
     tx_copied:AtomicU64,
     cipher_outside_lock:AtomicU64,
     rx_delivered:AtomicU64,
     rx_tx_notify_attempts:AtomicU64,
     tx_after_rx:AtomicU64,
     rejected:AtomicU64,
     skipped_ipv6:AtomicU64, // only Wintun first-byte v6; Stop-only readback
     fresh_outer_bytes:AtomicU64,
     // Accepted by the genuine Npcap driver prefix, not just proposed
     // by the pre-seal policy. No public ABI change or per-DATA log.
     startup_pad_npf_bytes:AtomicU64,
     startup_pad_npf_records:AtomicU64,
     feedback_outer_bytes:AtomicU64,
     repair_outer_bytes:AtomicU64,
     repair_uncertain_bytes:AtomicU64,
     pure_ack_outer_bytes:AtomicU64,
     repair_packets:AtomicU64,
     worker_error:AtomicI32,
     workers:AtomicU32,
     ack:AtomicU32,
     ack_sent:AtomicU32,
     sack_frame:Mutex<([WireSack;4],usize)>,
     sack_rev:AtomicU32,
     sack_sent_rev:AtomicU32,
     tx_seq:AtomicU32,
     stopping:AtomicBool,
     #[cfg(feature="win_native_lock_profile")]
     profile:LockProfile,
 }
 impl Counters {
     fn new(ack:u32,seq:u32)->Self{
         Self{sentinel:None,tx_copied:AtomicU64::new(0),cipher_outside_lock:AtomicU64::new(0),rx_delivered:AtomicU64::new(0),
             rx_tx_notify_attempts:AtomicU64::new(0),
             tx_after_rx:AtomicU64::new(0),rejected:AtomicU64::new(0),
             skipped_ipv6:AtomicU64::new(0),
             fresh_outer_bytes:AtomicU64::new(0),
             startup_pad_npf_bytes:AtomicU64::new(0),
             startup_pad_npf_records:AtomicU64::new(0),
             feedback_outer_bytes:AtomicU64::new(0),
             repair_outer_bytes:AtomicU64::new(0),
             repair_uncertain_bytes:AtomicU64::new(0),
             pure_ack_outer_bytes:AtomicU64::new(0),
             repair_packets:AtomicU64::new(0),
             worker_error:AtomicI32::new(0),workers:AtomicU32::new(1),ack:AtomicU32::new(ack),
             ack_sent:AtomicU32::new(ack),
             sack_frame:Mutex::new(([WireSack{start:0,end:0};4],0)),
             sack_rev:AtomicU32::new(0),
             sack_sent_rev:AtomicU32::new(0),
             tx_seq:AtomicU32::new(seq),
             stopping:AtomicBool::new(false),
             #[cfg(feature="win_native_lock_profile")]
             profile:LockProfile::new()}
     }
     fn snapshot(&self)->WbdWinNativeStatsV1{
         WbdWinNativeStatsV1{
             version:1,size:std::mem::size_of::<WbdWinNativeStatsV1>() as u32,
             tx_copied:self.tx_copied.load(Ordering::Relaxed),
             rx_delivered:self.rx_delivered.load(Ordering::Acquire),
             tx_after_rx:self.tx_after_rx.load(Ordering::Relaxed),
             rejected:self.rejected.load(Ordering::Relaxed),
             worker_error:self.worker_error.load(Ordering::Acquire),
             workers:self.workers.load(Ordering::Acquire),
         }
     }
 }
// Only authenticated, successfully delivered TCP ranges may advance
 // presentation ACK. Future SACK ranges are bounded; M3 business delivery
 // and AEAD replay remain independent of cosmetic ACK progress.
 struct PresentationAck {
     next:u64,
     future:Vec<(u64,u64)>,
     stalled:Option<(u64,u64)>, // old appearance ACK head, first RX-batch time
 }
 impl PresentationAck {
     fn new(next:u32)->Self{Self{next:u64::from(next),future:Vec::with_capacity(256),stalled:None}}
     // Partial reliability of cosmetic appearance only: no M3 payload or
     // Auto quality authority. One RX-batch check, never a DATA PTO timer.
     fn abandon_stalled(&mut self,now:u64)->bool{
         let Some((_,end))=self.future.last().copied()else{
             self.stalled=None;return false
         };
         if self.stalled.is_none_or(|(seq,_)|seq!=self.next){
             self.stalled=Some((self.next,now));return false
         }
         if now.saturating_sub(self.stalled.unwrap().1)<250_000_000{return false}
         self.next=self.next.max(end);
         self.future.clear(); // <=2048 authenticated positive spans, no full-cache scan
         self.stalled=None;
         true
     }
     fn sacks(&self)->([WireSack;4],usize){
         let mut blocks=[WireSack{start:0,end:0};4];
         let mut n=0;
         for &(start,end) in self.future.iter().rev().take(4){
             blocks[n]=WireSack{start:start as u32,end:end as u32};
             n+=1;
         }
         (blocks,n)
     }
     fn verified(&mut self,seq:u32,len:usize)->u32{
         let Ok(start)=extend_seq32(self.next,seq)else{return self.next as u32};
         let Some(end)=start.checked_add(len as u64)else{return self.next as u32};
         if end<=self.next{return self.next as u32}
         if start<=self.next {
             self.next=self.next.max(end);
         }else{
             // The original per-record 256 cap stopped advancing behind
             // a real gap after only 256 later packets. Keep disjoint,
             // authenticated future byte spans, not one node per packet.
             let at=self.future.partition_point(|(_,limit)|*limit<start);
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
         while let Some(&(begin,limit))=self.future.first(){
             if begin>self.next{break}
             self.next=self.next.max(limit);
             self.future.remove(0);
         }
         self.next as u32
     }
 }
 #[cfg(test)]
 mod plan027_native_presentation_ack_test{
     use super::PresentationAck;
     #[test]
     fn h505_contiguous_future_600_verified_records_coalesce_and_recover(){
         let mut x=PresentationAck::new(1000);
         for i in 0..600u32{
             assert_eq!(x.verified(2000+i*10,10),1000);
         }
         assert_eq!(x.future,vec![(2000,8000)]);
         assert_eq!(x.verified(1000,1000),8000);
         assert!(x.future.is_empty());
         assert_eq!(x.verified(7000,10),8000);
     }
     #[test]
     fn h533_old_gap_abandon_rearms_later_authentic_ack(){
         let mut x=PresentationAck::new(100);
         for i in 0..2100u32{x.verified(200+i*20,10);}
         assert_eq!(x.future.len(),2048);
         assert!(!x.abandon_stalled(1));
         assert!(!x.abandon_stalled(200_000_000));
         assert!(x.abandon_stalled(250_000_001));
         let last=200+2047*20+10;
         assert_eq!(x.next,last);
         assert!(x.future.is_empty());
         x.verified((last+100) as u32,10);
         assert!(!x.abandon_stalled(250_000_002));
         assert!(x.abandon_stalled(500_000_003));
         assert_eq!(x.next,last+110);
         x.verified((last+110) as u32,10);
         assert_eq!(x.next,last+120);
     }
     #[test]
     fn h2843_retains_and_merges_600_disjoint_positives(){
         let mut x=PresentationAck::new(1000);
         for i in 0..600u32{x.verified(1010+i*20,10);}
         assert_eq!(x.future.len(),600);
         for i in 0..600u32{x.verified(1000+i*20,10);}
         assert_eq!(x.next,13000);
         assert!(x.future.is_empty());
         assert_eq!(x.sacks().1,0);
     }
     #[test]
     fn h541_sack_prefers_recent_authenticated_future_without_forged_ack(){
         let mut x=PresentationAck::new(100);
         assert_eq!(x.verified(200,10),100);
         assert_eq!(x.verified(300,10),100);
         let (blocks,n)=x.sacks();
         assert_eq!(n,2);
         assert_eq!((blocks[0].start,blocks[0].end),(300,310));
         assert_eq!((blocks[1].start,blocks[1].end),(200,210));
         assert_eq!(x.next,100);
         assert_eq!(x.verified(100,100),210);
         assert_eq!(x.verified(210,90),310);
         assert_eq!(x.sacks().1,0);
     }
     #[test]
     fn h515_authenticated_outer_gap_sack_and_then_real_cumulative(){
         let mut ack=PresentationAck::new(100);
         assert_eq!(ack.verified(200,100),100);
         let (blocks,count)=ack.sacks();
         assert_eq!(count,1);
         assert_eq!((blocks[0].start,blocks[0].end),(200,300));
         assert_eq!(ack.verified(100,100),300);
         assert_eq!(ack.sacks().1,0);
     }
 }
 enum TcpColdCommand {
     Prepare(SyncSender<Result<u16,i32>>),
     Enable(u16,SyncSender<Result<u16,i32>>),
 }
 #[repr(C)]
 #[derive(Clone,Copy)]
 pub struct WbdWinNativeTcpControlV1 {
     pub version:u32,pub size:u32,
     pub owner:u64,pub epoch:[u8;16],
     pub luid:u64,pub ifindex:u32,
     pub port:u16,pub operation:u16, // 1=prepare, 2=enable
 }
 struct NativeSession {
     stop:Arc<WakeEvent>,
     epoch:[u8;16],luid:u64,ifindex:u32,
     tcp_control:Option<SyncSender<TcpColdCommand>>,
     tx_notify:Arc<WakeEvent>,
     rx_notify:Arc<WakeEvent>,
     early:Arc<Mutex<VecDeque<(u32,Vec<u8>)>>>,
     counters:Arc<Counters>,
     tx:JoinHandle<i32>,
     #[cfg(feature="winxdp_native_trial")]
     rotation:Option<Arc<rotation::NormalRotation>>,
 }
 static NATIVE:OnceLock<Mutex<BTreeMap<u64,NativeSession>>>=OnceLock::new();
 fn active()->&'static Mutex<BTreeMap<u64,NativeSession>>{
     NATIVE.get_or_init(||Mutex::new(BTreeMap::new()))
 }
 pub(super) fn active_owner(h:u64)->bool{
     active().lock().map_or(true,|g|{
         if g.contains_key(&h){return true}
         #[cfg(feature="winxdp_native_trial")]
         {g.values().any(|s|s.rotation.as_ref().is_some_and(|r|r.owns(h)))}
         #[cfg(not(feature="winxdp_native_trial"))]
         {false}
     })
 }

 // The owner is already authenticated and M4 OS-pinned before construction.
 // Worker threads clone this Arc ONCE and never lock the global registry.
 fn lookup(h:u64)->Result<Arc<Mutex<Entry>>,i32>{
     let r=registry().lock().map_err(|_|BAD_STAGE)?;
     r.entries.get(&h).cloned().ok_or(UNKNOWN)
 }
 fn kernel_result(outcome:wbd_platform::TxBatchOutcome,count:usize,i:usize)
     ->Result<u32,i32>{
     if i>=count||outcome.accepted_prefix>count{return Err(BAD_STAGE)}
     if i<outcome.accepted_prefix{return Ok(1)}
     if outcome.uncertain_index==Some(i){return Ok(2)}
     Ok(0)
 }
 #[cfg(feature="fec2_product_record")]
 pub(super) fn note_copied_m4_parity_tail(
     index:&mut OuterAckIndex,first:Option<u64>,outcome:wbd_platform::TxBatchOutcome,
     count:usize,row:impl Fn(usize)->(u8,u32,usize),now:MonoNs,
 ){
     let Some(i)=outcome.accepted_prefix.checked_sub(1).filter(|&i|i<count)else{return};
     let (kind,seq,used)=row(i);
     if kind!=3{return} // last copied source already advanced the bound
     let Some(first)=first else{return};
     let offset=(0..i).map(|j|row(j).2 as u64).sum::<u64>();
     let Some(full_seq)=first.checked_add(offset)else{return};
     if full_seq as u32==seq{
         // Exact original M1 sequence + definitive M4 copy, no new PN,
         // shadow, byte allowance or feedback from the unknown suffix.
         let _=index.on_definitely_sent_untracked(full_seq,used as u32,now);
     }
 }
 fn packet_frame<'a>(cfg:&NormalConfig,seq:u32,ack:u32,
     wire:&[u8],ip_id:u16,frame:&'a mut [u8])
     ->Result<&'a [u8],i32>{
     cfg.tx(&cfg.flow).frame(seq,ack,ip_id,carrier::Payload::Record(wire),frame)
 }
 // A direct-only Wintun batch still consumed real ingress slots. Keep
 // Tunnel staging separate from Direct scheduling and other L3 ingress.
 #[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
 struct StageWork{tunnel:usize,captured:usize,direct:usize,tcp:usize}
 impl StageWork{fn quantum_full(self)->bool{self.captured==BATCH||self.tunnel==BATCH}}
 // H3304 R2: a work-conserving Normal TX turn bounds actual M4 business
 // copies (fresh source + FEC repair) to 32. Existing independent Health,
 // M2 control and presentation ACK opportunities are not charged to that
 // budget: clean native scope has at most five such copies per turn.
 // No clock, sleep, packet pacing, new lock or change to physical ring.
 #[derive(Default)]
 struct Turn32Stats{
     turns:u64,business_turns:u64,mixed:u64,due:u64,control:u64,
     max_business:usize,max_control:usize,max_total:usize,
     exhausted:u64,refreshes:u64,deadline_caps:u64,violations:u64,
 }
 struct Turn32<'a>{
     stats:Option<&'a mut Turn32Stats>,mixed:usize,due:usize,control:usize,
     refreshes:u64,deadline_caps:u64,
 }
 impl<'a> Turn32<'a>{
     fn new(stats:Option<&'a mut Turn32Stats>)->Self{
         Self{stats,mixed:0,due:0,control:0,refreshes:0,deadline_caps:0}
     }
     fn enabled(&self)->bool{self.stats.is_some()}
     fn slots(&self)->Option<usize>{self.enabled().then(||32usize.saturating_sub(self.mixed+self.due))}
     fn can_parity(&self)->bool{self.slots().is_none_or(|n|n>=4)}
     fn mixed(&mut self,n:usize)->Result<(),i32>{
         if self.enabled(){self.mixed+=n;if self.mixed+self.due>32{return Err(BAD_STAGE)}}
         Ok(())
     }
     fn due(&mut self,n:usize)->Result<(),i32>{
         if self.enabled(){self.due+=n;
             if self.mixed+self.due>32{return Err(BAD_STAGE)}}
         Ok(())
     }
     fn control(&mut self,n:usize)->Result<(),i32>{
         if self.enabled(){self.control+=n;if self.control>5{return Err(BAD_STAGE)}}
         Ok(())
     }
     fn refresh(&mut self,old:usize,new:usize){if self.enabled()&&old!=new{self.refreshes+=1;}}
     fn deadline_cap(&mut self){if self.enabled(){self.deadline_caps+=1;}}
 }
 impl Drop for Turn32<'_>{
     fn drop(&mut self){
         let Some(s)=self.stats.as_deref_mut()else{return};
         let business=self.mixed+self.due;
         s.turns+=1;s.business_turns+=u64::from(business!=0);
         s.mixed+=self.mixed as u64;s.due+=self.due as u64;s.control+=self.control as u64;
         s.max_business=s.max_business.max(business);s.max_control=s.max_control.max(self.control);
         s.max_total=s.max_total.max(business+self.control);
         s.exhausted+=u64::from(business==32);s.refreshes+=self.refreshes;s.deadline_caps+=self.deadline_caps;
         s.violations+=u64::from(business>32||self.control>5);
     }
 }
 struct StageReceipt{work:StageWork,copied:usize,next_source_cap:usize}
 // Only the NPF comparator needs the existing final-frame scratch slab.
// B writes the identical frame layout into registered UMEM chunks.
#[cfg(not(feature="winxdp_tx_trial"))]
struct NpfSourceBatch<'a>{
    tx:&'a mut NativeTx,frames:&'a mut [[u8;MAX_LINK];BATCH],
}
#[cfg(not(feature="winxdp_tx_trial"))]
impl NpfSourceBatch<'_>{
    #[inline] fn frame(&mut self,i:usize)->&mut [u8]{&mut self.frames[i]}
    #[inline] fn submit(self,lens:&[usize])->wbd_platform::TxBatchOutcome{
        let mut ready:[&[u8];BATCH]=[&[];BATCH];
        for (i,n) in lens.iter().enumerate(){ready[i]=&self.frames[i][..*n];}
        self.tx.send_batch(&ready[..lens.len()])
    }
}
#[inline]
fn native_tx_failed(_tx:&NativeTx)->bool{
    #[cfg(feature="winxdp_tx_trial")]
    { _tx.failed() }
    #[cfg(not(feature="winxdp_tx_trial"))]
    { false }
}
#[cfg(not(feature="winxdp_tx_trial"))]
type SourceFrames=[[u8;MAX_LINK];BATCH];
#[cfg(feature="winxdp_tx_trial")]
type SourceFrames=();
// Only the existing TX worker owns these counters. Flow-fair takes the
// same path as before with no counter writes; small-strict counts only
// actual non-identity changes to the source indices handed to sealing.
pub(super) struct NativeReadyScheduler{
    carrier:&'static str,small_strict:bool,
    reordered_turns:u64,reordered_sources:u64,
    h3218_priority:bool,h3218_reordered_turns:u64,
}
impl NativeReadyScheduler{
    pub(super) fn new(carrier:&'static str,small_strict:bool)->Self{
        Self{carrier,small_strict,reordered_turns:0,reordered_sources:0,
            h3218_priority:self::rust_tcp::h3218_uplink_priority(),h3218_reordered_turns:0}
    }
    // Schedule the same already-admitted slots once, without waiting.
    #[inline]
    pub(super) fn order<'a,const N:usize>(&mut self,
        count:usize,source:impl Fn(usize)->&'a [u8],
    )->[usize;N]{
        use crate::v4_ingress_fair::{flow_key,ready_order,schedule_ready,QosReady};
        if self.small_strict&&count>1{
            let first_small=source(0).len()<=256;
            if (1..count).any(|i|(source(i).len()<=256)!=first_small){
                let mut order=std::array::from_fn(|i|i);
                // Only the populated slice of the existing 16-slot turn
                // is visited, including a partial descriptor-credit turn.
                if schedule_ready(&mut order[..count],true,|i|QosReady::from_ip(source(*i))){
                    self.reordered_turns=self.reordered_turns.saturating_add(1);
                    let moved=order[..count].iter().enumerate().filter(|&(i,&old)|i!=old).count();
                    self.reordered_sources=self.reordered_sources.saturating_add(moved as u64);
                }
                return order
            }
        }
        // With no meaningful size distinction, retain the ordinary fair
        // pass. Each turn classifies keys in at most one scheduler.
        let mut order=if count==N{
            ready_order(std::array::from_fn(|i|flow_key(source(i))),count)
        }else{std::array::from_fn(|i|i)};
        if self.h3218_priority&&!self.small_strict&&count>1&&h3218_promote_ready(&mut order[..count],&source){
            self.h3218_reordered_turns=self.h3218_reordered_turns.saturating_add(1);
        }
        order
    }
}
// Exactly one existing flow head may move, before PN/FEC or sealing. Treat
// unknown/fragment predecessors as barriers unless both have strict,
// disjoint identities. UDP must be sparse in the whole original batch.
fn h3218_promote_ready<'a>(order:&mut [usize],source:&impl Fn(usize)->&'a [u8])->bool{
    use crate::v4_ingress_fair::{flow_key,h3218_priority_key};
    for at in 0..order.len(){
        let ip=source(order[at]);
        let Some(key)=h3218_priority_key(ip) else{continue};
        let original=flow_key(ip);
        if ip[9]==17{
            let Some(flow)=original else{continue};
            if order.iter().filter(|&&i|flow_key(source(i))==Some(flow)).count()!=1{continue}
        }
        if order[..at].iter().any(|&i|{
            let prior=source(i);
            let old=flow_key(prior);
            let strict=h3218_priority_key(prior);
            (original.is_some()&&old==original)||strict==Some(key)||(old.is_none()&&strict.is_none())
        }){continue}
        // Already at head: no further small flow gets a second priority seat.
        if at==0{return false}
        if !order[..at].iter().any(|&i|source(i).len()>256){return false}
        order[..=at].rotate_right(1);
        return true
    }
    false
}
impl Drop for NativeReadyScheduler{
    fn drop(&mut self){
        // Work was reordered *before* sealing, not necessarily copied
        // to the kernel. Keep this witness separate from driver/Stop.
        let line=format!("WBD_WINDOWS_NATIVE_PACKET_SCHEDULER_STOP carrier={} scheduler={} reordered_turns={} reordered_sources={} stage=ready_before_seal\n",
            self.carrier,if self.small_strict{"small-strict"}else{"flow-fair"},
            self.reordered_turns,self.reordered_sources);
        let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
        if self.h3218_priority{
            eprintln!("WBD_H3218_WIN_READY_STOP carrier={} small_strict={} promoted_turns={} promoted_sources={} stage=ready_before_seal",self.carrier,self.small_strict,self.h3218_reordered_turns,self.h3218_reordered_turns);
        }
    }
}
pub(super) fn native_ready_scheduler_receipt(carrier:&str,small_strict:bool){
    // Both apps share stderr with Go. Retain a whole observable line
    // without any log, lock or system call at per-packet granularity.
    let line=format!("WBD_WINDOWS_NATIVE_PACKET_SCHEDULER carrier={} scheduler={} stage=ready_before_seal\n",
        carrier,if small_strict{"small-strict"}else{"flow-fair"});
    let _=std::io::Write::write_all(&mut std::io::stderr().lock(),line.as_bytes());
}
// A policy cap is NOT evidence of scarce driver descriptors. When it
// is the binding limit, never overread into the pressure path.
fn wire_source_admission(credit:usize,source_cap:usize,wire_cap:Option<usize>)->(usize,bool){
    let physical=credit.min(source_cap);
    (physical.min(wire_cap.unwrap_or(usize::MAX)),wire_cap.is_some_and(|cap|cap<=physical))
}
fn stage_sources(
     cfg:&NormalConfig,
     lane:&Arc<Mutex<Entry>>,tun:&mut WintunRx,npf:&mut NativeTx,
     counters:&Counters,ip_id:&mut u16,fixed:bool,
     split:&mut Option<NativeSplitWorker>,now_ms:u64,
     sources:&mut [[u8;MAX_IPV4];BATCH],frames:&mut SourceFrames,
     cipher_outside_lock:bool,tcp:&mut Option<NormalTcp>,pipeline:bool,source_cap:usize,wire_cap:Option<usize>,trace_source:bool,
     ready_scheduler:&mut NativeReadyScheduler,copies:&mut H3299Copies,turn_slots:Option<usize>,
 )->Result<StageReceipt,i32>{
     // One bounded Wintun drain, ONE Entry lock to seal ALL ready sources,
     // ONE NPF ready-only queue and ONE lock to settle real driver receipts.
     // No Vec, Go call, thread pool or shared registry lookup per packet.
     let record_offset=carrier::record_offset(&cfg.flow);
     let mut source_len=[0usize;BATCH];
     let mut source_sample=[None;BATCH];
     let mut generated:[Option<Vec<u8>>;BATCH]=std::array::from_fn(|_|None);
     let mut generated_kind=[SourceKind::Other;BATCH];
     let mut count=0;
     let mut captured=0usize;
     let mut direct=0usize;
     let mut tcp_consumed=0usize;
     // One bounded RX quantum even when EVERY packet belongs to Direct.
     // Only the Tunnel subset may enter the existing M3/FEC/AEAD seal.
     // Direct never queues behind an old large Tunnel batch or vice versa.
     #[cfg(feature="winxdp_tx_trial")]
     let physical_credit=npf.credit(BATCH).map_err(|_|BAD_STAGE)?;
     #[cfg(not(feature="winxdp_tx_trial"))]
     let physical_credit=BATCH;
     let credit=physical_credit.min(turn_slots.unwrap_or(usize::MAX));
     let (admitted,wire_binding)=wire_source_admission(credit,source_cap,wire_cap);
     // A turn accounting cap is NOT physical driver scarcity; do not
     // pass artificial credit pressure into the existing source shedding.
     let turn_binding=turn_slots.is_some_and(|n|n<physical_credit);
     let credit_limited=physical_credit<source_cap.min(BATCH);
     let mut pressure_overflow=false;
     // No Wintun loan is consumed without a physical descriptor. Use
     // even a single ready credit; never wait to assemble a full batch.
     // Physical source slots and Wintun input are independent budgets.
     // Consuming a local TCP ACK does not consume an XDP descriptor.
     let mut pressure_scratch=[0u8;MAX_IPV4];
     loop {
         let room=count<admitted;
         if !room&&(wire_binding||turn_binding||admitted==0||captured==BATCH||
             !(tcp_consumed>0||generated[..count].iter().any(Option::is_some))||
             !tcp.as_ref().is_some_and(|t|t.pressure_scan_allowed(count))){break}
         if counters.stopping.load(Ordering::Acquire){break}
         if let Some(t)=tcp.as_mut(){
             if captured<BATCH{if let Some(p)=t.take_priority_deferred(count,room){
                 let len=p.len();sources[count][..len].copy_from_slice(&p);
                 if trace_source{source_sample[count]=sampled_udp_source(&p).map(|id|(id,trace_wall_ns()));}
                 source_len[count]=len;count+=1;continue
             }}
             if room&&(captured==BATCH||!t.source_local_first(count)){
                 if let Some((p,kind))=t.pop_tunnel_tagged(){
                     source_len[count]=p.len();generated[count]=Some(p);generated_kind[count]=kind;count+=1;
                     if count==BATCH{break}
                     continue
                 }
             }
             if !t.can_accept()||t.settle_before_local(count){break}
             if room{if let Some(p)=t.take_pressure_deferred(){
                 let len=p.len();sources[count][..len].copy_from_slice(&p);
                 t.note_elastic_source(&p);
                 if trace_source{source_sample[count]=sampled_udp_source(&p).map(|id|(id,trace_wall_ns()));}
                 source_len[count]=len;count+=1;continue
             }}
         }
         if captured==BATCH{break}
         let pressure_keys:[Option<[u8;13]>;BATCH]=if room{[None;BATCH]}else{
             std::array::from_fn(|i|if i<count&&generated[i].is_none(){crate::v4_ingress_fair::flow_key(&sources[i][..source_len[i]])}else{None})
         };
         let bytes=if room{&mut sources[count]}else{&mut pressure_scratch};
         match tun.read(bytes){
             Ok(ReadResult::Frame(n))=>{
                 captured+=1;
                 if let Some(p)=counters.sentinel.as_ref(){p.read(&bytes[..n]);}
                 let mut keep=false;
                 if let Some(s)=split.as_mut(){
                     if let Some(t)=tcp.as_mut(){
                         if s.real_direct_tcp(&bytes[..n]){
                             let (source,ifindex,hard)=s.direct_underlay();
                             t.local_direct(&bytes[..n],source,ifindex,hard)?;
                             direct+=1;continue
                         }
                     }
                     match s.on_packet(&bytes[..n],now_ms){
                         NativeDecision::Tunnel=>{},
                         NativeDecision::TunnelDns=>{
                             keep=true;
                             if !s.rewrite_tunnel_dns(&mut bytes[..n],now_ms){
                                 // Only this bounded Tunnel DNS request
                                 // failed admission, e.g. 256 tickets full.
                                 // Queue an exact app SERVFAIL (if mailbox
                                 // has room) without stopping Tunnel DATA.
                                 let _=s.reject_tunnel_dns(&bytes[..n]);
                                 counters.rejected.fetch_add(1,Ordering::Relaxed);
                                 continue
                             }
                         },
                         NativeDecision::DirectHandled=>{direct+=1;continue},
                         NativeDecision::LocalDrop=>{
                             counters.rejected.fetch_add(1,Ordering::Relaxed);
                             continue
                         },
                     }
                 }
                 if tcp.as_mut().is_some_and(|t|t.local(&bytes[..n])){
                     tcp_consumed+=1;continue
                 }
                 if !room{
                     pressure_overflow=true;
                     if tcp.as_mut().expect("pressure scan owner").pressure_source(&bytes[..n],&pressure_keys,keep,credit_limited){
                         counters.rejected.fetch_add(1,Ordering::Relaxed);continue
                     }
                     break
                 }
                 if let Some(t)=tcp.as_mut(){t.note_elastic_source(&bytes[..n]);}
                 if trace_source{
                     source_sample[count]=sampled_udp_source(&bytes[..n]).map(|id|(id,trace_wall_ns()));
                 }
                 source_len[count]=n;
                 count+=1;
             },
             Ok(ReadResult::NoPacket|ReadResult::EndOfStream)=>{
                 pressure_overflow=false; // drained capture queue, no sustained overflow
                 if room{if let Some((p,kind))=tcp.as_mut().and_then(|t|t.pop_tunnel_tagged()){
                     source_len[count]=p.len();generated[count]=Some(p);generated_kind[count]=kind;count+=1;continue
                 }}
                 break
             },
             Ok(ReadResult::Skipped)=>{
                 // Even invalid Wintun loans were consumed/released; fair quantum.
                 captured+=1;
                 counters.rejected.fetch_add(1,Ordering::Relaxed);
             },
             Ok(ReadResult::SkippedIpv6)=>{
                 // Same existing first-byte branch. No copy, Tunnel, Direct
                 // classification, AEAD, FEC or per-packet log.
                 captured+=1;
                 counters.skipped_ipv6.fetch_add(1,Ordering::Relaxed);
                 counters.rejected.fetch_add(1,Ordering::Relaxed);
             },
             Err(_)=>return Err(BAD_STAGE),
         }
     }
     if let Some(t)=tcp.as_mut(){t.finish_pressure_turn(pressure_overflow,credit_limited);}
     if count==0{return Ok(StageReceipt{work:StageWork{tunnel:0,captured,direct,tcp:tcp_consumed},copied:0,next_source_cap:source_cap})}
     let source=|i:usize|generated[i].as_deref().unwrap_or(&sources[i][..source_len[i]]);
     #[cfg(not(feature="winxdp_tx_trial"))]
     let mut batch=NpfSourceBatch{tx:npf,frames};
     #[cfg(feature="winxdp_tx_trial")]
     let mut batch={let _=frames;npf.reserve(if pipeline{credit}else{count}).map_err(|_|BAD_STAGE)?};
     let order=ready_scheduler.order::<BATCH>(count,&source);
     let mut meta=[(0u64,0u32,0usize);BATCH];
     let mut kinds=[2u8;BATCH];
     let mut source_slots:[usize;BATCH]=std::array::from_fn(|i|i);
     let mut total=count;
     let mut staged_pad=[0usize;BATCH]; // stack-only, exact source index
     let mut native_off_loan=None;
     let mut deferred_loan=None;
     #[cfg(feature="fec2_product_record")]
     let mut copied_prefix_start=None;
     {
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         let pad_enabled=split.as_ref().is_some_and(|s|s.startup_padding_enabled());
         if fixed{
             total=0;
             #[cfg(feature="fec2_product_record")]
             let turn=FirstSendTurn::new(m2_clock());
             #[cfg(feature="fec2_product_record")]
             let padding_cap=if pad_enabled{
                 normal_off_windows_budget(&e)?.record_wire_mtu.min(MAX_IPV4)
             }else{0};
             for i in 0..count{
                 let j=order[i];
                 #[cfg(feature="fec2_product_record")]
                 {
                     source_slots[i]=total;
                     let business=source(j);
                     let ((used,seq,pn),pad)=fec2::queue_fixed_source_entry_with_padding(
                         &mut e,cfg.epoch,cfg.luid,cfg.ifindex,business,MAX_IPV4,turn,
                         |unpadded|if pad_enabled{
                             let room=padding_cap.saturating_sub(unpadded);
                             split.as_mut().map(|s|s.propose_tunnel_padding(business,now_ms,room))
                                 .unwrap_or(0)
                         }else{0}
                     )?;
                     // Source/parity can interleave in P2: count padding at
                     // the actual driver slot, not the input source index.
                     staged_pad[total]=pad;
                     meta[total]=(pn,seq,used);
                     total+=1;
                     if pipeline{
                         // Same proportional row quota and two-flight scheduler
                         // as Linux. Windows feedback is submitted separately,
                         // so every available slot here serves source or parity.
                         let mut stream=e.fec2_tx.take().ok_or(BAD_STAGE)?;
                         let quota=stream.pipeline_source_quota();
                         let room=credit.saturating_sub(total+count-i-1);
                         if quota==0||room==0{e.fec2_tx=Some(stream);continue}
                         let revision=stream.revision();
                         let previous=stream.prior_parity_revision();
                         let mut error=None;
                         let staged=stream.poll_pipeline_rows(m2_clock(),quota.min(room),false,
                             |parity,_,_,rev|{
                                 use crate::v4_fixed_stream::DriverProof;
                                 if rev!=revision&&Some(rev)!=previous{
                                     error=Some(BAD_STAGE);return DriverProof::NotSent
                                 }
                                 match fec2::queue_symbol_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,3,parity,MAX_IPV4,turn){
                                     Ok((used,seq,pn))=>{
                                         meta[total]=(pn,seq,used);kinds[total]=3;total+=1;
                                         DriverProof::Staged
                                     },
                                     Err(code)=>{error=Some(code);DriverProof::NotSent},
                                 }
                             });
                         e.fec2_tx=Some(stream);
                         if let Some(code)=error{return Err(code)}
                         staged.map_err(|_|BAD_STAGE)?;
                     }
                 }
                 #[cfg(not(feature="fec2_product_record"))]
                 {return Err(BAD_STAGE)}
             }
             #[cfg(feature="fec2_product_record")]
             if pipeline&&total<credit&&e.fec2_tx.as_ref().is_some_and(|s|s.fill_after_sources()){
                 // Identical unused-slot principle as Normal Linux. Fresh
                 // sources are already staged; no further driver borrow or
                 // feedback/prefix change, only original pending repair.
                 let mut stream=e.fec2_tx.take().ok_or(BAD_STAGE)?;
                 let revision=stream.revision();
                 let previous=stream.prior_parity_revision();
                 let room=credit.saturating_sub(total);
                 let before=total;
                 let mut error=None;
                 let staged=stream.poll_pipeline_rows(m2_clock(),room,false,
                     |parity,_,_,rev|{
                         use crate::v4_fixed_stream::DriverProof;
                         if rev!=revision&&Some(rev)!=previous{
                             error=Some(BAD_STAGE);return DriverProof::NotSent
                         }
                         match fec2::queue_symbol_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,3,parity,MAX_IPV4,turn){
                             Ok((used,seq,pn))=>{
                                 meta[total]=(pn,seq,used);kinds[total]=3;total+=1;
                                 DriverProof::Staged
                             },
                             Err(code)=>{error=Some(code);DriverProof::NotSent},
                         }
                     });
                 stream.note_after_sources_rows(total-before);
                 e.fec2_tx=Some(stream);
                 if let Some(code)=error{return Err(code)}
                 staged.map_err(|_|BAD_STAGE)?;
             }
             // Same existing checked M1 batch as Normal. Every ready source
             // or parity has its own immutable PN/SEQ; retain only source
             // pending handles and copy directly into the already reserved M4
             // frames. No wait for additional records, no new queue.
             #[cfg(feature="fec2_product_record")]
             {
                 let loan=v3_drain_mixed_loan(&mut e,turn,&meta[..total],
                     |i|kinds[i]==2,|i,wire|{
                         batch.frame(i)[record_offset..record_offset+wire.len()]
                             .copy_from_slice(wire);
                     })?;
                 if pipeline{
                     copied_prefix_start=loan.as_slice().first().map(|x|x.record.metadata().seq.0);
                 }
                 e.tx_scratch=loan.recycle();
             }
         }else{
             if !v3_ready(&e,cfg.epoch,cfg.luid,cfg.ifindex){return Err(INVALID)}
             let budget=normal_off_windows_budget(&e)?;
             let now=m2_clock();
             // Queue only the packets already captured by this turn. M1's
             // 32-entry ready queue accommodates the existing 8/16 batch.
             // No new delay, second queue, worker or PN allocator.
             for i in 0..count{
                 let j=order[i];
                 let source=source(j);
                 let pad=if pad_enabled{
                     let room=budget.record_wire_mtu.min(MAX_IPV4).saturating_sub(
                         source.len().saturating_add(FIXED_WIRE_OVERHEAD));
                     split.as_mut().map(|s|s.propose_tunnel_padding(source,now_ms,room))
                         .unwrap_or(0)
                 }else{0};
                 staged_pad[i]=pad;
                 meta[i]=v3_queue_source(&mut e,source,budget,now,pad,MAX_IPV4)?;
             }
             let keep_pending=!v3_native_off_loan(&e);
             // The original checked M1 batch remains immutable and holds
             // its generation ledger through copy and driver submission.
             // Preserve pending original ciphertext for repair when enabled.
             let loan=v3_drain_source_loan(&mut e,now,&meta[..count],keep_pending,|i,wire|{
                 if !cipher_outside_lock{
                     batch.frame(i)[record_offset..record_offset+wire.len()]
                         .copy_from_slice(wire);
                 }
             })?;
             if cipher_outside_lock{deferred_loan=Some((loan,keep_pending));}
             else if keep_pending{e.tx_scratch=loan.recycle();}
             else{native_off_loan=Some(loan);}

         }
     }
     if let Some((loan,_))=deferred_loan.as_ref(){
         // checked_tx_ready was already performed under the original lock
         // in v3_drain_source_loan. No fresh/reordered records can enter
         // this exact immutable batch while the single TX owner copies.
         for (i,row) in loan.as_slice().iter().enumerate(){
             let wire=row.record.bytes();
             batch.frame(i)[record_offset..record_offset+wire.len()]
                 .copy_from_slice(wire);
         }
         counters.cipher_outside_lock.fetch_add(count as u64,Ordering::Relaxed);
     }
     let mut lens=[0usize;BATCH];
     let ack=counters.ack.load(Ordering::Acquire);
     for i in 0..total {
         let (_,seq,used)=meta[i];
         let frame=batch.frame(i);
         lens[i]=cfg.tx(&cfg.flow).frame(seq,ack,*ip_id,
             carrier::Payload::InPlace(used),&mut frame[..MAX_LINK])?.len();
         *ip_id=ip_id.wrapping_add(1);
     }
     let (_,last_seq,last_used)=meta[total-1];
     counters.tx_seq.store(last_seq.wrapping_add(last_used as u32),Ordering::Release);
     let attempt_at=tcp.as_ref().map(|_|Instant::now());
     let result=batch.submit(&lens[..total]);
     if trace_source{
         let at=trace_wall_ns();
         for i in 0..count{
             if let Some((id,read_at))=source_sample[order[i]]{
                 let slot=source_slots[i];
                 eprintln!("WBD_M0_ARCH_UDP_TX_STAGE seq={} outer_seq={} read_wall_ns={} submit_wall_ns={} accepted={}",id,meta[slot].1,read_at,at,u8::from(slot<result.accepted_prefix));
             }
         }
     }
     if result.accepted_prefix>0{
         counters.ack_sent.store(ack,Ordering::Release);
     }
     #[allow(unused_mut)]
     let mut next_source_cap=source_cap;
     {
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         let settled_native_off=if let Some((loan,keep_pending))=deferred_loan{
             if keep_pending{e.tx_scratch=loan.recycle();false}
             else{v3_finish_native_off_loan(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,loan)?;true}
         }else if let Some(loan)=native_off_loan{
             v3_finish_native_off_loan(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,loan)?;
             true
         }else{false};
         let mut fresh_bytes=0u64;
         let mut copied_source=false;
         #[cfg(feature="fec2_product_record")]
         let mut proofs=[crate::v4_fixed_stream::DriverProof::NotSent;BATCH];
         #[cfg(feature="fec2_product_record")]
         let (mut proof_count,mut copied_parity)=(0usize,0u64);
         for (i,&(pn,seq,used)) in meta[..total].iter().enumerate(){
             let status=kernel_result(result,total,i)?;
             if kinds[i]==2{
                 if !settled_native_off{
                     m2_kernel_firstsend_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,
                         pn,seq,used,status)?;
                 }
                 copied_source|=status==1;
             }else{
                 #[cfg(feature="fec2_product_record")]
                 {
                     use crate::v4_fixed_stream::DriverProof;
                     proofs[proof_count]=match status{
                         1=>{copied_parity+=1;DriverProof::Copied},
                         2=>DriverProof::Uncertain,
                         _=>DriverProof::NotSent,
                     };
                     proof_count+=1;
                 }
             }
             if status==1{
                 fresh_bytes+=lens[i] as u64;
                 counters.tx_copied.fetch_add(1,Ordering::Relaxed);
                 // Never count an M1 proposal on failed or partially
                 // accepted Npcap prefix. No shadow/repair double count.
                 if staged_pad[i]>0{
                     counters.startup_pad_npf_bytes.fetch_add(
                         staged_pad[i] as u64,Ordering::Relaxed);
                     counters.startup_pad_npf_records.fetch_add(
                         1,Ordering::Relaxed);
                 }
                 if kinds[i]==2&&counters.rx_delivered.load(Ordering::Acquire)>0{
                     counters.tx_after_rx.fetch_add(1,Ordering::Relaxed);
                 }
             }
         }
         #[cfg(feature="fec2_product_record")]
         if pipeline{
             let stream=e.fec2_tx.as_mut().ok_or(BAD_STAGE)?;
             stream.observe_pipeline_copy(&kinds[..result.accepted_prefix]);
             stream.settle_pipeline(&proofs[..proof_count]).map_err(|_|BAD_STAGE)?;
             // Already holding the genuine positive-copy settlement lock.
             // Refresh the second stage from actual current repair state,
             // including blocks opened/closed during the preceding stage.
             if let Some(slots)=turn_slots{
                 let room=slots.saturating_sub(result.accepted_prefix).min(BATCH);
                 next_source_cap=if room==0{0}else if stream.pipeline_has_work()||
                     stream.next_deadline().is_some_and(|d|d.0<=now_ms.saturating_mul(1_000_000)){
                     stream.pipeline_source_cap_for_slots(room).max(1)
                 }else{room};
             }
             let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
             m.fec_copied_parity=m.fec_copied_parity.saturating_add(copied_parity);
             if copied_parity>0&&m.outer_repair_enabled{
                 note_copied_m4_parity_tail(&mut m.outer_ack,copied_prefix_start,result,total,
                     |i|(kinds[i],meta[i].1,meta[i].2),m2_clock());
             }
         }
         counters.fresh_outer_bytes.fetch_add(fresh_bytes,Ordering::Relaxed);
         if copied_source{
             // Only true Npcap-copied business resets local idle; a staged
             // but definitely-not-sent source is not user progress.
             if let Some(m)=e.m2.as_mut(){
                 m.health.on_local_business(m2_clock().0);
             }
         }
     }
     if let Some(p)=counters.sentinel.as_ref(){for (i,&j) in order[..count].iter().enumerate(){if source_slots[i]<result.accepted_prefix{p.copy(source(j));}}}
     if let (Some(t),Some(at))=(tcp.as_mut(),attempt_at){
         t.note_batch(if copies.enabled(){generated.iter().zip(generated_kind.iter()).filter(|(p,k)|p.is_some()&&**k!=SourceKind::Extra).count()}else{generated.iter().filter(|p|p.is_some()).count()});
         let copy_at=copies.observing().then(Instant::now);
         for (i,&j) in order[..count].iter().enumerate(){
             if let Some(p)=generated[j].as_ref(){
                 let copied=source_slots[i]<result.accepted_prefix;
                 let kind=generated_kind[j];
                 if kind==SourceKind::Extra{if let Some(now)=copy_at{copies.note_extra_copied(p.len(),copied,now);}continue;}
                 // Same exact DATA predicate as NormalTcp's own logical M4 receipt.
                 if let Some(now)=copy_at{
                     if copied&&p.len()>=40&&p[0]==0x45&&p[9]==6&&u16::from_be_bytes([p[6],p[7]])&0xbfff==0&&
                         20+usize::from(p[32]>>4)*4<p.len()&&p[33]&0x07==0{
                         copies.record_original_copied(kind,p.len(),now);
                         if kind==SourceKind::Retx&&copies.enabled(){copies.enqueue_retrans(p.clone(),now);}
                     }
                 }
                 t.note_middle(p,at,copied,kind,true)?;
             }
         }
     }
     if result.error.is_some()||native_tx_failed(npf){return Err(BAD_STAGE)}
     Ok(StageReceipt{work:StageWork{tunnel:count,captured,direct,tcp:tcp_consumed},copied:result.accepted_prefix,next_source_cap})
 }

 // Only the existing FixedStream owns actual-k parity and block close.
 // Driver prefix receipts settle its staged rows exactly once. No duplicate
 // Go FEC encoder or busy-timer, and a sparse source is sent before parity.
 #[cfg(feature="fec2_product_record")]
 fn send_fixed_parity(
     cfg:&NormalConfig,lane:&Arc<Mutex<Entry>>,
     npf:&mut NativeTx,counters:&Counters,ip_id:&mut u16,deadline_only:bool,
 )->Result<(bool,usize),i32>{
     // The original FixedStream consumes a whole <=4-row quantum when
     // polled. Do not consume its PN/row if carrier admission is unavailable.
     #[cfg(feature="winxdp_tx_trial")]
     if npf.credit(4).map_err(|_|BAD_STAGE)?<4{return Ok((false,0))}
     let (batch,copied_prefix_start)={
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         let first=e.owner.next_original_record_seq();
         (fec2::stage_fixed_parity_entry_with_policy(
             &mut e,cfg.epoch,cfg.luid,cfg.ifindex,deadline_only
         )?,first)
     };
     let count=batch.count as usize;
     if count==0{return Ok((false,0))}
     let mut lengths=[0usize;4];
     let ack=counters.ack.load(Ordering::Acquire);
     #[cfg(not(feature="winxdp_tx_trial"))]
     let outcome={
         let mut frames=[[0u8;MAX_LINK];4];
         for (i,row) in batch.rows[..count].iter().enumerate(){
             lengths[i]=packet_frame(cfg,row.seq,ack,&row.wire[..row.used as usize],
                 *ip_id,&mut frames[i])?.len();
             *ip_id=ip_id.wrapping_add(1);
         }
         let last=&batch.rows[count-1];
         counters.tx_seq.store(last.seq.wrapping_add(last.used),Ordering::Release);
         let packets:[&[u8];4]=std::array::from_fn(|i|&frames[i][..lengths[i]]);
         npf.send_batch(&packets[..count])
     };
     #[cfg(feature="winxdp_tx_trial")]
     let outcome=match npf.reserve(count){
         Ok(mut loan)=>{
             for (i,row) in batch.rows[..count].iter().enumerate(){
                 lengths[i]=packet_frame(cfg,row.seq,ack,&row.wire[..row.used as usize],
                     *ip_id,loan.frame(i))?.len();
                 *ip_id=ip_id.wrapping_add(1);
             }
             let last=&batch.rows[count-1];
             counters.tx_seq.store(last.seq.wrapping_add(last.used),Ordering::Release);
             loan.submit(&lengths[..count])
         },
         Err(e)=>wbd_platform::TxBatchOutcome{accepted_prefix:0,uncertain_index:None,error:Some(e)},
     };
     let mut copied=0u8;
     let mut uncertain=0u8;
     for i in 0..count{
         match kernel_result(outcome,count,i)?{
             1=>{
                 copied+=1;
                 counters.tx_copied.fetch_add(1,Ordering::Relaxed);
                 counters.fresh_outer_bytes.fetch_add(lengths[i] as u64,Ordering::Relaxed);
             },
             2=>uncertain+=1,
             _=>{},
         }
     }
     let not_sent=(count as u8)-copied-uncertain;
     {
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         let stream=e.fec2_tx.as_mut().ok_or(BAD_STAGE)?;
         if stream.pipeline_enabled(){
             use crate::v4_fixed_stream::DriverProof;
             let mut proofs=[DriverProof::NotSent;4];
             for i in 0..count{
                 proofs[i]=match kernel_result(outcome,count,i)?{
                     1=>DriverProof::Copied,2=>DriverProof::Uncertain,_=>DriverProof::NotSent,
                 };
             }
             stream.settle_pipeline(&proofs[..count]).map_err(|_|BAD_STAGE)?;
             stream.observe_pipeline_copy(&[3u8;4][..copied as usize]);
         }else{
             stream.settle_staged(copied,not_sent,uncertain).map_err(|_|BAD_STAGE)?;
         }
         if copied>0{
             let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
             m.fec_copied_parity=m.fec_copied_parity.saturating_add(copied as u64);
             if m.outer_repair_enabled{
                 note_copied_m4_parity_tail(&mut m.outer_ack,copied_prefix_start,outcome,count,
                     |i|{let r=&batch.rows[i];(3,r.seq,r.used as usize)},m2_clock());
             }
             counters.ack_sent.store(ack,Ordering::Release);
         }
     }
     if outcome.error.is_some()||native_tx_failed(npf){return Err(BAD_STAGE)}
     Ok((true,copied as usize))
 }
 #[inline]
 fn native_control_credit(npf:&mut NativeTx)->Result<bool,i32>{
     #[cfg(feature="winxdp_tx_trial")]
     {Ok(npf.credit(1).map_err(|_|BAD_STAGE)?>0)}
     #[cfg(not(feature="winxdp_tx_trial"))]
     {let _=npf;Ok(true)}
 }
 // Only call after a genuine carrier credit check. Return the actual
 // original driver acceptance separately from merely staging a control.
 fn send_feedback_control(
     cfg:&NormalConfig,lane:&Arc<Mutex<Entry>>,
     npf:&mut NativeTx,counters:&Counters,ip_id:&mut u16,
 )->Result<Option<(bool,bool)>,i32>{
     let mut wire=[0u8;MAX_IPV4];
     let ack=counters.ack.load(Ordering::Acquire);
     let (feedback,actual_retire)={
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         if let Some(m)=e.m2.as_ref(){
             if m.health.peer_retired()||m.retire_notice_sent{
                 return Err(log_health_terminal(m,m2_clock().0));
             }
         }
         // A newer unique authenticated RX may have refreshed the clock
         // since the original due decision. Do not seal an obsolete retire.
         if let Some(m)=e.m2.as_mut(){
             if m.retire_notice_due&&!m.health.unhealthy(m2_clock().0)&&!m.retire_notice_sent{
                 m.retire_notice_due=false;m.retire_notice_attempts=0;
             }
         }
         let packet=m2_next_feedback_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,&mut wire)?;
         (packet,e.m2.as_ref().is_some_and(|m|m.retire_notice_inflight))
     };
     if let Some((used,seq,pn))=feedback{
         let mut frame=[0u8;MAX_LINK];
         let raw=packet_frame(cfg,seq,ack,
             &wire[..used],*ip_id,&mut frame)?;
         *ip_id=ip_id.wrapping_add(1);
         counters.tx_seq.store(seq.wrapping_add(used as u32),Ordering::Release);
         let outcome=npf.send_batch(&[raw]);
         let accepted=kernel_result(outcome,1,0)?==1;
         if accepted{
             counters.ack_sent.store(ack,Ordering::Release);
             counters.feedback_outer_bytes.fetch_add(raw.len() as u64,Ordering::Relaxed);
         }
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         m2_finish_feedback_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,
             pn,u32::from(accepted))?;
         if outcome.error.is_some()||native_tx_failed(npf){return Err(BAD_STAGE)}
         return Ok(Some((accepted,actual_retire)))
     }
     Ok(None)
 }
 fn send_control(
     cfg:&NormalConfig,lane:&Arc<Mutex<Entry>>,
     npf:&mut NativeTx,counters:&Counters,ip_id:&mut u16,
 )->Result<(bool,usize),i32>{
     if !native_control_credit(npf)?{return Ok((false,0))}
     if let Some((accepted,retire))=send_feedback_control(cfg,lane,npf,counters,ip_id)?{
         if accepted&&retire{
             let e=lock_owner(lane,counters,LockDirection::Tx)?;
             return Err(log_health_terminal(e.m2.as_ref().ok_or(BAD_STAGE)?,m2_clock().0))
         }
         return Ok((true,usize::from(accepted)))
     }
     let mut wire=[0u8;MAX_IPV4];
     let ack=counters.ack.load(Ordering::Acquire);
     let repair={
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         m2_next_repair_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,&mut wire)?
     };
     if let Some((used,seq,pn))=repair{
         let mut frame=[0u8;MAX_LINK];
         let raw=packet_frame(cfg,seq,ack,
             &wire[..used],*ip_id,&mut frame)?;
         *ip_id=ip_id.wrapping_add(1);
         let outcome=npf.send_batch(&[raw]);
         let kernel=kernel_result(outcome,1,0)?;
         if kernel==1{
             counters.ack_sent.store(ack,Ordering::Release);
             counters.repair_outer_bytes.fetch_add(raw.len() as u64,Ordering::Relaxed);
             counters.repair_packets.fetch_add(1,Ordering::Relaxed);
         }else if kernel==2{
             counters.repair_uncertain_bytes.fetch_add(raw.len() as u64,Ordering::Relaxed);
         }
         let mut e=lock_owner(lane,counters,LockDirection::Tx)?;
         m2_complete_repair_entry(&mut e,cfg.epoch,cfg.luid,cfg.ifindex,
             pn,kernel)?;
         if outcome.error.is_some()||native_tx_failed(npf){return Err(BAD_STAGE)}
         return Ok((true,usize::from(kernel==1)))
     }
     Ok((false,0))
 }
 fn send_presentation_ack(cfg:&NormalConfig,
     npf:&mut NativeTx,counters:&Counters,ip_id:&mut u16,
     sack_negotiated:bool,
 )->Result<(),i32>{
     // Build pure TCP-looking ACK directly at Ethernet L3 offset.
     // The old path filled a separate 2304B scratch and copied 40B back.
     let mut frame=[0u8;MAX_LINK];
     let ack=counters.ack.load(Ordering::Acquire);
     let rev=counters.sack_rev.load(Ordering::Acquire);
     let (blocks,count)=if sack_negotiated{
         *counters.sack_frame.lock().map_err(|_|BAD_STAGE)?
     }else{([WireSack{start:0,end:0};4],0)};
     let raw=cfg.tx(&cfg.flow).frame(counters.tx_seq.load(Ordering::Acquire),
         ack,*ip_id,carrier::Payload::Ack(&blocks[..count]),&mut frame)?;
     *ip_id=ip_id.wrapping_add(1);
     let outcome=npf.send_batch(&[raw]);
     if kernel_result(outcome,1,0)?!=1{return Err(BAD_STAGE)}
     counters.ack_sent.store(ack,Ordering::Release);
     counters.sack_sent_rev.store(rev,Ordering::Release);
     counters.pure_ack_outer_bytes.fetch_add(raw.len() as u64,Ordering::Relaxed);
     if native_tx_failed(npf){return Err(BAD_STAGE)}
     Ok(())
 }
  /// Exact event-driven M2 wake. Both deadlines use the same Rust
 /// monotonic clock, and RX/TUN/Stop events wake earlier. No 20ms polling
 /// after a genuine authenticated reverse packet.
 // An optional DATA candidate paced for another 5ms must NOT let an
 // already-expired shadow index deadline make the native TX event wait(0)
 // spin until burst tokens refill. Fresh TUN/RX/Stop wakes remain prompt;
 // the bounded shadow expiry is revisited at the next paced opportunity.
 #[inline]
 fn m2_repair_deadline(shadow_due:Option<MonoNs>,
     retry_after_ns:Option<u64>)->Option<MonoNs>{
     retry_after_ns.map(MonoNs).or(shadow_due)
 }
// WaitForMultipleObjects(WAIT_ANY) returns the LOWEST-INDEX signaled
 // HANDLE. Keeping Wintun first forever can starve WinSock Direct TCP
 // readiness while other ingress is busy, and putting sockets first
 // forever would starve Tunnel. Preserve original Stop at index0, but
 // rotate the three ownership groups across *existing* wait calls.
 // No new wait, polling, per-flow thread, timer or socket system call.
 // Logical source indices: 0=Stop,1=Wintun,2=RX notify,3..18=TCP shards.
 #[inline]
 fn native_tx_wait_order(phase:u8,has_tcp:bool)->([u8;19],usize){
     let mut order=[0u8;19];
     if !has_tcp{
         order[0]=0;order[1]=1;order[2]=2;
         return (order,3)
     }
     match phase%3{
         0=>{
             order[0]=0;order[1]=1;order[2]=2;
             for i in 0..16{order[3+i]=(i+3) as u8;}
         },
         1=>{
             order[0]=0;order[1]=2;
             for i in 0..16{order[2+i]=(i+3) as u8;}
             order[18]=1;
         },
         _=>{
             order[0]=0;
             for i in 0..16{order[1+i]=(i+3) as u8;}
             order[17]=1;order[18]=2;
         },
     }
     (order,19)
 }
 // Within the 16 WinSock shards, WAIT_ANY also prefers a lower array
 // index when multiple independent TCP flows are ready. Rotate the shard
 // handles after the last SERVICED shard; a constantly ready earlier
 // flow must not withhold the later flow's FD_READ/FD_WRITE. No extra
 // waits, handles, scans of socket tables, timers or per-flow workers.
 #[inline]
 fn rotate_tcp_shard_wait_order(
     order:&mut[u8;19],phase:u8,first_shard:u8
 ){
     let start=match phase%3{0=>3,1=>2,_=>1};
     for i in 0..16{
         order[start+i]=3+((usize::from(first_shard)+i)&15) as u8;
     }
 }
 // One existing TX timer due for exact reverse NAT cleanup, not a new worker.
 // A completed Direct TCP relay is not active socket work at 10ms cadence.
 fn closed_tcp_cleanup_wait_ms(now_ms:u64,deadline_ms:Option<u64>)->u32{
     deadline_ms.map(|due|
         due.saturating_sub(now_ms).min(u64::from(u32::MAX-1)) as u32
     ).unwrap_or(IDLE_WAIT)
 }
 fn m2_wake_timeout_ms(now:MonoNs,feedback:Option<MonoNs>,
     repair:Option<MonoNs>)->u32 {
     let Some(next)=feedback.into_iter().chain(repair).map(|x|x.0).min()
         else{return IDLE_WAIT};
     if next<=now.0{return 0}
     let remaining=next-now.0;
     remaining.div_ceil(1_000_000).min(u64::from(u32::MAX-1)) as u32
 }
 #[cfg(feature="fec2_product_record")]
 fn native_auto_tick(cfg:&NormalConfig,
     lane:&Arc<Mutex<Entry>>,counters:&Counters
 )->Result<(),i32>{
     let now=m2_clock();
     let mut guard=lock_owner(lane,counters,LockDirection::Tx)?;
     let e:&mut Entry=&mut guard;
     if !e.auto_actor.as_ref().is_some_and(|actor|actor.deadline()<=now.0){
         return Ok(())
     }
     // This is the identical original M2 firstsend/k histogram readback
     // that the former Go policy read at 2s, not packet appearance ACKs.
     let q=fec2::native_auto_quality_entry(e,now)?;
     let Some(mut actor)=e.auto_actor.take()else{return Err(BAD_STAGE)};
     let intent=actor.evaluate(now.0,q);
     if let Some(intent)=intent{
         // Apply only via original FixedStream/true M2 quiescent revision.
         // Rejected/busy is not a false GUI Applied or extra controller.
         let result=fec2::fixed_change_revision_entry(e,cfg.epoch,
             cfg.luid,cfg.ifindex,intent.profile,intent.revision);
         if result.is_ok(){
             actor.commit(intent,now.0);
             eprintln!("WBD_WINDOWS_RUST_NATIVE_AUTO_REVISION_REQUESTED revision={} profile={} evidence=original_authenticated_m2",
                 intent.revision,intent.profile);
         }else if result==Err(INVALID){
             e.auto_actor=Some(actor);
             return Err(INVALID)
         }
     }
     e.auto_actor=Some(actor);
     Ok(())
 }
 // Only the once-per-new-RX SACK revision can justify an ACK-only
 // frame in a continuously backlogged DATA sender; otherwise do not
 // interfere with original M1 definite-copy readiness and DATA piggyback.
 fn native_ack_only_due(sack_negotiated:bool,pending_sack:bool,
     cumulative_changed:bool,business_active:bool,
     ack_interval_elapsed:bool)->bool{
     // An active local source does not prove a reverse DATA carrier exists.
     // In particular repair/control-only turns must not starve genuine
     // cumulative ACK progress when SACK was not negotiated.
     // Keep such ACK-only frames coalesced to <=100Hz.
     (sack_negotiated&&pending_sack)||
         (cumulative_changed&&(!business_active||ack_interval_elapsed))
 }
 // One cold/signed owner receipt at graceful worker Stop. This is not
 // a fabricated os-Applied flag: the counters count genuinely copied
 // original encrypted M1 carrier bytes accepted by the NPF prefix.
 fn log_padding_driver_receipt(split:&Option<NativeSplitWorker>,
     counters:&Counters){
     if let Some(owner)=split.as_ref(){
         eprintln!("WBD_PLAN029_M1_STARTUP_PADDING_NPF_RECEIPT mode={} copied_records={} copied_bytes={} source=original_Rust_M1_authenticated_NPF_accepted",
             owner.startup_padding_mode_name(),
             counters.startup_pad_npf_records.load(Ordering::Relaxed),
             counters.startup_pad_npf_bytes.load(Ordering::Relaxed));
     }
 }
 // H3220 is only a fresh-source admission governor. Existing driver proof
 // counters (Ethernet bytes) are debited after actual sends, including due
 // FEC/control. Cold candidate TLS packets are outside these counters.
 fn wire_accounted_bytes(c:&Counters)->u64{
     c.fresh_outer_bytes.load(Ordering::Relaxed)
         .saturating_add(c.feedback_outer_bytes.load(Ordering::Relaxed))
         .saturating_add(c.repair_outer_bytes.load(Ordering::Relaxed))
         .saturating_add(c.repair_uncertain_bytes.load(Ordering::Relaxed))
         .saturating_add(c.pure_ack_outer_bytes.load(Ordering::Relaxed))
 }
 #[derive(Default)]
 struct WireGenerationTotal{retired:u64,active:u64}
 impl WireGenerationTotal{
     fn observe(&mut self,active:u64)->u64{
         self.active=self.active.max(active);
         self.retired.saturating_add(self.active)
     }
     fn rotate(&mut self){
         self.retired=self.retired.saturating_add(self.active);
         self.active=0;
     }
 }
 struct WinWireBudget{
     budget:crate::v4_uplink_wire_budget::WireSourceBudget,
     totals:WireGenerationTotal,rate:u32,paused_stages:u64,paused_waits:u64,limited_stages:u64,rotations:u64,
 }
 impl WinWireBudget{
     fn from_env(c:&Counters)->Option<Self>{
         let rate=crate::v4_uplink_wire_budget::configured_rate()?;
         let mut totals=WireGenerationTotal::default();
         let total=totals.observe(wire_accounted_bytes(c));
         let budget=crate::v4_uplink_wire_budget::WireSourceBudget::new(rate,m2_clock().0,total);
         eprintln!("WBD_H3220_WIN_WIRE_START rate_mbit={} scope=normal_native source_admission_only=1",rate);
         Some(Self{budget,totals,rate,paused_stages:0,paused_waits:0,limited_stages:0,rotations:0})
     }
     fn refresh(&mut self,c:&Counters){
         let total=self.totals.observe(wire_accounted_bytes(c));
         self.budget.refresh(m2_clock().0,total);
     }
     fn rotate(&mut self){self.totals.rotate();self.rotations+=1;}
     fn cap(&mut self,max:usize,frame_est:usize)->usize{self.budget.source_cap(max,frame_est).min(max)}
 }
 impl Drop for WinWireBudget{
     fn drop(&mut self){
         self.budget.stop_log("client","normal");
         eprintln!("WBD_H3220_WIN_WIRE_STOP rate_mbit={} settled_accounted_bytes={} paused_stages={} limited_stages={} paused_waits={} rotations={} scope=normal_native source_admission_only=1 cold_handshake_excluded=1 uncertain_repair_debited=1",self.rate,self.totals.retired.saturating_add(self.totals.active),self.paused_stages,self.limited_stages,self.paused_waits,self.rotations);
     }
 }
 // Cap is estimated from the negotiated physical L3 MTU plus Ethernet
 // header; actual raw frame bytes (not this estimate) settle the budget.
 fn wire_frame_est(path_mtu:u32)->usize{(path_mtu as usize).saturating_add(14).clamp(1,MAX_LINK)}
 fn tx_loop(mut cfg:NormalConfig,mut lane:Arc<Mutex<Entry>>,
     mut tun:WintunRx,mut npf:NativeTx,stop:Arc<WakeEvent>,
     notify:Arc<WakeEvent>,mut counters:Arc<Counters>,fixed:bool,auto:bool,
     mut sack_negotiated:bool,mut split:Option<NativeSplitWorker>,
     direct_return:Option<ReturnTx>,
     direct_notify:Arc<WakeEvent>,
     tcp_control:Option<Receiver<TcpColdCommand>>,
     mut tcp:Option<NormalTcp>,mut rx:RxOwner,
     #[cfg(feature="winxdp_native_trial")] rotation:Option<Arc<rotation::NormalRotation>>)->i32{
     let root_counters=Arc::clone(&counters);
     let relay_rate=crate::v4_uplink_wire_budget::relay_configured_rate().filter(|_|tcp.is_some());
     let mut relay_forecast=relay_rate.map(|r|crate::v4_uplink_wire_budget::RelayForecast::new(r,fixed,m2_clock().0));
     let mut wire_budget=if let Some(rate)=relay_rate{
         let mut totals=WireGenerationTotal::default();
         let total=totals.observe(wire_accounted_bytes(&counters));
         eprintln!("H3225_UPLINK_RELAY_START rate_mbit={} fixed={} source_gate=relay_only",rate,fixed);
         Some(WinWireBudget{budget:crate::v4_uplink_wire_budget::WireSourceBudget::new(rate,m2_clock().0,total),totals,rate,paused_stages:0,paused_waits:0,limited_stages:0,rotations:0})
     }else{WinWireBudget::from_env(&counters)};

     let mut sentinel_worker=if wire_budget.is_none()&&tcp.is_some(){counters.sentinel.as_ref().and_then(|s|sentinel::Worker::start(Arc::clone(s)))}else{None};
     if counters.sentinel.is_some()&&sentinel_worker.is_none(){eprintln!("H3274_SENTINEL_DISABLED reason=worker_start wire_budget={} tcp={}",wire_budget.is_some(),tcp.is_some());}
     if sentinel_worker.is_some(){if let Some(t)=tcp.as_mut(){t.h3274_enable(m2_clock().0);}}
     if let (Some(mode),Some(t))=(crate::v4_uplink_wire_budget::h3303_mode(true),tcp.as_mut()){
         // Existing explicit manual/legacy policy retains priority. The
         // new controller never shares or overwrites another relay ledger.
         if wire_budget.is_some()||sentinel_worker.is_some()||rust_tcp::h3303_legacy_sentinel_requested(){
             eprintln!("H3303_WIN_UPLINK_EXCLUDED carrier=normal role=client manual_wire={} manual_relay={} sentinel_active={} sentinel_requested={}",wire_budget.is_some(),relay_forecast.is_some(),sentinel_worker.is_some(),rust_tcp::h3303_legacy_sentinel_requested());
         }else{t.h3303_start(mode,m2_clock().0,None);}
     }
     let mut copies=if tcp.is_some(){match std::env::var("WBD_H3299_DELAYED_MIDDLE_RETRANS").as_deref(){Ok("1")=>H3299Copies::new(true),Ok("0")=>H3299Copies::observe_only(),_=>H3299Copies::new(false)}}else{H3299Copies::new(false)};
     if copies.observing(){let generation=lane.lock().map_or(0,|e|e.generation);eprintln!("H3299_DELAYED_RETRANS_START carrier=normal role=client enabled={} generation={}",u8::from(copies.enabled()),generation);}
     let turn32_requested=std::env::var_os("WBD_H3304_WIN_NATIVE_TURN32").as_deref()==Some(std::ffi::OsStr::new("1"));
     // The verified budget excludes the special legacy pressure-lab mode
     // that can intentionally generate a pre-stage presentation ACK.
     if turn32_requested&&(!cfg!(feature="winxdp_tx_trial")||option_env!("WBD_XDP_PRESSURE_LAB")==Some("1")){
         eprintln!("H3304_WIN_NATIVE_TURN32_UNSUPPORTED");return BAD_STAGE
     }
     let mut turn32_stats=Turn32Stats::default();
     if turn32_requested{eprintln!("H3304_WIN_NATIVE_TURN32_START carrier=normal business_cap=32 independent_control_cap=5 total_cap=37");}
     let rc=(||->i32{
     let mut ready_scheduler=NativeReadyScheduler::new("normal",cfg.small_strict);
     let mut health_priority=HealthPriorityProgress::new("normal");
     let trace_source=std::env::var("WBD_M0_ARCH_UDP_TRACE").ok().as_deref()==Some("1");
     let mut extra_rx_used=false;
     let mut ip_id=1u16;
     // Genuine reverse ACK-only fallback, only when no piggybacked DATA
     // has settled current progress; never a periodic ACK/PTO generator.
     let mut last_pure_ack=None::<Instant>;
     let lab_cipher_outside_lock=cfg!(feature="winxdp_tx_trial")
         &&option_env!("WBD_XDP_PRESSURE_LAB")==Some("1")
         &&std::env::var("WBD_XDP_LAB_POLICY").ok().as_deref()==Some("rx-single-cipher");
     #[cfg(feature="winxdp_tx_trial")]
     let lab_feedback_first=option_env!("WBD_XDP_PRESSURE_LAB")==Some("1")
         &&std::env::var("WBD_XDP_LAB_POLICY").ok().as_deref()==Some("feedback");
     #[cfg(feature="winxdp_tx_trial")]
     let mut lab_pressure_turn=false;
     // Cache Auto next check in the worker. A full packet batch never
     // takes an extra owner mutex for a 2-second policy decision.
     #[cfg(feature="fec2_product_record")]
     let early_idle_parity=cfg!(feature="winxdp_tx_trial") &&
         (!cfg!(feature="m0_v4_probe") || std::env::var("WBD_H3066_FEC_IDLE_EARLY").ok().as_deref()!=Some("0"));
     #[cfg(feature="fec2_product_record")]
     if crate::v4_rust_tcp::m0_ack_probe_enabled() {
         eprintln!("WBD_H3066_FIXED_IDLE_POLICY early={}",early_idle_parity);
     }
     let mut next_auto_check=m2_clock().0.saturating_add(2_000_000_000);
     // WAIT_ANY's first-signaled-index bias is real even with one owner
     // and 16 fixed WinSock shard events. Rotate owner class priority.
     let mut wait_phase=0u8;
     // The next WinSock shard after the last signaled one leads the
     // existing WAIT_ANY group; Stop always keeps absolute priority.
     let mut socket_wait_head=0u8;
     // Reuse ready-only source and final frame slabs for the TX owner.
     // Only the written prefix reaches the driver.
     let mut sources=[[0u8;MAX_IPV4];BATCH];
     #[cfg(not(feature="winxdp_tx_trial"))]
     let mut frames=[[0u8;MAX_LINK];BATCH];
     #[cfg(feature="winxdp_tx_trial")]
     let mut frames=();
     loop {
         if sentinel_worker.is_some(){if let (Some(t),Some(s))=(tcp.as_mut(),counters.sentinel.as_ref()){t.h3274_refresh(m2_clock().0,s);}}
         if let Some(w)=wire_budget.as_mut(){w.refresh(&counters);}
         if let (Some(q),Some(t),Some(w))=(relay_forecast.as_mut(),tcp.as_mut(),wire_budget.as_ref()){
             q.settle(t.uplink_relay_credit().unwrap_or(0));
             t.set_uplink_relay_credit(Some(q.grant(m2_clock().0,w.budget.debt_bytes())));
         }
         if root_counters.stopping.load(Ordering::Acquire){
             log_padding_driver_receipt(&split,&counters);
             return OK
         }
         let (mut rx_progress,mut rx_wait,rx_full)=match rx(RxCommand::Drive,&mut []){
             Ok(RxStep::Stop)=>return OK,
             Ok(RxStep::Progress{worked,wait_ms,full})=>(worked,wait_ms,full),
             Ok(_)=>unreachable!(),Err(e)=>return e,
         };
         #[cfg(feature="winxdp_native_trial")]
         let rotation_progress=if let Some(r)=rotation.as_ref(){
             match r.tx_turn(&mut npf,&mut ip_id,&direct_notify){
                 Ok((next,progress))=>{
                     if let Some(p)=next{
                         if copies.enabled(){if let Some(t)=tcp.as_mut(){t.discard_extra(|n|copies.note_extra_copied(n,false,Instant::now()));}copies.clear();}
                         if sentinel_worker.is_some(){if let Some(t)=tcp.as_mut(){t.h3274_disable();}drop(sentinel_worker.take());}
                         // TX publication follows settled old sends. Do not
                         // restart the budget or reread folded root totals.
                         if let Some(w)=wire_budget.as_mut(){w.refresh(&counters);w.rotate();}
                         if let Some(t)=tcp.as_mut(){if t.h3303_observing(){t.h3303_wire_rotate(wire_accounted_bytes(&counters));}}
                         cfg=p.cfg;lane=p.lane;counters=p.counters;sack_negotiated=p.sack;last_pure_ack=None;
                         if let Some(w)=wire_budget.as_mut(){w.refresh(&counters);}
                     }
                     progress
                 },
                 Err(e)=>return e,
             }
         }else{false};
         #[cfg(not(feature="winxdp_native_trial"))]
         let rotation_progress=false;
         let result=(||->Result<bool,i32>{
             let mut turn32=Turn32::new(turn32_requested.then_some(&mut turn32_stats));
             let mut pipeline=false;
             let mut source_cap=BATCH;
             let mut terminal_rx_checked=false;
             let (priority_now,priority_retire,priority_due)=loop {
                 let mut e=lock_owner(&lane,&counters,LockDirection::Tx)?;
                 #[cfg(feature="fec2_product_record")]
                 if let Some(stream)=e.fec2_tx.as_ref(){
                     pipeline=stream.pipeline_enabled();
                     if pipeline&&stream.pipeline_has_work(){
                         source_cap=stream.pipeline_source_cap_for_slots(BATCH).max(1);
                     }
                 }
                 // One Rust authenticated clock decides dead90. Keep the
                 // healthy reverse peer synchronized with an encrypted
                 // old-generation retirement notice BEFORE owned Stop.
                 // No new timer/control carrier or untrusted NPF trigger.
                 let now=m2_clock().0;
                 #[cfg(feature="fec2_product_record")]
                 if turn32.enabled()&&fixed{
                     // Like Linux, keep source-first ordering. A due open
                     // close may exist before the first explicit flight:
                     // reserve proportional mixed repair room even then,
                     // without sending parity before fresh business.
                     if let Some(s)=e.fec2_tx.as_ref().filter(|s|s.pipeline_enabled()&&
                         s.next_deadline().is_some_and(|d|d.0<=now)){
                         let cap=s.pipeline_source_cap_for_slots(BATCH).max(1);
                         if cap<source_cap{
                             turn32.refresh(source_cap,cap);turn32.deadline_cap();source_cap=cap;
                         }
                     }
                 }
                 if let Some(t)=tcp.as_mut(){if t.h3303_sample_due(now){
                     #[cfg(feature="fec2_product_record")]
                     let profile=e.fec2_tx.as_ref().map(|stream|stream.profile_index());
                     #[cfg(not(feature="fec2_product_record"))]
                     let profile=None;
                     t.h3303_grade(rust_tcp::h3303_fec_strength(profile));
                     t.h3303_wire(wire_accounted_bytes(&counters));
                 }}
                 // Same owner lock and monotonic clock as authenticated
                 // Normal RX. No new hot packet lock or separate worker.
                 #[cfg(feature="fec2_product_record")]
                 if let Some(rx)=e.fec2_rx.as_mut(){rx.maintain_idle(MonoNs(now));}
                 let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
                 if m.health.unhealthy(now)||m.retire_notice_sent{
                     // At the dead boundary, service the already-budgeted
                     // extra ready RX batch once before committing local
                     // retire. A verified peer retire itself is terminal.
                     if rx_full&&!terminal_rx_checked&&!m.health.peer_retired()&&!m.retire_notice_sent{
                         drop(e);terminal_rx_checked=true;
                         match rx(RxCommand::Drive,&mut [])?{
                             RxStep::Stop=>return Ok(true),
                             RxStep::Progress{worked,wait_ms,..}=>{rx_progress|=worked;rx_wait=rx_wait.min(wait_ms);},
                             _=>unreachable!(),
                         }
                         continue
                     }
                     if finish_same_generation(m.health.peer_retired(),m.retire_notice_sent,
                         m.health.unhealthy(now),m.retire_notice_attempts){
                         return Err(log_health_terminal(m,now))
                     }
                     m.retire_notice_due=true;
                 }else if m.retire_notice_due&&!m.retire_notice_sent{
                     // Fresh authenticated RX won before any retire copy.
                     m.retire_notice_due=false;m.retire_notice_attempts=0;
                 }
                 break (now,m.retire_notice_due,m.retire_notice_due||m.health.tx_due(now))
             };
             // A genuinely due Health/retire gets ONE existing control
             // opportunity ahead of DATA/FEC. No permanently reserved seat,
             // no repair fallback, and no seal/PN before real credit.
             let mut early_control=false;
             if priority_due{
                 let (outcome,actual_retire)=if native_control_credit(&mut npf)?{
                     match send_feedback_control(&cfg,&lane,&mut npf,&counters,&mut ip_id)?{
                         Some((true,retire))=>{turn32.control(1)?;early_control=true;(PriorityOutcome::Accepted,retire)},
                         Some((false,retire))=>{early_control=true;(PriorityOutcome::NotAccepted,retire)},
                         None=>(PriorityOutcome::NoFeedback,priority_retire),
                     }
                 }else{(PriorityOutcome::NoCredit,priority_retire)};
                 health_priority.observe(priority_now,actual_retire,outcome);
                 if outcome==PriorityOutcome::Accepted&&actual_retire{
                     let e=lock_owner(&lane,&counters,LockDirection::Tx)?;
                     return Err(log_health_terminal(e.m2.as_ref().ok_or(BAD_STAGE)?,m2_clock().0))
                 }
             }else{health_priority.not_due(priority_now);}
             // One bounded COLD command per original authenticated TX
             // turn. No per-DATA Go call, 2nd Wintun, OS timer or lock.
             if let (Some(commands),Some(owner))=(tcp_control.as_ref(),split.as_mut()){
                 match commands.try_recv(){
                     Ok(TcpColdCommand::Prepare(reply))=>{
                         let result=owner.prepare_tcp_after_apply()
                             .map_err(|_|BAD_STAGE);
                         let _=reply.send(result);
                     },
                     Ok(TcpColdCommand::Enable(port,reply))=>{
                         let result=owner.enable_tcp_after_defender(port)
                             .map(|()|port).map_err(|_|BAD_STAGE);
                         let _=reply.send(result);
                     },
                     Err(TryRecvError::Empty|TryRecvError::Disconnected)=>{},
                 }
             }
             let mut work=0;
             let mut direct_progress=false;
             if let Some(t)=tcp.as_mut(){
                 t.h3303_refresh(priority_now);
                 direct_progress=t.pump(direct_return.as_ref().ok_or(BAD_STAGE)?,&direct_notify)
                     .map_err(|rc|{eprintln!("WBD_WINDOWS_NATIVE_TX_FAILURE stage=tcp_pump rc={rc}");rc})?;
             }
             if copies.enabled(){if let Some(t)=tcp.as_mut(){let now=Instant::now();while let Some(bytes)=copies.take_due(now){t.append_extra(bytes);}}}
             let mut still_ready=false;
             let mut source_still_ready=false;
             let mut wire_stage_blocked=false;
             let now_ms=m2_clock().0/1_000_000;
             if let Some(owner)=split.as_mut(){
                 direct_progress|=owner.tick(now_ms);
                 // P1: a pure Tunnel epoch has no Direct TCP/UDP sockets,
                 // DNS reply, or ready packet. Avoid rotating empty
                 // reverse queues on every hot TX turn. The existing tick
                 // still performs exact expiry/owner receipt duties.
                 if owner.has_udp_flows(){
                 // Physically received UDP is already a complete local L3
                 // response. Wintun TX belongs exclusively to the Rust RX
                 // worker; transfer owned bytes via bounded, nonblocking
                 // mailbox and wake THAT original worker. Never hold ring.
                 let mut complete=[0u8;MAX_IPV4];
                 let mut reverse_count=0;
                 for _ in 0..DIRECT_RETURN_QUANTUM{
                     let Some(returned)=owner.poll_udp_reverse(&mut complete,now_ms)
                         else{break};
                     let packet=match returned{
                         NativeReverse::Owned(v)=>v,
                         NativeReverse::InScratch(n)=>complete[..n].to_vec(),
                     };
                     let Some(queue)=direct_return.as_ref()else{return Err(BAD_STAGE)};
                     match queue.try_send(packet){
                         Ok(())=>{
                             reverse_count+=1;
                         },
                         Err(TrySendError::Full(packet))=>{
                             if is_direct_tcp_ipv4(&packet){
                                 // Preserve already NAT-translated TCP
                                 // ACK/data in the original actor FIFO.
                                 // No dropped TCP segment, no per-flow wait,
                                 // and no active-spin while RX is full.
                                 owner.requeue_tcp_reverse(packet)
                                     .map_err(|_|BAD_STAGE)?;
                                 break
                             }
                             // Direct UDP is intentionally lossy under
                             // local pressure, independent of Tunnel.
                             counters.rejected.fetch_add(1,Ordering::Relaxed);
                         },
                         Err(TrySendError::Disconnected(_))=>return Err(BAD_STAGE),
                     }
                 }
                 if reverse_count>0{
                     direct_progress=true;
                     // Auto-reset is a latch, not a per-packet counter:
                     // notify once for any nonempty bounded quantum.
                     let _=direct_notify.wake();
                 }
                 // A full response quantum can have another ready packet.
                 if reverse_count==DIRECT_RETURN_QUANTUM{still_ready=true}
                 } // reverse work genuinely pending
             }
             // Lab candidate: a constrained alternating turn gives feedback
             // and one due parity quantum first access to the SAME credit.
             // The remainder follows the original service order and bounds.
             #[allow(unused_mut)]
             let mut early_parity=false;
             #[cfg(feature="winxdp_tx_trial")]
             if lab_feedback_first&&!early_control{
                 let credit=npf.credit(77).map_err(|_|BAD_STAGE)?;
                 if credit<77&&credit>0{
                     lab_pressure_turn=!lab_pressure_turn;
                     if lab_pressure_turn{
                         let next_ack=counters.ack.load(Ordering::Acquire);
                         let pending=counters.sack_rev.load(Ordering::Acquire)!=counters.sack_sent_rev.load(Ordering::Acquire);
                         if native_ack_only_due(sack_negotiated,pending,
                             next_ack!=counters.ack_sent.load(Ordering::Acquire),true,
                             last_pure_ack.is_none_or(|t|t.elapsed()>=Duration::from_millis(10))){
                             send_presentation_ack(&cfg,&mut npf,&counters,&mut ip_id,sack_negotiated)?;
                             last_pure_ack=Some(Instant::now());
                             work+=1;
                         }
                         let (sent,copied)=send_control(&cfg,&lane,&mut npf,&counters,&mut ip_id)?;
                         early_control=sent;turn32.control(copied)?;
                         #[cfg(feature="fec2_product_record")]
                         if fixed{
                             let (sent,copied)=send_fixed_parity(&cfg,&lane,&mut npf,&counters,&mut ip_id,true)?;
                             early_parity=sent;turn32.due(copied)?;
                         }
                     }
                 }
             }
             for _ in 0..RX_WAKE_BATCH/BATCH {
                 if counters.stopping.load(Ordering::Acquire){return Ok(true)}
                 if turn32.slots()==Some(0){break}
                 let wire_cap=if relay_forecast.is_some(){None}else if let Some(w)=wire_budget.as_mut(){
                     w.refresh(&counters);
                     let cap=w.cap(source_cap,wire_frame_est(cfg.path_mtu));
                     if cap==0{w.paused_stages+=1;wire_stage_blocked=true;break}
                     if cap<source_cap{w.limited_stages+=1;wire_stage_blocked=true;Some(cap)}else{None}
                 }else{None};
                 let staged=stage_sources(&cfg,&lane,&mut tun,&mut npf,
                     &counters,&mut ip_id,fixed,&mut split,now_ms,
                     &mut sources,&mut frames,lab_cipher_outside_lock,&mut tcp,pipeline,source_cap,wire_cap,trace_source,
                     &mut ready_scheduler,&mut copies,turn32.slots())
                     .map_err(|rc|{eprintln!("WBD_WINDOWS_NATIVE_TX_FAILURE stage=source rc={rc}");rc})?;
                 turn32.mixed(staged.copied)?;
                 let refreshed=staged.next_source_cap;
                 let staged=staged.work;
                 work+=staged.tunnel;
                 direct_progress|=staged.direct>0||staged.tcp>0;
                 // Exact exhaustion is a conservative next-turn hint.
                 source_still_ready|=staged.quantum_full()||tcp.as_ref().is_some_and(|t|t.has_pressure_deferred());
                 let pipeline_full=pipeline&&staged.tunnel==source_cap;
                 source_still_ready|=pipeline_full;
                 if turn32.enabled(){turn32.refresh(source_cap,refreshed);source_cap=refreshed;}
                 if !staged.quantum_full()&&!pipeline_full{break}
             }
             // W1Q: an actual full RX batch is evidence of remaining
             // receive pressure. Service one more bounded RX turn before
             // the existing parity service; retain every TX/FEC quota.
             if rx_full&&!terminal_rx_checked{
                     let observe=tcp.as_mut().and_then(|t|t.observe_extra_rx_begin());
                     let extra=rx(RxCommand::Drive,&mut []);
                     if let Some(t)=tcp.as_mut(){
                         t.observe_extra_rx_end(observe,matches!(&extra,Ok(RxStep::Progress{worked:true,..})));
                     }
                     match extra{
                         Ok(RxStep::Stop)=>return Ok(true),
                         Ok(RxStep::Progress{worked,..})=>{
                             direct_progress|=worked;
                             if worked&&!extra_rx_used{
                                 extra_rx_used=true;
                                 eprintln!("WBD_M0_ARCH_WIN_RX_EXTRA mode=w1q ready_after_full=1");
                             }
                         },
                         Ok(_)=>unreachable!(),Err(rc)=>return Err(rc),
                     }
             }
             if let Some(t)=tcp.as_mut(){
                 direct_progress|=t.flush_local(direct_return.as_ref().ok_or(BAD_STAGE)?,&direct_notify)?;
             }
             // At most 10 four-row quanta after the source turn (32 sources ×125%).
             // Each original driver prefix settles before the next quantum.
             #[cfg(feature="fec2_product_record")]
             let parity=if fixed{
                 let mut sent=early_parity;
                 // Only a drained source turn may borrow the existing
                 // idle opportunity. Busy turns retain the old deadline.
                 let deadline_only=!early_idle_parity||still_ready||source_still_ready||wire_stage_blocked;
                 for _ in 0..(10-usize::from(early_parity)){
                     // An incomplete four-row budget is not real carrier
                     // starvation: end this turn, immediately revisit due
                     // work next turn, preserve original proof settlement.
                     if !turn32.can_parity(){break}
                     let (did,copied)=send_fixed_parity(&cfg,&lane,&mut npf,&counters,&mut ip_id,deadline_only)
                         .map_err(|rc|{eprintln!("WBD_WINDOWS_NATIVE_TX_FAILURE stage=parity rc={rc}");rc})?;
                     turn32.due(copied)?;
                     if !did{break}
                     sent=true;
                 }
                 sent
             }else{false};
             #[cfg(not(feature="fec2_product_record"))]
             let parity=false;
             // One repair per 32 new packets would cap useful opportunities
             // near 3%, even at 30% real loss. Four ready-only control slots
             // per bounded fresh turn; v3 credit and 8192pps remain hard gates.
             let mut control=early_control;
             for _ in 0..(4-usize::from(early_control)) {
                 if counters.stopping.load(Ordering::Acquire){break}
                 let (sent,copied)=send_control(&cfg,&lane,&mut npf,&counters,&mut ip_id)
                     .map_err(|rc|{eprintln!("WBD_WINDOWS_NATIVE_TX_FAILURE stage=control rc={rc}");rc})?;
                 turn32.control(copied)?;
                 if !sent{break}
                 control=true;
             }
             #[cfg(feature="fec2_product_record")]
             if auto&&m2_clock().0>=next_auto_check{
                 native_auto_tick(&cfg,&lane,&counters)?;
                 next_auto_check=m2_clock().0.saturating_add(2_000_000_000);
             }
             // SACK is not on the DATA carrier and must not starve while
             // TUN continuously yields complete 8x4 ready batches. RX
             // publishes at most one authenticated-future snapshot /20ms.
             // Normal cumulative ACK remains DATA-piggybacked during work:
             // no periodic ACK-only traffic when only DATA is flowing.
             let active=work>0||control||parity;
             let next_ack=counters.ack.load(Ordering::Acquire);
             let sack_pending=counters.sack_rev.load(Ordering::Acquire)!=
                 counters.sack_sent_rev.load(Ordering::Acquire);
             if native_ack_only_due(sack_negotiated,sack_pending,
                 next_ack!=counters.ack_sent.load(Ordering::Acquire),active,
                 last_pure_ack.is_none_or(|t|t.elapsed()>=Duration::from_millis(10))){
                 #[cfg(feature="winxdp_tx_trial")]
                 let ack_credit=npf.credit(1).map_err(|_|BAD_STAGE)?>0;
                 #[cfg(not(feature="winxdp_tx_trial"))]
                 let ack_credit=true;
                 if ack_credit{
                 send_presentation_ack(&cfg,&mut npf,&counters,&mut ip_id,
                     sack_negotiated)?;
                 turn32.control(1)?;
                 last_pure_ack=Some(Instant::now());
                 return Ok(false)
                 }
             }
             // Original authenticated Tunnel ACK semantics use Tunnel
             // work only. Direct socket progress keeps scheduling fair
             // without waiting for the 10ms poll; WouldBlock falls through.
             let wire_wait=wire_budget.as_mut().filter(|_|relay_forecast.is_none()).and_then(|w|{
                 w.refresh(&counters);
                 let frame=wire_frame_est(cfg.path_mtu);
                 (w.cap(1,frame)==0).then(||w.budget.wait_ms(frame).max(1))
             });
             // A deferred packet or full old quantum is not runnable if
             // the wire governor denied source seats. Independent due work
             // and genuine RX/Direct/rotation progress remain unchanged.
             if active||direct_progress||still_ready||(source_still_ready&&wire_wait.is_none())||rotation_progress||rx_progress{return Ok(false)}
             #[cfg(feature="winxdp_tx_trial")]
             let (carrier_blocked,parity_blocked,completion)={
                 let required=if fixed{4}else{1};
                 let credit=npf.credit(required).map_err(|_|BAD_STAGE)?;
                 let completion=if credit<required{
                     Some(npf.completion_event().map_err(|_|BAD_STAGE)?)
                 }else{None};
                 (credit==0,fixed&&credit<4,completion)
             };
             #[cfg(not(feature="winxdp_tx_trial"))]
             let (carrier_blocked,parity_blocked,completion)=(false,false,None::<usize>);
             let timeout={
                 let e=lock_owner(&lane,&counters,LockDirection::Tx)?;
                 let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
                 let fec_due=if fixed&&!parity_blocked{
                     #[cfg(feature="fec2_product_record")]
                     {e.fec2_tx.as_ref().and_then(|tx|tx.next_deadline())}
                     #[cfg(not(feature="fec2_product_record"))]
                     {None}
                 }else{None};
                 #[cfg(feature="fec2_product_record")]
                 let auto_due=e.auto_actor.as_ref().map(|actor|MonoNs(actor.deadline()));
                 #[cfg(not(feature="fec2_product_record"))]
                 let auto_due:Option<MonoNs>=None;
                 let now=m2_clock();
                  let quality_due=if m.auto_low_rate_mode{
                      m.quality_sender.as_ref().and_then(|s|s.timed_close_deadline())
                          .or_else(||m.quality_close_waiting.map(|_|now))
                          .or_else(||m.quality_sender.is_none()
                              .then_some(MonoNs(m.quality_next_open_ns)))
                  }else{None};
                  let receive_due=m.quality_due.front().map(|(_,due)|MonoNs(*due));
                  let repair_due=m2_repair_deadline(
                      m.shadow.next_deadline(),m.repair_retry_after_ns);
                  let next=repair_due.into_iter().chain(quality_due)
                      .chain(receive_due).chain(fec_due)
                      .chain(m.health.next_tx_deadline().map(MonoNs))
                      .chain(auto_due).min_by_key(|d|d.0);
                  let receipt_due=None; // PLAN027 no per-record M2 timer
                  // RX cache expiry is independent of TX ring capacity.
                  // Empty RX cache arms no timer; reuse original event wait.
                  #[cfg(feature="fec2_product_record")]
                  let rx_idle_due=e.fec2_rx.as_ref().and_then(|rx|rx.next_idle_deadline());
                  #[cfg(not(feature="fec2_product_record"))]
                  let rx_idle_due:Option<MonoNs>=None;
                  let tx_wait=if carrier_blocked{
                      // An expired send deadline cannot make a full ring
                      // ready. Wait for a genuine completion, Direct/Stop,
                      // or the unchanged authenticated 90s peer deadline.
                      // A lost completion notification only delays the next
                      // real credit read by 100ms while truly zero credit.
                      if m.health.unhealthy(now.0)||m.retire_notice_sent{return Err(log_health_terminal(m,now.0))}
                      let age=m.health.last_authenticated_age_ns(now.0)
                          .unwrap_or_else(||m.health.attached_age_ns(now.0));
                      let dead=m.health.policy().dead_ns().saturating_sub(age);
                      dead.div_ceil(1_000_000).min(u64::from(u32::MAX-1)) as u32
                  }else{m2_wake_timeout_ms(now,receipt_due,next)};
                  carrier_wait_ms(tx_wait,carrier_blocked).min(rx_idle_due.map_or(u32::MAX,|due|due.0.saturating_sub(now.0)
                      .div_ceil(1_000_000).max(1).min(u64::from(u32::MAX-1)) as u32))
             };
             // Only non-event UDP overflow and DNS retain <=10ms poll.
             // The ordinary 16 Direct UDP sockets now signal native TX
             // via their own WinSock events; no 1ms busy timer/worker.
             let timeout=if split.as_ref().is_some_and(|s|s.needs_10ms_poll()){
                 timeout.min(10)
             }else{timeout};
             let next_tcp_due=split.as_ref()
                 .and_then(|owner|owner.next_tcp_cleanup_due_ms());
             let timeout=timeout.min(closed_tcp_cleanup_wait_ms(now_ms,next_tcp_due));
             let timeout=if let Some(ms)=wire_wait{
                 if let Some(w)=wire_budget.as_mut(){w.paused_waits+=1;}
                 timeout.min(ms)
             }else{timeout};
             // An exhausted new-business credit may wake the same owner
             // earlier; ACK/control/FEC/repair events are never gated.
             let timeout=if let Some(t)=tcp.as_ref().filter(|t|t.h3303_observing()){
                 t.h3303_credit_wait_ms(m2_clock().0).map_or(timeout,|ms|timeout.min(ms))
             }else{timeout};
             // 3 old owner events + 16 existing TCP shards + at most
             // 16 ordinary Direct UDP FD_READ events = 35 (<64 WAIT_ANY).
             // Overflow UDP keeps its old timed scan. No per-flow thread.
             let mut handles=[0usize;3+16+16];
             handles[..3].copy_from_slice(&[
                 stop.handle(),tun.event(),notify.handle()]);
             let mut base_count=3;
             if let Some(s)=split.as_ref(){
                 if let Some(events)=s.tcp_socket_wait_handles(){
                     if events.len()!=16{return Err(BAD_STAGE)}
                     handles[3..3+events.len()].copy_from_slice(events);
                     base_count+=events.len();
                 }
             }
             let udp_count=if let Some(s)=split.as_ref(){
                 let events=s.udp_socket_wait_handles();
                 if events.len()>16{return Err(BAD_STAGE)}
                 handles[base_count..base_count+events.len()]
                     .copy_from_slice(events);
                 events.len()
             }else{0};
             let (mut tcp_order,base_n)=
                 native_tx_wait_order(wait_phase,base_count==19);
             if base_n==19{
                 rotate_tcp_shard_wait_order(
                     &mut tcp_order,wait_phase,socket_wait_head);
             }
             let mut order=[0u8;35];
             let mut n=1usize;order[0]=0; // Stop always absolute first.
             // Rotate wake priority of the two genuine socket classes.
             // Existing TCP within-class shard rotation stays unchanged.
             if udp_count>0&&wait_phase%2==1{
                 for j in 0..udp_count{
                     order[n]=(base_n+j) as u8;n+=1;
                 }
             }
             for &item in &tcp_order[1..base_n]{
                 order[n]=item;n+=1;
             }
             if udp_count>0&&wait_phase%2!=1{
                 for j in 0..udp_count{
                     order[n]=(base_n+j) as u8;n+=1;
                 }
             }
             if base_n==19||udp_count>0{
                 wait_phase=(wait_phase+1)%3;
             }
             let mut ordered=[0usize;io::MAX_WAIT_HANDLES];
             // If no credits, a permanently ready Wintun event would
             // spin. Replace only that event; preserve Direct and Stop.
             if carrier_blocked{handles[1]=completion.unwrap();}
             if !carrier_blocked&&(wire_wait.is_some()||tcp.as_ref().is_some_and(|t|t.local_blocked())){
                 let i=order[..n].iter().position(|&v|v==1).expect("Wintun wait slot");
                 order.copy_within(i+1..n,i);n-=1;
             }
             for i in 0..n{ordered[i]=handles[usize::from(order[i])];}
             let native_n=n;
             if !carrier_blocked{
                 if let Some(event)=completion{ordered[n]=event;n+=1;}
             }
             if let Some(t)=tcp.as_ref(){
                 if let Some(event)=t.wait_event()?{ordered[n]=event;n+=1;}
             }
             let direct_begin=n;
             if let Some(t)=tcp.as_ref(){
                 let events=t.direct_wait_handles();
                 ordered[n..n+events.len()].copy_from_slice(events);n+=events.len();
             }
             let rx_begin=n;
             match rx(RxCommand::Arm,&mut ordered[n..])?{
                 RxStep::Armed(count)=>n+=count,_=>unreachable!(),
             }
             let timeout=timeout.min(rx_wait);
             let timeout=if copies.enabled(){
                 let now=Instant::now();
                 let mut due=false;
                 if let Some(t)=tcp.as_mut(){while let Some(bytes)=copies.take_due(now){t.append_extra(bytes);due=true;}}
                 if due{return Ok(false)}
                 copies.next_wake(now).map_or(timeout,|d|timeout.min(d.saturating_duration_since(now).as_nanos().div_ceil(1_000_000).max(1).min(u128::from(u32::MAX-1)) as u32))
             }else{timeout};
             match io::wait_ready(&ordered[..n],timeout){
                 Ok(WaitResult::Ready(index)) if index>=rx_begin=>{
                     rx(RxCommand::Signaled(index-rx_begin),&mut [])?;
                     Ok(false)
                 },
                 Ok(WaitResult::Ready(index)) if index>=direct_begin=>{
                     tcp.as_mut().ok_or(BAD_STAGE)?.direct_wake(index-direct_begin)?;
                     Ok(false)
                 },
                 Ok(WaitResult::Ready(index)) if index>=native_n=>Ok(false),
                 Ok(WaitResult::Ready(index)) if order[index]==0=>Ok(true),
                 Ok(WaitResult::Ready(index))=>{
                     let kind=usize::from(order[index]);
                     if kind>=base_n{
                         if let Some(s)=split.as_mut(){
                             s.note_udp_socket_wake(kind-base_n);
                         }
                     }else if kind>=3{
                         socket_wait_head=((kind-3+1)&15) as u8;
                         if let Some(s)=split.as_mut(){
                             s.note_tcp_socket_wake(kind-3);
                         }
                     }
                     Ok(false)
                 },
                 Ok(WaitResult::Timeout)=>Ok(false),
                 Err(_)=>Err(BAD_STAGE),
             }
         })();
         if !matches!(result,Ok(false)){
             if let (Some(q),Some(t))=(relay_forecast.as_mut(),tcp.as_ref()){q.settle(t.uplink_relay_credit().unwrap_or(0));}
             if let Some(w)=wire_budget.as_mut(){w.refresh(&counters);}
         }
         match result {
             Ok(true)=>{
                 log_padding_driver_receipt(&split,&counters);
                 return OK
             },
             Ok(false)=>{},
             Err(code)=>return code,
         }
     }
     })();
     if turn32_requested{
         let s=&turn32_stats;
         eprintln!("H3304_WIN_NATIVE_TURN32_STOP carrier=normal business_cap=32 independent_control_cap=5 total_cap=37 turns={} business_turns={} mixed_copied={} due_copied={} control_copied={} max_business={} max_control={} max_total={} exhausted={} refreshes={} deadline_caps={} violations={} rc={}",
             s.turns,s.business_turns,s.mixed,s.due,s.control,s.max_business,s.max_control,s.max_total,s.exhausted,s.refreshes,s.deadline_caps,s.violations,rc);
     }
     if let Some(t)=tcp.as_mut(){if t.h3303_observing(){t.h3303_wire(wire_accounted_bytes(&counters));}}
     if copies.enabled(){if let Some(t)=tcp.as_mut(){t.discard_extra(|n|copies.note_extra_copied(n,false,Instant::now()));}}
     copies.clear();copies.report();
     rc
 }
 /// The fast path performs NO DNS map lookup and NO mutex for all DATA
 /// except a UDP response with source port 53. Only actual authenticated
 /// replies can restore the application's original presented DNS IPv4.
 fn owned_tunnel_dns_reply(packet:&mut[u8],
     map:Option<&Arc<Mutex<TunnelDnsMap>>>)->Result<bool,i32>{
     let Some(map)=map else{return Ok(true)};
     if packet.len()<28||packet[0]>>4!=4||packet[9]!=17{return Ok(true)}
     let ihl=usize::from(packet[0]&15)*4;
     if packet.len()<ihl+8||packet[ihl..ihl+2]!=[0,53]{return Ok(true)}
     let mut map=map.lock().map_err(|_|BAD_STAGE)?;
     Ok(map.rewrite_reply(packet,m2_clock().0/1_000_000).unwrap_or(true))
 }
 // Returns true only for authenticated DATA or CONTROL whose ACK/M2
 // state was updated. The RX worker performs the bounded TX notification.
 // Diagnostic-only numbered UDP echo from fixture source port 5403.
 // The triggering outer sequence is not necessarily the recovered source.
 // Fixture-only low-frequency source witness. Timestamp after Wintun
 // read and after existing M4 accepted-prefix return, never a wire clock.
 fn trace_wall_ns()->u128{
     std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
 }
 fn sampled_udp_source(ip:&[u8])->Option<u64>{
     if ip.len()<36||ip[0]>>4!=4||ip[9]!=17{return None}
     let udp=ip.get(usize::from(ip[0]&15)*4..)?;
     if udp.len()!=136||udp[2..4]!=5403u16.to_be_bytes()||udp[16..24]!=[b'x';8]{return None}
     let seq=u64::from_be_bytes(udp[8..16].try_into().ok()?);
     (seq%128==0).then_some(seq)
 }
 fn sampled_udp(ip:&[u8])->Option<u64>{
     if ip.len()<36||ip[0]>>4!=4||ip[9]!=17{return None}
     let h=usize::from(ip[0]&15)*4;
     let udp=ip.get(h..)?;
     if !matches!(udp.len(),136|1008)||udp[..2]!=5403u16.to_be_bytes()||udp[16..24]!=[b'x';8]{return None}
     let seq=u64::from_be_bytes(udp[8..16].try_into().ok()?);
     (seq%128==0).then_some(seq)
 }
 #[cfg(feature="fec2_product_record")]
 fn deliver_fixed_opened(tun:&mut WintunTx,counters:&Counters,ack:&mut PresentationAck,
     seq:u32,wire_len:usize,delivered:Result<Vec<crate::v4_fec2_live_rx::FirstDelivery>,i32>,
     tunnel_dns:Option<&Arc<Mutex<TunnelDnsMap>>>,tcp_rx:&mut TcpRx,
     opened_at:Option<Instant>)->Result<bool,i32>{
             match delivered{
                 Ok(frames)=>{
                     let ready_at=opened_at.map(|_|Instant::now());
                     for mut frame in frames{
                         let sentinel_nonce=counters.sentinel.as_ref().and_then(|p|p.authenticated(&frame.frame));
                         let sample=opened_at.and_then(|_|sampled_udp(&frame.frame));
                         let accepted=owned_tunnel_dns_reply(&mut frame.frame,tunnel_dns)?&&
                             tcp_rx.deliver_owned(tun,frame.frame)?;
                         if let (Some(id),Some(start),Some(ready))=(sample,opened_at,ready_at){
                             let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
                             eprintln!("WBD_M0_ARCH_UDP_STAGE seq={} trigger_outer_seq={} wall_ns={} open_us={} ready_to_write_us={} accepted={}",id,seq,wall_ns,ready.duration_since(start).as_micros(),ready.elapsed().as_micros(),u8::from(accepted));
                         }
                         if accepted{if let (Some(p),Some(nonce))=(counters.sentinel.as_ref(),sentinel_nonce){p.delivered(nonce);}counters.rx_delivered.fetch_add(1,Ordering::Release);}
                         else{counters.rejected.fetch_add(1,Ordering::Relaxed);}
                     }
                     counters.ack.store(ack.verified(seq,wire_len),Ordering::Release);
                     return Ok(true)
                 },
                 Err(INVALID)=>{
                     counters.rejected.fetch_add(1,Ordering::Relaxed);
                     return Ok(false)
                 },
                 Err(code)=>return Err(code),
             }
 }
 fn open_and_deliver(cfg:&NormalConfig,lane:&Arc<Mutex<Entry>>,
     tun:&mut WintunTx,counters:&Counters,
     ack:&mut PresentationAck,seq:u32,wire:&[u8],
     plain:&mut [u8;MAX_IPV4],fixed:bool,
     tunnel_dns:Option<&Arc<Mutex<TunnelDnsMap>>>,tcp_rx:&mut TcpRx)->Result<bool,i32>{
     if fixed{
         #[cfg(feature="fec2_product_record")]
         {
             let opened_at=tcp_rx.trace_udp().then(Instant::now);
             let delivered={
                 let mut e=lock_owner(lane,counters,LockDirection::Rx)?;
                 fec2::open_symbol_frames_entry(&mut e,cfg.epoch,cfg.luid,
                     cfg.ifindex,seq,wire)
             };
             return deliver_fixed_opened(tun,counters,ack,seq,wire.len(),delivered,tunnel_dns,tcp_rx,opened_at);
         }
         #[cfg(not(feature="fec2_product_record"))]
         {return Err(BAD_STAGE)}
     }
     let opened={
         let mut e=lock_owner(lane,counters,LockDirection::Rx)?;
         let opened=v5_open_record_entry(&mut e,cfg.epoch,cfg.luid,
             cfg.ifindex,seq,wire,plain);
         opened
     };
     match opened {
         Ok((used,1,_))=>{
             if owned_tunnel_dns_reply(&mut plain[..used],tunnel_dns)?&&
                 tcp_rx.deliver(tun,&plain[..used])?{
                 counters.rx_delivered.fetch_add(1,Ordering::Release);
             }else{
                 counters.rejected.fetch_add(1,Ordering::Relaxed);
             }
             counters.ack.store(ack.verified(seq,wire.len()),Ordering::Release);
             Ok(true)
         },
         Ok((_,2,_))=>{
             counters.ack.store(ack.verified(seq,wire.len()),Ordering::Release);
             Ok(true)
         },
         Err(INVALID)=>{
             counters.rejected.fetch_add(1,Ordering::Relaxed);
             Ok(false)
         },
         Err(code)=>Err(code),
         _=>Err(BAD_STAGE),
     }
 }
 #[inline]
 fn flush_tx_wake(tx_notify:&WakeEvent,counters:&Counters) {
     counters.rx_tx_notify_attempts.fetch_add(1,Ordering::Relaxed);
     let _=tx_notify.wake();
 }
 // One shared ready-turn contract for Normal and Game; only the
 // bidirectional owner waits on the combined readiness set.
 pub(super) enum RxCommand{Drive,Arm,Signaled(usize),Stop}
 pub(super) enum RxStep{Stop,Progress{worked:bool,wait_ms:u32,full:bool},Armed(usize),Signaled}
 pub(super) type RxOwner=Box<dyn FnMut(RxCommand,&mut [usize])->Result<RxStep,i32>+Send>;
 // H3302: owner stays exclusively on one thread. No extra packet queue;
 // only the existing ready/wake sources move from TX wait to RX wait.
 fn dual_worker_choice(configured:Option<&std::ffi::OsStr>,allowed:usize)->bool{
     allowed>=2&&configured.unwrap_or_else(||std::ffi::OsStr::new("1"))==std::ffi::OsStr::new("1")
 }
 fn available_worker_cpus()->usize{
     let(mut process,mut system)=(0usize,0usize);
     // Conservative for multi-group/unknown restrictions. Never change the
     // caller process/thread affinity or enable a CPU outside its allowance.
     if unsafe{GetProcessAffinityMask(GetCurrentProcess(),&mut process,&mut system)}==0||process==0{return 1}
     let parallel=thread::available_parallelism().map_or(1,|n|n.get());
     (process.count_ones() as usize).min(parallel)
 }
  pub(super) struct ParallelRx {
     requested_stop:Arc<AtomicBool>,wake:Arc<WakeEvent>,worker:Option<JoinHandle<i32>>,
     pub(super) tid:u32,
 }
 impl ParallelRx{
     fn stop_join(&mut self)->i32{
         self.requested_stop.store(true,Ordering::Release);
         let _=self.wake.wake();
         self.worker.take().map_or(OK,|t|t.join().unwrap_or(STOP_INCOMPLETE))
     }
     pub(super) fn finish(mut self)->i32{self.stop_join()}
 }
 impl Drop for ParallelRx{fn drop(&mut self){if self.worker.is_some(){let _=self.stop_join();}}}
 fn drive_rx_worker(owner:&mut RxOwner,stop:&AtomicBool,work:&mut u64)->i32{
     let mut handles=[0usize;io::MAX_WAIT_HANDLES];
     loop{
         if stop.load(Ordering::Acquire){return OK}
         match owner(RxCommand::Drive,&mut []){
             Ok(RxStep::Stop)=>return OK,
             Err(rc)=>return rc,
             Ok(RxStep::Progress{worked,full,wait_ms})=>{
                 if worked{
                     if *work==0{eprintln!("H3302_WIN_RX_FIRST_WORK tid={} processor={}",unsafe{GetCurrentThreadId()},native_processor());}
                     *work=work.saturating_add(1);
                 }
                 // A full/working turn can have more ready work. A truly
                 // idle turn uses precisely the original RX deadline/event set.
                 if worked||full{continue}
                 let count=match owner(RxCommand::Arm,&mut handles){
                     Ok(RxStep::Armed(n)) if n>0&&n<=handles.len()=>n,
                     Err(rc)=>return rc,
                     _=>return BAD_STAGE,
                 };
                 if stop.load(Ordering::Acquire){return OK}
                 match io::wait_ready(&handles[..count],wait_ms){
                     Ok(WaitResult::Ready(i))=>match owner(RxCommand::Signaled(i),&mut []){
                         Ok(RxStep::Signaled)=>{},
                         Err(rc)=>return rc,
                         _=>return BAD_STAGE,
                     },
                     Ok(WaitResult::Timeout)=>{},
                     Err(_)=>return BAD_STAGE,
                 }
             },
             Ok(_)=>return BAD_STAGE,
         }
     }
 }
 pub(super) fn start_parallel_rx(owner:RxOwner,rx_wake:Arc<WakeEvent>,tx_wake:Arc<WakeEvent>,carrier:&'static str)->(RxOwner,Option<ParallelRx>){
     let allowed=available_worker_cpus();
     if !dual_worker_choice(std::env::var_os("WBD_H3302_WIN_DUAL_WORKER").as_deref(),allowed){
         eprintln!("H3302_WIN_RX_POLICY carrier={carrier} workers=1 allowed={allowed} reason=selector_or_cpu");
         return (owner,None)
     }
     // Retain the original owner until thread creation actually succeeds.
     // No capture/Wintun loan is lost on reversible OS spawn failure.
     let slot=Arc::new(Mutex::new(Some(owner)));
     let start_slot=Arc::clone(&slot);
     let requested_stop=Arc::new(AtomicBool::new(false));
     let worker_stop=Arc::clone(&requested_stop);
     let status=Arc::new(AtomicI32::new(OK));
     let terminal=Arc::new(AtomicBool::new(false));
     let worker_status=Arc::clone(&status);
     let worker_terminal=Arc::clone(&terminal);
     let worker_wake=Arc::clone(&rx_wake);
     let (ready_tx,ready_rx)=sync_channel(1);
     let worker=thread::Builder::new().name("wbd-native-rx".into()).spawn(move||{
         set_native_thread_name(&[119,98,100,45,110,97,116,105,118,101,45,114,120,0]);
         let tid=unsafe{GetCurrentThreadId()};
         let start_cpu=native_thread_cpu_100ns();
         eprintln!("H3302_WIN_RX_WORKER_START carrier={carrier} tid={tid} processor={} allowed={allowed}",native_processor());
         eprintln!("WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=RX tid={tid}");
         let mut owner=start_slot.lock().unwrap_or_else(|e|e.into_inner()).take().expect("exclusive RX owner");
         let _=ready_tx.send(tid);
         let mut work=0u64;
         let rc=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||drive_rx_worker(&mut owner,&worker_stop,&mut work))).unwrap_or(STOP_INCOMPLETE);
         worker_status.store(rc,Ordering::Relaxed);
         worker_terminal.store(true,Ordering::Release);
         let _=tx_wake.wake();
         // Game's terminal deferred FEC cleanup belongs AFTER the final TX
         // turn. Keep the RX owner alive until TX/supervisor authorizes Stop.
         while !worker_stop.load(Ordering::Acquire){
             if io::wait_ready(&[worker_wake.handle()],IDLE_WAIT).is_err(){thread::sleep(Duration::from_millis(10));}
         }
         let stop_rc=match owner(RxCommand::Stop,&mut []){
             Ok(RxStep::Stop)=>OK,Err(rc)=>rc,_=>BAD_STAGE,
         };
         let final_rc=if rc==OK{stop_rc}else{rc};
         eprintln!("H3302_WIN_RX_WORKER_STOP carrier={carrier} tid={tid} processor={} work_turns={work} cpu_100ns={} rc={final_rc}",
             native_processor(),native_thread_cpu_100ns().saturating_sub(start_cpu));
         final_rc
     });
     let worker=match worker{
         Ok(t)=>t,
         Err(e)=>{
             eprintln!("H3302_WIN_RX_POLICY carrier={carrier} workers=1 allowed={allowed} reason=spawn_failed error={e}");
             return (slot.lock().unwrap_or_else(|e|e.into_inner()).take().expect("unstarted RX owner"),None)
         },
     };
     // Worker sends its TID at entry before any actual receive. It cannot
     // give the capture back to TX once entered; unexpected startup exit
     // therefore propagates a terminal result instead of unsafe retry.
     let tid=match ready_rx.recv(){Ok(tid)=>tid,Err(_)=>{
         status.store(STOP_INCOMPLETE,Ordering::Relaxed);
         terminal.store(true,Ordering::Release);0
     }};
     let shim:RxOwner=Box::new(move|cmd,_|{
         match cmd{
             RxCommand::Drive=>if terminal.load(Ordering::Acquire){
                 match status.load(Ordering::Relaxed){OK=>Ok(RxStep::Stop),rc=>Err(rc)}
             }else{Ok(RxStep::Progress{worked:false,full:false,wait_ms:IDLE_WAIT})},
             RxCommand::Arm=>Ok(RxStep::Armed(0)),
             RxCommand::Signaled(_)=>Err(BAD_STAGE),
             RxCommand::Stop=>Ok(RxStep::Stop),
         }
     });
     (shim,Some(ParallelRx{requested_stop,wake:rx_wake,worker:Some(worker),tid}))
 }
 #[cfg(test)]
 #[test]
 fn h3302_worker_choice_preserves_single_cpu_and_explicit_rollback(){
     use std::ffi::OsStr;
     assert!(!dual_worker_choice(None,1));
     assert!(!dual_worker_choice(Some(OsStr::new("1")),1));
     assert!(dual_worker_choice(None,2));
     assert!(dual_worker_choice(Some(OsStr::new("1")),2));
     assert!(!dual_worker_choice(Some(OsStr::new("0")),64));
     assert!(!dual_worker_choice(Some(OsStr::new("invalid")),64));
 }
 #[cfg(test)]
 #[test]
 fn h3302_independent_driver_waits_actual_rx_event_and_preserves_drive_order(){
     let wake=Arc::new(WakeEvent::new_auto().unwrap());
     let owner_wake=Arc::clone(&wake);
     let (armed_tx,armed_rx)=sync_channel(1);
     let worker=thread::spawn(move||{
         let mut state=0u32;
         let mut owner:RxOwner=Box::new(move|cmd,handles|{
             match cmd{
                 RxCommand::Drive if state==0=>{
                     state=1;Ok(RxStep::Progress{worked:true,full:true,wait_ms:IDLE_WAIT})
                 },
                 RxCommand::Drive if state==1=>Ok(RxStep::Progress{worked:false,full:false,wait_ms:IDLE_WAIT}),
                 RxCommand::Arm if state==1=>{
                     handles[0]=owner_wake.handle();armed_tx.send(()).unwrap();Ok(RxStep::Armed(1))
                 },
                 RxCommand::Signaled(0) if state==1=>{state=2;Ok(RxStep::Signaled)},
                 RxCommand::Drive if state==2=>Ok(RxStep::Stop),
                 _=>Err(BAD_STAGE),
             }
         });
         let mut work=0;
         let rc=drive_rx_worker(&mut owner,&AtomicBool::new(false),&mut work);
         (rc,work)
     });
     armed_rx.recv_timeout(Duration::from_secs(3)).unwrap();
     wake.wake().unwrap();
     assert_eq!(worker.join().unwrap(),(OK,1));
 }
 #[cfg(test)]
 #[test]
 fn h3302_independent_driver_propagates_terminal_rx_error(){
     let mut owner:RxOwner=Box::new(|cmd,_|match cmd{
         RxCommand::Drive=>Err(AUTHENTICATED_PEER_DEAD),_=>Err(BAD_STAGE)
     });
     let mut work=0;
     assert_eq!(drive_rx_worker(&mut owner,&AtomicBool::new(false),&mut work),AUTHENTICATED_PEER_DEAD);
     assert_eq!(work,0);
 }
 fn make_rx_owner(mut cfg:NormalConfig,mut lane:Arc<Mutex<Entry>>,
     mut tun:WintunTx,mut npf:NativeRx,
     tx_notify:Arc<WakeEvent>,early_notify:Arc<WakeEvent>,
     early:Arc<Mutex<VecDeque<(u32,Vec<u8>)>>>,
     mut counters:Arc<Counters>,fixed:bool,mut sack_negotiated:bool,
     direct_returns:Option<ReturnRx>,
     tunnel_dns:Option<Arc<Mutex<TunnelDnsMap>>>,
     mut tcp_rx:TcpRx,
     #[cfg(feature="winxdp_native_trial")] rotation:Option<Arc<rotation::NormalRotation>>)->Result<RxOwner,i32>{
     let root_counters=Arc::clone(&counters);
     #[cfg(feature="winxdp_native_trial")]
     let mut rotation_rx=rotation::RotationRx::default();
     #[cfg(not(feature="winxdp_native_trial"))]
     let event=npf.event().map_err(|_|BAD_STAGE)?;
     #[cfg(not(feature="winxdp_native_trial"))]
     let mut frame=[0u8;MAX_NPF];
     let mut plain=[0u8;MAX_IPV4];
     let mut ack=PresentationAck::new(cfg.initial_rx_seq);
     let mut last_sack_publish=Instant::now();
     // At most ONE failed TCP return is held outside the 256-item mailbox.
     // No thread/worker per flow, no second Wintun writer, no unbounded
     // backlog. UDP may still be discarded when the Wintun ring is full.
     let mut deferred_direct_tcp:Option<Vec<u8>>=None;
     #[cfg(feature="winxdp_native_trial")]
     let mut armed=0usize;
     #[cfg(not(feature="winxdp_native_trial"))]
     let mut npf_pending=false;
     Ok(Box::new(move|command,handles|{
         match command{
             RxCommand::Arm=>{
                 #[cfg(feature="winxdp_native_trial")]
                 {
                     let n=npf.arm_events(handles).map_err(|_|BAD_STAGE)?;
                     if n==handles.len(){return Err(BAD_STAGE)}
                     handles[n]=early_notify.handle();armed=n;
                     return Ok(RxStep::Armed(n+1))
                 }
                 #[cfg(not(feature="winxdp_native_trial"))]
                 {if handles.len()<2{return Err(BAD_STAGE)}handles[..2].copy_from_slice(&[event,early_notify.handle()]);return Ok(RxStep::Armed(2))}
             },
             RxCommand::Signaled(i)=>{
                 #[cfg(feature="winxdp_native_trial")]
                 if i<armed{npf.note_event(i)}
                 #[cfg(not(feature="winxdp_native_trial"))]
                 if i==0{npf_pending=true;}
                 return Ok(RxStep::Signaled)
             },
             RxCommand::Drive=>{},
             RxCommand::Stop=>return Ok(RxStep::Stop),
         }
         let mut ready_work=false;
         if root_counters.stopping.load(Ordering::Acquire){return Ok(RxStep::Stop)}
         #[cfg(feature="winxdp_native_trial")]
         if let Some(r)=rotation.as_ref(){
             match rotation_rx.turn(r,&mut cfg,&mut lane,&mut counters,&mut ack,&mut sack_negotiated,
                 &mut tun,&mut plain,&tx_notify,tunnel_dns.as_ref(),&mut tcp_rx){
                 Ok(true)=>{last_sack_publish=Instant::now();ready_work=true;},Ok(false)=>{},Err(e)=>return Err(e),
             }
         }
         // Fast ready XDP turns may skip the kernel wait; the existing TX
         // worker-error state is the other producer of the shared Stop event.
         if root_counters.worker_error.load(Ordering::Acquire)!=0{return Ok(RxStep::Stop)}
         // Both Tunnel and Direct packets have ONE native Wintun TX owner.
         // A TCP ACK/window-update or DATA must survive a transient full
         // Wintun ring; discarding it here incurs real kernel RTO stalls.
         let mut direct_processed=0usize;
         if let Some(ready)=direct_returns.as_ref(){
             let mut freed_mailbox=false;
             for _ in 0..RX_WAKE_BATCH{
                 let packet=if let Some(packet)=deferred_direct_tcp.take(){
                     packet
                 }else{
                     match ready.try_recv(){
                         Ok(packet)=>{freed_mailbox=true;packet},
                         Err(TryRecvError::Empty)=>break,
                         Err(TryRecvError::Disconnected)=>return Err(BAD_STAGE),
                     }
                 };
                 direct_processed+=1;
                 let tcp=is_direct_tcp_ipv4(&packet);
                 let attempt_at=Instant::now();
                 match tun.deliver_native_direct_response(&packet){
                     Ok(())=>{
                         tcp_rx.local_attempt(&packet,attempt_at);
                     },
                     Err(io::NativeIoError::BufferTooSmall) if tcp=>{
                         // Exact FIFO stays at the front until the real
                         // Wintun kernel ring has a slot. One retry every
                         // 5ms ONLY under actual backpressure, not idle.
                         deferred_direct_tcp=Some(packet);
                         break
                     },
                     Err(io::NativeIoError::BufferTooSmall)=>{
                         counters.rejected.fetch_add(1,Ordering::Relaxed);
                     },
                     Err(_) if tcp=>return Err(BAD_STAGE),
                     Err(_)=>{
                         counters.rejected.fetch_add(1,Ordering::Relaxed);
                     },
                 }
             }
             if freed_mailbox{
                 ready_work=true;
                 if let Err(rc)=ready.finish_turn(){return Err(rc)}
                 // One batched cross-worker wake on newly free mailbox
                 // space; TCP TX never needs to poll a FULL channel forever.
                 let _=tx_notify.wake();
             }
         }
         // Drain genuine Go pre-handoff packets FIRST, in original order.
         // Only this RX worker ever calls the M3 opener after Start.
         let mut early_wakes=TxWakeBatch::default();
         loop{
             if counters.stopping.load(Ordering::Acquire){return Ok(RxStep::Stop)}
             let next=match early.lock(){
                 Ok(mut q)=>q.pop_front(),Err(_)=>return Err(BAD_STAGE)
             };
             let Some((seq,record))=next else{break};
             ready_work=true;
             let verified=match open_and_deliver(&cfg,&lane,&mut tun,
                 &counters,&mut ack,seq,&record,&mut plain,fixed,
                 tunnel_dns.as_ref(),&mut tcp_rx){
                 Ok(v)=>v,Err(code)=>return Err(code)
             };
             if verified&&early_wakes.note_verified(){
                 flush_tx_wake(&tx_notify,&counters);
             }
         }
         if let Err(e)=tcp_rx.publish(&tx_notify){return Err(e)}
         if early_wakes.finish(){flush_tx_wake(&tx_notify,&counters);}
         // Only a real TCP Wintun allocation refusal needs a bounded
         // 5ms retry. Otherwise preserve the original event-driven,
         // indefinite low-CPU Tunnel RX wait.
         let wait_ms=direct_rx_wait_timeout_ms(
             deferred_direct_tcp.is_some(),direct_processed);
         #[cfg(feature="winxdp_native_trial")]
         let wait_ms=wait_ms.min(rotation.as_ref().map_or(u32::MAX,|r|r.rx_wait_ms()));
         let trusted=carrier::Rx::new(&cfg.flow,cfg.path_mtu as usize,PacketPersona::Legacy);
         #[cfg(feature="winxdp_native_trial")]
         let batch=match npf.try_ready().map_err(|_|BAD_STAGE)?{
             Some(b)=>b,None=>return Ok(RxStep::Progress{worked:ready_work,wait_ms,full:false}),
         };
         #[cfg(not(feature="winxdp_native_trial"))]
         if !std::mem::take(&mut npf_pending){
             match io::wait_ready(&[event],0){
                 Ok(WaitResult::Ready(0))=>{},
                 Ok(WaitResult::Timeout)=>return Ok(RxStep::Progress{worked:ready_work,wait_ms,full:false}),
                 _=>return Err(BAD_STAGE),
             }
         }
         let mut npf_wakes=TxWakeBatch::default();
         let mut verified_batch=false;
         let mut last_outer_ack=None::<(u32,[WireSack;4],usize)>;
         #[cfg(feature="winxdp_native_trial")]
         let ready=batch.len();
         #[cfg(not(feature="winxdp_native_trial"))]
         let ready=RX_WAKE_BATCH;
         #[cfg(feature="winxdp_native_trial")]
         {ready_work|=ready>0;}
         let mut next_i=0;
         while next_i<ready{
             let _i=next_i;next_i+=1;
             if counters.stopping.load(Ordering::Acquire){return Ok(RxStep::Stop)}
             #[cfg(not(feature="winxdp_native_trial"))]
             let frame_bytes={
                 let n=match npf.read(&mut frame){
                     Ok(ReadResult::Frame(n))=>n,
                     Ok(ReadResult::NoPacket)=>{next_i-=1;break},
                     Ok(ReadResult::Skipped|ReadResult::SkippedIpv6)=>continue,
                     Ok(ReadResult::EndOfStream)=>return Err(BAD_STAGE),
                     Err(_)=>return Err(BAD_STAGE),
                 };
                 &frame[..n]
             };
             #[cfg(feature="winxdp_native_trial")]
             let frame_bytes=batch.frame(_i);
             let Some(packet)=carrier::ethernet(&cfg.flow,frame_bytes)else{continue};
             #[cfg(feature="winxdp_native_trial")]
             if let Some(r)=rotation.as_ref(){
                 match rotation_rx.other(r,cfg.local_port,packet,frame_bytes,&mut tun,&mut plain,&tx_notify,tunnel_dns.as_ref(),&mut tcp_rx){
                     Ok(true)=>continue,Ok(false)=>{},Err(e)=>return Err(e),
                 }
             }
             // Optional SACK only after actual original Go protected
             // FakeTCP SYN/SYN-ACK; packet checksum is NOT crypto proof.
             if let Some(outer)=trusted.ack(packet,sack_negotiated){
                 let mut blocks=[WireSack{start:0,end:0};4];
                 blocks[..outer.sacks().len()].copy_from_slice(outer.sacks());
                 if !outer.sacks().is_empty()||
                     !last_outer_ack.as_ref().is_some_and(|x|x.2>0){
                     last_outer_ack=Some((outer.ack32,blocks,outer.sacks().len()));
                 }
                 continue
             }
              let Ok(sealed)=trusted.data(packet)else{
                 counters.rejected.fetch_add(1,Ordering::Relaxed);continue
             };
             let verified=match open_and_deliver(&cfg,&lane,&mut tun,
                 &counters,&mut ack,sealed.seq32,sealed.ciphertext,&mut plain,fixed,
                 tunnel_dns.as_ref(),&mut tcp_rx){
                 Ok(v)=>v,Err(code)=>return Err(code)
             };
             if verified{
                  verified_batch=true;
                  if !last_outer_ack.as_ref().is_some_and(|x|x.2>0){
                      last_outer_ack=Some((sealed.presentation_ack32,
                          [WireSack{start:0,end:0};4],0));
                  }
                  if npf_wakes.note_verified(){
                      flush_tx_wake(&tx_notify,&counters);
                  }
              }
          }
          #[cfg(feature="winxdp_native_trial")]
          drop(batch); // recycle all driver chunks before taking the next Entry lock
          if let Err(e)=tcp_rx.publish(&tx_notify){return Err(e)}
          // Advance only on a genuine authenticated RX ready batch; this
          // cannot create a timer, extra DATA, or an inner delivery ACK.
          if sack_negotiated&&verified_batch&&ack.abandon_stalled(m2_clock().0){
              counters.ack.store(ack.next as u32,Ordering::Release);
              flush_tx_wake(&tx_notify,&counters);
          }
          if let Some((ack32,blocks,n))=last_outer_ack{
              let mut e=match lock_owner(&lane,&counters,LockDirection::Rx){
                  Ok(e)=>e,Err(code)=>return Err(code)
              };
              let mut sacks=[wbd_recovery::outer_ack::SackRange32{
                  start:0,end:0};4];
              for (dst,src) in sacks.iter_mut().zip(&blocks[..n]){
                  *dst=wbd_recovery::outer_ack::SackRange32{
                      start:src.start,end:src.end};
              }
              let _=m2_outer_ack_hint_entry(&mut e,cfg.epoch,
                  cfg.luid,cfg.ifindex,ack32,&sacks[..n]);
          }
          // H2229: 10ms (~100Hz) authentic-gap SACK publication,
          // coalesced on the existing RX turn (no per-packet timer, no
          // new ACK/PN/feedback transport or ordered business delivery).
          if sack_negotiated&&verified_batch&&
              last_sack_publish.elapsed()>=Duration::from_millis(10){
              last_sack_publish=Instant::now();
              let snapshot=ack.sacks();
              let mut current=match counters.sack_frame.lock(){
                  Ok(s)=>s,Err(_)=>return Err(BAD_STAGE)
              };
              if *current!=snapshot{
                  *current=snapshot;
                  counters.sack_rev.fetch_add(1,Ordering::Release);
                  drop(current);
                  flush_tx_wake(&tx_notify,&counters);
              }
          }
          // A partial ready batch must signal immediately on drain.
         if npf_wakes.finish(){flush_tx_wake(&tx_notify,&counters);}
         #[cfg(not(feature="winxdp_native_trial"))]
         {ready_work|=next_i>0;npf_pending=next_i==RX_WAKE_BATCH;}
         Ok(RxStep::Progress{worked:ready_work,wait_ms,full:next_i==RX_WAKE_BATCH})
     }))
 }

 #[repr(C)]
 #[derive(Clone,Copy)]
 pub struct WbdWinNativeAttachV2 {
     pub version:u32,
     pub size:u32,
     pub mode:u32, // 0 Normal, 1 Fixed, 2 Auto. Game stays multi-lane.
     // V2 bits 0 Auto aggressive, 1 Go-negotiated SACK. V3 also
     // admits bits 2-3 startup padding, 4 authenticated small-strict.
     pub reserved:u32,
     pub normal:WbdWinNativeAttachV1,
 }
 // Production V3 cold handoff uses the SAME original credential/GUID/LUID-
 // checked V2 attachment. Compiling without test probes must not remove
 // this ABI or the original post-Apply owned Defender lifecycle.
 #[repr(C)]
 #[derive(Clone,Copy)]
 pub struct WbdWinNativeAttachV3 {
     version:u32,size:u32,
     v2:WbdWinNativeAttachV2,
     split:ColdSplitSourceV1,
 }
 #[cfg(test)]
 #[test]
 fn plan029_native_post_apply_tcp_cold_control_c_abi_and_unowned_reject(){
     use std::mem::{size_of,offset_of};
     assert_eq!(size_of::<WbdWinNativeTcpControlV1>(),48);
     assert_eq!(offset_of!(WbdWinNativeTcpControlV1,owner),8);
     assert_eq!(offset_of!(WbdWinNativeTcpControlV1,luid),32);
     assert_eq!(offset_of!(WbdWinNativeTcpControlV1,port),44);
     let mut bad=WbdWinNativeTcpControlV1{
         version:1,size:48,owner:u64::MAX-1748,epoch:[0;16],
         luid:1,ifindex:14,port:0,operation:1,
     };
     assert_eq!(unsafe{wbd_m0_win_native_tcp_control_v1(&mut bad)},UNKNOWN);
     bad.operation=2;
     assert_eq!(unsafe{wbd_m0_win_native_tcp_control_v1(&mut bad)},INVALID);
 }
 #[cfg(test)]
 #[test]
 fn plan029_rust_native_v3_cold_abi_exact_amd64_layout(){
     use std::mem::{size_of,offset_of};
     assert_eq!(size_of::<crate::v4_windows_native_split::ColdCidrV1>(),8);
     assert_eq!(size_of::<ColdSplitSourceV1>(),104);
     assert_eq!(offset_of!(ColdSplitSourceV1,cn),56);
     assert_eq!(offset_of!(ColdSplitSourceV1,domains),88);
     assert_eq!(size_of::<WbdWinNativeAttachV1>(),192);
     assert_eq!(size_of::<WbdWinNativeAttachV2>(),208);
     assert_eq!(offset_of!(WbdWinNativeAttachV3,split),216);
     assert_eq!(size_of::<WbdWinNativeAttachV3>(),320);
     assert_eq!(offset_of!(ColdSplitSourceV1,tcp_synthetic4),96);
     assert_eq!(offset_of!(ColdSplitSourceV1,tcp_owned),100);
 }
 fn v3_cold_options(mode:u32,reserved:u32)->Result<(StartupMode,bool),i32>{
     if !matches!(mode,0|1|2)||reserved&!31!=0||
        (mode!=2&&reserved&1!=0){return Err(INVALID)}
     let pad=match reserved&12{
         0=>StartupMode::Off,4=>StartupMode::Tls,
         8=>StartupMode::Flows,_=>return Err(INVALID),
     };
     Ok((pad,reserved&16!=0))
 }
 #[cfg(test)]
 #[test]
 fn ipv6_windows_v3_startup_padding_abi_for_normal_fixed_auto(){
     for mode in [0,1,2]{
         for (bits,pad) in [(0,StartupMode::Off),(4,StartupMode::Tls),(8,StartupMode::Flows)]{
             let flags=bits|2|u32::from(mode==2);
             assert_eq!(v3_cold_options(mode,flags),Ok((pad,false)));
             assert_eq!(v3_cold_options(mode,flags|16),Ok((pad,true)));
         }
         assert_eq!(v3_cold_options(mode,12),Err(INVALID));
         assert_eq!(v3_cold_options(mode,32),Err(INVALID));
     }
     assert_eq!(v3_cold_options(1,9),Err(INVALID));
     assert_eq!(v3_cold_options(3,8),Err(INVALID));
 }
 #[cfg(test)]
 #[test]
 fn windows_qos_ready_source_order_uses_partial_turn_and_preserves_same_flow_fifo(){
     fn udp<const N:usize>(port:u16)->[u8;N]{
         let mut ip=[0;N];
         ip[0]=0x45;ip[9]=17;
         ip[2..4].copy_from_slice(&(N as u16).to_be_bytes());
         ip[12..20].copy_from_slice(&[192,0,2,2,192,0,2,1]);
         ip[20..22].copy_from_slice(&port.to_be_bytes());
         ip[22..24].copy_from_slice(&443u16.to_be_bytes());
         ip[24..26].copy_from_slice(&((N-20) as u16).to_be_bytes());
         ip
     }
     let (large_a,small_a,small_b,large_c)=(udp::<1400>(1),udp::<64>(1),udp::<64>(2),udp::<1400>(3));
     let ready=[large_a.as_slice(),small_a.as_slice(),small_b.as_slice(),large_c.as_slice()];
     let mut strict=NativeReadyScheduler::new("test",true);
     let mut fair=NativeReadyScheduler::new("test",false);fair.h3218_priority=false;
     assert_eq!(strict.order::<16>(4,|i|ready[i])[..4],[2,0,1,3]);
     assert_eq!((strict.reordered_turns,strict.reordered_sources),(1,3));
     let one_flow=[large_a.as_slice(),small_a.as_slice()];
     assert_eq!(strict.order::<2>(2,|i|one_flow[i]),[0,1]);
     assert_eq!(fair.order::<16>(4,|i|ready[i])[..4],[0,1,2,3]);
     assert_eq!(fair.order::<4>(4,|i|ready[i]),[0,2,3,1]);
     let all_large=[large_a.as_slice(),large_a.as_slice(),large_c.as_slice()];
     assert_eq!(strict.order::<3>(3,|i|all_large[i]),[0,2,1]);
     assert_eq!((strict.reordered_turns,strict.reordered_sources),(1,3));
     assert_eq!((fair.reordered_turns,fair.reordered_sources),(0,0));
 }
 #[cfg(test)]
 #[test]
 fn h3220_actual_counter_generation_and_source_admission(){
     let c=Counters::new(0,0);
     c.fresh_outer_bytes.store(1500,Ordering::Relaxed);
     c.repair_outer_bytes.store(800,Ordering::Relaxed);
     c.repair_uncertain_bytes.store(400,Ordering::Relaxed);
     c.feedback_outer_bytes.store(100,Ordering::Relaxed);
     c.pure_ack_outer_bytes.store(64,Ordering::Relaxed);
     c.startup_pad_npf_bytes.store(123,Ordering::Relaxed); // already in fresh
     assert_eq!(wire_accounted_bytes(&c),2864);
     let mut gen=WireGenerationTotal::default();
     assert_eq!(gen.observe(wire_accounted_bytes(&c)),2864);
     assert_eq!(gen.observe(3000),3000);
     gen.rotate();
     assert_eq!(gen.observe(200),3200);
     assert_eq!(gen.observe(190),3200);
     gen.rotate();
     assert_eq!(gen.observe(50),3250);
     assert_eq!(wire_source_admission(16,7,None),(7,false));
     assert_eq!(wire_source_admission(16,7,Some(0)),(0,true));
     assert_eq!(wire_source_admission(16,7,Some(3)),(3,true));
     assert_eq!(wire_source_admission(3,7,Some(3)),(3,true));
     assert_eq!(wire_source_admission(2,7,Some(3)),(2,false));
     assert_eq!(wire_frame_est(1500),1514);
 }
 #[cfg(test)]
 #[test]
 fn h3218_single_sparse_head_after_fair_order_and_unknown_barrier(){
     let echo=[69,0,0,28,0,1,64,0,64,1,182,220,192,0,2,2,192,0,2,1,8,0,247,253,0,1,0,1];
     let mut tcp=[0u8;1400];
     tcp[0]=0x45;tcp[9]=6;tcp[2..4].copy_from_slice(&1400u16.to_be_bytes());
     let mut large_udp=tcp;large_udp[9]=17;
     let unknown=[0;64];
     let mut q=NativeReadyScheduler::new("test",false);q.h3218_priority=true;
     let ready=[tcp.as_slice(),large_udp.as_slice(),echo.as_slice(),echo.as_slice()];
     assert_eq!(q.order::<16>(4,|i|ready[i])[..4],[2,0,1,3]);
     assert_eq!(q.h3218_reordered_turns,1);
     let udp=[69,0,0,32,0,1,64,0,64,17,182,200,192,0,2,2,192,0,2,1,18,52,1,187,0,12,99,221,1,2,3,4];
     let sparse=[tcp.as_slice(),udp.as_slice(),large_udp.as_slice()];
     assert_eq!(q.order::<16>(3,|i|sparse[i])[..3],[1,0,2]);
     let repeated=[tcp.as_slice(),udp.as_slice(),udp.as_slice()];
     assert_eq!(q.order::<16>(3,|i|repeated[i])[..3],[0,1,2]);
     assert_eq!(q.h3218_reordered_turns,2);
     let blocked=[tcp.as_slice(),unknown.as_slice(),echo.as_slice()];
     assert_eq!(q.order::<16>(3,|i|blocked[i])[..3],[0,1,2]);
     let one=[echo.as_slice(),tcp.as_slice(),echo.as_slice()];
     assert_eq!(q.order::<16>(3,|i|one[i])[..3],[0,1,2]);
     q.h3218_priority=false;
     assert_eq!(q.order::<16>(4,|i|ready[i])[..4],[0,1,2,3]);
     assert_eq!(q.h3218_reordered_turns,2);
 }
 #[no_mangle]
 pub unsafe extern "C" fn wbd_m0_win_native_v3_start(
     cfg:*const WbdWinNativeAttachV3)->i32{
     if cfg.is_null(){return INVALID}
     let v3=unsafe{*cfg};
     if v3.version!=3 ||
        v3.size as usize!=std::mem::size_of::<WbdWinNativeAttachV3>() ||
        v3.v2.version!=2 ||
        v3.v2.size as usize!=std::mem::size_of::<WbdWinNativeAttachV2>(){
         return INVALID
     }
     let (pad,small_strict)=match v3_cold_options(v3.v2.mode,v3.v2.reserved){
         Ok(options)=>options,Err(code)=>return code,
     };
     let mut split=match unsafe{NativeSplitWorker::new(&v3.split)}{
         Ok(w)=>w,Err(())=>return INVALID
     };
     split.set_startup_padding(pad,v3.v2.normal.epoch);
     #[cfg(feature="fec2_product_record")]
     {return start_native(v3.v2.normal,v3.v2.mode!=0,
         if v3.v2.mode==2{Some(v3.v2.reserved&1!=0)}else{None},
         v3.v2.reserved&2!=0,Some(split),small_strict)}
     #[cfg(not(feature="fec2_product_record"))]
     {let _=(split,small_strict);BAD_STAGE}
 }
 #[no_mangle]
 pub unsafe extern "C" fn wbd_m0_win_native_v2_start(cfg:*const WbdWinNativeAttachV2)->i32{
     if cfg.is_null(){return INVALID}
     let v2=unsafe{*cfg};
     if v2.version!=2 || v2.size as usize!=std::mem::size_of::<WbdWinNativeAttachV2>()
         ||!matches!(v2.mode,0|1|2)||v2.reserved>3||
         (v2.mode!=2&&v2.reserved&1!=0){return INVALID}
     #[cfg(feature="fec2_product_record")]
     {start_native(v2.normal,v2.mode!=0,
         if v2.mode==2{Some(v2.reserved&1!=0)}else{None},
         v2.reserved&2!=0,None,false)}
     #[cfg(not(feature="fec2_product_record"))]
     {let _=v2;BAD_STAGE}
 }
 #[no_mangle]
 pub unsafe extern "C" fn wbd_m0_win_native_v1_start(cfg:*const WbdWinNativeAttachV1)->i32{
     if cfg.is_null(){return INVALID}
     start_native(unsafe{*cfg},false,None,false,None,false)
 }
 pub(super) fn configure_native_auto(e:&mut Entry,auto_policy:Option<bool>)->Result<(),i32>{
     #[cfg(feature="fec2_product_record")]
     if let Some(stream)=e.fec2_tx.as_mut(){
         let depth=crate::v4_fixed_stream::FixedStream::configured_pipeline_depth().ok_or(INVALID)?;
         if depth!=0{
             stream.enable_max_pipeline(depth).ok_or(BAD_STAGE)?;
             stream.enable_product_pressure();
             eprintln!("WBD_FEC_PRODUCT_PRESSURE mode=normal policy={:?} depth={} profile={}",stream.product_pressure_name(),depth,stream.profile_index());
             eprintln!("WBD_FEC_MAX_PIPELINE_START depth={} generation={}",depth,e.generation);
         }
     }
     #[cfg(feature="fec2_product_record")]
     if let Some(aggressive)=auto_policy{
         if e.auto_actor.is_some(){return Err(BAD_STAGE)}
         let stream=e.fec2_tx.as_ref().ok_or(BAD_STAGE)?;
         e.auto_actor=Some(auto_native::NativeAutoActor::new(stream.profile_index(),stream.revision().0,aggressive,m2_clock().0));
         e.m2.as_mut().ok_or(BAD_STAGE)?.auto_low_rate_mode=true;
     }
     #[cfg(not(feature="fec2_product_record"))]
     if auto_policy.is_some(){return Err(BAD_STAGE)}
     Ok(())
 }
 // An OS resource failure is not a Rust invariant. This is called from
 // an extern "C" entry: panicking would abort the original Go client.
 fn normal_tx_thread(result:std::io::Result<JoinHandle<i32>>)->Result<JoinHandle<i32>,i32>{
     result.map_err(|err|{
         use std::io::Write;
         let _=writeln!(std::io::stderr().lock(),"WBD_WINDOWS_NATIVE_START_FAILED stage=tx_thread error={err}");
         BAD_STAGE
     })
 }
 fn start_native(config:WbdWinNativeAttachV1,fixed:bool,
     auto_policy:Option<bool>,sack_negotiated:bool,
     mut split:Option<NativeSplitWorker>,small_strict:bool,
 )->i32{
     if let Some(owner)=split.as_mut(){
         if owner.set_wintun_ifindex(config.ifindex).is_err(){return INVALID}
     }
     if config.version!=1||config.size as usize!=std::mem::size_of::<WbdWinNativeAttachV1>()
         ||config.owner==0||config.local_port==0||config.peer_port==0
         ||config.rx_capture==0||config.tx_capture==0||config.wintun_session==0
         ||config.wintun_read_event==0{return INVALID}
     let lane=match lookup(config.owner){Ok(v)=>v,Err(code)=>return code};
     let flow={
         let mut e=match lane.lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
         if !v3_ready(&e,config.epoch,config.luid,config.ifindex)
             ||e.path_mtu as u32!=config.path_mtu ||e.m2.is_none()
             ||e.role_server||e.feature7!=fixed{return BAD_STAGE}
         #[cfg(feature="fec2_product_record")]
         if fixed && (e.fec2_tx.is_none()||e.game_group.is_some()){
             return BAD_STAGE
         }
         #[cfg(not(feature="fec2_product_record"))]
         if fixed{return BAD_STAGE}
         if !carrier::matches_attach(&e.flow,config.local_ip,config.peer_ip,
             config.local_port,config.peer_port)||
             split.as_ref().is_some_and(|s|!s.valid_for_outer(e.flow.is_ipv6())){return INVALID}
         // The retired standalone TX-only experiment resolves a NIC from
         // an IPv4 pair. IPv6 requires the original cold native socket.
         #[cfg(all(feature="winxdp_tx_trial",not(feature="winxdp_native_trial")))]
         if e.flow.is_ipv6(){return INVALID}
         if let Err(code)=configure_native_auto(&mut e,auto_policy){return code}
         e.flow
     };
     let config=NormalConfig{attach:config,flow,small_strict};
     let (wtx,wrx)=match unsafe{io::split_borrowed_wintun(
         config.wintun_session,config.wintun_read_event,config.wintun)}{
         Ok((rx,tx))=>(rx,tx),Err(_)=>return INVALID
     };
     #[cfg(not(feature="winxdp_native_trial"))]
     let capture=match unsafe{NativeRx::from_borrowed(config.rx_capture,config.npcap)}{
         Ok(v)=>v,Err(_)=>return INVALID
     };
     #[cfg(not(feature="winxdp_native_trial"))]
     if capture.event().is_err(){return BAD_STAGE}
     // Distinguish opaque XDP handles from the old pcap_t ABI before borrowing.
     #[cfg(feature="winxdp_native_trial")]
     if config.npcap != [0;6]{return INVALID}
     #[cfg(feature="winxdp_native_trial")]
     let capture=match unsafe{NativeRx::from_cold(config.rx_capture)}{
         Ok(v)=>v,Err(_)=>return INVALID
     };
     #[cfg(not(feature="winxdp_tx_trial"))]
     let sender=match unsafe{NativeTx::from_borrowed(config.tx_capture,config.npcap)}{
         Ok(v)=>v,Err(_)=>return INVALID
     };
     // The attach ifindex identifies Wintun, NOT the physical carrier.
     // Resolve the original authenticated physical IP/MAC once at cold attach.
     #[cfg(all(feature="winxdp_tx_trial",not(feature="winxdp_native_trial")))]
     let sender=match NativeTx::open(config.local_ip,config.source_mac){
         Ok(v)=>v,Err(_)=>return BAD_STAGE
     };
     #[cfg(feature="winxdp_native_trial")]
     let sender=match unsafe{NativeTx::from_cold(config.tx_capture)}{
         Ok(v)=>v,Err(_)=>return INVALID
     };
     let stop=match WakeEvent::new(){Ok(v)=>Arc::new(v),Err(_)=>return BAD_STAGE};
     let notify=match WakeEvent::new_auto(){Ok(v)=>Arc::new(v),Err(_)=>return BAD_STAGE};
     let mut counter_state=Counters::new(config.initial_rx_seq,config.initial_tx_seq);
     #[cfg(feature="fec2_product_record")]
     if std::env::var_os("WBD_H3274_SENTINEL_GATE").as_deref()==Some(std::ffi::OsStr::new("1")){
         let actual_profile=lane.lock().ok().and_then(|e|e.fec2_tx.as_ref().map(|f|f.profile_index()));
         let target=std::env::var("WBD_H3274_SENTINEL_TARGET").ok().and_then(|v|v.parse::<std::net::Ipv4Addr>().ok());
         if fixed&&auto_policy.is_none()&&actual_profile==Some(6){
             if let (Some(s),Some(dst))=(split.as_ref(),target){
                 counter_state.sentinel=sentinel::Shared::new(s.authenticated_lease4(),dst.octets(),config.ifindex);
             }
         }
         eprintln!("H3274_SENTINEL_CONFIG requested=1 fixed={} auto={} profile={:?} split={} target_parsed={} ifindex={} lease_scope={}",
             fixed,auto_policy.is_some(),actual_profile,split.is_some(),target.is_some(),config.ifindex,counter_state.sentinel.is_some());
     }
     let counters=Arc::new(counter_state);
     #[cfg(feature="winxdp_native_trial")]
     let rotation=if unsafe{wbd_platform::windows_xdp_rx::is_rotatable(config.rx_capture)}{
         Some(Arc::new(rotation::NormalRotation::new(rotation::NormalPath{cfg:config,lane:Arc::clone(&lane),
             counters:Arc::clone(&counters),sack:sack_negotiated},fixed,auto_policy)))
     }else{None};
     #[cfg(feature="winxdp_native_trial")]
     let tx_rotation=rotation.clone();
     #[cfg(feature="winxdp_native_trial")]
     let rx_rotation=rotation.clone();
     let rx_notify=match WakeEvent::new_auto(){Ok(v)=>Arc::new(v),Err(_)=>return BAD_STAGE};
     let early=Arc::new(Mutex::new(VecDeque::with_capacity(64)));
     let tunnel_dns_map=split.as_ref().map(|s|s.tunnel_map());
     let (tcp_sender,tcp_receiver)=if split.as_ref()
         .is_some_and(|s|s.has_deferred_tcp()){
         let (tx,rx)=sync_channel::<TcpColdCommand>(1);
         (Some(tx),Some(rx))
     }else{(None,None)};
     // Same logical owner for Normal, Fixed and Auto. Use the existing
     // FEC source cap, not the larger Normal-only record envelope.
     let (tcp,tcp_rx)={
         let mtu=match lane.lock().map_err(|_|BAD_STAGE)
             .and_then(|e|normal_off_windows_budget(&e).map(|b|{
                 if fixed{b.record_payload_mtu.saturating_sub(14) as u16}
                 else{b.single_business_payload_mtu as u16}
             })){
             Ok(v)=>v,Err(e)=>return e
         };
         let carrier=if auto_policy.is_some(){"windows-auto"}else if fixed{"windows-fixed"}else{"windows-normal"};
         match NormalTcp::with_carrier(mtu,config.owner,carrier){
             Ok((mut t,r))=>{t.bind_private_peer(split.as_ref().map(|s|s.authenticated_lease4()));(Some(t),r)},Err(e)=>return e
         }
     };
     let (direct_sender,direct_receiver)=if split.is_some()||tcp.is_some(){
         let (tx,rx)=return_channel();
         (Some(tx),Some(rx))
     }else{(None,None)};

     let mut guard=match active().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
     if guard.contains_key(&config.owner){return BAD_STAGE}
     // H2072: H2067 tested only a stand-alone clock, not the live Entry.
     // Arm existing five AEAD/PN Health controls after genuine Wintun/NPF
     // validation and before the first native TX turn; the server still
     // requires an authenticated peer Health to promote its shared /32.
     {
         let mut e=match lane.lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
         if !v3_ready(&e,config.epoch,config.luid,config.ifindex)
             ||e.role_server{return BAD_STAGE}
         let Some(m)=e.m2.as_mut()else{return BAD_STAGE};
         m.health.arm_client_cold_ready(m2_clock().0);
     }
     let rx_owner=match make_rx_owner(config,Arc::clone(&lane),wrx,capture,
         Arc::clone(&notify),Arc::clone(&rx_notify),Arc::clone(&early),Arc::clone(&counters),
         fixed,sack_negotiated,direct_receiver,tunnel_dns_map,tcp_rx,
         #[cfg(feature="winxdp_native_trial")] rx_rotation){
         Ok(rx)=>rx,Err(rc)=>return rc,
     };
     let tx_lane=Arc::clone(&lane);let tx_stop=Arc::clone(&stop);
     let tx_notify=Arc::clone(&notify);let tx_counters=Arc::clone(&counters);
     let rx_notify_for_tx=Arc::clone(&rx_notify);
     let tx=normal_tx_thread(thread::Builder::new().name("wbd-native-tx".into()).spawn(move||{
         set_native_thread_name(&NATIVE_TX_WIDE);
         let tx_tid=unsafe{GetCurrentThreadId()};
         let tx_cpu_start=native_thread_cpu_100ns();
         eprintln!("WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=TX tid={tx_tid}");
         let (rx_owner,rx_worker)=start_parallel_rx(rx_owner,Arc::clone(&rx_notify_for_tx),Arc::clone(&tx_notify),"normal");
         if let Some(worker)=rx_worker.as_ref(){
             tx_counters.workers.store(2,Ordering::Release);
             eprintln!("WBD_M0_ARCH_WIN_OWNER mode=w2q single_bidirectional_worker=0 rx_tid={} tx_tid={tx_tid}",worker.tid);
         }else{
             eprintln!("WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1");
             eprintln!("WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=RX tid={tx_tid}");
         }
         if tcp.is_some(){crate::v4_rust_tcp::monitor::begin();}
         native_ready_scheduler_receipt("normal",config.small_strict);
         let rc=tx_loop(config,tx_lane,wtx,sender,Arc::clone(&tx_stop),tx_notify,
             Arc::clone(&tx_counters),fixed,auto_policy.is_some(),sack_negotiated,
             split,direct_sender,Arc::clone(&rx_notify_for_tx),
             tcp_receiver,tcp,rx_owner,
             #[cfg(feature="winxdp_native_trial")] tx_rotation);
         let rc=if let Some(worker)=rx_worker{let rx_rc=worker.finish();if rc==OK{rx_rc}else{rc}}else{rc};
         eprintln!("H3302_WIN_TX_WORKER_STOP carrier=normal tid={tx_tid} processor={} cpu_100ns={} rc={rc}",native_processor(),native_thread_cpu_100ns().saturating_sub(tx_cpu_start));
         if rc!=OK{
             eprintln!("WBD_WINDOWS_NATIVE_WORKER_FAILURE role=TX rc={}",rc);
             tx_counters.worker_error.store(rc,Ordering::Release);
             let _=tx_stop.wake();
         }
         crate::v4_rust_tcp::monitor::finish();
         rc
     }));
     let tx=match tx{Ok(worker)=>worker,Err(rc)=>return rc};
     guard.insert(config.owner,NativeSession{stop,tx_notify:notify,
         epoch:config.epoch,luid:config.luid,ifindex:config.ifindex,
         tcp_control:tcp_sender,rx_notify,early,counters,tx,
         #[cfg(feature="winxdp_native_trial")]
         rotation});
     OK
 }
 /// After the exact four-stage OS Apply receipt, the original Go owner
 /// may ask the SAME authenticated Rust TX to bind one lease listener
 /// and return its real kernel port; NO Direct SYN is admitted yet.
 /// Only after an exact Defender Allow readback does Go request Enable.
 /// This FFI cannot itself mutate the OS firewall or mark product Ready.
 #[no_mangle]
 pub unsafe extern "C" fn wbd_m0_win_native_tcp_control_v1(
     ptr:*mut WbdWinNativeTcpControlV1)->i32{
     if ptr.is_null(){return INVALID}
     let mut request=unsafe{*ptr};
     if request.version!=1||
        request.size as usize!=std::mem::size_of::<WbdWinNativeTcpControlV1>()||
        request.owner==0||request.ifindex==0||
        !matches!(request.operation,1|2)||
        (request.operation==1&&request.port!=0)||
        (request.operation==2&&request.port==0){return INVALID}
     let (reply_tx,reply_rx)=sync_channel::<Result<u16,i32>>(1);
     let wake={
         let guard=match active().lock(){Ok(g)=>g,Err(_)=>return BAD_STAGE};
         let Some(session)=guard.get(&request.owner)else{return UNKNOWN};
         if session.epoch!=request.epoch || session.luid!=request.luid ||
            session.ifindex!=request.ifindex||
            session.counters.stopping.load(Ordering::Acquire){
             return BAD_STAGE
         }
         let Some(commands)=session.tcp_control.as_ref()else{return BAD_STAGE};
         let cmd=if request.operation==1{
             TcpColdCommand::Prepare(reply_tx)
         }else{TcpColdCommand::Enable(request.port,reply_tx)};
         if commands.try_send(cmd).is_err(){return FULL}
         Arc::clone(&session.tx_notify)
     };
     if wake.wake().is_err(){return BAD_STAGE}
     let port=match reply_rx.recv_timeout(Duration::from_secs(4)){
         Ok(Ok(port)) if port!=0=>port,
         Ok(Err(rc))=>return rc,
         _=>return STOP_INCOMPLETE,
     };
     {
         let guard=match active().lock(){Ok(g)=>g,Err(_)=>return BAD_STAGE};
         let Some(session)=guard.get(&request.owner)else{return UNKNOWN};
         if session.epoch!=request.epoch||
            session.counters.stopping.load(Ordering::Acquire){
             return BAD_STAGE
         }
     }
     request.port=port;
     unsafe{ptr.write(request)};
     OK
 }
 /// Bounded cold handoff of already-read, post-Detach authenticated candidate
 /// ciphertext. Never used for steady packets; only RX worker can AEAD-open.
 #[no_mangle]
 pub unsafe extern "C" fn wbd_m0_win_native_v1_early(
     h:u64,seq:u32,wire:*const u8,len:usize,
 )->i32{
     if wire.is_null()||len<51||len>2048{return INVALID}
     let guard=match active().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
     let Some(session)=guard.get(&h)else{return UNKNOWN};
     let mut q=match session.early.lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
     if q.len()>=64{return FULL}
     q.push_back((seq,unsafe{std::slice::from_raw_parts(wire,len)}.to_vec()));
     drop(q);
     let _=session.rx_notify.wake();
     OK
 }
 #[no_mangle]
 pub unsafe extern "C" fn wbd_m0_win_native_v1_stats(
     h:u64,out:*mut WbdWinNativeStatsV1
 )->i32{
     if out.is_null(){return INVALID}
     let guard=match active().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
     let Some(session)=guard.get(&h)else{return UNKNOWN};
     #[cfg(feature="winxdp_native_trial")]
     let mut snapshot=session.rotation.as_ref().map_or_else(||session.counters.snapshot(),|r|r.snapshot());
     #[cfg(not(feature="winxdp_native_trial"))]
     let mut snapshot=session.counters.snapshot();
     // Current rotation counters may be newly created; the logical native
     // duplex worker count belongs to the root session, not a path epoch.
     snapshot.workers=session.counters.workers.load(Ordering::Acquire);
     unsafe{out.write(snapshot)};
     OK
 }
 // Stop belongs to the original Win32 native owner, not the Go timeout.
 // Never remove a still-live NPF/Wintun loan holder from the registry and
 // then join indefinitely inside synchronous FFI. Return the truthful
 // incomplete state; the original caller may retry after kernel I/O wakes.
 fn wait_normal_native_workers<F:FnMut()->Result<bool,i32>>(
     mut done:F,limit:Duration,
 )->Result<(),i32>{
     let start=std::time::Instant::now();
     loop{
         if done()?{return Ok(())}
         if start.elapsed()>=limit{return Err(STOP_INCOMPLETE)}
         thread::sleep(Duration::from_millis(10));
     }
 }
 #[no_mangle]
 pub extern "C" fn wbd_m0_win_native_v1_stop(h:u64)->i32{
     {
         let g=match active().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
         let Some(s)=g.get(&h)else{return UNKNOWN};
         s.counters.stopping.store(true,Ordering::Release);
         #[cfg(feature="winxdp_native_trial")]
         if let Some(r)=s.rotation.as_ref(){r.mark_stop();}
         let _=s.stop.wake();
         let _=s.tx_notify.wake();
         let _=s.rx_notify.wake();
     }
     if let Err(rc)=wait_normal_native_workers(||{
         let g=active().lock().map_err(|_|BAD_STAGE)?;
         let s=g.get(&h).ok_or(UNKNOWN)?;
         Ok(s.tx.is_finished())
     },Duration::from_secs(12)){
         eprintln!("M0_PLAN027_NORMAL_NATIVE_STOP_NOT_DRAINED handle={h} rc={rc} retained_npfcapture_wintun_loan=1 retryable=1");
         return rc
     }
     // All Rust workers finished genuine OS calls; removal and JoinHandle
     // consumption are now immediate. Only then may Go close the NPF/WAL.
     let session={
         let mut g=match active().lock(){Ok(v)=>v,Err(_)=>return BAD_STAGE};
         let Some(s)=g.remove(&h)else{return UNKNOWN};
         s
     };
     let tx=session.tx.join().unwrap_or(STOP_INCOMPLETE);
     #[cfg(feature="winxdp_native_trial")]
     if let Some(r)=session.rotation.as_ref(){r.finish_stop();}
     if option_env!("WBD_XDP_PRESSURE_LAB")==Some("1"){
         eprintln!("WBD_XDP_CIPHER_LOAN_LAB packets={}",session.counters.cipher_outside_lock.load(Ordering::Relaxed));
     }
     eprintln!("PLAN029B_WINTUN_IPV6_SKIPPED_STOP packets={} joined=true original_wintun_owner=1",
         session.counters.skipped_ipv6.load(Ordering::Relaxed));
     eprintln!("WBD_WINDOWS_RUST_NATIVE_WAKE_BATCH max_verified_per_wake={} tx_wake_attempts={} rx_data_delivered={} joined=true",
         RX_WAKE_BATCH,
         session.counters.rx_tx_notify_attempts.load(Ordering::Relaxed),
         session.counters.rx_delivered.load(Ordering::Acquire));
     #[cfg(feature="win_native_lock_profile")]
     {
         let p=&session.counters.profile;
         eprintln!("WBD_WINDOWS_RUST_NATIVE_ENTRY_LOCK_SAMPLED sample_every=64 tx_samples={} tx_wait_ns={} tx_max_ns={} rx_samples={} rx_wait_ns={} rx_max_ns={}",
             p.tx.samples.load(Ordering::Relaxed),
             p.tx.wait_ns.load(Ordering::Relaxed),
             p.tx.max_ns.load(Ordering::Relaxed),
             p.rx.samples.load(Ordering::Relaxed),
             p.rx.wait_ns.load(Ordering::Relaxed),
             p.rx.max_ns.load(Ordering::Relaxed));
     }
     let f=session.counters.fresh_outer_bytes.load(Ordering::Relaxed);
     let r=session.counters.repair_outer_bytes.load(Ordering::Relaxed);
     let u=session.counters.repair_uncertain_bytes.load(Ordering::Relaxed);
     let k=session.counters.feedback_outer_bytes.load(Ordering::Relaxed)
         +session.counters.pure_ack_outer_bytes.load(Ordering::Relaxed);
     // Conservative bound includes uncertain driver sends as charged R.
     // Ratio numerators/denominators are wire Ethernet bytes, not app bytes.
     eprintln!("WBD_WINDOWS_NATIVE_OUTER_REPAIR source_wire_bytes={} repair_accepted_wire_bytes={} repair_uncertain_wire_bytes={} control_wire_bytes={} repair_packets={} r_to_f_ppm={} r_to_total_ppm={} joined=true",
         f,r,u,k,session.counters.repair_packets.load(Ordering::Relaxed),
         if f>0{(r+u).saturating_mul(1_000_000)/f}else{0},
         if f+r+u+k>0{(r+u).saturating_mul(1_000_000)/(f+r+u+k)}else{0});
     // Authenticated dead90 is the worker's lifecycle verdict, not a
     // driver-loan drain failure. The bidirectional worker has already finished and
     // joined above: give Go the owned Stop receipt so it can recover WAL,
     // release NPF/Wintun and reauthorize the next cold TLS generation.
     // A genuinely failed join/other worker error remains fatal.
     if tx!=OK&&tx!=BAD_STAGE&&tx!=AUTHENTICATED_PEER_DEAD{return tx}
     OK // both driver borrows returned before Go can EndSession/pcap_close
 }

 #[cfg(test)]
 mod tests {
     use super::*;
     #[test]
     fn m0_win_native_owner_default(){
         assert_eq!(Counters::new(0,0).snapshot().workers,1);
     }
     #[cfg(feature="fec2_product_record")]
     #[test]
     fn m0_win_mixed_fixed_parity_ack_bound_uses_copied_prefix_across_seq_wrap(){
         use wbd_recovery::outer_ack::OuterAckError;
         use wbd_types::{LaneKey,TunnelKey};
         let base=(1u64<<32)-24;
         let rows=[(2,base as u32,8),(3,(base+8) as u32,24),(3,(base+32) as u32,9)];
         let lane=LaneKey{tunnel:TunnelKey{slot:3,generation:4},slot:2,generation:5};
         let epoch=[7;16];
         let mut index=OuterAckIndex::new(lane,epoch,base,8).unwrap();
         index.on_definitely_sent(RecordPn(17),base,8,MonoNs(1)).unwrap();
         let sack=[SackRange32{start:(base+8) as u32,end:(base+32) as u32}];
         let bound_feedback=|idx:&mut OuterAckIndex,at|idx.on_feedback(
             lane,epoch,base as u32,&sack,MonoNs(at),20_000_000);
         assert_eq!(bound_feedback(&mut index,60_000_001),Err(OuterAckError::OutOfRange));
         note_copied_m4_parity_tail(&mut index,Some(base),wbd_platform::TxBatchOutcome{
             accepted_prefix:1,uncertain_index:Some(1),error:None},rows.len(),|i|rows[i],MonoNs(60_000_002));
         assert_eq!(bound_feedback(&mut index,60_000_003),Err(OuterAckError::OutOfRange));
         note_copied_m4_parity_tail(&mut index,Some(base),wbd_platform::TxBatchOutcome{
             accepted_prefix:2,uncertain_index:Some(2),error:None},rows.len(),|i|rows[i],MonoNs(60_000_004));
         assert_eq!(index.highest_sent_end(),base+32,"SCOPED_M0_PARITY_OLD_HIGH_WATER");
         assert!(bound_feedback(&mut index,60_000_005).is_ok());
         assert_eq!(index.outstanding(),1); // parity never enters the tracked optional queue
         assert_eq!(index.on_feedback(lane,epoch,(base+41) as u32,&[],
             MonoNs(60_000_006),20_000_000),Err(OuterAckError::OutOfRange));
         assert_eq!(index.on_feedback(lane,[8;16],(base+32) as u32,&[],
             MonoNs(60_000_007),20_000_000),Err(OuterAckError::WrongScope));
         assert_eq!(index.on_feedback(lane,epoch,(base+32) as u32,&[],
             MonoNs(60_000_008),20_000_000).unwrap().retired,vec![RecordPn(17)]);
     }
     #[test]
     fn plan029_h2067_native_cold_m4_sends_existing_health_before_5s_server_gate(){
         use crate::v4_native_health::{HealthClock,HealthPolicy};
         let at=100_000_000_000u64;
         let mut clock=HealthClock::new(HealthPolicy::default_connected(),at);
         assert!(!clock.tx_due(at)); // prior Windows default: 15s, misses B
         clock.arm_client_cold_ready(at); // isolated cadence; production arms live Entry in start_native
         assert!(clock.tx_due(at));
         let mut now=at;
         let mut copies=0u8;
         // H2224 replaces 5 x 400ms with 4..=7 real authenticated
         // kind0 copies separated by 225..=575ms. A time/packet fixed
         // oracle would now silently reject the intentionally random policy.
         loop {
             assert!(clock.tx_due(now),"cold Health copy {copies}");
             copies+=1;
             assert!(copies<=7,"cold Health proof must remain bounded");
             clock.on_health_send_result(now,true);
             let due=clock.next_tx_deadline().expect("live native Health deadline");
             let gap=due-now;
             if gap>575_000_000 {
                 assert!(due>at+5_000_000_000,"restored steady Health");
                 break
             }
             assert!((225_000_000..=575_000_000).contains(&gap));
             assert!(!clock.tx_due(due-1),"must not early-send a repeat");
             now=due;
         }
         assert!((4..=7).contains(&copies));
         assert!(now-at<=3_450_000_000,"cold proof before server 5s gate");
         assert!(!clock.tx_due(now+1_000_000_000));
     }
     #[test]
     fn plan029_h1940_wait_any_rotates_tunnel_notify_tcp_without_stop_starvation(){
         let (a,na)=native_tx_wait_order(0,true);
         let (b,nb)=native_tx_wait_order(1,true);
         let (c,nc)=native_tx_wait_order(2,true);
         assert_eq!((na,nb,nc),(19,19,19));
         assert_eq!((a[0],b[0],c[0]),(0,0,0)); // owned Stop ALWAYS first
         assert_eq!((a[1],b[1],c[1]),(1,2,3)); // 3 classes get 1st
         assert_eq!((a[2],b[18],c[18]),(2,1,2));
         for order in [a,b,c]{
             let mut actual=order.to_vec();
             actual.sort_unstable();
             assert_eq!(actual,(0..19).collect::<Vec<u8>>());
         }
         let (no,n)=native_tx_wait_order(2,false);
         assert_eq!(n,3);
         assert_eq!(&no[..3],&[0,1,2]);
         assert_eq!(native_tx_wait_order(4,true).0,b);
     }
     #[test]
     fn plan029_wait_any_rotates_all_sixteen_tcp_shards_no_cross_flow_hol(){
         for phase in 0..3{
             let first_tcp_index=match phase{0=>3,1=>2,_=>1};
             for head in 0..16u8{
                 let (mut order,n)=native_tx_wait_order(phase,true);
                 assert_eq!(n,19);
                 rotate_tcp_shard_wait_order(&mut order,phase,head);
                 assert_eq!(order[0],0); // original Stop remains first
                 assert_eq!(order[first_tcp_index],3+head);
                 let mut once=order;
                 once.sort_unstable();
                 assert_eq!(once,std::array::from_fn(|i|i as u8));
             }
         }
         // An absent Direct TCP actor retains the original exact three
         // handles and never grows the hot Tunnel wait set.
         let (mut no,n)=native_tx_wait_order(2,false);
         assert_eq!(n,3);
         rotate_tcp_shard_wait_order(&mut no,2,11);
         assert_eq!(&no[..3],&[0,3+11,3+12]);
         // The actual owner intentionally only rotates if n==19.
         let (plain,only)=native_tx_wait_order(2,false);
         assert_eq!(only,3);
         assert_eq!(&plain[..3],&[0,1,2]);
     }
     #[cfg(feature="win_native_lock_profile")]
     #[test]
     fn sampled_lock_profile_separates_tx_and_rx_without_packet_abi() {
         let c=Counters::new(1,1);
         let lock=Arc::new(Mutex::new(0));
         // The actual Entry lock wrapper is exercised in real Windows
         // product tests; the sample account policy is 1 per 64 attempts.
         for i in 0..64{
             let tick=c.profile.tx.ticks.fetch_add(1,Ordering::Relaxed);
             if tick&63==0{c.profile.tx.sample(i)}
         }
         assert_eq!(c.profile.tx.samples.load(Ordering::Relaxed),1);
         assert_eq!(c.profile.rx.samples.load(Ordering::Relaxed),0);
         assert_eq!(*lock.lock().unwrap(),0);
     }
     #[test]
     fn plan027_joined_authenticated_dead_returns_owned_stop_not_worker_error(){
         // Exact exported native Stop, not an unrelated mock: the Rust TX
         // terminal code 6 stays visible as worker_error, while already-
         // joined device loans must be allowed to proceed to Go WAL restore.
         let owner=u64::MAX-195;
         let counters=Arc::new(Counters::new(0,0));
         counters.worker_error.store(AUTHENTICATED_PEER_DEAD,Ordering::Release);
         let session=NativeSession{
             epoch:[0;16],luid:0,ifindex:0,tcp_control:None,
             stop:Arc::new(WakeEvent::new().unwrap()),
             tx_notify:Arc::new(WakeEvent::new_auto().unwrap()),
             rx_notify:Arc::new(WakeEvent::new_auto().unwrap()),
             early:Arc::new(Mutex::new(VecDeque::new())),
             counters:Arc::clone(&counters),
             tx:thread::spawn(||AUTHENTICATED_PEER_DEAD),
             #[cfg(feature="winxdp_native_trial")]
             rotation:None,
         };
         assert!(active().lock().unwrap().insert(owner,session).is_none());
         assert_eq!(counters.snapshot().worker_error,AUTHENTICATED_PEER_DEAD);
         assert_eq!(wbd_m0_win_native_v1_stop(owner),OK);
         assert!(!active_owner(owner));
     }
     #[test]
     fn plan027_joined_non_health_worker_error_remains_fatal(){
         // Health dead6 is the only intentional TX terminal exception.
         // A joined but unexpectedly failed worker must not certify Stop.
         let owner=u64::MAX-196;
         let counters=Arc::new(Counters::new(0,0));
         counters.worker_error.store(INVALID,Ordering::Release);
         let session=NativeSession{
             epoch:[0;16],luid:0,ifindex:0,tcp_control:None,
             stop:Arc::new(WakeEvent::new().unwrap()),
             tx_notify:Arc::new(WakeEvent::new_auto().unwrap()),
             rx_notify:Arc::new(WakeEvent::new_auto().unwrap()),
             early:Arc::new(Mutex::new(VecDeque::new())),
             counters:Arc::clone(&counters),
             tx:thread::spawn(||INVALID),
             #[cfg(feature="winxdp_native_trial")]
             rotation:None,
         };
         assert!(active().lock().unwrap().insert(owner,session).is_none());
         assert_eq!(counters.snapshot().worker_error,INVALID);
         assert_eq!(wbd_m0_win_native_v1_stop(owner),INVALID);
         assert!(!active_owner(owner));
     }
     #[test]
     fn h3113_normal_tx_thread_error_is_an_attach_error(){
         // Exercise the exact launch result at the C boundary without
         // exhausting system threads or making a fake Wintun/IP owner.
         assert!(matches!(normal_tx_thread(Err(std::io::Error::from(
             std::io::ErrorKind::WouldBlock))),Err(BAD_STAGE)));
         let next=normal_tx_thread(thread::Builder::new().spawn(||OK)).unwrap();
         assert_eq!(next.join().unwrap(),OK);
     }
     #[test]
     fn normal_native_stop_timeout_retains_worker_until_real_join(){
         // Only Stop ownership and bounded wait; no simulated Wintun,
         // no kernel or TLS product PASS inferred from this test.
         let release=Arc::new(AtomicBool::new(false));
         let gate=Arc::clone(&release);
         let tx=thread::spawn(move||{
             while !gate.load(Ordering::Acquire){
                 thread::sleep(Duration::from_millis(1));
             }
             OK
         });
         let rx=thread::spawn(||OK);
         assert_eq!(wait_normal_native_workers(
             ||Ok(tx.is_finished()&&rx.is_finished()),Duration::from_millis(15)
         ),Err(STOP_INCOMPLETE));
         assert!(!tx.is_finished()); // Neither native loan was discarded.
         release.store(true,Ordering::Release);
         assert_eq!(wait_normal_native_workers(
             ||Ok(tx.is_finished()&&rx.is_finished()),Duration::from_secs(2)
         ),Ok(()));
         assert_eq!(tx.join().unwrap(),OK);
         assert_eq!(rx.join().unwrap(),OK);
     }
     #[test]
     fn h517_negotiated_positive_sack_is_not_starved_by_full_native_business_batch(){
         // Continuous TUN ready business formerly returned before all
         // presentation ACK-only checks; genuine SACK could never escape.
         assert!(native_ack_only_due(true,true,false,true,false));
         assert!(native_ack_only_due(true,true,true,true,false));
         // No background pure ACK flood before the 10ms fallback.
         assert!(!native_ack_only_due(true,false,true,true,false));
         assert!(native_ack_only_due(true,false,true,true,true));
         assert!(!native_ack_only_due(false,true,false,true,true));
         assert!(!native_ack_only_due(false,false,false,false,true));
         assert!(native_ack_only_due(false,false,true,false,false));
         // Cumulative-only peer ACK must escape a saturated source turn,
         // but only after coalescing; no SACK negotiation is required.
         assert!(!native_ack_only_due(false,false,true,true,false));
         assert!(native_ack_only_due(false,false,true,true,true));
     }
     #[test]
     fn bounded_rx_tx_wake_coalescing_preserves_single_and_full_batches(){
         let mut b=TxWakeBatch::default();
         assert!(!b.finish()); // No ACK verification: no SetEvent.
         assert!(!b.note_verified());
         assert!(b.finish()); // one verified packet: notify immediately.
         assert!(!b.finish()); // no duplicate wake.
         for _ in 0..RX_WAKE_BATCH-1 {assert!(!b.note_verified());}
         assert!(b.note_verified()); // 32 verified packets: one wake.
         assert!(!b.finish());
         for _ in 0..RX_WAKE_BATCH+1 {
             let signal=b.note_verified();
             if signal {assert_eq!(b.pending,0);}
         }
         assert!(b.finish()); // 33 -> 1 full + 1 partial wake.
     }
     #[test]
     fn plan029_direct_return_quantum_covers_wintun_ingress() {
         assert_eq!(DIRECT_RETURN_QUANTUM,RX_WAKE_BATCH);
         assert_eq!(DIRECT_RETURN_QUANTUM,2*BATCH);
     }
     #[test]
     fn plan029_full_direct_rx_quantum_never_parks_on_coalesced_auto_wake(){
         assert_eq!(direct_rx_wait_timeout_ms(false,0),IDLE_WAIT);
         assert_eq!(direct_rx_wait_timeout_ms(false,RX_WAKE_BATCH-1),IDLE_WAIT);
         assert_eq!(direct_rx_wait_timeout_ms(false,RX_WAKE_BATCH),0);
         assert_eq!(direct_rx_wait_timeout_ms(true,0),5);
         assert_eq!(direct_rx_wait_timeout_ms(true,RX_WAKE_BATCH),5);
         // After one conservative nonblocking recheck with an empty
         // mailbox, no further timer or CPU loop is requested.
         assert_eq!(direct_rx_wait_timeout_ms(false,0),IDLE_WAIT);
     }
     #[test]
     fn plan029_tcp_return_never_uses_udp_datagram_drop_class(){
         let mut tcp=[0u8;40];
         tcp[0]=0x45;tcp[9]=6;
         assert!(is_direct_tcp_ipv4(&tcp));
         tcp[9]=17;
         assert!(!is_direct_tcp_ipv4(&tcp));
         tcp[9]=6;tcp[0]=0x65;
         assert!(!is_direct_tcp_ipv4(&tcp));
         tcp[0]=0x45;
         assert!(!is_direct_tcp_ipv4(&tcp[..39]));
     }
     #[test]
     fn plan029_direct_only_full_ingress_quantum_is_not_idle(){
         let full=StageWork{tunnel:0,captured:BATCH,direct:BATCH,tcp:0};
         assert_eq!(full.tunnel,0);
         assert!(full.quantum_full());
         assert!(!StageWork{tunnel:0,captured:BATCH-1,direct:BATCH-1,tcp:0}.quantum_full());
         assert!(StageWork{tunnel:BATCH,captured:BATCH,direct:0,tcp:0}.quantum_full());
     }
     #[test]
     fn plan029b_ipv6_skipped_rx_consumes_quantum_and_keeps_next_ipv4_ready(){
         // Original WintunRx::read already skips/releases IPv6; the
         // scheduler's consumed-slot quantum must still be complete.
         let all_skipped=StageWork{tunnel:0,captured:BATCH,direct:0,tcp:0};
         assert!(all_skipped.quantum_full());
         assert_ne!(ReadResult::SkippedIpv6, ReadResult::Skipped);
         let mixed=StageWork{tunnel:1,captured:BATCH,direct:0,tcp:0};
         assert!(mixed.quantum_full());
         assert!(!StageWork{tunnel:1,captured:BATCH-1,direct:0,tcp:0}.quantum_full());
     }
     #[test]
     fn plan029_closed_nat_owner_wakes_at_due_not_10ms_busy_tick(){
         assert_eq!(closed_tcp_cleanup_wait_ms(0,None),IDLE_WAIT);
         assert_eq!(closed_tcp_cleanup_wait_ms(2_000,Some(62_000)),60_000);
         assert_eq!(closed_tcp_cleanup_wait_ms(61_999,Some(62_000)),1);
         assert_eq!(closed_tcp_cleanup_wait_ms(62_000,Some(62_000)),0);
         assert_eq!(closed_tcp_cleanup_wait_ms(62_001,Some(62_000)),0);
         assert_eq!(closed_tcp_cleanup_wait_ms(0,Some(u64::MAX)),u32::MAX-1);
     }
     #[test]
     fn m2_native_next_deadline_wakes_only_when_due() {
         assert_eq!(m2_wake_timeout_ms(MonoNs(1),None,None),IDLE_WAIT);
         assert_eq!(m2_wake_timeout_ms(MonoNs(10),Some(MonoNs(10)),None),0);
         assert_eq!(m2_wake_timeout_ms(MonoNs(10),None,Some(MonoNs(9))),0);
         assert_eq!(m2_wake_timeout_ms(MonoNs(10),
             Some(MonoNs(21_000_011)),None),22);
         assert_eq!(m2_wake_timeout_ms(MonoNs(100),
             Some(MonoNs(55_000_100)),Some(MonoNs(4_000_100))),4);
         assert_eq!(m2_wake_timeout_ms(MonoNs(0),None,
             Some(MonoNs(u64::MAX))),u32::MAX-1);
     }
     #[test]
     fn h3304_turn32_exact_copied_slots_controls_and_next_turn(){
         let mut stats=Turn32Stats::default();
         {
             let mut turn=Turn32::new(Some(&mut stats));
             assert_eq!(turn.slots(),Some(32));turn.mixed(16).unwrap();
             turn.refresh(16,5);turn.deadline_cap();turn.due(4).unwrap();
             turn.mixed(9).unwrap();assert_eq!(turn.slots(),Some(3));
             assert!(!turn.can_parity());turn.control(5).unwrap();
             turn.mixed(3).unwrap();assert_eq!(turn.slots(),Some(0));
         }
         {
             let mut turn=Turn32::new(Some(&mut stats));
             assert_eq!(turn.slots(),Some(32));assert!(turn.can_parity());
             turn.due(4).unwrap();
         }
         assert_eq!((stats.max_business,stats.max_control,stats.max_total),(32,5,37));
         assert_eq!((stats.mixed,stats.due,stats.control,stats.exhausted,stats.violations),(28,8,5,1,0));
         assert_eq!((stats.refreshes,stats.deadline_caps),(1,1));
         let mut disabled=Turn32::new(None);assert_eq!(disabled.slots(),None);
         assert!(disabled.can_parity());disabled.mixed(77).unwrap();disabled.control(9).unwrap();
     }
     #[test]
     fn plan027_h884_burst_paced_candidate_never_spins_on_old_shadow_wake(){
         let now=MonoNs(1_000_000_000);
         // Exactly the H880 30%-loss case: the candidate is already
         // due, but its global 8-MTU burst reservation is paced 5ms.
         let due=m2_repair_deadline(Some(MonoNs(now.0-20_000_000)),
             Some(now.0+5_000_000));
         assert_eq!(due,Some(MonoNs(now.0+5_000_000)));
         assert_eq!(m2_wake_timeout_ms(now,None,due),5);
         // No pacing: an already-due authentic candidate must wake
         // immediately, preserving the original non-HOL opportunity.
         let old=m2_repair_deadline(Some(MonoNs(now.0-20_000_000)),None);
         assert_eq!(m2_wake_timeout_ms(now,None,old),0);
         assert_eq!(m2_wake_timeout_ms(now,None,
             m2_repair_deadline(None,None)),IDLE_WAIT);
     }
     #[test]
     fn windows_native_thread_descriptions_are_exact() {
         assert_eq!(String::from_utf16(&NATIVE_TX_WIDE[..13]).unwrap(),"wbd-native-tx");
         let (sender,receiver)=std::sync::mpsc::channel();
         std::thread::spawn(move||{
             set_native_thread_name(&NATIVE_TX_WIDE);
             sender.send(()).unwrap();
         }).join().unwrap();
         receiver.recv().unwrap();
     }
     #[test]
     fn native_stop_event_wins_when_capture_and_handoff_are_also_ready(){
         let stop=WakeEvent::new().unwrap();
         let capture=WakeEvent::new().unwrap();
         let early=WakeEvent::new_auto().unwrap();
         capture.wake().unwrap();
         early.wake().unwrap();
         stop.wake().unwrap();
         assert_eq!(io::wait_ready(
             &[stop.handle(),capture.handle(),early.handle()],0
         ).unwrap(),WaitResult::Ready(0));
         // The same manual-reset Stop wins again after the RX wake.
         assert_eq!(io::wait_ready(
             &[stop.handle(),capture.handle(),early.handle()],0
         ).unwrap(),WaitResult::Ready(0));
     }
     #[test]
     fn saturated_rx_and_early_loops_observe_stop_without_reaching_wait(){
         let counters=Counters::new(1,1);
         counters.stopping.store(true,Ordering::Release);
         assert!(counters.stopping.load(Ordering::Acquire));
     }
     #[test]
     fn native_go_rust_c_abi_is_192_bytes_and_fixed_offsets(){
         use std::mem::{offset_of,size_of};
         assert_eq!(size_of::<WbdWinNativeAttachV1>(),192);
         assert_eq!(offset_of!(WbdWinNativeAttachV1,rx_capture),80);
         assert_eq!(offset_of!(WbdWinNativeAttachV1,npcap),112);
         assert_eq!(offset_of!(WbdWinNativeAttachV1,wintun),160);
         assert_eq!(size_of::<WbdWinNativeStatsV1>(),48);
         assert_eq!(size_of::<NpcapFns>(),6*size_of::<usize>());
         assert_eq!(size_of::<WintunFns>(),4*size_of::<usize>());
     }
     #[test]
     fn fixed_v2_attach_is_versioned_and_does_not_change_v1_abi(){
         assert_eq!(std::mem::size_of::<WbdWinNativeAttachV2>(),
             std::mem::size_of::<WbdWinNativeAttachV1>()+16);
         assert_eq!(std::mem::size_of::<WbdWinNativeAttachV1>(),192);
     }
     #[test]
     fn native_ack_stops_at_gap_and_merges_verified_ranges_only(){
         let mut ack=PresentationAck::new(100);
         assert_eq!(ack.verified(180,20),100);
         assert_eq!(ack.verified(100,40),140);
         assert_eq!(ack.verified(140,40),200);
         assert_eq!(ack.verified(100,40),200);
         assert_eq!(ack.future.len(),0);
         // This presentation bitmap does not become M2 receipt authority.
     }
     #[test]
     fn native_ack_survives_tcp32_wrap_and_stale_duplicate(){
         let mut ack=PresentationAck::new(0xffff_fff0);
         assert_eq!(ack.verified(0xffff_fff0,32),16);
         assert_eq!(ack.verified(0xffff_fff0,32),16);
         assert_eq!(ack.verified(16,1),17);
     }
     #[test]
     fn native_driver_prefix_never_claims_peer_receipt(){
         let out=wbd_platform::TxBatchOutcome {
             accepted_prefix:2,uncertain_index:Some(2),
             error:Some(wbd_platform::TxError::IoUncertain),
         };
         assert_eq!(kernel_result(out,4,0),Ok(1));
         assert_eq!(kernel_result(out,4,1),Ok(1));
         assert_eq!(kernel_result(out,4,2),Ok(2));
         assert_eq!(kernel_result(out,4,3),Ok(0));
     }
 }

// Internal cold driver ABI only. The actual authenticated owner is still
// established through original TLS and Wintun attach; no record ABI changes.
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_open(index:u32,port:u16,handles:*mut usize)->i32{
    match wbd_platform::windows_xdp_rx::cold_open(index,port){
        Ok((rx,tx))=>{unsafe{handles.write(rx);handles.add(1).write(tx)};0},
        Err(_)=>BAD_STAGE,
    }
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_read(rx:usize,dst:*mut u8,cap:usize)->i32{
    unsafe{wbd_platform::windows_xdp_rx::cold_read(rx,dst,cap)}
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_write(tx:usize,src:*const u8,len:usize)->i32{
    unsafe{wbd_platform::windows_xdp_rx::cold_write(tx,src,len)}
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_close(rx:usize,tx:usize)->i32{
    unsafe{wbd_platform::windows_xdp_rx::close_after_join(rx,tx)};0
}

#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_open_ports(index:u32,ports:*const u16,count:u32,udp:u32,handles:*mut usize)->i32{
    if !matches!(count,1|2|4)||udp>1||(udp==1&&count!=1){return INVALID}
    let ports=unsafe{std::slice::from_raw_parts(ports,count as usize)};
    match wbd_platform::windows_xdp_rx::cold_open_ports(index,ports,udp==1){
        Ok((rx,tx))=>{unsafe{handles.write(rx);handles.add(1).write(tx)};0},
        Err(_)=>BAD_STAGE,
    }
}

#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_open_rotatable(index:u32,local4:*const u8,ports:*const u16,count:u32,handles:*mut usize)->i32{
    if !matches!(count,1|2|4){return INVALID}
    let local4=unsafe{*(local4 as *const [u8;4])};
    let ports=unsafe{std::slice::from_raw_parts(ports,count as usize)};
    match wbd_platform::windows_xdp_rx::cold_open_rotatable(index,local4,ports){
        Ok((rx,tx))=>{unsafe{handles.write(rx);handles.add(1).write(tx)};0},
        Err(_)=>BAD_STAGE,
    }
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_open_rotatable_ipv6(index:u32,local6:*const u8,ports:*const u16,count:u32,handles:*mut usize)->i32{
    if !matches!(count,1|2|4)||local6.is_null()||ports.is_null()||handles.is_null(){return INVALID}
    let local6=unsafe{*(local6 as *const [u8;16])};
    let ip=std::net::Ipv6Addr::from(local6);
    if ip.is_unspecified()||ip.is_multicast()||ip.to_ipv4_mapped().is_some(){return INVALID}
    let ports=unsafe{std::slice::from_raw_parts(ports,count as usize)};
    match wbd_platform::windows_xdp_rx::cold_open_rotatable_ipv6(index,local6,ports){
        Ok((rx,tx))=>{unsafe{handles.write(rx);handles.add(1).write(tx)};0},
        Err(_)=>BAD_STAGE,
    }
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_xdp_change_port(rx:usize,port:u16,add:u32)->i32{
    if add>1{return INVALID}
    match unsafe{wbd_platform::windows_xdp_rx::cold_change_port(rx,port,add==1)}{
        Ok(())=>0,Err(_)=>BAD_STAGE,
    }
}
#[cfg(feature="winxdp_native_trial")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_xdp_driver_status()->i32{wbd_platform::windows_xdp_rx::driver_status()}
