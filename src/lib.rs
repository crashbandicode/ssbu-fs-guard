//! Non-fatal SD-card file I/O for Super Smash Bros. Ultimate (13.0.5) plugins.
//!
//! * [`guard::with`]: run a closure with `nn::fs` auto-abort disabled on this
//!   thread (no-op off Switch).
//! * [`file`]: `File` and `std::fs`-shaped helpers that run inside the guard.
//! * [`latch`]: [`FailureLatch`], [`LogGate`] and [`Sink`]: stop an output
//!   after its first error, and a process-wide logging-off switch.
//!
//! The crate has no dependencies. On Switch the guard imports two `nn::fs`
//! symbols from the game (resolved when the plugin NRO loads); see `guard.rs`.

pub mod file;
pub mod guard;
pub mod latch;

pub use file::File;
pub use guard::with;
pub use latch::{FailureLatch, LogGate, Sink};
