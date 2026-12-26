//! H3274 experimental ordinary Windows data-plane sentinel.
//! Nothing here creates raw packets, changes a route, reserves a carrier
//! seat, or interprets outer presentation ACKs as business receipts.
use std::{sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},time::{Duration,Instant},thread::{self,JoinHandle},ffi::c_void,net::Ipv4Addr};
#[repr(C)] struct SockAddrIn{family:u16,port:u16,addr:u32,zero:[u8;8]}
#[link(name="iphlpapi")] extern "system"{
    fn GetBestInterfaceEx(addr:*const SockAddrIn,index:*mut u32)->u32;
    fn IcmpCreateFile()->*mut c_void;
    fn IcmpCloseHandle(h:*mut c_void)->i32;
    fn IcmpSendEcho2Ex(h:*mut c_void,event:*mut c_void,apc:*mut c_void,context:*mut c_void,src:u32,dst:u32,data:*mut c_void,len:u16,options:*mut c_void,reply:*mut c_void,size:u32,timeout:u32)->u32;
}
#[link(name="kernel32")] extern "system"{fn GetLastError()->u32;}
const PAYLOAD:usize=32;
const TIMEOUT_MS:u32=900;
const IP_REQ_TIMED_OUT:u32=11010;
#[derive(Clone,Copy,Debug,PartialEq,Eq)] pub(super) enum Outcome{Good,Slow,Timeout,Invalid,Route}
#[derive(Clone,Copy)] pub(super) struct Sample{pub seq:u64,pub result:Outcome,pub rtt_us:u64,pub baseline_us:u64}
struct Probe{nonce:[u8;PAYLOAD],tag:Option<[u8;4]>,start:Instant,read:bool,copied:bool,authenticated:bool,delivered:bool}
#[derive(Default)] struct Counts{attempts:u64,read:u64,copied:u64,authenticated:u64,delivered:u64,os_ok:u64,valid:u64,slow:u64,timeout:u64,invalid:u64,route_invalid:u64,calibrated:u64}
#[derive(Default)] struct State{probe:Option<Probe>,latest:Option<Sample>,counts:Counts}
pub(super) struct Shared{src:[u8;4],dst:[u8;4],ifindex:u32,demand:AtomicBool,stop:AtomicBool,state:Mutex<State>}
impl Shared{
    pub(super) fn new(src:[u8;4],dst:[u8;4],ifindex:u32)->Option<Arc<Self>>{
        // Explicit isolated private target only. Never infer a gateway
        // from a lease prefix or use an external probe address.
        let d=Ipv4Addr::from(dst);let s=Ipv4Addr::from(src);
        if !d.is_private()||!s.is_private()||src==dst||ifindex==0{return None}
        Some(Arc::new(Self{src,dst,ifindex,demand:AtomicBool::new(false),stop:AtomicBool::new(false),state:Mutex::new(State::default())}))
    }
    pub(super) fn demand(&self,value:bool){self.demand.store(value,Ordering::Relaxed);}
    pub(super) fn sample(&self)->Option<Sample>{self.state.lock().ok()?.latest}
    fn route_ok(&self)->bool{
        let dest=SockAddrIn{family:2,port:0,addr:u32::from_ne_bytes(self.dst),zero:[0;8]};
        let mut index=0;
        unsafe{GetBestInterfaceEx(&dest,&mut index)==0&&index==self.ifindex}
    }
    // Cheap tuple/size gate before touching optional shared state. No
    // change to the real parser, validation or packet selection.
    fn shape(&self,ip:&[u8],reply:bool)->bool{
        if ip.len()!=20+8+PAYLOAD||ip[0]!=0x45||ip[9]!=1||
           usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()||
           u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0||ip[21]!=0{return false}
        let (src,dst)=if reply{(self.dst,self.src)}else{(self.src,self.dst)};
        ip[12..16]==src&&ip[16..20]==dst&&ip[20]==if reply{0}else{8}
    }
    pub(super) fn read(&self,ip:&[u8]){
        if !self.shape(ip,false){return}
        let Ok(mut s)=self.state.lock()else{return};
        if let Some(p)=s.probe.as_mut(){
            if !p.read&&ip[28..]==p.nonce{
                p.tag=Some(ip[24..28].try_into().unwrap());p.read=true;s.counts.read+=1;
            }
        }
    }
    pub(super) fn copy(&self,ip:&[u8]){
        if !self.shape(ip,false){return}
        let Ok(mut s)=self.state.lock()else{return};
        if let Some(p)=s.probe.as_mut(){
            if p.read&&!p.copied&&ip[28..]==p.nonce&&p.tag==Some(ip[24..28].try_into().unwrap()){
                p.copied=true;s.counts.copied+=1;
            }
        }
    }
    // Called ONLY on original authenticated Fixed first-delivery frames,
    // including ordinary FEC-recovered frames; no outer ACK input.
    pub(super) fn authenticated(&self,ip:&[u8])->Option<[u8;PAYLOAD]>{
        if !self.shape(ip,true){return None}
        let mut s=self.state.lock().ok()?;
        let p=s.probe.as_mut()?;
        if !p.read||p.authenticated||ip[28..]!=p.nonce||p.tag!=Some(ip[24..28].try_into().ok()?){return None}
        p.authenticated=true;let nonce=p.nonce;s.counts.authenticated+=1;Some(nonce)
    }
    pub(super) fn delivered(&self,nonce:[u8;PAYLOAD]){
        let Ok(mut s)=self.state.lock()else{return};
        if let Some(p)=s.probe.as_mut(){if p.authenticated&&!p.delivered&&p.nonce==nonce{p.delivered=true;s.counts.delivered+=1;}}
    }
    fn publish(&self,outcome:Outcome,rtt:u64,baseline:u64){
        if let Ok(mut s)=self.state.lock(){
            let seq=s.latest.map_or(1,|p|p.seq.saturating_add(1));
            match outcome{Outcome::Good=>s.counts.valid+=1,Outcome::Slow=>{s.counts.valid+=1;s.counts.slow+=1},Outcome::Timeout=>s.counts.timeout+=1,Outcome::Invalid=>s.counts.invalid+=1,Outcome::Route=>s.counts.route_invalid+=1}
            s.latest=Some(Sample{seq,result:outcome,rtt_us:rtt,baseline_us:baseline});
        }
    }
}
fn baseline_value(v:&[(u64,Instant)],now:Instant)->u64{
    if v.len()<3||v.last().is_none_or(|(_,t)|now.saturating_duration_since(*t)>Duration::from_secs(120)){return 0}
    let mut a:Vec<_>=v.iter().map(|x|x.0).collect();a.sort_unstable();
    if a[a.len()-1].saturating_sub(a[0])>50_000{return 0}a[a.len()/2]
}
fn get_u32(bytes:&[u8],i:usize)->u32{u32::from_ne_bytes(bytes[i..i+4].try_into().unwrap())}
fn run(shared:Arc<Shared>){
    let h=unsafe{IcmpCreateFile()};
    if h.is_null()||h as usize==usize::MAX{shared.publish(Outcome::Invalid,0,0);return}
    let mut idle:Vec<(u64,Instant)>=Vec::with_capacity(4);
    let mut next=Instant::now();
    let cold=next;
    while !shared.stop.load(Ordering::Acquire){
        let now=Instant::now();
        if now<next{thread::park_timeout(next.duration_since(now).min(Duration::from_millis(200)));continue}
        if !shared.route_ok(){
            idle.clear();shared.publish(Outcome::Route,0,0);next=Instant::now()+Duration::from_secs(1);continue
        }
        let demand=shared.demand.load(Ordering::Relaxed);
        let mut nonce=[0u8;PAYLOAD];
        if !wbd_codec::fill_control_entropy(&mut nonce){shared.publish(Outcome::Invalid,0,0);next=now+Duration::from_secs(1);continue}
        let start=Instant::now();
        if let Ok(mut s)=shared.state.lock(){
            s.counts.attempts+=1;s.probe=Some(Probe{nonce,tag:None,start,read:false,copied:false,authenticated:false,delivered:false});
        }else{break}
        // Synchronous IP Helper in this one bounded owner thread. No
        // application raw-socket elevation; no spare/special TX path.
        // On x64 use only documented fixed first fields of the reply,
        // never dereference its embedded data pointer. Nonce is proven
        // by the original authenticated Wintun delivery hook instead.
        let mut reply=[0u64;128];
        let count=unsafe{IcmpSendEcho2Ex(h,std::ptr::null_mut(),std::ptr::null_mut(),std::ptr::null_mut(),
            u32::from_ne_bytes(shared.src),u32::from_ne_bytes(shared.dst),nonce.as_mut_ptr().cast(),PAYLOAD as u16,
            std::ptr::null_mut(),reply.as_mut_ptr().cast(),std::mem::size_of_val(&reply) as u32,TIMEOUT_MS)};
        let error=if count==0{unsafe{GetLastError()}}else{0};
        let raw=unsafe{std::slice::from_raw_parts(reply.as_ptr().cast::<u8>(),std::mem::size_of_val(&reply))};
        let api_ok=count!=0&&get_u32(raw,0)==u32::from_ne_bytes(shared.dst)&&get_u32(raw,4)==0&&u16::from_ne_bytes([raw[12],raw[13]])==PAYLOAD as u16;
        let (probe,route_ok)=(shared.state.lock().ok().and_then(|mut s|{if api_ok{s.counts.os_ok+=1;}s.probe.take()}),shared.route_ok());
        let now=Instant::now();
        if let Some(p)=probe{
            let rtt=now.duration_since(p.start).as_micros().min(u128::from(u64::MAX)) as u64;
            if !route_ok{idle.clear();shared.publish(Outcome::Route,0,0);}
            else if api_ok&&p.read&&p.copied&&p.authenticated&&p.delivered{
                if !demand&&!shared.demand.load(Ordering::Relaxed){
                    if idle.len()==4{idle.remove(0);}idle.push((rtt,now));
                    if baseline_value(&idle,now)!=0{if let Ok(mut s)=shared.state.lock(){s.counts.calibrated+=1;}}
                }
                let baseline=baseline_value(&idle,now);
                let result=if baseline==0{Outcome::Invalid}else if demand&&rtt>baseline.saturating_add(30_000u64.max(baseline/3)){Outcome::Slow}else{Outcome::Good};
                shared.publish(result,rtt,baseline);
            }else if demand&&p.read&&p.copied&&!api_ok&&(error==IP_REQ_TIMED_OUT||rtt>=TIMEOUT_MS as u64*1000){
                let baseline=baseline_value(&idle,now);
                shared.publish(if baseline!=0{Outcome::Timeout}else{Outcome::Invalid},rtt,baseline);
            }else{shared.publish(Outcome::Invalid,rtt,baseline_value(&idle,now));}
        }
        // Initial/transition idle calibration refreshes at 1Hz, then
        // 0.2Hz steady idle. Actual demand uses at most 2Hz, one in flight.
        let period=if demand{Duration::from_millis(500)}else if now.duration_since(cold)<Duration::from_secs(30)||idle.len()<4{Duration::from_secs(1)}else{Duration::from_secs(5)};
        next=start+period;
    }
    unsafe{IcmpCloseHandle(h)};
}
pub(super) struct Worker{shared:Arc<Shared>,join:Option<JoinHandle<()>>}
impl Worker{
    pub(super) fn start(shared:Arc<Shared>)->Option<Self>{
        if !shared.route_ok(){return None}
        let peer=Arc::clone(&shared);
        let join=thread::Builder::new().name("wbd-icmp-sentinel".into()).spawn(move||run(peer)).ok()?;
        eprintln!("H3274_SENTINEL_START ordinary_os_icmp=1 actual_fixed6=1 route_verified=1 max_inflight=1");
        Some(Self{shared,join:Some(join)})
    }
}
impl Drop for Worker{
    fn drop(&mut self){
        self.shared.stop.store(true,Ordering::Release);
        if let Some(j)=self.join.take(){j.thread().unpark();let _=j.join();}
        if let Ok(s)=self.shared.state.lock(){let c=&s.counts;let b=s.latest.map_or(0,|p|p.baseline_us);
            eprintln!("H3274_SENTINEL_STOP attempts={} read={} copied={} authenticated={} delivered={} os_ok={} valid={} slow={} timeout={} invalid={} route_invalid={} calibrated={} baseline_us={}",
                c.attempts,c.read,c.copied,c.authenticated,c.delivered,c.os_ok,c.valid,c.slow,c.timeout,c.invalid,c.route_invalid,c.calibrated,b);}
    }
}
