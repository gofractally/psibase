//! When to connect again to a configured peer.
//!
//! In the C++ node this is `x-peers`' URL table
//! (`packages/local/XPeers/src/XPeers.cpp`: `timeoutBase`, `timeoutDelta`,
//! `timeoutMax`, `addUrl`, `removeUrl`, `onTimer`), not `peer_manager`. A
//! URL in the node's `peers` option has `autoconnect` set; the rule for it:
//!
//! * A row starts with `currentTimeout = 30 s` and `retryTime = now + 30 s`.
//! * When its connection ends, or an attempt fails (`removeUrl`):
//!   * if `retryTime` has passed, the timeout goes back to 30 s,
//!     `retryTime = now + 30 s`, and the node connects again at once;
//!   * otherwise a timer is set for `retryTime`.
//! * When the timer fires (`onTimer`): `currentTimeout = min(currentTimeout
//!   + 30 s, 300 s)`, `retryTime += currentTimeout`, connect.
//!
//! So a connection that lasted is replaced immediately, and a peer that
//! keeps refusing is tried after 30 s, then 60 s later, 90 s later, ... up
//! to every 300 s. A URL connected on request (`POST /connect`) is not
//! retried.

use std::time::Duration;
use tokio::time::Instant;

/// The three constants of the policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectConfig {
    /// C++ `timeoutBase`.
    pub base: Duration,
    /// C++ `timeoutDelta`.
    pub delta: Duration,
    /// C++ `timeoutMax`.
    pub max: Duration,
}

impl Default for ReconnectConfig {
    fn default() -> Self {
        ReconnectConfig {
            base: Duration::from_secs(30),
            delta: Duration::from_secs(30),
            max: Duration::from_secs(300),
        }
    }
}

/// The timing members of the C++ `UrlRow`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UrlRow {
    pub current_timeout: Duration,
    pub retry_time: Instant,
}

/// What to do when a connection ended or an attempt failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// Connect again at once.
    Now,
    /// Wait until then, call [`UrlRow::on_timer`], connect.
    At(Instant),
}

impl UrlRow {
    /// A URL seen for the first time (`addUrl`).
    pub fn new(config: &ReconnectConfig, now: Instant) -> UrlRow {
        UrlRow {
            current_timeout: config.base,
            retry_time: now + config.base,
        }
    }

    /// The connection ended or the attempt failed (`removeUrl`, the
    /// `autoconnect` branch).
    pub fn on_disconnect(&mut self, config: &ReconnectConfig, now: Instant) -> Retry {
        if now < self.retry_time {
            Retry::At(self.retry_time)
        } else {
            self.current_timeout = config.base;
            self.retry_time = now + self.current_timeout;
            Retry::Now
        }
    }

    /// The retry timer fired (`onTimer`).
    pub fn on_timer(&mut self, config: &ReconnectConfig) {
        self.current_timeout = (self.current_timeout + config.delta).min(config.max);
        self.retry_time += self.current_timeout;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peer_that_keeps_refusing_is_tried_less_and_less_often() {
        let config = ReconnectConfig::default();
        let start = Instant::now();
        let mut row = UrlRow::new(&config, start);
        let mut now = start;
        let mut waits = Vec::new();
        for _ in 0..12 {
            // The attempt fails at once.
            match row.on_disconnect(&config, now) {
                Retry::Now => waits.push(0),
                Retry::At(when) => {
                    waits.push((when - now).as_secs());
                    now = when;
                    row.on_timer(&config);
                }
            }
        }
        assert_eq!(
            waits,
            [30, 60, 90, 120, 150, 180, 210, 240, 270, 300, 300, 300]
        );
    }

    #[test]
    fn a_connection_that_lasted_is_replaced_at_once() {
        let config = ReconnectConfig::default();
        let start = Instant::now();
        let mut row = UrlRow::new(&config, start);
        // Connected for a minute, then lost.
        let now = start + Duration::from_secs(60);
        assert_eq!(row.on_disconnect(&config, now), Retry::Now);
        assert_eq!(row.current_timeout, config.base);
        // The replacement fails at once: wait out the 30 s.
        assert_eq!(
            row.on_disconnect(&config, now),
            Retry::At(now + config.base)
        );
        // A connection that dropped inside the window waits for its end.
        let mut row = UrlRow::new(&config, start);
        let now = start + Duration::from_secs(10);
        assert_eq!(
            row.on_disconnect(&config, now),
            Retry::At(start + config.base)
        );
    }
}
