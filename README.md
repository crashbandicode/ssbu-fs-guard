# ssbu-fs-guard

MIT. Non-fatal SD-card file I/O for Super Smash Bros. Ultimate 13.0.5 Skyline plugins.

On Horizon a failed `nn::fs` call aborts the process unless the thread has auto-abort disabled.
Rust `std::fs` on Switch goes through `nn::fs`, so a full or unplugged card can kill the game from a log write.

- `guard::with(|| ...)`: run a closure with auto-abort disabled on this thread (plain call off Switch). Also covers direct `nn::fs::*` calls.
- `file::File` and `file::{create_dir_all, write, rename, ...}`: `std::fs` wrappers that run inside the guard.
- `latch::{FailureLatch, LogGate, Sink}`: stop an output after its first error, and a process-wide logging-off switch.

Imports two game symbols on Switch (`ScopedAutoAbortDisabler` constructor, `SetCurrentThreadFsContext`); verified for 13.0.5 only.

```text
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --no-default-features
(cd consumer-smoke && cargo skyline build --release)
```

Depend on it by git rev: `ssbu-fs-guard = { git = "https://git.syntaxbyexample.com/intpa/ssbu-fs-guard", rev = "<sha>" }`.
