// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Exponential reconnect delay. Pushover asks clients not to retry failed
//! calls without a delay and to wait before reconnecting a dropped socket.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct Backoff {
    base: Duration,
    max: Duration,
    attempt: u32,
}

impl Backoff {
    pub fn new(base: Duration, max: Duration) -> Self {
        Self {
            base,
            max,
            attempt: 0,
        }
    }

    /// Delay before the next attempt: base, 2x, 4x ... capped at `max`, plus
    /// up to 20% jitter so many clients do not reconnect in lockstep.
    pub fn next_delay(&mut self) -> Duration {
        let factor = 1u32 << self.attempt.min(16);
        self.attempt = self.attempt.saturating_add(1);
        let raw = self.base.saturating_mul(factor).min(self.max);
        let jitter_pct = u64::from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos()
                % 21,
        );
        let jitter = raw.mul_f64(jitter_pct as f64 / 100.0);
        (raw + jitter).min(self.max)
    }

    /// Call after a connection proved healthy.
    pub fn reset(&mut self) {
        self.attempt = 0;
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new(Duration::from_secs(5), Duration::from_secs(300))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_and_caps_and_resets() {
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(10));
        let d: Vec<_> = (0..6).map(|_| b.next_delay()).collect();
        assert!(d[0] >= Duration::from_secs(1) && d[0] <= Duration::from_millis(1200));
        assert!(d[1] >= Duration::from_secs(2) && d[1] <= Duration::from_millis(2400));
        assert!(d[2] >= Duration::from_secs(4));
        assert!(d.iter().all(|x| *x <= Duration::from_secs(10)));
        assert_eq!(d[5], Duration::from_secs(10));
        b.reset();
        assert!(b.next_delay() <= Duration::from_millis(1200));
    }
}
