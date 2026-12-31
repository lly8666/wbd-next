//! Normal make-before-break on the original Wintun RX/TX workers.
//! Linux PLAN028 current/candidate/retiring ordering, adapted to one
//! WinXDP carrier and one pinned Windows OS/WAL anchor. No steady Go I/O.
use super::*;
use super::super::cold_port::NativeColdPort;
const IDLE:u32=0;
const COLD:u32=1;
const PROBE:u32=2;
const PROMOTE:u32=3;
const TX_SWITCHED:u32=4;
const GRACE:u32=5;
const ABORT:u32=6;
const ABORT_TX:u32=7;

#[derive(Clone)]
pub(super) struct NormalPath{
    pub(super) cfg:NormalConfig,
    pub(super) lane:Arc<Mutex<Entry>>,
    pub(super) counters:Arc<Counters>,
    pub(super) sack:bool,
}
struct Paths{
    current:NormalPath,
    candidate:Option<NormalPath>,
    retiring:Option<NormalPath>,
    grace:Duration,
    deadline:Option<Instant>,
}
pub(super) struct NormalRotation{
    transport:NativeColdPort,
    fixed:bool,
    auto_policy:Option<bool>,
    phase:AtomicU32,
    paths:Mutex<Paths>,
    root:Arc<Counters>,
    current_id:AtomicU64,
    candidate_id:AtomicU64,
    retiring_id:AtomicU64,
    last_retired:AtomicU64,
    last_promoted:AtomicU64,
    post_switch_proof:AtomicBool,
    early:Mutex<VecDeque<(u32,Vec<u8>)>>,
}
impl NormalRotation{
    pub(super) fn new(initial:NormalPath,fixed:bool,auto_policy:Option<bool>)->Result<Self,i32>{
        let id=initial.cfg.owner;
        let ports=[initial.cfg.local_port,0,0,0];
        let transport=if initial.cfg.is_l3(){NativeColdPort::new_divert(initial.cfg.rx_capture,ports,initial.cfg.flow)?}
            else{NativeColdPort::new(initial.cfg.rx_capture,ports,initial.cfg.flow)};
        Ok(Self{transport,
            fixed,auto_policy,phase:AtomicU32::new(IDLE),root:Arc::clone(&initial.counters),
            paths:Mutex::new(Paths{current:initial,candidate:None,retiring:None,
                grace:Duration::ZERO,deadline:None}),current_id:AtomicU64::new(id),
            candidate_id:AtomicU64::new(0),retiring_id:AtomicU64::new(0),
            last_retired:AtomicU64::new(0),last_promoted:AtomicU64::new(0),post_switch_proof:AtomicBool::new(false),early:Mutex::new(VecDeque::with_capacity(64))})
    }
    fn phase(&self)->u32{self.phase.load(Ordering::Acquire)}
    pub(super) fn owns(&self,h:u64)->bool{
        h!=0&&[&self.current_id,&self.candidate_id,&self.retiring_id].iter()
            .any(|x|x.load(Ordering::Acquire)==h)
    }
    pub(super) fn begin(&self,port:u16)->Result<(),i32>{
        let paths=self.paths.lock().map_err(|_|BAD_STAGE)?;
        if self.phase()!=IDLE||port==paths.current.cfg.local_port{return Err(BAD_STAGE)}
        self.transport.begin(port)?;
        self.phase.store(COLD,Ordering::Release);Ok(())
    }
    // Go has joined the selected original TLS association's cold reader
    // before calling Stage. The logical epoch stays fixed; the candidate is a
    // new authenticated incarnation with its own native owner and keys.
    fn stage(&self,owner:u64,entry:Arc<Mutex<Entry>>,port:u16,
        tx_seq:u32,rx_seq:u32,sack:bool)->Result<(),i32>{
        let mut p=self.paths.lock().map_err(|_|BAD_STAGE)?;
        if self.phase()!=COLD||self.transport.port.load(Ordering::Acquire)!=u32::from(port)||
            owner==p.current.cfg.owner||tx_seq==0||rx_seq==0{return Err(INVALID)}
        let mut cfg=p.current.cfg;
        let old=p.current.lane.lock().map_err(|_|BAD_STAGE)?;
        let mut e=entry.lock().map_err(|_|BAD_STAGE)?;
        if e.role_server||e.feature7!=self.fixed||e.game_group.is_some()||
            !v3_ready(&e,cfg.epoch,cfg.luid,cfg.ifindex)||
            !carrier::same_path(&old.flow,&e.flow)||e.flow.client_port!=port||
            e.path_mtu!=old.path_mtu||e.path_mtu_is_outer!=old.path_mtu_is_outer||
            e.record_wire_limit!=old.record_wire_limit||e.peer_mss<old.peer_mss||
            e.m2.is_none(){return Err(INVALID)}
        #[cfg(feature="fec2_product_record")]
        if self.fixed&&e.fec2_tx.is_none(){return Err(BAD_STAGE)}
        configure_native_auto(&mut e,self.auto_policy)?;
        m2_outer_quality_start(&mut e,false);
        cfg.flow=e.flow;
        cfg.attach.owner=owner;
        cfg.attach.local_port=port;
        cfg.attach.initial_tx_seq=tx_seq;cfg.attach.initial_rx_seq=rx_seq;
        // RX is live, but do not send B Health while A still owns fresh TX.
        // The original Linux server sends its cold Commit independently.
        drop(e);drop(old);
        let next=NormalPath{cfg,lane:entry,counters:Arc::new(Counters::new(rx_seq,tx_seq)),sack};
        p.candidate=Some(next);
        self.candidate_id.store(owner,Ordering::Release);
        self.phase.store(PROBE,Ordering::Release);Ok(())
    }
    fn candidate(&self)->Result<Option<NormalPath>,i32>{
        Ok(self.paths.lock().map_err(|_|BAD_STAGE)?.candidate.clone())
    }
    fn candidate_ready(&self,port:u16)->Result<bool,i32>{
        if self.phase()!=PROBE{return Ok(false)}
        let p=self.candidate()?.ok_or(BAD_STAGE)?;
        if p.cfg.local_port!=port{return Err(INVALID)}
        let e=p.lane.lock().map_err(|_|BAD_STAGE)?;
        let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
        // No old lane or TCP ACK can authorize this distinct incarnation.
        Ok(!m.health.peer_retired()&&(m.verified_peer_health||p.counters.rx_delivered.load(Ordering::Acquire)>0))
    }
    fn request_promote(&self,port:u16,grace_ms:u32)->Result<u64,i32>{
        if !(10000..=20000).contains(&grace_ms)||!self.candidate_ready(port)?{return Err(BAD_STAGE)}
        let mut p=self.paths.lock().map_err(|_|BAD_STAGE)?;
        if self.phase()!=PROBE{return Err(BAD_STAGE)}
        let next=p.candidate.as_ref().ok_or(BAD_STAGE)?;
        let id=next.cfg.owner;
        if self.transport.is_divert(){
            let health=next.lane.lock().map_err(|_|BAD_STAGE)?.m2.as_ref().is_some_and(|m|m.verified_peer_health);
            eprintln!("WBD_WINDOWS_NORMAL_MBB_CANDIDATE_PROVEN owner={} port={} authenticated_health={} actual_rx_business={} carrier={}",
                id,port,u8::from(health),next.counters.rx_delivered.load(Ordering::Acquire),if next.cfg.is_l3(){"divert"}else{"xdp"});
            self.post_switch_proof.store(false,Ordering::Release);
        }
        p.grace=Duration::from_millis(u64::from(grace_ms));
        self.phase.store(PROMOTE,Ordering::Release);Ok(id)
    }
    /// TX owner changes at a settled batch boundary; no prior ACK, repair
    /// or old RX completion is a gate for fresh business on the successor.
    pub(super) fn tx_turn(&self,npf:&mut NativeTx,ip_id:&mut u16,
        wake_rx:&WakeEvent)->Result<(Option<NormalPath>,bool),i32>{
        match self.phase(){
            COLD=>{if !self.transport.is_divert(){self.transport.send_one(npf)?;}Ok((None,false))},
            PROMOTE=>{
                let mut p=self.paths.lock().map_err(|_|BAD_STAGE)?;
                if self.transport.is_divert(){
                    let port=p.candidate.as_ref().ok_or(BAD_STAGE)?.cfg.local_port;
                    // All A send receipts settled; only the sole TX worker
                    // changes the exact authorized physical source port.
                    npf.divert_replace_port(p.current.cfg.local_port,port).map_err(|_|BAD_STAGE)?;
                }
                let next=p.candidate.take().ok_or(BAD_STAGE)?;
                let old=std::mem::replace(&mut p.current,next.clone());
                self.retiring_id.store(old.cfg.owner,Ordering::Release);
                self.current_id.store(next.cfg.owner,Ordering::Release);
                self.candidate_id.store(0,Ordering::Release);
                // A retiring owner must not replace the successor's GUI
                // samples. Both still keep their own authenticated counters.
                if let Ok(e)=old.lane.lock(){m2_outer_quality_visibility(&e,false);}
                p.retiring=Some(old);
                // Grace starts at actual TX publication, not at timer due
                // or candidate TLS start. RX observes this same deadline.
                p.deadline=Some(Instant::now()+p.grace);
                self.phase.store(TX_SWITCHED,Ordering::Release);
                drop(p);
                // Last A batch is already submitted on this same carrier.
                // Publish B's existing cold Health only at this TX handoff:
                // Linux can now retire A without cutting off new A uplink.
                {
                    let mut e=next.lane.lock().map_err(|_|BAD_STAGE)?;
                    m2_outer_quality_visibility(&e,true);
                    e.m2.as_mut().ok_or(BAD_STAGE)?.health.arm_client_cold_ready(m2_clock().0);
                }
                // Use the original ready-only control path. If no TX credit,
                // the ordinary new owner turn services the same due Health.
                send_control(&next.cfg,&next.lane,npf,&next.counters,ip_id)?;
                let _=wake_rx.wake();
                Ok((Some(next),true))
            },
            ABORT=>{self.phase.store(ABORT_TX,Ordering::Release);let _=wake_rx.wake();Ok((None,false))},
            _=>Ok((None,false)),
        }
    }
    fn rx_candidate(&self)->Result<Option<NormalPath>,i32>{
        let p=self.paths.lock().map_err(|_|BAD_STAGE)?;
        Ok(if self.phase()==TX_SWITCHED{Some(p.current.clone())}else{p.candidate.clone()})
    }
    fn finish_rx_switch(&self,port:u16)->Result<(),i32>{
        self.transport.detach(port)?;
        let p=self.paths.lock().map_err(|_|BAD_STAGE)?;
        self.last_promoted.store(p.current.cfg.owner,Ordering::Release);
        self.phase.store(GRACE,Ordering::Release);
        eprintln!("WBD_WINDOWS_NORMAL_MBB_PROMOTED old_owner={} new_owner={} old_rx_alive=1 same_wintun=1 grace_ms={}",
            self.retiring_id.load(Ordering::Acquire),p.current.cfg.owner,p.grace.as_millis());
        Ok(())
    }
    /// A replay-unique B record following actual B TX proves both
    /// directions of the new carrier. No generated app DATA while idle.
    pub(super) fn active_tx_proven(&self,owner:u64,c:&Counters)->bool{
        self.transport.is_divert()&&self.phase()==GRACE&&self.current_id.load(Ordering::Acquire)==owner
            &&!self.post_switch_proof.load(Ordering::Acquire)
            &&proof_sufficient(c.tx_copied.load(Ordering::Acquire),c.feedback_outer_bytes.load(Ordering::Acquire),true)
    }
    pub(super) fn note_active_verified(&self,owner:u64,c:&Counters){
        if !self.transport.is_divert()||self.phase()!=GRACE||self.current_id.load(Ordering::Acquire)!=owner
            ||self.post_switch_proof.load(Ordering::Acquire){return}
        let data=c.tx_copied.load(Ordering::Acquire);
        let control=c.feedback_outer_bytes.load(Ordering::Acquire);
        if !proof_sufficient(data,control,true){return}
        if !self.post_switch_proof.swap(true,Ordering::AcqRel){
            eprintln!("WBD_WINDOWS_NORMAL_MBB_B_PROVEN owner={} actual_tx_data={} actual_tx_control_bytes={} actual_rx_business={} authenticated_post_switch_rx=1",
                owner,data,control,c.rx_delivered.load(Ordering::Acquire));
        }
    }
    fn retire_due(&self)->bool{
        self.phase()==GRACE&&(!self.transport.is_divert()||self.post_switch_proof.load(Ordering::Acquire))
            &&self.paths.lock().is_ok_and(|p|p.deadline.is_some_and(|d|Instant::now()>=d))
    }
    fn finish_retirement(&self)->Result<(),i32>{
        let mut p=self.paths.lock().map_err(|_|BAD_STAGE)?;
        let old=p.retiring.take().ok_or(BAD_STAGE)?;
        self.transport.remove_live(old.cfg.local_port)?;
        self.fold(&old.counters);
        p.deadline=None;
        self.retiring_id.store(0,Ordering::Release);
        self.last_retired.store(old.cfg.owner,Ordering::Release);
        self.phase.store(IDLE,Ordering::Release);
        eprintln!("WBD_WINDOWS_NORMAL_MBB_OLD_RX_RETIRED owner={} old_port={} native_rx_joined=1",
            old.cfg.owner,old.cfg.local_port);
        Ok(())
    }
    fn finish_abort(&self)->Result<(),i32>{
        let mut p=self.paths.lock().map_err(|_|BAD_STAGE)?;
        if let Some(c)=p.candidate.take(){
            self.transport.close(c.cfg.local_port)?;
            self.fold(&c.counters);
        }else{return Err(BAD_STAGE)}
        self.candidate_id.store(0,Ordering::Release);
        self.early.lock().map_err(|_|BAD_STAGE)?.clear();
        self.phase.store(IDLE,Ordering::Release);Ok(())
    }
    pub(super) fn rx_wait_ms(&self)->u32{
        if matches!(self.phase(),PROBE|PROMOTE|TX_SWITCHED)&&
            self.transport.rx.lock().is_ok_and(|q|!q.is_empty()){return 1}
        if self.phase()!=GRACE{return u32::MAX}
        self.paths.lock().ok().and_then(|p|p.deadline).map_or(u32::MAX,|d|{
            let remaining=d.saturating_duration_since(Instant::now());
            if self.transport.is_divert()&&remaining.is_zero()&&!self.post_switch_proof.load(Ordering::Acquire){return u32::MAX}
            remaining.as_millis().max(1).min(u128::from(u32::MAX-1)) as u32
        })
    }
    fn fold(&self,c:&Arc<Counters>){
        if Arc::ptr_eq(c,&self.root){return}
        // Only after RX/TX have relinquished this path. Preserve original
        // lifetime business and wire accounting across arbitrary renewals.
        macro_rules! add{($($f:ident),*)=>{$(
            self.root.$f.fetch_add(c.$f.load(Ordering::Relaxed),Ordering::Relaxed);
        )*}}
        add!(tx_copied,cipher_outside_lock,rx_delivered,rx_tx_notify_attempts,
            tx_after_rx,rejected,skipped_ipv6,fresh_outer_bytes,
            startup_pad_npf_bytes,startup_pad_npf_records,feedback_outer_bytes,
            repair_outer_bytes,repair_uncertain_bytes,pure_ack_outer_bytes,repair_packets);
    }
    pub(super) fn snapshot(&self)->WbdWinNativeStatsV1{
        let Ok(p)=self.paths.lock()else{return self.root.snapshot()};
        let mut out=self.root.snapshot();
        for path in std::iter::once(&p.current).chain(p.candidate.iter()).chain(p.retiring.iter()){
            if Arc::ptr_eq(&path.counters,&self.root){continue}
            let c=path.counters.snapshot();
            out.tx_copied+=c.tx_copied;out.rx_delivered+=c.rx_delivered;
            out.tx_after_rx+=c.tx_after_rx;out.rejected+=c.rejected;
        }
        out
    }
    pub(super) fn mark_stop(&self){
        if let Ok(p)=self.paths.lock(){
            for path in std::iter::once(&p.current).chain(p.candidate.iter()).chain(p.retiring.iter()){
                path.counters.stopping.store(true,Ordering::Release);
            }
        }
    }
    pub(super) fn finish_stop(&self){
        if let Ok(p)=self.paths.lock(){
            for path in std::iter::once(&p.current).chain(p.candidate.iter()).chain(p.retiring.iter()){
                self.fold(&path.counters);
            }
        }
    }
}
fn proof_sufficient(tx_data:u64,tx_control:u64,authenticated_rx:bool)->bool{
    authenticated_rx&&(tx_data!=0||tx_control!=0)
}
#[cfg(test)]
#[test]
fn h3357_normal_retirement_requires_positive_tx_and_auth_rx(){
    assert!(!proof_sufficient(0,0,true));assert!(!proof_sufficient(1,1,false));
    assert!(proof_sufficient(0,1,true));assert!(proof_sufficient(1,0,true));
}
struct RxPath{path:NormalPath,ack:PresentationAck}
impl RxPath{
    fn new(path:NormalPath)->Self{
        let ack=PresentationAck::new(path.cfg.initial_rx_seq);Self{path,ack}
    }
    fn receive(&mut self,packet:&[u8],tun:&mut WintunTx,plain:&mut [u8;MAX_IPV4],
        wake:&WakeEvent,fixed:bool,dns:Option<&Arc<Mutex<TunnelDnsMap>>>,tcp_rx:&mut TcpRx)->Result<(),i32>{
        let cfg=&self.path.cfg;
        let trusted=carrier::Rx::new(&cfg.flow,cfg.path_mtu as usize,PacketPersona::Legacy);
        let Ok(data)=trusted.data(packet)else{return Ok(())};
        if open_and_deliver(cfg,&self.path.lane,tun,&self.path.counters,&mut self.ack,
            data.seq32,data.ciphertext,plain,fixed,dns,tcp_rx)?{
            flush_tx_wake(wake,&self.path.counters);
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct RotationRx{candidate:Option<RxPath>,retiring:Option<RxPath>}
impl RotationRx{
    pub(super) fn turn(&mut self,r:&NormalRotation,cfg:&mut NormalConfig,
        lane:&mut Arc<Mutex<Entry>>,counters:&mut Arc<Counters>,ack:&mut PresentationAck,npf:&mut NativeRx,
        sack:&mut bool,tun:&mut WintunTx,plain:&mut [u8;MAX_IPV4],wake:&WakeEvent,
        dns:Option<&Arc<Mutex<TunnelDnsMap>>>,tcp_rx:&mut TcpRx)->Result<bool,i32>{
        let phase=r.phase();
        if matches!(phase,PROBE|PROMOTE|TX_SWITCHED){
            if self.candidate.is_none(){
                if let Some(p)=r.rx_candidate()?{
                    if r.transport.is_divert(){
                        let mut driver=r.transport.take_divert_rx(p.cfg.local_port)?.ok_or(BAD_STAGE)?;
                        npf.adopt_divert(&mut driver).map_err(|_|BAD_STAGE)?;
                    }
                    self.candidate=Some(RxPath::new(p));
                }
            }
            if let Some(p)=self.candidate.as_mut(){
                for _ in 0..64{
                    let row=r.early.lock().map_err(|_|BAD_STAGE)?.pop_front();
                    let Some((seq,wire))=row else{break};
                    if open_and_deliver(&p.path.cfg,&p.path.lane,tun,&p.path.counters,&mut p.ack,
                        seq,&wire,plain,r.fixed,dns,tcp_rx)?{flush_tx_wake(wake,&p.path.counters);}
                }
                for _ in 0..32{
                    let frame=r.transport.rx.lock().map_err(|_|BAD_STAGE)?.pop_front();
                    let Some(frame)=frame else{break};
                    if let Some(ip)=carrier::ip_packet(&p.path.cfg.flow,&frame,p.path.cfg.is_l3()){p.receive(ip,tun,plain,wake,r.fixed,dns,tcp_rx)?;}
                }
            }
        }
        if r.phase()==TX_SWITCHED&&r.transport.rx.lock().map_err(|_|BAD_STAGE)?.is_empty(){
            let Some(next)=self.candidate.take()else{return Ok(false)};
            let old=NormalPath{cfg:*cfg,lane:Arc::clone(lane),counters:Arc::clone(counters),sack:*sack};
            let old_ack=std::mem::replace(ack,next.ack);
            *cfg=next.path.cfg;*lane=next.path.lane;*counters=next.path.counters;*sack=next.path.sack;
            self.retiring=Some(RxPath{path:old,ack:old_ack});
            r.finish_rx_switch(cfg.local_port)?;return Ok(true)
        }
        if r.retire_due(){self.retiring.take();r.finish_retirement()?;}
        if r.phase()==ABORT_TX{
            if let Some(c)=self.candidate.take(){
                if r.transport.is_divert(){r.transport.remove_live(c.path.cfg.local_port)?;}
            }
            r.finish_abort()?;
        }
        Ok(false)
    }
    pub(super) fn other(&mut self,r:&NormalRotation,active:u16,packet:&[u8],frame:&[u8],
        tun:&mut WintunTx,plain:&mut [u8;MAX_IPV4],wake:&WakeEvent,
        dns:Option<&Arc<Mutex<TunnelDnsMap>>>,tcp_rx:&mut TcpRx)->Result<bool,i32>{
        let Some(port)=carrier::destination_port(packet)else{return Ok(false)};
        if port==active{return Ok(false)}
        for path in self.candidate.iter_mut().chain(self.retiring.iter_mut()){
            if path.path.cfg.local_port==port{
                path.receive(packet,tun,plain,wake,r.fixed,dns,tcp_rx)?;return Ok(true)
            }
        }
        // During TLS (or one genuine RX batch racing Stage) only the
        // distinct reserved port enters the shared bounded cold mailbox.
        r.transport.offer_rx(port,frame);Ok(true)
    }
}
fn get(h:u64)->Result<(Arc<NormalRotation>,Arc<WakeEvent>,Arc<WakeEvent>),i32>{
    let map=active().lock().map_err(|_|BAD_STAGE)?;
    let s=map.get(&h).ok_or(UNKNOWN)?;
    if s.counters.stopping.load(Ordering::Acquire)||s.counters.worker_error.load(Ordering::Acquire)!=0{
        return Err(BAD_STAGE)
    }
    Ok((s.rotation.clone().ok_or(INVALID)?,Arc::clone(&s.tx_notify),Arc::clone(&s.rx_notify)))
}
fn wake_both(tx:&WakeEvent,rx:&WakeEvent)->Result<(),i32>{
    tx.wake().map_err(|_|BAD_STAGE)?;rx.wake().map_err(|_|BAD_STAGE)?;Ok(())
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_normal_candidate_port(h:u64,port:u16,add:u32)->i32{
    let (r,tx,rx)=match get(h){Ok(v)=>v,Err(e)=>return e};
    let result=(||->Result<(),i32>{
        if add==1{return r.begin(port)}
        if add!=0||r.transport.port.load(Ordering::Acquire)!=u32::from(port){return Err(INVALID)}
        if r.phase()==COLD{
            r.transport.close(port)?;r.phase.store(IDLE,Ordering::Release);return Ok(())
        }
        if r.phase()!=PROBE{return Err(BAD_STAGE)}
        r.phase.store(ABORT,Ordering::Release);wake_both(&tx,&rx)?;
        let until=Instant::now()+Duration::from_secs(4);
        while r.phase()!=IDLE{
            if Instant::now()>=until{return Err(STOP_INCOMPLETE)}
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    })();
    result.map_or_else(|e|e,|()|OK)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_normal_candidate_read(h:u64,port:u16,dst:*mut u8,cap:usize)->i32{
    if dst.is_null()||cap==0||cap>4096{return -1}
    let Ok((r,_,_))=get(h)else{return -1};
    if r.phase()!=COLD{return -1}
    r.transport.read(port,unsafe{std::slice::from_raw_parts_mut(dst,cap)})
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_normal_candidate_write(h:u64,port:u16,frame:*const u8,len:usize)->i32{
    if frame.is_null()||len<54||len>2304{return -1}
    let Ok((r,tx,_))=get(h)else{return -1};
    if r.phase()!=COLD{return -1}
    r.transport.write(port,unsafe{std::slice::from_raw_parts(frame,len)},&tx)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_normal_candidate_stage(h:u64,owner:u64,port:u16,tx_seq:u32,rx_seq:u32,sack:u32)->i32{
    if sack>1{return INVALID}
    let entry=match lookup(owner){Ok(v)=>v,Err(e)=>return e};
    let (r,tx,rx)=match get(h){Ok(v)=>v,Err(e)=>return e};
    match r.stage(owner,entry,port,tx_seq,rx_seq,sack==1).and_then(|()|wake_both(&tx,&rx)){
        Ok(())=>OK,Err(e)=>e,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_normal_candidate_early(h:u64,port:u16,seq:u32,wire:*const u8,len:usize)->i32{
    if wire.is_null()||len<31||len>2048{return INVALID}
    let (r,_,rx)=match get(h){Ok(v)=>v,Err(e)=>return e};
    if r.phase()!=PROBE||r.transport.port.load(Ordering::Acquire)!=u32::from(port){return BAD_STAGE}
    let Ok(mut q)=r.early.lock()else{return BAD_STAGE};
    if q.len()>=64{return FULL}
    q.push_back((seq,unsafe{std::slice::from_raw_parts(wire,len)}.to_vec()));drop(q);
    if rx.wake().is_err(){return BAD_STAGE}OK
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_normal_candidate_ready(h:u64,port:u16)->i32{
    let Ok((r,_,_))=get(h)else{return -1};
    r.candidate_ready(port).map_or(-1,i32::from)
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_normal_candidate_promote(h:u64,port:u16,grace_ms:u32)->i32{
    let (r,tx,rx)=match get(h){Ok(v)=>v,Err(e)=>return e};
    let id=match r.request_promote(port,grace_ms){Ok(v)=>v,Err(e)=>return e};
    if let Err(e)=wake_both(&tx,&rx){return e}
    let until=Instant::now()+Duration::from_secs(4);
    while r.last_promoted.load(Ordering::Acquire)!=id{
        if Instant::now()>=until{return STOP_INCOMPLETE}
        thread::sleep(Duration::from_millis(10));
    }
    OK
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_normal_candidate_retired(h:u64,owner:u64)->i32{
    let Ok((r,_,_))=get(h)else{return -1};
    i32::from(owner!=0&&r.last_retired.load(Ordering::Acquire)==owner)
}
