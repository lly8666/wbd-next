//! Local-only identity and completion fence for one native Middle flow.
//!
//! This ledger does not change TCP, its wire format, crypto, PN or FEC.
//! The owner must attach a token before passing generated DATA to the TX
//! manager and retain it through the existing unsealed output/M1 loan.
//! Only the actual M4 completion path may create an AttemptReceipt. In
//! particular, queue insertion, sealing, or copying a PN into a record
//! is NOT a successful physical copy. The existing no-PN/unsent attempt
//! accounting is distinct from success and still drives TCP recovery.
//!
//! One actor owns this ledger together with the corresponding Conn. The
//! actor must not process subsequent ACKs, socket readiness or timers
//! for that flow while the fence is blocked. Other flows may proceed.
//! This is a correctness primitive, not admission credit or an async
//! runtime. The manager must separately reserve shared output capacity
//! and a guaranteed receipt-completion slot before loaning output.

use std::{collections::VecDeque,time::Instant};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct FlowIdentity {
    /// The original authenticated logical lease epoch, not carrier generation.
    pub(crate) epoch:[u8;16],
    pub(crate) shard:u8,
    /// A non-recycled serial assigned on each flow creation.
    pub(crate) incarnation:u64,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct AttemptToken {
    pub(crate) flow:FlowIdentity,
    /// Each generated attempt, including a retransmit of the same seq.
    pub(crate) ordinal:u64,
    pub(crate) seq:u32,
    pub(crate) len:u32,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct AttemptReceipt {
    pub(crate) token:AttemptToken,
    /// Actual physical carrier generation; does not route the receipt.
    pub(crate) generation:u32,
    /// Original M4 attempt clock, NOT actor receipt-arrival time.
    pub(crate) at:Instant,
    /// The PN assigned by existing sealing, or None on pre-PN failure.
    pub(crate) pn:Option<u64>,
    pub(crate) copied:bool,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum BeginError { Retired, Poisoned, Busy, Empty, TooMany, EmptyData, Exhausted }
#[derive(Debug,Eq,PartialEq)]
pub(crate) enum SettleError<E> {
    Retired, Poisoned, InvalidReceipt, NoOutstanding, WrongToken, Apply(E),
}

pub(crate) struct AttemptFence {
    identity:FlowIdentity,
    max_attempts:usize,
    next_ordinal:u64,
    pending:VecDeque<AttemptToken>,
    retired:bool,
    poisoned:bool,
}

impl AttemptFence {
    // The calling manager supplies a pre-reserved shared output/completion
    // bound. This local maximum cannot authorize additional shared capacity.
    pub(crate) fn new(identity:FlowIdentity,max_attempts:usize)->Self {
        assert!(max_attempts>0);
        Self{identity,max_attempts,next_ordinal:1,pending:VecDeque::new(),retired:false,poisoned:false}
    }

    pub(crate) fn blocked(&self)->bool{!self.pending.is_empty()}
    pub(crate) fn pending(&self)->usize{self.pending.len()}

    // A generated group must already have enough reserved capacity. A
    // BeginError after Conn output was generated is a terminal error, not
    // authority to discard, truncate, or regenerate those wire frames.
    pub(crate) fn begin(&mut self,segments:&[(u32,u32)])->Result<Vec<AttemptToken>,BeginError> {
        if self.retired{return Err(BeginError::Retired)}
        if self.poisoned{return Err(BeginError::Poisoned)}
        if self.blocked(){return Err(BeginError::Busy)}
        if segments.is_empty(){return Err(BeginError::Empty)}
        if segments.len()>self.max_attempts{return Err(BeginError::TooMany)}
        if segments.iter().any(|&(_,len)|len==0){return Err(BeginError::EmptyData)}
        let count=u64::try_from(segments.len()).map_err(|_|BeginError::Exhausted)?;
        let next=self.next_ordinal.checked_add(count).ok_or(BeginError::Exhausted)?;
        let tokens:Vec<_>=segments.iter().enumerate().map(|(idx,&(seq,len))|
            AttemptToken{flow:self.identity,ordinal:self.next_ordinal+idx as u64,seq,len}).collect();
        self.pending.extend(tokens.iter().copied());
        self.next_ordinal=next;
        Ok(tokens)
    }

    // One ordered attempt completion. The closure performs the existing
    // native_admit_at/refresh on the actor's exact original flow. On ANY
    // apply error the actor must fail-close; replay could reapply some
    // state if the failure happened after an admission or socket mutation.
    // Do not release the fence on a partial group, malformed receipt or
    // wrong-incarnation/duplicate/out-of-order receipt.
    pub(crate) fn settle<E>(&mut self,receipt:AttemptReceipt,
        apply:impl FnOnce(AttemptReceipt)->Result<(),E>)->Result<(),SettleError<E>> {
        if self.retired{return Err(SettleError::Retired)}
        if self.poisoned{return Err(SettleError::Poisoned)}
        if receipt.copied&&receipt.pn.is_none(){return Err(SettleError::InvalidReceipt)}
        let token=self.pending.front().ok_or(SettleError::NoOutstanding)?;
        if *token!=receipt.token{return Err(SettleError::WrongToken)}
        if let Err(error)=apply(receipt){
            self.poisoned=true;
            return Err(SettleError::Apply(error))
        }
        self.pending.pop_front();
        Ok(())
    }

    // Terminal-only disposition. The manager MUST first quiesce real
    // in-flight M4 attempts and their completion path. Remaining unsealed
    // loans can then be canceled with their credits during actual flow
    // retirement/lease Stop. A carrier rotation is NOT retirement; keep
    // the ledger and all unsealed tokens together on the logical lease.
    pub(crate) fn retire(&mut self)->Vec<AttemptToken> {
        self.retired=true;
        self.pending.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(incarnation:u64)->FlowIdentity{FlowIdentity{epoch:[7;16],shard:1,incarnation}}
    fn receipt(token:AttemptToken,generation:u32,pn:Option<u64>,copied:bool)->AttemptReceipt{
        AttemptReceipt{token,generation,at:Instant::now(),pn,copied}
    }
    #[test]
    fn native_attempt_fence_requires_order_and_whole_group() {
        let mut fence=AttemptFence::new(id(3),4);
        let t=fence.begin(&[(100,1000),(1100,1000)]).unwrap();
        assert!(fence.blocked());assert_eq!(fence.pending(),2);
        assert_eq!(fence.begin(&[(2100,1000)]),Err(BeginError::Busy));
        assert_eq!(fence.settle(receipt(t[1],9,Some(4),true),|_|Ok::<_,()>(())),Err(SettleError::WrongToken));
        let first=receipt(t[0],9,Some(3),true);
        fence.settle(first,|observed|{assert_eq!(observed,first);Ok::<_,()>(())}).unwrap();
        assert!(fence.blocked());assert_eq!(fence.pending(),1);
        assert_eq!(fence.settle(first,|_|Ok::<_,()>(())),Err(SettleError::WrongToken));
        // A failed pre-PN attempt is still a real attempt disposition,
        // but it is not a successful copy. Preserve its clock for recovery.
        let failed=receipt(t[1],9,None,false);
        fence.settle(failed,|r|{assert_eq!(r,failed);Ok::<_,()>(())}).unwrap();
        assert!(!fence.blocked());
        assert_eq!(fence.settle(failed,|_|Ok::<_,()>(())),Err(SettleError::NoOutstanding));
        let retrans=fence.begin(&[(100,1000)]).unwrap();
        assert_ne!(retrans[0],t[0]);assert!(retrans[0].ordinal>t[1].ordinal);
    }
    #[test]
    fn native_attempt_fence_reopen_and_rotation() {
        let mut old=AttemptFence::new(id(1),2);
        let old_token=old.begin(&[(100,1000)]).unwrap()[0];
        let mut new=AttemptFence::new(id(2),2);
        let fresh=new.begin(&[(100,1000)]).unwrap()[0];
        assert_ne!(old_token,fresh);
        assert_eq!(new.settle(receipt(old_token,8,Some(1),true),|_|Ok::<_,()>(())),Err(SettleError::WrongToken));
        assert!(new.blocked());
        // New physical generation may attempt the old unsealed token.
        new.settle(receipt(fresh,9,Some(1),true),|_|Ok::<_,()>(())).unwrap();
        assert!(!new.blocked());
        assert_eq!(old.retire(),vec![old_token]);
        assert_eq!(old.begin(&[(100,1000)]),Err(BeginError::Retired));
        assert_eq!(old.settle(receipt(old_token,8,Some(2),true),|_|Ok::<_,()>(())),Err(SettleError::Retired));
    }
    #[test]
    fn native_attempt_fence_errors_preserve_state() {
        let mut fence=AttemptFence::new(id(7),1);
        assert_eq!(fence.begin(&[]),Err(BeginError::Empty));
        assert_eq!(fence.begin(&[(1,1),(2,1)]),Err(BeginError::TooMany));
        assert_eq!(fence.begin(&[(1,0)]),Err(BeginError::EmptyData));
        let t=fence.begin(&[(1,1000)]).unwrap()[0];
        assert_eq!(fence.settle(receipt(t,1,None,true),|_|Ok::<_,()>(())),Err(SettleError::InvalidReceipt));
        assert_eq!(fence.settle(receipt(t,1,Some(4),false),|_|Err("refresh")),Err(SettleError::Apply("refresh")));
        assert_eq!(fence.pending(),1);
        assert_eq!(fence.settle(receipt(t,1,Some(4),false),|_|Ok::<_,()>(())),Err(SettleError::Poisoned));
        // On an apply error the owner is failed, not replayed.
        assert_eq!(fence.retire(),vec![t]);
    }
}
