//! Linux Normal business TCP owned by the existing native TX thread.
use std::{collections::{BTreeSet,HashMap},io,os::fd::{AsRawFd,FromRawFd,OwnedFd,RawFd},
    sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};
use super::{flow::{ClientOutput as FlowOutput,ServerFlow},ipv4::{self,Packet,Tuple},native_attempt_fence::{AttemptToken,FlowIdentity}};
use std::collections::VecDeque;
use super::pktkit::vtcp::{flags,Segment};
use std::net::{Ipv4Addr,SocketAddrV4};

const IN:u32=1; const OUT:u32=4; const ERR:u32=8; const HUP:u32=16; const RDHUP:u32=0x2000;
const CE:i32=0x80000; const NB:i32=0x800;
#[cfg_attr(target_arch="x86_64",repr(C,packed))]
#[cfg_attr(not(target_arch="x86_64"),repr(C))]
#[derive(Clone,Copy)]
struct Event{events:u32,token:u64}
// The complete level-triggered ready batch may always contain the same
// hot sockets. The caller can stop at the existing output watermark, so
// carry the last *served* ID (never an index into a transient event batch).
fn h3352_fair_turns_requested(linux:bool,server:bool,v:Option<&std::ffi::OsStr>)->bool{linux&&server&&v.map_or(true,|x|x==std::ffi::OsStr::new("1"))}
#[cfg(test)]
#[test]
fn h3352_server_fair_turns_default_and_rollback(){
    use std::ffi::OsStr;
    assert!(h3352_fair_turns_requested(true,true,None));assert!(h3352_fair_turns_requested(true,true,Some(OsStr::new("1"))));
    for v in ["0","","bad"]{assert!(!h3352_fair_turns_requested(true,true,Some(OsStr::new(v))));}
    assert!(!h3352_fair_turns_requested(false,true,None));assert!(!h3352_fair_turns_requested(true,false,None));
}
fn game_ready_key(id:u64,last:u64)->(u8,u64){
    if id==0{(0,0)}else if id>last{(1,id)}else{(2,id)}
}
#[cfg(test)]
#[test]
fn h3348_game_ready_rotation_wake_and_wrap(){
    let mut ids=[7,3,0,8,2,5];ids.sort_unstable_by_key(|&id|game_ready_key(id,5));
    assert_eq!(ids,[0,7,8,2,3,5]);
    ids.sort_unstable_by_key(|&id|game_ready_key(id,8));assert_eq!(ids,[0,2,3,5,7,8]);
    ids.sort_unstable_by_key(|&id|game_ready_key(id,0));assert_eq!(ids,[0,2,3,5,7,8]);
}
#[repr(C)]
struct PollFd{fd:i32,events:i16,revents:i16}
#[repr(C)]
struct Timespec{sec:i64,nsec:i64}
unsafe extern "C"{
    fn epoll_create1(flags:i32)->i32;
    fn epoll_ctl(ep:i32,op:i32,fd:i32,event:*mut Event)->i32;
    fn epoll_wait(ep:i32,events:*mut Event,max:i32,timeout:i32)->i32;
    fn eventfd(init:u32,flags:i32)->i32;
    fn ppoll(fds:*mut PollFd,n:usize,timeout:*const Timespec,mask:*const std::ffi::c_void)->i32;
    fn read(fd:i32,buf:*mut std::ffi::c_void,n:usize)->isize;
    fn write(fd:i32,buf:*const std::ffi::c_void,n:usize)->isize;
}
fn owned(fd:i32)->io::Result<OwnedFd>{
    if fd<0{Err(io::Error::last_os_error())}else{Ok(unsafe{OwnedFd::from_raw_fd(fd)})}
}
fn change(ep:RawFd,op:i32,fd:RawFd,token:u64,events:u32)->io::Result<()>{
    let mut ev=Event{events,token};
    if unsafe{epoll_ctl(ep,op,fd,&mut ev)}<0{Err(io::Error::last_os_error())}else{Ok(())}
}
/// Both existing ingress producers publish before signaling. Coalesce
/// readiness, not packets. The consumer clears before draining the queue.
pub(crate) struct Wake{fd:OwnedFd,armed:AtomicBool}
impl Wake{
    pub(crate) fn new()->io::Result<Arc<Self>>{
        Ok(Arc::new(Self{fd:owned(unsafe{eventfd(0,NB|CE)})?,armed:AtomicBool::new(false)}))
    }
    pub(crate) fn signal(&self){
        if self.armed.swap(true,Ordering::AcqRel){return}
        let one=1u64;
        loop{
            let n=unsafe{write(self.fd.as_raw_fd(),(&one as *const u64).cast(),8)};
            if n==8{return}
            if io::Error::last_os_error().kind()!=io::ErrorKind::Interrupted{return}
        }
    }
    fn clear(&self){
        let mut value=0u64;
        loop{
            let n=unsafe{read(self.fd.as_raw_fd(),(&mut value as *mut u64).cast(),8)};
            if n==8{break}
            if io::Error::last_os_error().kind()!=io::ErrorKind::Interrupted{break}
        }
        // Read before disarming: a producer that publishes in this gap
        // is seen by the following queue drain, and a later producer signals.
        self.armed.store(false,Ordering::Release);
    }
}
// Linux-native owner output carries a sparse, local-only token at its exact
// generated tunnel index. Retrans marks are local to the same output index.
#[derive(Default)]
pub(crate) struct OwnerOutput {
    pub(crate) local:Vec<Vec<u8>>, pub(crate) tunnel:Vec<Vec<u8>>,
    pub(crate) tokens:Vec<(usize,AttemptToken)>,
    pub(crate) retrans:Vec<usize>,
}
type ClientOutput=OwnerOutput;
impl From<FlowOutput> for OwnerOutput{
    fn from(o:FlowOutput)->Self{Self{local:o.local,tunnel:o.tunnel,tokens:Vec::new(),retrans:o.retrans}}
}
impl OwnerOutput{
    fn append(&mut self,mut other:Self){
        let base=self.tunnel.len();
        self.tokens.extend(other.tokens.drain(..).map(|(i,t)|(base+i,t)));
        self.retrans.extend(other.retrans.drain(..).map(|i|base+i));
        self.tunnel.append(&mut other.tunnel);self.local.append(&mut other.local);
    }
}
#[cfg(test)]
#[test]
fn h3299_owner_output_retry_merge_offsets(){
    let mut root=OwnerOutput::from(FlowOutput{local:Vec::new(),tunnel:vec![vec![0],vec![1]],retrans:vec![1]});
    root.append(OwnerOutput{tunnel:vec![vec![2],vec![3],vec![4]],retrans:vec![0,2],..Default::default()});
    root.append(OwnerOutput{tunnel:vec![vec![5]],..Default::default()});
    assert_eq!(root.retrans,vec![1,2,4]);
    assert_eq!(root.tunnel.len(),6);
}
struct Entry{flow:ServerFlow,tuple:Tuple,deadline:Option<Instant>,interest:u32,
    identity:Option<FlowIdentity>,next_attempt:u64,pending_attempts:VecDeque<AttemptToken>}

impl Entry{
    fn deadline(&self)->Option<Instant>{self.flow.next_deadline()}
    fn finished(&self)->bool{self.flow.finished()}
    fn append_output(&mut self,out:&mut OwnerOutput,packets:Vec<Vec<u8>>)->io::Result<()>{
        let base=out.tunnel.len();
        if let Some(flow)=self.identity{
            for (i,ip) in packets.iter().enumerate(){
                // Exactly the existing NativeM4Clock::from_inner DATA
                // predicate; SYN/FIN/RST and pure ACK remain untagged.
                if ip.len()<40||ip[0]!=0x45||ip[9]!=6||ip[33]&0x07!=0{continue}
                let h=20+usize::from(ip[32]>>4)*4;
                if h>=ip.len(){continue}
                let ordinal=self.next_attempt;
                self.next_attempt=ordinal.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
                let token=AttemptToken{flow,ordinal,seq:u32::from_be_bytes(ip[24..28].try_into().unwrap()),len:(ip.len()-h) as u32};
                self.pending_attempts.push_back(token);
                out.tokens.push((base+i,token));
            }
        }
        let retrans=self.flow.take_retrans();
        debug_assert!(retrans.iter().all(|&i|i<packets.len()));
        out.retrans.extend(retrans.into_iter().map(|i|base+i));
        out.tunnel.extend(packets);Ok(())
    }
}
// The existing A4 physical helper executes exactly one job. Whole-owner
// overlap and independent per-flow ACK work use the same worker, never
// recursively borrow it and never add another runnable lane.
pub(crate) struct AckFlowTask{id:u64,index:usize,entry:Entry,frame:Vec<u8>}
struct AckFlowResult{id:u64,index:usize,entry:Entry,input:Option<(u8,usize)>,output:io::Result<ClientOutput>}
pub(crate) struct AckFlowReply{results:Vec<AckFlowResult>,start:Instant,end:Instant}
pub(crate) enum OwnerHelperJob{
    Whole(Box<Owner>,Vec<Vec<u8>>),
    Flows(Vec<AckFlowTask>,PrivatePeerTcp),
    ShardReady(Box<Owner>,usize,usize,usize,bool),
    CarrierReady(Box<Owner>,usize,usize,usize,bool),
    ShardFrames(Box<Owner>,Vec<(usize,Vec<u8>)>),
}
pub(crate) enum OwnerHelperReply{
    Whole(Box<Owner>,Vec<Vec<u8>>,ClientOutput,io::Result<ClientOutput>,u64,bool),
    Flows(AckFlowReply),
    ShardReady(Box<Owner>,io::Result<ClientOutput>,Instant,Instant),
    CarrierReady(Box<Owner>,io::Result<ClientOutput>,Instant,Instant,u64),
    ShardFrames(Box<Owner>,Vec<(usize,io::Result<ClientOutput>)>,io::Result<()>,Instant,Instant),
}
pub(crate) type OwnerHelper=crate::h3154_worker::Helper<OwnerHelperJob,OwnerHelperReply>;
pub(crate) struct AckBatchOutput{pub(crate) outputs:Vec<ClientOutput>,pub(crate) errors:u64}

fn execute_ack_tasks(tasks:Vec<AckFlowTask>,private_peer:PrivatePeerTcp,scratch:&mut Segment)->AckFlowReply{
    let start=Instant::now();
    let results=tasks.into_iter().map(|AckFlowTask{id,index,mut entry,frame}|{
        let mut input=None;
        // Selection only peeked the header; verify the original IP/TCP
        // checksum, options, fragment/port semantics exactly once here.
        let output=match Packet::parse_reuse(&frame,scratch){
            Ok(Some(p))=>{
                let out=if p.tuple!=entry.tuple||p.segment.flags!=flags::ACK||!p.segment.payload.is_empty(){
                    Err(io::ErrorKind::InvalidData.into())
                }else if private_peer.from_client(&p){
                    Ok(ClientOutput{local:vec![frame],..Default::default()})
                }else{
                    input=Some((p.segment.flags,p.segment.payload.len()));
                    entry.flow.on_packet(&p).and_then(|packets|{let mut out=ClientOutput::default();entry.append_output(&mut out,packets)?;Ok(out)})
                };
                *scratch=p.segment;out
            }
            Ok(None)=>Err(io::ErrorKind::InvalidData.into()),
            Err(e)=>Err(e),
        };
        AckFlowResult{id,index,entry,input,output}
    }).collect();
    AckFlowReply{results,start,end:Instant::now()}
}
pub(crate) fn start_owner_helper(init:impl FnOnce()->bool+Send+'static)->Option<OwnerHelper>{
    let mut scratch=Segment::default();
    OwnerHelper::start("wbd-tcp-ready",init,move|job|match job{
        OwnerHelperJob::Whole(mut o,mut frames)=>{
            let mut out=ClientOutput::default();let mut errors=0u64;
            for frame in frames.drain(..){
                match o.middle(&frame){
                    Ok(part)=>out.append(part),
                    Err(_)=>errors+=1,
                }
            }
            let skip_ready=out.tunnel.len()+out.local.len()>=32;
            let result=o.finish_middle_turn().and_then(|_|if skip_ready{Ok(ClientOutput::default())}else{o.ready_turn(false)});
            OwnerHelperReply::Whole(o,frames,out,result,errors,skip_ready)
        }
        OwnerHelperJob::Flows(tasks,private_peer)=>OwnerHelperReply::Flows(execute_ack_tasks(tasks,private_peer,&mut scratch)),
        OwnerHelperJob::ShardReady(mut o,ready,timer,due,fenced)=>{let begin=Instant::now();let out=o.ready_turn_limited_mode(true,ready,timer,due,fenced);OwnerHelperReply::ShardReady(o,out,begin,Instant::now())},
        OwnerHelperJob::CarrierReady(mut o,ready,timer,due,fenced)=>{
            #[cfg(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
            let cpu=crate::v4_embedded_go::owner_thread_cpu_ns();
            let begin=Instant::now();let out=o.ready_turn_limited_mode(true,ready,timer,due,fenced);let end=Instant::now();
            #[cfg(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
            let cpu=crate::v4_embedded_go::owner_thread_cpu_ns().saturating_sub(cpu);
            #[cfg(not(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android"))))]
            let cpu=0;
            OwnerHelperReply::CarrierReady(o,out,begin,end,cpu)
        },
        OwnerHelperJob::ShardFrames(mut o,frames)=>{let begin=Instant::now();let (out,done)=o.shard_frames(frames);OwnerHelperReply::ShardFrames(o,out,done,begin,Instant::now())},
    })
}

use super::{client_owner::{ClientOwner,TcpWireCount},private_peer::PrivatePeerTcp};
// Experimental H3227 Normal-only local payload credit. Retained with
// the logical TCP owner during same-mode generation handoff. The real
// wire charge includes all already-issued traffic, independent of admission.
struct LinuxRelayGate{
    rate:u32,fixed:bool,clock:Instant,ledger:Arc<wbd_platform::linux_raw_carrier::ScopedWireLedger>,
    wire:crate::v4_uplink_wire_budget::WireSourceBudget,
    forecast:crate::v4_uplink_wire_budget::RelayForecast,
}
impl LinuxRelayGate{
    fn total(ledger:&wbd_platform::linux_raw_carrier::ScopedWireLedger)->u64{
        let s=ledger.snapshot();s[1].saturating_add(s[3])
    }
    fn new(rate:u32,fixed:bool,ledger:Arc<wbd_platform::linux_raw_carrier::ScopedWireLedger>)->Self{
        let total=Self::total(&ledger);
        eprintln!("H3227_RELAY_START rate_mbit={} fixed={} initial_l3={}",rate,fixed,total);
        Self{rate,fixed,clock:Instant::now(),ledger,
            wire:crate::v4_uplink_wire_budget::WireSourceBudget::new(rate,0,total),
            forecast:crate::v4_uplink_wire_budget::RelayForecast::new(rate,fixed,0)}
    }
    fn refresh(&mut self,client:&mut ClientOwner){
        self.forecast.settle(client.uplink_relay_credit().unwrap_or(0));
        let now=self.clock.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        self.wire.refresh(now,Self::total(&self.ledger));
        client.set_uplink_relay_credit(Some(self.forecast.grant(now,self.wire.debt_bytes())));
    }
    fn finish(&mut self,client:&mut ClientOwner){
        self.forecast.settle(client.uplink_relay_credit().unwrap_or(0));
        client.set_uplink_relay_credit(None);
        let now=self.clock.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        self.wire.refresh(now,Self::total(&self.ledger));
        self.wire.stop_log("linux-client",if self.fixed{"fixed6"}else{"off"});
        eprintln!("H3227_RELAY_STOP rate_mbit={} fixed={} accepted_payload={} grants={} gated={} debt_bytes={}",self.rate,self.fixed,self.forecast.used(),self.forecast.grants,self.forecast.gated,self.wire.debt_bytes());
    }
}
pub(crate) struct Owner{
    relay_gate:Option<LinuxRelayGate>,h3307_pair_observing:bool,
    client:Option<ClientOwner>,middle_mtu:u16,private_peer:PrivatePeerTcp,
    ep:OwnedFd,wake:Arc<Wake>,next_id:u64,
    keys:HashMap<Tuple,u64>,flows:HashMap<u64,Entry>,
    deadlines:BTreeSet<(Instant,u64)>,scratch:Vec<u8>,
    local_in:TcpWireCount,local_out:TcpWireCount,middle_in:TcpWireCount,middle_out:TcpWireCount,
    probe_next:Option<Instant>,
    parity:bool,parse_scratch:Segment,
    // One current ready flow; reconcile before M4/service, not per input.
    pending_refresh:Option<u64>,
    game_ready_rr:bool,game_last_served:u64,normal_ready_rr:bool,rr_turns:u64,rr_served:u64,rr_cut:u64,
    token_epoch:Option<[u8;16]>,token_matched:u64,token_stale:u64,token_changed:u64,
    fence_jobs:u64,fence_active_jobs:u64,fence_blocked_start:u64,fence_unblocked_start:u64,fence_epoll_skipped:u64,fence_epoll_served:u64,fence_due_skipped:u64,fence_due_eligible:u64,fence_due_served:u64,fence_due_skipped_hist:[u64;5],fence_due_eligible_hist:[u64;5],
    carrier_child_jobs:u64,carrier_child_overlap_jobs:u64,carrier_child_overlap_ns:u64,carrier_child_cpu_ns:u64,carrier_main_cpu_ns:u64,carrier_child_join_max_ns:u64,carrier_child_outputs:u64,carrier_child_output_peak:usize,carrier_child_issued:Option<Instant>,carrier_child_start_max_ns:u64,carrier_driver_jobs:u64,carrier_driver_overlap_jobs:u64,carrier_driver_overlap_ns:u64,carrier_driver_copied:u64,carrier_driver_overlap_copied:u64,
    secondary:Option<Box<Owner>>,shard_index:u8,id_stride:u64,
    shard_skip_wake_only:bool,shard_wake_skipped:u64,
    shard_all_inputs:u64,shard_all_nonack:u64,
    shard_ready_jobs:u64,shard_ack_jobs:u64,shard_ack_inputs:u64,shard_serial_inputs:u64,shard_overlap_jobs:u64,shard_overlap_ns:u64,shard_join_peak:u64,shard_output_peak:usize,shard_flows_peak:[usize;2],shard_actual_ready:u64,shard_actual_due:u64,shard_wake_only:u64,
    parallel_ack:bool,budget:bool,ingress_debt:bool,parallel_poisoned:bool,
    parallel_jobs:u64,parallel_inputs:u64,parallel_fallback:u64,parallel_overlap_jobs:u64,parallel_overlap_ns:u64,
    parallel_main_ns:u64,parallel_helper_ns:u64,parallel_join_max_ns:u64,parallel_output_peak:usize,parallel_distinct_peak:usize,budget_turns:u64,budget_early:u64,
}
impl Owner{
    pub(crate) fn new(server:bool,local_mtu:u16,middle_mtu:u16,wake:Arc<Wake>)->io::Result<Self>{
        Self::new_lane(server,local_mtu,middle_mtu,wake)
    }
    // Called only from the authenticated Normal attach path, not Game.
    pub(crate) fn enable_normal_shards_if_configured(&mut self)->io::Result<()>{
        if self.client.is_none()&&cfg!(target_os="linux")&&std::env::var_os("WBD_H3174_SHARDS").as_deref()==Some(std::ffi::OsStr::new("1"))&&std::env::var_os("WBD_H3154").as_deref()==Some(std::ffi::OsStr::new("A")){
            self.enable_second_shard(self.middle_mtu,self.middle_mtu)?;
        }
        Ok(())
    }
    fn enable_second_shard(&mut self,local_mtu:u16,middle_mtu:u16)->io::Result<()>{
        // Separate epoll readiness; only the root consumes the shared ingress wake.
        let mut child=Self::new_lane(true,local_mtu,middle_mtu,Wake::new()?)?;
        child.shard_index=1;child.next_id=2;child.id_stride=2;child.parallel_ack=false;
        self.id_stride=2;self.parallel_ack=false;self.secondary=Some(Box::new(child));
        self.shard_skip_wake_only=std::env::var_os("WBD_H3176_REAL_READY").as_deref()==Some(std::ffi::OsStr::new("1"));Ok(())
    }
    fn new_lane(server:bool,local_mtu:u16,middle_mtu:u16,wake:Arc<Wake>)->io::Result<Self>{
        let ep=owned(unsafe{epoll_create1(CE)})?;
        change(ep.as_raw_fd(),1,wake.fd.as_raw_fd(),0,IN)?;
        let parallel_ack=server&&std::env::var_os("WBD_H3171_ACK_PARALLEL").as_deref()==Some(std::ffi::OsStr::new("1"));
        let budget=server&&std::env::var_os("WBD_H3171_BUDGET").as_deref()==Some(std::ffi::OsStr::new("1"));
        let normal_ready_rr=h3352_fair_turns_requested(cfg!(target_os="linux"),server,std::env::var_os("WBD_H3352_FAIR_TURNS").as_deref());
        if server&&cfg!(target_os="linux"){eprintln!("H3352_NATIVE_READY_RR_START role=server normal_enabled={}",u8::from(normal_ready_rr));}
        Ok(Self{relay_gate:None,h3307_pair_observing:false,client:(!server).then(||ClientOwner::new(local_mtu,middle_mtu)),middle_mtu,private_peer:PrivatePeerTcp::default(),ep,wake,next_id:1,keys:HashMap::new(),
            flows:HashMap::new(),deadlines:BTreeSet::new(),scratch:vec![0;65536],
            local_in:Default::default(),local_out:Default::default(),middle_in:Default::default(),middle_out:Default::default(),
            probe_next:crate::v4_rust_tcp::m0_ack_probe_enabled().then(Instant::now),
            parity:std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()!=Some(std::ffi::OsStr::new("0")),parse_scratch:Segment::default(),pending_refresh:None,game_ready_rr:normal_ready_rr,game_last_served:0,normal_ready_rr,rr_turns:0,rr_served:0,rr_cut:0,token_epoch:None,token_matched:0,token_stale:0,token_changed:0,fence_jobs:0,fence_active_jobs:0,fence_blocked_start:0,fence_unblocked_start:0,fence_epoll_skipped:0,fence_epoll_served:0,fence_due_skipped:0,fence_due_eligible:0,fence_due_served:0,fence_due_skipped_hist:[0;5],fence_due_eligible_hist:[0;5],carrier_child_jobs:0,carrier_child_overlap_jobs:0,carrier_child_overlap_ns:0,carrier_child_cpu_ns:0,carrier_main_cpu_ns:0,carrier_child_join_max_ns:0,carrier_child_outputs:0,carrier_child_output_peak:0,carrier_child_issued:None,carrier_child_start_max_ns:0,carrier_driver_jobs:0,carrier_driver_overlap_jobs:0,carrier_driver_overlap_ns:0,carrier_driver_copied:0,carrier_driver_overlap_copied:0,
            secondary:None,shard_index:0,id_stride:1,shard_skip_wake_only:false,shard_wake_skipped:0,shard_all_inputs:0,shard_all_nonack:0,shard_ready_jobs:0,shard_ack_jobs:0,shard_ack_inputs:0,shard_serial_inputs:0,shard_overlap_jobs:0,shard_overlap_ns:0,shard_join_peak:0,shard_output_peak:0,shard_flows_peak:[0;2],shard_actual_ready:0,shard_actual_due:0,shard_wake_only:0,parallel_ack,budget,ingress_debt:false,parallel_poisoned:false,
            parallel_jobs:0,parallel_inputs:0,parallel_fallback:0,parallel_overlap_jobs:0,parallel_overlap_ns:0,
            parallel_main_ns:0,parallel_helper_ns:0,parallel_join_max_ns:0,parallel_output_peak:0,parallel_distinct_peak:0,budget_turns:0,budget_early:0})
    }
    pub(crate) fn configure_linux_relay_gate(&mut self,config:Option<(u32,bool,Arc<wbd_platform::linux_raw_carrier::ScopedWireLedger>)>){
        let Some(client)=self.client.as_mut()else{return};
        if let (Some(old),Some((rate,fixed,ledger)))=(&self.relay_gate,&config){
            if old.rate==*rate&&old.fixed==*fixed&&Arc::ptr_eq(&old.ledger,ledger){return}
        }
        if let Some(mut old)=self.relay_gate.take(){old.finish(client);}
        if let Some((rate,fixed,ledger))=config{
            let mut gate=LinuxRelayGate::new(rate,fixed,ledger);
            gate.refresh(client);self.relay_gate=Some(gate);
        }else{client.set_uplink_relay_credit(None);}
    }
    pub(crate) fn refresh_linux_relay_gate(&mut self){
        if let (Some(gate),Some(client))=(self.relay_gate.as_mut(),self.client.as_mut()){gate.refresh(client);}
    }
    // Cold attach only, for authenticated Normal Linux server. Both lanes
    // keep this same logical epoch across physical generation handoff.
    pub(crate) fn enable_attempt_tokens(&mut self,epoch:[u8;16]){
        assert!(self.client.is_none()&&self.flows.is_empty());
        self.token_epoch=Some(epoch);
        if let Some(s)=self.secondary.as_mut(){s.enable_attempt_tokens(epoch);}
    }
    pub(crate) fn attempt_tokens_enabled(&self)->bool{self.token_epoch.is_some()}
    pub(crate) fn admit_attempt_token(&mut self,token:AttemptToken,now:Instant)->io::Result<()>{
        if self.token_epoch!=Some(token.flow.epoch){self.token_stale+=1;return Ok(())}
        if token.flow.shard!=self.shard_index{
            return if let Some(s)=self.secondary.as_mut(){s.admit_attempt_token(token,now)}else{self.token_stale+=1;Ok(())}
        }
        let id=token.flow.incarnation;
        let Some(e)=self.flows.get_mut(&id)else{self.token_stale+=1;return Ok(())};
        if e.identity!=Some(token.flow)||e.pending_attempts.front()!=Some(&token){
            return Err(io::ErrorKind::InvalidData.into())
        }
        let changed=e.flow.admit_at(token.seq,token.len,now,None);
        e.pending_attempts.pop_front();self.token_matched+=1;
        if changed{self.token_changed+=1;self.refresh(id)?;}
        Ok(())
    }
    pub(crate) fn bind_private_peer(&mut self,authenticated_lease:[u8;4]){
        if let Some(shard)=self.secondary.as_mut(){shard.bind_private_peer(authenticated_lease);}
        let policy=PrivatePeerTcp::configured(authenticated_lease);
        if let Some(client)=self.client.as_mut(){client.set_private_peer(policy);}
        else{self.private_peer=policy;}
    }
    // Refresh only when the logical owner moves to a published carrier;
    // existing TCP sockets, their negotiated MSS, and queued data are intact.
    pub(crate) fn set_new_flow_mtu(&mut self,mtu:u16)->Option<u16>{
        if let Some(shard)=self.secondary.as_mut(){shard.set_new_flow_mtu(mtu);}
        if self.middle_mtu==mtu{return None}
        let previous=std::mem::replace(&mut self.middle_mtu,mtu);
        if let Some(client)=self.client.as_mut(){client.set_new_flow_mtu(mtu,mtu);}
        Some(previous)
    }
    // Native Linux sender selection only; update existing flows once and
    // future flows at insertion. No per packet lookup or peer policy guess.
    pub(crate) fn h3307_set_pair_observe(&mut self,enabled:bool){
        if self.h3307_pair_observing==enabled{return}
        self.h3307_pair_observing=enabled;
        if let Some(client)=self.client.as_mut(){client.h3307_set_pair_observe(enabled);}
        for entry in self.flows.values_mut(){entry.flow.h3307_set_pair_observe(enabled);}
    }
    fn insert(&mut self,tuple:Tuple,mut flow:ServerFlow)->io::Result<()>{
        if self.h3307_pair_observing{flow.h3307_set_pair_observe(true);}
        let id=self.next_id;self.next_id+=self.id_stride;
        self.keys.insert(tuple,id);
        self.flows.insert(id,Entry{flow,tuple,deadline:None,interest:0,identity:self.token_epoch.map(|epoch|FlowIdentity{epoch,shard:self.shard_index,incarnation:id}),next_attempt:1,pending_attempts:VecDeque::new()});
        if self.secondary.is_some(){self.shard_flows_peak[0]=self.shard_flows_peak[0].max(self.flows.len());}
        self.refresh(id)
    }
    fn refresh(&mut self,id:u64)->io::Result<()>{
        if self.pending_refresh==Some(id){self.pending_refresh=None;}
        let e=self.flows.get_mut(&id).unwrap();
        if e.finished(){
            if let Some(d)=e.deadline.take(){self.deadlines.remove(&(d,id));}
            {let f=&e.flow;
                // Existing experiment probe, once at actual flow retirement.
                // Retain cumulative recovery after the last periodic sample.
                if self.probe_next.is_some(){
                    let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
                    eprintln!("WBD_M0_TCP_FLOW_FINAL wall_ns={} id={} leg=server-middle",wall_ns,id);
                    f.probe(id,wall_ns);
                }
                if e.interest!=0{change(self.ep.as_raw_fd(),2,f.socket().as_raw_fd(),id,0)?;}
            }
            self.keys.remove(&e.tuple);self.flows.remove(&id);
            super::shrink_retired_flow_map(&mut self.keys);
            super::shrink_retired_flow_map(&mut self.flows);
            return Ok(())
        }
        let next=e.deadline();if next!=e.deadline{
            if let Some(d)=e.deadline.take(){self.deadlines.remove(&(d,id));}
            if let Some(d)=next{self.deadlines.insert((d,id));}e.deadline=next;
        }
        {let f=&e.flow;
            let i=f.interest();
            let next=(if i.read{IN|RDHUP}else{0})|(if i.write{OUT}else{0});
            if next!=e.interest{
                let op=if e.interest==0{1}else if next==0{2}else{3};
                change(self.ep.as_raw_fd(),op,f.socket().as_raw_fd(),id,next)?;
                e.interest=next;
            }
        }
        Ok(())
    }
    /// Game may send an unchanged local TCP IP only to/from the exact
    /// existing authorized private peer. No new public direct-TCP route.
    pub(crate) fn private_local_allowed(&self,ip:&[u8])->bool{
        match self.client.as_ref(){
            Some(c)=>c.private_local_allowed(ip),
            None=>self.private_peer.to_client_fragment(ip)||
                Packet::parse(ip).ok().flatten().is_some_and(|p|self.private_peer.to_client(&p)),
        }
    }
    /// Returns None for non-TCP or for server's normal TUN output.
    pub(crate) fn local(&mut self,ip:&[u8])->io::Result<Option<ClientOutput>>{
        match self.client.as_mut(){Some(c)=>c.local(ip).map(|x|x.map(Into::into)),None=>Ok(None)}
    }
    pub(crate) fn local_relay_plan(&self,ip:&[u8])->Option<super::client_owner::LocalRelayPlan>{self.client.as_ref()?.local_relay_plan(ip)}
    pub(crate) fn local_relay_step(&mut self,ip:&[u8],plan:&mut super::client_owner::LocalRelayPlan)->io::Result<Option<(ClientOutput,bool)>>{
        match self.client.as_mut(){Some(c)=>c.local_relay_step(ip,plan).map(|x|x.map(|(o,b)|(o.into(),b))),None=>Ok(None)}
    }
    pub(crate) fn finish_local_relay(&mut self,plan:super::client_owner::LocalRelayPlan)->io::Result<ClientOutput>{
        match self.client.as_mut(){Some(c)=>c.finish_local_relay(plan).map(Into::into),None=>Ok(ClientOutput::default())}
    }
    /// Caller is the same generation's post-authentication LINK path.
    pub(crate) fn middle(&mut self,ip:&[u8])->io::Result<ClientOutput>{
        if let Some(c)=self.client.as_mut(){return c.middle(ip).map(Into::into)}
        if self.private_peer.from_client_fragment(ip){return Ok(ClientOutput{local:vec![ip.to_vec()],..Default::default()})}
        if let Some(tuple)=self.secondary.as_ref().and_then(|_|Self::shard_tuple(ip)){
            if self.secondary.as_ref().is_some_and(|other|other.keys.contains_key(&tuple)||(!self.keys.contains_key(&tuple)&&other.flows.len()<self.flows.len())){
                let other=self.secondary.as_mut().unwrap();let out=other.middle(ip);
                self.shard_flows_peak[0]=self.shard_flows_peak[0].max(self.flows.len());self.shard_flows_peak[1]=self.shard_flows_peak[1].max(other.flows.len());return out
            }
        }
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Err(io::ErrorKind::InvalidData.into())};
        if self.private_peer.from_client(&p){
            self.parse_scratch=p.segment;
            return Ok(ClientOutput{local:vec![ip.to_vec()],..Default::default()})
        }
        self.middle_in.add(p.segment.flags,p.segment.payload.len());
        let mut out=ClientOutput::default();
        let tuple=p.tuple;
        let current=self.keys.get(&tuple).copied();
        if self.pending_refresh!=current{self.finish_middle_turn()?;}
        if let Some(id)=current{
            let e=self.flows.get_mut(&id).unwrap();
            let packets=e.flow.on_packet(&p)?;e.append_output(&mut out,packets)?;
            // Retire closed flows immediately; ordinary same-flow inputs
            // need only one OS readiness/deadline reconciliation per turn.
            if e.finished(){self.refresh(id)?;}else{self.pending_refresh=Some(id);}
        }else if p.initial_syn(){
            match ServerFlow::open(&p,self.middle_mtu){
                Ok((f,packets))=>{self.insert(tuple,f)?;let id=self.keys[&tuple];self.flows.get_mut(&id).unwrap().append_output(&mut out,packets)?;}
                Err(_)=>out.tunnel.push(ipv4::reset_for(&p,self.middle_mtu)?),
            }
        }else if !p.segment.has_flag(flags::RST){
            if self.parity&&self.probe_next.is_some(){eprintln!("WBD_M0_TCP_RESET_NO_FLOW leg=middle tuple={:?} flags={} seq={} ack={}",p.tuple,p.segment.flags,p.segment.seq,p.segment.ack);}
            out.tunnel.push(ipv4::reset_for(&p,self.middle_mtu)?);
        }
        self.parse_scratch=p.segment;
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(out)
    }
    /// Receipt for a generated inner DATA datagram at the actual TUN
    /// write attempt or original M1 slab acceptance boundary.
    pub(crate) fn admit(&mut self,local:bool,ip:&[u8],now:Instant)->io::Result<()>{
        self.admit_header(local,ip,ip.len(),now)
    }
    fn native_data(&self,_local:bool,ip:&[u8],packet_len:usize)->Option<(u64,u32,u32)>{
        if !self.parity||ip.len()<40||ip[9]!=6||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
        let h=20+usize::from(ip[32]>>4)*4;
        if h>=packet_len||ip[33]&(flags::SYN|flags::FIN|flags::RST)!=0{return None}
        let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]])),dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]]))};
        let tuple=tuple.reverse();
        let id=*self.keys.get(&tuple)?;
        Some((id,u32::from_be_bytes(ip[24..28].try_into().unwrap()),(packet_len-h) as u32))
    }
    pub(crate) fn edt_info(&self,ip:&[u8],packet_len:usize)->Option<(u64,u32,u64,Option<Instant>)>{
        if let Some(c)=self.client.as_ref(){return c.edt_info(ip,packet_len)}
        let Some((id,seq,len))=self.native_data(false,ip,packet_len)else{return self.secondary.as_ref().and_then(|s|s.edt_info(ip,packet_len))};
        let (rate,tail)=self.flows.get(&id)?.flow.middle_edt_rate(seq,len)?;
        Some((id,len,rate,tail))
    }
    pub(crate) fn admit_header(&mut self,local:bool,ip:&[u8],packet_len:usize,now:Instant)->io::Result<()>{
        self.admit_header_at(local,ip,packet_len,now,None)
    }
    pub(crate) fn admit_header_at(&mut self,local:bool,ip:&[u8],packet_len:usize,now:Instant,edt:Option<Instant>)->io::Result<()>{
        if let Some(c)=self.client.as_mut(){return c.admit_header_at(local,ip,packet_len,now,edt)}
        let Some((id,seq,len))=self.native_data(local,ip,packet_len)else{return if let Some(other)=self.secondary.as_mut(){other.admit_header_at(local,ip,packet_len,now,edt)}else{Ok(())}};
        let e=self.flows.get_mut(&id).unwrap();let changed=e.flow.admit_at(seq,len,now,edt);
        if changed{self.refresh(id)?;}Ok(())
    }
    // Experiment only: sample during existing owner service turns; no extra wake/deadline.
    fn probe(&mut self,now:Instant) {
        if !self.probe_next.is_some_and(|next|now>=next){return}
        self.probe_next=Some(now+Duration::from_secs(1));
        let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        eprintln!("WBD_M0_TCP_OWNER wall_ns={} role={} flows={} deadlines={} local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",
            wall_ns,"server",self.flows.len(),self.deadlines.len(),self.local_in,self.local_out,self.middle_in,self.middle_out);
        for (&id,entry) in &self.flows {
            eprintln!("WBD_M0_TCP_FLOW wall_ns={} id={} tuple={:?} interest={} deadline_in_us={:?}",
                wall_ns,id,entry.tuple,entry.interest,entry.deadline.map(|d|d.saturating_duration_since(now).as_micros()));
            entry.flow.probe(id,wall_ns);
        }
    }
    pub(crate) fn finish_middle_turn(&mut self)->io::Result<()>{
        if let Some(shard)=self.secondary.as_mut(){shard.finish_middle_turn()?;}
        if let Some(id)=self.pending_refresh{self.refresh(id)?;}Ok(())
    }
    pub(crate) fn set_ingress_debt(&mut self,debt:bool){self.ingress_debt=debt;if let Some(s)=self.secondary.as_mut(){s.set_ingress_debt(debt);}}
    pub(crate) fn parallel_ready(&self)->bool{
        self.parallel_ack&&self.ingress_debt&&self.flows.len()>=4&&!self.parallel_poisoned
    }
    pub(crate) fn parallel_poisoned(&self)->bool{self.parallel_poisoned}
    fn ready_limit(&self)->usize{if self.budget&&self.ingress_debt&&self.flows.len()>1{32}else{64}}
    // Header selection only. No effect on validation; full parse remains in
    // execute_ack_tasks or the ordinary middle() path. No per-flow scan.
    pub(crate) fn parallel_ack_id(&self,ip:&[u8])->Option<u64>{
        if ip.len()<40||ip[0]>>4!=4||ip[9]!=6{return None}
        let h=usize::from(ip[0]&15)*4;
        if h<20||ip.len()<h+20||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
        let th=usize::from(ip[h+12]>>4)*4;
        if th<20||h+th!=ip.len()||ip[h+13]!=flags::ACK{return None}
        let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[h],ip[h+1]])),
                        dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[h+2],ip[h+3]]))};
        let id=*self.keys.get(&tuple)?;
        self.flows.get(&id).is_some_and(|e|e.flow.parallel_ack_eligible()).then_some(id)
    }
    fn serial_ack_batch(&mut self,inputs:Vec<(u64,Vec<u8>)>)->AckBatchOutput{
        let mut outputs=Vec::new();let mut errors=0;
        for (_,frame) in inputs{match self.middle(&frame){Ok(out)=>outputs.push(out),Err(_)=>errors+=1}}
        AckBatchOutput{outputs,errors}
    }
    // Only distinct, currently established entries in this existing ingress
    // turn. The manager owns keys, IDs, epoll and actual receipts throughout.
    // While entries are lent, neither readiness/timers nor M4 may use them.
    pub(crate) fn parallel_middle_batch(&mut self,helper:&OwnerHelper,inputs:Vec<(u64,Vec<u8>)>)->io::Result<AckBatchOutput>{
        if inputs.len()<2||inputs.len()>4{return Ok(self.serial_ack_batch(inputs))}
        self.finish_middle_turn()?;
        if inputs.iter().enumerate().any(|(i,(id,frame))|self.parallel_ack_id(frame)!=Some(*id)||inputs[..i].iter().any(|(prior,_)|prior==id)){
            return Ok(self.serial_ack_batch(inputs))
        }
        let mut tasks:Vec<_>=inputs.into_iter().enumerate().map(|(index,(id,frame))|AckFlowTask{id,index,entry:self.flows.remove(&id).expect("checked distinct owner entry"),frame}).collect();
        let count=tasks.len() as u64;
        let other=tasks.split_off(tasks.len()/2);
        let policy=self.private_peer;
        let mut results;
        match helper.offer(OwnerHelperJob::Flows(other,policy)){
            Ok(())=>{
                let main=execute_ack_tasks(tasks,policy,&mut self.parse_scratch);
                let join_start=Instant::now();
                let reply=helper.take();
                let join_ns=join_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
                self.parallel_join_max_ns=self.parallel_join_max_ns.max(join_ns);
                match reply{
                    Ok(OwnerHelperReply::Flows(other))=>{
                        self.parallel_jobs+=1;self.parallel_inputs+=count;self.parallel_distinct_peak=self.parallel_distinct_peak.max(count as usize);
                        let main_ns=main.end.duration_since(main.start).as_nanos() as u64;
                        let other_ns=other.end.duration_since(other.start).as_nanos() as u64;
                        self.parallel_main_ns=self.parallel_main_ns.saturating_add(main_ns);
                        self.parallel_helper_ns=self.parallel_helper_ns.saturating_add(other_ns);
                        let overlap=main.end.min(other.end).saturating_duration_since(main.start.max(other.start)).as_nanos() as u64;
                        if overlap!=0{self.parallel_overlap_jobs+=1;self.parallel_overlap_ns=self.parallel_overlap_ns.saturating_add(overlap);}
                        results=main.results;results.extend(other.results);
                    }
                    _=>{
                        // The in-flight helper's state cannot be replayed.
                        // Reclaim the local side and mark the logical owner
                        // unusable; the TX path must fail-close, never put it
                        // into a new active generation with missing entries.
                        for event in main.results{self.flows.insert(event.id,event.entry);}
                        self.parallel_poisoned=true;
                        return Err(io::ErrorKind::BrokenPipe.into())
                    }
                }
            }
            Err(OwnerHelperJob::Flows(other,_))=>{
                self.parallel_fallback+=1;
                let main=execute_ack_tasks(tasks,policy,&mut self.parse_scratch);
                let other=execute_ack_tasks(other,policy,&mut self.parse_scratch);
                results=main.results;results.extend(other.results);
            }
            Err(_)=>unreachable!("flow job offer returned a different variant"),
        }
        results.sort_unstable_by_key(|r|r.index);
        let mut events=Vec::with_capacity(results.len());
        // Reinsert every owned entry before doing any fallible epoll or
        // deadline refresh, then publish the original input-order results.
        for event in results{
            self.flows.insert(event.id,event.entry);
            events.push((event.id,event.input,event.output));
        }
        let mut outputs=Vec::with_capacity(events.len());let mut errors=0;
        for (id,input,out) in events{
            if let Some((flags,len))=input{self.middle_in.add(flags,len);}
            match out{
                Ok(out)=>{
                    if input.is_some(){self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);self.refresh(id)?;}
                    outputs.push(out);
                }
                Err(_)=>errors+=1,
            }
        }
        self.parallel_output_peak=self.parallel_output_peak.max(outputs.iter().map(|o|o.tunnel.len()+o.local.len()).sum());
        Ok(AckBatchOutput{outputs,errors})
    }
    fn shard_tuple(ip:&[u8])->Option<Tuple>{
        if ip.len()<40||ip[0]>>4!=4||ip[9]!=6{return None}
        let h=usize::from(ip[0]&15)*4;
        if h<20||ip.len()<h+20||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
        Some(Tuple{src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[h],ip[h+1]])),
                   dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[h+2],ip[h+3]]))})
    }
    pub(crate) fn shards_active(&self)->bool{self.secondary.as_ref().is_some_and(|s|!s.flows.is_empty())}
    pub(crate) fn shard_batch_ready(&self)->bool{self.shards_active()&&!self.flows.is_empty()&&self.ingress_debt&&!self.parallel_poisoned}
    pub(crate) fn shard_lane(&self,ip:&[u8])->Option<u8>{
        if self.parallel_ack_id(ip).is_some(){return Some(0)}
        self.secondary.as_ref()?.parallel_ack_id(ip).map(|_|1)
    }
    // Map the already admitted, contiguous Middle prefix outside the shared
    // intake lock. Known tuples retain the real owner; unknown tuples get
    // a small batch-local assignment so even SYN+DATA/FIN/reopen for the
    // same tuple cannot appear in both lanes. Full Packet::parse_reuse in
    // each actual lane still validates all bytes and private-peer policy.
    pub(crate) fn plan_shard_frames(&mut self,inputs:&mut [(u8,Vec<u8>)]){
        let Some(other)=self.secondary.as_ref()else{return};
        let mut counts=[self.flows.len(),other.flows.len()];
        let mut provisional:Vec<(Tuple,u8,bool)>=Vec::new();let mut nonack=0u64;
        for (lane,frame) in inputs.iter_mut(){
            let Some(tuple)=Self::shard_tuple(frame)else{*lane=0;nonack+=1;continue};
            let h=usize::from(frame[0]&15)*4;let flags=frame[h+13];let th=usize::from(frame[h+12]>>4)*4;
            if flags!=flags::ACK||th<20||h+th!=frame.len(){nonack+=1;}
            let opening=flags&(flags::SYN|flags::ACK|flags::RST|flags::FIN)==flags::SYN;
            if self.keys.contains_key(&tuple){*lane=0;continue}
            if other.keys.contains_key(&tuple){*lane=1;continue}
            if let Some((_,assigned,opened))=provisional.iter_mut().find(|(t,_,_)|*t==tuple){
                *lane=*assigned;if opening&&!*opened{*opened=true;counts[*assigned as usize]+=1;}continue
            }
            *lane=u8::from(counts[1]<counts[0]);
            if opening{counts[*lane as usize]+=1;}
            provisional.push((tuple,*lane,opening));
        }
        self.shard_all_inputs+=inputs.len() as u64;self.shard_all_nonack+=nonack;
    }
    fn shard_frames(&mut self,frames:Vec<(usize,Vec<u8>)>)->(Vec<(usize,io::Result<ClientOutput>)>,io::Result<()>){
        let out=frames.into_iter().map(|(idx,frame)|(idx,self.middle(&frame))).collect();
        (out,self.finish_middle_turn())
    }
    fn shard_overlap(&mut self,begin:Instant,end:Instant,other_begin:Instant,other_end:Instant,join:Instant){
        let overlap=end.min(other_end).saturating_duration_since(begin.max(other_begin)).as_nanos() as u64;
        if overlap!=0{self.shard_overlap_jobs+=1;self.shard_overlap_ns=self.shard_overlap_ns.saturating_add(overlap);}
        self.shard_join_peak=self.shard_join_peak.max(join.elapsed().as_nanos() as u64);
    }
    // Both stable lanes keep their own maps, epoll and timer heaps. Batch
    // only existing ready Middle heads (original ACK subset or H3179 all);
    // same-flow order is serial within the lane.
    // Aggregate generated outputs in original input order; no receipt in flight.
    pub(crate) fn shard_middle_batch(&mut self,helper:&OwnerHelper,inputs:Vec<(u8,Vec<u8>)>)->io::Result<AckBatchOutput>{
        if !inputs.iter().any(|(lane,_)|*lane==0)||!inputs.iter().any(|(lane,_)|*lane==1){
            self.shard_serial_inputs+=inputs.len() as u64;
            return Ok(self.serial_ack_batch(inputs.into_iter().map(|(x,f)|(u64::from(x),f)).collect()))
        }
        self.finish_middle_turn()?;
        let count=inputs.len() as u64;
        let mut main_frames=Vec::new();let mut other_frames=Vec::new();
        for (idx,(lane,frame)) in inputs.into_iter().enumerate(){
            if lane==0{main_frames.push((idx,frame))}else{other_frames.push((idx,frame))}
        }
        let child=self.secondary.take().expect("partition exists");
        let (mut main,done,other,other_done)=match helper.offer(OwnerHelperJob::ShardFrames(child,other_frames)){
            Ok(())=>{
                let begin=Instant::now();let (out,done)=self.shard_frames(main_frames);let end=Instant::now();let join=Instant::now();
                match helper.take(){
                    Ok(OwnerHelperReply::ShardFrames(child,other,other_done,ob,oe))=>{
                        self.secondary=Some(child);self.shard_overlap(begin,end,ob,oe,join);
                        self.shard_ack_jobs+=1;self.shard_ack_inputs+=count;
                        (out,done,other,other_done)
                    }
                    _=>{self.parallel_poisoned=true;return Err(io::ErrorKind::BrokenPipe.into())}
                }
            }
            Err(OwnerHelperJob::ShardFrames(mut child,other_frames))=>{
                let (main,done)=self.shard_frames(main_frames);let (other,other_done)=child.shard_frames(other_frames);
                self.secondary=Some(child);self.shard_serial_inputs+=count;(main,done,other,other_done)
            }
            Err(_)=>unreachable!(),
        };
        done?;other_done?;main.extend(other);main.sort_unstable_by_key(|x|x.0);
        let mut outputs=Vec::new();let mut errors=0;
        for (_,out) in main{match out{Ok(o)=>outputs.push(o),Err(_)=>errors+=1}}
        self.shard_output_peak=self.shard_output_peak.max(outputs.iter().map(|o|o.local.len()+o.tunnel.len()).sum());
        Ok(AckBatchOutput{outputs,errors})
    }
    fn shard_root_has_real_ready(&self,events:&[Event],due:bool)->bool{
        due||events.iter().any(|ev|{let id=ev.token;id!=0&&self.flows.contains_key(&id)})
    }
    // Only one existing service grant may be loaned across the existing
    // M4 turn. No child flow may have an outstanding generated DATA token.
    // The TX caller separately proves all staged and queued output belongs
    // to root/non-TCP; tokenless TCP and jumbo are conservatively rejected.
    pub(crate) fn child_carrier_eligible(&self)->bool{
        self.token_epoch.is_some()&&!self.parallel_poisoned&&self.secondary.as_ref().is_some_and(|s|
            !s.flows.is_empty()&&s.token_epoch==self.token_epoch&&s.flows.len()<=64&&
            s.flows.values().all(|e|e.pending_attempts.is_empty()))
    }
    // H3192: bounded live flow inventory. The carrier caller separately
    // proves the exact pending child token set remains in its two existing
    // output locations (not an extra hidden worker mailbox).
    pub(crate) fn child_fence_snapshot(&self)->Option<(usize,usize,usize)>{
        if self.token_epoch.is_none()||self.parallel_poisoned{return None}
        let child=self.secondary.as_ref()?;
        if child.token_epoch!=self.token_epoch||child.flows.is_empty()||child.flows.len()>64{return None}
        let mut blocked=0;let mut pending=0;
        for e in child.flows.values(){
            let n=e.pending_attempts.len();
            if n!=0{blocked+=1;pending+=n;}
        }
        Some((blocked,child.flows.len()-blocked,pending))
    }
    pub(crate) fn child_has_exact_pending(&self,token:AttemptToken)->bool{
        self.secondary.as_ref().is_some_and(|s|s.token_epoch==Some(token.flow.epoch)&&
            s.shard_index==token.flow.shard&&s.flows.get(&token.flow.incarnation).is_some_and(|e|
                e.identity==Some(token.flow)&&e.pending_attempts.iter().any(|t|*t==token)))
    }
    // All root/child native DATA loans must be accounted for by the current
    // output queues before a real external M4 ticket can overlap service.
    pub(crate) fn m4_fence_snapshot(&self)->Option<(usize,usize,usize)>{
        if self.token_epoch.is_none()||self.client.is_some()||self.parallel_poisoned||self.flows.len()>64{return None}
        let mut blocked=0;let mut unblocked=0;let mut pending=0;
        for e in self.flows.values(){let n=e.pending_attempts.len();pending+=n;if n==0{unblocked+=1}else{blocked+=1}}
        if let Some(child)=self.secondary.as_ref(){
            let (b,u,p)=child.m4_fence_snapshot()?;blocked+=b;unblocked+=u;pending+=p;
        }
        Some((blocked,unblocked,pending))
    }
    pub(crate) fn m4_has_exact_pending(&self,t:AttemptToken)->bool{
        if self.token_epoch!=Some(t.flow.epoch){return false}
        if self.shard_index!=t.flow.shard{return self.secondary.as_ref().is_some_and(|s|s.m4_has_exact_pending(t))}
        self.flows.get(&t.flow.incarnation).is_some_and(|e|e.identity==Some(t.flow)&&e.pending_attempts.iter().any(|x|*x==t))
    }
    fn m4_fence_clean(&self)->bool{
        self.pending_refresh.is_none()&&self.secondary.as_ref().is_none_or(|s|s.m4_fence_clean())
    }
    pub(crate) fn service_m4_fenced(&mut self,helper:Option<&OwnerHelper>)->io::Result<ClientOutput>{
        if !self.m4_fence_clean()||self.m4_fence_snapshot().is_none(){return Err(io::ErrorKind::InvalidData.into())}
        self.service_sharded_phase(helper,Duration::ZERO,None,false,false,true).map(|(out,loaned)|{debug_assert!(!loaned);out})
    }
    fn offer_carrier_child(&mut self,helper:&OwnerHelper,ready:usize,timer:usize,due:usize,fenced:bool)->bool{
        let child=self.secondary.take().expect("checked child");
        let issued=Instant::now();
        match helper.offer(OwnerHelperJob::CarrierReady(child,ready,timer,due,fenced)){
            Ok(())=>{self.carrier_child_issued=Some(issued);true},
            Err(OwnerHelperJob::CarrierReady(child,_,_,_,_))=>{self.secondary=Some(child);false}
            Err(_)=>unreachable!("carrier child offer returned another job"),
        }
    }
    pub(crate) fn finish_carrier_child(&mut self,helper:&OwnerHelper,m4:Option<(Instant,Instant,u64,Option<(Instant,Instant,usize)>)>)->io::Result<ClientOutput>{
        assert!(self.secondary.is_none());
        let join=Instant::now();
        let issued=self.carrier_child_issued.take().expect("one carrier child loan");
        let reply=helper.take();
        self.carrier_child_join_max_ns=self.carrier_child_join_max_ns.max(join.elapsed().as_nanos() as u64);
        let Ok(OwnerHelperReply::CarrierReady(child,out,begin,end,cpu))=reply else{
            self.parallel_poisoned=true;return Err(io::ErrorKind::BrokenPipe.into())
        };
        self.secondary=Some(child);
        self.carrier_child_start_max_ns=self.carrier_child_start_max_ns.max(begin.saturating_duration_since(issued).as_nanos() as u64);
        self.carrier_child_jobs+=1;self.carrier_child_cpu_ns=self.carrier_child_cpu_ns.saturating_add(cpu);
        if let Some((m4_begin,m4_end,main_cpu,driver))=m4{
            self.carrier_main_cpu_ns=self.carrier_main_cpu_ns.saturating_add(main_cpu);
            let overlap=end.min(m4_end).saturating_duration_since(begin.max(m4_begin)).as_nanos() as u64;
            if overlap!=0{self.carrier_child_overlap_jobs+=1;self.carrier_child_overlap_ns=self.carrier_child_overlap_ns.saturating_add(overlap);}
            if let Some((driver_begin,driver_end,copied))=driver{
                self.carrier_driver_jobs+=1;self.carrier_driver_copied+=copied as u64;
                let overlap=end.min(driver_end).saturating_duration_since(begin.max(driver_begin)).as_nanos() as u64;
                if overlap!=0{self.carrier_driver_overlap_jobs+=1;self.carrier_driver_overlap_ns=self.carrier_driver_overlap_ns.saturating_add(overlap);self.carrier_driver_overlap_copied+=copied as u64;}
            }
        }
        let out=out?;
        self.carrier_child_outputs+=out.tunnel.len() as u64;
        self.carrier_child_output_peak=self.carrier_child_output_peak.max(out.tunnel.len()+out.local.len());
        Ok(out)
    }
    pub(crate) fn service_sharded(&mut self,helper:Option<&OwnerHelper>,wait:Duration,input:Option<(RawFd,i16)>)->io::Result<ClientOutput>{
        self.service_sharded_phase(helper,wait,input,false,false,false).map(|(out,loaned)|{debug_assert!(!loaned);out})
    }
    pub(crate) fn service_sharded_for_carrier(&mut self,helper:&OwnerHelper)->io::Result<(ClientOutput,bool)>{
        self.service_sharded_phase(Some(helper),Duration::ZERO,None,true,false,false)
    }
    pub(crate) fn service_sharded_for_carrier_fenced(&mut self,helper:&OwnerHelper)->io::Result<(ClientOutput,bool)>{
        self.service_sharded_phase(Some(helper),Duration::ZERO,None,true,true,false)
    }
    fn service_sharded_phase(&mut self,helper:Option<&OwnerHelper>,wait:Duration,input:Option<(RawFd,i16)>,defer:bool,fenced:bool,m4_fenced:bool)->io::Result<(ClientOutput,bool)>{
        if !self.shards_active(){
            let out=if m4_fenced{self.ready_turn_limited_mode(true,self.ready_limit(),64,32,true)}else{self.service_with_input(wait,input)};
            return out.map(|out|(out,false))
        }
        let defer=defer&&helper.is_some()&&if fenced{self.child_fence_snapshot().is_some_and(|(_,unblocked,_)|unblocked!=0)}else{self.child_carrier_eligible()};
        if m4_fenced{if !self.m4_fence_clean(){return Err(io::ErrorKind::InvalidData.into())}}else{self.finish_middle_turn()?;}
        let now=Instant::now();
        let root_deadline=self.deadlines.first().map(|(d,_)|*d);
        let other_deadline=self.secondary.as_ref().and_then(|s|s.deadlines.first().map(|(d,_)|*d));
        let wait=root_deadline.into_iter().chain(other_deadline).fold(wait,|w,d|w.min(d.saturating_duration_since(now)));
        let (source,interest)=input.unwrap_or((-1,0));
        let mut fds=[PollFd{fd:self.ep.as_raw_fd(),events:1,revents:0},
                     PollFd{fd:self.secondary.as_ref().unwrap().ep.as_raw_fd(),events:1,revents:0},
                     PollFd{fd:source,events:interest,revents:0}];
        let ts=Timespec{sec:wait.as_secs() as i64,nsec:wait.subsec_nanos() as i64};
        let n=unsafe{ppoll(fds.as_mut_ptr(),2+usize::from(input.is_some()),&ts,std::ptr::null())};
        if n<0&&io::Error::last_os_error().kind()!=io::ErrorKind::Interrupted{return Err(io::Error::last_os_error())}
        let now=Instant::now();
        let root_ready=fds[0].revents!=0||root_deadline.is_some_and(|d|d<=now);
        let other_ready=fds[1].revents!=0||other_deadline.is_some_and(|d|d<=now);
        let total=self.flows.len()+self.secondary.as_ref().unwrap().flows.len();
        let ready_limit=if self.budget&&self.ingress_debt&&total>1{32}else{64};
        if !other_ready{
            self.secondary.as_mut().unwrap().probe(now);
            return self.ready_turn_limited_mode(true,ready_limit,64,32,m4_fenced).map(|out|(out,false))
        }
        if !root_ready||self.flows.is_empty(){
            // Clear the root wake even if its final local flow has retired.
            let mut out=if root_ready{self.ready_turn_limited_mode(true,ready_limit,64,32,m4_fenced)?}else{self.probe(now);ClientOutput::default()};
            if defer&&self.offer_carrier_child(helper.unwrap(),ready_limit,64,32,fenced){return Ok((out,true))}
            let part=self.secondary.as_mut().unwrap().ready_turn_limited_mode(true,ready_limit,64,32,m4_fenced)?;
            out.append(part);return Ok((out,false))
        }
        // Partition the existing soft output/timer/due gather budget only
        // when both lanes are ready. No extra kernel reads/queue capacity.
        let cap=ready_limit/2;
        // Only the root epoll includes the shared ingress Wake. A ready
        // epoll descriptor alone does not prove runnable socket/timer work.
        // Read its already selected events once; if only Wake/stale entries,
        // keep the actual ready child work-conserving at the full soft budget.
        let mut root_events=[Event{events:0,token:0};32];
        let root_n=if self.shard_skip_wake_only{
            let n=unsafe{epoll_wait(self.ep.as_raw_fd(),root_events.as_mut_ptr(),16,0)};
            if n<0&&io::Error::last_os_error().kind()!=io::ErrorKind::Interrupted{return Err(io::Error::last_os_error())}
            let n=n.max(0) as usize;
            if !self.shard_root_has_real_ready(&root_events[..n],root_deadline.is_some_and(|d|d<=Instant::now())){
                for ev in &root_events[..n]{if ev.token==0{self.wake.clear();self.shard_wake_only+=1;}}
                self.shard_wake_skipped+=1;self.probe(Instant::now());
                if defer&&self.offer_carrier_child(helper.unwrap(),ready_limit,64,32,fenced){return Ok((ClientOutput::default(),true))}
                let out=self.secondary.as_mut().unwrap().ready_turn_limited_mode(true,ready_limit,64,32,m4_fenced)?;
                self.shard_output_peak=self.shard_output_peak.max(out.tunnel.len()+out.local.len());return Ok((out,false))
            }
            Some(n)
        }else{None};
        let root_service=|owner:&mut Owner|if let Some(n)=root_n{owner.ready_turn_events_mode(true,cap,32,16,&root_events[..n],m4_fenced)}else{owner.ready_turn_limited_mode(true,cap,32,16,m4_fenced)};
        if defer&&self.offer_carrier_child(helper.unwrap(),cap,32,16,fenced){
            return match root_service(self){
                Ok(out)=>Ok((out,true)),
                Err(e)=>{let _=self.finish_carrier_child(helper.unwrap(),None);Err(e)}
            }
        }
        let mut child=self.secondary.take().unwrap();
        let (out,other)=if let Some(helper)=helper{
            match helper.offer(OwnerHelperJob::ShardReady(child,cap,32,16,m4_fenced)){
                Ok(())=>{
                    let begin=Instant::now();let out=root_service(self);let end=Instant::now();let join=Instant::now();
                    match helper.take(){
                        Ok(OwnerHelperReply::ShardReady(o,other,ob,oe))=>{
                            self.secondary=Some(o);self.shard_ready_jobs+=1;self.shard_overlap(begin,end,ob,oe,join);(out,other)
                        }
                        _=>{self.parallel_poisoned=true;return Err(io::ErrorKind::BrokenPipe.into())}
                    }
                }
                Err(OwnerHelperJob::ShardReady(mut o,_,_,_,_))=>{
                    let out=root_service(self);let other=o.ready_turn_limited_mode(true,cap,32,16,m4_fenced);self.secondary=Some(o);(out,other)
                }
                Err(_)=>unreachable!()
            }
        }else{
            let out=root_service(self);let other=child.ready_turn_limited_mode(true,cap,32,16,m4_fenced);self.secondary=Some(child);(out,other)
        };
        let mut out=out?;let mut other=other?;
        out.append(other);
        self.shard_output_peak=self.shard_output_peak.max(out.tunnel.len()+out.local.len());
        Ok((out,false))
    }
    /// Only the existing sole owner, at a low-frequency idle sample.
    pub(crate) fn reclaim_busy(&self)->bool{
        self.pending_refresh.is_some()||self.carrier_child_issued.is_some()||
            self.client.as_ref().is_some_and(|c|c.reclaim_busy())||
            self.flows.values().any(|e|!e.pending_attempts.is_empty()||e.flow.reclaim_busy())||
            self.secondary.as_ref().is_some_and(|s|s.reclaim_busy())
    }
    pub(crate) fn has_service_work(&self)->bool{
        self.client.as_ref().map_or(!self.flows.is_empty()||self.secondary.as_ref().is_some_and(|s|!s.flows.is_empty()),|c|c.next_deadline().is_some())
    }
    /// Real readiness or earliest TCP/outer deadline. No per-flow scan.
    /// A zero duration services only already-ready work.
    pub(crate) fn service(&mut self,wait:Duration)->io::Result<ClientOutput>{
        self.service_with_input(wait,None)
    }
    /// Only the Game server caller opts in for this service turn. The
    /// cursor survives repeated ready batches, but the policy cannot leak
    /// into another carrier after a logical-owner handoff.
    pub(crate) fn service_game_ready_rr(&mut self,wait:Duration,enabled:bool)->io::Result<ClientOutput>{
        debug_assert!(self.client.is_none());
        // Game keeps its H3348 selector independently of the Normal expansion.
        let previous=self.game_ready_rr;self.game_ready_rr=enabled;
        let result=self.service_with_input(wait,None);
        self.game_ready_rr=previous;
        result
    }
    // The same owner waits for genuine TCP readiness/deadline or its
    // source TUN (or confirmed blocked RAW socket) in one ppoll.
    pub(crate) fn service_with_input(&mut self,wait:Duration,input:Option<(RawFd,i16)>)->io::Result<ClientOutput>{
        self.finish_middle_turn()?;
        let now=Instant::now();
        let deadline=self.client.as_ref().and_then(ClientOwner::next_deadline).or_else(||self.deadlines.first().map(|(d,_)|*d));
        if self.parity&&self.client.is_some()&&wait.is_zero()&&deadline.is_none_or(|d|d>now){return Ok(ClientOutput::default());}
        let wait=deadline.map_or(wait,|d|wait.min(d.saturating_duration_since(now)));
        if !wait.is_zero(){
            let (source,interest)=input.unwrap_or((-1,0));
            let mut fds=[PollFd{fd:self.ep.as_raw_fd(),events:1,revents:0},PollFd{fd:source,events:interest,revents:0}];
            let ts=Timespec{sec:wait.as_secs() as i64,nsec:wait.subsec_nanos() as i64};
            let n=unsafe{ppoll(fds.as_mut_ptr(),1+usize::from(input.is_some()),&ts,std::ptr::null())};
            if n<0&&io::Error::last_os_error().kind()!=io::ErrorKind::Interrupted{return Err(io::Error::last_os_error())}
        }
        self.ready_turn(true)
    }

    // Only readiness on the originating side. ACK processing, deadlines,
    // and wire receipts are still serialized at the normal TX boundary.
    pub(crate) fn ready_turn(&mut self, timers:bool)->io::Result<ClientOutput>{
        self.ready_turn_limited(timers,self.ready_limit(),64,32)
    }
    fn ready_turn_limited(&mut self,timers:bool,ready_limit:usize,timer_limit:usize,due_limit:usize)->io::Result<ClientOutput>{
        self.ready_turn_limited_mode(timers,ready_limit,timer_limit,due_limit,false)
    }
    fn ready_turn_limited_mode(&mut self,timers:bool,ready_limit:usize,timer_limit:usize,due_limit:usize,fenced:bool)->io::Result<ClientOutput>{
        let mut events=[Event{events:0,token:0};32];
        let n=unsafe{epoll_wait(self.ep.as_raw_fd(),events.as_mut_ptr(),due_limit as i32,0)};
        if n<0{
            let e=io::Error::last_os_error();if e.kind()!=io::ErrorKind::Interrupted{return Err(e)}
        }
        self.ready_turn_events_mode(timers,ready_limit,timer_limit,due_limit,&events[..n.max(0) as usize],fenced)
    }
    fn ready_turn_events(&mut self,timers:bool,ready_limit:usize,timer_limit:usize,due_limit:usize,events:&[Event])->io::Result<ClientOutput>{
        self.ready_turn_events_mode(timers,ready_limit,timer_limit,due_limit,events,false)
    }
    fn ready_turn_events_mode(&mut self,timers:bool,ready_limit:usize,timer_limit:usize,due_limit:usize,events:&[Event],fenced:bool)->io::Result<ClientOutput>{
        if fenced{
            assert!(self.client.is_none()&&self.token_epoch.is_some()&&self.flows.len()<=64);
            let blocked=self.flows.values().filter(|e|!e.pending_attempts.is_empty()).count();
            self.fence_jobs+=1;self.fence_active_jobs+=u64::from(blocked!=0);
            self.fence_blocked_start+=blocked as u64;self.fence_unblocked_start+=(self.flows.len()-blocked) as u64;
        }
        let mut out=ClientOutput::default();
        if ready_limit<64{self.budget_turns+=1;}
        // All actual epoll event producers, including root/child borrowed
        // and fenced service paths, reach this same serialized boundary.
        // The original grant and per-flow token fences stay unchanged.
        let mut ordered=[Event{events:0,token:0};32];
        let events=if self.game_ready_rr&&events.len()>1{
            let dst=&mut ordered[..events.len()];dst.copy_from_slice(events);
            let last=self.game_last_served;dst.sort_unstable_by_key(|ev|game_ready_key(ev.token,last));&dst[..]
        }else{events};
        if self.game_ready_rr{self.rr_turns+=1;}
        for ev in events{
            let id=ev.token;let bits=ev.events;
            if id==0{self.wake.clear();if self.id_stride==2{self.shard_wake_only+=1;}continue}
            let Some(e)=self.flows.get_mut(&id)else{continue};
            // epoll is level-triggered (IN/RDHUP/OUT; no ET or ONESHOT).
            // Do not read/write the socket, refresh its interest, close it,
            // or otherwise consume its state while the old token is pending.
            // The readiness remains observable in the next owner turn.
            if fenced&&!e.pending_attempts.is_empty(){self.fence_epoll_skipped+=1;continue}
            if fenced{self.fence_epoll_served+=1;}
            if self.id_stride==2{self.shard_actual_ready+=1;}
            let f=&mut e.flow;
            let packets=f.on_socket_ready(bits&(IN|RDHUP|HUP|ERR)!=0,bits&(OUT|HUP|ERR)!=0,bits&(ERR|HUP)!=0,&mut self.scratch)?;e.append_output(&mut out,packets)?;
            self.refresh(id)?;
            if self.game_ready_rr{self.game_last_served=id;self.rr_served+=1;}
            if self.parity&&out.tunnel.len()+out.local.len()>=ready_limit{
                if self.game_ready_rr{self.rr_cut+=1;}
                if ready_limit<64&&out.tunnel.len()+out.local.len()<64{self.budget_early+=1;}break;
            }
        }
        if !timers{
            self.local_out.output(&out.local); self.middle_out.output(&out.tunnel);
            return Ok(out)
        }
        let now=Instant::now();
        if let Some(c)=self.client.as_mut(){return c.service(now).map(Into::into)}
        // Each due connection at most once this turn; the next deadline
        // may legitimately be immediately ready and is served next turn.
        let due:Vec<_>=if fenced{
            // At most 64 live child flows. Scan only already-due entries;
            // blocked deadlines stay untouched, and cannot consume the
            // original 16/32 due-service grant ahead of an unblocked flow.
            let mut runnable=Vec::with_capacity(due_limit);
            for &(deadline,id) in self.deadlines.range(..=(now,u64::MAX)){
                let Some(e)=self.flows.get(&id)else{continue};
                let late=now.saturating_duration_since(deadline).as_micros();
                let bucket=if late<=100{0}else if late<=1000{1}else if late<=5000{2}else if late<=20_000{3}else{4};
                if !e.pending_attempts.is_empty(){self.fence_due_skipped+=1;self.fence_due_skipped_hist[bucket]+=1;}
                else{
                    self.fence_due_eligible+=1;self.fence_due_eligible_hist[bucket]+=1;
                    if runnable.len()<due_limit{runnable.push((deadline,id));}
                }
            }
            runnable
        }else{self.deadlines.range(..=(now,u64::MAX)).take(due_limit).copied().collect()};
        for (_,id) in due{
            let Some(e)=self.flows.get_mut(&id)else{continue};
            if fenced{debug_assert!(e.pending_attempts.is_empty());if !e.pending_attempts.is_empty(){continue}self.fence_due_served+=1;}
            if self.id_stride==2{self.shard_actual_due+=1;}
            let packets=e.flow.tick(now)?;e.append_output(&mut out,packets)?;
            self.refresh(id)?;
            if self.parity&&out.tunnel.len()+out.local.len()>=timer_limit{break;}
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        self.probe(Instant::now());
        Ok(out)
    }
}
impl Drop for Owner{
    fn drop(&mut self){
        if let Some(client)=self.client.as_mut(){if let Some(mut gate)=self.relay_gate.take(){gate.finish(client);}return}
        if cfg!(target_os="linux"){eprintln!("H3352_NATIVE_READY_RR_STOP role=server shard={} normal_enabled={} turns={} served={} budget_cut={}",self.shard_index,u8::from(self.normal_ready_rr),self.rr_turns,self.rr_served,self.rr_cut);}
        if self.fence_jobs!=0{eprintln!("H3192_FENCE lane={} jobs={} active_jobs={} blocked_start={} unblocked_start={} epoll_skipped={} epoll_served={} due_skipped={} due_eligible={} due_served={} due_skipped_hist={:?} due_eligible_hist={:?}",self.shard_index,self.fence_jobs,self.fence_active_jobs,self.fence_blocked_start,self.fence_unblocked_start,self.fence_epoll_skipped,self.fence_epoll_served,self.fence_due_skipped,self.fence_due_eligible,self.fence_due_served,self.fence_due_skipped_hist,self.fence_due_eligible_hist);}
        if self.carrier_child_jobs!=0||self.parallel_poisoned&&self.token_epoch.is_some(){eprintln!("H3187_CARRIER_CHILD jobs={} overlap_jobs={} overlap_ns={} child_cpu_ns={} main_m4_cpu_ns={} join_max_ns={} outputs={} output_peak={} start_max_ns={} driver_jobs={} driver_overlap_jobs={} driver_overlap_ns={} driver_copied={} driver_overlap_copied={}",self.carrier_child_jobs,self.carrier_child_overlap_jobs,self.carrier_child_overlap_ns,self.carrier_child_cpu_ns,self.carrier_main_cpu_ns,self.carrier_child_join_max_ns,self.carrier_child_outputs,self.carrier_child_output_peak,self.carrier_child_start_max_ns,self.carrier_driver_jobs,self.carrier_driver_overlap_jobs,self.carrier_driver_overlap_ns,self.carrier_driver_copied,self.carrier_driver_overlap_copied);}
        if self.token_epoch.is_some(){eprintln!("H3178_ATTEMPT lane={} matched={} stale={} changed={} unclosed={}",self.shard_index,self.token_matched,self.token_stale,self.token_changed,self.flows.values().map(|e|e.pending_attempts.len()).sum::<usize>());}
        if self.secondary.is_some(){eprintln!("H3174_SHARDS ready_jobs={} ack_jobs={} ack_inputs={} serial_inputs={} overlap_jobs={} overlap_ns={} join_peak_ns={} output_peak={} root_peak={} child_peak={} real_ready={} wake_skipped={} all_inputs={} all_nonack={} poisoned={}",self.shard_ready_jobs,self.shard_ack_jobs,self.shard_ack_inputs,self.shard_serial_inputs,self.shard_overlap_jobs,self.shard_overlap_ns,self.shard_join_peak,self.shard_output_peak,self.shard_flows_peak[0].max(self.flows.len()),self.shard_flows_peak[1],self.shard_skip_wake_only,self.shard_wake_skipped,self.shard_all_inputs,self.shard_all_nonack,self.parallel_poisoned);}
        if self.parallel_ack||self.budget{eprintln!("H3171_OWNER jobs={} inputs={} fallback={} overlap_jobs={} overlap_ns={} main_ns={} helper_ns={} join_max_ns={} output_peak={} distinct_peak={} budget_turns={} budget_early={} poisoned={}",self.parallel_jobs,self.parallel_inputs,self.parallel_fallback,self.parallel_overlap_jobs,self.parallel_overlap_ns,self.parallel_main_ns,self.parallel_helper_ns,self.parallel_join_max_ns,self.parallel_output_peak,self.parallel_distinct_peak,self.budget_turns,self.budget_early,self.parallel_poisoned);}
        if self.probe_next.is_some(){
            let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
            for (&id,entry) in &self.flows{
                {let f=&entry.flow;
                    eprintln!("WBD_M0_TCP_FLOW_STOP wall_ns={} id={} leg=server-middle",wall_ns,id);
                    f.probe(id,wall_ns);
                }
            }
        }
        if self.id_stride==2{eprintln!("H3174_SHARD_WIRE lane={} ready={} due={} wake_events={} local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",self.shard_index,self.shard_actual_ready,self.shard_actual_due,self.shard_wake_only,self.local_in,self.local_out,self.middle_in,self.middle_out);}
        eprintln!("WBD_DUAL_TCP_WIRE role={} local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",
            "server",self.local_in,self.local_out,self.middle_in,self.middle_out);
    }
}

#[cfg(test)]
mod ready_refresh_tests{
    use super::*;
    use super::super::pktkit::vtcp::ecn::IpEcn;
    #[test]
    fn h3281_private_fragment_server_middle_uses_exact_lease(){
        fn tail(src:[u8;4],dst:[u8;4])->Vec<u8>{
            let mut p=vec![0u8;27];p[0]=0x45;p[8]=64;p[9]=6;
            p[2..4].copy_from_slice(&27u16.to_be_bytes());
            p[6..8].copy_from_slice(&3u16.to_be_bytes());
            p[12..16].copy_from_slice(&src);p[16..20].copy_from_slice(&dst);
            let mut s=p[..20].chunks_exact(2).map(|x|u32::from(u16::from_be_bytes([x[0],x[1]]))).sum::<u32>();
            while s>>16!=0{s=(s&65535)+(s>>16)}
            p[10..12].copy_from_slice(&(!(s as u16)).to_be_bytes());p
        }
        let own=[10,66,0,2];let peer=[10,67,0,3];
        let mut o=Owner::new(true,1300,1300,Wake::new().unwrap()).unwrap();
        let good=tail(own,peer);
        assert!(o.middle(&good).is_err());
        o.private_peer=PrivatePeerTcp::new(own.into(),true);
        let out=o.middle(&good).unwrap();assert_eq!(out.local,[good]);assert!(out.tunnel.is_empty());
        assert!(o.private_local_allowed(&tail(peer,own)));
        assert!(!o.private_local_allowed(&tail(own,peer)));
        assert!(!o.private_local_allowed(&tail([192,0,2,8],own)));
        assert!(!o.private_local_allowed(&tail(peer,[10,66,0,4])));
        assert!(o.middle(&tail(peer,own)).is_err());
        assert!(o.middle(&tail(own,[192,0,2,8])).is_err());
        assert!(o.flows.is_empty());
    }
    #[test]
    fn h3348_real_level_ready_rotates_across_bounded_owner_turns(){
        use std::io::Write;
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.parity=true;
        let mut peers=Vec::new();
        for idx in 0..4u16{
            let port=5410+idx;
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            let syn=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).unwrap();
            let ack=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();
            peers.push(listener.accept().unwrap().0);
        }
        owner.service(Duration::from_millis(1)).unwrap();
        for peer in &mut peers{peer.write_all(&[1;128]).unwrap();}
        let mut seen=BTreeSet::new();
        owner.game_ready_rr=true;
        // Exercise genuine epoll input, but deliberately make each output
        // batch end after one real flow to model a saturated production grant.
        for _ in 0..20{
            let out=owner.ready_turn_limited_mode(false,1,1,32,false).unwrap();
            for frame in out.tunnel{
                if let Some(p)=Packet::parse(&frame).unwrap(){if !p.segment.payload.is_empty(){seen.insert(p.segment.dst_port);}}
            }
            if seen.len()==4{break}
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(seen,[5410,5411,5412,5413].into_iter().collect());
        owner.game_ready_rr=false;
    }
    #[test]
    fn h3171_distinct_established_ack_entries_return_to_original_manager(){
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.parallel_ack=true;owner.budget=true;owner.set_ingress_debt(true);
        let mut acknowledgments=Vec::new();let mut peers=Vec::new();
        for idx in 0..4u16{
            let port=5402+idx;
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            let syn=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).expect("middle SYNACK");
            let ack=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();
            peers.push(listener.accept().unwrap().0);
            acknowledgments.push(ack);
        }
        for _ in 0..20{
            owner.service(Duration::from_millis(1)).unwrap();
            if acknowledgments.iter().all(|a|owner.parallel_ack_id(a).is_some()){break}
        }
        assert!(owner.parallel_ready());assert_eq!(owner.ready_limit(),32);
        let ids:Vec<_>=acknowledgments.iter().map(|a|owner.parallel_ack_id(a).expect("established flow")).collect();
        let helper=start_owner_helper(||true).expect("worker");
        let result=owner.parallel_middle_batch(&helper,vec![(ids[0],acknowledgments[0].clone()),(ids[1],acknowledgments[1].clone())]).unwrap();
        assert_eq!(result.errors,0);assert_eq!(result.outputs.len(),2);assert_eq!(owner.parallel_jobs,1);assert_eq!(owner.parallel_inputs,2);
        // A corrupted header still peeks to the same flow, but original
        // packet verification rejects it, without replaying the other event.
        let mut corrupt=acknowledgments[2].clone();corrupt[36]^=1;
        assert_eq!(owner.parallel_ack_id(&corrupt),Some(ids[2]));
        let result=owner.parallel_middle_batch(&helper,vec![(ids[2],corrupt),(ids[3],acknowledgments[3].clone())]).unwrap();
        assert_eq!(result.errors,1);assert_eq!(result.outputs.len(),1);
        assert_eq!(owner.flows.len(),4);
        for id in ids{assert!(owner.flows.contains_key(&id));}
        owner.set_ingress_debt(false);assert!(!owner.parallel_ready());assert_eq!(owner.ready_limit(),64);
        drop(peers);drop(helper);
    }
    #[test]
    fn h3174_two_stable_shards_route_and_service_real_sockets(){
        use std::io::{Read,Write};
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new_lane(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.enable_second_shard(1389,1389).unwrap();owner.set_ingress_debt(true);
        let helper=start_owner_helper(||true).unwrap();
        let mut packets=Vec::new();let mut peers=Vec::new();
        for idx in 0..4u16{
            let port=5502+idx;
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            let syn=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).unwrap();
            let ack=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();
            peers.push(listener.accept().unwrap().0);packets.push((tuple,ack));
        }
        for _ in 0..20{
            owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            if packets.iter().all(|(_,a)|owner.shard_lane(a).is_some()){break}
        }
        assert!(owner.shard_batch_ready());
        assert!(!owner.shard_root_has_real_ready(&[Event{events:IN,token:0}],false));
        assert!(owner.shard_root_has_real_ready(&[],true));
        let id=owner.keys[&packets[0].0];assert!(owner.shard_root_has_real_ready(&[Event{events:IN,token:id}],false));
        assert_eq!(owner.flows.len(),2);assert_eq!(owner.secondary.as_ref().unwrap().flows.len(),2);
        for (idx,(tuple,ack)) in packets.iter().enumerate(){
            let lane=(idx%2) as u8;assert_eq!(owner.shard_lane(ack),Some(lane));
            let o=if lane==0{&owner}else{owner.secondary.as_ref().unwrap()};
            assert_eq!(o.keys[tuple]%2,if lane==0{1}else{0});
        }
        let out=owner.shard_middle_batch(&helper,vec![(0,packets[0].1.clone()),(0,packets[2].1.clone()),(1,packets[1].1.clone()),(0,packets[0].1.clone())]).unwrap();
        assert_eq!(out.errors,0);assert_eq!(out.outputs.len(),4);assert_eq!(owner.shard_ack_inputs,4);
        // Real non-ACK input from two independent established TCP flows.
        // The original parsed payload reaches the correct origin sockets.
        let mut upload=Vec::new();
        for idx in 0..2usize{
            let mut p=Packet::parse(&packets[idx].1).unwrap().unwrap();
            p.segment.flags|=flags::PSH;p.segment.payload=vec![idx as u8+10;16];
            upload.push((0,ipv4::encode(p.tuple,p.segment.marshal(),IpEcn::NOT_ECT,1389).unwrap()));
        }
        owner.plan_shard_frames(&mut upload);assert_eq!((upload[0].0,upload[1].0),(0,1));
        let out=owner.shard_middle_batch(&helper,upload).unwrap();assert_eq!(out.errors,0);assert_eq!(owner.shard_all_nonack,2);
        // ServerFlow relays received DATA only on real writable origin
        // readiness; on_packet itself advances state, not the socket write.
        let root_id=owner.keys[&packets[0].0];let child_id=owner.secondary.as_ref().unwrap().keys[&packets[1].0];
        assert!(owner.flows[&root_id].flow.interest().write);
        assert!(owner.secondary.as_ref().unwrap().flows[&child_id].flow.interest().write);
        for _ in 0..20{
            owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            if !owner.flows[&root_id].flow.interest().write&&!owner.secondary.as_ref().unwrap().flows[&child_id].flow.interest().write{break}
        }
        assert!(!owner.flows[&root_id].flow.interest().write&&!owner.secondary.as_ref().unwrap().flows[&child_id].flow.interest().write);
        for idx in 0..2usize{
            peers[idx].set_read_timeout(Some(Duration::from_secs(1))).unwrap();let mut got=[0u8;16];
            peers[idx].read_exact(&mut got).unwrap();assert_eq!(got,[idx as u8+10;16]);
        }
        for (idx,p) in peers.iter_mut().enumerate(){p.write_all(&vec![idx as u8;1024]).unwrap();}
        let mut data=[false;4];
        for _ in 0..50{
            let out=owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            for f in out.tunnel{
                let Some(p)=Packet::parse(&f).unwrap()else{continue};
                if p.segment.payload.is_empty(){continue}
                let idx=packets.iter().position(|(t,_)|t.reverse()==p.tuple).unwrap();
                data[idx]=true;
                let lane=if idx%2==0{&owner}else{owner.secondary.as_ref().unwrap()};
                let expected=lane.keys[&packets[idx].0];
                assert_eq!(owner.edt_info(&f,f.len()).map(|x|x.0),Some(expected));
                owner.admit(false,&f,Instant::now()).unwrap();
                assert!(owner.edt_info(&f,f.len()).is_none(),"real selected partition receipt settled");
            }
            if data.iter().all(|x|*x){break}
        }
        assert!(data.iter().all(|x|*x));assert!(owner.shard_ready_jobs>0);
        assert_eq!(owner.flows.len(),2);assert_eq!(owner.secondary.as_ref().unwrap().flows.len(),2);
        let failed=OwnerHelper::start("wbd-shard-fault",||true,|_|panic!("injected helper fault")).unwrap();
        assert!(owner.shard_middle_batch(&failed,vec![(0,packets[0].1.clone()),(1,packets[1].1.clone())]).is_err());
        assert!(owner.parallel_poisoned());assert!(owner.secondary.is_none());
    }
    #[test]
    fn h3197_root_m4_fence_skips_pending_socket_and_reobserves_next_turn(){
        use std::io::Write;
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new_lane(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.enable_attempt_tokens([8;16]);
        let mut peers=Vec::new();let mut acks=Vec::new();
        for port in [5700,5701]{
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            let syn=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).unwrap();
            let ack=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();peers.push(listener.accept().unwrap().0);acks.push(ack);
        }
        for _ in 0..20{
            owner.service(Duration::from_millis(1)).unwrap();
            if acks.iter().all(|a|owner.parallel_ack_id(a).is_some()){break}
        }
        peers[0].write_all(&[11u8;128]).unwrap();
        let mut old=None;
        for _ in 0..50{
            let out=owner.service(Duration::from_millis(1)).unwrap();
            if let Some(&(_,t))=out.tokens.first(){old=Some(t);break}
        }
        let old=old.expect("root old real DATA");
        assert_eq!(owner.m4_fence_snapshot(),Some((1,1,1)));
        assert!(owner.m4_has_exact_pending(old));let mut wrong=old;wrong.ordinal+=1;assert!(!owner.m4_has_exact_pending(wrong));
        let id=old.flow.incarnation;let deadline=owner.flows[&id].deadline;let interest=owner.flows[&id].interest;
        peers[0].write_all(&[77u8;128]).unwrap();peers[1].write_all(&[88u8;128]).unwrap();
        // The old token's socket is genuinely readable. This call is the
        // one original fenced service seat, not a fabricated M4 driver.
        let readable=|o:&Owner|{
            let fd=o.flows[&id].flow.socket().as_raw_fd();let mut p=PollFd{fd,events:1,revents:0};
            let ts=Timespec{sec:0,nsec:0};(unsafe{ppoll(&mut p,1,&ts,std::ptr::null())})>0&&p.revents&1!=0
        };
        assert!(readable(&owner));
        let mut other=Vec::new();
        for _ in 0..20{
            let out=owner.service_m4_fenced(None).unwrap();
            assert!(out.tokens.iter().all(|(_,t)|t.flow.incarnation!=id));
            other.extend(out.tokens.into_iter().map(|(_,t)|t));
            if !other.is_empty(){break}
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!other.is_empty());assert!(owner.fence_epoll_skipped>0&&owner.fence_epoll_served>0);
        assert_eq!(owner.flows[&id].deadline,deadline);assert_eq!(owner.flows[&id].interest,interest);
        assert_eq!(owner.flows[&id].pending_attempts.front(),Some(&old));assert!(readable(&owner));
        // In product this is after real ticket.wait/receipt. The next
        // original service may now observe the preserved level readiness.
        owner.admit_attempt_token(old,Instant::now()).unwrap();
        for t in other{owner.admit_attempt_token(t,Instant::now()).unwrap();}
        for _ in 0..20{
            let out=owner.service(Duration::from_millis(1)).unwrap();
            for (_,t) in out.tokens{owner.admit_attempt_token(t,Instant::now()).unwrap();}
            if !readable(&owner){break}
        }
        assert!(!readable(&owner));
    }
    #[test]
    fn h3192_pending_child_ready_and_real_due_are_untouched(){
        use std::io::Write;
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new_lane(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.enable_second_shard(1389,1389).unwrap();owner.enable_attempt_tokens([3;16]);
        let helper=start_owner_helper(||true).unwrap();
        let mut peers=Vec::new();let mut tuples=Vec::new();let mut acks=Vec::new();
        for port in [5600,5601,5602,5603]{
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            let syn=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).unwrap();
            let ack=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();
            peers.push(listener.accept().unwrap().0);tuples.push(tuple);acks.push(ack);
        }
        for _ in 0..20{
            owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            if acks.iter().all(|a|owner.shard_lane(a).is_some()){break}
        }
        assert_eq!(owner.shard_lane(&acks[1]),Some(1));assert_eq!(owner.shard_lane(&acks[3]),Some(1));
        let a=owner.secondary.as_ref().unwrap().keys[&tuples[1]];
        let b=owner.secondary.as_ref().unwrap().keys[&tuples[3]];
        // Each real origin first sends DATA. Clock those attempts but do
        // not deliver cumulative ACKs, leaving ordinary real TCP timers.
        peers[1].write_all(&[11u8;128]).unwrap();peers[3].write_all(&[22u8;128]).unwrap();
        let mut first_a=None;let mut first_b=None;
        for _ in 0..50{
            let out=owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            for (_,t) in out.tokens{
                if t.flow.incarnation==a{assert!(first_a.replace(t).is_none());}
                else if t.flow.incarnation==b{assert!(first_b.replace(t).is_none());}
            }
            if first_a.is_some()&&first_b.is_some(){break}
        }
        owner.admit_attempt_token(first_a.expect("real A DATA"),Instant::now()).unwrap();
        // Preserve a real stagger between the original attempts so A's
        // due index is ahead of B's; no artificial deadline insertion.
        std::thread::sleep(Duration::from_millis(20));
        owner.admit_attempt_token(first_b.expect("real B DATA"),Instant::now()).unwrap();
        peers[1].write_all(&[33u8;128]).unwrap();
        let mut pending=None;
        for _ in 0..50{
            let out=owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            for (_,t) in out.tokens{
                if t.flow.incarnation==a{assert!(pending.replace(t).is_none());}
                else{owner.admit_attempt_token(t,Instant::now()).unwrap();}
            }
            if pending.is_some(){break}
        }
        let pending=pending.expect("real second A DATA");assert!(owner.child_has_exact_pending(pending));
        let mut wrong=pending;wrong.len+=1;assert!(!owner.child_has_exact_pending(wrong));
        let child=owner.secondary.as_ref().unwrap();
        let ea=&child.flows[&a];let eb=&child.flows[&b];
        let da=ea.deadline.expect("real A timer");let db=eb.deadline.expect("real B timer");
        assert_eq!(ea.flow.next_deadline(),Some(da));assert_eq!(eb.flow.next_deadline(),Some(db));
        assert!(da<=db,"real A due timer must precede B for the bounded scan proof");
        let interest=ea.interest;
        let wait=da.max(db).saturating_duration_since(Instant::now());assert!(wait<=Duration::from_secs(3));
        peers[1].write_all(&[77u8;128]).unwrap();
        std::thread::sleep(wait+Duration::from_millis(5));
        let readable=|owner:&Owner|{
            let fd=owner.secondary.as_ref().unwrap().flows[&a].flow.socket().as_raw_fd();
            let mut p=PollFd{fd,events:1,revents:0};let ts=Timespec{sec:0,nsec:0};
            (unsafe{ppoll(&mut p,1,&ts,std::ptr::null())})>0&&p.revents&1!=0
        };
        assert!(readable(&owner),"A socket really level-ready before worker");
        assert_eq!(owner.child_fence_snapshot(),Some((1,1,1)));
        // One existing readiness event and one due-flow grant. A is
        // earlier in the actual due index, so it must not consume B's
        // sole grant. No actual driver is fabricated in this unit.
        assert!(owner.offer_carrier_child(&helper,64,64,1,true));
        let out=owner.finish_carrier_child(&helper,None).unwrap();
        let child=owner.secondary.as_ref().unwrap();
        assert_eq!(child.fence_active_jobs,1);assert_eq!(child.fence_epoll_skipped,1);
        assert!(child.fence_due_skipped>=1);assert_eq!(child.fence_due_served,1);
        assert!(child.fence_due_skipped_hist.iter().sum::<u64>()>=1);
        assert!(child.fence_due_eligible_hist.iter().sum::<u64>()>=1);
        assert_eq!(child.flows[&a].deadline,Some(da));assert_eq!(child.flows[&a].flow.next_deadline(),Some(da));
        assert_eq!(child.flows[&a].interest,interest);
        assert_eq!(child.flows[&a].pending_attempts.front(),Some(&pending));
        assert!(child.deadlines.contains(&(da,a)));
        assert!(readable(&owner),"A socket readiness still observable after skip");
        assert!(out.tokens.iter().all(|(_,t)|t.flow.incarnation!=a));
        // B's real due service may emit a retransmit or simply advance its
        // actual timer. Either way it executed while A remained untouched.
        assert!(child.flows.get(&b).is_none_or(|e|e.deadline!=Some(db))||out.tokens.iter().any(|(_,t)|t.flow.incarnation==b));
        // Only after join apply old exact A receipt and any newly returned B
        // attempt. A's original socket becomes serviceable again.
        for (_,t) in out.tokens{owner.admit_attempt_token(t,Instant::now()).unwrap();}
        owner.admit_attempt_token(pending,Instant::now()).unwrap();
        assert!(owner.secondary.as_ref().unwrap().flows[&a].pending_attempts.is_empty());
        assert!(readable(&owner));
        let restored_due=owner.secondary.as_ref().unwrap().flows[&a].deadline.expect("old A timer after actual receipt");
        assert!(restored_due<=Instant::now());
        let before_ready=owner.secondary.as_ref().unwrap().shard_actual_ready;let before_due=owner.secondary.as_ref().unwrap().shard_actual_due;
        for _ in 0..20{
            let out=owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            for (_,t) in out.tokens{owner.admit_attempt_token(t,Instant::now()).unwrap();}
            if !readable(&owner){break}
        }
        assert!(!readable(&owner),"A real socket re-observed after its receipt");
        assert!(owner.secondary.as_ref().unwrap().shard_actual_ready>before_ready);
        assert!(owner.secondary.as_ref().unwrap().shard_actual_due>before_due);
        assert!(owner.secondary.as_ref().unwrap().flows[&a].deadline!=Some(restored_due));
    }
    #[test]
    fn h3187_carrier_child_loan_keeps_root_receipt_and_child_fence(){
        use std::io::Write;
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new_lane(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.enable_second_shard(1389,1389).unwrap();owner.enable_attempt_tokens([2;16]);
        let helper=start_owner_helper(||true).unwrap();
        let mut peers=Vec::new();let mut acks=Vec::new();
        for port in [5508,5509]{
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            let syn=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).unwrap();
            let ack=ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();
            peers.push(listener.accept().unwrap().0);acks.push(ack);
        }
        for _ in 0..20{
            owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            if acks.iter().all(|a|owner.shard_lane(a).is_some()){break}
        }
        assert_eq!(owner.shard_lane(&acks[0]),Some(0));assert_eq!(owner.shard_lane(&acks[1]),Some(1));
        peers[0].write_all(&[31u8;128]).unwrap();
        let mut root=None;
        for _ in 0..50{
            let out=owner.service_sharded(Some(&helper),Duration::from_millis(1),None).unwrap();
            if let Some(&(_,token))=out.tokens.first(){root=Some(token);break}
        }
        let root=root.expect("real root generated DATA");assert_eq!(root.flow.shard,0);
        assert!(owner.child_carrier_eligible());
        peers[1].write_all(&[32u8;128]).unwrap();
        let mut loaned=false;
        for _ in 0..50{
            let (out,loan)=owner.service_sharded_for_carrier(&helper).unwrap();
            assert!(out.tokens.is_empty()); // child output is still owned by helper
            if loan{loaned=true;break}
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(loaned);assert!(owner.secondary.is_none());
        // The main carrier can operate on the existing root loan while
        // child readiness is in flight. No new receipt is applied until join.
        assert_eq!(owner.flows[&root.flow.incarnation].pending_attempts.front(),Some(&root));
        let out=owner.finish_carrier_child(&helper,None).unwrap();
        assert!(owner.secondary.is_some());assert_eq!(owner.carrier_child_jobs,1);
        assert_eq!(owner.carrier_driver_jobs,0); // this unit has no real M4
        let child=out.tokens.first().expect("real child generated DATA").1;
        assert_eq!(child.flow.shard,1);assert!(!owner.child_carrier_eligible());
        owner.admit_attempt_token(root,Instant::now()).unwrap();
        owner.admit_attempt_token(child,Instant::now()).unwrap();
        assert!(owner.child_carrier_eligible());
        assert_eq!(owner.token_matched,1);assert_eq!(owner.secondary.as_ref().unwrap().token_matched,1);
        // On abnormal helper loss the root is explicitly poisoned, never
        // handed off as an intact two-shard owner.
        let failed=OwnerHelper::start("wbd-carrier-child-fault",||true,|_|panic!("injected child fault")).unwrap();
        assert!(owner.offer_carrier_child(&failed,32,64,32,false));
        assert!(owner.finish_carrier_child(&failed,None).is_err());
        assert!(owner.parallel_poisoned());assert!(owner.secondary.is_none());
    }
    #[test]
    fn h3178_generated_attempt_identity_rejects_old_tuple_incarnation(){
        use std::io::Write;
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let tuple=Tuple{src:"10.66.0.2:5509".parse().unwrap(),dst};
        let mut owner=Owner::new_lane(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.enable_attempt_tokens([9;16]);
        let open=|owner:&mut Owner|{
            let syn=ipv4::encode(tuple,Segment{src_port:tuple.src.port(),dst_port:tuple.dst.port(),seq:100,flags:flags::SYN,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            let out=owner.middle(&syn).unwrap();assert!(out.tokens.is_empty());
            let synack=out.tunnel.iter().find_map(|p|Packet::parse(p).ok().flatten().filter(|p|p.segment.has_flag(flags::SYN))).unwrap();
            let ack=ipv4::encode(tuple,Segment{src_port:tuple.src.port(),dst_port:tuple.dst.port(),seq:101,ack:synack.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
            owner.middle(&ack).unwrap();
            listener.accept().unwrap().0
        };
        let generate=|owner:&mut Owner,peer:&mut std::net::TcpStream|{
            peer.write_all(&[23u8;128]).unwrap();
            for _ in 0..50{
                let out=owner.service(Duration::from_millis(1)).unwrap();
                if let Some(&(index,token))=out.tokens.first(){
                    assert_eq!(out.tokens.len(),1);
                    let packet=Packet::parse(&out.tunnel[index]).unwrap().unwrap();
                    assert_eq!(packet.segment.seq,token.seq);
                    assert_eq!(packet.segment.payload.len(),token.len as usize);
                    return token
                }
            }
            panic!("no generated token")
        };
        let mut first=open(&mut owner);
        let old=generate(&mut owner,&mut first);
        let old_id=owner.keys[&tuple];
        assert_eq!(old.flow.incarnation,old_id);
        // Simulate exact old-flow retirement with an already-generated
        // unsealed token retained by the outer TX manager.
        let old_entry=owner.flows.remove(&old_id).unwrap();
        owner.keys.remove(&tuple);
        if let Some(d)=old_entry.deadline{owner.deadlines.remove(&(d,old_id));}
        drop(old_entry);drop(first);
        let mut second=open(&mut owner);
        let new=generate(&mut owner,&mut second);
        assert_ne!(old.flow,new.flow);
        owner.admit_attempt_token(old,Instant::now()).unwrap();
        assert_eq!(owner.token_stale,1);
        assert_eq!(owner.flows[&new.flow.incarnation].pending_attempts.front(),Some(&new));
        assert_eq!(owner.token_changed,0);
        owner.admit_attempt_token(new,Instant::now()).unwrap();
        assert_eq!(owner.token_matched,1);assert_eq!(owner.token_changed,1);
        assert!(owner.flows[&new.flow.incarnation].pending_attempts.is_empty());
        assert!(owner.admit_attempt_token(new,Instant::now()).is_err());
    }
    #[test]
    fn rust_tcp_owner_ready_refresh_before_service(){
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let tuple=Tuple{src:"10.66.0.2:5402".parse().unwrap(),dst};
        let mut owner=Owner::new(true,1389,1389,Wake::new().unwrap()).unwrap();
        let syn=ipv4::encode(tuple,Segment{src_port:tuple.src.port(),dst_port:tuple.dst.port(),seq:100,flags:flags::SYN,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap();
        owner.middle(&syn).unwrap();
        assert_eq!(owner.pending_refresh,None);
        owner.middle(&syn).unwrap();
        assert_eq!(owner.pending_refresh,Some(1));
        owner.finish_middle_turn().unwrap();
        assert_eq!(owner.pending_refresh,None);
        assert_eq!(owner.flows[&1].deadline,owner.flows[&1].flow.next_deadline());
        let _=owner.service(Duration::ZERO).unwrap();
    }
}

#[cfg(test)]
#[test]
fn ownership_transfer_refreshes_new_flow_budget_without_rebuilding_owner(){
    for server in [false,true]{
        let wake=Wake::new().unwrap();
        let mut owner=Owner::new(server,1279,1279,wake).unwrap();
        let ep=owner.ep.as_raw_fd();
        assert_eq!(owner.set_new_flow_mtu(1279),None);
        assert_eq!(owner.set_new_flow_mtu(1265),Some(1279));
        assert_eq!(owner.middle_mtu,1265);
        assert_eq!(owner.set_new_flow_mtu(1279),Some(1265));
        assert_eq!(owner.ep.as_raw_fd(),ep);
        assert_eq!(owner.client.is_none(),server);
    }
}
