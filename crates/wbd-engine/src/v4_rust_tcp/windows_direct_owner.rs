//! Windows Direct business TCP: one app-facing Rust endpoint and one
//! real physical-bound nonblocking socket. Same existing TX owner and
//! Wintun writer as tunnel TCP; no synthetic address/listener or NAT.
use std::{collections::{BTreeSet,HashMap,VecDeque},io,net::Ipv4Addr,os::windows::io::AsRawSocket,time::{Duration,Instant}};
use super::{flow::{ServerFlow,Interest},ipv4::{self,Packet,Tuple},pktkit::vtcp::{flags,Segment}};
use wbd_platform::windows_direct_tcp::{PhysicalTcpSocket,ConnectProgress,SocketReadiness,EVENT_CONNECT,TCP_EVENT_SHARDS,set_abortive_close};
enum Phase{Connecting{socket:PhysicalTcpSocket,syn:Packet,until:Instant},Active(ServerFlow)}
impl Phase{
    fn socket(&self)->usize{match self{Self::Connecting{socket,..}=>socket.raw_socket(),Self::Active(f)=>f.socket().as_raw_socket() as usize}}
    fn deadline(&self)->Option<Instant>{match self{Self::Connecting{until,..}=>Some(*until),Self::Active(f)=>f.next_deadline()}}
}
struct Entry{phase:Phase,deadline:Option<Instant>,queued:bool,socket_error:i32}
pub(crate) struct DirectOwner{
    mtu:u16,source:Ipv4Addr,ifindex:u32,hard:usize,
    events:SocketReadiness,flows:HashMap<Tuple,Entry>,shards:[BTreeSet<Tuple>;TCP_EVENT_SHARDS],
    deadlines:BTreeSet<(Instant,Tuple)>,ready:VecDeque<Tuple>,scratch:Vec<u8>,parse:Segment,
    opened:u64,connected:u64,retired:u64,failed:u64,
}
fn ioerr()->io::Error{io::ErrorKind::Other.into()}
fn interest_gained(before:Interest,after:Interest)->bool{(!before.read&&after.read)||(!before.write&&after.write)}
impl DirectOwner{
    pub(crate) fn new(mtu:u16,source:Ipv4Addr,ifindex:u32,hard:usize)->io::Result<Self>{
        Ok(Self{mtu,source,ifindex,hard,events:SocketReadiness::new().map_err(|_|ioerr())?,
            flows:HashMap::new(),shards:std::array::from_fn(|_|BTreeSet::new()),deadlines:BTreeSet::new(),
            ready:VecDeque::new(),scratch:vec![0;65536],parse:Segment::default(),opened:0,connected:0,retired:0,failed:0})
    }
    fn shard(tuple:Tuple)->usize{SocketReadiness::shard(tuple.src.port())}
    pub(crate) fn handles(&self)->&[usize]{self.events.handles()}
    pub(crate) fn deadline(&self)->Option<Instant>{self.deadlines.first().map(|x|x.0)}
    fn queue(&mut self,key:Tuple){
        if let Some(e)=self.flows.get_mut(&key){if !e.queued{e.queued=true;self.ready.push_back(key);}}
    }
    fn refresh(&mut self,key:Tuple){
        let e=self.flows.get_mut(&key).unwrap();
        let next=e.phase.deadline();
        if e.deadline!=next{
            if let Some(d)=e.deadline{self.deadlines.remove(&(d,key));}
            if let Some(d)=next{self.deadlines.insert((d,key));}
            e.deadline=next;
        }
        if matches!(&e.phase,Phase::Active(f) if f.finished()){self.remove(key);}
    }
    fn remove(&mut self,key:Tuple){
        if let Some(e)=self.flows.remove(&key){
            if let Some(d)=e.deadline{self.deadlines.remove(&(d,key));}
            self.shards[Self::shard(key)].remove(&key);
            // Remove the old ready identity before a new SYN can reuse
            // the same app tuple; at most one ticket per live flow.
            if e.queued{self.ready.retain(|k|*k!=key);}
            if let Phase::Active(f)=&e.phase{
                if f.direct_abnormal_end(){
                    // Only an abnormal app-facing termination takes this path.
                    // A normal FIN/TIME_WAIT retains the default close semantics.
                    if let Err(err)=set_abortive_close(f.socket()){
                        eprintln!("WBD_WIN_RUST_DIRECT_ABORT_ERROR {err:?}");
                    }
                }
            }
            self.retired+=1;
            // Service temporarily borrows/reinserts an Entry. Only this
            // terminal remove path releases a live flow and may shrink.
            drop(e);
            super::shrink_retired_flow_map(&mut self.flows);
        }
    }
    pub(crate) fn wake(&mut self,shard:usize)->io::Result<()>{
        let mut first=true;
        let mut keys=Vec::new();
        for &key in &self.shards[shard]{
            let (mask,error)=self.events.take_with_error(self.flows[&key].phase.socket(),shard,first).map_err(|_|ioerr())?;
            first=false;
            if mask!=0{
                if error!=0{self.flows.get_mut(&key).unwrap().socket_error=error;}
                keys.push(key);
            }
        }
        if first{self.events.clear_unused(shard).map_err(|_|ioerr())?;}
        for key in keys{self.queue(key);}
        Ok(())
    }
    pub(crate) fn local(&mut self,ip:&[u8])->io::Result<Vec<Vec<u8>>>{
        let Some(p)=Packet::parse_reuse(ip,&mut self.parse)? else{return Err(io::ErrorKind::InvalidData.into())};
        let key=p.tuple;let mut out=Vec::new();
        if let Some(e)=self.flows.get_mut(&key){
            match &mut e.phase{
                Phase::Connecting{..}=>{
                    if p.segment.has_flag(flags::RST){self.remove(key);}
                    // Retransmitted SYN retains the same real connect.
                },
                Phase::Active(f)=>{
                    let old=f.interest();out=f.on_packet(&p)?;
                    let gained=interest_gained(old,f.interest());
                    self.refresh(key);
                    if gained{self.queue(key);}
                }
            }
        }else if p.initial_syn(){
            if self.flows.len()>=self.hard{
                self.failed+=1;out.push(ipv4::reset_for(&p,self.mtu)?);
            }else{
                match PhysicalTcpSocket::start(self.source,self.ifindex,key.dst){
                    Ok(socket)=>{
                        if self.events.watch(socket.raw_socket(),Self::shard(key),EVENT_CONNECT).is_err(){
                            self.failed+=1;out.push(ipv4::reset_for(&p,self.mtu)?);
                        }else{
                            self.opened+=1;
                            self.flows.insert(key,Entry{phase:Phase::Connecting{socket,syn:p,until:Instant::now()+Duration::from_secs(30)},deadline:None,queued:false,socket_error:0});
                            self.shards[Self::shard(key)].insert(key);
                            self.refresh(key);self.queue(key);
                            return Ok(out)
                        }
                    },
                    Err(_)=>{self.failed+=1;out.push(ipv4::reset_for(&p,self.mtu)?);}
                }
            }
        }else if !p.segment.has_flag(flags::RST){out.push(ipv4::reset_for(&p,self.mtu)?);}
        self.parse=p.segment;
        Ok(out)
    }
    pub(crate) fn admit(&mut self,ip:&[u8],packet_len:usize,now:Instant)->io::Result<bool>{
        let key=Tuple{src:std::net::SocketAddrV4::new(Ipv4Addr::new(ip[16],ip[17],ip[18],ip[19]),u16::from_be_bytes([ip[22],ip[23]])),
            dst:std::net::SocketAddrV4::new(Ipv4Addr::new(ip[12],ip[13],ip[14],ip[15]),u16::from_be_bytes([ip[20],ip[21]]))};
        let Some(e)=self.flows.get_mut(&key)else{return Ok(false)};
        if let Phase::Active(f)=&mut e.phase{
            let h=20+usize::from(ip[32]>>4)*4;
            if f.admit(u32::from_be_bytes(ip[24..28].try_into().unwrap()),(packet_len-h) as u32,now){self.refresh(key);}
        }
        Ok(true)
    }
    pub(crate) fn service(&mut self,now:Instant)->io::Result<(Vec<Vec<u8>>,bool)>{
        let mut out=Vec::new();
        let due:Vec<_>=self.deadlines.iter().take_while(|(deadline,_)|*deadline<=now).take(8).copied().collect();
        for (_,key) in due{
            let e=self.flows.get_mut(&key).unwrap();
            match &mut e.phase{
                Phase::Connecting{syn,..}=>{out.push(ipv4::reset_for(syn,self.mtu)?);self.failed+=1;self.remove(key);},
                Phase::Active(f)=>{
                    let old=f.interest();out.extend(f.tick(now)?);
                    let gained=interest_gained(old,f.interest());self.refresh(key);
                    if gained{self.queue(key);}
                }
            }
            if out.len()>=32{break}
        }
        // A real event or actual byte progress earns exactly one ticket.
        // Never keep a WouldBlock flow on a spinning polling queue.
        let turns=self.ready.len().min(8);
        for _ in 0..turns{
            if out.len()>=32{break}
            let key=self.ready.pop_front().unwrap();
            let mut e=self.flows.remove(&key).unwrap();e.queued=false;
            let mut again=false;let mut dead=false;
            match e.phase{
                Phase::Connecting{mut socket,syn,until}=>{
                    let progress=if e.socket_error!=0{Err(wbd_platform::windows_direct_tcp::DirectTcpError::SocketConnect(e.socket_error))}else{socket.poll_connected()};
                    match progress{
                        Ok(ConnectProgress::Connected)=>{
                            let stream=socket.into_connected_stream().map_err(|_|ioerr())?;
                            let (flow,packets)=ServerFlow::with_connected_direct(&syn,self.mtu,stream)?;
                            self.parse=syn.segment;out.extend(packets);self.connected+=1;
                            e.phase=Phase::Active(flow);again=true;
                        },
                        Ok(ConnectProgress::Pending)=>e.phase=Phase::Connecting{socket,syn,until},
                        Err(_)=>{
                            out.push(ipv4::reset_for(&syn,self.mtu)?);self.failed+=1;dead=true;
                            e.phase=Phase::Connecting{socket,syn,until};
                        }
                    }
                },
                Phase::Active(mut f)=>{
                    let interest=f.interest();let credit=f.direct_io_credit();
                    let packets=if e.socket_error!=0{f.direct_socket_error()?}
                        else{f.on_socket_ready(interest.read,interest.write,true,&mut self.scratch)?};
                    e.socket_error=0;
                    again=!packets.is_empty()||credit!=f.direct_io_credit()||interest!=f.interest();
                    out.extend(packets);e.phase=Phase::Active(f);
                }
            }
            self.flows.insert(key,e);
            if dead{self.remove(key);}else{self.refresh(key);if again{self.queue(key);}}
        }
        Ok((out,!self.ready.is_empty()))
    }
}
impl Drop for DirectOwner{
    fn drop(&mut self){
        eprintln!("WBD_WIN_RUST_DIRECT_STOP opened={} connected={} retired={} failed={} live={}",self.opened,self.connected,self.retired,self.failed,self.flows.len());
        self.flows.clear(); // actual sockets close before their shared events
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::{net::{TcpListener,TcpStream},io::Write};
    use super::super::pktkit::vtcp::ecn::IpEcn;
    #[test]
    fn rust_tcp_direct_connected_socket_uses_original_tuple_and_real_payload(){
        let listener=TcpListener::bind("127.0.0.1:0").unwrap();
        let stream=TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut origin,_)=listener.accept().unwrap();
        stream.set_nonblocking(true).unwrap();
        let key=Tuple{src:"10.66.0.2:40001".parse().unwrap(),dst:"192.0.2.3:5401".parse().unwrap()};
        let syn=Segment{src_port:40001,dst_port:5401,seq:17,flags:flags::SYN,window:65535,..Default::default()};
        let p=Packet::parse(&ipv4::encode(key,syn.marshal(),IpEcn::NOT_ECT,1300).unwrap()).unwrap().unwrap();
        let (mut flow,out)=ServerFlow::with_connected_direct(&p,1300,stream).unwrap();
        let reply=Packet::parse(&out[0]).unwrap().unwrap();assert_eq!(reply.tuple,key.reverse());
        let ack=Segment{src_port:40001,dst_port:5401,seq:18,ack:reply.segment.seq.wrapping_add(1),flags:flags::ACK,window:65535,..Default::default()};
        let p=Packet::parse(&ipv4::encode(key,ack.marshal(),IpEcn::NOT_ECT,1300).unwrap()).unwrap().unwrap();
        flow.on_packet(&p).unwrap();
        origin.write_all(b"direct origin payload").unwrap();
        let until=Instant::now()+Duration::from_secs(2);
        loop{
            let mut one=[0u8;1];
            match flow.socket().peek(&mut one){
                Ok(n) if n>0=>break,
                Err(e) if e.kind()==io::ErrorKind::WouldBlock&&Instant::now()<until=>std::thread::yield_now(),
                other=>panic!("actual origin readiness: {other:?}"),
            }
        }
        let mut scratch=[0u8;65536];
        let data=flow.on_socket_ready(true,false,true,&mut scratch).unwrap();
        assert!(data.iter().any(|p|Packet::parse(p).unwrap().unwrap().segment.payload==b"direct origin payload"));
        assert!(flow.interest().read);
        // App-facing endpoint has no Middle handshake or synthetic peer.
    }
}
