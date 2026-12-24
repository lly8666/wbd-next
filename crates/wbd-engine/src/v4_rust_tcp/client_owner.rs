//! Shared native client flow owner. Linux and Windows drive the same
//! TCP endpoints, ready deadlines, real admission receipts and wire counters.
use std::{collections::{BTreeSet,HashMap,VecDeque},io,net::{Ipv4Addr,SocketAddrV4},time::{Duration,Instant}};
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

use super::private_peer::PrivatePeerTcp;

struct Entry{flow:ClientFlow,tuple:Tuple,deadline:Option<Instant>}
pub(crate) struct ClientOwner{
    local_mtu:u16,middle_mtu:u16,next_id:u64,
    keys:HashMap<Tuple,u64>,flows:HashMap<u64,Entry>,
    deadlines:BTreeSet<(Instant,u64)>,parse_scratch:Segment,
    local_in:TcpWireCount,local_out:TcpWireCount,middle_in:TcpWireCount,middle_out:TcpWireCount,
    probe_next:Option<Instant>,probe_port:Option<u16>,parity:bool,align_plain_syn:bool,
    private_peer:PrivatePeerTcp,
}
impl ClientOwner{
    pub(crate) fn new(local_mtu:u16,middle_mtu:u16)->Self{
        Self{local_mtu,middle_mtu,next_id:1,align_plain_syn:false,private_peer:PrivatePeerTcp::default(),keys:HashMap::new(),flows:HashMap::new(),
            deadlines:BTreeSet::new(),parse_scratch:Segment::default(),
            local_in:Default::default(),local_out:Default::default(),middle_in:Default::default(),middle_out:Default::default(),
            probe_next:std::env::var_os("WBD_M0_ACK_PROBE").map(|_|Instant::now()),
            probe_port:std::env::var("WBD_M0_ACK_PROBE_PORT").ok().and_then(|s|s.parse().ok()),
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
    fn insert(&mut self,tuple:Tuple,flow:ClientFlow)->io::Result<()>{
        let id=self.next_id;self.next_id+=1;
        self.keys.insert(tuple,id);
        self.flows.insert(id,Entry{flow,tuple,deadline:None});
        self.refresh(id)
    }
    fn refresh(&mut self,id:u64)->io::Result<()>{
        let e=self.flows.get_mut(&id).unwrap();
        if e.flow.finished(){
            // Match server retirement readback: a short flow may never
            // survive until the next periodic sample. No new wake or timer.
            if self.probe_next.is_some() && self.probe_port.is_none_or(|p|e.tuple.dst.port()==p){
                let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
                crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_FLOW_FINAL wall_ns={} id={} leg=client-middle",v0=wall_ns,v1=id);
                e.flow.probe(id,wall_ns);
            }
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
    pub(crate) fn local(&mut self,ip:&[u8])->io::Result<Option<ClientOutput>>{
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Ok(None)};
        if self.private_peer.from_client(&p){
            self.parse_scratch=p.segment;
            return Ok(None)
        }
        self.local_in.add(p.segment.flags,p.segment.payload.len());
        let mut out=ClientOutput::default();
        if let Some(&id)=self.keys.get(&p.tuple){
            let f=&mut self.flows.get_mut(&id).unwrap().flow;
            out=f.on_local(&p)?;self.refresh(id)?;
        }else if p.initial_syn(){
            let (f,o)=ClientFlow::open_with_local_mss_alignment(&p,self.local_mtu,self.middle_mtu,self.align_plain_syn)?;
            self.insert(p.tuple,f)?;out=o;
        }else if !p.segment.has_flag(flags::RST){
            if self.parity{crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_NO_FLOW leg=local tuple={:?} flags={} seq={} ack={}",v0=p.tuple,v1=p.segment.flags,v2=p.segment.seq,v3=p.segment.ack);}
            out.local.push(ipv4::reset_for(&p,self.local_mtu)?);
        }
        self.parse_scratch=p.segment;
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(Some(out))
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
                f.receive_ready(false,p,out)?;
                return Ok(Some(id))
            }
            *out=f.on_middle(p)?;
            self.refresh(id)?;
        }else if !p.segment.has_flag(flags::RST){
            if self.parity{crate::v4_rust_tcp::probe_record!("WBD_M0_TCP_RESET_NO_FLOW leg=middle tuple={:?} flags={} seq={} ack={}",v0=p.tuple,v1=p.segment.flags,v2=p.segment.seq,v3=p.segment.ack);}
            out.tunnel.push(ipv4::reset_for(p,self.middle_mtu)?);
        }
        Ok(None)
    }
    pub(crate) fn middle(&mut self,ip:&[u8])->io::Result<ClientOutput>{
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse_scratch)? else{return Err(io::ErrorKind::InvalidData.into())};
        let mut out=ClientOutput::default();
        let result=self.middle_parsed(&p,ip,&mut out,false);
        self.parse_scratch=p.segment;
        result?;
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        Ok(out)
    }
    // Existing ready FIFO only. Same-flow ordinary DATA can share a relay
    // read, like ServerFlow's socket-ready read_to. No wait for more DATA,
    // no ACK discard and no postponement across a different flow/control.
    pub(crate) fn middle_ready_run(&mut self,ready:&mut VecDeque<Vec<u8>>,limit:usize,tunnel_room:usize)
        ->(ClientOutput,usize,u64){
        fn key(ip:&[u8])->Option<[u8;12]>{
            if ip.len()<40||ip[0]!=0x45||ip[9]!=6||!matches!(ip[33],0x10|0x18)||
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
            if self.flows.get_mut(&id).unwrap().flow.finish_ready(&mut out).is_err(){errors+=1}
            if self.refresh(id).is_err(){errors+=1}
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        (out,consumed,errors)
    }
    fn wire_tuple(ip:&[u8])->Tuple{
        Tuple{
            src:SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]])),
            dst:SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]])),
        }
    }
    // Lookup only. Every datagram still goes through parse_reuse before receive.
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn ready_flow_id(&self,local:bool,ip:&[u8])->Option<u64>{
        if ip.len()<40||ip[0]!=0x45||ip[9]!=6||!matches!(ip[33],0x10|0x18)||
            ip[32]>>4<5||20+usize::from(ip[32]>>4)*4>=ip.len(){return None}
        let wire=Self::wire_tuple(ip);
        let tuple=if local{wire}else{wire.reverse()};
        if self.private_peer.from_client_tuple(tuple){return None}
        self.keys.get(&tuple).copied()
    }
    // Caller bounds this consecutive same-flow DATA prefix by ingress credit.
    // Keep per-segment TCP processing and share only the relay and refresh.
    #[cfg(any(target_os="linux",target_os="android"))]
    pub(super) fn ready_run(&mut self,local:bool,frames:&[&[u8]])->(ClientOutput,usize){
        let mut out=ClientOutput::default();
        let Some(id)=frames.first().and_then(|ip|self.ready_flow_id(local,ip))else{return (out,frames.len())};
        let entry=self.flows.get_mut(&id).unwrap();
        let expected=if local{entry.tuple}else{entry.tuple.reverse()};
        let input=if local{&mut self.local_in}else{&mut self.middle_in};
        let mut errors=0;
        for ip in frames{
            let Ok(Some(p))=Packet::parse_reuse(ip,&mut self.parse_scratch)else{errors+=1;continue};
            if p.tuple!=expected||!matches!(p.segment.flags,0x10|0x18)||p.segment.payload.is_empty(){
                errors+=1;
            }else{
                input.add(p.segment.flags,p.segment.payload.len());
                if entry.flow.receive_ready(local,&p,&mut out).is_err(){errors+=1}
            }
            self.parse_scratch=p.segment;
        }
        if errors<frames.len(){
            if entry.flow.finish_ready(&mut out).is_err(){errors+=1}
            if self.refresh(id).is_err(){errors+=1}
        }
        self.local_out.output(&out.local);self.middle_out.output(&out.tunnel);
        (out,errors)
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
        let tuple=Self::wire_tuple(ip);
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
    use super::super::pktkit::vtcp::{Conn,ConnConfig};
    fn linked_client()->(ClientOwner,Tuple,Conn,Conn,Vec<u8>){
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
        (owner,tuple,app,middle,control)
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    #[test]
    fn ready_client_both_legs_keep_sack_and_reject_bad_checksum(){
        use super::super::pktkit::vtcp::options::get_sack_blocks;
        for local in [true,false]{
            let (mut owner,tuple,mut app,mut middle,control)=linked_client();
            let (peer,wire)=if local{(&mut app,tuple)}else{(&mut middle,tuple.reverse())};
            let mut packet=|byte|ipv4::encode(wire,peer.write(&[byte;400]).1.remove(0),IpEcn::NOT_ECT,1300).unwrap();
            let a=packet(1);
            let b=packet(2);
            let mut damaged=a.clone();
            *damaged.last_mut().unwrap()^=1;
            assert!(owner.ready_flow_id(local,&a).is_some());
            assert!(owner.ready_flow_id(!local,&a).is_none());
            assert!(owner.ready_flow_id(false,&control).is_none());
            let (out,errors)=owner.ready_run(local,&[&b,&damaged,&a]);
            assert_eq!(errors,1);
            let (acks,relay)=if local{(out.local,out.tunnel)}else{(out.tunnel,out.local)};
            assert!(acks.iter().any(|p|!get_sack_blocks(&Packet::parse(p).unwrap().unwrap().segment.options).is_empty()));
            let delivered:Vec<_>=relay.iter().flat_map(|p|Packet::parse(p).unwrap().unwrap().segment.payload).collect();
            assert_eq!(delivered,[[1;400],[2;400]].concat());
            assert_eq!(owner.next_deadline(),owner.flows.values().next().unwrap().flow.next_deadline());
        }
    }
    #[test]
    fn ready_middle_run_delivers_same_flow_without_consuming_following_control(){
        let (mut owner,tuple,_,mut middle,control)=linked_client();
        let encode=|t,p|ipv4::encode(t,p,IpEcn::NOT_ECT,1300).unwrap();
        let bytes=vec![0x59;3600];
        let (accepted,segments)=middle.write(&bytes);
        assert_eq!(accepted,bytes.len());
        assert!(segments.len()>1);
        let n=segments.len();
        let mut ready:VecDeque<_>=segments.into_iter().map(|p|encode(tuple.reverse(),p)).collect();
        ready.push_back(control.clone());
        let (out,consumed,errors)=owner.middle_ready_run(&mut ready,32,16);
        assert_eq!((consumed,errors),(n,0));
        assert_eq!(ready.front(),Some(&control));
        assert_eq!(ready.len(),1);
        let delivered:Vec<_>=out.local.iter().flat_map(|p|Packet::parse(p).unwrap().unwrap().segment.payload).collect();
        assert_eq!(delivered,bytes);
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
