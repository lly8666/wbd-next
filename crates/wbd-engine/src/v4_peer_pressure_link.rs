//! N1 Normal-only wiring helper. Pure negotiated wire already lives in
//! v4_peer_pressure_wire. Callers own generation, authentic AEAD/replay,
//! ordinary Health schedule and genuine M4 settlement; this has no timer,
//! packet callback, transport ACK authority or source admission control.
use crate::v4_peer_pressure_wire::{
    self as wire, Decode, Message, Negotiation, Inbound, Nonce, PeerPressureReport,
    MAX_SUFFIX,
};
const REPORT_INTERVAL_NS:u64=200_000_000;
const RESPONSE_RETRY_NS:u64=100_000_000;
const MAX_SAMPLE_AGE_NS:u64=500_000_000;

/// Only a recognized typed/malformed suffix is retained. A random legacy
/// opaque suffix remains ignored, with no allocation or changed Health.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct PressureSuffix{bytes:[u8;MAX_SUFFIX],len:u8}
impl PressureSuffix{
    pub(crate) fn from_raw(raw:&[u8])->Option<Self>{
        if raw.len()>MAX_SUFFIX||matches!(wire::decode_suffix(raw),Decode::Opaque){return None}
        let mut bytes=[0;MAX_SUFFIX];bytes[..raw.len()].copy_from_slice(raw);
        Some(Self{bytes,len:raw.len() as u8})
    }
    pub(crate) fn as_slice(&self)->&[u8]{&self.bytes[..usize::from(self.len)]}
    pub(crate) fn is_report(&self)->bool{
        matches!(wire::decode_suffix(self.as_slice()),Decode::Known(Message::Report{..}))
    }
    pub(crate) fn is_well_formed(&self)->bool{
        matches!(wire::decode_suffix(self.as_slice()),Decode::Known(_))
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct PreparedPressure{message:Message,suffix:PressureSuffix}
impl PreparedPressure{
    fn new(message:Message)->Option<Self>{
        let encoded=message.encode()?;
        Some(Self{message,suffix:PressureSuffix::from_raw(encoded.as_slice())?})
    }
    pub(crate) fn suffix(&self)->&PressureSuffix{&self.suffix}
    pub(crate) fn is_report(&self)->bool{matches!(self.message,Message::Report{..})}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct AcceptedReport{
    pub(crate) seq:u64,
    pub(crate) metrics:PeerPressureReport,
    pub(crate) received_at_ns:u64,
}
#[derive(Default)]
struct Stats{
    prepared_hello:u64,prepared_echo:u64,prepared_confirm:u64,
    copied_hello:u64,copied_echo:u64,copied_confirm:u64,neg_not_copied:u64,
    reports_prepared:u64,reports_copied:u64,reports_not_copied:u64,
    reports_accepted:u64,neg_received:u64,independent_neg_prepared:u64,ignored:u64,malformed:u64,
    stale_samples:u64,invalid_samples:u64,
    neg_started_ns:Option<u64>,active_at_ns:Option<u64>,
    first_report_copied_ns:Option<u64>,first_report_accepted_ns:Option<u64>,
    last_busy_report_ns:Option<u64>,busy_report_gaps:u64,busy_report_gap_min_ns:u64,busy_report_gap_max_ns:u64,
    busy_report_gap_over_250ms:u64,
}
/// One explicit opt-in Normal owner. RX updates only actual authenticated
/// controls; TX publishes a sample at its already-bounded sampling cadence.
/// An Arc/owner mutex around this small state is used ONLY for control
/// records/low-frequency sampling, never ordinary source/DATA processing.
pub(crate) struct PeerPressureLink{
    generation:u64,
    negotiation:Negotiation,
    pending:Option<PreparedPressure>,
    pending_active_reply:bool,
    peer_neg_seen:bool,
    response_due_ns:Option<u64>,
    active_response_sent:bool,
    latest:Option<AcceptedReport>,
    local_sample:Option<(u64,PeerPressureReport)>,
    last_sample_at:Option<u64>,
    advertised_busy:bool,
    next_report_ns:u64,
    active_ever:bool,
    stats:Stats,
}
impl PeerPressureLink{
    pub(crate) fn new(generation:u64,nonce:Nonce)->Option<Self>{
        Some(Self{generation,negotiation:Negotiation::new(generation,nonce)?,
            pending:None,pending_active_reply:false,peer_neg_seen:false,response_due_ns:None,
            active_response_sent:false,latest:None,local_sample:None,last_sample_at:None,
            advertised_busy:false,next_report_ns:0,active_ever:false,stats:Stats::default()})
    }
    /// Cold caller only, Normal owner path only. Existing crypto entropy
    /// helper is the sole source; failure leaves legacy Health untouched.
    pub(crate) fn new_if_enabled(generation:u64)->Option<Self>{
        if std::env::var_os("WBD_H3304_PEER_SERVICE").as_deref()!=Some(std::ffi::OsStr::new("1")){
            return None;
        }
        let mut nonce=[0u8;16];
        if !wbd_codec::fill_control_entropy(&mut nonce){return None}
        Self::new(generation,nonce)
    }
    pub(crate) fn active(&self,generation:u64)->bool{
        self.negotiation.active(generation)
    }
    fn sync_active(&mut self,generation:u64,now_ns:u64){
        if self.active(generation)&&!self.active_ever{
            self.active_ever=true;
            self.stats.active_at_ns=Some(now_ns);
            self.next_report_ns=now_ns;
        }
    }
    /// Call only from the original ordinary due Health opportunity.
    /// No new negotiation packet, priority or Health deadline is created.
    pub(crate) fn next_health_suffix(&mut self,generation:u64,now_ns:u64)->Option<PreparedPressure>{
        if generation!=self.generation||self.pending.is_some(){return None}
        // The ordinary due Health can also carry a pending independent
        // response, avoiding two packets when the opportunities coincide.
        self.response_due_ns=None;
        let message=self.negotiation.next_negotiation(generation)?;
        let Some(prepared)=PreparedPressure::new(message)else{
            self.negotiation.on_send_result(generation,message,false);
            return None
        };
        match message{
            Message::Hello{..}=>self.stats.prepared_hello+=1,
            Message::Echo{..}=>self.stats.prepared_echo+=1,
            Message::Confirm{..}=>self.stats.prepared_confirm+=1,
            _=>unreachable!("negotiation cannot generate a report"),
        }
        if self.stats.neg_started_ns.is_none(){self.stats.neg_started_ns=Some(now_ns);}
        self.sync_active(generation,now_ns);
        self.pending=Some(prepared);
        self.pending_active_reply=false;
        Some(prepared)
    }
    /// A first HELLO is only sent with the existing ordinary Health.
    /// A matching authenticated peer negotiation permits an independent
    /// bounded response without waiting for a subsequent 15s Health.
    pub(crate) fn next_negotiation_due_ns(&self,generation:u64)->Option<u64>{
        if generation==self.generation&&self.pending.is_none()&&self.peer_neg_seen
            &&(!self.active(generation)||!self.active_response_sent){self.response_due_ns}else{None}
    }
    pub(crate) fn negotiation_due(&self,generation:u64,now_ns:u64)->bool{
        self.next_negotiation_due_ns(generation).is_some_and(|due|now_ns>=due)
    }
    pub(crate) fn prepare_negotiation_response(&mut self,generation:u64,now_ns:u64)->Option<PreparedPressure>{
        if !self.negotiation_due(generation,now_ns){return None}
        let was_active=self.active(generation);
        let prepared=self.next_health_suffix(generation,now_ns)?;
        self.pending_active_reply=was_active;
        self.stats.independent_neg_prepared+=1;
        Some(prepared)
    }
    /// Current logical owner and unique original authenticated control only.
    /// Malformed optional suffix cannot affect independently valid Health.
    pub(crate) fn observe_suffix(&mut self,generation:u64,suffix:&PressureSuffix,now_ns:u64)
        ->Option<AcceptedReport>{
        if generation!=self.generation{return None}
        if matches!(wire::decode_suffix(suffix.as_slice()),Decode::Malformed){
            self.stats.malformed+=1;return None
        }
        match self.negotiation.ingest(generation,suffix.as_slice()){
            Inbound::Ignored=>{self.stats.ignored+=1;None},
            Inbound::Negotiation=>{
                self.stats.neg_received+=1;self.peer_neg_seen=true;
                if self.stats.neg_started_ns.is_none(){self.stats.neg_started_ns=Some(now_ns);}
                self.sync_active(generation,now_ns);
                // Only a valid authenticated matching peer exchange can
                // unlock an independently due response. Allow one extra
                // copied confirmation after activation to recover a lost
                // counterpart Confirm, but never a ping-pong of active peers.
                if !self.active(generation)||!self.active_response_sent{
                    self.response_due_ns=Some(self.response_due_ns.map_or(now_ns,|old|old.min(now_ns)));
                }
                None
            },
            Inbound::Report{seq,metrics}=>{
                // Timestamp is local receipt, not a claim of remote freshness
                // beyond matching current generation and increasing report seq.
                if self.latest.is_some_and(|r|now_ns<r.received_at_ns){
                    self.stats.ignored+=1;return None
                }
                let report=AcceptedReport{seq,metrics,received_at_ns:now_ns};
                self.latest=Some(report);self.stats.reports_accepted+=1;
                if self.stats.first_report_accepted_ns.is_none(){self.stats.first_report_accepted_ns=Some(now_ns);}
                Some(report)
            },
        }
    }
    pub(crate) fn latest_report(&self,generation:u64)->Option<AcceptedReport>{
        if self.active(generation){self.latest}else{None}
    }
    /// Keep only the newest bounded sample. Old peer/no demand never starts
    /// standalone reports. Following a copied busy sample, allow one real
    /// idle release sample. No synthetic repeat of stale work counters.
    pub(crate) fn publish_sample(&mut self,generation:u64,now_ns:u64,metrics:PeerPressureReport)->bool{
        if generation!=self.generation||self.last_sample_at.is_some_and(|old|now_ns<=old)
            ||(Message::Report{echo:[1;16],seq:1,metrics}).encode().is_none(){
            self.stats.invalid_samples+=1;return false
        }
        self.last_sample_at=Some(now_ns);
        let busy=metrics.demand||metrics.queued!=0||metrics.refused_delta!=0;
        self.local_sample=if busy||self.advertised_busy{Some((now_ns,metrics))}else{None};
        true
    }
    pub(crate) fn next_report_due_ns(&self,generation:u64)->Option<u64>{
        if self.active(generation)&&self.pending.is_none(){
            self.local_sample.map(|(at,_)|at.max(self.next_report_ns))
        }else{None}
    }
    pub(crate) fn report_due(&self,generation:u64,now_ns:u64)->bool{
        self.next_report_due_ns(generation).is_some_and(|due|now_ns>=due)
    }
    /// Independent low-rate pressure opportunity, no change to Health
    /// scheduling. Caller may defer for actual Health/Quality/retire first.
    /// Max cadence 5/s, no queued reports, stale sample left unsent.
    pub(crate) fn prepare_report(&mut self,generation:u64,now_ns:u64)->Option<PreparedPressure>{
        if !self.report_due(generation,now_ns){return None}
        let (at,metrics)=self.local_sample.take()?;
        if now_ns.saturating_sub(at)>MAX_SAMPLE_AGE_NS{
            self.stats.stale_samples+=1;return None
        }
        let message=self.negotiation.next_report(generation,metrics)?;
        let prepared=PreparedPressure::new(message)?;
        self.pending=Some(prepared);
        self.stats.reports_prepared+=1;
        Some(prepared)
    }
    /// Settle only the exact issued suffix. The caller binds this receipt
    /// to the actual protected record PN; failed, uncertain, optional
    /// suffix budget miss or unsubmitted are all false.
    pub(crate) fn on_send_result(&mut self,generation:u64,prepared:PreparedPressure,
        copied:bool,now_ns:u64)->bool{
        if generation!=self.generation||self.pending!=Some(prepared){return false}
        if prepared.is_report(){
            self.pending=None;
            // Rate bound applies even to a failed opportunity; next actual
            // fresh sample will supersede it, never retry an old snapshot.
            self.next_report_ns=now_ns.saturating_add(REPORT_INTERVAL_NS);
            if copied{
                self.stats.reports_copied+=1;
                if self.stats.first_report_copied_ns.is_none(){self.stats.first_report_copied_ns=Some(now_ns);}
                if let Message::Report{metrics,..}=prepared.message{
                    let busy=metrics.demand||metrics.queued!=0||metrics.refused_delta!=0;
                    // Measure actual copied continuous-busy report cadence;
                    // a real idle release is NOT a prolonged sample gap.
                    if busy{
                        if let Some(last)=self.stats.last_busy_report_ns{
                            let gap=now_ns.saturating_sub(last);
                            if self.stats.busy_report_gaps==0{self.stats.busy_report_gap_min_ns=gap;}
                            else{self.stats.busy_report_gap_min_ns=self.stats.busy_report_gap_min_ns.min(gap);}
                            self.stats.busy_report_gap_max_ns=self.stats.busy_report_gap_max_ns.max(gap);
                            self.stats.busy_report_gaps+=1;
                            self.stats.busy_report_gap_over_250ms+=u64::from(gap>250_000_000);
                        }
                        self.stats.last_busy_report_ns=Some(now_ns);
                    }else{self.stats.last_busy_report_ns=None;}
                    self.advertised_busy=busy;
                }
            }else{self.stats.reports_not_copied+=1;}
            true
        }else{
            if !self.negotiation.on_send_result(generation,prepared.message,copied){return false}
            self.pending=None;
            let active_reply=std::mem::take(&mut self.pending_active_reply);
            if copied{
                if active_reply{self.active_response_sent=true;self.response_due_ns=None;}
                match prepared.message{
                    Message::Hello{..}=>self.stats.copied_hello+=1,
                    Message::Echo{..}=>self.stats.copied_echo+=1,
                    Message::Confirm{..}=>self.stats.copied_confirm+=1,
                    _=>unreachable!("not a pressure report"),
                }
            }else{
                self.stats.neg_not_copied+=1;
                if self.peer_neg_seen&&(!self.active(generation)||!self.active_response_sent){
                    let due=now_ns.saturating_add(RESPONSE_RETRY_NS);
                    self.response_due_ns=Some(self.response_due_ns.map_or(due,|old|old.min(due)));
                }
            }
            self.sync_active(generation,now_ns);
            true
        }
    }
    pub(crate) fn report_stop(&self,role:&str,carrier:&str,generation:u64){
        let s=&self.stats;
        let age=|first:Option<u64>,last:Option<u64>|first.zip(last).map_or(0,|(a,b)|b.saturating_sub(a)/1_000_000);
        eprintln!("H3304_PEER_SERVICE_LINK_STOP role={} carrier={} generation={} active={} active_ever={} hello_prepared={} echo_prepared={} confirm_prepared={} hello_copied={} echo_copied={} confirm_copied={} neg_not_copied={} neg_received={} reports_prepared={} reports_copied={} reports_not_copied={} reports_accepted={} last_seq={} independent_neg_prepared={} ignored={} malformed={} stale_samples={} invalid_samples={} pending={} negotiation_to_active_ms={} active_to_first_report_copy_ms={} active_to_first_report_rx_ms={} busy_report_gaps={} busy_report_min_gap_ms={} busy_report_max_gap_ms={} busy_report_over250ms={}",
            role,carrier,generation,self.active(generation),self.active_ever,
            s.prepared_hello,s.prepared_echo,s.prepared_confirm,s.copied_hello,s.copied_echo,s.copied_confirm,
            s.neg_not_copied,s.neg_received,s.reports_prepared,s.reports_copied,s.reports_not_copied,s.reports_accepted,
            self.latest.map_or(0,|r|r.seq),s.independent_neg_prepared,s.ignored,s.malformed,s.stale_samples,s.invalid_samples,self.pending.is_some(),
            age(s.neg_started_ns,s.active_at_ns),age(s.active_at_ns,s.first_report_copied_ns),
            age(s.active_at_ns,s.first_report_accepted_ns),s.busy_report_gaps,
            s.busy_report_gap_min_ns/1_000_000,s.busy_report_gap_max_ns/1_000_000,s.busy_report_gap_over_250ms);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn sample(work:u64,demand:bool)->PeerPressureReport{
        PeerPressureReport{consumed_work:work,completed_bytes:Some(work*100),demand,queued:if demand{5}else{0},
            capacity:32,refused_delta:0,observed_peak_depth:if demand{5}else{0},sample_ms:100,
            oldest_age_lower_bound_ms:wire::UNKNOWN_AGE_MS}
    }
    fn health(a:&mut PeerPressureLink,b:&mut PeerPressureLink,sg:u64,dg:u64,at:u64){
        let msg=a.next_health_suffix(sg,at).unwrap();
        assert!(a.on_send_result(sg,msg,true,at));assert_eq!(b.observe_suffix(dg,msg.suffix(),at),None);
    }
    #[test]
    fn h3304_link_old_peer_never_gets_standalone_feedback(){
        let mut a=PeerPressureLink::new(1,[9;16]).unwrap();
        assert!(a.publish_sample(1,1,sample(1,true)));
        let mut opportunities=0;
        while let Some(msg)=a.next_health_suffix(1,opportunities){
            assert!(!msg.is_report());assert!(a.on_send_result(1,msg,true,opportunities));
            assert_eq!(a.next_negotiation_due_ns(1),None);
            opportunities+=1;assert!(opportunities<=9);
        }
        assert_eq!(opportunities,9);
        assert!(!a.active(1));assert_eq!(a.next_report_due_ns(1),None);assert!(a.prepare_report(1,10).is_none());
    }
    #[test]
    fn h3304_link_negotiates_then_reports_rate_and_idle_release(){
        let mut a=PeerPressureLink::new(1,[9;16]).unwrap();
        let mut b=PeerPressureLink::new(8,[8;16]).unwrap();
        health(&mut a,&mut b,1,8,10);health(&mut b,&mut a,8,1,20);
        health(&mut a,&mut b,1,8,30);health(&mut b,&mut a,8,1,40);
        assert!(a.active(1)&&b.active(8));assert!(b.publish_sample(8,50,sample(10,true)));
        let msg=b.prepare_report(8,50).unwrap();assert!(msg.is_report());
        assert!(b.on_send_result(8,msg,true,50));
        assert!(!b.on_send_result(8,msg,true,50));
        let got=a.observe_suffix(1,msg.suffix(),60).unwrap();assert_eq!(got.seq,1);
        assert_eq!(got.metrics,sample(10,true));assert_eq!(got.received_at_ns,60);
        assert!(a.observe_suffix(1,msg.suffix(),70).is_none());
        assert!(b.publish_sample(8,80,sample(12,false)));
        assert!(b.prepare_report(8,80).is_none());
        let msg=b.prepare_report(8,50+REPORT_INTERVAL_NS).unwrap();
        assert!(b.on_send_result(8,msg,true,50+REPORT_INTERVAL_NS));
        assert!(b.publish_sample(8,100+REPORT_INTERVAL_NS,sample(13,false)));
        assert_eq!(b.next_report_due_ns(8),None);
    }
    #[test]
    fn h3304_link_current_peer_responses_do_not_wait_for_next_health(){
        let mut a=PeerPressureLink::new(1,[9;16]).unwrap();
        let mut b=PeerPressureLink::new(2,[8;16]).unwrap();
        assert_eq!(a.next_negotiation_due_ns(1),None);
        assert!(a.prepare_negotiation_response(1,1).is_none());
        health(&mut a,&mut b,1,2,10); // only first message needs ordinary Health
        assert_eq!(b.next_negotiation_due_ns(2),Some(10));
        let pass=|src:&mut PeerPressureLink,dst:&mut PeerPressureLink,sg:u64,dg:u64,at:u64|{
            let msg=src.prepare_negotiation_response(sg,at).unwrap();
            assert!(src.on_send_result(sg,msg,true,at));
            assert_eq!(dst.observe_suffix(dg,msg.suffix(),at),None);
        };
        pass(&mut b,&mut a,2,1,20);pass(&mut a,&mut b,1,2,30);
        pass(&mut b,&mut a,2,1,40);
        assert!(a.active(1)&&b.active(2));
        // At most one extra independent copied Confirm per active endpoint.
        pass(&mut a,&mut b,1,2,50);pass(&mut b,&mut a,2,1,60);
        assert!(a.next_negotiation_due_ns(1).is_none());
        assert!(b.next_negotiation_due_ns(2).is_none());
    }
    #[test]
    fn h3304_link_failed_confirmation_and_stale_samples_do_not_send(){
        let mut a=PeerPressureLink::new(1,[9;16]).unwrap();
        let mut b=PeerPressureLink::new(2,[8;16]).unwrap();
        health(&mut a,&mut b,1,2,10);health(&mut b,&mut a,2,1,20);
        let msg=a.next_health_suffix(1,30).unwrap();
        assert!(a.on_send_result(1,msg,false,30));assert!(!a.active(1));
        assert!(!a.on_send_result(1,msg,true,30));
        health(&mut a,&mut b,1,2,40);health(&mut b,&mut a,2,1,50);
        assert!(b.publish_sample(2,60,sample(1,true)));
        assert!(b.prepare_report(2,60+MAX_SAMPLE_AGE_NS+1).is_none());
        assert_eq!(b.next_report_due_ns(2),None);
    }
}
