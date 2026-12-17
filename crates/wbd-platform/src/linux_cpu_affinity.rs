//! Current-thread affinity only, on the supported native Linux ABIs.
//! Do not modify the process, Go threads, TUN reader, IRQs or queue affinity.
use std::ffi::{c_int, c_long, c_ulong};
use std::io;

extern "C" {
    fn sched_getaffinity(pid: c_int, bytes: usize, mask: *mut c_ulong) -> c_int;
    fn sched_setaffinity(pid: c_int, bytes: usize, mask: *const c_ulong) -> c_int;
    fn sched_getcpu() -> c_int;
    fn syscall(number: c_long, ...) -> c_long;
}

#[cfg(target_arch = "x86_64")]
const SYS_GETTID: c_long = 186;
#[cfg(target_arch = "aarch64")]
const SYS_GETTID: c_long = 178;
const WORD_BITS: usize = c_ulong::BITS as usize;

pub struct CpuSet {
    words: Vec<c_ulong>,
}

impl CpuSet {
    /// Snapshot the real calling-thread mask, including cgroup/cpuset and
    /// taskset restrictions. Logical CPU IDs need not be contiguous.
    pub fn current() -> io::Result<Self> {
        // Linux rejects a get buffer smaller than its internal mask. Start
        // at cpu_set_t's usual 1024 bits and grow only for that case.
        let mut words = 1024 / WORD_BITS;
        loop {
            let mut mask = vec![0; words];
            let bytes = std::mem::size_of_val(mask.as_slice());
            if unsafe { sched_getaffinity(0, bytes, mask.as_mut_ptr()) } == 0 {
                let set = Self { words: mask };
                return if set.cpus().next().is_some() {
                    Ok(set)
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        "empty CPU affinity",
                    ))
                };
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(22) || words >= 8192 {
                return Err(error);
            }
            words *= 2;
        }
    }

    pub fn cpus(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(i, &word)| {
            (0..WORD_BITS)
                .filter(move |bit| word & (1 << *bit) != 0)
                .map(move |bit| i * WORD_BITS + bit)
        })
    }

    /// Set one member of the observed allowance on the same OS thread that
    /// will run the existing owner. The kernel still enforces its live mask.
    pub fn pin_current(&self, cpu: usize) -> io::Result<()> {
        let index = cpu / WORD_BITS;
        let bit = 1 << (cpu % WORD_BITS);
        if self.words.get(index).is_none_or(|word| word & bit == 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "CPU outside affinity",
            ));
        }
        let mut one = vec![0; self.words.len()];
        one[index] = bit;
        let bytes = std::mem::size_of_val(one.as_slice());
        if unsafe { sched_setaffinity(0, bytes, one.as_ptr()) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

/// Linux thread TID, not Rust's opaque ThreadId or process ID.
pub fn current_tid() -> i64 {
    unsafe { syscall(SYS_GETTID) }
}

/// Actual logical CPU running the caller at this instant; -1 on failure.
pub fn current_cpu() -> i32 {
    unsafe { sched_getcpu() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_server_cpu_affinity_uses_sparse_kernel_mask_and_actual_tid() {
        let sparse = CpuSet {
            words: vec![(1 << 3) | (1 << 7), 1 << 5],
        };
        assert_eq!(sparse.cpus().collect::<Vec<_>>(), vec![3, 7, WORD_BITS + 5]);
        assert_eq!(
            sparse.pin_current(0).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        let parent = current_tid();
        std::thread::spawn(move || {
            let mask = CpuSet::current().unwrap();
            let cpu = mask.cpus().last().unwrap();
            mask.pin_current(cpu).unwrap();
            assert_ne!(current_tid(), parent);
            assert_eq!(current_cpu() as usize, cpu);
            assert_eq!(
                CpuSet::current().unwrap().cpus().collect::<Vec<_>>(),
                vec![cpu]
            );
        })
        .join()
        .unwrap();
    }
}
