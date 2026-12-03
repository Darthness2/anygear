//! Time, the same way everywhere AnyGear runs. On a computer this is the standard library; in
//! the browser (WebAssembly has no clock and can't sleep by itself) the page provides both, and
//! sleeping lets the page carry on while the device code waits.

use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

/// Waits `duration` before going on.
#[cfg(not(target_arch = "wasm32"))]
pub fn sleep(duration: Duration) {
    std::thread::sleep(duration);
}

/// Seconds since 1970, for when a profile was saved.
#[cfg(not(target_arch = "wasm32"))]
pub fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(target_arch = "wasm32")]
pub use web::Instant;

#[cfg(target_arch = "wasm32")]
pub fn sleep(duration: Duration) {
    // SAFETY: a plain call into the page; it returns once the time has passed.
    unsafe { crate::web::sleep_ms(duration.as_secs_f64() * 1000.0) }
}

#[cfg(target_arch = "wasm32")]
pub fn unix_secs() -> u64 {
    // SAFETY: a plain call into the page.
    let ms = unsafe { crate::web::unix_ms() };
    (ms / 1000.0).max(0.0) as u64
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::ops::{Add, Sub};
    use std::time::Duration;

    /// A moment, in milliseconds from when the page loaded. Behaves like `std::time::Instant`
    /// for what AnyGear needs.
    #[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
    pub struct Instant(f64);

    impl Instant {
        pub fn now() -> Self {
            // SAFETY: a plain call into the page.
            Instant(unsafe { crate::web::now_ms() })
        }

        pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
            Duration::from_secs_f64((self.0 - earlier.0).max(0.0) / 1000.0)
        }

        pub fn duration_since(&self, earlier: Instant) -> Duration {
            self.saturating_duration_since(earlier)
        }

        pub fn elapsed(&self) -> Duration {
            Instant::now().saturating_duration_since(*self)
        }
    }

    impl Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, d: Duration) -> Instant {
            Instant(self.0 + d.as_secs_f64() * 1000.0)
        }
    }

    impl Sub<Instant> for Instant {
        type Output = Duration;
        fn sub(self, earlier: Instant) -> Duration {
            self.saturating_duration_since(earlier)
        }
    }
}
