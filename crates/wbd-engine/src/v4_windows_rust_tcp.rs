//! Windows adapter for the common native client TCP owner.
//! The original TX worker owns TCP state and deadlines; the original RX
//! remains the sole Wintun writer. Only ready business packets cross the
//! existing worker boundary, with actual Wintun and XDP attempt receipts.
use super::*;
use crate::v4_rust_tcp::{client_owner::ClientOwner,ClientOutput,windows_direct_owner::DirectOwner};

const INGRESS_CAP:usize=1024;
const LOCAL_SOFT:usize=256;
const INPUT_TURN:usize=32;
struct Attempt{header:[u8;40],len:usize,at:Instant}
fn attempt(packet:&[u8],at:Instant)->Option<Attempt>{
    if packet.len()<40||packet[0]!=0x45||packet[9]!=6{return None}
    let n=20+usize::from(packet[32]>>4)*4;
    if n>=packet.len()||packet[33]&0x07!=0{return None}
    let mut header=[0;40];header.copy_from_slice(&packet[..40]);
    Some(Attempt{header,len:packet.len(),at})
}
#[derive(Default)]
struct Inbox{
    middle:VecDeque<Vec<u8>>,
    local:Vec<Attempt>,
    dropped:u64,peak:usize,
}
type SharedInbox=Arc<Mutex<Inbox>>;

#[link(name="kernel32")]
unsafe extern "system"{
    fn CreateWaitableTimerExW(attrs:*const c_void,name:*const u16,flags:u32,access:u32)->usize;
    fn SetWaitableTimer(timer:usize,due:*const i64,period:i32,completion:*const c_void,
        arg:*const c_void,resume:i32)->i32;
    fn CloseHandle(handle:usize)->i32;
}
/// A real one-shot high-resolution native deadline, not a polling thread.
/// Millisecond WAIT_ANY timeouts would quantize a 32-MSS 600M pacing turn.
struct DeadlineTimer(usize);
impl DeadlineTimer{
    fn new()->Result<Self,i32>{
        let h=unsafe{CreateWaitableTimerExW(std::ptr::null(),std::ptr::null(),2,0x00100002)};
        if h==0{Err(BAD_STAGE)}else{Ok(Self(h))}
    }
    fn arm(&self,deadline:Option<Instant>)->Result<Option<usize>,i32>{
        let Some(d)=deadline else{return Ok(None)};
        let ticks=d.saturating_duration_since(Instant::now()).as_nanos().div_ceil(100)
            .max(1).min(i64::MAX as u128) as i64;
        if unsafe{SetWaitableTimer(self.0,&-ticks,0,std::ptr::null(),std::ptr::null(),0)}==0{
            return Err(BAD_STAGE)
        }
        Ok(Some(self.0))
    }
}
impl Drop for DeadlineTimer{fn drop(&mut self){unsafe{CloseHandle(self.0)};}}

pub(crate) struct NormalTcp{
    owner:ClientOwner,direct:Option<DirectOwner>,mtu:u16,inbox:SharedInbox,
    middle_ready:VecDeque<Vec<u8>>,local_ready:VecDeque<Vec<u8>>,tunnel_ready:VecDeque<Vec<u8>>,
    local_receipts:Vec<Attempt>,
    timer:DeadlineTimer,generation:u64,carrier:&'static str,
    local_attempts:u64,middle_attempts:u64,middle_copied:u64,parse_errors:u64,
    local_peak:usize,tunnel_peak:usize,
    middle_ack_attempts:u64,middle_ack_copied:u64,middle_batch_count:u64,middle_batch_packets:u64,middle_batch_max:usize,
    probe_next:Option<Instant>,
}
impl NormalTcp{
    #[cfg(test)]
    pub(crate) fn new(mtu:u16,generation:u64)->Result<(Self,TcpRx),i32>{
        Self::with_carrier(mtu,generation,"windows-normal")
    }
    pub(crate) fn with_carrier(mtu:u16,generation:u64,carrier:&'static str)->Result<(Self,TcpRx),i32>{
        let inbox=Arc::new(Mutex::new(Inbox::default()));
        let timer=DeadlineTimer::new()?;
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_START generation={} server=false mtu={} carrier={}",generation,mtu,carrier);
        Ok((Self{owner:ClientOwner::new(mtu,mtu),direct:None,mtu,inbox:Arc::clone(&inbox),
            middle_ready:VecDeque::new(),local_ready:VecDeque::new(),tunnel_ready:VecDeque::new(),
            local_receipts:Vec::new(),
            timer,generation,carrier,local_attempts:0,middle_attempts:0,middle_copied:0,parse_errors:0,
            local_peak:0,tunnel_peak:0,middle_ack_attempts:0,middle_ack_copied:0,middle_batch_count:0,middle_batch_packets:0,middle_batch_max:0,
            probe_next:std::env::var_os("WBD_M0_ACK_PROBE").map(|_|Instant::now())},TcpRx{inbox:Some(inbox),middle:Vec::new(),local:Vec::new()}))
    }
    fn output(&mut self,out:ClientOutput){
        self.local_ready.extend(out.local);self.tunnel_ready.extend(out.tunnel);
        self.local_peak=self.local_peak.max(self.local_ready.len());
        self.tunnel_peak=self.tunnel_peak.max(self.tunnel_ready.len());
    }
    pub(crate) fn can_accept(&self)->bool{
        self.tunnel_ready.len()<BATCH&&self.local_ready.len()<LOCAL_SOFT
    }
    pub(crate) fn local_blocked(&self)->bool{self.local_ready.len()>=LOCAL_SOFT}
    pub(crate) fn pop_tunnel(&mut self)->Option<Vec<u8>>{self.tunnel_ready.pop_front()}
    // After draining already-generated output into a real carrier batch,
    // let that batch settle before reading more application data if the
    // owner still holds authenticated Middle inputs from its previous turn.
    // No ACK classification, new credit, queue, or extra owner service.
    pub(crate) fn settle_before_local(&self,staged:usize)->bool{
        staged!=0&&!self.middle_ready.is_empty()
    }
    pub(crate) fn local(&mut self,ip:&[u8])->bool{
        match self.owner.local(ip){
            Ok(Some(out))=>{self.output(out);true},
            Ok(None)=>false,
            Err(_)=>{self.parse_errors+=1;true},
        }
    }
    pub(crate) fn local_direct(&mut self,ip:&[u8],source:std::net::Ipv4Addr,ifindex:u32,hard:usize)->Result<(),i32>{
        if self.direct.is_none(){
            self.direct=Some(DirectOwner::new(self.mtu,source,ifindex,hard).map_err(|_|BAD_STAGE)?);
        }
        let d=self.direct.as_mut().unwrap();
        match d.local(ip){
            Ok(local)=>self.output(ClientOutput{local,tunnel:Vec::new()}),
            Err(_)=>self.parse_errors+=1,
        }
        Ok(())
    }
    pub(crate) fn direct_wait_handles(&self)->&[usize]{
        if !self.can_accept(){return &[]}
        self.direct.as_ref().map_or(&[],|d|d.handles())
    }
    pub(crate) fn direct_wake(&mut self,shard:usize)->Result<(),i32>{
        self.direct.as_mut().ok_or(BAD_STAGE)?.wake(shard).map_err(|_|BAD_STAGE)
    }
    pub(crate) fn note_batch(&mut self,n:usize){
        if n>0{
            self.middle_batch_count+=1;self.middle_batch_packets+=n as u64;
            self.middle_batch_max=self.middle_batch_max.max(n);
        }
    }
    pub(crate) fn note_middle(&mut self,ip:&[u8],at:Instant,copied:bool)->Result<(),i32>{
        // Generated inner ACK records have no DATA admission receipt. Count
        // actual attempts separately so a core-generated ACK is not confused
        // with a descriptor submitted to the carrier.
        if ip.len()>=40&&ip[0]==0x45&&ip[9]==6&&
            ip.len()==20+usize::from(ip[32]>>4)*4&&ip[33]&0x17==0x10{
            self.middle_ack_attempts+=1;self.middle_ack_copied+=u64::from(copied);
            // Reuse existing retransmission trace, restricted to the main
            // test flow. The actual attempt clock is before XDP submit,
            // accepted-prefix receipt is recorded after submit returns.
            #[cfg(feature="m0_v4_probe")]
            if u16::from_be_bytes([ip[22],ip[23]])==5400&&crate::v4_rust_tcp::m0_trace_enabled(){
                crate::v4_rust_tcp::probe_record!("WBD_M0_RETRANS_TRACE event=win_ack_submit seq={} ack={} src={} dst={} at={:?} completed_at={:?} copied={}",v0=u32::from_be_bytes(ip[24..28].try_into().unwrap()),v1=u32::from_be_bytes(ip[28..32].try_into().unwrap()),v2=u16::from_be_bytes([ip[20],ip[21]]),v3=u16::from_be_bytes([ip[22],ip[23]]),v4=at,v5=Instant::now(),v6=copied);
            }
        }
        if let Some(a)=attempt(ip,at){
            self.middle_attempts+=1;self.middle_copied+=u64::from(copied);
            self.owner.admit_header(false,&a.header,a.len,a.at).map_err(|_|BAD_STAGE)?;
        }
        Ok(())
    }
    pub(crate) fn flush_local(&mut self,send:&SyncSender<Vec<u8>>,wake:&WakeEvent)->Result<bool,i32>{
        let mut moved=0;
        for _ in 0..INPUT_TURN{
            let Some(p)=self.local_ready.pop_front()else{break};
            match send.try_send(p){
                Ok(())=>moved+=1,
                Err(TrySendError::Full(p))=>{self.local_ready.push_front(p);break},
                Err(TrySendError::Disconnected(_))=>return Err(BAD_STAGE),
            }
        }
        if moved!=0{wake.wake().map_err(|_|BAD_STAGE)?;}
        Ok(moved!=0)
    }
    pub(crate) fn pump(&mut self,send:&SyncSender<Vec<u8>>,wake:&WakeEvent)->Result<bool,i32>{
        let mut progressed=self.flush_local(send,wake)?;
        // One batch ownership transfer, not one lock/notification per packet.
        let (ingress_len,ingress_peak,ingress_full)={
            let mut inq=self.inbox.lock().map_err(|_|BAD_STAGE)?;
            // Reuse all existing ready seats after a partial output-limited
            // turn. FIFO order and the same 32-entry capacity are preserved.
            let n=inq.middle.len().min(INPUT_TURN-self.middle_ready.len());
            self.middle_ready.extend(inq.middle.drain(..n));
            // Both existing receipt vectors retain their allocations across
            // turns. Ownership still crosses the same original mutex.
            std::mem::swap(&mut self.local_receipts,&mut inq.local);
            (inq.middle.len(),inq.peak,inq.dropped)
        };
        for a in self.local_receipts.drain(..){
            self.local_attempts+=1;
            let direct=if let Some(d)=self.direct.as_mut(){d.admit(&a.header,a.len,a.at).map_err(|_|BAD_STAGE)?}else{false};
            if !direct{self.owner.admit_header(true,&a.header,a.len,a.at).map_err(|_|BAD_STAGE)?;}
            progressed=true;
        }
        for _ in 0..INPUT_TURN{
            if !self.can_accept(){break}
            let Some(ip)=self.middle_ready.pop_front()else{break};
            match self.owner.middle(&ip){
                Ok(out)=>self.output(out),
                Err(_)=>self.parse_errors+=1,
            }
            progressed=true;
        }
        if self.can_accept(){
            let now=Instant::now();
            let out=self.owner.service(now).map_err(|_|BAD_STAGE)?;
            progressed|=!out.local.is_empty()||!out.tunnel.is_empty();
            self.output(out);
        }
        if self.can_accept(){
            if let Some(d)=self.direct.as_mut(){
                let (local,ready)=d.service(Instant::now()).map_err(|_|BAD_STAGE)?;
                progressed|=ready||!local.is_empty();
                self.output(ClientOutput{local,tunnel:Vec::new()});
            }
        }
        progressed|=self.flush_local(send,wake)?;
        if self.probe_next.is_some_and(|d|Instant::now()>=d){
            let now=Instant::now();self.probe_next=Some(now+Duration::from_secs(1));
            let wall_ns=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
            crate::v4_rust_tcp::probe_record!("WBD_WIN_TCP_SERVICE wall_ns={} ack_attempts={} ack_copied={} batches={} packets={} batch_max={} local_pending={} tunnel_pending={} middle_ready={} ingress_len={} ingress_peak={} ingress_full={}",v0=wall_ns,v1=self.middle_ack_attempts,v2=self.middle_ack_copied,v3=self.middle_batch_count,v4=self.middle_batch_packets,v5=self.middle_batch_max,v6=self.local_ready.len(),v7=self.tunnel_ready.len(),v8=self.middle_ready.len(),v9=ingress_len,v10=ingress_peak,v11=ingress_full);
        }
        Ok(progressed)
    }
    pub(crate) fn wait_event(&self)->Result<Option<usize>,i32>{
        // If a real output slot is blocked, its existing native completion or
        // Wintun writer credit wakes us; never spin on an expired deadline.
        let d=if self.can_accept(){
            self.owner.next_deadline().into_iter().chain(self.direct.as_ref().and_then(|d|d.deadline())).min()
        }else{None};
        self.timer.arm(d)
    }
}
impl Drop for NormalTcp{
    fn drop(&mut self){
        let q=self.inbox.lock().unwrap();
        eprintln!("WBD_WIN_RUST_TCP_STOP generation={} local_attempts={} middle_attempts={} middle_copied={} ingress_full={} parse_errors={} local_peak={} tunnel_peak={} pending_local={} pending_tunnel={} pending_middle={}",
            self.generation,self.local_attempts,self.middle_attempts,self.middle_copied,q.dropped,self.parse_errors,
            self.local_peak,self.tunnel_peak,self.local_ready.len(),self.tunnel_ready.len(),self.middle_ready.len()+q.middle.len());
        eprintln!("WBD_WIN_TCP_SERVICE_STOP ack_attempts={} ack_copied={} batches={} packets={} batch_max={}",
            self.middle_ack_attempts,self.middle_ack_copied,self.middle_batch_count,self.middle_batch_packets,self.middle_batch_max);
        eprintln!("WBD_DUAL_RUST_TCP_OWNER_STOP generation={} flows_and_sockets_dropped=1 carrier={}",self.generation,self.carrier);
    }
}
#[derive(Default)]
pub(crate) struct TcpRx{inbox:Option<SharedInbox>,middle:Vec<Vec<u8>>,local:Vec<Attempt>}
impl TcpRx{
    pub(crate) fn deliver(&mut self,tun:&mut WintunTx,packet:&[u8])->Result<(),i32>{
        if self.capture_middle(packet){return Ok(())}
        tun.deliver_authenticated(packet).map_err(|_|BAD_STAGE)
    }
    // The FEC decoder already owns the delivered frame. Move it into the
    // existing inbox batch instead of making another full payload copy.
    pub(crate) fn deliver_owned(&mut self,tun:&mut WintunTx,packet:Vec<u8>)->Result<(),i32>{
        if self.inbox.is_some()&&is_direct_tcp_ipv4(&packet){
            self.middle.push(packet);
            return Ok(())
        }
        tun.deliver_authenticated(&packet).map_err(|_|BAD_STAGE)
    }
    // Game retains its existing deferred non-TCP Wintun write. Authenticated
    // TCP is handed to the same bounded logical ingress as Normal.
    pub(crate) fn capture_middle(&mut self,packet:&[u8])->bool{
        if self.inbox.is_some()&&is_direct_tcp_ipv4(packet){
            self.middle.push(packet.to_vec());true
        }else{false}
    }
    pub(crate) fn local_attempt(&mut self,packet:&[u8],at:Instant){
        if self.inbox.is_some(){
            if let Some(a)=attempt(packet,at){self.local.push(a)}
        }
    }
    pub(crate) fn publish(&mut self,wake:&WakeEvent)->Result<(),i32>{
        if self.middle.is_empty()&&self.local.is_empty(){return Ok(())}
        let mut q=self.inbox.as_ref().unwrap().lock().map_err(|_|BAD_STAGE)?;
        let n=self.middle.len().min(INGRESS_CAP.saturating_sub(q.middle.len()));
        let lost=self.middle.len()-n;
        q.dropped+=lost as u64;q.middle.extend(self.middle.drain(..n));
        q.peak=q.peak.max(q.middle.len());
        q.local.append(&mut self.local);drop(q);
        // Rejected frames already have their original loss receipt. Release
        // their owned allocations outside the shared mailbox critical section.
        let result=wake.wake().map_err(|_|BAD_STAGE);
        self.middle.clear();
        result
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn native_receipt_is_data_attempt_not_ack_or_control(){
        let mut ip=[0u8;41];ip[0]=0x45;ip[9]=6;ip[32]=0x50;ip[33]=0x10;
        let at=Instant::now();
        assert!(attempt(&ip[..40],at).is_none());
        assert_eq!(attempt(&ip,at).unwrap().len,41);
        ip[33]=0x12;assert!(attempt(&ip,at).is_none());
    }
    #[test]
    fn ready_middle_ingress_is_not_serialized_by_first_output(){
        // Complete IPv4/TCP ACK with valid checksums, no matching local flow.
        // Each real core input generates a RST in tunnel_ready. Old adapter
        // serviced only the first input, even with a whole ready batch.
        let ip=vec![69,0,0,40,0,0,64,0,64,6,110,138,192,0,2,2,10,66,0,2,21,24,156,65,0,0,0,10,0,0,0,20,80,16,255,255,50,23,0,0];
        let (mut owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        let wake=WakeEvent::new_auto().unwrap();
        let (send,_recv)=sync_channel(256);
        for _ in 0..BATCH{rx.middle.push(ip.clone());}
        rx.publish(&wake).unwrap();
        assert!(owner.pump(&send,&wake).unwrap());
        assert_eq!(owner.tunnel_ready.len(),BATCH);
        assert_eq!(owner.parse_errors,0);
        assert!(owner.middle_ready.is_empty());
        assert!(!owner.can_accept());
        assert!(owner.pop_tunnel().is_some());
        assert!(owner.can_accept());
    }
    #[test]
    fn partial_ready_turn_refills_existing_seats(){
        let ip=vec![69,0,0,40,0,0,64,0,64,6,110,138,192,0,2,2,10,66,0,2,21,24,156,65,0,0,0,10,0,0,0,20,80,16,255,255,50,23,0,0];
        let (mut owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        let wake=WakeEvent::new_auto().unwrap();
        let (send,_recv)=sync_channel(256);
        for _ in 0..INPUT_TURN+8{rx.middle.push(ip.clone());}
        rx.publish(&wake).unwrap();
        assert!(owner.pump(&send,&wake).unwrap());
        assert_eq!(owner.middle_ready.len(),INPUT_TURN-BATCH);
        assert_eq!(owner.inbox.lock().unwrap().middle.len(),8);
        assert!(owner.settle_before_local(1));
        assert!(!owner.settle_before_local(0));
        for _ in 0..BATCH{assert!(owner.pop_tunnel().is_some());}
        assert!(owner.pump(&send,&wake).unwrap());
        assert_eq!(owner.inbox.lock().unwrap().middle.len(),0);
        assert_eq!(owner.middle_ready.len(),8);
        assert_eq!(owner.tunnel_ready.len(),BATCH);
        assert!(owner.settle_before_local(BATCH));
        owner.middle_ready.clear();
        assert!(!owner.settle_before_local(BATCH));
        assert_eq!(owner.parse_errors,0);
    }
    #[test]
    fn mailbox_receipts_reuse_existing_allocations_and_preserve_full_prefix(){
        let (mut owner,mut rx)=NormalTcp::new(1389,1).unwrap();
        let wake=WakeEvent::new_auto().unwrap();
        let (send,_recv)=sync_channel(256);
        let mut ip=vec![0u8;41];ip[0]=0x45;ip[9]=6;ip[32]=0x50;ip[33]=0x10;
        for _ in 0..64{rx.local_attempt(&ip,Instant::now());}
        rx.publish(&wake).unwrap();
        assert!(owner.pump(&send,&wake).unwrap());
        let cap=owner.local_receipts.capacity();
        assert!(cap>=64);assert!(owner.local_receipts.is_empty());
        rx.local_attempt(&ip,Instant::now());
        rx.publish(&wake).unwrap();
        assert!(owner.pump(&send,&wake).unwrap());
        assert!(owner.local_receipts.is_empty());
        assert!(owner.inbox.lock().unwrap().local.capacity()>=cap);
        assert_eq!(owner.local_attempts,65);
        {
            let mut q=owner.inbox.lock().unwrap();
            for _ in 0..INGRESS_CAP-1{q.middle.push_back(vec![1]);}
        }
        rx.middle.extend([vec![2],vec![3],vec![4]]);
        rx.publish(&wake).unwrap();
        let q=owner.inbox.lock().unwrap();
        assert_eq!(q.middle.len(),INGRESS_CAP);
        assert_eq!(q.middle.back(),Some(&vec![2]));
        assert_eq!(q.dropped,2);
        assert!(rx.middle.is_empty());
    }
    #[test]
    fn native_one_shot_timer_signals_real_deadline(){
        let timer=DeadlineTimer::new().unwrap();
        let h=timer.arm(Some(Instant::now()+Duration::from_millis(3))).unwrap().unwrap();
        assert!(matches!(io::wait_ready(&[h],1000),Ok(WaitResult::Ready(0))));
    }
}
