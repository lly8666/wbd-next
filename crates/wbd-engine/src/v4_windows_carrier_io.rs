//! One native carrier lease selected at cold attach. All operations preserve
//! the original ready-only batch ownership; the XDP path keeps its UMEM.
use wbd_platform::{TxBatchOutcome,TxError,
    windows_xdp_tx::{XdpTx,XdpBatch},
    windows_xdp_rx::{XdpRx,RxBatch as XdpRxBatch},
    windows_divert_io::{DivertTx,DivertBatch,DivertRx,DivertRxBatch,DivertSendOutcome}};
pub(super) const XDP:u64=0;
pub(super) const DIVERT:u64=1;

pub(super) enum WinTx { Xdp(XdpTx), Divert(DivertTx) }
pub(super) enum WinTxBatch<'a> { Xdp(XdpBatch<'a>), Divert(DivertBatch<'a>) }
impl WinTx {
    pub(super) unsafe fn from_cold(raw:usize,kind:u64)->Result<Self,TxError>{
        match kind{
            XDP=>Ok(Self::Xdp(unsafe{XdpTx::from_cold(raw)}?)),
            DIVERT=>Ok(Self::Divert(unsafe{DivertTx::from_cold(raw)}?)),
            _=>Err(TxError::IoFailed),
        }
    }
    pub(super) fn credit(&mut self,wanted:usize)->Result<usize,TxError>{
        match self{
            Self::Xdp(x)=>x.credit(wanted),
            // WinDivert submits synchronously on this one worker. A Game
            // dispatch may use two successive 16-packet staging loans;
            // this is ready work, not a simulated NIC descriptor count.
            Self::Divert(d)=>{
                let seats=d.credit(wanted.min(16))?;
                Ok(if seats==16 && wanted>16{wanted.min(32)}else{seats})
            }
        }
    }
    pub(super) fn completion_event(&mut self)->Result<usize,TxError>{
        match self{Self::Xdp(x)=>x.completion_event(),Self::Divert(_)=>Err(TxError::IoFailed)}
    }
    pub(super) fn reserve(&mut self,count:usize)->Result<WinTxBatch<'_>,TxError>{
        match self{
            Self::Xdp(x)=>Ok(WinTxBatch::Xdp(x.reserve(count)?)),
            Self::Divert(d)=>Ok(WinTxBatch::Divert(d.reserve(count)?)),
        }
    }
    pub(super) fn send_batch(&mut self,frames:&[&[u8]])->Result<TxBatchOutcome,TxError>{
        match self{
            Self::Xdp(x)=>Ok(x.send_batch(frames)),
            Self::Divert(d)=>divert_outcome(d.send_batch(frames)),
        }
    }
    pub(super) fn divert_replace_port(&mut self,old:u16,new:u16)->Result<(),TxError>{
        match self{Self::Divert(d)=>d.replace_port(old,new),Self::Xdp(_)=>Err(TxError::IoFailed)}
    }
    pub(super) fn failed(&self)->bool{
        match self{Self::Xdp(x)=>x.failed(),Self::Divert(d)=>d.failed()}
    }
}
impl WinTxBatch<'_>{
    // M1 already knows the final record length. WinDivert can write into
    // the packed SendEx slab once; XDP's original UMEM layout needs none.
    pub(super) fn prepare_lengths(&mut self,lengths:&[usize])->Result<(),TxError>{
        match self{Self::Xdp(_)=>Ok(()),Self::Divert(d)=>d.prepare_lengths(lengths)}
    }
    #[inline]
    pub(super) fn frame(&mut self,i:usize)->&mut [u8]{
        match self{Self::Xdp(x)=>x.frame(i),Self::Divert(d)=>d.frame(i)}
    }
    pub(super) fn submit(self,lengths:&[usize])->Result<TxBatchOutcome,TxError>{
        match self{
            Self::Xdp(x)=>Ok(x.submit(lengths)),
            Self::Divert(d)=>divert_outcome(d.submit(lengths)),
        }
    }
}
// WinDivert can fail an interior packet and still inject subsequent packets;
// its byte count is not a proven prefix. Never feed invented per-record
// receipts to M1/M2/FEC. An uncertain call terminates this generation.
fn divert_outcome(value:DivertSendOutcome)->Result<TxBatchOutcome,TxError>{
    match value{
        DivertSendOutcome::CopiedAll(n)=>Ok(TxBatchOutcome::copied_all(n)),
        DivertSendOutcome::UncertainAll(_)=>Err(TxError::IoUncertain),
        DivertSendOutcome::NotAttempted=>Err(TxError::IoFailed),
    }
}
pub(super) enum WinRx { Xdp(XdpRx), Divert(DivertRx) }
pub(super) enum WinRxBatch<'a> { Xdp(XdpRxBatch<'a>), Divert(DivertRxBatch<'a>) }
impl WinRx{
    pub(super) unsafe fn from_cold(raw:usize,kind:u64)->Result<Self,TxError>{
        match kind{
            XDP=>Ok(Self::Xdp(unsafe{XdpRx::from_cold(raw)}?)),
            DIVERT=>Ok(Self::Divert(unsafe{DivertRx::from_cold(raw)}?)),
            _=>Err(TxError::IoFailed),
        }
    }
    pub(super) fn adopt_divert(&mut self,fresh:&mut Self)->Result<(),TxError>{
        match(self,fresh){(Self::Divert(a),Self::Divert(b))=>a.adopt(b),_=>Err(TxError::IoFailed)}
    }
    pub(super) fn try_ready(&mut self)->Result<Option<WinRxBatch<'_>>,TxError>{
        match self{
            Self::Xdp(x)=>Ok(x.try_ready()?.map(WinRxBatch::Xdp)),
            Self::Divert(d)=>Ok(d.try_ready()?.map(WinRxBatch::Divert)),
        }
    }
    pub(super) fn arm_events(&mut self,out:&mut [usize])->Result<usize,TxError>{
        match self{Self::Xdp(x)=>x.arm_events(out),Self::Divert(d)=>d.arm_events(out)}
    }
    pub(super) fn note_event(&mut self,index:usize){
        match self{Self::Xdp(x)=>x.note_event(index),Self::Divert(d)=>d.note_event(index)}
    }
}
impl WinRxBatch<'_>{
    #[inline]
    pub(super) fn len(&self)->usize{
        match self{Self::Xdp(x)=>x.len(),Self::Divert(d)=>d.len()}
    }
    #[inline]
    pub(super) fn frame(&self,i:usize)->&[u8]{
        match self{Self::Xdp(x)=>x.frame(i),Self::Divert(d)=>d.frame(i)}
    }
}

#[cfg(test)]
#[test]
fn no_partial_windivert_batch_can_invent_record_receipts(){
    assert_eq!(divert_outcome(DivertSendOutcome::CopiedAll(4)).unwrap().accepted_prefix,4);
    assert!(matches!(divert_outcome(DivertSendOutcome::UncertainAll(4)),Err(TxError::IoUncertain)));
    assert!(divert_outcome(DivertSendOutcome::NotAttempted).is_err());
}
