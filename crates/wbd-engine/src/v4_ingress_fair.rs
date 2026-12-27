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
// H3247 is a scheduling hint only. Exact unfragmented IPv4 echo request/reply,
// no IP options, <=256 bytes, original checksum policy untouched. A checksum
// mismatch merely cannot receive the extra service opportunity.
fn h3247_checksum_ok(bytes:&[u8])->bool{
    let mut n=0u32;let mut chunks=bytes.chunks_exact(2);
    for p in &mut chunks{n+=u32::from(u16::from_be_bytes([p[0],p[1]]));}
    if let Some(b)=chunks.remainder().first(){n+=u32::from(*b)<<8;}
    while n>>16!=0{n=(n&0xffff)+(n>>16);} n==0xffff
}
#[cfg(any(target_os="windows",test))]
pub(crate) fn verified_udp_key(ip:&[u8])->Option<[u8;13]>{
    h3218_order_key(ip).filter(|k|k[0]==17)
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
    fn h3247_echo_classification_requires_strict_full_echo_not_control_fragment_or_corruption(){
        fn checksum(p:&[u8])->u16{let mut n=0u32;for w in p.chunks(2){n+=u32::from(w[0])<<8|u32::from(*w.get(1).unwrap_or(&0));}while n>>16!=0{n=(n&65535)+(n>>16);}!(n as u16)}
        let mut ip=[0u8;28];ip[0]=0x45;ip[2..4].copy_from_slice(&28u16.to_be_bytes());ip[8]=64;ip[9]=1;ip[12]=10;ip[16]=20;ip[20]=8;ip[24]=7;let c=checksum(&ip[20..]);ip[22..24].copy_from_slice(&c.to_be_bytes());let c=checksum(&ip[..20]);ip[10..12].copy_from_slice(&c.to_be_bytes());
        assert!(WorkMeta::h3247_source(&ip).h3247_echo());
        let mut bad=ip;bad[25]^=1;assert!(!WorkMeta::h3247_source(&bad).h3247_echo());assert!(WorkMeta::h3247_source(&bad).h3247_barrier());
        let mut fragment=ip;fragment[6]=0x20;assert!(!WorkMeta::h3247_source(&fragment).h3247_echo());
        assert!(!WorkMeta::h3247_source(&ip[..25]).h3247_echo());
        let mut control=ip;control[20]=3;assert!(!WorkMeta::h3247_source(&control).h3247_echo());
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
    fn h3247_echo(self)->bool{self.h3218_flags&4!=0}
    fn h3247_barrier(self)->bool{self.h3218_order().is_none()||self.key.is_some_and(|k|k[0]==1&&!self.h3247_echo())}
    pub(crate) fn packet(class:WorkClass,len:usize,key:Option<[u8;13]>)->Self{
        Self{class,cost:1+len.div_ceil(1024),key,h3218_flags:0}
    }
    pub(crate) fn source(ip:&[u8])->Self{Self::packet(source_class(ip),ip.len(),flow_key(ip))}
    // Already-authenticated Middle only; structure is a scheduling identity,
    // never an alternate checksum, TCP acceptance or sequence-space policy.
    pub(crate) fn h3271_middle(ip:&[u8])->Self{
        Self::packet(WorkClass::Middle,ip.len(),h3218_order_key(ip).filter(|k|k[0]==6))
    }
    // H3276 Game local TCP only: use strict structural identities, keep
    // the existing UDP key/class and all unknown/ICMP admission unchanged.
    pub(crate) fn h3276_game_source(ip:&[u8])->Self{
        let mut m=Self::source(ip);
        if m.class==WorkClass::Local{m.key=h3218_order_key(ip).filter(|k|k[0]==6);}
        m
    }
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
    // Preserve the existing routing/admission identity. Only attach proof
    // that this exact existing UDP tuple was structurally verified.
    pub(crate) fn h3288_pressure_meta(mut self,ip:&[u8])->Self{
        if self.class==WorkClass::Elastic&&h3218_order_key(ip).is_some_and(|key|key[0]==17&&self.key==Some(key)){
            self.h3218_flags|=1+2*u8::from(ip.len()<=256);
        }
        self
    }
    pub(crate) fn h3247_source(ip:&[u8])->Self{
        let mut meta=Self::h3218_source(ip);
        if meta.h3218_small()&&meta.h3218_order().is_some_and(|k|k[0]==1)&&h3247_checksum_ok(&ip[..20])&&h3247_checksum_ok(&ip[20..]){
            meta.h3218_flags|=4;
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
#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct BulkPressureSnapshot{
    pub base_used:usize,pub base_capacity:usize,pub elastic_count:usize,pub base_peak_since_snapshot:usize,
    pub sparse_offered:u64,pub sparse_served:u64,pub sparse_refused:u64,pub sparse_evicted:u64,
    pub sparse_demand:bool,pub pressure_active:bool,
}
#[cfg(all(any(target_os="linux",target_os="android"),any(feature="m0_v4_embedded_go",test)))]
pub(crate) mod mailbox{
    use super::*;
    use std::{collections::{VecDeque,HashMap},sync::{Arc,Mutex,Condvar,atomic::{AtomicBool,AtomicUsize,Ordering},mpsc::{self,TrySendError,TryRecvError,RecvTimeoutError}},time::Duration};
    #[derive(Clone,Copy,Debug,Eq,PartialEq)]
    pub(crate) enum OfferError{Full,Disconnected}
    // H3296 diagnostic-only branch. Never merge these fields into the
    // product selection; enable explicitly in both paired experiment arms.
    const AGE_BUCKETS:usize=281;
    #[derive(Clone,Copy)]
    struct AgeStamp{at:std::time::Instant,stratum:usize,flow:Option<usize>}
    struct AgeHist{admitted:u64,served:u64,evicted:u64,hist:Box<[u64;AGE_BUCKETS]>}
    impl AgeHist{
        fn new()->Self{Self{admitted:0,served:0,evicted:0,hist:Box::new([0;AGE_BUCKETS])}}
        fn bucket(us:u64)->usize{
            if us<10_000{(us/100) as usize}
            else if us<100_000{100+((us-10_000)/1_000) as usize}
            else if us<1_000_000{190+((us-100_000)/10_000) as usize}
            else{280}
        }
        fn upper(i:usize)->u64{
            match i{0..=99=>(i as u64+1)*100,100..=189=>10_000+(i as u64-99)*1_000,
                190..=279=>100_000+(i as u64-189)*10_000,_=>u64::MAX}
        }
        fn observe(&mut self,us:u64){self.served+=1;self.hist[Self::bucket(us)]+=1;}
        fn percentile(&self,p:u64)->u64{
            if self.served==0{return 0}
            let target=self.served.saturating_mul(p).div_ceil(100);
            let mut sum=0;for (i,n) in self.hist.iter().enumerate(){sum+=n;if sum>=target{return Self::upper(i)}}
            u64::MAX
        }
        fn pending(&self)->u64{self.admitted.saturating_sub(self.served.saturating_add(self.evicted))}
        fn report(&self,kind:&str,id:u64,seen:u64,actual_pending:u64){
            eprintln!("H3296_QUEUE_AGE_STOP kind={} id={} admitted_seen={} sample_admitted={} sample_served={} sample_evicted={} sample_pending={} sample_pending_inferred={} pending_consistent={} p50_upper_us={} p95_upper_us={} p99_upper_us={} overflow_ge_1s={}",
                kind,id,seen,self.admitted,self.served,self.evicted,actual_pending,self.pending(),self.pending()==actual_pending,self.percentile(50),self.percentile(95),self.percentile(99),self.hist[280]);
        }
    }
    struct AgeFlow{key:[u8;13],hist:AgeHist}
    struct QueueAge{
        strata:[AgeHist;10],seen:[u64;10],rng:[u64;10],flows:[Option<AgeFlow>;16],untracked:u64,
        refusals:u64,refusal_samples:u64,refusal_incoming_known:u64,refusal_incoming_live:u64,refusal_low_live:u64,
        refusal_largest:u64,refusal_elastic:u64,refusal_base:u64,refusal_unknown:u64,refusal_largest_ratio_bp_max:u64,
    }
    impl QueueAge{
        fn new()->Self{Self{strata:std::array::from_fn(|_|AgeHist::new()),seen:[0;10],
            rng:std::array::from_fn(|i|0x9e3779b97f4a7c15u64.wrapping_mul(i as u64+1)),flows:std::array::from_fn(|_|None),untracked:0,refusals:0,refusal_samples:0,refusal_incoming_known:0,refusal_incoming_live:0,refusal_low_live:0,refusal_largest:0,refusal_elastic:0,refusal_base:0,refusal_unknown:0,refusal_largest_ratio_bp_max:0}}
        // Indices 0/1 Middle, 2/3 Local, 4/5 Elastic UDP meta tuple
        // with work cost<=2 (<=1024 bytes), 6/7 >2, 8/9 Elastic unknown.
        // Odd is >=75% original base capacity at
        // admission (before any same-capacity victim replacement).
        fn admit(&mut self,meta:WorkMeta,pressure:bool)->Option<AgeStamp>{
            let key=if meta.class==WorkClass::Elastic{meta.key.filter(|k|k[0]==17)}else{None};
            let class=match meta.class{WorkClass::Middle=>0,WorkClass::Local=>1,WorkClass::Elastic=>if key.is_some(){if meta.cost<=2{2}else{3}}else{4}};
            let i=class*2+usize::from(pressure);self.seen[i]+=1;
            let r=&mut self.rng[i];*r^=*r<<13;*r^=*r>>7;*r^=*r<<17;
            if *r&127!=0{return None}
            self.strata[i].admitted+=1;
            let flow=key.and_then(|k|{
                let pos=self.flows.iter().position(|v|v.as_ref().is_some_and(|f|f.key==k))
                    .or_else(||self.flows.iter().position(Option::is_none));
                let Some(p)=pos else{self.untracked+=1;return None};
                let f=self.flows[p].get_or_insert_with(||AgeFlow{key:k,hist:AgeHist::new()});
                f.hist.admitted+=1;Some(p)
            });
            Some(AgeStamp{at:std::time::Instant::now(),stratum:i,flow})
        }
        fn finish(&mut self,stamp:Option<AgeStamp>,evicted:bool){
            let Some(stamp)=stamp else{return};
            let us=if evicted{0}else{stamp.at.elapsed().as_micros().min(u128::from(u64::MAX)) as u64};
            let h=&mut self.strata[stamp.stratum];if evicted{h.evicted+=1}else{h.observe(us)}
            if let Some(i)=stamp.flow{let h=&mut self.flows[i].as_mut().unwrap().hist;if evicted{h.evicted+=1}else{h.observe(us)}}
        }
        fn refused<T>(&mut self,meta:WorkMeta,udp:&ReadyQueue<T>,protected:Option<&VecDeque<Item<T>>>,base:usize){
            if meta.class!=WorkClass::Elastic{return}
            self.refusals+=1;
            // One inventory snapshot per 1024 real Full refusals.
            if self.refusals&1023!=0{return}
            let mut counts:HashMap<[u8;13],usize>=HashMap::new();let mut unknown=0;
            let elastic=udp.len()+protected.map_or(0,VecDeque::len);
            for item in udp.iter().chain(protected.into_iter().flat_map(|p|p.iter())){
                if let Some(k)=item.meta.key.filter(|k|k[0]==17){*counts.entry(k).or_insert(0)+=1;}
                else{unknown+=1;}
            }
            self.refusal_samples+=1;
            if let Some(k)=meta.key.filter(|k|k[0]==17){
                let own=counts.get(&k).copied().unwrap_or(0);
                self.refusal_incoming_known+=1;self.refusal_incoming_live+=own as u64;
                self.refusal_low_live+=u64::from(own<=1);
            }
            let largest=counts.values().copied().max().unwrap_or(0) as u64;
            self.refusal_largest+=largest;
            self.refusal_elastic+=elastic as u64;self.refusal_base+=base as u64;
            self.refusal_unknown+=unknown;
            self.refusal_largest_ratio_bp_max=self.refusal_largest_ratio_bp_max.max(largest*10_000/(elastic.max(1) as u64));
        }
        fn report(&self,pending:&AgePending){
            eprintln!("H3296_QUEUE_AGE_REFUSAL_STOP elastic_full_seen={} interval=1024 snapshots={} incoming_known_samples={} incoming_live_sum={} incoming_live_le1_samples={} largest_known_live_sum={} elastic_sum={} base_sum={} unknown_sum={} largest_share_bp_max={}",
                self.refusals,self.refusal_samples,self.refusal_incoming_known,self.refusal_incoming_live,self.refusal_low_live,self.refusal_largest,self.refusal_elastic,self.refusal_base,self.refusal_unknown,self.refusal_largest_ratio_bp_max);
            for (i,h) in self.strata.iter().enumerate(){h.report("stratum",i as u64,self.seen[i],pending.strata[i]);}
            for (i,flow) in self.flows.iter().enumerate(){let Some(f)=flow else{continue};
                // FNV-1a tuple ID; raw addresses/ports are not logged.
                let id=f.key.iter().fold(0xcbf29ce484222325u64,|h,b|(h^u64::from(*b)).wrapping_mul(0x100000001b3));
                f.hist.report("udp_meta_flow",id,0,pending.flows[i]);
            }
            eprintln!("H3296_QUEUE_AGE_SUMMARY sample_ratio=128 pressure_pct=75 flow_sample_untracked={} inventory_items={} inventory_expected={} inventory_consistent={}",self.untracked,pending.items,pending.expected,pending.items==pending.expected);
        }
    }
    #[derive(Default)]
    struct AgePending{strata:[u64;10],flows:[u64;16],items:usize,expected:usize}
    impl AgePending{
        fn observe<T>(&mut self,item:&Item<T>){
            self.items+=1;
            if let Some(stamp)=item.age{
                self.strata[stamp.stratum]+=1;
                if let Some(i)=stamp.flow{self.flows[i]+=1;}
            }
        }
        fn capture<T>(q:&State<T>)->Self{
            let mut p=Self{expected:q.count,..Self::default()};
            // ReadyQueue::iter visits actual global arena or FIFO, never
            // both. MiddleFair and D isolation carry separate live items.
            for r in &q.ready{for item in r.iter(){p.observe(item)}}
            if let Some(f)=q.middle_fair.as_ref(){for list in f.flows.values(){for item in list{p.observe(item)}}}
            if let Some(d)=q.isolation.as_ref(){for item in &d.ready{p.observe(item)}}
            p
        }
    }
    struct Item<T>{meta:WorkMeta,packet:T,age:Option<AgeStamp>}

    // H3297: one payload inventory. FIFO mode is exactly the old VecDeque.
    // Pressure mode uses fixed-capacity reusable slots, a global admission
    // list and per-flow FIFO/ring links. IDs are internal to the lock.
    type ElasticKey=[u8;13];
    const FAIR_QUANTUM:usize=4;
    struct FairNode<T>{item:Item<T>,prev:Option<usize>,next:Option<usize>,
        flow_prev:Option<usize>,flow_next:Option<usize>,key:Option<ElasticKey>}
    struct FairFlow{head:usize,tail:usize,credit:usize,started:bool,prev:ElasticKey,next:ElasticKey}
    struct ElasticArena<T>{slots:Vec<Option<FairNode<T>>>,free:Vec<usize>,cap:usize,len:usize,
        head:Option<usize>,tail:Option<usize>,flows:HashMap<ElasticKey,FairFlow>,active:Option<ElasticKey>,
        scheduling:bool}
    impl<T> ElasticArena<T>{
        #[inline]
        fn new(cap:usize)->Self{Self{slots:Vec::new(),free:Vec::new(),cap,len:0,head:None,tail:None,
            flows:HashMap::new(),active:None,scheduling:true}}
        #[inline]
        fn key(meta:WorkMeta)->Option<ElasticKey>{
            if meta.cost<=FAIR_QUANTUM{SparseAdmission::key(meta)}else{None}
        }
        #[inline]
        fn node(&self,id:usize)->&FairNode<T>{self.slots[id].as_ref().unwrap()}
        #[inline]
        fn node_mut(&mut self,id:usize)->&mut FairNode<T>{self.slots[id].as_mut().unwrap()}
        #[inline]
        fn push(&mut self,item:Item<T>){
            let key=Self::key(item.meta);if key.is_none(){self.scheduling=false;}
            let id=if let Some(id)=self.free.pop(){id}else{assert!(self.slots.len()<self.cap);self.slots.push(None);self.slots.len()-1};
            let flow_prev=key.and_then(|k|self.flows.get(&k).map(|f|f.tail));
            self.slots[id]=Some(FairNode{item,prev:self.tail,next:None,flow_prev,flow_next:None,key});
            if let Some(t)=self.tail{self.node_mut(t).next=Some(id);}else{self.head=Some(id);}
            self.tail=Some(id);self.len+=1;
            if let Some(k)=key{
                if let Some(t)=flow_prev{
                    self.node_mut(t).flow_next=Some(id);self.flows.get_mut(&k).unwrap().tail=id;
                }else if let Some(h)=self.active{
                    let t=self.flows[&h].prev;
                    self.flows.insert(k,FairFlow{head:id,tail:id,credit:0,started:false,prev:t,next:h});
                    self.flows.get_mut(&t).unwrap().next=k;
                    self.flows.get_mut(&h).unwrap().prev=k;
                }else{
                    self.flows.insert(k,FairFlow{head:id,tail:id,credit:0,started:false,prev:k,next:k});
                    self.active=Some(k);
                }
            }
        }
        #[inline]
        fn id_at(&self,i:usize)->Option<usize>{
            if i>=self.len{return None}
            if i<self.len/2{
                let mut p=self.head;for _ in 0..i{p=self.node(p?).next;}p
            }else{
                let mut p=self.tail;for _ in i+1..self.len{p=self.node(p?).prev;}p
            }
        }
        #[inline]
        fn remove(&mut self,id:usize)->Item<T>{
            let n=self.slots[id].take().unwrap();
            if let Some(p)=n.prev{self.node_mut(p).next=n.next;}else{self.head=n.next;}
            if let Some(p)=n.next{self.node_mut(p).prev=n.prev;}else{self.tail=n.prev;}
            if let Some(k)=n.key{
                if let Some(p)=n.flow_prev{self.node_mut(p).flow_next=n.flow_next;}
                if let Some(p)=n.flow_next{self.node_mut(p).flow_prev=n.flow_prev;}
                if n.flow_prev.is_none()&&n.flow_next.is_none(){
                    let f=self.flows.remove(&k).unwrap();
                    if f.next==k{self.active=None;}else{
                        self.flows.get_mut(&f.prev).unwrap().next=f.next;
                        self.flows.get_mut(&f.next).unwrap().prev=f.prev;
                        if self.active==Some(k){self.active=Some(f.next);}
                    }
                }else{
                    let f=self.flows.get_mut(&k).unwrap();
                    if n.flow_prev.is_none(){f.head=n.flow_next.unwrap();}
                    if n.flow_next.is_none(){f.tail=n.flow_prev.unwrap();}
                }
            }
            self.free.push(id);self.len-=1;n.item
        }
        // No turn credit changes during peek. A new visit can always pay
        // its head because eligible packet cost is <= one quantum.
        #[inline]
        fn service_id(&self)->Option<usize>{
            if !self.scheduling||self.flows.len()<2{return self.head}
            let f=&self.flows[&self.active?];Some(f.head)
        }
        #[inline]
        fn serve(&mut self)->Option<Item<T>>{
            let id=self.service_id()?;
            if !self.scheduling||self.flows.len()<2{
                // No competition: do not accumulate credit for future flows.
                if let Some(k)=self.active{let f=self.flows.get_mut(&k).unwrap();f.credit=0;f.started=false;}
                return Some(self.remove(id))
            }
            let k=self.active.unwrap();let cost=self.node(id).item.meta.cost;
            {let f=self.flows.get_mut(&k).unwrap();if !f.started{f.credit+=FAIR_QUANTUM;f.started=true;}
                assert!(f.credit>=cost);f.credit-=cost;}
            let item=self.remove(id);
            if let Some(f)=self.flows.get(&k){
                let next_cost=self.node(f.head).item.meta.cost;
                if f.credit<next_cost{
                    let next=f.next;self.flows.get_mut(&k).unwrap().started=false;self.active=Some(next);
                }
            }
            Some(item)
        }
        #[inline]
        fn iter(&self)->ArenaIter<'_,T>{ArenaIter{a:self,front:self.head,back:self.tail,left:self.len}}
        #[inline]
        fn consistent(&self)->bool{
            if self.len>self.cap||self.slots.len()!=self.len+self.free.len(){return false}
            let mut seen=std::collections::HashSet::new();let mut p=self.head;let mut prev=None;
            while let Some(i)=p{
                if !seen.insert(i)||self.slots.get(i).and_then(Option::as_ref).is_none(){return false}
                let n=self.node(i);if n.prev!=prev{return false}prev=Some(i);p=n.next;
            }
            if seen.len()!=self.len||prev!=self.tail{return false}
            let mut free=std::collections::HashSet::new();
            if self.free.iter().any(|&i|!free.insert(i)||self.slots.get(i).is_none_or(Option::is_some)){return false}
            let mut flows_seen=std::collections::HashSet::new();let mut known=std::collections::HashSet::new();
            if let Some(start)=self.active{
                let mut k=start;
                loop{
                    if !flows_seen.insert(k){if k!=start{return false}break}
                    let Some(f)=self.flows.get(&k)else{return false};
                    if self.flows.get(&f.next).is_none_or(|x|x.prev!=k){return false}
                    let mut p=Some(f.head);let mut prev=None;
                    while let Some(i)=p{
                        if !seen.contains(&i)||!known.insert(i){return false}
                        let n=self.node(i);if n.key!=Some(k)||n.flow_prev!=prev{return false}prev=Some(i);p=n.flow_next;
                    }
                    if prev!=Some(f.tail){return false}k=f.next;
                }
            }
            flows_seen.len()==self.flows.len()&&seen.iter().all(|&i|known.contains(&i)==self.node(i).key.is_some())
        }
    }
    struct ArenaIter<'a,T>{a:&'a ElasticArena<T>,front:Option<usize>,back:Option<usize>,left:usize}
    impl<'a,T> Clone for ArenaIter<'a,T>{fn clone(&self)->Self{Self{a:self.a,front:self.front,back:self.back,left:self.left}}}
    impl<'a,T> Iterator for ArenaIter<'a,T>{type Item=&'a Item<T>;
        #[inline]
        fn next(&mut self)->Option<Self::Item>{if self.left==0{return None}let n=self.a.node(self.front?);self.front=n.next;self.left-=1;Some(&n.item)}
        #[inline]
        fn size_hint(&self)->(usize,Option<usize>){(self.left,Some(self.left))}
    }
    impl<'a,T> DoubleEndedIterator for ArenaIter<'a,T>{
        #[inline]
        fn next_back(&mut self)->Option<Self::Item>{if self.left==0{return None}let n=self.a.node(self.back?);self.back=n.prev;self.left-=1;Some(&n.item)}
    }
    impl<T> ExactSizeIterator for ArenaIter<'_,T>{}
    enum ReadyIter<'a,T>{Fifo(std::collections::vec_deque::Iter<'a,Item<T>>),Arena(ArenaIter<'a,T>)}
    impl<'a,T> Clone for ReadyIter<'a,T>{fn clone(&self)->Self{match self{Self::Fifo(i)=>Self::Fifo(i.clone()),Self::Arena(i)=>Self::Arena(i.clone())}}}
    impl<'a,T> Iterator for ReadyIter<'a,T>{type Item=&'a Item<T>;fn next(&mut self)->Option<Self::Item>{match self{Self::Fifo(i)=>i.next(),Self::Arena(i)=>i.next()}}
        #[inline]
        fn size_hint(&self)->(usize,Option<usize>){match self{Self::Fifo(i)=>i.size_hint(),Self::Arena(i)=>i.size_hint()}}
    }
    impl<T> DoubleEndedIterator for ReadyIter<'_,T>{fn next_back(&mut self)->Option<Self::Item>{match self{Self::Fifo(i)=>i.next_back(),Self::Arena(i)=>i.next_back()}}}
    impl<T> ExactSizeIterator for ReadyIter<'_,T>{}
    struct ReadyQueue<T>{fifo:VecDeque<Item<T>>,arena:Option<Box<ElasticArena<T>>>,cap:usize,barrier:bool,activations:u64,blocks:u64,served:u64}
    impl<T> ReadyQueue<T>{
        #[inline]
        fn new()->Self{Self{fifo:VecDeque::new(),arena:None,cap:0,barrier:false,activations:0,blocks:0,served:0}}
        #[inline]
        fn len(&self)->usize{self.arena.as_ref().map_or(self.fifo.len(),|a|a.len)}
        #[inline]
        fn is_empty(&self)->bool{self.len()==0}
        #[inline]
        fn iter(&self)->ReadyIter<'_,T>{match self.arena.as_ref(){Some(a)=>ReadyIter::Arena(a.iter()),None=>ReadyIter::Fifo(self.fifo.iter())}}
        #[inline]
        fn get(&self,i:usize)->Option<&Item<T>>{match self.arena.as_ref(){Some(a)=>a.id_at(i).map(|id|&a.node(id).item),None=>self.fifo.get(i)}}
        #[inline]
        fn front(&self)->Option<&Item<T>>{self.get(0)}
        #[inline]
        fn back(&self)->Option<&Item<T>>{self.len().checked_sub(1).and_then(|i|self.get(i))}
        #[inline]
        fn push_front(&mut self,item:Item<T>){assert!(self.arena.is_none());self.fifo.push_front(item)}
        #[inline]
        fn push_back(&mut self,item:Item<T>){
            if self.cap!=0&&ElasticArena::<T>::key(item.meta).is_none()&&!self.barrier{
                self.barrier=true;self.blocks+=1;
            }
            if let Some(a)=self.arena.as_mut(){a.push(item)}else{self.fifo.push_back(item)}
        }
        #[inline]
        fn remove(&mut self,i:usize)->Option<Item<T>>{
            if self.cap==0{return self.fifo.remove(i)}
            let p=match self.arena.as_mut(){Some(a)=>a.id_at(i).map(|id|a.remove(id)),None=>self.fifo.remove(i)};
            self.drained();p
        }
        #[inline]
        fn pop_front(&mut self)->Option<Item<T>>{if self.cap==0{return self.fifo.pop_front()}self.remove(0)}
        #[inline]
        fn pop_back(&mut self)->Option<Item<T>>{if self.cap==0{return self.fifo.pop_back()}let i=self.len().checked_sub(1)?;self.remove(i)}
        #[inline]
        fn clear(&mut self){self.fifo.clear();self.arena=None;self.barrier=false;}
        #[inline]
        fn drained(&mut self){if self.is_empty(){self.arena=None;self.barrier=false;}}
        #[inline]
        fn maybe_activate(&mut self,pressure:bool,known:usize,flows:usize){
            if self.cap==0||self.arena.is_some()||self.barrier||!pressure||flows<2||known!=self.fifo.len(){return}
            // Only verified <=Q items are eligible; a barrier on admission
            // prevents future scans/migration attempts until actual drain.
            let mut a=ElasticArena::new(self.cap);
            for p in std::mem::take(&mut self.fifo){a.push(p);}
            self.arena=Some(Box::new(a));self.activations+=1;
        }
        #[inline]
        fn service_front(&self)->Option<&Item<T>>{
            match self.arena.as_ref(){Some(a)=>a.service_id().map(|id|&a.node(id).item),None=>self.fifo.front()}
        }
        #[inline]
        fn service_pop(&mut self)->Option<Item<T>>{
            if self.cap==0{return self.fifo.pop_front()}
            let p=match self.arena.as_mut(){Some(a)=>{let fair=a.scheduling&&a.flows.len()>=2;let p=a.serve();if fair&&p.is_some(){self.served+=1;}p},None=>self.fifo.pop_front()};
            self.drained();p
        }
        #[inline]
        fn consistent(&self)->bool{self.arena.as_ref().map_or(true,|a|self.fifo.is_empty()&&a.consistent())}
    }
    impl<'a,T> IntoIterator for &'a ReadyQueue<T>{type Item=&'a Item<T>;type IntoIter=ReadyIter<'a,T>;fn into_iter(self)->Self::IntoIter{self.iter()}}
    impl<T> std::ops::Index<usize> for ReadyQueue<T>{type Output=Item<T>;fn index(&self,i:usize)->&Self::Output{self.get(i).unwrap()}}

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
    // Opt-in exact live occupancy of structurally known IPv4 UDP flows.
    // The existing Ether/Local/Middle credits and original tail victim rule
    // remain authoritative. No entry for unknown/fragment or another class.
    struct SparseAdmission{
        fair:bool,counts:HashMap<[u8;13],usize>,known:usize,peak_known:usize,peak_flows:usize,peak_flow:usize,
        attempts:u64,sparse_evictions:u64,sparse_refused:u64,invariant_errors:u64,max_bypass:usize,
        protected_sparse_tail:u64,protected_tail_max_bypass:usize,
        active:bool,capacity:usize,activations:u64,activation_scanned:u64,
    }
    impl SparseAdmission{
        fn new(cap:usize)->Self{Self{fair:false,counts:HashMap::new(),known:0,peak_known:0,peak_flows:0,peak_flow:0,
            attempts:0,sparse_evictions:0,sparse_refused:0,invariant_errors:0,max_bypass:0,protected_sparse_tail:0,protected_tail_max_bypass:0,active:false,capacity:cap,activations:0,activation_scanned:0}}
        fn key(meta:WorkMeta)->Option<[u8;13]>{if meta.class==WorkClass::Elastic{meta.h3218_order().filter(|k|k[0]==17)}else{None}}
        // Build exact occupancy once, immediately before the first existing
        // admission-pressure decision. Under normal load there are no hash
        // operations. Stay active until the original Elastic queue empties.
        fn activate<T>(&mut self,udp:&ReadyQueue<T>,protected:Option<&VecDeque<Item<T>>>){
            if self.active{return}
            self.active=true;self.activations+=1;self.activation_scanned+=(udp.len()+protected.map_or(0,VecDeque::len)) as u64;
            if self.counts.capacity()<self.capacity{self.counts.reserve(self.capacity);}
            for item in udp.iter().chain(protected.into_iter().flat_map(|q|q.iter())){self.inserted(item.meta);}
        }
        fn idle(&mut self){
            if self.active&&self.known==0&&self.counts.is_empty(){self.active=false;}
        }
        fn inserted(&mut self,meta:WorkMeta){
            if !self.active{return}
            let Some(k)=Self::key(meta)else{return};
            let n=self.counts.entry(k).or_insert(0);*n+=1;self.peak_flow=self.peak_flow.max(*n);
            self.known+=1;self.peak_known=self.peak_known.max(self.known);self.peak_flows=self.peak_flows.max(self.counts.len());
        }
        fn removed(&mut self,meta:WorkMeta){
            if !self.active{return}
            let Some(k)=Self::key(meta)else{return};
            if let Some(n)=self.counts.get_mut(&k){
                if *n!=0&&self.known!=0{
                    *n-=1;self.known-=1;
                    if *n==0{self.counts.remove(&k);}
                    return
                }
            }
            // Disable additional eviction on any accounting inconsistency;
            // original admission still runs unchanged.
            self.invariant_errors+=1;
        }
        fn additional_victim<T>(&mut self,meta:WorkMeta,udp:&ReadyQueue<T>)->Option<usize>{
            if self.invariant_errors!=0||(!self.fair&&!meta.h3218_small()){return None}
            let incoming=Self::key(meta)?;
            let own=self.counts.get(&incoming).copied().unwrap_or(0);
            if !self.fair&&own>=16{return None}
            self.attempts+=1;
            let best=self.bulk_victim(incoming,own,udp);
            if let Some(idx)=best{
                self.sparse_evictions+=1;self.max_bypass=self.max_bypass.max(udp.len()-1-idx);
            }else{self.sparse_refused+=1;}
            best
        }
        fn bulk_victim<T>(&self,protected:[u8;13],own:usize,udp:&ReadyQueue<T>)->Option<usize>{
            // Even the combined occupancy of all other verified tuples
            // cannot qualify a tail victim. Exact same candidate decision.
            if self.fair&&self.known.saturating_sub(own)<own.saturating_add(2).max(8){return None}
            let mut best=None;let mut best_count=0;
            // Newest-to-oldest. The first visited member of a selected flow
            // is its LAST live item (even with VecDeque wraparound), so only
            // an unprocessed UDP tail is evicted; surviving FIFO is intact.
            for (idx,item) in udp.iter().enumerate().rev().take(32){
                let Some(key)=Self::key(item.meta)else{continue};
                if key==protected{continue}
                let n=self.counts.get(&key).copied().unwrap_or(0);
                if n>=8&&n>=own+2&&n>best_count{best=Some(idx);best_count=n;}
            }
            best
        }
        // Called ONLY after the original non-Elastic rule has authorized
        // one UDP eviction. Admission never changes: we may choose a
        // different UDP flow tail, or fall straight back to pop_back().
        fn protected_tail_victim<T>(&mut self,udp:&ReadyQueue<T>)->Option<usize>{
            if self.invariant_errors!=0{return None}
            let meta=udp.back()?.meta;
            if !self.fair&&!meta.h3218_small(){return None}
            let tail=Self::key(meta)?;
            let own=self.counts.get(&tail).copied()?;
            if !self.fair&&!(1..=16).contains(&own){return None}
            let best=self.bulk_victim(tail,own,udp)?;
            self.protected_sparse_tail+=1;
            self.protected_tail_max_bypass=self.protected_tail_max_bypass.max(udp.len()-1-best);
            Some(best)
        }
        fn consistent<T>(&self,udp:&ReadyQueue<T>)->bool{self.consistent_with(udp,None)}
        fn consistent_with<T>(&self,udp:&ReadyQueue<T>,protected:Option<&VecDeque<Item<T>>>)->bool{
            if !self.active{return self.known==0&&self.counts.is_empty()&&self.invariant_errors==0}
            let mut observed=HashMap::new();
            for item in udp.iter().chain(protected.into_iter().flat_map(|q|q.iter())){if let Some(k)=Self::key(item.meta){*observed.entry(k).or_insert(0usize)+=1;}}
            self.known==observed.values().sum::<usize>()&&self.counts==observed&&self.invariant_errors==0
        }
    }
    // H3271: strict live Middle occupancy only during high shared pressure.
    // This is early refusal of already-represented known flows, not a new
    // queue, eviction, reordering or credit. Original hard limit remains.
    const MIDDLE_MARGIN:usize=32;
    const MIDDLE_REPRESENTED:usize=8;
    #[derive(Default)]
    struct MiddleAdmission{
        game_class:Option<WorkClass>,
        counts:HashMap<[u8;13],usize>,known:usize,active:bool,activations:u64,scanned:u64,
        early:u64,low_occupancy_admitted:u64,peak_known:usize,peak_flows:usize,invariant_errors:u64,
    }
    impl MiddleAdmission{
        fn game(class:WorkClass)->Self{Self{game_class:Some(class),..Self::default()}}
        fn class(&self)->WorkClass{self.game_class.unwrap_or(WorkClass::Middle)}
        fn key(&self,meta:WorkMeta)->Option<[u8;13]>{if meta.class==self.class(){meta.key.filter(|k|k[0]==6)}else{None}}
        fn activate<T>(&mut self,q:&ReadyQueue<T>){
            if self.active||self.invariant_errors!=0{return}
            self.active=true;self.activations+=1;self.scanned+=q.len() as u64;
            for item in q{self.inserted(item.meta);}
        }
        fn inserted(&mut self,meta:WorkMeta){
            if !self.active{return}
            if let Some(k)=self.key(meta){
                *self.counts.entry(k).or_insert(0)+=1;self.known+=1;
                self.peak_known=self.peak_known.max(self.known);self.peak_flows=self.peak_flows.max(self.counts.len());
            }
        }
        fn removed(&mut self,meta:WorkMeta){
            if !self.active{return}
            let Some(k)=self.key(meta)else{return};
            if let Some(n)=self.counts.get_mut(&k){
                if *n>0&&self.known>0{*n-=1;self.known-=1;if *n==0{self.counts.remove(&k);}return}
            }
            self.invariant_errors+=1;self.clear();
        }
        fn clear(&mut self){self.active=false;self.counts.clear();self.known=0;}
        fn near(&self,cap:usize,limit:usize,base_count:usize,class_count:usize)->bool{
            let (margin,min_class)=if self.game_class.is_some(){(8,cap/4)}else{(MIDDLE_MARGIN,cap/2)};
            cap>=64&&class_count>=min_class&&base_count>=limit.saturating_sub(margin)
        }
        fn low(&self,cap:usize,total:usize,class_count:usize)->bool{
            total<=cap/2||class_count<if self.game_class.is_some(){cap/8}else{cap/4}
        }
        fn represented(&self,meta:WorkMeta)->Option<bool>{
            if !self.active||self.invariant_errors!=0{return None}
            let k=self.key(meta)?;
            Some(self.counts.get(&k).copied().unwrap_or(0)>=MIDDLE_REPRESENTED)
        }
        fn consistent<T>(&self,q:&ReadyQueue<T>)->bool{
            if !self.active{return self.counts.is_empty()&&self.known==0&&self.invariant_errors==0}
            let mut observed=HashMap::new();
            for p in q{if let Some(k)=self.key(p.meta){*observed.entry(k).or_insert(0usize)+=1;}}
            observed==self.counts&&self.known==observed.values().sum::<usize>()&&self.invariant_errors==0
        }
    }
    fn log_h3276_game_tcp_stop<T>(m:&MiddleAdmission,q:&ReadyQueue<T>){
        eprintln!("H3276_GAME_TCP_ADMISSION_STOP class={:?} activations={} scanned={} early={} low_occupancy_admitted={} active={} known={} peak_known={} peak_flows={} invariant_errors={} consistent={}",m.class(),m.activations,m.scanned,m.early,m.low_occupancy_admitted,m.active,m.known,m.peak_known,m.peak_flows,m.invariant_errors,m.consistent(q));
    }
    #[derive(Default)]
    struct EchoReady{
        count:usize,peak:usize,next_work:u64,offered:u64,refused:u64,served:u64,
        scans:u64,examined:u64,scan_cpu_ns:u64,promoted:u64,max_bypass:usize,
    }
    #[derive(Clone,Copy)]
    struct EchoHead{class:WorkClass,index:usize,scanned:bool}
    fn h3247_thread_cpu_ns()->u64{
        #[cfg(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
        {crate::v4_embedded_go::owner_thread_cpu_ns()}
        #[cfg(not(all(feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android"))))]
        {0}
    }
    // Fixed, pressure-only witness. An untracked tuple is not classified;
    // never estimate its loss. New candidates acquire at most 16 one-time
    // queue scans per pressure episode, and no packet clocks or new queue.
    const C_SPARSE_KEYS:usize=16;
    #[derive(Clone,Copy,Default)]
    struct SparseSample{
        key:[u8;13],live:usize,peak:usize,offered:u64,served:u64,refused:u64,evicted:u64,
        large:bool,previous_low:bool,qualified:bool,isolated:bool,
    }
    #[derive(Default)]
    struct BulkPressure{
        active:bool,peak:usize,last_sample:Option<u64>,keys:[Option<SparseSample>;C_SPARSE_KEYS],
        totals:[u64;4],activations:u64,qualified_windows:u64,unknown_candidates:u64,
    }
    impl BulkPressure{
        fn observe(&mut self,base:usize,cap:usize){
            self.peak=self.peak.max(base);
            if !self.active&&base>=cap.div_ceil(4){
                self.active=true;self.activations+=1;
            }
        }
        fn key(meta:WorkMeta)->Option<[u8;13]>{
            if meta.class!=WorkClass::Elastic{return None}meta.h3218_order().filter(|k|k[0]==17)
        }
        fn offer<T>(&mut self,meta:WorkMeta,queue:&ReadyQueue<T>)->Option<usize>{
            if !self.active&&self.keys.iter().all(Option::is_none){return None}
            let Some(key)=Self::key(meta)else{return None};
            let mut idx=self.keys.iter().position(|p|p.is_some_and(|p|p.key==key));
            if self.active&&idx.is_none()&&meta.h3218_small(){
                idx=self.keys.iter().position(Option::is_none);
                if let Some(i)=idx{
                    let live=queue.iter().filter(|p|Self::key(p.meta)==Some(key)).count();
                    self.keys[i]=Some(SparseSample{key,live,peak:live,..SparseSample::default()});
                }else{self.unknown_candidates+=1;}
            }
            if let Some(i)=idx{
                let p=self.keys[i].as_mut().unwrap();p.offered+=1;p.large|=!meta.h3218_small();
            }
            idx
        }
        fn event(&mut self,meta:WorkMeta,kind:u8){
            if !self.active&&self.keys.iter().all(Option::is_none){return}
            let Some(key)=Self::key(meta)else{return};
            let Some(p)=self.keys.iter_mut().filter_map(Option::as_mut).find(|p|p.key==key)else{return};
            match kind{
                0=>{p.live+=1;p.peak=p.peak.max(p.live);}
                1=>{p.refused+=1;}
                2=>{p.evicted+=1;p.live=p.live.saturating_sub(1);}
                _=>{p.served+=1;p.live=p.live.saturating_sub(1);}
            }
        }
        fn snapshot(&mut self,now_ns:u64,base:usize,cap:usize,elastic:usize)->BulkPressureSnapshot{
            let peak=self.peak.max(base);self.peak=base;
            let elapsed=self.last_sample.replace(now_ns).map(|n|now_ns.saturating_sub(n));
            let mut sparse_demand=false;
            for p in self.keys.iter_mut().filter_map(Option::as_mut){
                // Two consecutive real 50..500ms observations, <=300pps
                // regardless of current live backlog; one-window startup bursts
                // and same-size high PPS traffic cannot establish demand.
                let low=elapsed.is_some_and(|ns|(50_000_000..=500_000_000).contains(&ns)&&
                    p.offered>=2&&p.offered.saturating_mul(1_000_000_000)<=ns.saturating_mul(300))&&!p.large;
                p.qualified=low&&p.previous_low;
                if p.qualified{
                    sparse_demand=true;self.qualified_windows+=1;
                    for (total,n) in self.totals.iter_mut().zip([p.offered,p.served,p.refused,p.evicted]){*total=total.saturating_add(n);}
                }
                p.previous_low=low;p.peak=p.live;p.offered=0;p.served=0;p.refused=0;p.evicted=0;p.large=false;
            }
            if self.active&&base<=cap/8&&peak<cap.div_ceil(4){self.active=false;}
            // Pressure and actual speech demand are independent. Keep
            // previously observed low-cadence flows under light load,
            // but free slots once their last sample and live work expire.
            // No new tuple discovery while pressure is inactive.
            for slot in &mut self.keys{
                if slot.is_some_and(|v|!v.previous_low&&!v.isolated&&v.live==0){*slot=None;}
            }
            BulkPressureSnapshot{base_used:base,base_capacity:cap,elastic_count:elastic,base_peak_since_snapshot:peak,
                sparse_offered:self.totals[0],sparse_served:self.totals[1],sparse_refused:self.totals[2],sparse_evicted:self.totals[3],
                sparse_demand,pressure_active:self.active}
        }
    }
    // D: the protected descriptors borrow part of the existing Elastic
    // extra credit; they never add a seat to the original shared owner.
    // C1 qualifies true low offer cadence independent of deep live backlog.
    struct SparseIsolation<T>{
        active:bool,cap:usize,per_flow:usize,ready:VecDeque<Item<T>>,unknown:usize,next_service:u64,
        activations:u64,deactivations:u64,migrated:u64,migrations:u64,blocked_migration:u64,demoted:u64,
        admitted:u64,reclaimed:u64,refused:u64,served:u64,peak:usize,barriers:u64,invariant_errors:u64,
    }
    impl<T> SparseIsolation<T>{
        fn new(base:usize,extra:usize)->Self{
            // No extra reserve: borrow only the original dynamic class margin.
            // The base admission/eviction limit remains authoritative.
            let cap=if extra==0{(base/16).clamp(1,8)}else{extra.min(32)};
            Self{active:false,cap,per_flow:cap.min(16),ready:VecDeque::with_capacity(cap),
                unknown:0,next_service:0,activations:0,deactivations:0,migrated:0,migrations:0,
                blocked_migration:0,demoted:0,admitted:0,reclaimed:0,refused:0,served:0,peak:0,
                barriers:0,invariant_errors:0}
        }
        fn should_service(&self,ordinary_empty:bool,work:u64)->bool{
            self.active&&!self.ready.is_empty()&&(ordinary_empty||work>=self.next_service)
        }
        fn pop(&mut self,ordinary_empty:bool,work:u64)->Option<Item<T>>{
            let item=self.ready.pop_front()?;
            self.served+=1;
            if !ordinary_empty{self.next_service=work.saturating_add(24);}
            // Empty ordinary queue loans its full unused service.
            else{self.next_service=work;}
            Some(item)
        }
        fn pushed(&mut self,item:Item<T>){
            debug_assert!(self.ready.len()<self.cap);
            self.ready.push_back(item);self.admitted+=1;self.peak=self.peak.max(self.ready.len());
        }
        fn demote_key(&mut self,key:[u8;13],ordinary:&mut ReadyQueue<T>){
            // Move from the tail to ordinary FRONT so the original per-flow
            // FIFO is intact; no later same-key ordinary packet may exist.
            let n=self.ready.len();
            for _ in 0..n{
                let item=self.ready.pop_back().expect("bounded protected queue");
                if BulkPressure::key(item.meta)==Some(key){ordinary.push_front(item);self.demoted+=1;}
                else{self.ready.push_front(item);}
            }
        }
        fn demote_all(&mut self,ordinary:&mut ReadyQueue<T>){
            while let Some(item)=self.ready.pop_back(){ordinary.push_front(item);self.demoted+=1;}
            self.next_service=0;
        }
    }
    struct State<T>{
        ready:[ReadyQueue<T>;3],middle_fair:Option<MiddleFair<T>>,count:usize,live:bool,turn:ServiceTurn,
        peak:usize,admitted:[u64;3],served:[u64;3],refused:[u64;3],evicted:u64,prefix_calls:u64,prefix_items:u64,
        elastic_extra_peak:usize,elastic_extra_offers:u64,
        priority_next:[u64;3],priority_scans:u64,priority_pops:[u64;3],priority_bypass_max:usize,
        sparse:Option<SparseAdmission>,echo:Option<EchoReady>,middle_admission:Option<MiddleAdmission>,local_admission:Option<MiddleAdmission>,
        bulk_pressure:Option<BulkPressure>,isolation:Option<SparseIsolation<T>>,cold_replaced:bool,age:Option<Box<QueueAge>>,
    }
    impl<T> State<T>{
        fn elastic_len(&self)->usize{self.ready[2].len()+self.isolation.as_ref().map_or(0,|d|d.ready.len())}
        fn class_ready(&self,i:usize)->bool{if i==WorkClass::Middle as usize{if let Some(f)=self.middle_fair.as_ref(){return f.ready()}}if i==2{return self.elastic_len()!=0}!self.ready[i].is_empty()}
        fn ready_flags(&self)->[bool;3]{std::array::from_fn(|i|self.class_ready(i))}
        fn front(&self,class:WorkClass)->Option<&Item<T>>{
            if class==WorkClass::Middle{if let Some(f)=self.middle_fair.as_ref(){return f.front()}}
            if class==WorkClass::Elastic{
                if let Some(d)=self.isolation.as_ref(){
                    if d.should_service(self.ready[2].is_empty(),self.turn.work()[2]){return d.ready.front()}
                }
            }
            if class==WorkClass::Elastic{return self.ready[2].service_front()}
            self.ready[class as usize].front()
        }
        fn push(&mut self,item:Item<T>,isolated:bool){
            let class=item.meta.class;
            if class==WorkClass::Middle{if let Some(f)=self.middle_fair.as_mut(){f.push(item);return}}
            if class==WorkClass::Elastic{
                if let Some(d)=self.isolation.as_mut(){
                    if isolated{d.pushed(item);return}
                    if d.active&&BulkPressure::key(item.meta).is_none(){d.unknown+=1;}
                }
            }
            self.ready[class as usize].push_back(item);
        }
        fn removed_ordinary_elastic(&mut self,meta:WorkMeta){
            if let Some(d)=self.isolation.as_mut(){
                if d.active&&BulkPressure::key(meta).is_none(){
                    if d.unknown==0{d.invariant_errors+=1;}else{d.unknown-=1;}
                }
            }
        }
        fn pop(&mut self,class:WorkClass)->Option<Item<T>>{
            if class==WorkClass::Middle{if let Some(f)=self.middle_fair.as_mut(){return f.pop()}}
            if class==WorkClass::Elastic{
                if let Some(d)=self.isolation.as_mut(){
                    let empty=self.ready[2].is_empty();
                    let work=self.turn.work()[2];
                    if d.should_service(empty,work){return d.pop(empty,work)}
                }
            }
            let p=if class==WorkClass::Elastic{self.ready[2].service_pop()?}else{self.ready[class as usize].pop_front()?};
            if class==WorkClass::Elastic{self.removed_ordinary_elastic(p.meta);}
            Some(p)
        }
        // A mode handoff, unknown arrival, or expired eligibility may
        // require demotion. Entire old same-key inventory moves first,
        // keeping cross-class reclassification FIFO.
        fn demote_isolation_all(&mut self){
            if let Some(d)=self.isolation.as_mut(){d.demote_all(&mut self.ready[2]);}
            if let Some(p)=self.bulk_pressure.as_mut(){for v in p.keys.iter_mut().filter_map(Option::as_mut){v.isolated=false;}}
        }
        fn demote_isolation_key(&mut self,index:usize){
            let key=self.bulk_pressure.as_ref().and_then(|p|p.keys[index].as_ref()).map(|p|p.key);
            if let (Some(d),Some(key))=(self.isolation.as_mut(),key){d.demote_key(key,&mut self.ready[2]);}
            if let Some(v)=self.bulk_pressure.as_mut().and_then(|p|p.keys[index].as_mut()){v.isolated=false;}
        }
        fn reconcile_isolation(&mut self){
            let Some(d)=self.isolation.as_ref()else{return};
            if !d.active{return}
            if d.unknown!=0{
                self.demote_isolation_all();return
            }
            for i in 0..C_SPARSE_KEYS{
                let Some(v)=self.bulk_pressure.as_ref().and_then(|p|p.keys[i])else{continue};
                if v.isolated&&!v.qualified{self.demote_isolation_key(i);continue}
                if !v.qualified||v.isolated{continue}
                let d=self.isolation.as_mut().unwrap();
                if v.live>d.per_flow||v.live>d.cap.saturating_sub(d.ready.len()){
                    d.blocked_migration+=1;continue
                }
                // Verify all old ordinary packets of this key can be
                // migrated atomically. This runs only on qualification,
                // never on a dequeue or ordinary packet arrival.
                let (actual,all_small)=self.ready[2].iter().filter(|p|BulkPressure::key(p.meta)==Some(v.key))
                    .fold((0usize,true),|(count,small),p|(count+1,small&&p.meta.h3218_small()));
                if actual!=v.live{d.invariant_errors+=1;continue}
                if !all_small{d.blocked_migration+=1;continue}
                let n=self.ready[2].len();
                for _ in 0..n{
                    let p=self.ready[2].pop_front().expect("stable ordinary inventory");
                    if BulkPressure::key(p.meta)==Some(v.key){d.ready.push_back(p);d.migrated+=1;}
                    else{self.ready[2].push_back(p);}
                }
                d.migrations+=1;d.peak=d.peak.max(d.ready.len());
                self.bulk_pressure.as_mut().unwrap().keys[i].as_mut().unwrap().isolated=true;
            }
        }
    }
    pub(crate) struct Shared<T>{
        capacity:usize,elastic_extra:usize,meta:fn(&T)->WorkMeta,bulk_input_ip:Option<for<'a> fn(&'a T)->Option<&'a [u8]>>,state:Mutex<State<T>>,senders:AtomicUsize,wake:Condvar,
        elastic_ready:AtomicBool,
        // Only scheduling hint; exact queue count remains under original lock.
        count_hint:Option<AtomicUsize>,priority:bool,sparse_enabled:bool,echo_enabled:bool,bulk_pressure:bool,flow_fair_admission:bool,
    }
    impl<T> Shared<T>{
        fn observe_bulk_pressure(&self,s:&mut State<T>){
            if let Some(p)=s.bulk_pressure.as_mut(){
                let elastic=s.ready[2].len()+s.isolation.as_ref().map_or(0,|d|d.ready.len());
                let base=s.count.saturating_sub(elastic.min(self.elastic_extra));
                p.observe(base,self.capacity);
            }
        }
        fn offer(&self,meta:WorkMeta,make:impl FnOnce()->T)->Result<(),OfferError>{
            let mut s=self.state.lock().unwrap();
            if !s.live{return Err(OfferError::Disconnected)}
            let mut pressure_key=None;
            if self.bulk_pressure{
                let state=&mut *s;self.observe_bulk_pressure(state);
                if let Some(p)=state.bulk_pressure.as_mut(){pressure_key=p.offer(meta,&state.ready[2]);}
            }
            let mut isolated=false;
            if meta.class==WorkClass::Elastic&&s.isolation.as_ref().is_some_and(|d|d.active){
                if BulkPressure::key(meta).is_none(){
                    // Uncertain packets can belong to a previous known
                    // flow. Restore ordinary FIFO before accepting them.
                    if s.isolation.as_ref().is_some_and(|d|!d.ready.is_empty()){
                        s.isolation.as_mut().unwrap().barriers+=1;
                    }
                    s.demote_isolation_all();
                }else if let Some(index)=pressure_key{
                    let v=s.bulk_pressure.as_ref().unwrap().keys[index].unwrap();
                    if v.isolated&&!meta.h3218_small(){
                        // The key no longer meets the small-flow contract.
                        // Later packets may enter ordinary only after all
                        // previous isolated work has returned to FIFO.
                        s.demote_isolation_key(index);
                        s.bulk_pressure.as_mut().unwrap().keys[index].as_mut().unwrap().qualified=false;
                    }else if v.isolated&&v.qualified&&s.isolation.as_ref().unwrap().unknown==0{
                        isolated=true;
                        let d=s.isolation.as_mut().unwrap();
                        if v.live>=d.per_flow||d.ready.len()>=d.cap{
                            d.refused+=1;s.refused[2]+=1;
                            s.bulk_pressure.as_mut().unwrap().event(meta,1);
                            return Err(OfferError::Full)
                        }
                    }
                }
            }
            if meta.h3247_echo(){if let Some(e)=s.echo.as_mut(){e.offered+=1;}}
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
            let elastic_count=s.elastic_len();
            let used_extra=elastic_count.min(self.elastic_extra);
            let protected=meta.class==WorkClass::Elastic&&elastic_count<self.elastic_extra;
            let mut tcp_small_margin=false;
            {
                let state=&mut *s;
                let base_count=state.count.saturating_sub(used_extra);
                let gate=match meta.class{WorkClass::Middle=>state.middle_admission.as_mut(),WorkClass::Local=>state.local_admission.as_mut(),WorkClass::Elastic=>None};
                if let Some(m)=gate{
                    if m.near(self.capacity,limit,base_count,state.ready[i].len()){
                        m.activate(&state.ready[i]);
                        match m.represented(meta){
                            Some(true)=>{
                                m.early+=1;state.refused[i]+=1;
                                return Err(OfferError::Full)
                            }
                            Some(false)=>tcp_small_margin=true,
                            None=>{}
                        }
                    }
                }
            }
            let mut victim=None;
            if !protected&&s.count.saturating_sub(used_extra)>=limit{
                // Only discard an unprocessed UDP source. Never evict
                // authenticated TCP or an already sealed/committed record.
                let state=&mut *s;
                let total_elastic=state.elastic_len();
                let udp=&mut state.ready[WorkClass::Elastic as usize];
                if total_elastic!=0{if let Some(sparse)=state.sparse.as_mut(){sparse.activate(udp,state.isolation.as_ref().map(|d|&d.ready));}}
                if isolated{
                    // Reclaim exactly one borrowed seat from the ordinary
                    // unsealed UDP tail. No TCP eviction or capacity growth.
                    victim=udp.pop_back();
                    if victim.is_some(){state.isolation.as_mut().unwrap().reclaimed+=1;}
                }else if meta.class!=WorkClass::Elastic&&total_elastic>reserve.saturating_add(self.elastic_extra){
                    let alternate=state.sparse.as_mut().and_then(|sparse|sparse.protected_tail_victim(udp));
                    victim=if let Some(idx)=alternate{udp.remove(idx)}else{udp.pop_back()};
                }else if meta.class==WorkClass::Elastic{
                    // The existing flow identity protects a sparse datagram
                    // against a repeatedly represented bulk flow, only on
                    // pressure. Bounded tail sample; no new flow table.
                    if let (Some(incoming),Some(last))=(meta.key,udp.back().and_then(|p|p.meta.key)){
                        if incoming!=last{
                            let sample=udp.iter().rev().take(8);
                            let repeated=sample.clone().filter(|p|p.meta.key==Some(last)).count();
                            let own=sample.filter(|p|p.meta.key==Some(incoming)).count();
                            let fair_tail_ok=!self.flow_fair_admission||state.sparse.as_ref().is_some_and(|sp|{
                                sp.invariant_errors==0&&SparseAdmission::key(meta)==Some(incoming)&&udp.back().is_some_and(|p|SparseAdmission::key(p.meta)==Some(last))&&
                                sp.counts.get(&last).copied().unwrap_or(0)>sp.counts.get(&incoming).copied().unwrap_or(0)+1
                            });
                            if repeated>own+1&&fair_tail_ok{victim=udp.pop_back();}
                        }
                    }
                }
                if victim.is_none()&&meta.class==WorkClass::Elastic{
                    if let Some(sparse)=state.sparse.as_mut(){
                        if let Some(idx)=sparse.additional_victim(meta,udp){victim=udp.remove(idx);}
                    }
                }
                if victim.is_none(){if let Some(age)=state.age.as_mut(){age.refused(meta,udp,state.isolation.as_ref().map(|d|&d.ready),state.count.saturating_sub(used_extra));}if isolated{state.isolation.as_mut().unwrap().refused+=1;}if let Some(p)=state.bulk_pressure.as_mut(){p.event(meta,1);}state.refused[i]+=1;if meta.h3247_echo(){if let Some(e)=state.echo.as_mut(){e.refused+=1;}}return Err(OfferError::Full)}
                if let (Some(sparse),Some(old))=(state.sparse.as_mut(),victim.as_ref()){sparse.removed(old.meta);}
                if let (Some(p),Some(old))=(state.bulk_pressure.as_mut(),victim.as_ref()){p.event(old.meta,2);}
                if let Some(old)=victim.as_ref(){state.removed_ordinary_elastic(old.meta);}
                if let (Some(age),Some(old))=(state.age.as_mut(),victim.as_ref()){age.finish(old.age,true);}
                state.count-=1;state.evicted+=1;
            }
            let empty=s.count==0;
            let first_elastic=meta.class==WorkClass::Elastic&&s.elastic_len()==0;
            let age=if s.age.is_some(){
                let base_before=s.count+usize::from(victim.is_some())-used_extra;
                let pressure=base_before.saturating_mul(4)>=self.capacity.saturating_mul(3);
                s.age.as_mut().unwrap().admit(meta,pressure)
            }else{None};
            s.push(Item{meta,packet:make(),age},isolated);
            let gate=match meta.class{WorkClass::Middle=>s.middle_admission.as_mut(),WorkClass::Local=>s.local_admission.as_mut(),WorkClass::Elastic=>None};
            if let Some(m)=gate{m.inserted(meta);if tcp_small_margin{m.low_occupancy_admitted+=1;}}
            if meta.h3247_echo(){if let Some(e)=s.echo.as_mut(){e.count+=1;e.peak=e.peak.max(e.count);}}
            if let Some(sparse)=s.sparse.as_mut(){sparse.inserted(meta);}
            if first_elastic{self.elastic_ready.store(true,Ordering::Relaxed);}
            s.count+=1;s.peak=s.peak.max(s.count);s.admitted[i]+=1;
            if i==2&&s.ready[2].cap!=0{
                let pressure=s.count.saturating_sub(s.elastic_len().min(self.elastic_extra))>=limit;
                let (known,flows)=s.sparse.as_ref().filter(|sp|sp.active&&sp.invariant_errors==0).map_or((0,0),|sp|(sp.known,sp.counts.len()));
                s.ready[2].maybe_activate(pressure,known,flows);
            }
            if let Some(p)=s.bulk_pressure.as_mut(){p.event(meta,0);}if self.bulk_pressure{self.observe_bulk_pressure(&mut s);}
            if protected{s.elastic_extra_offers+=1;}
            if self.elastic_extra!=0{s.elastic_extra_peak=s.elastic_extra_peak.max(s.elastic_len().min(self.elastic_extra));}
            if let Some(hint)=&self.count_hint{hint.store(s.count,Ordering::Relaxed);}
            drop(s);drop(victim);
            if empty{self.wake.notify_one();}
            Ok(())
        }
        // Peek computes the exact same candidate used by ordinary dequeue,
        // conditional receive and prefix receive. No turn/credit mutation on
        // a predicate mismatch; diagnostic scan CPU/count alone may accrue.
        fn echo_head(&self,s:&mut State<T>)->Option<EchoHead>{
            let class=s.turn.choose(s.ready_flags())?;
            let mut h=EchoHead{class,index:0,scanned:false};
            if !self.echo_enabled||class!=WorkClass::Local{return Some(h)}
            let Some(e)=s.echo.as_ref()else{return Some(h)};
            if e.count==0||s.turn.work()[class as usize]<e.next_work{return Some(h)}
            let ready=&s.ready[class as usize];
            if ready.front().is_some_and(|x|x.meta.h3247_echo()){return Some(h)}
            let begin=h3247_thread_cpu_ns();let mut examined=0u64;
            // At most the original Local queue length (<= capacity). Scan
            // only when a real echo exists, stop at first unknown/fragment;
            // never skip an earlier echo, even if another key is ready.
            for (i,p) in ready.iter().enumerate(){
                examined+=1;
                if p.meta.h3247_barrier(){break}
                if p.meta.h3247_echo(){h.index=i;break}
            }
            let cpu=h3247_thread_cpu_ns().saturating_sub(begin);
            let e=s.echo.as_mut().unwrap();e.scans+=1;e.examined+=examined;e.scan_cpu_ns=e.scan_cpu_ns.saturating_add(cpu);
            h.scanned=true;Some(h)
        }
        fn echo_packet<'a>(&self,s:&'a State<T>,h:EchoHead)->Option<&'a T>{
            if h.index==0{s.front(h.class).map(|i|&i.packet)}else{s.ready[h.class as usize].get(h.index).map(|i|&i.packet)}
        }
        fn pop_echo_head(&self,s:&mut State<T>,h:EchoHead)->T{
            // Reserve only the next actual Local work quantum following an
            // actual dequeue; a rejected peek cannot advance the quota.
            if h.scanned{
                let work=s.turn.work()[WorkClass::Local as usize];
                let e=s.echo.as_mut().unwrap();e.next_work=work.saturating_add(24);
                if h.index!=0{e.promoted+=1;e.max_bypass=e.max_bypass.max(h.index);}
            }
            if h.index==0{return self.pop_selected(s,h.class)}
            let item=s.ready[h.class as usize].remove(h.index).expect("selected echo remains under same lock");
            self.finish_pop(s,h.class,item)
        }
        fn pop(&self,s:&mut State<T>)->Option<T>{
            if self.echo_enabled{let h=self.echo_head(s)?;return Some(self.pop_echo_head(s,h))}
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
            if item.meta.h3247_echo(){if let Some(e)=s.echo.as_mut(){assert!(e.count>0);e.count-=1;e.served+=1;}}
            let elastic_drained=class==WorkClass::Elastic&&s.elastic_len()==0;
            if let Some(sparse)=s.sparse.as_mut(){sparse.removed(item.meta);if elastic_drained{sparse.idle();}}
            if elastic_drained{self.elastic_ready.store(false,Ordering::Relaxed);}
            if let Some(age)=s.age.as_mut(){age.finish(item.age,false);}
            s.count-=1;s.served[i]+=1;s.turn.charge(item.meta);
            if let Some(p)=s.bulk_pressure.as_mut(){p.event(item.meta,3);}
            let state=&mut *s;
            if let Some(m)=state.middle_admission.as_mut(){
                m.removed(item.meta);
                if m.active&&m.low(self.capacity,state.count,state.ready[WorkClass::Middle as usize].len()){m.clear();}
            }
            if let Some(m)=state.local_admission.as_mut(){
                m.removed(item.meta);
                if m.active&&m.low(self.capacity,state.count,state.ready[WorkClass::Local as usize].len()){m.clear();}
            }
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
        channel_with_uplink_options(cap,meta,fair,elastic_extra,priority,false)
    }
    pub(crate) fn channel_with_uplink_options<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool,sparse_enabled:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_echo_ready(cap,meta,fair,elastic_extra,priority,sparse_enabled,false)
    }
    pub(crate) fn channel_with_echo_ready<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool,sparse_enabled:bool,echo_enabled:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_all_options(cap,meta,fair,elastic_extra,priority,sparse_enabled,echo_enabled,false,false)
    }
    pub(crate) fn channel_with_middle_admission<T>(cap:usize,meta:fn(&T)->WorkMeta,elastic_extra:usize,enabled:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_all_options(cap,meta,false,elastic_extra,false,false,false,enabled,false)
    }
    // Same protected Middle FIFO, coexist with existing client Local echo
    // and Elastic sparse admission. Neither feature owns an extra Middle slot.
    pub(crate) fn channel_with_client_middle_admission<T>(cap:usize,meta:fn(&T)->WorkMeta,elastic_extra:usize,sparse_enabled:bool,echo_enabled:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_all_options(cap,meta,false,elastic_extra,false,sparse_enabled,echo_enabled,true,false)
    }
    pub(crate) fn channel_with_game_tcp_admission<T>(cap:usize,meta:fn(&T)->WorkMeta,elastic_extra:usize)->(WorkTx<T>,WorkRx<T>){
        channel_with_all_options(cap,meta,false,elastic_extra,false,false,false,true,true)
    }
    fn channel_with_all_options<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool,sparse_enabled:bool,echo_enabled:bool,middle_admission:bool,game_tcp_admission:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_bulk_pressure_options(cap,meta,fair,elastic_extra,priority,sparse_enabled,echo_enabled,middle_admission,game_tcp_admission,false)
    }
    fn channel_with_bulk_pressure_options<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool,sparse_enabled:bool,echo_enabled:bool,middle_admission:bool,game_tcp_admission:bool,bulk_pressure:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_isolation_options(cap,meta,fair,elastic_extra,priority,sparse_enabled,echo_enabled,middle_admission,game_tcp_admission,bulk_pressure,false)
    }
    fn channel_with_isolation_options<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool,sparse_enabled:bool,echo_enabled:bool,middle_admission:bool,game_tcp_admission:bool,bulk_pressure:bool,isolation:bool)->(WorkTx<T>,WorkRx<T>){
        channel_with_isolation_input(cap,meta,fair,elastic_extra,priority,sparse_enabled,echo_enabled,middle_admission,game_tcp_admission,bulk_pressure,isolation,None,false)
    }
    fn channel_with_isolation_input<T>(cap:usize,meta:fn(&T)->WorkMeta,fair:bool,elastic_extra:usize,priority:bool,sparse_enabled:bool,echo_enabled:bool,middle_admission:bool,game_tcp_admission:bool,bulk_pressure:bool,isolation:bool,bulk_input_ip:Option<for<'a> fn(&'a T)->Option<&'a [u8]>>,flow_fair_admission:bool)->(WorkTx<T>,WorkRx<T>){
        assert!(!isolation||(bulk_pressure&&!fair&&!priority));
        assert!(!flow_fair_admission||(!bulk_pressure&&!isolation&&!priority&&!fair));
        assert!(cap>=8);
        assert!(!(priority&&echo_enabled));
        assert!(!(middle_admission&&(fair||priority)));
        assert!(elastic_extra<=128);
        let use_hint=std::env::var_os("WBD_H3179_MAILBOX_BATCH").as_deref()==Some(std::ffi::OsStr::new("1"))||std::env::var_os("WBD_H3179_ALL_MIDDLE").as_deref()==Some(std::ffi::OsStr::new("1"));
        let s=Arc::new(Shared{capacity:cap,elastic_extra,meta,bulk_input_ip,senders:AtomicUsize::new(1),wake:Condvar::new(),elastic_ready:AtomicBool::new(false),count_hint:use_hint.then(||AtomicUsize::new(0)),priority,sparse_enabled,echo_enabled,bulk_pressure,flow_fair_admission,
            state:Mutex::new(State{ready:std::array::from_fn(|_|ReadyQueue::new()),middle_fair:fair.then(MiddleFair::new),count:0,live:true,turn:ServiceTurn::default(),peak:0,admitted:[0;3],served:[0;3],refused:[0;3],evicted:0,prefix_calls:0,prefix_items:0,elastic_extra_peak:0,elastic_extra_offers:0,priority_next:[0;3],priority_scans:0,priority_pops:[0;3],priority_bypass_max:0,sparse:(sparse_enabled||flow_fair_admission).then(||{let mut s=SparseAdmission::new(cap+elastic_extra);s.fair=flow_fair_admission;s}),echo:echo_enabled.then(EchoReady::default),middle_admission:middle_admission.then(||if game_tcp_admission{MiddleAdmission::game(WorkClass::Middle)}else{MiddleAdmission::default()}),local_admission:game_tcp_admission.then(||MiddleAdmission::game(WorkClass::Local)),bulk_pressure:bulk_pressure.then(BulkPressure::default),isolation:isolation.then(||SparseIsolation::new(cap,elastic_extra)),cold_replaced:false,age:(std::env::var_os("WBD_H3296_QUEUE_AGE").as_deref()==Some(std::ffi::OsStr::new("1"))).then(||Box::new(QueueAge::new()))})});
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
        pub(crate) fn bulk_pressure_enabled(&self)->bool{matches!(self,Self::Work(s) if s.bulk_pressure)}
        pub(crate) fn bulk_isolation_enabled(&self)->bool{
            if let Self::Work(s)=self{s.state.lock().unwrap().isolation.is_some()}else{false}
        }
        pub(crate) fn bulk_pressure_cold(&self,rx:&WorkRx<T>,source_ip:for<'a> fn(&'a T)->Option<&'a [u8]>,isolation:bool)->Result<Option<(WorkTx<T>,WorkRx<T>)>,()>{
            let (Self::Work(s),WorkRx::Work(r))=(self,rx)else{return Ok(None)};
            if !Arc::ptr_eq(s,r){return Err(())}
            if s.bulk_pressure||s.flow_fair_admission{return Ok(None)}
            if Arc::strong_count(s)!=2||s.senders.load(Ordering::Acquire)!=1{return Err(())}
            let mut q=s.state.lock().unwrap();
            if !q.live||q.count!=0||q.peak!=0||q.admitted!=[0;3]||q.refused!=[0;3]||q.ready.iter().any(|v|!v.is_empty()){return Err(())}
            if s.priority||q.middle_fair.is_some(){return Ok(None)}
            let middle=q.middle_admission.is_some();
            let game=q.local_admission.is_some();
            let pair=channel_with_isolation_input(s.capacity,s.meta,false,s.elastic_extra,false,s.sparse_enabled,s.echo_enabled,middle,game,true,isolation,Some(source_ip),false);
            q.live=false;q.cold_replaced=true;Ok(Some(pair))
        }
        pub(crate) fn h3296_fair_admission_enabled(&self)->bool{matches!(self,Self::Work(s) if s.flow_fair_admission)}
        pub(crate) fn h3296_fair_admission_cold(&self,rx:&WorkRx<T>,source_ip:for<'a> fn(&'a T)->Option<&'a [u8]>)->Result<Option<(WorkTx<T>,WorkRx<T>)>,()>{
            let (Self::Work(s),WorkRx::Work(r))=(self,rx)else{return Ok(None)};
            if !Arc::ptr_eq(s,r){return Err(())}
            if s.bulk_pressure||s.flow_fair_admission{return Ok(None)}
            if Arc::strong_count(s)!=2||s.senders.load(Ordering::Acquire)!=1{return Err(())}
            let mut q=s.state.lock().unwrap();
            if !q.live||q.count!=0||q.peak!=0||q.admitted!=[0;3]||q.refused!=[0;3]||q.ready.iter().any(|v|!v.is_empty()){return Err(())}
            if s.priority||q.middle_fair.is_some(){return Ok(None)}
            let pair=channel_with_isolation_input(s.capacity,s.meta,false,s.elastic_extra,false,s.sparse_enabled,s.echo_enabled,q.middle_admission.is_some(),q.local_admission.is_some(),false,false,Some(source_ip),true);
            q.live=false;q.cold_replaced=true;Ok(Some(pair))
        }
        pub(crate) fn h3297_enable_service_cold(&self,rx:&WorkRx<T>)->Result<bool,()>{
            let (Self::Work(s),WorkRx::Work(r))=(self,rx)else{return Ok(false)};
            if !s.flow_fair_admission{return Ok(false)}
            if !Arc::ptr_eq(s,r)||Arc::strong_count(s)!=2||s.senders.load(Ordering::Acquire)!=1{return Err(())}
            let mut q=s.state.lock().unwrap();
            if !q.live||q.count!=0||q.peak!=0||q.admitted!=[0;3]||q.refused!=[0;3]||q.ready.iter().any(|v|!v.is_empty()){return Err(())}
            q.ready[2].cap=s.capacity+s.elastic_extra;Ok(true)
        }
        pub(crate) fn bulk_pressure_discard_cold(&self,rx:&WorkRx<T>){
            if let (Self::Work(s),WorkRx::Work(r))=(self,rx){
                if s.bulk_pressure&&Arc::ptr_eq(s,r)&&Arc::strong_count(s)==2&&s.senders.load(Ordering::Acquire)==1{
                    let mut q=s.state.lock().unwrap();
                    if q.count==0&&q.peak==0&&q.admitted==[0;3]&&q.refused==[0;3]{q.live=false;q.cold_replaced=true;}
                }
            }
        }
        pub(crate) fn is_work(&self)->bool{matches!(self,Self::Work(_))}
        pub(crate) fn source_meta(&self,ip:&[u8],bytes:usize)->WorkMeta{
            let mut meta=if matches!(self,Self::Work(s) if s.echo_enabled){WorkMeta::h3247_source(ip)}else if matches!(self,Self::Work(s) if s.priority||s.sparse_enabled){WorkMeta::h3218_source(ip)}else{WorkMeta::source(ip)};
            if self.bulk_pressure_enabled()||self.h3296_fair_admission_enabled(){meta=meta.h3288_pressure_meta(ip);}
            meta.cost=1+bytes.div_ceil(1024);meta
        }
        pub(crate) fn offer(&self,meta:WorkMeta,make:impl FnOnce()->T)->Result<(),OfferError>{
            match self{Self::Work(s)=>s.offer(meta,make),Self::Fifo(_)=>unreachable!("work admission on legacy FIFO")}
        }
        pub(crate) fn try_send(&self,p:T)->Result<(),TrySendError<T>>{match self{
            Self::Fifo(t)=>t.try_send(p),
            Self::Work(s)=>{
                let mut meta=(s.meta)(&p);
                if let Some(ip)=s.bulk_input_ip.and_then(|source|source(&p)){meta=meta.h3288_pressure_meta(ip);}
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
        pub(crate) fn bulk_pressure_snapshot(&self,now_ns:u64)->Option<BulkPressureSnapshot>{
            let Self::Work(s)=self else{return None};if !s.bulk_pressure{return None}
            let mut q=s.state.lock().unwrap();let elastic=q.elastic_len();let base=q.count.saturating_sub(elastic.min(s.elastic_extra));
            let snapshot=q.bulk_pressure.as_mut()?.snapshot(now_ns,base,s.capacity,elastic);
            q.reconcile_isolation();
            Some(snapshot)
        }
        pub(crate) fn bulk_isolation_set_active(&self,active:bool)->bool{
            let Self::Work(s)=self else{return false};
            let mut q=s.state.lock().unwrap();
            let Some(d)=q.isolation.as_ref()else{return false};
            if d.active!=active{
                if active{
                    let unknown=q.ready[2].iter().filter(|p|BulkPressure::key(p.meta).is_none()).count();
                    let d=q.isolation.as_mut().unwrap();
                    d.active=true;d.activations+=1;d.unknown=unknown;d.next_service=0;
                }else{
                    q.demote_isolation_all();
                    let d=q.isolation.as_mut().unwrap();
                    d.active=false;d.deactivations+=1;d.unknown=0;
                }
            }
            true
        }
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
            if s.echo_enabled{let h=s.echo_head(&mut q)?;if !accept(s.echo_packet(&q,h)?){return None}return Some(s.pop_echo_head(&mut q,h))}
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
                if s.echo_enabled{
                    let Some(h)=s.echo_head(&mut q)else{break};
                    let Some(mapped)=s.echo_packet(&q,h).and_then(&mut map)else{break};
                    out.push((mapped,s.pop_echo_head(&mut q,h)));continue
                }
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
            let mut q=s.state.lock().unwrap();q.live=false;if q.cold_replaced{return}
            let age_pending=q.age.as_ref().map(|_|AgePending::capture(&q));
            if q.ready[2].cap!=0{let r=&q.ready[2];eprintln!("H3297_FAIR_ELASTIC_SERVICE_STOP activations={} barriers={} served={} pending={} consistent={}",r.activations,r.blocks,r.served,r.len(),r.consistent()&&q.count==q.ready.iter().map(|x|x.len()).sum::<usize>()&&q.admitted.iter().sum::<u64>()==q.served.iter().sum::<u64>()+q.evicted+q.count as u64);}
            if let Some(p)=q.bulk_pressure.as_ref(){eprintln!("H3288_BULK_PRESSURE_STOP activations={} qualified_windows={} sparse_offered={} sparse_served={} sparse_refused={} sparse_evicted={} unknown_candidates={}",p.activations,p.qualified_windows,p.totals[0],p.totals[1],p.totals[2],p.totals[3],p.unknown_candidates);}
            if let Some(d)=q.isolation.as_ref(){
                let consistent=q.count==q.ready.iter().map(|x|x.len()).sum::<usize>()+d.ready.len()
                    &&d.ready.len()<=d.cap&&q.count<=s.capacity+s.elastic_extra
                    &&q.admitted.iter().sum::<u64>()==q.served.iter().sum::<u64>()+q.evicted+q.count as u64
                    &&d.admitted+d.migrated==d.served+d.demoted+d.ready.len() as u64
                    &&(!d.active||d.unknown==q.ready[2].iter().filter(|p|BulkPressure::key(p.meta).is_none()).count())
                    &&d.invariant_errors==0;
                eprintln!("H3288_SPARSE_ISOLATION_STOP active={} capacity={} protected_cap={} per_flow={} activations={} deactivations={} peak={} admitted={} migrated={} migrations={} blocked_migration={} demoted={} reclaimed={} refused={} served={} barriers={} pending={} ordinary_pending={} invariant_errors={} consistent={}",
                    d.active,s.capacity+s.elastic_extra,d.cap,d.per_flow,d.activations,d.deactivations,d.peak,d.admitted,d.migrated,d.migrations,d.blocked_migration,d.demoted,d.reclaimed,d.refused,d.served,d.barriers,d.ready.len(),q.ready[2].len(),d.invariant_errors,consistent);
            }
            eprintln!("WBD_M0_WORK_CREDIT_STOP capacity={} peak={} admitted={:?} served={:?} refused={:?} udp_evicted={} pending={} work={:?}",
                s.capacity+s.elastic_extra,q.peak,q.admitted,q.served,q.refused,q.evicted,q.count,q.turn.work());
            if let Some(sparse)=q.sparse.take(){
                if sparse.fair{eprintln!("H3296_FAIR_ADMISSION_STOP attempts={} replaced={} refused={} protected_tail={} active={} consistent={}",sparse.attempts,sparse.sparse_evictions,sparse.sparse_refused,sparse.protected_sparse_tail,sparse.active,sparse.consistent(&q.ready[2]));}
                eprintln!("H3221_SPARSE_UDP_ADMISSION_STOP attempts={} sparse_evictions={} sparse_refused={} peak_known={} peak_flows={} peak_flow={} pending_known={} map_consistent={} invariant_errors={} max_bypass={} protected_sparse_tail={} protected_tail_max_bypass={} active={} activations={} activation_scanned={}",
                    sparse.attempts,sparse.sparse_evictions,sparse.sparse_refused,sparse.peak_known,sparse.peak_flows,sparse.peak_flow,sparse.known,
                    sparse.consistent_with(&q.ready[WorkClass::Elastic as usize],q.isolation.as_ref().map(|d|&d.ready)),sparse.invariant_errors,sparse.max_bypass,sparse.protected_sparse_tail,sparse.protected_tail_max_bypass,sparse.active,sparse.activations,sparse.activation_scanned);
            }
            if let Some(e)=q.echo.as_ref(){
                let observed=q.ready[WorkClass::Local as usize].iter().filter(|p|p.meta.h3247_echo()).count();
                eprintln!("H3247_ECHO_READY_STOP offered={} refused={} served={} pending={} peak={} scans={} examined={} promoted={} max_bypass={} scan_cpu_ns={} consistent={}",e.offered,e.refused,e.served,e.count,e.peak,e.scans,e.examined,e.promoted,e.max_bypass,e.scan_cpu_ns,observed==e.count&&e.offered==e.refused+e.served+e.count as u64);
            }
            if let Some(m)=q.middle_admission.take(){
                if m.game_class.is_some(){log_h3276_game_tcp_stop(&m,&q.ready[WorkClass::Middle as usize]);}
                else{eprintln!("H3271_MIDDLE_ADMISSION_STOP activations={} scanned={} early={} low_occupancy_admitted={} active={} known={} peak_known={} peak_flows={} invariant_errors={} consistent={}",m.activations,m.scanned,m.early,m.low_occupancy_admitted,m.active,m.known,m.peak_known,m.peak_flows,m.invariant_errors,m.consistent(&q.ready[WorkClass::Middle as usize]));}
            }
            if let Some(m)=q.local_admission.take(){log_h3276_game_tcp_stop(&m,&q.ready[WorkClass::Local as usize]);}
            if s.priority{eprintln!("H3218_UPLINK_SHARED_PRIORITY_STOP scans={} pops={:?} max_bypass={}",q.priority_scans,q.priority_pops,q.priority_bypass_max);}
            if s.elastic_extra!=0{eprintln!("H3188_ELASTIC_RESERVE base={} extra={} peak_extra={} protected_offers={}",s.capacity,s.elastic_extra,q.elastic_extra_peak,q.elastic_extra_offers);}
            if let Some(hint)=&s.count_hint{eprintln!("H3179_MAILBOX count_hint=true prefix_calls={} prefix_items={}",q.prefix_calls,q.prefix_items);hint.store(0,Ordering::Relaxed);}
            if let Some(f)=q.middle_fair.take(){eprintln!("H3180_MIDDLE_FAIR peak_flows={} peak_depth={} pops={} multi_pops={} pending_flows={}",f.peak_flows,f.peak_depth,f.pops,f.multi_pops,f.active.len());drop(f);}
            for list in &mut q.ready{list.clear();}
            if let Some(d)=q.isolation.as_mut(){d.ready.clear();}
            q.count=0;s.elastic_ready.store(false,Ordering::Relaxed);
            if let (Some(age),Some(pending))=(q.age.as_ref(),age_pending.as_ref()){age.report(pending);}
        }}
    }

    #[cfg(test)]
    mod tests{
        use super::*;
        fn meta(v:&(WorkClass,u32))->WorkMeta{WorkMeta::packet(v.0,1200,None)}
        #[test]
        fn h3296_queue_age_sample_receipts_and_quantile_bounds(){
            let mut h=AgeHist::new();
            for us in [0,99,100,9999,10_000,99_999,100_000,999_999,1_000_000]{h.observe(us)}
            assert_eq!(h.percentile(50),11_000);assert_eq!(h.percentile(95),u64::MAX);
            assert_eq!(h.hist[280],1);
            let (tx,rx)=channel(16,meta);
            let WorkRx::Work(shared)=&rx else{panic!("mailbox")};
            shared.state.lock().unwrap().age=Some(Box::new(QueueAge::new()));
            for n in 0..4096{tx.try_send((WorkClass::Local,n)).unwrap();assert_eq!(rx.try_recv().unwrap(),(WorkClass::Local,n));}
            let q=shared.state.lock().unwrap();let a=q.age.as_ref().unwrap();
            assert_eq!(a.seen[2],4096);let h=&a.strata[2];assert!(h.admitted>0);assert_eq!(h.admitted,h.served);
            assert_eq!(h.hist.iter().sum::<u64>(),h.served);assert_eq!(h.pending(),0);
            let mut a=QueueAge::new();a.strata[4].admitted=3;
            let stamp=Some(AgeStamp{at:std::time::Instant::now(),stratum:4,flow:None});
            a.finish(stamp,true);a.finish(stamp,false);
            assert_eq!((a.strata[4].served,a.strata[4].evicted,a.strata[4].pending()),(1,1,1));
        }
        #[test]
        fn h3297_queue_age_arena_migration_preserves_stamp_and_pending(){
            let (t0,r0)=channel(64,|p:&Vec<u8>|WorkMeta::source(p));
            fn ip(p:&Vec<u8>)->Option<&[u8]>{Some(p.as_slice())}
            let (t,r)=t0.h3296_fair_admission_cold(&r0,ip).unwrap().unwrap();
            assert!(t.h3297_enable_service_cold(&r).unwrap());
            let WorkRx::Work(shared)=&r else{panic!("work mailbox")};
            let stamp=AgeStamp{at:std::time::Instant::now(),stratum:4,flow:None};
            {
                let mut q=shared.state.lock().unwrap();
                q.age=Some(Box::new(QueueAge::new()));
                // Seed a marked item after its ordinary admission and
                // before activation; next real admissions do the migration.
            }
            t.try_send(h3221_packet(1,0,64)).unwrap();
            {
                let mut q=shared.state.lock().unwrap();
                assert!(q.ready[2].arena.is_none());
                // Direct test fixture stamp; no production override.
                let p=q.ready[2].fifo.front_mut().unwrap();
                assert!(p.age.is_none());p.age=Some(stamp);
                q.age.as_mut().unwrap().strata[4].admitted+=1;
            }
            for n in 1..40{t.try_send(h3221_packet(1,n,64)).unwrap();}
            for n in 0..16{t.try_send(h3221_packet(2,n,64)).unwrap();}
            t.try_send(h3221_packet(3,0,64)).unwrap();
            {
                let q=shared.state.lock().unwrap();assert!(q.ready[2].arena.is_some());
                let actual=q.ready[2].iter().find(|p|p.packet[20]==1&&p.packet[28]==0).unwrap().age.unwrap();
                assert_eq!(actual.at,stamp.at);assert_eq!(actual.stratum,stamp.stratum);
                let p=AgePending::capture(&q);assert_eq!(p.items,p.expected);
                for (i,h) in q.age.as_ref().unwrap().strata.iter().enumerate(){assert_eq!(h.pending(),p.strata[i]);}
            }
            while r.try_recv().is_ok(){}
            let q=shared.state.lock().unwrap();
            let p=AgePending::capture(&q);assert_eq!((p.items,p.expected),(0,0));
            for (i,h) in q.age.as_ref().unwrap().strata.iter().enumerate(){assert_eq!(h.pending(),p.strata[i]);}
        }
        #[test]
        fn h3276_game_two_class_live_occupancy_preserves_original_credits_and_fifo(){
            fn key(v:u8)->[u8;13]{let mut k=[0;13];k[0]=6;k[12]=v;k}
            fn m(v:&(WorkClass,Option<[u8;13]>,u32))->WorkMeta{WorkMeta::packet(v.0,64,v.1)}
            let (tx,rx)=channel_with_game_tcp_admission(128,m,32);
            let WorkRx::Work(shared)=&rx else{panic!("mailbox")};
            let (a,b)=(key(1),key(2));
            for n in 0..56{assert!(tx.try_send((WorkClass::Middle,Some(a),n)).is_ok());}
            for n in 0..56{assert!(tx.try_send((WorkClass::Local,Some(b),100+n)).is_ok());}
            {
                let q=shared.state.lock().unwrap();
                assert_eq!(q.count,112);assert_eq!(q.middle_admission.as_ref().unwrap().activations,0);
                assert_eq!(q.local_admission.as_ref().unwrap().activations,0);
            }
            assert!(matches!(tx.try_send((WorkClass::Middle,Some(a),700)),Err(TrySendError::Full(_))));
            assert!(matches!(tx.try_send((WorkClass::Local,Some(b),701)),Err(TrySendError::Full(_))));
            // Same tuple in the other class is new, not represented.
            assert!(tx.try_send((WorkClass::Middle,Some(b),56)).is_ok());
            assert!(tx.try_send((WorkClass::Local,Some(a),156)).is_ok());
            // Unknown/ICMP remains at original dynamic limit.
            assert!(tx.try_send((WorkClass::Local,None,157)).is_ok());
            let mut icmp=[0;13];icmp[0]=1;
            assert!(tx.try_send((WorkClass::Local,Some(icmp),158)).is_ok());
            for n in 57..61{assert!(tx.try_send((WorkClass::Middle,Some(b),n)).is_ok());}
            assert!(matches!(tx.try_send((WorkClass::Local,None,702)),Err(TrySendError::Full(_))));
            {
                let q=shared.state.lock().unwrap();assert_eq!(q.count,120);
                let mid=q.middle_admission.as_ref().unwrap();let local=q.local_admission.as_ref().unwrap();
                assert_eq!((mid.early,local.early),(1,1));assert_eq!((mid.low_occupancy_admitted,local.low_occupancy_admitted),(5,1));
                assert_eq!((mid.counts.get(&a),local.counts.get(&a)),(Some(&56),Some(&1)));
                assert_eq!((mid.counts.get(&b),local.counts.get(&b)),(Some(&5),Some(&56)));
                assert!(mid.consistent(&q.ready[0])&&local.consistent(&q.ready[1]));
            }
            // Original Elastic-only seats do not open TCP credit. All classes
            // now present, so base expands to 128, exactly as before.
            let mut udp=[0;13];udp[0]=17;
            for n in 0..32{assert!(tx.try_send((WorkClass::Elastic,Some(udp),200+n)).is_ok());}
            for n in 61..69{assert!(tx.try_send((WorkClass::Middle,None,n)).is_ok());}
            let _=tx.try_send((WorkClass::Middle,None,703)).unwrap_err();
            assert!(matches!(tx.try_send((WorkClass::Elastic,Some(udp),704)),Err(TrySendError::Full(_))));
            {
                let q=shared.state.lock().unwrap();assert_eq!(q.count,160);
                assert_eq!(q.ready[2].len(),32);assert_eq!(q.evicted,0);
                assert!(q.middle_admission.as_ref().unwrap().consistent(&q.ready[0]));
                assert!(q.local_admission.as_ref().unwrap().consistent(&q.ready[1]));
            }
            // Prefix consumes the selected class without changing either FIFO.
            let mut prefix=Vec::new();assert_eq!(rx.try_recv_mapped_prefix(2,|p|Some(p.2),&mut prefix),2);
            let mut seen:[Vec<u32>;3]=std::array::from_fn(|_|Vec::new());
            for (_,p) in prefix{seen[p.0 as usize].push(p.2);}
            while let Ok(p)=rx.try_recv(){seen[p.0 as usize].push(p.2);}
            assert_eq!(seen[0],(0..69).collect::<Vec<_>>());
            assert_eq!(seen[1],(100..159).collect::<Vec<_>>());
            assert_eq!(seen[2],(200..232).collect::<Vec<_>>());
            let q=shared.state.lock().unwrap();
            assert_eq!(q.count,0);
            assert!(q.middle_admission.as_ref().unwrap().consistent(&q.ready[0]));
            assert!(q.local_admission.as_ref().unwrap().consistent(&q.ready[1]));
            assert!(!q.middle_admission.as_ref().unwrap().active&&!q.local_admission.as_ref().unwrap().active);
        }
        #[test]
        fn h3276_game_source_preserves_udp_and_excludes_fragments_options_and_icmp(){
            let mut p=vec![0u8;40];p[0]=0x45;p[2..4].copy_from_slice(&40u16.to_be_bytes());p[9]=6;p[32]=0x50;
            assert_eq!(WorkMeta::h3276_game_source(&p).class,WorkClass::Local);
            assert!(WorkMeta::h3276_game_source(&p).key.is_some());
            p[6]=0x20;assert!(WorkMeta::h3276_game_source(&p).key.is_none());
            p[6]=0;p[0]=0x46;assert!(WorkMeta::h3276_game_source(&p).key.is_none());p[0]=0x45;
            p[9]=1;assert!(WorkMeta::h3276_game_source(&p).key.is_none());
            p[9]=17;assert_eq!(WorkMeta::h3276_game_source(&p).key,WorkMeta::source(&p).key);
            assert_eq!(WorkMeta::h3276_game_source(&p).class,WorkClass::Elastic);
        }
        #[test]
        fn h3271_middle_keeps_capacity_fifo_and_sparse_opportunity(){
            fn m(p:&(Option<[u8;13]>,u32))->WorkMeta{WorkMeta::packet(WorkClass::Middle,64,p.0)}
            fn key(v:u8)->Option<[u8;13]>{let mut k=[0;13];k[0]=6;k[12]=v;Some(k)}
            let (tx,rx)=channel_with_middle_admission(128,m,32,true);
            let WorkRx::Work(shared)=&rx else{panic!("mailbox")};
            // Old Middle limit=128−16 for missing Local/Elastic; new margin32.
            for n in 0..80{assert!(tx.try_send((key(1),n)).is_ok());}
            assert!(matches!(tx.try_send((key(1),80)),Err(TrySendError::Full(_))));
            for n in 100..108{assert!(tx.try_send((key(2),n)).is_ok());}
            assert!(matches!(tx.try_send((key(2),108)),Err(TrySendError::Full(_))));
            // Unknown uses exactly its original capacity, never an invented tuple.
            for n in 200..224{assert!(tx.try_send((None,n)).is_ok());}
            assert!(matches!(tx.try_send((None,224)),Err(TrySendError::Full(_))));
            {
                let q=shared.state.lock().unwrap();let a=q.middle_admission.as_ref().unwrap();
                assert_eq!(q.count,112);assert_eq!(a.early,2);assert_eq!(a.low_occupancy_admitted,8);
                assert!(a.consistent(&q.ready[0]));
            }
            assert!(rx.try_recv_if(|_|false).is_none());
            let mut out=Vec::new();assert_eq!(rx.try_recv_mapped_prefix(2,|p|Some(p.1),&mut out),2);
            assert_eq!(out.iter().map(|x|x.1.1).collect::<Vec<_>>(),vec![0,1]);
            for n in 2..80{assert_eq!(rx.try_recv().unwrap().1,n);}
            {
                let q=shared.state.lock().unwrap();let a=q.middle_admission.as_ref().unwrap();
                assert!(!a.active);assert!(a.consistent(&q.ready[0]));
            }
            for n in 100..108{assert_eq!(rx.try_recv().unwrap().1,n);}
            for n in 200..224{assert_eq!(rx.try_recv().unwrap().1,n);}
            assert!(matches!(rx.try_recv(),Err(TryRecvError::Empty)));
        }
        #[test]
        fn h3273_client_middle_echo_and_sparse_share_original_credit_and_order(){
            fn m(p:&(WorkMeta,u32))->WorkMeta{p.0}
            fn k(proto:u8,v:u8)->[u8;13]{let mut k=[0;13];k[0]=proto;k[12]=v;k}
            let (tx,rx)=channel_with_client_middle_admission(128,m,32,true,true);
            let WorkRx::Work(shared)=&rx else{panic!("mailbox")};
            let bulk=WorkMeta::packet(WorkClass::Middle,64,Some(k(6,1)));
            let short=WorkMeta::packet(WorkClass::Middle,64,Some(k(6,2)));
            for n in 0..80{assert!(tx.try_send((bulk,n)).is_ok());}
            assert!(matches!(tx.try_send((bulk,80)),Err(TrySendError::Full(_))));
            for n in 100..108{assert!(tx.try_send((short,n)).is_ok());}
            let mut udp=WorkMeta::packet(WorkClass::Elastic,64,Some(k(17,1)));udp.h3218_flags=3;
            for n in 200..232{assert!(tx.try_send((udp,n)).is_ok());}
            let mut echo=WorkMeta::packet(WorkClass::Local,64,Some(k(1,3)));echo.h3218_flags=7;
            let local=WorkMeta::packet(WorkClass::Local,64,Some(k(6,4)));
            assert!(tx.try_send((local,300)).is_ok());assert!(tx.try_send((echo,301)).is_ok());
            {
                let q=shared.state.lock().unwrap();let a=q.middle_admission.as_ref().unwrap();
                assert_eq!(q.count,122);assert_eq!(q.echo.as_ref().unwrap().count,1);
                assert_eq!(q.elastic_extra_peak,32);assert!(a.consistent(&q.ready[0]));
                assert!(q.sparse.as_ref().unwrap().consistent(&q.ready[2]));
            }
            assert!(rx.try_recv_if(|_|false).is_none());
            let mut out=Vec::new();rx.try_recv_mapped_prefix(4,|p|Some(p.1),&mut out);
            let mut received:Vec<(WorkMeta,u32)>=out.into_iter().map(|p|p.1).collect();
            while let Ok(p)=rx.try_recv(){received.push(p);}
            assert_eq!(received.len(),122);
            assert_eq!(received.iter().filter(|p|p.0.class==WorkClass::Middle).map(|p|p.1).collect::<Vec<_>>(),(0..80).chain(100..108).collect::<Vec<_>>());
            assert_eq!(received.iter().filter(|p|p.0.class==WorkClass::Elastic).map(|p|p.1).collect::<Vec<_>>(),(200..232).collect::<Vec<_>>());
            let q=shared.state.lock().unwrap();
            assert_eq!(q.echo.as_ref().unwrap().served,1);assert_eq!(q.echo.as_ref().unwrap().count,0);
            assert!(q.middle_admission.as_ref().unwrap().consistent(&q.ready[0]));assert!(q.sparse.as_ref().unwrap().consistent(&q.ready[2]));
            assert_eq!(q.count,0);assert_eq!(q.refused[0],1);assert_eq!(q.evicted,0);
        }
        #[test]
        fn h3271_structural_metadata_and_disabled_gate_do_not_change_old_admission(){
            let mut p=vec![0u8;44];p[0]=0x45;p[2..4].copy_from_slice(&44u16.to_be_bytes());p[9]=6;p[12]=10;p[16]=20;
            p[22..24].copy_from_slice(&16440u16.to_be_bytes());p[32]=0x50;p[33]=0x11;
            let m=WorkMeta::h3271_middle(&p);assert!(m.key.is_some());assert_eq!(m.h3218_flags,0);
            p[6]=0x20;assert!(WorkMeta::h3271_middle(&p).key.is_none());p[6]=0;
            let (tx,rx)=channel_with_middle_admission(64,|p:&Vec<u8>|WorkMeta::h3271_middle(p),0,false);
            // Disabled admission must preserve old limit even with tuple metadata.
            for _ in 0..56{assert!(tx.try_send(p.clone()).is_ok());}
            assert!(matches!(tx.try_send(p.clone()),Err(TrySendError::Full(_))));
            let WorkRx::Work(shared)=&rx else{panic!("mailbox")};
            assert!(rx.try_recv().is_ok());
            let q=shared.state.lock().unwrap();assert!(q.middle_admission.is_none());assert_eq!(q.count,55);assert_eq!(q.refused[0],1);
        }
        fn h3221_packet(flow:u8,seq:u8,bytes:usize)->Vec<u8>{
            let mut ip=vec![0u8;bytes];ip[0]=0x45;ip[2..4].copy_from_slice(&(bytes as u16).to_be_bytes());
            ip[8]=64;ip[9]=17;ip[12]=10;ip[16]=20;
            ip[20]=flow;ip[22]=7;ip[24..26].copy_from_slice(&((bytes-20) as u16).to_be_bytes());ip[28]=seq;
            ip
        }
        fn h3221_meta(p:&Vec<u8>)->WorkMeta{WorkMeta::h3218_source(p)}
        fn h3289_test_ip(p:&Vec<u8>)->Option<&[u8]>{Some(p.as_slice())}
        #[test]
        fn h3288_bulk_witness_preserves_original_admission_and_no_cold_rebuild_after_work(){
            let (t,r)=channel_with_middle_admission(64,h3221_meta,32,true);
            let clone=t.clone();assert!(t.bulk_pressure_cold(&r,h3289_test_ip,false).is_err());drop(clone);
            let (ct,cr)=t.bulk_pressure_cold(&r,h3289_test_ip,false).unwrap().unwrap();
            let (ot,orr)=channel_with_middle_admission(64,h3221_meta,32,true);
            assert!(ct.bulk_pressure_enabled());assert!(orr.bulk_pressure_snapshot(0).is_none());
            assert!(cr.bulk_pressure_snapshot(0).is_some());
            for n in 0..100{
                let p=h3221_packet(if n%10==0{9}else{1},n,if n%10==0{64}else{1200});
                assert_eq!(ct.try_send(p.clone()).is_ok(),ot.try_send(p).is_ok());
            }
            assert_eq!(cr.queued_work(),orr.queued_work());
            while let Ok(p)=cr.try_recv(){assert_eq!(p,orr.try_recv().unwrap());}
            assert!(orr.try_recv().is_err());
            let (used_t,used_r)=channel(64,h3221_meta);used_t.try_send(h3221_packet(1,0,64)).unwrap();
            assert!(used_t.bulk_pressure_cold(&used_r,h3289_test_ip,false).is_err());
        }
        #[test]
        fn h3288_bulk_witness_uses_offer_cadence_not_queue_occupancy(){
            let (t,r)=channel_with_bulk_pressure_options(64,h3221_meta,false,0,false,false,false,false,false,true);
            let first=r.bulk_pressure_snapshot(0).unwrap();assert!(!first.pressure_active);
            for n in 0..40{t.try_send(h3221_packet(1,n,1200)).unwrap();}
            let mut high_small=0u64;
            for window in 1..=3{
                // Real offered voice, even refused, and a same-sized high
                // PPS flow. Never drain this queue; low-rate demand must
                // still qualify and actual full queue must remain unchanged.
                for n in 0..5{let _=t.try_send(h3221_packet(9,n,64));}
                for n in 0..200{let _=t.try_send(h3221_packet(10,n,64));high_small+=1;}
                let s=r.bulk_pressure_snapshot(window*100_000_000).unwrap();
                assert!(s.pressure_active);assert!(s.base_peak_since_snapshot>=40);
                if window==1{assert!(!s.sparse_demand);}else{assert!(s.sparse_demand);assert_eq!(s.sparse_offered,(window-1)*5);}
                assert!(s.sparse_offered<high_small);
            }
        }
        #[test]
        fn h3288_d_same_capacity_cadence_fifo_and_real_work(){
            let (t,r)=channel_with_isolation_options(64,h3221_meta,false,32,false,false,false,false,false,true,true);
            assert!(t.bulk_isolation_enabled());assert!(r.bulk_isolation_set_active(true));
            let WorkRx::Work(owner)=&r else{panic!("expected mailbox")};
            r.bulk_pressure_snapshot(0).unwrap();
            for n in 0..80{t.try_send(h3221_packet(1,n,1200)).unwrap();}
            for window in 1..=2{
                for n in 0..5{let _=t.try_send(h3221_packet(9,window*5+n,64));}
                for n in 0..100{let _=t.try_send(h3221_packet(10,n,64));}
                let x=r.bulk_pressure_snapshot(window as u64*100_000_000).unwrap();
                assert_eq!(x.sparse_demand,window==2);
            }
            let admitted_voice;
            {
                let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
                assert!(q.count<=96);assert!(d.ready.iter().all(|p|p.packet[20]==9));
                assert!(q.ready[2].iter().all(|p|p.packet[20]!=9));
                assert!(q.bulk_pressure.as_ref().unwrap().keys.iter().flatten().any(|p|p.qualified&&p.isolated));
                admitted_voice=d.ready.iter().map(|p|p.packet[28]).collect::<Vec<_>>();
            }
            let before=r.queued_work();assert!(t.try_send(h3221_packet(9,77,64)).is_ok());
            assert!(r.queued_work()<=96);assert!(r.queued_work()>=before);
            let next={let q=owner.state.lock().unwrap();q.turn.work()[2]};
            assert!(r.try_recv_if(|_|false).is_none());
            assert_eq!(owner.state.lock().unwrap().turn.work()[2],next);
            let first=r.try_recv().unwrap();assert_eq!(first[20],9);
            let mut voice=vec![first[28]];let mut ordinary=0;
            while let Ok(p)=r.try_recv(){if p[20]==9{voice.push(p[28]);}else{ordinary+=1;}}
            assert_eq!(voice,admitted_voice.into_iter().chain([77]).collect::<Vec<_>>());
            assert!(ordinary>0);
            let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
            assert_eq!(q.count,0);assert!(d.peak<=32);assert_eq!(d.admitted+d.migrated,d.served+d.demoted);
            assert_eq!(q.admitted.iter().sum::<u64>(),q.served.iter().sum::<u64>()+q.evicted);
            assert_eq!(d.invariant_errors,0);
        }
        #[test]
        fn h3288_d_unknown_barrier_demotion_and_idle_demand_retention(){
            let (t,r)=channel_with_isolation_options(64,h3221_meta,false,32,false,false,false,false,false,true,true);
            assert!(r.bulk_isolation_set_active(true));let WorkRx::Work(owner)=&r else{panic!("mailbox")};
            r.bulk_pressure_snapshot(0).unwrap();
            for n in 0..48{t.try_send(h3221_packet(1,n,1200)).unwrap();}
            for w in 1..=2{
                for n in 0..3{t.try_send(h3221_packet(9,w*3+n,64)).unwrap();}
                r.bulk_pressure_snapshot(w as u64*100_000_000).unwrap();
            }
            assert_eq!(owner.state.lock().unwrap().isolation.as_ref().unwrap().ready.len(),6);
            let mut unknown=h3221_packet(9,100,64);unknown[6]=0x20;
            t.try_send(unknown).unwrap();t.try_send(h3221_packet(9,101,64)).unwrap();
            {
                let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
                assert!(d.ready.is_empty());assert_eq!(d.unknown,1);assert_eq!(d.barriers,1);
            }
            let mut voice=Vec::new();
            while let Ok(p)=r.try_recv(){if p[20]==9{voice.push(p[28]);}}
            assert_eq!(voice,vec![3,4,5,6,7,8,100,101]);
            for n in 0..3{t.try_send(h3221_packet(9,110+n,64)).unwrap();r.try_recv().unwrap();}
            assert!(r.bulk_pressure_snapshot(300_000_000).unwrap().sparse_demand);
            for n in 0..3{t.try_send(h3221_packet(9,120+n,64)).unwrap();r.try_recv().unwrap();}
            let x=r.bulk_pressure_snapshot(400_000_000).unwrap();
            assert!(x.sparse_demand);assert!(!x.pressure_active);
            for n in 0..3{t.try_send(h3221_packet(9,130+n,64)).unwrap();r.try_recv().unwrap();}
            assert!(r.bulk_pressure_snapshot(500_000_000).unwrap().sparse_demand);
            assert!(!r.bulk_pressure_snapshot(600_000_000).unwrap().sparse_demand);
            assert!(r.bulk_isolation_set_active(false));assert!(owner.state.lock().unwrap().isolation.as_ref().unwrap().ready.is_empty());
        }
        #[test]
        fn h3289_d_client_sparse_echo_middle_survive_cold_attach_and_migration(){
            fn m(p:&(WorkMeta,Vec<u8>))->WorkMeta{p.0}
            fn ip(p:&(WorkMeta,Vec<u8>))->Option<&[u8]>{Some(&p.1)}
            fn packet(flow:u8,seq:u8,size:usize)->(WorkMeta,Vec<u8>){
                let p=h3221_packet(flow,seq,size);(WorkMeta::h3218_source(&p),p)
            }
            let (old_t,old_r)=channel_with_client_middle_admission(128,m,32,true,true);
            let (t,r)=old_t.bulk_pressure_cold(&old_r,ip,true).unwrap().unwrap();
            assert!(r.bulk_isolation_set_active(true));
            let WorkRx::Work(owner)=&r else{panic!("mailbox")};
            r.bulk_pressure_snapshot(0).unwrap();
            for n in 0..90{t.try_send(packet(1,n,1200)).unwrap();}
            for w in 1..=2{
                for n in 0..3{t.try_send(packet(9,w*3+n,64)).unwrap();}
                r.bulk_pressure_snapshot(w as u64*100_000_000).unwrap();
            }
            {
                let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
                assert_eq!(d.ready.len(),6);assert!(q.echo.is_some()&&q.sparse.is_some()&&q.middle_admission.is_some());
                assert!(!q.sparse.as_ref().unwrap().active);
            }
            for n in 90..180{let _=t.try_send(packet(1,n,1200));}
            // Activate the old H3221 map while D has already migrated
            // inventory. It must count both queues, without moving items.
            {
                let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();let sp=q.sparse.as_ref().unwrap();
                assert!(sp.active);assert!(sp.consistent_with(&q.ready[2],Some(&d.ready)));
                assert!(q.count<=160);assert_eq!(d.ready.len(),6);
            }
            assert!(t.try_send(packet(9,50,64)).is_ok());
            let mut k=[0;13];k[0]=1;
            let mut echo=WorkMeta::packet(WorkClass::Local,64,Some(k));echo.h3218_flags=7;
            let _=t.try_send((echo,vec![51]));
            let mut tcp=[0;13];tcp[0]=6;
            let _=t.try_send((WorkMeta::packet(WorkClass::Middle,64,Some(tcp)),vec![52]));
            let mut new_voice=Vec::new();
            while let Ok((m,p))=r.try_recv(){if m.class==WorkClass::Elastic&&p[20]==9{new_voice.push(p[28]);}}
            assert_eq!(new_voice,vec![3,4,5,6,7,8,50]);
            let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
            assert!(q.sparse.as_ref().unwrap().consistent_with(&q.ready[2],Some(&d.ready)));
            assert!(q.middle_admission.as_ref().unwrap().consistent(&q.ready[0]));
            assert_eq!(q.echo.as_ref().unwrap().count,0);
            assert_eq!(q.admitted.iter().sum::<u64>(),q.served.iter().sum::<u64>()+q.evicted);
            assert_eq!(d.admitted+d.migrated,d.served+d.demoted);
            assert_eq!(d.invariant_errors,0);
        }
        #[test]
        fn h3289_d_game_dual_tcp_base_only_credit_and_fifo(){
            fn m(p:&(WorkMeta,Vec<u8>))->WorkMeta{p.0}
            fn ip(p:&(WorkMeta,Vec<u8>))->Option<&[u8]>{Some(&p.1)}
            fn packet(flow:u8,seq:u8,size:usize)->(WorkMeta,Vec<u8>){
                let p=h3221_packet(flow,seq,size);(WorkMeta::h3276_game_source(&p),p)
            }
            let (old_t,old_r)=channel_with_game_tcp_admission(128,m,0);
            let (t,r)=old_t.bulk_pressure_cold(&old_r,ip,true).unwrap().unwrap();
            assert!(r.bulk_isolation_set_active(true));
            let WorkRx::Work(owner)=&r else{panic!("mailbox")};
            r.bulk_pressure_snapshot(0).unwrap();
            for n in 0..76{t.try_send(packet(1,n,1200)).unwrap();}
            for w in 1..=2{
                for n in 0..3{t.try_send(packet(9,w*3+n,64)).unwrap();}
                r.bulk_pressure_snapshot(w as u64*100_000_000).unwrap();
            }
            {
                let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
                assert_eq!((d.cap,d.per_flow,d.ready.len()),(8,8,6));
                assert!(q.middle_admission.as_ref().unwrap().game_class.is_some());
                assert!(q.local_admission.as_ref().unwrap().game_class.is_some());
            }
            for n in 76..220{let _=t.try_send(packet(1,n,1200));}
            let before=r.queued_work();assert!(t.try_send(packet(9,50,64)).is_ok());assert_eq!(r.queued_work(),before);
            {
                let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
                assert_eq!(d.reclaimed,1);assert_eq!(q.count,112);assert_eq!(d.ready.len(),7);
            }
            let mut bad=h3221_packet(9,51,64);bad[6]=0x20;
            let _=t.try_send((WorkMeta::h3276_game_source(&bad),bad));
            {
                let q=owner.state.lock().unwrap();assert!(q.isolation.as_ref().unwrap().ready.is_empty());
            }
            // Both original TCP gates survive the cold reconstruction and
            // can authorize only their old credits, not additional seats.
            let mut tcp=[0;13];tcp[0]=6;tcp[12]=1;
            for class in [WorkClass::Middle,WorkClass::Local]{
                for n in 0..28{let _=t.try_send((WorkMeta::packet(class,64,Some(tcp)),vec![n]));}
            }
            let mut voice=Vec::new();let mut tcp_seen:[Vec<u8>;2]=std::array::from_fn(|_|Vec::new());
            while let Ok((m,p))=r.try_recv(){
                if m.class==WorkClass::Elastic{if p[20]==9{voice.push(p[28]);}}
                else{tcp_seen[m.class as usize].push(p[0]);}
            }
            assert!(voice.windows(2).all(|w|w[0]<w[1]));
            assert!(tcp_seen.iter().all(|x|!x.is_empty()&&x.windows(2).all(|w|w[0]<w[1])));
            let q=owner.state.lock().unwrap();let d=q.isolation.as_ref().unwrap();
            assert!(q.peak<=128&&d.peak<=8);
            assert!(q.middle_admission.as_ref().unwrap().consistent(&q.ready[0]));
            assert!(q.local_admission.as_ref().unwrap().consistent(&q.ready[1]));
            assert_eq!(q.admitted.iter().sum::<u64>(),q.served.iter().sum::<u64>()+q.evicted);
            assert_eq!(d.admitted+d.migrated,d.served+d.demoted);
            assert_eq!(d.invariant_errors,0);
        }

        #[test]
        fn h3297_arena_drr_global_tail_and_unknown_epoch(){
            fn item(flow:u8,seq:u8,n:usize)->Item<Vec<u8>>{
                let packet=h3221_packet(flow,seq,n);let meta=WorkMeta::h3218_source(&packet);Item{meta,packet,age:None}
            }
            let mut q=ReadyQueue::new();q.cap=64;
            for n in 0..24{q.push_back(item(1,n,1200));}
            q.maybe_activate(true,24,1);assert!(q.arena.is_none());
            for n in 0..24{q.push_back(item(2,n,64));}
            q.maybe_activate(false,48,2);assert!(q.arena.is_none());
            q.maybe_activate(true,48,2);assert!(q.consistent());assert_eq!(q.activations,1);
            assert_eq!(q.service_front().unwrap().packet[20],1);
            assert_eq!(q.service_front().unwrap().packet[20],1);
            let mut work=[0usize;3];let mut next=[0u8;3];
            for _ in 0..16{let p=q.service_pop().unwrap();let k=p.packet[20] as usize;
                assert_eq!(p.packet[28],next[k]);next[k]+=1;work[k]+=p.meta.cost;assert!(q.consistent());}
            assert!(work[1].abs_diff(work[2])<=FAIR_QUANTUM*2);
            // The original admission-order tail and indexed tail victim are
            // still independent of the DRR selection cursor.
            assert_eq!(q.back().unwrap().packet[28],23);
            let victim=q.remove(q.len()-2).unwrap();assert_eq!((victim.packet[20],victim.packet[28]),(2,22));assert!(q.consistent());
            let mut unknown=item(3,0,64);unknown.meta=WorkMeta::packet(WorkClass::Elastic,64,None);
            q.push_back(unknown);assert_eq!(q.blocks,1);
            let order=q.iter().map(|p|(p.packet[20],p.packet[28])).collect::<Vec<_>>();
            let mut observed=Vec::new();while let Some(p)=q.service_pop(){observed.push((p.packet[20],p.packet[28]));assert!(q.consistent());}
            assert_eq!(observed,order);assert!(q.arena.is_none());assert!(!q.barrier);
            q.push_back(item(4,0,64));assert_eq!(q.service_pop().unwrap().packet[20],4);
        }
        #[test]
        fn h3297_actual_workmailbox_pressure_peek_atomic_and_accounting(){
            fn ip(p:&Vec<u8>)->Option<&[u8]>{Some(p.as_slice())}
            let (t0,r0)=channel(64,|p:&Vec<u8>|WorkMeta::source(p));
            let (t,r)=t0.h3296_fair_admission_cold(&r0,ip).unwrap().unwrap();
            assert!(t.h3297_enable_service_cold(&r).unwrap());
            for n in 0..40{t.try_send(h3221_packet(1,n,1200)).unwrap();}
            for n in 0..16{t.try_send(h3221_packet(2,n,64)).unwrap();}
            t.try_send(h3221_packet(3,0,64)).unwrap();
            let WorkRx::Work(shared)=&r else{panic!("mailbox")};
            {let st=shared.state.lock().unwrap();assert_eq!(st.ready[2].activations,1);assert!(st.ready[2].consistent());}
            let mut head=None;
            assert!(r.try_recv_if(|p|{head=Some((p[20],p[28]));false}).is_none());
            let mut out=Vec::<((),Vec<u8>)>::new();
            assert_eq!(r.try_recv_mapped_prefix(8,|_|None,&mut out),0);
            let p=r.try_recv().unwrap();assert_eq!(Some((p[20],p[28])),head);
            let mut seen=Vec::new();for _ in 0..8{seen.push(r.try_recv().unwrap()[20]);}
            assert!(seen.contains(&2)&&seen.contains(&3));
            {let st=shared.state.lock().unwrap();assert!(st.ready[2].consistent());assert!(st.sparse.as_ref().unwrap().consistent(&st.ready[2]));
                assert_eq!(st.admitted.iter().sum::<u64>(),st.served.iter().sum::<u64>()+st.evicted+st.count as u64);}
            while r.try_recv().is_ok(){}
            let st=shared.state.lock().unwrap();assert_eq!(st.count,0);assert!(st.ready[2].arena.is_none());assert!(st.sparse.as_ref().unwrap().consistent(&st.ready[2]));
        }
        #[test]
        fn h3296_fair_admission_all_sizes_pressure_only_fifo(){
            fn ip(p:&Vec<u8>)->Option<&[u8]>{Some(p.as_slice())}
            for size in [64,1200]{
                let (old_t,old_r)=channel(64,|p:&Vec<u8>|WorkMeta::source(p));
                let (t,r)=old_t.h3296_fair_admission_cold(&old_r,ip).unwrap().unwrap();
                assert!(t.h3296_fair_admission_enabled());
                for n in 0..40{t.try_send(h3221_packet(1,n,1200)).unwrap();}
                for n in 0..15{t.try_send(h3221_packet(2,n,1200)).unwrap();}
                t.try_send(h3221_packet(90,90,64)).unwrap();
                let WorkRx::Work(owner)=&r else{panic!("work mailbox")};
                assert!(!owner.state.lock().unwrap().sparse.as_ref().unwrap().active);
                assert!(t.try_send(h3221_packet(91,91,size)).is_ok());
                assert_eq!(r.queued_work(),56);
                let mut fragment=h3221_packet(92,92,size);fragment[6]=0x20;
                assert!(t.try_send(fragment).is_err());
                // Dominant reoffer also exercises the exact no-victim bound.
                assert!(t.try_send(h3221_packet(1,100,64)).is_err());
                let mut got=Vec::new();while let Ok(p)=r.try_recv(){got.push((p[20],p[28]));}
                let expected=(0..39).map(|n|(1,n)).chain((0..15).map(|n|(2,n))).chain([(90,90),(91,91)]).collect::<Vec<_>>();
                assert_eq!(got,expected);
                let q=owner.state.lock().unwrap();let sp=q.sparse.as_ref().unwrap();
                assert!(sp.consistent(&q.ready[2]));assert!(!sp.active);assert_eq!(q.count,0);
                assert_eq!(q.admitted.iter().sum::<u64>(),q.served.iter().sum::<u64>()+q.evicted);
            }
        }
        #[test]
        fn h3296_keeps_legacy_tail8_small_occupancy_and_original_local_meta(){
            fn ip(p:&Vec<u8>)->Option<&[u8]>{Some(p.as_slice())}
            let (old_t,old_r)=channel(64,|p:&Vec<u8>|WorkMeta::source(p));
            let (t,r)=old_t.h3296_fair_admission_cold(&old_r,ip).unwrap().unwrap();
            let mut echo=[0u8;28];echo[0]=0x45;echo[2..4].copy_from_slice(&28u16.to_be_bytes());echo[9]=1;echo[20]=8;
            let a=old_t.source_meta(&echo,echo.len());let b=t.source_meta(&echo,echo.len());
            assert_eq!((a.class,a.key,a.h3218_flags),(b.class,b.key,b.h3218_flags));
            for n in 0..52{t.try_send(h3221_packet(1,n,1200)).unwrap();}
            for n in 0..4{t.try_send(h3221_packet(2,n,1200)).unwrap();}
            // Tail flow owns only four slots, but old legal tail8
            // admission survives for the truly unrepresented flow.
            assert!(t.try_send(h3221_packet(3,0,1200)).is_ok());
            assert_eq!(r.queued_work(),56);
            let WorkRx::Work(owner)=&r else{panic!("work mailbox")};
            let q=owner.state.lock().unwrap();let sp=q.sparse.as_ref().unwrap();
            assert_eq!(q.evicted,1);assert_eq!(sp.sparse_evictions,0);assert!(sp.consistent(&q.ready[2]));
        }
        fn h3221_state(r:&WorkRx<Vec<u8>>)->(u64,u64,u64,usize,bool){
            let WorkRx::Work(owner)=r else{panic!("expected classified mailbox")};
            let state=owner.state.lock().unwrap();
            let sparse=state.sparse.as_ref().unwrap();
            (sparse.sparse_evictions,sparse.sparse_refused,state.evicted,sparse.known,sparse.consistent(&state.ready[WorkClass::Elastic as usize]))
        }
        #[test]
        fn h3221_protects_sparse_udp_when_original_tail_is_singleton_only(){
            for enabled in [false,true]{
                let (t,r)=channel_with_uplink_options(64,h3221_meta,false,0,false,enabled);
                // 56 existing shared seats: 2 missing classes reserve 4 each.
                // Original rule sees a singleton tail and cannot evict.
                for i in 0..40{t.try_send(h3221_packet(1,i,1200)).unwrap();}
                for i in 0..15{t.try_send(h3221_packet(2,i,1200)).unwrap();}
                t.try_send(h3221_packet(90,90,64)).unwrap();
                assert_eq!(r.queued_work(),56);
                let offer=t.try_send(h3221_packet(91,91,64));
                assert_eq!(offer.is_ok(),enabled);
                assert_eq!(r.queued_work(),56);
                if enabled{
                    assert_eq!(h3221_state(&r),(1,0,1,56,true));
                }
                let mut got=Vec::new();while let Ok(ip)=r.try_recv(){got.push((ip[20],ip[28]));}
                let end:u8=if enabled{39}else{40};
                let expected=(0u8..end).map(|i|(1u8,i))
                    .chain((0..15).map(|i|(2,i))).chain([(90,90)])
                    .chain(if enabled{Some((91,91))}else{None}).collect::<Vec<_>>();
                assert_eq!(got,expected);
                if enabled{assert_eq!(h3221_state(&r),(1,0,1,0,true));}
            }
        }
        #[test]
        fn h3221_nonelastic_eviction_preserves_admission_but_protects_sparse_tail(){
            fn mixed_meta(p:&Vec<u8>)->WorkMeta{
                if p[9]==6{WorkMeta::packet(WorkClass::Middle,p.len(),None)}
                else{WorkMeta::h3218_source(p)}
            }
            for enabled in [false,true]{
                let (t,r)=channel_with_uplink_options(64,mixed_meta,false,0,false,enabled);
                for i in 0..55{t.try_send(h3221_packet(3,i,1200)).unwrap();}
                t.try_send(h3221_packet(4,100,64)).unwrap();
                assert_eq!(r.queued_work(),56);
                // Consume the unchanged missing-class reservations first.
                for i in 0..4{let mut p=h3221_packet(7,i,64);p[9]=6;t.try_send(p).unwrap();}
                for i in 0..4{let mut p=h3221_packet(8,i,64);p[9]=1;t.try_send(p).unwrap();}
                assert_eq!(r.queued_work(),64);
                // A new TCP Middle must succeed in both variants by the
                // original legal UDP eviction. The optional path only
                // changes which existing unprocessed UDP tail is removed.
                let mut tcp=h3221_packet(7,99,64);tcp[9]=6;
                t.try_send(tcp).unwrap();
                assert_eq!(r.queued_work(),64);
                if enabled{
                    assert_eq!(h3221_state(&r),(0,0,1,55,true));
                    let WorkRx::Work(owner)=&r else{panic!("classified mailbox")};
                    let state=owner.state.lock().unwrap();let sparse=state.sparse.as_ref().unwrap();
                    assert_eq!(sparse.protected_sparse_tail,1);
                    assert_eq!(sparse.protected_tail_max_bypass,1);
                }
                let mut udp=Vec::new();let mut tcp=0;let mut local=0;
                while let Ok(ip)=r.try_recv(){
                    match ip[9]{17=>udp.push((ip[20],ip[28])),6=>tcp+=1,1=>local+=1,_=>panic!("unexpected class")}
                }
                assert_eq!((tcp,local),(5,4));
                let end:u8=if enabled{54}else{55};
                let expected=(0u8..end).map(|i|(3u8,i))
                    .chain(if enabled{Some((4,100))}else{None}).collect::<Vec<_>>();
                assert_eq!(udp,expected);
                if enabled{assert_eq!(h3221_state(&r),(0,0,1,0,true));}
            }
        }
        #[test]
        fn h3221_original_victim_and_wrapped_occupancy_remain_exact(){
            let (t,r)=channel_with_uplink_options(64,h3221_meta,false,0,false,true);
            for i in 0..56{t.try_send(h3221_packet(3,i,1200)).unwrap();}
            // Existing tail rule already protects this independent flow;
            // additional policy must not replace or count its victim.
            t.try_send(h3221_packet(4,100,64)).unwrap();
            assert_eq!(h3221_state(&r),(0,0,1,56,true));
            for i in 0..20{assert_eq!(r.try_recv().unwrap()[28],i);}
            // Refill at tail after pops, causing VecDeque wrap. All original
            // credits and source dequeue counts are still exact.
            for i in 56..75{t.try_send(h3221_packet(3,i,1200)).unwrap();}
            t.try_send(h3221_packet(95,95,64)).unwrap();
            assert_eq!(h3221_state(&r),(0,0,1,56,true));
            // A malformed small UDP must not invoke the extra policy.
            let mut bad=h3221_packet(96,96,64);bad[25]=0;
            assert!(t.try_send(bad).is_err());assert_eq!(h3221_state(&r),(0,0,1,56,true));
            // Last member of the dominant flow in the tail window is seq74.
            t.try_send(h3221_packet(96,96,64)).unwrap();
            assert_eq!(h3221_state(&r),(1,0,2,56,true));
            let mut got=Vec::new();while let Ok(ip)=r.try_recv(){got.push((ip[20],ip[28]));}
            assert_eq!(got.len(),56);assert!(!got.contains(&(3,74)));assert!(got.contains(&(96,96)));
            assert_eq!(h3221_state(&r),(1,0,2,0,true));
        }
        #[test]
        fn h3221_both_switches_account_for_expedited_pop_and_reject_non_sparse(){
            let (t,r)=channel_with_uplink_options(64,h3221_meta,false,0,true,true);
            for i in 0..16{t.try_send(h3221_packet(7,i,1200)).unwrap();}
            t.try_send(h3221_packet(8,88,64)).unwrap();
            assert_eq!(r.try_recv().unwrap()[28],88);
            assert_eq!(h3221_state(&r),(0,0,0,0,true));
            while r.try_recv().is_ok(){}
            for flow in 1..=7{for i in 0..8{t.try_send(h3221_packet(flow,i,1200)).unwrap();}}
            // Incoming already occupies eight; no candidate meets own+2,
            // and incoming is the tail flow so original rule refuses too.
            assert!(t.try_send(h3221_packet(7,99,64)).is_err());
            assert_eq!(h3221_state(&r),(0,1,0,56,true));
        }

        #[test]
        fn h3226_sparse_map_dormant_until_pressure_then_rebuilds_exactly(){
            let (t,r)=channel_with_uplink_options(64,h3221_meta,false,0,false,true);
            for _ in 0..2{
                for i in 0..40{t.try_send(h3221_packet(1,i,1200)).unwrap();}
                for i in 0..15{t.try_send(h3221_packet(2,i,1200)).unwrap();}
                t.try_send(h3221_packet(90,90,64)).unwrap();
                {let WorkRx::Work(owner)=&r else{panic!("mailbox")};let s=owner.state.lock().unwrap();
                 let p=s.sparse.as_ref().unwrap();assert!(!p.active);assert_eq!(p.known,0);}
                t.try_send(h3221_packet(91,91,64)).unwrap();
                assert_eq!(h3221_state(&r).3,56);assert!(h3221_state(&r).4);
                while r.try_recv().is_ok(){}
                {let WorkRx::Work(owner)=&r else{panic!("mailbox")};let s=owner.state.lock().unwrap();
                 let p=s.sparse.as_ref().unwrap();assert!(!p.active);assert_eq!(p.known,0);}
            }
            let WorkRx::Work(owner)=&r else{panic!("mailbox")};let s=owner.state.lock().unwrap();
            let p=s.sparse.as_ref().unwrap();assert_eq!((p.activations,p.activation_scanned,p.sparse_evictions),(2,112,2));
        }
        fn h3247_meta(p:&(u8,u32))->WorkMeta{
            let mut m=WorkMeta::packet(WorkClass::Local,64,Some([6;13]));
            match p.0{0=>m.h3218_flags=1,1=>{m.key=Some([1;13]);m.h3218_flags=7;},_=>{m.key=None;m.h3218_flags=0;}}
            m
        }
        #[test]
        fn h3247_actual_selected_prefix_quota_and_original_fifo(){
            let (t,r)=channel_with_echo_ready(128,h3247_meta,false,32,false,true,true);
            for i in 0..48{t.try_send((0,i)).unwrap();}
            t.try_send((1,100)).unwrap();t.try_send((1,101)).unwrap();
            let WorkRx::Work(owner)=&r else{panic!("mailbox")};
            // Echo beyond old H3218 32-position scan. Both conditional
            // interfaces see the same actual selected echo, not Local head.
            assert!(r.try_recv_if(|p|p.0==0).is_none());
            let mut prefix=Vec::new();
            assert_eq!(r.try_recv_mapped_prefix(4,|p|(p.0==0).then_some(0u8),&mut prefix),0);
            {let s=owner.state.lock().unwrap();let e=s.echo.as_ref().unwrap();
             assert_eq!((s.count,s.turn.work(),e.count,e.promoted,e.next_work),(50,[0;3],2,0,0));}
            assert_eq!(r.try_recv_if(|p|p.0==1),Some((1,100)));
            for i in 0..11{assert_eq!(r.try_recv().unwrap(),(0,i));} // >=24 Local work inclusive first echo
            assert_eq!(r.try_recv_mapped_prefix(4,|p|(p.0==1).then_some(7),&mut prefix),1);
            assert_eq!(prefix,[(7,(1,101))]);
            let mut normal=Vec::new();while let Ok(v)=r.try_recv(){normal.push(v);}
            assert_eq!(normal,(11..48).map(|i|(0,i)).collect::<Vec<_>>());
            {let s=owner.state.lock().unwrap();let e=s.echo.as_ref().unwrap();
             assert_eq!((s.count,s.admitted,s.served,e.count,e.served,e.promoted),(0,[0,50,0],[0,50,0],0,2,2));assert!(e.max_bypass>=48);}
            drop(t);assert!(matches!(r.try_recv(),Err(TryRecvError::Disconnected)));
        }
        #[test]
        fn h3247_no_unknown_bypass_no_extra_capacity_and_stop(){
            let (t,r)=channel_with_echo_ready(32,h3247_meta,false,32,false,false,true);
            t.try_send((0,10)).unwrap();t.try_send((2,20)).unwrap();t.try_send((1,30)).unwrap();
            assert_eq!(r.try_recv().unwrap(),(0,10));
            assert_eq!(r.try_recv().unwrap(),(2,20));
            assert_eq!(r.try_recv().unwrap(),(1,30));
            for i in 0..28{t.try_send((0,i)).unwrap();}
            assert!(matches!(t.try_send((1,99)),Err(TrySendError::Full(_)))); // original missing class margins
            let WorkRx::Work(owner)=&r else{panic!("mailbox")};
            {let s=owner.state.lock().unwrap();let e=s.echo.as_ref().unwrap();assert_eq!((e.promoted,e.offered,e.refused,e.served,e.count),(0,2,1,1,0));}
            drop(r);assert!(matches!(t.try_send((1,100)),Err(TrySendError::Disconnected(_))));
        }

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
