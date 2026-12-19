//! b176. newlib delegates pthread_detach to a weak symbol absent in libnx.
//! As in bevy-horizon, reclaim the stack and handle only after kernel exit.
//! Thread creation itself calls this code, so it cannot allocate or wait.
use core::ffi::{c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::*};

struct Pending<const N: usize> {
    slots: [AtomicPtr<c_void>; N],
    collecting: AtomicBool,
}

impl<const N: usize> Pending<N> {
    const fn new() -> Self {
        Self {
            slots: [const { AtomicPtr::new(null_mut()) }; N],
            collecting: AtomicBool::new(false),
        }
    }

    fn insert(&self, thread: *mut c_void) -> bool {
        self.slots.iter().any(|slot| {
            slot.compare_exchange(null_mut(), thread, Release, Relaxed)
                .is_ok()
        })
    }

    fn collect(&self, mut finished: impl FnMut(*mut c_void) -> bool) {
        // One reader owns all nonempty slots. Producers only fill empty ones.
        if self.collecting.swap(true, Acquire) {
            return;
        }
        for slot in &self.slots {
            let thread = slot.load(Acquire);
            if !thread.is_null() && finished(thread) {
                slot.store(null_mut(), Release);
            }
        }
        self.collecting.store(false, Release);
    }
}

static PENDING: Pending<256> = Pending::new();
static QUEUED: AtomicU32 = AtomicU32::new(0);
static CLOSED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static FULL: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" {
    fn svcWaitSynchronization(index: *mut i32, handles: *const u32, count: i32, ns: u64) -> u32;
    fn threadClose(thread: *mut c_void) -> u32;
    fn __libnx_free(ptr: *mut c_void);
}

/// # Safety
/// newlib transfers a valid, uniquely owned libnx pthread here, never joined again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __syscall_thread_detach(thread: *mut c_void) -> c_int {
    if thread.is_null() || thread.addr() == usize::MAX {
        return 0;
    }
    if !PENDING.insert(thread) {
        collect();
        if !PENDING.insert(thread) {
            FULL.fetch_add(1, Relaxed);
            return 11; // EAGAIN
        }
    }
    QUEUED.fetch_add(1, Relaxed);
    0
}

pub fn collect() {
    PENDING.collect(|ptr| {
        // libnx __pthread_t starts with Thread, whose first field is Handle.
        // A zero timeout leaves active threads (including this caller) alone.
        let handle = unsafe { ptr.cast::<u32>().read() };
        let mut index = 0;
        if unsafe { svcWaitSynchronization(&mut index, &handle, 1, 0) } != 0 {
            return false;
        }
        // Match __syscall_thread_join. Never retry a partially failed close.
        if unsafe { threadClose(ptr) } == 0 {
            unsafe { __libnx_free(ptr) };
            CLOSED.fetch_add(1, Relaxed);
        } else {
            FAILED.fetch_add(1, Relaxed);
        }
        true
    });
}

pub fn totals() -> (u32, u32, u32, u32) {
    (
        QUEUED.load(Relaxed),
        CLOSED.load(Relaxed),
        FAILED.load(Relaxed),
        FULL.load(Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_threads_keep_their_slot_until_exit() {
        let pending = Pending::<1>::new();
        let a = core::ptr::dangling_mut::<c_void>();
        assert!(pending.insert(a));
        pending.collect(|_| false);
        assert!(!pending.insert(a));
        pending.collect(|p| {
            assert_eq!(p, a);
            pending.collect(|_| panic!("nested collection"));
            true
        });
        pending.collect(|_| panic!("double close"));
        assert!(pending.insert(a));
    }

    #[test]
    fn concurrent_collectors_never_close_twice() {
        let pending = Pending::<8>::new();
        let closed = AtomicU32::new(0);
        let reap = || {
            pending.collect(|_| {
                closed.fetch_add(1, Relaxed);
                true
            })
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..500 {
                        while !pending.insert(core::ptr::dangling_mut::<c_void>()) {
                            reap();
                            std::thread::yield_now();
                        }
                        reap();
                    }
                });
            }
        });
        reap();
        assert_eq!(closed.load(Relaxed), 2000);
    }
}
