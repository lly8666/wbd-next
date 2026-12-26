//! Windows Normal TCP research snapshots: owner-local, bounded, no
//! synchronous output, formatting, locks, worker or wake on the data path.
//! Export only after the existing TX loop exits. Not a durable log queue.
use std::cell::RefCell;
const CAP:usize=32768;
struct History{rows:Vec<Box<dyn FnOnce()>>,skipped:u64}
thread_local!{static HISTORY:RefCell<Option<History>>=const{RefCell::new(None)};}
pub(crate) fn begin(){
    if cfg!(feature="m0_v4_probe") && (super::m0_ack_probe_enabled() ||
        ["WBD_M0_TRACE_RETRANS","WBD_M0_SACK_SAMPLE"].iter().any(|k|std::env::var_os(k).as_deref()==Some(std::ffi::OsStr::new("1")))){
        HISTORY.with(|h|*h.borrow_mut()=Some(History{rows:Vec::with_capacity(CAP),skipped:0}));
    }
}
pub(crate) fn record<F,G>(snapshot:F) where F:FnOnce()->G,G:FnOnce()+'static{
    HISTORY.with(|h|{
        let mut h=h.borrow_mut();
        if let Some(h)=h.as_mut(){
            if h.rows.len()<CAP{h.rows.push(Box::new(snapshot()));}
            else{h.skipped+=1;}
        }
    });
}
pub(crate) fn finish(){
    let history=HISTORY.with(|h|h.borrow_mut().take());
    if let Some(h)=history{
        let captured=h.rows.len();
        for emit in h.rows{emit();}
        eprintln!("WBD_M0_TCP_MONITOR_STOP captured={} skipped={} capacity={} after_owner_exit=true",captured,h.skipped,CAP);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::{cell::Cell,rc::Rc};
    #[test]
    fn rust_tcp_monitor_snapshots_do_not_emit_on_owner_turn(){
        HISTORY.with(|h|*h.borrow_mut()=Some(History{rows:Vec::with_capacity(1),skipped:0}));
        let emitted=Rc::new(Cell::new(0));
        let v=Cell::new(7);
        let e=emitted.clone();
        record(||{let n=v.get();move||e.set(n)});
        v.set(99);
        assert_eq!(emitted.get(),0);
        finish();
        assert_eq!(emitted.get(),7);
        assert!(HISTORY.with(|h|h.borrow().is_none()));
    }
}
