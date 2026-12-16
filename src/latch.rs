//! Process-lifetime failure latch and logging gate for a diagnostic output.

use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};

/// Stops one output after its first I/O error. `const`-constructible, so it
/// lives in a `static`.
pub struct FailureLatch(AtomicBool);

impl FailureLatch {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub fn failed(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Run `operation` unless `enabled` is false or the latch already tripped.
    /// The first error trips the latch and calls `report` exactly once.
    /// Returns `None` when the operation was skipped.
    pub fn attempt<T>(
        &self,
        enabled: bool,
        operation: impl FnOnce() -> io::Result<T>,
        report: impl FnOnce(&io::Error),
    ) -> Option<io::Result<T>> {
        if !enabled || self.failed() {
            return None;
        }
        let result = operation();
        if let Err(error) = &result {
            if !self.0.swap(true, Ordering::AcqRel) {
                report(error);
            }
        }
        Some(result)
    }
}

impl Default for FailureLatch {
    fn default() -> Self {
        Self::new()
    }
}

/// Process-wide "logging off" switch. A plugin sets it from its own
/// preference (for example a `logging=off` setting) before the first write.
pub struct LogGate(AtomicBool);

impl LogGate {
    /// `initial` is the state before the preference is read.
    pub const fn new(initial: bool) -> Self {
        Self(AtomicBool::new(initial))
    }

    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.0.store(enabled, Ordering::Release);
    }
}

/// A named output: a gate shared by the plugin plus its own latch.
///
/// ```ignore
/// static GATE: LogGate = LogGate::new(false);
/// static EVENTS: Sink = Sink::new("events.log", &GATE);
/// EVENTS.run(|| { let mut f = File::create(path)?; f.write_all(b"x") }, |name, e| {
///     skyline::println!("[plugin] {name} disabled after filesystem error: {e}");
/// });
/// ```
pub struct Sink {
    name: &'static str,
    gate: &'static LogGate,
    latch: FailureLatch,
}

impl Sink {
    pub const fn new(name: &'static str, gate: &'static LogGate) -> Self {
        Self {
            name,
            gate,
            latch: FailureLatch::new(),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// True when the gate is on and this sink has not failed.
    pub fn ready(&self) -> bool {
        self.gate.enabled() && !self.latch.failed()
    }

    pub fn failed(&self) -> bool {
        self.latch.failed()
    }

    /// Run a guarded operation for this sink. The operation runs inside the
    /// auto-abort guard. `report(name, error)` is called once, on first failure.
    pub fn run<T>(
        &self,
        operation: impl FnOnce() -> io::Result<T>,
        report: impl FnOnce(&'static str, &io::Error),
    ) -> Option<io::Result<T>> {
        let name = self.name;
        self.latch.attempt(
            self.gate.enabled(),
            || crate::guard::with(operation),
            |error| report(name, error),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn failed_sink_reports_once_and_skips_later_writes() {
        let sink = FailureLatch::new();
        let calls = Cell::new(0);
        let reports = Cell::new(0);
        let write = || {
            calls.set(calls.get() + 1);
            Err::<(), _>(io::Error::other("injected write failure"))
        };
        let report = |error: &io::Error| {
            assert_eq!(error.to_string(), "injected write failure");
            reports.set(reports.get() + 1);
        };
        assert!(sink.attempt(false, write, report).is_none());
        assert!(!sink.failed());
        assert!(matches!(sink.attempt(true, write, report), Some(Err(_))));
        assert!(sink.attempt(true, write, report).is_none());
        assert_eq!((calls.get(), reports.get()), (1, 1));
        assert!(matches!(
            FailureLatch::new().attempt(true, || Ok(7), report),
            Some(Ok(7))
        ));
    }

    #[test]
    fn sink_honours_gate_and_latch() {
        static GATE: LogGate = LogGate::new(false);
        static SINK: Sink = Sink::new("t.log", &GATE);
        let reports = Cell::new(0);
        assert!(!SINK.ready());
        assert!(SINK
            .run(|| Ok(1), |_, _| reports.set(reports.get() + 1))
            .is_none());
        GATE.set_enabled(true);
        assert!(SINK.ready());
        assert!(matches!(
            SINK.run(|| Ok(1), |_, _| reports.set(reports.get() + 1)),
            Some(Ok(1))
        ));
        assert!(matches!(
            SINK.run(
                || Err::<(), _>(io::Error::other("boom")),
                |name, _| {
                    assert_eq!(name, "t.log");
                    reports.set(reports.get() + 1);
                }
            ),
            Some(Err(_))
        ));
        assert!(SINK.failed() && !SINK.ready());
        assert!(SINK.run(|| Ok(2), |_, _| reports.set(99)).is_none());
        assert_eq!(reports.get(), 1);
    }
}
