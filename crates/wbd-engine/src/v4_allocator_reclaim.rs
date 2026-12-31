//! H3284: process-wide idle reclaim, not a per-flow or per-packet trim.
//! Keep product allocator configuration, TCP/FEC/driver limits unchanged.
//! One low-frequency maintenance worker per executable, only while owners
//! exist or a final retired-owner check is pending. The production cgo
//! executable links -lwbd_engine (DT_NEEDED); Stop never dlcloses this DSO.
use std::collections::BTreeMap;
use std::sync::{Arc,Condvar,Mutex,OnceLock,atomic::{AtomicU64,Ordering}};
use std::time::{Duration,Instant};

#[cfg(target_os="android")]
#[path="v4_android_memory_reclaim.rs"]
mod android;
#[cfg(all(target_os="linux",target_env="gnu"))]
unsafe extern "C" { fn malloc_trim(pad:usize)->std::ffi::c_int; }

const QUIET_MS:u64=25_000;
const STALE_MS:u64=3_500;
const SAMPLE_NS:u64=1_000_000_000;
const TICK:Duration=Duration::from_secs(5);
const DELTA_KIB:u64=16*1024;
const RELAXED_QUIET_MS:u64=120_000;
const MIN_TRIM_MS:u64=180_000;
const MAX_TRIM_MS:u64=1_800_000;
// Three-owner post-benchmark measurements H3360: 102–125MiB anon
// retained during real sparse traffic, so 128MiB excludes ordinary
// loaded deployments. Keep a 3x strict absolute floor for this slow tier.
const RELAXED_FLOOR_KIB:u64=96*1024;
const GAIN_KIB:u64=8*1024;
const RESET_GROWTH_KIB:u64=32*1024;
const RELAXED_PROBE_MS:u64=60_000;
const HEAVY_WORK:u64=128;
const HEAVY_CPU_NS:u64=50_000_000;
const FLOOR_KIB:u64=if cfg!(target_os="android"){24*1024}else{32*1024};

fn enabled()->bool{
    static ENABLED:OnceLock<bool>=OnceLock::new();
    *ENABLED.get_or_init(||{
        let configured=cfg!(any(all(target_os="linux",target_env="gnu"),target_os="android")) &&
            std::env::var_os("WBD_H3284_MEMORY_RECLAIM").as_deref()!=Some(std::ffi::OsStr::new("0"));
        // H3284 Android stock AVD A/B: M_PURGE gave only 0.6–2.5MiB
        // and no reduction at the third cold plateau. Keep this adapter
        // explicit-only; Linux GNU default and code path remain unchanged.
        #[cfg(target_os="android")]
        let configured=configured&&std::env::var_os("WBD_H3284_MEMORY_RECLAIM").as_deref()==Some(std::ffi::OsStr::new("1"));
        eprintln!("H3284_MEMORY_RECLAIM_POLICY scope=process enabled={} quiet_ms={} floor_anon_kib={} delta_anon_kib={} tick_ms={}",
            u8::from(configured),QUIET_MS,FLOOR_KIB,DELTA_KIB,TICK.as_millis());
        configured
    })
}
fn now_ms()->u64{
    static START:OnceLock<Instant>=OnceLock::new();
    1+START.get_or_init(Instant::now).elapsed().as_millis().min(u128::from(u64::MAX-1)) as u64
}

#[derive(Default)]
struct Signal {
    // Same worker only. Timestamp+busy bit is one coherent publication;
    // last_busy changes on real business/debt even if maintenance misses
    // that worker's short busy sample. No process-global per-packet write.
    sample:AtomicU64,
    last_busy:AtomicU64,
    last_heavy:AtomicU64,
}
impl Signal {
    fn publish(&self,at:u64,busy:bool,heavy:bool,hard_debt:bool){
        if busy{self.last_busy.store(at,Ordering::Release)}
        if heavy{self.last_heavy.store(at,Ordering::Release)}
        self.sample.store((at<<2)|u64::from(busy)|(u64::from(hard_debt)<<1),Ordering::Release);
    }
    fn read(&self,at:u64)->(bool,u64){
        let sample=self.sample.load(Ordering::Acquire);
        let stamp=sample>>2;
        let busy=stamp==0||at.saturating_sub(stamp)>STALE_MS||sample&1!=0;
        (busy,self.last_busy.load(Ordering::Acquire))
    }
    fn low_work(&self,at:u64)->Option<u64>{
        let sample=self.sample.load(Ordering::Acquire);
        let stamp=sample>>2;
        if stamp==0||at.saturating_sub(stamp)>STALE_MS||sample&2!=0{return None}
        Some(self.last_heavy.load(Ordering::Acquire))
    }
}

// Per worker, sampled by an existing owner clock/timer. An unavailable
// registration is a no-op; no thread/clock read for a disabled product.
pub(crate) struct Publisher {
    signal:Option<Arc<Signal>>,
    next_ns:u64,
    last_work:u64,
    last_cpu:u64,
    sampled:bool,
}
impl Publisher{
    pub(crate) fn due(&mut self,worker_ns:u64)->bool{
        if self.signal.is_none()||worker_ns<self.next_ns{return false}
        self.next_ns=worker_ns.saturating_add(SAMPLE_NS);
        true
    }
    pub(crate) fn observe(&mut self,busy:bool,hard_debt:bool,work:u64,cpu:u64){
        if let Some(s)=&self.signal{
            // Counters are cumulative and already maintained by the worker.
            // One conservative fixed sample per existing second, no packet hook.
            let heavy=self.sampled&&sample_heavy(self.last_work,self.last_cpu,work,cpu);
            s.publish(now_ms(),busy,heavy,hard_debt);
            self.last_work=work;self.last_cpu=cpu;self.sampled=true;
        }
    }
}
fn sample_heavy(previous_work:u64,previous_cpu:u64,work:u64,cpu:u64)->bool{
    work.saturating_sub(previous_work)>=HEAVY_WORK||cpu.saturating_sub(previous_cpu)>=HEAVY_CPU_NS
}
impl Drop for Publisher{fn drop(&mut self){if let Some(s)=&self.signal{s.publish(now_ms(),true,true,true)}}}
struct State{
    owners:BTreeMap<u64,Vec<Arc<Signal>>>,
    next_id:u64,
    last_change:u64,
    revision:u64,
    attempted:Option<(u64,u64)>,
    low_kib:Option<u64>,
    last_trim:Option<u64>,
    last_trim_revision:u64,
    retired_revision:u64,
    last_trim_retired_revision:u64,
    last_trim_anon:Option<u64>,
    relaxed_delay:u64,
    last_relaxed_probe:Option<u64>,
    running:bool,
    unsupported:bool,
}
impl Default for State{
    fn default()->Self{
        Self{owners:BTreeMap::new(),next_id:1,last_change:0,revision:0,attempted:None,low_kib:None,
            last_trim:None,last_trim_revision:0,retired_revision:0,last_trim_retired_revision:0,
            last_trim_anon:None,relaxed_delay:MIN_TRIM_MS,last_relaxed_probe:None,running:false,unsupported:false}
    }
}
impl State{
    fn changed(&mut self,at:u64){
        self.revision=self.revision.wrapping_add(1);
        self.last_change=at;
    }
    fn reset_if_unknown(&mut self,at:u64){
        // A stalled or not-yet-started owner cannot claim earlier idle time.
        if self.owners.values().flatten().any(|s|{let t=s.sample.load(Ordering::Acquire)>>2;t==0||at.saturating_sub(t)>STALE_MS}){self.last_change=at;}
    }
    fn epoch(&self,at:u64)->Option<(u64,u64)>{
        let mut last=self.last_change;
        for signals in self.owners.values(){
            for signal in signals{
                let (busy,recent)=signal.read(at);
                if busy{return None}
                last=last.max(recent);
            }
        }
        (at.saturating_sub(last)>=QUIET_MS).then_some((self.revision,last))
    }
    fn eligible(&self,at:u64)->Option<(u64,u64)>{
        self.epoch(at).filter(|epoch|Some(*epoch)!=self.attempted)
    }
    fn high(&self,anon:u64)->bool{
        // True final native retirement may free formerly-live objects
        // without increasing RSS at all. Give that distinct epoch one
        // absolute-floor-qualified chance even after a connected-idle trim.
        anon>=FLOOR_KIB&&(self.owners.is_empty()||
            self.retired_revision!=self.last_trim_retired_revision||
            !self.low_kib.is_some_and(|low|anon.saturating_sub(low)<DELTA_KIB))
    }
    fn relaxed_epoch(&self,at:u64)->Option<(u64,u64)>{
        if self.owners.is_empty(){return None}
        let mut last=self.last_change;
        for signal in self.owners.values().flatten(){last=last.max(signal.low_work(at)?);}
        (at.saturating_sub(last)>=RELAXED_QUIET_MS).then_some((self.revision,last))
    }
    fn relaxed_probe_due(&self,at:u64)->bool{
        self.last_trim.is_none_or(|t|at.saturating_sub(t)>=MIN_TRIM_MS)&&
            self.last_relaxed_probe.is_none_or(|t|at.saturating_sub(t)>=RELAXED_PROBE_MS)
    }
    fn relaxed_high(&self,at:u64,anon:u64)->bool{
        let delay=if self.revision!=self.last_trim_revision||
            self.last_trim_anon.is_some_and(|rss|anon.saturating_sub(rss)>=RESET_GROWTH_KIB){
                MIN_TRIM_MS
            }else{self.relaxed_delay};
        anon>=RELAXED_FLOOR_KIB&&self.last_trim.is_none_or(|t|at.saturating_sub(t)>=delay)
    }
    fn note_trim(&mut self,at:u64,before:u64,after:Option<u64>){
        let reset=self.revision!=self.last_trim_revision||
            self.last_trim_anon.is_some_and(|rss|before.saturating_sub(rss)>=RESET_GROWTH_KIB);
        let delay=if reset{MIN_TRIM_MS}else{self.relaxed_delay};
        self.relaxed_delay=if after.is_some_and(|a|before.saturating_sub(a)>=GAIN_KIB){
            MIN_TRIM_MS
        }else{delay.saturating_mul(2).min(MAX_TRIM_MS)};
        self.last_trim=Some(at);self.last_trim_revision=self.revision;
        self.last_trim_retired_revision=self.retired_revision;
        self.last_trim_anon=Some(after.unwrap_or(before));
        if let Some(after)=after{self.low_kib=Some(after);}
    }
}
struct Coordinator{state:Mutex<State>,wake:Condvar}
fn coordinator()->&'static Coordinator{
    static C:OnceLock<Coordinator>=OnceLock::new();
    C.get_or_init(||Coordinator{state:Mutex::new(State::default()),wake:Condvar::new()})
}

/// One actual original native logical owner (Normal pair or Game group).
/// Created BEFORE spawning first worker; disposed AFTER all original
/// joins, not on TCP close, individual lane change or Health receipt.
pub(crate) struct Registration{
    id:Option<u64>,
    signals:Vec<Arc<Signal>>,
}
impl Registration{
    pub(crate) fn new(workers:usize)->Self{
        let disabled=Self{id:None,signals:Vec::new()};
        if !enabled()||workers==0{return disabled}
        let c=coordinator();
        let Ok(mut s)=c.state.lock()else{return disabled};
        if s.unsupported{return disabled}
        let id=s.next_id;
        let Some(next)=id.checked_add(1)else{return disabled};
        s.next_id=next;
        let signals:Vec<_>=(0..workers).map(|_|Arc::new(Signal::default())).collect();
        s.owners.insert(id,signals.clone());s.changed(now_ms());
        if !s.running{
            s.running=true;
            if std::thread::Builder::new().name("wbd-idle-reclaim".into()).spawn(maintenance).is_err(){
                // Diagnostic/allocator maintenance must not prevent
                // product startup. Disable this optional work on failure.
                s.running=false;s.unsupported=true;s.owners.remove(&id);
                return disabled
            }
        }
        c.wake.notify_one();
        Self{id:Some(id),signals}
    }
    pub(crate) fn publisher(&self,worker:usize)->Publisher{
        Publisher{signal:self.signals.get(worker).cloned(),next_ns:0,last_work:0,last_cpu:0,sampled:false}
    }
}
impl Drop for Registration{
    fn drop(&mut self){
        let Some(id)=self.id else{return};
        let c=coordinator();
        if let Ok(mut s)=c.state.lock(){
            if s.owners.remove(&id).is_some(){s.changed(now_ms());s.retired_revision=s.revision;c.wake.notify_one();}
        }
    }
}
fn parse_kib(data:&str,key:&str)->Option<u64>{
    data.lines().find_map(|l|l.strip_prefix(key).and_then(|v|v.split_whitespace().next()).and_then(|v|v.parse().ok()))
}
fn resident_anon()->Option<u64>{
    // Called only at a candidate idle epoch, never per packet/active tick.
    std::fs::read_to_string("/proc/self/smaps_rollup").ok().and_then(|s|parse_kib(&s,"Anonymous:"))
        .or_else(||std::fs::read_to_string("/proc/self/status").ok().and_then(|s|parse_kib(&s,"RssAnon:")))
}
fn reclaim()->Option<i32>{
    #[cfg(all(target_os="linux",target_env="gnu"))]
    {Some(unsafe{malloc_trim(0)})}
    #[cfg(target_os="android")]
    {android::reclaim()}
    #[cfg(not(any(all(target_os="linux",target_env="gnu"),target_os="android")))]
    {None}
}
fn maintenance(){
    let c=coordinator();
    let Ok(mut s)=c.state.lock()else{return};
    loop {
        let at=now_ms();
        s.reset_if_unknown(at);
        let strict=s.eligible(at);
        let relaxed=if s.relaxed_probe_due(at){s.relaxed_epoch(at)}else{None};
        if strict.is_some()||relaxed.is_some(){
            if relaxed.is_some(){s.last_relaxed_probe=Some(at);}
            let before=resident_anon();
            let now=now_ms();
            let strict_valid=strict.is_some()&&s.eligible(now)==strict;
            let relaxed_valid=relaxed.is_some()&&s.relaxed_epoch(now)==relaxed;
            if strict_valid||relaxed_valid{
                if strict_valid{s.attempted=strict;}
                if let Some(before)=before{
                    let fast=strict_valid&&s.high(before);
                    // A flat-RSS strict idle epoch can still contain newly freed
                    // pages. Give it the same rate-limited absolute-floor chance.
                    let slow=(strict_valid||relaxed_valid)&&s.relaxed_high(now,before);
                    if fast||slow{
                        let reason=if s.owners.is_empty(){"last_retire"}else if fast{"connected_idle"}
                            else if strict_valid{"connected_flat_idle"}else{"connected_low_work"};
                        let active=s.owners.len();
                        let start=Instant::now();
                        let result=reclaim();
                        let elapsed=start.elapsed().as_micros();
                        let after=resident_anon();
                        if let Some(result)=result{
                            s.note_trim(now_ms(),before,after);
                            eprintln!("H3284_MEMORY_RECLAIM scope=process reason={} active_owners={} busy_owners={} anon_before_kib={} anon_after_kib={} elapsed_us={} result={}",
                                reason,active,if strict_valid{0}else{s.owners.values().filter(|signals|signals.iter().any(|x|x.read(now).0)).count()},
                                before,after.map_or(-1,|x|x as i64),elapsed,result);
                        }else{
                            s.unsupported=true;s.running=false;
                            return
                        }
                    }else if strict_valid{
                        s.low_kib=Some(s.low_kib.map_or(before,|low|low.min(before)));
                    }
                }
                if strict_valid&&s.owners.is_empty(){
                    s.running=false;
                    return
                }
            }
        }
        let Ok((next,_))=c.wake.wait_timeout(s,TICK)else{return};
        s=next;
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn h3284_global_idle_epoch_requires_all_fresh_worker_signals(){
        let a=Arc::new(Signal::default());let b=Arc::new(Signal::default());
        let mut s=State::default();s.owners.insert(1,vec![a.clone()]);s.owners.insert(2,vec![b.clone()]);
        s.changed(1);
        a.publish(25_001,false,false,false);
        assert_eq!(s.eligible(25_001),None); // newly registered, no first heartbeat
        b.publish(25_001,true,true,false);
        assert_eq!(s.eligible(25_001),None);
        a.publish(50_000,false,false,false);b.publish(50_000,false,false,false);
        assert_eq!(s.eligible(50_000),None); // quiet not yet 25s since last busy
        a.publish(50_001,false,false,false);b.publish(50_001,false,false,false);
        let epoch=s.eligible(50_001).unwrap();s.attempted=Some(epoch);
        assert_eq!(s.eligible(50_001),None);
        a.publish(50_100,true,true,false);a.publish(50_200,false,false,false); // missed by maintenance
        b.publish(75_100,false,false,false);a.publish(75_100,false,false,false);
        assert!(s.eligible(75_100).is_some());
        assert_eq!(s.eligible(80_000),None); // heartbeat stale, fail closed
    }
    #[test]
    fn h3284_retirement_is_scoped_and_highwater_does_not_repeat(){
        let a=Arc::new(Signal::default());let b=Arc::new(Signal::default());
        let mut s=State::default();s.owners.insert(1,vec![a]);s.owners.insert(2,vec![b.clone()]);
        s.changed(1);s.owners.remove(&1);s.changed(2);
        b.publish(25_002,true,true,false);
        assert_eq!(s.eligible(25_002),None);
        s.owners.remove(&2);s.changed(25_003);
        assert_eq!(s.eligible(50_002),None);
        assert!(s.eligible(50_003).is_some());
        assert!(!s.high(FLOOR_KIB-1));assert!(s.high(FLOOR_KIB));
        s.low_kib=Some(FLOOR_KIB+40*1024);
        assert!(s.high(FLOOR_KIB)); // retirement releases previously live pages despite flat/falling RSS
        assert!(!s.high(FLOOR_KIB-1));
        s.owners.insert(3,vec![Arc::new(Signal::default())]);
        assert!(!s.high(FLOOR_KIB));
        s.low_kib=Some(FLOOR_KIB);
        assert!(!s.high(FLOOR_KIB+DELTA_KIB-1));assert!(s.high(FLOOR_KIB+DELTA_KIB));
        assert_eq!(parse_kib("Rss: 99 kB\nAnonymous: 33 kB\n","Anonymous:"),Some(33));
    }
    #[test]
    fn h3360_low_work_ping_all_fresh_and_no_heavy_sibling(){
        assert!(!sample_heavy(100,100,101,1_000_100));
        assert!(sample_heavy(0,0,HEAVY_WORK,0));
        assert!(sample_heavy(0,0,0,HEAVY_CPU_NS));
        assert!(!sample_heavy(200,200,0,0)); // saturating reset
        let a=Arc::new(Signal::default());let b=Arc::new(Signal::default());
        let mut s=State::default();
        s.owners.insert(1,vec![a.clone()]);s.owners.insert(2,vec![b.clone()]);s.changed(1);
        // Every second contains a real ping, so strict idle is impossible.
        for t in (1_001..=120_001).step_by(1000){a.publish(t,true,false,false);b.publish(t,false,false,false);}
        assert_eq!(s.eligible(120_001),None);
        assert!(s.relaxed_epoch(120_001).is_some());
        b.publish(120_001,true,true,false);
        assert_eq!(s.relaxed_epoch(120_001),None);
        a.publish(240_001,true,false,false);b.publish(240_001,true,false,true);
        assert_eq!(s.relaxed_epoch(240_001),None); // actual hard backlog
        b.publish(240_001,false,false,false);
        assert!(s.relaxed_epoch(240_001).is_some());
        assert_eq!(s.relaxed_epoch(244_000),None); // stale
    }
    #[test]
    fn h3360_flat_rss_retirement_and_bounded_no_gain_retries(){
        let mut s=State::default();
        s.owners.insert(1,vec![Arc::new(Signal::default())]);s.changed(1);
        let rss=200*1024;
        s.note_trim(1_000,rss,Some(rss));
        assert_eq!(s.relaxed_delay,360_000);
        assert!(!s.high(rss));
        assert!(!s.relaxed_high(181_000,rss)); // no gain backoff
        assert!(s.relaxed_high(361_000,rss)); // same RSS is eligible later
        s.note_trim(361_000,rss,Some(rss));
        assert_eq!(s.relaxed_delay,720_000);
        assert!(!s.relaxed_high(540_999,rss+RESET_GROWTH_KIB));
        assert!(s.relaxed_high(541_000,rss+RESET_GROWTH_KIB));
        s.changed(541_000);s.retired_revision=s.revision;
        assert!(s.high(rss)); // real retirement is an independent strict epoch
        assert!(s.relaxed_high(541_000,rss));
        s.note_trim(541_000,rss,Some(rss-GAIN_KIB));
        assert_eq!(s.relaxed_delay,MIN_TRIM_MS);
        for i in 0..10{s.note_trim(1_000_000+i*MAX_TRIM_MS,rss,Some(rss));}
        assert_eq!(s.relaxed_delay,MAX_TRIM_MS);
        assert!(!s.relaxed_high(u64::MAX,RELAXED_FLOOR_KIB-1));
    }

}
