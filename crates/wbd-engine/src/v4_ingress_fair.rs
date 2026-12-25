//! Original H2372 IPv4 flow identity, shared by Linux pending admission
//! and Windows bounded ready-batch service. No extra flow map or timer.
pub(crate) fn flow_key(ip:&[u8])->Option<[u8;13]>{
    if ip.len()<24||ip[0]>>4!=4||!matches!(ip[9],6|17){return None}
    let h=usize::from(ip[0]&15)*4;
    if h<20||ip.len()<h+4||u16::from_be_bytes([ip[6],ip[7]])&0x3fff!=0{return None}
    let mut k=[0;13];
    k[0]=ip[9];k[1..9].copy_from_slice(&ip[12..20]);
    k[9..13].copy_from_slice(&ip[h..h+4]);
    Some(k)
}

// Wintun owns the unread ring, so only already-ready packets can be
// reordered. At a full service quantum, interleave flows by occurrence
// rank; preserve each flow's FIFO. No drop, waiting, allocation or priority
// by protocol/port. Unknown/fragment traffic retains its original slots.
#[cfg(any(target_os="windows",test))]
pub(crate) fn ready_order<const N:usize>(keys:[Option<[u8;13]>;N],count:usize)
    ->[usize;N]{
    let mut order=std::array::from_fn(|i|i);
    if count!=N{return order}
    let mut rank=[0usize;N];
    for i in 0..N{
        if let Some(k)=keys[i]{
            rank[i]=keys[..i].iter().filter(|v|**v==Some(k)).count();
        }
    }
    // Stable insertion over known slots only; sparse first occurrences
    // precede the second occurrence of any busy flow.
    for i in 1..N{
        if keys[i].is_none(){continue}
        let item=order[i];
        let mut j=i;
        while let Some(prev)=(0..j).rev().find(|&k|keys[k].is_some()){
            if rank[order[prev]]<=rank[item]{break}
            order[j]=order[prev];j=prev;
        }
        order[j]=item;
    }
    order
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn fair_ready_full_keeps_fifo_and_unknown_slots(){
        let a=Some([1;13]);let b=Some([2;13]);let c=Some([3;13]);
        assert_eq!(ready_order([a,a,a,b,a,c],6),[0,3,5,1,2,4]);
        assert_eq!(ready_order([a,a,None,b,a,c],6),[0,3,2,5,1,4]);
        assert_eq!(ready_order([a,a,a,b,a,c],4),[0,1,2,3,4,5]);
    }
    #[test]
    fn fair_ready_key_distinguishes_ports_and_fragments(){
        let mut a=[0u8;40];a[0]=0x45;a[9]=6;a[12]=10;a[16]=20;
        let mut b=a;b[21]=1;
        assert_ne!(flow_key(&a),flow_key(&b));
        b[6]=0x20;assert_eq!(flow_key(&b),None);
    }
}


// Shared work-credit policy for the existing logical owner. Work includes a
// per-packet cost as well as payload bytes, not an application Mbps cap.
// Both TCP directions keep FIFO within their own sequence-space ingress.
// The Middle class is authenticated inner TCP (not a claim of ACK-only).
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum WorkClass{Middle=0,Local=1,Elastic=2}
impl WorkClass{
    fn from_index(i:usize)->Self{[Self::Middle,Self::Local,Self::Elastic][i]}
}
#[inline]
pub(crate) fn source_class(ip:&[u8])->WorkClass{
    if ip.len()>=20&&ip[0]>>4==4&&ip[0]&15>=5&&ip[9]==17{WorkClass::Elastic}else{WorkClass::Local}
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct WorkMeta{pub(crate) class:WorkClass,pub(crate) cost:usize,key:Option<[u8;13]>}
impl WorkMeta{
    pub(crate) fn packet(class:WorkClass,len:usize,key:Option<[u8;13]>)->Self{
        Self{class,cost:1+len.div_ceil(1024),key}
    }
    pub(crate) fn source(ip:&[u8])->Self{Self::packet(source_class(ip),ip.len(),flow_key(ip))}
}
// A class consumes a bounded quantum of actual service work, then rotates.
// Empty classes lend their entire unused service immediately. One jumbo
// source may exceed a quantum; it is still one existing indivisible source.
// No wall clock, timer, rate estimator or new congestion controller.
#[derive(Default)]
pub(crate) struct ServiceTurn{next:usize,spent:usize,work:[u64;3]}
impl ServiceTurn{
    #[inline]
    pub(crate) fn choose(&self,ready:[bool;3])->Option<WorkClass>{
        (0..3).map(|i|(self.next+i)%3).find(|&i|ready[i]).map(WorkClass::from_index)
    }
    #[inline]
    pub(crate) fn charge(&mut self,meta:WorkMeta){
        let i=meta.class as usize;
        if i!=self.next{self.next=i;self.spent=0;}
        self.work[i]+=meta.cost as u64;
        self.spent+=meta.cost;
        if self.spent>=24{self.next=(i+1)%3;self.spent=0;}
    }
    pub(crate) fn work(&self)->[u64;3]{self.work}
}

#[cfg(all(any(target_os="linux",target_os="android"),any(feature="m0_v4_embedded_go",test)))]
pub(crate) mod mailbox{
    use super::*;
    use std::{collections::VecDeque,sync::{Arc,Mutex,Condvar,atomic::{AtomicBool,AtomicUsize,Ordering},mpsc::{self,TrySendError,TryRecvError,RecvTimeoutError}},time::{Duration,Instant}};
    #[derive(Clone,Copy,Debug,Eq,PartialEq)]
    pub(crate) enum OfferError{Full,Disconnected}
    struct Item<T>{meta:WorkMeta,packet:T}
    // H3165 measurement only. No timer, worker or per-packet log; the
    // existing mutex boundaries count real admission and dequeue activity.
    struct QueuePulse{
        origin:Instant,last:Instant,ops:u64,peak:usize,class_peak:[usize;3],
        rows:Vec<(u64,usize,usize,[usize;3],[usize;3],[u64;3],[u64;3],[u64;3],u64)>,truncated:u64,
    }
    impl QueuePulse{
        fn new()->Self{let now=Instant::now();Self{origin:now,last:now,ops:0,peak:0,class_peak:[0;3],rows:Vec::with_capacity(16000),truncated:0}}
        fn print(self){
            eprintln!("H3165_QUEUE_ORIGIN origin={:?} rows={} truncated={}",self.origin,self.rows.len(),self.truncated);
            for (us,count,peak,classes,class_peak,admitted,served,refused,evicted) in self.rows{
                eprintln!("H3165_QUEUE_PULSE us={} count={} peak={} classes={:?} class_peak={:?} admitted={:?} served={:?} refused={:?} evicted={}",us,count,peak,classes,class_peak,admitted,served,refused,evicted);
            }
        }
    }
    struct State<T>{
        ready:[VecDeque<Item<T>>;3],count:usize,live:bool,turn:ServiceTurn,
        peak:usize,admitted:[u64;3],served:[u64;3],refused:[u64;3],evicted:u64,pulse:Option<QueuePulse>,
    }
    impl<T> State<T>{
        fn note_pulse(&mut self,force:bool){
            let Some(p)=self.pulse.as_mut()else{return};
            let classes=std::array::from_fn(|i|self.ready[i].len());
            p.peak=p.peak.max(self.count);
            for i in 0..3{p.class_peak[i]=p.class_peak[i].max(classes[i]);}
            p.ops+=1;
            if !force&&p.ops&31!=0{return}
            let now=Instant::now();
            if !force&&now.duration_since(p.last)<Duration::from_millis(5){return}
            p.last=now;
            if p.rows.len()<16000{
                p.rows.push((now.duration_since(p.origin).as_micros() as u64,self.count,p.peak,classes,p.class_peak,self.admitted,self.served,self.refused,self.evicted));
            }else{p.truncated+=1}
            p.peak=self.count;p.class_peak=classes;
        }
    }
    pub(crate) struct Shared<T>{
        capacity:usize,meta:fn(&T)->WorkMeta,state:Mutex<State<T>>,senders:AtomicUsize,wake:Condvar,
        elastic_ready:AtomicBool,
    }
    impl<T> Shared<T>{
        fn offer(&self,meta:WorkMeta,make:impl FnOnce()->T)->Result<(),OfferError>{
            let mut s=self.state.lock().unwrap();
            if !s.live{return Err(OfferError::Disconnected)}
            let i=meta.class as usize;
            // A small *dynamic* admission margin for a class which has
            // not arrived yet. Not a permanent half-pool split. Every
            // active class shares the same total existing slot budget.
            let reserve=(self.capacity/16).clamp(1,8);
            let missing=(0..3).filter(|&j|j!=i&&s.ready[j].is_empty()).count();
            let limit=self.capacity.saturating_sub(reserve*missing).max(1);
            let mut victim=None;
            if s.count>=limit{
                // Only discard an unprocessed UDP source. Never evict
                // authenticated TCP or an already sealed/committed record.
                let udp=&mut s.ready[WorkClass::Elastic as usize];
                if meta.class!=WorkClass::Elastic&&udp.len()>reserve{
                    victim=udp.pop_back();
                }else if meta.class==WorkClass::Elastic{
                    // The existing flow identity protects a sparse datagram
                    // against a repeatedly represented bulk flow, only on
                    // pressure. Bounded tail sample; no new flow table.
                    if let (Some(incoming),Some(last))=(meta.key,udp.back().and_then(|p|p.meta.key)){
                        if incoming!=last{
                            let sample=udp.iter().rev().take(8);
                            let repeated=sample.clone().filter(|p|p.meta.key==Some(last)).count();
                            let own=sample.filter(|p|p.meta.key==Some(incoming)).count();
                            if repeated>own+1{victim=udp.pop_back();}
                        }
                    }
                }
                if victim.is_none(){s.refused[i]+=1;s.note_pulse(false);return Err(OfferError::Full)}
                s.count-=1;s.evicted+=1;
            }
            let empty=s.count==0;
            let first_elastic=meta.class==WorkClass::Elastic&&s.ready[i].is_empty();
            s.ready[i].push_back(Item{meta,packet:make()});
            if first_elastic{self.elastic_ready.store(true,Ordering::Relaxed);}
            s.count+=1;s.peak=s.peak.max(s.count);s.admitted[i]+=1;s.note_pulse(false);
            drop(s);drop(victim);
            if empty{self.wake.notify_one();}
            Ok(())
        }
        fn pop(&self,s:&mut State<T>)->Option<T>{
            let class=s.turn.choose(std::array::from_fn(|i|!s.ready[i].is_empty()))?;
            let i=class as usize;
            let item=s.ready[i].pop_front().unwrap();
            if class==WorkClass::Elastic&&s.ready[i].is_empty(){self.elastic_ready.store(false,Ordering::Relaxed);}
            s.count-=1;s.served[i]+=1;s.turn.charge(item.meta);s.note_pulse(false);
            Some(item.packet)
        }
    }
    // Historical FIFO tests and the non-product legacy raw worker keep
    // their original channel contract. Both product shared-TUN binds use
    // the same work mailbox, with no additional queue or second owner.
    pub(crate) enum WorkTx<T>{Fifo(mpsc::SyncSender<T>),Work(Arc<Shared<T>>)}
    pub(crate) enum WorkRx<T>{Fifo(mpsc::Receiver<T>),Work(Arc<Shared<T>>)}
    pub(crate) fn fifo<T>(cap:usize)->(WorkTx<T>,WorkRx<T>){
        let (t,r)=mpsc::sync_channel(cap);(WorkTx::Fifo(t),WorkRx::Fifo(r))
    }
    pub(crate) fn channel<T>(cap:usize,meta:fn(&T)->WorkMeta)->(WorkTx<T>,WorkRx<T>){
        assert!(cap>=8);
        let s=Arc::new(Shared{capacity:cap,meta,senders:AtomicUsize::new(1),wake:Condvar::new(),elastic_ready:AtomicBool::new(false),
            state:Mutex::new(State{ready:std::array::from_fn(|_|VecDeque::new()),count:0,live:true,turn:ServiceTurn::default(),peak:0,admitted:[0;3],served:[0;3],refused:[0;3],evicted:0,pulse:(std::env::var_os("WBD_H3165_QUEUE_DIAG").as_deref()==Some(std::ffi::OsStr::new("1"))).then(QueuePulse::new)})});
        (WorkTx::Work(s.clone()),WorkRx::Work(s))
    }
    impl<T> Clone for WorkTx<T>{
        fn clone(&self)->Self{match self{
            Self::Fifo(t)=>Self::Fifo(t.clone()),
            Self::Work(s)=>{s.senders.fetch_add(1,Ordering::Relaxed);Self::Work(s.clone())}
        }}
    }
    impl<T> Drop for WorkTx<T>{
        fn drop(&mut self){if let Self::Work(s)=self{
            if s.senders.fetch_sub(1,Ordering::AcqRel)==1{
                let _state=s.state.lock().unwrap();s.wake.notify_one();
            }
        }}
    }
    impl<T> WorkTx<T>{
        pub(crate) fn is_work(&self)->bool{matches!(self,Self::Work(_))}
        pub(crate) fn offer(&self,meta:WorkMeta,make:impl FnOnce()->T)->Result<(),OfferError>{
            match self{Self::Work(s)=>s.offer(meta,make),Self::Fifo(_)=>unreachable!("work admission on legacy FIFO")}
        }
        pub(crate) fn try_send(&self,p:T)->Result<(),TrySendError<T>>{match self{
            Self::Fifo(t)=>t.try_send(p),
            Self::Work(s)=>{
                let meta=(s.meta)(&p);
                let mut p=Some(p);
                match s.offer(meta,||p.take().unwrap()){
                    Ok(())=>Ok(()),
                    Err(OfferError::Full)=>Err(TrySendError::Full(p.take().unwrap())),
                    Err(OfferError::Disconnected)=>Err(TrySendError::Disconnected(p.take().unwrap())),
                }
            }
        }}
    }
    impl<T> WorkRx<T>{
        // Scheduling hint only: the queue lock remains the admission and
        // dequeue authority. No extra lock on the uncontended TCP path.
        pub(crate) fn elastic_ready(&self)->bool{match self{
            Self::Fifo(_)=>false,Self::Work(s)=>s.elastic_ready.load(Ordering::Relaxed)
        }}
        // A snapshot for optional bounded overlap only; a later pop/offer remains authoritative.
        pub(crate) fn queued_work(&self)->usize{match self{
            Self::Fifo(_)=>0,Self::Work(s)=>s.state.lock().unwrap().count
        }}
        pub(crate) fn try_recv(&self)->Result<T,TryRecvError>{match self{
            Self::Fifo(r)=>r.try_recv(),
            Self::Work(s)=>{
                let mut q=s.state.lock().unwrap();
                s.pop(&mut q).ok_or_else(||if s.senders.load(Ordering::Acquire)==0{TryRecvError::Disconnected}else{TryRecvError::Empty})
            }
        }}
        pub(crate) fn recv_timeout(&self,delay:Duration)->Result<T,RecvTimeoutError>{match self{
            Self::Fifo(r)=>r.recv_timeout(delay),
            Self::Work(s)=>{
                let q=s.state.lock().unwrap();
                let (mut q,_)=s.wake.wait_timeout_while(q,delay,|q|q.count==0&&s.senders.load(Ordering::Acquire)>0).unwrap();
                s.pop(&mut q).ok_or_else(||if s.senders.load(Ordering::Acquire)==0{RecvTimeoutError::Disconnected}else{RecvTimeoutError::Timeout})
            }
        }}
    }
    impl<T> Drop for WorkRx<T>{
        fn drop(&mut self){if let Self::Work(s)=self{
            let mut q=s.state.lock().unwrap();q.live=false;
            eprintln!("WBD_M0_WORK_CREDIT_STOP capacity={} peak={} admitted={:?} served={:?} refused={:?} udp_evicted={} pending={} work={:?}",
                s.capacity,q.peak,q.admitted,q.served,q.refused,q.evicted,q.count,q.turn.work());
            q.note_pulse(true);let pulse=q.pulse.take();
            for list in &mut q.ready{list.clear();}
            q.count=0;s.elastic_ready.store(false,Ordering::Relaxed);
            drop(q);if let Some(pulse)=pulse{pulse.print();}
        }}
    }

    #[cfg(test)]
    mod tests{
        use super::*;
        fn meta(v:&(WorkClass,u32))->WorkMeta{WorkMeta::packet(v.0,1200,None)}
        #[test]
        fn pulse_observes_refusal_and_service_without_changing_mailbox(){
            let (t,r)=channel(16,meta);
            let WorkRx::Work(shared)=&r else{panic!("work mailbox")};
            shared.state.lock().unwrap().pulse=Some(QueuePulse::new());
            for i in 0..12{t.try_send((WorkClass::Middle,i)).unwrap();}
            let _=t.try_send((WorkClass::Middle,12));
            let _=t.try_send((WorkClass::Middle,13));
            let _=t.try_send((WorkClass::Middle,14));
            for i in 0..8{assert_eq!(r.try_recv().unwrap(),(WorkClass::Middle,i));}
            let mut q=shared.state.lock().unwrap();q.note_pulse(true);
            let row=q.pulse.as_ref().unwrap().rows.last().unwrap();
            assert_eq!(row.1,q.count);assert_eq!(row.5,q.admitted);assert_eq!(row.6,q.served);assert_eq!(row.7,q.refused);
        }
        #[test]
        fn mixed_credit_preserves_fifo_and_all_classes_progress(){
            let (t,r)=channel(128,meta);
            for i in 0..112{t.try_send((WorkClass::Elastic,i)).unwrap();}
            // A full UDP pool cannot exclude either protected producer.
            for i in 0..16{t.try_send((WorkClass::Middle,i)).unwrap();}
            for i in 0..8{t.try_send((WorkClass::Local,i)).unwrap();}
            let mut last=[None;3];let mut observed=[0;3];
            for _ in 0..32{
                let (class,n)=r.try_recv().unwrap();let i=class as usize;
                assert!(last[i].is_none_or(|p|p<n));last[i]=Some(n);observed[i]+=1;
            }
            assert!(observed.into_iter().all(|n|n>0));
        }
        #[test]
        fn excess_udp_rejects_before_factory_and_reuses_credit(){
            let (t,r)=channel(128,meta);
            let u=WorkMeta::packet(WorkClass::Elastic,1200,None);
            for i in 0..112{t.offer(u,||(WorkClass::Elastic,i)).unwrap();}
            assert_eq!(t.offer(u,||panic!("excess UDP copied")),Err(OfferError::Full));
            for i in 0..112{assert_eq!(r.try_recv().unwrap(),(WorkClass::Elastic,i));}
            assert_eq!(r.try_recv(),Err(TryRecvError::Empty));
            assert!(t.try_send((WorkClass::Elastic,113)).is_ok());
            drop(r);assert!(matches!(t.try_send((WorkClass::Elastic,114)),Err(TrySendError::Disconnected(_))));
        }
        #[test]
        fn elastic_hint_clears_after_last_actual_datagram(){
            let (t,r)=channel(128,meta);
            assert!(!r.elastic_ready());
            assert_eq!(r.queued_work(),0);
            t.try_send((WorkClass::Middle,1)).unwrap();
            assert_eq!(r.queued_work(),1);
            assert!(!r.elastic_ready());
            t.try_send((WorkClass::Elastic,2)).unwrap();
            assert!(r.elastic_ready());
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Middle,1));
            assert!(r.elastic_ready());
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Elastic,2));
            assert!(!r.elastic_ready());
            assert_eq!(r.queued_work(),0);
        }
        #[test]
        fn sparse_udp_can_replace_bulk_only_under_pressure(){
            let (t,r)=channel(128,meta);
            let bulk=WorkMeta::packet(WorkClass::Elastic,1200,Some([1;13]));
            let sparse=WorkMeta::packet(WorkClass::Elastic,1200,Some([2;13]));
            for i in 0..112{t.offer(bulk,||(WorkClass::Elastic,i)).unwrap();}
            assert!(t.offer(sparse,||(WorkClass::Elastic,999)).is_ok());
            let n=(0..112).map(|_|r.try_recv().unwrap().1).collect::<Vec<_>>();
            assert_eq!(n[111],999);assert_eq!(&n[..111],&(0..111).collect::<Vec<_>>());
        }
    }
}
#[cfg(test)]
mod work_tests{
    use super::*;
    #[test]
    fn ready_source_credit_is_work_conserving_and_bounded(){
        let mut t=ServiceTurn::default();
        for _ in 0..100{assert_eq!(t.choose([false,false,true]),Some(WorkClass::Elastic));t.charge(WorkMeta::packet(WorkClass::Elastic,1200,None));}
        let mut count=[0;3];
        for _ in 0..48{
            let c=t.choose([true,false,true]).unwrap();
            count[c as usize]+=1;t.charge(WorkMeta::packet(c,1200,None));
        }
        assert_eq!(count[1],0);assert!((count[0] as i32-count[2] as i32).abs()<=8);
    }
}


// Windows carrier admission: a full batch is not overload. Only repeated
// actual overflow while native credit is constrained qualifies shedding.
#[cfg(any(target_os="windows",test))]
#[derive(Default)]
pub(crate) struct PressureRounds{streak:u8}
#[cfg(any(target_os="windows",test))]
impl PressureRounds{
    pub(crate) fn shedding(&self,credit_limited:bool)->bool{
        credit_limited&&self.streak>=3
    }
    pub(crate) fn finish(&mut self,overflow:bool,credit_limited:bool){
        self.streak=if overflow&&credit_limited{self.streak.saturating_add(1)}else{0};
    }
}
#[cfg(test)]
#[test]
fn pressure_requires_three_completed_constrained_overflow_turns(){
    let mut p=PressureRounds::default();
    for _ in 0..32{
        assert!(!p.shedding(false));p.finish(true,false);
    }
    for _ in 0..3{
        assert!(!p.shedding(true));p.finish(true,true);
    }
    assert!(p.shedding(true));assert!(!p.shedding(false));
    p.finish(false,true);assert!(!p.shedding(true));
    p.finish(true,true);p.finish(true,false);assert!(!p.shedding(true));
}

/** Schedule an existing ready quantum, no heap allocation, no wait to fill.
 * Strict small priority selects eligible flow heads; fair uses bytes already
 * ahead in this ready quantum. Same-flow FIFO survives. No sealed records.
 */
#[derive(Clone,Copy)]
pub(crate) struct QosReady { key:Option<[u8;13]>, bytes:usize }
impl QosReady {
    pub(crate) fn from_ip(ip:&[u8])->Self{Self{key:flow_key(ip),bytes:ip.len()}}
}
pub(crate) fn schedule_ready<T,F:FnMut(&mut T)->QosReady>(items:&mut [T],small:bool,mut classify:F)->bool{
    let n=items.len();if n<2{return false}
    assert!(n<=32);
    // Existing native source quanta: no more than 32 ready sources.
    let mut meta=[QosReady{key:None,bytes:0};32];
    for (i,item) in items.iter_mut().enumerate(){meta[i]=classify(item)}
    if meta[1..n].iter().all(|p|p.key==meta[0].key){return false}
    if small&&(meta[..n].iter().all(|p|p.bytes<=256)||meta[..n].iter().all(|p|p.bytes>256)){return false}
    let mut before=[None;32];let mut offset=[0usize;32];
    for i in 1..n{
        if let Some(j)=(0..i).rev().find(|&j|meta[j].key==meta[i].key){
            before[i]=Some(j);offset[i]=offset[j]+meta[j].bytes;
        }
    }
    if !small&&before[..n].iter().all(Option::is_none){return false}
    let mut chosen=[false;32];let mut positions:[usize;32]=std::array::from_fn(|i|i);
    let mut at=positions;let mut moved=false;
    for out in 0..n{
        let next=(0..n).filter(|&i|!chosen[i]&&before[i].map_or(true,|j|chosen[j]))
            .min_by_key(|&i|if small{(usize::from(meta[i].bytes>256),i)}else{(offset[i],i)}).unwrap();
        chosen[next]=true;
        let pos=positions[next];
        if pos!=out{
            moved=true;let old=at[out];items.swap(out,pos);at.swap(out,pos);
            positions[next]=out;positions[old]=pos;
        }
    }
    moved
}
#[cfg(test)]
mod qos_ready_tests{
    use super::*;
    fn row(flow:u8,bytes:usize,id:u8)->(QosReady,u8){(QosReady{key:Some([flow;13]),bytes},id)}
    #[test]
    fn qos_strict_eligible_small_heads_preserve_flow_fifo(){
        let mut x=[row(1,1400,0),row(1,64,1),row(2,1400,2),row(3,64,3)];
        schedule_ready(&mut x,true,|p|p.0);
        assert_eq!(x.map(|p|p.1),[3,0,1,2]);
    }
    #[test]
    fn qos_fair_byte_turn_and_no_cross_flow_ordering_dependency(){
        let mut x=[row(1,1400,0),row(1,1400,1),row(2,100,2),row(2,100,3),row(3,1000,4)];
        schedule_ready(&mut x,false,|p|p.0);
        assert_eq!(x.map(|p|p.1),[0,2,4,3,1]);
    }
}
