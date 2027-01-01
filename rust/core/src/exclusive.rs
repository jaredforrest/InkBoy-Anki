//! Nonblocking exclusive access to firmware state owned by a single task.
//!
//! A second caller receives `None` rather than blocking a higher-priority
//! FreeRTOS task or creating overlapping mutable references.
use core::{
    cell::UnsafeCell,
    marker::PhantomData,
    ops::{Deref, DerefMut},
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) struct Exclusive<T> {
    taken: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: The atomic acquisition flag is the only way to access the cell;
// transferring ownership between tasks additionally requires T: Send.
unsafe impl<T: Send> Sync for Exclusive<T> {}

impl<T> Exclusive<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self {
            taken: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    pub(crate) fn try_lock(&self) -> Option<Guard<'_, T>> {
        self.taken
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Guard(self, PhantomData))
    }
}

pub(crate) struct Guard<'a, T>(&'a Exclusive<T>, PhantomData<&'a mut T>);

impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: A guard exists only while the acquisition flag is held.
        unsafe { &*self.0.value.get() }
    }
}

impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: The flag excludes all other guards, and self is borrowed exclusively.
        unsafe { &mut *self.0.value.get() }
    }
}

impl<T> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        self.0.taken.store(false, Ordering::Release);
    }
}

/// Short, non-reentrant critical section for copying or changing application
/// state. On the target the SDK disables local interrupts and locks both cores.
/// Closures must never perform I/O, sleep or call another Critical::with.
pub(crate) struct Critical<T> {
    #[cfg(not(target_arch = "xtensa"))]
    inner: Exclusive<T>,
    #[cfg(target_arch = "xtensa")]
    inner: UnsafeCell<T>,
    #[cfg(target_arch = "xtensa")]
    taken: AtomicBool,
}

#[cfg(target_arch = "xtensa")]
unsafe extern "C" {
    fn inkboy_state_lock();
    fn inkboy_state_unlock();
}

// SAFETY: The SDK spinlock serializes every access on the target. Host access
// uses the atomic Exclusive guard. T must be safe to transfer between tasks.
unsafe impl<T: Send> Sync for Critical<T> {}

impl<T> Critical<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self {
            #[cfg(not(target_arch = "xtensa"))]
            inner: Exclusive::new(value),
            #[cfg(target_arch = "xtensa")]
            inner: UnsafeCell::new(value),
            #[cfg(target_arch = "xtensa")]
            taken: AtomicBool::new(false),
        }
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        #[cfg(not(target_arch = "xtensa"))]
        {
            let mut guard = loop {
                if let Some(guard) = self.inner.try_lock() {
                    break guard;
                }
                core::hint::spin_loop();
            };
            f(&mut guard)
        }
        #[cfg(target_arch = "xtensa")]
        {
            struct Unlock<'a>(&'a AtomicBool);
            impl Drop for Unlock<'_> {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Relaxed);
                    // SAFETY: Created only after acquiring the SDK lock.
                    unsafe {
                        inkboy_state_unlock();
                    }
                }
            }
            // SAFETY: The SDK lock excludes concurrent and interrupt access.
            unsafe {
                inkboy_state_lock();
            }
            // ESP-IDF permits recursive acquisition on the same core. Prevent
            // that from creating a second mutable borrow of this particular cell.
            if self.taken.swap(true, Ordering::Relaxed) {
                // SAFETY: Balance only this recursive acquisition, leaving the outer borrow and its guard intact.
                unsafe {
                    inkboy_state_unlock();
                }
                panic!("recursive critical state access");
            }
            let _unlock = Unlock(&self.taken);
            // SAFETY: The SDK lock excludes other tasks and the taken flag excludes nested access on this core.
            f(unsafe { &mut *self.inner.get() })
        }
    }
}
#[cfg(test)]
mod tests {
    use super::Exclusive;

    #[test]
    fn exclusive_access_and_release() {
        let state = Exclusive::new(0);
        let mut guard = state.try_lock().unwrap();
        *guard = 42;
        assert!(state.try_lock().is_none());
        drop(guard);
        assert_eq!(*state.try_lock().unwrap(), 42);
    }
}
