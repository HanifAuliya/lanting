//! Jam yang bisa diganti di tes, supaya "30 menit kemudian" tidak perlu ditunggu sungguhan.

use std::time::Instant;

pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
}

impl<T: Clock + ?Sized> Clock for &T {
    fn now(&self) -> Instant {
        (**self).now()
    }
}

impl<T: Clock + ?Sized> Clock for std::sync::Arc<T> {
    fn now(&self) -> Instant {
        (**self).now()
    }
}

/// Jam sungguhan.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::Clock;

    /// Jam yang hanya maju saat `advance` dipanggil.
    pub struct FakeClock(Mutex<Instant>);

    impl Default for FakeClock {
        fn default() -> Self {
            Self(Mutex::new(Instant::now()))
        }
    }

    impl FakeClock {
        pub fn advance(&self, by: Duration) {
            *self.0.lock().unwrap() += by;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            *self.0.lock().unwrap()
        }
    }
}
