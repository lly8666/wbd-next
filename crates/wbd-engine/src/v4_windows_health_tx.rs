//! Native Windows TX-owner health scheduling diagnostics.
//! No wire/crypto state, no second worker and no new control deadline.
pub(crate) const XDP_ZERO_CREDIT_RECHECK_MS:u32=100;
// Once an authenticated retire is actually accepted for this generation,
// a late valid RX cannot revoke it. Unsent local timeout intent may recover.
#[inline]
pub(crate) fn finish_same_generation(peer_retired:bool,retire_accepted:bool,
    unhealthy:bool,retire_attempts:u8)->bool{
    peer_retired||retire_accepted||(unhealthy&&retire_attempts>=3)
}
pub(crate) fn next_active_health_slot(active:&[bool],cursor:usize)->Option<usize>{
    (0..active.len()).map(|i|(cursor+i)%active.len()).find(|&i|active[i])
}
// Advance on a selected genuine attempt; on zero-credit no slot selection
// occurs. Successful copy counters remain independent of this retry choice.
pub(crate) fn health_attempt_next_cursor(index:usize,lanes:usize)->usize{
    (index+1)%lanes
}
const LOG_NS:u64=1_000_000_000;
/// A lost completion wake must not defer the next genuine credit read to
/// dead90. No periodic poll when carrier credit exists.
#[inline]
pub(crate) fn carrier_wait_ms(existing:u32,zero_credit:bool)->u32{
    if zero_credit{existing.min(XDP_ZERO_CREDIT_RECHECK_MS)}else{existing}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum PriorityOutcome{NoCredit,NoFeedback,NotAccepted,Accepted}
/// Observations are accepted local carrier publication only, never remote
/// receipt. An independently authenticated peer observation is required.
pub(crate) struct HealthPriorityProgress{
    carrier:&'static str,
    since:Option<u64>,last_log:Option<u64>,max_due_wait_ns:u64,
    due_turns:u64,no_credit_turns:u64,attempts:u64,accepted:u64,retire_accepted:u64,
}
impl HealthPriorityProgress{
    pub(crate) fn new(carrier:&'static str)->Self{
        Self{carrier,since:None,last_log:None,max_due_wait_ns:0,
            due_turns:0,no_credit_turns:0,attempts:0,accepted:0,retire_accepted:0}
    }
    fn duration(&mut self,now:u64)->u64{
        let d=self.since.map_or(0,|at|now.saturating_sub(at));
        self.max_due_wait_ns=self.max_due_wait_ns.max(d);
        d
    }
    #[inline]
    pub(crate) fn not_due(&mut self,now:u64){
        if self.since.is_some(){self.duration(now);self.since=None;}
    }
    pub(crate) fn observe(&mut self,now:u64,retire:bool,result:PriorityOutcome){
        if self.since.is_none(){self.since=Some(now);}
        self.due_turns=self.due_turns.saturating_add(1);
        let wait=self.duration(now);
        match result{
            PriorityOutcome::NoCredit=>self.no_credit_turns=self.no_credit_turns.saturating_add(1),
            PriorityOutcome::NoFeedback=>{},
            PriorityOutcome::NotAccepted=>self.attempts=self.attempts.saturating_add(1),
            PriorityOutcome::Accepted=>{
                self.attempts=self.attempts.saturating_add(1);
                self.accepted=self.accepted.saturating_add(1);
                if retire{self.retire_accepted=self.retire_accepted.saturating_add(1);}
            },
        }
        let accepted=result==PriorityOutcome::Accepted;
        // One low-frequency line covers real positive progress or a genuine
        // long wait. Cold repeated health attempts cannot produce a log storm.
        if (accepted||wait>=LOG_NS)&&self.last_log.is_none_or(|last|now.saturating_sub(last)>=LOG_NS){
            self.last_log=Some(now);
            eprintln!("H3285_HEALTH_TX_PRIORITY carrier={} mono_ms={} kind={} outcome={:?} wait_ms={} no_credit_turns={} attempts={} accepted={}",
                self.carrier,now/1_000_000,if retire{"retire"}else{"health"},result,wait/1_000_000,
                self.no_credit_turns,self.attempts,self.accepted);
        }
        if accepted{self.since=None;}
    }
}
impl Drop for HealthPriorityProgress{
    fn drop(&mut self){
        eprintln!("H3285_HEALTH_TX_PRIORITY_STOP carrier={} due_turns={} no_credit_turns={} attempts={} accepted={} retire_accepted={} max_due_wait_ms={}",
            self.carrier,self.due_turns,self.no_credit_turns,self.attempts,self.accepted,self.retire_accepted,self.max_due_wait_ns/1_000_000);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn h3285_already_accepted_retire_is_terminal_even_after_fresh_authenticated_rx(){
        assert!(!finish_same_generation(false,false,false,0));
        assert!(!finish_same_generation(false,false,true,0)); // first retire still only intent
        assert!(!finish_same_generation(false,false,false,2)); // fresh RX can clear unsent intent
        assert!(finish_same_generation(false,false,true,3));
        assert!(finish_same_generation(false,true,false,0)); // actual local retire beats late RX
        assert!(finish_same_generation(true,false,false,0)); // authenticated peer retire
    }
    #[test]
    fn h3285_definite_game_failure_advances_retry_without_fabricating_a_copy(){
        let active=[true,false,true,true];
        let first=next_active_health_slot(&active,0).unwrap();
        let next=health_attempt_next_cursor(first,active.len());
        // The prior actual attempt can have failed; choice still rotates.
        assert_eq!(next_active_health_slot(&active,next),Some(2));
        assert_eq!(next_active_health_slot(&active,3),Some(3));
        assert_eq!(next_active_health_slot(&[false,false],0),None);
        // All-zero active set is a real terminal path, not a fake lane.
        assert_eq!(next_active_health_slot(&[],0),None);
    }
    #[test]
    fn h3285_zero_credit_only_bounds_original_wait(){
        assert_eq!(carrier_wait_ms(u32::MAX,false),u32::MAX);
        assert_eq!(carrier_wait_ms(90000,false),90000);
        assert_eq!(carrier_wait_ms(90000,true),100);
        assert_eq!(carrier_wait_ms(5,true),5);
        assert_eq!(carrier_wait_ms(0,true),0);
    }
    #[test]
    fn h3285_denied_control_never_fabricates_accepted_and_recovery_clears_wait(){
        let mut p=HealthPriorityProgress::new("test");
        p.observe(10,false,PriorityOutcome::NoCredit);
        p.observe(LOG_NS+10,false,PriorityOutcome::NoCredit);
        assert_eq!(p.accepted,0);
        assert_eq!(p.attempts,0);
        assert_eq!(p.no_credit_turns,2);
        p.observe(LOG_NS+20,false,PriorityOutcome::NotAccepted);
        assert_eq!(p.attempts,1);
        assert_eq!(p.accepted,0);
        assert!(p.since.is_some());
        p.observe(LOG_NS+30,false,PriorityOutcome::Accepted);
        assert_eq!(p.attempts,2);
        assert_eq!(p.accepted,1);
        assert!(p.since.is_none());
        assert_eq!(p.max_due_wait_ns,LOG_NS+20);
        p.observe(3*LOG_NS,true,PriorityOutcome::Accepted);
        assert_eq!(p.retire_accepted,1);
        assert_eq!(p.accepted,2);
    }
    #[test]
    fn h3285_failed_and_absent_feedback_differ_from_actual_carrier_copy(){
        let mut p=HealthPriorityProgress::new("test");
        p.observe(20,false,PriorityOutcome::NoFeedback);
        assert_eq!(p.attempts,0);
        p.not_due(50);
        assert_eq!(p.max_due_wait_ns,30);
        assert!(p.since.is_none());
    }
}
