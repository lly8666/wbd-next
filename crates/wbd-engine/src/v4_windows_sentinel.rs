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
#[derive(Clone,Copy)] pub(super) struct Sample{pub seq:u64,pub result:Outcome,pub rtt_us:u64,pub baseline_us:u64,pub demand:bool}
struct Probe{nonce:[u8;PAYLOAD],tag:Option<[u8;4]>,start:Instant,read:bool,copied:bool,authenticated:bool,delivered:bool}
#[derive(Default)] struct Counts{echo_id:Option<u16>,id_changes:u64,attempts:u64,read:u64,copied:u64,authenticated:u64,delivered:u64,os_ok:u64,valid:u64,slow:u64,timeout:u64,invalid:u64,route_invalid:u64,calibrated:u64,read_wait_us:u64,copy_wait_us:u64,max_read_wait_us:u64,max_copy_wait_us:u64}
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
                p.tag=Some(ip[24..28].try_into().unwrap());p.read=true;let id=u16::from_be_bytes([ip[24],ip[25]]);let age=p.start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;if s.counts.echo_id.is_none(){s.counts.echo_id=Some(id);eprintln!("H3280_SENTINEL_ID id={} exact_nonce_read=1",id);}
                else if s.counts.echo_id!=Some(id){s.counts.id_changes+=1;}
                s.counts.read+=1;s.counts.read_wait_us=s.counts.read_wait_us.saturating_add(age);s.counts.max_read_wait_us=s.counts.max_read_wait_us.max(age);
            }
        }
    }
    pub(super) fn copy(&self,ip:&[u8]){
        if !self.shape(ip,false){return}
        let Ok(mut s)=self.state.lock()else{return};
        if let Some(p)=s.probe.as_mut(){
            if p.read&&!p.copied&&ip[28..]==p.nonce&&p.tag==Some(ip[24..28].try_into().unwrap()){
                p.copied=true;let age=p.start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;s.counts.copied+=1;s.counts.copy_wait_us=s.counts.copy_wait_us.saturating_add(age);s.counts.max_copy_wait_us=s.counts.max_copy_wait_us.max(age);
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
            s.latest=Some(Sample{seq,result:outcome,rtt_us:rtt,baseline_us:baseline,demand:self.demand.load(Ordering::Relaxed)});
        }
    }
}
fn baseline_value(v:&[(u64,Instant)],now:Instant)->u64{
    if v.len()!=4||v.last().is_none_or(|(_,t)|now.saturating_duration_since(*t)>Duration::from_secs(120))||
       v.last().unwrap().1.saturating_duration_since(v[0].1)>Duration::from_secs(20){return 0}
    let mut a=[v[0].0,v[1].0,v[2].0,v[3].0];a.sort_unstable();
    if a[3].saturating_sub(a[0])>50_000{return 0}a[2]
}
struct Calibration{idle:Vec<(u64,Instant)>,epoch:u64,logs:u8}
impl Calibration{
    fn new()->Self{Self{idle:Vec::with_capacity(4),epoch:1,logs:0}}
    fn base(&self,now:Instant)->u64{baseline_value(&self.idle,now)}
    fn wall_ms()->u128{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()}
    fn reset(&mut self,why:&str,old:u64,sample:u64){
        self.idle.clear();self.epoch=self.epoch.saturating_add(1);
        if self.logs<16{self.logs+=1;eprintln!("H3280_CALIBRATION_RESET epoch={} wall_ms={} old_us={} sample_us={} reason={}",self.epoch,Self::wall_ms(),old,sample,why);}
    }
    fn observe_idle(&mut self,rtt:u64,now:Instant)->u64{
        let old=self.base(now);
        let step=old!=0&&old.abs_diff(rtt)>30_000u64.max(old/3);
        let mixed=self.idle.iter().any(|(v,_)|v.abs_diff(rtt)>50_000);
        let stale=self.idle.last().is_some_and(|(_,t)|now.saturating_duration_since(*t)>Duration::from_secs(10));
        if step||mixed||stale{self.reset(if step{"path_step"}else if mixed{"mixed_window"}else{"stale_window"},old,rtt);}
        let before=self.base(now);
        if self.idle.len()==4{self.idle.remove(0);}
        self.idle.push((rtt,now));
        let base=self.base(now);
        if base!=0&&before==0&&self.logs<16{
            self.logs+=1;eprintln!("H3280_CALIBRATION_READY epoch={} wall_ms={} base_us={} samples=4 span_ms={}",self.epoch,Self::wall_ms(),base,now.duration_since(self.idle[0].1).as_millis());
        }
        base
    }
    fn invalid_idle(&mut self,now:Instant){
        // Isolated loss on an established path is not a new calibration.
        // An incomplete window must consist of consecutive actual successes.
        if !self.idle.is_empty()&&self.base(now)==0{self.reset("incomplete_invalid",0,0);}
    }
}
fn get_u32(bytes:&[u8],i:usize)->u32{u32::from_ne_bytes(bytes[i..i+4].try_into().unwrap())}
fn run(shared:Arc<Shared>){
    let h=unsafe{IcmpCreateFile()};
    if h.is_null()||h as usize==usize::MAX{eprintln!("H3274_SENTINEL_DISABLED reason=icmp_api_handle");shared.publish(Outcome::Invalid,0,0);return}
    let mut calibration=Calibration::new();
    let mut next=Instant::now();
    let cold=next;
    let mut route_verified=false;
    while !shared.stop.load(Ordering::Acquire){
        let now=Instant::now();
        if now<next{thread::park_timeout(next.duration_since(now).min(Duration::from_millis(200)));continue}
        if !shared.route_ok(){
            calibration.reset("route",0,0);shared.publish(Outcome::Route,0,0);
            if route_verified||now.duration_since(cold)>=Duration::from_secs(35){
                eprintln!("H3274_SENTINEL_DISABLED reason=owned_route_unavailable after_verified={}",route_verified);break
            }
            next=Instant::now()+Duration::from_secs(1);continue
        }
        if !route_verified{
            route_verified=true;
            eprintln!("H3274_SENTINEL_START ordinary_os_icmp=1 actual_fixed6=1 route_verified=1 max_inflight=1 waited_ms={}",now.duration_since(cold).as_millis());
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
            if !route_ok{calibration.reset("route",0,0);shared.publish(Outcome::Route,0,0);eprintln!("H3274_SENTINEL_DISABLED reason=owned_route_changed_inflight");break}
            else if api_ok&&p.read&&p.copied&&p.authenticated&&p.delivered{
                if !demand&&!shared.demand.load(Ordering::Relaxed){
                    if calibration.observe_idle(rtt,now)!=0{if let Ok(mut s)=shared.state.lock(){s.counts.calibrated+=1;}}
                }
                let baseline=calibration.base(now);
                let result=if baseline==0{Outcome::Invalid}else if demand&&rtt>baseline.saturating_add(30_000u64.max(baseline/3)){Outcome::Slow}else{Outcome::Good};
                shared.publish(result,rtt,baseline);
            }else if demand&&p.read&&p.copied&&!api_ok&&(error==IP_REQ_TIMED_OUT||rtt>=TIMEOUT_MS as u64*1000){
                let baseline=calibration.base(now);
                shared.publish(if baseline!=0{Outcome::Timeout}else{Outcome::Invalid},rtt,baseline);
            }else{if !demand&&!shared.demand.load(Ordering::Relaxed)&&!(p.read&&p.copied&&!api_ok&&(error==IP_REQ_TIMED_OUT||rtt>=TIMEOUT_MS as u64*1000)){calibration.invalid_idle(now);}shared.publish(Outcome::Invalid,rtt,calibration.base(now));}
        }
        // Initial/transition idle calibration refreshes at 1Hz, then
        // 0.2Hz steady idle. Actual demand uses at most 2Hz, one in flight.
        let period=if demand{Duration::from_millis(500)}else if now.duration_since(cold)<Duration::from_secs(30)||calibration.base(now)==0{Duration::from_secs(1)}else{Duration::from_secs(5)};
        next=start+period;
    }
    unsafe{IcmpCloseHandle(h)};
}
pub(super) struct Worker{shared:Arc<Shared>,join:Option<JoinHandle<()>>}
impl Worker{
    pub(super) fn start(shared:Arc<Shared>)->Option<Self>{
        let peer=Arc::clone(&shared);
        let join=thread::Builder::new().name("wbd-icmp-sentinel".into()).spawn(move||run(peer)).ok()?;
        eprintln!("H3274_SENTINEL_ARMED waiting_owned_route=1 no_probe_before_verified=1");
        Some(Self{shared,join:Some(join)})
    }
}
impl Drop for Worker{
    fn drop(&mut self){
        self.shared.stop.store(true,Ordering::Release);
        if let Some(j)=self.join.take(){j.thread().unpark();let _=j.join();}
        if let Ok(s)=self.shared.state.lock(){let c=&s.counts;let b=s.latest.map_or(0,|p|p.baseline_us);
            eprintln!("H3274_SENTINEL_STOP attempts={} read={} copied={} authenticated={} delivered={} os_ok={} valid={} slow={} timeout={} invalid={} route_invalid={} calibrated={} baseline_us={} read_wait_us={} copy_wait_us={} max_read_wait_us={} max_copy_wait_us={} echo_id={:?} id_changes={}",
                c.attempts,c.read,c.copied,c.authenticated,c.delivered,c.os_ok,c.valid,c.slow,c.timeout,c.invalid,c.route_invalid,c.calibrated,b,c.read_wait_us,c.copy_wait_us,c.max_read_wait_us,c.max_copy_wait_us,c.echo_id,c.id_changes);}
    }
}

#[derive(Default,Clone,Copy)] pub(crate) struct Demand{pub acked:u64,pub bulk:bool}
const NS:i128=1_000_000_000;
pub(super) struct Gate{
    rate:Option<u64>,balance:i128,outstanding:usize,last_sample:u64,last_refill:u64,
    hist:[(u64,u64);4],pos:usize,len:usize,last_probe:u64,last_valid:u64,bad:u8,seen:u8,good:u8,
    enters:u64,releases:u64,retreats:u64,probes:u64,good_samples:u64,bad_samples:u64,invalid:u64,
    anchor_trend:u64,anchor_rtt:u64,success_rtt:[u64;3],success_len:usize,success_pos:usize,plateau_ref:Option<u64>,plateaus:u64,
    acked:u64,accepted:u64,grants:u64,gated:u64,min_rate:u64,max_rate:u64,events:Vec<(u8,u64,u64,u64,u64,u64)>,
}
impl Gate{
    const PERIOD:u64=250_000_000;
    const MIN:u64=512*1024;
    pub(super) fn new(now:u64)->Self{
        Self{rate:None,balance:0,outstanding:0,last_sample:now,last_refill:now,hist:[(0,0);4],pos:0,len:0,last_probe:0,last_valid:0,bad:0,seen:0,good:0,
            enters:0,releases:0,retreats:0,probes:0,good_samples:0,bad_samples:0,invalid:0,anchor_trend:0,anchor_rtt:0,success_rtt:[0;3],success_len:0,success_pos:0,plateau_ref:None,plateaus:0,acked:0,accepted:0,grants:0,gated:0,min_rate:0,max_rate:0,events:Vec::with_capacity(8)}
    }
    pub(super) fn due(&self,now:u64)->bool{now.saturating_sub(self.last_sample)>=Self::PERIOD}
    fn burst(rate:u64)->i128{(i128::from(rate)*4_000_000).max(2048*NS)}
    fn trend(&self)->u64{
        let (b,t)=self.hist.iter().fold((0u128,0u128),|(b,t),(x,y)|(b+u128::from(*x),t+u128::from(*y)));
        if self.len<4||t<1_000_000_000{return 0}
        (b*1_000_000_000/t).min(u128::from(u64::MAX)) as u64
    }
    fn change(&mut self,kind:u8,rate:u64,now:u64,trend:u64,rtt:u64,base:u64){
        let rate=rate.max(Self::MIN);
        if self.rate.is_none(){self.enters+=1;self.balance=Self::burst(rate);self.last_refill=now;self.anchor_trend=trend;self.anchor_rtt=rtt;self.success_len=0;self.success_pos=0;self.plateau_ref=None;}
        else{self.balance=self.balance.min(Self::burst(rate));}
        if self.rate!=Some(rate){
            let e=(kind,now/1_000_000,rate,trend,rtt,base);
            if self.events.len()<8{self.events.push(e);}else{self.events[7]=e;}
        }
        self.rate=Some(rate);self.min_rate=if self.min_rate==0{rate}else{self.min_rate.min(rate)};self.max_rate=self.max_rate.max(rate);
    }
    fn release(&mut self){
        if self.rate.take().is_some(){self.releases+=1;}
        self.balance=0;self.outstanding=0;self.bad=0;self.seen=0;self.good=0;self.last_valid=0;self.anchor_trend=0;self.anchor_rtt=0;self.success_len=0;self.success_pos=0;self.plateau_ref=None;
    }
    // Confirmed aggregate delivery really fell by at least 30%, but
    // three *successful* probes plateau at approximately the prior RTT.
    // Treat that as potentially shifted base/non-bulk delay, not a reason
    // to repeat multiplicative decrease. Only while an existing cap is active.
    fn plateau_guard(&mut self,p:Sample,trend:u64){
        if self.rate.is_none(){return}
        if p.result==Outcome::Timeout{self.success_len=0;self.success_pos=0;self.plateau_ref=None;return}
        self.success_rtt[self.success_pos]=p.rtt_us;self.success_pos=(self.success_pos+1)%3;self.success_len=(self.success_len+1).min(3);
        if self.success_len!=3||self.anchor_trend==0||trend==0||u128::from(trend)*10>u128::from(self.anchor_trend)*7{return}
        let mut a=self.success_rtt;a.sort_unstable();
        if a[2].saturating_sub(a[0])>12_000{return}
        let rtt=a[1];
        if self.anchor_rtt.saturating_sub(rtt)>=12_000{
            // Lower delivery and genuinely lower delay: congestion
            // response, retain original baseline/retreat policy.
            self.anchor_trend=trend;self.anchor_rtt=rtt;self.plateau_ref=None;
        }else if self.anchor_rtt.abs_diff(rtt)<12_000{
            self.plateau_ref=Some(rtt);self.plateaus+=1;self.anchor_trend=trend;self.anchor_rtt=rtt;self.bad=0;self.seen=0;self.good=0;
        }
    }
    pub(super) fn settle(&mut self,remaining:Option<usize>){
        let used=self.outstanding.saturating_sub(remaining.unwrap_or(0));
        self.balance=self.balance.saturating_sub(used as i128*NS);self.accepted=self.accepted.saturating_add(used as u64);self.outstanding=0;
    }
    pub(super) fn observe(&mut self,now:u64,d:Demand,p:Option<Sample>){
        let span=now.saturating_sub(self.last_sample);self.last_sample=now;
        if span<Self::PERIOD{return}
        self.acked=self.acked.saturating_add(d.acked);
        if !d.bulk{
            self.release();self.hist=[(0,0);4];self.pos=0;self.len=0;
            if let Some(p)=p{self.last_probe=p.seq;}return
        }
        if span<=Self::PERIOD*4{self.hist[self.pos]=(d.acked,span);self.pos=(self.pos+1)%4;self.len=(self.len+1).min(4);}
        else{self.hist=[(0,0);4];self.pos=0;self.len=0;}
        let trend=self.trend();
        if let Some(p)=p.filter(|p|p.seq!=self.last_probe){
            self.last_probe=p.seq;
            if p.result==Outcome::Route{self.invalid+=1;self.release();return}
            if !p.demand||p.baseline_us==0||p.result==Outcome::Invalid{self.invalid+=1;self.release();}
            else{
                self.last_valid=now;
                self.plateau_guard(p,trend);
                let bad=p.result==Outcome::Timeout||p.result==Outcome::Slow&&self.plateau_ref.is_none_or(|r|p.rtt_us>r.saturating_add(30_000u64.max(r/3)));
                self.bad=((self.bad<<1)|u8::from(bad))&15;self.seen=self.seen.saturating_add(1).min(4);
                if bad{
                    self.bad_samples+=1;self.good=0;
                    if self.seen>=3&&self.bad.count_ones()>=2&&trend!=0{
                        if let Some(rate)=self.rate{
                            self.retreats+=1;self.change(2,(rate-rate/5).min(trend-trend/8),now,trend,p.rtt_us,p.baseline_us);
                        }else{self.change(1,trend-trend/5,now,trend,p.rtt_us,p.baseline_us);}
                        // Don't multiply again solely because old bad bits
                        // remain in the window; require fresh bad probes.
                        self.bad=0;self.seen=0;
                    }
                }else{
                    self.good_samples+=1;self.good=self.good.saturating_add(1);
                    if self.good>=4{
                        if let Some(rate)=self.rate{self.probes+=1;self.change(3,rate.saturating_add(rate/20),now,trend,p.rtt_us,p.baseline_us);}
                        self.good=0;
                    }
                }
            }
        }
        // A cap is retained through good probes while real bulk demand
        // persists, gradually increasing; missing feedback must not lock.
        if self.rate.is_some()&&now.saturating_sub(self.last_valid)>4_000_000_000{self.release();}
    }
    pub(super) fn grant(&mut self,now:u64)->Option<usize>{
        let rate=self.rate?;let elapsed=now.saturating_sub(self.last_refill);self.last_refill=self.last_refill.max(now);
        self.balance=self.balance.saturating_add(i128::from(elapsed)*i128::from(rate)).min(Self::burst(rate));
        let n=usize::try_from((self.balance/NS).max(0)).unwrap_or(usize::MAX).min(32*1024);
        let n=if n<1300{0}else{n};self.outstanding=n;self.grants+=u64::from(n!=0);self.gated+=u64::from(n==0);Some(n)
    }
}
impl Drop for Gate{
    fn drop(&mut self){
        eprintln!("H3274_GATE_STOP entered={} released={} retreats={} probes={} good={} bad={} invalid={} active={} acked={} accepted_payload={} grants={} gated={} outstanding={} minBps={} maxBps={} plateaus={} events={:?}",
            self.enters,self.releases,self.retreats,self.probes,self.good_samples,self.bad_samples,self.invalid,self.rate.is_some(),self.acked,self.accepted,self.grants,self.gated,self.outstanding,self.min_rate,self.max_rate,self.plateaus,self.events);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn probe(seq:u64,result:Outcome)->Sample{Sample{seq,result,rtt_us:180_000,baseline_us:100_000,demand:true}}
    #[test]
    fn h3274_gate_needs_bad_ordinary_probes_and_preserves_credit(){
        let mut g=Gate::new(0);let d=Demand{acked:5_000_000,bulk:true};
        for i in 1..=4{g.observe(i*Gate::PERIOD,d,Some(probe(i,Outcome::Good)));assert!(g.rate.is_none());}
        g.observe(5*Gate::PERIOD,d,Some(probe(5,Outcome::Slow)));assert!(g.rate.is_none());
        g.observe(6*Gate::PERIOD,d,Some(probe(6,Outcome::Timeout)));assert!(g.rate.is_some());
        let n=g.grant(6*Gate::PERIOD).unwrap();g.settle(Some(n-123));assert_eq!(g.accepted,123);
        let rate=g.rate.unwrap();
        for i in 7..=10{g.observe(i*Gate::PERIOD,d,Some(probe(i,Outcome::Good)));}
        assert!(g.rate.unwrap()>rate);
        g.observe(11*Gate::PERIOD,d,Some(probe(11,Outcome::Route)));assert!(g.rate.is_none());
    }
    #[test]
    fn h3274_invalid_no_baseline_no_demand_fail_open(){
        let mut g=Gate::new(0);let d=Demand{acked:5_000_000,bulk:true};
        for i in 1..=8{let mut p=probe(i,Outcome::Timeout);p.baseline_us=0;g.observe(i*Gate::PERIOD,d,Some(p));assert!(g.rate.is_none());}
        for i in 9..=12{g.observe(i*Gate::PERIOD,d,Some(probe(i,Outcome::Slow)));}
        assert!(g.rate.is_some());g.observe(13*Gate::PERIOD,Demand::default(),None);assert!(g.rate.is_none());
    }
    #[test]
    fn h3280_recalibrates_step_and_mixed_window(){
        let t=Instant::now();let mut c=Calibration::new();
        for i in 0..4{c.observe_idle(3_000,t+Duration::from_secs(i));}
        assert_eq!(c.base(t+Duration::from_secs(3)),3_000);
        assert_eq!(c.observe_idle(103_000,t+Duration::from_secs(5)),0);
        assert_eq!(c.idle.len(),1);
        for i in 6..9{c.observe_idle(104_000,t+Duration::from_secs(i));}
        assert_eq!(c.base(t+Duration::from_secs(8)),104_000);
        assert_eq!(c.observe_idle(220_000,t+Duration::from_secs(9)),0);
        c.invalid_idle(t+Duration::from_secs(10));assert!(c.idle.is_empty());
    }
    #[test]
    fn h3280_plateau_guard_preserves_real_congestion_response(){
        let mut g=Gate::new(0);let d=Demand{acked:5_000_000,bulk:true};
        for i in 1..=4{g.observe(i*Gate::PERIOD,d,Some(probe(i,Outcome::Slow)));}
        assert!(g.rate.is_some());
        let base_rate=g.rate.unwrap();
        for i in 5..=12{g.observe(i*Gate::PERIOD,Demand{acked:2_500_000,bulk:true},Some(probe(i,Outcome::Slow)));}
        assert!(g.plateaus>0);assert!(g.rate.unwrap()>=base_rate/2);assert!(g.plateau_ref.is_some());
        let mut h=Gate::new(0);
        for i in 1..=4{h.observe(i*Gate::PERIOD,d,Some(probe(i,Outcome::Slow)));}
        for i in 5..=12{let mut p=probe(i,Outcome::Slow);p.rtt_us=145_000;h.observe(i*Gate::PERIOD,Demand{acked:2_500_000,bulk:true},Some(p));}
        assert!(h.retreats>0);assert_eq!(h.plateaus,0);
    }

}
