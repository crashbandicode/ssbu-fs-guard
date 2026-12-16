//! Non-fatal SD-card file I/O for Super Smash Bros. Ultimate (13.0.5) plugins.
//!
//! * [`guard::with`]: run a closure with `nn::fs` auto-abort disabled on this
//!   thread (no-op off Switch).
//! * [`file`]: `File` and `std::fs`-shaped helpers that run inside the guard.
//! * [`latch`]: [`FailureLatch`], [`LogGate`] and [`Sink`]: stop an output
//!   after its first error, and a process-wide logging-off switch.
//! * [`sd`]: `sd_safe_mode=auto|on|off`; optional sinks stay off while the SD
//!   link is degraded. [`sd_status`] reports the speed mode.
//!
//! No dependencies. On Switch the crate imports two `nn::fs` symbols
//! (`guard.rs`) and looks up one more at run time (`sd.rs`).

pub mod file;
pub mod guard;
pub mod latch;
pub mod sd;

pub use file::File;
pub use guard::with;
pub use latch::{FailureLatch, LogGate, Sink};
pub use sd::{
    parse_safe_mode, safe_mode_from_config, sd_status, set_safe_mode, SafeMode, SdSpeed, SdStatus,
};
