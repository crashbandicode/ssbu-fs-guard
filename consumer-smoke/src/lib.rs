//! Smallest consumer: proves the guard links, and shows the intended pattern.
//! Never installed on a card; build and Eden check only.
//!
//! Pattern: read the plugin's own config, set `sd_safe_mode`, write the
//! optional diagnostic line through a `Sink` (off while the SD link is
//! degraded) and a settings-style line through an essential `Sink`.

use ssbu_fs_guard::{file, safe_mode_from_config, sd_status, set_safe_mode, LogGate, Sink};
use std::io::Write;

const DIR: &str = "sd:/ultimate/fs_guard_smoke";
const CONFIG: &str = "sd:/ultimate/fs_guard_smoke/config.ini";
const EVENTS_LOG: &str = "sd:/ultimate/fs_guard_smoke/events.log";
const STATE_LOG: &str = "sd:/ultimate/fs_guard_smoke/state.log";

static GATE: LogGate = LogGate::new(true);
static EVENTS: Sink = Sink::new("events.log", &GATE);
static STATE: Sink = Sink::essential("state.log");

/// Trace anchor for Eden `trace.*`. Arguments (x0..x4):
/// speed = `SdSpeed` discriminant (0 Unknown, 1 Identification, 2 DefaultSpeed,
/// 3 HighSpeed, 4 Sdr12, 5 Sdr25, 6 Sdr50, 7 Sdr104, 8 Ddr50), degraded,
/// quiet, optional sink ready, safe mode (0 auto, 1 on, 2 off), raw SDK mode
/// (x5; 0xffffffff when the query gave none).
#[no_mangle]
#[inline(never)]
pub extern "C" fn smoke_report(
    speed: u32,
    degraded: u32,
    quiet: u32,
    optional_ready: u32,
    mode: u32,
    raw: u32,
) -> u32 {
    std::hint::black_box(speed ^ degraded ^ quiet ^ optional_ready ^ mode ^ raw)
}

#[cfg(target_os = "switch")]
#[skyline::main(name = "fs_guard_smoke")]
pub fn main() {
    boot_line();
}

#[cfg(not(target_os = "switch"))]
pub fn main() {
    boot_line();
}

fn say(message: &str) {
    #[cfg(target_os = "switch")]
    skyline::println!("[fs_guard_smoke] {message}");
    #[cfg(not(target_os = "switch"))]
    eprintln!("[fs_guard_smoke] {message}");
}

fn boot_line() {
    // A missing config is normal: it means `auto`.
    let config = file::read_to_string(CONFIG).unwrap_or_default();
    set_safe_mode(safe_mode_from_config(&config));

    let status = sd_status();
    let optional_ready = EVENTS.ready();
    let line = format!(
        "plugin=fs_guard_smoke build={} sd_raw={} sd_speed={} degraded={} sd_safe_mode={} quiet={} optional_sink_ready={}\n",
        env!("BUILD_COMMIT"),
        status.raw.map_or_else(|| "none".to_string(), |raw| raw.to_string()),
        status.speed.name(),
        status.degraded,
        status.safe_mode.name(),
        status.quiet,
        optional_ready
    );
    say(line.trim_end());
    smoke_report(
        status.speed as u32,
        u32::from(status.degraded),
        u32::from(status.quiet),
        u32::from(optional_ready),
        status.safe_mode as u32,
        status.raw.unwrap_or(u32::MAX),
    );

    // The essential sink always records the decision; the optional one only when not quiet.
    STATE.run(|| write_line(STATE_LOG, &line), report);
    EVENTS.run(|| write_line(EVENTS_LOG, &line), report);
}

fn write_line(path: &str, line: &str) -> std::io::Result<()> {
    file::create_dir_all(DIR)?;
    let mut f = file::File::append(path)?;
    f.write_all(line.as_bytes())?;
    f.sync_all()
}

fn report(name: &'static str, error: &std::io::Error) {
    say(&format!("{name} disabled after filesystem error: {error}"));
}
