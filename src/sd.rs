//! `sd_safe_mode`: keep optional diagnostic output off while the SD link is degraded.
//!
//! A failing card reader can fall back from SDR104 to a slower mode (the erpt
//! field `MicroSDSpeedMode`). The crate asks the game's SDK once, at first use,
//! through `nn::ro::LookupSymbol` (resolved at run time, never linked), caches
//! the answer and never queries again. A missing symbol or a failed call is
//! `Unknown`, which changes nothing.
//!
//! Policy (`sd_safe_mode=auto|on|off`, default `auto`):
//! * `auto`: quiet for Identification, DefaultSpeed, HighSpeed, Sdr12 and Sdr25
//!   (a failing or 1-bit link's fallback modes). Sdr50, Sdr104 and Ddr50 are healthy.
//! * `on`: always quiet. `off`: never quiet.
//!
//! Quiet turns every [`crate::latch::LogGate`] off. Essential sinks
//! (settings and config saves) ignore it.

use std::sync::atomic::{AtomicU32, Ordering};

/// Mangled name of `nn::fs::GetSdCardSpeedMode(nn::fs::SdCardSpeedMode*)`,
/// an exported function of the 13.0.5 `sdk` module.
pub const SPEED_MODE_SYMBOL: &str = "_ZN2nn2fs18GetSdCardSpeedModeEPNS0_15SdCardSpeedModeE";

/// SD bus speed as the SDK reports it. Raw values follow Atmosphere's
/// `fs::SdCardSpeedMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdSpeed {
    Unknown,
    Identification,
    DefaultSpeed,
    HighSpeed,
    Sdr12,
    Sdr25,
    Sdr50,
    Sdr104,
    Ddr50,
}

impl SdSpeed {
    pub fn from_raw(raw: u32) -> Self {
        match raw {
            0 => Self::Identification,
            1 => Self::DefaultSpeed,
            2 => Self::HighSpeed,
            3 => Self::Sdr12,
            4 => Self::Sdr25,
            5 => Self::Sdr50,
            6 => Self::Sdr104,
            7 => Self::Ddr50,
            _ => Self::Unknown,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Identification => "Identification",
            Self::DefaultSpeed => "DefaultSpeed",
            Self::HighSpeed => "HighSpeed",
            Self::Sdr12 => "Sdr12",
            Self::Sdr25 => "Sdr25",
            Self::Sdr50 => "Sdr50",
            Self::Sdr104 => "Sdr104",
            Self::Ddr50 => "Ddr50",
        }
    }

    /// The modes a failing or 1-bit link falls back to. Sdr50, Sdr104 and Ddr50
    /// are healthy (a slower 4-bit card can negotiate Sdr50 or Ddr50);
    /// Unknown changes nothing.
    pub fn is_degraded(self) -> bool {
        matches!(
            self,
            Self::Identification
                | Self::DefaultSpeed
                | Self::HighSpeed
                | Self::Sdr12
                | Self::Sdr25
        )
    }

    fn code(self) -> u32 {
        self as u32
    }

    fn from_code(code: u32) -> Self {
        const ALL: [SdSpeed; 9] = [
            SdSpeed::Unknown,
            SdSpeed::Identification,
            SdSpeed::DefaultSpeed,
            SdSpeed::HighSpeed,
            SdSpeed::Sdr12,
            SdSpeed::Sdr25,
            SdSpeed::Sdr50,
            SdSpeed::Sdr104,
            SdSpeed::Ddr50,
        ];
        ALL.get(code as usize).copied().unwrap_or(Self::Unknown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafeMode {
    Auto,
    On,
    Off,
}

impl SafeMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

/// Parse the value of an `sd_safe_mode` key. Case and surrounding space are ignored.
pub fn parse_safe_mode(value: &str) -> Option<SafeMode> {
    let value = value.trim();
    [SafeMode::Auto, SafeMode::On, SafeMode::Off]
        .into_iter()
        .find(|mode| value.eq_ignore_ascii_case(mode.name()))
}

/// Find `sd_safe_mode=<auto|on|off>` in a plugin's config text (`key=value`
/// lines; `#` and `;` start comments). The first valid line wins; a missing or
/// invalid key gives `Auto`.
pub fn safe_mode_from_config(text: &str) -> SafeMode {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("sd_safe_mode") {
                if let Some(mode) = parse_safe_mode(value) {
                    return mode;
                }
            }
        }
    }
    SafeMode::Auto
}

/// Pure policy: is optional logging quiet for this mode and speed?
pub fn decide(mode: SafeMode, speed: SdSpeed) -> bool {
    match mode {
        SafeMode::On => true,
        SafeMode::Off => false,
        SafeMode::Auto => speed.is_degraded(),
    }
}

/// What a plugin can read to show a one-time notice such as
/// "SD link degraded, logging paused".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SdStatus {
    pub speed: SdSpeed,
    /// The raw SDK mode value, when the query succeeded.
    pub raw: Option<u32>,
    pub degraded: bool,
    pub safe_mode: SafeMode,
    /// Optional diagnostic sinks are off.
    pub quiet: bool,
}

const SPEED_UNSET: u32 = u32::MAX;
static SPEED: AtomicU32 = AtomicU32::new(SPEED_UNSET);
static RAW: AtomicU32 = AtomicU32::new(u32::MAX);
// 0 auto, 1 on, 2 off.
static MODE: AtomicU32 = AtomicU32::new(0);

/// Set the policy, normally from `safe_mode_from_config` at boot.
pub fn set_safe_mode(mode: SafeMode) {
    MODE.store(mode as u32, Ordering::Release);
}

pub fn safe_mode() -> SafeMode {
    match MODE.load(Ordering::Acquire) {
        1 => SafeMode::On,
        2 => SafeMode::Off,
        _ => SafeMode::Auto,
    }
}

/// The cached SD speed; the first call asks the SDK (inside the guard).
pub fn speed() -> SdSpeed {
    let cached = SPEED.load(Ordering::Acquire);
    if cached != SPEED_UNSET {
        return SdSpeed::from_code(cached);
    }
    let (detected, raw) = crate::guard::with(detect);
    RAW.store(raw, Ordering::Release);
    SPEED.store(detected.code(), Ordering::Release);
    detected
}

pub fn sd_status() -> SdStatus {
    let safe_mode = safe_mode();
    let speed = speed();
    let raw = RAW.load(Ordering::Acquire);
    SdStatus {
        speed,
        raw: (raw != u32::MAX).then_some(raw),
        degraded: speed.is_degraded(),
        safe_mode,
        quiet: decide(safe_mode, speed),
    }
}

/// True when optional output must stay off. `on` and `off` never query the SDK.
pub fn quiet() -> bool {
    match safe_mode() {
        SafeMode::On => true,
        SafeMode::Off => false,
        SafeMode::Auto => speed().is_degraded(),
    }
}

#[cfg(target_os = "switch")]
fn detect() -> (SdSpeed, u32) {
    use std::ffi::{c_char, c_void};

    #[repr(C)]
    struct NnResult(u32);

    extern "C" {
        #[link_name = "_ZN2nn2ro12LookupSymbolEPmPKc"]
        fn lookup_symbol(out: *mut usize, name: *const c_char) -> NnResult;
    }

    let mut address = 0usize;
    let name = c"_ZN2nn2fs18GetSdCardSpeedModeEPNS0_15SdCardSpeedModeE";
    // SAFETY: LookupSymbol writes one address; a non-zero result leaves it unused.
    let found = unsafe { lookup_symbol(&mut address, name.as_ptr()) };
    if found.0 != 0 || address == 0 {
        return (SdSpeed::Unknown, u32::MAX);
    }
    // SAFETY: the symbol is the SDK's `Result GetSdCardSpeedMode(SdCardSpeedMode*)`.
    let get: extern "C" fn(*mut u32) -> NnResult =
        unsafe { std::mem::transmute::<*const c_void, _>(address as *const c_void) };
    let mut raw = u32::MAX;
    if get(&mut raw).0 != 0 {
        return (SdSpeed::Unknown, u32::MAX);
    }
    (SdSpeed::from_raw(raw), raw)
}

#[cfg(not(target_os = "switch"))]
fn detect() -> (SdSpeed, u32) {
    (SdSpeed::Unknown, u32::MAX)
}

#[cfg(test)]
pub(crate) fn set_speed_for_test(speed: Option<SdSpeed>) {
    SPEED.store(speed.map_or(SPEED_UNSET, SdSpeed::code), Ordering::Release);
    RAW.store(u32::MAX, Ordering::Release);
}

#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    const SPEEDS: [SdSpeed; 4] = [
        SdSpeed::Sdr104,
        SdSpeed::HighSpeed,
        SdSpeed::DefaultSpeed,
        SdSpeed::Unknown,
    ];

    #[test]
    fn policy_matrix() {
        // (mode, [Sdr104, HighSpeed, DefaultSpeed, Unknown]) -> quiet
        let table = [
            (SafeMode::Auto, [false, true, true, false]),
            (SafeMode::On, [true, true, true, true]),
            (SafeMode::Off, [false, false, false, false]),
        ];
        for (mode, expected) in table {
            for (speed, want) in SPEEDS.into_iter().zip(expected) {
                assert_eq!(decide(mode, speed), want, "{mode:?} {speed:?}");
            }
        }
        for speed in [SdSpeed::Identification, SdSpeed::Sdr12, SdSpeed::Sdr25] {
            assert!(decide(SafeMode::Auto, speed), "{speed:?} is a fallback mode");
        }
        for speed in [SdSpeed::Sdr50, SdSpeed::Ddr50] {
            assert!(!decide(SafeMode::Auto, speed), "{speed:?} is healthy");
            assert!(decide(SafeMode::On, speed) && !decide(SafeMode::Off, speed));
        }
    }

    #[test]
    fn raw_values_map_to_modes() {
        assert_eq!(SdSpeed::from_raw(2), SdSpeed::HighSpeed);
        assert_eq!(SdSpeed::from_raw(6), SdSpeed::Sdr104);
        assert_eq!(SdSpeed::from_raw(8), SdSpeed::Unknown);
        assert_eq!(SdSpeed::from_raw(u32::MAX), SdSpeed::Unknown);
        for speed in SPEEDS {
            assert_eq!(SdSpeed::from_code(speed.code()), speed);
        }
    }

    #[test]
    fn parses_values_and_config() {
        assert_eq!(parse_safe_mode(" AUTO "), Some(SafeMode::Auto));
        assert_eq!(parse_safe_mode("On"), Some(SafeMode::On));
        assert_eq!(parse_safe_mode("off"), Some(SafeMode::Off));
        assert_eq!(parse_safe_mode("maybe"), None);
        assert_eq!(parse_safe_mode(""), None);
        assert_eq!(safe_mode_from_config(""), SafeMode::Auto);
        assert_eq!(safe_mode_from_config("a=1\nsd_safe_mode=on\n"), SafeMode::On);
        assert_eq!(safe_mode_from_config("  SD_SAFE_MODE = off \r\n"), SafeMode::Off);
        assert_eq!(safe_mode_from_config("# sd_safe_mode=on\nsd_safe_mode=off"), SafeMode::Off);
        assert_eq!(safe_mode_from_config("sd_safe_mode=bogus\nsd_safe_mode=on"), SafeMode::On);
        assert_eq!(safe_mode_from_config("sd_safe_mode=bogus"), SafeMode::Auto);
    }

    #[test]
    fn status_uses_cached_speed_and_mode() {
        let _lock = TEST_LOCK.lock().unwrap();
        set_speed_for_test(Some(SdSpeed::HighSpeed));
        set_safe_mode(SafeMode::Auto);
        let status = sd_status();
        assert_eq!(status.speed, SdSpeed::HighSpeed);
        assert_eq!(status.raw, None);
        assert!(status.degraded && status.quiet);
        set_safe_mode(SafeMode::Off);
        let status = sd_status();
        assert!(status.degraded && !status.quiet);
        set_safe_mode(SafeMode::Auto);
        set_speed_for_test(None);
        // Host builds detect Unknown, which changes nothing.
        assert_eq!(speed(), SdSpeed::Unknown);
        assert!(!quiet());
        set_speed_for_test(None);
    }
}
