# ssbu-fs-guard

MIT. Non-fatal SD-card file I/O for Super Smash Bros. Ultimate 13.0.5 Skyline plugins.

Licence note (2026-12-16): the operator approved that the Deluxe-derived code in this crate (the
auto-abort guard, guarded `File` and failure latch, ported from Online Deluxe v0.10.11) ships under MIT.

On Horizon a failed `nn::fs` call aborts the process unless the thread has auto-abort disabled.
Rust `std::fs` on Switch goes through `nn::fs`, so a full or unplugged card can kill the game from a log write.

- `guard::with(|| ...)`: run a closure with auto-abort disabled on this thread (plain call off Switch). Also covers direct `nn::fs::*` calls.
- `file::File`, `file::ReadDir` and `file::{create_dir_all, write, rename, ...}`: `std::fs` wrappers that run inside the guard.
- `latch::{FailureLatch, LogGate, Sink}`: stop an output after its first error, and a process-wide logging-off switch. `Sink::new(name, &GATE)` is optional diagnostics; `Sink::essential(name)` (settings and config saves) ignores the gate and the SD safe mode.
- `sd_safe_mode=auto|on|off` (default `auto`): at first use the crate asks the game's SDK for the SD speed mode (`nn::fs::GetSdCardSpeedMode`, found at run time with `nn::ro::LookupSymbol`; a missing symbol or failed call is `Unknown` and changes nothing), caches it, and in `auto` treats Identification, DefaultSpeed, HighSpeed, Sdr12 and Sdr25 (the modes a failing or 1-bit link falls back to) as degraded; Sdr50, Sdr104 and Ddr50 are healthy. Degraded (or `on`) turns every `LogGate` off; `off` never does. `sd_status()` returns the speed, `degraded`, the mode and `quiet`, so a plugin can show a one-time "SD link degraded, logging paused" notice. `safe_mode_from_config(text)` reads the `sd_safe_mode=` key from the plugin's own `config.ini`; call `set_safe_mode` with it at boot.

```rust
static GATE: LogGate = LogGate::new(true);
static EVENTS: Sink = Sink::new("events.log", &GATE);
static SETTINGS: Sink = Sink::essential("settings.ini");

set_safe_mode(safe_mode_from_config(&file::read_to_string(CONFIG).unwrap_or_default()));
EVENTS.run(|| { let mut f = File::append(LOG)?; f.write_all(b"line\n") }, |name, e| {
    skyline::println!("[plugin] {name} disabled after filesystem error: {e}");
});
```

Imports on Switch: `nn::fs::ScopedAutoAbortDisabler` constructor and `nn::fs::SetCurrentThreadFsContext` (guard), `nn::ro::LookupSymbol` (SD speed). Verified for 13.0.5 only.

```text
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --no-default-features
(cd consumer-smoke && cargo skyline build --release)
```

Depend on it by git rev or tag: `ssbu-fs-guard = { git = "https://git.syntaxbyexample.com/intpa/ssbu-fs-guard", tag = "v0.1.0" }`.
