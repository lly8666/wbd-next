//! Shared Windows original-FakeTCP cold candidate carrier. Normal and Game
//! both use the existing native RX/TX workers. No new ring, native thread,
//! or hot Go callback. Only an unmatched cold port enters this mailbox.
use super::*;
use std::sync::atomic::{AtomicBool,AtomicU32,Ordering};
use std::sync::mpsc::{sync_channel,SyncSender};
use std::time::Duration;
use wbd_platform::windows_native_io::WakeEvent;
use super::carrier_io::{WinRx,WinTx};
use wbd_platform::windows_divert_io::{self,DivertScope,DivertRx,DivertTx};
const FRAME_CAP:usize=2304;
const EARLY_CAP:usize=256;
struct DivertCandidate{
    rx:Option<DivertRx>,tx:Option<DivertTx>,
    // A taken RX can only be retired by the original RX worker after its
    // real aggregate loan ends. Never close it on a Go abort thread.
    rx_taken:bool,
}
struct DivertCold{
    scope:DivertScope,
    candidate:Mutex<Option<DivertCandidate>>,
    // Cold exact active/retiring identities; checked before opening B to
    // prevent duplicate kernel capture even after several rotations.
    live:Mutex<[u16;5]>,
}
pub(super) struct NativeColdPort{
    pub(super) port:AtomicU32,
    pub(super) rx:Mutex<VecDeque<Vec<u8>>>,
    changed:std::sync::Condvar,
    pub(super) tx:Mutex<Option<(u16,Vec<u8>,SyncSender<i32>)>>,
    pub(super) tx_pending:AtomicBool,
    pub(super) raw_rx:usize,
    initial_ports:[u16;4],
    flow:GoFlow,
    divert:Option<DivertCold>,
}
impl NativeColdPort{
    pub(super) fn new(raw_rx:usize,initial_ports:[u16;4],flow:GoFlow)->Self{
        Self{port:AtomicU32::new(0),rx:Mutex::new(VecDeque::new()),
            changed:std::sync::Condvar::new(),tx:Mutex::new(None),
            tx_pending:AtomicBool::new(false),raw_rx,initial_ports,flow,divert:None}
    }
    pub(super) fn new_divert(raw_rx:usize,initial_ports:[u16;4],flow:GoFlow)->Result<Self,i32>{
        let scope=unsafe{DivertScope::from_rx(raw_rx)}.map_err(|_|BAD_STAGE)?;
        let mut p=Self::new(raw_rx,initial_ports,flow);
        let live=[initial_ports[0],initial_ports[1],initial_ports[2],initial_ports[3],0];
        p.divert=Some(DivertCold{scope,candidate:Mutex::new(None),live:Mutex::new(live)});Ok(p)
    }
    pub(super) fn is_divert(&self)->bool{self.divert.is_some()}
    // Sole RX worker at the PROBE boundary, after original Go cold reader
    // joined. Transfer unique B ownership into the original RX aggregate.
    pub(super) fn take_divert_rx(&self,port:u16)->Result<Option<WinRx>,i32>{
        let Some(d)=self.divert.as_ref()else{return Ok(None)};
        let mut q=d.candidate.lock().map_err(|_|BAD_STAGE)?;
        if self.port.load(Ordering::Acquire)!=u32::from(port){return Err(INVALID)}
        let c=q.as_mut().ok_or(BAD_STAGE)?;
        let Some(rx)=c.rx.take()else{return Ok(None)};
        c.rx_taken=true;Ok(Some(WinRx::Divert(rx)))
    }
    // Optional actual candidate Health TX proof. The original common
    // SendEx worker retains its own handle and changes only exact port.
    pub(super) fn take_divert_tx(&self,port:u16)->Result<Option<WinTx>,i32>{
        let Some(d)=self.divert.as_ref()else{return Ok(None)};
        let mut q=d.candidate.lock().map_err(|_|BAD_STAGE)?;
        if self.port.load(Ordering::Acquire)!=u32::from(port){return Err(INVALID)}
        Ok(q.as_mut().ok_or(BAD_STAGE)?.tx.take().map(WinTx::Divert))
    }
    // Original RX owner only, after last loan. The C group owns exact
    // independent subhandles, while its opaque Go pointer stays valid.
    pub(super) fn remove_live(&self,port:u16)->Result<(),i32>{
        if let Some(d)=self.divert.as_ref(){
            unsafe{windows_divert_io::remove_live_port(self.raw_rx,port)}.map_err(|_|BAD_STAGE)?;
            let mut candidate=d.candidate.lock().map_err(|_|BAD_STAGE)?;
            if self.port.load(Ordering::Acquire)==u32::from(port){
                if let Some(c)=candidate.as_mut(){c.rx_taken=false;}
            }
            let mut live=d.live.lock().map_err(|_|BAD_STAGE)?;
            if let Some(p)=live.iter_mut().find(|p|**p==port){*p=0;}
            Ok(())
        }else{
            unsafe{wbd_platform::windows_xdp_rx::cold_change_port(self.raw_rx,port,false)}.map_err(|_|BAD_STAGE)
        }
    }
    pub(super) fn offer_rx(&self,port:u16,frame:&[u8]){
        // For WinDivert the original aggregate begins receiving the
        // candidate's raw IP only after its exact B handle is adopted.
        // The cold Go reader owned B before that boundary. Both formats
        // enter the bounded proof mailbox in their original framing.
        self.offer_rx_checked(port,frame,self.is_divert());
    }
    fn offer_rx_checked(&self,port:u16,frame:&[u8],l3:bool){
        if self.port.load(Ordering::Acquire)!=u32::from(port)||frame.len()>FRAME_CAP||
            !carrier::candidate_frame_l3(&self.flow,port,frame,false,l3){return}
        if let Ok(mut q)=self.rx.lock(){
            // Recheck after lock: an aborted cold attempt can no longer
            // receive anything from the old port, including queued frames.
            if self.port.load(Ordering::Acquire)==u32::from(port)&&q.len()<EARLY_CAP{
                q.push_back(frame.to_vec());self.changed.notify_one();
            }
        }
    }
    pub(super) fn read(&self,port:u16,dst:&mut [u8])->i32{
        if let Some(d)=self.divert.as_ref(){
            let Ok(mut q)=d.candidate.lock()else{return -1};
            if self.port.load(Ordering::Acquire)!=u32::from(port)||dst.len()<14{return -1}
            let Some(rx)=q.as_mut().and_then(|c|c.rx.as_mut())else{return -1};
            let n=rx.cold_read(&mut dst[14..]);
            if n<=0{return n}
            let end=14+n as usize;
            if end>dst.len()||!carrier::candidate_frame_l3(&self.flow,port,&dst[14..end],false,true){return 0}
            // The existing Go FakeTCP candidate codec is Ethernet-shaped;
            // synthesize only the cold presentation header, never submit
            // it to WinDivert and never copy live native payloads.
            dst[..12].fill(0);
            dst[12..14].copy_from_slice(&(if self.flow.is_ipv6(){0x86ddu16}else{0x0800u16}).to_be_bytes());
            return end as i32
        }
        let Ok(q)=self.rx.lock()else{return -1};
        let Ok((mut q,_))=self.changed.wait_timeout_while(q,Duration::from_millis(50),|q|
            q.is_empty()&&self.port.load(Ordering::Acquire)==u32::from(port))
            else{return -1};
        if self.port.load(Ordering::Acquire)!=u32::from(port){return -1}
        let Some(frame)=q.pop_front()else{return 0};
        if frame.len()>dst.len(){return -1}
        dst[..frame.len()].copy_from_slice(&frame);frame.len() as i32
    }
    pub(super) fn close(&self,port:u16)->Result<(),i32>{
        if self.port.load(Ordering::Acquire)!=u32::from(port){return Err(INVALID)}
        if let Some(d)=self.divert.as_ref(){
            let mut q=d.candidate.lock().map_err(|_|BAD_STAGE)?;
            if q.as_ref().is_some_and(|c|c.rx_taken){return Err(BAD_STAGE)}
            self.port.store(0,Ordering::Release);q.take();
            self.rx.lock().map_err(|_|BAD_STAGE)?.clear();self.changed.notify_all();return Ok(())
        }
        // No queued TX may run after this point. The original TX worker
        // holds this lock only during one genuine candidate frame send.
        self.detach(port)?;
        unsafe{wbd_platform::windows_xdp_rx::cold_change_port(self.raw_rx,port,false)}
            .map_err(|_|BAD_STAGE)
    }
    // Transfer ownership of the reserved port to a live native path;
    // do not remove its driver bit or reservation.
    pub(super) fn detach(&self,port:u16)->Result<(),i32>{
        if self.port.load(Ordering::Acquire)!=u32::from(port){return Err(INVALID)}
        if let Some(d)=self.divert.as_ref(){
            let mut q=d.candidate.lock().map_err(|_|BAD_STAGE)?;
            if !q.as_ref().is_some_and(|c|c.rx_taken){return Err(BAD_STAGE)}
            let mut live=d.live.lock().map_err(|_|BAD_STAGE)?;
            if live.contains(&port){return Err(INVALID)}
            let slot=live.iter_mut().find(|p|**p==0).ok_or(BAD_STAGE)?;
            *slot=port;
            self.port.store(0,Ordering::Release);q.take();return Ok(())
        }
        let mut tx=self.tx.lock().map_err(|_|BAD_STAGE)?;
        self.port.store(0,Ordering::Release);
        if let Some((_,_,reply))=tx.take(){let _=reply.send(-1);}
        self.tx_pending.store(false,Ordering::Release);
        let mut rx=self.rx.lock().map_err(|_|BAD_STAGE)?;
        rx.clear();self.changed.notify_all();
        Ok(())
    }
    pub(super) fn begin(&self,port:u16)->Result<(),i32>{
        if port==0||self.initial_ports.contains(&port)||self.port.load(Ordering::Acquire)!=0{
            return Err(INVALID)
        }
        if let Some(d)=self.divert.as_ref(){
            let mut q=d.candidate.lock().map_err(|_|BAD_STAGE)?;
            if q.is_some(){return Err(BAD_STAGE)}
            let live=d.live.lock().map_err(|_|BAD_STAGE)?;
            if live.contains(&port)||live.iter().all(|&p|p!=0){return Err(INVALID)}
            let(rx,tx)=d.scope.open_port(port).map_err(|_|BAD_STAGE)?;
            *q=Some(DivertCandidate{rx:Some(rx),tx:Some(tx),rx_taken:false});
            self.port.store(u32::from(port),Ordering::Release);return Ok(())
        }
        // Publish the exact new port after the socket is exclusively held
        // and the existing XDP program can receive it. SYN starts later.
        unsafe{wbd_platform::windows_xdp_rx::cold_change_port(self.raw_rx,port,true)}
            .map_err(|_|BAD_STAGE)?;
        self.port.store(u32::from(port),Ordering::Release);Ok(())
    }
    pub(super) fn send_one(&self,npf:&mut WinTx)->Result<(),i32>{
        if !self.tx_pending.load(Ordering::Acquire){return Ok(())}
        let mut tx=self.tx.lock().map_err(|_|BAD_STAGE)?;
        let Some((port,frame,reply))=tx.take()else{
            self.tx_pending.store(false,Ordering::Release);return Ok(())
        };
        self.tx_pending.store(false,Ordering::Release);
        if self.port.load(Ordering::Acquire)!=u32::from(port){let _=reply.send(-1);return Ok(())}
        let result=npf.send_batch(&[&frame]).map_err(|_|BAD_STAGE)?;
        let _=reply.send(if result.accepted_prefix==1&&result.uncertain_index.is_none(){1}else{-1});
        // No TX credit is a cold candidate miss, not a sibling failure.
        if npf.failed()||result.error.is_some_and(|e|e!=wbd_platform::TxError::WouldBlock){return Err(BAD_STAGE)}
        Ok(())
    }
    // Same original FakeTCP frame and exact accepted driver prefix.
    // Only this cold call waits; the live TX owner never waits on Go.
    pub(super) fn write(&self,port:u16,bytes:&[u8],wake:&WakeEvent)->i32{
        if bytes.len()>FRAME_CAP||!carrier::candidate_frame(&self.flow,port,bytes,true){return -1}
        if let Some(d)=self.divert.as_ref(){
            let Ok(mut q)=d.candidate.lock()else{return -1};
            if self.port.load(Ordering::Acquire)!=u32::from(port){return -1}
            let Some(tx)=q.as_mut().and_then(|c|c.tx.as_mut())else{return -1};
            let Some(ip)=carrier::ethernet(&self.flow,bytes)else{return -1};
            return tx.cold_write(ip)
        }
        let (reply,rx)=sync_channel(1);
        {
            let Ok(mut tx)=self.tx.lock()else{return -1};
            if self.port.load(Ordering::Acquire)!=u32::from(port)||tx.is_some(){return -1}
            *tx=Some((port,bytes.to_vec(),reply));
            self.tx_pending.store(true,Ordering::Release);
        }
        if wake.wake().is_ok(){
            if let Ok(result)=rx.recv_timeout(Duration::from_secs(2)){return result}
        }
        if let Ok(mut q)=self.tx.lock(){
            if q.as_ref().is_some_and(|(p,_,_)|*p==port){
                q.take();self.tx_pending.store(false,Ordering::Release);
            }
        }
        rx.try_recv().unwrap_or(-1)
    }
}

#[cfg(test)]
mod h3357_candidate_mailbox_tests{
    use super::*;
    #[test]
    fn h3357_divert_adopted_raw_ip_reaches_candidate_proof_mailbox(){
        let flow=GoFlow{client_ip:[10,0,0,2],server_ip:[10,0,0,1],
            client_ip6:[0;16],server_ip6:[0;16],client_port:41001,server_port:443};
        let p=NativeColdPort::new(0,[41001,0,0,0],flow);
        p.port.store(41002,Ordering::Release);
        let mut ip=[0u8;40];ip[0]=0x45;ip[2..4].copy_from_slice(&40u16.to_be_bytes());
        ip[9]=6;ip[12..16].copy_from_slice(&flow.server_ip);
        ip[16..20].copy_from_slice(&flow.client_ip);
        ip[20..22].copy_from_slice(&443u16.to_be_bytes());
        ip[22..24].copy_from_slice(&41002u16.to_be_bytes());ip[32]=0x50;
        p.offer_rx_checked(41002,&ip,false);
        p.offer_rx_checked(41001,&ip,true);
        assert!(p.rx.lock().unwrap().is_empty());
        p.offer_rx_checked(41002,&ip,true);
        assert_eq!(p.rx.lock().unwrap().pop_front().unwrap(),ip);
        ip[19]^=1;p.offer_rx_checked(41002,&ip,true);
        assert!(p.rx.lock().unwrap().is_empty());
    }
}
