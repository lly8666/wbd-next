//! Placement for the already existing Linux server TX/inner TCP owner.
//! Shared TUN dispatch, carrier RX and client scheduling are unchanged.
use std::collections::HashMap;
use std::io::Write;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, Weak};
use std::sync::atomic::{AtomicBool,Ordering};
use wbd_platform::linux_cpu_affinity::{self, CpuSet};

// H3205: A4 is the admitted Normal Linux server default. Preserve all
// explicit historical experiment selectors (A/B/base/0) and unknown=off.
fn selected_split_mode(configured:Option<&std::ffi::OsStr>,mode:&str)->bool{
    configured.unwrap_or_else(||std::ffi::OsStr::new("A"))==std::ffi::OsStr::new(mode)
}
pub(super) fn owner_split_mode_is(mode:&str)->bool{
    selected_split_mode(std::env::var_os("WBD_H3154").as_deref(),mode)
}

pub(crate) struct ServerCpuPool {
    mask: Option<Arc<CpuSet>>,
    mask_errno: i32,
    cpus: Vec<usize>,
    physical: Vec<usize>,
    leases: Mutex<HashMap<[u8; 4], Weak<ServerCpu>>>,
}

// Only cold placement. Unknown topology falls back to a distinct logical slot.
fn physical_groups(cpus:&[usize])->Vec<usize>{
    let mut ids=HashMap::<String,usize>::new();
    cpus.iter().map(|cpu|{
        let key=std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list"))
            .ok().map(|s|s.trim().to_owned()).filter(|s|!s.is_empty())
            .map(|s|format!("siblings:{s}")).unwrap_or_else(||format!("logical:{cpu}"));
        let next=ids.len();*ids.entry(key).or_insert(next)
    }).collect()
}
impl ServerCpuPool {
    pub(crate) fn current() -> Self {
        let (mask, mask_errno) = match CpuSet::current() {
            Ok(mask) => (Some(Arc::new(mask)), 0),
            Err(e) => (None, e.raw_os_error().unwrap_or(-1)),
        };
        let cpus:Vec<usize> = mask
            .as_ref()
            .map_or_else(Vec::new, |mask| mask.cpus().collect());
        let physical=physical_groups(&cpus);
        Self {
            mask,
            mask_errno,
            cpus,
            physical,
            leases: Mutex::new(HashMap::new()),
        }
    }

    /// Only called after Go TLS and the exact native IPv4 inner-lease bind.
    /// A live replacement retains the existing allocation for that /32.
    /// Different leases receive distinct CPUs until the allowed set is full.
    pub(crate) fn reserve(&self, lease: [u8; 4]) -> Arc<ServerCpu> {
        let want_helper=cfg!(target_os="linux")&&owner_split_mode_is("A")
            &&std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()==Some(std::ffi::OsStr::new("1"))
            &&std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()!=Some(std::ffi::OsStr::new("0"))
            &&std::env::var_os("WBD_M0_NATIVE_M4_CLOCK").as_deref()!=Some(std::ffi::OsStr::new("0"));
        self.reserve_with_helper(lease,want_helper)
    }
    // Independent opt-in client trial: same bounded driver/owner contract
    // on Linux/Android. Pin-only isolates the scheduler placement cost.
    pub(crate) fn reserve_client(&self,lease:[u8;4])->Option<Arc<ServerCpu>>{
        let choice=std::env::var("WBD_H3207_A4_CLIENT").ok()?;
        if !cfg!(any(target_os="linux",target_os="android"))||!matches!(choice.as_str(),"1"|"pin")
            ||std::env::var_os("WBD_M0_DUAL_RUST_TCP").as_deref()!=Some(std::ffi::OsStr::new("1"))
            ||std::env::var_os("WBD_M0_LINUX_PARITY").as_deref()==Some(std::ffi::OsStr::new("0"))
            ||std::env::var_os("WBD_M0_NATIVE_M4_CLOCK").as_deref()==Some(std::ffi::OsStr::new("0")){return None}
        Some(self.reserve_with_helper(lease,choice=="1"&&owner_split_mode_is("A")))
    }
    // Game has a separate inline owner pipeline, never reserve its A4 seat.
    pub(crate) fn reserve_game(&self,lease:[u8;4])->Arc<ServerCpu>{
        self.reserve_with_helper(lease,false)
    }
    fn reserve_with_helper(&self, lease: [u8;4],want_helper:bool)->Arc<ServerCpu>{
        let mut leases = self.leases.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = leases.get(&lease).and_then(Weak::upgrade) {
            return existing;
        }
        let mut primary=vec![0usize;self.cpus.len()];
        let mut group_primary=vec![0usize;self.cpus.len()];
        let mut group_helper=vec![0usize;self.cpus.len()];
        leases.retain(|_,existing|{
            let Some(owner)=existing.upgrade()else{return false};
            if let Some(i)=owner.slot{primary[i]+=1;group_primary[self.physical[i]]+=1;}
            if owner.helper_permitted(){if let Some(i)=owner.helper_slot{group_helper[self.physical[i]]+=1;}}
            true
        });
        // Prefer distinct physical groups, then spare logical sibling slots.
        let slot=if want_helper{(0..self.cpus.len()).min_by_key(|&i|{
            let g=self.physical[i];(group_primary[g],group_helper[g],primary[i],i)
        })}else{(0..self.cpus.len()).min_by_key(|&i|primary[i])};
        if let Some(main)=slot{
            let g=self.physical[main];
            // A new primary owns this group ahead of speculative helpers.
            // The old helper finishes its already-offered exclusive turn and
            // releases at the next ordinary owner boundary; no state migration.
            for owner in leases.values().filter_map(Weak::upgrade){
                if owner.helper_slot.is_some_and(|i|self.physical[i]==g)
                    &&owner.helper_permit.swap(false,Ordering::AcqRel){group_helper[g]=group_helper[g].saturating_sub(1);}
            }
            group_primary[g]+=1;
        }
        let helper_slot=if want_helper{slot.and_then(|main|(0..self.cpus.len()).find(|&i|{
            let g=self.physical[i];g!=self.physical[main]&&group_primary[g]==0&&group_helper[g]==0
        }))}else{None};
        let placed = Arc::new(ServerCpu {
            mask: self.mask.clone(),
            mask_errno: self.mask_errno,
            slot,
            lease,
            allowed: self.cpus.len(),
            cpu: slot.map(|i| self.cpus[i]),
            helper_slot,
            helper_cpu:helper_slot.map(|i|self.cpus[i]),
            helper_permit:AtomicBool::new(helper_slot.is_some()),
        });
        leases.insert(lease, Arc::downgrade(&placed));
        placed
    }
}

pub(crate) struct ServerCpu {
    mask: Option<Arc<CpuSet>>,
    mask_errno: i32,
    slot: Option<usize>,
    lease: [u8; 4],
    allowed: usize,
    cpu: Option<usize>,
    helper_slot:Option<usize>,
    helper_cpu:Option<usize>,
    helper_permit:AtomicBool,
}

impl ServerCpu {
    pub(super) fn helper(self:&Arc<Self>,mode:&str)->Option<impl FnOnce()->bool+Send+'static>{
        let platform=cfg!(target_os="linux")||(cfg!(target_os="android")&&mode=="A"&&std::env::var_os("WBD_H3207_A4_CLIENT").as_deref()==Some(std::ffi::OsStr::new("1")));
        if !platform||self.allowed<2||!owner_split_mode_is(mode){return None}
        let mask=self.mask.clone()?;
        let main=self.cpu?;
        let managed=mode=="A";
        let other=if managed{if !self.helper_permitted(){return None}self.helper_cpu?}
            else{mask.cpus().find(|&c|c!=main)?};
        let role=Arc::clone(self);
        Some(move||{
            if managed&&!role.helper_permitted(){return false}
            if mask.pin_current(other).is_err(){if managed{role.release_helper();}return false}
            let actual=linux_cpu_affinity::current_cpu();
            eprintln!("H3154_PIN main={main} helper={other} actual={actual}");
            if actual!=other as i32||!CpuSet::current().is_ok_and(|m|m.cpus().eq([other])){if managed{role.release_helper();}return false}
            !managed||role.helper_permitted()
        })
    }

    pub(crate) fn helper_permitted(&self)->bool{self.helper_permit.load(Ordering::Acquire)}
    pub(crate) fn release_helper(&self){self.helper_permit.store(false,Ordering::Release);}

    // Cold initializer for the first real physical-ring M4 dispatcher.
    // Use the pre-existing allowed process cpuset, not the inherited
    // already narrowed main TX mask. Same two-core resource budget; a
    // one-core lease returns None and retains the original synchronous TX.
    // Single-scope P1 only: shared multi-lease ring placement is separately
    // tested before promotion, never repin an existing ring worker per lease.
    pub(super) fn m4_helper(self:&Arc<Self>)->Option<impl FnOnce()->bool+Send+'static>{
        if !cfg!(target_os="linux")||self.allowed<2{return None}
        let mask=self.mask.clone()?;
        let main=self.cpu?;
        let driver=mask.cpus().find(|&c|c!=main)?;
        Some(move||{
            if mask.pin_current(driver).is_err(){return false}
            let actual=linux_cpu_affinity::current_cpu();
            let tid=linux_cpu_affinity::current_tid();
            eprintln!("H3197_M4_PIN main={main} driver={driver} actual={actual} tid={tid}");
            actual==driver as i32&&actual!=main as i32
        })
    }

    // Existing A owner helper remains on its original CPU. This optional
    // third lane handles only unsealed FEC tail rows and shares no owner state.
    pub(super) fn extra_fec_helper(self:&Arc<Self>)->Option<impl FnOnce()->bool+Send+'static>{
        if !cfg!(target_os="linux")||self.allowed<3||!owner_split_mode_is("A")||std::env::var("WBD_H3183_FEC_HELPER").as_deref()!=Ok("1"){return None}
        let mask=self.mask.clone()?;
        let main=self.cpu?;
        if !self.helper_permitted(){return None}
        let owner_helper=self.helper_cpu?;
        let fec_helper=mask.cpus().find(|&c|c!=main&&c!=owner_helper)?;
        Some(move||{
            if mask.pin_current(fec_helper).is_err(){return false}
            let actual=linux_cpu_affinity::current_cpu();
            eprintln!("H3183_FEC_PIN main={main} owner_helper={owner_helper} fec_helper={fec_helper} actual={actual}");
            actual==fec_helper as i32
        })
    }

    // Must run INSIDE the pre-existing Rust TX thread, before it polls a
    // mailbox, epoll, AF_XDP or a carrier. Do not narrow the parent thread.
    pub(crate) fn pin(self: Arc<Self>, generation: u32, carrier: &'static str) -> WorkerCpu {
        let (status, errno) = match (&self.mask, self.cpu) {
            (Some(mask), Some(cpu)) => match mask.pin_current(cpu) {
                Ok(()) if self.allowed == 1 => ("single", 0),
                Ok(()) => ("pinned", 0),
                Err(e) => ("set_failed", e.raw_os_error().unwrap_or(-1)),
            },
            _ => ("unavailable", self.mask_errno),
        };
        let placed = WorkerCpu {
            owner: self,
            generation,
            carrier,
            status,
            errno,
            tid: linux_cpu_affinity::current_tid(),
            work_observed: false,
        };
        placed.report("start");
        placed
    }
}

pub(crate) struct WorkerCpu {
    owner: Arc<ServerCpu>,
    generation: u32,
    carrier: &'static str,
    status: &'static str,
    errno: i32,
    tid: i64,
    work_observed: bool,
}

impl WorkerCpu {
    // A4 requires the current native TX owner actually pinned to its
    // intended CPU before creating a helper on a different allowed CPU.
    pub(super) fn independent_helper_eligible(&self)->bool{
        self.status=="pinned"&&self.owner.cpu.is_some_and(|cpu|linux_cpu_affinity::current_cpu()==cpu as i32&&CpuSet::current().is_ok_and(|m|m.cpus().eq([cpu])))
    }

    fn report(&self, phase: &'static str) {
        // Go and Rust share the diagnostics FD. Format first, so a single
        // short write cannot be torn by a concurrent FEC/admission log.
        let line = format!(
            "{} phase={} lease={}/32 generation={} carrier={} worker=tx tid={} allowed={} chosen_cpu={} actual_cpu={} status={} errno={}\n",
            if self.carrier=="normal-client"{"H3207_NATIVE_CLIENT_CPU"}else{"WBD_LINUX_SERVER_CPU"},phase, Ipv4Addr::from(self.owner.lease), self.generation, self.carrier,
            self.tid, self.owner.allowed, self.owner.cpu.map_or(-1, |cpu| cpu as i32),
            linux_cpu_affinity::current_cpu(), self.status, self.errno,
        );
        let _ = std::io::stderr().lock().write_all(line.as_bytes());
    }

    /// One sample at the first real copied batch, not a per-packet clock,
    /// migration sampler or claim about peer delivery.
    #[inline]
    pub(crate) fn copied(&mut self) {
        if !self.work_observed {
            self.work_observed = true;
            self.report("work");
        }
    }
}

impl Drop for WorkerCpu {
    fn drop(&mut self) {
        self.report("stop");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h3205_default_a4_preserves_explicit_experiment_selection(){
        use std::ffi::OsStr;
        assert!(selected_split_mode(None,"A"));
        assert!(!selected_split_mode(None,"B"));
        for v in ["0","base","invalid",""]{
            assert!(!selected_split_mode(Some(OsStr::new(v)),"A"));
            assert!(!selected_split_mode(Some(OsStr::new(v)),"B"));
        }
        assert!(selected_split_mode(Some(OsStr::new("A")),"A"));
        assert!(!selected_split_mode(Some(OsStr::new("A")),"B"));
        assert!(selected_split_mode(Some(OsStr::new("B")),"B"));
        assert!(!selected_split_mode(Some(OsStr::new("B")),"A"));
    }

    #[test]
    fn linux_server_cpu_affinity_spreads_leases_and_keeps_live_replacement() {
        let pool = ServerCpuPool {
            mask: None,
            mask_errno: -1,
            cpus: vec![2, 7, 11],
            physical:vec![0,1,2],
            leases: Mutex::new(HashMap::new()),
        };
        let a = pool.reserve_with_helper([10, 7, 0, 2],false);
        let b = pool.reserve_with_helper([10, 7, 0, 3],false);
        let a_replacement = pool.reserve_with_helper([10, 7, 0, 2],false);
        let c = pool.reserve_with_helper([10, 7, 0, 4],false);
        assert_eq!([a.cpu, b.cpu, c.cpu], [Some(2), Some(7), Some(11)]);
        assert!(Arc::ptr_eq(&a, &a_replacement));
        let d = pool.reserve_with_helper([10, 7, 0, 5],false);
        assert_eq!(d.cpu, Some(2)); // larger than the allowed set
        drop(b);
        assert_eq!(pool.reserve_with_helper([10, 7, 0, 6],false).cpu, Some(7));
        drop(a);
        assert_eq!(pool.reserve_with_helper([10, 7, 0, 2],false).cpu, a_replacement.cpu);
    }

    #[test]
    fn helpers_use_spare_physical_groups_and_yield_to_new_primary(){
        let pool=ServerCpuPool{mask:None,mask_errno:-1,cpus:vec![2,3,7],physical:vec![0,0,1],leases:Mutex::new(HashMap::new())};
        let a=pool.reserve_with_helper([10,7,0,2],true);
        assert_eq!((a.cpu,a.helper_cpu),(Some(2),Some(7)));assert!(a.helper_permitted());
        let b=pool.reserve_with_helper([10,7,0,3],true);
        assert_eq!(b.cpu,Some(7));assert!(!b.helper_permitted());assert!(!a.helper_permitted());
        let c=pool.reserve_with_helper([10,7,0,4],true);
        assert_eq!(c.cpu,Some(3));assert!(!c.helper_permitted());
        assert!(Arc::ptr_eq(&a,&pool.reserve_with_helper([10,7,0,2],true)));
        assert!(!a.helper_permitted());
    }
    #[test]
    fn concurrent_leases_prefer_unused_physical_groups(){
        let pool=ServerCpuPool{mask:None,mask_errno:-1,cpus:vec![0,1,2,3],physical:vec![0,1,2,3],leases:Mutex::new(HashMap::new())};
        let a=pool.reserve_with_helper([10,7,0,2],true);
        let b=pool.reserve_with_helper([10,7,0,3],true);
        assert_eq!((a.cpu,a.helper_cpu,b.cpu,b.helper_cpu),(Some(0),Some(1),Some(2),Some(3)));
        let c=pool.reserve_with_helper([10,7,0,4],true);
        assert_eq!(c.cpu,Some(1));assert!(!a.helper_permitted());assert!(b.helper_permitted());
        let one=ServerCpuPool{mask:None,mask_errno:-1,cpus:vec![0,1],physical:vec![0,0],leases:Mutex::new(HashMap::new())};
        assert!(!one.reserve_with_helper([10,7,0,2],true).helper_permitted());
    }
    #[test]
    fn h3205_game_cannot_reserve_or_keep_a4_helper(){
        let pool=ServerCpuPool{mask:None,mask_errno:-1,cpus:vec![0,1,2,3],physical:vec![0,1,2,3],leases:Mutex::new(HashMap::new())};
        let a=pool.reserve_with_helper([10,7,0,2],true);
        assert!(a.helper_permitted());
        let a_game=pool.reserve_game([10,7,0,2]);
        assert!(Arc::ptr_eq(&a,&a_game));
        assert!(a.helper_permitted()); // Cold Game candidate must not revoke a live Normal.
        a_game.release_helper(); // Actual active Game owner take.
        assert!(!a.helper_permitted());
        let b=pool.reserve_game([10,7,0,3]);
        assert!(!b.helper_permitted());
    }
    #[test]
    fn linux_server_cpu_affinity_single_allowed_or_missing_mask_does_not_reject_leases() {
        for cpus in [vec![7], vec![]] {
            let expected = cpus.first().copied();
            let pool = ServerCpuPool {
                mask: None,
                mask_errno: -1,
                physical:(0..cpus.len()).collect(),
                cpus,
                leases: Mutex::new(HashMap::new()),
            };
            let a = pool.reserve_with_helper([10, 7, 0, 2],false);
            let b = pool.reserve_with_helper([10, 7, 0, 3],false);
            assert_eq!(a.cpu, expected);
            assert_eq!(b.cpu, expected);
            assert_eq!(a.allowed, usize::from(expected.is_some()));
        }
    }
}
