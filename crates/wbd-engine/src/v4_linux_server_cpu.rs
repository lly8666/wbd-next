//! Placement for the already existing Linux server TX/inner TCP owner.
//! Shared TUN dispatch, carrier RX and client scheduling are unchanged.
use std::collections::HashMap;
use std::io::Write;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, Weak};
use wbd_platform::linux_cpu_affinity::{self, CpuSet};

pub(crate) struct ServerCpuPool {
    mask: Option<Arc<CpuSet>>,
    mask_errno: i32,
    cpus: Vec<usize>,
    leases: Mutex<HashMap<[u8; 4], Weak<ServerCpu>>>,
}

impl ServerCpuPool {
    pub(crate) fn current() -> Self {
        let (mask, mask_errno) = match CpuSet::current() {
            Ok(mask) => (Some(Arc::new(mask)), 0),
            Err(e) => (None, e.raw_os_error().unwrap_or(-1)),
        };
        let cpus = mask
            .as_ref()
            .map_or_else(Vec::new, |mask| mask.cpus().collect());
        Self {
            mask,
            mask_errno,
            cpus,
            leases: Mutex::new(HashMap::new()),
        }
    }

    /// Only called after Go TLS and the exact native IPv4 inner-lease bind.
    /// A live replacement retains the existing allocation for that /32.
    /// Different leases receive distinct CPUs until the allowed set is full.
    pub(crate) fn reserve(&self, lease: [u8; 4]) -> Arc<ServerCpu> {
        let mut leases = self.leases.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = leases.get(&lease).and_then(Weak::upgrade) {
            return existing;
        }
        let mut load = vec![0usize; self.cpus.len()];
        leases.retain(|_, existing| {
            let Some(owner) = existing.upgrade() else {
                return false;
            };
            if let Some(index) = owner.slot {
                load[index] += 1;
            }
            true
        });
        let slot = load
            .iter()
            .enumerate()
            .min_by_key(|&(_, n)| n)
            .map(|(i, _)| i);
        let placed = Arc::new(ServerCpu {
            mask: self.mask.clone(),
            mask_errno: self.mask_errno,
            slot,
            lease,
            allowed: self.cpus.len(),
            cpu: slot.map(|i| self.cpus[i]),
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
}

impl ServerCpu {
    pub(super) fn helper(self:&Arc<Self>,mode:&str)->Option<impl FnOnce()->bool+Send+'static>{
        if !cfg!(target_os="linux")||self.allowed<2||std::env::var("WBD_H3154").as_deref()!=Ok(mode){return None}
        let mask=self.mask.clone()?;
        let main=self.cpu?;
        let other=mask.cpus().find(|&c|c!=main)?;
        Some(move||{
            if mask.pin_current(other).is_err(){return false}
            let actual=linux_cpu_affinity::current_cpu();
            eprintln!("H3154_PIN main={main} helper={other} actual={actual}");
            actual==other as i32
        })
    }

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
        if !cfg!(target_os="linux")||self.allowed<3||std::env::var("WBD_H3154").as_deref()!=Ok("A")||std::env::var("WBD_H3183_FEC_HELPER").as_deref()!=Ok("1"){return None}
        let mask=self.mask.clone()?;
        let main=self.cpu?;
        let owner_helper=mask.cpus().find(|&c|c!=main)?;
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
    fn report(&self, phase: &'static str) {
        // Go and Rust share the diagnostics FD. Format first, so a single
        // short write cannot be torn by a concurrent FEC/admission log.
        let line = format!(
            "WBD_LINUX_SERVER_CPU phase={} lease={}/32 generation={} carrier={} worker=tx tid={} allowed={} chosen_cpu={} actual_cpu={} status={} errno={}\n",
            phase, Ipv4Addr::from(self.owner.lease), self.generation, self.carrier,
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
    fn linux_server_cpu_affinity_spreads_leases_and_keeps_live_replacement() {
        let pool = ServerCpuPool {
            mask: None,
            mask_errno: -1,
            cpus: vec![2, 7, 11],
            leases: Mutex::new(HashMap::new()),
        };
        let a = pool.reserve([10, 7, 0, 2]);
        let b = pool.reserve([10, 7, 0, 3]);
        let a_replacement = pool.reserve([10, 7, 0, 2]);
        let c = pool.reserve([10, 7, 0, 4]);
        assert_eq!([a.cpu, b.cpu, c.cpu], [Some(2), Some(7), Some(11)]);
        assert!(Arc::ptr_eq(&a, &a_replacement));
        let d = pool.reserve([10, 7, 0, 5]);
        assert_eq!(d.cpu, Some(2)); // larger than the allowed set
        drop(b);
        assert_eq!(pool.reserve([10, 7, 0, 6]).cpu, Some(7));
        drop(a);
        assert_eq!(pool.reserve([10, 7, 0, 2]).cpu, a_replacement.cpu);
    }

    #[test]
    fn linux_server_cpu_affinity_single_allowed_or_missing_mask_does_not_reject_leases() {
        for cpus in [vec![7], vec![]] {
            let expected = cpus.first().copied();
            let pool = ServerCpuPool {
                mask: None,
                mask_errno: -1,
                cpus,
                leases: Mutex::new(HashMap::new()),
            };
            let a = pool.reserve([10, 7, 0, 2]);
            let b = pool.reserve([10, 7, 0, 3]);
            assert_eq!(a.cpu, expected);
            assert_eq!(b.cpu, expected);
            assert_eq!(a.allowed, usize::from(expected.is_some()));
        }
    }
}
