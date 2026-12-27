//! Windows adapter for the common native client TCP owner.
//! The original TX worker owns TCP state and deadlines; the original RX
//! remains the sole Wintun writer. Only ready business packets cross the
//! existing worker boundary, with actual Wintun and XDP attempt receipts.
use super::*;
use crate::v4_rust_tcp::{client_owner::ClientOwner,ClientOutput,windows_direct_owner::DirectOwner};
use crate::v4_ingress_fair::{ServiceTurn,WorkClass,WorkMeta};
use crate::v4_uplink_wire_budget::{AdaptiveRelay,AdaptiveSample};
use crate::v4_peer_service_controller::{PeerServiceScope,PeerServiceReport,LocalServiceSample,PeerServiceController};
use crate::v4_peer_pressure_link::AcceptedReport;
use crate::v4_rust_tcp::delayed_retrans::{SourceKind,PairTx,PairRx,pair_tagged};
use crate::v4_rust_tcp::private_peer::PrivatePeerTcp;

const INGRESS_CAP:usize=1024;
const LOCAL_SOFT:usize=256;
const INPUT_TURN:usize=32;
// W2 experiment: one transfer for a ready TCP return run. Existing
// 256 packet credit includes the RX's temporarily borrowed batch.
// No waiting for a full batch and no extra writer.
const RETURN_CAP:usize=256;
struct ReturnBatch{packets:VecDeque<Vec<u8>>,borrowed:usize}
pub(crate) enum ReturnTx{Channel(SyncSender<Vec<u8>>),Batch(Arc<Mutex<ReturnBatch>>)}
pub(crate) enum ReturnRx{
    Channel(Receiver<Vec<u8>>),
    Batch{shared:Arc<Mutex<ReturnBatch>>,ready:std::cell::RefCell<VecDeque<Vec<u8>>>,consumed:std::cell::Cell<usize>},
}
pub(crate) fn return_channel()->(ReturnTx,ReturnRx){
    if std::env::var_os("WBD_M0_ARCH_WIN").as_deref()==Some(std::ffi::OsStr::new("w2")){
        let q=Arc::new(Mutex::new(ReturnBatch{packets:VecDeque::with_capacity(RETURN_CAP),borrowed:0}));
        eprintln!("WBD_M0_ARCH_WIN_RETURN mode=w2 capacity={}",RETURN_CAP);
        (ReturnTx::Batch(q.clone()),ReturnRx::Batch{shared:q,ready:std::cell::RefCell::new(VecDeque::with_capacity(INPUT_TURN)),consumed:std::cell::Cell::new(0)})
    }else{
        let (s,r)=sync_channel(RETURN_CAP);
        (ReturnTx::Channel(s),ReturnRx::Channel(r))
    }
}
impl ReturnTx{
    pub(crate) fn try_send(&self,p:Vec<u8>)->Result<(),TrySendError<Vec<u8>>>{
        match self{
            Self::Channel(s)=>s.try_send(p),
            Self::Batch(q)=>{
                let mut q=match q.lock(){Ok(q)=>q,Err(_)=>return Err(TrySendError::Disconnected(p))};
                if q.packets.len()+q.borrowed==RETURN_CAP{return Err(TrySendError::Full(p))}
                q.packets.push_back(p);Ok(())
            }
        }
    }
    fn move_ready(&self,source:&mut VecDeque<Vec<u8>>)->Result<usize,i32>{
        match self{
            Self::Channel(s)=>{
                let mut n=0;
                for _ in 0..INPUT_TURN{
                    let Some(p)=source.pop_front()else{break};
                    match s.try_send(p){
                        Ok(())=>n+=1,
                        Err(TrySendError::Full(p))=>{source.push_front(p);break},
                        Err(TrySendError::Disconnected(_))=>return Err(BAD_STAGE),
                    }
                }
                Ok(n)
            },
            Self::Batch(q)=>{
                if source.is_empty(){return Ok(0)}
                let mut q=q.lock().map_err(|_|BAD_STAGE)?;
                let n=source.len().min(INPUT_TURN).min(RETURN_CAP-q.packets.len()-q.borrowed);
                q.packets.extend(source.drain(..n));Ok(n)
            }
        }
    }
}
impl ReturnRx{
    pub(crate) fn try_recv(&self)->Result<Vec<u8>,TryRecvError>{
        match self{
            Self::Channel(r)=>r.try_recv(),
            Self::Batch{shared,ready,consumed}=>{
                let mut ready=ready.borrow_mut();
                if ready.is_empty(){
                    let mut q=shared.lock().map_err(|_|TryRecvError::Disconnected)?;
                    let n=q.packets.len().min(INPUT_TURN);
                    q.borrowed+=n;ready.extend(q.packets.drain(..n));
                }
                let p=ready.pop_front().ok_or(TryRecvError::Empty)?;
                consumed.set(consumed.get()+1);Ok(p)
            }
        }
    }
    pub(crate) fn finish_turn(&self)->Result<(),i32>{
        if let Self::Batch{shared,consumed,..}=self{
            let n=consumed.replace(0);
            if n!=0{shared.lock().map_err(|_|BAD_STAGE)?.borrowed-=n;}
        }
        Ok(())
    }
}
struct Attempt{header:[u8;40],len:usize,at:Instant}
fn attempt(packet:&[u8],at:Instant)->Option<Attempt>{
    if packet.len()<40||packet[0]!=0x45||packet[9]!=6||u16::from_be_bytes([packet[6],packet[7]])&0xbfff!=0{return None}
    let n=20+usize::from(packet[32]>>4)*4;
    if n>=packet.len()||packet[33]&0x07!=0{return None}
    let mut header=[0;40];header.copy_from_slice(&packet[..40]);
    Some(Attempt{header,len:packet.len(),at})
}
const MIDDLE_MARGIN:usize=32;
const MIDDLE_REPRESENTED:usize=8;
// Identical structural identity to H3271's authenticated Middle hint.
// No change to checksum, connection or sequence validation.
fn middle_key(ip:&[u8])->Option<[u8;13]>{
    if ip.len()<40||ip[0]!=0x45||ip[9]!=6||
        usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
        u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
    let h=usize::from(ip[32]>>4)*4;
    if h<20||20+h>ip.len(){return None}
    crate::v4_ingress_fair::flow_key(ip)
}
#[derive(Default)]
struct MiddleAdmission{
    counts:std::collections::HashMap<[u8;13],usize>,
    active:bool,known:usize,activations:u64,scanned:u64,early:u64,
    low_occupancy_admitted:u64,peak_known:usize,peak_flows:usize,invariant_errors:u64,
}
impl MiddleAdmission{
    fn activate(&mut self,q:&VecDeque<Vec<u8>>){
        if self.active||self.invariant_errors!=0{return}
        self.active=true;self.activations+=1;self.scanned+=q.len() as u64;
        for p in q{self.inserted(p)}
    }
    fn inserted(&mut self,p:&[u8]){
        if !self.active{return}
        if let Some(k)=middle_key(p){
            *self.counts.entry(k).or_insert(0)+=1;self.known+=1;
            self.peak_known=self.peak_known.max(self.known);
            self.peak_flows=self.peak_flows.max(self.counts.len());
        }
    }
    fn removed(&mut self,p:&[u8]){
        if !self.active{return}
        let Some(k)=middle_key(p)else{return};
        if let Some(n)=self.counts.get_mut(&k){
            if *n>0&&self.known>0{
                *n-=1;self.known-=1;if *n==0{self.counts.remove(&k);}return
            }
        }
        self.invariant_errors+=1;self.clear();
    }
    fn clear(&mut self){self.active=false;self.counts.clear();self.known=0;}
    fn represented(&self,p:&[u8])->Option<bool>{
        if !self.active||self.invariant_errors!=0{return None}
        middle_key(p).map(|k|self.counts.get(&k).copied().unwrap_or(0)>=MIDDLE_REPRESENTED)
    }
    fn consistent(&self,q:&VecDeque<Vec<u8>>)->bool{
        if !self.active{return self.counts.is_empty()&&self.known==0&&self.invariant_errors==0}
        let mut seen=std::collections::HashMap::new();
        for p in q{if let Some(k)=middle_key(p){*seen.entry(k).or_insert(0usize)+=1;}}
        seen==self.counts&&self.known==seen.values().sum::<usize>()&&self.invariant_errors==0
    }
}
// The actual Normal owner handle or Game group is the stable logical
// generation label already used by NormalTcp through its carrier rekeys.
struct WinPairInbox{rx:Option<PairRx>,carrier:&'static str,generation:u64}
impl Default for WinPairInbox{
    fn default()->Self{Self{rx:None,carrier:"windows-unbound",generation:0}}
}
impl Drop for WinPairInbox{
    fn drop(&mut self){
        if let Some(pairs)=self.rx.as_ref(){pairs.report_for(self.carrier,"client",self.generation);}
    }
}
#[derive(Default)]
struct Inbox{
    middle:VecDeque<Vec<u8>>,
    local:Vec<Attempt>,
    dropped:u64,peak:usize,admission:Option<MiddleAdmission>,
    pairs:WinPairInbox,
    private:PrivatePeerTcp,
}
impl Inbox{
    fn transfer_middle(&mut self,batch:&mut Vec<Vec<u8>>){
        // A captured TCP frame is only staged; never commit a pair at
        // capture_middle/deliver_owned because the mailbox can still refuse it.
        // Plain batches retain the existing low-pressure fast transfer.
        if batch.iter().any(|p|pair_tagged(p)){
            self.transfer_paired_middle(batch);return
        }
        let Self{middle,admission,dropped,peak,..}=self;
        let Some(a)=admission.as_mut()else{
            let n=batch.len().min(INGRESS_CAP.saturating_sub(middle.len()));
            *dropped+=(batch.len()-n) as u64;middle.extend(batch.drain(..n));batch.clear();
            *peak=(*peak).max(middle.len());return
        };
        // Original low-pressure batch transfer, no parsing or map allocation.
        // Activate once, only at the real 992-seat boundary; retain live counts
        // until the same FIFO drains below half, including all partial turns.
        if !a.active{
            let limit=if a.invariant_errors==0{INGRESS_CAP-MIDDLE_MARGIN}else{INGRESS_CAP};
            let n=batch.len().min(limit.saturating_sub(middle.len()));
            middle.extend(batch.drain(..n));
        }
        for p in batch.drain(..){
            let near=middle.len()>=INGRESS_CAP-MIDDLE_MARGIN;
            if near{a.activate(middle);}
            let represented=if near{a.represented(&p)}else{None};
            if represented==Some(true){a.early+=1;*dropped+=1;continue}
            if middle.len()>=INGRESS_CAP{*dropped+=1;continue}
            if represented==Some(false){a.low_occupancy_admitted+=1;}
            a.inserted(&p);middle.push_back(p);
        }
        *peak=(*peak).max(middle.len());
    }
    fn transfer_paired_middle(&mut self,batch:&mut Vec<Vec<u8>>){
        // Called only under SharedInbox's existing lock. Same-direction IDs
        // persist across a logical owner rekey, but a new Inbox has no table.
        let Self{middle,admission,dropped,peak,pairs,private,..}=self;
        let now=Instant::now();
        for mut p in batch.drain(..){
            // The same authenticated private-LAN policy is installed at
            // cold bind as in ClientOwner. Raw passthrough TCP may happen
            // to look like a pair; its bytes must remain entirely untouched.
            let key=if pair_tagged(&p)&&!private.pair_passthrough(&p,false){
                pairs.rx.get_or_insert_with(PairRx::new).decode(&mut p)
            }else{None};
            if key.is_some_and(|k|pairs.rx.as_mut().unwrap().seen(k,now)){continue}
            let mut rejected=false;
            if let Some(a)=admission.as_mut(){
                let near=middle.len()>=INGRESS_CAP-MIDDLE_MARGIN;
                if near{a.activate(middle);}
                let represented=if near{a.represented(&p)}else{None};
                if represented==Some(true){a.early+=1;rejected=true;}
                else if middle.len()>=INGRESS_CAP{rejected=true;}
                else{
                    if represented==Some(false){a.low_occupancy_admitted+=1;}
                    a.inserted(&p);
                }
            }else if middle.len()>=INGRESS_CAP{rejected=true;}
            if rejected{
                *dropped+=1;
                if key.is_some(){pairs.rx.as_mut().unwrap().reject();}
                continue
            }
            // Only this successful, non-evictable native push records
            // consumption. A rejected first arrival leaves its copy eligible.
            middle.push_back(p);
            if let Some(key)=key{pairs.rx.as_mut().unwrap().commit(key,now);}
        }
        *peak=(*peak).max(middle.len());
    }
    fn drain_ready(&mut self,ready:&mut VecDeque<Vec<u8>>,n:usize){
        let Self{middle,admission,..}=self;
        if let Some(a)=admission.as_mut(){
            if a.active{
                for p in middle.drain(..n){a.removed(&p);ready.push_back(p);}
                if middle.len()<INGRESS_CAP/2{a.clear();}
                return
            }
        }
        ready.extend(middle.drain(..n));
    }
}
type SharedInbox=Arc<Mutex<Inbox>>;

#[link(name="kernel32")]
unsafe extern "system"{
    fn CreateWaitableTimerExW(attrs:*const c_void,name:*const u16,flags:u32,access:u32)->usize;
    fn SetWaitableTimer(timer:usize,due:*const i64,period:i32,completion:*const c_void,
        arg:*const c_void,resume:i32)->i32;
    fn CloseHandle(handle:usize)->i32;
}
/// A real one-shot high-resolution native deadline, not a polling thread.
/// Millisecond WAIT_ANY timeouts would quantize a 32-MSS 600M pacing turn.
struct DeadlineTimer(usize);
impl DeadlineTimer{
    fn new()->Result<Self,i32>{
        let h=unsafe{CreateWaitableTimerExW(std::ptr::null(),std::ptr::null(),2,0x00100002)};
        if h==0{Err(BAD_STAGE)}else{Ok(Self(h))}
    }
    fn arm(&self,deadline:Option<Instant>)->Result<Option<usize>,i32>{
        let Some(d)=deadline else{return Ok(None)};
        let ticks=d.saturating_duration_since(Instant::now()).as_nanos().div_ceil(100)
            .max(1).min(i64::MAX as u128) as i64;
        if unsafe{SetWaitableTimer(self.0,&-ticks,0,std::ptr::null(),std::ptr::null(),0)}==0{
            return Err(BAD_STAGE)
        }
        Ok(Some(self.0))
    }
}
impl Drop for DeadlineTimer{fn drop(&mut self){unsafe{CloseHandle(self.0)};}}

// A4 follow-up: only observe the EXISTING W1Q extra RX opportunity.
// No new source/Middle dequeue, wait, worker, timer or receipt ordering.
// "clean_after" is a retrospective upper bound, not a safety permission.
#[derive(Default)]
struct RxOverlapAudit{
    pump_consumed:usize,pump_receipts:usize,pump_service:bool,
    source_local:u64,source_m4:u64,
    turns:u64,worked:u64,pump_full:u64,pump_service_turns:u64,
    residual_turns:u64,remaining_turns:u64,room_turns:u64,
    known_prefix_turns:u64,known_prefix_packets:u64,
    clean_before:u64,clean_after:u64,clean_worked:u64,
    pre_local_receipts:u64,pump_local_receipts:u64,extra_local_receipts:u64,
    extra_middle_net:u64,extra_middle_refused:u64,source_local_calls:u64,source_m4_calls:u64,
    actual_rx_ns:u64,clean_rx_ns:u64,
}
pub(crate) struct RxOverlapStamp{
    at:Instant,inq_middle:usize,inq_local:usize,inq_dropped:u64,clean_before:bool,
}
// Provenance stays with the existing ready frame until its actual carrier
// receipt. Only DATA retry marks emitted by the common Middle core qualify.
struct WinTunnelFrame{bytes:Vec<u8>,kind:SourceKind}

// The carrier supplies exactly its own positive logical source receipt and
// current installed FEC grade. No scan of live TCP flows or wire guesses.
pub(crate) fn h3303_fec_strength(profile:Option<u8>)->u8{
    profile.and_then(|p|[2,4,6,8,12,16,20].get(p as usize).copied()).unwrap_or(0)
}
pub(crate) fn h3303_legacy_sentinel_requested()->bool{
    std::env::var_os("WBD_H3274_SENTINEL_GATE").as_deref()==Some(std::ffi::OsStr::new("1"))
}
struct WinPeerService{
    scope:PeerServiceScope,
    controller:PeerServiceController,
    latest:Option<AcceptedReport>,
    last_seen:Option<u64>,
}
impl WinPeerService{
    fn new(scope:PeerServiceScope,now:u64)->Self{
        Self{scope,controller:PeerServiceController::new(scope,now),latest:None,last_seen:None}
    }
    fn accept_latest(&mut self,report:AcceptedReport){
        if self.last_seen.is_none_or(|seq|report.seq>seq){
            self.last_seen=Some(report.seq);self.latest=Some(report);
        }
    }
    fn reset(&mut self,scope:PeerServiceScope,now:u64){
        self.scope=scope;self.controller.reset_scope(scope,now);
        self.last_seen=None;self.latest=None;
    }
    fn take_report(&mut self)->Option<(u64,PeerServiceReport)>{
        let report=self.latest.take()?;
        let m=report.metrics;
        Some((report.received_at_ns,PeerServiceReport{
            scope:self.scope,seq:report.seq,consumed_work:m.consumed_work,
            completed_bytes:m.completed_bytes,queued:m.queued,capacity:m.capacity,
            refused_delta:m.refused_delta,observed_peak_depth:m.observed_peak_depth,
            sample_ms:m.sample_ms,oldest_age_lower_bound_ms:(m.oldest_age_lower_bound_ms!=u16::MAX).then_some(m.oldest_age_lower_bound_ms),
            demand:m.demand,
        }))
    }
}
struct WinAdaptive {
    relay:AdaptiveRelay,
    peer:Option<WinPeerService>,
    carrier:&'static str,
    sample:AdaptiveSample,
    generated_first:u64,generated_retx:u64,
    noncopy_data:u64,
    wire_retired:u64,wire_active:u64,
    grade_known:bool,
}
impl WinAdaptive{
    fn new(enabled:bool,now:u64,carrier:&'static str)->Self{
        Self{relay:AdaptiveRelay::new(enabled,now),peer:None,carrier,
            sample:AdaptiveSample{first_bytes:0,retx_bytes:0,generated_first_bytes:0,generated_retx_bytes:0,wire_bytes:0,pressure_events:0,fec_strength:0,game_redundant_lanes:0},
            generated_first:0,generated_retx:0,noncopy_data:0,wire_retired:0,wire_active:0,grade_known:false}
    }
    // This is generated Middle DATA only, not ACK/control or raw packet
    // ingress. The exact positive M4 sample is accounted separately.
    fn generated(&mut self,kind:SourceKind,ip:&[u8]){
        if ip.len()<40||ip[0]!=0x45||ip[9]!=6||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return}
        let h=20+usize::from(ip[32]>>4)*4;
        if h>=ip.len()||ip[33]&0x07!=0{return}
        let n=(ip.len()-h) as u64;
        match kind{SourceKind::Original=>self.generated_first=self.generated_first.saturating_add(n),
            SourceKind::Retx=>self.generated_retx=self.generated_retx.saturating_add(n),_=>{}}
    }
    fn receipt(&mut self,kind:SourceKind,n:u64,copied:bool,attempted:bool){
        if !matches!(kind,SourceKind::Original|SourceKind::Retx){return}
        if !copied{self.noncopy_data=self.noncopy_data.saturating_add(1);if attempted{self.sample.pressure_events=self.sample.pressure_events.saturating_add(1);}return}
        match kind{SourceKind::Original=>self.sample.first_bytes=self.sample.first_bytes.saturating_add(n),
            SourceKind::Retx=>self.sample.retx_bytes=self.sample.retx_bytes.saturating_add(n),_=>{}}
    }
    // Observe the existing logical generation counters only at epoch/Stop.
    // Actual positive carrier receipts remain a separate numerator/denominator.
    fn snapshot(&self)->AdaptiveSample{
        AdaptiveSample{generated_first_bytes:self.generated_first,
            generated_retx_bytes:self.generated_retx,..self.sample}
    }
    fn wire(&mut self,bytes:u64){
        self.wire_active=self.wire_active.max(bytes);
        self.sample.wire_bytes=self.wire_retired.saturating_add(self.wire_active);
    }
    fn rotate_wire(&mut self,bytes:u64){
        self.wire(bytes);self.wire_retired=self.sample.wire_bytes;self.wire_active=0;
    }
}
pub(crate) struct NormalTcp{
    owner:ClientOwner,h3274_gate:Option<super::sentinel::Gate>,direct:Option<DirectOwner>,mtu:u16,inbox:SharedInbox,
    middle_ready:VecDeque<Vec<u8>>,local_ready:VecDeque<Vec<u8>>,tunnel_ready:VecDeque<WinTunnelFrame>,
    retrans_pairs:Option<PairTx>,
    retrans_pair_observe:bool,
    adaptive:Option<WinAdaptive>,
    source_turn:ServiceTurn,pressure_deferred:Option<Vec<u8>>,pressure_udp_drops:u64,pressure_scans:u64,
    pressure_rounds:crate::v4_ingress_fair::PressureRounds,pressure_deferrals:u64,pressure_qualified_turns:u64,
    h3218_priority:bool,h3218_carry_promoted:u64,
    timer:DeadlineTimer,generation:u64,carrier:&'static str,
    local_attempts:u64,middle_attempts:u64,middle_copied:u64,parse_errors:u64,
    local_peak:usize,tunnel_peak:usize,
    middle_ack_attempts:u64,middle_ack_copied:u64,middle_batch_count:u64,middle_batch_packets:u64,middle_batch_max:usize,
    probe_next:Option<Instant>,
    mss_probe:Option<(u16,[u64;4],u64)>,rx_overlap:Option<RxOverlapAudit>,
}
pub(crate) fn h3218_uplink_priority()->bool{
    std::env::var_os("WBD_H3218_UPLINK_PRIORITY").as_deref()==Some(std::ffi::OsStr::new("1"))
}
fn h3280_middle_admission(carrier:&str,value:Option<&std::ffi::OsStr>)->bool{
    match value{None=>matches!(carrier,"windows-normal"|"windows-fixed"|"windows-auto"),Some(v)=>v==std::ffi::OsStr::new("1")}
}
impl NormalTcp{
    #[cfg(test)]
    pub(crate) fn new(mtu:u16,generation:u64)->Result<(Self,TcpRx),i32>{
        Self::with_carrier(mtu,generation,"windows-normal")
    }
    pub(crate) fn with_carrier(mtu:u16,generation:u64,carrier:&'static str)->Result<(Self,TcpRx),i32>{
        let middle_admission=h3280_middle_admission(carrier,std::env::var_os("WBD_H3273_WIN_MIDDLE_ADMISSION").as_deref());
        let pair_mode=std::env::var_os("WBD_H3299_DELAYED_MIDDLE_RETRANS");
        let pair_observe=pair_mode.as_deref().is_some_and(|v|v==std::ffi::OsStr::new("0")||v==std::ffi::OsStr::new("1"));
        let pair_enable=pair_mode.as_deref()==Some(std::ffi::OsStr::new("1"));
        let inbox=Arc::new(Mutex::new(Inbox{admission:middle_admission.then(MiddleAdmission::default),pairs:WinPairInbox{rx:pair_observe.then(PairRx::new),carrier,generation},..Inbox::default()}));
        if middle_admission{eprintln!("H3273_WIN_MIDDLE_ADMISSION_START carrier={} capacity={} margin={} represented={}",carrier,INGRESS_CAP,MIDDLE_MARGIN,MIDDLE_REPRESENTED);}
        let timer=DeadlineTimer::new()?;
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_START generation={} server=false mtu={} carrier={}",generation,mtu,carrier);
        let mut owner=ClientOwner::new(mtu,mtu);
        // Both Windows native owners deliver app-side SYN-ACKs through
        // Wintun. Plain SYN peers need the local MSS aligned to the Middle
        // TCP timestamp budget; timestamp peers already account for it.
        // The old A/B switch is intentionally probe-build only.
        let align=!cfg!(feature="m0_v4_probe") ||
            std::env::var("WBD_H3067_ALIGN_LOCAL_MSS").ok().as_deref()!=Some("0");
        owner.align_plain_local_syn(align);
        let mss_probe=if cfg!(feature="m0_v4_probe"){
            std::env::var("WBD_M0_ACK_PROBE_PORT").ok()
                .and_then(|port|port.parse::<u16>().ok()).map(|port|(port,[0;4],0))
        }else{None};
        eprintln!("WBD_H3067_LOCAL_MSS_POLICY aligned={} carrier={}",align,carrier);
        Ok((Self{owner,h3274_gate:None,direct:None,mtu,inbox:Arc::clone(&inbox),
            middle_ready:VecDeque::new(),local_ready:VecDeque::new(),tunnel_ready:VecDeque::new(),
            retrans_pairs:pair_enable.then(PairTx::new),retrans_pair_observe:pair_observe,adaptive:None,
            source_turn:ServiceTurn::default(),pressure_deferred:None,pressure_udp_drops:0,pressure_scans:0,
            pressure_rounds:crate::v4_ingress_fair::PressureRounds::default(),pressure_deferrals:0,pressure_qualified_turns:0,
            h3218_priority:h3218_uplink_priority(),h3218_carry_promoted:0,
            timer,generation,carrier,local_attempts:0,middle_attempts:0,middle_copied:0,parse_errors:0,
            local_peak:0,tunnel_peak:0,middle_ack_attempts:0,middle_ack_copied:0,middle_batch_count:0,middle_batch_packets:0,middle_batch_max:0,
            probe_next:crate::v4_rust_tcp::m0_ack_probe_enabled().then(Instant::now),mss_probe,
            rx_overlap:(std::env::var_os("WBD_A4_WIN_RX_SEAT_OBS").as_deref()==Some(std::ffi::OsStr::new("1"))).then(RxOverlapAudit::default)},TcpRx{inbox:Some(inbox),middle:Vec::new(),local:Vec::new(),trace_udp:std::env::var_os("WBD_M0_ARCH_UDP_TRACE").as_deref()==Some(std::ffi::OsStr::new("1"))}))
    }
    pub(crate) fn bind_private_peer(&mut self,lease:Option<[u8;4]>){
        if let Some(ip)=lease{
            self.bind_private_peer_policy(PrivatePeerTcp::configured(ip));
        }
    }
    fn bind_private_peer_policy(&mut self,policy:PrivatePeerTcp){
        // Cold attach, before either worker can consume traffic. Install
        // one identical policy in the TCP consumer and the shared admission.
        self.inbox.lock().expect("cold Windows native private inbox").private=policy;
        self.owner.set_private_peer(policy);
    }
    fn output(&mut self,out:ClientOutput){
        self.local_ready.extend(out.local);
        let mut retrans=out.retrans.into_iter().peekable();
        for (i,mut bytes) in out.tunnel.into_iter().enumerate(){
            let kind=if retrans.peek()==Some(&i){retrans.next();SourceKind::Retx}else{SourceKind::Original};
            if let Some(adaptive)=self.adaptive.as_mut(){adaptive.generated(kind,&bytes);}
            if kind==SourceKind::Retx{if let Some(pairs)=self.retrans_pairs.as_mut(){let _=pairs.mark(&mut bytes);}}
            self.tunnel_ready.push_back(WinTunnelFrame{bytes,kind});
        }
        assert!(retrans.next().is_none(),"Windows native retrans output index");
        self.local_peak=self.local_peak.max(self.local_ready.len());
        self.tunnel_peak=self.tunnel_peak.max(self.tunnel_ready.len());
    }
    pub(crate) fn h3274_enable(&mut self,now:u64){
        let _=self.owner.h3274_sample();self.h3274_gate=Some(super::sentinel::Gate::new(now));
        eprintln!("H3274_GATE_START actual_fixed6=1 source_gate=relay_only");
    }
    pub(crate) fn h3274_refresh(&mut self,now:u64,shared:&super::sentinel::Shared){
        if let Some(g)=self.h3274_gate.as_mut(){
            g.settle(self.owner.uplink_relay_credit());
            if g.due(now){let (acked,bulk)=self.owner.h3274_sample();shared.demand(bulk);g.observe(now,super::sentinel::Demand{acked,bulk},shared.sample());}
            self.owner.set_uplink_relay_credit(g.grant(now));
        }
    }
    pub(crate) fn h3274_disable(&mut self){
        if let Some(mut g)=self.h3274_gate.take(){g.settle(self.owner.uplink_relay_credit());self.owner.set_uplink_relay_credit(None);}
    }
    pub(crate) fn h3303_start(&mut self,enabled:bool,now:u64,carrier:Option<&'static str>){
        let carrier=carrier.unwrap_or(self.carrier);
        // Both explicit observe-only and the selected controller need exact
        // Middle DATA retry provenance. Excluded owners never enter here.
        self.owner.h3303_enable_retry_marks();
        self.adaptive=Some(WinAdaptive::new(enabled,now,carrier));
        eprintln!("H3303_WIN_UPLINK_START carrier={} role=client generation={} enabled={}",carrier,self.generation,u8::from(enabled));
    }
    pub(crate) fn h3304_start(&mut self,scope:PeerServiceScope,now:u64){
        // An explicit H3304 experiment still observes retry provenance when
        // the local H3303 selector is observe-only or was not selected.
        if self.adaptive.is_none(){
            self.owner.h3303_enable_retry_marks();
            self.adaptive=Some(WinAdaptive::new(false,now,self.carrier));
        }
        self.adaptive.as_mut().unwrap().peer=Some(WinPeerService::new(scope,now));
        eprintln!("H3304_WIN_PEER_SERVICE_START carrier=normal role=client generation={}",scope.generation);
    }
    pub(crate) fn h3304_observing(&self)->bool{
        self.adaptive.as_ref().is_some_and(|a|a.peer.is_some())
    }
    pub(crate) fn h3304_reset(&mut self,scope:PeerServiceScope,now:u64){
        if let Some(a)=self.adaptive.as_mut(){if let Some(peer)=a.peer.as_mut(){
            // Old-generation credit is settled once, invalidated before the
            // next TCP pump and never inherited as new peer authority.
            a.relay.settle(self.owner.uplink_relay_credit());
            peer.reset(scope,now);
            a.relay.select_authority(now,None,None,false);
            self.owner.set_uplink_relay_credit(None);
        }}
    }
    pub(crate) fn h3304_latest(&mut self,scope:PeerServiceScope,report:AcceptedReport){
        if let Some(peer)=self.adaptive.as_mut().and_then(|a|a.peer.as_mut()){
            if peer.scope==scope{peer.accept_latest(report);}
        }
    }
    pub(crate) fn h3303_observing(&self)->bool{self.adaptive.is_some()}
    pub(crate) fn h3303_sample_due(&self,now:u64)->bool{
        self.adaptive.as_ref().is_some_and(|a|!a.grade_known||a.relay.due(now))
    }
    pub(crate) fn h3303_grade(&mut self,strength:u8){
        if let Some(a)=self.adaptive.as_mut(){a.sample.fec_strength=strength;a.grade_known=true;}
    }
    // Local native-send eligibility sampled by Game TX, not a peer receipt.
    pub(crate) fn h3303_game_lanes(&mut self,lanes:u8){
        if let Some(a)=self.adaptive.as_mut(){a.sample.game_redundant_lanes=lanes;}
    }
    pub(crate) fn h3303_wire(&mut self,bytes:u64){if let Some(a)=self.adaptive.as_mut(){a.wire(bytes);}}
    pub(crate) fn h3303_wire_rotate(&mut self,bytes:u64){if let Some(a)=self.adaptive.as_mut(){a.rotate_wire(bytes);a.grade_known=false;}}
    pub(crate) fn h3303_refresh(&mut self,now:u64){
        let Some(a)=self.adaptive.as_mut()else{return;};
        let old=self.owner.uplink_relay_credit();
        a.relay.settle(old);
        if let Some(peer)=a.peer.as_mut(){
            // Every retained report is already authenticated, same-generation
            // and strictly increasing. Use its local receive time, not the
            // polling time, for the freshness fence. No flow-table scan.
            if let Some((received_at,report))=peer.take_report(){
                let local=LocalServiceSample{actual_first_bytes:a.sample.first_bytes,
                    generated_retx_bytes:a.generated_retx,credit_used_bytes:a.relay.peer_used(),
                    demand:!self.tunnel_ready.is_empty(),rtt_ns:None};
                let _=peer.controller.observe(received_at,report,local);
            }
            let decision=peer.controller.decision(now);
            let peer_rate=if decision.fresh&&decision.active{decision.rate}else{None};
            // Settle above charged the previously granted authority exactly
            // once. The same ledger now chooses one authority, never two caps.
            a.relay.select_authority(now,None,peer_rate,false);
        }
        if a.relay.due(now){let sample=a.snapshot();a.relay.observe(now,sample);}
        let next=a.relay.grant(now);
        if old!=next{self.owner.set_uplink_relay_credit(next);}
    }
    pub(crate) fn h3303_credit_wait_ms(&self,now:u64)->Option<u32>{
        self.adaptive.as_ref()?.relay.next_credit_due_ns(now,self.owner.uplink_relay_credit())
            .map(|d|d.saturating_sub(now).div_ceil(1_000_000).clamp(1,u32::MAX as u64) as u32)
    }
    pub(crate) fn set_uplink_relay_credit(&mut self,credit:Option<usize>){self.owner.set_uplink_relay_credit(credit);}
    pub(crate) fn uplink_relay_credit(&self)->Option<usize>{self.owner.uplink_relay_credit()}
    pub(crate) fn can_accept(&self)->bool{
        self.tunnel_ready.len()<BATCH&&self.local_ready.len()<LOCAL_SOFT
    }
    pub(crate) fn local_blocked(&self)->bool{self.local_ready.len()>=LOCAL_SOFT}
    pub(crate) fn source_local_first(&self,staged:usize)->bool{
        self.can_accept()&&!self.settle_before_local(staged)&&
            self.source_turn.choose([!self.tunnel_ready.is_empty(),false,true])==Some(WorkClass::Elastic)
    }
    pub(crate) fn pop_tunnel_tagged(&mut self)->Option<(Vec<u8>,SourceKind)>{
        let p=self.tunnel_ready.pop_front()?;
        self.source_turn.charge(WorkMeta::packet(WorkClass::Middle,p.bytes.len(),None));
        Some((p.bytes,p.kind))
    }
    // Historical test/call compatibility. Actual H3299 carrier paths must
    // consume the tagged API, never erase an Extra's receipt provenance.
    pub(crate) fn pop_tunnel(&mut self)->Option<Vec<u8>>{
        self.pop_tunnel_tagged().map(|(bytes,kind)|{assert_ne!(kind,SourceKind::Extra);bytes})
    }
    pub(crate) fn append_extra(&mut self,bytes:Vec<u8>){
        self.tunnel_ready.push_back(WinTunnelFrame{bytes,kind:SourceKind::Extra});
        self.tunnel_peak=self.tunnel_peak.max(self.tunnel_ready.len());
    }
    pub(crate) fn discard_extra(&mut self,mut report:impl FnMut(usize)){
        self.tunnel_ready.retain(|p|if p.kind==SourceKind::Extra{report(p.bytes.len());false}else{true});
    }
    pub(crate) fn note_elastic_source(&mut self,ip:&[u8]){
        self.source_turn.charge(WorkMeta::packet(WorkClass::Elastic,ip.len(),None));
    }
    // A single full batch is not sustained overload. Keep the first
    // excess unprocessed source in the existing one-slot carry and submit
    // the current batch. Drop repeat bulk only after consecutive actual
    // overreads with constrained downstream credit and TCP competition.
    // No new queue, timer or extra Wintun read at zero physical credit.
    pub(crate) fn pressure_scan_allowed(&self,staged:usize)->bool{
        self.pressure_deferred.is_none()&&self.can_accept()&&!self.settle_before_local(staged)
    }
    // Only an already-read, unchanged Tunnel datagram may take the first
    // original source seat ahead of generated Middle. Never scan Wintun,
    // bypass real source credit, or change the existing settle fence.
    pub(crate) fn take_priority_deferred(&mut self,staged:usize,room:bool)->Option<Vec<u8>>{
        if !self.h3218_priority||!room||staged!=0||!self.can_accept()||self.settle_before_local(staged)||
            self.tunnel_ready.is_empty()||self.source_local_first(staged){return None}
        crate::v4_ingress_fair::h3218_priority_key(self.pressure_deferred.as_deref()?)?;
        let p=self.pressure_deferred.take()?;
        self.source_turn.charge_promoted(WorkMeta::packet(WorkClass::Elastic,p.len(),None));
        self.h3218_carry_promoted=self.h3218_carry_promoted.saturating_add(1);
        Some(p)
    }
    pub(crate) fn sparse_source_work(&self)->u64{
        let work=self.source_turn.work();work[WorkClass::Middle as usize].saturating_add(work[WorkClass::Elastic as usize])
    }
    pub(crate) fn pressure_deferred(&self)->Option<&[u8]>{self.pressure_deferred.as_deref()}
    pub(crate) fn take_sparse_deferred(&mut self,staged:usize,room:bool)->Option<Vec<u8>>{
        if !room||staged!=0||!self.can_accept()||self.settle_before_local(staged)||
            self.tunnel_ready.is_empty()||self.source_local_first(staged){return None}
        let p=self.pressure_deferred.take()?;
        self.source_turn.charge_promoted(WorkMeta::packet(WorkClass::Elastic,p.len(),None));
        Some(p)
    }
    pub(crate) fn take_pressure_deferred(&mut self)->Option<Vec<u8>>{self.pressure_deferred.take()}
    pub(crate) fn has_pressure_deferred(&self)->bool{self.pressure_deferred.is_some()}
    pub(crate) fn finish_pressure_turn(&mut self,overflow:bool,credit_limited:bool){
        if overflow&&credit_limited{if let Some(a)=self.adaptive.as_mut(){a.sample.pressure_events=a.sample.pressure_events.saturating_add(1);}}
        if overflow&&self.pressure_rounds.shedding(credit_limited){self.pressure_qualified_turns+=1;}
        self.pressure_rounds.finish(overflow,credit_limited);
    }
    pub(crate) fn pressure_source<const N:usize>(&mut self,ip:&[u8],keys:&[Option<[u8;13]>;N],keep:bool,credit_limited:bool)->bool{
        let bulk=self.pressure_rounds.shedding(credit_limited)&&!keep&&crate::v4_ingress_fair::source_class(ip)==WorkClass::Elastic&&
            crate::v4_ingress_fair::flow_key(ip).is_some_and(|key|keys.iter().filter(|k|**k==Some(key)).count()>=2);
        self.pressure_source_decided(ip,bulk)
    }
    pub(crate) fn note_sparse_room_drop(&mut self){self.pressure_udp_drops+=1;}
    pub(crate) fn pressure_source_decided(&mut self,ip:&[u8],bulk:bool)->bool{
        self.pressure_scans+=1;
        if bulk{self.pressure_udp_drops+=1;true}
        else{
            debug_assert!(self.pressure_deferred.is_none());
            self.pressure_deferrals+=1;
            self.pressure_deferred=Some(ip.to_vec());false
        }
    }
    // After draining already-generated output into a real carrier batch,
    // let that batch settle before reading more application data if the
    // owner still holds authenticated Middle inputs from its previous turn.
    // No ACK classification, new credit, queue, or extra owner service.
    pub(crate) fn settle_before_local(&self,staged:usize)->bool{
        staged!=0&&!self.middle_ready.is_empty()
    }
    pub(crate) fn local(&mut self,ip:&[u8])->bool{
        if let Some(a)=self.rx_overlap.as_mut(){a.source_local+=1;}
        match self.owner.local(ip){
            Ok(Some(out))=>{self.output(out);true},
            Ok(None)=>false,
            Err(_)=>{self.parse_errors+=1;true},
        }
    }
    pub(crate) fn local_direct(&mut self,ip:&[u8],source:std::net::Ipv4Addr,ifindex:u32,hard:usize)->Result<(),i32>{
        if self.direct.is_none(){
            self.direct=Some(DirectOwner::new(self.mtu,source,ifindex,hard).map_err(|_|BAD_STAGE)?);
        }
        let d=self.direct.as_mut().unwrap();
        match d.local(ip){
            Ok(local)=>self.output(ClientOutput{local,tunnel:Vec::new(),..Default::default()}),
            Err(_)=>self.parse_errors+=1,
        }
        Ok(())
    }
    pub(crate) fn direct_wait_handles(&self)->&[usize]{
        if !self.can_accept(){return &[]}
        self.direct.as_ref().map_or(&[],|d|d.handles())
    }
    pub(crate) fn direct_wake(&mut self,shard:usize)->Result<(),i32>{
        self.direct.as_mut().ok_or(BAD_STAGE)?.wake(shard).map_err(|_|BAD_STAGE)
    }
    pub(crate) fn note_batch(&mut self,n:usize){
        if n>0{
            self.middle_batch_count+=1;self.middle_batch_packets+=n as u64;
            self.middle_batch_max=self.middle_batch_max.max(n);
        }
    }
    pub(crate) fn note_middle(&mut self,ip:&[u8],at:Instant,copied:bool,kind:SourceKind,attempted:bool)->Result<(),i32>{
        if let Some(a)=self.rx_overlap.as_mut(){a.source_m4+=1;}
        // Generated inner ACK records have no DATA admission receipt. Count
        // actual attempts separately so a core-generated ACK is not confused
        // with a descriptor submitted to the carrier.
        if ip.len()>=40&&ip[0]==0x45&&ip[9]==6&&
            ip.len()==20+usize::from(ip[32]>>4)*4&&ip[33]&0x17==0x10{
            self.middle_ack_attempts+=1;self.middle_ack_copied+=u64::from(copied);
            // Reuse existing retransmission trace, restricted to the main
            // test flow. The actual attempt clock is before XDP submit,
            // accepted-prefix receipt is recorded after submit returns.
            #[cfg(feature="m0_v4_probe")]
            if u16::from_be_bytes([ip[22],ip[23]])==5400&&crate::v4_rust_tcp::m0_trace_enabled(){
                crate::v4_rust_tcp::probe_record!("WBD_M0_RETRANS_TRACE event=win_ack_submit seq={} ack={} src={} dst={} at={:?} completed_at={:?} copied={}",v0=u32::from_be_bytes(ip[24..28].try_into().unwrap()),v1=u32::from_be_bytes(ip[28..32].try_into().unwrap()),v2=u16::from_be_bytes([ip[20],ip[21]]),v3=u16::from_be_bytes([ip[22],ip[23]]),v4=at,v5=Instant::now(),v6=copied);
            }
        }
        if let Some(a)=attempt(ip,at){
            self.middle_attempts+=1;self.middle_copied+=u64::from(copied);
            if let Some(adaptive)=self.adaptive.as_mut(){let h=20+usize::from(a.header[32]>>4)*4;adaptive.receipt(kind,(a.len-h) as u64,copied,attempted);}
            if let Some((port,buckets,bytes))=self.mss_probe.as_mut() {
                if copied&&u16::from_be_bytes([ip[22],ip[23]])==*port{
                    let payload=ip.len()-20-usize::from(ip[32]>>4)*4;
                    let bucket=match payload {1..=16=>0,17..=32=>1,33..=511=>2,_=>3};
                    buckets[bucket]+=1; *bytes+=payload as u64;
                }
            }
            self.owner.admit_header(false,&a.header,a.len,a.at).map_err(|_|BAD_STAGE)?;
        }
        Ok(())
    }
    pub(crate) fn flush_local(&mut self,send:&ReturnTx,wake:&WakeEvent)->Result<bool,i32>{
        let moved=send.move_ready(&mut self.local_ready)?;
        if moved!=0{wake.wake().map_err(|_|BAD_STAGE)?;}
        Ok(moved!=0)
    }
    pub(crate) fn pump(&mut self,send:&ReturnTx,wake:&WakeEvent)->Result<bool,i32>{
        if let Some(a)=self.rx_overlap.as_mut(){a.pump_consumed=0;a.pump_receipts=0;a.pump_service=false;a.source_local=0;a.source_m4=0;}
        let mut progressed=self.flush_local(send,wake)?;
        // One batch ownership transfer, not one lock/notification per packet.
        let (receipts,ingress_len,ingress_peak,ingress_full)={
            let mut inq=self.inbox.lock().map_err(|_|BAD_STAGE)?;
            // Reuse all existing ready seats after a partial output-limited
            // turn. FIFO order and the same 32-entry capacity are preserved.
            let n=inq.middle.len().min(INPUT_TURN-self.middle_ready.len());
            inq.drain_ready(&mut self.middle_ready,n);
            (std::mem::take(&mut inq.local),inq.middle.len(),inq.peak,inq.dropped)
        };
        if let Some(a)=self.rx_overlap.as_mut(){a.pump_receipts=receipts.len();}
        for a in receipts{
            self.local_attempts+=1;
            let direct=if let Some(d)=self.direct.as_mut(){d.admit(&a.header,a.len,a.at).map_err(|_|BAD_STAGE)?}else{false};
            if !direct{self.owner.admit_header(true,&a.header,a.len,a.at).map_err(|_|BAD_STAGE)?;}
            progressed=true;
        }
        let mut consumed=0;
        while consumed<INPUT_TURN&&self.can_accept()&&!self.middle_ready.is_empty(){
            let (out,n,errors)=self.owner.middle_ready_run(&mut self.middle_ready,INPUT_TURN-consumed,BATCH-self.tunnel_ready.len());
            self.parse_errors+=errors;
            self.output(out);
            consumed+=n;
            progressed=true;
        }
        if let Some(a)=self.rx_overlap.as_mut(){a.pump_consumed=consumed;}
        if self.can_accept(){
            if let Some(a)=self.rx_overlap.as_mut(){a.pump_service=true;}
            let now=Instant::now();
            let out=self.owner.service(now).map_err(|_|BAD_STAGE)?;
            progressed|=!out.local.is_empty()||!out.tunnel.is_empty();
            self.output(out);
        }
        if self.can_accept(){
            if let Some(d)=self.direct.as_mut(){
                let (local,ready)=d.service(Instant::now()).map_err(|_|BAD_STAGE)?;
                progressed|=ready||!local.is_empty();
                self.output(ClientOutput{local,tunnel:Vec::new(),..Default::default()});
            }
        }
        progressed|=self.flush_local(send,wake)?;
        if self.probe_next.is_some_and(|d|Instant::now()>=d){
            let now=Instant::now();self.probe_next=Some(now+Duration::from_secs(1));
            let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
            crate::v4_rust_tcp::probe_record!("WBD_WIN_TCP_SERVICE wall_ns={} ack_attempts={} ack_copied={} batches={} packets={} batch_max={} local_pending={} tunnel_pending={} middle_ready={} ingress_len={} ingress_peak={} ingress_full={}",v0=wall_ns,v1=self.middle_ack_attempts,v2=self.middle_ack_copied,v3=self.middle_batch_count,v4=self.middle_batch_packets,v5=self.middle_batch_max,v6=self.local_ready.len(),v7=self.tunnel_ready.len(),v8=self.middle_ready.len(),v9=ingress_len,v10=ingress_peak,v11=ingress_full);
        }
        Ok(progressed)
    }
    // The caller invokes this ONLY before the already-existing extra RX drive.
    // It measures the leftover original pump budget and prefix, not a new seat.
    pub(crate) fn observe_extra_rx_begin(&mut self)->Option<RxOverlapStamp>{
        let a=self.rx_overlap.as_ref()?;
        let remaining=INPUT_TURN.saturating_sub(a.pump_consumed);
        let residual=self.middle_ready.len();
        let room=self.can_accept();
        let prefix=self.middle_ready.iter().take(remaining.min(4))
            .take_while(|p|self.owner.observe_known_middle_shape(p)).count();
        let (inq_middle,inq_local,inq_dropped)={
            let q=self.inbox.lock().ok()?;
            (q.middle.len(),q.local.len(),q.dropped)
        };
        let clean_before=prefix!=0&&room&&!a.pump_service&&a.source_local==0&&a.source_m4==0&&inq_local==0;
        let a=self.rx_overlap.as_mut().unwrap();
        a.turns+=1;a.pump_full+=u64::from(remaining==0);
        a.pump_service_turns+=u64::from(a.pump_service);
        a.residual_turns+=u64::from(residual!=0);a.remaining_turns+=u64::from(residual!=0&&remaining!=0);
        a.room_turns+=u64::from(residual!=0&&remaining!=0&&room);
        a.known_prefix_turns+=u64::from(prefix!=0);a.known_prefix_packets+=prefix as u64;
        a.clean_before+=u64::from(clean_before);a.pre_local_receipts+=inq_local as u64;
        a.pump_local_receipts+=a.pump_receipts as u64;
        a.source_local_calls+=a.source_local;a.source_m4_calls+=a.source_m4;
        Some(RxOverlapStamp{at:Instant::now(),inq_middle,inq_local,inq_dropped,clean_before})
    }
    pub(crate) fn observe_extra_rx_end(&mut self,stamp:Option<RxOverlapStamp>,worked:bool){
        let Some(s)=stamp else{return};
        let elapsed=s.at.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        let Ok(q)=self.inbox.lock()else{return};
        let a=self.rx_overlap.as_mut().unwrap();
        let new_local=q.local.len().saturating_sub(s.inq_local);
        let clean_after=s.clean_before&&new_local==0;
        a.worked+=u64::from(worked);a.extra_local_receipts+=new_local as u64;
        a.extra_middle_net+=q.middle.len().saturating_sub(s.inq_middle) as u64;
        a.extra_middle_refused+=q.dropped.saturating_sub(s.inq_dropped);
        a.actual_rx_ns=a.actual_rx_ns.saturating_add(elapsed);
        a.clean_after+=u64::from(clean_after);a.clean_worked+=u64::from(clean_after&&worked);
        if clean_after&&worked{a.clean_rx_ns=a.clean_rx_ns.saturating_add(elapsed);}
    }
    pub(crate) fn wait_event(&self)->Result<Option<usize>,i32>{
        // If a real output slot is blocked, its existing native completion or
        // Wintun writer credit wakes us; never spin on an expired deadline.
        let d=if self.can_accept(){
            self.owner.next_deadline().into_iter().chain(self.direct.as_ref().and_then(|d|d.deadline())).min()
        }else{None};
        self.timer.arm(d)
    }
}
impl Drop for NormalTcp{
    fn drop(&mut self){
        // Same cold selector as the RX table. Explicit0 observes a zero
        // TX pair count without allocating or marking any live packet;
        // explicit1 reports the actual logical owner generator at Stop.
        // Do not consult mutable process environment on worker teardown.
        if let Some(pairs)=self.retrans_pairs.as_ref(){pairs.report_for(self.carrier,"client",self.generation);}
        else if self.retrans_pair_observe{PairTx::new().report_for(self.carrier,"client",self.generation);}
        self.h3274_disable();
        if let Some(a)=self.adaptive.as_mut(){
            a.relay.settle(self.owner.uplink_relay_credit());let sample=a.snapshot();a.relay.finish(sample);a.relay.report(a.carrier,self.generation);
            if let Some(peer)=a.peer.as_ref(){
                let s=peer.controller.stats();
                eprintln!("H3304_WIN_PEER_SERVICE_STOP carrier=normal role=client generation={} accepted={} wrong_scope={} stale_or_duplicate={} invalid={} gaps={} rebases={} pressure_reports={} healthy_reports={} work_reports={} triggers={} reductions={} recoveries={} improved={} no_response={} unused_releases={} stale_releases={} releases={} min_cap={} last_peer_rate={} last_local_rate={} last_pressure_score={} last_initial_rate={} peer_selected={} peer_accepted_payload={}",
                    peer.scope.generation,s.accepted,s.wrong_scope,s.stale_or_duplicate,s.invalid,s.gaps,s.rebases,s.pressure_reports,s.healthy_reports,s.work_reports,s.triggers,s.reductions,s.recoveries,s.improved,s.no_response,s.unused_releases,s.stale_releases,s.releases,s.min_cap,s.last_peer_rate,s.last_local_rate,s.last_pressure_score,s.last_initial_rate,u8::from(a.relay.peer_selected()),a.relay.peer_used());
            }
            eprintln!("H3303_WIN_UPLINK_RECEIPTS carrier={} role=client generation={} generated_first_bytes={} generated_retx_bytes={} actual_first_bytes={} actual_retx_bytes={} data_noncopy={} wire_bytes={} pressure_events={} fec_strength={} game_redundant_lanes={}",a.carrier,self.generation,a.generated_first,a.generated_retx,a.sample.first_bytes,a.sample.retx_bytes,a.noncopy_data,a.sample.wire_bytes,a.sample.pressure_events,a.sample.fec_strength,a.sample.game_redundant_lanes);
        }
        let q=self.inbox.lock().unwrap();
        if let Some(a)=self.rx_overlap.as_ref(){
            eprintln!("WBD_A4_WIN_RX_SEAT_OBS generation={} carrier={} extra_calls={} extra_worked={} pump_full={} pump_service={} residual_turns={} residual_budget_turns={} residual_budget_room_turns={} known_prefix_turns={} known_prefix_packets={} retrospective_clean_before={} retrospective_clean_after={} clean_worked={} pump_local_receipts={} pre_local_receipts={} extra_local_receipts={} extra_middle_net={} extra_middle_refused={} source_local_calls={} source_m4_calls={} actual_rx_ns={} clean_rx_ns={}",
                self.generation,self.carrier,a.turns,a.worked,a.pump_full,a.pump_service_turns,a.residual_turns,a.remaining_turns,a.room_turns,a.known_prefix_turns,a.known_prefix_packets,a.clean_before,a.clean_after,a.clean_worked,a.pump_local_receipts,a.pre_local_receipts,a.extra_local_receipts,a.extra_middle_net,a.extra_middle_refused,a.source_local_calls,a.source_m4_calls,a.actual_rx_ns,a.clean_rx_ns);
        }
        if let Some(a)=q.admission.as_ref(){eprintln!("H3273_WIN_MIDDLE_ADMISSION_STOP carrier={} activations={} scanned={} early={} low_occupancy_admitted={} active={} known={} peak_known={} peak_flows={} invariant_errors={} consistent={} ingress_peak={}",self.carrier,a.activations,a.scanned,a.early,a.low_occupancy_admitted,a.active,a.known,a.peak_known,a.peak_flows,a.invariant_errors,a.consistent(&q.middle),q.peak);}
        eprintln!("WBD_WIN_RUST_TCP_STOP generation={} local_attempts={} middle_attempts={} middle_copied={} ingress_full={} ingress_peak={} parse_errors={} local_peak={} tunnel_peak={} pending_local={} pending_tunnel={} pending_middle={}",
            self.generation,self.local_attempts,self.middle_attempts,self.middle_copied,q.dropped,q.peak,self.parse_errors,
            self.local_peak,self.tunnel_peak,self.local_ready.len(),self.tunnel_ready.len(),self.middle_ready.len()+q.middle.len());
        eprintln!("WBD_M0_WORK_SOURCE_STOP carrier={} work={:?} pressure_scans={} udp_drops={} deferred={} pressure_deferrals={} pressure_qualified_turns={}",self.carrier,self.source_turn.work(),self.pressure_scans,self.pressure_udp_drops,u8::from(self.pressure_deferred.is_some()),self.pressure_deferrals,self.pressure_qualified_turns);
        if self.h3218_priority{eprintln!("WBD_H3218_WIN_CARRY_STOP carrier={} promoted={} stage=source_before_seal",self.carrier,self.h3218_carry_promoted);}
        eprintln!("WBD_WIN_TCP_SERVICE_STOP ack_attempts={} ack_copied={} batches={} packets={} batch_max={}",
            self.middle_ack_attempts,self.middle_ack_copied,self.middle_batch_count,self.middle_batch_packets,self.middle_batch_max);
        if let Some((_,b,bytes))=self.mss_probe {
            eprintln!("WBD_H3067_MIDDLE_PAYLOAD_STOP bytes={} size_1_16={} size_17_32={} size_33_511={} size_512_plus={}",
                bytes,b[0],b[1],b[2],b[3]);
        }
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_STOP generation={} flows_and_sockets_dropped=1 carrier={}",self.generation,self.carrier);
    }
}
// This is only the post-authenticated tunnel dispatch selector, not
// acceptance. Short/nonfirst TCP fragments must still reach the existing
// leased private-peer predicate (otherwise reject), never bypass it via
// the ordinary non-TCP Wintun path. Direct-return queue policy is unchanged.
fn is_tunnel_tcp_ipv4(packet:&[u8])->bool{
    packet.len()>=20&&packet[0]>>4==4&&packet[9]==6
}
#[derive(Default)]
pub(crate) struct TcpRx{inbox:Option<SharedInbox>,middle:Vec<Vec<u8>>,local:Vec<Attempt>,trace_udp:bool}
impl TcpRx{
    pub(crate) fn deliver(&mut self,tun:&mut WintunTx,packet:&[u8])->Result<bool,i32>{
        if self.capture_middle(packet){return Ok(true)}
        tunnel_write_result(tun.deliver_authenticated(packet),self.inbox.is_some())
    }
    // The FEC decoder already owns the delivered frame. Move it into the
    // existing inbox batch instead of making another full payload copy.
    pub(crate) fn deliver_owned(&mut self,tun:&mut WintunTx,packet:Vec<u8>)->Result<bool,i32>{
        if self.inbox.is_some()&&is_tunnel_tcp_ipv4(&packet){
            self.middle.push(packet);
            return Ok(true)
        }
        tunnel_write_result(tun.deliver_authenticated(&packet),self.inbox.is_some())
    }
    // Game retains its existing deferred non-TCP Wintun write. Authenticated
    // TCP is handed to the same bounded logical ingress as Normal.
    pub(crate) fn capture_middle(&mut self,packet:&[u8])->bool{
        if self.inbox.is_some()&&is_tunnel_tcp_ipv4(packet){
            self.middle.push(packet.to_vec());true
        }else{false}
    }
    pub(crate) fn local_attempt(&mut self,packet:&[u8],at:Instant){
        if self.inbox.is_some(){
            if let Some(a)=attempt(packet,at){self.local.push(a)}
        }
    }
    pub(crate) fn trace_udp(&self)->bool{self.trace_udp}
    fn transfer(&mut self,q:&mut Inbox){
        q.transfer_middle(&mut self.middle);
        q.local.append(&mut self.local);
    }
    pub(crate) fn publish(&mut self,wake:&WakeEvent)->Result<(),i32>{
        if self.middle.is_empty()&&self.local.is_empty(){return Ok(())}
        let inbox=self.inbox.as_ref().unwrap().clone();
        let mut q=inbox.lock().map_err(|_|BAD_STAGE)?;
        self.transfer(&mut q);drop(q);
        wake.wake().map_err(|_|BAD_STAGE)
    }
}
// In the dual TCP path, middle TCP has already been handed to its owner.
// The remaining Wintun write is a datagram delivery, not a carrier failure.
// Ring capacity refusal drops this delivery only, just as Direct UDP does.
#[inline]
fn tunnel_write_result(result:Result<(),io::NativeIoError>,dual_tcp:bool)->Result<bool,i32>{
    match result{
        Ok(())=>Ok(true),
        Err(io::NativeIoError::BufferTooSmall) if dual_tcp=>Ok(false),
        Err(error)=>{
            eprintln!("WBD_WINDOWS_TUNNEL_WINTUN_WRITE_FAILED error={error:?}");
            Err(BAD_STAGE)
        },
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn h3280_middle_selector_normal_only(){
        for carrier in ["windows-normal","windows-fixed","windows-auto"]{
            assert!(h3280_middle_admission(carrier,None));
            assert!(!h3280_middle_admission(carrier,Some(std::ffi::OsStr::new("0"))));
        }
        for carrier in ["windows-game2","windows-game4","other"]{
            assert!(!h3280_middle_admission(carrier,None));
            assert!(h3280_middle_admission(carrier,Some(std::ffi::OsStr::new("1"))));
        }
    }
    #[test]
    fn h3273_pressure_map_keeps_capacity_fifo_and_exact_default(){
        fn frame(port:u16,id:u16)->Vec<u8>{
            let mut p=vec![0u8;40];p[0]=0x45;p[2..4].copy_from_slice(&40u16.to_be_bytes());
            p[4..6].copy_from_slice(&id.to_be_bytes());p[9]=6;p[12]=10;p[16]=20;
            p[20..22].copy_from_slice(&port.to_be_bytes());p[22..24].copy_from_slice(&80u16.to_be_bytes());p[32]=0x50;p
        }
        let a=|id|frame(5400,id);let b=|id|frame(5401,id);
        let mut old=Inbox::default();
        let mut q=Inbox{admission:Some(MiddleAdmission::default()),..Inbox::default()};
        let base=(0..(INGRESS_CAP-MIDDLE_MARGIN) as u16).map(a).collect::<Vec<_>>();
        q.transfer_middle(&mut base.clone());old.transfer_middle(&mut base.clone());
        assert_eq!(q.middle,old.middle);assert!(!q.admission.as_ref().unwrap().active);
        let incoming=vec![a(1000),b(1001),a(1002),b(1003)];
        q.transfer_middle(&mut incoming.clone());old.transfer_middle(&mut incoming.clone());
        assert_eq!(q.middle.len(),INGRESS_CAP-MIDDLE_MARGIN+2);
        assert_eq!(old.middle.len(),INGRESS_CAP-MIDDLE_MARGIN+4);
        let stat=q.admission.as_ref().unwrap();
        assert_eq!((stat.activations,stat.scanned,stat.early,stat.low_occupancy_admitted),(1,992,2,2));
        assert!(stat.consistent(&q.middle));
        assert_eq!(q.middle[q.middle.len()-2],b(1001));assert_eq!(q.middle[q.middle.len()-1],b(1003));
        for i in 0..40u16{q.transfer_middle(&mut vec![frame(6000+i,i)]);}
        assert_eq!(q.middle.len(),INGRESS_CAP);
        assert_eq!(q.dropped,12);assert_eq!(q.admission.as_ref().unwrap().activations,1);
        let mut ready=VecDeque::new();
        for _ in 0..16{q.drain_ready(&mut ready,32);assert!(q.admission.as_ref().unwrap().consistent(&q.middle));}
        assert_eq!(q.middle.len(),512);assert!(q.admission.as_ref().unwrap().active);
        q.drain_ready(&mut ready,32);assert!(!q.admission.as_ref().unwrap().active);
        assert_eq!(ready.len(),544);
        assert_eq!(ready.into_iter().collect::<Vec<_>>(),base[..544]);
        assert!(q.admission.as_ref().unwrap().consistent(&q.middle));
        let mut bad=a(0);bad[6]=0x20;assert!(middle_key(&bad).is_none());
        let mut bad=a(0);bad[32]=0x40;assert!(middle_key(&bad).is_none());
        let mut bad=a(0);bad[3]=39;assert!(middle_key(&bad).is_none());
    }
    #[test]
    fn w2_ready_batch_preserves_credit_fifo(){
        let q=Arc::new(Mutex::new(ReturnBatch{packets:VecDeque::new(),borrowed:0}));
        let tx=ReturnTx::Batch(q.clone());
        let rx=ReturnRx::Batch{shared:q.clone(),ready:std::cell::RefCell::new(VecDeque::new()),consumed:std::cell::Cell::new(0)};
        let mut source:VecDeque<_>=(0..RETURN_CAP).map(|i|vec![i as u8]).collect();
        for _ in 0..RETURN_CAP/INPUT_TURN{assert_eq!(tx.move_ready(&mut source),Ok(INPUT_TURN));}
        assert_eq!(rx.try_recv().unwrap(),vec![0]);
        assert!(matches!(tx.try_send(vec![9]),Err(TrySendError::Full(_))));
        rx.finish_turn().unwrap();
        tx.try_send(vec![9]).unwrap();
        for i in 1..RETURN_CAP{assert_eq!(rx.try_recv().unwrap(),vec![i as u8]);}
        assert_eq!(rx.try_recv().unwrap(),vec![9]);rx.finish_turn().unwrap();
        assert_eq!(q.lock().unwrap().borrowed,0);
    }
    #[test]
    fn h2741_tunnel_datagram_ring_full_is_local_loss_not_worker_failure(){
        use io::NativeIoError;
        assert_eq!(tunnel_write_result(Ok(()),true),Ok(true));
        assert_eq!(tunnel_write_result(Err(NativeIoError::BufferTooSmall),true),Ok(false));
        assert_eq!(tunnel_write_result(Err(NativeIoError::BufferTooSmall),false),Err(BAD_STAGE));
        assert_eq!(tunnel_write_result(Err(NativeIoError::Driver(6)),true),Err(BAD_STAGE));
        assert_eq!(tunnel_write_result(Err(NativeIoError::InvalidFrame),true),Err(BAD_STAGE));
    }
    #[test]
    fn h3281_short_tunnel_tcp_fragment_still_goes_to_owner(){
        let mut ip=[0u8;27];ip[0]=0x45;ip[9]=6;ip[7]=3;
        let (_owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        assert!(rx.capture_middle(&ip));assert_eq!(rx.middle,[ip.to_vec()]);
        assert!(!is_direct_tcp_ipv4(&ip));
        ip[9]=17;assert!(!rx.capture_middle(&ip));
    }
    #[test]
    fn native_receipt_is_data_attempt_not_ack_or_control(){
        let mut ip=[0u8;41];ip[0]=0x45;ip[9]=6;ip[32]=0x50;ip[33]=0x10;
        let at=Instant::now();
        assert!(attempt(&ip[..40],at).is_none());
        assert_eq!(attempt(&ip,at).unwrap().len,41);
        ip[33]=0x12;assert!(attempt(&ip,at).is_none());
    }
    #[test]
    fn ready_middle_ingress_is_not_serialized_by_first_output(){
        // Complete IPv4/TCP ACK with valid checksums, no matching local flow.
        // Each real core input generates a RST in tunnel_ready. Old adapter
        // serviced only the first input, even with a whole ready batch.
        let ip=vec![69,0,0,40,0,0,64,0,64,6,110,138,192,0,2,2,10,66,0,2,21,24,156,65,0,0,0,10,0,0,0,20,80,16,255,255,50,23,0,0];
        let (mut owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        let wake=WakeEvent::new_auto().unwrap();
        let (send,_recv)=return_channel();
        for _ in 0..BATCH{rx.middle.push(ip.clone());}
        rx.publish(&wake).unwrap();
        assert!(owner.pump(&send,&wake).unwrap());
        assert_eq!(owner.tunnel_ready.len(),BATCH);
        assert_eq!(owner.parse_errors,0);
        assert!(owner.middle_ready.is_empty());
        assert!(!owner.can_accept());
        assert!(owner.pop_tunnel().is_some());
        assert!(owner.can_accept());
    }
    #[test]
    fn partial_ready_turn_refills_existing_seats(){
        let ip=vec![69,0,0,40,0,0,64,0,64,6,110,138,192,0,2,2,10,66,0,2,21,24,156,65,0,0,0,10,0,0,0,20,80,16,255,255,50,23,0,0];
        let (mut owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        let wake=WakeEvent::new_auto().unwrap();
        let (send,_recv)=return_channel();
        for _ in 0..INPUT_TURN+8{rx.middle.push(ip.clone());}
        rx.publish(&wake).unwrap();
        assert!(owner.pump(&send,&wake).unwrap());
        assert_eq!(owner.middle_ready.len(),INPUT_TURN-BATCH);
        assert_eq!(owner.inbox.lock().unwrap().middle.len(),8);
        assert!(owner.settle_before_local(1));
        assert!(!owner.settle_before_local(0));
        for _ in 0..BATCH{assert!(owner.pop_tunnel().is_some());}
        assert!(owner.pump(&send,&wake).unwrap());
        assert_eq!(owner.inbox.lock().unwrap().middle.len(),0);
        assert_eq!(owner.middle_ready.len(),8);
        assert_eq!(owner.tunnel_ready.len(),BATCH);
        assert!(owner.settle_before_local(BATCH));
        owner.middle_ready.clear();
        assert!(!owner.settle_before_local(BATCH));
        assert_eq!(owner.parse_errors,0);
    }
    #[test]
    fn h3218_carry_preserves_credit_fence_and_bulk_turn(){
        let echo=vec![69,0,0,28,0,1,64,0,64,1,182,220,192,0,2,2,192,0,2,1,8,0,247,253,0,1,0,1];
        let (mut owner,_)=NormalTcp::new(1389,1).unwrap();
        owner.h3218_priority=true;
        owner.pressure_deferred=Some(echo.clone());
        owner.tunnel_ready.push_back(WinTunnelFrame{bytes:vec![0;1400],kind:SourceKind::Original});
        assert!(owner.take_priority_deferred(0,false).is_none());
        assert!(owner.take_priority_deferred(1,true).is_none());
        owner.local_ready.resize(LOCAL_SOFT,vec![]);
        assert!(owner.take_priority_deferred(0,true).is_none());
        owner.local_ready.clear();
        owner.h3218_priority=false;
        assert!(owner.take_priority_deferred(0,true).is_none());
        owner.h3218_priority=true;
        assert_eq!(owner.take_priority_deferred(0,true),Some(echo));
        assert!(!owner.source_local_first(1));
        assert!(owner.take_priority_deferred(0,true).is_none());
        assert_eq!(owner.h3218_carry_promoted,1);
        assert_eq!(owner.pop_tunnel().unwrap().len(),1400);
        assert_eq!(owner.source_turn.work(),[3,0,2]);
    }
    #[test]
    fn h3303_windows_exact_source_receipts_and_pressure(){
        use crate::v4_rust_tcp::delayed_retrans::pair_test_packet;
        let p=pair_test_packet(b"Middle payload");
        let n=14u64;
        let mut a=WinAdaptive::new(false,0,"windows-fixed");
        a.generated(SourceKind::Original,&p);a.generated(SourceKind::Retx,&p);
        a.generated(SourceKind::Extra,&p);
        let h=20+usize::from(p[32]>>4)*4;
        a.generated(SourceKind::Original,&p[..h]); // ACK-only
        assert_eq!((a.generated_first,a.generated_retx),(n,n));
        a.receipt(SourceKind::Original,n,true,true);
        a.receipt(SourceKind::Retx,n,true,true);
        a.receipt(SourceKind::Extra,n,true,true);
        a.receipt(SourceKind::Retx,n,false,false); // no same-turn receipt, not stress
        assert_eq!(a.sample.pressure_events,0);
        a.receipt(SourceKind::Retx,n,false,true); // actual native miss
        assert_eq!((a.sample.first_bytes,a.sample.retx_bytes,a.noncopy_data,a.sample.pressure_events),(n,n,2,1));
        // Logical generation can precede a positive receipt or be refused.
        // Keep the two populations independent across repeated snapshots.
        a.generated(SourceKind::Original,&p);a.generated(SourceKind::Retx,&p);a.generated(SourceKind::Retx,&p);
        for _ in 0..2{
            let snap=a.snapshot();
            assert_eq!((snap.generated_first_bytes,snap.generated_retx_bytes),(n*2,n*3));
            assert_eq!((snap.first_bytes,snap.retx_bytes),(n,n));
        }
        a.wire(100);a.rotate_wire(150);a.wire(25);
        assert_eq!(a.sample.wire_bytes,175);
        assert_eq!((h3303_fec_strength(None),h3303_fec_strength(Some(0)),h3303_fec_strength(Some(6))),(0,2,20));
        let (mut owner,_)=NormalTcp::new(1389,1).unwrap();
        assert!(!owner.owner.h3303_retry_marks_selected());
        owner.h3303_start(false,0,None);
        assert!(owner.owner.h3303_retry_marks_selected());
        assert_eq!(owner.adaptive.as_ref().unwrap().sample.game_redundant_lanes,0);
        owner.finish_pressure_turn(false,true);
        owner.finish_pressure_turn(true,false);
        assert_eq!(owner.adaptive.as_ref().unwrap().sample.pressure_events,0);
        owner.finish_pressure_turn(true,true);
        assert_eq!(owner.adaptive.as_ref().unwrap().sample.pressure_events,1);
        owner.h3303_refresh(0);
        assert_eq!(owner.uplink_relay_credit(),None);
        assert_eq!(owner.h3303_credit_wait_ms(0),None);
    }
    #[test]
    fn h3304_windows_peer_latest_scope_and_rekey_fence(){
        use crate::v4_peer_pressure_wire::PeerPressureReport;
        let old=PeerServiceScope{logical_epoch:[4;16],generation:7};
        let new=PeerServiceScope{logical_epoch:[5;16],generation:8};
        let metrics=PeerPressureReport{consumed_work:500,completed_bytes:Some(100_000),
            queued:12,capacity:1024,refused_delta:2,observed_peak_depth:20,sample_ms:200,
            oldest_age_lower_bound_ms:u16::MAX,demand:true};
        let report=|seq|AcceptedReport{seq,metrics,received_at_ns:250_000_000};
        let (mut owner,_)=NormalTcp::new(1389,1).unwrap();
        owner.h3304_start(old,0);
        owner.h3304_latest(new,report(99)); // not current authenticated Entry
        assert!(owner.adaptive.as_ref().unwrap().peer.as_ref().unwrap().latest.is_none());
        owner.h3304_latest(old,report(3));owner.h3304_latest(old,report(2));
        owner.h3304_latest(old,report(3));
        let peer=owner.adaptive.as_mut().unwrap().peer.as_mut().unwrap();
        let (received,sample)=peer.take_report().unwrap();
        assert_eq!((received,sample.seq),(250_000_000,3));
        assert_eq!(sample.scope.generation,old.generation);
        assert_eq!(sample.scope.logical_epoch,old.logical_epoch);
        assert_eq!(sample.oldest_age_lower_bound_ms,None);
        assert!(peer.take_report().is_none());
        owner.h3304_reset(new,300_000_000);
        owner.h3304_latest(old,report(4));owner.h3304_latest(new,report(1));
        let peer=owner.adaptive.as_ref().unwrap().peer.as_ref().unwrap();
        assert_eq!(peer.last_seen,Some(1));
        assert_eq!(owner.uplink_relay_credit(),None);
    }
    #[test]
    fn h3302_windows_private_raw_marker_is_not_decoded_or_suppressed(){
        use crate::v4_rust_tcp::delayed_retrans::pair_test_packet;
        // Produce a checksum-valid packet addressed to the real leased
        // private host, with the same marker shape as generated retries.
        fn checksum(bytes:&[u8])->u16{
            let mut words=bytes.chunks_exact(2);
            let mut sum=words.by_ref().map(|w|u32::from(u16::from_be_bytes([w[0],w[1]]))).sum::<u32>();
            if let Some(&v)=words.remainder().first(){sum+=u32::from(v)<<8;}
            while sum>>16!=0{sum=(sum&0xffff)+(sum>>16)}
            !(sum as u16)
        }
        let own=[10,66,0,2];
        let mut raw=pair_test_packet(b"ordinary private raw data");
        raw[12..16].copy_from_slice(&[10,67,0,3]);
        raw[16..20].copy_from_slice(&own);
        raw[10..12].fill(0);
        let check=checksum(&raw[..20]);raw[10..12].copy_from_slice(&check.to_be_bytes());
        raw[36..38].fill(0);
        let mut pseudo=raw[12..20].to_vec();pseudo.extend_from_slice(&[0,6]);
        pseudo.extend_from_slice(&((raw.len()-20) as u16).to_be_bytes());
        pseudo.extend_from_slice(&raw[20..]);
        let check=checksum(&pseudo);raw[36..38].copy_from_slice(&check.to_be_bytes());
        assert!(PairTx::new().mark(&mut raw));assert!(pair_tagged(&raw));
        let (mut owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        let policy=PrivatePeerTcp::pair_test_private(own);
        assert!(policy.pair_passthrough(&raw,false));
        owner.bind_private_peer_policy(policy);
        // Even two byte-identical marked-looking private packets are
        // independently admitted, neither stripped nor pair committed.
        assert!(rx.capture_middle(&raw));assert!(rx.capture_middle(&raw));
        {
            let inbox=Arc::clone(&owner.inbox);
            let mut q=inbox.lock().unwrap();
            rx.transfer(&mut q);
            assert_eq!(q.dropped,0);
            assert_eq!(q.middle,VecDeque::from([raw.clone(),raw.clone()]));
            q.drain_ready(&mut owner.middle_ready,2);
        }
        for _ in 0..2{
            let p=owner.middle_ready.pop_front().unwrap();
            assert_eq!(owner.owner.middle(&p).unwrap().local,[raw.clone()]);
        }
    }
    #[test]
    fn h3302_windows_pair_real_admission_before_commit(){
        use crate::v4_rust_tcp::delayed_retrans::pair_test_packet;
        let normal=pair_test_packet(b"real Middle retry");
        let (mut owner,_rx)=NormalTcp::new(1389,1).unwrap();
        // No process-wide env mutation; explicit cold-equivalent selector.
        owner.retrans_pairs=Some(PairTx::new());
        owner.output(ClientOutput{tunnel:vec![normal.clone(),normal.clone()],retrans:vec![1],..Default::default()});
        let (ordinary,kind)=owner.pop_tunnel_tagged().unwrap();
        assert_eq!((ordinary,kind),(normal.clone(),SourceKind::Original));
        let (first,kind)=owner.pop_tunnel_tagged().unwrap();
        assert_eq!(kind,SourceKind::Retx);assert!(pair_tagged(&first));
        let extra=first.clone();
        // The exact same ordinary sequence generated as an INDEPENDENT
        // retry must receive a distinct pair ID, not a seq-only identity.
        owner.output(ClientOutput{tunnel:vec![normal.clone()],retrans:vec![0],..Default::default()});
        let (independent,_)=owner.pop_tunnel_tagged().unwrap();
        assert!(pair_tagged(&independent));assert_ne!(first,independent);
        for admission in [false,true]{
            let mut q=Inbox{admission:admission.then(MiddleAdmission::default),..Inbox::default()};
            if admission{
                // Same represented tuple near the 992 seat threshold: real
                // early rejection, even though the packet is valid and tagged.
                q.transfer_middle(&mut vec![normal.clone();INGRESS_CAP-MIDDLE_MARGIN]);
            }else{
                q.transfer_middle(&mut vec![normal.clone();INGRESS_CAP]);
            }
            let before=q.middle.len();
            q.transfer_middle(&mut vec![first.clone()]);
            assert_eq!(q.middle.len(),before);assert_eq!(q.dropped,1);
            // No pair commit at refusal: the other copy must still repair.
            let mut drained=VecDeque::new();
            q.drain_ready(&mut drained,before);
            q.transfer_middle(&mut vec![extra.clone()]);
            assert_eq!(q.middle.len(),1);assert_eq!(q.middle.front(),Some(&normal));
            q.transfer_middle(&mut vec![first.clone(),independent.clone(),independent.clone()]);
            assert_eq!(q.dropped,1);
            assert_eq!(q.middle,VecDeque::from([normal.clone(),normal.clone()]));
            // A genuine new logical owner never inherits any old pair table.
            let mut fresh=Inbox::default();
            fresh.transfer_middle(&mut vec![first.clone()]);
            assert_eq!(fresh.middle.front(),Some(&normal));
        }
    }
    #[test]
    fn h3299_windows_generated_provenance_fifo_and_retire(){
        let (mut owner,_)=NormalTcp::new(1389,1).unwrap();
        owner.output(ClientOutput{local:vec![vec![9]],tunnel:vec![vec![0],vec![1],vec![2]],retrans:vec![1]});
        owner.append_extra(vec![3]);
        owner.output(ClientOutput{tunnel:vec![vec![4]],retrans:vec![0],..Default::default()});
        assert_eq!(owner.local_ready.pop_front(),Some(vec![9]));
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![0],SourceKind::Original)));
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![1],SourceKind::Retx)));
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![2],SourceKind::Original)));
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![3],SourceKind::Extra)));
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![4],SourceKind::Retx)));
        assert!(owner.pop_tunnel_tagged().is_none());
        owner.output(ClientOutput{tunnel:vec![vec![5]],..Default::default()});
        owner.append_extra(vec![6;13]);
        owner.output(ClientOutput{tunnel:vec![vec![7]],retrans:vec![0],..Default::default()});
        owner.append_extra(vec![8;25]);
        let mut discarded=Vec::new();
        owner.discard_extra(|len|discarded.push(len));
        assert_eq!(discarded,vec![13,25]);
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![5],SourceKind::Original)));
        assert_eq!(owner.pop_tunnel_tagged(),Some((vec![7],SourceKind::Retx)));
        assert!(owner.pop_tunnel_tagged().is_none());
    }
    #[test]
    fn native_one_shot_timer_signals_real_deadline(){
        let timer=DeadlineTimer::new().unwrap();
        let h=timer.arm(Some(Instant::now()+Duration::from_millis(3))).unwrap().unwrap();
        assert!(matches!(io::wait_ready(&[h],1000),Ok(WaitResult::Ready(0))));
    }
}
