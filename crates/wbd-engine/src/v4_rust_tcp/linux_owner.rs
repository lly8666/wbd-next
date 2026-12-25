//! Linux Normal business TCP owned by the existing native TX thread.
use std::{collections::{BTreeSet,HashMap},io,os::fd::{AsRawFd,FromRawFd,OwnedFd,RawFd},
    sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};
use super::{flow::{ClientOutput,ServerFlow},ipv4::{self,Packet,Tuple}};
use super::pktkit::vtcp::{flags,Segment};
use std::net::{Ipv4Addr,SocketAddrV4};

const IN:u32=1; const OUT:u32=4; const ERR:u32=8; const HUP:u32=16; const RDHUP:u32=0x2000;
const CE:i32=0x80000; const NB:i32=0x800;
#[cfg_attr(target_arch="x86_64",repr(C,packed))]
#[cfg_attr(not(target_arch="x86_64"),repr(C))]
#[derive(Clone,Copy)]
struct Event{events:u32,token:u64}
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
// A failed refresh leaves the failed ID and untouched suffix in their
// original order, so an exceptional handoff/Stop cannot silently discard them.
fn flush_dirty_ids(ids:&mut Vec<u64>,mut apply:impl FnMut(u64)->io::Result<()>)->io::Result<()>{
    for i in 0..ids.len(){
        if let Err(e)=apply(ids[i]){ids.drain(..i);return Err(e)}
    }
    ids.clear();Ok(())
}
struct Entry{flow:ServerFlow,tuple:Tuple,deadline:Option<Instant>,interest:u32}
impl Entry{
    fn deadline(&self)->Option<Instant>{self.flow.next_deadline()}
    fn finished(&self)->bool{self.flow.finished()}
}
use super::{client_owner::{ClientOwner,TcpWireCount},private_peer::PrivatePeerTcp};
pub(crate) struct Owner{
    client:Option<ClientOwner>,middle_mtu:u16,private_peer:PrivatePeerTcp,
    ep:OwnedFd,wake:Arc<Wake>,next_id:u64,
    keys:HashMap<Tuple,u64>,flows:HashMap<u64,Entry>,
    deadlines:BTreeSet<(Instant,u64)>,scratch:Vec<u8>,
    local_in:TcpWireCount,local_out:TcpWireCount,middle_in:TcpWireCount,middle_out:TcpWireCount,
    probe_next:Option<Instant>,
    parity:bool,parse_scratch:Segment,
    // One current ready flow; reconcile before M4/service, not per input.
    pending_refresh:Option<u64>,
    // Optional H3165: retain dirty flow IDs only until the existing turn boundary.
    batch_refresh:Option<Vec<u64>>,pressure_budget:bool,ingress_debt:bool,owner_diag:bool,origin_readgate:bool,origin_pending:usize,
    readgate_turns:u64,readgate_limited:u64,
    refresh_calls:u64,batch_turns:u64,batch_ids:u64,batch_peak:usize,budget_turns:u64,budget_early:u64,
}
impl Owner{
    pub(crate) fn new(server:bool,local_mtu:u16,middle_mtu:u16,wake:Arc<Wake>)->io::Result<Self>{
        let ep=owned(unsafe{epoll_create1(CE)})?;
        change(ep.as_raw_fd(),1,wake.fd.as_raw_fd(),0,IN)?;
        let trial=if server{std::env::var("WBD_H3165_OWNER_MODE").unwrap_or_default()}else{String::new()};
        let batch_refresh=matches!(trial.as_str(),"refresh"|"combined").then(||Vec::with_capacity(32));
        let pressure_budget=matches!(trial.as_str(),"budget"|"combined");
        let origin_readgate=matches!(trial.as_str(),"readgate"|"combined");
        let owner_diag=server&&(!trial.is_empty()||std::env::var_os("WBD_H3165_QUEUE_DIAG").as_deref()==Some(std::ffi::OsStr::new("1")));
        Ok(Self{client:(!server).then(||ClientOwner::new(local_mtu,middle_mtu)),middle_mtu,private_peer:PrivatePeerTcp::default(),ep,wake,next_id:1,keys:HashMap::new(),
            flows:HashMap::new(),deadlines:BTreeSet::new(),scratch:vec![0;65536],
            local_in:Default::default(),local_out:Default::default(),middle_in:Default::default(),middle_out:Default::default(),
            probe_next:std::env::var_os("WBD_M0_ACK_PROBE").map(|_|Instant::now()),
            parity:std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()!=Some(std::ffi::OsStr::new("0")),parse_scratch:Segment::default(),pending_refresh:None,batch_refresh,pressure_budget,ingress_debt:false,owner_diag,
            refresh_calls:0,batch_turns:0,batch_ids:0,batch_peak:0,budget_turns:0,budget_early:0,
            origin_readgate,origin_pending:0,readgate_turns:0,readgate_limited:0})
    }
    pub(crate) fn bind_private_peer(&mut self,authenticated_lease:[u8;4]){
        let policy=PrivatePeerTcp::configured(authenticated_lease);
        if let Some(client)=self.client.as_mut(){client.set_private_peer(policy);}
        else{self.private_peer=policy;}
    }
    // Refresh only when the logical owner moves to a published carrier;
    // existing TCP sockets, their negotiated MSS, and queued data are intact.
    pub(crate) fn set_new_flow_mtu(&mut self,mtu:u16)->Option<u16>{
        if self.middle_mtu==mtu{return None}
        let previous=std::mem::replace(&mut self.middle_mtu,mtu);
        if let Some(client)=self.client.as_mut(){client.set_new_flow_mtu(mtu,mtu);}
        Some(previous)
    }
    fn insert(&mut self,tuple:Tuple,flow:ServerFlow)->io::Result<()>{
        let id=self.next_id;self.next_id+=1;
        self.keys.insert(tuple,id);
        self.flows.insert(id,Entry{flow,tuple,deadline:None,interest:0});
        self.refresh(id)
    }
    fn refresh(&mut self,id:u64)->io::Result<()>{
        if self.pending_refresh==Some(id){self.pending_refresh=None;}
        if let Some(batch)=self.batch_refresh.as_mut(){if !batch.is_empty(){batch.retain(|&v|v!=id);}}
        if self.owner_diag{self.refresh_calls+=1;}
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
            self.keys.remove(&e.tuple);self.flows.remove(&id);return Ok(())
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
    /// Returns None for non-TCP or for server's normal TUN output.
    pub(crate) fn local(&mut self,ip:&[u8])->io::Result<Option<ClientOutput>>{
        match self.client.as_mut(){Some(c)=>c.local(ip),None=>Ok(None)}
    }
    /// Caller is the same generation's post-authentication LINK path.
    pub(crate) fn middle(&mut self,ip:&[u8])->io::Result<ClientOutput>{
        if let Some(c)=self.client.as_mut(){return c.middle(ip)}
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Err(io::ErrorKind::InvalidData.into())};
        if self.private_peer.from_client(&p){
            self.parse_scratch=p.segment;
            return Ok(ClientOutput{local:vec![ip.to_vec()],tunnel:Vec::new()})
        }
        self.middle_in.add(p.segment.flags,p.segment.payload.len());
        let mut out=ClientOutput::default();
        let tuple=p.tuple;
        let current=self.keys.get(&tuple).copied();
        if (self.batch_refresh.is_none()&&self.pending_refresh!=current)||(self.batch_refresh.is_some()&&current.is_none()){self.finish_middle_turn()?;}
        if let Some(id)=current{
            let e=self.flows.get_mut(&id).unwrap();
            out.tunnel=e.flow.on_packet(&p)?;
            // Retire closed flows immediately; ordinary same-flow inputs
            // need only one OS readiness/deadline reconciliation per turn.
            if e.finished(){self.refresh(id)?;}
            else if let Some(batch)=self.batch_refresh.as_mut(){
                if batch.last().copied()!=Some(id)&&!batch.contains(&id){batch.push(id);}
            }else{self.pending_refresh=Some(id);}
        }else if p.initial_syn(){
            match ServerFlow::open(&p,self.middle_mtu){
                Ok((f,packets))=>{self.insert(tuple,f)?;out.tunnel=packets;}
                Err(_)=>out.tunnel.push(ipv4::reset_for(&p,self.middle_mtu)?),
            }
        }else if !p.segment.has_flag(flags::RST){
            if self.parity{eprintln!("WBD_M0_TCP_RESET_NO_FLOW leg=middle tuple={:?} flags={} seq={} ack={}",p.tuple,p.segment.flags,p.segment.seq,p.segment.ack);}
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
        if !self.parity||ip.len()<40{return None}
        let h=20+usize::from(ip[32]>>4)*4;
        if h>=packet_len||ip[33]&(flags::SYN|flags::FIN|flags::RST)!=0{return None}
        let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]])),dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]]))};
        let tuple=tuple.reverse();
        let id=*self.keys.get(&tuple)?;
        Some((id,u32::from_be_bytes(ip[24..28].try_into().unwrap()),(packet_len-h) as u32))
    }
    pub(crate) fn edt_info(&self,ip:&[u8],packet_len:usize)->Option<(u64,u32,u64,Option<Instant>)>{
        if let Some(c)=self.client.as_ref(){return c.edt_info(ip,packet_len)}
        let (id,seq,len)=self.native_data(false,ip,packet_len)?;
        let (rate,tail)=self.flows.get(&id)?.flow.middle_edt_rate(seq,len)?;
        Some((id,len,rate,tail))
    }
    pub(crate) fn admit_header(&mut self,local:bool,ip:&[u8],packet_len:usize,now:Instant)->io::Result<()>{
        self.admit_header_at(local,ip,packet_len,now,None)
    }
    pub(crate) fn admit_header_at(&mut self,local:bool,ip:&[u8],packet_len:usize,now:Instant,edt:Option<Instant>)->io::Result<()>{
        if let Some(c)=self.client.as_mut(){return c.admit_header_at(local,ip,packet_len,now,edt)}
        let Some((id,seq,len))=self.native_data(local,ip,packet_len)else{return Ok(())};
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
        if let Some(batch)=self.batch_refresh.as_mut(){
            if batch.is_empty(){return Ok(())}
            let mut ids=std::mem::take(batch);
            self.batch_turns+=1;self.batch_ids+=ids.len() as u64;self.batch_peak=self.batch_peak.max(ids.len());
            let result=flush_dirty_ids(&mut ids,|id|self.refresh(id));
            *self.batch_refresh.as_mut().unwrap()=ids;
            return result
        }
        if let Some(id)=self.pending_refresh{self.refresh(id)?;}Ok(())
    }
    // Only affects the soft number of existing ready events gathered by
    // one server service call. Per-flow grants and due-timer service remain.
    pub(crate) fn set_ingress_debt(&mut self,debt:bool){self.ingress_debt=debt;}
    fn ready_limit(&self)->usize{if self.pressure_budget&&self.ingress_debt&&self.flows.len()>1{32}else{64}}
    pub(crate) fn set_origin_pending(&mut self,frames:usize){self.origin_pending=frames;}
    fn origin_gate_active(&self)->bool{self.origin_readgate&&self.ingress_debt&&self.origin_pending>=32&&self.flows.len()>1}
    pub(crate) fn has_service_work(&self)->bool{
        self.client.as_ref().map_or(!self.flows.is_empty(),|c|c.next_deadline().is_some())
    }
    /// Real readiness or earliest TCP/outer deadline. No per-flow scan.
    /// A zero duration services only already-ready work.
    pub(crate) fn service(&mut self,wait:Duration)->io::Result<ClientOutput>{
        self.service_with_input(wait,None)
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
        let mut out=ClientOutput::default();
        let ready_limit=self.ready_limit();
        if ready_limit<64{self.budget_turns+=1;}
        let origin_gate=self.origin_gate_active();
        if origin_gate{self.readgate_turns+=1;}
        let mut events=[Event{events:0,token:0};32];
        let n=unsafe{epoll_wait(self.ep.as_raw_fd(),events.as_mut_ptr(),32,0)};
        if n<0{
            let e=io::Error::last_os_error();if e.kind()!=io::ErrorKind::Interrupted{return Err(e)}
        }
        for ev in events.iter().take(n.max(0) as usize){
            let id=ev.token;let bits=ev.events;
            if id==0{self.wake.clear();continue}
            let Some(e)=self.flows.get_mut(&id)else{continue};
            let f=&mut e.flow;
            // Existing generated data already occupies one actual carrier-sized
            // batch. While shared ingress is in debt, reduce only new ordinary
            // established origin reads to one quarter of the existing byte
            // turn, never zero. All event bits/lifecycle and writes remain.
            let limited=origin_gate&&bits&IN!=0&&bits&(RDHUP|HUP|ERR)==0&&f.origin_read_deferrable();
            if limited{self.readgate_limited+=1;}
            let readable=bits&(IN|RDHUP|HUP|ERR)!=0;
            let writable=bits&(OUT|HUP|ERR)!=0;
            let error_ready=bits&(ERR|HUP)!=0;
            if limited{
                out.tunnel.extend(f.on_socket_ready_read_budget(readable,writable,error_ready,&mut self.scratch,16*1024)?);
            }else{
                out.tunnel.extend(f.on_socket_ready(readable,writable,error_ready,&mut self.scratch)?);
            }
            self.refresh(id)?;
            if self.parity&&out.tunnel.len()+out.local.len()>=ready_limit{
                if ready_limit<64&&out.tunnel.len()+out.local.len()<64{self.budget_early+=1;}
                break;
            }
        }
        if !timers{
            self.local_out.output(&out.local); self.middle_out.output(&out.tunnel);
            return Ok(out)
        }
        let now=Instant::now();
        if let Some(c)=self.client.as_mut(){return c.service(now)}
        // Each due connection at most once this turn; the next deadline
        // may legitimately be immediately ready and is served next turn.
        let due:Vec<_>=self.deadlines.range(..=(now,u64::MAX)).take(32).copied().collect();
        for (_,id) in due{
            let Some(e)=self.flows.get_mut(&id)else{continue};
            out.tunnel.extend(e.flow.tick(now)?);
            self.refresh(id)?;
            // The existing due-timer gather threshold is unchanged.
            if self.parity&&out.tunnel.len()+out.local.len()>=64{break;}
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        self.probe(Instant::now());
        Ok(out)
    }
}
impl Drop for Owner{
    fn drop(&mut self){
        if self.client.is_some(){return}
        if self.owner_diag{eprintln!("H3165_OWNER refresh_calls={} batch_turns={} batch_ids={} batch_peak={} budget_turns={} budget_early={} readgate_turns={} readgate_limited={}",self.refresh_calls,self.batch_turns,self.batch_ids,self.batch_peak,self.budget_turns,self.budget_early,self.readgate_turns,self.readgate_limited);}
        if self.probe_next.is_some(){
            let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
            for (&id,entry) in &self.flows{
                {let f=&entry.flow;
                    eprintln!("WBD_M0_TCP_FLOW_STOP wall_ns={} id={} leg=server-middle",wall_ns,id);
                    f.probe(id,wall_ns);
                }
            }
        }
        eprintln!("WBD_DUAL_TCP_WIRE role={} local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",
            "server",self.local_in,self.local_out,self.middle_in,self.middle_out);
    }
}

#[cfg(test)]
mod ready_refresh_tests{
    use super::*;
    use super::super::pktkit::vtcp::ecn::IpEcn;
    #[test]
    fn h3166_dirty_refresh_failure_preserves_suffix(){
        let mut ids=vec![1,2,3];let mut attempted=Vec::new();
        assert!(flush_dirty_ids(&mut ids,|id|{attempted.push(id);if id==2{Err(io::ErrorKind::Other.into())}else{Ok(())}}).is_err());
        assert_eq!(attempted,vec![1,2]);assert_eq!(ids,vec![2,3]);
        flush_dirty_ids(&mut ids,|id|{attempted.push(id);Ok(())}).unwrap();
        assert_eq!(attempted,vec![1,2,2,3]);assert!(ids.is_empty());
    }
    #[test]
    fn h3165_multi_flow_dirty_refresh_at_existing_boundary(){
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let std::net::SocketAddr::V4(dst)=listener.local_addr().unwrap() else{panic!()};
        let mut owner=Owner::new(true,1389,1389,Wake::new().unwrap()).unwrap();
        owner.batch_refresh=Some(Vec::with_capacity(32));owner.pressure_budget=true;
        let syn=|port:u16|{
            let tuple=Tuple{src:SocketAddrV4::new(Ipv4Addr::new(10,66,0,2),port),dst};
            ipv4::encode(tuple,Segment{src_port:port,dst_port:dst.port(),seq:100,flags:flags::SYN,..Segment::default()}.marshal(),IpEcn::NOT_ECT,1389).unwrap()
        };
        let a=syn(5402);let b=syn(5403);
        owner.middle(&a).unwrap();owner.middle(&b).unwrap();
        owner.middle(&a).unwrap();owner.middle(&b).unwrap();owner.middle(&a).unwrap();
        assert_eq!(owner.batch_refresh.as_deref(),Some(&[1,2][..]));
        owner.finish_middle_turn().unwrap();
        assert!(owner.batch_refresh.as_ref().unwrap().is_empty());
        assert_eq!(owner.batch_ids,2);assert_eq!(owner.batch_peak,2);
        for id in [1,2]{assert_eq!(owner.flows[&id].deadline,owner.flows[&id].flow.next_deadline());}
        assert_eq!(owner.ready_limit(),64);owner.set_ingress_debt(true);assert_eq!(owner.ready_limit(),32);
        owner.origin_readgate=true;owner.set_origin_pending(31);assert!(!owner.origin_gate_active());
        owner.set_origin_pending(32);assert!(owner.origin_gate_active());
        owner.set_ingress_debt(false);assert_eq!(owner.ready_limit(),64);assert!(!owner.origin_gate_active());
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
