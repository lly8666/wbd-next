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


// H3218: strict structural recognition only for optional uplink scheduling.
// No new admission authority/checksum policy: the original TUN/state/FEC
// paths still perform their existing validation. Unknown/options/fragments
// conservatively stop a priority scan. UDP key matches original flow_key.
fn h3218_order_key(ip:&[u8])->Option<[u8;13]>{
    if ip.len()<20||ip[0]!=0x45||usize::from(u16::from_be_bytes([ip[2],ip[3]]))!=ip.len()
        ||u16::from_be_bytes([ip[6],ip[7]])&0xbfff!=0{return None}
    let p=&ip[20..];
    match ip[9]{
        17 if p.len()>=8&&usize::from(u16::from_be_bytes([p[4],p[5]]))==p.len()=>flow_key(ip),
        6 if p.len()>=20&&usize::from(p[12]>>4)*4>=20&&usize::from(p[12]>>4)*4<=p.len()=>flow_key(ip),
        1 if p.len()>=8&&matches!(p[0],0|8)&&p[1]==0=>{
            let mut k=[0;13];k[0]=1;k[1..9].copy_from_slice(&ip[12..20]);
            k[9..11].copy_from_slice(&p[..2]);k[11..13].copy_from_slice(&p[4..6]);
            Some(k)
        }
        _=>None
    }
}
pub(crate) fn h3218_priority_key(ip:&[u8])->Option<[u8;13]>{
    if ip.len()>256||!matches!(ip.get(9).copied(),Some(1|17)){return None}
    h3218_order_key(ip)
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
pub(crate) struct WorkMeta{pub(crate) class:WorkClass,pub(crate) cost:usize,key:Option<[u8;13]>,h3218_flags:u8}
impl WorkMeta{
    fn h3218_order(self)->Option<[u8;13]>{if self.h3218_flags&1!=0{self.key}else{None}}
    fn h3218_small(self)->bool{self.h3218_flags&2!=0}
    pub(crate) fn packet(class:WorkClass,len:usize,key:Option<[u8;13]>)->Self{
        Self{class,cost:1+len.div_ceil(1024),key,h3218_flags:0}
    }
    pub(crate) fn source(ip:&[u8])->Self{Self::packet(source_class(ip),ip.len(),flow_key(ip))}
    pub(crate) fn h3218_source(ip:&[u8])->Self{
        let mut meta=Self::source(ip);
        if let Some(k)=h3218_order_key(ip){
            // Only Local ICMP gets a new identity; the pre-existing UDP
            // admission key is unchanged, even for malformed UDP.
            meta.key=Some(k);
            meta.h3218_flags=1+2*u8::from(ip.len()<=256&&matches!(k[0],1|17));
        }
        meta
    }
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
    // A single already-read promoted Windows source consumes real work but
    // cannot move the original service-turn cursor or reset its debt.
    pub(crate) fn charge_promoted(&mut self,meta:WorkMeta){self.work[meta.class as usize]+=meta.cost as u64;}
    pub(crate) fn work(&self)->[u64;3]{self.work}
}

#[cfg(all(any(target_os="linux",target_os="android"),any(feature="m0_v4_embedded_go",test)))]
pub(crate) mod mailbox{
    use super::*;
    use std::{collections::{VecDeque,HashMap},sync::{Arc,Mutex,Condvar,atomic::{AtomicBool,AtomicUsize,Ordering},mpsc::{self,TrySendError,TryRecvError,RecvTimeoutError}},time::Duration};
    #[derive(Clone,Copy,Debug,Eq,PartialEq)]
    pub(crate) enum OfferError{Full,Disconnected}
    struct Item<T>{meta:WorkMeta,packet:T}
    // Same global admission slots, no added lane capacity. One active
    // tuple occurrence in the round-robin ring. FIFO within each tuple;
    // unknown/fragment identity shares one conservative FIFO.
    struct MiddleFair<T>{flows:HashMap<Option<[u8;13]>,VecDeque<Item<T>>>,active:VecDeque<Option<[u8;13]>>,pool:Vec<VecDeque<Item<T>>>,peak_flows:usize,peak_depth:usize,pops:u64,multi_pops:u64}
    impl<T> MiddleFair<T>{
        fn new()->Self{Self{flows:HashMap::new(),active:VecDeque::new(),pool:Vec::new(),peak_flows:0,peak_depth:0,pops:0,multi_pops:0}}
        fn ready(&self)->bool{!self.active.is_empty()}
        fn front(&self)->Option<&Item<T>>{let key=self.active.front()?;self.flows.get(key)?.front()}
        fn push(&mut self,item:Item<T>){
            let key=item.meta.key;
            if let Some(q)=self.flows.get_mut(&key){q.push_back(item);self.peak_depth=self.peak_depth.max(q.len());return}
            let mut q=self.pool.pop().unwrap_or_default();debug_assert!(q.is_empty());q.push_back(item);
            self.flows.insert(key,q);self.active.push_back(key);self.peak_flows=self.peak_flows.max(self.active.len());self.peak_depth=self.peak_depth.max(1);
        }
        fn pop(&mut self)->Option<Item<T>>{
            let key=self.active.pop_front()?;self.pops+=1;self.multi_pops+=u64::from(!self.active.is_empty());
            let q=self.flows.get_mut(&key).expect("one active tuple head");let item=q.pop_front().unwrap();
            if q.is_empty(){let q=self.flows.remove(&key).unwrap();if q.capacity()<=64&&self.pool.len()<8{self.pool.push(q);}}
            else{self.active.push_back(key);}
            Some(item)
        }
    }
    struct State<T>{
        ready:[VecDeque<Item<T>>;3],middle_fair:Option<MiddleFair<T>>,count:usize,live:bool,turn:ServiceTurn,
        peak:usize,admitted:[u64;3],served:[u64;3],refused:[u64;3],evicted:u64,prefix_calls:u64,prefix_items:u64,
        elastic_extra_peak:usize,elastic_extra_offers:u64,
        priority_next:[u64;3],priority_scans:u64,priority_pops:[u64;3],priority_bypass_max:usize,
    }
    impl<T> State<T>{
        fn class_ready(&self,i:usize)->bool{if i==WorkClass::Middle as usize{if let Some(f)=self.middle_fair.as_ref(){return f.ready()}}!self.ready[i].is_empty()}
        fn ready_flags(&self)->[bool;3]{std::array::from_fn(|i|self.class_ready(i))}
        fn front(&self,class:WorkClass)->Option<&Item<T>>{if class==WorkClass::Middle{if let Some(f)=self.middle_fair.as_ref(){return f.front()}}self.ready[class as usize].front()}
        fn push(&mut self,item:Item<T>){let class=item.meta.class;if class==WorkClass::Middle{if let Some(f)=self.middle_fair.as_mut(){f.push(item);return}}self.ready[class as usize].push_back(item);}
        fn pop(&mut self,class:WorkClass)->Option<Item<T>>{if class==WorkClass::Middle{if let Some(f)=self.middle_fair.as_mut(){return f.pop()}}self.ready[class as usize].pop_front()}
    }
    pub(crate) struct Shared<T>{
        capacity:usize,elastic_extra:usize,meta:fn(&T)->WorkMeta,state:Mutex<State<T>>,senders:AtomicUsize,wake:Condvar,
        elastic_ready:AtomicBool,
        // Only scheduling hint; exact queue count remains under original lock.
        count_hint:Option<AtomicUsize>,priority:bool,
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
            let missing=(0..3).filter(|&j|j!=i&&!s.class_ready(j)).count();
            let limit=self.capacity.saturating_sub(reserve*missing).max(1);
            // Optional bounded slots belong exclusively to Elastic. The
            // original shared admission count/rate/quantum is unchanged;
            // no TCP can occupy or evict these extra seats.
            let elastic_count=s.ready[WorkClass::Elastic as usize].len();
            let used_extra=elastic_count.min(self.elastic_extra);
            let protected=meta.class==WorkClass::Elastic&&elastic_count<self.elastic_extra;
            let mut victim=None;
            if !protected&&s.count.saturating_sub(used_extra)>=limit{
                // Only discard an unprocessed UDP source. Never evict
                // authenticated TCP or an already sealed/committed record.
                let udp=&mut s.ready[WorkClass::Elastic as usize];
                if meta.class!=WorkClass::Elastic&&udp.len()>reserve.saturating_add(self.elastic_extra){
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
                if victim.is_none(){s.refused[i]+=1;return Err(OfferError::Full)}
                s.count-=1;s.evicted+=1;
            }
            let empty=s.count==0;
            let first_elastic=meta.class==WorkClass::Elastic&&s.ready[i].is_empty();
            s.push(Item{meta,packet:make()});
            if first_elastic{self.elastic_ready.store(true,Ordering::Relaxed);}
            s.count+=1;s.peak=s.peak.max(s.count);s.admitted[i]+=1;
            if protected{s.elastic_extra_offers+=1;}
            if self.elastic_extra!=0{s.elastic_extra_peak=s.elastic_extra_peak.max(s.ready[WorkClass::Elastic as usize].len().min(self.elastic_extra));}
            if let Some(hint)=&self.count_hint{hint.store(s.count,Ordering::Relaxed);}
            drop(s);drop(victim);
            if empty{self.wake.notify_one();}
            Ok(())
        }
        fn pop(&self,s:&mut State<T>)->Option<T>{
            let class=s.turn.choose(s.ready_flags())?;
            let i=class as usize;
            // Only the ORIGINAL selected class, at most one inspection/
            // expedited dequeue per 24 actual work of that class. Unknown
            // or fragment is a conservative barrier; no scan beyond 32.
            if self.priority&&class!=WorkClass::Middle&&s.ready[i].len()>1&&s.turn.work()[i]>=s.priority_next[i]{
                s.priority_next[i]=s.turn.work()[i].saturating_add(24);
                s.priority_scans+=1;
                let q=&s.ready[i];
                let eligible=q.iter().take(32).take_while(|p|p.meta.h3218_order().is_some()).count();
                // If the head itself is latency-sensitive, do not bypass it.
                if eligible>1&&(class==WorkClass::Elastic||!q[0].meta.h3218_small()){
                    let head=q[0].meta.h3218_order().unwrap();
                    let selected=(1..eligible).find(|&j|{
                        let m=q[j].meta;
                        let k=m.h3218_order().unwrap();
                        if !m.h3218_small()||k==head||q.iter().take(j).any(|p|p.meta.h3218_order()==Some(k)){return false}
                        // Elastic UDP: only a singleton observed flow-head
                        // behind a repeatedly represented head in this window.
                        if class==WorkClass::Elastic{
                            q.iter().take(eligible).filter(|p|p.meta.h3218_order()==Some(k)).count()==1&&
                            q.iter().take(eligible).filter(|p|p.meta.h3218_order()==Some(head)).count()>=2
                        }else{k[0]==1}
                    });
                    if let Some(j)=selected{
                        let item=s.ready[i].remove(j).unwrap();
                        s.priority_pops[i]+=1;s.priority_bypass_max=s.priority_bypass_max.max(j);
                        return Some(self.finish_pop(s,class,item));
                    }
                }
            }
            Some(self.pop_selected(s,class))
        }
        fn pop_selected(&self,s:&mut State<T>,class:WorkClass)->T{
            let item=s.pop(class).unwrap();
            self.finish_pop(s,class,item)
        }
        fn finish_pop(&self,s:&mut State<T>,class:WorkClass,item:Item<T>)->T{
            let i=class as usize;
            if class==WorkClass::Elastic&&s.ready[i].is_empty(){self.elastic_ready.store(false,Ordering::Relaxed);}
            s.count-=1;s.served[i]+=1;s.turn.charge(item.meta);
            if let Some(hint)=&self.count_hint{hint.store(s.count,Ordering::Relaxed);}
            item.packet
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
    pub(crate) fn channel<T>(cap:usize,meta:fn(&T)->WorkMeta)->(WorkTx<T>,WorkRx<T>){channel_with_middle_fair(cap,meta,false)}
    pub(crate) fn channel_with_middle_fair<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool)->(WorkTx<T>,WorkRx<T>){channel_with_elastic_reserve(cap,meta,fair,0)}
    pub(crate) fn channel_with_elastic_reserve<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize)->(WorkTx<T>,WorkRx<T>){
        channel_with_uplink_priority(cap,meta,fair,elastic_extra,false)
    }
    pub(crate) fn channel_with_uplink_priority<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool)->(WorkTx<T>,WorkRx<T>){
        assert!(cap>=8);
        assert!(elastic_extra<=128);
        let use_hint=std::env::var_os("WBD_H3179_MAILBOX_BATCH").as_deref()==Some(std::ffi::OsStr::new("1"))||std::env::var_os("WBD_H3179_ALL_MIDDLE").as_deref()==Some(std::ffi::OsStr::new("1"));
        let s=Arc::new(Shared{capacity:cap,elastic_extra,meta,senders:AtomicUsize::new(1),wake:Condvar::new(),elastic_ready:AtomicBool::new(false),count_hint:use_hint.then(||AtomicUsize::new(0)),priority,
            state:Mutex::new(State{ready:std::array::from_fn(|_|VecDeque::new()),middle_fair:fair.then(MiddleFair::new),count:0,live:true,turn:ServiceTurn::default(),peak:0,admitted:[0;3],served:[0;3],refused:[0;3],evicted:0,prefix_calls:0,prefix_items:0,elastic_extra_peak:0,elastic_extra_offers:0,priority_next:[0;3],priority_scans:0,priority_pops:[0;3],priority_bypass_max:0})});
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
        pub(crate) fn source_meta(&self,ip:&[u8],bytes:usize)->WorkMeta{
            let mut meta=if matches!(self,Self::Work(s) if s.priority){WorkMeta::h3218_source(ip)}else{WorkMeta::source(ip)};
            meta.cost=1+bytes.div_ceil(1024);meta
        }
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
            Self::Fifo(_)=>0,Self::Work(s)=>s.count_hint.as_ref().map_or_else(||s.state.lock().unwrap().count,|h|h.load(Ordering::Relaxed))
        }}
        // Extra synchronous service can inspect ONLY the already-selected
        // head under the existing mailbox lock. A mismatch neither pops nor
        // advances service credit; no side queue, eviction or reordering.
        pub(crate) fn try_recv_if(&self,accept:impl FnOnce(&T)->bool)->Option<T>{
            let Self::Work(s)=self else{return None};
            let mut q=s.state.lock().unwrap();
            let class=q.turn.choose(q.ready_flags())?;
            if !accept(&q.front(class)?.packet){return None}
            Some(s.pop_selected(&mut q,class))
        }
        // One lock for a bounded prefix of the originally selected heads.
        // Each head is still charged to original WorkTurn; no unselected
        // class or same-flow item is skipped, no speculative second queue.
        pub(crate) fn try_recv_mapped_prefix<M>(&self,max:usize,mut map:impl FnMut(&T)->Option<M>,out:&mut Vec<(M,T)>)->usize{
            let Self::Work(s)=self else{return 0};
            let mut q=s.state.lock().unwrap();let start=out.len();q.prefix_calls+=1;
            for _ in 0..max.min(32){
                let Some(class)=q.turn.choose(q.ready_flags())else{break};
                let Some(mapped)=map(&q.front(class).unwrap().packet)else{break};
                out.push((mapped,s.pop_selected(&mut q,class)));
            }
            let n=out.len()-start;q.prefix_items+=n as u64;n
        }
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
                s.capacity+s.elastic_extra,q.peak,q.admitted,q.served,q.refused,q.evicted,q.count,q.turn.work());
            if s.priority{eprintln!("H3218_UPLINK_SHARED_PRIORITY_STOP scans={} pops={:?} max_bypass={}",q.priority_scans,q.priority_pops,q.priority_bypass_max);}
            if s.elastic_extra!=0{eprintln!("H3188_ELASTIC_RESERVE base={} extra={} peak_extra={} protected_offers={}",s.capacity,s.elastic_extra,q.elastic_extra_peak,q.elastic_extra_offers);}
            if let Some(hint)=&s.count_hint{eprintln!("H3179_MAILBOX count_hint=true prefix_calls={} prefix_items={}",q.prefix_calls,q.prefix_items);hint.store(0,Ordering::Relaxed);}
            if let Some(f)=q.middle_fair.take(){eprintln!("H3180_MIDDLE_FAIR peak_flows={} peak_depth={} pops={} multi_pops={} pending_flows={}",f.peak_flows,f.peak_depth,f.pops,f.multi_pops,f.active.len());drop(f);}
            for list in &mut q.ready{list.clear();}
            q.count=0;s.elastic_ready.store(false,Ordering::Relaxed);
        }}
    }

    #[cfg(test)]
    mod tests{
        use super::*;
        fn meta(v:&(WorkClass,u32))->WorkMeta{WorkMeta::packet(v.0,1200,None)}
        #[test]
        fn h3171_conditional_pop_preserves_nonmatching_selected_head(){
            let (t,r)=channel(128,meta);
            t.try_send((WorkClass::Middle,1)).unwrap();
            t.try_send((WorkClass::Middle,2)).unwrap();
            t.try_send((WorkClass::Elastic,3)).unwrap();
            assert!(r.try_recv_if(|p|p.1==2).is_none());assert_eq!(r.queued_work(),3);
            assert_eq!(r.try_recv_if(|p|p.1==1),Some((WorkClass::Middle,1)));
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Middle,2));
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Elastic,3));
        }
        #[test]
        fn h3179_mapped_prefix_preserves_fifo_and_work_turn_boundary(){
            let (t,r)=channel(128,meta);
            for i in 0..15{t.try_send((WorkClass::Middle,i)).unwrap();}
            t.try_send((WorkClass::Elastic,99)).unwrap();
            let mut batch=Vec::with_capacity(16);
            assert_eq!(r.try_recv_mapped_prefix(16,|x|(x.0==WorkClass::Middle).then_some(2u8),&mut batch),8);
            assert_eq!(batch.iter().map(|(m,(_,i))|(*m,*i)).collect::<Vec<_>>(),(0..8).map(|i|(2,i)).collect::<Vec<_>>());
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Elastic,99));
            assert_eq!(r.queued_work(),7);
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Middle,8));
        }
        #[test]
        fn h3188_elastic_extra_preserves_shared_credit_and_original_service(){
            for extra in [32,64,128]{
            let (t,r)=channel_with_elastic_reserve(128,meta,false,extra);
            for i in 0..112 {t.try_send((WorkClass::Middle,i)).unwrap();}
            assert!(matches!(t.try_send((WorkClass::Middle,1000)),Err(TrySendError::Full(_))));
            for i in 0..extra as u32 {t.try_send((WorkClass::Elastic,2000+i)).unwrap();}
            for i in 112..120 {t.try_send((WorkClass::Middle,i)).unwrap();}
            assert!(matches!(t.try_send((WorkClass::Middle,1001)),Err(TrySendError::Full(_))));
            for i in 0..8 {t.try_send((WorkClass::Local,3000+i)).unwrap();}
            assert_eq!(r.queued_work(),128+extra);
            assert!(matches!(t.try_send((WorkClass::Middle,1002)),Err(TrySendError::Full(_))));
            let mut observed=[Vec::new(),Vec::new(),Vec::new()];
            while let Ok((class,i))=r.try_recv(){observed[class as usize].push(i);}
            assert_eq!(observed[0],(0..120).collect::<Vec<_>>());
            assert_eq!(observed[1],(3000..3008).collect::<Vec<_>>());
            assert_eq!(observed[2],(2000..2000+extra as u32).collect::<Vec<_>>());
            }
        }
        #[test]
        fn h3180_middle_round_robin_retains_tuple_fifo_class_budget_and_capacity(){
            fn keyed(v:&(WorkClass,u8,u32))->WorkMeta{WorkMeta::packet(v.0,1200,Some([v.1;13]))}
            let (t,r)=channel_with_middle_fair(128,keyed,true);
            for (flow,n) in [(1,8),(2,3),(3,2)]{for i in 0..n{t.try_send((WorkClass::Middle,flow,i)).unwrap();}}
            t.try_send((WorkClass::Elastic,9,99)).unwrap();
            let first=(0..8).map(|_|r.try_recv().unwrap()).collect::<Vec<_>>();
            assert_eq!(first.iter().map(|x|(x.1,x.2)).collect::<Vec<_>>(),vec![(1,0),(2,0),(3,0),(1,1),(2,1),(3,1),(1,2),(2,2)]);
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Elastic,9,99));
            assert_eq!(r.try_recv().unwrap(),(WorkClass::Middle,1,3));
            while r.try_recv().is_ok(){}
            for i in 0..112{t.try_send((WorkClass::Middle,(i%5)as u8,i)).unwrap();}
            assert!(matches!(t.try_send((WorkClass::Middle,3,113)),Err(TrySendError::Full(_))));
            assert_eq!(r.queued_work(),112);
            // Sparse UDP still receives original dynamic missing-class credit.
            assert!(t.try_send((WorkClass::Elastic,9,1)).is_ok());assert_eq!(r.queued_work(),113);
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

#[cfg(test)]
mod h3218_priority_tests{
    use super::*;
    fn packet(proto:u8,n:usize,id:u8,seq:u8)->Vec<u8>{
        let mut p=vec![0u8;n];p[0]=0x45;p[2..4].copy_from_slice(&(n as u16).to_be_bytes());p[8]=64;p[9]=proto;p[12]=10;p[16]=20;
        match proto{
            1=>{p[20]=8;p[24]=id;p[27]=seq;},
            17=>{p[20]=id;p[22]=1;p[24..26].copy_from_slice(&((n-20) as u16).to_be_bytes());p[28]=seq;},
            6=>{p[20]=id;p[22]=1;p[32]=0x50;},
            _=>{},
        }
        p
    }
    #[test]
    fn promoted_work_does_not_advance_normal_cursor(){
        let mut t=ServiceTurn::default();
        t.charge(WorkMeta::packet(WorkClass::Middle,1024,None));
        let before=t.choose([true,true,true]);let spent=t.spent;
        t.charge_promoted(WorkMeta::packet(WorkClass::Elastic,64,None));
        assert_eq!(t.choose([true,true,true]),before);assert_eq!(t.spent,spent);
        assert_eq!(t.work(),[2,0,2]);
    }
    #[test]
    fn exact_priority_keys_reject_uncertain_and_preserve_udp_identity(){
        let u=packet(17,64,3,1);assert_eq!(h3218_priority_key(&u),flow_key(&u));
        let a=packet(1,84,3,1);let b=packet(1,84,3,2);
        assert_eq!(h3218_priority_key(&a),h3218_priority_key(&b));
        assert_ne!(h3218_priority_key(&a),h3218_priority_key(&packet(1,84,4,2)));
        assert_ne!(h3218_priority_key(&a),h3218_priority_key(&u));
        assert!(h3218_priority_key(&packet(6,64,3,1)).is_none());
        assert!(h3218_priority_key(&packet(17,300,3,1)).is_none());
        let mut bad=u.clone();bad[6]=0x20;assert!(h3218_priority_key(&bad).is_none());
        bad=u.clone();bad[25]=0;assert!(h3218_priority_key(&bad).is_none());
        bad=u.clone();bad[3]=63;assert!(h3218_priority_key(&bad).is_none());
        bad=a.clone();bad[21]=1;assert!(h3218_priority_key(&bad).is_none());
        bad=a.clone();bad[20]=3;assert!(h3218_priority_key(&bad).is_none());
        bad=a.clone();bad[0]=0x46;assert!(h3218_priority_key(&bad).is_none());
        for n in 0..28{assert!(h3218_priority_key(&a[..n]).is_none());}
    }
    #[cfg(any(target_os="linux",target_os="android"))]
    #[test]
    fn original_class_quantum_and_fifo_safe_priority(){
        use super::mailbox::channel_with_uplink_priority;
        fn meta(p:&Vec<u8>)->WorkMeta{WorkMeta::h3218_source(p)}
        // Default remains original class FIFO even if metadata supplied.
        let bulk=packet(6,500,1,0);let ping=packet(1,84,4,1);
        for enabled in [false,true]{
            let (t,r)=channel_with_uplink_priority(64,meta,false,32,enabled);
            t.try_send(bulk.clone()).unwrap();t.try_send(ping.clone()).unwrap();
            assert_eq!(r.try_recv().unwrap(),if enabled{ping.clone()}else{bulk.clone()});
            assert_eq!(r.try_recv().unwrap(),if enabled{bulk.clone()}else{ping.clone()});
        }
        // Unknown barrier and earlier same-flow large datagram cannot be skipped.
        let (t,r)=channel_with_uplink_priority(64,meta,false,32,true);
        t.try_send(bulk.clone()).unwrap();t.try_send(packet(2,64,1,0)).unwrap();
        t.try_send(ping.clone()).unwrap();assert_eq!(r.try_recv().unwrap(),bulk);
        let (t,r)=channel_with_uplink_priority(64,meta,false,32,true);
        t.try_send(packet(1,500,4,0)).unwrap();t.try_send(ping.clone()).unwrap();
        assert_eq!(r.try_recv().unwrap().len(),500);
        // Same-flow UDP order and one singleton promotion under real competition.
        let (t,r)=channel_with_uplink_priority(64,meta,false,32,true);
        for i in 0..16{t.try_send(packet(17,64,1,i)).unwrap();}
        t.try_send(packet(17,64,2,99)).unwrap();t.try_send(packet(17,64,1,16)).unwrap();
        assert_eq!(r.try_recv().unwrap()[28],99);
        for i in 0..17{assert_eq!(r.try_recv().unwrap()[28],i);}
    }
}
