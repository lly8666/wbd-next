//! H3345 common bounded optional FEC tail. No primary source/repair
//! deadline, math row, native ownership, or receipt is manufactured here.
use wbd_types::MonoNs;
use crate::runtime::fec2_owner::{ParityJob,Profile};
use std::sync::Arc;

#[derive(Clone,Copy,Debug,Default)]
pub(crate) enum ShortPolicy{
    Normal,
    #[default]
    Game2,
    Game4,
}
impl ShortPolicy{
    pub(crate) fn target(self,grade:u8,k:u8,r:u8)->u8{
        let profile=match grade{
            4=>Profile::High,5=>Profile::Strong,6=>Profile::Maximum,
            _=>return r,
        };
        // The cap is derived from the actually selected grade, never
        // borrowed from F6; the first unenhanced group remains monotone.
        let (cutoff,mult)=match self{
            Self::Normal=>(12,5),
            Self::Game2=>(8,4),
            Self::Game4=>(4,3),
        };
        if k==0||k>cutoff{return r}
        let cap=profile.redundancy(cutoff+1);
        r.max(k.saturating_mul(mult).min(cap))
    }
}
// Cold per-owner selection. All platforms use the same explicit rollback,
// fixed profile gate and P2 requirement; Auto and the light grades stay off.
pub(crate) fn short_repair_selected(supported:bool,fixed:bool,grade:u8,depth:usize,
    requested:Option<&std::ffi::OsStr>)->bool{
    supported&&fixed&&matches!(grade,4..=6)&&depth==2&&
        requested.map_or(true,|v|v==std::ffi::OsStr::new("1"))
}
#[test]
fn h3353_short_repair_platform_grade_and_rollback(){
    use std::ffi::OsStr;
    for supported in [false,true]{
        for fixed in [false,true]{
            for grade in 0..=6{
                for depth in 0..=2{
                    let expected=supported&&fixed&&grade>=4&&depth==2;
                    assert_eq!(short_repair_selected(supported,fixed,grade,depth,None),expected);
                    assert_eq!(short_repair_selected(supported,fixed,grade,depth,Some(OsStr::new("1"))),expected);
                    assert!(!short_repair_selected(supported,fixed,grade,depth,Some(OsStr::new("0"))));
                    assert!(!short_repair_selected(supported,fixed,grade,depth,Some(OsStr::new("invalid"))));
                }
            }
        }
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
    pub(crate) fn cache(&mut self,policy:ShortPolicy,grade:u8,wire:&[u8],job:&ParityJob,row:u8,metadata:M)->u64{
        self.cache_row(policy,grade,wire,job.k,job.r,job.block_id,job.closed_at.0,row,metadata)
    }
    fn cache_row(&mut self,policy:ShortPolicy,grade:u8,wire:&[u8],k:u8,r:u8,block:u64,closed:u64,row:u8,metadata:M)->u64{
        let extra=policy.target(grade,k,r).saturating_sub(r);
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
            let target=policy.target(6,k,r);
            assert_eq!(target,expected[usize::from(k-1)]);
            assert!(target>=r&&target>=prev);
            prev=target;
            if k>cutoff{
                assert_eq!(q.cache_row(policy,6,&[7],k,r,1,0,0,()),0);
                assert!(q.is_empty());
            }
        }
    }
    let mut q=ShortTail::<()>::default();
    // Normal k1 extra=3, rotation0 -> row0 twice, row1 once;
    // row without an extra assignment must not create a queued copy.
    assert_eq!(q.cache_row(ShortPolicy::Game4,6,&[7],1,2,0,0,1,()),0);
    assert!(q.is_empty());
    assert_eq!(q.cache_row(ShortPolicy::Normal,6,&[7],1,2,0,0,0,()),2);
    assert_eq!(q.cache_row(ShortPolicy::Normal,6,&[7],1,2,0,0,1,()),1);
    let a=q.take(MonoNs(32_000_000)).unwrap();
    let b=q.take(MonoNs(32_000_000)).unwrap();
    let c=q.take(MonoNs(32_000_000)).unwrap();
    assert!(Arc::ptr_eq(&a.bytes,&c.bytes));
    assert!(!Arc::ptr_eq(&a.bytes,&b.bytes));
    assert!(q.is_empty());
    for _ in 0..64{q.cache_row(ShortPolicy::Normal,6,&[7],1,2,0,0,0,());}
    assert_eq!(q.queue.len(),TAIL_CAP);
    assert_eq!(q.cache_row(ShortPolicy::Normal,6,&[7],1,2,0,0,0,()),0);
}

#[test]
fn h3347_all_grade_targets(){
    for (grade,profile) in [(4,Profile::High),(5,Profile::Strong),(6,Profile::Maximum)]{
        for (policy,cutoff,mult,expected_cap) in [
            (ShortPolicy::Normal,12,5,[10,13,17]),
            (ShortPolicy::Game2,8,4,[7,9,12]),
            (ShortPolicy::Game4,4,3,[4,5,7]),
        ]{
            let cap=profile.redundancy(cutoff+1);
            assert_eq!(cap,expected_cap[usize::from(grade-4)]);
            let mut prev=0;
            for k in 1u8..=16{
                let r=profile.redundancy(k);
                let expected=if k<=cutoff{r.max((k*mult).min(cap))}else{r};
                let target=policy.target(grade,k,r);
                assert_eq!(target,expected);
                assert!(target>=prev&&target>=r);
                if k>cutoff{assert_eq!(target,r);}
                prev=target;
            }
        }
    }
    for grade in 0..=3{assert_eq!(ShortPolicy::Normal.target(grade,1,1),1);}
}
