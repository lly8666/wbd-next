//! H3345 common bounded optional FEC tail. No primary source/repair
//! deadline, math row, native ownership, or receipt is manufactured here.
use wbd_types::MonoNs;
use crate::runtime::fec2_owner::ParityJob;
use std::sync::Arc;

#[derive(Clone,Copy,Debug,Default)]
pub(crate) enum ShortPolicy{
    Normal,
    #[default]
    Game2,
    Game4,
}
impl ShortPolicy{
    pub(crate) fn target(self,k:u8,r:u8)->u8{
        // The cap equals the next unenhanced Fixed6 group's row count.
        // This makes the target monotone across the enhancement cutoff.
        let (cutoff,mult,cap)=match self{
            Self::Normal=>(12,5,17),
            Self::Game2=>(8,4,12),
            Self::Game4=>(4,3,7),
        };
        if k==0||k>cutoff{return r}
        r.max(k.saturating_mul(mult).min(cap))
    }
}
const TAIL_CAP:usize=128;
struct ShortBytes(Vec<u8>);
impl Drop for ShortBytes{fn drop(&mut self){self.0.fill(0);}}
pub(crate) struct ShortCopy<M>{
    bytes:Arc<ShortBytes>,pub(crate) metadata:M,due:u64,expire:u64,
}
impl<M> ShortCopy<M>{pub(crate) fn wire(&self)->&[u8]{&self.bytes.0}}
pub(crate) struct ShortTail<M>{queue:Vec<ShortCopy<M>>}
impl<M> Default for ShortTail<M>{fn default()->Self{Self{queue:Vec::new()}}}
impl<M:Copy> ShortTail<M>{
    pub(crate) fn cache(&mut self,policy:ShortPolicy,wire:&[u8],job:&ParityJob,row:u8,metadata:M)->u64{
        self.cache_row(policy,wire,job.k,job.r,job.block_id,job.closed_at.0,row,metadata)
    }
    fn cache_row(&mut self,policy:ShortPolicy,wire:&[u8],k:u8,r:u8,block:u64,closed:u64,row:u8,metadata:M)->u64{
        let extra=policy.target(k,r).saturating_sub(r);
        if extra==0||r==0||self.queue.len()>=TAIL_CAP{return 0}
        let rotation=(block%u64::from(r)) as u8;
        // Allocate a row clone lazily, only once a real assignment has
        // room. Repeated rows share the single scrubbed allocation.
        let mut bytes:Option<Arc<ShortBytes>>=None;
        let mut cached=0;
        for n in 0..extra{
            if (n+rotation)%r!=row{continue}
            if self.queue.len()>=TAIL_CAP{break}
            let copy=bytes.get_or_insert_with(||Arc::new(ShortBytes(wire.to_vec()))).clone();
            let due=closed.saturating_add(14_000_000+u64::from(n)*18_000_000/u64::from(extra.saturating_sub(1).max(1)));
            self.queue.push(ShortCopy{bytes:copy,metadata,due,expire:closed.saturating_add(34_000_000)});
            cached+=1;
        }
        cached
    }
    pub(crate) fn reap(&mut self,now:MonoNs){self.queue.retain(|c|c.expire>=now.0);}
    pub(crate) fn deadline(&self)->Option<u64>{self.queue.iter().map(|c|c.due).min()}
    pub(crate) fn take(&mut self,now:MonoNs)->Option<ShortCopy<M>>{
        let i=self.queue.iter().enumerate().filter(|(_,c)|c.due<=now.0)
            .min_by_key(|(_,c)|c.due).map(|(i,_)|i)?;
        Some(self.queue.swap_remove(i))
    }
    pub(crate) fn is_empty(&self)->bool{self.queue.is_empty()}
    pub(crate) fn clear(&mut self){self.queue.clear();}
    pub(crate) fn discard_due(&mut self,now:MonoNs){self.queue.retain(|c|c.due>now.0);}
}
#[test]
fn h3345_target_exhaustive_and_lazy_cache(){
    let cases=[
        (ShortPolicy::Normal,[5,10,15,17,17,17,17,17,17,17,17,17,17,18,19,20],12),
        (ShortPolicy::Game2,[4,8,12,12,12,12,12,12,12,13,14,15,17,18,19,20],8),
        (ShortPolicy::Game4,[3,6,7,7,7,8,9,10,12,13,14,15,17,18,19,20],4),
    ];
    for (policy,expected,cutoff) in cases{
        let mut prev=0;
        let mut q=ShortTail::<()>::default();
        for k in 1u8..=16{
            let r=(5*k+3)/4;
            let target=policy.target(k,r);
            assert_eq!(target,expected[usize::from(k-1)]);
            assert!(target>=r&&target>=prev);
            prev=target;
            if k>cutoff{
                assert_eq!(q.cache_row(policy,&[7],k,r,1,0,0,()),0);
                assert!(q.is_empty());
            }
        }
    }
    let mut q=ShortTail::<()>::default();
    // Normal k1 extra=3, rotation0 -> row0 twice, row1 once;
    // row without an extra assignment must not create a queued copy.
    assert_eq!(q.cache_row(ShortPolicy::Game4,&[7],1,2,0,0,1,()),0);
    assert!(q.is_empty());
    assert_eq!(q.cache_row(ShortPolicy::Normal,&[7],1,2,0,0,0,()),2);
    assert_eq!(q.cache_row(ShortPolicy::Normal,&[7],1,2,0,0,1,()),1);
    let a=q.take(MonoNs(32_000_000)).unwrap();
    let b=q.take(MonoNs(32_000_000)).unwrap();
    let c=q.take(MonoNs(32_000_000)).unwrap();
    assert!(Arc::ptr_eq(&a.bytes,&c.bytes));
    assert!(!Arc::ptr_eq(&a.bytes,&b.bytes));
    assert!(q.is_empty());
    for _ in 0..64{q.cache_row(ShortPolicy::Normal,&[7],1,2,0,0,0,());}
    assert_eq!(q.queue.len(),TAIL_CAP);
    assert_eq!(q.cache_row(ShortPolicy::Normal,&[7],1,2,0,0,0,()),0);
}
