//! Disable nn::fs auto-abort only around a plugin-owned filesystem operation.
//!
//! On Horizon a failed `nn::fs` call aborts the process unless the calling
//! thread's FsContext selects a non-abort policy. Rust `std::fs` on Switch
//! goes through `nn::fs`, so a failed write or flush kills the game. This
//! module installs the SDK's all-return policy for the duration of a closure.
//!
//! On non-Switch targets the guard compiles to a plain call, so host tests run
//! the same code paths.

#[cfg(target_os = "switch")]
mod switch {
    use std::{ffi::c_void, mem::MaybeUninit};

    extern "C" {
        #[link_name = "_ZN2nn2fs23ScopedAutoAbortDisablerC1Ev"]
        fn disabler_init(this: *mut *const c_void);
        #[link_name = "_ZN2nn2fs25SetCurrentThreadFsContextEPKNS0_9FsContextE"]
        fn restore_context(context: *const c_void);
    }

    // In Smash 13.0.5 the SDK constructor saves its previous FsContext in the
    // one pointer-sized field of this object, then installs the all-return
    // policy in the current thread's TLS. The destructor is inlined in the
    // SDK, so restore through the exported TLS setter.
    pub(super) struct Restore(*const c_void);

    impl Restore {
        pub(super) fn enter() -> Self {
            let mut previous = MaybeUninit::uninit();
            // SAFETY: the 13.0.5 constructor initialises exactly one context
            // pointer through its `this` argument.
            unsafe {
                disabler_init(previous.as_mut_ptr());
                Self(previous.assume_init())
            }
        }
    }

    impl Drop for Restore {
        fn drop(&mut self) {
            // SAFETY: the saved SDK context belongs to this same thread.
            unsafe { restore_context(self.0) };
        }
    }
}

/// Run a synchronous, plugin-owned FS operation with auto-abort disabled on
/// this thread. Do not call into the game or other plugins inside `operation`.
pub fn with<T>(operation: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "switch")]
    let _restore = switch::Restore::enter();
    operation()
}

#[cfg(test)]
mod tests {
    #[test]
    fn with_returns_the_closure_value() {
        assert_eq!(super::with(|| 41 + 1), 42);
    }
}
