//! Shared native client flow owner. Linux and Windows drive the same
//! TCP endpoints, ready deadlines, real admission receipts and wire counters.
use std::{collections::{BTreeSet,HashMap},io,net::{Ipv4Addr,SocketAddrV4},time::{Duration,Instant}};
use super::{flow::{ClientFlow,ClientOutput},ipv4::{self,Packet,Tuple},pktkit::vtcp::{flags,Segment}};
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

struct Entry{flow:ClientFlow,tuple:Tuple,deadline:Option<Instant>}
pub(crate) struct ClientOwner{
    local_mtu:u16,middle_mtu:u16,next_id:u64,
    keys:HashMap<Tuple,u64>,flows:HashMap<u64,Entry>,
    deadlines:BTreeSet<(Instant,u64)>,parse_scratch:Segment,
    pending_refresh:Option<u64>,
    local_in:TcpWireCount,local_out:TcpWireCount,middle_in:TcpWireCount,middle_out:TcpWireCount,
    probe_next:Option<Instant>,probe_port:Option<u16>,parity:bool,
}
impl ClientOwner{
    pub(crate) fn new(local_mtu:u16,middle_mtu:u16)->Self{
        Self{local_mtu,middle_mtu,next_id:1,keys:HashMap::new(),flows:HashMap::new(),
            deadlines:BTreeSet::new(),parse_scratch:Segment::default(),pending_refresh:None,
            local_in:Default::default(),local_out:Default::default(),middle_in:Default::default(),middle_out:Default::default(),
            probe_next:std::env::var_os("WBD_M0_ACK_PROBE").map(|_|Instant::now()),
            probe_port:std::env::var("WBD_M0_ACK_PROBE_PORT").ok().and_then(|s|s.parse().ok()),
            parity:std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()!=Some(std::ffi::OsStr::new("0"))}
    }
    fn insert(&mut self,tuple:Tuple,flow:ClientFlow)->io::Result<()>{
        let id=self.next_id;self.next_id+=1;
        self.keys.insert(tuple,id);
        self.flows.insert(id,Entry{flow,tuple,deadline:None});
        self.refresh(id)
    }
    fn refresh(&mut self,id:u64)->io::Result<()>{
        if self.pending_refresh==Some(id){self.pending_refresh=None;}
        let e=self.flows.get_mut(&id).unwrap();
        if e.flow.finished(){
            if let Some(d)=e.deadline.take(){self.deadlines.remove(&(d,id));}
            self.keys.remove(&e.tuple);self.flows.remove(&id);return Ok(())
        }
        let next=e.flow.next_deadline();if next!=e.deadline{
            if let Some(d)=e.deadline.take(){self.deadlines.remove(&(d,id));}
            if let Some(d)=next{self.deadlines.insert((d,id));}e.deadline=next;
        }
        Ok(())
    }
    pub(crate) fn next_deadline(&self)->Option<Instant>{self.deadlines.first().map(|(d,_)|*d)}
    pub(crate) fn finish_input_turn(&mut self)->io::Result<()>{
        if let Some(id)=self.pending_refresh{self.refresh(id)?;}Ok(())
    }
    fn refresh_after_input(&mut self,id:u64)->io::Result<()>{
        if self.flows[&id].flow.finished(){self.refresh(id)}else{self.pending_refresh=Some(id);Ok(())}
    }
    // The single-packet caller keeps its original immediate deadline contract.
    pub(crate) fn local(&mut self,ip:&[u8])->io::Result<Option<ClientOutput>>{
        let out=self.local_turn(ip);self.finish_input_turn()?;out
    }
    // Already-ready native input turn: reconcile only at a real flow or
    // turn boundary, as in the existing Linux server owner. No packet hold.
    pub(crate) fn local_turn(&mut self,ip:&[u8])->io::Result<Option<ClientOutput>>{
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Ok(None)};
        self.local_in.add(p.segment.flags,p.segment.payload.len());
        let mut out=ClientOutput::default();
        let current=self.keys.get(&p.tuple).copied();
        if self.pending_refresh!=current{self.finish_input_turn()?;}
        if let Some(id)=current{
            let f=&mut self.flows.get_mut(&id).unwrap().flow;
            out=f.on_local(&p)?;self.refresh_after_input(id)?;
        }else if p.initial_syn(){
            let (f,o)=ClientFlow::open(&p,self.local_mtu,self.middle_mtu)?;
            self.insert(p.tuple,f)?;out=o;
        }else if !p.segment.has_flag(flags::RST){
            if self.parity{crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_NO_FLOW leg=local tuple={:?} flags={} seq={} ack={}",v0=p.tuple,v1=p.segment.flags,v2=p.segment.seq,v3=p.segment.ack);}
            out.local.push(ipv4::reset_for(&p,self.local_mtu)?);
        }
        self.parse_scratch=p.segment;
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(Some(out))
    }
    pub(crate) fn middle(&mut self,ip:&[u8])->io::Result<ClientOutput>{
        let out=self.middle_turn(ip);self.finish_input_turn()?;out
    }
    pub(crate) fn middle_turn(&mut self,ip:&[u8])->io::Result<ClientOutput>{
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Err(io::ErrorKind::InvalidData.into())};
        self.middle_in.add(p.segment.flags,p.segment.payload.len());
        let mut out=ClientOutput::default();
        let tuple=p.tuple.reverse();
        let current=self.keys.get(&tuple).copied();
        if self.pending_refresh!=current{self.finish_input_turn()?;}
        if let Some(id)=current{
            out=self.flows.get_mut(&id).unwrap().flow.on_middle(&p)?;
            self.refresh_after_input(id)?;
        }else if !p.segment.has_flag(flags::RST){
            if self.parity{crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_NO_FLOW leg=middle tuple={:?} flags={} seq={} ack={}",v0=p.tuple,v1=p.segment.flags,v2=p.segment.seq,v3=p.segment.ack);}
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
    fn native_data(&self,local:bool,ip:&[u8],packet_len:usize)->Option<(u64,u32,u32)>{
        if !self.parity||ip.len()<40||ip[9]!=6{return None}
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

    pub(crate) fn service(&mut self,now:Instant)->io::Result<ClientOutput>{
        self.finish_input_turn()?;
        let mut out=ClientOutput::default();
        let due:Vec<_>=self.deadlines.range(..=(now,u64::MAX)).take(32).copied().collect();
        for (_,id) in due{
            let Some(e)=self.flows.get_mut(&id)else{continue};
            let o=e.flow.tick(now)?;out.local.extend(o.local);out.tunnel.extend(o.tunnel);self.refresh(id)?;
            if self.parity&&out.tunnel.len()+out.local.len()>=64{break;}
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        self.probe(Instant::now());Ok(out)
    }
}
impl Drop for ClientOwner{
    fn drop(&mut self){
        eprintln!("WBD_DUAL_TCP_WIRE role=client local_in={:?} local_out={:?} middle_in={:?} middle_out={:?}",self.local_in,self.local_out,self.middle_in,self.middle_out);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::pktkit::vtcp::ecn::IpEcn;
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
    #[test]
    fn ready_same_flow_reconciles_at_turn_end(){
        let mut owner=ClientOwner::new(1300,1300);
        let tuple=Tuple{src:"10.66.0.2:40001".parse().unwrap(),dst:"192.0.2.1:443".parse().unwrap()};
        let wire=|seq,ack,flags|ipv4::encode(tuple,Segment{src_port:40001,dst_port:443,seq,ack,flags,window:65535,..Default::default()}.marshal(),IpEcn::NOT_ECT,1300).unwrap();
        let out=owner.local_turn(&wire(17,0,flags::SYN)).unwrap().unwrap();
        let ack=Packet::parse(&out.local[0]).unwrap().unwrap().segment.seq.wrapping_add(1);
        owner.local_turn(&wire(18,ack,flags::ACK)).unwrap();
        owner.local_turn(&wire(18,ack,flags::ACK)).unwrap();
        assert_eq!(owner.pending_refresh,Some(1));
        owner.finish_input_turn().unwrap();
        assert_eq!(owner.pending_refresh,None);
        assert_eq!(owner.next_deadline(),owner.flows[&1].flow.next_deadline());
    }
}
