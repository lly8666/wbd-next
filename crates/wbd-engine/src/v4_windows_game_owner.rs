//! PLAN024: Windows M4-independent, real original-TLS-derived 2/4-lane
//! Rust GameAdapter ownership, AEAD/PN, de-dup and exact Stop fence.
//! This is the private native crypto/record boundary only: transferring a
//! record into a Go buffer is NOT a kernel copy, OS Applied or product PASS.
//! The public Go owner must still supply independently verified real TLS
//! sessions and its own Wintun drivers for every lane.
use super::*;
use crate::v4_game_lane::GameAdapter;
use wbd_types::{MonoNs,LaneKey,TunnelKey};

#[cfg(feature="fec2_product_record")]
#[derive(Clone,Copy)]
struct WinGameStagedRecord{lane:u32,id:u64,pn:u64,pad:u16,kind:u8}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_health_context(
    group:&WinGameGroup
)->(std::time::Instant,Arc<crate::v4_native_health::AuthenticatedActivity>){
    group.adapter.health_context()
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_outer_quality_context(group:&WinGameGroup)
    ->(Option<Arc<crate::v4_native_health::OuterQuality>>,Arc<Mutex<crate::v4_game_lane::GameReceiveOwner>>){
    (group.adapter.outer_quality_context(),group.adapter.receiver_handle())
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_seal_health(group:&mut WinGameGroup,slot:u32,
    idle_ns:u64,wire:&mut [u8])->Result<(u64,usize),i32>{
    group.adapter.seal_native_health(slot,idle_ns,wire).map_err(|_|BAD_STAGE)
}
#[cfg(feature="fec2_product_record")]
#[derive(Default)]
struct H3312RepairDebt{
    pause_enabled:bool,paused:bool,turns:u64,paused_turns:u64,
    entries:u64,exits:u64,max_queued:usize,max_busy:usize,
    pre_quanta:u64,pre_staged:u64,
}
#[cfg(feature="fec2_product_record")]
impl H3312RepairDebt{
    fn should_pause(&self,queued:usize,busy:usize)->bool{
        let debt=queued.saturating_add(busy);
        self.pause_enabled&&(debt>=2||(self.paused&&debt!=0))
    }
    fn observe(&mut self,queued:usize,busy:usize)->(bool,bool){
        let was=self.paused;
        self.paused=self.should_pause(queued,busy);
        self.turns+=1;self.paused_turns+=u64::from(self.paused);
        self.entries+=u64::from(!was&&self.paused);
        self.exits+=u64::from(was&&!self.paused);
        self.max_queued=self.max_queued.max(queued);self.max_busy=self.max_busy.max(busy);
        (self.paused,was)
    }
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_enable_repair_debt(group:&mut WinGameGroup,pause_enabled:bool){
    group.h3312_repair=Some(H3312RepairDebt{pause_enabled,..Default::default()});
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_sample_repair_debt(group:&mut WinGameGroup)->(bool,bool){
    let (queued,busy)=group.adapter.game_fec_repair_debt();
    group.h3312_repair.as_mut().map_or((false,false),|d|d.observe(queued,busy))
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_repair_debt_now(group:&WinGameGroup)->bool{
    let (queued,busy)=group.adapter.game_fec_repair_debt();
    group.h3312_repair.as_ref().is_some_and(|d|d.should_pause(queued,busy))
}
#[cfg(feature="fec2_product_record")]
#[derive(Default)]
struct H3314RepairRows{
    enabled:bool,gate_enabled:bool,turns:u64,full_rows:usize,
    peak_live_rows:usize,peak_queued_rows:usize,peak_active_rows:usize,peak_uncredited_rows:usize,peak_provisional_rows:usize,
    relay_limited_turns:u64,relay_zero_turns:u64,relay_granted_bytes:u64,
    source_limited_turns:u64,source_slots:u64,pre_quanta:u64,post_quanta:u64,existing_due_drains:u64,
}
#[cfg(feature="fec2_product_record")]
impl H3314RepairRows{
    fn live(r:crate::v4_game_fec::GameRepairRows)->usize{r.queued.saturating_add(r.active)}
    fn peak(&mut self,r:crate::v4_game_fec::GameRepairRows){
        self.peak_live_rows=self.peak_live_rows.max(Self::live(r));
        self.peak_queued_rows=self.peak_queued_rows.max(r.queued);
        self.peak_active_rows=self.peak_active_rows.max(r.active);
        self.peak_uncredited_rows=self.peak_uncredited_rows.max(r.uncredited);
        self.peak_provisional_rows=self.peak_provisional_rows.max(r.provisional);
    }
    // One normal modest SIMD quantum is the minimum scheduling debt
    // ceiling. Light's actual two-row plan does not require a zero relay
    // grant just because one full Light group is outstanding.
    fn gate_rows(&self)->usize{self.full_rows.max(4)}
    fn relay_limit(&self,live:usize)->Option<usize>{
        if !self.gate_enabled||live==0||self.full_rows==0{return None}
        let rows=self.gate_rows();
        Some(32*1024*rows.saturating_sub(live)/rows)
    }
    fn source_cap(&self,live:usize,base:usize)->usize{
        if !self.gate_enabled||live==0||self.full_rows==0||base==0{return base}
        let rows=self.gate_rows();
        (base*rows.saturating_sub(live)/rows).max(base.min(4))
    }
    fn total_cap(&self)->usize{(2*self.full_rows.div_ceil(4).max(1)).max(4)}
    fn pre_budget(&self,r:crate::v4_game_fec::GameRepairRows)->usize{
        let live=Self::live(r);
        let demand=if live==0{usize::from(r.provisional!=0)}else{live.div_ceil(4)};
        demand.min(self.total_cap().saturating_sub(1))
    }
    fn post_budget(&self,r:crate::v4_game_fec::GameRepairRows,pre:usize)->usize{
        let demand=Self::live(r).saturating_add(r.provisional).div_ceil(4).max(1);
        demand.min(self.total_cap().saturating_sub(pre))
    }
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_enable_row_repair(group:&mut WinGameGroup,enabled:bool,gate_enabled:bool){
    group.h3314_rows=Some(H3314RepairRows{enabled,gate_enabled:enabled&&gate_enabled,
        full_rows:group.adapter.game_fec_repair_rows().full,..Default::default()});
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_sample_row_repair(group:&mut WinGameGroup,now:u64,remaining:Option<usize>)->(Option<usize>,Option<usize>,usize){
    let r=group.adapter.game_fec_repair_rows();
    let Some(state)=group.h3314_rows.as_mut()else{return (None,None,0)};
    state.turns+=1;state.peak(r);
    let live=H3314RepairRows::live(r);
    let row_limit=state.relay_limit(live);let pre=state.pre_budget(r);
    let feedback_limit=if let Some(f)=group.h3315_feedback.as_mut().filter(|f|f.enabled){
        f.settle(remaining);
        if f.due(now){
            let (planned,copied,source)=group.adapter.game_repair_feedback_counters();
            f.observe(now,planned,copied,source,live,r.full);
        }
        f.limit(now)
    }else{None};
    (row_limit,feedback_limit,pre)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_row_grant(group:&mut WinGameGroup,limit:Option<usize>,actual:Option<usize>){
    if let Some(s)=group.h3314_rows.as_mut(){
        s.relay_limited_turns+=u64::from(limit.is_some());
        s.relay_zero_turns+=u64::from(limit.is_some()&&actual==Some(0));
        s.relay_granted_bytes+=actual.unwrap_or(0) as u64;
    }
    if let Some(f)=group.h3315_feedback.as_mut().filter(|f|f.enabled){f.grant(actual);}
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_row_relay_limit(group:&WinGameGroup)->Option<usize>{
    let r=group.adapter.game_fec_repair_rows();
    group.h3314_rows.as_ref().and_then(|s|s.relay_limit(H3314RepairRows::live(r)))
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_row_source_cap(group:&mut WinGameGroup,base:usize)->usize{
    let r=group.adapter.game_fec_repair_rows();
    let Some(s)=group.h3314_rows.as_mut()else{return base};
    s.peak(r);let cap=s.source_cap(H3314RepairRows::live(r),base);
    s.source_limited_turns+=u64::from(cap<base);s.source_slots+=cap as u64;cap
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_row_post_budget(group:&mut WinGameGroup,pre:usize)->usize{
    let r=group.adapter.game_fec_repair_rows();
    let Some(s)=group.h3314_rows.as_mut()else{return 1};
    s.peak(r);s.post_budget(r,pre)
}
// H3329: one native Game work coordinator for XDP and Divert.
// Counts only real repair inventory; no relay-rate or timer authority.
#[cfg(feature="fec2_product_record")]
struct H3329GameWork{
    adapt:crate::v4_game_fec::GameRepairAdapt,
    turns:u64,limited_turns:u64,no_debt_full_turns:u64,debt_free_borrows:u64,
    ready_peak:usize,live_peak:usize,uncredited_peak:usize,provisional_peak:usize,
    open_tail_turns:u64,tail_borrows:u64,applied_min:usize,applied_max:usize,
    granted_bulk:u64,used_bulk:u64,blocked_head_turns:u64,
}
#[cfg(feature="fec2_product_record")]
impl H3329GameWork{
    fn new()->Self{
        Self{adapt:crate::v4_game_fec::GameRepairAdapt::new(),turns:0,limited_turns:0,
            no_debt_full_turns:0,debt_free_borrows:0,ready_peak:0,live_peak:0,uncredited_peak:0,
            provisional_peak:0,open_tail_turns:0,tail_borrows:0,applied_min:usize::MAX,
            applied_max:0,granted_bulk:0,used_bulk:0,blocked_head_turns:0}
    }
    fn total_quanta(full:usize)->usize{
        // Same tested H3314 grade-derived mathematics opportunities, not
        // a per-grade tuning table or a physical descriptor assumption.
        (2*full.div_ceil(4).max(1)).max(4)
    }
    fn ready_quanta(w:crate::v4_game_fec::GameRepairWork,physical_due:bool)->usize{
        w.ready.div_ceil(4).max(usize::from(w.uncredited!=0&&physical_due))
    }
    fn pre(w:crate::v4_game_fec::GameRepairWork,physical_due:bool)->usize{
        Self::ready_quanta(w,physical_due).min(Self::total_quanta(w.full).saturating_sub(1))
    }
    fn post(w:crate::v4_game_fec::GameRepairWork,physical_due:bool,pre:usize)->usize{
        // Preserve the one ordinary due/expiry/short-group opportunity.
        Self::ready_quanta(w,physical_due).max(1).min(Self::total_quanta(w.full).saturating_sub(pre))
    }
    fn sample(&mut self,w:crate::v4_game_fec::GameRepairWork,now:MonoNs,baseline:usize)->usize{
        self.turns+=1;
        self.ready_peak=self.ready_peak.max(w.ready);self.live_peak=self.live_peak.max(w.live);
        self.uncredited_peak=self.uncredited_peak.max(w.uncredited);
        self.provisional_peak=self.provisional_peak.max(w.provisional);
        self.open_tail_turns+=u64::from(w.open_mtu_tail.is_some());
        if let Some(terminal)=w.terminal{self.adapt.observe(now,terminal,baseline);}
        let adapted=self.adapt.cap(baseline);
        let cap=if w.live==0{
            // A Windows Job scheduling pause can expire ALL old rows.
            // Past expiry is neither repayment nor current runnable debt.
            // When no closed work exists, let real new group formation run
            // naturally, including when no group is open yet.
            self.no_debt_full_turns+=1;
            self.debt_free_borrows+=u64::from(adapted<baseline);
            baseline
        }else{
            let reserved=Self::total_quanta(w.full).saturating_mul(4);
            let borrow=crate::runtime::fec2_owner::repair_slot_bonus(w.ready,reserved,baseline.saturating_sub(1));
            let mut allowed=baseline.saturating_sub(borrow).max(1).min(adapted);
            // Complete an existing MTU tail when one extra natural seat is
            // enough and real work debt is still outstanding. No fake
            // source allowance through a zero physical/arena capacity.
            if let Some(tail)=w.open_mtu_tail{
                if allowed>2&&tail==allowed.saturating_add(1)&&tail<=baseline{
                    allowed=tail;self.tail_borrows+=1;
                }
            }
            allowed
        };
        self.limited_turns+=u64::from(cap<baseline);
        self.applied_min=self.applied_min.min(cap);self.applied_max=self.applied_max.max(cap);
        self.granted_bulk=self.granted_bulk.saturating_add(cap as u64);
        cap
    }
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_enable_unified_work(group:&mut WinGameGroup,backend:&str,baseline:usize){
    group.h3329_work=Some(H3329GameWork::new());
    eprintln!("H3329_WIN_GAME_FEC_WORK_START enabled=1 lanes={} backend={} generation={} baseline={} relay_rate=0",group.lanes.len(),backend,group.generation,baseline);
}
#[cfg(feature="fec2_product_record")]
fn unified_work_view(group:&WinGameGroup,terminal:bool)->(MonoNs,crate::v4_game_fec::GameRepairWork,bool){
    let now=game_monotonic_now(group);
    let work=group.adapter.game_fec_repair_work(now,terminal);
    let physical_due=group.adapter.game4_next_due_ns().is_some_and(|at|at<=now.0);
    (now,work,physical_due)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_unified_pre_budget(group:&WinGameGroup)->usize{
    let (_,work,due)=unified_work_view(group,false);H3329GameWork::pre(work,due)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_unified_post_budget(group:&WinGameGroup,pre:usize)->usize{
    let (_,work,due)=unified_work_view(group,false);H3329GameWork::post(work,due,pre)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_unified_bulk_cap(group:&mut WinGameGroup,baseline:usize)->usize{
    let now=game_monotonic_now(group);
    let terminal=group.h3329_work.as_ref().is_some_and(|s|s.adapt.due(now));
    let (_,work,_)=unified_work_view(group,terminal);
    group.h3329_work.as_mut().map_or(baseline,|s|s.sample(work,now,baseline))
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_unified_bulk_used(group:&mut WinGameGroup,used:usize,blocked:bool){
    if let Some(s)=group.h3329_work.as_mut(){
        s.used_bulk=s.used_bulk.saturating_add(used as u64);
        s.blocked_head_turns+=u64::from(blocked);
    }
}
#[cfg(feature="fec2_product_record")]
const H3315_SAMPLE_NS:u64=1_000_000_000;
#[cfg(feature="fec2_product_record")]
const H3315_MIN_RATE:u64=16*1300; // one MTU source group per sample
#[cfg(feature="fec2_product_record")]
#[derive(Clone,Copy)]
struct H3315Sample{at:u64,planned:u64,copied:u64,source:u64,live:u64,used:u64}
#[cfg(feature="fec2_product_record")]
#[derive(Default)]
struct H3315Feedback{
    enabled:bool,last:Option<H3315Sample>,rate:Option<u64>,balance:i128,last_refill:u64,outstanding:usize,
    windows:u64,active_windows:u64,bad_windows:u64,healthy_windows:u64,idle_windows:u64,invalid_windows:u64,
    resolved_rows:u64,copied_rows:u64,missing_rows:u64,activates:u64,reduces:u64,increases:u64,releases:u64,
    cap_min_bps:u64,cap_max_bps:u64,granted_bytes:u64,used_bytes:u64,healthy_run:u8,idle_run:u8,sparse_run:u8,
}
#[cfg(feature="fec2_product_record")]
impl H3315Feedback{
    fn due(&self,now:u64)->bool{self.last.is_none_or(|s|now.saturating_sub(s.at)>=H3315_SAMPLE_NS)}
    fn burst(rate:u64)->i128{(i128::from(rate)*4_000_000).max(1300*1_000_000_000)}
    fn refill(&mut self,now:u64){
        if let Some(rate)=self.rate{
            let dt=now.saturating_sub(self.last_refill);
            self.balance=self.balance.saturating_add(i128::from(dt)*i128::from(rate)).min(Self::burst(rate));
            self.last_refill=self.last_refill.max(now);
        }
    }
    fn set_rate(&mut self,rate:u64,now:u64){
        self.refill(now);
        let rate=rate.max(H3315_MIN_RATE);
        if self.rate.is_none(){self.balance=Self::burst(rate);self.last_refill=now;}
        else{self.balance=self.balance.min(Self::burst(rate));}
        self.rate=Some(rate);
        self.cap_min_bps=if self.cap_min_bps==0{rate}else{self.cap_min_bps.min(rate)};
        self.cap_max_bps=self.cap_max_bps.max(rate);
    }
    fn release(&mut self){
        if self.rate.take().is_some(){self.releases+=1;}
        self.balance=0;self.outstanding=0;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;
    }
    fn settle(&mut self,remaining:Option<usize>){
        if let Some(left)=remaining{
            let used=self.outstanding.saturating_sub(left) as u64;
            self.balance=self.balance.saturating_sub(i128::from(used)*1_000_000_000);
            self.used_bytes=self.used_bytes.saturating_add(used);
        }
        self.outstanding=0;
    }
    fn observe(&mut self,now:u64,planned:u64,copied:u64,source:u64,live:usize,full:usize){
        let current=H3315Sample{at:now,planned,copied,source,live:live as u64,used:self.used_bytes};
        let Some(old)=self.last.replace(current)else{return};
        let dt=now.saturating_sub(old.at).max(1);
        self.windows+=1;self.active_windows+=u64::from(self.rate.is_some());
        let Some(plan)=planned.checked_sub(old.planned)else{self.invalid_windows+=1;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;return};
        let Some(good)=copied.checked_sub(old.copied)else{self.invalid_windows+=1;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;return};
        let Some(src)=source.checked_sub(old.source)else{self.invalid_windows+=1;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;return};
        let Some(used)=self.used_bytes.checked_sub(old.used)else{self.invalid_windows+=1;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;return};
        let Some(resolved)=plan.checked_add(old.live).and_then(|n|n.checked_sub(current.live))else{self.invalid_windows+=1;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;return};
        if good>resolved{self.invalid_windows+=1;self.healthy_run=0;self.idle_run=0;self.sparse_run=0;return}
        let missing=resolved-good;
        self.resolved_rows+=resolved;self.copied_rows+=good;self.missing_rows+=missing;
        if src==0&&used==0{
            self.idle_windows+=1;self.idle_run=self.idle_run.saturating_add(1);
            self.healthy_run=0;self.sparse_run=0;
            if self.idle_run>=2{self.release();}
            return
        }
        self.idle_run=0;
        let source_rate=((u128::from(src)*1_000_000_000/u128::from(dt)).min(u128::from(u64::MAX))) as u64;
        let used_rate=(u128::from(used)*1_000_000_000/u128::from(dt)).min(u128::from(u64::MAX)) as u64;
        if src==0||resolved<(full.max(1) as u64){
            self.healthy_run=0;
            if let Some(rate)=self.rate{
                self.sparse_run=self.sparse_run.saturating_add(1);
                // Sparse windows are not evidence of either actual loss or
                // healthy service. Escape sampling starvation gradually.
                if self.sparse_run>=3{
                    self.sparse_run=0;
                    if used_rate<rate/2&&source_rate<rate/2{self.release();}
                    else{self.set_rate(rate.saturating_add((rate/20).max(1)),now);self.increases+=1;}
                }
            }
            return
        }
        self.sparse_run=0;
        if u128::from(missing)*100>=u128::from(resolved)*5{
            self.bad_windows+=1;self.healthy_run=0;
            let proposal=((u128::from(source_rate)*u128::from(good)/u128::from(resolved)).min(u128::from(u64::MAX))) as u64;
            if let Some(rate)=self.rate{
                let next=proposal.min(rate).max(rate.saturating_mul(85)/100).max(H3315_MIN_RATE);
                if next<rate{self.set_rate(next,now);self.reduces+=1;}
            }else{self.set_rate(proposal.max(source_rate/4),now);self.activates+=1;}
        }else if u128::from(missing)*100<=u128::from(resolved)*2{
            self.healthy_windows+=1;self.healthy_run=self.healthy_run.saturating_add(1);
            if let Some(rate)=self.rate{
                if self.healthy_run>=3&&used_rate<rate/2&&source_rate<rate/2{self.release();}
                else{self.set_rate(rate.saturating_add((rate/20).max(1)),now);self.increases+=1;}
            }
        }else{self.healthy_run=0;}
    }
    fn limit(&mut self,now:u64)->Option<usize>{
        self.rate?;self.refill(now);
        let n=usize::try_from((self.balance/1_000_000_000).max(0)).unwrap_or(usize::MAX).min(32*1024);
        Some(if n<1300{0}else{n})
    }
    fn grant(&mut self,actual:Option<usize>){
        if self.rate.is_some(){
            self.outstanding=actual.unwrap_or(0);
            self.granted_bytes=self.granted_bytes.saturating_add(self.outstanding as u64);
        }
    }
    fn wait_ms(&self,now:u64,remaining:Option<usize>,row_limit:Option<usize>)->Option<u32>{
        let rate=self.rate?;
        let sample=self.last.map_or(now,|s|s.at.saturating_add(H3315_SAMPLE_NS));
        let sample_wait=sample.saturating_sub(now).div_ceil(1_000_000).max(1).min(u64::from(u32::MAX)) as u32;
        if row_limit==Some(0)||remaining.is_none_or(|n|n>=1300){return Some(sample_wait)}
        let used=self.outstanding.saturating_sub(remaining.unwrap_or(0)) as u64;
        let available=self.balance.saturating_sub(i128::from(used)*1_000_000_000)
            .saturating_add(i128::from(now.saturating_sub(self.last_refill))*i128::from(rate)).min(Self::burst(rate));
        let need=(1300*1_000_000_000i128).saturating_sub(available).max(0);
        if need==0{return Some(sample_wait)} // another authority, not feedback, is limiting
        let ns=need/i128::from(rate)+i128::from(need%i128::from(rate)!=0);
        let wait=(u64::try_from(ns).unwrap_or(u64::MAX).div_ceil(1_000_000)).max(1).min(u64::from(u32::MAX)) as u32;
        Some(sample_wait.min(wait))
    }
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_enable_repair_feedback(group:&mut WinGameGroup,enabled:bool){
    group.h3315_feedback=Some(H3315Feedback{enabled,..Default::default()});
    if enabled{group.adapter.enable_game_repair_feedback();}
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_repair_feedback_wait(group:&WinGameGroup,now:u64,remaining:Option<usize>,row_limit:Option<usize>)->Option<u32>{
    group.h3315_feedback.as_ref()?.wait_ms(now,remaining,row_limit)
}
pub(super) struct WinGameGroup {
    adapter:GameAdapter,
    handles:Vec<u64>,
    lanes:Vec<Arc<Mutex<Entry>>>,
    // Cold TLS identity per handle, retained after moving exporter keys
    // into GameAdapter. No duplicate key material or hot lookup.
    #[cfg(feature="winxdp_native_trial")]
    lane_identities:Vec<crate::cold_v4::ColdIdentity>,
    // The first original owner pins the Windows OS/WAL proof. When slot1
    // changes, retain only that existing owner as a non-data anchor.
    #[cfg(feature="winxdp_native_trial")]
    os_anchor:Option<Arc<Mutex<Entry>>>,
    #[cfg(feature="winxdp_native_trial")]
    os_anchor_handle:u64,
    generation:u32,
    epoch:[u8;16],
    tick:u64,
    role_server:bool,
    started:std::time::Instant,
    // Game OFF uses the same prepare -> genuine Wintun write -> finish
    // contract as the proven Linux worker and Game+FEC. Never publish
    // first logical delivery while a kernel write remains in flight.
    off_pending:Vec<Option<crate::v4_game_lane::PreparedGameDelivery>>,
    #[cfg(feature="fec2_product_record")]
    fec_pending:Vec<Option<crate::v4_game_lane::PreparedGameFecBatch>>,
    #[cfg(feature="fec2_product_record")]
    staged:Vec<WinGameStagedRecord>,
    #[cfg(feature="fec2_product_record")]
    h3353_audit:bool,
    #[cfg(feature="fec2_product_record")]
    h3353_physical:[[u64;4];2],
    #[cfg(feature="fec2_product_record")]
    pad_npf_records:u64,pad_npf_bytes:u64,
    #[cfg(feature="fec2_product_record")]
    source_capacity_turns:u64,
    #[cfg(feature="fec2_product_record")]
    source_capacity_zero:u64,
    #[cfg(feature="fec2_product_record")]
    source_refused:[u64;4],
    #[cfg(feature="fec2_product_record")]
    adaptive_fec_strength:u8,
    #[cfg(feature="fec2_product_record")]
    h3312_repair:Option<H3312RepairDebt>,
    #[cfg(feature="fec2_product_record")]
    h3314_rows:Option<H3314RepairRows>,
    #[cfg(feature="fec2_product_record")]
    h3315_feedback:Option<H3315Feedback>,
    #[cfg(feature="fec2_product_record")]
    h3329_work:Option<H3329GameWork>,
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsGameRecordV4{
    pub lane:u32,
    pub length:u32,
    pub pn:u64,
    pub logical_id:u64,
    pub wire:[u8;1536],
}
pub(super) fn join(
    r:&mut Registry,handles:&[u64],server:bool,
)->Result<u64,i32>{
    if !matches!(handles.len(),2|4)||r.game_groups.len()>=MAX_SESSIONS/2{
        return Err(INVALID)
    }
    let mut ids=handles.to_vec();
    ids.sort_unstable();ids.dedup();
    if ids.len()!=handles.len(){return Err(INVALID)}
    // All lanes must be independently committed by original Go TLS, with
    // distinct live kernel Wintun holds. No cold248 input arrives here.
    let mut scope=None;
    for h in &ids {
        let lane=r.entries.get(h).ok_or(UNKNOWN)?;
        let e=lane.lock().map_err(|_|BAD_STAGE)?;
        if e.phase!=PH_ACTIVE||e.role_server!=server||
            e.game_group.is_some()||e.feature7!=true||
            e.game_cold.is_none()||
            !e.device.is_some_and(|d|!d.quiesced){
            return Err(BAD_STAGE)
        }
        let cold=e.game_cold.as_ref().ok_or(BAD_STAGE)?;
        let identity=cold.identity();
        if identity.go_lane_id==0||
            usize::from(identity.go_lane_id)>handles.len()||
            identity.logical_epoch!=e.authenticated_epoch{
            return Err(INVALID)
        }
        if let Some(prior)=scope {
            if prior!=identity.logical_epoch{return Err(INVALID)}
        }else{scope=Some(identity.logical_epoch)}
    }
    // Transferring the sole cold object consumes this generation's future
    // group-install authority. A failed independent-lane crypto constructor
    // is terminal for those lane sessions; no fallback/retry key duplication.
    let cold=ids.iter().map(|h|
        r.entries.get(h).ok_or(BAD_STAGE).and_then(|lane|lane.lock().map_err(|_|BAD_STAGE).and_then(|mut e|e.game_cold.take().ok_or(BAD_STAGE)))
    ).collect::<Result<Vec<_>,_>>()?;
    let generation=r.generation;
    let next=generation.checked_add(1).ok_or(FULL)?;
    let group=(u64::from(generation)<<32)|0x474Du64;
    if r.game_groups.contains_key(&group){return Err(FULL)}
    #[cfg(feature="winxdp_native_trial")]
    let lane_identities=cold.iter().map(|c|c.identity()).collect();
    #[cfg(feature="winxdp_native_trial")]
    let os_anchor_handle=ids[0];
    let adapter=GameAdapter::from_private_original_go_tls(
        cold,server,TunnelKey{slot:14,generation},generation,
    ).map_err(|_|INVALID)?;
    r.generation=next;
    for h in &ids {
        r.entries.get(h).ok_or(UNKNOWN)?.lock().map_err(|_|BAD_STAGE)?.game_group=Some(group);
    }
    let lanes=ids.iter().map(|h|r.entries.get(h).cloned().ok_or(UNKNOWN))
        .collect::<Result<Vec<_>,_>>()?;
    r.game_groups.insert(group,Arc::new(Mutex::new(WinGameGroup{
        adapter,handles:ids,lanes,generation,
        #[cfg(feature="winxdp_native_trial")]
        lane_identities,
        #[cfg(feature="winxdp_native_trial")]
        os_anchor:None,
        #[cfg(feature="winxdp_native_trial")]
        os_anchor_handle,
        epoch:scope.ok_or(INVALID)?,tick:0,role_server:server,
        started:std::time::Instant::now(),
        off_pending:(0..handles.len()).map(|_|None).collect(),
        #[cfg(feature="fec2_product_record")]
        fec_pending:(0..handles.len()).map(|_|None).collect(),
        #[cfg(feature="fec2_product_record")]
        staged:Vec::with_capacity(16),
        #[cfg(feature="fec2_product_record")]
        h3353_audit:std::env::var_os("WBD_H3342_GAME_AUDIT").as_deref()==Some(std::ffi::OsStr::new("1")),
        #[cfg(feature="fec2_product_record")]
        h3353_physical:[[0;4];2],
        #[cfg(feature="fec2_product_record")]
        pad_npf_records:0,pad_npf_bytes:0,
        #[cfg(feature="fec2_product_record")]
        source_capacity_turns:0,
        #[cfg(feature="fec2_product_record")]
        source_capacity_zero:0,
        #[cfg(feature="fec2_product_record")]
        source_refused:[0;4],
        #[cfg(feature="fec2_product_record")]
        adaptive_fec_strength:0,
        #[cfg(feature="fec2_product_record")]
        h3312_repair:None,
        #[cfg(feature="fec2_product_record")]
        h3314_rows:None,
        #[cfg(feature="fec2_product_record")]
        h3315_feedback:None,
        #[cfg(feature="fec2_product_record")]
        h3329_work:None,
    })));
    Ok(group)
}
fn stopped_group(r:&mut Registry,h:u64)->i32{
    let Some(group)=r.game_groups.get(&h)else{return UNKNOWN};
    let Ok(mut game)=group.lock()else{return BAD_STAGE};
    if game.lanes.iter().any(|lane|lane.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
        !e.device.is_some_and(|d|d.quiesced))){return STOP_INCOMPLETE}
    #[cfg(feature="winxdp_native_trial")]
    if game.os_anchor.as_ref().is_some_and(|a|a.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||!e.device.is_some_and(|d|d.quiesced))){
        return STOP_INCOMPLETE
    }
    if game.off_pending.iter().any(Option::is_some){return STOP_INCOMPLETE}
    #[cfg(feature="fec2_product_record")]
    if game.fec_pending.iter().any(Option::is_some){return STOP_INCOMPLETE}
    #[cfg(feature="fec2_product_record")]
    if !game.staged.is_empty(){return STOP_INCOMPLETE}
    // One-shot COLD owned-Stop readback of the ACTUAL original protected
    // Windows Game2/4 FEC owner, after every kernel batch was settled.
    // No steady-state logging, new timer, Go pump, wire field or FEC fork.
    // This proves whether the release-linked ISA-L really encoded eligible
    // source blocks; valid tiny/k1 blocks may still fall back to scalar.
    #[cfg(feature="fec2_product_record")]
    if let Some((tx,owner))=game.adapter.game_fec_counters(){
        eprintln!("H3289_WIN_GAME_SOURCE_STOP capacity_turns={} capacity_zero={} invalid_frame={} offer_capacity={} offer_invalid={} offer_other={} arena_refused={} owner_refused={} submit_refused={} source_not_ready={} parity_offered={} repair_copied={} expired={}",
            game.source_capacity_turns,game.source_capacity_zero,
            game.source_refused[0],game.source_refused[1],game.source_refused[2],game.source_refused[3],
            tx.source_arena_refused,tx.source_owner_refused,tx.source_submit_refused,
            owner.classes.iter().map(|c|c.source_not_ready).sum::<u64>(),
            tx.parity_offered,tx.parity_kernel_copied,tx.expired);
        let rx=game.adapter.game_fec_rx_counters().unwrap_or_default();
        eprintln!("M0_WINDOWS_GAME_M4_FEC_BACKEND_READBACK group={} selected={} native_linked={} tx_native_quanta={} tx_scalar_quanta={} rx_native_decodes={} rx_scalar_decodes={}",
            h,
            if std::env::var("WBD_GAME_FEC_BACKEND").ok().as_deref()==Some("scalar"){
                "scalar"
            }else{"prefer-native"},
            u8::from(cfg!(feature="native_fec_acceleration")),
            tx.tx_native_quanta,tx.tx_scalar_quanta,
            rx.rx_native_decodes,rx.rx_scalar_decodes);
    }
    #[cfg(feature="fec2_product_record")]
    eprintln!("WBD_PLAN029_GAME_PADDING_NPF_RECEIPT mode={} lanes={} copied_records={} copied_bytes={} source=original_Game_M4_authenticated_NPF_accepted",
        game.adapter.native_startup_padding_mode(),game.lanes.len(),
        game.pad_npf_records,game.pad_npf_bytes);
    if let Some(c)=game.adapter.game4_copy_schedule(){
        eprintln!("WBD_WINDOWS_GAME4_COPY_SCHEDULE mode={} planned={:?} sent={:?} abandoned={:?} deadline_expired={:?} capacity_evicted={:?} dispatch_pressure={:?} late_max_ns={:?}",
            game.adapter.game4_copy_schedule_mode(),c.scheduled,c.sent,c.abandoned,
            c.deadline_expired,c.capacity_evicted,c.dispatch_pressure,c.late_max_ns);
    }
    // Joined original Game owner has no remaining RX worker: one true
    // logical-generation total, not separate lane/presentation counts.
    let (_,evidence)=game.adapter.health_context();
    eprintln!("H3285_HEALTH_RX_STOP carrier=game generation={} received={} quality_received=0 retire_received=0 source=authenticated_unique_kind0",
        game.generation,evidence.windows_game_health_received());
    #[cfg(feature="fec2_product_record")]
    let repair_before_stop=game.h3312_repair.as_ref().and_then(|_|game.adapter.game_fec_counters().map(|(_,r)|(r.queued_jobs,r.outstanding_jobs)));
    // Retain H3316 cold class/row evidence on both Windows carriers.
    #[cfg(feature="fec2_product_record")]
    let fec_before=game.adapter.game_fec_counters().map(|(_,owner)|owner);
    #[cfg(feature="fec2_product_record")]
    let fec_rx=game.adapter.game_fec_rx_counters();
    // Sample terminal rows before Stop cancels still-live work.
    #[cfg(feature="fec2_product_record")]
    if let Some(s)=game.h3329_work.as_ref(){
        let (_,work,_)=unified_work_view(&game,true);
        let (terminal,missing)=work.terminal.unwrap_or_default();
        if let Some((tx,owner))=game.adapter.game_fec_counters(){
            let [min,max,final_cap,samples,cuts,probes,idle_probes]=s.adapt.work_stats();
            eprintln!("H3329_WIN_GAME_FEC_WORK_STOP enabled=1 lanes={} generation={} turns={} cap_min={} cap_max={} cap_final={} samples={} cuts={} probes={} idle_probes={} applied_min={} applied_max={} limited_turns={} no_debt_full_turns={} debt_free_borrows={} ready_peak={} live_peak={} uncredited_peak={} provisional_peak={} open_tail_turns={} tail_borrows={} granted_bulk={} used_bulk={} blocked_head_turns={} planned={} generated={} copied={} terminal_resolved={} terminal_missing={}",
                game.lanes.len(),game.generation,s.turns,min,max,final_cap,samples,cuts,probes,idle_probes,
                if s.applied_min==usize::MAX{0}else{s.applied_min},s.applied_max,s.limited_turns,s.no_debt_full_turns,s.debt_free_borrows,
                s.ready_peak,s.live_peak,s.uncredited_peak,s.provisional_peak,s.open_tail_turns,s.tail_borrows,
                s.granted_bulk,s.used_bulk,s.blocked_head_turns,owner.classes.iter().map(|c|c.r_planned).sum::<u64>(),
                tx.parity_generated,tx.parity_kernel_copied,terminal,missing);
        }
    }
    #[cfg(feature="fec2_product_record")]
    if game.h3353_audit&&game.adapter.has_game_fec(){
        let a=&game.h3353_physical;
        eprintln!("H3342_GAME_M4_STOP source_lane0={} source_lane1={} source_lane2={} source_lane3={} repair_lane0={} repair_lane1={} repair_lane2={} repair_lane3={}",
            a[0][0],a[0][1],a[0][2],a[0][3],a[1][0],a[1][1],a[1][2],a[1][3]);
    }
    game.adapter.stop();
    #[cfg(feature="fec2_product_record")]
    if let (Some(before),Some((tx,owner)))=(fec_before,game.adapter.game_fec_counters()){
        let role=if game.role_server{"server"}else{"client"};
        let rx=fec_rx.unwrap_or_default();
        for (class,st) in ["Small","Medium","Mtu"].into_iter().zip(owner.classes.iter()){
            eprintln!("H3316_WIN_GAME_FEC_CLASS_STOP role={} generation={} lanes={} class={} accepted={} source_not_ready={} closed={} full={} partial={} k_hist={:?} r_planned={} r_sent={} expired_jobs={} pressure_jobs={} pressure_sources={} unknown_capacity={} age_max_ns={}",
                role,game.generation,game.lanes.len(),class,st.accepted,st.source_not_ready,
                st.closed,st.full,st.partial,st.k_hist,st.r_planned,st.r_sent,st.expired_jobs,
                st.pressure_jobs,st.pressure_sources,st.unknown_capacity,st.age_max_ns);
        }
        eprintln!("H3316_WIN_GAME_FEC_ROWS_STOP role={} generation={} lanes={} planned={} generated={} offered={} copied={} sent={} source_offered={} expired_flights={} failed={} stop_open_bytes={} stop_queued_jobs={} stop_outstanding_jobs={} rx_source_candidate={} rx_recovered_candidate={} rx_invalid={} rx_conflict={} rx_capacity={} rx_codec={} rx_state={} rx_frame={} rx_late_complete_repair_skips={}",
            role,game.generation,game.lanes.len(),
            owner.classes.iter().map(|st|st.r_planned).sum::<u64>(),tx.parity_generated,
            tx.parity_offered,tx.parity_kernel_copied,owner.classes.iter().map(|st|st.r_sent).sum::<u64>(),
            tx.source_offered,tx.expired,tx.failed,before.open_bytes,before.queued_jobs,before.outstanding_jobs,
            rx.source_first_candidate,rx.recovered_candidate,rx.rx_invalid,rx.rx_conflict,rx.rx_capacity,
            rx.rx_codec,rx.rx_state,rx.rx_frame,rx.rx_late_complete_repair_skips);
    }
    #[cfg(feature="fec2_product_record")]
    if let (Some(debt),Some((queued,outstanding)))=(game.h3312_repair.as_ref(),repair_before_stop){
      if let Some((tx,owner))=game.adapter.game_fec_counters(){
        let c=&owner.classes;
        eprintln!("H3312_DIVERT_GAME_REPAIR_STOP lanes={} generation={} pause_enabled={} turns={} paused_turns={} pause_entries={} pause_exits={} max_queued={} max_busy={} pre_quanta={} pre_staged={} r_planned={} r_sent={} parity_offered={} parity_kernel_copied={} pressure_sources={} pressure_jobs={} queued_expired_jobs={} flight_expired={} queued_at_stop={} outstanding_at_stop={}",
            game.lanes.len(),game.generation,u8::from(debt.pause_enabled),debt.turns,debt.paused_turns,debt.entries,debt.exits,
            debt.max_queued,debt.max_busy,debt.pre_quanta,debt.pre_staged,
            c.iter().map(|v|v.r_planned).sum::<u64>(),c.iter().map(|v|v.r_sent).sum::<u64>(),
            tx.parity_offered,tx.parity_kernel_copied,c.iter().map(|v|v.pressure_sources).sum::<u64>(),
            c.iter().map(|v|v.pressure_jobs).sum::<u64>(),c.iter().map(|v|v.expired_jobs).sum::<u64>(),tx.expired,queued,outstanding);
      }
    }
    #[cfg(feature="fec2_product_record")]
    if let Some(s)=game.h3314_rows.as_ref(){
        if let Some((tx,owner))=game.adapter.game_fec_counters(){
            let c=&owner.classes;
            eprintln!("H3314_DIVERT_GAME_ROW_STOP enabled={} lanes={} generation={} turns={} full_rows={} peak_live_rows={} peak_queued_rows={} peak_active_rows={} peak_uncredited_rows={} peak_provisional_rows={} relay_limited_turns={} relay_zero_turns={} relay_granted_bytes={} source_limited_turns={} source_slots={} pre_quanta={} post_quanta={} existing_due_drains={} planned={} generated={} offered={} copied={} pressure_sources={} pressure_jobs={} expired_jobs={} flight_expired={}",
                u8::from(s.enabled),game.lanes.len(),game.generation,s.turns,s.full_rows,s.peak_live_rows,s.peak_queued_rows,s.peak_active_rows,s.peak_uncredited_rows,s.peak_provisional_rows,
                s.relay_limited_turns,s.relay_zero_turns,s.relay_granted_bytes,s.source_limited_turns,s.source_slots,s.pre_quanta,s.post_quanta,s.existing_due_drains,
                c.iter().map(|v|v.r_planned).sum::<u64>(),tx.parity_generated,tx.parity_offered,tx.parity_kernel_copied,
                c.iter().map(|v|v.pressure_sources).sum::<u64>(),c.iter().map(|v|v.pressure_jobs).sum::<u64>(),c.iter().map(|v|v.expired_jobs).sum::<u64>(),tx.expired);
        }
    }
    #[cfg(feature="fec2_product_record")]
    if let Some(f)=game.h3315_feedback.as_ref(){
        let (_,_,source)=game.adapter.game_repair_feedback_counters();
        eprintln!("H3315_DIVERT_GAME_REPAIR_FEEDBACK_STOP enabled={} lanes={} generation={} windows={} active_windows={} bad_windows={} healthy_windows={} idle_windows={} invalid_windows={} resolved_rows={} copied_rows={} missing_rows={} activates={} reduces={} increases={} releases={} cap_min_bytes_sec={} cap_max_bytes_sec={} cap_end_bytes_sec={} granted_bytes={} used_bytes={} outstanding_at_stop={} source_bytes={}",
            u8::from(f.enabled),game.lanes.len(),game.generation,f.windows,f.active_windows,f.bad_windows,f.healthy_windows,f.idle_windows,f.invalid_windows,
            f.resolved_rows,f.copied_rows,f.missing_rows,f.activates,f.reduces,f.increases,f.releases,f.cap_min_bps,f.cap_max_bps,f.rate.unwrap_or(0),f.granted_bytes,f.used_bytes,f.outstanding,source);
    }
    for lane in &game.lanes{
        let Ok(mut e)=lane.lock()else{return STOP_INCOMPLETE};
        e.game_group=None;
    }
    #[cfg(feature="winxdp_native_trial")]
    if let Some(anchor)=game.os_anchor.take(){
        let Ok(mut e)=anchor.lock()else{return STOP_INCOMPLETE};e.game_group=None;
    }
    drop(game);
    r.game_groups.remove(&h);
    OK
}

#[cfg(feature="fec2_product_record")]
pub(super) fn enable_fec(r:&Registry,h:u64,profile:u8)->i32{
    if profile>6{return INVALID}
    let Some(group)=r.game_groups.get(&h)else{return UNKNOWN};
    let Ok(mut game)=group.lock()else{return BAD_STAGE};
    // The caller is the genuine protected original-Go Game group that
    // negotiated GameFec=profile+1 on EVERY distinct TLS lane. This native
    // interface never accepts an unjoined cold key, never sets OS Applied,
    // and reuses Linux's one shared GameFecTx/GameFecRx owner.
    if game.lanes.iter().any(|lane|lane.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||!e.feature7||
        !e.device.is_some_and(|dev|!dev.quiesced))){
        return BAD_STAGE
    }
    let server=game.role_server;
    match game.adapter.enable_game_fec(profile,server){
        // Set only after the actual authenticated FEC owner was installed.
        Ok(())=>{game.adaptive_fec_strength=super::native_runtime::rust_tcp::h3303_fec_strength(Some(profile));OK},
        Err(_)=>BAD_STAGE,
    }
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v4_game_fec_enable(
    group:u64,profile:u32,
)->i32{
    if profile>6{return INVALID}
    let Ok(r)=registry().lock()else{return BAD_STAGE};
    enable_fec(&r,group,profile as u8)
}

// Native Game2/4 owns the same protected group, not an alternate
// crypto/PN/retransmission implementation. Registry lookup happens once
// at attached worker startup, never on a packet.
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_group(
    h:u64,epoch:[u8;16],luid:u64,ifindex:u32,outer_mtu:u32,owners:&[u64],
)->Result<(Arc<Mutex<WinGameGroup>>,Vec<GoFlow>),i32>{
    let r=registry().lock().map_err(|_|BAD_STAGE)?;
    let g=r.game_groups.get(&h).cloned().ok_or(UNKNOWN)?;
    let mut flows=Vec::with_capacity(owners.len());
    {
        let group=g.lock().map_err(|_|BAD_STAGE)?;
        if group.role_server||group.epoch!=epoch||group.handles!=owners{return Err(INVALID)}
        for lane in &group.lanes{
            let e=lane.lock().map_err(|_|BAD_STAGE)?;
            if !v3_ready(&e,epoch,luid,ifindex)||
                !e.feature7||e.game_group!=Some(h){return Err(BAD_STAGE)}
            if (e.path_mtu_is_outer && u32::from(e.path_mtu)!=outer_mtu)||
                (e.flow.is_ipv6() && e.game_budget.is_none())||
                flows.first().is_some_and(|first|!carrier::same_path(first,&e.flow)){
                return Err(INVALID)
            }
            flows.push(e.flow);
        }
    }
    Ok((g,flows))
}
// Candidate entry is prepared on the cold path, then moved to the existing
// native workers. The group mutex is taken only at original record/command
// boundaries; no additional hot-path registry lookup.
#[cfg(all(feature="winxdp_native_trial",feature="fec2_product_record"))]
pub(super) struct PreparedWinGameLane{
    group:u64,index:usize,old_handle:u64,new_handle:u64,
    next:Arc<Mutex<Entry>>,identity:crate::cold_v4::ColdIdentity,
    pub(super) flow:GoFlow,
    pub(super) crypto:crate::v4_game_lane::WindowsGameLaneCandidate,
}
#[cfg(all(feature="winxdp_native_trial",feature="fec2_product_record"))]
impl PreparedWinGameLane{
    pub(super) fn index(&self)->usize{self.index}
    pub(super) fn new_handle(&self)->u64{self.new_handle}
    pub(super) fn slot(&self)->usize{self.crypto.slot()}
}
/// DATA already opened by a candidate/retiring physical tuple still uses
/// the same logical GameRx and FEC reservations and exact Wintun result.
#[cfg(all(feature="winxdp_native_trial",feature="fec2_product_record"))]
pub(super) fn prepare_opened_native_lane(game:&mut WinGameGroup,h:u64,
    slot:usize,id:wbd_types::LogicalPacketId,payload:&[u8],
)->Result<(Vec<Vec<u8>>,bool),i32>{
    if slot>=game.handles.len()||!game_m4_members_active(game,h)||
        game.off_pending[slot].is_some()||game.fec_pending[slot].is_some(){
        return Err(BAD_STAGE)
    }
    let key=LaneKey{tunnel:TunnelKey{slot:14,generation:game.generation},
        slot:slot as u32+1,generation:game.generation};
    let handle=game.adapter.receiver_handle();
    let mut rx=handle.lock().map_err(|_|BAD_STAGE)?;
    if game.adapter.has_game_fec(){
        let now=MonoNs(game.started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        let batch=rx.prepare_opened_fec_batch(key,id,payload,now).map_err(|_|INVALID)?;
        let Some(batch)=batch else{return Ok((Vec::new(),false))};
        if batch.frames().len()>16||batch.frames().iter().any(|f|f.len()<20||f.len()>2048){return Err(INVALID)}
        let frames=batch.frames().to_vec();
        game.fec_pending[slot]=Some(batch);Ok((frames,true))
    }else{
        let Some(mut row)=rx.prepare_opened_receive(key,id,payload).map_err(|_|INVALID)?
            else{return Ok((Vec::new(),false))};
        let frame=row.payload().to_vec();
        game.off_pending[slot]=Some(row);Ok((vec![frame],true))
    }
}
#[cfg(all(feature="winxdp_native_trial",feature="fec2_product_record"))]
pub(super) fn prepare_native_lane_candidate(
    r:&Registry,h:u64,lane:u32,old_handle:u64,new_handle:u64,
)->Result<PreparedWinGameLane,i32>{
    let g=r.game_groups.get(&h).ok_or(UNKNOWN)?.clone();
    let game=g.lock().map_err(|_|BAD_STAGE)?;
    if !matches!(game.handles.len(),2|4)||game.role_server||lane==0||lane as usize>game.handles.len()||
        game.handles.contains(&new_handle)||new_handle==game.os_anchor_handle{
        return Err(INVALID)
    }
    let index=game.lane_identities.iter().position(|x|u32::from(x.go_lane_id)==lane)
        .ok_or(INVALID)?;
    if game.handles[index]!=old_handle{return Err(INVALID)}
    let old=game.lanes[index].lock().map_err(|_|BAD_STAGE)?;
    let next=r.entries.get(&new_handle).cloned().ok_or(UNKNOWN)?;
    let mut e=next.lock().map_err(|_|BAD_STAGE)?;
    let before=game.lane_identities[index];
    let after=e.game_cold.as_ref().ok_or(BAD_STAGE)?.identity();
    if e.phase!=PH_ACTIVE||e.role_server||!e.feature7||e.game_group.is_some()||
        e.authenticated_epoch!=game.epoch||
        old.phase!=PH_ACTIVE||old.game_group!=Some(h)||
        old.path_mtu==0||old.path_mtu!=e.path_mtu||
        old.path_mtu_is_outer!=e.path_mtu_is_outer||old.game_budget!=e.game_budget||
        !carrier::same_path(&old.flow,&e.flow)||e.flow.client_port==0||
        e.flow.client_port==old.flow.client_port||
        e.peer_mss<old.peer_mss||e.record_wire_limit!=old.record_wire_limit||
        !old.device.zip(e.device).is_some_and(|(a,b)|
            !a.quiesced&&!b.quiesced&&a.luid==b.luid&&a.ifindex==b.ifindex)||
        before.server!=after.server||before.go_lane_id!=after.go_lane_id||
        before.tunnel_id!=after.tunnel_id||before.logical_epoch!=after.logical_epoch||
        before.principal_hash!=after.principal_hash||before.cipher!=after.cipher||
        before.client_limit!=after.client_limit||before.server_limit!=after.server_limit||
        game.lane_identities.iter().any(|x|x.incarnation==after.incarnation){
        return Err(INVALID)
    }
    let cold=e.game_cold.take().ok_or(BAD_STAGE)?;
    let crypto=game.adapter.prepare_windows_lane_candidate(cold,false).map_err(|_|INVALID)?;
    if crypto.slot()!=lane as usize-1{return Err(INVALID)}
    let flow=e.flow;
    drop(e);drop(old);
    Ok(PreparedWinGameLane{group:h,index,old_handle,new_handle,next,identity:after,flow,crypto})
}
#[cfg(all(feature="winxdp_native_trial",feature="fec2_product_record"))]
pub(super) struct RetiredWinGameLane{
    pub(super) handle:u64,
    pub(super) keep_os_anchor:bool,
    pub(super) opener:crate::v4_game_lane::GameLaneOpener,
}
/// Commit after native selected-lane proof and at settled TX/RX boundaries.
/// Old entry is no longer a data member. The first original OS proof
/// stays pinned until product Stop, independently of the new slot1.
#[cfg(all(feature="winxdp_native_trial",feature="fec2_product_record"))]
pub(super) fn commit_native_lane_candidate(
    game:&mut WinGameGroup,h:u64,c:PreparedWinGameLane,
)->Result<RetiredWinGameLane,i32>{
    let i=c.index;
    if c.group!=h||game.handles.get(i)!=Some(&c.old_handle)||!c.crypto.ready()||
        !game.staged.is_empty()||game.off_pending[i].is_some()||
        game.fec_pending[i].is_some(){return Err(BAD_STAGE)}
    let old=game.lanes[i].clone();
    let mut prior=old.lock().map_err(|_|BAD_STAGE)?;
    let mut next=c.next.lock().map_err(|_|BAD_STAGE)?;
    if prior.phase!=PH_ACTIVE||prior.game_group!=Some(h)||
        next.phase!=PH_ACTIVE||next.game_group.is_some()||
        !prior.device.zip(next.device).is_some_and(|(a,b)|
            !a.quiesced&&!b.quiesced&&a.luid==b.luid&&a.ifindex==b.ifindex){
        return Err(BAD_STAGE)
    }
    let keep=c.old_handle==game.os_anchor_handle;
    if keep&&game.os_anchor.is_some(){return Err(BAD_STAGE)}
    let opener=game.adapter.commit_windows_lane_candidate(c.crypto).map_err(|_|BAD_STAGE)?;
    next.game_group=Some(h);
    if !keep{prior.game_group=None;}
    drop(next);drop(prior);
    if keep{game.os_anchor=Some(old);}
    game.lanes[i]=c.next;game.handles[i]=c.new_handle;game.lane_identities[i]=c.identity;
    Ok(RetiredWinGameLane{handle:c.old_handle,keep_os_anchor:keep,opener})
}
#[cfg(feature="fec2_product_record")]
pub(super) fn offer_records_native(
    group:&mut WinGameGroup,h:u64,ipv4:&[u8],
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    let capacity=group.handles.len();
    offer_group(group,h,ipv4,capacity)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_offer_batch(
    group:&mut WinGameGroup,h:u64,frames:&[&[u8]],credit:usize,ids:&mut [Option<u64>],
)->Result<(Vec<WbdWindowsGameRecordV4>,usize),i32>{
    let cap=game_effective_payload_mtu(group,h)?;
    if !group.staged.is_empty(){return Err(BAD_STAGE)}
    let mut accepted=0usize;
    for (&payload,id_slot) in frames.iter().zip(ids.iter_mut()){
        if payload.len()<20||payload.len()>cap||payload[0]>>4!=4||payload[0]&15<5{
            group.source_refused[0]+=1;continue
        }
        group.tick=group.tick.checked_add(1).ok_or(FULL)?;
        let now=game_monotonic_now(group);
        match group.adapter.offer(payload,now){
            Ok(id)=>{accepted+=1;*id_slot=Some(id.0);}
            Err(crate::v4_game_lane::Error::Capacity|crate::v4_game_lane::Error::Game(
                crate::runtime::game_shared::GameError::Capacity|crate::runtime::game_shared::GameError::ByteBudget|
                crate::runtime::game_shared::GameError::NoLane))=>group.source_refused[1]+=1,
            Err(crate::v4_game_lane::Error::Invalid)=>group.source_refused[2]+=1,
            Err(_)=>group.source_refused[3]+=1,
        }
    }
    let now=game_monotonic_now(group);
    let mut out=Vec::with_capacity(32);
    let mut pads=Vec::with_capacity(32);
    let audit=group.h3353_audit&&group.adapter.has_game_fec();
    let _=group.adapter.stage_for_windows_native_with_credit_and_kind(MonoNs(now.0.saturating_add(1)),credit,audit,|lane,id,pn,wire,pad,kind|{
        if let Some(record)=game_record(lane,id,pn,wire){
            out.push(record);pads.push((pad as u16,kind));true
        }else{false}
    });
    group.staged.extend(out.iter().zip(pads).map(|(r,(pad,kind))|WinGameStagedRecord{
        lane:r.lane,id:r.logical_id,pn:r.pn,pad,kind,
    }));
    Ok((out,accepted))
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_due(
    group:&mut WinGameGroup,h:u64,capacity:usize,
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    game_fec_poll_group(group,h,capacity)
}
/// Additional WinDivert-only quantum: an actual FEC work deadline, never
/// the separate Game4 stagger deadline. Called with the same group lock
/// as the first due turn and only after the prior M4 result is settled.
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_fec_due_ready(
    group:&mut WinGameGroup,h:u64,capacity:usize,
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    Ok(native_game_fec_due_counted(group,h,capacity)?.unwrap_or_default())
}
#[cfg(feature="fec2_product_record")]
fn native_game_fec_due_counted(
    group:&mut WinGameGroup,h:u64,capacity:usize,
)->Result<Option<Vec<WbdWindowsGameRecordV4>>,i32>{
    if capacity==0||capacity>32{return Err(INVALID)}
    if !group.staged.is_empty(){return Ok(None)}
    let now=game_monotonic_now(group);
    if !group.adapter.game_fec_next_due_ns(now).is_some_and(|due|due<=now.0){
        return Ok(None)
    }
    // Revalidate the original lane scope and refresh clock inside poll.
    game_fec_poll_group_inner(group,h,capacity,true).map(Some)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_fec_due_pre(
    group:&mut WinGameGroup,h:u64,capacity:usize,paused_first:bool,
)->Result<Option<Vec<WbdWindowsGameRecordV4>>,i32>{
    // A real debt pause can include active repair rows waiting for their
    // first native copy. The first pre-turn may therefore use the existing
    // ordinary due path if an actual queued Game copy is already due.
    // Subsequent pre-turns must have genuine FEC math-ready work.
    let rows=if paused_first&&group.staged.is_empty()&&
        group.adapter.game4_next_due_ns().is_some_and(|due|due<=game_monotonic_now(group).0){
        game_fec_poll_group(group,h,capacity).map(Some)?
    }else{native_game_fec_due_counted(group,h,capacity)?};
    if let (Some(rows),Some(debt))=(rows.as_ref(),group.h3312_repair.as_mut()){
        debt.pre_quanta+=1;debt.pre_staged+=rows.len() as u64;
    }
    Ok(rows)
}
// H3314-only continuation. A real uncredited repair row can have a
// due physical copy without any next FEC math deadline. Drain that work
// through the original M4 path; do not infer generated rows from staging.
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_row_due(group:&mut WinGameGroup,h:u64,capacity:usize,ordinary:bool,pre:bool)
    ->Result<Option<Vec<WbdWindowsGameRecordV4>>,i32>{
    if !group.staged.is_empty(){return Ok(None)}
    let mut existing=false;
    let rows=if ordinary{
        game_fec_poll_group(group,h,capacity).map(Some)?
    }else{
        let ready=native_game_fec_due_counted(group,h,capacity)?;
        if ready.is_none()&&group.adapter.game_fec_repair_rows().uncredited>0&&
            group.adapter.game4_next_due_ns().is_some_and(|due|due<=game_monotonic_now(group).0){
            existing=true;
            game_fec_poll_group(group,h,capacity).map(Some)?
        }else{ready}
    };
    if rows.is_some(){
        let r=group.adapter.game_fec_repair_rows();
        if let Some(s)=group.h3314_rows.as_mut(){
            s.peak(r); // after generate/stage, before the actual M4 settlement
            if pre{s.pre_quanta+=1}else{s.post_quanta+=1}
            s.existing_due_drains+=u64::from(existing);
        }
    }
    Ok(rows)
}
// Reuse the exact original Game4 stagger and GameFec partial-close clocks.
// These monotonic deadlines share the same group.started epoch as native_due;
// the worker must not substitute a perpetual 10ms idle poll.
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_wait_deadline(group:&WinGameGroup)->(u64,Option<u64>){
    let now=game_monotonic_now(group);
    let next=group.adapter.game4_next_due_ns().into_iter()
        .chain(group.adapter.game_fec_next_due_ns(now))
        .min();
    (now.0,next)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_rx_idle_due(group:&WinGameGroup)->Result<Option<u64>,i32>{
    if !group.adapter.has_game_fec(){return Ok(None)}
    let handle=group.adapter.receiver_handle();
    let mut rx=handle.lock().map_err(|_|BAD_STAGE)?;
    // Same clock as receive_fec_group: group.started, not a new epoch.
    let now=MonoNs(group.started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
    Ok(rx.maintain_fec_idle(now).map(|due|due.0))
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_source_cap(group:&mut WinGameGroup,baseline:usize)->usize{
    let graded=group.adapter.game_fec_source_cap(baseline);
    let available=group.adapter.windows_game_fec_source_credit(graded);
    if available<graded{
        group.source_capacity_turns+=1;
        if available==0{group.source_capacity_zero+=1;}
    }
    available
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_source_credit(group:&mut WinGameGroup)->usize{
    group.adapter.windows_game_fec_source_credit(1)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_has_fec(group:&WinGameGroup)->bool{
    group.adapter.has_game_fec()
}
#[cfg(feature="fec2_product_record")]
pub(super) fn native_game_adaptive_strength(group:&WinGameGroup)->u8{group.adaptive_fec_strength}
// Same default as Linux; configure the original owner before workers start.
pub(super) fn native_game_configure_copy_schedule(group:&mut WinGameGroup,winxdp_native:bool)->Result<(),i32>{
    if group.lanes.len()==4 {
        group.adapter.configure_game4_stagger_mode_with_backend(2,winxdp_native).map_err(|_|INVALID)?;
    }
    Ok(())
}
#[cfg(all(feature="fec2_product_record",target_os="windows"))]
pub(super) fn native_game_set_padding(group:&mut WinGameGroup,
    mode:crate::v4_client_startup_padding::StartupMode,
    epoch:[u8;16],group_id:u64,outer_mtu:usize,flow:&GoFlow)->Result<(),i32>{
    let cap=game_record_wire_cap(group,group_id)?.min(
        outer_mtu.saturating_sub(carrier::record_offset(flow)-carrier::L2));
    group.adapter.set_native_startup_padding_wire(mode,epoch,cap);
    Ok(())
}
#[cfg(all(feature="fec2_product_record",target_os="windows"))]
pub(super) fn native_game_padding_mode(group:&WinGameGroup)->&'static str{
    group.adapter.native_startup_padding_mode()
}
pub(super) fn offer_records(
    r:&Registry,h:u64,payload:&[u8],max:usize,
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    let group=r.game_groups.get(&h).ok_or(UNKNOWN)?;
    let mut game=group.lock().map_err(|_|BAD_STAGE)?;
    offer_group(&mut game,h,payload,max)
}
fn game_monotonic_now(game:&WinGameGroup)->MonoNs{
    MonoNs(game.started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64)
}
fn game_record(lane:LaneKey,id:wbd_types::LogicalPacketId,
    pn:u64,wire:&[u8])->Option<WbdWindowsGameRecordV4>{
    if wire.len()>1536{return None}
    let mut record=WbdWindowsGameRecordV4{
        lane:lane.slot,length:wire.len() as u32,pn,
        logical_id:id.0,wire:[0;1536]
    };
    record.wire[..wire.len()].copy_from_slice(wire);
    Some(record)
}
// Protected original TLS MSS + actual owned Wintun's effective MTU are
// the only source of the public Game packet budget, not an arbitrary 1200B
// temporary test fixture. Both native output and TCP MSS remain capped.
pub(super) fn game_effective_payload_mtu(game:&WinGameGroup,h:u64)->Result<usize,i32>{
    let fec=if game.adapter.has_game_fec(){FecReservation::V3Fec2Fixed}
        else{FecReservation::FixedOff};
    // Same Rust budget used at cold bind; never deduct IP/TCP twice
    // or forget Game's typed FEC byte when parity is due.
    FrameBudget::single_business_from_record(game_record_wire_cap(game,h)?,fec,true)
        .ok().filter(|n|*n>=20).ok_or(INVALID)
}
fn game_record_wire_cap(game:&WinGameGroup,h:u64)->Result<usize,i32>{
    let mut cap=(game.adapter.inner_mtu()+FIXED_WIRE_OVERHEAD+
        wbd_codec::path_budget::GAME_OVERHEAD).min(1536);
    for lane in &game.lanes{
        let e=lane.lock().map_err(|_|BAD_STAGE)?;
        if e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
            !e.device.is_some_and(|d|!d.quiesced)||e.path_mtu==0||
            e.game_budget.is_some_and(|fec|fec!=game.adapter.has_game_fec()){
            return Err(BAD_STAGE)
        }
        // V5 precomputed this immutable bound from the actual physical
        // path, raw peer MSS, TLS limit and planned Wintun geometry.
        // Older V4 callers still need the existing path conversion.
        cap=cap.min(if e.game_budget.is_some(){e.record_wire_limit}
            else{normal_off_windows_budget(&e)?.record_wire_mtu});
    }
    Ok(cap)
}
fn offer_group(
    game:&mut WinGameGroup,h:u64,payload:&[u8],max:usize,
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    let cap=game_effective_payload_mtu(game,h)?;
    if payload.len()<20||payload.len()>cap||payload[0]>>4!=4||
        payload[0]&15<5||max<2||max>4||max<game.handles.len(){
        return Err(INVALID)
    }
    if game.lanes.iter().any(|lane|lane.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
        !e.device.is_some_and(|d|!d.quiesced))){return Err(BAD_STAGE)}
    let fec=game.adapter.has_game_fec();
    #[cfg(feature="fec2_product_record")]
    // A previous real-NPF completion receipt must settle staged copies for
    // both Game/off and Game+FEC, never count a Go-array copy as M4 copied.
    if !game.staged.is_empty(){return Err(BAD_STAGE)}
    // Game4's shared Linux stagger and GameFec both use real monotonic
    // deadlines. Synthetic +2ns per Wintun packet makes valid delayed
    // replicas eternally non-due on a quiet Windows original worker.
    game.tick=game.tick.checked_add(1).ok_or(FULL)?;
    let now=game_monotonic_now(game);
    game.adapter.offer(payload,now).map_err(|_|INVALID)?;
    let mut out=Vec::with_capacity(game.handles.len());
    #[cfg(feature="fec2_product_record")]
    let mut pads=Vec::with_capacity(game.handles.len());
    #[cfg(feature="fec2_product_record")]
    let audit=game.h3353_audit&&fec;
    #[cfg(feature="fec2_product_record")]
    let sent=game.adapter.stage_for_windows_native_with_credit_and_kind(
        MonoNs(now.0.saturating_add(1)),32,audit,|lane,id,pn,wire,pad,kind|{
            if let Some(record)=game_record(lane,id,pn,wire){
                out.push(record);pads.push((pad as u16,kind));true
            }else{false}
        });
    #[cfg(not(feature="fec2_product_record"))]
    let sent=game.adapter.drain(MonoNs(now.0.saturating_add(1)),
        |lane,id,pn,wire|{
            if let Some(record)=game_record(lane,id,pn,wire){
                out.push(record);true
            }else{false}
        });
    // Linux Game4 may stage only its immediate replicas. Remaining
    // independently encrypted lanes are due in a later native poll;
    // requiring all lanes here creates a false group-level HOL failure.
    if sent>game.handles.len()||out.len()!=sent{return Err(BAD_STAGE)}
    #[cfg(feature="fec2_product_record")]
    game.staged.extend(out.iter().zip(pads).map(|(r,(pad,kind))|WinGameStagedRecord{
        lane:r.lane,id:r.logical_id,pn:r.pn,pad,kind,
    }));
    Ok(out)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn game_fec_poll_group(
    game:&mut WinGameGroup,h:u64,capacity:usize,
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    game_fec_poll_group_inner(game,h,capacity,false)
}
#[cfg(feature="fec2_product_record")]
fn game_fec_poll_group_inner(
    game:&mut WinGameGroup,h:u64,capacity:usize,fec_ready_only:bool,
)->Result<Vec<WbdWindowsGameRecordV4>,i32>{
    if capacity==0||capacity>32{
        return Err(INVALID)
    }
    if game.lanes.iter().any(|lane|lane.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
        !e.device.is_some_and(|d|!d.quiesced))){return Err(BAD_STAGE)}
    // Don't consider a staged copy a completed native send. The real
    // driver must finish all previous lane tickets first.
    if !game.staged.is_empty(){return Ok(Vec::new())}
    let now=game_monotonic_now(game);
    if game.adapter.has_game_fec(){
        let generated=game.adapter.poll_game_fec(now).map_err(|_|BAD_STAGE)?;
        // A ready deadline may only expire/settle old work by the time we
        // get the lane locks. Do not consume stagger-only copies on an
        // additional FEC quantum with no newly generated repair rows.
        if fec_ready_only&&generated==0{return Ok(Vec::new())}
    }else if fec_ready_only{return Ok(Vec::new())}
    let mut out=Vec::with_capacity(capacity);
    let mut pads=Vec::with_capacity(capacity);
    let audit=game.h3353_audit&&game.adapter.has_game_fec();
    let _=game.adapter.stage_for_windows_native_with_credit_and_kind(
        MonoNs(now.0.saturating_add(1)),capacity,audit,|lane,id,pn,wire,pad,kind|{
            if let Some(record)=game_record(lane,id,pn,wire){
                out.push(record);pads.push((pad as u16,kind));true
            }else{false}
        });
    game.staged.extend(out.iter().zip(pads).map(|(r,(pad,kind))|WinGameStagedRecord{
        lane:r.lane,id:r.logical_id,pn:r.pn,pad,kind,
    }));
    Ok(out)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn game_m4_result_group(game:&mut WinGameGroup,h:u64,lane:u32,
    logical_id:u64,pn:u64,sent:bool)->i32{
    if !game_m4_members_active(game,h){return BAD_STAGE}
    game_m4_settle_row(game,lane,logical_id,pn,sent)
}
#[cfg(feature="fec2_product_record")]
fn game_m4_members_active(game:&WinGameGroup,h:u64)->bool{
    game.lanes.iter().all(|member|member.lock().ok().is_some_and(|e|
        e.game_group==Some(h)&&e.phase==PH_ACTIVE&&
        e.device.is_some_and(|d|!d.quiesced)))
}
// Same original staged-record removal, source/repair attribution and
// last-row settlement; caller owns the same group mutex.
#[cfg(feature="fec2_product_record")]
fn game_m4_settle_row(game:&mut WinGameGroup,lane:u32,
    logical_id:u64,pn:u64,sent:bool)->i32{
    let Some(pos)=game.staged.iter().position(|r|
        r.lane==lane&&r.id==logical_id&&r.pn==pn)else{return BAD_STAGE};
    let staged=game.staged.swap_remove(pos);
    if sent && staged.pad>0{
        game.pad_npf_records=game.pad_npf_records.saturating_add(1);
        game.pad_npf_bytes=game.pad_npf_bytes.saturating_add(u64::from(staged.pad));
    }
    if sent && game.adapter.has_game_fec() {
        // Staging is keyed by the original authenticated 1-based Game lane,
        // logical ID and PN. Only its unique positive M4 result reaches here.
        // The shared API also credits the ordinary base logical row once.
        let lane_index=staged.lane as usize-1;
        if game.h3353_audit&&matches!(staged.kind,1|2){
            game.h3353_physical[(staged.kind-1) as usize][lane_index]+=1;
        }
        game.adapter.note_h3342_native_m4_copy(
            wbd_types::LogicalPacketId(logical_id),lane_index);
    }
    if game.staged.is_empty()&&game.adapter.has_game_fec(){
        game.adapter.settle_windows_native_m4_batch();
    }
    OK
}
// Native XDP only: all rows were selected before the same driver publish.
// Validate membership once under the group lock, then settle the exact
// accepted prefix in original order, including every NotSent suffix row.
#[cfg(all(feature="fec2_product_record",feature="winxdp_native_trial"))]
pub(super) fn native_game_m4_result_batch(game:&mut WinGameGroup,h:u64,
    rows:&[Option<&WbdWindowsGameRecordV4>],copied:usize)->Result<(),(usize,i32)>{
    if !game_m4_members_active(game,h){return Err((0,BAD_STAGE))}
    for (i,row) in rows.iter().enumerate(){
        let row=row.ok_or((i,INVALID))?;
        let rc=game_m4_settle_row(game,row.lane,row.logical_id,row.pn,i<copied);
        if rc!=OK{return Err((i,rc))}
    }
    Ok(())
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_fec_parity_due(
    group:u64,out:*mut WbdWindowsGameRecordV4,
    capacity:u32,count:*mut u32,
)->i32{
    if out.is_null()||count.is_null()||capacity==0||capacity>16{
        return INVALID
    }
    let group_ref={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(g)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(g)
    };
    let Ok(mut g)=group_ref.lock()else{return BAD_STAGE};
    match game_fec_poll_group(&mut g,group,capacity as usize){
        Ok(rows)=>{
            for (i,r) in rows.iter().enumerate(){
                unsafe{out.add(i).write(*r)}
            }
            unsafe{count.write(rows.len() as u32)};
            OK
        },
        Err(err)=>err,
    }
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v4_game_m4_send_result(
    group:u64,lane:u32,logical_id:u64,pn:u64,sent:u32,
)->i32{
    if sent>1{return INVALID}
    let group_ref={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(g)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(g)
    };
    let Ok(mut g)=group_ref.lock()else{return BAD_STAGE};
    game_m4_result_group(&mut g,group,lane,logical_id,pn,sent==1)
}
pub(super) fn receive_record(
    r:&Registry,h:u64,lane:u32,wire:&[u8],
)->Result<Option<Vec<u8>>,i32>{
    let group=r.game_groups.get(&h).ok_or(UNKNOWN)?;
    let mut game=group.lock().map_err(|_|BAD_STAGE)?;
    receive_group(&mut game,h,lane,wire)
}
pub(super) fn receive_group(
    game:&mut WinGameGroup,h:u64,lane:u32,wire:&[u8],
)->Result<Option<Vec<u8>>,i32>{
    if wire.len()<32||wire.len()>1536||
       lane==0||usize::try_from(lane).ok().is_none_or(|v|v>game.handles.len()){
       return Err(INVALID)
    }
    if game.lanes.iter().any(|member|member.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
        !e.device.is_some_and(|d|!d.quiesced))){return Err(BAD_STAGE)}
    let key=LaneKey{
        tunnel:TunnelKey{slot:14,generation:game.generation},
        slot:lane,generation:game.generation,
    };
    game.adapter.receive(key,wire.to_vec()).map_err(|_|INVALID)
}

// Native Game/off only. The legacy ABI receive_group() is an in-memory
// delivery contract for its original caller and is NEVER used by native M4.
// Keep an exact pending slab until Wintun confirms a real copy, just as
// Linux GameKernelOwner does; a failed write must not poison the shared
// logical-first delivery window and sibling lane copy opportunity.
pub(super) fn prepare_off_group(
    game:&mut WinGameGroup,h:u64,lane:u32,wire:&[u8],
)->Result<(Option<Vec<u8>>,bool),i32>{
    if wire.len()<32||wire.len()>1536||game.adapter.has_game_fec(){
        return Err(INVALID)
    }
    let idx=usize::try_from(lane).ok().and_then(|v|v.checked_sub(1))
        .filter(|&v|v<game.handles.len()).ok_or(INVALID)?;
    if game.off_pending[idx].is_some(){return Err(BAD_STAGE)}
    if game.lanes.iter().any(|member|member.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
        !e.device.is_some_and(|d|!d.quiesced))){return Err(BAD_STAGE)}
    let key=LaneKey{tunnel:TunnelKey{slot:14,generation:game.generation},
        slot:lane,generation:game.generation};
    let handle=game.adapter.receiver_handle();
    let mut rx=handle.lock().map_err(|_|BAD_STAGE)?;
    let mut encrypted=wire.to_vec();
    let Some(mut prepared)=rx.prepare_receive(key,&mut encrypted)
        .map_err(|_|INVALID)? else{return Ok((None,false))};
    let payload=prepared.payload().to_vec();
    drop(rx);
    game.off_pending[idx]=Some(prepared);
    Ok((Some(payload),true))
}
pub(super) fn finish_off_group(
    game:&mut WinGameGroup,lane:u32,kernel_written:bool,
)->i32{
    let Some(idx)=usize::try_from(lane).ok().and_then(|v|v.checked_sub(1))
        .filter(|&v|v<game.off_pending.len())else{return INVALID};
    let Some(prepared)=game.off_pending[idx].take()else{return BAD_STAGE};
    let handle=game.adapter.receiver_handle();
    let Ok(mut rx)=handle.lock()else{return BAD_STAGE};
    if rx.finish_receive(prepared,kernel_written).is_err(){return BAD_STAGE}
    OK
}
#[cfg(feature="fec2_product_record")]
pub(super) fn receive_fec_group(
    game:&mut WinGameGroup,h:u64,lane:u32,wire:&[u8],
)->Result<(Vec<Vec<u8>>,bool),i32>{
    if !game.adapter.has_game_fec()||wire.len()<32||wire.len()>1536{
        return Err(BAD_STAGE)
    }
    let idx=usize::try_from(lane).ok().and_then(|v|v.checked_sub(1))
        .filter(|&v|v<game.handles.len()).ok_or(INVALID)?;
    if game.fec_pending[idx].is_some(){return Err(BAD_STAGE)}
    if game.lanes.iter().any(|member|member.lock().ok().is_none_or(|e|
        e.game_group!=Some(h)||e.phase!=PH_ACTIVE||
        !e.device.is_some_and(|d|!d.quiesced))){return Err(BAD_STAGE)}
    let key=LaneKey{tunnel:TunnelKey{slot:14,generation:game.generation},
        slot:lane,generation:game.generation};
    let handle=game.adapter.receiver_handle();
    let mut rx=handle.lock().map_err(|_|BAD_STAGE)?;
    let mut encrypted=wire.to_vec();
    let now=MonoNs(game.started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
    let batch=rx.prepare_fec_batch(key,&mut encrypted,now)
        .map_err(|_|INVALID)?;
    drop(rx);
    let Some(batch)=batch else{return Ok((Vec::new(),false))};
    if batch.frames().len()>16||batch.frames().iter().any(|f|
        f.len()<20||f.len()>2048){return Err(INVALID)}
    let frames=batch.frames().to_vec();
    game.fec_pending[idx]=Some(batch);
    Ok((frames,true))
}
#[cfg(feature="fec2_product_record")]
fn valid_fec_kernel_prefix(copied:u32,total:usize)->Result<bool,i32>{
    if copied as usize>total{return Err(INVALID)}
    Ok(copied as usize==total)
}
#[cfg(feature="fec2_product_record")]
pub(super) fn finish_fec_group(
    game:&mut WinGameGroup,lane:u32,copied_prefix:u32,
)->i32{
    let Some(idx)=usize::try_from(lane).ok().and_then(|v|v.checked_sub(1))
        .filter(|&v|v<game.fec_pending.len())else{return INVALID};
    // The real kernel writer reports the exact successful prefix. Invalid
    // claims cannot consume pending state. Partial prefixes never falsely
    // commit the entire logical Game FEC batch.
    let Some(prepared)=game.fec_pending[idx].as_ref()else{return BAD_STAGE};
    let all_copied=match valid_fec_kernel_prefix(copied_prefix,prepared.frames().len()){
        Ok(ok)=>ok,Err(code)=>return code,
    };
    let Some(batch)=game.fec_pending[idx].take()else{return BAD_STAGE};
    let handle=game.adapter.receiver_handle();
    let Ok(mut rx)=handle.lock()else{return BAD_STAGE};
    if rx.finish_fec_batch(batch,all_copied).is_err(){return BAD_STAGE}
    OK
}
#[cfg(feature="fec2_product_record")]
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsGameFecFrame{
    pub length:u32,pub bytes:[u8;2048],
}
#[cfg(feature="fec2_product_record")]
#[repr(C)]
pub struct WbdWindowsGameFecBatch{
    pub count:u32,pub pending:u32,
    pub frames:[WbdWindowsGameFecFrame;16],
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_receive_fec(
    group:u64,lane:u32,wire:*const u8,len:usize,
    out:*mut WbdWindowsGameFecBatch,size:usize,
)->i32{
    if wire.is_null()||out.is_null()||
        len<32||len>1536||size!=std::mem::size_of::<WbdWindowsGameFecBatch>(){
        return INVALID
    }
    let bytes=unsafe{std::slice::from_raw_parts(wire,len)};
    let owned={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(owned)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(owned)
    };
    let Ok(mut game)=owned.lock()else{return BAD_STAGE};
    let Ok((frames,pending))=receive_fec_group(&mut game,group,lane,bytes)
        else{return INVALID};
    // Zero-filled batch; no uninitialized bytes or multiple logical-source
    // delivery hidden inside one frame. OS TUN writes happen AFTER return.
    let mut value=WbdWindowsGameFecBatch{
        count:frames.len() as u32,pending:u32::from(pending),
        frames:[WbdWindowsGameFecFrame{length:0,bytes:[0;2048]};16]
    };
    for (i,frame) in frames.iter().enumerate(){
        value.frames[i].length=frame.len() as u32;
        value.frames[i].bytes[..frame.len()].copy_from_slice(frame);
    }
    unsafe{out.write(value)};
    OK
}
#[cfg(feature="fec2_product_record")]
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v4_game_finish_fec(
    group:u64,lane:u32,copied_prefix:u32,
)->i32{
    if copied_prefix>16{return INVALID}
    let owned={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(owned)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(owned)
    };
    let Ok(mut game)=owned.lock()else{return BAD_STAGE};
    finish_fec_group(&mut game,lane,copied_prefix)
}

#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_join(
    handles:*const u64,count:usize,server:u32,out:*mut u64,
)->i32{
    if handles.is_null()||out.is_null()||!matches!(count,2|4)||server>1{
        return INVALID
    }
    let raw=unsafe{std::slice::from_raw_parts(handles,count)};
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    match join(&mut r,raw,server==1){
        Ok(group)=>{unsafe{out.write(group)};OK},
        Err(e)=>e,
    }
}
/// Readback after ALL original Go TLS lanes were joined and authenticated
/// Wintun/OS MTU was installed. Never infer a requested MTU as effective.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_effective_mtu(
    group:u64,out:*mut u32,
)->i32{
    if out.is_null(){return INVALID}
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(v)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(v)
    };
    let Ok(game)=lane.lock()else{return BAD_STAGE};
    match game_effective_payload_mtu(&game,group){
        Ok(n)=>{unsafe{out.write(n as u32)};OK},
        Err(e)=>e,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_stage(
    group:u64,ipv4:*const u8,len:usize,
    out:*mut WbdWindowsGameRecordV4,capacity:u32,count:*mut u32,
)->i32{
    if ipv4.is_null()||out.is_null()||count.is_null()||
        len<20||len>1536||capacity<2||capacity>4{return INVALID}
    let data=unsafe{std::slice::from_raw_parts(ipv4,len)};
    let owned={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(owned)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(owned)
    };
    let Ok(mut game)=owned.lock()else{return BAD_STAGE};
    match offer_group(&mut game,group,data,capacity as usize){
        Ok(records)=>{
            for (i,rec) in records.iter().enumerate(){
                unsafe{out.add(i).write(*rec)}
            }
            unsafe{count.write(records.len() as u32)}
            OK
        },
        Err(e)=>e,
    }
}
/// Original-Go cold/compat Game OFF bridge: stage authenticated logical
/// first without claiming kernel delivery. The Go caller must finish after
/// the actual Wintun copy, same as the Rust-native RX worker.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_prepare_off(
    group:u64,lane:u32,wire:*const u8,len:usize,
    out:*mut u8,capacity:usize,used:*mut usize,
)->i32{
    if wire.is_null()||out.is_null()||used.is_null()||
        len<32||len>1536||capacity<20||capacity>65535{return INVALID}
    let bytes=unsafe{std::slice::from_raw_parts(wire,len)};
    let owned={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(g)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(g)
    };
    let Ok(mut g)=owned.lock()else{return BAD_STAGE};
    match prepare_off_group(&mut g,group,lane,bytes){
        Ok((Some(plain),true)) if plain.len()<=capacity=>{
            unsafe{
                std::ptr::copy_nonoverlapping(plain.as_ptr(),out,plain.len());
                used.write(plain.len())
            }
            OK
        },
        Ok((Some(_),true))=>{
            // No pointer/PN leak or permanently staged logical delivery.
            let _=finish_off_group(&mut g,lane,false);
            FULL
        },
        Ok((None,false))=>{unsafe{used.write(0)};OK},
        _=>BAD_STAGE,
    }
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v4_game_finish_off(
    group:u64,lane:u32,copied:u32,
)->i32{
    if copied>1{return INVALID}
    let owned={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(g)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(g)
    };
    let Ok(mut g)=owned.lock()else{return BAD_STAGE};
    finish_off_group(&mut g,lane,copied==1)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_game_receive(
    group:u64,lane:u32,wire:*const u8,len:usize,
    out:*mut u8,capacity:usize,used:*mut usize,
)->i32{
    if wire.is_null()||out.is_null()||used.is_null()||
        len<32||len>1536||capacity<20||capacity>65535{return INVALID}
    let bytes=unsafe{std::slice::from_raw_parts(wire,len)};
    let owned={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(owned)=r.game_groups.get(&group)else{return UNKNOWN};
        Arc::clone(owned)
    };
    let Ok(mut game)=owned.lock()else{return BAD_STAGE};
    match receive_group(&mut game,group,lane,bytes){
        Ok(Some(plain)) if plain.len()<=capacity=>{
            unsafe{
                std::ptr::copy_nonoverlapping(plain.as_ptr(),out,plain.len());
                used.write(plain.len())
            }
            OK
        },
        Ok(None)=>{unsafe{used.write(0)};OK},
        _=>INVALID,
    }
}
#[no_mangle]
pub extern "C" fn wbd_m0_win_owner_v4_game_stop(group:u64)->i32{
    let Ok(mut r)=registry().lock()else{return BAD_STAGE};
    stopped_group(&mut r,group)
}

#[cfg(all(test,feature="fec2_product_record"))]
mod tests{
    use super::*;
    fn cold(server:bool,lane:u8)->[u8;COLD_V4_LEN]{
        let mut a=[0;COLD_V4_LEN];
        a[..4].copy_from_slice(b"WBCO");
        a[4..6].copy_from_slice(&1u16.to_be_bytes());
        a[6..8].copy_from_slice(&(COLD_V4_LEN as u16).to_be_bytes());
        a[8]=u8::from(server);a[9]=lane;a[10]=1;
        a[12..28].fill(1);a[28..44].fill(2);
        a[44..60].fill(lane+3);
        a[60..62].copy_from_slice(&1400u16.to_be_bytes());
        a[62..64].copy_from_slice(&1400u16.to_be_bytes());
        a[64..96].fill(4);
        a[96..172].fill(lane+5);
        a[172..].fill(lane+20);
        a
    }
    fn cmd()->[u8;HANDOFF_V1_LEN]{
        let mut a=[0;HANDOFF_V1_LEN];
        a[..4].copy_from_slice(b"WBGH");
        a[4..6].copy_from_slice(&2u16.to_be_bytes());
        a[6..8].copy_from_slice(&(HANDOFF_V1_LEN as u16).to_be_bytes());
        a[8..12].copy_from_slice(&[10,25,0,2]);
        a[12..16].copy_from_slice(&[10,25,0,1]);
        a[16..18].copy_from_slice(&41001u16.to_be_bytes());
        a[18..20].copy_from_slice(&443u16.to_be_bytes());
        a[20..24].copy_from_slice(&500u32.to_be_bytes());
        a[24..26].copy_from_slice(&1360u16.to_be_bytes());
        a[26]=1;
        a[27..29].copy_from_slice(&7u16.to_be_bytes());
        a
    }
    fn setup(r:&mut Registry,n:usize,server:bool)->Vec<u64>{
        let mut hs=Vec::new();
        for lane in 1..=n{
            let h=allocate(r,&cold(server,lane as u8),&cmd(),server)
                .expect("feature7 original TLS owner candidate");
            assert_eq!(commit(r,h,0,0,600),OK);
            assert_eq!(bind_wintun(r,h,[2;16],101+lane as u64,11+lane as u32),OK);
            // Actual original M4-owned Wintun/route readback is mandatory
            // before dynamic Game budget can be applied.
            assert!(set_path_mtu(r,h,[2;16],101+lane as u64,11+lane as u32,1400).is_ok());
            hs.push(h);
        }
        hs
    }
    #[cfg(feature="winxdp_native_trial")]
    #[test]
    fn windows_rotation_owner_slot1_retains_os_anchor_and_other_members(){
        let mut r=Registry{generation:980,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        for n in [2,4]{
        let hs=setup(&mut r,n,false);
        let h=join(&mut r,&hs,false).unwrap();
        let old_device=r.entries[&hs[0]].lock().unwrap().device.unwrap();
        let mut fresh=cold(false,1);
        fresh[44..60].fill(81);fresh[96..172].fill(90);fresh[172..].fill(91);
        let mut successor_cmd=cmd();successor_cmd[16..18].copy_from_slice(&41099u16.to_be_bytes());
        let next=allocate(&mut r,&fresh,&successor_cmd,false).unwrap();
        assert_eq!(commit(&mut r,next,0,0,800),OK);
        assert_eq!(bind_wintun(&mut r,next,[2;16],old_device.luid,old_device.ifindex),OK);
        set_path_mtu(&mut r,next,[2;16],old_device.luid,old_device.ifindex,1400).unwrap();
        assert!(prepare_native_lane_candidate(&r,h,2,hs[1],next).is_err());
        assert!(prepare_native_lane_candidate(&r,h,1,hs[1],next).is_err());
        let mut c=prepare_native_lane_candidate(&r,h,1,hs[0],next).unwrap();
        assert_eq!(c.index(),0);assert_eq!(c.new_handle(),next);assert_eq!(c.flow.client_port,41099);
        // Only synthetic test counterpart. Real runtime must obtain the
        // accepted driver receipt and peer wire from the candidate tuple.
        let mut peer_colds=(1..=n as u8).map(|i|UntrustedColdV4::parse(&cold(true,i)).unwrap()).collect::<Vec<_>>();
        let peer=GameAdapter::from_private_original_go_tls(std::mem::take(&mut peer_colds),
            true,TunnelKey{slot:14,generation:71},71).unwrap();
        fresh[8]=1;
        let mut p=peer.prepare_windows_lane_candidate(UntrustedColdV4::parse(&fresh).unwrap(),true).unwrap();
        let mut wire=[0u8;512];
        let (pn,_)=c.crypto.seal_probe(0,&mut wire).unwrap();
        c.crypto.probe_result(pn,true).unwrap();
        let (_,n)=p.seal_probe(0,&mut wire).unwrap();
        assert!(c.crypto.open_peer(&mut wire[..n]).unwrap().is_none());
        {
            let mut g=r.game_groups[&h].lock().unwrap();
            let retired=commit_native_lane_candidate(&mut g,h,c).unwrap();
            assert!(retired.keep_os_anchor);assert_eq!(retired.handle,hs[0]);
            drop(retired.opener);
            assert_eq!(g.handles[0],next);assert_eq!(g.handles[1..],hs[1..]);
            assert!(g.os_anchor.is_some());
            assert!(game_m4_members_active(&g,h));
        }
        // Original OS proof remains ACTIVE and independently bound;
        // explicit Stop cannot remove it while the group still lives.
        assert_eq!(stop(&mut r,hs[0]),STOP_INCOMPLETE);
        assert!(v3_ready(&r.entries[&hs[0]].lock().unwrap(),[2;16],old_device.luid,old_device.ifindex));
        for id in hs.iter().chain(std::iter::once(&next)){
            let d=r.entries[id].lock().unwrap().device.unwrap();
            assert_eq!(quiesce_wintun(&mut r,*id,[2;16],d.luid,d.ifindex),OK);
        }
        assert_eq!(stopped_group(&mut r,h),OK);
        for id in hs.iter().chain(std::iter::once(&next)){assert_eq!(stop(&mut r,*id),OK);}
    }
    }
    #[test]
    fn m0_windows_game_tun_partial_prefix_never_claims_full_kernel_copy(){
        assert_eq!(valid_fec_kernel_prefix(0,3),Ok(false));
        assert_eq!(valid_fec_kernel_prefix(1,3),Ok(false));
        assert_eq!(valid_fec_kernel_prefix(2,3),Ok(false));
        assert_eq!(valid_fec_kernel_prefix(3,3),Ok(true));
        assert_eq!(valid_fec_kernel_prefix(4,3),Err(INVALID));
        // A native parity frame can yield no IP payload, so zero is a
        // fully settled empty batch, without invented Wintun writes.
        assert_eq!(valid_fec_kernel_prefix(0,0),Ok(true));
    }
    #[cfg(feature="winxdp_native_trial")]
    #[test]
    fn winxdp_game_batch_settles_original_partial_prefix_and_siblings(){
        let mut r=Registry{generation:305,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let clients=setup(&mut r,2,false);
        let c=join(&mut r,&clients,false).unwrap();
        let mut ipv4=[0x51u8;40];ipv4[0]=0x45;
        ipv4[2..4].copy_from_slice(&40u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        let packets=offer_records(&mut r,c,&ipv4,2).unwrap();
        assert_eq!(packets.len(),2);
        {
            let mut g=r.game_groups[&c].lock().unwrap();
            assert_eq!(native_game_m4_result_batch(&mut g,c,
                &[Some(&packets[0]),Some(&packets[1])],1),Ok(()));
            assert!(g.staged.is_empty());
            assert_eq!(native_game_m4_result_batch(&mut g,c,
                &[Some(&packets[0])],1),Err((0,BAD_STAGE)));
        }
        for h in &clients{
            let d=r.entries[h].lock().unwrap().device.unwrap();
            assert_eq!(quiesce_wintun(&mut r,*h,[2;16],d.luid,d.ifindex),OK);
        }
        assert_eq!(stopped_group(&mut r,c),OK);
    }
    #[test]
    fn m0_game_off_native_wintun_failed_write_preserves_sibling_lane_first_copy(){
        let mut r=Registry{generation:301,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let clients=setup(&mut r,2,false);
        let servers=setup(&mut r,2,true);
        let c=join(&mut r,&clients,false).unwrap();
        let s=join(&mut r,&servers,true).unwrap();
        let mut ipv4=[0x51u8;40];ipv4[0]=0x45;
        ipv4[2..4].copy_from_slice(&40u16.to_be_bytes());
        ipv4[8]=64;ipv4[9]=17;
        let packets=offer_records(&mut r,c,&ipv4,2).unwrap();
        assert_eq!(packets.len(),2);
        {
            let mut group=r.game_groups[&c].lock().unwrap();
            for rec in &packets{
                assert_eq!(game_m4_result_group(&mut group,c,
                    rec.lane,rec.logical_id,rec.pn,true),OK);
            }
        }
        let g=r.game_groups[&s].clone();
        let first=&packets[0];
        let sibling=&packets[1];
        {
            let mut group=g.lock().unwrap();
            let (payload,pending)=prepare_off_group(&mut group,s,first.lane,
                &first.wire[..first.length as usize]).unwrap();
            assert!(pending);assert_eq!(payload,Some(ipv4.to_vec()));
            // Kernel Wintun copy failed; it is not a logical delivery.
            assert_eq!(finish_off_group(&mut group,first.lane,false),OK);
            assert!(group.off_pending.iter().all(Option::is_none));
            let (payload,pending)=prepare_off_group(&mut group,s,sibling.lane,
                &sibling.wire[..sibling.length as usize]).unwrap();
            assert!(pending);assert_eq!(payload,Some(ipv4.to_vec()));
            assert_eq!(finish_off_group(&mut group,sibling.lane,true),OK);
            // Reuse of a logical first ID after authentic successful copy
            // is suppressed on a fresh AEAD PN, even on another lane.
        }
        for h in clients.iter().chain(servers.iter()){
            let d=r.entries[h].lock().unwrap().device.unwrap();
            assert_eq!(quiesce_wintun(&mut r,*h,[2;16],d.luid,d.ifindex),OK);
        }
        assert_eq!(stopped_group(&mut r,c),OK);
        assert_eq!(stopped_group(&mut r,s),OK);
    }
    #[test]
    fn m0_windows_native_game_two_four_original_owner_aead_no_hol_and_stop(){
        for n in [2,4]{
            let mut r=Registry{
                generation:1,entries:BTreeMap::new(),
                game_groups:BTreeMap::new(),
            };
            let client=setup(&mut r,n,false);
            let server=setup(&mut r,n,true);
            assert_eq!(join(&mut r,&client[..1],false),Err(INVALID));
            assert_eq!(join(&mut r,&[client[0],client[0]],false),Err(INVALID));
            let c=join(&mut r,&client,false).expect("client native M4 group");
            let s=join(&mut r,&server,true).expect("server native M4 group");
            assert_ne!(c,s);
            assert_eq!(join(&mut r,&client,false),Err(BAD_STAGE));
            assert_eq!(stop(&mut r,client[0]),STOP_INCOMPLETE);
            let mut ipv4=[0u8;40];ipv4[0]=0x45;
            ipv4[2..4].copy_from_slice(&40u16.to_be_bytes());
            ipv4[8]=64;ipv4[9]=17;ipv4[20..].fill(0x6a);
            {
                let group=r.game_groups[&c].lock().unwrap();
                let effective=game_effective_payload_mtu(&group,c).unwrap();
                assert!(effective>1200 && effective<=1353,
                    "protected MSS/path budget must replace old 1200 ceiling");
            }
            let mut larger=vec![0x4au8;1300];
            larger[0]=0x45;
            larger[2..4].copy_from_slice(&1300u16.to_be_bytes());
            let long_records=offer_records(&mut r,c,&larger,n)
                .expect("legal 1300B IPv4 must not be killed by old Go test cap");
            assert_eq!(long_records.len(),n);
            #[cfg(feature="fec2_product_record")]
            {
                let mut group=r.game_groups[&c].lock().unwrap();
                for rec in &long_records {
                    assert_eq!(game_m4_result_group(&mut group,c,rec.lane,
                        rec.logical_id,rec.pn,true),OK);
                }
            }
            let records=offer_records(&mut r,c,&ipv4,n).unwrap();
            assert_eq!(records.len(),n);
            #[cfg(feature="fec2_product_record")]
            {
                let mut group=r.game_groups[&c].lock().unwrap();
                for (i,rec) in records.iter().enumerate(){
                    // Real first NPF lane write failed; the other good lanes
                    // still settle M4 once, preserving per-lane crypto scope.
                    assert_eq!(game_m4_result_group(&mut group,c,rec.lane,
                        rec.logical_id,rec.pn,i!=0),OK);
                }
                assert!(group.staged.is_empty());
            }
            assert!(records.iter().all(|a|a.length>31));
            assert!(records.windows(2).all(|pair|pair[0].wire!=pair[1].wire));
            // A stalled first lane cannot block an independently
            // authenticated later-lane first delivery.
            let lane2=&records[1];
            assert_eq!(receive_record(&mut r,s,lane2.lane,
                &lane2.wire[..lane2.length as usize]).unwrap(),
                Some(ipv4.to_vec()));
            // Replayed authenticated PN may not deliver a second packet.
            assert!(receive_record(&mut r,s,lane2.lane,
                &lane2.wire[..lane2.length as usize]).is_err());
            let records=offer_records(&mut r,c,&ipv4,n).unwrap();
            // This third original NPF copy batch is real M4-complete
            // even though the receiver's separately mutated copy has
            // a bad authentication tag. Never leave fake staged traffic
            // outstanding across genuine group Stop.
            {
                let mut group=r.game_groups[&c].lock().unwrap();
                for rec in &records{
                    assert_eq!(game_m4_result_group(&mut group,c,rec.lane,
                        rec.logical_id,rec.pn,true),OK);
                }
            }
            let lane_last=records.last().unwrap();
            let mut corrupt=lane_last.wire[..lane_last.length as usize].to_vec();
            *corrupt.last_mut().unwrap()^=1;
            assert_eq!(receive_record(&mut r,s,lane_last.lane,&corrupt),Err(INVALID));
            assert_eq!(receive_record(&mut r,s,lane_last.lane,
                &lane_last.wire[..lane_last.length as usize]).unwrap(),
                Some(ipv4.to_vec()));
            assert_eq!(stopped_group(&mut r,c),STOP_INCOMPLETE);
            for h in client.iter().chain(server.iter()){
                let dev=r.entries[h].lock().unwrap().device.unwrap();
                assert_eq!(quiesce_wintun(&mut r,*h,[2;16],dev.luid,dev.ifindex),OK);
            }
            assert_eq!(stopped_group(&mut r,c),OK);
            assert_eq!(stopped_group(&mut r,s),OK);
            assert_eq!(stopped_group(&mut r,c),UNKNOWN);
            for h in client.iter().chain(server.iter()){
                assert_eq!(stop(&mut r,*h),OK);
                assert_eq!(release(&mut r,*h),OK);
            }
            assert!(r.game_groups.is_empty());
            assert_eq!(PRODUCT_APPLIED,0);
        }
    }
    #[test]
    fn h3329_work_quanta_only_real_ready_and_due_uncredited(){
        use crate::v4_game_fec::GameRepairWork;
        for full in [2,4,6,8,12,16,20]{
            let empty=GameRepairWork{full,provisional:full,..Default::default()};
            assert_eq!(H3329GameWork::pre(empty,false),0);
            assert_eq!(H3329GameWork::post(empty,false,0),1);
            let ready=GameRepairWork{full,ready:full*2,live:full*2,..Default::default()};
            let pre=H3329GameWork::pre(ready,true);let post=H3329GameWork::post(ready,true,pre);
            assert!(pre>0&&post>0);
            assert!(pre+post<=H3329GameWork::total_quanta(full));
            let uncredited=GameRepairWork{full,live:4,uncredited:4,..Default::default()};
            assert_eq!(H3329GameWork::pre(uncredited,false),0);
            assert_eq!(H3329GameWork::pre(uncredited,true),1);
        }
    }
    #[test]
    fn h3329_work_caps_only_real_debt_and_no_expiry_lock(){
        use crate::v4_game_fec::GameRepairWork;
        let mut s=H3329GameWork::new();let baseline=16;
        for i in 1..=8u64{
            // Strong terminal deficit, but no actual closed repair (Job
            // pause already expired it): do not throttle fresh formation.
            let w=GameRepairWork{full:20,terminal:Some((100*i,50*i)),..Default::default()};
            assert_eq!(s.sample(w,MonoNs(i*100_000_000),baseline),baseline);
        }
        assert_eq!(s.no_debt_full_turns,8);assert!(s.debt_free_borrows>0);
        let live=GameRepairWork{full:20,ready:60,live:60,terminal:Some((900,450)),..Default::default()};
        let cap=s.sample(live,MonoNs(900_000_000),baseline);
        assert!(cap>=1&&cap<baseline);
        let no_debt_open=GameRepairWork{full:20,open_mtu_tail:Some(13),..Default::default()};
        assert_eq!(s.sample(no_debt_open,MonoNs(900_000_001),baseline),baseline);
        assert_eq!(s.open_tail_turns,1);
        assert_eq!(s.sample(GameRepairWork{full:20,..Default::default()},MonoNs(900_000_002),baseline),baseline);
    }
    #[test]
    fn h3315_feedback_expiry_is_not_repayment_and_invalid_is_excluded(){
        let mut f=H3315Feedback{enabled:true,..Default::default()};
        f.observe(0,100,80,0,20,20);
        f.observe(H3315_SAMPLE_NS,100,80,1_000_000,0,20);
        assert_eq!((f.resolved_rows,f.copied_rows,f.missing_rows),(20,0,20));
        assert_eq!(f.activates,1);assert!(f.rate.is_some());
        // Claimed positive copies beyond resolved work are inconsistent,
        // not manufactured successful rows. Keep last valid cold totals.
        f.observe(2*H3315_SAMPLE_NS,100,81,2_000_000,0,20);
        assert_eq!(f.invalid_windows,1);
        assert_eq!((f.resolved_rows,f.copied_rows,f.missing_rows),(20,0,20));
        f.observe(3*H3315_SAMPLE_NS,120,101,3_000_000,0,20);
        assert_eq!((f.resolved_rows,f.copied_rows,f.missing_rows),(40,20,20));
        assert_eq!(f.resolved_rows,f.copied_rows+f.missing_rows);
    }
    #[test]
    fn h3315_feedback_rate_reduces_and_recovers_without_blind_release(){
        let mut f=H3315Feedback{enabled:true,..Default::default()};
        f.observe(0,0,0,0,0,20);
        f.observe(H3315_SAMPLE_NS,100,80,1_000_000,0,20);
        assert_eq!(f.rate,Some(800_000));assert_eq!(f.activates,1);
        f.observe(2*H3315_SAMPLE_NS,200,140,2_000_000,0,20);
        assert_eq!(f.rate,Some(680_000));assert_eq!(f.reduces,1); // 15% bound
        for n in 3..=5{
            f.observe(n*H3315_SAMPLE_NS,100*n,140+100*(n-2),1_000_000*n,0,20);
        }
        assert!(f.rate.unwrap()>680_000);assert_eq!(f.increases,3);assert_eq!(f.releases,0);
        f.observe(6*H3315_SAMPLE_NS,500,440,5_000_000,0,20);
        f.observe(7*H3315_SAMPLE_NS,500,440,5_000_000,0,20);
        assert_eq!(f.rate,None);assert_eq!(f.releases,1);
    }
    #[test]
    fn h3317_feedback_healthy_all_actual_fixed_grades_no_rate_cap(){
        for full in [2usize,4,6,8,12,16,20]{
            let mut f=H3315Feedback{enabled:true,..Default::default()};
            f.observe(0,0,0,0,0,full);
            f.observe(H3315_SAMPLE_NS,100,99,1_000_000,0,full);
            assert_eq!(f.limit(H3315_SAMPLE_NS),None);
            assert_eq!(f.activates,0);
            // A truly resolved short/sparse job sample below the full
            // group is not enough evidence to start a rate cap.
            f.observe(2*H3315_SAMPLE_NS,100+(full-1) as u64,99,2_000_000,0,full);
            assert_eq!(f.rate,None);
            f.observe(3*H3315_SAMPLE_NS,100+(full-1) as u64+full as u64,99,3_000_000,0,full);
            assert!(f.rate.is_some());assert_eq!(f.activates,1);
            assert_eq!(f.resolved_rows,f.copied_rows+f.missing_rows);
        }
    }
    #[test]
    fn h3315_feedback_zero_copy_and_sparse_windows_recover(){
        let mut f=H3315Feedback{enabled:true,..Default::default()};
        f.observe(0,0,0,0,0,20);
        f.observe(H3315_SAMPLE_NS,20,0,1_000_000,0,20);
        assert_eq!(f.rate,Some(250_000)); // zero copy is not a 1-MSS/s lock
        // Real low-usage, nonidle, insufficient-row samples eventually release.
        for n in 2..=4{
            f.observe(n*H3315_SAMPLE_NS,20+4*(n-1),4*(n-1),1_000_000+1300*(n-1),0,20);
        }
        assert_eq!(f.rate,None);assert_eq!(f.releases,1);
        let mut g=H3315Feedback{enabled:true,..Default::default()};
        g.observe(0,0,0,0,0,20);
        g.observe(H3315_SAMPLE_NS,20,0,10_000,0,20);
        assert_eq!(g.rate,Some(H3315_MIN_RATE));
        // Sparse samples with actual demand recover gradually rather than
        // declaring healthy and lifting a still-exercised cap.
        for n in 2..=4{
            g.observe(n*H3315_SAMPLE_NS,20+4*(n-1),4*(n-1),10_000+H3315_MIN_RATE*(n-1),0,20);
        }
        assert_eq!(g.rate,Some(H3315_MIN_RATE+H3315_MIN_RATE/20));
        assert_eq!(g.releases,0);assert_eq!(g.increases,1);
    }
    #[test]
    fn h3315_feedback_settles_actual_capped_grant_and_idle_wait(){
        let mut f=H3315Feedback{enabled:true,..Default::default()};
        assert_eq!(f.limit(0),None);assert!(!f.enabled||f.rate.is_none());
        f.set_rate(1_000_000,0);
        assert_eq!(f.limit(0),Some(4000));
        // A tighter real row/H3303 allowance is the only authorization
        // recorded, never the larger available feedback token balance.
        f.grant(Some(2048));f.settle(Some(1024));
        assert_eq!((f.granted_bytes,f.used_bytes,f.outstanding),(2048,1024,0));
        let next=f.limit(0).unwrap();assert_eq!(next,2976);
        f.grant(Some(next));f.settle(Some(0));assert_eq!(f.limit(0),Some(0));
        assert_eq!(f.used_bytes,f.granted_bytes-1024);
        assert!(f.wait_ms(0,Some(0),None).is_some_and(|ms|ms>0));
        assert!(f.limit(2_000_000).unwrap()>0);
    }
    #[test]
    fn h3314_row_budget_actual_debt_full_grade_and_low_grade(){
        use crate::v4_game_fec::GameRepairRows;
        let s=H3314RepairRows{enabled:true,gate_enabled:true,full_rows:20,..Default::default()};
        let idle=GameRepairRows{full:20,..Default::default()};
        assert_eq!(s.pre_budget(idle),0);assert_eq!(s.post_budget(idle,0),1);
        let open=GameRepairRows{full:20,provisional:20,..Default::default()};
        assert_eq!(s.relay_limit(H3314RepairRows::live(open)),None);
        assert_eq!(s.pre_budget(open),1);
        let debt=GameRepairRows{full:20,queued:20,active:20,uncredited:4,..Default::default()};
        assert_eq!(H3314RepairRows::live(debt),40);
        assert_eq!(s.total_cap(),10);assert_eq!(s.pre_budget(debt),9);assert_eq!(s.post_budget(debt,9),1);
        assert_eq!(s.post_budget(debt,0),10);
        assert_eq!(s.relay_limit(0),None);assert_eq!(s.relay_limit(10),Some(16*1024));assert_eq!(s.relay_limit(20),Some(0));
        assert_eq!(s.source_cap(0,32),32);assert_eq!(s.source_cap(10,32),16);assert_eq!(s.source_cap(20,32),4);
        assert_eq!(s.source_cap(20,1),1);assert_eq!(s.source_cap(20,0),0);
        let low=H3314RepairRows{full_rows:2,gate_enabled:true,..Default::default()};
        assert_eq!(low.total_cap(),4);assert_eq!(low.pre_budget(debt),3);assert_eq!(low.post_budget(debt,3),1);
        assert_eq!(low.gate_rows(),4);assert_eq!(low.relay_limit(2),Some(16*1024));
        assert_eq!(low.source_cap(2,32),16);assert_eq!(low.relay_limit(4),Some(0));
        for full in [2usize,4,6,8,12,16,20]{
            let all=H3314RepairRows{full_rows:full,gate_enabled:true,..Default::default()};
            assert_eq!(all.total_cap(),(2*full.div_ceil(4)).max(4));
            assert_eq!(all.gate_rows(),full.max(4));assert_eq!(all.relay_limit(0),None);
            assert_eq!(all.relay_limit(full.max(4)),Some(0));
            assert_eq!(all.source_cap(full.max(4),32),4);
        }
        let off=H3314RepairRows{full_rows:20,..Default::default()};
        assert_eq!(off.relay_limit(40),None);assert_eq!(off.source_cap(40,32),32);
    }
    #[test]
    fn h3312_repair_debt_threshold_and_manual_exclusion(){
        let mut d=H3312RepairDebt{pause_enabled:true,..Default::default()};
        assert_eq!(d.observe(0,1),(false,false));
        assert_eq!(d.observe(1,1),(true,false));
        assert_eq!(d.observe(2,0),(true,true));
        // Keep the already-owned zero relay grant until every real
        // closed-job/unfinished-flight debt is settled or expired.
        assert_eq!(d.observe(0,1),(true,true));
        assert_eq!(d.observe(0,0),(false,true));
        assert_eq!(d.observe(0,1),(false,false));
        assert_eq!((d.turns,d.paused_turns,d.entries,d.exits),(6,3,1,1));
        let mut manual=H3312RepairDebt::default();
        assert_eq!(manual.observe(5,2),(false,false));assert_eq!(manual.paused_turns,0);
    }
    #[test]
    fn h3312b_repair_debt_no_work_predicate_matches_observation(){
        let mut d=H3312RepairDebt{pause_enabled:true,..Default::default()};
        assert!(!d.should_pause(0,1));assert!(d.should_pause(1,1));
        d.observe(1,1);
        // The idle wait uses this exact predicate without mutating counters.
        assert!(d.should_pause(0,1));assert!(!d.should_pause(0,0));
        assert_eq!((d.turns,d.paused_turns),(1,1));
        d.observe(0,0);
        assert!(!d.should_pause(1,0));
        let manual=H3312RepairDebt{paused:true,..Default::default()};
        assert!(!manual.should_pause(5,2));
    }
    #[test]
    fn h3311c_extra_game_due_requires_actual_fec_and_settled_stage(){
        let mut frame=[0u8;40];frame[0]=0x45;frame[2..4].copy_from_slice(&40u16.to_be_bytes());frame[8]=64;frame[9]=17;
        // Game4 Off can have an already-due stagger lane but must NEVER
        // use the extra FEC continuation; the ordinary due path remains.
        let mut r=Registry{generation:77,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let hs=setup(&mut r,4,false);
        let h=join(&mut r,&hs,false).unwrap();
        let g=r.game_groups[&h].clone();
        {let mut q=g.lock().unwrap();native_game_configure_copy_schedule(&mut q,false).unwrap();}
        let first=offer_records(&r,h,&frame,4).unwrap();
        {
            let mut q=g.lock().unwrap();
            for row in &first{assert_eq!(game_m4_result_group(&mut q,h,row.lane,row.logical_id,row.pn,true),OK)}
            let due=q.adapter.game4_next_due_ns().unwrap();
            q.started=std::time::Instant::now()-std::time::Duration::from_nanos(due+1_000_000);
            assert!(native_game_fec_due_ready(&mut q,h,32).unwrap().is_empty());
            assert_eq!(q.adapter.game4_next_due_ns(),Some(due));
        }
        // A genuine Game FEC owner with no work is idle; source rows
        // staged but not yet M4-settled also fence the extra turn.
        let mut r=Registry{generation:78,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let hs=setup(&mut r,2,false);
        let h=join(&mut r,&hs,false).unwrap();
        assert_eq!(enable_fec(&r,h,6),OK);
        let g=r.game_groups[&h].clone();
        {
            let mut q=g.lock().unwrap();
            assert!(native_game_fec_due_ready(&mut q,h,32).unwrap().is_empty());
        }
        let first=offer_records(&r,h,&frame,2).unwrap();
        let mut q=g.lock().unwrap();
        assert!(!first.is_empty());
        assert!(native_game_fec_due_ready(&mut q,h,32).unwrap().is_empty());
        for row in &first{assert_eq!(game_m4_result_group(&mut q,h,row.lane,row.logical_id,row.pn,true),OK)}
        q.started-=std::time::Duration::from_millis(12);
        let before=q.adapter.game_fec_counters().unwrap().0;
        let due=native_game_fec_due_ready(&mut q,h,32).unwrap();
        assert!(!due.is_empty());
        let staged=q.adapter.game_fec_counters().unwrap().0;
        assert!(staged.parity_offered>before.parity_offered);
        assert_eq!(staged.parity_kernel_copied,before.parity_kernel_copied);
        assert!(native_game_fec_due_ready(&mut q,h,32).unwrap().is_empty());
        for row in &due{assert_eq!(game_m4_result_group(&mut q,h,row.lane,row.logical_id,row.pn,true),OK)}
        assert!(q.adapter.game_fec_counters().unwrap().0.parity_kernel_copied>staged.parity_kernel_copied);
    }
    #[test]
    fn m0_windows_game4_native_stagger_first_then_delayed_no_group_hol(){
        // Actual Linux GameAdapter's 140ms Game4 copy schedule; neither
        // first-source stage nor a quiet Windows NPF poll may require four
        // simultaneous results. All results consume authentic distinct PNs.
        let mut r=Registry{generation:77,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let clients=setup(&mut r,4,false);
        let c=join(&mut r,&clients,false).unwrap();
        let g=r.game_groups[&c].clone();
        {
            let mut game=g.lock().unwrap();
            native_game_configure_copy_schedule(&mut game,false).unwrap();
            assert_eq!(game.adapter.game4_copy_schedule_mode(),2);
        }
        let mut frame=[0u8;40];
        frame[0]=0x45;frame[2..4].copy_from_slice(&40u16.to_be_bytes());
        frame[8]=64;frame[9]=17;
        let immediate=offer_records(&r,c,&frame,4).unwrap();
        assert!(!immediate.is_empty()&&immediate.len()<4,
            "staggered first delivery must not require all lanes");
        let first_id=immediate[0].logical_id;
        {
            let mut game=g.lock().unwrap();
            for ticket in &immediate {
                assert_eq!(game_m4_result_group(&mut game,c,
                    ticket.lane,ticket.logical_id,ticket.pn,true),OK);
            }
            // Shared GameTx enforces a finite after-due age for every
            // independent encrypted lane. Jumping to 180ms discards
            // genuine +4/+50/+140ms copies as expired; that is NOT a
            // product bug and must not be hidden by widening expiry.
            // Exercise each due deadline as original Wintun/NPF worker
            // would, then settle its real firstsend before the next.
            let mut later=Vec::new();
            // The actual first offer is stamped AFTER group construction.
            // An absolute test offset of 5/51/141ms from group creation
            // may miss the finite 5ms post-due window under a loaded CI
            // runner. Drive only the exact queued GameTx deadlines.
            let first_due=game.adapter.game4_next_due_ns()
                .expect("first queued delayed copy is authentic");
            assert!(first_due>=4_000_000);
            let original_offer=first_due-4_000_000;
            for offset in [4_000_000u64,50_000_000,140_000_000]{
                let next_due=game.adapter.game4_next_due_ns()
                    .expect("next delayed lane remains in shared GameTx");
                assert_eq!(next_due.saturating_sub(original_offer),offset,
                    "must preserve original 4/50/140ms Linux Game4 schedule");
                // One real after-due millisecond; never widen a deadline,
                // reclaim expired source or synthesize a copied M4 ticket.
                game.started=std::time::Instant::now()
                    -std::time::Duration::from_nanos(
                        next_due.saturating_add(1_000_000));
                let due=game_fec_poll_group(&mut game,c,16)
                    .expect("off stagger uses same native due ABI");
                assert_eq!(due.len(),1,
                    "one live Game4 copy at each authentic stagger deadline");
                for ticket in &due{
                    assert_eq!(game_m4_result_group(&mut game,c,
                        ticket.lane,ticket.logical_id,ticket.pn,true),OK);
                }
                later.extend(due);
            }
            assert_eq!(later.len()+immediate.len(),4,
                "all real Game4 scheduled lanes must drain by finite due turns");
            let mut distinct=std::collections::BTreeSet::new();
            for ticket in immediate.iter().chain(later.iter()){
                assert_eq!(ticket.logical_id,first_id);
                assert!(distinct.insert(ticket.lane));
            }
            // All later native rows were already settled at each genuine
            // due poll; don't double-complete their one allowed M4 credit.
            assert!(game.staged.is_empty());
        }
        for h in &clients{
            let d=r.entries[h].lock().unwrap().device.unwrap();
            assert_eq!(quiesce_wintun(&mut r,*h,[2;16],d.luid,d.ifindex),OK);
        }
        assert_eq!(stopped_group(&mut r,c),OK);
        for h in &clients{
            assert_eq!(stop(&mut r,*h),OK);
            assert_eq!(release(&mut r,*h),OK);
        }
    }

    #[test]
    fn m0_windows_game_ipv6_minimum_mtu_protected_source_and_due(){
        for (n,fec) in [(2usize,false),(4,false),(2,true),(4,true)]{
            let epoch=[2;16];
            let mut r=Registry{generation:9299,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
            let mut hs=Vec::new();
            let inner=if fec{1158u16}else{1173u16};
            for lane in 1..=n{
                let command=carrier::ipv6_command(41000+lane as u16,true);
                let mut prepared=cold(false,lane as u8);
                prepared[60..62].copy_from_slice(&1220u16.to_be_bytes());
                prepared[62..64].copy_from_slice(&1220u16.to_be_bytes());
                let h=allocate(&mut r,&prepared,&command,false).unwrap();
                assert_eq!(commit(&mut r,h,0,0,500),OK);
                assert_eq!(bind_wintun(&mut r,h,epoch,93,21),OK);
                assert_eq!(set_outer_inner_budget_mode(&r,h,epoch,93,21,1280,inner,Some(fec)),
                    Ok(u32::from(inner)));
                hs.push(h);
            }
            let h=join(&mut r,&hs,false).unwrap();
            if fec{assert_eq!(enable_fec(&r,h,6),OK)}
            let group=r.game_groups[&h].clone();
            let cap=game_effective_payload_mtu(&group.lock().unwrap(),h).unwrap();
            assert_eq!(cap,usize::from(inner));
            let mut packet=vec![0u8;cap+1];
            packet[0]=0x45;packet[8]=64;packet[9]=17;
            packet[2..4].copy_from_slice(&(inner+1).to_be_bytes());
            assert!(matches!(offer_records(&r,h,&packet,n),Err(INVALID)));
            packet[2..4].copy_from_slice(&inner.to_be_bytes());
            let rows=offer_records(&r,h,&packet[..cap],n).unwrap();
            let settle=|game:&mut WinGameGroup,rows:&[WbdWindowsGameRecordV4]|{
                assert!(!rows.is_empty());
                for row in rows{
                    let flow=r.entries[&hs[row.lane as usize-1]].lock().unwrap().flow;
                    let tx=carrier::Tx{flow:&flow,source_mac:[2;6],next_hop_mac:[4;6],mtu:1280,l3:false};
                    let mut out=[0u8;1536];
                    let frame=tx.frame(500,500,0,carrier::Payload::Record(
                        &row.wire[..row.length as usize]),&mut out).unwrap();
                    assert!(frame.len()<=1294);
                    if !fec{assert_eq!(frame.len(),1294)}
                    assert!(carrier::candidate_frame(&flow,flow.client_port,frame,true));
                    assert_eq!(game_m4_result_group(game,h,row.lane,row.logical_id,row.pn,true),OK);
                }
            };
            {
                let mut g=group.lock().unwrap();
                settle(&mut g,&rows);
                if fec{
                    g.started-=std::time::Duration::from_millis(12);
                    let due=game_fec_poll_group(&mut g,h,16).unwrap();
                    settle(&mut g,&due);
                }
            }
            for lane in &hs{assert_eq!(quiesce_wintun(&mut r,*lane,epoch,93,21),OK)}
            assert_eq!(stopped_group(&mut r,h),OK);
            for lane in hs{
                assert_eq!(stop(&mut r,lane),OK);
                assert_eq!(release(&mut r,lane),OK);
            }
        }
    }

    #[test]
    fn m0_plan027_game2_fec6_actual_due_ciphertext_outer_ipv4_mtu_envelope(){
        // Pure product GameAdapter/M3 ciphertext from exactly the existing
        // authenticated TLS MSS=1400 test owner and FEC fixed profile6.
        // This unit has NO native NPF/Wintun receipt, business or Stop claim.
        // It localizes whether a valid FEC due record can even be wrapped
        // by the identical production IPv4/TCP builder at path MTU1400.
        use wbd_platform::ipv4_tcp::{
            build_bytes,Ipv4Tuple,Presentation,PacketPersona,
        };
        for source_len in [1228usize,1298usize,1299usize,1329usize]{
            let mut r=Registry{generation:1,entries:BTreeMap::new(),
                game_groups:BTreeMap::new()};
            let client=setup(&mut r,2,false);
            let h=join(&mut r,&client,false).unwrap();
            assert_eq!(enable_fec(&r,h,6),OK);
            let group=r.game_groups[&h].clone();
            let actual_limit={
                let g=group.lock().unwrap();
                game_effective_payload_mtu(&g,h).unwrap()
            };
            assert_eq!(actual_limit,1298,
                "authenticated 1400-MTU egress must reserve real FEC due wire");
            let mut ipv4=vec![0x42;source_len];
            ipv4[0]=0x45;ipv4[1]=0;
            ipv4[2..4].copy_from_slice(&(source_len as u16).to_be_bytes());
            ipv4[8]=64;ipv4[9]=17;
            if source_len>actual_limit{
                assert!(matches!(offer_records(&r,h,&ipv4,2),Err(INVALID)),
                    "oversized input must be refused before FEC sealing/NPF send");
                continue
            }
            let rows=offer_records(&r,h,&ipv4,2).unwrap();
            assert_eq!(rows.len(),2);
            {
                let mut g=group.lock().unwrap();
                for row in &rows{
                    assert_eq!(game_m4_result_group(&mut g,h,
                        row.lane,row.logical_id,row.pn,true),OK);
                }
                g.started=std::time::Instant::now()
                    -std::time::Duration::from_millis(12);
            }
            let due={
                let mut g=group.lock().unwrap();
                game_fec_poll_group(&mut g,h,16).unwrap()
            };
            assert!(!due.is_empty(),
                "real fixed6 GameFecTx should close a sparse block");
            for row in &due{
                let mut scratch=[0u8;2048];
                let result=build_bytes(Ipv4Tuple{
                    src_ip:&[10,66,0,2],dst_ip:&[10,66,0,1],
                    src_port:41031,dst_port:443,
                },Presentation{
                    ack32:0,advertised_window:65535,ip_id:1,
                    persona:PacketPersona::Windows11,
                },0,&row.wire[..row.length as usize],
                    None,1400,&mut scratch[14..]);
                eprintln!("M0_PLAN027_GAME_DUE_BOUNDARY source_ipv4={} lane={} pn={} cipher_len={} path_mtu=1400 ipv4_tcp={:?}",
                    source_len,row.lane,row.pn,row.length,
                    result.as_ref().map(|bytes|bytes.len()));
                assert!(result.is_ok(),
                    "Game2FEC due ciphertext cannot fit actual outer 1400 MTU: source_ipv4={source_len} lane={} pn={} length={} builder={:?}",
                    row.lane,row.pn,row.length,result.err());
                // H799 actual Windows 1290-byte due+40-byte IP/TCP needs
                // outer 1330 bytes. Derived inner Wintun MTU 1329 is NOT
                // a valid bound for native NPF's outer frame builder.
                if source_len==1228{
                    let mut inner_limit=[0u8;2048];
                    assert!(build_bytes(Ipv4Tuple{
                        src_ip:&[10,66,0,2],dst_ip:&[10,66,0,1],
                        src_port:41031,dst_port:443,
                    },Presentation{
                        ack32:0,advertised_window:65535,ip_id:1,
                        persona:PacketPersona::Windows11,
                    },0,&row.wire[..row.length as usize],
                        None,1329,&mut inner_limit[14..]).is_err(),
                        "never pass the smaller Wintun inner MTU as outer NPF MTU");
                }
                assert!(row.length>=32&&row.length<=1536);
            }
            // Do not mint a positive kernel receipt: the above only builds
            // the exact outer frame and proves the size/packet contract.
        }
    }

    #[test]
    fn m0_windows_game_two_four_shared_linux_fec2_fixed_profile_before_public_driver(){
        // Authenticated/protected owner+feature7 already supplied by setup.
        // An actual Go caller must negotiate GameFec=profile+1 in TLS
        // first. This unit is private Go/Rust ABI, NEVER native NPF/TUN PASS.
        for n in [2,4]{
            let mut r=Registry{generation:1,entries:BTreeMap::new(),
                game_groups:BTreeMap::new()};
            let client=setup(&mut r,n,false);
            let server=setup(&mut r,n,true);
            let c=join(&mut r,&client,false).unwrap();
            let s=join(&mut r,&server,true).unwrap();
            assert_eq!(enable_fec(&r,c,7),INVALID);
            assert_eq!(enable_fec(&r,c,6),OK);
            assert_eq!(enable_fec(&r,s,6),OK);
            assert_eq!(enable_fec(&r,c,6),BAD_STAGE,
                "cannot install second FEC owner or change an applied profile");
            assert!(r.game_groups[&c].lock().unwrap().adapter.has_game_fec());
            assert!(r.game_groups[&s].lock().unwrap().adapter.has_game_fec());
            let mut ipv4=[0u8;80];ipv4[0]=0x45;
            ipv4[2..4].copy_from_slice(&80u16.to_be_bytes());
            ipv4[8]=64;ipv4[9]=17;ipv4[20..].fill(0x72);
            let staged=offer_records(&r,c,&ipv4,n).unwrap();
            assert_eq!(staged.len(),n);
            let client_group=r.game_groups[&c].clone();
            {
                let mut group=client_group.lock().unwrap();
                assert_eq!(game_fec_poll_group(&mut group,c,16).unwrap().len(),0,
                    "parity cannot pass staged kernel source");
                for record in &staged{
                    assert_eq!(game_m4_result_group(&mut group,c,
                        record.lane,record.logical_id,record.pn,true),OK);
                }
                assert_eq!(game_m4_result_group(&mut group,c,
                    staged[0].lane,staged[0].logical_id,staged[0].pn,true),
                    BAD_STAGE,"same NPF ticket cannot be credited twice");
            }

            assert!(staged.iter().all(|x|x.length>=63));
            assert!(staged.windows(2).all(|x|x[0].wire!=x[1].wire));
            let wire=&staged[1];
            let server_group=r.game_groups[&s].clone();
            let mut receiver=server_group.lock().unwrap();
            let (frames,pending)=receive_fec_group(&mut receiver,s,wire.lane,
                &wire.wire[..wire.length as usize]).unwrap();
            assert!(pending);
            assert_eq!(frames,vec![ipv4.to_vec()]);
            assert_eq!(finish_fec_group(&mut receiver,wire.lane,2),INVALID);
            assert_eq!(finish_fec_group(&mut receiver,wire.lane,0),OK);
            drop(receiver);
            // Failed genuine TUN copy has NOT committed this logical ID;
            // an independently sealed fresh source on a different lane
            // must still be deliverable.
            let newer=offer_records(&r,c,&ipv4,n).unwrap();
            {
                let mut group=client_group.lock().unwrap();
                for record in &newer{
                    assert_eq!(game_m4_result_group(&mut group,c,
                        record.lane,record.logical_id,record.pn,true),OK);
                }
            }
            let next=&newer[0];
            let mut receiver=server_group.lock().unwrap();
            let (frames,pending)=receive_fec_group(&mut receiver,s,next.lane,
                &next.wire[..next.length as usize]).unwrap();
            assert!(pending);
            assert_eq!(frames,vec![ipv4.to_vec()]);
            assert_eq!(finish_fec_group(&mut receiver,next.lane,1),OK);
            assert_eq!(finish_fec_group(&mut receiver,next.lane,1),BAD_STAGE);
            drop(receiver);
            // Advance only the PRIVATE unit clock past Linux's real
            // closed-block FEC deadline. No kernel-copy or public Applied
            // credit is minted from a staged parity ciphertext.
            let parity={
                let mut game=client_group.lock().unwrap();
                game.started=std::time::Instant::now()
                    -std::time::Duration::from_millis(12);
                game_fec_poll_group(&mut game,c,16)
                    .expect("same Linux fixed Game2/4 FEC parity due")
            };
            assert!(!parity.is_empty(),
                "actual shared Linux GameFecTx must close sparse blocks");
            {
                let mut game=client_group.lock().unwrap();
                let old=game.adapter.game_fec_counters().unwrap().0
                    .parity_kernel_copied;
                let first=&parity[0];
                assert_eq!(game_m4_result_group(&mut game,c,
                    first.lane,first.logical_id,first.pn,false),OK);
                assert_eq!(game.adapter.game_fec_counters().unwrap().0
                    .parity_kernel_copied,old,
                    "NPF rejected ciphertext cannot count parity copied");
                assert_eq!(game_m4_result_group(&mut game,c,
                    first.lane,first.logical_id,first.pn,true),BAD_STAGE);
                for ticket in parity.iter().skip(1){
                    assert_eq!(game_m4_result_group(&mut game,c,
                        ticket.lane,ticket.logical_id,ticket.pn,true),OK);
                }
                assert!(game.adapter.game_fec_counters().unwrap().0
                    .parity_kernel_copied>old,
                    "only real-positive NPF callback credits parity");
                assert!(game.staged.is_empty());
            }
            // Distinct per-lane encrypted source, one shared Linux FEC
            // owner. Receiving FEC recovered frame(s) still requires a
            // batched TUN-success commit ABI and physical kernel workers.
            for h in client.iter().chain(server.iter()){
                let d=r.entries[h].lock().unwrap().device.unwrap();
                assert_eq!(quiesce_wintun(&mut r,*h,[2;16],d.luid,d.ifindex),OK);
            }
            assert_eq!(stopped_group(&mut r,c),OK);
            assert_eq!(stopped_group(&mut r,s),OK);
            for h in client.iter().chain(server.iter()){
                assert_eq!(stop(&mut r,*h),OK);
                assert_eq!(release(&mut r,*h),OK);
            }
        }
    }

}
