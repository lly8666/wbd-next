//! Shared native client flow owner. Linux and Windows drive the same
//! TCP endpoints, ready deadlines, real admission receipts and wire counters.
use std::{collections::{BTreeSet,HashMap,VecDeque},io,net::{Ipv4Addr,SocketAddrV4},time::{Duration,Instant}};
use super::{flow::{ClientFlow,ClientOutput,UplinkSample},ipv4::{self,Packet,Tuple},pktkit::vtcp::{flags,Segment}};
// Count real TCP at the already parsed ingress and serialized egress.
// No new parser, packet logging, worker or wake.
#[derive(Default,Debug,Clone,Copy)]
pub(super) struct TcpWireCount{ack_only:u64,data:u64,data_bytes:u64,psh_data:u64,
    lt256:u64,lt1024:u64,ge1024:u64,control:u64}
impl TcpWireCount{
    pub(super) fn add(&mut self,fl:u8,n:usize){
        if n!=0{
            self.data+=1;self.data_bytes+=n as u64;
            self.psh_data+=u64::from(fl&flags::PSH!=0);
            if n<256{self.lt256+=1}else if n<1024{self.lt1024+=1}else{self.ge1024+=1}
        }else if fl&flags::ACK!=0&&fl&(flags::SYN|flags::FIN|flags::RST)==0{
            self.ack_only+=1;
        }else{self.control+=1}
    }
    pub(super) fn output(&mut self,packets:&[Vec<u8>]){
        for p in packets{
            let hdr=20+(p[32]>>4) as usize*4;
            self.add(p[33],p.len()-hdr);
        }
    }
}

use super::private_peer::PrivatePeerTcp;

struct Entry{flow:ClientFlow,tuple:Tuple,deadline:Option<Instant>,#[cfg(target_os="windows")] h3274_last_ack:u64}
pub(crate) struct LocalRelayPlan{
    id:u64,tuple:Tuple,next:u32,left:usize,received:usize,
}
impl LocalRelayPlan{
    // Eligibility only; Packet::parse_reuse remains the real IPv4/TCP validation.
    fn shape(ip:&[u8])->Option<(Tuple,u32,usize)>{
        if ip.len()<41||ip[0]!=0x45||ip[9]!=6||
            usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
            u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0||!matches!(ip[33],0x10|0x18){return None}
        let tcp=usize::from(ip[32]>>4)*4;if tcp<20||20+tcp>=ip.len(){return None}
        // Never preselect potential existing private peer pass-through.
        if ip[16]==10&&matches!(ip[17],66|67){return None}
        let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]])),dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]]))};
        Some((tuple,u32::from_be_bytes(ip[24..28].try_into().unwrap()),ip.len()-20-tcp))
    }
    pub(crate) fn matches(&self,ip:&[u8])->bool{
        Self::shape(ip).is_some_and(|(tuple,seq,len)|tuple==self.tuple&&seq==self.next&&len<=self.left)
    }
    pub(crate) fn received(&self)->usize{self.received}
}

// Deltas from short/retired flows are folded once into the following
// session interval. Live-only gauges are not polluted by retired snapshots.
#[derive(Debug,Default)]
struct UplinkTotals {
    acked_delta:u64,relay_delta:u64,retired:u64,live:u64,local_backlog:u64,
    middle_pending:u64,middle_inflight:u64,middle_unacked:u64,middle_sacked:u64,middle_zero_wnd:u64,local_zero_wnd:u64,
    app_limited_samples:u64,rate_samples:u64,backlog_longest_ms:u64,credit_blocked_longest_ms:u64,
}
impl UplinkTotals {
    fn add(&mut self,s:&UplinkSample,retired:bool){
        self.acked_delta=self.acked_delta.saturating_add(s.acked_delta);
        self.relay_delta=self.relay_delta.saturating_add(s.relay_delta);
        self.backlog_longest_ms=self.backlog_longest_ms.max(s.backlog_longest_ms);
        self.credit_blocked_longest_ms=self.credit_blocked_longest_ms.max(s.credit_blocked_longest_ms);
        if retired{self.retired+=1;return}
        self.live+=1;
        self.local_backlog=self.local_backlog.saturating_add(s.local_backlog as u64);
        self.middle_pending=self.middle_pending.saturating_add(s.middle_pending as u64);
        self.middle_inflight=self.middle_inflight.saturating_add(u64::from(s.middle_inflight));
        self.middle_unacked=self.middle_unacked.saturating_add(u64::from(s.middle_unacked));
        self.middle_sacked=self.middle_sacked.saturating_add(u64::from(s.middle_sacked));
        self.middle_zero_wnd+=u64::from(s.middle_snd_wnd==0);
        self.local_zero_wnd+=u64::from(s.local_rcv_wnd_zero);
        self.rate_samples+=u64::from(s.middle_rate_app_limited.is_some());
        self.app_limited_samples+=u64::from(s.middle_rate_app_limited==Some(true));
    }
}
struct UplinkOwnerObserve{id:u64,last:Instant,retired:UplinkTotals}
impl UplinkOwnerObserve {
    fn new(now:Instant)->Self{
        static NEXT:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
        Self{id:NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed),last:now,retired:Default::default()}
    }
    fn due(&self,now:Instant)->bool{now.saturating_duration_since(self.last)>=Duration::from_secs(1)}
    fn begin(&mut self,now:Instant)->(u64,UplinkTotals){
        let span=now.saturating_duration_since(self.last).as_millis().min(u128::from(u64::MAX)) as u64;
        self.last=now;(span,std::mem::take(&mut self.retired))
    }
}
// Client readiness is represented by actual owner deadlines, not socket
// epoll. A service-only round retains the unserved suffix across the
// existing packet-output break. Ingress and deadline refresh stay unchanged.
#[derive(Default)]
struct ClientReadyRound{
    pending:VecDeque<u64>,continuation:Option<(Instant,(Instant,u64))>,rounds:u64,contended_rounds:u64,peak:usize,
    serviced:u64,stale:u64,budget_breaks:u64,
}
impl ClientReadyRound{
    fn prepare(&mut self,deadlines:&BTreeSet<(Instant,u64)>,now:Instant)->usize{
        use std::ops::Bound::{Excluded,Included,Unbounded};
        const READY_CHUNK:usize=256;
        if !self.pending.is_empty(){return self.pending.len()}
        // Fixed cutoff and strictly advancing ordered deadline key give
        // a finite round even when serviced flows immediately re-arm.
        // Only 256 IDs are retained at any time, and allocation is reused.
        let old=self.continuation.take();
        for continuation in [old,None]{
            let (cutoff,lower)=continuation.map_or((now,Unbounded),|(cutoff,key)|(cutoff,Excluded(key)));
            let mut last=None;
            let mut it=deadlines.range((lower,Included((cutoff,u64::MAX))));
            for &(d,id) in it.by_ref().take(READY_CHUNK){
                self.pending.push_back(id);last=Some((d,id));
            }
            if self.pending.is_empty(){continue}
            if continuation.is_none(){
                self.rounds+=1;
                self.contended_rounds+=u64::from(self.pending.len()>1);
            }
            self.peak=self.peak.max(self.pending.len());
            if self.pending.len()==READY_CHUNK&&it.next().is_some(){
                self.continuation=last.map(|key|(cutoff,key));
            }
            break
        }
        self.pending.len()
    }
    fn pop(&mut self)->Option<u64>{self.pending.pop_front()}
}
fn h3352_client_ready_rr_requested(requested:Option<&std::ffi::OsStr>)->bool{
    requested.map_or(true,|v|v==std::ffi::OsStr::new("1"))
}
pub(crate) struct ClientOwner{
    ready_round:Option<ClientReadyRound>,
    local_mtu:u16,middle_mtu:u16,next_id:u64,
    keys:HashMap<Tuple,u64>,flows:HashMap<u64,Entry>,
    deadlines:BTreeSet<(Instant,u64)>,parse_scratch:Segment,
    local_in:TcpWireCount,local_out:TcpWireCount,middle_in:TcpWireCount,middle_out:TcpWireCount,
    probe_next:Option<Instant>,probe_port:Option<u16>,parity:bool,align_plain_syn:bool,
    private_peer:PrivatePeerTcp,
    uplink_relay_credit:Option<usize>,
    // Cold per-owner selection; inspected only while opening a new flow.
    h3303_retry_marks:bool,
    #[cfg(any(target_os="linux",target_os="android"))]
    h3307_pair_observing:bool,
    uplink_observe:Option<UplinkOwnerObserve>,
}
impl ClientOwner{
    pub(crate) fn new(local_mtu:u16,middle_mtu:u16)->Self{
        let rr=h3352_client_ready_rr_requested(std::env::var_os("WBD_H3352_FAIR_TURNS").as_deref());
        eprintln!("H3352_CLIENT_READY_RR_START enabled={}",u8::from(rr));
        Self{ready_round:rr.then(ClientReadyRound::default),local_mtu,middle_mtu,next_id:1,uplink_relay_credit:None,h3303_retry_marks:false,
            #[cfg(any(target_os="linux",target_os="android"))]
            h3307_pair_observing:false,
            uplink_observe:(std::env::var_os("WBD_H3230_UPLINK_OBSERVE").as_deref()==Some(std::ffi::OsStr::new("1"))).then(||UplinkOwnerObserve::new(Instant::now())),align_plain_syn:false,private_peer:PrivatePeerTcp::default(),keys:HashMap::new(),flows:HashMap::new(),
            deadlines:BTreeSet::new(),parse_scratch:Segment::default(),
            local_in:Default::default(),local_out:Default::default(),middle_in:Default::default(),middle_out:Default::default(),
            probe_next:crate::v4_rust_tcp::m0_ack_probe_enabled().then(Instant::now),
            probe_port:crate::v4_rust_tcp::m0_ack_probe_port(),
            parity:std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()!=Some(std::ffi::OsStr::new("0"))}
    }
    pub(crate) fn set_private_peer(&mut self, peer:PrivatePeerTcp) {self.private_peer=peer;}
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn set_new_flow_mtu(&mut self,local_mtu:u16,middle_mtu:u16){
        self.local_mtu=local_mtu;
        self.middle_mtu=middle_mtu;
    }
    #[cfg(target_os="windows")]
    pub(crate) fn align_plain_local_syn(&mut self,enable:bool){self.align_plain_syn=enable;}
    #[cfg(target_os="windows")]
    pub(crate) fn h3303_enable_retry_marks(&mut self){
        debug_assert!(self.flows.is_empty(),"H3303 selection must precede flow creation");
        self.h3303_retry_marks=true;
    }
    #[cfg(all(test,target_os="windows"))]
    pub(crate) fn h3303_retry_marks_selected(&self)->bool{self.h3303_retry_marks}
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn h3307_set_pair_observe(&mut self,enabled:bool){
        if self.h3307_pair_observing==enabled{return}
        self.h3307_pair_observing=enabled;
        for entry in self.flows.values_mut(){entry.flow.h3307_set_pair_observe(enabled);}
    }
    fn insert(&mut self,tuple:Tuple,mut flow:ClientFlow)->io::Result<()>{
        #[cfg(any(target_os="linux",target_os="android"))]
        if self.h3307_pair_observing{flow.h3307_set_pair_observe(true);}
        let id=self.next_id;self.next_id+=1;
        if self.uplink_observe.is_some(){flow.enable_uplink_observe();}
        self.keys.insert(tuple,id);
        self.flows.insert(id,Entry{flow,tuple,deadline:None,#[cfg(target_os="windows")] h3274_last_ack:0});
        self.refresh(id)
    }
    fn refresh(&mut self,id:u64)->io::Result<()>{
        let e=self.flows.get_mut(&id).unwrap();
        if e.flow.finished(){
            if let Some(obs)=self.uplink_observe.as_mut(){if let Some(s)=e.flow.uplink_sample(Instant::now()){
                obs.retired.add(&s,true);
                eprintln!("H3230_UPLINK_FLOW owner={} id={} retired=1 {:?}",obs.id,id,s);
            }}
            // Match server retirement readback: a short flow may never
            // survive until the next periodic sample. No new wake or timer.
            if self.probe_next.is_some() && self.probe_port.is_none_or(|p|e.tuple.dst.port()==p){
                let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
                crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_FLOW_FINAL wall_ns={} id={} leg=client-middle",v0=wall_ns,v1=id);
                e.flow.probe(id,wall_ns);
            }
            if let Some(d)=e.deadline.take(){self.deadlines.remove(&(d,id));}
            self.keys.remove(&e.tuple);self.flows.remove(&id);
            if self.uplink_observe.is_some(){self.observe_uplink(Instant::now(),false);}
            return Ok(())
        }
        let next=e.flow.next_deadline();if next!=e.deadline{
            if let Some(d)=e.deadline.take(){self.deadlines.remove(&(d,id));}
            if let Some(d)=next{self.deadlines.insert((d,id));}e.deadline=next;
        }
        if self.uplink_observe.is_some(){self.observe_uplink(Instant::now(),false);}
        Ok(())
    }
    #[cfg(target_os="windows")]
    pub(crate) fn h3274_sample(&mut self)->(u64,bool){
        if self.flows.len()>64{return (0,false)}
        let mut acked=0u64;let mut bulk=false;
        for e in self.flows.values_mut(){
            let (a,b)=e.flow.h3274_snapshot();acked=acked.saturating_add(a.saturating_sub(e.h3274_last_ack));e.h3274_last_ack=a;bulk|=b;
        }
        (acked,bulk)
    }
    pub(crate) fn set_uplink_relay_credit(&mut self,credit:Option<usize>){self.uplink_relay_credit=credit;}
    pub(crate) fn uplink_relay_credit(&self)->Option<usize>{self.uplink_relay_credit}
    #[cfg(all(target_os="windows",feature="h3367_win_alloc_diag"))]
    pub(crate) fn h3367_report_memory(&self,carrier:&str,generation:u64,phase:&str){
        let mut legs=[[0usize;16];2];
        let mut max_flow=0usize;
        for e in self.flows.values(){
            let pair=e.flow.h3367_memory();
            let mut bytes=0usize;
            for (sum,row) in legs.iter_mut().zip(pair){
                for (s,v) in sum.iter_mut().zip(row){*s=s.saturating_add(v);}
                for i in [0,2,4,7,9,11,12,13]{bytes=bytes.saturating_add(row[i]);}
            }
            max_flow=max_flow.max(bytes);
        }
        eprintln!("H3367_WIN_TCP_MEMORY carrier={} logical_generation={} phase={} flows={} keys={} deadlines={} flow_map_capacity={} key_map_capacity={} oldest_id_next={} max_flow_known_capacity_bytes={} fields=send_cap,send_live,recv_cap,recv_live,ooo_cap,ooo_live,ooo_ranges,score_cap,score_len,ack_history_cap,ack_history_len,sack_cap,output_cap,syn_cap,established,closed local={:?} middle={:?}",
            carrier,generation,phase,self.flows.len(),self.keys.len(),self.deadlines.len(),
            self.flows.capacity(),self.keys.capacity(),self.next_id,max_flow,legs[0],legs[1]);
    }
    pub(crate) fn reclaim_busy(&self)->bool{self.flows.values().any(|e|e.flow.reclaim_busy())}
    pub(crate) fn next_deadline(&self)->Option<Instant>{self.deadlines.first().map(|(d,_)|*d)}
    // Game's shared-TUN source needs an explicit raw policy decision, not
    // a generic Ok(None) (server local None is also ordinary TUN output).
    pub(super) fn private_local_allowed(&self,ip:&[u8])->bool{
        self.private_peer.from_client_fragment(ip)||
            Packet::parse(ip).ok().flatten().is_some_and(|p|self.private_peer.from_client(&p))
    }
    pub(crate) fn local(&mut self,ip:&[u8])->io::Result<Option<ClientOutput>>{
        if self.private_peer.from_client_fragment(ip){return Ok(None)}
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Ok(None)};
        if self.private_peer.from_client(&p){
            self.parse_scratch=p.segment;
            return Ok(None)
        }
        self.local_in.add(p.segment.flags,p.segment.payload.len());
        let mut out=ClientOutput::default();
        if let Some(&id)=self.keys.get(&p.tuple){
            let f=&mut self.flows.get_mut(&id).unwrap().flow;
            out=f.on_local_limited(&p,&mut self.uplink_relay_credit)?;self.refresh(id)?;
        }else if p.initial_syn(){
            let (f,o)=ClientFlow::open_with_owner_retry_marks(&p,self.local_mtu,self.middle_mtu,self.align_plain_syn,self.h3303_retry_marks)?;
            self.insert(p.tuple,f)?;out=o;
        }else if !p.segment.has_flag(flags::RST){
            if self.parity&&self.probe_next.is_some(){crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_NO_FLOW leg=local tuple={:?} flags={} seq={} ack={}",v0=p.tuple,v1=p.segment.flags,v2=p.segment.seq,v3=p.segment.ack);}
            out.local.push(ipv4::reset_for(&p,self.local_mtu)?);
        }
        self.parse_scratch=p.segment;
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(Some(out))
    }
    pub(crate) fn local_relay_plan(&self,ip:&[u8])->Option<LocalRelayPlan>{
        if self.uplink_relay_credit.is_some(){return None}
        let (tuple,seq,len)=LocalRelayPlan::shape(ip)?;
        let id=*self.keys.get(&tuple)?;
        let (next,left)=self.flows.get(&id)?.flow.local_relay_ready_room()?;
        (seq==next&&len<=left).then_some(LocalRelayPlan{id,tuple,next,left,received:0})
    }
    // None means no flow mutation and the caller must flush and use the
    // original Local path. An Err is the original parser/receive error.
    pub(crate) fn local_relay_step(&mut self,ip:&[u8],plan:&mut LocalRelayPlan)->io::Result<Option<(ClientOutput,bool)>>{
        if self.uplink_relay_credit.is_some()||!plan.matches(ip)||self.keys.get(&plan.tuple)!=Some(&plan.id){return Ok(None)}
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Ok(None)};
        let len=p.segment.payload.len();
        if self.private_peer.from_client(&p)||p.tuple!=plan.tuple||p.segment.seq!=plan.next||
            len==0||len>plan.left||!matches!(p.segment.flags,0x10|0x18){
            self.parse_scratch=p.segment;return Ok(None)
        }
        self.local_in.add(p.segment.flags,len);
        let mut out=ClientOutput::default();
        let next=plan.next.wrapping_add(len as u32);
        let result=self.flows.get_mut(&plan.id).unwrap().flow.receive_local_ready(&p,&mut out,next,plan.received+len);
        self.parse_scratch=p.segment;
        let accepted=result?;
        if accepted{plan.next=next;plan.left-=len;plan.received+=len;}
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(Some((out,accepted)))
    }
    pub(crate) fn finish_local_relay(&mut self,plan:LocalRelayPlan)->io::Result<ClientOutput>{
        let mut out=ClientOutput::default();
        if let Some(e)=self.flows.get_mut(&plan.id){
            let result=e.flow.finish_local_ready_limited(&mut out,&mut self.uplink_relay_credit);
            self.refresh(plan.id)?;result?;
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(out)
    }
    fn middle_parsed(&mut self,p:&Packet,wire:&[u8],out:&mut ClientOutput,defer_relay:bool)->io::Result<Option<u64>>{
        if self.private_peer.to_client(p){
            out.local.push(wire.to_vec());
            return Ok(None)
        }
        self.middle_in.add(p.segment.flags,p.segment.payload.len());
        let tuple=p.tuple.reverse();
        if let Some(&id)=self.keys.get(&tuple){
            let f=&mut self.flows.get_mut(&id).unwrap().flow;
            if defer_relay{
                f.receive_middle_ready(p,out)?;
                return Ok(Some(id))
            }
            *out=f.on_middle_limited(p,&mut self.uplink_relay_credit)?;
            self.refresh(id)?;
        }else if !p.segment.has_flag(flags::RST){
            if self.parity&&self.probe_next.is_some(){crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_NO_FLOW leg=middle tuple={:?} flags={} seq={} ack={}",v0=p.tuple,v1=p.segment.flags,v2=p.segment.seq,v3=p.segment.ack);}
            out.tunnel.push(ipv4::reset_for(p,self.middle_mtu)?);
        }
        Ok(None)
    }
    pub(crate) fn middle(&mut self,ip:&[u8])->io::Result<ClientOutput>{
        if self.private_peer.to_client_fragment(ip){return Ok(ClientOutput{local:vec![ip.to_vec()],..Default::default()})}
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Err(io::ErrorKind::InvalidData.into())};
        let mut out=ClientOutput::default();
        let result=self.middle_parsed(&p,ip,&mut out,false);
        self.parse_scratch=p.segment;
        result?;
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(out)
    }
    // Observation-only conservative candidate shape. This is not a
    // packet acceptance or actual helper gate: the original parser remains
    // authoritative. An ordinary exact tuple must already belong to this owner.
    #[cfg(any(target_os="windows",test))]
    pub(crate) fn observe_known_middle_shape(&self,ip:&[u8])->bool{
        if ip.len()<40||ip[0]!=0x45||ip[9]!=6||
            usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
            u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0||
            !matches!(ip[33],0x10|0x18){return false}
        let tcp=usize::from(ip[32]>>4)*4;
        if tcp<20||20+tcp>ip.len(){return false}
        let tuple=Tuple{
            src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]])),
            dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]]))
        };
        self.keys.contains_key(&tuple.reverse())
    }
    // Existing ready FIFO only. Same-flow ordinary DATA can share a relay
    // read, like ServerFlow's socket-ready read_to. No wait for more DATA,
    // no ACK discard and no postponement across a different flow/control.
    pub(crate) fn middle_ready_run(&mut self,ready:&mut VecDeque<Vec<u8>>,limit:usize,tunnel_room:usize)
        ->(ClientOutput,usize,u64){
        fn key(ip:&[u8])->Option<[u8;12]>{
            if ip.len()<40||ip[0]!=0x45||ip[9]!=6||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0||!matches!(ip[33],0x10|0x18)||
                20+usize::from(ip[32]>>4)*4>=ip.len(){return None}
            Some(ip[12..24].try_into().unwrap())
        }
        let Some(first)=ready.front()else{return (ClientOutput::default(),0,0)};
        let group=key(first);
        if group.is_none()||limit==1||ready.get(1).and_then(|ip|key(ip))!=group{
            let ip=ready.pop_front().unwrap();
            return match self.middle(&ip){Ok(out)=>(out,1,0),Err(_)=>(ClientOutput::default(),1,1)}
        }
        let mut out=ClientOutput::default();
        let mut consumed=0;
        let mut errors=0;
        let mut flow=None;
        while consumed<limit&&out.tunnel.len()<tunnel_room&&ready.front().and_then(|ip|key(ip))==group{
            let ip=ready.pop_front().unwrap();
            consumed+=1;
            match Packet::parse_reuse(&ip,&mut self.parse_scratch){
                Ok(Some(p))=>{
                    match self.middle_parsed(&p,&ip,&mut out,true){
                        Ok(Some(id))=>flow=Some(id),
                        Ok(None)=>{},
                        Err(_)=>errors+=1,
                    }
                    self.parse_scratch=p.segment;
                }
                _=>errors+=1,
            }
        }
        if let Some(id)=flow{
            if self.flows.get_mut(&id).unwrap().flow.finish_middle_ready_limited(&mut out,&mut self.uplink_relay_credit).is_err(){errors+=1}
            if self.refresh(id).is_err(){errors+=1}
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        (out,consumed,errors)
    }
    /// Receipt for a generated inner DATA datagram at the actual TUN
    /// write attempt or original M1 slab acceptance boundary.
    pub(crate) fn admit(&mut self,local:bool,ip:&[u8],now:Instant)->io::Result<()>{
        self.admit_header(local,ip,ip.len(),now)
    }
    fn native_data(&self,local:bool,ip:&[u8],packet_len:usize)->Option<(u64,u32,u32)>{
        if !self.parity||ip.len()<40||ip[9]!=6||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
        let h=20+usize::from(ip[32]>>4)*4;
        if h>=packet_len||ip[33]&(flags::SYN|flags::FIN|flags::RST)!=0{return None}
        let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]])),dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]]))};
        let tuple=if local{tuple.reverse()}else{tuple};
        let id=*self.keys.get(&tuple)?;
        Some((id,u32::from_be_bytes(ip[24..28].try_into().unwrap()),(packet_len-h) as u32))
    }
    pub(crate) fn edt_info(&self,ip:&[u8],packet_len:usize)->Option<(u64,u32,u64,Option<Instant>)>{
        let (id,seq,len)=self.native_data(false,ip,packet_len)?;
        let (rate,tail)=self.flows.get(&id)?.flow.middle_edt_rate(seq,len)?;
        Some((id,len,rate,tail))
    }
    pub(crate) fn admit_header(&mut self,local:bool,ip:&[u8],packet_len:usize,now:Instant)->io::Result<()>{
        self.admit_header_at(local,ip,packet_len,now,None)
    }
    pub(crate) fn admit_header_at(&mut self,local:bool,ip:&[u8],packet_len:usize,now:Instant,edt:Option<Instant>)->io::Result<()>{
        let Some((id,seq,len))=self.native_data(local,ip,packet_len)else{return Ok(())};
        let e=self.flows.get_mut(&id).unwrap();let changed=e.flow.admit_at(local,seq,len,now,edt);
        if changed{self.refresh(id)?;}Ok(())
    }
    // Experiment only: sample during existing owner service turns; no extra wake/deadline.
    fn probe(&mut self,now:Instant) {
        if !self.probe_next.is_some_and(|next|now>=next){return}
        self.probe_next=Some(now+Duration::from_secs(1));
        let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_OWNER wall_ns={} role={} flows={} deadlines={} local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",v0=wall_ns,v1="client",v2=self.flows.len(),v3=self.deadlines.len(),v4=self.local_in,v5=self.local_out,v6=self.middle_in,v7=self.middle_out);
        let started=Instant::now();
        let mut sampled=0usize;
        for (&id,entry) in &self.flows {
            // This is an experiment-only sampling selector, not a packet
            // classifier or TCP owner policy. Aggregate wire counts above
            // still include every flow.
            if self.probe_port.is_some_and(|p|entry.tuple.dst.port()!=p){continue}
            sampled+=1;
            crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_FLOW wall_ns={} id={} tuple={:?} interest={} deadline_in_us={:?}",v0=wall_ns,v1=id,v2=entry.tuple,v3=0,v4=entry.deadline.map(|d|d.saturating_duration_since(now).as_micros()));
            entry.flow.probe(id,wall_ns);
        }
        crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_PROBE_COST wall_ns={} port={} sampled={} flows={} elapsed_us={}",v0=wall_ns,v1=self.probe_port.unwrap_or(0),v2=sampled,v3=self.flows.len(),v4=started.elapsed().as_micros());
    }

    // No autonomous timer, new wake, packet parse, or all-flow scan on
    // packet ingress. An opt-in cheap deadline check on existing refresh
    // or service turns ensures observation even under a full output queue.
    fn observe_uplink(&mut self,now:Instant,final_sample:bool){
        let Some(obs)=self.uplink_observe.as_mut()else{return};
        if !final_sample&&!obs.due(now){return}
        let (span,mut total)=obs.begin(now);
        for (&id,e) in &mut self.flows{
            if let Some(s)=e.flow.uplink_sample(now){
                total.add(&s,false);
                eprintln!("H3230_UPLINK_FLOW owner={} id={} retired=0 final={} {:?}",obs.id,id,final_sample as u8,s);
            }
        }
        eprintln!("H3230_UPLINK_AGG owner={} span_ms={} final={} {:?}",obs.id,span,final_sample as u8,total);
    }

    pub(crate) fn service(&mut self,now:Instant)->io::Result<ClientOutput>{
        let mut out=ClientOutput::default();
        // Snapshot real ready IDs only when the previous round is drained.
        // Snapshot order is the original earliest-deadline order; unlike a
        // fresh take(32), a flow which uses the output budget cannot restart
        // the same prefix on the next owner turn. No all-flow/per-packet scan.
        let legacy_due:Vec<_>=if self.ready_round.is_some(){Vec::new()}
            else{self.deadlines.range(..=(now,u64::MAX)).take(32).copied().collect()};
        let due=if let Some(rr)=self.ready_round.as_mut(){rr.prepare(&self.deadlines,now)}
            else{legacy_due.len()};
        let mut serviced=0usize;
        for i in 0..due{
            if serviced==32{break}
            let id=if let Some(rr)=self.ready_round.as_mut(){rr.pop().expect("ready round")}
                else{legacy_due[i].1};
            let Some(e)=self.flows.get_mut(&id)else{
                if let Some(rr)=self.ready_round.as_mut(){rr.stale+=1;}
                continue
            };
            if let Some(rr)=self.ready_round.as_mut(){
                // A normal receive/admission may have retired or moved
                // this flow's old deadline since the snapshot. Never tick
                // an invented readiness or consume any future timer.
                if e.deadline.is_none_or(|deadline|deadline>now){rr.stale+=1;continue}
                rr.serviced+=1;
            }
            serviced+=1;
            let o=e.flow.tick_limited(now,&mut self.uplink_relay_credit)?;
            let base=out.tunnel.len();out.retrans.extend(o.retrans.into_iter().map(|i|base+i));
            out.local.extend(o.local);out.tunnel.extend(o.tunnel);self.refresh(id)?;
            if self.parity&&out.tunnel.len()+out.local.len()>=64{
                if let Some(rr)=self.ready_round.as_mut(){if !rr.pending.is_empty()||rr.continuation.is_some(){rr.budget_breaks+=1;}}
                break;
            }
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        let now=Instant::now();self.probe(now);self.observe_uplink(now,false);Ok(out)
    }
}
impl Drop for ClientOwner{
    fn drop(&mut self){
        if let Some(rr)=self.ready_round.as_ref(){
            eprintln!("H3352_CLIENT_READY_RR_STOP enabled=1 rounds={} contended_rounds={} peak={} serviced={} stale={} budget_breaks={} pending={}",rr.rounds,rr.contended_rounds,rr.peak,rr.serviced,rr.stale,rr.budget_breaks,rr.pending.len());
        }else{eprintln!("H3352_CLIENT_READY_RR_STOP enabled=0 rounds=0 contended_rounds=0 peak=0 serviced=0 stale=0 budget_breaks=0 pending=0");}
        if self.uplink_observe.is_some(){self.observe_uplink(Instant::now(),true);}
        if self.probe_next.is_some(){
            let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
            for (&id,entry) in &self.flows{
                if self.probe_port.is_some_and(|p|entry.tuple.dst.port()!=p){continue}
                crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_FLOW_STOP wall_ns={} id={} leg=client-middle",v0=wall_ns,v1=id);
                entry.flow.probe(id,wall_ns);
            }
        }
        eprintln!("WBD_DUAL_TCP_WIRE role=client local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",self.local_in,self.local_out,self.middle_in,self.middle_out);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::pktkit::vtcp::ecn::IpEcn;
    #[test]
    fn h3352_client_ready_round_retains_real_due_suffix(){
        let now=Instant::now();let mut d=BTreeSet::new();
        for id in 1..=65{d.insert((now,id));}
        d.insert((now+Duration::from_millis(2),66));
        let mut rr=ClientReadyRound::default();
        assert_eq!(rr.prepare(&d,now),65);
        assert_eq!(rr.pop(),Some(1));
        // Simulate a full-output budget from the first flow which keeps
        // its immediate deadline. None of the other 64 ready IDs is lost.
        let mut seen=vec![1];
        while !rr.pending.is_empty(){
            let n=rr.prepare(&d,now);
            for _ in 0..n{seen.push(rr.pop().unwrap());}
        }
        assert_eq!(seen,(1..=65).collect::<Vec<_>>());
        assert_eq!((rr.rounds,rr.contended_rounds,rr.peak),(1,1,65));
        assert_eq!(rr.prepare(&d,now+Duration::from_millis(2)),66);
        assert_eq!(rr.pending.back(),Some(&66));
        let mut many=BTreeSet::new();for id in 1..=520{many.insert((now,id));}
        let mut bounded=ClientReadyRound::default();let mut ids=Vec::new();
        loop{
            bounded.prepare(&many,now);
            while let Some(id)=bounded.pop(){ids.push(id);}
            if bounded.continuation.is_none(){break}
        }
        assert_eq!(ids,(1..=520).collect::<Vec<_>>());
        assert_eq!((bounded.rounds,bounded.peak),(1,256));
        assert!(h3352_client_ready_rr_requested(None));
        assert!(h3352_client_ready_rr_requested(Some(std::ffi::OsStr::new("1"))));
        assert!(!h3352_client_ready_rr_requested(Some(std::ffi::OsStr::new("0"))));
    }
    #[test]
    fn h3230_retired_delta_once_and_live_gauges(){
        let t=Instant::now();let mut o=UplinkOwnerObserve::new(t);
        assert!(!o.due(t));assert!(o.due(t+Duration::from_secs(1)));
        let s=UplinkSample{acked_delta:7,relay_delta:11,local_backlog:77,backlog_longest_ms:99,..Default::default()};
        o.retired.add(&s,true);
        let (_,mut total)=o.begin(t+Duration::from_secs(1));
        assert_eq!((total.acked_delta,total.relay_delta,total.retired,total.local_backlog),(7,11,1,0));
        total.add(&s,false);
        assert_eq!((total.acked_delta,total.relay_delta,total.live,total.local_backlog,total.backlog_longest_ms),(14,22,1,77,99));
        let (_,next)=o.begin(t+Duration::from_secs(2));
        assert_eq!((next.acked_delta,next.relay_delta,next.retired),(0,0,0));
    }
    #[test]
    fn h3230_disabled_path_has_no_flow_observation(){
        let mut owner=ClientOwner::new(1300,1300);owner.uplink_observe=None;
        let tuple=Tuple{src:"10.66.0.2:40001".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
        let syn=Segment{src_port:40001,dst_port:443,seq:17,flags:flags::SYN,..Default::default()};
        let p=ipv4::encode(tuple,syn.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        let out=owner.local(&p).unwrap().unwrap();assert_eq!((out.local.len(),out.tunnel.len()),(1,1));
        assert!(owner.flows.get_mut(&1).unwrap().flow.uplink_sample(Instant::now()).is_none());
        owner.observe_uplink(Instant::now(),true);assert!(owner.uplink_observe.is_none());
    }
    #[test]
    fn h3230_real_owner_relay_counts_accepted_credit_not_ingress(){
        use super::super::pktkit::vtcp::{Conn,ConnConfig};
        let tuple=Tuple{src:"10.66.0.2:40002".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
        let mut owner=ClientOwner::new(1300,1300);
        owner.uplink_observe=Some(UplinkOwnerObserve::new(Instant::now()));
        let peer=|t:Tuple|Conn::new(ConnConfig{local_port:t.src.port(),remote_port:t.dst.port(),mss:1200,pacing:false,nodelay:true,..ConnConfig::default()});
        let mut app=peer(tuple);let mut middle=peer(tuple.reverse());
        let encode=|t,p|ipv4::encode(t,p,IpEcn::NOT_ECT,1300).unwrap();
        let opened=owner.local(&encode(tuple,app.connect().remove(0))).unwrap().unwrap();
        for p in opened.local{
            for ack in app.handle_segment(&Packet::parse(&p).unwrap().unwrap().segment){
                owner.local(&encode(tuple,ack)).unwrap();
            }
        }
        let syn=Packet::parse(&opened.tunnel[0]).unwrap().unwrap();
        for p in middle.accept_syn(&syn.segment){
            let o=owner.middle(&encode(tuple.reverse(),p)).unwrap();
            for p in o.tunnel{middle.handle_segment(&Packet::parse(&p).unwrap().unwrap().segment);}
        }
        assert!(app.is_established()&&middle.is_established());
        owner.set_uplink_relay_credit(Some(2000));
        let bytes=vec![0x59;3600];
        let (accepted,segments)=app.write(&bytes);
        assert_eq!(accepted,bytes.len());
        for p in segments{owner.local(&encode(tuple,p)).unwrap();}
        let now=Instant::now();
        let e=owner.flows.get_mut(&1).unwrap();
        let s=e.flow.uplink_sample(now).unwrap();
        assert_eq!(s.relay_delta,2000);
        assert_eq!(s.local_backlog,1600);
        assert_eq!(s.acked_delta,0);
        let next=e.flow.uplink_sample(now).unwrap();
        assert_eq!(next.relay_delta,0);assert_eq!(next.local_backlog,1600);
        assert_eq!(owner.uplink_relay_credit(),Some(0));
    }
    #[test]
    fn ready_middle_run_delivers_same_flow_without_consuming_following_control(){
        use super::super::pktkit::vtcp::{Conn,ConnConfig};
        let tuple=Tuple{src:"10.66.0.2:40002".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
        let mut owner=ClientOwner::new(1300,1300);
        let peer=|t:Tuple|Conn::new(ConnConfig{local_port:t.src.port(),remote_port:t.dst.port(),mss:1200,pacing:false,nodelay:true,..ConnConfig::default()});
        let mut app=peer(tuple);
        let mut middle=peer(tuple.reverse());
        let encode=|t,p|ipv4::encode(t,p,IpEcn::NOT_ECT,1300).unwrap();
        let syn=app.connect().remove(0);
        let opened=owner.local(&encode(tuple,syn)).unwrap().unwrap();
        for p in opened.local{
            for ack in app.handle_segment(&Packet::parse(&p).unwrap().unwrap().segment){
                owner.local(&encode(tuple,ack)).unwrap();
            }
        }
        let syn=Packet::parse(&opened.tunnel[0]).unwrap().unwrap();
        let reply=middle.accept_syn(&syn.segment);
        let control=encode(tuple.reverse(),reply[0].clone());
        for p in reply{
            let o=owner.middle(&encode(tuple.reverse(),p)).unwrap();
            for p in o.tunnel{middle.handle_segment(&Packet::parse(&p).unwrap().unwrap().segment);}
        }
        assert!(app.is_established()&&middle.is_established());
        let bytes=vec![0x59;3600];
        let (accepted,segments)=middle.write(&bytes);
        assert_eq!(accepted,bytes.len());
        assert!(segments.len()>1);
        let n=segments.len();
        let mut ready:VecDeque<_>=segments.into_iter().map(|p|encode(tuple.reverse(),p)).collect();
        assert!(ready.iter().all(|p|owner.observe_known_middle_shape(p)));
        assert!(!owner.observe_known_middle_shape(&control));
        assert!(!owner.observe_known_middle_shape(&[]));
        ready.push_back(control.clone());
        let (out,consumed,errors)=owner.middle_ready_run(&mut ready,32,16);
        assert_eq!((consumed,errors),(n,0));
        assert_eq!(ready.front(),Some(&control));
        assert_eq!(ready.len(),1);
        let delivered:Vec<_>=out.local.iter().flat_map(|p|Packet::parse(p).unwrap().unwrap().segment.payload).collect();
        assert_eq!(delivered,bytes);
    }
    #[test]
    fn h3239_contiguous_ready_relay_payload_ack_gate_and_control(){
        use super::super::pktkit::vtcp::{Conn,ConnConfig};
        let tuple=Tuple{src:"10.66.0.2:40002".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
        let mut owner=ClientOwner::new(1300,1300);
        owner.uplink_observe=Some(UplinkOwnerObserve::new(Instant::now()));
        let peer=|t:Tuple|Conn::new(ConnConfig{local_port:t.src.port(),remote_port:t.dst.port(),mss:1200,pacing:false,nodelay:true,..ConnConfig::default()});
        let mut app=peer(tuple);let mut middle=peer(tuple.reverse());
        let encode=|t,p|ipv4::encode(t,p,IpEcn::NOT_ECT,1300).unwrap();
        let syn=encode(tuple,app.connect().remove(0));
        assert!(owner.local_relay_plan(&syn).is_none());
        let opened=owner.local(&syn).unwrap().unwrap();
        for p in opened.local{
            for ack in app.handle_segment(&Packet::parse(&p).unwrap().unwrap().segment){
                let ack=encode(tuple,ack);assert!(owner.local_relay_plan(&ack).is_none());
                owner.local(&ack).unwrap();
            }
        }
        let syn=Packet::parse(&opened.tunnel[0]).unwrap().unwrap();
        for p in middle.accept_syn(&syn.segment){
            let o=owner.middle(&encode(tuple.reverse(),p)).unwrap();
            for p in o.tunnel{middle.handle_segment(&Packet::parse(&p).unwrap().unwrap().segment);}
        }
        assert!(app.is_established()&&middle.is_established());
        let bytes:Vec<u8>=(0..3600).map(|i|(i%251) as u8).collect();
        let (accepted,segments)=app.write(&bytes);assert_eq!(accepted,bytes.len());assert!((2..=4).contains(&segments.len()));
        let wire:Vec<_>=segments.into_iter().map(|p|encode(tuple,p)).collect();
        assert!(owner.local_relay_plan(&wire[1]).is_none()); // OOO not a prefix
        owner.set_uplink_relay_credit(Some(1));assert!(owner.local_relay_plan(&wire[0]).is_none());owner.set_uplink_relay_credit(None);
        let mut plan=owner.local_relay_plan(&wire[0]).unwrap();
        let initial=plan.next;
        let mut acks=0;let mut seen=0;
        for ip in &wire{
            let packet=Packet::parse(ip).unwrap().unwrap();seen+=packet.segment.payload.len();
            assert!(plan.matches(ip));
            let (out,accepted)=owner.local_relay_step(ip,&mut plan).unwrap().unwrap();
            assert!(accepted);assert!(out.tunnel.is_empty());assert!(!plan.matches(ip)); // duplicate
            for p in out.local{
                let pkt=Packet::parse(&p).unwrap().unwrap();
                if pkt.segment.has_flag(flags::ACK){acks+=1;assert!(pkt.segment.ack.wrapping_sub(initial)<=seen as u32);}
                app.handle_segment(&pkt.segment);
            }
        }
        assert_eq!(plan.received(),bytes.len());assert!(acks>0);
        let before=owner.flows.get_mut(&plan.id).unwrap().flow.uplink_sample(Instant::now()).unwrap();
        assert_eq!(before.relay_delta,0);assert_eq!(before.local_backlog,bytes.len());
        let out=owner.finish_local_relay(plan).unwrap();
        let actual:Vec<_>=out.tunnel.iter().flat_map(|p|Packet::parse(p).unwrap().unwrap().segment.payload).collect();
        assert!(!actual.is_empty());assert_eq!(actual,bytes[..actual.len()]);
        let after=owner.flows.get_mut(&1).unwrap().flow.uplink_sample(Instant::now()).unwrap();
        assert_eq!(after.relay_delta,bytes.len() as u64);assert_eq!(after.local_backlog,0);
        let fin=encode(tuple,Segment{src_port:40002,dst_port:443,flags:flags::FIN|flags::ACK,..Default::default()}.marshal());
        assert!(owner.local_relay_plan(&fin).is_none());
        assert!(owner.uplink_relay_credit().is_none());
    }
    #[test]
    fn common_client_splits_syn_and_owns_both_sequence_spaces(){
        let mut owner=ClientOwner::new(1300,1300);
        let tuple=Tuple{src:"10.66.0.2:40001".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
        let syn=Segment{src_port:40001,dst_port:443,seq:17,flags:flags::SYN,..Default::default()};
        let p=ipv4::encode(tuple,syn.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        let out=owner.local(&p).unwrap().unwrap();
        assert_eq!(out.local.len(),1);assert_eq!(out.tunnel.len(),1);
        let a=Packet::parse(&out.local[0]).unwrap().unwrap();
        let b=Packet::parse(&out.tunnel[0]).unwrap().unwrap();
        assert_eq!(a.tuple,tuple.reverse());assert_eq!(b.tuple,tuple);
        assert_eq!(a.segment.flags&(flags::SYN|flags::ACK),flags::SYN|flags::ACK);
        assert_eq!(b.segment.flags&(flags::SYN|flags::ACK),flags::SYN);
        assert_eq!(owner.flows.len(),1);
        assert!(owner.next_deadline().is_some());
    }
}
