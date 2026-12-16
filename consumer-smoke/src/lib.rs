//! Smallest consumer: proves the guard links and builds as a Skyline NRO.
//! Never installed on a card; build check only.

use ssbu_fs_guard::{file, LogGate, Sink};
use std::io::Write;

static GATE: LogGate = LogGate::new(true);
static EVENTS: Sink = Sink::new("events.log", &GATE);

#[cfg(target_os = "switch")]
#[skyline::main(name = "fs_guard_smoke")]
pub fn main() {
    boot_line();
}

#[cfg(not(target_os = "switch"))]
pub fn main() {
    boot_line();
}

fn boot_line() {
    EVENTS.run(
        || {
            file::create_dir_all("sd:/ultimate/fs_guard_smoke")?;
            let mut f = file::File::append("sd:/ultimate/fs_guard_smoke/events.log")?;
            f.write_all(b"plugin=fs_guard_smoke result=installed\n")?;
            f.sync_all()
        },
        |name, error| {
            #[cfg(target_os = "switch")]
            skyline::println!("[fs_guard_smoke] {name} disabled after filesystem error: {error}");
            #[cfg(not(target_os = "switch"))]
            eprintln!("[fs_guard_smoke] {name} disabled after filesystem error: {error}");
        },
    );
}
