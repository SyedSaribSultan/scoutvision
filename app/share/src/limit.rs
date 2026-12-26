//! Keeps some of the upload free, so that calls and pages still work while a film goes out.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The share of the line that may be used.
const SHARE: f64 = 0.8;
/// Now and then the line is tried without a limit, to learn how fast it is.
const TRY_FOR: Duration = Duration::from_secs(8);
const TRY_EVERY: Duration = Duration::from_secs(300);

/// While somebody waits for a part to watch, the pieces of whole films only trickle.
const URGENT: Duration = Duration::from_millis(500);
const TRICKLE: Duration = Duration::from_secs(2);

pub struct Limit(Mutex<Now>);

struct Now {
    /// Bytes a second set by a check or by hand. The line is not measured then.
    fixed: Option<f64>,
    trying_since: Instant,
    /// The most that went out in one second while trying, in bytes.
    best: f64,
    second: (Instant, usize),
    free_at: Instant,
    urgent_at: Option<Instant>,
}

impl Limit {
    pub fn new(fixed: Option<f64>) -> Self {
        let now = Instant::now();
        Self(Mutex::new(Now { fixed, trying_since: now, best: 0.0, second: (now, 0), free_at: now, urgent_at: None }))
    }

    /// The same for a part somebody is about to watch.
    pub async fn wait_urgent(&self, bytes: usize) {
        self.0.lock().unwrap().urgent_at = Some(Instant::now());
        self.book(bytes).await;
    }

    /// Waits until this many bytes may go.
    pub async fn wait(&self, bytes: usize) {
        let began = Instant::now();
        while began.elapsed() < TRICKLE && self.0.lock().unwrap().urgent_at.is_some_and(|at| at.elapsed() < URGENT) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.book(bytes).await;
    }

    async fn book(&self, bytes: usize) {
        let until = self.0.lock().unwrap().book(bytes, Instant::now());
        if let Some(until) = until {
            tokio::time::sleep_until(until.into()).await;
        }
    }
}

impl Now {
    fn book(&mut self, bytes: usize, now: Instant) -> Option<Instant> {
        let rate = self.fixed.or_else(|| self.learnt(bytes, now))?;
        let at = self.free_at.max(now);
        self.free_at = at + Duration::from_secs_f64(bytes as f64 / rate);
        Some(at)
    }

    /// None while the line is being tried.
    fn learnt(&mut self, bytes: usize, now: Instant) -> Option<f64> {
        if now - self.trying_since > TRY_EVERY {
            (self.trying_since, self.best, self.second) = (now, 0.0, (now, 0));
        }
        if now - self.trying_since < TRY_FOR {
            self.second.1 += bytes;
            let passed = (now - self.second.0).as_secs_f64();
            if passed >= 1.0 {
                self.best = self.best.max(self.second.1 as f64 / passed);
                self.second = (now, 0);
            }
            return None;
        }
        // Hardly anything was asked for while trying, so nothing was learnt about the line.
        (self.best > 50_000.0).then_some(self.best * SHARE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_limit_holds() {
        let limit = Limit::new(Some(1000.0));
        let now = Instant::now();
        let mut inside = limit.0.lock().unwrap();
        inside.free_at = now;
        assert_eq!(inside.book(500, now), Some(now));
        assert_eq!(inside.book(500, now), Some(now + Duration::from_millis(500)));
    }

    #[test]
    fn the_line_is_tried_and_then_shared() {
        let limit = Limit::new(None);
        let mut inside = limit.0.lock().unwrap();
        let start = inside.trying_since;
        for step in 0..80 {
            assert_eq!(inside.book(100_000, start + Duration::from_millis(step * 100)), None);
        }
        let after = start + TRY_FOR + Duration::from_secs(1);
        let rate = inside.learnt(1, after).unwrap();
        assert!((700_000.0..900_000.0).contains(&rate), "{rate}");
    }
}
