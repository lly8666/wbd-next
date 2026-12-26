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
const DELTA_KIB:u64=if cfg!(target_os="android"){0}else{16*1024};
#[cfg(target_os="android")]
const ANDROID_PRESSURE_MS:u64=3_000;
const FLOOR_KIB:u64=if cfg!(target_os="android"){24*1024}else{32*1024};

fn enabled()->bool{
    static ENABLED:OnceLock<bool>=OnceLock::new();
    *ENABLED.get_or_init(||{
        #[cfg(target_os="android")]
        let configured=match std::env::var_os("WBD_H3284_MEMORY_RECLAIM").as_deref(){
            None=>android::default_enabled(), // API >=34 strong-purge candidate only
            Some(v) if v==std::ffi::OsStr::new("1")=>android::supported(),
            _=>false,
        };
        #[cfg(not(target_os="android"))]
        let configured=cfg!(all(target_os="linux",target_env="gnu")) &&
            std::env::var_os("WBD_H3284_MEMORY_RECLAIM").as_deref()!=Some(std::ffi::OsStr::new("0"));
        #[cfg(target_os="android")]
        eprintln!("H3284_MEMORY_RECLAIM_POLICY scope=process enabled={} quiet_ms={} floor_anon_kib={} delta_anon_kib={} tick_ms={} android_pressure_ms={}",
            u8::from(configured),QUIET_MS,FLOOR_KIB,DELTA_KIB,TICK.as_millis(),ANDROID_PRESSURE_MS);
        #[cfg(not(target_os="android"))]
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
    #[cfg(target_os="android")]
    busy_since:AtomicU64,
    #[cfg(target_os="android")]
    last_pressure:AtomicU64,
}
impl Signal {
    fn publish(&self,at:u64,busy:bool){
        if busy{self.last_busy.store(at,Ordering::Release)}
        #[cfg(target_os="android")]
        {
            // Sampled only by this worker at existing ~1s cadence. A lone
            // keepalive/ping plus the 1.5s busy grace is not a pressure
            // epoch. A stale/missing busy sample cannot extend a streak.
            let previous=self.sample.load(Ordering::Relaxed);
            if busy{
                if previous&1==0||at.saturating_sub(previous>>1)>STALE_MS||self.busy_since.load(Ordering::Relaxed)==0{
                    self.busy_since.store(at,Ordering::Relaxed);
                }else if at.saturating_sub(self.busy_since.load(Ordering::Relaxed))>=ANDROID_PRESSURE_MS{
                    self.last_pressure.store(at,Ordering::Release);
                }
            }else{self.busy_since.store(0,Ordering::Relaxed);}
        }
        self.sample.store((at<<1)|u64::from(busy),Ordering::Release);
    }
    fn read(&self,at:u64)->(bool,u64){
        let sample=self.sample.load(Ordering::Acquire);
        let stamp=sample>>1;
        let busy=stamp==0||at.saturating_sub(stamp)>STALE_MS||sample&1!=0;
        (busy,self.last_busy.load(Ordering::Acquire))
    }
}

// Per worker, sampled by an existing owner clock/timer. An unavailable
// registration is a no-op; no thread/clock read for a disabled product.
pub(crate) struct Publisher {
    signal:Option<Arc<Signal>>,
    next_ns:u64,
}
impl Publisher{
    pub(crate) fn due(&mut self,worker_ns:u64)->bool{
        if self.signal.is_none()||worker_ns<self.next_ns{return false}
        self.next_ns=worker_ns.saturating_add(SAMPLE_NS);
        true
    }
    pub(crate) fn observe(&self,busy:bool){
        if let Some(s)=&self.signal{s.publish(now_ms(),busy)}
    }
}
impl Drop for Publisher{fn drop(&mut self){if let Some(s)=&self.signal{s.publish(now_ms(),true)}}}
struct State{
    owners:BTreeMap<u64,Vec<Arc<Signal>>>,
    next_id:u64,
    last_change:u64,
    revision:u64,
    attempted:Option<(u64,u64)>,
    low_kib:Option<u64>,
    #[cfg(target_os="android")]
    android_attempted_pressure:u64,
    running:bool,
    unsupported:bool,
}
impl Default for State{
    fn default()->Self{
        Self{owners:BTreeMap::new(),next_id:1,last_change:0,revision:0,attempted:None,low_kib:None,
            #[cfg(target_os="android")]
            android_attempted_pressure:0,
            running:false,unsupported:false}
    }
}
impl State{
    fn changed(&mut self,at:u64){
        self.revision=self.revision.wrapping_add(1);
        self.last_change=at;
    }
    fn reset_if_unknown(&mut self,at:u64){
        // A stalled or not-yet-started owner cannot claim earlier idle time.
        if self.owners.values().flatten().any(|s|{let t=s.sample.load(Ordering::Acquire)>>1;t==0||at.saturating_sub(t)>STALE_MS}){self.last_change=at;}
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
    #[cfg(target_os="android")]
    fn latest_android_pressure(&self)->u64{
        self.owners.values().flatten().map(|s|s.last_pressure.load(Ordering::Acquire)).max().unwrap_or(0)
    }
    fn high(&self,anon:u64)->bool{
        // True final native retirement may free formerly-live objects
        // without increasing RSS at all. Give that distinct epoch one
        // absolute-floor-qualified chance even after a connected-idle trim.
        #[cfg(target_os="android")]
        {
            // An Android busy-pressure streak may refill pages without a
            // 16MiB delta from the previous purge. Admit once per distinct
            // actually observed sustained pressure, still only after global
            // quiet. A stale heartbeat/registration alone does not rearm it.
            anon>=FLOOR_KIB&&(self.owners.is_empty()||
                self.latest_android_pressure()>self.android_attempted_pressure)
        }
        #[cfg(not(target_os="android"))]
        {
            anon>=FLOOR_KIB&&(self.owners.is_empty()||
                !self.low_kib.is_some_and(|low|anon.saturating_sub(low)<DELTA_KIB))
        }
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
        Publisher{signal:self.signals.get(worker).cloned(),next_ns:0}
    }
}
impl Drop for Registration{
    fn drop(&mut self){
        let Some(id)=self.id else{return};
        let c=coordinator();
        if let Ok(mut s)=c.state.lock(){
            if s.owners.remove(&id).is_some(){s.changed(now_ms());c.wake.notify_one();}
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
        if let Some(epoch)=s.eligible(at){
            let before=resident_anon();
            // Keep the low-frequency registry lock across the final
            // decision and call: no new cold owner registration can be
            // mistaken for an idle owner. Existing workers never take it
            // while publishing; they can receive new work asynchronously,
            // so this remains a best-effort idle decision, not a data pause.
            if s.eligible(now_ms())==Some(epoch){
                s.attempted=Some(epoch);
                if let Some(before)=before{
                    let high=s.high(before);
                    #[cfg(target_os="android")]
                    {s.android_attempted_pressure=s.android_attempted_pressure.max(s.latest_android_pressure());}
                    if high{
                        let active=s.owners.len();
                        let reason=if active==0{"last_retire"}else{"connected_idle"};
                        let start=Instant::now();
                        let result=reclaim();
                        let elapsed=start.elapsed().as_micros();
                        let after=resident_anon();
                        if let Some(result)=result{
                            if let Some(after)=after{s.low_kib=Some(after);}
                            eprintln!("H3284_MEMORY_RECLAIM scope=process reason={} active_owners={} busy_owners=0 anon_before_kib={} anon_after_kib={} elapsed_us={} result={}",
                                reason,active,before,after.map_or(-1,|x|x as i64),elapsed,result);
                        }else{
                            s.unsupported=true;s.running=false;
                            return
                        }
                    }else{
                        // Remember a genuine low-water observation, not
                        // a higher untrimmed idle RSS, for subsequent epochs.
                        s.low_kib=Some(s.low_kib.map_or(before,|low|low.min(before)));
                    }
                }
                if s.owners.is_empty(){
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
        a.publish(25_001,false);
        assert_eq!(s.eligible(25_001),None); // newly registered, no first heartbeat
        b.publish(25_001,true);
        assert_eq!(s.eligible(25_001),None);
        a.publish(50_000,false);b.publish(50_000,false);
        assert_eq!(s.eligible(50_000),None); // quiet not yet 25s since last busy
        a.publish(50_001,false);b.publish(50_001,false);
        let epoch=s.eligible(50_001).unwrap();s.attempted=Some(epoch);
        assert_eq!(s.eligible(50_001),None);
        a.publish(50_100,true);a.publish(50_200,false); // missed by maintenance
        b.publish(75_100,false);a.publish(75_100,false);
        assert!(s.eligible(75_100).is_some());
        assert_eq!(s.eligible(80_000),None); // heartbeat stale, fail closed
    }
    #[cfg(target_os="android")]
    #[test]
    fn h3284_android_new_pressure_requires_streak_not_sparse_or_stale(){
        let a=Arc::new(Signal::default());let mut s=State::default();s.owners.insert(1,vec![a.clone()]);
        s.changed(1);
        a.publish(1_000,true);a.publish(2_000,true);a.publish(3_000,false);
        assert!(!s.high(FLOOR_KIB)); // sparse busy grace is not pressure
        a.publish(4_000,true);a.publish(5_000,true);a.publish(6_000,true);a.publish(7_000,true);
        a.publish(8_000,false);
        assert!(s.high(FLOOR_KIB));
        s.android_attempted_pressure=s.latest_android_pressure();
        assert!(!s.high(FLOOR_KIB+20*1024)); // no repeated trim for same pressure
        s.changed(50_000);a.publish(50_001,false);
        assert!(!s.high(FLOOR_KIB)); // registration/stale clock alone cannot rearm
        a.publish(51_000,true);a.publish(55_000,true);a.publish(56_000,true); // stale gap reset
        assert!(!s.high(FLOOR_KIB));
        a.publish(57_000,true);a.publish(58_000,true);a.publish(59_000,false);
        assert!(s.high(FLOOR_KIB)); // real new pressure with no growth requirement
        assert!(!s.high(FLOOR_KIB-1));
    }
    #[test]
    fn h3284_retirement_is_scoped_and_highwater_does_not_repeat(){
        let a=Arc::new(Signal::default());let b=Arc::new(Signal::default());
        let mut s=State::default();s.owners.insert(1,vec![a]);s.owners.insert(2,vec![b.clone()]);
        s.changed(1);s.owners.remove(&1);s.changed(2);
        b.publish(25_002,true);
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
        #[cfg(not(target_os="android"))]
        {
            s.low_kib=Some(FLOOR_KIB);
            assert!(!s.high(FLOOR_KIB+DELTA_KIB-1));assert!(s.high(FLOOR_KIB+DELTA_KIB));
        }
        assert_eq!(parse_kib("Rss: 99 kB\nAnonymous: 33 kB\n","Anonymous:"),Some(33));
    }
}
